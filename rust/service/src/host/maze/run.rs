//! The maze carried out (plan Task 8): once a minute the Host component asks `Maze::tick`, which runs `decide` and says
//! what to do — a line to the Host, an Esc, a save. What the maze did is kept in `<Host dir>/.rapp-host/maze.json`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::decide::{decide, start_line, up_line, Awake, Inputs, MazeState, Phase, Reason, Roles, Step};
use super::{MazeRules, WRAP_UP};
use crate::ai_usage::budget::{budget_of, Budget};
use crate::state::State;

/// How long the look at this device's terminals waits for rapp-term, and each read of the center service.
const TOLD_WAIT: Duration = Duration::from_secs(5);
const DOC_WAIT: Duration = Duration::from_secs(5);

/// A document of the center service, given up after `DOC_WAIT`.
async fn doc(state: &Arc<State>, name: &str) -> Result<(u64, Value), &'static str> {
    tokio::time::timeout(DOC_WAIT, crate::center_doc::get_doc(state, name)).await.map_err(|_| "timeout")?
}

/// Owner activity before this hour is the night before's last (Task 8).
const NIGHT_HOUR: u32 = 5;
/// How many days of the owner's first and last activity are kept (Task 9 looks at 14).
const DAYS_KEPT: i64 = 21;

/// `maze.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MazeFile {
    pub v: u32,
    #[serde(default)]
    pub state: MazeState,
    /// The stretches in the maze in this share (noon to noon), unix seconds; the one under way is not in yet.
    #[serde(default)]
    pub spans: Vec<(u64, u64)>,
    /// The start of the share `spans` belong to.
    #[serde(default)]
    pub window_from: u64,
    /// When the Host was told to come back online, while its 2 minutes to wrap up run.
    #[serde(default)]
    pub up_at: Option<u64>,
    /// Whether an Esc may follow `up_at`: not when new work woke it (the Host is at that work then).
    #[serde(default)]
    pub esc_ok: bool,
    /// Day → the owner's first and last activity that day ("HH:MM"); after midnight and before 05:00 counts for the day
    /// before.
    #[serde(default)]
    pub days: BTreeMap<String, (String, String)>,
    /// The Monday the dream window was last adapted (Task 9).
    #[serde(default)]
    pub adapted_on: Option<String>,
}

impl MazeFile {
    /// The stretches in the maze of the share that began at `from`, the one under way up to `now`; none of an older
    /// share.
    pub fn spans_at(&self, from: u64, now: u64) -> Vec<(u64, u64)> {
        let mut s = if self.window_from == from { self.spans.clone() } else { vec![] };
        if let Phase::In { since, .. } = self.state.phase {
            s.push((since.max(from), now));
        }
        s
    }
}

impl Default for MazeFile {
    fn default() -> MazeFile {
        MazeFile {
            v: 1,
            state: MazeState::default(),
            spans: vec![],
            window_from: 0,
            up_at: None,
            esc_ok: false,
            days: BTreeMap::new(),
            adapted_on: None,
        }
    }
}

/// The Host's own terminal as the wrap-up needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct HostTerm {
    pub id: String,
    /// Since when it is at work, while it is.
    pub working_since: Option<u64>,
    /// Its program is Claude Code: only that one gets an Esc (Host decision 11).
    pub claude: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// A line to the Host: `maze` to go in, `maze-up` to come back; `log` is what the log says of it (never the words).
    Line { key: &'static str, text: String, log: Value },
    /// Esc to this terminal.
    Esc(String),
    /// Still at it after the wrap-up, and not one to get an Esc: only logged.
    Late,
    /// `maze.json` changed.
    Save,
}

pub struct Maze {
    pub file: MazeFile,
    minute: Option<u64>,
}

impl Maze {
    /// The maze of the Host in `dir`; a file that is not there or not readable is a fresh start, standing by.
    pub fn load(dir: &Path) -> Maze {
        let file = std::fs::read(Maze::path_of(dir)).ok().and_then(|b| serde_json::from_slice::<MazeFile>(&b).ok()).unwrap_or_default();
        Maze { file, minute: None }
    }

    /// Where the maze of the Host in `dir` is kept.
    pub fn path_of(dir: &Path) -> PathBuf {
        dir.join(".rapp-host").join("maze.json")
    }

    /// Whether a new minute began since the last call (the component looks more often).
    pub fn due(&mut self, now: u64) -> bool {
        let m = now / 60;
        let due = self.minute != Some(m);
        self.minute = Some(m);
        due
    }

    /// A new share began at `from`: what the last one used is forgotten. Whether it did.
    pub fn roll(&mut self, from: u64) -> bool {
        if self.file.window_from == from {
            return false;
        }
        self.file.window_from = from;
        self.file.spans.clear();
        true
    }

    /// The stretches in the maze of this share, the one under way up to `now`.
    pub fn spans_now(&self, now: u64) -> Vec<(u64, u64)> {
        self.file.spans_at(self.file.window_from, now)
    }

    /// Whether the maze is under way (the Host's work is the maze then, not new work).
    pub fn inside(&self) -> bool {
        matches!(self.file.state.phase, Phase::In { .. })
    }

    /// Notes the owner's activity at local time `t` in `days`. Whether that changed it.
    pub fn note_owner(&mut self, t: NaiveDateTime) -> bool {
        let day = match t.hour() < NIGHT_HOUR {
            true => t.date().pred_opt().unwrap_or(t.date()),
            false => t.date(),
        };
        let hm = t.format("%H:%M").to_string();
        let key = day.format("%Y-%m-%d").to_string();
        let before = self.file.days.get(&key).cloned();
        let next = match &before {
            None => (hm.clone(), hm),
            Some((first, last)) => {
                let first = if night_order(&hm) < night_order(first) { hm.clone() } else { first.clone() };
                let last = if night_order(&hm) > night_order(last) { hm } else { last.clone() };
                (first, last)
            }
        };
        let floor = (day - chrono::Duration::days(DAYS_KEPT)).format("%Y-%m-%d").to_string();
        self.file.days.retain(|k, _| *k > floor);
        let changed = before.as_ref() != Some(&next);
        self.file.days.insert(key, next);
        changed
    }

    /// This minute's step: what to do.
    pub fn tick(&mut self, i: &Inputs, host: Option<&HostTerm>) -> Vec<Out> {
        let mut out = vec![];
        let was = self.file.state.phase.clone();
        let (s, step) = decide(&self.file.state, i);
        let changed = s != self.file.state;
        self.file.state = s;
        match step {
            Step::Stay => {}
            Step::Start { kind, minutes, tokens } => {
                let Some(roles) = i.roles else { return out };
                let log = json!({"kind": phase_word(&Phase::In { kind, since: 0 }), "minutes": minutes});
                out.push(Out::Line { key: "maze", text: start_line(kind, minutes, tokens, roles), log });
            }
            Step::Up { reason, notes } => {
                if let Phase::In { since, .. } = was {
                    self.file.spans.push((since.max(self.file.window_from), i.now));
                }
                self.file.up_at = Some(i.now);
                self.file.esc_ok = reason != Reason::NewWork;
                let log = json!({"reason": reason_code(&reason), "notes": notes});
                out.push(Out::Line { key: "maze-up", text: up_line(&reason, notes), log });
            }
        }
        let mut saved = changed || !out.is_empty();
        if let Some(t) = self.file.up_at.filter(|t| i.now >= t + WRAP_UP) {
            // Still at the work it was at when told (it began before the line): the maze.
            if let Some(h) = host.filter(|h| h.working_since.is_some_and(|s| s <= t)) {
                out.push(match h.claude && self.file.esc_ok {
                    true => Out::Esc(h.id.clone()),
                    false => Out::Late,
                });
            }
            self.file.up_at = None;
            saved = true;
        }
        if saved {
            out.push(Out::Save);
        }
        out
    }
}

/// Writes `file` as the maze of the Host in `dir` (off the component's thread).
pub fn save_file(dir: &Path, file: &MazeFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(file).map_err(|e| e.to_string())?;
    rapp_patrol::store::write_atomic(&Maze::path_of(dir), &bytes)
}

/// "HH:MM" ordered from 05:00 on: what comes after midnight sorts after the evening.
fn night_order(hm: &str) -> u32 {
    let t = NaiveTime::parse_from_str(hm, "%H:%M").unwrap_or(NaiveTime::MIN);
    let m = t.hour() * 60 + t.minute();
    if t.hour() < NIGHT_HOUR { m + 24 * 60 } else { m }
}

/// The days as Task 9 reads them: date → (first, last), or none for a row that does not read.
pub fn days_of(file: &MazeFile) -> BTreeMap<NaiveDate, (NaiveTime, NaiveTime)> {
    let t = |s: &str| NaiveTime::parse_from_str(s, "%H:%M").ok();
    file.days
        .iter()
        .filter_map(|(d, (a, b))| Some((NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?, (t(a)?, t(b)?))))
        .collect()
}

/// What `host_get` shows of the phase.
pub fn phase_word(p: &Phase) -> &'static str {
    match p {
        Phase::Standby => "standby",
        Phase::In { kind: super::decide::Kind::Nap, .. } => "nap",
        Phase::In { kind: super::decide::Kind::Dream, .. } => "dream",
    }
}

/// The reason a log line gives for coming back online.
pub fn reason_code(r: &Reason) -> &'static str {
    match r {
        Reason::NewWork => "new_work",
        Reason::OwnerUp => "owner_up",
        Reason::OwnerGlance => "owner_glance",
        Reason::Busy(_) => "busy",
        Reason::QuotaSpent => "quota_spent",
        Reason::NoCenter => "no_center",
        Reason::NapOver => "nap_over",
        Reason::NoRole => "no_role",
    }
}

/// This device's terminals in rapp-term's `told` answer, as the stay-awake check looks at them.
pub fn term_looks(v: &Value) -> Vec<super::inputs::TermLook> {
    let terms = v["terms"].as_array().into_iter().flatten();
    terms
        .map(|t| super::inputs::TermLook {
            host_agent: t["host_agent"] == true,
            keep: t["keep"] == true,
            state: t["st"]["state"].as_str().or_else(|| t["ps"]["state"].as_str()).unwrap_or("-").to_string(),
            app: t["ps"]["app"].as_str().map(String::from),
            input: t["input"].as_u64().filter(|&n| n > 0),
        })
        .collect()
}

/// Project id → name in the `projects` document (its `items` of `p:…`, or the older `projects` list).
pub fn project_names(doc: &Value) -> BTreeMap<String, String> {
    let read = |p: &Value| Some((p.get("id")?.as_str()?.to_string(), p.get("name")?.as_str()?.to_string()));
    if let Some(items) = doc.get("items").and_then(Value::as_object) {
        return items.iter().filter(|(k, _)| k.starts_with("p:")).filter_map(|(_, i)| read(i.get("v")?)).collect();
    }
    doc.get("projects").and_then(Value::as_array).into_iter().flatten().filter_map(read).collect()
}

/// The roles of the Host on `device` in the `context` document: the projects it manages (by name, the id where the
/// name is not known), and whether it is the gardener.
pub fn roles_from(context: &Value, names: &BTreeMap<String, String>, device: &str) -> super::decide::Roles {
    let mut pm: Vec<String> = rapp_ctx::pm::pms_from(context)
        .into_iter()
        .filter(|(_, d)| d == device)
        .map(|(id, _)| names.get(&id).cloned().unwrap_or(id))
        .collect();
    pm.sort();
    super::decide::Roles { pm, gardener: rapp_ctx::pm::gardener_from(context).as_deref() == Some(device) }
}

/// What one minute's decision needs from outside: the center service, rapp-term, the load and the AI usage.
pub struct Gathered {
    /// None: the center service could not be read (or this device has no id).
    pub roles: Option<Roles>,
    pub awake: Awake,
    /// The owner's last sign; "just now" when `owner-seen` could not be read (then `owner_read` is false).
    pub owner_last: Option<u64>,
    pub owner_read: bool,
    pub budget: Budget,
    /// What the maze used of this share.
    pub used: u64,
    pub center: bool,
}

/// Gathers what the maze decides on at `now`; `spans` are this share's stretches in the maze, `program` the Host's.
/// Without AI usage the budget is 0, and the maze never begins: what it uses could not be counted.
pub(crate) async fn gather(state: &Arc<State>, rules: &MazeRules, spans: &[(u64, u64)], program: &str, now: u64) -> Gathered {
    let device = crate::sink::own_id(state);
    let (roles, center) = match &device {
        None => (None, false),
        Some(dev) => match doc(state, "context").await {
            Ok((_, ctx)) => {
                let mine = rapp_ctx::pm::pms_from(&ctx).values().any(|d| d == dev);
                let names = match mine {
                    true => doc(state, "projects").await.map(|(_, d)| project_names(&d)).unwrap_or_default(),
                    false => BTreeMap::new(),
                };
                (Some(roles_from(&ctx, &names, dev)), true)
            }
            Err(_) => (None, false),
        },
    };
    // Not readable: as if the owner were around just now (no dream on a guess).
    let (owner_last, owner_read) = match doc(state, super::seen::DOC).await {
        Ok((_, d)) => (super::seen::last_seen(&d), true),
        Err(_) => (Some(now), false),
    };
    let looks = match crate::term::usable(state) {
        true => term_looks(&crate::term::local(state, &json!({"op": "told"}), TOLD_WAIT).await),
        false => vec![],
    };
    let busy_terms = super::inputs::busy_terms(&looks, now);
    let headroom = state.load.as_ref().and_then(|l| l.hist.lock().unwrap_or_else(|e| e.into_inner()).headroom().map(|(h, _)| h));
    let today = crate::ai_usage::time::day(now as i64);
    let (sub_left, budget, used) = match state.ai_usage.as_deref() {
        Some(ai) => {
            let snap = ai.snapshot.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let sub = super::inputs::sub_left(&snap, &super::inputs::providers_of(program));
            let guard = ai.store.lock().unwrap_or_else(|e| e.into_inner());
            let (b, used) = match guard.as_ref() {
                Some(st) => (budget_of(&st.daily, &today, rules.share), super::inputs::maze_used(&st.tasks, spans)),
                None => (budget_of(&BTreeMap::new(), &today, rules.share), 0),
            };
            (sub, b, used)
        }
        None => (None, budget_of(&BTreeMap::new(), &today, rules.share), 0),
    };
    let awake = Awake { headroom, sub_left, quota_left: used < budget.maze, busy_terms };
    Gathered { roles, awake, owner_last, owner_read, budget, used, center }
}

/// `host_get`'s `maze` (plan Task 9): the phase, why it stays awake (null: it may go in), the three checks, the budget,
/// the owner's hours and whether the center service could be read.
pub fn view(file: &MazeFile, g: &Gathered, today: NaiveDate) -> Value {
    let awake = match g.center {
        false => json!({"say": "读不到中心服务", "code": "maze_awake_center", "args": {}}),
        true => match super::decide::awake_why(&g.awake) {
            Some(w) => match w.say_codes.first() {
                Some(c) => json!({"say": w.say, "code": c.code, "args": c.args}),
                None => json!({"say": w.say}),
            },
            None => Value::Null,
        },
    };
    let hm = |t: NaiveTime| t.format("%H:%M").to_string();
    let sleep = super::adapt::sleep_of(&days_of(file), today).map_or(Value::Null, |s| json!({"asleep": hm(s.asleep), "wake": hm(s.wake)}));
    let a = &g.awake;
    json!({
        "phase": phase_word(&file.state.phase),
        "awake": awake,
        "checks": {"headroom": a.headroom, "sub_left": a.sub_left, "quota_left": a.quota_left, "busy_terms": a.busy_terms},
        "budget": {"daily": g.budget.daily, "share": g.budget.share, "maze": g.budget.maze, "used": g.used},
        "sleep": sleep,
        "center": g.center,
    })
}

/// The share now: its start (unix seconds) and the local time, for `now`.
pub fn share_now(now: u64) -> (u64, NaiveDateTime) {
    use chrono::TimeZone;
    let local = chrono::Local.timestamp_opt(now as i64, 0).single().map(|d| d.naive_local()).unwrap_or_default();
    let (from, _) = crate::ai_usage::budget::quota_window(local);
    ((now as i64 - (local - from).num_seconds()).max(0) as u64, local)
}

/// `view` of the Host in `dir` now, whether or not the component runs; `program` is the Host's.
pub(crate) async fn view_now(state: &Arc<State>, dir: &Path, program: &str) -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let file = Maze::load(dir).file;
    let rules = rapp_patrol::config::Config::load(dir).map(|c| c.maze).unwrap_or_default();
    let (from, local) = share_now(now);
    let g = gather(state, &rules, &file.spans_at(from, now), program, now).await;
    view(&file, &g, local.date())
}

#[cfg(test)]
mod tests {
    use super::super::decide::{Awake, Kind, Roles};
    use super::super::MazeRules;
    use super::*;

    const T0: u64 = 1_766_000_000; // "2026-12-20 00:00"

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn ts(s: &str) -> u64 {
        (T0 as i64 + (dt(s) - dt("2026-12-20 00:00")).num_seconds()) as u64
    }

    struct World {
        roles: Roles,
        rules: MazeRules,
        awake: Awake,
    }

    fn world() -> World {
        World {
            roles: Roles { pm: vec![], gardener: true },
            rules: MazeRules::default(),
            awake: Awake { headroom: Some(80), sub_left: None, quota_left: true, busy_terms: 0 },
        }
    }

    fn at<'a>(w: &'a World, local: &str, owner: Option<&str>) -> Inputs<'a> {
        Inputs {
            now: ts(local),
            local: dt(local),
            roles: Some(&w.roles),
            rules: &w.rules,
            host_busy: false,
            awake: &w.awake,
            owner_last: owner.map(ts),
            quota: 7_440_000,
            used: 0,
        }
    }

    fn dreaming(m: &mut Maze, since: &str) {
        m.file.state = MazeState { phase: Phase::In { kind: Kind::Dream, since: ts(since) }, ..MazeState::default() };
    }

    fn host(since: Option<&str>, claude: bool) -> HostTerm {
        HostTerm { id: "term:pty:h".into(), working_since: since.map(ts), claude }
    }

    fn escs(out: &[Out]) -> Vec<&Out> {
        out.iter().filter(|o| matches!(o, Out::Esc(_) | Out::Late)).collect()
    }

    #[test]
    fn start_pushes_the_maze_line() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        let w = world();
        let out = m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        assert_eq!(
            out,
            [
                Out::Line {
                    key: "maze",
                    text: "迷宫：梦境，最多 590 分钟，最多 7.4M token；角色：畅想家".into(),
                    log: json!({"kind": "dream", "minutes": 590})
                },
                Out::Save
            ]
        );
        assert!(m.inside());
        assert_eq!(m.spans_now(ts("2026-12-21 01:10")), [(ts("2026-12-21 00:10"), ts("2026-12-21 01:10"))]);
        // Nothing to do: nothing said, nothing saved.
        assert_eq!(m.tick(&at(&w, "2026-12-21 00:11", Some("2026-12-20 23:40")), None), []);
    }

    #[test]
    fn up_pushes_the_up_line_then_esc_after_two_minutes() {
        let d = tempfile::tempdir().unwrap();
        let w = world();
        let up = |m: &mut Maze| {
            dreaming(m, "2026-12-21 00:10");
            m.tick(&at(&w, "2026-12-21 08:40", Some("2026-12-21 08:40")), None)
        };
        let mut m = Maze::load(d.path());
        let out = up(&mut m);
        assert_eq!(
            out[0],
            Out::Line { key: "maze-up", text: "上线：东家起床了，2 分钟内收尾，然后发迷宫笔记".into(), log: json!({"reason": "owner_up", "notes": true}) }
        );
        assert_eq!(m.file.spans, [(ts("2026-12-21 00:10"), ts("2026-12-21 08:40"))]);
        assert_eq!(m.file.up_at, Some(ts("2026-12-21 08:40")));
        let busy = host(Some("2026-12-21 00:10"), true);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:41", Some("2026-12-21 08:40")), Some(&busy))).is_empty(), "not within 2 minutes");
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 08:42", Some("2026-12-21 08:40")), Some(&busy))), [&Out::Esc("term:pty:h".into())]);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:43", Some("2026-12-21 08:40")), Some(&busy))).is_empty(), "only once");
        // Stopped in time: nothing.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:42", Some("2026-12-21 08:40")), Some(&host(None, true)))).is_empty());
        assert_eq!(m.file.up_at, None);
        // At work again since the line (the maze notes, say): not the maze.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:42", Some("2026-12-21 08:40")), Some(&host(Some("2026-12-21 08:41"), true)))).is_empty());
        // Another program: no keys, only the log.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 08:42", Some("2026-12-21 08:40")), Some(&host(Some("2026-12-21 00:10"), false)))), [&Out::Late]);
        // New work woke it: the Host is at that work, no Esc.
        let mut m = Maze::load(d.path());
        dreaming(&mut m, "2026-12-21 00:10");
        let mut i = at(&w, "2026-12-21 01:00", Some("2026-12-20 23:40"));
        i.host_busy = true;
        assert!(matches!(&m.tick(&i, None)[0], Out::Line { key: "maze-up", .. }));
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 01:02", Some("2026-12-20 23:40")), Some(&host(Some("2026-12-21 00:10"), true)))), [&Out::Late]);
    }

    #[test]
    fn state_survives_a_restart() {
        let d = tempfile::tempdir().unwrap();
        let w = world();
        let mut m = Maze::load(d.path());
        m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        m.note_owner(dt("2026-12-20 23:40"));
        save_file(d.path(), &m.file).unwrap();
        let back = Maze::load(d.path());
        assert_eq!(back.file, m.file);
        assert!(matches!(back.file.state.phase, Phase::In { kind: Kind::Dream, .. }));
        std::fs::write(d.path().join(".rapp-host").join("maze.json"), b"{not json").unwrap();
        assert_eq!(Maze::load(d.path()).file, MazeFile::default());
        assert_eq!(MazeFile::default().state.phase, Phase::Standby);
    }

    #[test]
    fn spans_reset_at_noon() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        assert!(m.roll(ts("2026-12-20 12:00")));
        m.file.spans = vec![(ts("2026-12-20 14:00"), ts("2026-12-20 14:15"))];
        assert!(!m.roll(ts("2026-12-20 12:00")));
        assert_eq!(m.file.spans.len(), 1);
        dreaming(&mut m, "2026-12-21 11:00");
        assert!(m.roll(ts("2026-12-21 12:00")));
        assert_eq!(m.file.window_from, ts("2026-12-21 12:00"));
        // The dream under way counts in the new share from its start only.
        assert_eq!(m.spans_now(ts("2026-12-21 12:30")), [(ts("2026-12-21 12:00"), ts("2026-12-21 12:30"))]);
        assert!(m.due(ts("2026-12-21 12:30")));
        assert!(!m.due(ts("2026-12-21 12:30") + 30));
    }

    #[test]
    fn late_night_counts_for_the_day_before() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        assert!(m.note_owner(dt("2026-12-21 08:30")));
        assert!(m.note_owner(dt("2026-12-21 23:00")));
        assert!(m.note_owner(dt("2026-12-22 01:20")));
        assert!(!m.note_owner(dt("2026-12-22 00:10")), "inside what is known");
        assert_eq!(m.file.days["2026-12-21"], ("08:30".to_string(), "01:20".to_string()));
        let t = |h, mi| NaiveTime::from_hms_opt(h, mi, 0).unwrap();
        assert_eq!(days_of(&m.file)[&NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()], (t(8, 30), t(1, 20)));
        // 21 days kept.
        m.note_owner(dt("2027-01-20 09:00"));
        assert!(!m.file.days.contains_key("2026-12-21"));
    }

    #[test]
    fn roles_come_from_the_context_document() {
        let ctx = json!({"v": 1, "projects": {"p2": {"pm": "250068177"}, "p1": {"pm": "250068177"}, "p3": {"pm": "537063009"}}, "free": {"gardener": "250068177"}});
        let names: BTreeMap<String, String> = [("p1".to_string(), "rapp".to_string())].into();
        let r = roles_from(&ctx, &names, "250068177");
        assert_eq!((r.pm, r.gardener), (vec!["p2".to_string(), "rapp".to_string()], true));
        let r = roles_from(&ctx, &names, "537063009");
        assert_eq!((r.pm, r.gardener), (vec!["p3".to_string()], false));
        let r = roles_from(&Value::Null, &names, "250068177");
        assert!(r.pm.is_empty() && !r.gardener);
        let items = json!({"items": {"p:a": {"v": {"id": "a", "name": "hemory"}}, "x": {"v": {"id": "b", "name": "no"}}}});
        assert_eq!(project_names(&items), BTreeMap::from([("a".to_string(), "hemory".to_string())]));
        assert_eq!(project_names(&json!({"projects": [{"id": "c", "name": "rapp"}]})), BTreeMap::from([("c".to_string(), "rapp".to_string())]));
    }

    #[test]
    fn term_looks_read_the_told_rows() {
        let v = json!({"terms": [
            {"id": "h", "host_agent": true, "st": {"state": "working"}, "ps": {"app": "claude-code"}},
            {"id": "k", "keep": true, "ps": {"state": "working"}, "input": 9},
            {"id": "s", "input": 0},
        ]});
        let l = term_looks(&v);
        assert_eq!((l[0].host_agent, l[0].state.as_str(), l[0].app.as_deref()), (true, "working", Some("claude-code")));
        assert_eq!((l[1].keep, l[1].state.as_str(), l[1].input), (true, "working", Some(9)));
        assert_eq!((l[2].state.as_str(), l[2].input), ("-", None));
    }

    #[test]
    fn get_says_the_maze() {
        let mut file = MazeFile::default();
        file.state.phase = Phase::In { kind: Kind::Nap, since: 1 };
        for (i, day) in (13..=20).enumerate() {
            let last = if i % 2 == 0 { "01:00" } else { "01:20" };
            let first = if i % 2 == 0 { "08:30" } else { "08:50" };
            file.days.insert(format!("2026-12-{day}"), (first.to_string(), last.to_string()));
        }
        let g = Gathered {
            roles: Some(Roles { pm: vec![], gardener: true }),
            awake: Awake { headroom: Some(72), sub_left: Some(41.0), quota_left: true, busy_terms: 3 },
            owner_last: None,
            owner_read: true,
            budget: Budget { week: 7 * 24_800_000, daily: 24_800_000, share: 30, maze: 7_440_000 },
            used: 1_200_000,
            center: true,
        };
        let v = view(&file, &g, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!(
            v,
            json!({
                "phase": "nap",
                "awake": {"say": "3 个终端在干活", "code": "maze_awake_terms", "args": {"n": 3}},
                "checks": {"headroom": 72, "sub_left": 41.0, "quota_left": true, "busy_terms": 3},
                "budget": {"daily": 24_800_000, "share": 30, "maze": 7_440_000, "used": 1_200_000},
                "sleep": {"asleep": "01:10", "wake": "08:40"},
                "center": true,
            })
        );
        let lost = Gathered { center: false, roles: None, ..g };
        let v = view(&MazeFile::default(), &lost, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!((&v["phase"], &v["awake"], &v["sleep"]), (&json!("standby"), &json!({"say": "读不到中心服务", "code": "maze_awake_center", "args": {}}), &Value::Null));
    }

    #[test]
    fn spans_of_another_share_are_not_counted() {
        let mut f = MazeFile { window_from: 100, spans: vec![(110, 120)], ..MazeFile::default() };
        assert_eq!(f.spans_at(100, 200), [(110, 120)]);
        assert_eq!(f.spans_at(150, 200), []);
        f.state.phase = Phase::In { kind: Kind::Dream, since: 130 };
        assert_eq!(f.spans_at(150, 200), [(150, 200)]);
    }
}
