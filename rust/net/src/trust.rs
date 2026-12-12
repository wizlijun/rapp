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

/// What is open on a device before anybody opened anything (user, 2026-12-10): harmless things a Host does when it
/// starts a task. Only for the Host, like every open kind; a person closes any of them on the page, and then it stays
/// closed. An agent with its asking turned off is always asked whatever this says (`never`), and a line that writes
/// somewhere through a redirection is not seen through, so it is asked too.
pub const DEFAULTS: [&str; 14] = [
    "read-only", "read-file", "write-in-dir", "trust-dir", "claude", "codex", "opencode", "agy", "echo", "printf", "sleep",
    "true", "cd", "clear",
];
/// Which list of defaults the file has had added: raised when `DEFAULTS` grows, so that only the new ones are added.
pub const DEFAULTS_VERSION: u64 = 1;
/// The `device` of an item opened by default.
pub const DEFAULT_DEVICE: &str = "rapp";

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
    /// The `DEFAULTS_VERSION` added already; 0 for a file from before defaults.
    #[serde(default)]
    defaults: u64,
}

/// The file as it is: none when there is none, an error when it cannot be used.
fn read_doc(root: &Path) -> std::result::Result<Option<Doc>, String> {
    let text = match std::fs::read_to_string(path(root)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("放行记录读不了，当作什么都没放开".into()),
    };
    // An object only: serde would take a list for the struct too.
    let doc = serde_json::from_str::<serde_json::Value>(&text).ok().filter(|v| v.is_object());
    match doc.map(serde_json::from_value::<Doc>) {
        Some(Ok(doc)) => Ok(Some(doc)),
        _ => Err("放行记录的格式不对，当作什么都没放开".into()),
    }
}

/// Where it is under the data root.
pub fn path(root: &Path) -> PathBuf {
    crate::config::local(root).join(NAME)
}

impl Trust {
    /// What `root` has open, and why nothing is when the file cannot be used (in words that repeat nothing of it).
    /// No file is nothing open, and no error.
    pub fn load(root: &Path) -> (Trust, Option<String>) {
        match read_doc(root) {
            Ok(doc) => (Trust { open: doc.map(|d| d.open).unwrap_or_default() }, None),
            Err(why) => (Trust::default(), Some(why)),
        }
    }

    /// Whether `kind` is open.
    pub fn has(&self, kind: &str) -> bool {
        self.open.iter().any(|o| o.kind == kind)
    }
}

/// Written only under [`Lock`], through a temp file of this process's own: rapp-service and rapp-term both write it.
fn save(root: &Path, open: &[Open], defaults: u64) -> Result<()> {
    let text = serde_json::to_vec_pretty(&json!({"version": VERSION, "defaults": defaults, "open": open}))?;
    let file = path(root);
    let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
    let done = crate::config::write_private_via(&file, &tmp, &text);
    if done.is_err() {
        // Not left behind: no other write ever takes this process's temp file up again.
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Held for the whole of a read, change and write of the file: an advisory lock on `trust.json.lock` beside it, so that
/// two writers (rapp-service's 「放行」 page, rapp-term's grant card; two threads alike) never lose each other's change.
/// Let go when dropped.
struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    fn take(root: &Path) -> Result<Lock> {
        let dir = crate::config::local(root);
        std::fs::create_dir_all(&dir)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        let f = opts.open(dir.join(LOCK_NAME))?;
        f.lock()?;
        Ok(Lock(f))
    }
}

/// The lock file's name, beside the file.
pub const LOCK_NAME: &str = "trust.json.lock";

/// The defaults the file has had added, kept by every write; 0 for a file that cannot be used.
fn defaults_of(root: &Path) -> u64 {
    read_doc(root).ok().flatten().map_or(0, |d| d.defaults)
}

/// Adds the `DEFAULTS` the file has not had yet, once (rapp-service, when it starts): what is open already stays as
/// it is, and one a person closed is not added again. A file that cannot be used is left alone: nothing is open then.
/// What was added.
pub fn add_defaults(root: &Path, now: u64) -> Result<Vec<String>> {
    let _one = Lock::take(root)?;
    let Ok(doc) = read_doc(root) else { return Ok(vec![]) };
    let (mut open, had) = doc.map_or((vec![], 0), |d| (d.open, d.defaults));
    if had >= DEFAULTS_VERSION {
        return Ok(vec![]);
    }
    let mut added = vec![];
    for k in DEFAULTS {
        if !open.iter().any(|o| o.kind == k) {
            open.push(Open { kind: k.into(), since: now, device: DEFAULT_DEVICE.into(), text: None });
            added.push(k.to_string());
        }
    }
    save(root, &open, DEFAULTS_VERSION)?;
    Ok(added)
}

/// Opens `item.kind`; false when it was open already. A file that cannot be used is replaced: the person opened it on
/// purpose. Only for what a person does: a kind opened on the 「放行」 page, or an app's key let through by allowing the
/// Host's grant card (rapp-term's `ask`).
pub fn open(root: &Path, item: Open) -> Result<bool> {
    let _one = Lock::take(root)?;
    let (mut t, _) = Trust::load(root);
    if t.has(&item.kind) {
        return Ok(false);
    }
    t.open.push(item);
    save(root, &t.open, defaults_of(root))?;
    Ok(true)
}

/// Closes `kind`; false when it was not open, and then nothing is written.
pub fn close(root: &Path, kind: &str) -> Result<bool> {
    let _one = Lock::take(root)?;
    let (mut t, _) = Trust::load(root);
    let n = t.open.len();
    t.open.retain(|o| o.kind != kind);
    if t.open.len() == n {
        return Ok(false);
    }
    save(root, &t.open, defaults_of(root))?;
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

    /// Two writers at once (rapp-service's page and rapp-term's grant card) never lose each other's kinds, nor leave a
    /// file that cannot be read.
    #[test]
    fn writers_at_once_lose_nothing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        let n = 60;
        let threads: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|p| {
                let root = root.clone();
                std::thread::spawn(move || {
                    for i in 0..n {
                        open(&root, item(&format!("{p}{i}"))).unwrap();
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        let (t, why) = Trust::load(&root);
        assert_eq!(why, None);
        for p in ["a", "b"] {
            for i in 0..n {
                assert!(t.has(&format!("{p}{i}")), "{p}{i} lost");
            }
        }
        assert_eq!(t.open.len(), 2 * n);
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
    fn defaults_are_added_once_and_a_closed_one_stays_closed() {
        let d = tempfile::tempdir().unwrap();
        // No file: every default, by rapp.
        assert_eq!(add_defaults(d.path(), 5).unwrap(), DEFAULTS.map(String::from).to_vec());
        let t = Trust::load(d.path()).0;
        assert!(DEFAULTS.iter().all(|k| t.has(k)));
        assert!(t.open.iter().all(|o| o.device == DEFAULT_DEVICE && o.since == 5));
        assert!(add_defaults(d.path(), 6).unwrap().is_empty(), "once");
        // Closed by a person, opened another: neither write forgets the defaults were added.
        assert!(close(d.path(), "claude").unwrap());
        open(d.path(), item("cargo test")).unwrap();
        assert!(add_defaults(d.path(), 7).unwrap().is_empty());
        let t = Trust::load(d.path()).0;
        assert!(!t.has("claude") && t.has("cargo test") && t.has("echo"));
    }

    #[test]
    fn defaults_keep_what_is_open_and_skip_a_bad_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(crate::config::local(d.path())).unwrap();
        // A file from before defaults: what it has stays, first and as it was; only the rest is added.
        std::fs::write(path(d.path()), r#"{"version":1,"open":[{"kind":"read-only","since":7,"device":"250068177"}]}"#).unwrap();
        let added = add_defaults(d.path(), 9).unwrap();
        assert!(!added.contains(&"read-only".to_string()) && added.len() == DEFAULTS.len() - 1);
        assert_eq!(Trust::load(d.path()).0.open[0], item("read-only"));
        // One that cannot be used: left alone, nothing open.
        std::fs::write(path(d.path()), "{").unwrap();
        assert!(add_defaults(d.path(), 9).unwrap().is_empty());
        assert_eq!(std::fs::read_to_string(path(d.path())).unwrap(), "{");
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
