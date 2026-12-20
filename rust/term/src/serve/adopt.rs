//! The terminals handed to the Host (adopt-term spec §2.1): their ids in `adopt.json` in the terminal directory, with when,
//! so a serve started again knows them still. A terminal keeps its id when it is put away and taken up again, restored or
//! opened again by serve: the mark goes with it. Only ids and times: which Host takes care of them is this device's Host now
//! (§2.1.1 C2).
//!
//! One that is ended (`ended`, `exited`), cleared from the restore box, or whose record is gone, goes from the list
//! ([`keeps`]); one put away (`parked`) or taken away (`signal`, or no end at all) stays.

use crate::pty::saved::Snapshot;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The most terminals handed to the Host at a time, counting those alive and those to be opened again, not those put away
/// (§2.1.2).
pub const MAX_ADOPTED: usize = 8;
/// What a card that asks a person to hand a terminal to the Host is about (its [`AskOf::key`](super::gate::AskOf::key)), and
/// what its allow button says (§2.3).
pub const ON_KEY: &str = "adopt:on";
pub const ALLOW_ON: &str = "允许交";
/// Its code (`card.allow_code`, i18n spec §2.3).
pub const ALLOW_ON_CODE: &str = "gate_allow_on";

/// One terminal handed to the Host.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    /// The Unix second it was.
    pub at: u64,
}

/// The ids (`term:pty:<key>`) of the terminals handed to the Host.
pub type Adopted = Arc<Mutex<BTreeMap<String, Entry>>>;

fn path(term_dir: &Path) -> PathBuf {
    term_dir.join("adopt.json")
}

/// The name a list that cannot be read is put away under (§2.1.1 C1).
pub fn bad_path(term_dir: &Path) -> PathBuf {
    term_dir.join("adopt.json.bad")
}

/// What `adopt.json` has: none when it is not there. One that cannot be read is renamed [`bad_path`] and taken for none,
/// and the second also comes back: for the log, and for the Host to be told.
pub fn load(term_dir: &Path) -> (BTreeMap<String, Entry>, Option<u64>) {
    let at = path(term_dir);
    let bytes = match std::fs::read(&at) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (BTreeMap::new(), None),
        Err(_) => Vec::new(),
    };
    match serde_json::from_slice(&bytes) {
        Ok(map) => (map, None),
        Err(_) => {
            let _ = std::fs::rename(&at, bad_path(term_dir));
            (BTreeMap::new(), Some(crate::serve::unix_now()))
        }
    }
}

/// Write `map` to `adopt.json`, whole or not at all.
pub fn save(term_dir: &Path, map: &BTreeMap<String, Entry>) -> std::io::Result<()> {
    let to = path(term_dir);
    let tmp = term_dir.join(format!("adopt.json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(map).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, &to).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Whether a terminal with the record `snap` (none: no record left) stays on the list (§2.1.1): alive, put away, or taken
/// away; not one ended, that exited, cleared from the restore box, or with no record. `live`: it is alive now.
pub fn keeps(snap: Option<&Snapshot>, live: bool) -> bool {
    live || snap.is_some_and(|s| !s.cleared && s.end.as_ref().is_none_or(|e| matches!(e.how.as_str(), "signal" | "parked")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::saved::End;

    #[test]
    fn saved_and_loaded() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(load(d.path()), (BTreeMap::new(), None), "none before");
        let map: BTreeMap<String, Entry> = [("term:pty:a".to_string(), Entry { at: 5 })].into();
        save(d.path(), &map).unwrap();
        assert_eq!(load(d.path()), (map, None));
        assert_eq!(std::fs::read_to_string(d.path().join("adopt.json")).unwrap(), r#"{"term:pty:a":{"at":5}}"#);
    }

    #[test]
    fn a_bad_file_is_put_aside_not_taken_for_empty_quietly() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("adopt.json"), "not json").unwrap();
        let (map, bad) = load(d.path());
        assert!(map.is_empty() && bad.is_some());
        assert!(!d.path().join("adopt.json").exists());
        assert_eq!(std::fs::read_to_string(bad_path(d.path())).unwrap(), "not json", "kept as it was");
        // Gone now: none, and nothing bad.
        assert_eq!(load(d.path()), (BTreeMap::new(), None));
    }

    #[test]
    fn what_stays_on_the_list() {
        let ended = |how: &str| Snapshot { end: Some(End { how: how.into(), ..End::default() }), ..Snapshot::default() };
        assert!(keeps(None, true), "alive");
        assert!(!keeps(None, false), "no record");
        assert!(keeps(Some(&Snapshot::default()), false), "taken away before it could say");
        assert!(keeps(Some(&ended("signal")), false));
        assert!(keeps(Some(&ended("parked")), false));
        assert!(!keeps(Some(&ended("ended")), false));
        assert!(!keeps(Some(&ended("exited")), false));
        assert!(!keeps(Some(&Snapshot { cleared: true, ..ended("signal") }), false), "cleared");
    }
}
