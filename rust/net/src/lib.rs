//! Shared pieces of rapp-service and rapp-hub (spec §1).

#[cfg(target_vendor = "apple")]
pub mod added;
pub mod addr;
pub mod approve;
pub mod auth_pack;
pub mod bins;
pub mod config;
pub mod crypto;
pub mod datadir;
pub mod line;
pub mod log;
pub mod logq;
pub mod msg;
pub mod name;
pub mod private;
pub mod proc;
pub mod quic;
pub mod res_addr;
pub mod spoken;
pub mod audit;
pub mod trust;
pub mod tv;
pub mod udp;
#[cfg(windows)]
pub mod win;
