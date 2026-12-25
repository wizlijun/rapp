//! The project canvas (canvas spec §7–§9): its document, the checks against the schema, and
//! the derivation from records to a scene. No configuration and no network: the only I/O
//! is `fs`, which reads a canvas's files from a repo. So the commands, the hub and the phone
//! libraries all link the same copy (D27).

pub mod bundle;
pub mod derive;
pub mod diff;
pub mod doc;
pub mod edit;
pub mod export;
pub mod fs;
pub mod schema;
mod select;
pub mod template;

pub use derive::ring::{back_ring, ROUNDTABLE_SOURCE, RING_FIRST, RING_FIRST_MAX, RING_FIRST_MIN};
pub use derive::{derive, Derived, Input, Problem};
pub use doc::{frame_of, parse_last, Canvas, Edge, Filter, Frame, Node, Rec, Source};
