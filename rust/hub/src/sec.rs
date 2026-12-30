//! The security check from the phone (security patrol plan 2026-12-30 「数据约定」): `{"cmd":"sec_ls","id","days"?}`,
//! `{"cmd":"sec_scan","id"}` and `{"cmd":"sec_act","id","fid","act","days"?}` ask device `id` (the computer that sums
//! up) once and answer an event of the same name with its reply, without `ok`. A device that does not sum up
//! (`not_summarizer`, with who does) or one already running (`busy`) is an answer too: the event has its `error`.

use crate::link::Refused;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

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
}
