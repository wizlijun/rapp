//! AI usage (AI usage spec 2026-12-01 §15): one `watch_ai_usage` per online device whose `watch_components` lists
//! the component as on, every line an `ai_usage` event without `req`; the tasks, the daily rows, refreshing, linking
//! and clearing are asked once. Switched off, the watch ends as `off`; offline or paused, `gone` (the GUI keeps the
//! day's numbers it had, marked with the time).

use crate::hosts::Host;
use crate::link::QUIET;
use crate::load::Watches;
use crate::terms::{after_end, due, ended, Next, Watch};
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::line::{check, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A watch that brings no line for this long is taken as stuck and opened again. The device sends its numbers at least
/// once a minute (one before that only when they change, so it is merely asked again every few minutes).
const QUIET_FOR: Duration = Duration::from_secs(180);

/// The watches, and the devices whose component is on.
#[derive(Default)]
pub(crate) struct AiWatches {
    pub(crate) watches: Watches,
    on: Mutex<HashSet<String>>,
}

/// `ai_usage_tasks`, `ai_usage_daily`, `ai_usage_refresh`, `ai_usage_link`, `ai_usage_clear` for device `id`.
pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    let op = match cmd {
        "ai_usage_tasks" => Op::AiUsageTasks {
            since: v.get("since").and_then(Value::as_i64).context("missing since")?,
            until: v.get("until").and_then(Value::as_i64),
        },
        "ai_usage_daily" => Op::AiUsageDaily { days: v.get("days").and_then(Value::as_u64).unwrap_or(30) },
        "ai_usage_refresh" => Op::AiUsageRefresh,
        "ai_usage_clear" => Op::AiUsageClear,
        "ai_usage_link" => Op::AiUsageLink {
            provider: v.get("provider").and_then(Value::as_str).context("missing provider")?.to_string(),
            on: v.get("on").and_then(Value::as_bool).context("missing on")?,
        },
        _ => anyhow::bail!("unknown cmd"),
    };
    let (_, r, _) = hub.request(&host, &op).await?;
    Ok(match cmd {
        "ai_usage_tasks" => json!({"event":"ai_usage_tasks","id":id,"tasks":r["tasks"]}),
        "ai_usage_daily" => json!({"event":"ai_usage_daily","id":id,"days":r["days"],"currency":r["currency"],"per_usd":r["per_usd"]}),
        "ai_usage_link" => json!({"event":"ai_usage_link","id":id,"provider":r["provider"],"quota_link":r["quota_link"]}),
        "ai_usage_clear" | "ai_usage_refresh" => event(id, r),
        _ => unreachable!(),
    })
}

/// A device's snapshot as an `ai_usage` event.
fn event(id: &str, mut line: Value) -> Value {
    if let Some(o) = line.as_object_mut() {
        o.remove("ok");
        o.insert("event".into(), json!("ai_usage"));
        o.insert("id".into(), json!(id));
    }
    line
}

/// The device's component is on (its `watch_components` said so): its watch starts if none runs.
pub(crate) fn switched_on(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    hub.ai_usage.on.lock().unwrap().insert(host.id.clone());
    let mut watches = hub.ai_usage.watches.0.lock().unwrap();
    // A watch left `Off` by `component_off` starts again at once.
    if matches!(watches.get(&host.id), Some(Watch::Off { .. })) {
        watches.remove(&host.id);
    }
    if let Some(delay) = due(watches.get(&host.id), Instant::now()) {
        let task = tokio::spawn(watch(hub.clone(), host.clone(), delay));
        watches.insert(host.id.clone(), Watch::Running(task));
    }
}

/// The device's component is off (or the device has none): no watch, and the GUI drops its card.
pub(crate) async fn switched_off(hub: &Hub, id: &str) {
    let was_on = hub.ai_usage.on.lock().unwrap().remove(id);
    let removed = hub.ai_usage.watches.0.lock().unwrap().remove(id);
    if let Some(Watch::Running(task)) = &removed {
        task.abort();
    }
    if was_on {
        hub.emit(json!({"event":"ai_usage","id":id,"off":true}), &None).await;
    }
}

/// A presence round found `host` online: its watch starts again if it is due and the component is on.
pub(crate) fn ensure_watch(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    if hub.ai_usage.on.lock().unwrap().contains(&host.id) {
        switched_on(hub, host);
    }
}

/// `id` went offline: its watch stops and the GUI hears `gone`. Whether the component is on is asked again when it
/// is back (its `watch_components` starts over).
pub(crate) async fn stop_watch(hub: &Hub, id: &str) {
    hub.ai_usage.on.lock().unwrap().remove(id);
    let removed = hub.ai_usage.watches.0.lock().unwrap().remove(id);
    if let Some(w) = removed {
        if let Watch::Running(task) = w {
            task.abort();
        }
        hub.emit(json!({"event":"ai_usage","id":id,"gone":true}), &None).await;
    }
}

/// Every watch stops (the hub goes quiet): the hosts they were for.
pub(crate) fn take_all(hub: &Hub) -> Vec<String> {
    hub.ai_usage.on.lock().unwrap().clear();
    let all: Vec<(String, Watch)> = hub.ai_usage.watches.0.lock().unwrap().drain().collect();
    all.into_iter()
        .map(|(id, w)| {
            if let Watch::Running(task) = w {
                task.abort();
            }
            id
        })
        .collect()
}

pub(crate) async fn gone(hub: &Hub, ids: Vec<String>) {
    for id in ids {
        hub.emit(json!({"event":"ai_usage","id":id,"gone":true}), &None).await;
    }
}

/// The watches of hosts no longer in `hosts` stop.
pub(crate) async fn stop_gone(hub: &Hub, hosts: &[Host]) {
    let gone: Vec<String> = hub.ai_usage.watches.0.lock().unwrap().keys().filter(|id| !hosts.iter().any(|h| h.id == **id)).cloned().collect();
    for id in gone {
        stop_watch(hub, &id).await;
    }
}

fn end_of(error: &str) -> Next {
    match error {
        "component_off" => Next::Off,
        e => match after_end(e) {
            Next::Unsupported => Next::Unsupported,
            _ => Next::Retry,
        },
    }
}

/// One watch: each line is an `ai_usage` event. Quiet, like the presence probe.
async fn watch(hub: Arc<Hub>, host: Host, delay: Option<Duration>) {
    let id = host.id.as_str();
    let (mut streamed, mut path) = (false, "");
    let Err(e) = QUIET.scope(true, follow(&hub, &host, &mut streamed, &mut path)).await;
    if hub.hosts.get(id).is_none() {
        return;
    }
    if !path.is_empty() {
        hub.stream_ended(id, path, &e);
    }
    let error = format!("{e:#}");
    let (next, ev) = match end_of(&error) {
        Next::Unsupported => (Next::Unsupported, json!({"event":"ai_usage","id":id,"unsupported":true})),
        Next::Off => (Next::Off, json!({"event":"ai_usage","id":id,"off":true})),
        Next::Retry => (Next::Retry, json!({"event":"ai_usage","id":id,"error":error})),
    };
    if let Some(w) = hub.ai_usage.watches.0.lock().unwrap().get_mut(id) {
        *w = ended(next, delay.filter(|_| !streamed), Instant::now());
    }
    hub.emit(ev, &None).await;
}

async fn follow(hub: &Hub, host: &Host, streamed: &mut bool, path: &mut &'static str) -> Result<std::convert::Infallible> {
    let (mut s, mut r, went) = hub.request(host, &Op::WatchAiUsage).await?;
    *path = went;
    loop {
        *streamed = true;
        hub.emit(event(&host.id, r), &None).await;
        r = check(tokio::time::timeout(QUIET_FOR, read_json(&mut s)).await.map_err(|_| anyhow::anyhow!("no line for {}s", QUIET_FOR.as_secs()))??)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switched_off_component_is_off() {
        assert_eq!(end_of("component_off"), Next::Off);
        assert_eq!(end_of("unknown op"), Next::Unsupported);
        assert_eq!(end_of("no data"), Next::Retry);
    }

    #[test]
    fn a_snapshot_becomes_an_event() {
        assert_eq!(event("d1", json!({"ok":true,"at":5})), json!({"event":"ai_usage","id":"d1","at":5}));
    }
}
