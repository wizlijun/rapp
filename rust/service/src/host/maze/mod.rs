//! The maze (spec 2026-12-20 host roles and maze): a Host with a role (project manager, gardener) thinks on its own
//! while it is idle (a nap) or while the owner sleeps (a dream), out of a share of the daily budget. `decide` is the
//! pure state machine; the rest feeds it and carries out what it says.

pub mod decide;
pub mod inputs;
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

/// The maze rules from `rapp-host.json` (plan Task 3). Until group A's `rapp_patrol::config::MazeRules` lands, a
/// mirror of the same shape.
#[derive(Debug, Clone, PartialEq)]
pub struct NapRules {
    pub on: bool,
    pub idle_minutes: u32,
    pub max_minutes: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DreamRules {
    pub start: chrono::NaiveTime,
    pub end: chrono::NaiveTime,
    pub adapt: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MazeRules {
    pub share: u8,
    pub nap: NapRules,
    pub dream: DreamRules,
}

impl Default for MazeRules {
    fn default() -> MazeRules {
        let hm = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap_or_default();
        MazeRules {
            share: 30,
            nap: NapRules { on: true, idle_minutes: 20, max_minutes: 15 },
            dream: DreamRules { start: hm(22, 0), end: hm(10, 0), adapt: true },
        }
    }
}
