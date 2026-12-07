//! Session files between devices: what another device asks of this one (`request`), and asking another for a session's
//! list (`list_of`).

use super::local::{in_time, list};
use crate::peer::log_request;
use crate::state::{Peer, State};
use anyhow::Result;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// How long another device has for its list, finding a way to it included: less than the 30 s `rapp res` waits.
const LIST_WAIT: Duration = Duration::from_secs(25);

/// How long this device takes to find a reply for another: that one gives up after 20 s, and then closes the direct
/// connection it holds with everything on it.
const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// How long the other device has to take a reply; it gives up on one after 20 s itself.
const TAKE_WAIT: Duration = Duration::from_secs(20);

/// `res_list`, `res_get` or `res_put` from another device, behind the gate of the terminal requests. The access record
/// has the op and the result only: never a session, path or name.
pub async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> Result<()> {
    let what = match op {
        Op::ResList { .. } => json!({"op": "res_list"}),
        Op::ResGet { .. } => json!({"op": "res_get"}),
        Op::ResPut { .. } => json!({"op": "res_put"}),
        _ => json!({}),
    };
    let r = match crate::term::allowed(state) {
        Err(e) => err(&e),
        Ok(_) => match op {
            Op::ResList { term } => in_time(ANSWER_WAIT, async { Ok(list(state, &term).await) }).await.unwrap_or_else(|r| r),
            _ => err("unknown op"),
        },
    };
    log_request(state, peer, what, &r);
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    // In a channel through the relay, a stream that is dropped loses what its window (1 MiB) does not let out yet: it
    // is kept until the other side has the reply and closes.
    let _ = tokio::time::timeout(TAKE_WAIT, s.read(&mut [0u8; 1])).await;
    Ok(())
}

/// What session `term` of the device `id` has handed over, in the shape of this device's own list, or why not: its
/// refusal as it is (`unknown op` from an older version), or what kept it from being asked.
pub async fn list_of(state: &State, id: &str, term: &str) -> Value {
    let op = Op::ResList { term: term.to_string() };
    match tokio::time::timeout(LIST_WAIT, crate::pipe::request(state, id, &op)).await {
        Ok(Ok(r)) => made_anew(&r, id, term),
        Ok(Err(e)) => err(e.as_str()),
        Err(_) => err("no reply"),
    }
}

/// The reply of device `id` with nothing taken at its word: only the known fields, each of its type, and addresses
/// that lead to that device and session whatever it wrote there. An item without a path is left out.
fn made_anew(reply: &Value, id: &str, term: &str) -> Value {
    if reply["ok"] != true {
        return err(reply["error"].as_str().unwrap_or("bad reply"));
    }
    let Some(items) = reply["items"].as_array() else { return err("bad reply") };
    let item = |i: &Value| {
        let path = i["path"].as_str().filter(|p| !p.is_empty())?;
        Some(json!({"addr": rapp_net::res_addr::format(id, term, path), "path": path, "how": i["how"].as_str(), "by": i["by"].as_str(),
            "at": i["at"].as_u64(), "size": i["size"].as_u64(), "exists": i["exists"] == true}))
    };
    ok(json!({"device": id, "term": term, "items": items.iter().filter_map(item).collect::<Vec<Value>>()}))
}
