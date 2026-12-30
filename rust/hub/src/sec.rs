//! The security check from the phone (security patrol plan 2026-12-30 「数据约定」): `{"cmd":"sec_ls","id","days"?}`,
//! `{"cmd":"sec_scan","id"}` and `{"cmd":"sec_act","id","fid","act","days"?}` ask device `id` (the computer that sums
//! up) once and answer an event of the same name with its reply, without `ok`. A device that does not sum up
//! (`not_summarizer`, with who does) or one already running (`busy`) is an answer too: the event has its `error`.
//!
//! Android's lock screen (plan 「安卓」): while 后台提醒 is on, the hub asks the computer that sums up how many 高 are
//! open ([`high_now`], at most every [`EVERY`]); more than it last said is a `sec_due {n}` (`push::Alerts`), with only
//! the count in it. The count said is kept in [`NOTIFIED_FILE`], so one that grew while the hub was down is said once
//! it is up again.

use crate::link::Refused;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How often the phone asks the computer that sums up (plan 「安卓」).
pub(crate) const EVERY: u64 = 15 * 60;

fn days_of(v: &Value) -> Result<Option<u32>> {
    match v.get("days") {
        None | Some(Value::Null) => Ok(None),
        Some(d) => Ok(Some(d.as_u64().and_then(|d| u32::try_from(d).ok()).context("bad days")?)),
    }
}

/// The request of `cmd`; `id` is the device's, `fid` the finding's.
fn op_of(cmd: &str, v: &Value) -> Result<Op> {
    Ok(match cmd {
        "sec_ls" => Op::SecLs { days: days_of(v)? },
        "sec_scan" => Op::SecScan,
        "sec_act" => Op::SecAct {
            id: v.get("fid").and_then(Value::as_str).context("missing fid")?.into(),
            act: v.get("act").and_then(Value::as_str).context("missing act")?.into(),
            days: days_of(v)?,
        },
        _ => anyhow::bail!("bad request"),
    })
}

pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let op = op_of(cmd, v)?;
    let host = hub.host(id)?;
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(event(cmd, id, r)),
        Err(e) => match e.downcast_ref::<Refused>().filter(|r| answered(&r.reply)) {
            Some(r) => Ok(event(cmd, id, r.reply.clone())),
            None => Err(anyhow::anyhow!(crate::host_profile::failure(&e))),
        },
    }
}

/// A refusal that is an answer: not the computer that sums up, or a run already going on.
fn answered(r: &Value) -> bool {
    matches!(r["error"].as_str(), Some("not_summarizer" | "busy"))
}

/// The device's reply as an event named `cmd`, without `ok`.
fn event(cmd: &str, id: &str, mut r: Value) -> Value {
    if let Some(o) = r.as_object_mut() {
        o.remove("ok");
        o.insert("event".into(), json!(cmd));
        o.insert("id".into(), json!(id));
    }
    r
}

/// What one device's `sec_ls` reply (or its refusal) says of who sums up.
#[derive(Debug, PartialEq)]
pub(crate) enum Reading {
    /// This one sums up: so many 高 are open.
    High(u32),
    /// That other device sums up.
    There(String),
    /// Nobody does.
    Nobody,
}

/// [`Reading`] of device `id`'s reply `r`; None when it cannot be told.
pub(crate) fn reading(id: &str, r: &Value) -> Option<Reading> {
    let other = |w: &Value| w["device"].as_str().filter(|d| !d.is_empty() && *d != id).map(|d| Reading::There(d.into()));
    if r["error"] == "not_summarizer" {
        return other(&r["summarizer"]);
    }
    let s = r.get("status")?;
    if s["me"] == true {
        let n = s["open"]["high"].as_u64().unwrap_or(0);
        return Some(Reading::High(u32::try_from(n).unwrap_or(u32::MAX)));
    }
    match &s["summarizer"] {
        Value::Null => Some(Reading::Nobody),
        w => other(w),
    }
}

/// The 高 open on the computer that sums up, and which one it is: `first` (the one that did last) asked first, then
/// `online` in order; one that names another as the one that sums up has that one asked next. Each asked once; a folded
/// device never. None when nobody sums up, or none could tell.
pub(crate) async fn high_now(hub: &Arc<Hub>, first: Option<String>, online: Vec<String>) -> Option<(String, u32)> {
    let ask = |id: String| async move {
        if hub.folded(&id) {
            return None;
        }
        let host = hub.host(&id).ok()?;
        match hub.request(&host, &Op::SecLs { days: Some(1) }).await {
            Ok((_, r, _)) => Some(r),
            Err(e) => e.downcast_ref::<Refused>().map(|r| r.reply.clone()),
        }
    };
    high_of(first, online, ask).await
}

/// [`high_now`] with `ask` giving a device's `sec_ls` reply (or refusal); None: no answer.
async fn high_of<F, Fut>(first: Option<String>, online: Vec<String>, mut ask: F) -> Option<(String, u32)>
where
    F: FnMut(String) -> Fut,
    Fut: std::future::Future<Output = Option<Value>>,
{
    let mut order: Vec<String> = first.into_iter().chain(online).collect();
    let mut tried = HashSet::new();
    let mut i = 0;
    while i < order.len() {
        let id = order[i].clone();
        i += 1;
        if !tried.insert(id.clone()) {
            continue;
        }
        let Some(r) = ask(id.clone()).await else { continue };
        match reading(&id, &r) {
            Some(Reading::High(n)) => return Some((id, n)),
            Some(Reading::There(d)) if !tried.contains(&d) => order.insert(i, d),
            Some(Reading::Nobody) => return None,
            _ => {}
        }
    }
    None
}

/// Whether a count that grew is said now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hold {
    Say,
    /// The quiet hours: kept, and said once they are over (if still more).
    Quiet,
    /// The app is in front: seen there, not said.
    Front,
}

/// Where the 高 count last said (or seen in front) is kept, in the hub's home: `{"n", "at"}`. A hub that starts says
/// what grew since; one with no such file (the first run of this version) only keeps the first count it reads.
pub(crate) const NOTIFIED_FILE: &str = "sec-notified.json";

#[derive(Serialize, Deserialize)]
struct Notified {
    n: u32,
    #[serde(default)]
    at: u64,
}

/// The count kept in `file`: None when there is none, 0 when it cannot be read.
fn kept_in(file: &Path) -> Option<u32> {
    match rapp_net::config::read_json::<Notified>(file) {
        Ok(f) => f.map(|f| f.n),
        Err(_) => Some(0),
    }
}

/// The phone's look at the 高 count: when it last asked, whether it is asking, the count it last said (or first read),
/// the file that count is kept in, and the computer that summed up then.
#[derive(Default)]
pub(crate) struct Watch {
    asked: Option<u64>,
    asking: bool,
    told: Option<u32>,
    file: Option<PathBuf>,
    pub(crate) summarizer: Option<String>,
}

impl Watch {
    /// Whether to ask at `now`: not asking already, and not asked in the last [`EVERY`]. True marks it asked.
    pub(crate) fn begin(&mut self, now: u64) -> bool {
        if self.asking || self.asked.is_some_and(|at| now < at + EVERY) {
            return false;
        }
        (self.asking, self.asked) = (true, Some(now));
        true
    }

    /// What the asking found (`high_now`) at `now`; the count to say, when it grew past the last one said. That one is
    /// kept in `file` (none: only in memory), so a hub that starts compares with it; with no file yet, the first count
    /// read is only kept. One that went down is kept too, so the next new one is said again.
    pub(crate) fn read(&mut self, found: Option<(String, u32)>, hold: Hold, file: Option<&Path>, now: u64) -> Option<u32> {
        self.asking = false;
        let (device, high) = found?;
        self.summarizer = Some(device);
        if self.file.as_deref() != file {
            // Another home: its own count.
            (self.told, self.file) = (None, file.map(Path::to_path_buf));
        }
        let told = match self.told.or_else(|| file.and_then(kept_in)) {
            Some(t) => t,
            None => {
                self.keep(high, now);
                return None;
            }
        };
        self.told = Some(told);
        if high <= told || hold == Hold::Front {
            self.keep(high, now);
            return None;
        }
        if hold == Hold::Quiet {
            return None;
        }
        self.keep(high, now);
        Some(high)
    }

    /// `high` as the count said, in the file too when it changed.
    fn keep(&mut self, high: u32, now: u64) {
        if self.told == Some(high) {
            return;
        }
        self.told = Some(high);
        if let Some(f) = &self.file {
            // Not kept: a restart may say it again, nothing worse.
            let _ = rapp_net::config::write_json(f, &Notified { n: high, at: now });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sec_ls_is_passed_on() {
        assert_eq!(op_of("sec_ls", &json!({"cmd": "sec_ls", "id": "d"})).unwrap(), Op::SecLs { days: None });
        assert_eq!(op_of("sec_ls", &json!({"cmd": "sec_ls", "id": "d", "days": 30})).unwrap(), Op::SecLs { days: Some(30) });
        assert!(op_of("sec_ls", &json!({"id": "d", "days": "x"})).is_err());
        assert_eq!(op_of("sec_scan", &json!({"cmd": "sec_scan", "id": "d"})).unwrap(), Op::SecScan);
        assert_eq!(
            op_of("sec_act", &json!({"cmd": "sec_act", "id": "d", "fid": "a1b2", "act": "ok", "days": 90})).unwrap(),
            Op::SecAct { id: "a1b2".into(), act: "ok".into(), days: Some(90) },
            "the device's id is not the finding's"
        );
        assert!(op_of("sec_act", &json!({"id": "d", "act": "ok"})).is_err());
        assert!(op_of("sec_act", &json!({"id": "d", "fid": "a"})).is_err());
        let reply = json!({"ok": true, "findings": [], "allow": [], "status": {"on": true}});
        assert_eq!(event("sec_ls", "d", reply), json!({"event": "sec_ls", "id": "d", "findings": [], "allow": [], "status": {"on": true}}));
    }

    #[test]
    fn not_summarizer_and_busy_are_answers() {
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let elsewhere = json!({"ok": false, "error": "not_summarizer", "summarizer": {"device": "1", "name": "M4"}});
        for r in [elsewhere.clone(), json!({"ok": false, "error": "busy"})] {
            assert!(refused(r.clone()).downcast_ref::<Refused>().is_some_and(|e| answered(&e.reply)), "{r}");
        }
        assert_eq!(
            event("sec_scan", "d", elsewhere),
            json!({"event": "sec_scan", "id": "d", "error": "not_summarizer", "summarizer": {"device": "1", "name": "M4"}})
        );
        assert!(!answered(&rapp_net::line::err("not allowed")));
        assert_eq!(crate::host_profile::failure(&refused(rapp_net::line::err("unknown op"))), "old version");
    }

    #[test]
    fn a_reply_tells_who_sums_up_and_its_high_count() {
        let st = |s: Value| json!({"findings": [], "allow": [], "status": s});
        assert_eq!(reading("1", &st(json!({"me": true, "open": {"high": 2, "medium": 1, "low": 0}}))), Some(Reading::High(2)));
        assert_eq!(reading("1", &st(json!({"me": true}))), Some(Reading::High(0)), "no open counts yet: none");
        let there = st(json!({"me": false, "summarizer": {"device": "2", "name": "M4"}, "open": {"high": 9}}));
        assert_eq!(reading("1", &there), Some(Reading::There("2".into())), "another's counts are not this one's");
        assert_eq!(reading("1", &st(json!({"on": false, "me": false}))), Some(Reading::Nobody));
        assert_eq!(reading("1", &st(json!({"me": false, "summarizer": {"device": "1"}}))), None, "names itself, but not me");
        let refused = json!({"ok": false, "error": "not_summarizer", "summarizer": {"device": "3", "name": "PodcastMan"}});
        assert_eq!(reading("1", &refused), Some(Reading::There("3".into())));
        assert_eq!(reading("1", &json!({"ok": false, "error": "not_summarizer"})), None);
        assert_eq!(reading("1", &json!({"ok": false, "error": "unknown op"})), None, "an older device");
    }

    #[test]
    fn asked_at_most_every_15_minutes_and_never_twice_at_once() {
        let mut w = Watch::default();
        assert!(w.begin(1000));
        assert!(!w.begin(1001), "still asking");
        w.read(None, Hold::Say, None, 0);
        assert!(!w.begin(1000 + EVERY - 1));
        assert!(w.begin(1000 + EVERY));
    }

    #[test]
    fn more_high_than_last_said_is_said_once() {
        let mut w = Watch::default();
        let at = |w: &mut Watch, n: u32, hold: Hold| {
            w.asked = None;
            assert!(w.begin(0));
            w.read(Some(("1".into(), n)), hold, None, 0)
        };
        assert_eq!(at(&mut w, 1, Hold::Say), None, "the first count is only kept");
        assert_eq!(w.summarizer.as_deref(), Some("1"));
        assert_eq!(at(&mut w, 1, Hold::Say), None);
        assert_eq!(at(&mut w, 2, Hold::Say), Some(2));
        assert_eq!(at(&mut w, 2, Hold::Say), None, "said once");
        assert_eq!(at(&mut w, 0, Hold::Say), None, "dealt with");
        assert_eq!(at(&mut w, 1, Hold::Say), Some(1), "a new one after: said again");
        assert_eq!(at(&mut w, 3, Hold::Quiet), None, "the quiet hours");
        assert_eq!(at(&mut w, 3, Hold::Say), Some(3), "said once they are over");
        assert_eq!(at(&mut w, 4, Hold::Front), None, "in front: seen there");
        assert_eq!(at(&mut w, 4, Hold::Say), None);
        assert_eq!(w.read(None, Hold::Say, None, 0), None, "could not tell: nothing");
        assert_eq!(at(&mut w, 5, Hold::Say), Some(5));
    }

    /// [`Watch::read`] of `n` from device 1 with the count kept in `file`, as a fresh ask.
    fn read_kept(w: &mut Watch, n: u32, hold: Hold, file: &std::path::Path, now: u64) -> Option<u32> {
        w.asked = None;
        assert!(w.begin(now));
        w.read(Some(("1".into(), n)), hold, Some(file), now)
    }

    fn kept(file: &std::path::Path) -> Value {
        serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
    }

    #[test]
    fn without_the_file_the_first_count_is_only_kept_and_written() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NOTIFIED_FILE);
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 7, Hold::Say, &file, 100), None, "first time on this version: the old ones are not said");
        assert_eq!(kept(&file), json!({"n": 7, "at": 100}));
        assert_eq!(read_kept(&mut w, 8, Hold::Say, &file, 200), Some(8));
        assert_eq!(kept(&file)["n"], 8);
    }

    #[test]
    fn a_hub_that_starts_says_what_grew_since_the_kept_count_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NOTIFIED_FILE);
        std::fs::write(&file, r#"{"n": 2, "at": 1}"#).unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 3, Hold::Say, &file, 100), Some(3), "grew while the hub was down");
        assert_eq!(kept(&file), json!({"n": 3, "at": 100}));
        assert_eq!(read_kept(&mut w, 3, Hold::Say, &file, 200), None, "said once");
        // Started again: the kept 3 is not said again.
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 3, Hold::Say, &file, 300), None);
        // The quiet hours: kept for after, the file not moved.
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 4, Hold::Quiet, &file, 400), None);
        assert_eq!(kept(&file)["n"], 3);
        assert_eq!(read_kept(&mut w, 4, Hold::Say, &file, 500), Some(4), "said once they are over");
    }

    #[test]
    fn fewer_is_kept_smaller() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NOTIFIED_FILE);
        std::fs::write(&file, r#"{"n": 5, "at": 1}"#).unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 2, Hold::Say, &file, 100), None);
        assert_eq!(kept(&file), json!({"n": 2, "at": 100}));
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 3, Hold::Say, &file, 200), Some(3), "a new one after a restart");
    }

    #[test]
    fn in_front_it_is_not_said_but_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NOTIFIED_FILE);
        std::fs::write(&file, r#"{"n": 1, "at": 1}"#).unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 4, Hold::Front, &file, 100), None, "seen there");
        assert_eq!(kept(&file), json!({"n": 4, "at": 100}));
        assert_eq!(read_kept(&mut w, 4, Hold::Say, &file, 200), None, "not when it goes behind");
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 4, Hold::Say, &file, 300), None, "nor after a restart");
    }

    #[test]
    fn a_broken_file_is_taken_as_zero() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NOTIFIED_FILE);
        std::fs::write(&file, "not json").unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 2, Hold::Say, &file, 100), Some(2));
        assert_eq!(kept(&file)["n"], 2);
        std::fs::write(&file, "not json").unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 0, Hold::Say, &file, 100), None);
    }

    #[test]
    fn another_home_has_its_own_count() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (fa, fb) = (a.path().join(NOTIFIED_FILE), b.path().join(NOTIFIED_FILE));
        std::fs::write(&fb, r#"{"n": 1, "at": 1}"#).unwrap();
        let mut w = Watch::default();
        assert_eq!(read_kept(&mut w, 5, Hold::Say, &fa, 100), None);
        assert_eq!(read_kept(&mut w, 5, Hold::Say, &fb, 200), Some(5), "the count kept there");
    }

    #[tokio::test]
    async fn the_one_that_sums_up_is_found_by_who_the_others_name() {
        let replies: std::collections::HashMap<&str, Value> = [
            ("a", json!({"status": {"me": false, "summarizer": {"device": "c", "name": "M4"}}})),
            ("b", json!({"ok": false, "error": "not_summarizer", "summarizer": {"device": "c"}})),
            ("c", json!({"status": {"me": true, "open": {"high": 2}}})),
            ("x", json!({"status": {"on": false, "me": false}})),
        ]
        .into();
        let asked = std::sync::Mutex::new(vec![]);
        let ask = |id: String| {
            asked.lock().unwrap().push(id.clone());
            let r = replies.get(id.as_str()).cloned();
            async move { r }
        };
        let ids = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(high_of(None, ids(&["off", "a", "b"]), ask).await, Some(("c".into(), 2)));
        assert_eq!(*asked.lock().unwrap(), ids(&["off", "a", "c"]), "named next; an offline one passed over");
        asked.lock().unwrap().clear();
        assert_eq!(high_of(Some("c".into()), ids(&["a", "c"]), ask).await, Some(("c".into(), 2)));
        assert_eq!(*asked.lock().unwrap(), ids(&["c"]), "the last one first");
        asked.lock().unwrap().clear();
        assert_eq!(high_of(None, ids(&["x", "c"]), ask).await, None, "nobody sums up: stops there");
        assert_eq!(*asked.lock().unwrap(), ids(&["x"]));
        let loops: std::collections::HashMap<&str, Value> = [
            ("p", json!({"status": {"me": false, "summarizer": {"device": "q"}}})),
            ("q", json!({"status": {"me": false, "summarizer": {"device": "p"}}})),
        ]
        .into();
        let ask = |id: String| {
            let r = loops.get(id.as_str()).cloned();
            async move { r }
        };
        assert_eq!(high_of(None, ids(&["p"]), ask).await, None, "each asked once");
    }
}
