//! The Host component (spec 2026-12-07): keeps one named text terminal running the Host, sends it on its patrols and
//! tells the user when it waits at a question.

mod component;
mod plan;

pub use component::{HostComponent, HostOpts};
pub use plan::Waits;
