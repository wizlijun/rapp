//! What the security check tells the owner (spec 2026-12-28-rapp-security-patrol-design §6.2, §6.3): an emit for each
//! finding that is new or got to 高, with the count only; a push to the phones' lock screens; the 「安全巡检停了」
//! line when the engine failed twice in a row; and the morning line of yesterday's counts, in the Host's daily report
//! when this device has a Host, else on its own (`sec-daily`).
//!
//! Nothing here carries an IP address, a device name, a fingerprint or a finding's id in what is said: only counts and
//! the level (spec §6.6). The ids are in the emit keys only. When each was told is kept in `local/sec/sent.json`.

use crate::state::State;
use rapp_sec::{Allow, Book, Merged};
use std::sync::Arc;

/// The emits and the push for what a merge brought: each finding that is new or got to 高.
pub async fn after(state: &Arc<State>, m: &Merged, book: &Book) {
    let _ = (state, m, book);
}

/// The engine failed `fails` cycles in a row: 「安全巡检停了」 once at 2, cleared when it works again.
pub async fn down(state: &Arc<State>, fails: u32) {
    let _ = (state, fails);
}

/// The morning line of yesterday (by `tz_min`, this computer's offset from UTC in minutes): left to the Host's daily
/// report when this device has a Host that sends one, else emitted as `sec-daily`.
pub async fn daily(state: &Arc<State>, book: &Book, allow: &Allow, tz_min: i32) {
    let _ = (state, book, allow, tz_min);
}

/// The line the Host's daily report carries: while this device is on and sums up, yesterday's counts.
pub fn daily_for_host(state: &State) -> Option<String> {
    let _ = state;
    None
}
