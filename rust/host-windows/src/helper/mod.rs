//! Secure-desktop helper IPC (`rapp-host secure-helper`, Plan F Tasks 3–4).

pub mod policy;
pub mod proto;

#[cfg(windows)]
pub mod client;
#[cfg(windows)]
pub mod server;
