//! The terminals opened to stay (`rapp term open --keep`, `rapp term keep`): they are not counted among the
//! [`MAX_CHILDREN`](super::MAX_CHILDREN) of the one that opened them, which may have up to [`MAX_KEPT`] of them instead.
//! The ids are kept in `kept.json` in the terminal directory, so a serve started again knows them still.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The most terminals one caller keeps open at a time.
pub const MAX_KEPT: usize = 4;

/// The ids (`term:pty:<key>`) of the terminals opened to stay.
pub type Kept = Arc<Mutex<BTreeSet<String>>>;

fn path(term_dir: &Path) -> PathBuf {
    term_dir.join("kept.json")
}

/// The ids in `kept.json`; none when it is not there or cannot be read.
pub fn load(term_dir: &Path) -> BTreeSet<String> {
    std::fs::read(path(term_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write `ids` to `kept.json`, whole or not at all.
pub fn save(term_dir: &Path, ids: &BTreeSet<String>) -> std::io::Result<()> {
    let to = path(term_dir);
    let tmp = term_dir.join(format!("kept.json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(ids).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, &to).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_loaded() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).is_empty(), "none before");
        let ids: BTreeSet<String> = ["term:pty:a".to_string(), "term:pty:b".to_string()].into();
        save(d.path(), &ids).unwrap();
        assert_eq!(load(d.path()), ids);
        std::fs::write(d.path().join("kept.json"), "not json").unwrap();
        assert!(load(d.path()).is_empty(), "an unreadable file is none");
    }
}
