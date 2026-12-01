//! The owner's data root, found the way `rapp_net::config::home` finds it, minus `RAPP_HOME`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Pointer file under the owner's `Library/Application Support/rapp/data-root`, else `home/rapp`.
/// The environment is never read: only `HOME` (= `home`) is answered.
pub fn owner_data_root(home: &Path, read: &dyn Fn(&Path) -> Option<String>) -> PathBuf {
    let home: OsString = home.as_os_str().to_owned();
    rapp_net::config::home_from(&|k| (k == "HOME").then(|| home.clone()), "macos", read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn pointer_wins() {
        let read = |p: &Path| {
            (p == Path::new("/Users/b/Library/Application Support/rapp/data-root"))
                .then(|| "/Volumes/x/rapp\n".to_string())
        };
        assert_eq!(
            owner_data_root(Path::new("/Users/b"), &read),
            Path::new("/Volumes/x/rapp")
        );
    }
    #[test]
    fn default_home_rapp_ignores_env() {
        std::env::set_var("RAPP_HOME", "/nope");
        assert_eq!(
            owner_data_root(Path::new("/Users/b"), &|_| None),
            Path::new("/Users/b/rapp")
        );
    }
}
