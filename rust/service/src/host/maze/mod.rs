//! The maze (spec 2026-12-20 host roles and maze): a Host with a role (project manager, gardener) thinks on its own
//! while it is idle (a nap) or while the owner sleeps (a dream), out of a share of the daily budget. `decide` is the
//! pure state machine; the rest feeds it and carries out what it says.

pub mod adapt;
pub mod decide;
pub mod inputs;
pub mod run;
pub mod seen;

/// Below this headroom (`rapp load`) the Host stays awake.
pub const HEADROOM_MIN: u8 = 40;
/// Below this much left of the AI subscription (percent) the Host stays awake.
pub const SUB_LEFT_MIN: f64 = 20.0;
/// The owner counts as asleep after this long without a sign of them (seconds).
pub const ASLEEP_AFTER: u64 = 30 * 60;
/// The owner moving later than this many hours before the dream window ends is getting up; earlier is a glance in
/// the night. 22:00–10:00 puts the line at 05:00 (Host decision 12-20: the line follows the window's end).
pub const WAKE_BEFORE_END_HOURS: i64 = 5;
/// After the up line the Host has this long to wrap up before it gets an Esc (seconds).
pub const WRAP_UP: u64 = 120;
/// The same after an up line with the maze notes: writing them takes longer (Host 12-20).
pub const WRAP_UP_NOTES: u64 = 600;

/// The maze rules from `rapp-host.json` (plan Task 3).
pub use rapp_patrol::config::MazeRules;
