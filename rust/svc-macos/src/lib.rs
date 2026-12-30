//! macOS system service (`rapp-daemon`): a root LaunchDaemon plus a per-session agent.
//! Pure modules compile and test everywhere; macOS-only syscalls sit behind `cfg(target_os = "macos")`.

pub mod agent;
pub mod auth;
#[cfg(unix)]
pub mod client;
#[cfg(target_os = "macos")]
pub mod console;
#[cfg(target_os = "macos")]
pub mod daemon;
pub mod datadir;
#[cfg(unix)]
pub mod fdpass;
#[cfg(unix)]
pub mod logfile;
pub mod owner;
pub mod paths;
pub mod peer;
pub mod policy;
#[cfg(target_os = "macos")]
pub mod prelogin_child;
pub mod proto;
#[cfg(target_os = "macos")]
pub mod sec_dir;
#[cfg(unix)]
pub mod secure;
#[cfg(target_os = "macos")]
pub mod update;
