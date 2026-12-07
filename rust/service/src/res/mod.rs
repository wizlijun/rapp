//! Files that programs in a terminal session hand over (session-resources spec): each session's list, and the one check every read passes.
// Not every item is used until the IPC and device requests are wired in (later tasks); they remove this.
#![allow(dead_code)]

pub mod check;
pub mod grants;

pub use grants::Grants;
