//! Windows supervisor (`rapp-svc`, spec §7): supervises `rapp-service`, serves the local
//! control pipe, and implements `rapp-svc ctl`. Portable modules compile and test everywhere.

pub mod backoff;
pub mod ctl;
pub mod favours;
pub mod install;
pub mod layout;
pub mod proto;
pub mod sessions;
pub mod settings;
pub mod switch;
pub mod update;

#[cfg(windows)]
pub mod client;
#[cfg(windows)]
pub mod elevate;
#[cfg(windows)]
pub mod guard;
#[cfg(windows)]
pub mod peer;
#[cfg(windows)]
pub mod pipe;
#[cfg(windows)]
pub mod service;
#[cfg(windows)]
pub mod shortcut;
#[cfg(windows)]
pub mod supervise;
#[cfg(windows)]
pub mod system;
#[cfg(windows)]
pub mod user;
