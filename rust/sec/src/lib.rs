//! The security check, phase 1 (spec 2026-12-28-rapp-security-patrol-design §9): the relay's audit lines counted into a
//! tenant's digest (`digest`), and the rules L1, L2, L4 and A3 that turn a digest into findings (`rules`, `finding`).
//!
//! What comes out names IP addresses, device names and fingerprints: it is for this machine's own terminal and IPC
//! only, never the center service, an emit, the group chat or the who directory (spec §6.6).

pub mod digest;
pub mod event;
pub mod finding;
pub mod rules;
#[doc(hidden)]
pub mod sample;
pub mod time;

pub use digest::{Device, Digest, Enroll, Group, Lockout, Revoked, Tally};
pub use event::{tier_of, Event, Tier};
pub use finding::{Finding, Report};
pub use rules::{scan, Known};
