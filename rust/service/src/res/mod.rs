//! Files that programs in a terminal session hand over (session-resources spec): each session's list, the one check every read passes, what this device's own programs ask (`local`), what is found on its screen (`screen`), what goes between devices (`serve`, `fetch`, `send`), where files from other devices are kept (`store`, `name`) and the trace (`log`).

pub mod check;
pub mod fetch;
pub mod grants;
pub mod local;
pub mod log;
pub mod name;
mod screen;
pub mod send;
pub mod serve;
pub mod store;

pub use grants::Grants;

/// How long a transfer may stand still. There is no limit on the whole of it.
const IDLE: std::time::Duration = std::time::Duration::from_secs(60);
/// Most bytes of a file held in memory at a time.
const CHUNK: usize = 128 * 1024;
/// How a transfer ends that stood still, lost its connection or was given up: the next one goes on from there.
const BROKEN: &str = "broken off";
