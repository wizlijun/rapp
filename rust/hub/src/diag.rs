//! 主机资源诊断 for phones and tablets (resource-diag spec 2026-12-13 §8): `{"cmd":"diag","id",act,…}` with the request's
//! own fields asks device `id` once and answers a `diag` event with its reply. The device's answers name their `act`;
//! one that did not go through (`ok: false` with its `error`: a plan changed, done already, no AI tool…) is an answer too,
//! and keeps its `ok`.

use crate::link::Refused;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

/// The request of `v`: the command's own fields (`id` is the device's).
fn op_of(v: &Value) -> Result<Op> {
    let mut o = v.clone();
    o["op"] = json!("diag");
    if o["via"].is_null() {
        o["via"] = json!("app");
    }
    match serde_json::from_value(o) {
        Ok(op @ Op::Diag { .. }) => Ok(op),
        _ => anyhow::bail!("bad request"),
    }
}

pub(crate) async fn command(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let op = op_of(v)?;
    let host = hub.host(id)?;
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(event(id, r)),
        Err(e) => match e.downcast_ref::<Refused>().filter(|r| answered(&r.reply)) {
            Some(r) => Ok(event(id, r.reply.clone())),
            None => Err(anyhow::anyhow!(crate::host_profile::failure(&e))),
        },
    }
}

/// A refusal that is the device's answer: it names the `act` (a device that does not know `diag`, or will not let this one
/// ask, does not).
fn answered(r: &Value) -> bool {
    r["act"].is_string()
}

/// The device's reply as a `diag` event, `ok` kept.
fn event(id: &str, mut r: Value) -> Value {
    if let Some(o) = r.as_object_mut() {
        o.insert("event".into(), json!("diag"));
        o.insert("id".into(), json!(id));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_go_along_as_the_apps() {
        let v = json!({"cmd": "diag", "id": "d", "act": "apply", "run": "20261213-101500", "plan": 2, "sig": "abc"});
        assert_eq!(
            op_of(&v).unwrap(),
            Op::Diag {
                act: "apply".into(),
                run: Some("20261213-101500".into()),
                plan: Some(2),
                sig: Some("abc".into()),
                tool: None,
                text: None,
                via: Some("app".into())
            },
            "the device's id is not the run's"
        );
        assert!(matches!(op_of(&json!({"id": "d", "act": "start", "tool": "codex"})).unwrap(), Op::Diag { tool: Some(t), .. } if t == "codex"));
        assert!(op_of(&json!({"id": "d"})).is_err());
        assert!(op_of(&json!({"id": "d", "act": "apply", "plan": "2"})).is_err());
    }

    #[test]
    fn the_reply_is_an_event_with_its_ok() {
        assert_eq!(
            event("d", json!({"ok": true, "act": "show", "state": "none", "plans": []})),
            json!({"event": "diag", "id": "d", "ok": true, "act": "show", "state": "none", "plans": []})
        );
        assert_eq!(
            event("d", json!({"ok": false, "act": "apply", "error": "方案刚改过，再看一眼"})),
            json!({"event": "diag", "id": "d", "ok": false, "act": "apply", "error": "方案刚改过，再看一眼"})
        );
    }

    #[test]
    fn what_did_not_reach_the_device_is_a_failure() {
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let no_tool = json!({"ok": false, "act": "start", "error": "no_tool"});
        assert!(refused(no_tool).downcast_ref::<Refused>().is_some_and(|e| answered(&e.reply)));
        for e in ["unknown op", "not supported"] {
            let r = refused(rapp_net::line::err(e));
            assert!(!r.downcast_ref::<Refused>().is_some_and(|e| answered(&e.reply)), "{e}");
        }
        assert_eq!(crate::host_profile::failure(&refused(rapp_net::line::err("unknown op"))), "old version");
    }
}
