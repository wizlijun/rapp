//! The security event ledger (spec 2026-12-28-rapp-security-patrol-design §7.2.1): what devices did on this machine
//! that matters for the security check, one JSON line each (`rapp_sec::event::Event`), in `<dir>/events-YYYY-MM-DD.jsonl`
//! by UTC day. Kept for `KEEP_DAYS`; a day holds at most `DAY_MAX`, after which its events are only counted (a
//! `dropped` line, which the coverage says), bar what matters most (`kept_past_cap`), which has `RESERVE` more. Wrong
//! passwords and other refused trusts are summed: past `AGG_AFTER` of one device (or address range) in an hour, they
//! are one line with `n`, written when the hour ends or the ledger is read, so a flood of them neither fills the day
//! nor hides a later login. The day's file stays open. Written beside the `service.log` lines it mirrors, never parsed out of them. Writing is best
//! effort: a ledger that cannot be written never stops a request.
//!
//! The lines name addresses, device names and fingerprints: they stay on this machine (spec §6.6).

use crate::state::Peer;
use rapp_sec::event::{cut, parse_lines, tier_of, Event, Tier};
use rapp_sec::finding::{merge, rank};
use rapp_sec::local::{local, Count, Local};
use rapp_sec::time;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// A day's file is not written past this many bytes (bar its last `dropped` line).
pub const DAY_MAX: u64 = 2 * 1024 * 1024;
/// What matters most (`kept_past_cap`) is still written this many bytes past `DAY_MAX`.
pub const RESERVE: u64 = 512 * 1024;
/// Refused trusts of one device (or address range) in an hour written each as it is; the rest are summed in one line.
pub const AGG_AFTER: u32 = 20;
/// The most devices (or ranges) an hour's refused trusts are summed for; past it they are written as they are.
const AGG_KEYS: usize = 4096;
/// Files of days further back than this are removed.
pub const KEEP_DAYS: u64 = 30;
/// A successful `logs` read is polled: one line per device in this many seconds.
pub const LOGS_EVERY: u64 = 600;
const DAY: u64 = 86_400;
/// Above this many remembered `logs` readers, the ones not seen within `LOGS_EVERY` are forgotten.
const LOGS_KEEP: usize = 1024;

/// The evidence source of what this machine's own ledger shows.
pub const SOURCE: &str = "本机";
/// The evidence source of what the prelogin ledger (Windows, macOS) shows (spec §7.2.7).
pub const PRELOGIN_SOURCE: &str = "登录前那份账";
/// In the coverage when the prelogin ledger is there but cannot be read.
pub const PRELOGIN_UNREADABLE: &str = "登录前那份账读不到";
/// The `src` of events out of the prelogin ledger.
pub const PRELOGIN: &str = "prelogin";

/// Where the service before anyone logs in keeps its ledger on Windows (`%ProgramData%\rapp\sec`, readable by the
/// owner; `rapp-svc` points it there with `RAPP_SEC_EVENTS_DIR`).
#[cfg(windows)]
pub fn prelogin_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData").filter(|v| !v.is_empty()).map(PathBuf::from);
    base.unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")).join("rapp").join("sec")
}

/// Where the service before anyone logs in keeps its ledger on macOS (`/Library/Application Support/rapp/sec`, root's;
/// the owner reads it through an ACL; `rapp-daemon` points it there with `RAPP_SEC_EVENTS_DIR`, so root never writes
/// into the owner's data root).
#[cfg(target_os = "macos")]
pub fn prelogin_dir() -> PathBuf {
    PathBuf::from(rapp_svc_macos::paths::SEC_DIR)
}

/// The prelogin ledger a new `Ledger` reads besides its own: Windows' or macOS' (never in unit tests, which inject
/// theirs).
fn default_prelogin() -> Option<PathBuf> {
    #[cfg(all(any(windows, target_os = "macos"), not(test)))]
    return Some(prelogin_dir());
    #[cfg(not(all(any(windows, target_os = "macos"), not(test))))]
    None
}

/// `RAPP_SEC_EVENTS_DIR` when set, else `<home>/sec` (`home` is the service's `<RAPP_HOME>/local`).
pub fn dir(home: &Path) -> PathBuf {
    match std::env::var_os("RAPP_SEC_EVENTS_DIR").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => home.join("sec"),
    }
}

fn file_of(dir: &Path, day: &str) -> PathBuf {
    dir.join(format!("events-{day}.jsonl"))
}

/// The day of a ledger file's name: `events-2026-12-30.jsonl` → `2026-12-30`.
fn day_of_file(name: &str) -> Option<&str> {
    name.strip_prefix("events-")?.strip_suffix(".jsonl").filter(|d| d.len() == 10)
}

/// The Unix seconds of a day's start.
fn day_start(day: &str) -> Option<u64> {
    time::parse(&format!("{day}T00:00:00Z"))
}

/// What refused trusts are summed by: the event, the reason, the device (or address range).
type AggKey = (String, String, String);

#[derive(Default)]
struct Inner {
    /// The UTC day written to now (blank before the first event), the size of its file, and the file, open.
    day: String,
    size: u64,
    file: Option<fs::File>,
    /// The day's file reached `DAY_MAX`: its events are only counted, bar what matters most.
    full: bool,
    /// The hour (its start) of the refused trusts summed now; how many of each key it saw, and the sums not written.
    hour: u64,
    seen: HashMap<AggKey, u32>,
    agg: BTreeMap<AggKey, Event>,
    /// Events counted since the last `dropped` line, and the time of the last of them.
    dropped: u64,
    last_t: String,
    /// When each device's successful `logs` read was last kept, by fp8 (or address).
    logs: HashMap<String, u64>,
}

/// The ledger read besides this one.
enum Prelogin {
    None,
    /// Another directory, read only.
    Other(PathBuf),
    /// This ledger is the prelogin one (the service before anyone logs in).
    Own,
}

pub struct Ledger {
    dir: PathBuf,
    /// False for the prelogin service without a ledger folder of its own: it never writes into the owner's data root.
    write: bool,
    prelogin: Prelogin,
    inner: Mutex<Inner>,
}

fn same_dir(a: &Path, b: &Path) -> bool {
    a == b || (cfg!(windows) && a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()))
}

/// The events of `dir` from `since` on, oldest file first, and whether some of it could not be read (a missing
/// directory is only empty).
fn read_from(dir: &Path, since: u64) -> (Vec<Event>, bool) {
    let first = time::day(since);
    let list = match fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) => return (Vec::new(), e.kind() != std::io::ErrorKind::NotFound),
    };
    let mut days: Vec<(String, PathBuf)> = list
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let day = day_of_file(&name)?.to_string();
            (day >= first).then(|| (day, e.path()))
        })
        .collect();
    days.sort();
    let (mut out, mut unreadable) = (Vec::new(), false);
    for (_, path) in days {
        match fs::read_to_string(&path) {
            Ok(text) => out.extend(parse_lines(&text).into_iter().filter(|e| time::parse(&e.t).is_some_and(|t| t >= since))),
            Err(e) => unreadable |= e.kind() != std::io::ErrorKind::NotFound,
        }
    }
    (out, unreadable)
}

fn mark_prelogin(events: &mut [Event]) {
    for e in events {
        e.src = Some(PRELOGIN.into());
    }
}

type CountKey = (String, String, String, String, String);

/// `b`'s findings and counts added to `a`'s: a finding of the same id is one (`finding::merge`), counts of the same
/// hour, device, range, kind and result are summed.
fn join(a: &mut Local, b: Local) {
    for f in b.findings {
        match a.findings.iter().position(|o| o.id == f.id) {
            Some(i) => {
                let o = a.findings.swap_remove(i);
                a.findings.push(merge(o, f));
            }
            None => a.findings.push(f),
        }
    }
    a.findings.sort_by(|x, y| rank(&y.level).cmp(&rank(&x.level)).then(x.first.cmp(&y.first)).then(x.id.cmp(&y.id)));
    let mut counts: BTreeMap<CountKey, Count> = BTreeMap::new();
    for c in a.counts.drain(..).chain(b.counts) {
        let key = (c.hour.clone(), c.fp8.clone(), c.ip2.clone(), c.kind.clone(), c.result.clone());
        match counts.get_mut(&key) {
            Some(o) => {
                o.n = o.n.saturating_add(c.n);
                o.name = o.name.take().or(c.name);
            }
            None => {
                counts.insert(key, c);
            }
        }
    }
    a.counts = counts.into_values().collect();
    a.coverage.extend(b.coverage);
}

/// `path` opened to append, made `0600` when it is new.
fn open_append(path: &Path) -> std::io::Result<fs::File> {
    let mut open = fs::OpenOptions::new();
    open.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(path)
}

/// What is still written when the day is full (up to `RESERVE` more): a trust that went through, a session, a
/// forward, the password locked or changed, what the relay said.
pub fn kept_past_cap(e: &Event) -> bool {
    match e.ev.as_str() {
        "trust" => e.result.as_deref() != Some("refused"),
        "session_start" | "forward_open" | "password_locked" | "password_changed" => true,
        ev => ev.starts_with("relay_"),
    }
}

/// What a refused trust is summed by; None for any other event.
fn agg_key(e: &Event) -> Option<AggKey> {
    if e.ev != "trust" || e.result.as_deref() != Some("refused") {
        return None;
    }
    let who = e.fp8.clone().filter(|f| !f.is_empty()).unwrap_or_else(|| e.peer.as_deref().map(|p| rapp_sec::digest::ip2(&rapp_sec::digest::ip_of(p))).unwrap_or_default());
    Some((e.ev.clone(), e.reason.clone().unwrap_or_default(), who))
}

/// The coverage of the `dropped` lines in `events`: a line per day, `what` (the ledger's name) and how many went
/// uncounted; `today` (`YYYY-MM-DD`) is said so.
pub fn dropped_lines(events: &[Event], today: &str, what: &str) -> Vec<String> {
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for e in events.iter().filter(|e| e.ev == "dropped") {
        let Some(t) = time::parse(&e.t) else { continue };
        let n = by.entry(time::day(t)).or_default();
        *n = n.saturating_add(e.n);
    }
    by.into_iter()
        .map(|(day, n)| match day.as_str() {
            d if d == today => format!("{what}今天满了，有 {n} 条没记"),
            d => format!("{what} {} 满了，有 {n} 条没记", d.get(5..).unwrap_or(d)),
        })
        .collect()
}

fn make_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir)
}

/// A successful `logs` read: kept once per device per `LOGS_EVERY`.
fn logs_key(e: &Event) -> Option<String> {
    if e.ev != "request" || e.op.as_deref() != Some("logs") || e.result.as_deref() != Some("ok") {
        return None;
    }
    e.fp8.clone().or_else(|| e.peer.clone())
}

impl Ledger {
    pub fn new(dir: PathBuf) -> Ledger {
        Ledger { dir, write: true, prelogin: Prelogin::None, inner: Mutex::default() }.with_prelogin(default_prelogin())
    }

    /// The `--prelogin` service's ledger: `RAPP_SEC_EVENTS_DIR` when `rapp-svc` or `rapp-daemon` gave one; else
    /// one that keeps nothing, as `home` is the owner's data root, which prelogin must leave untouched.
    pub fn for_prelogin(home: &Path) -> Ledger {
        Ledger::for_prelogin_in(std::env::var_os("RAPP_SEC_EVENTS_DIR").filter(|d| !d.is_empty()).map(PathBuf::from), home)
    }

    fn for_prelogin_in(own: Option<PathBuf>, home: &Path) -> Ledger {
        match own {
            Some(d) => Ledger::new(d),
            None => Ledger { dir: home.join("sec"), write: false, prelogin: Prelogin::None, inner: Mutex::default() },
        }
    }

    /// Reads the prelogin ledger in `dir` besides this one (`None`: no other); `dir` being this ledger's own makes
    /// this the prelogin ledger.
    pub fn with_prelogin(mut self, dir: Option<PathBuf>) -> Ledger {
        self.prelogin = match dir {
            None => Prelogin::None,
            Some(d) if same_dir(&d, &self.dir) => Prelogin::Own,
            Some(d) => Prelogin::Other(d),
        };
        self
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes `e` into the file of its day. Events without a readable `t` are left out.
    pub fn add(&self, e: Event) {
        if !self.write {
            return;
        }
        let Some(secs) = time::parse(&e.t) else { return };
        let mut inner = self.lock();
        if let Some(key) = logs_key(&e) {
            if inner.logs.get(&key).is_some_and(|&last| secs >= last && secs - last < LOGS_EVERY) {
                return;
            }
            if inner.logs.len() >= LOGS_KEEP {
                inner.logs.retain(|_, last| secs.saturating_sub(*last) < LOGS_EVERY);
            }
            inner.logs.insert(key, secs);
        }
        let hour = secs - secs % 3600;
        if inner.hour != hour {
            self.write_agg(&mut inner);
            inner.hour = hour;
        }
        let day = time::day(secs);
        if inner.day != day {
            self.write_dropped(&mut inner);
            self.start_day(&mut inner, &day, secs);
        }
        if let Some(key) = agg_key(&e) {
            if inner.seen.len() < AGG_KEYS || inner.seen.contains_key(&key) {
                let seen = inner.seen.entry(key.clone()).or_default();
                *seen = seen.saturating_add(1);
                if *seen > AGG_AFTER {
                    match inner.agg.get_mut(&key) {
                        Some(sum) => sum.n = sum.n.saturating_add(e.n.max(1)),
                        None => {
                            inner.agg.insert(key, e);
                        }
                    }
                    return;
                }
            }
        }
        self.put(&mut inner, e);
    }

    /// Writes `e` into the day's file, or only counts it when the day is full.
    fn put(&self, inner: &mut Inner, e: Event) {
        let Ok(mut line) = serde_json::to_string(&e) else { return };
        line.push('\n');
        let kept = kept_past_cap(&e);
        if inner.full && !kept {
            return Self::count(inner, e);
        }
        if inner.size + line.len() as u64 > if kept { DAY_MAX + RESERVE } else { DAY_MAX } {
            inner.full |= !kept;
            return Self::count(inner, e);
        }
        if self.write(inner, &line) {
            inner.size += line.len() as u64;
        }
    }

    /// Appends `line` to the day's file, opened when it is not yet.
    fn write(&self, inner: &mut Inner, line: &str) -> bool {
        if inner.file.is_none() && !inner.day.is_empty() {
            inner.file = open_append(&file_of(&self.dir, &inner.day)).ok();
        }
        let Some(f) = inner.file.as_mut() else { return false };
        if f.write_all(line.as_bytes()).is_ok() {
            return true;
        }
        inner.file = None;
        false
    }

    /// The hour's sums of refused trusts, written; the hour's tally starts again.
    fn write_agg(&self, inner: &mut Inner) {
        inner.seen.clear();
        for e in std::mem::take(&mut inner.agg).into_values() {
            self.put(inner, e);
        }
    }

    fn count(inner: &mut Inner, e: Event) {
        inner.dropped = inner.dropped.saturating_add(e.n.max(1));
        inner.last_t = e.t;
    }

    /// The first event of `day` in this run: its file's size so far, and the files past `KEEP_DAYS` removed.
    fn start_day(&self, inner: &mut Inner, day: &str, secs: u64) {
        let _ = make_dir(&self.dir);
        inner.day = day.to_string();
        inner.size = fs::metadata(file_of(&self.dir, day)).map_or(0, |m| m.len());
        inner.file = open_append(&file_of(&self.dir, day)).ok();
        inner.full = false;
        let oldest = (secs - secs % DAY).saturating_sub(KEEP_DAYS * DAY);
        let Ok(list) = fs::read_dir(&self.dir) else { return };
        for entry in list.flatten() {
            let name = entry.file_name();
            let old = name.to_str().and_then(day_of_file).and_then(day_start).is_some_and(|d| d < oldest);
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// The events counted and not written go in one `dropped` line at the end of their day's file.
    fn write_dropped(&self, inner: &mut Inner) {
        if inner.dropped == 0 || inner.day.is_empty() {
            return;
        }
        let mut e = Event::new(&inner.last_t, "dropped");
        e.n = inner.dropped;
        let Ok(mut line) = serde_json::to_string(&e) else { return };
        line.push('\n');
        if self.write(inner, &line) {
            inner.size += line.len() as u64;
            inner.dropped = 0;
        }
    }

    /// Writes what was only summed or counted so far (before a read, when the service stops).
    pub fn flush(&self) {
        let mut inner = self.lock();
        let mut agg = std::mem::take(&mut inner.agg);
        // The hour's tally goes on: what comes later this hour is summed again.
        for e in std::mem::take(&mut agg).into_values() {
            self.put(&mut inner, e);
        }
        self.write_dropped(&mut inner);
    }

    /// From `since` on: this ledger's events, the prelogin ones (`src` = `prelogin`), and whether the prelogin
    /// ledger is there but could not be read.
    fn gather(&self, since: u64) -> (Vec<Event>, Vec<Event>, bool) {
        self.flush();
        let (mut own, _) = read_from(&self.dir, since);
        match &self.prelogin {
            Prelogin::None => (own, Vec::new(), false),
            Prelogin::Own => {
                mark_prelogin(&mut own);
                (Vec::new(), own, false)
            }
            Prelogin::Other(dir) => {
                let (mut pre, unreadable) = read_from(dir, since);
                mark_prelogin(&mut pre);
                (own, pre, unreadable)
            }
        }
    }

    /// The events from `since` (Unix seconds) on, oldest first, the counted ones and the prelogin ledger's
    /// (`src` = `prelogin`) included.
    pub fn read(&self, since: u64) -> Vec<Event> {
        let (mut out, pre, _) = self.gather(since);
        out.extend(pre);
        // Sums are written after the lines of their hour: oldest first all the same.
        out.sort_by_key(|e| time::parse(&e.t).unwrap_or(0));
        out
    }

    /// What this machine answers `sec_findings` with: `rapp_sec::local::local` of its ledger (evidence `SOURCE`)
    /// and of the prelogin one (evidence `PRELOGIN_SOURCE`) together; a prelogin ledger that cannot be read is in
    /// the coverage (`PRELOGIN_UNREADABLE`). The caller fills in `device`.
    pub fn local(&self, since: u64) -> Local {
        let (own, pre, unreadable) = self.gather(since);
        let mut out = local(&own, since, SOURCE);
        if !pre.is_empty() {
            join(&mut out, local(&pre, since, PRELOGIN_SOURCE));
        }
        if unreadable {
            out.coverage.push(PRELOGIN_UNREADABLE.into());
        }
        let today = time::day(time::now());
        out.coverage.extend(dropped_lines(&own, &today, "本机的账"));
        out.coverage.extend(dropped_lines(&pre, &today, PRELOGIN_SOURCE));
        out
    }
}

impl Drop for Ledger {
    fn drop(&mut self) {
        self.flush();
    }
}

/// An event of `ev` now, by nobody in particular (this machine, the relay).
pub fn now_event(ev: &str) -> Event {
    Event::new(&time::format(time::now()), ev)
}

/// An event of `ev` now by `peer`: its fp8, address, path, ID and name (cut to `NAME_MAX`).
pub fn event_of(peer: &Peer, ev: &str) -> Event {
    let mut e = now_event(ev);
    e.fp8 = peer.fp.map(|f| f.short());
    e.peer = Some(peer.addr.clone());
    e.path = Some(peer.path.to_string());
    e.id = peer.id.as_deref().map(cut);
    e.name = peer.name.as_deref().map(cut);
    e
}

/// A `trust` refused for `reason` (cut to `NAME_MAX`).
pub fn refused(peer: &Peer, reason: &str) -> Event {
    let mut e = event_of(peer, "trust");
    (e.result, e.reason) = (Some("refused".into()), Some(cut(reason)));
    e
}

/// A `request` of `what` (`{"op",…}`, as `peer::log_request` writes it) that ended in `result` ("ok" or the error);
/// None for what only lists (`Tier::List`), which is not kept.
pub fn request(peer: &Peer, what: &Value, result: &str) -> Option<Event> {
    let op = what["op"].as_str()?;
    let tier = tier_of(op);
    if tier == Tier::List {
        return None;
    }
    let mut e = event_of(peer, "request");
    (e.op, e.tier, e.result) = (Some(cut(op)), Some(tier), Some(cut(result)));
    e.port = what["port"].as_u64().and_then(|p| u16::try_from(p).ok());
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_wire::Fp;
    use serde_json::json;

    /// 2026-12-30T00:00:00Z.
    const T0: u64 = 1_798_588_800;
    const FP: &str = "90b4b70c00000000000000000000000000000000000000000000000000000000";

    fn peer(name: &str) -> Peer {
        Peer { addr: "27.38.1.2:5000".into(), name: Some(name.into()), id: Some("938893344".into()), path: "relay", fp: Some(FP.parse::<Fp>().unwrap()), guest: false }
    }

    fn at(t: u64, ev: &str) -> Event {
        Event::new(&time::format(t), ev)
    }

    fn logs(t: u64, fp8: &str, result: &str) -> Event {
        let mut e = at(t, "request");
        (e.fp8, e.op, e.tier, e.result) = (Some(fp8.into()), Some("logs".into()), Some(Tier::Files), Some(result.into()));
        e
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    #[test]
    fn ledger_writes_one_file_a_day_and_reads_back() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("sec");
        let l = Ledger::new(dir.clone());
        l.add(at(T0 + 60, "password_changed"));
        l.add(at(T0 + 120, "share"));
        l.add(at(T0 + DAY + 5, "relay_bad_key"));
        assert_eq!(files(&dir), ["events-2026-12-30.jsonl", "events-2026-12-31.jsonl"]);
        let evs: Vec<String> = l.read(T0).into_iter().map(|e| e.ev).collect();
        assert_eq!(evs, ["password_changed", "share", "relay_bad_key"]);
        let evs: Vec<String> = l.read(T0 + 100).into_iter().map(|e| e.ev).collect();
        assert_eq!(evs, ["share", "relay_bad_key"]);
        assert_eq!(l.read(T0 + DAY).len(), 1);
        // A new service reads what the last one wrote.
        drop(l);
        assert_eq!(Ledger::new(dir.clone()).read(T0).len(), 3);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("events-2026-12-30.jsonl")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Somewhere it cannot write: nothing breaks.
        let file = t.path().join("a-file");
        fs::write(&file, "x").unwrap();
        let l = Ledger::new(file.join("sec"));
        l.add(at(T0, "share"));
        assert!(l.read(T0).is_empty());
    }

    #[test]
    fn ledger_caps_a_day_at_2mb() {
        let t = tempfile::tempdir().unwrap();
        let l = Ledger::new(t.path().to_path_buf());
        let reason = "x".repeat(1000);
        let n = 3 * 1024;
        // Each from a key of its own (an attacker that makes a new one each time): none are summed.
        for i in 0..n {
            let mut e = at(T0 + i, "trust");
            (e.fp8, e.result, e.reason) = (Some(format!("{i:08x}")), Some("refused".into()), Some(reason.clone()));
            l.add(e);
        }
        let got = l.read(T0);
        let last = got.last().unwrap();
        assert_eq!(last.ev, "dropped");
        let kept = got.iter().filter(|e| e.ev == "trust").count() as u64;
        assert_eq!(kept + last.n, n, "every event is either kept or counted");
        assert!(last.n > 900, "{}", last.n);
        let size = fs::metadata(t.path().join("events-2026-12-30.jsonl")).unwrap().len();
        let dropped_line = serde_json::to_string(last).unwrap().len() as u64 + 1;
        assert!(size <= DAY_MAX + dropped_line, "{size}");
        // Reading again writes no second line; more drops come in one more line.
        assert_eq!(l.read(T0).len(), got.len());
        l.add(at(T0 + n, "share"));
        let again = l.read(T0);
        assert_eq!((again.len(), again.last().unwrap().n), (got.len() + 1, 1));
        // The next day starts afresh.
        l.add(at(T0 + DAY, "share"));
        assert_eq!(l.read(T0 + DAY).len(), 1);
    }

    #[test]
    fn what_matters_is_kept_after_the_cap() {
        let t = tempfile::tempdir().unwrap();
        let l = Ledger::new(t.path().to_path_buf());
        let reason = "x".repeat(1000);
        for i in 0..3 * 1024 {
            let mut e = at(T0 + i, "trust");
            (e.fp8, e.result, e.reason) = (Some(format!("{i:08x}")), Some("refused".into()), Some(reason.clone()));
            l.add(e);
        }
        let later = T0 + 3600;
        let mut ok = at(later, "trust");
        (ok.fp8, ok.peer, ok.result) = (Some("cafebabe".into()), Some("27.38.1.2:5000".into()), Some("logged_in".into()));
        let mut keep = vec![ok];
        for ev in ["session_start", "forward_open", "password_locked", "password_changed", "relay_revoked", "relay_bad_key"] {
            keep.push(at(later + 1, ev));
        }
        for e in keep.iter().cloned() {
            l.add(e);
        }
        l.add(at(later + 2, "share"));
        let got = l.read(later);
        let evs: Vec<&str> = got.iter().map(|e| e.ev.as_str()).collect();
        assert_eq!(evs[..keep.len()], keep.iter().map(|e| e.ev.as_str()).collect::<Vec<_>>()[..], "{evs:?}");
        assert_eq!(got[0].fp8.as_deref(), Some("cafebabe"), "with who and from where");
        assert_eq!(got.last().unwrap().ev, "dropped", "the rest is only counted");
        assert!(!evs.contains(&"share"));
        let size = fs::metadata(t.path().join("events-2026-12-30.jsonl")).unwrap().len();
        assert!(size <= DAY_MAX + RESERVE + 1024, "{size}");
        // What went uncounted reaches the coverage.
        let loc = l.local(T0);
        assert!(loc.coverage.iter().any(|c| c.starts_with("本机的账") && c.contains("满了，有 ") && c.ends_with(" 条没记")), "{:?}", loc.coverage);
    }

    #[test]
    fn dropped_lines_say_the_day() {
        let mut d = at(T0 + 60, "dropped");
        d.n = 7;
        let mut e = at(T0 - DAY + 60, "dropped");
        e.n = 3;
        let mut f = at(T0 - DAY + 120, "dropped");
        f.n = 2;
        let lines = dropped_lines(&[e, f, at(T0, "share"), d], "2026-12-30", "本机的账");
        assert_eq!(lines, ["本机的账 12-29 满了，有 5 条没记", "本机的账今天满了，有 7 条没记"]);
        assert!(dropped_lines(&[at(T0, "share")], "2026-12-30", "本机的账").is_empty());
    }

    #[test]
    fn refused_trusts_are_summed_by_device_and_hour() {
        let t = tempfile::tempdir().unwrap();
        let l = Ledger::new(t.path().to_path_buf());
        // An attacker guessing once a second for an hour and a bit, and another device's three.
        for i in 0..4000 {
            l.add(bad(T0 + i));
        }
        for s in [10, 20, 30] {
            let mut e = bad(T0 + s);
            e.fp8 = Some("cafebabe".into());
            l.add(e);
        }
        let got = l.read(T0);
        let of = |fp8: &str| got.iter().filter(|e| e.fp8.as_deref() == Some(fp8)).collect::<Vec<_>>();
        let n: u64 = of("deadbeef").iter().map(|e| e.n).sum();
        assert_eq!(n, 4000, "every one is counted");
        assert!(of("deadbeef").len() <= 2 * (AGG_AFTER as usize + 1), "{} lines", of("deadbeef").len());
        assert!(of("deadbeef").iter().all(|e| e.peer.as_deref() == Some("112.97.1.1:7000") && e.reason.as_deref() == Some("bad password")));
        assert_eq!(of("cafebabe").len(), 3, "a few are written as they are");
        assert!(!got.iter().any(|e| e.ev == "dropped"));
        // Still an L7, of both.
        let loc = l.local(T0);
        let l7 = loc.findings.iter().filter(|f| f.rule.iter().any(|r| r == "L7")).count();
        assert_eq!(l7, 2, "{:?}", loc.findings);
        // Nothing is lost when the service stops.
        l.add(bad(T0 + 4001));
        drop(l);
        let n: u64 = Ledger::new(t.path().to_path_buf()).read(T0).iter().filter(|e| e.fp8.as_deref() == Some("deadbeef")).map(|e| e.n).sum();
        assert_eq!(n, 4001);
    }

    #[test]
    fn ledger_drops_files_older_than_30_days() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().to_path_buf();
        for back in [31, 30, 29, 1] {
            fs::write(dir.join(format!("events-{}.jsonl", time::day(T0 - back * DAY))), "").unwrap();
        }
        fs::write(dir.join("other.json"), "").unwrap();
        let l = Ledger::new(dir.clone());
        l.add(at(T0, "share"));
        assert_eq!(
            files(&dir),
            ["events-2026-11-30.jsonl", "events-2026-12-01.jsonl", "events-2026-12-29.jsonl", "events-2026-12-30.jsonl", "other.json"]
        );
    }

    #[test]
    fn logs_reads_are_kept_once_per_ten_minutes() {
        let t = tempfile::tempdir().unwrap();
        let l = Ledger::new(t.path().to_path_buf());
        l.add(logs(T0, "aaaaaaaa", "ok"));
        l.add(logs(T0 + 300, "aaaaaaaa", "ok"));
        l.add(logs(T0 + 300, "bbbbbbbb", "ok"));
        // A failure is always kept.
        l.add(logs(T0 + 301, "aaaaaaaa", "busy"));
        l.add(logs(T0 + LOGS_EVERY - 1, "aaaaaaaa", "ok"));
        l.add(logs(T0 + LOGS_EVERY, "aaaaaaaa", "ok"));
        let got: Vec<(String, String, u64)> =
            l.read(T0).into_iter().map(|e| (e.fp8.unwrap(), e.result.unwrap(), time::parse(&e.t).unwrap() - T0)).collect();
        let want = [("aaaaaaaa", "ok", 0), ("bbbbbbbb", "ok", 300), ("aaaaaaaa", "busy", 301), ("aaaaaaaa", "ok", LOGS_EVERY)];
        assert_eq!(got, want.map(|(a, b, c)| (a.to_string(), b.to_string(), c)));
        // What `logs` asks is counted as such.
        let e = request(&peer("b"), &json!({"op": "logs"}), "ok").unwrap();
        assert_eq!((e.op.as_deref(), e.tier, e.fp8.as_deref()), (Some("logs"), Some(Tier::Files), Some("90b4b70c")));
    }

    #[test]
    fn list_requests_are_not_kept() {
        assert_eq!(rapp_sec::tier_of("list_apps"), Tier::List);
        assert!(request(&peer("b"), &json!({"op": "list_apps"}), "ok").is_none());
        assert!(request(&peer("b"), &json!({}), "ok").is_none());
        let e = request(&peer("b"), &json!({"op": "open_term", "port": 3000}), "no such terminal").unwrap();
        assert_eq!((e.ev.as_str(), e.tier, e.result.as_deref(), e.port), ("request", Some(Tier::Term), Some("no such terminal"), Some(3000)));
        assert_eq!((e.peer.as_deref(), e.path.as_deref(), e.id.as_deref()), (Some("27.38.1.2:5000"), Some("relay"), Some("938893344")));
    }

    fn bad(t: u64) -> Event {
        let mut e = at(t, "trust");
        (e.fp8, e.peer, e.result, e.reason) = (Some("deadbeef".into()), Some("112.97.1.1:7000".into()), Some("refused".into()), Some("bad password".into()));
        e
    }

    #[test]
    fn prelogin_events_are_read_with_their_source() {
        let t = tempfile::tempdir().unwrap();
        let (own_dir, pre_dir) = (t.path().join("sec"), t.path().join("prelogin"));
        // What the service before anyone logs in wrote: three wrong passwords in ten minutes.
        let pre = Ledger::new(pre_dir.clone());
        for s in [0, 120, 300] {
            pre.add(bad(T0 + s));
        }
        drop(pre);
        let l = Ledger::new(own_dir.clone()).with_prelogin(Some(pre_dir.clone()));
        l.add(at(T0 + 60, "share"));
        l.add(bad(T0 + 400));

        let got: Vec<(String, Option<String>)> = l.read(T0).into_iter().map(|e| (e.ev, e.src)).collect();
        let pre_src = || Some(PRELOGIN.to_string());
        let want = [("trust", pre_src()), ("share", None), ("trust", pre_src()), ("trust", pre_src()), ("trust", None)];
        assert_eq!(got, want.map(|(a, b)| (a.to_string(), b)));
        // Its own file is not touched.
        assert_eq!(files(&own_dir), ["events-2026-12-30.jsonl"]);
        assert!(fs::read_to_string(own_dir.join("events-2026-12-30.jsonl")).unwrap().lines().all(|l| !l.contains("prelogin")));

        // The findings out of the prelogin ledger say so; the counts of both are summed.
        let loc = l.local(T0);
        let f = loc.findings.iter().find(|f| f.rule.contains(&"L7".to_string())).expect("L7");
        assert_eq!(f.evidence.iter().map(|e| e.source.as_str()).collect::<Vec<_>>(), [PRELOGIN_SOURCE]);
        let refused: u64 = loc.counts.iter().filter(|c| c.kind == "trust" && c.fp8 == "deadbeef").map(|c| c.n).sum();
        assert_eq!(refused, 4);
        assert_eq!(loc.counts.iter().filter(|c| c.kind == "trust" && c.fp8 == "deadbeef").count(), 1, "{:?}", loc.counts);
        assert!(loc.coverage.is_empty(), "{:?}", loc.coverage);

        // Only its own wrong password: the evidence is this machine's.
        let mine = Ledger::new(t.path().join("mine")).with_prelogin(Some(t.path().join("none")));
        for s in [0, 120, 300] {
            mine.add(bad(T0 + s));
        }
        let loc = mine.local(T0);
        assert_eq!(loc.findings[0].evidence[0].source, SOURCE);
        // No prelogin ledger at all is nothing to say.
        assert!(loc.coverage.is_empty(), "{:?}", loc.coverage);

        // The service before login reads its own ledger as the prelogin one.
        let same = Ledger::new(pre_dir.clone()).with_prelogin(Some(pre_dir.clone()));
        assert!(same.read(T0).iter().all(|e| e.src.as_deref() == Some(PRELOGIN)));
        assert_eq!(same.read(T0).len(), 3);
        assert_eq!(same.local(T0).findings[0].evidence[0].source, PRELOGIN_SOURCE);

        // There but not readable: said in the coverage, nothing fails.
        let not_a_dir = t.path().join("a-file");
        fs::write(&not_a_dir, "x").unwrap();
        let l = Ledger::new(own_dir).with_prelogin(Some(not_a_dir));
        let loc = l.local(T0);
        assert_eq!(loc.coverage, [PRELOGIN_UNREADABLE]);
        assert_eq!(l.read(T0).len(), 2);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn prelogin_dir_is_the_daemons_not_the_owners() {
        assert_eq!(prelogin_dir(), Path::new("/Library/Application Support/rapp/sec"));
        // The one `rapp-daemon` hands its prelogin child.
        assert_eq!(prelogin_dir(), rapp_svc_macos::paths::sec_dir_in(Path::new(rapp_svc_macos::paths::SUPPORT_DIR)));
    }

    /// What the macOS prelogin child writes (root, `0600` files, `RAPP_SEC_EVENTS_DIR` = its own dir) the owner's
    /// service reads as the prelogin ledger; the owner's own directory stays as it was.
    #[cfg(unix)]
    #[test]
    fn a_prelogin_dir_beside_the_data_root_is_read_as_prelogin() {
        let t = tempfile::tempdir().unwrap();
        let (home, pre_dir) = (t.path().join("rapp").join("local"), t.path().join("support").join("sec"));
        let child = Ledger::new(pre_dir.clone()).with_prelogin(Some(pre_dir.clone()));
        child.add(at(T0 + 10, "share"));
        drop(child);
        assert!(!home.exists());
        let mine = Ledger::new(home.join("sec")).with_prelogin(Some(pre_dir));
        mine.add(at(T0 + 20, "share"));
        let got: Vec<Option<String>> = mine.read(T0).into_iter().map(|e| e.src).collect();
        assert_eq!(got, [Some(PRELOGIN.to_string()), None]);
    }

    #[cfg(windows)]
    #[test]
    fn prelogin_dir_is_under_program_data() {
        assert!(prelogin_dir().ends_with(r"rapp\sec"), "{:?}", prelogin_dir());
    }

    #[test]
    fn names_are_cut_to_64() {
        let e = event_of(&peer(&"忽".repeat(3000)), "trust");
        assert_eq!(e.name.unwrap().chars().count(), rapp_sec::event::NAME_MAX);
        let e = refused(&peer("b"), &"y".repeat(500));
        assert_eq!((e.result.as_deref(), e.reason.unwrap().chars().count()), (Some("refused"), rapp_sec::event::NAME_MAX));
        let mut p = peer("b");
        (p.name, p.fp) = (None, None);
        let e = event_of(&p, "trust");
        assert_eq!((e.name, e.fp8), (None, None));
    }

    #[test]
    fn prelogin_without_its_own_dir_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let l = Ledger::for_prelogin_in(None, tmp.path());
        l.add(Event::new(&time::format(T0), "trust"));
        l.flush();
        drop(l);
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0, "the owner's data root stays untouched");
        let own = tmp.path().join("own");
        let l = Ledger::for_prelogin_in(Some(own.clone()), tmp.path());
        l.add(Event::new(&time::format(T0), "trust"));
        l.flush();
        assert_eq!(l.read(T0).len(), 1);
    }
}
