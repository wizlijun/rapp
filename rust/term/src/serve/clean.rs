//! Closing the empty terminals at once (term-clean spec): which are empty (§4), who may close them (§5), what is noted so
//! that it can be undone (§6), and the `clean` and `clean_undo` requests.

use super::commands::code;
use super::{pty_id, Worker};
use crate::by::{By, Caller, Far};
use crate::pty::local::Status;
use rapp_net::audit;
use serde_json::{json, Value};
use crate::pty::saved::Snapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How long a terminal must have had no output and no input to count as empty, in seconds (spec §4.1 ⑥): one just
/// opened, or just used, stays.
pub(crate) const QUIET: u64 = 180;

/// [`QUIET`]; a test build takes another from `RAPP_TERM_CLEAN_QUIET` (the tests that open real windows), a release never.
fn quiet() -> u64 {
    #[cfg(debug_assertions)]
    if let Some(n) = std::env::var("RAPP_TERM_CLEAN_QUIET").ok().and_then(|v| v.parse().ok()) {
        return n;
    }
    QUIET
}

/// Why a terminal counts as empty.
pub(crate) mod why {
    /// Only a shell; nothing ever ran in it.
    pub const IDLE: &str = "idle";
    /// What ran has exited; only the shell is left.
    pub const DONE: &str = "done";
    /// Cut off, and offered in the restore list.
    pub const SAVED: &str = "saved";
}

/// An empty terminal, as a list shows it.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub(crate) struct Found {
    pub key: String,
    pub id: String,
    pub name: String,
    pub why: &'static str,
}

/// What [`empty_live`] and [`empty_saved`] look at besides the terminals: this device's id, the Host's terminal and its
/// name, the terminal the command was run in, and which terminals stay, are handed to the Host, or have a card of rApp's.
pub(crate) struct Ctx<'a> {
    pub here: Option<&'a str>,
    pub host: Option<&'a str>,
    pub host_name: Option<&'a str>,
    pub caller: Option<&'a str>,
    pub kept: &'a dyn Fn(&str) -> bool,
    pub adopted: &'a dyn Fn(&str) -> bool,
    pub carded: &'a dyn Fn(&str) -> bool,
    /// The Unix second.
    pub now: u64,
    /// How long one must have been still ([`QUIET`]).
    pub quiet: u64,
}

impl Ctx<'_> {
    /// Whether the terminal `id` is never cleaned, whatever it shows: one that stays, one handed to the Host, the Host's own,
    /// and the caller.
    fn spared(&self, id: &str) -> bool {
        (self.kept)(id) || (self.adopted)(id) || self.host == Some(id) || self.caller == Some(id)
    }
}

/// Of the live terminals `live`, those that are empty (spec §4.1, §4.3), in their order.
pub(crate) fn empty_live(live: &[Status], cx: &Ctx) -> Vec<Found> {
    live.iter().filter_map(|s| Some(found(s, why_empty(s, live, cx)?))).collect()
}

fn found(s: &Status, why: &'static str) -> Found {
    Found { key: s.key.clone().unwrap_or_default(), id: pty_id(s), name: s.name.clone(), why }
}

/// Why `s` is empty; none when it is not.
fn why_empty(s: &Status, live: &[Status], cx: &Ctx) -> Option<&'static str> {
    let id = pty_id(s);
    // One of an old run cannot be ended, nor told apart.
    if s.key.is_none() || !s.new_holder() || cx.spared(&id) || (cx.carded)(&id) {
        return None;
    }
    let why = match s.st()?.state.as_str() {
        "idle" => why::IDLE,
        "done" => why::DONE,
        _ => return None,
    };
    let own_shell = s.shell == Some(true) && s.fg.as_deref().is_some_and(crate::pty::holder::is_shell);
    if !own_shell || s.prompt() == Some(false) || s.need.is_some() || s.viewers > 0 {
        return None;
    }
    let input = s.input.max(s.typed.unwrap_or(0));
    if cx.now.saturating_sub(s.activity.max(input)) < cx.quiet {
        return None;
    }
    if let Some(by) = s.by() {
        // Another device's: whether that one still lives cannot be told here.
        let far = cx.here.is_none_or(|h| h != by.dev);
        let opener_lives = live.iter().any(|o| pty_id(o) == by.term);
        let hosts = cx.host == Some(by.term.as_str()) || cx.host_name == Some(by.name.as_str());
        if far || opener_lives || hosts {
            return None;
        }
    }
    Some(why)
}

/// Of the terminals offered in the restore list, `saved`, those to take out of it (spec §4.2): not one that stays or is handed
/// to the Host, nor one being restored (`starting`).
pub(crate) fn empty_saved(saved: &[Snapshot], starting: &dyn Fn(&str) -> bool, cx: &Ctx) -> Vec<Found> {
    saved
        .iter()
        .filter(|s| s.restorable() && !starting(&s.key))
        .filter(|s| {
            let id = super::commands::id_of(&s.key);
            !(cx.kept)(&id) && !(cx.adopted)(&id)
        })
        .map(|s| Found { key: s.key.clone(), id: super::commands::id_of(&s.key), name: s.name.clone(), why: why::SAVED })
        .collect()
}

/// What a clean did to a terminal, as [`Book`] keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum How {
    /// A live one was ended.
    Closed,
    /// One in the restore list was taken out of it.
    Forgot,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Noted {
    how: How,
    at: u64,
}

/// The terminals a clean closed or took out of the restore list, by key (`term/cleaned.json`): only these can be undone
/// (spec §6). Those of the last 30 days, at most 500. Only which keys: the records themselves stay where they are.
#[derive(Default, Debug, PartialEq)]
pub(crate) struct Book(BTreeMap<String, Noted>);

/// How long, and how many, [`Book`] keeps.
const BOOK_DAYS: u64 = 30;
const BOOK_MAX: usize = 500;
const BOOK_FILE: &str = "cleaned.json";

impl Book {
    fn path(dir: &Path) -> PathBuf {
        dir.join(BOOK_FILE)
    }

    /// The book in the `term` directory `dir`; an empty one when there is none, or it cannot be read.
    pub(crate) fn load(dir: &Path) -> Book {
        let read = std::fs::read(Self::path(dir)).ok().and_then(|b| serde_json::from_slice::<BTreeMap<String, Noted>>(&b).ok());
        Book(read.unwrap_or_default())
    }

    /// Writes it, in one step (a whole file or the one before), for this user only.
    pub(crate) fn save(&self, dir: &Path) -> std::io::Result<()> {
        let text = serde_json::to_vec(&self.0).map_err(std::io::Error::other)?;
        let tmp = dir.join(format!(".{BOOK_FILE}.{}", std::process::id()));
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        std::io::Write::write_all(&mut open.open(&tmp)?, &text)?;
        std::fs::rename(&tmp, Self::path(dir)).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    /// Notes that a clean did `how` to `key` at `now`; the oldest go past 30 days and past 500.
    pub(crate) fn note(&mut self, key: &str, how: How, now: u64) {
        self.0.insert(key.to_string(), Noted { how, at: now });
        self.0.retain(|_, n| now.saturating_sub(n.at) <= BOOK_DAYS * 86_400);
        while self.0.len() > BOOK_MAX {
            let Some(oldest) = self.0.iter().min_by_key(|(k, n)| (n.at, (*k).clone())).map(|(k, _)| k.clone()) else { break };
            self.0.remove(&oldest);
        }
    }

    /// What a clean did to `key`; none when it did nothing it can undo.
    pub(crate) fn get(&self, key: &str) -> Option<How> {
        self.0.get(key).map(|n| n.how)
    }

    /// `key` is undone.
    pub(crate) fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
}


/// What a `clean` asks ([`Worker::clean`]). `caller`, `caller_pid`, `far` and `here` as for the other `rapp term` commands;
/// `person`: the service made sure a person in the app asks, at `by_device`. `terms`, `keys`: only these live terminals and
/// these in the restore list, of those that are empty when it is done; none given is all of them, but for a person, who
/// always says which.
#[derive(Deserialize, Debug, Default)]
pub(super) struct CleanReq {
    #[serde(default)]
    pub here: Option<String>,
    #[serde(default)]
    pub caller: Option<Caller>,
    #[serde(default)]
    pub caller_pid: Option<u32>,
    #[serde(default)]
    pub far: Option<Far>,
    #[serde(default)]
    pub dry: bool,
    #[serde(default)]
    pub person: bool,
    #[serde(default)]
    pub by_device: Option<String>,
    #[serde(default)]
    pub terms: Option<Vec<String>>,
    #[serde(default)]
    pub keys: Option<Vec<String>>,
}

/// What a `clean_undo` asks ([`Worker::clean_undo`]): the keys a clean closed or took out of the restore list, the windows of
/// those it opens again in `app` when that is one this machine has.
#[derive(Deserialize, Debug, Default)]
pub(super) struct UndoReq {
    #[serde(default)]
    pub here: Option<String>,
    #[serde(default)]
    pub caller: Option<Caller>,
    #[serde(default)]
    pub caller_pid: Option<u32>,
    #[serde(default)]
    pub far: Option<Far>,
    #[serde(default)]
    pub person: bool,
    #[serde(default)]
    pub by_device: Option<String>,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub app: Option<String>,
}

/// Why a terminal picked was left open after all.
const CHANGED: &str = "changed";

/// Who asks for a clean, once they may: a person (none), else the terminal the command was run in; whether that is the Host's.
struct Cleaner {
    by: Option<By>,
    host: bool,
}

impl Worker {
    /// The terminal a clean was asked from ([`Worker::by_process`]); one that names none, but whose process runs in a terminal
    /// here, is that terminal's: a crew is no person for leaving out its `RAPP_TERM`.
    async fn cleaner_of(&self, here: &str, caller: Option<Caller>, far: Option<&Far>, pid: Option<u32>, person: bool) -> Result<super::commands::ByProcess, Value> {
        let mut c = self.by_process(here, caller, far, pid).await?;
        if let (None, Some(pid), None, false) = (&c.caller, pid, far, person) {
            match self.run_in(pid).await {
                Ok(Some(st)) => c.caller = Some(Caller { dev: here.to_string(), term: pty_id(&st) }),
                Ok(None) => {}
                Err(e) => return Err(json!({ "error": e })),
            }
        }
        Ok(c)
    }

    /// Who may clean (spec §5): the error is the answer.
    #[allow(clippy::too_many_arguments)]
    fn may_clean(&self, here: &str, caller: Option<&Caller>, far: Option<&Far>, person: bool, dry: bool, live: &[Status], busy: bool) -> Result<Cleaner, Value> {
        let anyone = Cleaner { by: None, host: false };
        if person {
            return Ok(anyone);
        }
        if far.is_some() {
            return if dry { Ok(anyone) } else { Err(json!({ "error": code::FAR_CLEAN })) };
        }
        // A process in no terminal of rApp's is a person's, as for a hand-over (adopt-term spec §2.3).
        let Some(c) = caller.filter(|c| c.dev == here) else { return Ok(anyone) };
        let Some(me) = live.iter().find(|s| pty_id(s) == c.term) else {
            return if busy { Err(json!({ "error": code::BUSY })) } else { Ok(anyone) };
        };
        let by = Some(By { dev: c.dev.clone(), term: c.term.clone(), name: me.name.clone() });
        let host = super::lock(&self.host).as_deref() == Some(c.term.as_str());
        match host || me.by().is_none() || dry {
            true => Ok(Cleaner { by, host }),
            false => Err(json!({ "error": code::ONLY_HOST })),
        }
    }

    /// The empty terminals now: live ones and those in the restore list; `caller` is never one of them.
    async fn empty_now(&self, here: &str, caller: Option<&str>, live: &[Status]) -> (Vec<Found>, Vec<Found>) {
        let saved = self.restorable(live).await;
        let host = super::lock(&self.host).clone();
        let host_name = host.as_deref().and_then(|h| live.iter().find(|s| pty_id(s) == h)).map(|s| s.name.clone());
        let kept = |id: &str| self.is_kept(id);
        let adopted = |id: &str| self.is_adopted(id);
        let carded = |id: &str| self.opts.gates && self.gate.waiting(id).is_some();
        let here = Some(here).filter(|h| !h.is_empty()).map(str::to_string).or_else(|| super::lock(&self.here).clone());
        let cx = Ctx {
            here: here.as_deref(),
            host: host.as_deref(),
            host_name: host_name.as_deref(),
            caller,
            kept: &kept,
            adopted: &adopted,
            carded: &carded,
            now: super::unix_now(),
            quiet: quiet(),
        };
        let starting = super::starting(&mut super::lock(&self.restoring), std::time::Instant::now());
        (empty_live(live, &cx), empty_saved(&saved, &|k| starting.contains_key(k), &cx))
    }

    /// `clean` (term-clean spec): the empty terminals, or with `dry` only which they are. Each is looked at as it is closed.
    pub(super) async fn clean(&self, r: CleanReq) -> Value {
        let here = r.here.clone().unwrap_or_default();
        self.heard_here(&here);
        let c = match self.cleaner_of(&here, r.caller.clone(), r.far.as_ref(), r.caller_pid, r.person).await {
            Ok(c) => c,
            Err(v) => return v,
        };
        let (live, busy) = self.sure_statuses().await;
        let who = match self.may_clean(&here, c.caller.as_ref(), r.far.as_ref(), r.person, r.dry, &live, busy) {
            Ok(w) => w,
            Err(v) => return c.told(v),
        };
        let caller = c.caller.as_ref().map(|c| c.term.as_str());
        let (terms, saved) = self.empty_now(&here, caller, &live).await;
        if r.dry {
            return c.told(json!({ "ok": true, "terms": terms, "saved": saved }));
        }
        // A person always says which: none is none.
        let (pick_terms, pick_keys) = match r.person {
            true => (Some(r.terms.unwrap_or_default()), Some(r.keys.unwrap_or_default())),
            false => (r.terms, r.keys),
        };
        let picked = |p: &Option<Vec<String>>, f: &Found| p.as_ref().is_none_or(|p| p.contains(&f.id) || p.contains(&f.key));
        let mut skipped: Vec<Found> = Vec::new();
        for p in pick_terms.iter().flatten().filter(|p| !terms.iter().any(|f| &f.id == *p || &f.key == *p)) {
            let st = live.iter().find(|s| pty_id(s) == *p || s.key.as_deref() == Some(p.as_str()));
            let (key, name) = st.map_or_else(|| (String::new(), String::new()), |s| (s.key.clone().unwrap_or_default(), s.name.clone()));
            skipped.push(Found { key, id: p.clone(), name, why: CHANGED });
        }
        let now = super::unix_now();
        let mut book = Book::load(&self.opts.pty_dir);
        let mut closed = Vec::new();
        for f in terms.into_iter().filter(|f| picked(&pick_terms, f)) {
            let Some(st) = live.iter().find(|s| pty_id(s) == f.id) else { continue };
            match self.end_run(st, who.by.as_ref()).await {
                Ok(()) => {
                    book.note(&f.key, How::Closed, now);
                    closed.push(f);
                }
                Err(_) => skipped.push(Found { why: code::BUSY, ..f }),
            }
        }
        let go: Vec<Found> = saved.into_iter().filter(|f| picked(&pick_keys, f)).collect();
        let mut forgot = Vec::new();
        if !go.is_empty() {
            let keys: Vec<String> = go.iter().map(|f| f.key.clone()).collect();
            let _ = self.change_records(false, move |i, dir, live, boot| i.clear(dir, live, boot, now, &keys)).await;
            for f in go {
                match crate::pty::saved::read(&self.opts.pty_dir, &f.key) {
                    Some(s) if s.cleared => {
                        book.note(&f.key, How::Forgot, now);
                        forgot.push(f);
                    }
                    _ => skipped.push(Found { why: CHANGED, ..f }),
                }
            }
        }
        if !closed.is_empty() || !forgot.is_empty() {
            if let Err(e) = book.save(&self.opts.pty_dir) {
                eprintln!("{{\"ev\":\"clean_book_failed\",\"err\":\"{}\"}}", e.kind());
            }
            self.audit_clean(&who, &c, r.by_device, audit::via::CLEAN, audit::decision::CLOSED, &closed, &forgot);
            if !closed.is_empty() {
                self.sweep_later();
            }
            self.rescan.send_modify(|g| *g += 1);
        }
        c.told(json!({ "ok": true, "closed": closed, "forgot": forgot, "skipped": skipped }))
    }

    /// `clean_undo` (term-clean spec §6): what a clean did to `keys`, undone. One it closed is opened again with its key, in its
    /// directory, nothing pre-typed; one it took out of the restore list is put back. Any other key is `not cleaned`.
    pub(super) async fn clean_undo(&self, r: UndoReq) -> Value {
        let here = r.here.clone().unwrap_or_default();
        self.heard_here(&here);
        let c = match self.cleaner_of(&here, r.caller.clone(), r.far.as_ref(), r.caller_pid, r.person).await {
            Ok(c) => c,
            Err(v) => return v,
        };
        let (live, busy) = self.sure_statuses().await;
        let who = match self.may_clean(&here, c.caller.as_ref(), r.far.as_ref(), r.person, false, &live, busy) {
            Ok(w) => w,
            Err(v) => return c.told(v),
        };
        let mut book = Book::load(&self.opts.pty_dir);
        let (mut reopened, mut restored, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let (mut back, mut put) = (Vec::new(), Vec::new());
        let mut seen = std::collections::BTreeSet::new();
        for key in r.keys.iter().filter(|k| seen.insert(k.as_str())) {
            match book.get(key) {
                Some(How::Closed) => back.push(key.clone()),
                Some(How::Forgot) => put.push(key.clone()),
                None => failed.push(json!({ "key": key, "error": code::NOT_CLEANED })),
            }
        }
        let named = |key: &str| crate::pty::saved::read(&self.opts.pty_dir, key).map(|s| s.name).unwrap_or_default();
        let (mut opened, mut returned) = (Vec::new(), Vec::new());
        for key in back {
            let snap = match crate::pty::saved::load(&self.opts.pty_dir, &key) {
                crate::pty::saved::Loaded::Snap(s) => *s,
                _ => {
                    failed.push(json!({ "key": key, "error": code::NOT_FOUND }));
                    continue;
                }
            };
            let name = snap.name.clone();
            let v = self.resume_key(&key, snap, None, false, r.app.as_deref(), None, true).await;
            match v["ok"] == true {
                true => {
                    book.forget(&key);
                    reopened.push(json!({ "key": key, "id": v["term"] }));
                    opened.push(Found { id: super::commands::id_of(&key), key, name, why: "" });
                }
                false => failed.push(json!({ "key": key, "error": v["error"] })),
            }
        }
        if !put.is_empty() {
            let keys = put.clone();
            let done = self.change_records(false, move |i, dir, live, boot| i.unclear(dir, live, boot, &keys)).await.unwrap_or_default();
            for key in put {
                match done.contains(&key) {
                    true => {
                        book.forget(&key);
                        restored.push(json!({ "key": key }));
                        returned.push(Found { id: super::commands::id_of(&key), name: named(&key), key, why: "" });
                    }
                    false => failed.push(json!({ "key": key, "error": code::GONE })),
                }
            }
        }
        if !opened.is_empty() || !returned.is_empty() {
            let _ = book.save(&self.opts.pty_dir);
            self.audit_clean(&who, &c, r.by_device, audit::via::CLEAN_UNDO, audit::decision::REOPENED, &opened, &returned);
            self.rescan.send_modify(|g| *g += 1);
        }
        c.told(json!({ "ok": true, "reopened": reopened, "restored": restored, "failed": failed }))
    }

    /// The audit line of a clean, or of one undone (spec §9).
    #[allow(clippy::too_many_arguments)]
    fn audit_clean(&self, who: &Cleaner, c: &super::commands::ByProcess, device: Option<String>, via: &str, decision: &str, live: &[Found], saved: &[Found]) {
        let term = |f: &Found| audit::Term { id: f.id.clone(), name: f.name.clone(), cwd: None };
        let caller = who.by.as_ref().map(|b| audit::Term { id: b.term.clone(), name: b.name.clone(), cwd: None });
        let person = who.by.is_none() && (device.is_some() || c.caller.is_none());
        let line = audit::Line {
            ts: audit::now_ms(),
            via: via.into(),
            who: if person { audit::who::PERSON } else { audit::who::TERM }.into(),
            device: device.filter(|_| person),
            caller,
            targets: live.iter().chain(saved).map(term).collect(),
            text: Some(format!("关掉 {} 个、拿掉 {} 个", live.len(), saved.len())),
            decision: decision.into(),
            host: who.host.then_some(true),
            ..Default::default()
        };
        self.gate.audit(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    use std::path::Path;

    #[test]
    fn the_book_keeps_30_days_and_500() {
        let d = tempfile::tempdir().unwrap();
        let mut b = Book::default();
        b.note("old", How::Forgot, NOW - 31 * 86_400);
        b.note("a", How::Closed, NOW - 30 * 86_400);
        assert_eq!((b.get("old"), b.get("a")), (Some(How::Forgot), Some(How::Closed)));
        b.note("b", How::Forgot, NOW);
        assert_eq!((b.get("old"), b.get("a"), b.get("b")), (None, Some(How::Closed), Some(How::Forgot)));
        for n in 0..BOOK_MAX {
            b.note(&format!("k{n:03}"), How::Closed, NOW + n as u64);
        }
        assert_eq!((b.0.len(), b.get("a"), b.get("b"), b.get("k000")), (BOOK_MAX, None, None, Some(How::Closed)));
        b.save(d.path()).unwrap();
        let again = Book::load(d.path());
        assert_eq!(again, b);
        b.forget("k000");
        assert_eq!(b.get("k000"), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.path().join(BOOK_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_bad_book_is_an_empty_one() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
        std::fs::write(d.path().join(BOOK_FILE), "{not json").unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
        std::fs::write(d.path().join(BOOK_FILE), r#"{"a":{"how":"lost","at":1}}"#).unwrap();
        assert_eq!(Book::load(d.path()), Book::default());
    }

    const NOW: u64 = 1_800_000_000;
    const HERE: &str = "123456789";

    fn status(key: &str, more: Value) -> Status {
        let mut v = json!({"v": 2, "name": key, "command": "zsh -l", "cols": 80, "rows": 24, "activity": NOW - 600, "viewers": 0,
            "pid": 7, "key": key, "say": true, "prompt": true, "shell": true, "fg": "zsh", "input": NOW - 600,
            "st": {"state": "idle", "seq": 1}});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        serde_json::from_value(v).unwrap()
    }

    fn id(key: &str) -> String {
        format!("term:pty:{key}")
    }

    fn no(_: &str) -> bool {
        false
    }

    fn cx<'a>(kept: &'a dyn Fn(&str) -> bool, adopted: &'a dyn Fn(&str) -> bool, carded: &'a dyn Fn(&str) -> bool) -> Ctx<'a> {
        Ctx { here: Some(HERE), host: None, host_name: None, caller: None, kept, adopted, carded, now: NOW, quiet: QUIET }
    }

    fn keys(f: &[Found]) -> Vec<&str> {
        f.iter().map(|f| f.key.as_str()).collect()
    }

    #[test]
    fn an_idle_shell_and_an_exited_program_are_empty() {
        let live = [status("a", json!({})), status("b", json!({"st": {"state": "done", "seq": 4}}))];
        let got = empty_live(&live, &cx(&no, &no, &no));
        assert_eq!(got, [
            Found { key: "a".into(), id: id("a"), name: "a".into(), why: why::IDLE },
            Found { key: "b".into(), id: id("b"), name: "b".into(), why: why::DONE },
        ]);
    }

    #[test]
    fn an_ai_waiting_is_never_empty() {
        for prog in ["claude", "codex", "agy", "opencode", "dsh-tui", "gemini", "node"] {
            let s = status("a", json!({"st": {"state": "done", "seq": 4}, "fg": prog, "shell": false, "activity": 0, "input": 0}));
            assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), [], "{prog}");
        }
        // A program in front, though the shell is said to be.
        let s = status("a", json!({"fg": "claude"}));
        assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn working_blocked_and_carded_are_not_empty() {
        for st in ["working", "blocked", "error"] {
            let s = status("a", json!({"st": {"state": st, "seq": 2}}));
            assert_eq!(empty_live(&[s], &cx(&no, &no, &no)), [], "{st}");
        }
        let carded = |t: &str| t == id("a");
        assert_eq!(empty_live(&[status("a", json!({}))], &cx(&no, &no, &carded)), []);
        assert_eq!(empty_live(&[status("a", json!({"need": "model"}))], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn kept_adopted_host_and_caller_are_not_empty() {
        let live = [status("a", json!({})), status("b", json!({})), status("c", json!({})), status("d", json!({})), status("e", json!({}))];
        let kept = |t: &str| t == id("a");
        let adopted = |t: &str| t == id("b");
        let (host, caller) = (id("c"), id("d"));
        let mut c = cx(&kept, &adopted, &no);
        (c.host, c.caller) = (Some(host.as_str()), Some(caller.as_str()));
        assert_eq!(keys(&empty_live(&live, &c)), ["e"]);
    }

    #[test]
    fn a_crew_whose_opener_lives_is_not_empty() {
        let by = |dev: &str, key: &str, name: &str| json!({"by": {"dev": dev, "term": id(key), "name": name}});
        let host = id("h");
        let mut c = cx(&no, &no, &no);
        (c.host, c.host_name) = (Some(host.as_str()), Some("森·太一"));
        let live = [
            status("h", json!({"st": {"state": "working", "seq": 1}})),
            status("p", json!({"st": {"state": "working", "seq": 1}})),
            // Opened by the Host; by one that lives; by the Host before it was opened again; on another device; by one gone.
            status("k1", by(HERE, "h", "森·太一")),
            status("k2", by(HERE, "p", "boss")),
            status("k3", by(HERE, "old", "森·太一")),
            status("k4", by("987654321", "gone", "far")),
            status("k5", by(HERE, "gone", "boss")),
        ];
        assert_eq!(keys(&empty_live(&live, &c)), ["k5"]);
    }

    #[test]
    fn someone_viewing_is_not_empty() {
        assert_eq!(empty_live(&[status("a", json!({"viewers": 1}))], &cx(&no, &no, &no)), []);
    }

    #[test]
    fn a_half_typed_line_is_not_empty() {
        assert_eq!(empty_live(&[status("a", json!({"prompt": false}))], &cx(&no, &no, &no)), []);
        // An old holder does not say: its state does.
        assert_eq!(keys(&empty_live(&[status("a", json!({"prompt": null}))], &cx(&no, &no, &no))), ["a"]);
    }

    #[test]
    fn a_new_shell_waits_three_minutes() {
        let c = cx(&no, &no, &no);
        for (k, at) in [("activity", NOW - QUIET + 1), ("input", NOW - QUIET + 1), ("typed", NOW - QUIET + 1)] {
            assert_eq!(empty_live(&[status("a", json!({k: at}))], &c), [], "{k}");
        }
        let old = json!({"activity": NOW - QUIET - 1, "input": NOW - QUIET - 1, "typed": NOW - QUIET - 1});
        assert_eq!(keys(&empty_live(&[status("a", old)], &c)), ["a"]);
    }

    #[test]
    fn no_state_or_no_key_is_not_empty() {
        let c = cx(&no, &no, &no);
        for more in [json!({"st": null}), json!({"key": null}), json!({"say": false}), json!({"shell": false}), json!({"fg": null})] {
            assert_eq!(empty_live(&[status("a", more.clone())], &c), [], "{more}");
        }
    }

    #[test]
    fn saved_ones_but_kept_adopted_and_starting() {
        let snap = |key: &str, more: Value| {
            let mut v = json!({"v": 1, "key": key, "name": format!("n-{key}"), "shell": "/bin/zsh", "saved": NOW - 60});
            for (k, x) in more.as_object().unwrap() {
                v[k] = x.clone();
            }
            serde_json::from_value::<Snapshot>(v).unwrap()
        };
        let saved = [
            snap("1796734500T01", json!({})),
            snap("1796734500T02", json!({})),
            snap("1796734500T03", json!({})),
            snap("1796734500T04", json!({})),
            snap("1796734500T05", json!({"cleared": true})),
            snap("1796734500T06", json!({"end": {"how": "ended", "at": NOW}})),
        ];
        let kept = |t: &str| t == id("1796734500T02");
        let adopted = |t: &str| t == id("1796734500T03");
        let starting = |k: &str| k == "1796734500T04";
        let got = empty_saved(&saved, &starting, &cx(&kept, &adopted, &no));
        assert_eq!(got, [Found { key: "1796734500T01".into(), id: id("1796734500T01"), name: "n-1796734500T01".into(), why: why::SAVED }]);
    }

    /// A holder at `pid`'s endpoint whose status is `status` (it may change); what it is asked, its status left out, comes out of
    /// the channel.
    #[cfg(unix)]
    fn fake_at(w: &Worker, pid: u32, more: Value) -> (std::sync::Arc<std::sync::Mutex<Value>>, tokio::sync::mpsc::UnboundedReceiver<String>) {
        use crate::pty::local;
        let dir = &w.opts.pty_dir;
        local::ensure_dirs(dir).unwrap();
        let token = local::token(dir).unwrap();
        let l = tokio::net::UnixListener::bind(local::endpoint_path(dir, pid).unwrap()).unwrap();
        let mut status = json!({"v": 2, "name": "n", "command": "zsh -l", "cols": 80, "rows": 24, "activity": 5, "viewers": 0,
            "pid": pid, "key": "0123456789abcdef", "reply": true, "prompt": true, "shell": true, "fg": "zsh",
            "st": {"state": "idle", "seq": 1}, "say": true});
        for (k, x) in more.as_object().unwrap() {
            status[k] = x.clone();
        }
        let status = std::sync::Arc::new(std::sync::Mutex::new(status));
        let (tx, ops) = tokio::sync::mpsc::unbounded_channel();
        let told = status.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let head = local::read_head(&mut tokio::io::BufReader::new(&mut s), &token).await.unwrap();
                let answer = match head.op.as_str() {
                    "status" => told.lock().unwrap().to_string(),
                    _ => json!({ "ok": true }).to_string(),
                };
                if head.op != "status" {
                    let _ = tx.send(head.op);
                }
                let _ = tokio::io::AsyncWriteExt::write_all(&mut s, format!("{answer}\n").as_bytes()).await;
            }
        });
        (status, ops)
    }

    #[cfg(unix)]
    struct Dev {
        _d: tempfile::TempDir,
        root: PathBuf,
        w: Worker,
    }

    #[cfg(unix)]
    fn dev() -> Dev {
        let d = tempfile::Builder::new().prefix("rc").tempdir_in("/tmp").unwrap();
        let mut opts = super::super::ServeOpts::new(d.path().join("term.json"));
        opts.launch_with = Some("/usr/bin/true".into());
        let root = d.path().join("root");
        opts.data_root = Some(root.clone());
        let w = Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0);
        Dev { _d: d, root, w }
    }

    #[cfg(unix)]
    fn ops(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> Vec<String> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[cfg(unix)]
    fn audit_lines(root: &Path) -> Vec<audit::Line> {
        let Ok(files) = std::fs::read_dir(audit::dir(root)) else { return Vec::new() };
        let mut lines: Vec<audit::Line> = files
            .flatten()
            .flat_map(|f| std::fs::read_to_string(f.path()).unwrap_or_default().lines().map(String::from).collect::<Vec<_>>())
            .map(|l| serde_json::from_str(&l).unwrap())
            .collect();
        lines.sort_by_key(|l| l.ts);
        lines
    }

    #[cfg(unix)]
    const KEY: &str = "0123456789abcdef";
    #[cfg(unix)]
    const OTHER_KEY: &str = "00000000000000aa";

    #[cfg(unix)]
    fn here_req(caller: Option<&str>) -> CleanReq {
        CleanReq { here: Some(HERE.into()), caller: caller.map(|t| Caller { dev: HERE.into(), term: t.into() }), ..Default::default() }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn dry_run_lists_and_ends_nothing() {
        let d = dev();
        let (_st, mut rx) = fake_at(&d.w, std::process::id(), json!({}));
        let v = d.w.clean(CleanReq { dry: true, ..here_req(None) }).await;
        assert_eq!(v["terms"][0]["key"], KEY, "{v}");
        assert_eq!(v["terms"][0]["why"], why::IDLE);
        assert_eq!((v["saved"].as_array().map(Vec::len), v.get("closed")), (Some(0), None));
        assert_eq!(ops(&mut rx), Vec::<String>::new());
        assert_eq!(audit_lines(&d.root), []);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn clean_ends_an_empty_shell_and_notes_it() {
        let d = dev();
        let (_st, mut rx) = fake_at(&d.w, std::process::id(), json!({"name": "临时"}));
        let v = d.w.clean(here_req(None)).await;
        assert_eq!((v["ok"].clone(), v["closed"][0]["key"].clone(), v["closed"][0]["name"].clone()), (json!(true), json!(KEY), json!("临时")), "{v}");
        assert_eq!(ops(&mut rx), ["end"]);
        assert_eq!(Book::load(&d.w.opts.pty_dir).get(KEY), Some(How::Closed));
        let lines = audit_lines(&d.root);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let l = &lines[0];
        assert_eq!((l.via.as_str(), l.who.as_str(), l.decision.as_str()), (audit::via::CLEAN, audit::who::PERSON, audit::decision::CLOSED));
        assert_eq!(l.targets, [audit::Term { id: format!("term:pty:{KEY}"), name: "临时".into(), cwd: None }]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_host_ends_the_owners_empty_shell_but_end_still_says_5() {
        let d = dev();
        let host = format!("term:pty:{OTHER_KEY}");
        let (_o, mut owner) = fake_at(&d.w, std::process::id(), json!({}));
        let (_h, _) = fake_at(&d.w, std::os::unix::process::parent_id(), json!({"key": OTHER_KEY, "name": "森·太一", "fg": "claude", "shell": false,
            "st": {"state": "working", "seq": 3}}));
        *super::super::lock(&d.w.host) = Some(host.clone());
        let caller = Caller { dev: HERE.into(), term: host.clone() };
        let refused = d.w.end_own(super::super::commands::Asker::new(HERE, Some(&caller), None), &format!("term:pty:{KEY}"), false).await;
        assert_eq!(refused, json!({"error": code::NOT_OWN, "term": format!("term:pty:{KEY}")}));
        let v = d.w.clean(here_req(Some(&host))).await;
        assert_eq!(v["closed"][0]["key"], KEY, "{v}");
        assert_eq!(ops(&mut owner), ["end"]);
        let l = &audit_lines(&d.root)[0];
        assert_eq!((l.who.as_str(), l.host, l.caller.as_ref().map(|c| c.name.as_str())), (audit::who::TERM, Some(true), Some("森·太一")));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_crew_may_only_look() {
        let d = dev();
        let crew = format!("term:pty:{OTHER_KEY}");
        let (_o, mut owner) = fake_at(&d.w, std::process::id(), json!({}));
        let (_c, _) = fake_at(&d.w, std::os::unix::process::parent_id(), json!({"key": OTHER_KEY, "fg": "claude", "shell": false,
            "st": {"state": "working", "seq": 3}, "by": {"dev": HERE, "term": "term:pty:gone", "name": "boss"}}));
        let v = d.w.clean(CleanReq { dry: true, ..here_req(Some(&crew)) }).await;
        assert_eq!(v["terms"][0]["key"], KEY, "{v}");
        assert_eq!(d.w.clean(here_req(Some(&crew))).await, json!({"error": code::ONLY_HOST}));
        assert_eq!(ops(&mut owner), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_crew_without_its_name_is_found_by_its_process() {
        let d = dev();
        let (_c, _) = fake_at(&d.w, std::os::unix::process::parent_id(), json!({"key": OTHER_KEY, "fg": "claude", "shell": false,
            "st": {"state": "working", "seq": 3}, "by": {"dev": HERE, "term": "term:pty:gone", "name": "boss"}}));
        let v = d.w.clean(CleanReq { caller_pid: Some(std::process::id()), ..here_req(None) }).await;
        assert_eq!(v, json!({"error": code::ONLY_HOST}));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn another_device_may_only_look() {
        let d = dev();
        let (_o, mut rx) = fake_at(&d.w, std::process::id(), json!({}));
        let far = || CleanReq {
            here: Some(HERE.into()),
            caller: Some(Caller { dev: "987654321".into(), term: "term:pty:far".into() }),
            far: Some(Far { name: "far".into(), gone: None }),
            ..Default::default()
        };
        assert_eq!(d.w.clean(CleanReq { dry: true, ..far() }).await["terms"][0]["key"], KEY);
        assert_eq!(d.w.clean(far()).await, json!({"error": code::FAR_CLEAN}));
        let undo = UndoReq { here: Some(HERE.into()), far: Some(Far { name: "far".into(), gone: None }),
            caller: Some(Caller { dev: "987654321".into(), term: "term:pty:far".into() }), keys: vec![KEY.into()], ..Default::default() };
        assert_eq!(d.w.clean_undo(undo).await, json!({"error": code::FAR_CLEAN}));
        assert_eq!(ops(&mut rx), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_pick_that_changed_is_skipped() {
        let d = dev();
        let (st, mut rx) = fake_at(&d.w, std::process::id(), json!({}));
        let id = format!("term:pty:{KEY}");
        let listed = d.w.clean(CleanReq { dry: true, person: true, ..Default::default() }).await;
        assert_eq!(listed["terms"][0]["id"], id.as_str());
        st.lock().unwrap()["st"] = json!({"state": "working", "seq": 2});
        let v = d.w.clean(CleanReq { person: true, terms: Some(vec![id.clone()]), keys: Some(vec![]), ..Default::default() }).await;
        assert_eq!((v["closed"].clone(), v["skipped"][0]["id"].clone(), v["skipped"][0]["why"].clone()), (json!([]), json!(id), json!(CHANGED)), "{v}");
        assert_eq!(ops(&mut rx), Vec::<String>::new());
        assert_eq!(audit_lines(&d.root), []);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_person_with_no_picks_closes_nothing() {
        let d = dev();
        let (_st, mut rx) = fake_at(&d.w, std::process::id(), json!({}));
        let v = d.w.clean(CleanReq { person: true, by_device: Some("234567891".into()), ..Default::default() }).await;
        assert_eq!(v, json!({"ok": true, "closed": [], "forgot": [], "skipped": []}));
        assert_eq!(ops(&mut rx), Vec::<String>::new());
        // With the pick it is closed, and the line says at which device the person was.
        let v = d.w.clean(CleanReq { person: true, by_device: Some("234567891".into()), terms: Some(vec![KEY.into()]), ..Default::default() }).await;
        assert_eq!(v["closed"][0]["key"], KEY, "{v}");
        assert_eq!(audit_lines(&d.root)[0].device.as_deref(), Some("234567891"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn saved_ones_are_taken_out_and_put_back() {
        let d = dev();
        let dir = d.w.opts.pty_dir.clone();
        crate::pty::local::ensure_dirs(&dir).unwrap();
        let now = super::super::unix_now();
        let snap = |key: &str, name: &str| {
            serde_json::from_value::<Snapshot>(json!({"v": 1, "key": key, "name": name, "shell": "/bin/zsh", "saved": now - 60, "started": now - 120})).unwrap()
        };
        crate::pty::saved::write(&dir, &snap(KEY, "断了的")).unwrap();
        crate::pty::saved::write(&dir, &snap(OTHER_KEY, "常驻的")).unwrap();
        super::super::lock(&d.w.kept).insert(format!("term:pty:{OTHER_KEY}"));
        let listed = d.w.clean(CleanReq { dry: true, ..here_req(None) }).await;
        assert_eq!(listed["saved"], json!([{"key": KEY, "id": format!("term:pty:{KEY}"), "name": "断了的", "why": why::SAVED}]), "{listed}");
        let v = d.w.clean(here_req(None)).await;
        assert_eq!(v["forgot"][0]["key"], KEY, "{v}");
        assert!(crate::pty::saved::read(&dir, KEY).unwrap().cleared);
        assert!(!crate::pty::saved::read(&dir, OTHER_KEY).unwrap().cleared);
        assert_eq!(Book::load(&dir).get(KEY), Some(How::Forgot));
        let undo = d.w.clean_undo(UndoReq { here: Some(HERE.into()), keys: vec![KEY.into()], ..Default::default() }).await;
        assert_eq!(undo, json!({"ok": true, "reopened": [], "restored": [{"key": KEY}], "failed": []}));
        assert!(!crate::pty::saved::read(&dir, KEY).unwrap().cleared);
        assert_eq!(Book::load(&dir).get(KEY), None);
        let lines = audit_lines(&d.root);
        assert_eq!(lines.iter().map(|l| l.via.as_str()).collect::<Vec<_>>(), [audit::via::CLEAN, audit::via::CLEAN_UNDO]);
        assert_eq!(lines[1].decision, audit::decision::REOPENED);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn undo_takes_only_what_clean_did() {
        let d = dev();
        let v = d.w.clean_undo(UndoReq { here: Some(HERE.into()), keys: vec![KEY.into(), KEY.into()], ..Default::default() }).await;
        assert_eq!(v, json!({"ok": true, "reopened": [], "restored": [], "failed": [{"key": KEY, "error": code::NOT_CLEANED}]}));
        assert_eq!(audit_lines(&d.root), []);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_list_says_clean() {
        let d = dev();
        let list = d.w.list().await;
        assert!(list.hosts[0].clean);
    }
}
