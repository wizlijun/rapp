//! 「实时文档」 (live documents spec 2026-12-21): the documents that are open on phones are looked at here, each version is
//! kept, and the phones are told that there is a new one. It only reads: no document is ever written.

pub mod component;
pub mod serve;
mod store;
pub mod watch;

use std::path::Path;
use std::sync::Arc;

/// The component's id.
pub const ID: &str = "docs";

/// What the component and the requests share.
pub struct Docs {
    shared: Arc<watch::Shared>,
    /// The sessions of the documents watched (`serve`).
    sessions: serve::Sessions,
}

impl Docs {
    /// `home` is the device's `local/`. Touches nothing on the disk.
    pub fn new(home: &Path) -> Docs {
        Docs { shared: Arc::new(watch::Shared::new(home)), sessions: Default::default() }
    }
}
