//! `rapp chat` for phones and tablets (round-table spec §7): `{"cmd":"chat","id",act,…}` asks device `id` once, with the
//! command's other fields as the IPC command's, and answers a `chat` event with its reply. Every answer of a device that
//! knows `chat` names its `act`; one that did not go through (`blocked` with what it asks, `working`, `no host`…) is an
//! answer too, and keeps its `ok` and `error`. `metric_ls` is one of the acts (the bars over the avatars, spec §10: what
//! `rapp metric ls` lists on that device); one that does not know it answers `unknown cmd`, with its `act`.

use crate::link::Refused;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

/// The request of `v`: `act`, and the command's own fields (`id` is the device's, `cmd` the hub's).
fn op_of(v: &Value) -> Result<Op> {
    let act = v.get("act").and_then(Value::as_str).context("missing act")?;
    let mut args = v.as_object().cloned().unwrap_or_default();
    for k in ["cmd", "id", "act", "event"] {
        args.remove(k);
    }
    let args = if args.is_empty() { Value::Null } else { Value::Object(args) };
    Ok(Op::Chat { act: act.into(), args })
}

pub(crate) async fn command(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let op = op_of(v)?;
    let host = hub.host(id)?;
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(event(id, r)),
        Err(e) => match e.downcast_ref::<Refused>().filter(|r| r.reply["act"].is_string()) {
            Some(r) => Ok(event(id, r.reply.clone())),
            None => Err(anyhow::anyhow!(crate::host_profile::failure(&e))),
        },
    }
}

/// The device's reply as a `chat` event, `ok` kept. The device the event came from is `from`: `id` stays the reply's
/// own when it has one (`chat_ls`'s hosts each have their `device`).
fn event(id: &str, mut r: Value) -> Value {
    if let Some(o) = r.as_object_mut() {
        o.insert("event".into(), json!("chat"));
        o.insert("from".into(), json!(id));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fields_go_along_as_the_commands() {
        let v = json!({"cmd": "chat", "id": "d", "act": "say", "device": "d", "text": "发吧", "queue": true});
        assert_eq!(op_of(&v).unwrap(), Op::Chat { act: "say".into(), args: json!({"device": "d", "text": "发吧", "queue": true}) });
        // spoken-say: the phone's round table with its speaker on; the device's service makes the line.
        let v = json!({"cmd": "chat", "id": "d", "act": "say", "device": "d", "text": "几点了", "spoken": true});
        assert_eq!(op_of(&v).unwrap(), Op::Chat { act: "say".into(), args: json!({"device": "d", "text": "几点了", "spoken": true}) });
        // say-all: the phone says it to each Host's own device with `all`; that device's service adds the line for everyone.
        let v = json!({"cmd": "chat", "id": "d", "act": "say", "device": "d", "text": "大家好", "all": true});
        assert_eq!(op_of(&v).unwrap(), Op::Chat { act: "say".into(), args: json!({"device": "d", "text": "大家好", "all": true}) });
        assert_eq!(op_of(&json!({"cmd": "chat", "id": "d", "act": "ls"})).unwrap(), Op::Chat { act: "ls".into(), args: Value::Null });
        assert!(op_of(&json!({"id": "d"})).is_err());
        let v = json!({"cmd": "chat", "id": "d", "act": "metric_ls"});
        assert_eq!(op_of(&v).unwrap(), Op::Chat { act: "metric_ls".into(), args: Value::Null });
        let v = json!({"cmd": "chat", "id": "d", "act": "unsay", "device": "d", "held_id": 3});
        let op = op_of(&v).unwrap();
        assert_eq!(op, Op::Chat { act: "unsay".into(), args: json!({"device": "d", "held_id": 3}) });
        assert!(op.once(), "taking a line back is not asked twice");
    }

    #[test]
    fn a_refusal_with_its_act_is_an_answer() {
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let blocked = json!({"ok": false, "act": "say", "error": "blocked", "ask": {"msg": "发吗？", "kind": "permission", "seq": 4}});
        let r = refused(blocked.clone());
        let r = r.downcast_ref::<Refused>().unwrap();
        assert!(r.reply["act"].is_string());
        assert_eq!(event("d", r.reply.clone())["ask"]["seq"], 4);
        assert_eq!(event("d", blocked)["event"], "chat");
        // A device that does not know `metric_ls` yet: an answer, which the app shows as 「还没接入」.
        let old = refused(json!({"ok": false, "act": "metric_ls", "error": "unknown cmd"}));
        let old = old.downcast_ref::<Refused>().unwrap();
        assert_eq!(event("d", old.reply.clone())["error"], "unknown cmd");
        let old = refused(rapp_net::line::err("unknown op"));
        assert!(!old.downcast_ref::<Refused>().is_some_and(|e| e.reply["act"].is_string()));
        assert_eq!(crate::host_profile::failure(&old), "old version");
    }
}
