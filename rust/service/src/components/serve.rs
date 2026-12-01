//! `components`, `set_component` and `watch_components` (components spec §8.1), asked by other devices (`peer.rs`)
//! and on the local IPC (`ipc.rs`). Reading is open to whoever may `list_apps`; changing takes a key-trusted device,
//! as 不锁屏 does, and is logged with who did it.

use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::{Peer, State};
use anyhow::Result;
use rapp_net::line::{err, write_json};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// `{"ok":true,"components":[..]}`.
pub fn list(state: &State) -> Value {
    json!({"ok": true, "components": state.components.list_json()})
}

/// The local `set_component` (`{"cmd":"set_component","id",..}`): the user of this device.
pub async fn ipc_set(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(id) = cmd["id"].as_str() else { return err("id required") };
    let config = cmd.get("config").filter(|v| !v.is_null()).cloned();
    if cmd["on"].as_bool().is_none() && config.is_none() {
        return err("on or config required");
    }
    state.components.set(state, id, cmd["on"].as_bool(), config, cmd["rev"].as_u64(), By::Local.fields(json!({}))).await
}

/// `components`, `watch_components` or `set_component` from another device.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, op: Op) -> Result<()> {
    let reply = match op {
        Op::WatchComponents => return follow(state, &mut s).await,
        Op::Components => list(state),
        Op::SetComponent { id, on, config, rev } => {
            if let Err(d) = admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
                let fields = By::Remote(peer).fields(json!({"reason": d.as_str(), "id": id}));
                state.log.event(Lvl::Warn, "component_refused", fields);
                err(d.as_str())
            } else if on.is_none() && config.is_none() {
                err("on or config required")
            } else {
                state.components.set(state, &id, on, config, rev, By::Remote(peer).fields(json!({}))).await
            }
        }
        _ => err("unknown op"),
    };
    write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

/// The list, then the whole list again at every change, until the other side closes (what it writes is ignored).
pub async fn follow<S: AsyncRead + AsyncWrite + Unpin>(state: &State, s: &mut S) -> Result<()> {
    // Subscribed before the first line is made, so no change falls between the two.
    let mut changed = state.components.changed();
    changed.mark_unchanged();
    write_json(s, &list(state)).await?;
    let mut buf = [0u8; 256];
    loop {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                break;
            },
            r = changed.changed() => {
                if r.is_err() || write_json(s, &list(state)).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = s.shutdown().await;
    Ok(())
}
