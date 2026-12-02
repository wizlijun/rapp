//! 看一眼 (peek spec): `{"cmd":"peek","id","app","rules"?}` asks device `id` what `app` is doing, for a card of it
//! that is not open here. The answer is a `peek` event: `in_use` (`{name, id}` of the device that has it open),
//! `state` (the host's state report, JSON text), both absent when nothing was learned, or `unsupported` from a
//! device older than peek.

use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) async fn command(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let app = v.get("app").and_then(Value::as_str).context("missing app")?;
    let rules = v.get("rules").and_then(Value::as_str).unwrap_or_default().to_string();
    let host = hub.host(id)?;
    match hub.request(&host, &Op::Peek { app: app.to_string(), rules }).await {
        Ok((_, r, _)) => Ok(event(id, app, &r)),
        Err(e) if e.to_string() == "unknown op" => Ok(json!({"event":"peek","id":id,"app":app,"unsupported":true})),
        Err(e) => Err(e),
    }
}

fn event(id: &str, app: &str, r: &Value) -> Value {
    let mut e = json!({"event":"peek","id":id,"app":app});
    for k in ["in_use", "state"] {
        if let Some(x) = r.get(k).filter(|x| !x.is_null()) {
            e[k] = x.clone();
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::event;
    use serde_json::json;

    #[test]
    fn the_event_carries_what_the_device_learned() {
        let r = json!({"ok":true,"in_use":{"name":"iPad","id":"123456789"}});
        assert_eq!(event("1", "com.x", &r), json!({"event":"peek","id":"1","app":"com.x","in_use":{"name":"iPad","id":"123456789"}}));
        let r = json!({"ok":true,"state":"{\"state\":\"working\"}"});
        assert_eq!(event("1", "com.x", &r)["state"], "{\"state\":\"working\"}");
        assert_eq!(event("1", "com.x", &json!({"ok":true})), json!({"event":"peek","id":"1","app":"com.x"}));
    }
}
