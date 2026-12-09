//! `local/trust.json` (exec-permission spec §4.3): the kinds a person opened, so that the Host Agent terminal may do
//! them without asking. Only on this device, never synced. Only a person opens one (the app's 「放行」 page); anybody
//! may close one. What the file says is only ever a list: what may never be opened is kept out where it is decided.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

pub const NAME: &str = "trust.json";
/// The version written.
pub const VERSION: u64 = 1;

/// One kind that was opened.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Open {
    /// A whole class (`read-only`), a kind (`cargo test`), or a literal one (`lit:` and 16 hex digits).
    pub kind: String,
    /// When, in Unix seconds.
    pub since: u64,
    /// The device the person was at.
    pub device: String,
    /// A literal kind's own line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trust {
    pub open: Vec<Open>,
}

#[derive(Deserialize)]
struct Doc {
    #[serde(default)]
    open: Vec<Open>,
}

/// Where it is under the data root.
pub fn path(root: &Path) -> PathBuf {
    crate::config::local(root).join(NAME)
}

impl Trust {
    /// What `root` has open, and why nothing is when the file cannot be used (in words that repeat nothing of it).
    /// No file is nothing open, and no error.
    pub fn load(root: &Path) -> (Trust, Option<String>) {
        let text = match std::fs::read_to_string(path(root)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Trust::default(), None),
            Err(_) => return (Trust::default(), Some("放行记录读不了，当作什么都没放开".into())),
        };
        // An object only: serde would take a list for the struct too.
        let doc = serde_json::from_str::<serde_json::Value>(&text).ok().filter(|v| v.is_object());
        match doc.map(serde_json::from_value::<Doc>) {
            Some(Ok(doc)) => (Trust { open: doc.open }, None),
            _ => (Trust::default(), Some("放行记录的格式不对，当作什么都没放开".into())),
        }
    }

    /// Whether `kind` is open.
    pub fn has(&self, kind: &str) -> bool {
        self.open.iter().any(|o| o.kind == kind)
    }
}

fn save(root: &Path, open: &[Open]) -> Result<()> {
    let text = serde_json::to_vec_pretty(&json!({"version": VERSION, "open": open}))?;
    crate::config::write_private(&path(root), &text)
}

/// Opens `item.kind`; false when it was open already. A file that cannot be used is replaced: the person opened it on
/// purpose. Only for the page a person opens kinds on.
pub fn open(root: &Path, item: Open) -> Result<bool> {
    let (mut t, _) = Trust::load(root);
    if t.has(&item.kind) {
        return Ok(false);
    }
    t.open.push(item);
    save(root, &t.open)?;
    Ok(true)
}

/// Closes `kind`; false when it was not open, and then nothing is written.
pub fn close(root: &Path, kind: &str) -> Result<bool> {
    let (mut t, _) = Trust::load(root);
    let n = t.open.len();
    t.open.retain(|o| o.kind != kind);
    if t.open.len() == n {
        return Ok(false);
    }
    save(root, &t.open)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str) -> Open {
        Open { kind: kind.into(), since: 7, device: "250068177".into(), text: None }
    }

    #[test]
    fn trust_round_trips() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Trust::load(d.path()), (Trust::default(), None), "no file: nothing, and no error");
        let lit = Open { text: Some("echo $(date)".into()), ..item("lit:0123456789abcdef") };
        assert!(open(d.path(), item("read-only")).unwrap());
        assert!(open(d.path(), lit.clone()).unwrap());
        assert!(!open(d.path(), item("read-only")).unwrap(), "once");
        let (t, why) = Trust::load(d.path());
        assert_eq!((t.open, why), (vec![item("read-only"), lit], None));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(path(d.path())).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_hand_edited_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::config::local(d.path())).unwrap();
        for bad in ["{", "[]", r#"{"version":1,"open":"zq"}"#, r#"{"open":[{"kind":"zq"}]}"#] {
            std::fs::write(path(d.path()), bad).unwrap();
            let (t, why) = Trust::load(d.path());
            let why = why.unwrap_or_else(|| panic!("{bad}"));
            assert!(t.open.is_empty() && !why.contains("zq"), "{bad}: {why}");
        }
        // A later version, or kinds that may never be opened: listed as they are; they are kept out where it is decided.
        let later = r#"{"version":9,"open":[{"kind":"delete","since":1,"device":"d","more":1}]}"#;
        std::fs::write(path(d.path()), later).unwrap();
        assert!(Trust::load(d.path()).0.has("delete"));
    }

    #[test]
    fn close_removes_only_that_kind() {
        let d = tempfile::tempdir().unwrap();
        open(d.path(), item("read-only")).unwrap();
        open(d.path(), item("cargo test")).unwrap();
        assert!(close(d.path(), "read-only").unwrap());
        let before = std::fs::read(path(d.path())).unwrap();
        assert!(!close(d.path(), "read-only").unwrap());
        assert_eq!(std::fs::read(path(d.path())).unwrap(), before, "nothing written");
        assert_eq!(Trust::load(d.path()).0.open, vec![item("cargo test")]);
    }
}
