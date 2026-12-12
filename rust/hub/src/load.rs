//! Device load (spec 2026-11-26 §10): each online device has one `watch_load` stream, every line of it a `load`
//! event without `req`; `{"cmd":"load"}` asks one device once. The retry and Unsupported state machine is
//! `terms`'s (`after_end`, `ended`, `due`); a device that says `unknown op` is not asked again while it stays online.
//! A device whose 系统资源 component is switched off says `component_off` (components spec §9): the watch is `Off`
//! and the GUI hears `off`; the device's `watch_components` starts it again once the component is back on.

use crate::hosts::Host;
use crate::link::QUIET;
use crate::terms::{after_end, due, ended, Next, Watch};
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::line::{check, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// host id → its watch.
#[derive(Default)]
pub(crate) struct Watches(pub(crate) Mutex<HashMap<String, Watch>>);

/// `{"cmd":"load","id":..,"top"?:bool}`: the device's load once (no history).
pub(crate) async fn command(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let top = v.get("top").and_then(Value::as_bool).unwrap_or(false);
    let host = hub.host(id)?;
    let (_, r, _) = hub.request(&host, &Op::Load { history: false, top }).await?;
    Ok(event(id, r))
}

/// A device's reply or stream line as a `load` event.
fn event(id: &str, mut line: Value) -> Value {
    if let Some(o) = line.as_object_mut() {
        o.remove("ok");
        o.insert("event".into(), json!("load"));
        o.insert("id".into(), json!(id));
    }
    line
}

/// Starts `host`'s watch if one is due (`due`).
pub(crate) fn ensure_watch(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    let mut watches = hub.load.0.lock().unwrap();
    if let Some(delay) = due(watches.get(&host.id), Instant::now()) {
        let task = tokio::spawn(watch(hub.clone(), host.clone(), delay));
        watches.insert(host.id.clone(), Watch::Running(task));
    }
}

/// Forgets `id`'s watch, whatever its state, and tells the GUI to drop the device's numbers (`gone`).
pub(crate) async fn stop_watch(hub: &Hub, id: &str) {
    let removed = hub.load.0.lock().unwrap().remove(id);
    if let Some(w) = removed {
        if let Watch::Running(task) = w {
            task.abort();
        }
        gone(hub, vec![id.to_string()]).await;
    }
}

/// Stops every watch at once (the hub goes quiet); the hosts they were for, for `gone`.
pub(crate) fn take_all(hub: &Hub) -> Vec<String> {
    let all: Vec<(String, Watch)> = hub.load.0.lock().unwrap().drain().collect();
    all.into_iter()
        .map(|(id, w)| {
            if let Watch::Running(task) = w {
                task.abort();
            }
            id
        })
        .collect()
}

/// Tells the GUI the watches of `ids` are gone.
pub(crate) async fn gone(hub: &Hub, ids: Vec<String>) {
    for id in ids {
        hub.emit(json!({"event":"load","id":id,"gone":true}), &None).await;
    }
}

/// Stops the watches of hosts no longer in `hosts`.
pub(crate) async fn stop_gone(hub: &Hub, hosts: &[Host]) {
    let gone: Vec<String> =
        hub.load.0.lock().unwrap().keys().filter(|id| !hosts.iter().any(|h| h.id == **id)).cloned().collect();
    for id in gone {
        stop_watch(hub, &id).await;
    }
}

/// One watch: each line it brings is a `load` event; how it ended decides what follows. Quiet like the presence probe.
async fn watch(hub: Arc<Hub>, host: Host, delay: Option<Duration>) {
    let id = host.id.as_str();
    let (mut streamed, mut path) = (false, "");
    let Err(e) = QUIET.scope(true, follow(&hub, &host, &mut streamed, &mut path)).await;
    if hub.hosts.get(id).is_none() {
        return; // removed meanwhile: nothing more about it
    }
    if !path.is_empty() {
        // The stream was up: A may have cut it for a password change.
        hub.stream_ended(id, path, &e);
    }
    let error = format!("{e:#}");
    let (next, event) = match end_of(&error) {
        Next::Unsupported => (Next::Unsupported, json!({"event":"load","id":id,"unsupported":true})),
        Next::Off => (Next::Off, json!({"event":"load","id":id,"off":true})),
        Next::Retry => (Next::Retry, json!({"event":"load","id":id,"error":error})),
    };
    if let Some(w) = hub.load.0.lock().unwrap().get_mut(id) {
        *w = ended(next, delay.filter(|_| !streamed), Instant::now());
    }
    hub.emit(event, &None).await;
}

/// What follows a watch that ended with `error`: the component switched off is `Off`; `unknown op` is an older device;
/// anything else is a failure to wait out.
fn end_of(error: &str) -> Next {
    match error {
        "component_off" => Next::Off,
        e => match after_end(e) {
            Next::Unsupported => Next::Unsupported,
            _ => Next::Retry,
        },
    }
}

/// 系统资源 is on on `host` (its `watch_components` said so): a watch left `Off` by `component_off` starts now.
pub(crate) fn switched_on(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    let mut watches = hub.load.0.lock().unwrap();
    if matches!(watches.get(&host.id), Some(Watch::Off { .. })) {
        let task = tokio::spawn(watch(hub.clone(), host.clone(), None));
        watches.insert(host.id.clone(), Watch::Running(task));
    }
}

/// Emits every line on the watch until it ends, setting `streamed` at the first; only ever returns how it ended.
async fn follow(hub: &Hub, host: &Host, streamed: &mut bool, path: &mut &'static str) -> Result<std::convert::Infallible> {
    let (mut s, mut r, went) = hub.request(host, &Op::WatchLoad).await?;
    *path = went;
    loop {
        *streamed = true;
        hub.emit(event(&host.id, r), &None).await;
        r = check(read_json(&mut s).await?)?;
    }
}

#[cfg(test)]
mod end_tests {
    use super::*;

    #[test]
    fn a_switched_off_component_is_off_not_a_failure() {
        assert_eq!(end_of("component_off"), Next::Off);
        assert_eq!(end_of("unknown op"), Next::Unsupported);
        assert_eq!(end_of("no reply"), Next::Retry);
        assert_eq!(end_of("terminal sessions are off"), Next::Retry);
    }
}
