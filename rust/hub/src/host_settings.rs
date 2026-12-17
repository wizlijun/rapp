//! The Host's settings (Host settings spec 2026-12-10 §6), scheduled jobs (cron spec §7) and acting now (apply-now spec
//! 2026-12-11): `{"cmd":"host_get"|"host_set"|"host_init"|"host_cron"|"host_act","id",…}` with the request's own fields asks
//! device `id` once and answers an event of the same name with its reply. A `stale` `host_set`, a `host_init` that stopped
//! at a step and a `host_act` that did not take effect are answers too: the event has the newest file, the steps, or
//! `"ok": false` and why (a `host_act` event keeps its `ok`).

use crate::link::Refused;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

/// The request of `cmd`: the command's own fields (`id` is the device's, and no field of these).
fn op_of(cmd: &str, v: &Value) -> Result<Op> {
    let mut o = v.clone();
    o["op"] = json!(cmd);
    match serde_json::from_value(o) {
        Ok(op @ (Op::HostGet | Op::HostSet { .. } | Op::HostInit { .. } | Op::HostCron { .. } | Op::HostAct { .. })) => Ok(op),
        _ => anyhow::bail!("bad request"),
    }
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

/// A refusal that is an answer: the file changed meanwhile, a step of putting the Host to work failed, or what the Host
/// component was asked to do did not take effect (its reply names the `act`).
fn answered(r: &Value) -> bool {
    r["error"] == "stale" || r["steps"].is_array() || r["act"].is_string()
}

/// The device's reply as an event named `cmd`; `host_act`'s keeps `ok`, whether it took effect.
fn event(cmd: &str, id: &str, mut r: Value) -> Value {
    if let Some(o) = r.as_object_mut() {
        if cmd != "host_act" {
            o.remove("ok");
        }
        o.insert("event".into(), json!(cmd));
        o.insert("id".into(), json!(id));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_in_the_words_of_the_gui() {
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        assert_eq!(crate::host_profile::failure(&refused(rapp_net::line::err("unknown op"))), "old version");
        assert_eq!(crate::host_profile::failure(&refused(rapp_net::line::err("not supported"))), "not supported");
        for r in [json!({"ok": false, "error": "stale", "rev": "r", "config": {}}), json!({"ok": false, "steps": []})] {
            assert!(refused(r.clone()).downcast_ref::<Refused>().is_some_and(|e| answered(&e.reply)), "{r}");
        }
        assert!(!answered(&rapp_net::line::err("no host dir")));
        let not_yet = json!({"ok": false, "act": "restart", "error": "Host 的终端没回来"});
        assert!(refused(not_yet.clone()).downcast_ref::<Refused>().is_some_and(|e| answered(&e.reply)));
        // Not asked at all: an error of the command, as for the others.
        assert!(!answered(&json!({"ok": false, "error": "component_off", "component": "host"})));
    }

    #[test]
    fn the_fields_go_along_and_the_reply_is_an_event() {
        assert_eq!(op_of("host_get", &json!({"cmd": "host_get", "id": "d"})).unwrap(), Op::HostGet);
        assert_eq!(
            op_of("host_set", &json!({"cmd": "host_set", "id": "d", "rev": "r", "set": {"every_minutes": 5}})).unwrap(),
            Op::HostSet { rev: Some("r".into()), set: Some(json!({"every_minutes": 5})), call: None, avatar: None, install: None, soul: None, models: None, scope: None }
        );
        let init = json!({"cmd": "host_init", "id": "d", "dir": "/h", "harness": "claude", "name": "Host", "since": "2026-12-10"});
        assert!(matches!(op_of("host_init", &init).unwrap(), Op::HostInit { .. }));
        assert!(op_of("host_init", &json!({"id": "d"})).is_err());
        assert_eq!(
            op_of("host_cron", &json!({"cmd": "host_cron", "id": "d", "act": "approve", "job": "backup"})).unwrap(),
            Op::HostCron { act: "approve".into(), job: Some("backup".into()), rev: None, jobs: None, ui: None },
            "the device's id is not the job's"
        );
        assert_eq!(event("host_get", "d", json!({"ok": true, "rev": "r"})), json!({"event": "host_get", "id": "d", "rev": "r"}));
        assert_eq!(
            op_of("host_act", &json!({"cmd": "host_act", "id": "d", "act": "apply", "parts": ["patrol"]})).unwrap(),
            Op::HostAct { act: "apply".into(), parts: Some(vec!["patrol".into()]) }
        );
        assert!(op_of("host_act", &json!({"cmd": "host_act", "id": "d"})).is_err());
        assert_eq!(
            event("host_act", "d", json!({"ok": false, "act": "restart", "error": "e"})),
            json!({"event": "host_act", "id": "d", "ok": false, "act": "restart", "error": "e"})
        );
        assert_eq!(
            event("host_init", "d", json!({"ok": false, "steps": [{"step": "dir", "ok": false}]})),
            json!({"event": "host_init", "id": "d", "steps": [{"step": "dir", "ok": false}]})
        );
    }
}
