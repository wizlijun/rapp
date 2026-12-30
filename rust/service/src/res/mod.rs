//! Files that programs in a terminal session hand over (session-resources spec): each session's list, the one check every read passes, what this device's own programs ask (`local`), what is in a folder of a list (`dir`), what is found on its screen (`screen`), what goes between devices (`serve`, `fetch`, `send`) and the previews of pictures and videos made for them (`preview`), opening a file here for a person elsewhere (`there`), making a file into a public link (`link`) and the trace (`log`). What the hub of an app without a service does too is `rapp_conn::res`: getting a file, sending one, and where files from other devices are kept.

pub mod check;
pub mod dir;
pub mod docs;
pub mod fetch;
pub mod find;
pub mod grants;
pub mod link;
pub mod local;
pub mod log;
pub mod preview;
#[cfg(windows)]
mod preview_win;
mod screen;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod docs_tests;
#[cfg(test)]
mod find_tests;
pub mod send;
pub mod serve;
pub mod there;

pub use grants::Grants;
use rapp_conn::res::{name, store, BROKEN, IDLE};
