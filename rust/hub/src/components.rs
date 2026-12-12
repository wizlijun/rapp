//! Components (components spec 2026-12-01 §8.2): each online device has one `watch_components` stream, every line of
//! it the device's whole list as a `components` event without `req`; `{"cmd":"components","id"}` asks once and
//! `{"cmd":"set_component","id",..}` switches or sets one up. A device older than components says `unknown op`: it
//! is `unsupported` (the GUI takes it as having only 系统资源, whose `watch_load` goes on as before).

use crate::hosts::Host;
use crate::link::{Refused, QUIET};
use crate::terms::{after_end, Next};
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::line::{check, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// `components` once, or `set_component`.
pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    if cmd == "components" {
        return match hub.request(&host, &Op::Components).await {
            Ok((_, r, _)) => Ok(list_event(id, &r)),
            Err(e) if e.to_string() == "unknown op" => Ok(json!({"event":"components","id":id,"unsupported":true})),
            Err(e) => Err(e),
        };
    }
    let cid = v.get("component").and_then(Value::as_str).context("missing component")?.to_string();
    let on = match v.get("on") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => anyhow::bail!("bad on"),
    };
    let config = v.get("config").filter(|c| !c.is_null()).cloned();
    let rev = v.get("rev").and_then(Value::as_u64);
    let op = Op::SetComponent { id: cid, on, config, rev };
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(json!({"event":"set_component","id":id,"component":r["component"]})),
        // Another device saved first: the newest settings come back, for the GUI to show and the user to redo.
        Err(e) if e.downcast_ref::<Refused>().is_some_and(|r| r.error == "stale") => {
            let component = e.downcast_ref::<Refused>().map(|r| r.reply["component"].clone()).unwrap_or_default();
            Ok(json!({"event":"set_component","id":id,"stale":true,"component":component}))
        }
        Err(e) => Err(e),
    }
}

fn list_event(id: &str, r: &Value) -> Value {
    json!({"event":"components","id":id,"components":r["components"]})
}

/// Whether `r`'s list has `cid` switched on.
fn is_on(r: &Value, cid: &str) -> bool {
    r["components"].as_array().is_some_and(|a| a.iter().any(|c| c["id"] == cid && c["on"] == true))
}

pub(crate) fn ensure_watch(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    hub.components.ensure(&host.id, |delay| tokio::spawn(watch(hub.clone(), host.clone(), delay)));
}

pub(crate) fn stop_watch(hub: &Hub, id: &str) {
    hub.components.stop(id);
}

pub(crate) fn stop_gone(hub: &Hub, hosts: &[Host]) {
    hub.components.retain(hosts);
}

/// One watch: each list it brings is a `components` event. Quiet, as the terminal watch is.
async fn watch(hub: Arc<Hub>, host: Host, delay: Option<Duration>) {
    let id = host.id.as_str();
    let (mut listed, mut path) = (false, "");
    let Err(e) = QUIET.scope(true, follow(&hub, &host, &mut listed, &mut path)).await;
    if hub.hosts.get(id).is_none() {
        return;
    }
    if !path.is_empty() {
        hub.stream_ended(id, path, &e);
    }
    let error = format!("{e:#}");
    let (next, event) = match after_end(&error) {
        Next::Unsupported => (Next::Unsupported, json!({"event":"components","id":id,"unsupported":true})),
        _ => (Next::Retry, json!({"event":"components","id":id,"error":error})),
    };
    hub.components.ended(id, next, delay.filter(|_| !listed));
    hub.emit(event, &None).await;
}

async fn follow(hub: &Arc<Hub>, host: &Host, listed: &mut bool, path: &mut &'static str) -> Result<std::convert::Infallible> {
    let (mut s, mut r, went) = hub.request(host, &Op::WatchComponents).await?;
    *path = went;
    loop {
        *listed = true;
        // 系统资源 switched back on: its watch, left off by `component_off`, starts again now.
        if is_on(&r, "load") {
            crate::load::switched_on(hub, host);
        }
        if is_on(&r, "ai_usage") {
            crate::ai_usage::switched_on(hub, host);
        } else {
            crate::ai_usage::switched_off(hub, &host.id).await;
        }
        hub.emit(list_event(&host.id, &r), &None).await;
        r = check(read_json(&mut s).await?)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_on_is_read_from_the_list() {
        let r = json!({"components":[{"id":"load","on":true},{"id":"ai_usage","on":false}]});
        assert!(is_on(&r, "load"));
        assert!(!is_on(&r, "ai_usage"));
        assert!(!is_on(&json!({"components":[{"id":"load","on":false}]}), "load"));
        assert!(!is_on(&json!({}), "load"));
    }

    #[test]
    fn the_list_is_passed_on_whole() {
        let r = json!({"ok":true,"components":[{"id":"load","on":true,"status":"running"}]});
        assert_eq!(
            list_event("d1", &r),
            json!({"event":"components","id":"d1","components":[{"id":"load","on":true,"status":"running"}]})
        );
    }
}
