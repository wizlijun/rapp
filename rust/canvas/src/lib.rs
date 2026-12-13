//! The project canvas (canvas spec §7–§9): its document, the checks against the schema, and,
//! later, the derivation from records to a scene. No configuration and no network: the only I/O
//! is `fs`, which reads a canvas's files from a repo. So the commands, the hub and the phone
//! libraries all link the same copy (D27).

pub mod bundle;
pub mod doc;
pub mod edit;
pub mod fs;
pub mod schema;
// Task 8's layout is its user; until then only the tests call it.
#[allow(dead_code)]
mod select;
pub mod template;

pub use doc::{frame_of, parse_last, Canvas, Edge, Filter, Frame, Node, Rec, Source};
