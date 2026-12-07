//! Files that programs in a terminal session hand over (session-resources spec): each session's list, the one check every read passes, what this device's own programs ask (`local`), what goes between devices (`serve`) and the trace (`log`).

pub mod check;
pub mod grants;
pub mod local;
pub mod log;
pub mod serve;

pub use grants::Grants;
