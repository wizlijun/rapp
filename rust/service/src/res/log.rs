//! Writing the trace of handed-over files (`rapp_conn::res::log`) from the service.

use super::grants::How;
use crate::state::State;
use rapp_conn::res::log::write;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `write`; a failure is one warning without the path and never fails the request.
pub fn note(state: &State, data: &Path, device: &str, line: &Value) {
    if let Err(e) = write(data, device, line) {
        state.log.event(Lvl::Warn, "res_log_failed", json!({"err": e.kind().to_string()}));
    }
}

/// `note`, off the async threads.
pub async fn noted(state: &Arc<State>, data: PathBuf, device: String, line: Value) {
    let state = state.clone();
    let _ = tokio::task::spawn_blocking(move || note(&state, &data, &device, &line)).await;
}

/// The line (`ok`) of a person's first tap on `path`, an item of the list of `term` that got there by `how`: a file found
/// on the screen, or a folder however it got there. On this device (`dir` is `local`, no `peer`), or on `peer` (`out`).
pub fn tapped(state: &State, data: &Path, device: &str, (dir, peer): (&str, Option<&str>), term: &str, path: &Path, how: How) {
    let line = json!({"ts": super::local::now_ms(), "op": "ok", "dir": dir, "peer": peer, "term": term, "path": path.to_string_lossy(), "bytes": 0,
        "how": how.as_str(), "ui": true, "result": "ok"});
    note(state, data, device, &line);
}
