//! Local ports for other devices' shares, in one place for every device that has them: the
//! service on a PC, and the hub embedded in an app that has no service (iOS, later Android).
//! The table and its placement rules (`maps`), carrying a connection to the device (`carry`), and what a KVM
//! share needs besides (`kvm`).

mod ask;
mod carry;
pub mod kvm;
mod maps;
pub mod misses;
mod moves;

pub use ask::{capable, center_names, echoed, known_hosts, known_ids, lease, open, open_reply, open_udp, reply_err, request, request_heard, shares_of, unlease, KnownHost, Leased, PipeErr, Way, LEASE_WAIT};
pub use carry::{ensure_all, leased, number, numbers, place_lease, serve, wants, Carrier, OnDead, RELISTEN_AFTER};
pub use moves::{moved, moves, Was};
pub use maps::{bind_error_reason, free, is_reserved_port_error, listen, Map, Maps, Serve, COUNT, FIRST, WSAEACCES};
