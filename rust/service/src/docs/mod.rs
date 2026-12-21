//! 「实时文档」 (live documents spec 2026-12-21): the documents that are open on phones are looked at here, each version is
//! kept, and the phones are told that there is a new one. It only reads: no document is ever written.

pub mod component;
mod store;

use std::path::Path;
use store::Store;

/// The component's id.
pub const ID: &str = "docs";

/// What the component shares with the requests.
pub struct Docs {
    #[allow(dead_code)] // Watching a document notes its versions.
    store: Store,
}

impl Docs {
    /// `home` is the device's `local/`. Touches nothing on the disk.
    pub fn new(home: &Path) -> Docs {
        Docs { store: Store::new(home) }
    }
}
