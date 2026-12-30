//! Phone push on the phone's side (push spec §5, §6, §9): \`push_reg\` asks a device to keep (or drop) this phone's
//! registration, \`push_open\` opens a tapped push's \`r\`, and \`alerts\` is Android's own background alerts: while on
//! and the app is not in front, every device's session list goes through the same \`rapp_push::Tracker\` the devices
//! use, and a due need is a \`push_due\` event for the app to show as a notification. On the same ticker, the computer that
//! sums up the security check is asked for its 高 count (`crate::sec::high_now`); more than last said is a `sec_due {n}`.

use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_net::msg::Op;
use crate::sec::{Hold, Watch as SecWatch};
use rapp_push::{in_quiet, Here, Phone, Quiet, Tracker};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const TICK: Duration = Duration::from_secs(5);

/// \`push_reg {id, on, ticket?, key?, quiet?, tz?, muted?}\` → \`push_reg {id, on}\`.
pub(crate) async fn reg(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    let op = op_of(v)?;
    let on = matches!(op, Op::PushReg { on: true, .. });
    hub.request(&host, &op).await?;
    Ok(json!({"event":"push_reg","id":id,"on":on}))
}

fn op_of(v: &Value) -> Result<Op> {
    let mut o = serde_json::Map::new();
    o.insert("op".into(), json!("push_reg"));
    for k in ["on", "ticket", "key", "quiet", "tz", "muted"] {
        if let Some(x) = v.get(k).filter(|x| !x.is_null()) {
            o.insert(k.into(), x.clone());
        }
    }
    serde_json::from_value(Value::Object(o)).context("bad push_reg")
}

/// \`push_open {key, r}\` → \`push_open {device, term, seq}\`, or \`push_open {ok:false}\` when it does not open.
pub(crate) fn open(v: &Value) -> Value {
    let key = v.get("key").and_then(Value::as_str).and_then(rapp_push::key_of);
    let r = v.get("r").and_then(Value::as_str);
    match key.zip(r).and_then(|(k, r)| rapp_push::open(&k, r)) {
        Some(r) => json!({"event":"push_open","ok":true,"device":r.device,"term":r.term,"seq":r.seq}),
        None => json!({"event":"push_open","ok":false}),
    }
}

/// Android's background alerts.
#[derive(Default)]
pub(crate) struct Alerts {
    inner: Mutex<AlertState>,
}

#[derive(Default)]
struct AlertState {
    on: bool,
    /// The app is in front: it shows the needs itself.
    fg: bool,
    quiet: Option<Quiet>,
    tz: i32,
    /// Muted sessions by device id.
    muted: HashMap<String, Vec<String>>,
    trackers: HashMap<String, Tracker>,
    ticking: bool,
    /// The security check's 高 count (plan 「安卓」).
    sec: SecWatch,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Alerts {
    /// \`alerts {on, fg?, quiet?, tz?, muted?}\`; true when the ticker is to start.
    pub(crate) fn set(&self, v: &Value) -> Result<bool> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let on = v.get("on").and_then(Value::as_bool).context("missing on")?;
        s.on = on;
        if !on {
            s.trackers.clear();
            s.sec = SecWatch::default();
            return Ok(false);
        }
        if let Some(fg) = v.get("fg").and_then(Value::as_bool) {
            s.fg = fg;
        }
        if let Some(q) = v.get("quiet") {
            s.quiet = match q {
                Value::Null => None,
                q => {
                    let (from, to): (u16, u16) = serde_json::from_value(q.clone()).context("bad quiet")?;
                    if from >= 1440 || to >= 1440 {
                        bail!("bad quiet");
                    }
                    Some(Quiet { from, to })
                }
            };
        }
        if let Some(tz) = v.get("tz").and_then(Value::as_i64) {
            s.tz = tz.clamp(-14 * 60, 14 * 60) as i32;
        }
        if let Some(m) = v.get("muted") {
            s.muted = serde_json::from_value(m.clone()).context("bad muted")?;
        }
        Ok(!std::mem::replace(&mut s.ticking, true))
    }

    /// One session list of device \`id\`, while on.
    pub(crate) fn feed(&self, id: &str, list: &Value, now: u64) {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if s.on {
            s.trackers.entry(id.to_string()).or_default().feed(list, now);
        }
    }

    /// Device \`id\` is gone (removed): its needs with it.
    pub(crate) fn forget(&self, id: &str) {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).trackers.remove(id);
    }

    /// The \`push_due\` events at \`now\`; None once off (the ticker stops).
    pub(crate) fn due(&self, now: u64) -> Option<Vec<Value>> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !s.on {
            s.ticking = false;
            return None;
        }
        let (quiet, tz, fg) = (s.quiet, s.tz, s.fg);
        let muted = s.muted.clone();
        let mut out = vec![];
        for (id, t) in s.trackers.iter_mut() {
            let me = Phone { fp: "me".into(), quiet, tz, muted: muted.get(id).cloned().unwrap_or_default(), watching: fg };
            for d in t.due(&[me], Here::default(), now) {
                out.push(json!({"event":"push_due","id":id,"n":d.n,"term":d.first.term,"seq":d.first.seq}));
            }
        }
        Some(out)
    }

    /// Whether to ask for the security check's 高 count at `now` (while on, at most every `sec::EVERY`): the device
    /// that summed up last, and those whose session lists come in (online), in order. None when there is nobody to ask.
    pub(crate) fn sec_begin(&self, now: u64) -> Option<(Option<String>, Vec<String>)> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut online: Vec<String> = s.trackers.keys().cloned().collect();
        online.sort();
        let first = s.sec.summarizer.clone();
        if !s.on || (online.is_empty() && first.is_none()) || !s.sec.begin(now) {
            return None;
        }
        Some((first, online))
    }

    /// What the asking found at `now`; the `sec_due {n}` to show when the count grew. Only the count: no device, IP or
    /// finding. Not said in front (seen there) nor in the quiet hours (said after, if still more). The count said is kept
    /// in `file` (`sec::NOTIFIED_FILE` in the home), for a hub that starts.
    pub(crate) fn sec_read(&self, found: Option<(String, u32)>, now: u64, file: Option<&Path>) -> Option<Value> {
        let mut s = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let hold = match (s.fg, s.quiet) {
            (true, _) => Hold::Front,
            (false, Some(q)) if in_quiet(&q, s.tz, now) => Hold::Quiet,
            _ => Hold::Say,
        };
        let n = s.sec.read(found, hold, file, now)?;
        s.on.then(|| json!({"event":"sec_due","n":n}))
    }
}

/// \`alerts\`: set, and the ticker started when it is not running.
pub(crate) fn alerts(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    if hub.alerts.set(v)? {
        let hub = hub.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(TICK);
            loop {
                tick.tick().await;
                let Some(events) = hub.alerts.due(now()) else { return };
                for e in events {
                    hub.emit(e, &None).await;
                }
                // Asked beside the ticker: a device that does not answer holds up nothing.
                if let Some((first, online)) = hub.alerts.sec_begin(now()) {
                    let hub = hub.clone();
                    tokio::spawn(async move {
                        let found = crate::sec::high_now(&hub, first, online).await;
                        let file = hub.at_home().0.join(crate::sec::NOTIFIED_FILE);
                        if let Some(e) = hub.alerts.sec_read(found, now(), Some(&file)) {
                            hub.emit(e, &None).await;
                        }
                    });
                }
            }
        });
    }
    Ok(json!({"event":"alerts","on":v["on"]}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked(id: &str, seq: u64) -> Value {
        json!({"terms": [{"id": id, "dead": false, "ps": {"state": "blocked", "seq": seq}}]})
    }

    #[test]
    fn push_reg_carries_only_its_fields() {
        let v = json!({"cmd":"push_reg","id":"123","req":7,"on":true,"ticket":"t","key":"k","quiet":[1380,480],"tz":480,"muted":["a"]});
        let op = serde_json::to_value(op_of(&v).unwrap()).unwrap();
        assert_eq!(op, json!({"op":"push_reg","on":true,"ticket":"t","key":"k","quiet":[1380,480],"tz":480,"muted":["a"]}));
        assert_eq!(serde_json::to_value(op_of(&json!({"cmd":"push_reg","id":"1","on":false})).unwrap()).unwrap(), json!({"op":"push_reg","on":false}));
        assert!(op_of(&json!({"id":"1"})).is_err());
    }

    #[test]
    fn a_tapped_push_opens_with_the_key() {
        let key = rapp_push::new_key();
        let r = rapp_push::seal(&rapp_push::key_of(&key).unwrap(), &rapp_push::Ref { device: "123456789".into(), term: "t-1".into(), seq: 2 });
        assert_eq!(open(&json!({"key": key, "r": r})), json!({"event":"push_open","ok":true,"device":"123456789","term":"t-1","seq":2}));
        assert_eq!(open(&json!({"key": rapp_push::new_key(), "r": r}))["ok"], false);
        assert_eq!(open(&json!({"r": r}))["ok"], false);
    }

    #[test]
    fn alerts_say_a_waiting_need_once_and_not_in_front() {
        let a = Alerts::default();
        a.feed("d1", &blocked("t-1", 1), 100);
        assert!(a.due(200).is_none(), "off: nothing, and the ticker stops");
        assert!(a.set(&json!({"on": true, "fg": false})).unwrap(), "the ticker starts");
        assert!(!a.set(&json!({"on": true})).unwrap(), "once");
        a.feed("d1", &blocked("t-1", 1), 100);
        assert_eq!(a.due(100 + rapp_push::DELAY - 1).unwrap(), Vec::<Value>::new());
        assert_eq!(a.due(100 + rapp_push::DELAY).unwrap(), vec![json!({"event":"push_due","id":"d1","n":1,"term":"t-1","seq":1})]);
        assert_eq!(a.due(1000).unwrap(), Vec::<Value>::new());
        // In front: seen there.
        a.set(&json!({"on": true, "fg": true})).unwrap();
        a.feed("d2", &blocked("t-2", 1), 1000);
        assert_eq!(a.due(2000).unwrap(), Vec::<Value>::new());
        a.set(&json!({"on": true, "fg": false})).unwrap();
        assert_eq!(a.due(3000).unwrap(), Vec::<Value>::new());
    }

    #[test]
    fn alerts_keep_quiet_hours_and_muted_sessions() {
        let a = Alerts::default();
        a.set(&json!({"on": true, "fg": false, "quiet": [0, 1439], "tz": 0, "muted": {"d1": ["t-1"]}})).unwrap();
        a.feed("d1", &blocked("t-1", 1), 100);
        a.feed("d2", &blocked("t-2", 1), 100);
        assert_eq!(a.due(200).unwrap(), Vec::<Value>::new());
        a.set(&json!({"on": true, "quiet": null})).unwrap();
        let due = a.due(300).unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0]["id"], "d2");
        assert!(a.set(&json!({"on": true, "quiet": [1440, 0]})).is_err());
    }

    #[test]
    fn the_sec_count_is_asked_of_online_devices_and_only_the_count_is_said() {
        let a = Alerts::default();
        assert!(a.sec_begin(0).is_none(), "off");
        a.set(&json!({"on": true, "fg": false})).unwrap();
        assert!(a.sec_begin(0).is_none(), "nobody to ask yet");
        a.feed("d2", &blocked("t-2", 1), 0);
        a.feed("d1", &blocked("t-1", 1), 0);
        assert_eq!(a.sec_begin(0), Some((None, vec!["d1".to_string(), "d2".to_string()])));
        assert!(a.sec_begin(1).is_none(), "asking");
        assert_eq!(a.sec_read(Some(("d2".into(), 1)), 1, None), None, "the first count is only kept");
        let next = crate::sec::EVERY;
        assert!(a.sec_begin(next - 1).is_none(), "at most every 15 minutes");
        assert_eq!(a.sec_begin(next), Some((Some("d2".to_string()), vec!["d1".to_string(), "d2".to_string()])), "the one that sums up first");
        let e = a.sec_read(Some(("d2".into(), 3)), next, None).unwrap();
        assert_eq!(e, json!({"event": "sec_due", "n": 3}), "only the count");
        // Off clears it: on again, the first count is only kept.
        a.set(&json!({"on": false})).unwrap();
        a.set(&json!({"on": true, "fg": false})).unwrap();
        a.feed("d1", &blocked("t-1", 1), 0);
        assert!(a.sec_begin(0).is_some());
        assert_eq!(a.sec_read(Some(("d2".into(), 5)), 0, None), None);
    }

    #[test]
    fn the_sec_count_keeps_quiet_hours_and_the_front() {
        let a = Alerts::default();
        a.set(&json!({"on": true, "fg": false, "quiet": [0, 1439], "tz": 0})).unwrap();
        a.feed("d1", &blocked("t-1", 1), 0);
        let mut at = 0;
        let mut ask = |a: &Alerts, n: u32| {
            assert!(a.sec_begin(at).is_some());
            let e = a.sec_read(Some(("d1".into(), n)), at, None);
            at += crate::sec::EVERY;
            e
        };
        assert_eq!(ask(&a, 0), None);
        assert_eq!(ask(&a, 2), None, "the quiet hours");
        a.set(&json!({"on": true, "quiet": null})).unwrap();
        assert_eq!(ask(&a, 2), Some(json!({"event": "sec_due", "n": 2})), "said once they are over");
        a.set(&json!({"on": true, "fg": true})).unwrap();
        assert_eq!(ask(&a, 4), None, "in front: seen there");
        a.set(&json!({"on": true, "fg": false})).unwrap();
        assert_eq!(ask(&a, 4), None, "not again");
    }

    #[test]
    fn the_sec_count_said_is_kept_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(crate::sec::NOTIFIED_FILE);
        let start = || {
            let a = Alerts::default();
            a.set(&json!({"on": true, "fg": false})).unwrap();
            a.feed("d1", &blocked("t-1", 1), 0);
            assert!(a.sec_begin(0).is_some());
            a
        };
        assert_eq!(start().sec_read(Some(("d1".into(), 2)), 0, Some(&file)), None, "no file yet: only kept");
        assert_eq!(start().sec_read(Some(("d1".into(), 2)), 0, Some(&file)), None, "the same after a restart");
        let e = start().sec_read(Some(("d1".into(), 3)), 0, Some(&file));
        assert_eq!(e, Some(json!({"event": "sec_due", "n": 3})), "grew while down: said once up");
    }
}
