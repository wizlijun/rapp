//! `trust_ls` and `trust_close` on the local IPC (exec-permission spec §4.3), for `rapp trust`. Opening a kind is not
//! here: only a person does that, on the app's 「放行」 page. Closing one leaves a line in the audit record.

use crate::state::State;
use rapp_net::audit::{self, decision, via, who, Line, Term};
use rapp_net::log::Lvl;
use rapp_net::trust::{self, Trust};
use serde_json::{json, Value};
use std::sync::Mutex;

/// One change of `trust.json` at a time.
static FILE: Mutex<()> = Mutex::new(());

const NO_ROOT: &str = "no data root";

/// `{"ok":true,"open":[..]}`, with `why` when the file cannot be used.
pub fn list(state: &State) -> Value {
    let Some(root) = state.own_name.data_root() else { return rapp_net::line::err(NO_ROOT) };
    let (t, why) = Trust::load(root);
    let mut v = json!({"ok": true, "open": t.open});
    if let Some(why) = why {
        v["why"] = json!(why);
    }
    v
}

/// Closes `cmd.kind`: `{"ok":true,"closed":bool}`. `cmd.caller`: the terminal the command was run in, if any.
pub fn close(state: &State, cmd: &Value) -> Value {
    let Some(root) = state.own_name.data_root() else { return rapp_net::line::err(NO_ROOT) };
    let Some(kind) = cmd["kind"].as_str().filter(|k| !k.trim().is_empty()) else { return rapp_net::line::err("kind") };
    let closed = {
        let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
        match trust::close(root, kind) {
            Ok(c) => c,
            Err(_) => return rapp_net::line::err("cannot write"),
        }
    };
    if closed {
        let caller = cmd["caller"].as_str().filter(|c| !c.is_empty()).map(|id| Term { id: id.into(), ..Default::default() });
        let line = Line {
            ts: audit::now_ms(),
            via: via::TRUST.into(),
            who: who::TERM.into(),
            caller,
            kind: vec![kind.into()],
            decision: decision::CLOSED.into(),
            ..Default::default()
        };
        if let Err(e) = audit::append(root, &line) {
            state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
        }
    }
    json!({"ok": true, "closed": closed})
}
