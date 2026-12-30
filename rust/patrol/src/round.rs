//! One round of the patrol (spec §7), as `cmd_patrol` of bin/host: `Patrol::begin` takes the lock and reads the state,
//! `round` decides what to report and why to wake the Host, the caller sends the reports and puts each result in,
//! `finish` writes the log line, the status time and the state.

use crate::config::Config;
use crate::decide::{self, Item};
use crate::rename::{self, NameState};
use crate::rules::{self, Marks};
use crate::sent::{self, Sent, SentMap};
use crate::store::{self, Lock, Store};
use crate::terms::{self, Diff, Row, Snap};
use crate::time::Now;
use crate::chars;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const TERMS: &str = "terms.json";
pub const DECIDE: &str = "decide.json";
pub const RULES: &str = "env.json";
pub const EVENTS: &str = "events.json";
pub const ROUND: &str = "round.json";
pub const WAKE: &str = "wake.json";

/// The last round.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoundInfo {
    pub at: String,
    pub epoch: u64,
    /// `cli` or `component`.
    pub who: String,
    pub line: String,
    /// What went wrong last time: the same again wakes nobody.
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub date: String,
    pub name: String,
    pub what: String,
}

/// A report to send: `text` goes out, `content` is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Emit {
    pub key: String,
    /// info, ask or clear.
    pub level: String,
    pub text: String,
    pub content: String,
    result: Option<(bool, String)>,
}

impl Emit {
    /// How many times one that is not taken is sent.
    pub const TRIES: u32 = 2;

    fn new(key: &str, level: &str, content: &str, now: &Now) -> Emit {
        let clear = level == "clear";
        Emit {
            key: key.into(),
            level: level.into(),
            text: if clear { String::new() } else { format!("{} {content}", now.stamp()) },
            content: if clear { "（clear，空）".into() } else { content.into() },
            result: None,
        }
    }

    /// What came of sending it: whether the center service has it, and what the sending said.
    pub fn sent(&mut self, sink: bool, said: String) {
        self.result = Some((sink, said));
    }

    /// What [`Emit::sent`] was told.
    pub fn result(&self) -> Option<(bool, String)> {
        self.result.clone()
    }
}

pub struct Round {
    pub emits: Vec<Emit>,
    rows: Vec<Row>,
    fail: Option<String>,
    diff: Diff,
    items: Option<Vec<Item>>,
    marks: Marks,
    /// What is kept about the old names, when it changed.
    names: Option<NameState>,
    wakes: Vec<String>,
    errors: Vec<String>,
    /// The Host's crew this round: left out of what is written for the owner.
    crew: std::collections::BTreeSet<String>,
    /// What the Host was told of the terminals handed to it that stopped, and of a list put aside (adopt-term spec §2.4): kept
    /// with the rows, so that it is told once.
    told: (Vec<String>, Option<u64>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub line: String,
    /// Why the Host is to be woken; none: it is not.
    pub wakes: Vec<String>,
}

pub struct Patrol {
    dir: PathBuf,
    pub cfg: Config,
    store: Store,
    _lock: Lock,
    now: Now,
    who: String,
    snap: Option<Snap>,
    decide_old: Option<Vec<Item>>,
    marks_old: Option<Marks>,
    names_old: NameState,
    sent: SentMap,
    info: RoundInfo,
    /// What the terminal list says besides its rows ([`terms::Notes`]).
    notes: terms::Notes,
    /// A line the daily report carries after its own (the security check's, security patrol spec §6.3).
    daily_extra: Option<String>,
}

impl Patrol {
    pub fn begin(dir: &Path, now: Now, who: &str) -> Result<Patrol, String> {
        let store = Store::of(dir);
        let cfg = Config::load(dir)?;
        let lock = store.lock()?;
        Ok(Patrol {
            dir: dir.into(),
            cfg,
            snap: store.load(TERMS),
            decide_old: store.load(DECIDE),
            marks_old: store.load(RULES),
            names_old: store.load(rename::STATE).unwrap_or_default(),
            sent: store.load(sent::FILE).unwrap_or_default(),
            info: store.load(ROUND).unwrap_or_default(),
            notes: terms::Notes::default(),
            daily_extra: None,
            store,
            _lock: lock,
            now,
            who: who.into(),
        })
    }

    /// What the terminal list said besides its rows, for this round ([`terms::notes_from_ls`]).
    pub fn set_notes(&mut self, notes: terms::Notes) {
        self.notes = notes;
    }

    /// A line for this round's daily report to carry on a line of its own (the security check's counts of yesterday).
    pub fn set_daily_extra(&mut self, line: Option<String>) {
        self.daily_extra = line.filter(|l| !l.trim().is_empty());
    }

    /// Whether there was a round before (or `rapp host init`).
    pub fn has_snapshot(&self) -> bool {
        self.snap.is_some()
    }

    pub fn round(&self, terms: Result<Vec<Row>, String>) -> Round {
        let rows = match terms {
            Ok(r) => r,
            Err(e) => {
                return Round {
                    emits: Vec::new(),
                    rows: Vec::new(),
                    fail: Some(e.clone()),
                    diff: Diff::default(),
                    items: None,
                    marks: Marks::new(),
                    names: None,
                    wakes: Vec::new(),
                    errors: vec![format!("rapp term ls 失败：{e}")],
                    crew: Default::default(),
                    told: self.snap.as_ref().map_or_else(Default::default, |s| (s.stopped.clone(), s.adopt_bad)),
                }
            }
        };
        let (cfg, now) = (&self.cfg, &self.now);
        let (mut wakes, mut errors) = (Vec::new(), Vec::new());
        let diff = terms::diff(self.snap.as_ref(), &rows, cfg.blocked_rounds);
        let decide_name = cfg.file_name(&self.dir, &cfg.files.decide).unwrap_or_default();
        let items = self.read_decide(&mut errors);
        let (new_q, answered) = match &items {
            Some(items) => decide::diff(self.decide_old.as_deref(), items),
            None => (Vec::new(), Vec::new()),
        };
        for i in &answered {
            wakes.push(answered_reason(i, &decide_name));
        }
        let marks = rules::marks(&self.dir, &cfg.watch_paths(&self.dir));
        let changed = rules::diff(self.marks_old.as_ref(), &marks);
        if !changed.is_empty() {
            wakes.push(format!("Host 的规则文件被改了：{}", changed.join("；")));
        }
        let (named, names) = rename::check(&self.dir, cfg, &self.names_old);
        wakes.extend(named);
        let names = (names != self.names_old).then_some(names);

        let mut emits = Vec::new();
        let mut add = |key: &str, level: &str, content: &str, force: bool| {
            if sent::should_send(&self.sent, key, if level == "clear" { "（clear，空）" } else { content }, force) {
                emits.push(Emit::new(key, level, content, now));
            }
        };
        // The Host's crew, and the terminals handed to it, wake the Host; the owner hears of the rest (adopt-term spec §2.1.3).
        let old_rows = self.snap.as_ref().map_or(&[][..], |s| s.rows.as_slice());
        let people = terms::people_with(&rows, old_rows);
        let adopted = |id: &str| people.get(id) == Some(&crate::people::Whose::Adopted);
        let mut crew: std::collections::BTreeSet<String> = people.keys().cloned().collect();
        // A question a person has to answer goes to the owner, crew or not; and any question of one handed over, or of one it
        // opened: the Host can answer none of it (§2.1.4, M1).
        crew.retain(|id| {
            !rows.iter().any(|r| &r.id == id && (r.ask_like && (r.state == "blocked" || r.state == "error") || adopted(id) && r.state == "blocked"))
        });
        let is_crew = |id: &str| crew.contains(id);
        // Not 小弟: one the owner handed over, or one it opened (§2.1.4 C4): nothing to end.
        let who = |r: &Row| match (r.adopted, adopted(&r.id)) {
            (true, _) => format!("东家交给你的终端 {}", r.name),
            (_, true) => format!("东家交给你的终端开的 {}", r.name),
            _ => format!("小弟 {}", r.name),
        };
        let bad: Vec<&Row> = if cfg.report.bad { diff.bad.iter().filter(|r| !is_crew(&r.id)).collect() } else { Vec::new() };
        for r in diff.bad.iter().filter(|r| is_crew(&r.id)) {
            wakes.push(match (r.state == "blocked", adopted(&r.id)) {
                (true, _) => format!("{} 停在 在等回答", who(r)),
                (false, false) => format!("{} 停在 出错了", who(r)),
                (false, true) => format!("{} 出错了", who(r)),
            });
        }
        for r in diff.done.iter().filter(|r| is_crew(&r.id)) {
            wakes.push(format!("{} 做完了", who(r)));
        }
        // Its AI CLI was not started (not signed in, say): once for each reason. The app's 需要你 asks the owner.
        let was = |id: &str| self.snap.as_ref().and_then(|s| s.rows.iter().find(|r| r.id == id)).and_then(|r| r.need.as_ref());
        for r in rows.iter().filter(|r| is_crew(&r.id)) {
            if let Some(need) = r.need.as_ref().filter(|n| Some(*n) != was(&r.id)) {
                wakes.push(format!("{} 没开起来：{need}。已经在「需要你」里问东家，你不要自己登录", who(r)));
            }
        }
        let told = self.adopt_wakes(&rows, old_rows, &mut wakes);
        let back: Vec<&terms::Back> = if cfg.report.recovered { diff.back.iter().filter(|b| !is_crew(&b.row.id)).collect() } else { Vec::new() };
        if !bad.is_empty() || !back.is_empty() {
            let mut parts: Vec<String> = bad
                .iter()
                .map(|r| {
                    let what = if r.state == "blocked" { "在等人答复，请去看一下" } else { "出错了，请去看一下" };
                    format!("终端 {}（{}，目录 {}）停在 {}，{what}", r.name, r.fg, terms::short(&r.cwd), r.state)
                })
                .collect();
            for b in &back {
                parts.push(if b.gone {
                    format!("终端 {} 原来 {}，现在已经没了", b.row.name, b.was)
                } else {
                    format!("终端 {} 已从 {} 恢复，不用再处理", b.row.name, b.was)
                });
            }
            let still: Vec<&str> = rows
                .iter()
                .filter(|r| (r.state == "blocked" || r.state == "error") && !is_crew(&r.id) && !bad.iter().any(|b| b.id == r.id))
                .map(|r| r.name.as_str())
                .collect();
            let tail = if still.is_empty() { "没有别的 error 或 blocked".to_string() } else { format!("另有 {} 还没恢复", still.join("、")) };
            parts.push(format!("本机 {} 个终端，{tail}", rows.len()));
            add("patrol", "info", &parts.join("；"), false);
        }
        if cfg.report.status {
            let task = self.first_task();
            let last = self.sent.get("status");
            if let (Some(task), Some(last)) = (task, last) {
                if task != last.content && !last.content.starts_with('（') {
                    add("status", "info", &task, false);
                }
            }
        }
        if cfg.report.decide {
            for i in &new_q {
                let key = format!("decide-{}", i.n);
                // Asked already, maybe in other words (`rapp host emit` when it was urgent): not again.
                let asked = self.sent.get(&key).is_some_and(|s| s.sink && s.content != CLEARED);
                if !asked {
                    add(&key, "ask", &chars(&i.text, 200), false);
                }
            }
            for i in &answered {
                add(&format!("decide-{}", i.n), "clear", "", true);
            }
        }
        if cfg.report.daily {
            let due = self.sent.get("daily").is_none_or(|l| !l.time.starts_with(&now.month_day()));
            if due {
                if let Some(text) = self.daily() {
                    add("daily", "info", &text, true);
                }
            }
        }
        Round { emits, rows, fail: None, diff, items, marks, names, wakes, errors, crew, told }
    }

    /// Why to wake the Host about the terminals handed to it (adopt-term spec §2.4, §2.6, §2.1.1 C1), each once: opened again
    /// with only its shell, or waiting for the owner; not opened again any more; given back as marked 外部风险; the list put
    /// aside. Only with a Host terminal in `rows`: else what it is told stays to be told. What it was told now.
    fn adopt_wakes(&self, rows: &[Row], old: &[Row], wakes: &mut Vec<String>) -> (Vec<String>, Option<u64>) {
        let (told_stopped, told_bad) = self.snap.as_ref().map_or_else(Default::default, |s| (s.stopped.clone(), s.adopt_bad));
        if !rows.iter().any(|r| r.host_agent) {
            return (told_stopped, told_bad);
        }
        let was = |id: &str| old.iter().find(|r| r.id == id);
        for r in rows.iter().filter(|r| r.adopted && r.restarted > 0) {
            let before = was(&r.id);
            if before.is_some_and(|b| b.restarted == r.restarted && b.restart_ran == r.restart_ran) {
                continue;
            }
            match r.restart_ran.as_deref() {
                Some("shell") => {
                    let ran = before.map(|b| b.fg.as_str()).filter(|f| *f != "-" && !terms::is_shell(f));
                    let ran = ran.map_or("原来跑的是什么拿不准".to_string(), |f| format!("原来跑的是 {f}"));
                    wakes.push(format!("东家交给你的终端 {} 重开了，只开了 shell（{ran}）", r.name));
                }
                Some("waiting") => wakes.push(format!("东家交给你的终端 {} 重开后在等东家点头", r.name)),
                _ => {}
            }
        }
        for (id, name) in self.notes.stopped.iter().filter(|(id, _)| !told_stopped.contains(id)) {
            let name = if name.is_empty() { id } else { name };
            wakes.push(format!("东家交给你的终端 {name} 10 分钟里断了 4 次，停了；东家会在「需要你」里看到「恢复」"));
        }
        for r in rows.iter().filter(|r| r.risk && !r.adopted && was(&r.id).is_some_and(|b| b.adopted && !b.risk)) {
            wakes.push(format!("东家交给你的终端 {} 被标成外部风险，已还给东家", r.name));
        }
        if self.notes.adopt_bad.is_some_and(|at| told_bad != Some(at)) {
            wakes.push("接管名单读不出来，已经清空，原文件在 adopt.json.bad".into());
        }
        (self.notes.stopped.iter().map(|(id, _)| id.clone()).collect(), self.notes.adopt_bad.or(told_bad))
    }

    /// The items of the ask file (`ASK.md`); none when it is not used. One that cannot be read keeps the last ones.
    fn read_decide(&self, errors: &mut Vec<String>) -> Option<Vec<Item>> {
        let name = self.cfg.file_name(&self.dir, &self.cfg.files.decide)?;
        let path = self.cfg.file(&self.dir, &self.cfg.files.decide)?;
        match std::fs::read_to_string(&path) {
            Ok(t) => Some(decide::parse(&t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && self.decide_old.as_ref().is_none_or(Vec::is_empty) => Some(Vec::new()),
            Err(e) => {
                errors.push(format!("{name} 读不了：{e}"));
                Some(self.decide_old.clone().unwrap_or_default())
            }
        }
    }

    fn status_path(&self) -> Option<PathBuf> {
        self.cfg.file(&self.dir, &self.cfg.files.status)
    }

    fn log_path(&self) -> Option<PathBuf> {
        self.cfg.file(&self.dir, &self.cfg.files.log)
    }

    fn first_task(&self) -> Option<String> {
        first_task(&std::fs::read_to_string(self.status_path()?).ok()?)
    }

    fn daily(&self) -> Option<String> {
        let extra = self.daily_extra.as_deref();
        let log = self.log_path().and_then(|p| std::fs::read_to_string(p).ok());
        let Some((log, day)) = log.and_then(|log| last_patrol_day(&log, &self.now.day()).map(|d| (log, d))) else {
            return extra.map(String::from);
        };
        let events: Vec<Event> = self.store.load(EVENTS).unwrap_or_default();
        daily_text(&log, &events, &day, extra)
    }

    /// The terminals of the last round that are not in `rows`, put back: for a list some terminals did not answer to.
    pub fn fill_missing(&self, rows: &mut Vec<Row>) {
        for o in self.snap.iter().flat_map(|s| &s.rows) {
            if !rows.iter().any(|r| r.id == o.id) {
                rows.push(o.clone());
            }
        }
    }

    /// Writes the round. `queue`: the reasons to wake the Host go to `wake.json` too, before anything else is kept, so
    /// that a round that fails halfway finds them again.
    pub fn finish(mut self, round: Round, dry: bool, queue: bool) -> Result<Outcome, String> {
        if !dry && queue && !round.wakes.is_empty() {
            push_wakes(&self.store, &round.wakes)?;
        }
        let now = self.now.clone();
        let when = format!("{} {}", now.full(), now.zone);
        let mut errors = round.errors.clone();
        let line = if let Some(e) = &round.fail {
            format!("{when} | ? | 没看成：{e}（rapp） | 没发")
        } else {
            let mut sent_said = Vec::new();
            for e in &round.emits {
                let (sink, said) = match (&e.result, dry) {
                    (_, true) => (false, "（演习，没发）".to_string()),
                    (Some(r), _) => r.clone(),
                    (None, _) => (false, "没有发".to_string()),
                };
                let clear = if e.level == "clear" { " clear" } else { "" };
                sent_said.push(format!("{}{clear} {said}", e.key));
                if !dry {
                    if !sink {
                        errors.push(format!("汇报 {} 没送到：{said}", e.key));
                    }
                    self.sent.insert(e.key.clone(), Sent { time: now.stamp(), content: e.content.clone(), sink, result: said });
                }
            }
            let rows = &round.rows;
            let mut summary = format!("{} 个终端，", rows.len());
            if let Some(old) = &self.snap {
                if old.rows.len() != rows.len() {
                    let (more, k) = if rows.len() > old.rows.len() { ("多", rows.len() - old.rows.len()) } else { ("少", old.rows.len() - rows.len()) };
                    summary += &format!("比上轮{more} {k} 个，");
                }
            }
            summary += &if round.diff.changes.is_empty() { "和上轮一样".to_string() } else { round.diff.changes.join("；") };
            summary += &format!("；{}", terms::counts(rows));
            if let Some(items) = &round.items {
                let ask = self.cfg.file_name(&self.dir, &self.cfg.files.decide).unwrap_or_default();
                let pending: Vec<String> = items.iter().filter(|i| !i.done).map(|i| i.n.to_string()).collect();
                summary += &if pending.is_empty() { format!("；{ask} 没有待定的事") } else { format!("；{ask} 第 {} 条没答复", pending.join("、")) };
            }
            let said = if sent_said.is_empty() { "没变化，没发".to_string() } else { sent_said.join("；") };
            format!("{when} | {} | {summary}（rapp） | {said}", rows.len())
        };
        // One line of the log whatever a name has in it (a terminal's, the Host's): rapp_net::name.
        let line = rapp_net::name::one_line(&line);
        if !dry {
            if let Some(p) = self.log_path() {
                if let Err(e) = store::append_line(&p, &line) {
                    errors.push(e);
                }
            }
            if round.fail.is_none() {
                if let Some(p) = self.status_path() {
                    if let Err(e) = set_patrol_time(&p, &when) {
                        errors.push(e);
                    }
                }
                let mut events: Vec<Event> = self.store.load(EVENTS).unwrap_or_default();
                let day = now.day();
                // The crew's are kept apart, so that the daily line does not name them.
                let crew = |id: &str| round.crew.contains(id);
                events.extend(round.diff.bad.iter().map(|r| {
                    let what = if crew(&r.id) { format!("crew-{}", r.state) } else { r.state.clone() };
                    Event { date: day.clone(), name: r.name.clone(), what }
                }));
                events.extend(round.diff.back.iter().map(|b| {
                    let what = if crew(&b.row.id) { "crew-recovered" } else { "recovered" };
                    Event { date: day.clone(), name: b.row.name.clone(), what: what.into() }
                }));
                let over = events.len().saturating_sub(self.cfg.max_events);
                events.drain(..over);
                let snap = Snap { rows: round.rows.clone(), streak: round.diff.streak.clone(), stopped: round.told.0.clone(), adopt_bad: round.told.1 };
                let saved = [
                    self.store.save(EVENTS, &events),
                    self.store.save(TERMS, &snap),
                    round.items.as_ref().map_or(Ok(()), |i| self.store.save(DECIDE, i)),
                    self.store.save(RULES, &round.marks),
                    self.store.save(sent::FILE, &self.sent),
                    round.names.as_ref().map_or(Ok(()), |n| self.store.save(rename::STATE, n)),
                ];
                errors.extend(saved.into_iter().filter_map(Result::err));
            }
        }
        let error = (!errors.is_empty()).then(|| errors.join("；"));
        let new_error = error.clone().filter(|_| error != self.info.last_error);
        let mut wakes = round.wakes;
        if !dry {
            if let (true, Some(e)) = (queue, &new_error) {
                push_wakes(&self.store, std::slice::from_ref(e))?;
            }
            let info = RoundInfo { at: when, epoch: now.epoch, who: self.who.clone(), line: line.clone(), last_error: error };
            self.store.save(ROUND, &info)?;
        }
        wakes.extend(new_error);
        Ok(Outcome { line, wakes })
    }
}

/// What a `clear` is kept as.
const CLEARED: &str = "（clear，空）";

/// How long a command waits for a round that holds the lock.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// `reasons` at the end of the queue; the lock is held.
fn push_wakes(s: &Store, reasons: &[String]) -> Result<(), String> {
    let mut q: Vec<String> = s.load(WAKE).unwrap_or_default();
    q.extend(reasons.iter().cloned());
    s.save(WAKE, &q)
}

/// Why an answered item wakes the Host: the answer whole when it says `答复：`, the question short.
fn answered_reason(i: &Item, file: &str) -> String {
    match i.text.split_once("答复：") {
        Some((q, a)) => format!("{file} 第 {} 条（{}）有了答复：{}", i.n, chars(q.trim(), 60), chars(a.trim(), 400)),
        None => format!("{file} 第 {} 条有了答复：{}", i.n, chars(&i.text, 200)),
    }
}

/// A line of a round in the log: `时间 | 终端数 | 一句话 | 发了什么`.
fn is_round(line: &str) -> bool {
    line.matches(" | ").count() >= 3
}

/// The first of the status file's (`STATUS.md`) 手上的事.
pub fn first_task(text: &str) -> Option<String> {
    let rest = &text[text.find("手上的事：\n")? + "手上的事：\n".len()..];
    let rest = rest.trim_start().strip_prefix("1.")?;
    let line = rest.trim_start_matches([' ', '\t']).lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// 最近一次巡检：… in `path`, to `when`; nothing when it has none.
pub(crate) fn set_patrol_time(path: &Path, when: &str) -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
    const MARK: &str = "最近一次巡检：";
    let Some(i) = text.find(MARK) else { return Ok(()) };
    let start = i + MARK.len();
    let end = text[start..].find('\n').map_or(text.len(), |j| start + j);
    let new = format!("{}{when}{}", &text[..start], &text[end..]);
    if new == text {
        return Ok(());
    }
    store::write_atomic(path, new.as_bytes())
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// The last day before `today` (YYYY-MM-DD) with a line in the log.
pub fn last_patrol_day(log: &str, today: &str) -> Option<String> {
    log.lines()
        .filter(|l| is_round(l))
        .filter_map(|l| l.get(..11).filter(|p| p.ends_with(' ') && is_date(&p[..10])).map(|p| p[..10].to_string()))
        .filter(|d| d.as_str() < today)
        .max()
}

/// The daily line of `day`: rounds, and which terminals were at a question or an error; then `extra` on a line of its
/// own (the security check's), or `extra` alone when there was no round that day.
pub fn daily_text(log: &str, events: &[Event], day: &str, extra: Option<&str>) -> Option<String> {
    let lines: Vec<&str> = log.lines().filter(|l| l.starts_with(day) && l[day.len()..].starts_with(' ') && is_round(l)).collect();
    if lines.is_empty() {
        return extra.map(String::from);
    }
    let mut bad: Vec<(String, String)> = Vec::new();
    let ev: Vec<&Event> = events.iter().filter(|e| e.date == day).collect();
    if !ev.is_empty() {
        bad.extend(ev.iter().filter(|e| e.what == "blocked" || e.what == "error").map(|e| (e.name.clone(), e.what.clone())));
    } else {
        for l in &lines {
            bad.extend(went_bad(l));
        }
    }
    let names = |what: &str| {
        let mut v: Vec<&str> = bad.iter().filter(|(_, w)| w == what).map(|(n, _)| n.as_str()).collect();
        v.sort();
        v.dedup();
        v.join("、")
    };
    let (b, e) = (names("blocked"), names("error"));
    let mut parts = vec![format!("{}（上一个有巡检的日子）巡检了 {} 轮", &day[5..], lines.len())];
    if !b.is_empty() {
        parts.push(format!("blocked 过：{b}"));
    }
    if !e.is_empty() {
        parts.push(format!("error 过：{e}"));
    }
    if b.is_empty() && e.is_empty() {
        parts.push("没有终端 blocked 或 error".into());
    }
    let text = parts.join("，");
    Some(match extra {
        Some(x) => format!("{text}\n{x}"),
        None => text,
    })
}

/// "<name> 从 <x> 变成 blocked|error" in a log line of before this.
fn went_bad(line: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for seg in line.split(['；', '，', '|', ';']) {
        let Some((head, tail)) = seg.split_once(" 从 ") else { continue };
        let Some((_, to)) = tail.split_once(" 变成 ") else { continue };
        let state = ["blocked", "error"].into_iter().find(|s| to.starts_with(s) && !to[s.len()..].starts_with(|c: char| c.is_alphanumeric()));
        let name = head.split_whitespace().last().unwrap_or("");
        let ok = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c));
        if let (Some(s), true) = (state, ok) {
            out.push((name.to_string(), s.to_string()));
        }
    }
    out
}

// ---------- outside a round ----------

/// The reasons waiting to be sent to the Host.
pub fn wakes(dir: &Path) -> Vec<String> {
    Store::of(dir).load(WAKE).unwrap_or_default()
}

/// The first `n` of [`wakes`] were sent.
pub fn take_wakes(dir: &Path, n: usize) -> Result<(), String> {
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT)?;
    let mut q: Vec<String> = s.load(WAKE).unwrap_or_default();
    q.drain(..n.min(q.len()));
    s.save(WAKE, &q)
}

/// A round that could not even begin (a bad config, a state that cannot be written): queued as a reason to wake the
/// Host when it is not what was said last time. True when it is new.
pub fn note_error(dir: &Path, now: &Now, who: &str, error: &str) -> bool {
    let s = Store::of(dir);
    let Ok(_lock) = s.lock_wait(LOCK_WAIT) else { return false };
    let mut info: RoundInfo = s.load(ROUND).unwrap_or_default();
    if info.last_error.as_deref() == Some(error) {
        return false;
    }
    info.last_error = Some(error.into());
    info.who = who.into();
    info.at = format!("{} {}", now.full(), now.zone);
    // The time of the last round that ran stays: a round is due as before.
    let _ = s.save(ROUND, &info);
    push_wakes(&s, &[format!("巡检自己出错：{error}")]).is_ok()
}

/// `reason` queued to wake the Host, after what waits already (a scheduled command that failed, say).
pub fn queue_wake(dir: &Path, reason: &str) -> Result<(), String> {
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT)?;
    push_wakes(&s, &[reason.to_string()])
}

/// What [`tell_version`] keeps: the last version the Host was woken for.
pub const VERSION_TOLD: &str = "update.json";

#[derive(Serialize, Deserialize, Default)]
struct VersionTold {
    told: Option<String>,
    /// The last version the Host was woken for once it ran here, with the release's line ([`tell_upgraded`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    upgraded: Option<String>,
}

/// Why the Host is woken for a new version of rApp (update-notify, SF-261214-03).
pub fn version_reason(latest: &str, current: &str) -> String {
    format!("新版本 {latest} 发布了（现在 {current}），运行 rapp update --yes 升级，完了说一句结果")
}

/// `latest`, newer than the running `current`, queued to wake the Host unless it was for that version already: once a
/// version. True when it was queued now.
pub fn tell_version(dir: &Path, latest: &str, current: &str) -> Result<bool, String> {
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT)?;
    let mut t: VersionTold = s.load(VERSION_TOLD).unwrap_or_default();
    if t.told.as_deref() == Some(latest) {
        return Ok(false);
    }
    push_wakes(&s, &[version_reason(latest, current)])?;
    t.told = Some(latest.to_string());
    s.save(VERSION_TOLD, &t)?;
    Ok(true)
}

/// Why the Host is woken once `version` runs here: the release's `line` for it (reliability step 1 §5.2).
pub fn upgraded_reason(version: &str, line: &str) -> String {
    format!("已升级到 {version}。要你做：{line}")
}

/// `line`, the release's words for the Host, queued to wake it now that `version` runs here, unless it was for that version
/// already: once a version, kept beside [`tell_version`]'s. True when it was queued now.
pub fn tell_upgraded(dir: &Path, version: &str, line: &str) -> Result<bool, String> {
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT)?;
    let mut t: VersionTold = s.load(VERSION_TOLD).unwrap_or_default();
    if t.upgraded.as_deref() == Some(version) {
        return Ok(false);
    }
    push_wakes(&s, &[upgraded_reason(version, line)])?;
    t.upgraded = Some(version.to_string());
    s.save(VERSION_TOLD, &t)?;
    Ok(true)
}

/// The last round, if any.
pub fn last_round(dir: &Path) -> Option<RoundInfo> {
    Store::of(dir).load(ROUND)
}

/// `rapp host diff`: the terminals against the last round; nothing is written.
pub fn view_diff(dir: &Path, rows: &[Row]) -> Result<Value, String> {
    let cfg = Config::load(dir)?;
    let snap: Option<Snap> = Store::of(dir).load(TERMS);
    let d = terms::diff(snap.as_ref(), rows, cfg.blocked_rounds);
    Ok(json!({
        "count": rows.len(),
        "counts": terms::counts(rows),
        "changes": d.changes,
        "bad": d.bad.iter().map(|r| &r.name).collect::<Vec<_>>(),
        "recovered": d.back.iter().map(|b| &b.row.name).collect::<Vec<_>>(),
    }))
}

/// `rapp host decide`: the open ones, and those new or answered since the last round.
pub fn view_decide(dir: &Path) -> Result<Value, String> {
    let cfg = Config::load(dir)?;
    let Some(path) = cfg.file(dir, &cfg.files.decide) else { return Ok(json!({"pending": [], "new": [], "answered": []})) };
    let items = match std::fs::read_to_string(&path) {
        Ok(t) => decide::parse(&t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("{} 读不了：{e}", path.display())),
    };
    let old: Option<Vec<Item>> = Store::of(dir).load(DECIDE);
    let (new, answered) = decide::diff(old.as_deref(), &items);
    let n = |v: &[Item]| v.iter().map(|i| i.n).collect::<Vec<_>>();
    let pending: Vec<usize> = items.iter().filter(|i| !i.done).map(|i| i.n).collect();
    Ok(json!({"pending": pending, "new": n(&new), "answered": n(&answered)}))
}

/// `rapp host rules`: the rule files changed since the last round.
pub fn view_rules(dir: &Path) -> Result<Vec<String>, String> {
    let cfg = Config::load(dir)?;
    let old: Option<Marks> = Store::of(dir).load(RULES);
    Ok(rules::diff(old.as_ref(), &rules::marks(dir, &cfg.watch_paths(dir))))
}

/// Whether the watched file `key` (`/`-separated, from the Host directory) changed since the last round: false before
/// any round, and for a file not watched (no round sees it).
pub fn rule_changed(dir: &Path, key: &str) -> bool {
    let Ok(cfg) = Config::load(dir) else { return false };
    let Some(old) = Store::of(dir).load::<Marks>(RULES) else { return false };
    old.get(key) != rules::marks(dir, &cfg.watch_paths(dir)).get(key)
}

/// The files `written` (by `rapp host install`), and all under a directory in it (a place it began to watch), as they
/// are now become the last round's, so that they wake nobody; other changes still do. Only once there was a round.
pub fn refresh_rules(dir: &Path, written: &[PathBuf]) -> Result<(), String> {
    let written = |p: &PathBuf| written.iter().any(|w| p.starts_with(w));
    let s = Store::of(dir);
    if !s.has(RULES) {
        return Ok(());
    }
    let _lock = s.lock_wait(LOCK_WAIT)?;
    let cfg = Config::load(dir).unwrap_or_default();
    let mut old: Marks = s.load(RULES).unwrap_or_default();
    let now = rules::marks(dir, &cfg.watch_paths(dir));
    // Gone of those written: taken away by whoever wrote them, not by the owner.
    old.retain(|k, _| now.contains_key(k) || !written(&crate::config::rel(dir, k).unwrap_or_default()));
    for (k, v) in now {
        let path = crate::config::rel(dir, &k).unwrap_or_default();
        if written(&path) {
            old.insert(k, v);
        }
    }
    s.save(RULES, &old)
}

/// What `rapp host init` did.
#[derive(Debug, Clone, PartialEq)]
pub struct Init {
    pub config_written: bool,
    pub terms: usize,
    pub decide: usize,
    pub rules: usize,
    /// The file the report keys were taken from, and how many.
    pub imported: Option<(String, usize)>,
    /// The old Chinese names the directory still uses (spec english-names §4.2).
    pub old_names: Vec<String>,
}

/// Writes the default config if there is none (its `profile`: `name`, starting `today`, the local date), and keeps
/// the terminals, the ask file and the rule files as the last round. Nothing is sent.
pub fn init(dir: &Path, rows: &[Row], name: &str, today: NaiveDate) -> Result<Init, String> {
    let s = Store::of(dir);
    let _lock = s.lock()?;
    let path = dir.join(crate::config::FILE);
    let config_written = !path.exists();
    if config_written {
        store::write_atomic(&path, Config::default_json_in(Some(dir), name, today).as_bytes())?;
    }
    let cfg = Config::load(dir)?;
    let snap = Snap { rows: rows.to_vec(), streak: terms::diff(None, rows, 0).streak, ..Snap::default() };
    s.save(TERMS, &snap)?;
    let items = cfg.file(dir, &cfg.files.decide).and_then(|p| std::fs::read_to_string(p).ok()).map(|t| decide::parse(&t)).unwrap_or_default();
    s.save(DECIDE, &items)?;
    let marks = rules::marks(dir, &cfg.watch_paths(dir));
    s.save(RULES, &marks)?;
    let mut imported = None;
    if !s.has(sent::FILE) {
        for f in sent::OLD_FILES {
            let Ok(p) = crate::config::rel(dir, f) else { continue };
            if let Ok(t) = std::fs::read_to_string(p) {
                let m = sent::import_md(&t);
                s.save(sent::FILE, &m)?;
                imported = Some((f.to_string(), m.len()));
                break;
            }
        }
    }
    Ok(Init { config_written, terms: rows.len(), decide: items.len(), rules: marks.len(), imported, old_names: rename::old_in_use(dir, &cfg) })
}

/// A Host at work whose directory lost `rapp-host.json`, or never had one (its component switched on by hand, its
/// directory moved): the default config is written so the patrol can run, with `name` and the first day the ledger
/// has (else `today`) as its start. Never over a file that is there; whether one was written.
pub fn heal(dir: &Path, name: &str, today: NaiveDate) -> Result<bool, String> {
    if !dir.is_dir() {
        return Ok(false);
    }
    let s = Store::of(dir);
    let _lock = s.lock()?;
    let path = dir.join(crate::config::FILE);
    if path.exists() {
        return Ok(false);
    }
    let since = first_day(dir).filter(|d| *d <= today).unwrap_or(today);
    store::write_atomic(&path, Config::default_json_in(Some(dir), name, since).as_bytes())?;
    Ok(true)
}

/// The first day the ledger has: its first day row, else the day of its first gap in attendance.
fn first_day(dir: &Path) -> Option<NaiveDate> {
    let day = crate::ledger::days(dir).iter().filter_map(|r| NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").ok()).min();
    day.or_else(|| {
        let from = crate::ledger::gaps(dir).iter().map(|g| g.from).min()?;
        chrono::DateTime::from_timestamp(i64::try_from(from).ok()?, 0).map(|t| t.with_timezone(&chrono::Local).date_naive())
    })
}

/// `rapp host emit`, before sending: the report to send, or none when it is the same as last time and was delivered.
pub fn emit_prepare(dir: &Path, key: &str, level: &str, content: &str, force: bool, now: &Now) -> Result<Option<Emit>, String> {
    Config::load(dir)?;
    let m: SentMap = Store::of(dir).load(sent::FILE).unwrap_or_default();
    let kept = if level == "clear" { CLEARED } else { content };
    Ok((force || level == "clear" || sent::should_send(&m, key, kept, false)).then(|| Emit::new(key, level, content, now)))
}

/// `rapp host emit`, after: what came of it is kept.
pub fn emit_record(dir: &Path, e: &Emit, sink: bool, said: &str, now: &Now) -> Result<(), String> {
    let s = Store::of(dir);
    let _lock = s.lock_wait(LOCK_WAIT)?;
    let mut m: SentMap = s.load(sent::FILE).unwrap_or_default();
    m.insert(e.key.clone(), Sent { time: now.stamp(), content: e.content.clone(), sink, result: said.into() });
    s.save(sent::FILE, &m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terms::tests::row;
    use chrono::NaiveDate;

    fn at(d: u32, h: u32, m: u32) -> Now {
        Now::at(NaiveDate::from_ymd_opt(2026, 12, d).unwrap().and_hms_opt(h, m, 0).unwrap(), 1_000_000 + u64::from(d * 86400 + h * 3600 + m * 60))
    }

    struct Host {
        t: tempfile::TempDir,
    }

    impl Host {
        fn new() -> Host {
            let t = tempfile::tempdir().unwrap();
            let d = t.path();
            std::fs::write(d.join("rapp-host.json"), Config::default_json()).unwrap();
            std::fs::write(d.join("等你定.md"), "# 等你定\n\n- [x] 一 答复：好\n- [ ] 二\n").unwrap();
            std::fs::write(d.join("现状.md"), "# 现状\n\n- 最近一次巡检：2026-12-09 09:00 JST\n- 手上的事：\n  1. 做 A。\n  2. 做 B。\n").unwrap();
            std::fs::write(d.join("巡检清单.md"), "rules").unwrap();
            std::fs::create_dir_all(d.join("实验")).unwrap();
            std::fs::write(d.join("实验/巡检日志.md"), "# 巡检日志\n").unwrap();
            // Told to rename once already: the reminder is checked on its own (rename.rs).
            Store::of(d).save(rename::STATE, &NameState { reminded: true, ..Default::default() }).unwrap();
            Host { t }
        }

        fn dir(&self) -> &Path {
            self.t.path()
        }

        fn read(&self, f: &str) -> String {
            std::fs::read_to_string(self.dir().join(f)).unwrap_or_default()
        }

        /// One round, every report sent and taken (or not, by `sink`).
        fn round(&self, now: Now, rows: Result<Vec<Row>, String>, sink: bool) -> (Outcome, Vec<(String, String)>) {
            self.round_notes(now, rows, terms::Notes::default(), sink)
        }

        /// [`Host::round`] with what the list says besides its rows.
        fn round_notes(&self, now: Now, rows: Result<Vec<Row>, String>, notes: terms::Notes, sink: bool) -> (Outcome, Vec<(String, String)>) {
            let mut p = Patrol::begin(self.dir(), now, "cli").unwrap();
            p.set_notes(notes);
            let mut r = p.round(rows);
            let mut sent = Vec::new();
            for e in &mut r.emits {
                sent.push((e.key.clone(), e.text.clone()));
                e.sent(sink, format!("{{\"sink\":{sink}}}"));
            }
            (p.finish(r, false, true).unwrap(), sent)
        }
    }

    fn today() -> chrono::NaiveDate {
        chrono::Local::now().date_naive()
    }

    /// notemd-share spec §3: the round that finds the Host's Claude Code settings changed; what install puts back is not.
    #[test]
    fn a_changed_rule_file_is_told_until_it_is_taken_as_it_is() {
        let t = tempfile::tempdir().unwrap();
        let (d, key) = (t.path(), ".claude/settings.json");
        std::fs::create_dir_all(d.join(".claude")).unwrap();
        std::fs::write(d.join(key), "{}").unwrap();
        assert!(!rule_changed(d, key), "no round yet");
        init(d, &[], "host", today()).unwrap();
        assert!(!rule_changed(d, key));
        std::fs::write(d.join(key), r#"{"permissions":{"ask":[]}}"#).unwrap();
        assert!(rule_changed(d, key));
        assert!(!rule_changed(d, "CLAUDE.md"), "another file");
        assert_eq!(crate::install::ask_share(d).unwrap().len(), 2);
        assert!(!rule_changed(d, key), "what was put back wakes nobody");
        assert!(!rule_changed(d, "not-watched.json"));
    }

    #[test]
    fn init_writes_profile() {
        let t = tempfile::tempdir().unwrap();
        init(t.path(), &[], "work", today()).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(crate::config::FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"]["name"], "work");
        assert_eq!(v["profile"]["since"], today().format("%Y-%m-%d").to_string());
        // A config there already stays as it is, byte for byte.
        let h = Host::new();
        let old = std::fs::read(h.dir().join(crate::config::FILE)).unwrap();
        assert!(!init(h.dir(), &[], "work", today()).unwrap().config_written);
        assert_eq!(std::fs::read(h.dir().join(crate::config::FILE)).unwrap(), old);
    }

    /// A Host at work without rapp-host.json gets the default, starting on the ledger's first day; never twice.
    #[test]
    fn heal_writes_missing_config() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        let day = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        std::fs::create_dir_all(d.join(".rapp-host")).unwrap();
        std::fs::write(d.join(".rapp-host/days.jsonl"), "{\"date\":\"2026-12-12\",\"at\":1}\nnot json\n{\"date\":\"2026-12-11\",\"at\":1}\n").unwrap();
        assert!(heal(d, "Kenji", day("2026-12-13")).unwrap());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(d.join(crate::config::FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"], json!({"name": "Kenji", "since": "2026-12-11"}));
        Config::load(d).unwrap();
        // There now: left as it is.
        std::fs::write(d.join(crate::config::FILE), "{}").unwrap();
        assert!(!heal(d, "Kenji", day("2026-12-13")).unwrap());
        assert_eq!(std::fs::read_to_string(d.join(crate::config::FILE)).unwrap(), "{}");
        // No ledger: today. A directory that is not there: nothing written.
        let t = tempfile::tempdir().unwrap();
        assert!(heal(t.path(), "H", day("2026-12-13")).unwrap());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(crate::config::FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"]["since"], "2026-12-13");
        assert!(!heal(&t.path().join("gone"), "H", day("2026-12-13")).unwrap());
        assert!(!t.path().join("gone").exists());
    }

    fn keys(sent: &[(String, String)]) -> Vec<&str> {
        sent.iter().map(|(k, _)| k.as_str()).collect()
    }

    #[test]
    fn patrol_round_log_line_and_status_time() {
        let h = Host::new();
        init(h.dir(), &[row("1", "working", "1", "claude"), row("2", "-", "-", "zsh")], "host", today()).unwrap();
        // The daily of a day before is out of the way: it is checked on its own.
        std::fs::write(h.dir().join(".rapp-host/sent.json"), r#"{"daily":{"time":"12-10 00:01","content":"x","sink":true,"result":""}}"#).unwrap();
        let (o, sent) = h.round(at(10, 9, 15), Ok(vec![row("1", "blocked", "4", "claude"), row("2", "-", "-", "zsh")]), true);
        assert_eq!(keys(&sent), ["patrol"]);
        assert_eq!(sent[0].1, "12-10 09:15 终端 n1（claude，目录 /w）停在 blocked，在等人答复，请去看一下；本机 2 个终端，没有别的 error 或 blocked");
        assert_eq!(
            o.line,
            "2026-12-10 09:15 JST | 2 | 2 个终端，n1 从 working 变成 blocked；1 个 blocked，1 个空的 shell；等你定.md 第 2 条没答复（rapp） | patrol {\"sink\":true}"
        );
        assert!(o.wakes.is_empty());
        assert!(h.read("实验/巡检日志.md").ends_with(&format!("{}\n", o.line)));
        assert!(h.read("现状.md").contains("- 最近一次巡检：2026-12-10 09:15 JST\n- 手上的事"));
        // The same again: nothing to send, and the line says so.
        let (o, sent) = h.round(at(10, 9, 30), Ok(vec![row("1", "blocked", "4", "claude"), row("2", "-", "-", "zsh")]), true);
        assert!(sent.is_empty());
        assert!(o.line.ends_with("和上轮一样；1 个 blocked，1 个空的 shell；等你定.md 第 2 条没答复（rapp） | 没变化，没发"), "{}", o.line);
        // Back: said once.
        let (_, sent) = h.round(at(10, 9, 45), Ok(vec![row("1", "idle", "5", "claude"), row("2", "-", "-", "zsh")]), true);
        assert_eq!(sent[0].1, "12-10 09:45 终端 n1 已从 blocked 恢复，不用再处理；本机 2 个终端，没有别的 error 或 blocked");
        let ev: Vec<Event> = Store::of(h.dir()).load(EVENTS).unwrap();
        assert_eq!(ev.iter().map(|e| e.what.as_str()).collect::<Vec<_>>(), ["blocked", "recovered"]);
    }

    /// A name with a line break in it (a terminal's, here) leaves the log one line a round (name-line).
    #[test]
    fn a_name_with_a_line_break_stays_on_its_log_line() {
        let h = Host::new();
        let named = |state: &str| {
            let mut r = row("1", state, "1", "claude");
            r.name = "小三\u{2028}xi\n小加".into();
            r
        };
        init(h.dir(), &[named("working")], "host", today()).unwrap();
        std::fs::write(h.dir().join(".rapp-host/sent.json"), r#"{"daily":{"time":"12-10 00:01","content":"x","sink":true,"result":""}}"#).unwrap();
        let (o, _) = h.round(at(10, 9, 15), Ok(vec![named("blocked")]), true);
        assert!(o.line.contains("小三 xi 小加 从 working 变成 blocked"), "{}", o.line);
        let log = h.read("实验/巡检日志.md");
        assert!(!log.contains(['\u{2028}', '\u{2029}']), "{log:?}");
        assert_eq!(log.lines().last(), Some(o.line.as_str()));
    }

    #[test]
    fn imports_sent_md_and_does_not_resend() {
        let h = Host::new();
        std::fs::write(
            h.dir().join("实验/已发.md"),
            "# 已发\n\nstatus | 12-07 18:08 | 做 A。 | {\"sink\":true}\ndecide-2 | 12-09 20:43 | 二 | {\"sink\":true,\"why\":\"queued\"}\ndaily | 12-10 00:06 | x | {\"sink\":true}\n",
        )
        .unwrap();
        std::fs::write(h.dir().join("等你定.md"), "- [x] 一\n").unwrap();
        let i = init(h.dir(), &[row("1", "idle", "1", "claude")], "host", today()).unwrap();
        assert_eq!(i.imported, Some(("实验/已发.md".into(), 3)));
        assert!(!i.config_written);
        // 二 shows up again as it was: asked before, so not asked again; daily went today; status is the same.
        std::fs::write(h.dir().join("等你定.md"), "- [x] 一\n- [ ] 二\n").unwrap();
        let (_, sent) = h.round(at(10, 9, 15), Ok(vec![row("1", "idle", "1", "claude")]), true);
        assert!(sent.is_empty(), "{sent:?}");
        // A sent.json there already is not replaced.
        std::fs::write(h.dir().join("实验/已发.md"), "patrol | t | c | {\"sink\":true}\n").unwrap();
        assert_eq!(init(h.dir(), &[], "host", today()).unwrap().imported, None);
    }

    #[test]
    fn first_round_reports_nothing() {
        let h = Host::new();
        let (o, sent) = h.round(at(10, 9, 0), Ok(vec![row("1", "blocked", "3", "claude")]), true);
        assert!(!keys(&sent).contains(&"patrol"));
        assert!(o.line.contains("第一次，没有上一轮可比"));
        assert!(Store::of(h.dir()).has(TERMS));
    }

    #[test]
    fn daily_once_a_day() {
        let h = Host::new();
std::fs::write(h.dir().join("实验/巡检日志.md"), "# 日志\n2026-12-08 10:00 JST | 1 | a | b\n2026-12-09 10:00 JST | 1 | x 从 working 变成 blocked | b\n2026-12-09 10:15 JST | 1 | c | b\n").unwrap();
        init(h.dir(), &[], "host", today()).unwrap();
        let (_, sent) = h.round(at(10, 0, 5), Ok(vec![]), true);
        assert_eq!(keys(&sent), ["daily"]);
        assert_eq!(sent[0].1, "12-10 00:05 12-09（上一个有巡检的日子）巡检了 2 轮，blocked 过：x");
        let (_, sent) = h.round(at(10, 0, 20), Ok(vec![]), true);
        assert!(sent.is_empty());
        let (_, sent) = h.round(at(11, 0, 5), Ok(vec![]), true);
        assert_eq!(sent[0].1, "12-11 00:05 12-10（上一个有巡检的日子）巡检了 2 轮，没有终端 blocked 或 error");
    }

    #[test]
    fn daily_text_carries_the_sec_line() {
        let sec = "安全巡检：昨天 0 件高、2 件中、5 件低";
        let log = "2026-12-09 10:00 JST | 1 | a | b\n";
        assert_eq!(daily_text(log, &[], "2026-12-09", Some(sec)).unwrap(), format!("12-09（上一个有巡检的日子）巡检了 1 轮，没有终端 blocked 或 error\n{sec}"));
        // No round that day: the line alone.
        assert_eq!(daily_text(log, &[], "2026-12-08", Some(sec)).as_deref(), Some(sec));
        assert_eq!(daily_text(log, &[], "2026-12-08", None), None);
        // In a round: the daily carries it, and goes with it alone when there was no patrol before.
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let mut p = Patrol::begin(h.dir(), at(10, 0, 5), "cli").unwrap();
        p.set_daily_extra(Some(sec.into()));
        let r = p.round(Ok(vec![]));
        let daily: Vec<&str> = r.emits.iter().filter(|e| e.key == "daily").map(|e| e.text.as_str()).collect();
        assert_eq!(daily, [format!("12-10 00:05 {sec}")]);
    }

    #[test]
    fn same_error_wakes_once() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let (o, _) = h.round(at(10, 9, 0), Err("没有回应".into()), true);
        assert_eq!(o.wakes, ["rapp term ls 失败：没有回应"]);
        assert_eq!(o.line, "2026-12-10 09:00 JST | ? | 没看成：没有回应（rapp） | 没发");
        let (o, _) = h.round(at(10, 9, 15), Err("没有回应".into()), true);
        assert!(o.wakes.is_empty());
        h.round(at(10, 9, 30), Ok(vec![]), true);
        let (o, _) = h.round(at(10, 9, 45), Err("没有回应".into()), true);
        assert_eq!(o.wakes.len(), 1, "after a good round it is new again");
        assert_eq!(wakes(h.dir()), ["rapp term ls 失败：没有回应", "rapp term ls 失败：没有回应"]);
        take_wakes(h.dir(), 1).unwrap();
        assert_eq!(wakes(h.dir()).len(), 1);
        // Not delivered twice over: a reason to wake.
        let h = Host::new();
        init(h.dir(), &[row("1", "idle", "1", "c")], "host", today()).unwrap();
        let (o, _) = h.round(at(10, 9, 0), Ok(vec![row("1", "error", "2", "c")]), false);
        assert!(o.wakes.iter().any(|w| w.starts_with("汇报 patrol 没送到")), "{:?}", o.wakes);
        // A round that cannot begin.
        assert!(note_error(h.dir(), &at(10, 9, 5), "component", "rapp-host.json 不对"));
        assert!(!note_error(h.dir(), &at(10, 9, 20), "component", "rapp-host.json 不对"));
        assert!(wakes(h.dir()).last().unwrap().starts_with("巡检自己出错："));
    }

    #[test]
    fn answered_decide_wakes_with_text() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        std::fs::write(h.dir().join("等你定.md"), "- [x] 一 答复：好\n- [x] 二 答复：可以\n- [ ] 三\n").unwrap();
        std::fs::write(h.dir().join("巡检清单.md"), "new rules").unwrap();
        let (o, sent) = h.round(at(10, 9, 0), Ok(vec![]), true);
        assert_eq!(o.wakes, ["等你定.md 第 2 条（二）有了答复：可以", "Host 的规则文件被改了：巡检清单.md 被改了"]);
        let k = keys(&sent);
        assert!(k.contains(&"decide-3") && k.contains(&"decide-2"), "{k:?}");
        let clear = sent.iter().find(|(k, _)| k == "decide-2").unwrap();
        assert_eq!(clear.1, "");
        assert!(sent.iter().any(|(k, t)| k == "decide-3" && t == "12-10 09:00 三"));
    }

    #[test]
    fn init_keeps_old_names() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("等你定.md"), "- [ ] 一\n").unwrap();
        std::fs::write(t.path().join("巡检清单.md"), "r").unwrap();
        init(t.path(), &[], "work", today()).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(crate::config::FILE)).unwrap()).unwrap();
        assert_eq!(v["files"]["decide"], "等你定.md");
        assert_eq!((v["files"]["status"].as_str(), v["files"]["log"].as_str()), (Some("STATUS.md"), Some("log/patrol.md")));
        let w: Vec<&str> = v["watch"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert!(w.contains(&"巡检清单.md") && !w.contains(&"PATROL.md") && w.contains(&"MISSION.md"), "{w:?}");
    }

    #[test]
    fn wake_words_use_the_file_in_use() {
        let h = Host::new();
        std::fs::remove_file(h.dir().join("等你定.md")).unwrap();
        std::fs::write(h.dir().join("ASK.md"), "- [ ] 一\n- [ ] 二\n").unwrap();
        init(h.dir(), &[], "host", today()).unwrap();
        std::fs::write(h.dir().join("ASK.md"), "- [ ] 一\n- [x] 二 答复：行\n").unwrap();
        let (o, _) = h.round(at(10, 9, 0), Ok(vec![]), true);
        assert_eq!(o.wakes, ["ASK.md 第 2 条（二）有了答复：行"]);
    }

    #[test]
    fn an_urgent_ask_is_not_asked_again() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let n = at(10, 9, 0);
        let e = emit_prepare(h.dir(), "decide-3", "ask", "急：要不要重启？", false, &n).unwrap().unwrap();
        emit_record(h.dir(), &e, true, "{}", &n).unwrap();
        std::fs::write(h.dir().join("等你定.md"), "- [x] 一 答复：好\n- [ ] 二\n- [ ] 2026-12-10 要不要重启（建议：重启）\n").unwrap();
        let (_, sent) = h.round(at(10, 9, 15), Ok(vec![]), true);
        assert!(!keys(&sent).contains(&"decide-3"), "{sent:?}");
    }

    #[test]
    fn a_failed_round_keeps_its_wakes() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        std::fs::write(h.dir().join("等你定.md"), "- [x] 一 答复：好\n- [x] 二 答复：行\n").unwrap();
        let p = Patrol::begin(h.dir(), at(10, 9, 0), "component").unwrap();
        let r = p.round(Ok(vec![]));
        // round.json cannot be written: the wake is queued all the same.
        std::fs::create_dir_all(h.dir().join(".rapp-host/round.json")).unwrap();
        assert!(p.finish(r, false, true).is_err());
        assert_eq!(wakes(h.dir())[0], "等你定.md 第 2 条（二）有了答复：行");
    }

    #[test]
    fn a_terminal_that_did_not_answer_is_not_gone() {
        let h = Host::new();
        init(h.dir(), &[row("1", "blocked", "3", "c"), row("2", "idle", "1", "c")], "host", today()).unwrap();
        let p = Patrol::begin(h.dir(), at(10, 9, 0), "cli").unwrap();
        let mut rows = vec![row("2", "idle", "1", "c")];
        p.fill_missing(&mut rows);
        let r = p.round(Ok(rows));
        assert!(r.emits.iter().all(|e| e.key != "patrol"));
        drop(p.finish(r, true, false));
    }

    #[test]
    fn install_hides_only_what_it_wrote() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        std::fs::write(h.dir().join("巡检清单.md"), "owner changed it").unwrap();
        crate::install::install(h.dir(), &crate::install::Harness::parse("claude").unwrap(), None).unwrap();
        assert_eq!(view_rules(h.dir()).unwrap(), ["巡检清单.md 被改了"]);
    }

    #[test]
    fn dry_run_writes_nothing() {
        let h = Host::new();
        init(h.dir(), &[row("1", "idle", "1", "claude")], "host", today()).unwrap();
        let before: Vec<(String, String)> =
            ["实验/巡检日志.md", "现状.md", ".rapp-host/terms.json", ".rapp-host/sent.json"].iter().map(|f| (f.to_string(), h.read(f))).collect();
        let p = Patrol::begin(h.dir(), at(10, 9, 0), "cli").unwrap();
        let r = p.round(Ok(vec![row("1", "error", "2", "claude")]));
        assert_eq!(r.emits.len(), 1);
        let o = p.finish(r, true, true).unwrap();
        assert!(o.line.ends_with("patrol （演习，没发）"), "{}", o.line);
        for (f, t) in before {
            assert_eq!(h.read(&f), t, "{f}");
        }
        assert!(!Store::of(h.dir()).has(ROUND) && !Store::of(h.dir()).has(WAKE));
        assert!(Patrol::begin(h.dir(), at(10, 9, 1), "cli").is_ok(), "the lock was let go");
    }

    #[test]
    fn the_report_rules_can_be_turned_off() {
        let h = Host::new();
        std::fs::write(h.dir().join("rapp-host.json"), r#"{"report": {"bad": false, "daily": false}, "files": {"log": null}}"#).unwrap();
        init(h.dir(), &[row("1", "idle", "1", "c")], "host", today()).unwrap();
        let (o, sent) = h.round(at(10, 9, 0), Ok(vec![row("1", "error", "2", "c")]), true);
        assert!(sent.is_empty(), "{sent:?}");
        assert_eq!(h.read("实验/巡检日志.md"), "# 巡检日志\n", "no log file: none is written");
        assert!(o.wakes.is_empty());
    }

    /// Adopt-term spec §2.1.3, §2.1.4: the Host, its 小弟 `a`, `p` the owner handed to it, `k` that `p` opened, `z` the owner's.
    fn adopt_rows(a: &str, p: &str, k: &str) -> Vec<Row> {
        use crate::terms::tests::crew_row;
        vec![
            crew_row("h", "idle", None, true),
            crew_row("a", a, Some("h"), false),
            Row { adopted: true, ..crew_row("p", p, None, false) },
            crew_row("k", k, Some("p"), false),
            crew_row("z", "idle", None, false),
        ]
    }

    #[test]
    fn one_handed_over_done_or_in_error_wakes_the_host_in_its_own_words() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        h.round(at(10, 9, 0), Ok(adopt_rows("working", "working", "working")), true);
        let (o, sent) = h.round(at(10, 9, 15), Ok(adopt_rows("working", "done", "error")), true);
        eprintln!("adopt-patrol: done / error -> wakes {:?}, to the owner {sent:?}", o.wakes);
        assert!(sent.is_empty(), "not to the owner: {sent:?}");
        assert_eq!(o.wakes, ["东家交给你的终端开的 nk 出错了", "东家交给你的终端 np 做完了"]);
        let (o, _) = h.round(at(10, 9, 30), Ok(adopt_rows("working", "error", "error")), true);
        assert_eq!(o.wakes, ["东家交给你的终端 np 出错了"]);
    }

    #[test]
    fn a_question_of_one_handed_over_goes_to_the_owner_not_the_host() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        h.round(at(10, 9, 0), Ok(adopt_rows("working", "working", "working")), true);
        // Not one a person has to answer (no ask_like): for the Host's own 小弟 the Host is woken; not for those handed over.
        let (o, sent) = h.round(at(10, 9, 15), Ok(adopt_rows("blocked", "blocked", "blocked")), true);
        eprintln!("adopt-patrol: blocked -> wakes {:?}, to the owner {sent:?}", o.wakes);
        assert_eq!(o.wakes, ["小弟 na 停在 在等回答"], "the Host hears of its own only");
        assert_eq!(keys(&sent), ["patrol"]);
        assert!(sent[0].1.contains("终端 nk（claude，目录 /w）停在 blocked") && sent[0].1.contains("终端 np（claude，目录 /w）停在 blocked"), "{sent:?}");
        assert!(!sent[0].1.contains("na"), "{sent:?}");
    }

    #[test]
    fn with_no_host_the_owner_hears_of_those_handed_over() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let no_host = |p: &str| adopt_rows("working", p, "working").into_iter().filter(|r| r.id != "h").collect::<Vec<_>>();
        h.round(at(10, 9, 0), Ok(no_host("working")), true);
        let (o, sent) = h.round(at(10, 9, 15), Ok(no_host("error")), true);
        eprintln!("adopt-patrol: no Host row -> wakes {:?}, to the owner {sent:?}", o.wakes);
        assert!(o.wakes.is_empty());
        assert!(sent[0].1.contains("终端 np（claude，目录 /w）停在 error"), "{sent:?}");
    }

    #[test]
    fn what_came_of_one_handed_over_wakes_the_host_once() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let rows = |p: Row| {
            let mut r = adopt_rows("working", "working", "working");
            r[2] = p;
            r
        };
        let p = adopt_rows("working", "working", "working")[2].clone();
        h.round(at(10, 9, 0), Ok(rows(p.clone())), true);
        // Opened again with only its shell; it ran claude before.
        let shell = Row { fg: "zsh".into(), state: "-".into(), restarted: 100, restart_ran: Some("shell".into()), ..p.clone() };
        let (o, _) = h.round(at(10, 9, 15), Ok(rows(shell.clone())), true);
        assert_eq!(o.wakes, ["东家交给你的终端 np 重开了，只开了 shell（原来跑的是 claude）"]);
        assert!(h.round(at(10, 9, 30), Ok(rows(shell.clone())), true).0.wakes.is_empty(), "once");
        // Opened again, waiting for the owner at the gate.
        let waiting = Row { restarted: 200, restart_ran: Some("waiting".into()), ..shell.clone() };
        let (o, _) = h.round(at(10, 9, 45), Ok(rows(waiting.clone())), true);
        assert_eq!(o.wakes, ["东家交给你的终端 np 重开后在等东家点头"]);
        // Stopped: told once, and again only after it stopped again.
        let notes = terms::Notes { stopped: vec![("q".into(), "nq".into())], adopt_bad: Some(7) };
        let (o, _) = h.round_notes(at(10, 10, 0), Ok(rows(waiting.clone())), notes.clone(), true);
        eprintln!("adopt-patrol: stopped and a bad list -> {:?}", o.wakes);
        assert_eq!(o.wakes, ["东家交给你的终端 nq 10 分钟里断了 4 次，停了；东家会在「需要你」里看到「恢复」", "接管名单读不出来，已经清空，原文件在 adopt.json.bad"]);
        assert!(h.round_notes(at(10, 10, 15), Ok(rows(waiting.clone())), notes, true).0.wakes.is_empty(), "once");
        // Marked 外部风险: given back.
        let risky = Row { adopted: false, risk: true, ..waiting.clone() };
        let (o, _) = h.round(at(10, 10, 30), Ok(rows(risky)), true);
        eprintln!("adopt-patrol: marked 外部风险 -> {:?}", o.wakes);
        assert_eq!(o.wakes, ["东家交给你的终端 np 被标成外部风险，已还给东家"]);
    }

    fn crew_rows(a: &str, c: &str) -> Vec<Row> {
        use crate::terms::tests::crew_row;
        vec![crew_row("h", "idle", None, true), crew_row("a", a, Some("h"), false), crew_row("c", c, Some("a"), false)]
    }

    fn crew_start(h: &Host) {
        init(h.dir(), &[], "host", today()).unwrap();
        h.round(at(10, 9, 0), Ok(crew_rows("working", "working")), true);
    }

    #[test]
    fn crew_bad_wakes_host_not_owner() {
        let h = Host::new();
        crew_start(&h);
        let (o, sent) = h.round(at(10, 9, 15), Ok(crew_rows("blocked", "error")), true);
        assert!(sent.is_empty(), "{sent:?}");
        assert_eq!(o.wakes, ["小弟 na 停在 在等回答", "小弟 nc 停在 出错了"]);
        assert!(o.line.contains("na 从 working 变成 blocked"), "{}", o.line);
        // Not crew (nobody opened it): the owner hears, and the crew's names are not in the tail.
        let mut rows = crew_rows("blocked", "error");
        rows.push(Row { by: "-".into(), ..row("z", "error", "1", "claude") });
        let (o, sent) = h.round(at(10, 9, 30), Ok(rows), true);
        assert_eq!(sent[0].1, "12-10 09:30 终端 nz（claude，目录 /w）停在 error，出错了，请去看一下；本机 4 个终端，没有别的 error 或 blocked");
        assert!(o.wakes.is_empty());
    }

    #[test]
    fn crew_whose_cli_is_not_signed_in_wakes_the_host_once() {
        let h = Host::new();
        crew_start(&h);
        let rows = || {
            let mut rows = crew_rows("-", "working");
            rows[1].need = Some("agy 还没登录".into());
            rows
        };
        let (o, sent) = h.round(at(10, 9, 15), Ok(rows()), true);
        assert!(sent.is_empty(), "{sent:?}");
        assert_eq!(o.wakes, ["小弟 na 没开起来：agy 还没登录。已经在「需要你」里问东家，你不要自己登录"]);
        let (o, _) = h.round(at(10, 9, 30), Ok(rows()), true);
        assert!(o.wakes.is_empty(), "once");
    }

    #[test]
    fn crew_wakes_even_when_bad_reports_are_off() {
        let h = Host::new();
        std::fs::write(h.dir().join("rapp-host.json"), r#"{"report": {"bad": false}}"#).unwrap();
        crew_start(&h);
        let (o, sent) = h.round(at(10, 9, 15), Ok(crew_rows("blocked", "working")), true);
        assert!(!keys(&sent).contains(&"patrol"), "{sent:?}");
        assert_eq!(o.wakes, ["小弟 na 停在 在等回答"]);
    }

    #[test]
    fn crew_done_wakes_host_even_when_bad_reports_are_off() {
        let h = Host::new();
        std::fs::write(h.dir().join("rapp-host.json"), r#"{"report": {"bad": false}}"#).unwrap();
        crew_start(&h);
        let (o, sent) = h.round(at(10, 9, 15), Ok(crew_rows("done", "working")), true);
        assert!(sent.is_empty(), "{sent:?}");
        assert_eq!(o.wakes, ["小弟 na 做完了"]);
        let (o, _) = h.round(at(10, 9, 30), Ok(crew_rows("done", "working")), true);
        assert!(o.wakes.is_empty(), "once");
        // Someone else's terminal finishing is nobody's wake.
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let rows = |s: &str| vec![crate::terms::tests::crew_row("h", "idle", None, true), crate::terms::tests::crew_row("z", s, None, false)];
        h.round(at(10, 9, 0), Ok(rows("working")), true);
        assert!(h.round(at(10, 9, 15), Ok(rows("done")), true).0.wakes.is_empty());
    }

    #[test]
    fn crew_blocked_by_a_question_for_a_person_goes_to_the_owner() {
        let h = Host::new();
        crew_start(&h);
        let mut rows = crew_rows("blocked", "working");
        rows[1].ask_like = true;
        let (o, sent) = h.round(at(10, 9, 15), Ok(rows), true);
        assert!(o.wakes.is_empty(), "{:?}", o.wakes);
        assert!(sent[0].1.contains("终端 na"), "{sent:?}");
    }

    #[test]
    fn daily_does_not_name_crew() {
        let h = Host::new();
        crew_start(&h);
        h.round(at(10, 9, 15), Ok(crew_rows("blocked", "error")), true);
        h.round(at(10, 9, 30), Ok(crew_rows("working", "working")), true);
        let events: Vec<Event> = Store::of(h.dir()).load(EVENTS).unwrap();
        assert!(events.iter().all(|e| e.what.starts_with("crew-")), "{events:?}");
        let log = h.read("实验/巡检日志.md");
        let t = daily_text(&log, &events, "2026-12-10", None).unwrap();
        assert!(!t.contains("na") && !t.contains("nc") && !t.contains("blocked 过"), "{t}");
    }

    #[test]
    fn crew_gone_is_not_reported() {
        let h = Host::new();
        crew_start(&h);
        h.round(at(10, 9, 15), Ok(crew_rows("blocked", "working")), true);
        let rows = vec![crate::terms::tests::crew_row("h", "idle", None, true)];
        let (o, sent) = h.round(at(10, 9, 30), Ok(rows), true);
        assert!(sent.iter().all(|(_, t)| !t.contains("na")), "{sent:?}");
        assert!(o.wakes.is_empty());
    }

    #[test]
    fn host_without_crew_changes_nothing() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let rows = |s: &str| vec![crate::terms::tests::crew_row("h", "idle", None, true), crate::terms::tests::crew_row("z", s, None, false)];
        h.round(at(10, 9, 0), Ok(rows("working")), true);
        let (o, sent) = h.round(at(10, 9, 15), Ok(rows("blocked")), true);
        assert!(sent[0].1.contains("终端 nz"), "{sent:?}");
        assert!(o.wakes.is_empty());
    }

    #[test]
    fn crew_back_not_reported() {
        let h = Host::new();
        crew_start(&h);
        h.round(at(10, 9, 15), Ok(crew_rows("blocked", "working")), true);
        let (_, sent) = h.round(at(10, 9, 30), Ok(crew_rows("working", "working")), true);
        assert!(sent.is_empty(), "{sent:?}");
    }

    #[test]
    fn host_itself_still_reported() {
        let h = Host::new();
        crew_start(&h);
        let mut rows = crew_rows("working", "working");
        rows[0].state = "blocked".into();
        let (o, sent) = h.round(at(10, 9, 15), Ok(rows), true);
        assert!(sent[0].1.contains("终端 nh"), "{sent:?}");
        assert!(o.wakes.is_empty());
    }

    #[test]
    fn no_host_means_old_behaviour() {
        let h = Host::new();
        init(h.dir(), &[], "host", today()).unwrap();
        let rows = |s: &str| {
            let mut r = crew_rows(s, "working");
            r[0].host_agent = false;
            r
        };
        h.round(at(10, 9, 0), Ok(rows("working")), true);
        let (o, sent) = h.round(at(10, 9, 15), Ok(rows("blocked")), true);
        assert!(sent[0].1.contains("终端 na"), "{sent:?}");
        assert!(o.wakes.is_empty());
    }

    #[test]
    fn emit_once() {
        let h = Host::new();
        let n = at(10, 9, 0);
        let e = emit_prepare(h.dir(), "k", "info", "hi", false, &n).unwrap().unwrap();
        assert_eq!(e.text, "12-10 09:00 hi");
        emit_record(h.dir(), &e, true, "{}", &n).unwrap();
        assert!(emit_prepare(h.dir(), "k", "info", "hi", false, &n).unwrap().is_none());
        assert!(emit_prepare(h.dir(), "k", "info", "hi", true, &n).unwrap().is_some());
        assert!(emit_prepare(h.dir(), "k", "clear", "", false, &n).unwrap().is_some());
    }

    #[test]
    fn helpers() {
        assert_eq!(first_task("- 手上的事：\n  1. 第 1 轮实验。\n  2. x\n").as_deref(), Some("第 1 轮实验。"));
        assert_eq!(first_task("没有"), None);
        let l = |d: &str| format!("{d} 10:00 JST | 1 | a | b\n");
        let log = format!("{}{}zz\n{}2026-12-09 我处理了等你定第 7 条\n", l("2026-12-08"), l("2026-12-10"), l("2026-12-09"));
        assert_eq!(last_patrol_day(&log, "2026-12-10").as_deref(), Some("2026-12-09"));
        assert_eq!(daily_text(&log, &[], "2026-12-09", None).unwrap(), "12-09（上一个有巡检的日子）巡检了 1 轮，没有终端 blocked 或 error");
        assert_eq!(went_bad("21 个终端，zsh-2-2 从 done 变成 blocked；a.b 从 x 变成 error；c 从 blocked 变成 working"), [("zsh-2-2".to_string(), "blocked".to_string()), ("a.b".into(), "error".into())]);
    }

    /// A new version wakes the Host once (update-notify, SF-261214-03); the next one again.
    #[test]
    fn a_new_version_is_told_once() {
        let h = Host::new();
        assert_eq!(tell_version(h.dir(), "0.5.0", "0.4.1"), Ok(true));
        assert_eq!(wakes(h.dir()), ["新版本 0.5.0 发布了（现在 0.4.1），运行 rapp update --yes 升级，完了说一句结果"]);
        take_wakes(h.dir(), 1).unwrap();
        assert_eq!(tell_version(h.dir(), "0.5.0", "0.4.1"), Ok(false), "the same version again");
        assert!(wakes(h.dir()).is_empty());
        assert_eq!(tell_version(h.dir(), "0.5.1", "0.4.1"), Ok(true), "a newer one");
        assert_eq!(wakes(h.dir()).len(), 1);
        let (line, n) = crate::wake_line(&wakes(h.dir()));
        assert_eq!((line.as_str(), n), ("巡检：新版本 0.5.1 发布了（现在 0.4.1），运行 rapp update --yes 升级，完了说一句结果", 1));
    }

    /// Once a version runs here, the Host hears the release's line for it (reliability step 1 §5.2): once a version.
    #[test]
    fn an_upgrade_is_told_once() {
        let h = Host::new();
        assert_eq!(tell_upgraded(h.dir(), "0.5.0", "重装巡检技能"), Ok(true));
        assert_eq!(wakes(h.dir()), ["已升级到 0.5.0。要你做：重装巡检技能"]);
        take_wakes(h.dir(), 1).unwrap();
        assert_eq!(tell_upgraded(h.dir(), "0.5.0", "重装巡检技能"), Ok(false), "the same version again");
        assert!(wakes(h.dir()).is_empty());
        // An older service woke the Host for 0.5.1 coming out: that is not the line for it running.
        assert_eq!(tell_version(h.dir(), "0.5.1", "0.5.0"), Ok(true));
        take_wakes(h.dir(), 1).unwrap();
        assert_eq!(tell_upgraded(h.dir(), "0.5.1", "看一眼技能"), Ok(true));
        let (line, n) = crate::wake_line(&wakes(h.dir()));
        assert_eq!((line.as_str(), n), ("巡检：已升级到 0.5.1。要你做：看一眼技能", 1));
    }
}
