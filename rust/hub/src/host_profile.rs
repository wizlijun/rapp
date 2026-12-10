//! The Host's profile (Host profile spec 2026-12-10 §4.7): `{"cmd":"host_profile","id","avatar"?}` asks device `id` once
//! and answers a `host_profile` event with what `rapp host profile --json` prints there and its avatar. `avatar` is the
//! tag the GUI already has: the picture's data comes back only when it changed.

use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

fn op_of(v: &Value) -> Op {
    Op::HostProfile { avatar: v.get("avatar").and_then(Value::as_str).map(String::from) }
}

pub(crate) async fn command(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    match hub.request(&host, &op_of(v)).await {
        Ok((_, r, _)) => Ok(event(id, r)),
        Err(e) => Err(anyhow::anyhow!(failure(&e))),
    }
}

/// Why the device gave no profile, as the GUI reads it: its refusal (`component_off`…), `old version` for one that does
/// not know the request, `offline` when it could not be reached (`res::why`).
pub(crate) fn failure(e: &anyhow::Error) -> String {
    match crate::res::why(e) {
        w if w == "unknown op" => "old version".into(),
        w => w,
    }
}

/// The device's reply as a `host_profile` event.
fn event(id: &str, mut r: Value) -> Value {
    if let Some(o) = r.as_object_mut() {
        o.remove("ok");
        o.insert("event".into(), json!("host_profile"));
        o.insert("id".into(), json!(id));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_in_the_words_of_the_gui() {
        let refused = |e: &str| crate::link::accepted(rapp_net::line::err(e)).unwrap_err();
        assert_eq!(failure(&refused("unknown op")), "old version");
        assert_eq!(failure(&refused("component_off")), "component_off");
        for e in ["no reply", "offline: no LAN address answered", "relay unreachable: 10.0.0.2:1: timed out"] {
            assert_eq!(failure(&anyhow::anyhow!(e.to_string())), "offline", "{e}");
        }
    }

    #[test]
    fn the_tag_goes_along_and_the_reply_is_an_event() {
        assert_eq!(op_of(&json!({"id": "d", "avatar": "t1"})), Op::HostProfile { avatar: Some("t1".into()) });
        assert_eq!(op_of(&json!({"id": "d"})), Op::HostProfile { avatar: None });
        assert_eq!(event("d", json!({"ok": true, "name": "n"})), json!({"event": "host_profile", "id": "d", "name": "n"}));
    }
}
