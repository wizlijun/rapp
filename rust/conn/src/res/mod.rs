//! Files that programs in a terminal session hand over (session-resources spec), as far as the service and the hub of an app without one do the same: getting one from another device and reading its list (`fetch`), listing a folder there (`dir`), a smaller copy of a picture or video first (`preview`), sending one there (`send`), what a document refers to (`refs`), where files from other devices are kept (`store`, `name`) and the trace (`log`).

pub mod dir;
pub mod fetch;
pub mod log;
pub mod name;
pub mod preview;
pub mod refs;
pub mod send;
pub mod store;

/// How long a transfer may stand still. There is no limit on the whole of it.
pub const IDLE: std::time::Duration = std::time::Duration::from_secs(60);
/// Most bytes of a file held in memory at a time.
pub const CHUNK: usize = 128 * 1024;
/// How a transfer ends that stood still, lost its connection or was given up: the next one goes on from there.
pub const BROKEN: &str = "broken off";
