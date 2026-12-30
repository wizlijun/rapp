//! The security check (spec 2026-12-28-rapp-security-patrol-design §9): the relay's audit lines counted into a tenant's
//! digest (`digest`), and the rules that turn a digest into findings (`rules`, `finding`); each computer's own ledger
//! of security events (`event`) and what its rules find in it (`local`); what each device usually does (`baseline`),
//! what the owner said is usual (`allow`), and the rules over the whole family's counts (`family`).
//!
//! What comes out names IP addresses, device names and fingerprints: it is for this machine's own terminal and IPC
//! only, never the center service, an emit, the group chat or the who directory (spec §6.6).

pub mod allow;
pub mod baseline;
pub mod book;
pub mod crew;
pub mod digest;
pub mod event;
pub mod family;
pub mod finding;
pub mod local;
pub mod rules;
#[doc(hidden)]
pub mod sample;
pub mod time;

pub use digest::{Device, Digest, Enroll, Group, Lockout, Revoked, Tally};
pub use event::{tier_of, Event, Tier};
pub use allow::Allow;
pub use baseline::Baseline;
pub use book::{Book, Counts, Merged};
pub use family::{family, Quiet};
pub use finding::{Finding, Report};
pub use local::{Count, Local};
pub use rules::{scan, Known};
