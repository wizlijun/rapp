//! `rapp host adopt` / `release` (adopt-term spec §2.3): this device's terminal `term` handed to its Host, or taken back. Where
//! the command comes from is the process at the other end of the IPC (`pid`), which serve finds in a terminal or not, never
//! what it says (`RAPP_TERM`): from no terminal it is done at once, from any terminal of rApp's a card waits for a person.
//! Only this device: no `--on` (§2.5). With `look`, the terminals handed over (`rapp host status`).

use crate::state::State;
use crate::term::Within;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

/// How long serve has for it, before any wait for a person.
const WAIT: Duration = Duration::from_secs(20);
/// How long a person is waited for at most, and when not said (as `term send`'s `--hold`).
const HOLD: u64 = 100;
const HOLD_MAX: u64 = 600;

fn err(e: &str) -> Value {
    json!({"ok": false, "error": e})
}

/// `host_adopt` from the IPC: `{"term", "off"?, "hold"?}`, or `{"look": true}`. Once `left` completes (the command line hung
/// up) serve sees the request closed, and no card it waits on is given up for it.
pub async fn ipc(state: &Arc<State>, cmd: &Value, pid: Option<u32>, left: impl Future<Output = ()>) -> Value {
    if !cmd["device"].is_null() && cmd["device"] != "" {
        return err("this device only");
    }
    if cmd["look"] == true {
        return match crate::term::ask(state, &json!({"op": "adopted"})).await {
            Ok(v) => v,
            Err(e) => err(&e.to_string()),
        };
    }
    let Some(term) = cmd["term"].as_str().filter(|t| !t.is_empty()) else { return err("term") };
    let off = cmd["off"] == true;
    let hold = cmd["hold"].as_u64().unwrap_or(HOLD).min(HOLD_MAX);
    let here = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone();
    let req = json!({"op": "adopt", "term": term, "off": off, "caller_pid": pid, "here": here, "hold": hold});
    let v = crate::term::local_watched(state, &req, Within::Up(WAIT + Duration::from_secs(hold)), left, "unsure").await;
    // What came of it, never which terminal.
    state.log.event(Lvl::Info, "host_adopt", json!({"off": off, "ok": v["ok"] == true, "error": v["error"], "changed": v["changed"]}));
    v
}
