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
use super::{MazeRules, WRAP_UP, WRAP_UP_NOTES};
use crate::ai_usage::budget::{budget_for, Budget};
use crate::state::State;

/// How long the look at this device's terminals waits for rapp-term, and each read of the center service.
const TOLD_WAIT: Duration = Duration::from_secs(5);
const DOC_WAIT: Duration = Duration::from_secs(5);

/// A document of the center service, given up after `DOC_WAIT`.
async fn doc(state: &Arc<State>, name: &str) -> Result<(u64, Value), &'static str> {
    tokio::time::timeout(DOC_WAIT, crate::center_doc::get_doc(state, name)).await.map_err(|_| "timeout")?
}

/// How the line to look at the clothes begins (`decide::look_line`).
const LOOK_HEAD: &str = "换装：";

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
    /// How long after `up_at` the Esc waits (seconds): 10 minutes with the maze notes, 2 without; 0 is 2.
    #[serde(default)]
    pub wrap: u64,
    /// Day → the owner's first and last activity that day ("HH:MM"); after midnight and before 05:00 counts for the day
    /// before.
    #[serde(default)]
    pub days: BTreeMap<String, (String, String)>,
    /// The Monday the dream window was last adapted (Task 9).
    #[serde(default)]
    pub adapted_on: Option<String>,
    /// Lines to the Host not sent yet (somebody types, say), oldest first: kept over a restart (review 4).
    #[serde(default)]
    pub unsent: Vec<String>,
    /// The night (the date it ends, as `woke_on`) the Host was last sent to look at its clothes (self-appearance spec §10.3):
    /// once a night, also when the owner glances and a second dream begins.
    #[serde(default)]
    pub look_on: Option<String>,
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
            wrap: 0,
            days: BTreeMap::new(),
            adapted_on: None,
            unsent: vec![],
            look_on: None,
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
    /// `rapp-host.json` could not be read at the last look (merge 12-20, Host 2): told once, not every minute.
    rules_unread: bool,
    /// Both switches of the night's dressing up are on (`Gathered::look`), set before each tick: a dream that begins sends
    /// the Host to look at its clothes once a night (self-appearance spec §10.3).
    pub look: bool,
}

impl Maze {
    /// The maze of the Host in `dir`; a file that is not there or not readable is a fresh start, standing by.
    pub fn load(dir: &Path) -> Maze {
        let file = std::fs::read(Maze::path_of(dir)).ok().and_then(|b| serde_json::from_slice::<MazeFile>(&b).ok()).unwrap_or_default();
        Maze { file, minute: None, rules_unread: false, look: false }
    }

    /// Notes whether `rapp-host.json` was read this minute; `Some(ok)` when that changed (and is to be logged).
    pub fn rules_read(&mut self, ok: bool) -> Option<bool> {
        let changed = self.rules_unread == ok;
        self.rules_unread = !ok;
        changed.then_some(ok)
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

    /// `text`, the first line not sent yet, went at `now`: an up line starts the 2 minutes to wrap up.
    pub fn line_sent(&mut self, text: &str, now: u64) {
        if let Some(i) = self.file.unsent.iter().position(|l| l == text) {
            self.file.unsent.remove(i);
        }
        if text.starts_with("上线：") {
            self.file.up_at = Some(now);
        }
    }

    /// Ends a maze under way without a word (the patrol was switched off, review 6): its stretch counts, lines not
    /// sent are dropped. Whether there was one.
    pub fn reset(&mut self, now: u64) -> bool {
        let Phase::In { since, .. } = self.file.state.phase else { return false };
        self.file.spans.push((since.max(self.file.window_from), now));
        self.file.state.phase = Phase::Standby;
        self.file.unsent.clear();
        self.file.up_at = None;
        true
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
                let text = start_line(kind, minutes, tokens, roles);
                self.file.unsent.push(text.clone());
                out.push(Out::Line { key: "maze", text, log });
                let night = super::decide::night_end(i.local, i.rules).date().format("%Y-%m-%d").to_string();
                if kind == super::decide::Kind::Dream && self.look && self.file.look_on.as_deref() != Some(night.as_str()) {
                    let text = super::decide::look_line();
                    self.file.unsent.push(text.clone());
                    out.push(Out::Line { key: "look", text, log: json!({"night": night}) });
                    self.file.look_on = Some(night);
                }
            }
            Step::Up { reason, notes } => {
                if let Phase::In { since, .. } = was {
                    self.file.spans.push((since.max(self.file.window_from), i.now));
                }
                // The wait runs from when the line goes (`line_sent`): 10 minutes with the notes, 2 without.
                self.file.up_at = None;
                self.file.esc_ok = reason != Reason::NewWork;
                self.file.wrap = if notes { WRAP_UP_NOTES } else { WRAP_UP };
                let log = json!({"reason": reason_code(&reason), "notes": notes});
                let text = up_line(&reason, notes);
                // A start that never went in: nothing to come back from.
                let unsent_start = self.file.unsent.iter().any(|l| l.starts_with("迷宫："));
                // The night's look at the clothes is the dream's: not sent before the owner is up, it is not sent at all.
                if self.file.unsent.iter().any(|l| l.starts_with(LOOK_HEAD)) {
                    self.file.look_on = None;
                }
                self.file.unsent.retain(|l| !l.starts_with("迷宫：") && !l.starts_with(LOOK_HEAD));
                if !unsent_start {
                    self.file.unsent.push(text.clone());
                }
                out.push(Out::Line { key: "maze-up", text, log });
            }
        }
        let mut saved = changed || !out.is_empty();
        let wrap = if self.file.wrap == 0 { WRAP_UP } else { self.file.wrap };
        if let Some(t) = self.file.up_at.filter(|t| i.now >= t + wrap) {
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
        Reason::QuotaOff => "quota_off",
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
            // Somebody typing, not a program's reply or say (Host 12-20).
            input: super::seen::owner_typed(t),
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

/// How long the roles last read from the center service stand in while it cannot be read (reliability A6, spec §4.2).
pub const ROLES_FRESH: u64 = 24 * 3600;

/// `.rapp-host/maze-roles.json`: the roles as the last read of `context` gave them, and when (unix seconds). Nothing of
/// the owner is kept: `owner-seen` not read is never taken from an old read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedRoles {
    pub at: u64,
    pub pm: Vec<String>,
    pub dreamer: bool,
}

/// Where the roles of the Host in `dir` are kept.
fn roles_path(dir: &Path) -> PathBuf {
    dir.join(".rapp-host").join("maze-roles.json")
}

/// The saved roles while no more than `ROLES_FRESH` old at `now`; none when too old or never read.
pub fn roles_fallback(saved: Option<SavedRoles>, now: u64) -> Option<Roles> {
    saved.filter(|s| now.saturating_sub(s.at) <= ROLES_FRESH).map(|s| Roles { pm: s.pm, gardener: s.dreamer })
}

/// The roles the maze goes by: `read` (from `context`), written whole to `maze-roles.json` of the Host in `dir`; when
/// the center service could not be read, the saved ones of the last 24 hours.
pub fn settle_roles(dir: &Path, read: Option<Roles>, now: u64) -> Option<Roles> {
    match read {
        Some(r) => {
            let saved = SavedRoles { at: now, pm: r.pm.clone(), dreamer: r.gardener };
            // Not written is only a fallback lost: the read itself stands.
            if let Ok(bytes) = serde_json::to_vec(&saved) {
                let _ = rapp_patrol::store::write_atomic(&roles_path(dir), &bytes);
            }
            Some(r)
        }
        None => {
            let saved = std::fs::read(roles_path(dir)).ok().and_then(|b| serde_json::from_slice::<SavedRoles>(&b).ok());
            roles_fallback(saved, now)
        }
    }
}

/// The owner's last sign from a read of `owner-seen` and whether it was read: not readable is no sign either way
/// (review 1), and no old read stands in for it (reliability A6).
fn owner_of(seen: Result<(u64, Value), &'static str>) -> (Option<u64>, bool) {
    match seen {
        Ok((_, d)) => (super::seen::last_seen(&d), true),
        Err(_) => (None, false),
    }
}

/// What one minute's decision needs from outside: the center service, rapp-term, the load and the AI usage.
pub struct Gathered {
    /// None: the center service could not be read (or this device has no id) and no roles were saved in the last 24
    /// hours (reliability A6).
    pub roles: Option<Roles>,
    pub awake: Awake,
    /// The owner's last sign; none when `owner-seen` could not be read (then `owner_read` is false).
    pub owner_last: Option<u64>,
    pub owner_read: bool,
    pub budget: Budget,
    /// What the maze used of this share.
    pub used: u64,
    pub center: bool,
    /// Both switches of the night's dressing up on: everybody's (`host-look` of the center service) and this Host's
    /// (`.rapp-host/look.json`). Off when either cannot be read.
    pub look: bool,
}

/// Gathers what the maze decides on at `now`; `spans` are this share's stretches in the maze, `program` the Host's.
/// Without AI usage the budget is 0, and the maze never begins: what it uses could not be counted.
pub(crate) async fn gather(state: &Arc<State>, dir: &Path, rules: &MazeRules, spans: &[(u64, u64)], program: &str, now: u64, local: NaiveDateTime) -> Gathered {
    let device = crate::sink::own_id(state);
    // Side by side: a slow center service costs one wait, not three (review 7).
    let told = async {
        match crate::term::usable(state) {
            true => term_looks(&crate::term::local(state, &json!({"op": "told"}), TOLD_WAIT).await),
            false => vec![],
        }
    };
    let (context, seen, looks, look) = tokio::join!(doc(state, "context"), doc(state, super::seen::DOC), told, doc(state, crate::host::look::DOC));
    let look = look.is_ok_and(|(_, v)| crate::host::look::parse_global(&v).night) && crate::host::look::host_on(dir);
    let (roles, center) = match (&device, context) {
        (Some(dev), Ok((_, ctx))) => {
            let mine = rapp_ctx::pm::pms_from(&ctx).values().any(|d| d == dev);
            let names = match mine {
                true => doc(state, "projects").await.map(|(_, d)| project_names(&d)).unwrap_or_default(),
                false => BTreeMap::new(),
            };
            (Some(roles_from(&ctx, &names, dev)), true)
        }
        _ => (None, false),
    };
    // Not read: the roles saved in the last 24 hours stand in (reliability A6); `center` still says it was not read.
    let roles = settle_roles(dir, roles, now);
    // Not readable: no sign of the owner either way (review 1).
    let (owner_last, owner_read) = owner_of(seen);
    let busy_terms = super::inputs::busy_terms(&looks, now);
    let headroom = state.load.as_ref().and_then(|l| l.hist.lock().unwrap_or_else(|e| e.into_inner()).headroom().map(|(h, _)| h));
    let (sub_left, budget, used) = match state.ai_usage.as_deref() {
        Some(ai) => {
            let snap = ai.snapshot.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let sub = super::inputs::sub_left(&snap, &super::inputs::providers_of(program));
            let guard = ai.store.lock().unwrap_or_else(|e| e.into_inner());
            let (b, used) = match guard.as_ref() {
                Some(st) => (share_budget(Some(&st.daily), local, rules.share), super::inputs::maze_used(&st.tasks, spans)),
                None => (share_budget(None, local, rules.share), 0),
            };
            (sub, b, used)
        }
        None => (None, share_budget(None, local, rules.share), 0),
    };
    let awake = Awake { headroom, sub_left, quota_left: used < budget.maze, busy_terms, no_budget: budget.daily == 0 };
    Gathered { roles, awake, owner_last, owner_read, budget, used, center, look }
}

/// `host_get`'s `maze` (plan Task 9): the phase, why it stays awake (null: it may go in), the three checks, the budget,
/// the owner's hours and whether the center service could be read.
pub fn view(file: &MazeFile, g: &Gathered, today: NaiveDate) -> Value {
    // Roles saved in the last 24 hours stand in for a center service not read (reliability A6): awake only without them.
    let awake = match g.roles.is_some() {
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

/// The budget of the share `local` falls in, by [`budget_for`]: the day the share began (noon), so that midnight does not
/// bring a new budget (review 5). No daily rows (AI usage off) is a budget of 0.
pub fn share_budget(daily: Option<&BTreeMap<String, Value>>, local: NaiveDateTime, share: u8) -> Budget {
    match daily {
        Some(d) => budget_for(d, local, share),
        None => budget_for(&BTreeMap::new(), local, share),
    }
}

/// The maze rules in `rapp-host.json` of the Host in `dir`; the error when it is not there or cannot be read: then no
/// maze and no wake that minute, not the default share (merge 12-20, Host 2).
pub fn rules_at(dir: &Path) -> Result<MazeRules, String> {
    rapp_patrol::config::Config::load(dir).map(|c| c.maze)
}

/// How long the component's view stands for `host_get` (seconds).
const VIEW_FRESH: u64 = 180;

/// The component's last view, while fresh (review 8).
pub fn fresh_view(cached: Option<&(u64, Value)>, now: u64) -> Option<Value> {
    cached.filter(|(at, _)| now.saturating_sub(*at) <= VIEW_FRESH).map(|(_, v)| v.clone())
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
    if let Some(v) = fresh_view(state.maze_view.lock().unwrap_or_else(|e| e.into_inner()).as_ref(), now) {
        return v;
    }
    let file = Maze::load(dir).file;
    let rules = rapp_patrol::config::Config::load(dir).map(|c| c.maze).unwrap_or_default();
    let (from, local) = share_now(now);
    let g = gather(state, dir, &rules, &file.spans_at(from, now), program, now, local).await;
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
            awake: Awake { headroom: Some(80), sub_left: None, quota_left: true, busy_terms: 0, no_budget: false },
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
            owner_read: true,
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

    /// Self-appearance spec §10.3: on, a dream sends the line to look at the clothes after the maze's, once a night.
    #[test]
    fn look_goes_once_a_night_in_a_dream() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        m.look = true;
        let w = world();
        let out = m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        let lines: Vec<&str> = out.iter().filter_map(|o| match o { Out::Line { key, .. } => Some(*key), _ => None }).collect();
        assert_eq!(lines, ["maze", "look"]);
        assert_eq!(m.file.unsent.last().map(String::as_str), Some(super::super::decide::look_line().as_str()));
        assert_eq!(m.file.look_on.as_deref(), Some("2026-12-21"));
        // The owner glances, a second dream begins the same night: only the maze's line.
        m.file.state = MazeState::default();
        let out = m.tick(&at(&w, "2026-12-21 02:10", Some("2026-12-21 01:30")), None);
        let lines: Vec<&str> = out.iter().filter_map(|o| match o { Out::Line { key, .. } => Some(*key), _ => None }).collect();
        assert_eq!(lines, ["maze"]);
        // The next night: again.
        m.file.state = MazeState::default();
        let out = m.tick(&at(&w, "2026-12-22 00:10", Some("2026-12-21 23:30")), None);
        assert!(out.iter().any(|o| matches!(o, Out::Line { key: "look", .. })), "{out:?}");
    }

    /// Review 4: the owner up before the line to look at the clothes went in: it does not go, and the up line still does
    /// when the maze's line had gone.
    #[test]
    fn look_not_sent_is_dropped_when_the_owner_is_up() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        m.look = true;
        let w = world();
        m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        // The maze's line went in; the look line waits (somebody types).
        m.file.unsent.remove(0);
        let out = m.tick(&at(&w, "2026-12-21 08:00", Some("2026-12-21 07:59")), None);
        assert!(out.iter().any(|o| matches!(o, Out::Line { key: "maze-up", .. })), "{out:?}");
        assert!(m.file.unsent.iter().all(|l| !l.starts_with(LOOK_HEAD)), "{:?}", m.file.unsent);
        assert!(m.file.unsent.iter().any(|l| l.starts_with("上线：")), "{:?}", m.file.unsent);
        assert_eq!(m.file.look_on, None);
    }

    #[test]
    fn look_off_sends_nothing_more() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        let w = world();
        let out = m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        assert!(!out.iter().any(|o| matches!(o, Out::Line { key: "look", .. })), "{out:?}");
        assert_eq!(m.file.look_on, None);
    }

    #[test]
    fn look_not_in_a_nap() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        m.look = true;
        let w = world();
        // In the day, the Host idle for 20 minutes: a nap.
        m.file.state = MazeState { idle_since: Some(ts("2026-12-21 13:40")), woke_on: Some(dt("2026-12-21 13:40").date()), ..MazeState::default() };
        let out = m.tick(&at(&w, "2026-12-21 14:00", Some("2026-12-21 13:30")), None);
        assert!(out.iter().any(|o| matches!(o, Out::Line { key: "maze", text, .. } if text.starts_with("迷宫：小睡"))), "a nap began: {out:?}");
        assert!(!out.iter().any(|o| matches!(o, Out::Line { key: "look", .. })), "{out:?}");
    }

    #[test]
    fn old_maze_json_reads() {
        let f: MazeFile = serde_json::from_str(r#"{"v":1}"#).unwrap();
        assert_eq!(f.look_on, None);
    }

    #[test]
    fn up_pushes_the_up_line_then_esc_after_two_minutes() {
        let d = tempfile::tempdir().unwrap();
        let w = world();
        let glance = "上线：东家醒了一下，2 分钟内收尾";
        // Up in the night (no notes); the line goes at 02:00.
        let up = |m: &mut Maze| {
            dreaming(m, "2026-12-21 00:10");
            let out = m.tick(&at(&w, "2026-12-21 02:00", Some("2026-12-21 01:59")), None);
            m.line_sent(glance, ts("2026-12-21 02:00"));
            out
        };
        let mut m = Maze::load(d.path());
        let out = up(&mut m);
        assert_eq!(out[0], Out::Line { key: "maze-up", text: glance.into(), log: json!({"reason": "owner_glance", "notes": false}) });
        assert_eq!(m.file.spans, [(ts("2026-12-21 00:10"), ts("2026-12-21 02:00"))]);
        assert_eq!(m.file.up_at, Some(ts("2026-12-21 02:00")));
        let busy = host(Some("2026-12-21 00:10"), true);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:01", Some("2026-12-21 01:59")), Some(&busy))).is_empty(), "not within 2 minutes");
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 02:02", Some("2026-12-21 01:59")), Some(&busy))), [&Out::Esc("term:pty:h".into())]);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:03", Some("2026-12-21 01:59")), Some(&busy))).is_empty(), "only once");
        // Stopped in time: nothing.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:02", Some("2026-12-21 01:59")), Some(&host(None, true)))).is_empty());
        assert_eq!(m.file.up_at, None);
        // At work again since the line: not the maze.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:02", Some("2026-12-21 01:59")), Some(&host(Some("2026-12-21 02:01"), true)))).is_empty());
        // Another program: no keys, only the log.
        let mut m = Maze::load(d.path());
        up(&mut m);
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 02:02", Some("2026-12-21 01:59")), Some(&host(Some("2026-12-21 00:10"), false)))), [&Out::Late]);
        // New work woke it: the Host is at that work, no Esc.
        let mut m = Maze::load(d.path());
        dreaming(&mut m, "2026-12-21 00:10");
        let mut i = at(&w, "2026-12-21 01:00", Some("2026-12-20 23:40"));
        i.host_busy = true;
        assert!(matches!(&m.tick(&i, None)[0], Out::Line { key: "maze-up", .. }));
        m.line_sent("上线：有新活，2 分钟内收尾", ts("2026-12-21 01:00"));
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
            {"id": "k", "keep": true, "ps": {"state": "working"}, "typed": 9},
            {"id": "s", "typed": 0},
            {"id": "r", "typed": 0, "input": 9},
            {"id": "x", "input": 9},
        ]});
        let l = term_looks(&v);
        assert_eq!((l[0].host_agent, l[0].state.as_str(), l[0].app.as_deref()), (true, "working", Some("claude-code")));
        assert_eq!((l[1].keep, l[1].state.as_str(), l[1].input), (true, "working", Some(9)));
        assert_eq!((l[2].state.as_str(), l[2].input), ("-", None));
        // Host 12-20: what programs sent (reply, say) is not somebody typing.
        assert_eq!(l[3].input, None);
        // An old holder has no `typed`: its `input` stands in.
        assert_eq!(l[4].input, Some(9));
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
            awake: Awake { headroom: Some(72), sub_left: Some(41.0), quota_left: true, busy_terms: 3, no_budget: false },
            owner_last: None,
            owner_read: true,
            budget: Budget { week: 7 * 24_800_000, daily: 24_800_000, share: 30, maze: 7_440_000 },
            used: 1_200_000,
            center: true,
            look: false,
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
        // Reliability A6: the center service not read, but roles saved: the view says what decides, and `center` is false.
        let saved = Gathered { center: false, roles: Some(Roles { pm: vec![], gardener: true }), ..g };
        let v = view(&file, &saved, NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!((&v["awake"]["code"], &v["center"]), (&json!("maze_awake_terms"), &json!(false)));
        let lost = Gathered { center: false, roles: None, ..saved };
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

    /// Host 12-20: an up with notes has 10 minutes before the Esc, not 2.
    #[test]
    fn an_up_with_notes_waits_ten_minutes() {
        let d = tempfile::tempdir().unwrap();
        let w = world();
        let mut m = Maze::load(d.path());
        dreaming(&mut m, "2026-12-21 00:10");
        m.tick(&at(&w, "2026-12-21 08:40", Some("2026-12-21 08:40")), None);
        m.line_sent("上线：东家起床了，2 分钟内收尾，然后发迷宫笔记", ts("2026-12-21 08:40"));
        let busy = host(Some("2026-12-21 00:10"), true);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:43", Some("2026-12-21 08:40")), Some(&busy))).is_empty(), "not after 2 minutes");
        assert!(escs(&m.tick(&at(&w, "2026-12-21 08:49", Some("2026-12-21 08:40")), Some(&busy))).is_empty(), "not after 9");
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 08:50", Some("2026-12-21 08:40")), Some(&busy))), [&Out::Esc("term:pty:h".into())]);
        // Another program still gets no keys.
        let mut m = Maze::load(d.path());
        dreaming(&mut m, "2026-12-21 00:10");
        m.tick(&at(&w, "2026-12-21 08:40", Some("2026-12-21 08:40")), None);
        m.line_sent("上线：东家起床了，2 分钟内收尾，然后发迷宫笔记", ts("2026-12-21 08:40"));
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 08:50", Some("2026-12-21 08:40")), Some(&host(Some("2026-12-21 00:10"), false)))), [&Out::Late]);
    }

    /// Review 4: the 2 minutes run from when the line went, and lines not sent yet survive a restart.
    #[test]
    fn the_wrap_up_runs_from_the_line_sent() {
        let d = tempfile::tempdir().unwrap();
        let w = world();
        let mut m = Maze::load(d.path());
        dreaming(&mut m, "2026-12-21 00:10");
        m.tick(&at(&w, "2026-12-21 02:00", Some("2026-12-21 01:59")), None);
        assert_eq!(m.file.unsent, ["上线：东家醒了一下，2 分钟内收尾".to_string()]);
        assert_eq!(m.file.up_at, None, "not sent yet");
        save_file(d.path(), &m.file).unwrap();
        let mut m = Maze::load(d.path());
        assert_eq!(m.file.unsent.len(), 1, "kept over a restart");
        let busy = host(Some("2026-12-21 00:10"), true);
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:05", Some("2026-12-21 01:59")), Some(&busy))).is_empty(), "never told: no Esc");
        m.line_sent("上线：东家醒了一下，2 分钟内收尾", ts("2026-12-21 02:06"));
        assert!(m.file.unsent.is_empty());
        assert_eq!(m.file.up_at, Some(ts("2026-12-21 02:06")));
        assert!(escs(&m.tick(&at(&w, "2026-12-21 02:07", Some("2026-12-21 01:59")), Some(&busy))).is_empty());
        assert_eq!(escs(&m.tick(&at(&w, "2026-12-21 02:08", Some("2026-12-21 01:59")), Some(&busy))), [&Out::Esc("term:pty:h".into())]);
        // A start line that never went: its up line is not sent either.
        let mut m = Maze::load(tempfile::tempdir().unwrap().path());
        m.tick(&at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40")), None);
        assert_eq!(m.file.unsent.len(), 1);
        m.tick(&at(&w, "2026-12-21 00:20", Some("2026-12-21 00:19")), None);
        assert!(m.file.unsent.is_empty());
    }

    /// Merge 12-20 (Host 1): the maze counts the share with A's `budget_for`, the day the share began, past midnight too.
    #[test]
    fn the_share_budget_is_budget_for() {
        use crate::ai_usage::budget::budget_for;
        let daily: BTreeMap<String, Value> =
            (10..=21).map(|d| (format!("2026-12-{d:02}"), json!({"tokens": {"input": d * 1_000_000, "cache_write": 0, "output": 0}}))).collect();
        for t in ["2026-12-20 23:30", "2026-12-21 00:30", "2026-12-21 11:59", "2026-12-21 12:00"] {
            assert_eq!(share_budget(Some(&daily), dt(t), 30), budget_for(&daily, dt(t), 30), "{t}");
        }
        assert_eq!(share_budget(Some(&daily), dt("2026-12-21 00:30"), 30), share_budget(Some(&daily), dt("2026-12-20 23:30"), 30), "midnight: same budget");
        assert_ne!(share_budget(Some(&daily), dt("2026-12-21 12:00"), 30), share_budget(Some(&daily), dt("2026-12-21 11:59"), 30), "noon: the next one");
        assert_eq!(share_budget(None, dt("2026-12-21 00:30"), 30).daily, 0, "no AI usage: 0");
    }

    /// Merge 12-20 (Host 2): `rapp-host.json` not there or broken is no maze this minute (not the default 30%).
    #[test]
    fn an_unreadable_rapp_host_json_means_no_maze() {
        let d = tempfile::tempdir().unwrap();
        assert!(rules_at(d.path()).is_err(), "no file");
        std::fs::write(d.path().join(rapp_patrol::config::FILE), "{\"version\": 1, ").unwrap();
        assert!(rules_at(d.path()).is_err(), "broken");
        std::fs::write(d.path().join(rapp_patrol::config::FILE), "{\"version\": 1, \"maze\": {\"share\": 10}}").unwrap();
        assert_eq!(rules_at(d.path()).map(|r| r.share), Ok(10));
    }

    /// Merge 12-20 (Host 2): the warning about `rapp-host.json` is logged when it changes, not every minute.
    #[test]
    fn rules_unread_is_told_once_per_change() {
        let mut m = Maze::load(tempfile::tempdir().unwrap().path());
        assert_eq!(m.rules_read(true), None, "read from the start: nothing to say");
        assert_eq!(m.rules_read(false), Some(false));
        assert_eq!(m.rules_read(false), None, "still not: said already");
        assert_eq!(m.rules_read(true), Some(true));
        assert_eq!(m.rules_read(true), None);
    }

    /// Review 6: the patrol off ends a maze under way.
    #[test]
    fn reset_ends_the_maze() {
        let d = tempfile::tempdir().unwrap();
        let mut m = Maze::load(d.path());
        assert!(!m.reset(ts("2026-12-21 01:00")), "nothing under way");
        dreaming(&mut m, "2026-12-21 00:10");
        m.file.unsent = vec!["迷宫：梦境，最多 590 分钟，最多 7.4M token；角色：畅想家".into()];
        assert!(m.reset(ts("2026-12-21 01:00")));
        assert_eq!(m.file.state.phase, Phase::Standby);
        assert_eq!(m.file.spans, [(ts("2026-12-21 00:10"), ts("2026-12-21 01:00"))]);
        assert!(m.file.unsent.is_empty());
    }

    /// Review 8: host_get takes the component's view while it is fresh.
    #[test]
    fn a_fresh_view_is_used_a_stale_one_not() {
        let v = json!({"phase": "dream"});
        assert_eq!(fresh_view(Some(&(1_000, v.clone())), 1_000 + 179), Some(v.clone()));
        assert_eq!(fresh_view(Some(&(1_000, v)), 1_000 + 181), None);
        assert_eq!(fresh_view(None, 1_000), None);
    }

    /// Reliability A6 (spec §11.1 item 7): roles read within a day stand in while the center service cannot be read.
    #[test]
    fn roles_are_kept_for_a_day() {
        let now = ts("2026-12-21 12:00");
        let saved = |hours: u64| Some(SavedRoles { at: now - hours * 3600, pm: vec!["rapp".into()], dreamer: true });
        assert_eq!(roles_fallback(saved(23), now), Some(Roles { pm: vec!["rapp".into()], gardener: true }), "23 hours: used");
        assert!(roles_fallback(saved(24), now).is_some(), "24 hours on the dot: still used");
        assert_eq!(roles_fallback(saved(25), now), None, "25 hours: not");
        assert_eq!(roles_fallback(None, now), None, "never read: not");
        // Through the file: what was read once stands in for a center service that cannot be read.
        let d = tempfile::tempdir().unwrap();
        assert_eq!(settle_roles(d.path(), None, now), None, "nothing saved yet");
        settle_roles(d.path(), Some(Roles { pm: vec!["hemory".into()], gardener: false }), now - 23 * 3600);
        assert_eq!(settle_roles(d.path(), None, now), Some(Roles { pm: vec!["hemory".into()], gardener: false }));
        assert_eq!(settle_roles(d.path(), None, now + 2 * 3600), None, "a day and an hour after the read");
        // With the saved roles, the maze goes in as it would with the center service read.
        let w = world();
        let roles = settle_roles(d.path(), None, now).unwrap();
        let mut m = Maze::load(d.path());
        let mut i = at(&w, "2026-12-21 00:10", Some("2026-12-20 23:40"));
        i.roles = Some(&roles);
        assert!(matches!(m.tick(&i, None).first(), Some(Out::Line { key: "maze", .. })));
    }

    /// Reliability A6: every read of `context` writes the roles whole to `.rapp-host/maze-roles.json`.
    #[test]
    fn a_read_writes_the_roles() {
        let d = tempfile::tempdir().unwrap();
        let r = Roles { pm: vec!["hemory".into(), "rapp".into()], gardener: true };
        assert_eq!(settle_roles(d.path(), Some(r.clone()), 1_000), Some(r));
        let path = d.path().join(".rapp-host").join("maze-roles.json");
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v, json!({"at": 1_000, "pm": ["hemory", "rapp"], "dreamer": true}));
        // The next read writes it again, whole: no role left is no role saved.
        settle_roles(d.path(), Some(Roles { pm: vec![], gardener: false }), 2_000);
        let v: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(v, json!({"at": 2_000, "pm": [], "dreamer": false}));
        // A broken file is as good as none.
        std::fs::write(&path, "{").unwrap();
        assert_eq!(settle_roles(d.path(), None, 2_000), None);
    }

    /// Reliability A6 (spec §4.2): `owner-seen` not read is taken as now (no sign either way), never from an old read.
    #[test]
    fn owner_seen_is_never_taken_from_an_old_read() {
        let d = tempfile::tempdir().unwrap();
        let now = ts("2026-12-21 00:10");
        settle_roles(d.path(), Some(Roles { pm: vec![], gardener: true }), now - 3600);
        let v: Value = serde_json::from_slice(&std::fs::read(d.path().join(".rapp-host/maze-roles.json")).unwrap()).unwrap();
        assert_eq!(v.as_object().unwrap().keys().collect::<Vec<_>>(), ["at", "dreamer", "pm"], "nothing of the owner is kept");
        assert_eq!(owner_of(Err("timeout")), (None, false));
        assert!(owner_of(Ok((1, json!({})))).1);
        // Roles from the file, the owner not read: no dream on a guess.
        let roles = settle_roles(d.path(), None, now).unwrap();
        let w = world();
        let mut i = at(&w, "2026-12-21 00:10", None);
        let mut rules = MazeRules::default();
        rules.nap.on = false;
        i.rules = &rules;
        i.roles = Some(&roles);
        let (owner_last, owner_read) = owner_of(Err("timeout"));
        i.owner_last = owner_last;
        i.owner_read = owner_read;
        let mut m = Maze::load(d.path());
        assert!(!m.tick(&i, None).iter().any(|o| matches!(o, Out::Line { .. })), "nothing said");
        assert!(!m.inside());
    }

}
