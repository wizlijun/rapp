//! The Host component (spec 2026-12-07, changed by 2026-12-09): keeps one named text terminal running the Host, sends
//! it the line the user wrote now and again, and tells the user when typing holds those lines up.

mod check;
mod component;
mod plan;
mod upgrade;

pub use component::{HostComponent, HostOpts};
pub use plan::Waits;
