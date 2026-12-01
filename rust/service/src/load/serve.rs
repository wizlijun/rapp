//! `load` and `watch_load` (device-load spec §10): this device's load as a reply, or as a stream that follows the
//! sampler. Asked by other devices (`peer.rs`) and on the local IPC (`ipc.rs`). Polled, like `ping`: never logged
//! on success.

use super::Load;
use crate::state::State;
use anyhow::Result;
use rapp_net::line::{err, write_json};
use serde_json::{Map, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Whether this device's text terminals can be used now (`snapshot.term`). Asked on every reply and every line, so
/// it never logs: a broken `term.json` would otherwise add a warning per watcher every sample.
fn term(state: &State) -> bool {
    crate::term::usable(state)
}

/// Whether the sampler has given anything yet.
fn has_data(load: &Load) -> bool {
    !load.hist.lock().unwrap().point_json().is_null()
}

/// Whether the 系统资源 component is switched on.
fn on(state: &State) -> bool {
    state.components.is_on(super::component::ID)
}

/// `{"ok":true, ..snapshot}` with `"history":[..]` when asked; `no data` before the first sample, `unknown op`
/// when this service has no sampling (pre-login), `component_off` when the 系统资源 component is switched off. `top`
/// is accepted, but no sampler gives one in this version, so it is never in the reply.
pub fn reply(state: &State, history: bool, _top: bool) -> Value {
    let Some(load) = &state.load else { return err("unknown op") };
    if !on(state) {
        return crate::components::off_reply(super::component::ID);
    }
    let term = term(state);
    if !has_data(load) {
        return err("no data");
    }
    let keys = no_lock_keys(state);
    let hist = load.hist.lock().unwrap();
    let mut o = with_ok(hist.snapshot(term));
    o.extend(keys);
    if history {
        o.insert("history".into(), hist.history_json());
    }
    o.into()
}

/// One line after a tick: the snapshot and the newest point. Without `point` (no sample was taken) when 不锁屏
/// changed in between.
fn line(state: &State, point: bool) -> Value {
    let Some(load) = &state.load else { return err("unknown op") };
    if !on(state) {
        return crate::components::off_reply(super::component::ID);
    }
    let term = term(state);
    let keys = no_lock_keys(state);
    let hist = load.hist.lock().unwrap();
    let mut o = with_ok(hist.snapshot(term));
    o.extend(keys);
    if point {
        o.insert("point".into(), hist.point_json());
    }
    o.into()
}

/// `no_lock_held` where the snapshot carries it; None elsewhere, so nothing is pushed for it. The switch itself
/// is not watched: just after it goes on the hold has not settled, and a push then would flash
/// 「没能保持唤醒」 for the settle. Its line comes when the hold does (or, going off, when the hold ends).
fn no_lock_now(state: &State, supported: bool) -> Option<bool> {
    supported.then(|| state.no_lock.held())
}

/// `no_lock` and `no_lock_held`, live, only on a device that can keep itself awake (the GUI shows the card by the key).
fn no_lock_keys(state: &State) -> Map<String, Value> {
    let on = state.cfg.lock().unwrap().no_lock();
    let mut m = Map::new();
    add_no_lock_keys(&mut m, crate::no_lock::supported(), on, state.no_lock.held());
    m
}

fn add_no_lock_keys(o: &mut Map<String, Value>, supported: bool, on: bool, held: bool) {
    if supported {
        o.insert("no_lock".into(), on.into());
        o.insert("no_lock_held".into(), held.into());
    }
}

/// `{"ok":true}` first, then the snapshot's keys.
fn with_ok(snapshot: Value) -> Map<String, Value> {
    let mut o = Map::new();
    o.insert("ok".into(), true.into());
    if let Value::Object(m) = snapshot {
        o.extend(m);
    }
    o
}

/// The first line is `reply(true, false)`; then one line per sample, and one more (without `point`) as soon as
/// the 不锁屏 hold comes or goes, until the other side closes (what it writes is ignored). Before the first
/// sample it waits for one, so a watch opened as the service starts gets data, not `no data`; the other side
/// closing meanwhile still ends it. A first line that is an error ends the stream. Switching the 系统资源 component off
/// ends it too, with a last line `component_off`.
pub async fn follow<S: AsyncRead + AsyncWrite + Unpin>(state: &State, s: &mut S) -> Result<()> {
    let Some(load) = &state.load else {
        write_json(s, &err("unknown op")).await?;
        s.shutdown().await?;
        return Ok(());
    };
    // Subscribed before the first line is made, so no sample (or switch) falls between the two.
    let mut tick = load.tick.subscribe();
    tick.mark_unchanged();
    let mut changed = state.changed.subscribe();
    changed.mark_unchanged();
    let mut switched = state.components.changed();
    switched.mark_unchanged();
    let supported = crate::no_lock::supported();
    let mut buf = [0u8; 256];
    while on(state) && !has_data(load) {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                let _ = s.shutdown().await;
                return Ok(());
            },
            changed = tick.changed() => if changed.is_err() {
                let _ = s.shutdown().await;
                return Ok(());
            },
            r = switched.changed() => if r.is_err() {
                let _ = s.shutdown().await;
                return Ok(());
            }
        }
    }
    let mut sent = no_lock_now(state, supported);
    let first = reply(state, true, false);
    write_json(s, &first).await?;
    if first["ok"] != true {
        s.shutdown().await?;
        return Ok(());
    }
    loop {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                break;
            },
            r = tick.changed() => {
                sent = no_lock_now(state, supported);
                let l = line(state, true);
                if r.is_err() || write_json(s, &l).await.is_err() || l["ok"] != true {
                    break;
                }
            }
            // Any component changed: the stream ends if this one was switched off.
            r = switched.changed() => {
                if r.is_err() {
                    break;
                }
                if !on(state) {
                    let _ = write_json(s, &crate::components::off_reply(super::component::ID)).await;
                    break;
                }
            }
            // Wakes for any change of the service's state; a line goes out only when the hold came or went.
            r = changed.changed(), if supported => {
                if r.is_err() {
                    break;
                }
                let now = no_lock_now(state, supported);
                if now != sent {
                    sent = now;
                    let l = line(state, false);
                    if write_json(s, &l).await.is_err() || l["ok"] != true {
                        break;
                    }
                }
            }
        }
    }
    // The other side may be gone already.
    let _ = s.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::add_no_lock_keys;
    use serde_json::{json, Map, Value};

    #[test]
    fn no_lock_keys_only_when_supported() {
        let mut m = Map::new();
        add_no_lock_keys(&mut m, false, true, true);
        assert!(m.is_empty());
        add_no_lock_keys(&mut m, true, true, true);
        assert_eq!(Value::Object(m), json!({"no_lock":true,"no_lock_held":true}));
    }
}
