//! Each device's two bars now, in the center service (roundtable spec §10.3, 峻哥 12-26): every device's service writes
//! what its Host's `LD` and `TK` are now into the center service's prefs document `metrics-now`, and `metric_ls` on any
//! device reads them all from there (phones and tablets too, by the device they ask): no device is asked for its numbers
//! one by one. Only the latest of each device is kept, never a history: each device keeps its own (the load history, the
//! token ledger).
//!
//! How often is adaptive (东家 12-26): somebody looking is a signal. While the round table or the phone's chat list is
//! open, the device answering their `metric_ls {watch:true}` keeps a 「有人在看」 entry in the document `metrics-watch`
//! (until 2 minutes on, renewed at most once a minute); opened after the signal had lapsed, it also asks every device to
//! write at once (`asked`). Each device looks at that small document once a tick (60 s ± 15, at random). Somebody
//! looking: it writes every tick, its two counting for 180 s. Nobody: only when a bar's level changes or its value moves
//! by 15 or more, and once every 15 minutes as a heartbeat, its two counting for 20 minutes.
//!
//! `metrics-now`: `{"v":1,"by":{"<device id>":{"name","at":<s>,"ttl":<s>,"program"?,"metrics":[<LD>?,<TK>?]}}}`.
//! `metrics-watch`: `{"v":1,"by":{"<device id>":{"until":<s>,"asked":<s>?}}}`. One document each, one key per device, each
//! device writing only its own key, with the center's read-change-write that has the `at` read as `base` (center_doc):
//! two devices writing at once both land, the later one reading the earlier one's key again after its 409 (【我定的】: one
//! document, so one read lists every device, also the ones this device never reached).

use std::sync::Arc;
use std::time::Duration;

use rand::Rng;
use serde_json::{json, Map, Value};

use crate::outbox::send::Conn;
use crate::state::State;

pub const DOC: &str = "metrics-now";
/// The 「有人在看」 signal.
pub const WATCH_DOC: &str = "metrics-watch";
/// A tick: each device looks at the signal and maybe writes, every `EVERY` give or take `JITTER` at random (【我定的】).
pub const EVERY: Duration = Duration::from_secs(60);
pub const JITTER: Duration = Duration::from_secs(15);
/// How long one `metric_ls {watch:true}` keeps the signal on (seconds, 【我定的】); renewed at most every [`RENEW`].
pub const WATCH_FOR: u64 = 120;
pub const RENEW: u64 = 60;
/// How long a device's two count after it wrote them while somebody looks (three ticks missed) and while nobody does
/// (past one heartbeat), seconds (【我定的】).
pub const FAST_TTL: u64 = 180;
pub const SLOW_TTL: u64 = 20 * 60;
/// Nobody looking: a write at least this often (seconds), else only for a change this big (【我定的】).
pub const HEARTBEAT: u64 = 15 * 60;
pub const BIG_STEP: f64 = 15.0;
/// A device not heard from for this long is dropped when a document is written (seconds, 【我定的】).
pub const KEEP: u64 = 7 * 24 * 3600;
/// How many times one write is tried when other devices keep writing in between.
const TRIES: u32 = 4;

/// The wait before the next write for a draw `r` in [0, 1): `EVERY - JITTER` to `EVERY + JITTER`.
pub fn wait_for(r: f64) -> Duration {
    let r = if r.is_finite() { r.clamp(0.0, 1.0) } else { 0.5 };
    (EVERY - JITTER) + (JITTER * 2).mul_f64(r)
}

/// The wait before the next write, drawn now.
pub fn next_wait() -> Duration {
    wait_for(rand::rng().random_range(0.0..1.0))
}

/// What this device writes: its name, when (`now`), how long it counts (`ttl`), the Host's program if one runs, its bars.
pub fn snapshot(name: &str, program: Option<&str>, metrics: &[Value], ttl: u64, now: u64) -> Value {
    let mut s = json!({"name": name, "at": now, "ttl": ttl, "metrics": metrics});
    if let Some(p) = program.filter(|p| !p.is_empty()) {
        s["program"] = json!(p);
    }
    s
}

/// `doc` with `id`'s entry replaced by `snap` and the devices not heard from for [`KEEP`] before `now` gone; the other
/// devices' entries, and keys of a later version, stay as they are. A document that is not one starts empty.
pub fn merge(doc: Value, id: &str, snap: &Value, now: u64) -> Value {
    with_entry(doc, id, snap.clone(), "at", now)
}

/// `doc`'s `by` with `id` set to `entry`, and the other entries whose `time` is more than [`KEEP`] before `now` gone.
fn with_entry(doc: Value, id: &str, entry: Value, time: &str, now: u64) -> Value {
    let mut doc = match doc {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    let mut by = match doc.remove("by") {
        Some(Value::Object(by)) => by,
        _ => Map::new(),
    };
    let floor = now.saturating_sub(KEEP);
    by.retain(|k, v| k != id && v[time].as_u64().is_some_and(|t| t >= floor));
    by.insert(id.to_string(), entry);
    doc.insert("v".into(), json!(1));
    doc.insert("by".into(), Value::Object(by));
    Value::Object(doc)
}

/// The signal `doc` with this device's entry: on `until`, and `asked` now when `ask` (else the one it had).
pub fn merge_watch(doc: Value, id: &str, until: u64, ask: bool, now: u64) -> Value {
    let had = doc["by"][id]["asked"].as_u64();
    let mut e = json!({"until": until});
    if let Some(a) = if ask { Some(now) } else { had } {
        e["asked"] = json!(a);
    }
    with_entry(doc, id, e, "until", now)
}

/// What the signal says at `now`: whether anybody looks, and the last time a device was asked to write at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Watch {
    pub on: bool,
    pub asked: u64,
}

pub fn watch_of(doc: &Value, now: u64) -> Watch {
    let by = doc["by"].as_object().into_iter().flat_map(|m| m.values());
    by.fold(Watch::default(), |w, e| Watch {
        on: w.on || e["until"].as_u64().is_some_and(|u| u > now),
        asked: w.asked.max(e["asked"].as_u64().unwrap_or(0)),
    })
}

/// What this device last wrote, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub at: u64,
    pub metrics: Vec<Value>,
}

/// Whether `next` differs enough from `last` to be written while nobody looks: a bar come or gone, another level, a
/// value moved by [`BIG_STEP`] or more.
pub fn changed(last: &[Value], next: &[Value]) -> bool {
    let of = |ms: &[Value], n: &Value| ms.iter().find(|m| m["name"] == *n).cloned();
    let names = last.iter().chain(next).map(|m| m["name"].clone());
    names.into_iter().any(|n| match (of(last, &n), of(next, &n)) {
        (Some(a), Some(b)) => {
            let step = (a["value"].as_f64().unwrap_or(0.0) - b["value"].as_f64().unwrap_or(0.0)).abs();
            a["level"] != b["level"] || step >= BIG_STEP
        }
        _ => true,
    })
}

/// Why this device writes at this tick (`now`), or None: it was asked after its last write; somebody looks; nobody
/// does and a bar changed, or the heartbeat is due. Nothing without a bar.
pub fn due(last: Option<&Sent>, next: &[Value], watch: Watch, now: u64) -> Option<&'static str> {
    if next.is_empty() {
        return None;
    }
    let Some(last) = last else { return Some("first") };
    if watch.asked > last.at {
        Some("asked")
    } else if watch.on {
        Some("watched")
    } else if changed(&last.metrics, next) {
        Some("changed")
    } else if now >= last.at.saturating_add(HEARTBEAT) {
        Some("heartbeat")
    } else {
        None
    }
}

/// How long what is written at a tick counts: short while somebody looks, long while nobody does.
pub fn ttl_for(watch: Watch) -> u64 {
    if watch.on { FAST_TTL } else { SLOW_TTL }
}

/// This device's part in the signal and in what it wrote; memory only (`State::metric_now`).
#[derive(Debug, Default)]
pub struct Local {
    pub sent: Option<Sent>,
    /// When it last wrote the signal, and until when that keeps it on.
    pub watch_wrote: Option<u64>,
    pub watch_until: u64,
}

/// A `metric_ls {watch:true}` at `now`: whether the signal is to be written (it was not for [`RENEW`]), and if so
/// whether to ask everyone to write at once (the one this device kept on had lapsed: the board was just opened). Notes
/// the write in `l`.
pub fn signal_due(l: &mut Local, now: u64) -> Option<bool> {
    if l.watch_wrote.is_some_and(|w| now < w.saturating_add(RENEW)) {
        return None;
    }
    let ask = l.watch_until <= now;
    l.watch_wrote = Some(now);
    l.watch_until = now + WATCH_FOR;
    Some(ask)
}

/// One device's bars as `metric_ls` lists them: its id, its name, its `LD` and `TK`.
pub type Entry = (String, String, Vec<Value>);

/// Every device in `doc`, oldest key first as the document has them: each bar with `who` its device, and `stale` when
/// it is past its own `ttl` or the device has not written for longer than its snapshot's `ttl` at `now`.
pub fn listed(doc: &Value, now: u64) -> Vec<Entry> {
    let Some(by) = doc["by"].as_object() else { return vec![] };
    let mut out = Vec::new();
    for (id, s) in by {
        let Some(at) = s["at"].as_u64() else { continue };
        let gone = now > at.saturating_add(s["ttl"].as_u64().unwrap_or(FAST_TTL));
        let ms = s["metrics"].as_array().into_iter().flatten().filter(|m| m.is_object() && m["name"].is_string());
        let ms = ms
            .map(|m| {
                let mut m = super::store::marked(m.clone(), now);
                m["who"] = json!(id);
                if gone {
                    m["stale"] = json!(true);
                }
                m
            })
            .collect();
        out.push((id.clone(), s["name"].as_str().unwrap_or("").to_string(), ms));
    }
    out
}

/// The bars `metric_ls` shows: this device's own as just worked out (`local`, the newest), then everyone else's from
/// `others` (the center's document, or what was asked of the devices when there is no center).
pub fn board(local: Option<Entry>, others: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = local.into_iter().collect();
    for e in others {
        if !out.iter().any(|(id, _, _)| *id == e.0) {
            out.push(e);
        }
    }
    out
}

/// The wait before try `i + 2` of a write other devices got in before: a moment, longer each time, at random.
fn pause(i: u32) -> Duration {
    Duration::from_millis(rand::rng().random_range(50..300) * u64::from(i + 1))
}

/// Writes `snap` as `id`'s entry on the connection `c`, at `now` (seconds): tried again a moment later when other
/// devices wrote in between (center_doc's `stale`).
pub(crate) async fn put_with(c: &mut Conn, id: &str, snap: &Value, now: u64) -> Result<(), &'static str> {
    for i in 0..TRIES {
        match crate::center_doc::edit_with(c, DOC, now * 1000, &|d| merge(d, id, snap, now)).await {
            Err("stale") if i + 1 < TRIES => tokio::time::sleep(pause(i)).await,
            r => return r,
        }
    }
    Err("stale")
}

/// Writes the signal on `c`: this device's entry on until `now + WATCH_FOR`, asking everyone when `ask`.
pub(crate) async fn signal_with(c: &mut Conn, id: &str, ask: bool, now: u64) -> Result<(), &'static str> {
    for i in 0..TRIES {
        match crate::center_doc::edit_with(c, WATCH_DOC, now * 1000, &|d| merge_watch(d, id, now + WATCH_FOR, ask, now)).await {
            Err("stale") if i + 1 < TRIES => tokio::time::sleep(pause(i)).await,
            r => return r,
        }
    }
    Err("stale")
}

/// Somebody looks at the bars by this device (`metric_ls {watch:true}`): the signal written in the background when it
/// is due, and on opening this device's own two too, at once. Never waited for: `metric_ls` answers with what it has.
pub(crate) fn looked(state: &Arc<State>) {
    if !crate::center_doc::has_center(state) {
        return;
    }
    let now = crate::state::unix_now();
    let before = {
        let mut l = state.metric_now.lock().unwrap_or_else(|e| e.into_inner());
        let before = (l.watch_wrote, l.watch_until);
        match signal_due(&mut l, now) {
            Some(ask) => (before, ask),
            None => return,
        }
    };
    let ((wrote, until), ask) = before;
    let state = state.clone();
    tokio::spawn(async move {
        let Some(id) = crate::sink::own_id(&state) else { return };
        let r = match crate::center_doc::conn(&state).await {
            Ok(mut c) => signal_with(&mut c, &id, ask, now).await,
            Err(e) => Err(e),
        };
        if r.is_err() {
            // Tried again at the next look; an ask not lost.
            let mut l = state.metric_now.lock().unwrap_or_else(|e| e.into_inner());
            (l.watch_wrote, l.watch_until) = (wrote, until);
            return;
        }
        if ask {
            let _ = tick(&state, true).await;
        }
    });
}

/// One tick: reads the signal, works out this device's two, writes them when [`due`] (or at once when `now_asked`).
/// Nothing without a center service or a device id; a failure waits for the next tick (no error shown anywhere).
pub(crate) async fn tick(state: &Arc<State>, now_asked: bool) -> Result<&'static str, &'static str> {
    if !crate::center_doc::has_center(state) {
        return Err("no_center");
    }
    let mut c = crate::center_doc::conn(state).await?;
    let now = crate::state::unix_now();
    let watch = match crate::center_doc::get_with(&mut c, WATCH_DOC).await {
        Ok((_, d)) => watch_of(&d, now),
        Err(_) => Watch::default(),
    };
    let watch = if now_asked { Watch { on: true, asked: now } } else { watch };
    let Some((id, name, metrics)) = super::local_now(state, now) else { return Err("no_id") };
    let last = state.metric_now.lock().unwrap_or_else(|e| e.into_inner()).sent.clone();
    let Some(why) = due(last.as_ref(), &metrics, watch, now) else { return Ok("not_due") };
    let program = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|h| h.program.clone());
    let snap = snapshot(&name, program.as_deref(), &metrics, ttl_for(watch), now);
    put_with(&mut c, &id, &snap, now).await?;
    state.metric_now.lock().unwrap_or_else(|e| e.into_inner()).sent = Some(Sent { at: now, metrics });
    Ok(why)
}

/// The ticks: the first soon after start (5–20 s, so an open board fills soon), then one every [`next_wait`].
pub(crate) fn spawn(state: Arc<State>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let first = Duration::from_secs(5) + JITTER.mul_f64(rand::rng().random_range(0.0..1.0));
        tokio::time::sleep(first).await;
        loop {
            match tick(&state, false).await {
                Ok("not_due") | Err("no_center" | "no_id") => {}
                Ok(why) => state.log.event(rapp_net::log::Lvl::Debug, "metric_now", json!({"why": why})),
                Err(e) => state.log.event(rapp_net::log::Lvl::Debug, "metric_now", json!({"err": e})),
            }
            tokio::time::sleep(next_wait()).await;
        }
    })
}

#[cfg(test)]
mod tests;
