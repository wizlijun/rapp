//! The notes on a document (step 2 spec §9): in its text, and in the `.note.md` beside it. Nothing of it is here yet.

use super::serve::NOT_READY;
use super::{At, Docs, Who};
use crate::state::State;
use rapp_net::line::err;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// The component has come up: goes on with what was taken in and is not in a file yet.
pub(super) async fn start(_state: &Arc<State>) {}

/// `doc_notes`: its answer (§13.1).
pub(super) async fn read(_state: &Arc<State>, _at: &At) -> Value {
    err(NOT_READY)
}

/// `doc_note`: does `act` (§9.3, §9.5), once for each `mid`.
pub(super) async fn act(_state: &Arc<State>, _at: &At, _mid: &str, _act: &Value, _who: &Who) -> Value {
    err(NOT_READY)
}

/// The document or its `.note.md` has changed, whoever did it. Each time, at once: waiting until nobody writes is up to it.
pub(super) async fn seen(_state: &Arc<State>, _at: &At) {}

/// What tells one state of the notes on `real` from another; None: there are none. It may read the disk.
pub(super) fn note_rev(_docs: &Docs, _real: &Path) -> Option<String> {
    None
}
