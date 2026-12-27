//! The 「放行」 page (exec-permission spec §4.3, §4.9): `{"cmd":"trust","id"}` asks a device for what is open for its
//! Host Agent terminal and its recent audit lines; `{"cmd":"set_trust","id","kind","open","text"?}` opens or closes a kind;
//! `{"cmd":"set_approve","id","rule"}` takes a rule of approve-tier away (approve-tier spec §3.8). All answer a `trust` event
//! with the page. Asked when the page is open, never kept here and never sent elsewhere.

use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

fn op_of(cmd: &str, v: &Value) -> Result<Op> {
    Ok(match cmd {
        "trust" => Op::Trust,
        "set_approve" => Op::SetApprove { id: v.get("rule").and_then(Value::as_str).context("missing rule")?.to_string() },
        _ => Op::SetTrust {
            kind: v.get("kind").and_then(Value::as_str).context("missing kind")?.to_string(),
            open: v.get("open").and_then(Value::as_bool).context("missing open")?,
            text: v.get("text").and_then(Value::as_str).map(String::from),
            mark: v.get("mark").and_then(Value::as_str).map(String::from),
            of: v.get("of").and_then(Value::as_u64),
        },
    })
}

pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    let op = op_of(cmd, v)?;
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(json!({"event": "trust", "id": id, "page": r})),
        Err(e) if e.to_string() == "unknown op" => Ok(json!({"event": "trust", "id": id, "unsupported": true})),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_trust_carries_mark_and_of() {
        let v = json!({"id": "d", "kind": "touch", "open": false, "mark": "regret", "of": 7});
        let Op::SetTrust { mark, of, .. } = op_of("set_trust", &v).unwrap() else { panic!("not set_trust") };
        assert_eq!((mark.as_deref(), of), (Some("regret"), Some(7)));
        let v = json!({"id": "d", "kind": "touch", "open": true});
        let Op::SetTrust { mark, of, .. } = op_of("set_trust", &v).unwrap() else { panic!() };
        assert_eq!((mark, of), (None, None));
    }

    #[test]
    fn set_approve_names_the_rule() {
        let v = json!({"id": "d", "rule": "p:/w/a:cargo test"});
        assert_eq!(op_of("set_approve", &v).unwrap(), Op::SetApprove { id: "p:/w/a:cargo test".into() });
        assert!(op_of("set_approve", &json!({"id": "d"})).is_err());
    }
}
