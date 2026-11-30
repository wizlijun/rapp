//! macOS system service (`rapp-daemon`): a root LaunchDaemon plus a per-session agent.
//! Pure modules compile and test everywhere; macOS-only syscalls sit behind `cfg(target_os = "macos")`.

pub mod auth;
pub mod datadir;
#[cfg(unix)]
pub mod fdpass;
pub mod owner;
pub mod paths;
pub mod peer;
pub mod policy;
pub mod proto;
