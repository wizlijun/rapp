//! `.rapp-host/` (spec §5): the state between rounds. Each write goes to a new file that then takes the old one's
//! place; a rename refused (on Windows, while another program has the file open) is tried again.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub const STATE: &str = ".rapp-host";
const LOCK: &str = "lock";
/// A lock not touched for this long was left by a round that died.
pub const STALE: Duration = Duration::from_secs(600);
const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_millis(100);

pub struct Store {
    pub root: PathBuf,
}

impl Store {
    pub fn of(dir: &Path) -> Store {
        Store { root: dir.join(STATE) }
    }

    /// The saved `name`; none when it is not there or cannot be read.
    pub fn load<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let b = std::fs::read(self.root.join(name)).ok()?;
        serde_json::from_slice(&b).ok()
    }

    pub fn has(&self, name: &str) -> bool {
        self.root.join(name).is_file()
    }

    pub fn save<T: Serialize>(&self, name: &str, v: &T) -> Result<(), String> {
        let b = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
        write_atomic(&self.root.join(name), &b)
    }

    /// One round at a time, whoever runs it. Err when another holds it.
    pub fn lock(&self) -> Result<Lock, String> {
        self.lock_of(LOCK)
    }

    /// The lock `name`, waiting up to `wait` for whoever holds it.
    pub fn lock_named(&self, name: &str, wait: Duration) -> Result<Lock, String> {
        let end = std::time::Instant::now() + wait;
        loop {
            match self.lock_of(name) {
                Err(e) if e == BUSY && std::time::Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                r => return r,
            }
        }
    }

    fn lock_of(&self, name: &str) -> Result<Lock, String> {
        std::fs::create_dir_all(&self.root).map_err(|e| format!("建不了 {}：{e}", self.root.display()))?;
        let path = self.root.join(name);
        for _ in 0..2 {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    let _ = writeln!(f, "{}", std::process::id());
                    return Ok(Lock { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let old = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    let stale = old.and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age > STALE);
                    if !stale {
                        return Err(BUSY.into());
                    }
                    let _ = std::fs::remove_file(&path);
                }
                Err(e) => return Err(format!("建不了锁 {}：{e}", path.display())),
            }
        }
        Err(BUSY.into())
    }
}

pub const BUSY: &str = "另一轮巡检正在跑";

impl Store {
    /// [`Store::lock`], waiting up to `wait` for a round that holds it.
    pub fn lock_wait(&self, wait: Duration) -> Result<Lock, String> {
        let end = std::time::Instant::now() + wait;
        loop {
            match self.lock() {
                Err(e) if e == BUSY && std::time::Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
                r => return r,
            }
        }
    }
}

/// Held while a round runs; let go when dropped.
pub struct Lock {
    path: PathBuf,
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// `bytes` to `path`, whole or not at all.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("建不了 {}：{e}", p.display()))?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("写不了 {}：{e}", tmp.display()))?;
    rename_retry(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// `from` to `to`, which must not be there (in any case, where the file system does not tell cases apart): never
/// overwrites. A hard link is made first, which fails when `to` is there; where links cannot be made, it is looked for
/// just before the rename.
pub fn move_new(from: &Path, to: &Path) -> Result<(), String> {
    let taken = || format!("{} 已经有了，不覆盖", to.display());
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(taken());
    }
    let is_file = std::fs::symlink_metadata(from).map_err(|e| format!("找不到 {}：{e}", from.display()))?.is_file();
    if is_file {
        match std::fs::hard_link(from, to) {
            Ok(()) => {
                return remove_retry(from).inspect_err(|_| {
                    let _ = std::fs::remove_file(to);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(taken()),
            Err(_) => {}
        }
    }
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(taken());
    }
    rename_retry(from, to)
}

fn remove_retry(p: &Path) -> Result<(), String> {
    let mut last = None;
    for i in 0..TRIES {
        match std::fs::remove_file(p) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        if i + 1 < TRIES {
            std::thread::sleep(PAUSE);
        }
    }
    Err(format!("删不了 {}：{}", p.display(), last.map(|e| e.to_string()).unwrap_or_default()))
}

/// `from` to `to`, tried again a few times when refused (on Windows, while another program has a file open).
pub fn rename_retry(from: &Path, to: &Path) -> Result<(), String> {
    let mut last = None;
    for i in 0..TRIES {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => last = Some(e),
        }
        if i + 1 < TRIES {
            std::thread::sleep(PAUSE);
        }
    }
    Err(format!("换不了 {}：{}", to.display(), last.map(|e| e.to_string()).unwrap_or_default()))
}

/// `line` at the end of `path`, on a line of its own.
pub fn append_line(path: &Path, line: &str) -> Result<(), String> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("建不了 {}：{e}", p.display()))?;
    }
    let ends_open = std::fs::read(path).ok().is_some_and(|b| !b.is_empty() && !b.ends_with(b"\n"));
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("写不了 {}：{e}", path.display()))?;
    let text = format!("{}{line}\n", if ends_open { "\n" } else { "" });
    f.write_all(text.as_bytes()).map_err(|e| format!("写不了 {}：{e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_is_exclusive_and_stale_after_10_min() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::of(t.path());
        let held = s.lock().unwrap();
        assert_eq!(s.lock().err().as_deref(), Some(BUSY));
        drop(held);
        let again = s.lock().unwrap();
        // One left behind long ago is taken over.
        std::mem::forget(again);
        let f = std::fs::File::options().write(true).open(s.root.join(LOCK)).unwrap();
        f.set_modified(SystemTime::now() - STALE - Duration::from_secs(5)).unwrap();
        assert!(s.lock().is_ok());
    }

    #[test]
    fn writes_replace_and_append() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a").join("b.txt");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        append_line(&p, "x").unwrap();
        append_line(&p, "y").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two\nx\ny\n");
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1, "no temporary file is left");
        let s = Store::of(t.path());
        s.save("k.json", &vec![1, 2]).unwrap();
        assert_eq!(s.load::<Vec<u32>>("k.json"), Some(vec![1, 2]));
        assert_eq!(s.load::<Vec<u32>>("none.json"), None);
    }
}
