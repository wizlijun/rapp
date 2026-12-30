//! The Host component (spec 2026-12-07, changed by 2026-12-09): keeps one named text terminal running the Host, sends
//! it the line the user wrote now and again, and tells the user when typing holds those lines up.

pub(crate) mod act;
pub(crate) mod adopt;
#[cfg(test)]
pub(crate) mod center_test;
pub(crate) mod check;
pub(crate) mod component;
pub(crate) mod cron;
pub(crate) mod face;
pub(crate) mod face_voice;
pub(crate) mod harness_models;
pub(crate) mod health;
mod ledger;
pub(crate) mod login;
pub mod maze;
pub(crate) mod onboard;
pub(crate) mod pics;
pub(crate) mod rtset;
pub(crate) mod plan;
pub(crate) mod send;
pub(crate) mod serve;
pub(crate) mod settings;
pub(crate) mod skills;
pub(crate) mod stuck;
pub(crate) mod look;
pub(crate) mod tally;
pub(crate) mod tally_serve;
mod upgrade;
pub(crate) mod wear;

pub use act::Ctl;
pub use component::{HostComponent, HostOpts};
pub use plan::Waits;

/// The Host as the Host component sees it now (`State::host_now`), for counting what its team does.
#[derive(Clone, Debug, PartialEq)]
pub struct HostNow {
    /// Its directory.
    pub dir: std::path::PathBuf,
    /// Its terminal's name.
    pub name: String,
    /// The program it runs (`claude`, `codex`, `agy`, …: the first word of its start line, lowercase): whose quota its
    /// `TK` bar shows (roundtable spec §10.3).
    pub program: String,
    /// Its terminal's whole id (`term:pty:<key>`), while it has one.
    pub term: Option<String>,
}
