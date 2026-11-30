//! macOS system service (`rapp-daemon`): a root LaunchDaemon plus a per-session agent.
//! Pure modules compile and test everywhere; macOS-only syscalls sit behind `cfg(target_os = "macos")`.

pub mod datadir;
pub mod owner;
pub mod paths;
pub mod policy;
pub mod auth;
#[cfg(unix)]
pub mod fdpass;
pub mod peer;
pub mod proto;
