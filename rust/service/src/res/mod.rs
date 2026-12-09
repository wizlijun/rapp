//! Files that programs in a terminal session hand over (session-resources spec): each session's list, the one check every read passes, what this device's own programs ask (`local`), what is found on its screen (`screen`), what goes between devices (`serve`, `fetch`, `send`), opening a file here for a person elsewhere (`there`) and the trace (`log`). What the hub of an app without a service does too is `rapp_conn::res`: getting a file, sending one, and where files from other devices are kept.

pub mod check;
pub mod fetch;
pub mod grants;
pub mod local;
pub mod log;
mod screen;
pub mod send;
pub mod serve;
pub mod there;

pub use grants::Grants;
use rapp_conn::res::{name, store, BROKEN, IDLE};
