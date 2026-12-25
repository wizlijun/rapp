//! `<home>/paired.json`: the devices this one has accepted, by fingerprint.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rapp_wire::Fp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    fp: Fp,
    name: String,
    since: String,
    /// The device id the device gave in its hello (self-declared, for display only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// How it came in: [`BY_PASSWORD`] for a hello with the device password (SF-261213-31 ①); none from before, or
    /// added otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    via: Option<String>,
}

/// [`Entry::via`] of a device let in on the device password.
pub const BY_PASSWORD: &str = "password";

/// A device let in on the password, for 「需要你」 (SF-261213-31 ①).
#[derive(Clone, Debug, PartialEq)]
pub struct NewByPassword {
    pub fp: Fp,
    pub name: String,
    pub id: Option<String>,
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub since: String,
}

pub struct Paired {
    path: PathBuf,
    list: Mutex<Vec<Entry>>,
    /// The file could not be read; the list is empty but must not be overwritten by `add`.
    broken: AtomicBool,
    /// Bumped by every `clear`: an `add_since` checked against an older one is too late.
    generation: AtomicU64,
    /// False for `load_readonly`: changes stay in memory, the file is never written.
    persist: bool,
}

impl Paired {
    /// A missing file is an empty list; a file that does not parse is an error (the caller
    /// decides whether to log it and carry on with an empty list).
    pub fn load(home: &Path) -> Result<Paired> {
        let path = home.join("paired.json");
        let list = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).with_context(|| format!("parse {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
        };
        Ok(Paired::new(path, list, false, true))
    }

    /// For a reader that must not write the owner's data root (the macOS prelogin instance runs
    /// as root): read without following a symlink (`O_NOFOLLOW` on unix), and keep every later
    /// `add` / `clear` in memory only, for this process's life. A file that cannot be read is an
    /// empty list, and the second value says why.
    pub fn load_readonly(home: &Path) -> (Paired, Option<String>) {
        let path = home.join("paired.json");
        let (list, why) = match rapp_net::config::read_nofollow(&path) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(list) => (list, None),
                Err(e) => (Vec::new(), Some(format!("parse {}: {e}", path.display()))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(e) => (Vec::new(), Some(format!("read {} (symlinks are not followed): {e}", path.display()))),
        };
        (Paired::new(path, list, false, false), why)
    }

    fn new(path: PathBuf, list: Vec<Entry>, broken: bool, persist: bool) -> Paired {
        Paired { path, list: Mutex::new(list), broken: AtomicBool::new(broken), generation: AtomicU64::new(0), persist }
    }

    /// Whether changes are written to `paired.json` (false after `load_readonly`).
    pub fn persists(&self) -> bool {
        self.persist
    }

    /// No devices, for when the file is unreadable; the next `add` replaces it.
    pub fn empty(home: &Path) -> Paired {
        Paired::new(home.join("paired.json"), Vec::new(), false, true)
    }

    /// An empty list for a file that exists but cannot be read: `add` refuses to overwrite it
    /// until `clear` replaces it.
    pub fn broken(home: &Path) -> Paired {
        Paired::new(home.join("paired.json"), Vec::new(), true, true)
    }

    pub fn is_broken(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }

    /// Forgets every device, in memory even when `[]` cannot be written (the error says so); a
    /// written `[]` heals a broken list. Ends the current generation.
    pub fn clear(&self) -> Result<()> {
        let mut list = self.list.lock().unwrap();
        list.clear();
        self.generation.fetch_add(1, Ordering::SeqCst);
        if self.persist {
            rapp_net::config::write_private(&self.path, b"[]")?;
        }
        self.broken.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// Which `clear` the list is at; for `add_since`.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn contains(&self, fp: &Fp) -> bool {
        self.list.lock().unwrap().iter().any(|e| e.fp == *fp)
    }

    /// The devices `who` can mean: an exact self-declared name, or a fingerprint that starts with
    /// `who` (at least 8 hex digits, case ignored). Each with its name. An empty `who` means none.
    pub fn find(&self, who: &str) -> Vec<(Fp, String)> {
        if who.is_empty() {
            return Vec::new();
        }
        let prefix = (who.len() >= 8 && who.bytes().all(|b| b.is_ascii_hexdigit())).then(|| who.to_ascii_lowercase());
        let by_fp = |e: &Entry| prefix.as_deref().is_some_and(|p| e.fp.to_string().starts_with(p));
        let list = self.list.lock().unwrap();
        list.iter().filter(|e| e.name == who || by_fp(e)).map(|e| (e.fp, e.name.clone())).collect()
    }

    /// The name stored for `fp`, if any (a device that gave no name has none).
    pub fn name_of(&self, fp: &Fp) -> Option<String> {
        self.list.lock().unwrap().iter().find(|e| e.fp == *fp).map(|e| e.name.clone()).filter(|n| !n.is_empty())
    }

    /// The device id `fp` gave in its hello, if it ever did.
    pub fn id_of(&self, fp: &Fp) -> Option<String> {
        self.list.lock().unwrap().iter().find(|e| e.fp == *fp).and_then(|e| e.id.clone())
    }

    /// Every device with its name (empty when it gave none), in the order of the file.
    pub fn list(&self) -> Vec<(Fp, String)> {
        self.list.lock().unwrap().iter().map(|e| (e.fp, e.name.clone())).collect()
    }

    /// Adds the device, or updates the name of one already there; writes the file (unless
    /// `load_readonly`).
    pub fn add(&self, fp: &Fp, name: &str) -> Result<()> {
        self.add_inner(fp, name, None, None).map(|_| ())
    }

    /// `add` that also records the device id: `Some` writes or replaces it, `None` keeps what is there.
    pub fn add_with_id(&self, fp: &Fp, name: &str, id: Option<&str>) -> Result<()> {
        self.add_inner(fp, name, id, None).map(|_| ())
    }

    /// Records the id of a device already in the list; no write when it is the same, or when the
    /// device is not in the list or the list is unreadable.
    pub fn set_id(&self, fp: &Fp, id: &str) -> Result<()> {
        anyhow::ensure!(!self.is_broken(), "paired.json is unreadable");
        let mut list = self.list.lock().unwrap();
        let mut next = list.clone();
        match next.iter_mut().find(|e| e.fp == *fp) {
            Some(e) if e.id.as_deref() != Some(id) => e.id = Some(id.to_string()),
            _ => return Ok(()),
        }
        if self.persist {
            rapp_net::config::write_private(&self.path, &serde_json::to_vec_pretty(&next)?)?;
        }
        *list = next;
        Ok(())
    }

    /// `add`, unless the list has been cleared since `generation` was read: then nothing is added
    /// and the answer is false. Checked under the same lock as `clear`. A device new here is marked [`BY_PASSWORD`]: this
    /// is the hello that gave the password.
    pub fn add_since(&self, fp: &Fp, name: &str, id: Option<&str>, generation: u64) -> Result<bool> {
        self.add_inner(fp, name, id, Some(generation))
    }

    /// The devices let in on the password since `after` (Unix seconds), in the order of the file.
    pub fn new_by_password(&self, after: u64) -> Vec<NewByPassword> {
        let after = rfc3339(after);
        let list = self.list.lock().unwrap();
        list.iter()
            .filter(|e| e.via.as_deref() == Some(BY_PASSWORD) && e.since >= after)
            .map(|e| NewByPassword { fp: e.fp, name: e.name.clone(), id: e.id.clone(), since: e.since.clone() })
            .collect()
    }

    fn add_inner(&self, fp: &Fp, name: &str, id: Option<&str>, generation: Option<u64>) -> Result<bool> {
        anyhow::ensure!(!self.is_broken(), "paired.json is unreadable");
        let mut list = self.list.lock().unwrap();
        if generation.is_some_and(|g| g != self.generation()) {
            return Ok(false);
        }
        let mut next = list.clone();
        match next.iter_mut().find(|e| e.fp == *fp) {
            Some(e) => {
                e.name = name.to_string();
                if let Some(id) = id {
                    e.id = Some(id.to_string());
                }
            }
            None => next.push(Entry {
                fp: *fp,
                name: name.to_string(),
                since: now_rfc3339(),
                id: id.map(str::to_string),
                via: generation.map(|_| BY_PASSWORD.to_string()),
            }),
        }
        if self.persist {
            rapp_net::config::write_private(&self.path, &serde_json::to_vec_pretty(&next)?)?;
        }
        *list = next;
        Ok(true)
    }
}

fn now_rfc3339() -> String {
    rfc3339(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
}

/// UTC seconds since the epoch as `YYYY-MM-DDTHH:MM:SSZ` (civil-from-days).
fn rfc3339(secs: u64) -> String {
    let (days, rem) = ((secs / 86400) as i64, secs % 86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_then_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        assert!(!p.contains(&Fp([1; 32])));
        p.add(&Fp([1; 32]), "laptop").unwrap();
        let q = Paired::load(dir.path()).unwrap();
        assert!(q.contains(&Fp([1; 32])));
        assert!(!q.contains(&Fp([2; 32])));
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("paired.json")).unwrap()).unwrap();
        assert_eq!(v[0]["fp"], Fp([1; 32]).to_string());
        assert_eq!(v[0]["name"], "laptop");
        assert!(v[0]["since"].as_str().unwrap().ends_with('Z'));
    }

    #[test]
    fn id_is_kept_and_only_replaced_by_another() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        let fp = Fp([1; 32]);
        p.add(&fp, "a").unwrap();
        assert_eq!(p.id_of(&fp), None);
        p.add_with_id(&fp, "a", Some("123456789")).unwrap();
        p.add_with_id(&fp, "b", None).unwrap();
        assert_eq!(p.id_of(&fp).as_deref(), Some("123456789"));
        assert_eq!(p.name_of(&fp).as_deref(), Some("b"));
        p.add(&fp, "c").unwrap();
        let q = Paired::load(dir.path()).unwrap();
        assert_eq!(q.id_of(&fp).as_deref(), Some("123456789"));
        // An old file without ids still loads.
        std::fs::write(dir.path().join("paired.json"), format!(r#"[{{"fp":"{fp}","name":"x","since":"s"}}]"#)).unwrap();
        assert_eq!(Paired::load(dir.path()).unwrap().id_of(&fp), None);
    }

    #[test]
    fn list_is_in_file_order() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        assert!(p.list().is_empty());
        p.add(&Fp([2; 32]), "second-fp-first").unwrap();
        p.add(&Fp([1; 32]), "").unwrap();
        p.add(&Fp([2; 32]), "renamed").unwrap();
        assert_eq!(p.list(), vec![(Fp([2; 32]), "renamed".to_string()), (Fp([1; 32]), String::new())]);
    }

    #[cfg(unix)]
    #[test]
    fn file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Paired::load(dir.path()).unwrap().add(&Fp([1; 32]), "x").unwrap();
        let mode = std::fs::metadata(dir.path().join("paired.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(windows)]
    #[test]
    fn file_is_private_on_windows() {
        let dir = tempfile::tempdir().unwrap();
        Paired::load(dir.path()).unwrap().add(&Fp([1; 32]), "x").unwrap();
        let file = dir.path().join("paired.json");
        assert_eq!(rapp_net::private::acl(&file).unwrap(), rapp_net::private::private_acl().unwrap());
    }

    #[test]
    fn add_twice_keeps_one_entry() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        p.add(&Fp([1; 32]), "old").unwrap();
        p.add(&Fp([1; 32]), "new").unwrap();
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.path().join("paired.json")).unwrap()).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["name"], "new");
    }

    #[test]
    fn corrupt_file_is_an_error_missing_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("paired.json"), "{nope").unwrap();
        assert!(Paired::load(dir.path()).is_err());
    }

    #[test]
    fn find_by_name_or_fingerprint_prefix() {
        let d = tempfile::tempdir().unwrap();
        let p = Paired::empty(d.path());
        let (a, b) = (Fp([0xab; 32]), Fp([0xcd; 32]));
        p.add(&a, "mini").unwrap();
        p.add(&b, "mini").unwrap(); // two devices that call themselves the same
        p.add(&Fp([0xef; 32]), "书房").unwrap();
        assert_eq!(p.find("书房").len(), 1);
        assert_eq!(p.find("mini").len(), 2);
        assert_eq!(p.find("abababab"), vec![(a, "mini".to_string())]);
        assert_eq!(p.find("ABABABAB").len(), 1);
        assert!(p.find("ababab").is_empty()); // under 8 hex digits is not a prefix
        assert!(p.find("nobody").is_empty());
        assert_eq!(p.name_of(&a).as_deref(), Some("mini"));
        // a device that gave no name: found by its fingerprint, never by ""
        let nameless = Fp([0x12; 32]);
        p.add(&nameless, "").unwrap();
        assert_eq!(p.name_of(&nameless), None);
        assert!(p.find("").is_empty());
        assert_eq!(p.find("12121212"), vec![(nameless, String::new())]);
    }

    #[cfg(unix)]
    #[test]
    fn clear_writes_an_empty_private_list() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        p.add(&Fp([1; 32]), "x").unwrap();
        p.clear().unwrap();
        let file = dir.path().join("paired.json");
        assert_eq!(std::fs::read_to_string(&file).unwrap().trim(), "[]");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!p.contains(&Fp([1; 32])));
    }

    #[test]
    fn broken_refuses_add_and_clear_heals() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::broken(dir.path());
        assert!(p.is_broken());
        assert!(p.add(&Fp([1; 32]), "x").is_err());
        assert!(!dir.path().join("paired.json").exists());
        p.clear().unwrap();
        assert!(!p.is_broken());
        p.add(&Fp([1; 32]), "x").unwrap();
        assert!(p.contains(&Fp([1; 32])));
    }

    #[test]
    fn clear_forgets_in_memory_even_when_the_write_fails() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        p.add(&Fp([1; 32]), "x").unwrap();
        // The temporary file `write_private` needs is a directory, so the write fails.
        std::fs::create_dir(dir.path().join("paired.tmp")).unwrap();
        let g = p.generation();
        assert!(p.clear().is_err());
        assert!(!p.contains(&Fp([1; 32])));
        assert!(p.list().is_empty());
        assert_ne!(p.generation(), g, "a failed clear still ends the generation");
    }

    #[test]
    fn a_device_let_in_on_the_password_is_told_and_others_are_not() {
        let d = tempfile::tempdir().unwrap();
        let p = Paired::load(d.path()).unwrap();
        p.add(&Fp([1; 32]), "by-key").unwrap();
        assert!(p.add_since(&Fp([2; 32]), "by-pw", Some("123456789"), p.generation()).unwrap());
        let new = p.new_by_password(0);
        assert_eq!(new.len(), 1);
        assert_eq!((new[0].fp, new[0].name.as_str(), new[0].id.as_deref()), (Fp([2; 32]), "by-pw", Some("123456789")));
        // Again on the password: still the first time it came in.
        let since = new[0].since.clone();
        assert!(p.add_since(&Fp([2; 32]), "renamed", None, p.generation()).unwrap());
        assert_eq!(p.new_by_password(0)[0].since, since);
        // Kept in the file, and only those since the time asked.
        let again = Paired::load(d.path()).unwrap();
        assert_eq!(again.new_by_password(0).len(), 1);
        // The year 3000.
        assert!(again.new_by_password(32_503_680_000).is_empty());
        p.clear().unwrap();
        assert!(p.new_by_password(0).is_empty());
    }

    #[test]
    fn add_since_an_older_generation_adds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let p = Paired::load(dir.path()).unwrap();
        let g = p.generation();
        assert!(p.add_since(&Fp([1; 32]), "x", None, g).unwrap());
        p.clear().unwrap();
        assert!(!p.add_since(&Fp([2; 32]), "y", None, g).unwrap());
        assert!(p.list().is_empty());
        assert_eq!(std::fs::read_to_string(dir.path().join("paired.json")).unwrap().trim(), "[]");
        assert!(p.add_since(&Fp([2; 32]), "y", None, p.generation()).unwrap());
        assert!(p.contains(&Fp([2; 32])));
    }

    #[test]
    fn readonly_adds_in_memory_and_never_writes() {
        let dir = tempfile::tempdir().unwrap();
        Paired::empty(dir.path()).add(&Fp([1; 32]), "old").unwrap();
        let before = std::fs::read(dir.path().join("paired.json")).unwrap();
        let (p, why) = Paired::load_readonly(dir.path());
        assert!(why.is_none() && !p.persists());
        assert!(p.contains(&Fp([1; 32])));
        // A planted temporary file must not be written through either.
        std::fs::write(dir.path().join("paired.tmp"), b"planted").unwrap();
        assert!(p.add_since(&Fp([2; 32]), "new", None, p.generation()).unwrap());
        assert!(p.contains(&Fp([2; 32])));
        p.clear().unwrap();
        assert!(!p.contains(&Fp([1; 32])));
        assert_eq!(std::fs::read(dir.path().join("paired.json")).unwrap(), before);
        assert_eq!(std::fs::read(dir.path().join("paired.tmp")).unwrap(), b"planted");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn readonly_missing_is_empty_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (p, why) = Paired::load_readonly(dir.path());
        assert!(why.is_none());
        p.add(&Fp([3; 32]), "x").unwrap();
        assert!(p.contains(&Fp([3; 32])));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn readonly_does_not_follow_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        Paired::empty(elsewhere.path()).add(&Fp([4; 32]), "x").unwrap();
        std::os::unix::fs::symlink(elsewhere.path().join("paired.json"), dir.path().join("paired.json")).unwrap();
        let (p, why) = Paired::load_readonly(dir.path());
        assert!(why.is_some_and(|w| w.contains("symlinks are not followed")));
        assert!(!p.contains(&Fp([4; 32])));
    }

    #[test]
    fn formats_utc_time() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_709_164_800 + 86399), "2024-02-29T23:59:59Z");
    }
}
