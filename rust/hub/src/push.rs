//! Phone push on the phone's side (push spec §5, §6, §9): \`push_reg\` asks a device to keep (or drop) this phone's
//! registration, \`push_open\` opens a tapped push's \`r\`, and \`alerts\` is Android's own background alerts: while on
//! and the app is not in front, every device's session list goes through the same \`rapp_push::Tracker\` the devices
//! use, and a due need is a \`push_due\` event for the app to show as a notification.

use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_net::msg::Op;
use rapp_push::{Here, Phone, Quiet, Tracker};
use serde_json::{json, Value};
use std::collections::HashMap;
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
}
