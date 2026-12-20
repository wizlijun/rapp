//! The AI usage requests (AI usage spec §15), between devices (`peer.rs`) and on the local IPC (`ipc.rs`). While the
//! component is off every one of them answers `component_off`. The snapshot and the daily rows may be read by whoever
//! may `list_apps`; the tasks (their titles are what the user first said to the agent), linking and clearing take a
//! key-trusted device.

use super::{adapters::Provider, link, Shared, ID};
use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::Peer;
use rapp_net::msg::Op;
use crate::state::State;
use anyhow::Result;
use rapp_net::line::{err, write_json};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The least time between two lines of `watch_ai_usage`.
const PUSH_EVERY: Duration = Duration::from_secs(5);

fn shared(state: &State) -> Result<&Arc<Shared>, Value> {
    let Some(s) = &state.ai_usage else { return Err(err("unknown op")) };
    if !state.components.is_on(ID) {
        return Err(crate::components::off_reply(ID));
    }
    Ok(s)
}

/// `{"ok":true, ..snapshot}`; `no data` before the first pass.
pub fn reply(state: &State) -> Value {
    let s = match shared(state) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let snap = s.snapshot.lock().unwrap().clone();
    if snap.is_null() {
        return err("no data");
    }
    with_ok(snap)
}

fn with_ok(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.insert("ok".into(), json!(true));
    }
    v
}

/// `ai_usage_daily {days}`: the last `days` local days (at most 2 years), newest first, each with its cost.
pub fn daily(state: &State, days: u64) -> Value {
    let s = match shared(state) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let days = days.clamp(1, super::store::KEEP_DAILY_DAYS as u64) as i64;
    let now = super::time::now();
    let from = super::time::days_before(now, days - 1);
    let snap = s.snapshot.lock().unwrap().clone();
    let plans = match s.cfg.lock().unwrap().as_ref() {
        Some(c) => super::plans(c, &snap["subscriptions"]),
        None => Default::default(),
    };
    let guard = s.store.lock().unwrap();
    let Some(store) = guard.as_ref() else { return err("no data") };
    let rows: Vec<Value> = store.daily.range(from..).rev().map(|(_, r)| super::with_cost(r, &plans)).collect();
    json!({"ok": true, "days": rows, "currency": snap["currency"], "per_usd": snap["per_usd"], "priced_at": super::price::PRICED_AT})
}

/// `ai_usage_budget` (`rapp tokens budget`): the daily budget, the maze's share of it (`maze.share` of the Host's
/// `rapp-host.json`, the default when it cannot be read) and the noon-to-noon window it covers now.
pub fn budget(state: &State) -> Value {
    use chrono::TimeZone;
    let s = match shared(state) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let dir = crate::host::settings::host_dir(state);
    let share = dir.as_deref().and_then(|d| rapp_patrol::config::Config::load(d).ok()).map_or(super::budget::DEFAULT_SHARE, |c| c.maze.share);
    let now = super::time::now();
    let local = chrono::Local.timestamp_opt(now, 0).single().map(|d| d.naive_local()).unwrap_or_default();
    let (from, until) = super::budget::quota_window(local);
    let unix = |t: chrono::NaiveDateTime| chrono::Local.from_local_datetime(&t).earliest().map_or(0, |d| d.timestamp());
    // What the maze used of this share (plan Task 9), by the stretches the Host component kept.
    let spans = dir.map(|d| crate::host::maze::run::Maze::load(&d).file.spans_at(unix(from).max(0) as u64, now.max(0) as u64)).unwrap_or_default();
    let guard = s.store.lock().unwrap();
    let Some(store) = guard.as_ref() else { return err("no data") };
    // The share's day, not the calendar's: midnight brings no new budget (host roles and maze, review 5).
    let b = super::budget::budget_of(&store.daily, &crate::host::maze::run::share_day(local).format("%Y-%m-%d").to_string(), share);
    let used = crate::host::maze::inputs::maze_used(&store.tasks, &spans);
    drop(guard);
    json!({"ok": true, "week": b.week, "daily": b.daily, "share": b.share, "maze": b.maze, "used": used, "window": {"from": unix(from), "until": unix(until)}})
}

/// `ai_usage_tasks {since, until?}`: the tasks active in that time, newest first (at most 500).
pub fn tasks(state: &State, since: i64, until: Option<i64>) -> Value {
    let s = match shared(state) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let snap = s.snapshot.lock().unwrap().clone();
    let plans = match s.cfg.lock().unwrap().as_ref() {
        Some(c) => super::plans(c, &snap["subscriptions"]),
        None => Default::default(),
    };
    let live = s.live.lock().unwrap().clone();
    let guard = s.store.lock().unwrap();
    let Some(store) = guard.as_ref() else { return err("no data") };
    let list: Vec<Value> = store
        .tasks_between(since, until.unwrap_or(i64::MAX / 2))
        .into_iter()
        .take(500)
        .map(|t| {
            let mut v = t.json(plans.get(&t.provider).map(String::as_str) != Some("none"));
            if let Some(term) = live.get(&t.id()) {
                v["term"] = json!(term);
            }
            v
        })
        .collect();
    json!({"ok": true, "tasks": list})
}

/// `ai_usage_refresh`: a pass over the files now; the snapshot after it (10 s at most).
pub async fn refresh(state: &State) -> Value {
    let s = match shared(state) {
        Ok(s) => s.clone(),
        Err(e) => return e,
    };
    let mut passes = s.passes.subscribe();
    passes.mark_unchanged();
    s.wake.notify_one();
    let _ = tokio::time::timeout(Duration::from_secs(10), passes.changed()).await;
    reply(state)
}

/// `ai_usage_link {provider, on}`: links (or unlinks) the provider's status bar; `by` is logged.
pub async fn set_link(state: &State, provider: &str, on: bool, by: Value) -> Value {
    let s = match shared(state) {
        Ok(s) => s.clone(),
        Err(e) => return e,
    };
    let Some(p) = Provider::of(provider).filter(|p| p.linkable()) else { return err("this provider has nothing to link") };
    let (home, owner) = match super::user_home(state, &s.opts) {
        Ok(h) => h,
        Err(why) => return super::home_err(why),
    };
    let keep = super::dir(state);
    let relay = super::relay_command(&s.opts, p);
    let done = tokio::task::spawn_blocking(move || {
        if on {
            link::link(p, &home, &keep, &relay, owner)
        } else {
            link::unlink(p, &home, &keep, owner)
        }
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string().into()));
    let mut fields = if by.is_object() { by } else { json!({}) };
    fields["provider"] = json!(provider);
    fields["on"] = json!(on);
    if let Err(e) = done {
        fields["err"] = json!(e.say);
        state.log.event(rapp_net::log::Lvl::Warn, "ai_usage_link_failed", fields);
        return e.err();
    }
    state.log.event(rapp_net::log::Lvl::Info, "ai_usage_link", fields);
    let r = refresh(state).await;
    json!({"ok": true, "provider": provider, "quota_link": on, "snapshot": r})
}

/// `ai_usage_clear`: drops the records (the logs still there are read again).
pub async fn clear(state: &State, by: Value) -> Value {
    let s = match shared(state) {
        Ok(s) => s.clone(),
        Err(e) => return e,
    };
    s.clear.store(true, std::sync::atomic::Ordering::SeqCst);
    state.log.event(rapp_net::log::Lvl::Info, "ai_usage_clear", if by.is_object() { by } else { json!({}) });
    refresh(state).await
}

/// `watch_ai_usage`: the snapshot, then again whenever it changes (5 s apart at most often), until the other side
/// closes; switching the component off ends it with a last line `component_off`.
pub async fn follow<S: AsyncRead + AsyncWrite + Unpin>(state: &State, s: &mut S) -> Result<()> {
    let sh = match shared(state) {
        Ok(sh) => sh.clone(),
        Err(e) => {
            write_json(s, &e).await?;
            s.shutdown().await?;
            return Ok(());
        }
    };
    let mut tick = sh.tick.subscribe();
    tick.mark_unchanged();
    let mut switched = state.components.changed();
    switched.mark_unchanged();
    let mut buf = [0u8; 256];
    // The first pass may not be done yet: wait for it (the other side closing, or the switch, still end it).
    while sh.snapshot.lock().unwrap().is_null() {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                let _ = s.shutdown().await;
                return Ok(());
            },
            r = tick.changed() => if r.is_err() { break },
            r = switched.changed() => if r.is_err() || !state.components.is_on(ID) { break },
        }
    }
    let first = reply(state);
    write_json(s, &first).await?;
    if first["ok"] != true {
        let _ = s.shutdown().await;
        return Ok(());
    }
    let mut last = tokio::time::Instant::now();
    loop {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                break;
            },
            r = tick.changed() => {
                if r.is_err() {
                    break;
                }
                let wait = PUSH_EVERY.saturating_sub(last.elapsed());
                if !wait.is_zero() {
                    tokio::time::sleep(wait).await;
                }
                tick.mark_unchanged();
                let line = reply(state);
                last = tokio::time::Instant::now();
                if write_json(s, &line).await.is_err() || line["ok"] != true {
                    break;
                }
            }
            r = switched.changed() => {
                if r.is_err() {
                    break;
                }
                if !state.components.is_on(ID) {
                    let _ = write_json(s, &crate::components::off_reply(ID)).await;
                    break;
                }
            }
        }
    }
    let _ = s.shutdown().await;
    Ok(())
}

/// An AI usage request from another device. Polled ones are not logged on success.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, op: Op) -> Result<()> {
    let trusted = |what: &str| match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(_) => None,
        Err(d) => {
            state.log.event(rapp_net::log::Lvl::Warn, "ai_usage_refused", By::Remote(peer).fields(json!({"reason": d.as_str(), "op": what})));
            Some(err(d.as_str()))
        }
    };
    let reply = match op {
        Op::WatchAiUsage => return follow(state, &mut s).await,
        Op::AiUsage => reply(state),
        Op::AiUsageDaily { days } => daily(state, days),
        Op::AiUsageRefresh => refresh(state).await,
        Op::AiUsageTasks { since, until } => match trusted("ai_usage_tasks") {
            Some(e) => e,
            None => tasks(state, since, until),
        },
        Op::AiUsageLink { provider, on } => match trusted("ai_usage_link") {
            Some(e) => e,
            None => set_link(state, &provider, on, By::Remote(peer).fields(json!({}))).await,
        },
        Op::AiUsageClear => match trusted("ai_usage_clear") {
            Some(e) => e,
            None => clear(state, By::Remote(peer).fields(json!({}))).await,
        },
        _ => err("unknown op"),
    };
    write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

/// The local IPC's AI usage commands (`cmd` is the request's name).
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let local = || By::Local.fields(json!({}));
    match cmd["cmd"].as_str().unwrap_or("") {
        "ai_usage" => reply(state),
        "ai_usage_daily" => daily(state, cmd["days"].as_u64().unwrap_or(30)),
        "ai_usage_budget" => budget(state),
        "ai_usage_tasks" => tasks(state, cmd["since"].as_i64().unwrap_or(0), cmd["until"].as_i64()),
        "ai_usage_refresh" => refresh(state).await,
        "ai_usage_link" => match (cmd["provider"].as_str(), cmd["on"].as_bool()) {
            (Some(p), Some(on)) => set_link(state, p, on, local()).await,
            _ => err("provider and on required"),
        },
        "ai_usage_clear" => clear(state, local()).await,
        _ => err("unknown cmd"),
    }
}
