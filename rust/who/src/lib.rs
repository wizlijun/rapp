//! The directory (spec 2026-12-14-rapp-who-directory-design §5–§7): what each Host takes on and which services
//! run on its device. The rules live here so the center service, the CLI and the service agree on them.

mod rec;
mod render;

pub use rec::*;
pub use render::render_ls;

/// One entry at most (spec §5.4).
pub const MAX_ENTRY: usize = 16 * 1024;
/// The whole directory at most (spec §5.4).
pub const MAX_ENTRIES: usize = 2000;
/// Versions one `log` gives at most (spec §6.1).
pub const LOG_MAX: usize = 500;
/// A service whose last check is older than this is shown as unchecked for that long (spec §6.3).
pub const STALE_MS: u64 = 2 * 3600 * 1000;
