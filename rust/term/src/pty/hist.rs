//! `hist/`: a file `<key>.jsonl` for the timeline of each terminal. Whoever makes the file has the key, so no process has
//! to give them out; `.last` is the last one given.

use super::saved::private_dir;
use crate::key;
use std::io::Write as _;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long an empty timeline stays that is no terminal's.
const EMPTY_KEEP: Duration = Duration::from_secs(86_400);

fn dir(term_dir: &Path) -> PathBuf {
    term_dir.join("hist")
}

pub fn path(term_dir: &Path, key: &str) -> PathBuf {
    dir(term_dir).join(format!("{key}.jsonl"))
}

/// Takes the next key for a new terminal, at the second `now`, by making its empty file. Called with
/// [`name_lock`](super::local::name_lock) held. Without it two callers still never get the same key, but one whose file was
/// deleted could be given again.
pub fn claim(term_dir: &Path, now: u64) -> std::io::Result<String> {
    let d = dir(term_dir);
    private_dir(&d)?;
    let last = d.join(".last");
    let mut key = key::after(std::fs::read_to_string(&last).ok().as_deref(), now);
    loop {
        match make(&path(term_dir, &key)) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => key = key::after(Some(&key), now),
            made => break made?,
        }
    }
    // The key is taken already: without this the files alone say which ones are.
    let _ = note(&last, &key);
    Ok(key)
}

/// Makes the empty file `p`, 0600 (or private ACL on Windows); one that is there is an error.
fn make(p: &Path) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(p)?;
    #[cfg(windows)]
    rapp_net::private::file(p)?;
    Ok(())
}

/// Writes `key` over what is in `.last`. Keys are all of one length, so the file is never empty on the way.
fn note(last: &Path, key: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(false);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(last)?;
    f.write_all(key.as_bytes())?;
    f.set_len(key.len() as u64)
}

/// Deletes the timeline of `key`; whether there was one.
pub fn remove(term_dir: &Path, key: &str) -> bool {
    key::ok(key) && std::fs::remove_file(path(term_dir, key)).is_ok()
}

/// Deletes the timelines that nothing was written in for a day, but for those whose key `keep` takes. A terminal that failed
/// to start leaves one.
pub fn sweep(term_dir: &Path, keep: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir(term_dir)) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(key) = name.strip_suffix(".jsonl").filter(|k| key::ok(k) && !keep(k)) else { continue };
        let Ok(m) = e.metadata() else { continue };
        let age = m.modified().ok().and_then(|t| t.elapsed().ok());
        if m.is_file() && m.len() == 0 && age.is_some_and(|a| a > EMPTY_KEEP) {
            remove(term_dir, key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_796_734_500;

    #[test]
    fn keys_of_one_second_follow_each_other() {
        let d = tempfile::tempdir().unwrap();
        let keys: Vec<String> = (0..3).map(|_| claim(d.path(), NOW).unwrap()).collect();
        assert_eq!(keys, ["1796734500T00", "1796734500T01", "1796734500T02"]);
        assert!(keys.iter().all(|k| std::fs::read(path(d.path(), k)).unwrap().is_empty()));
        // Its file is gone, and the key is still not given again.
        std::fs::remove_file(path(d.path(), &keys[2])).unwrap();
        assert_eq!(claim(d.path(), NOW).unwrap(), "1796734500T03");
        // Nor an earlier one when the clock goes back.
        assert_eq!(claim(d.path(), NOW - 3600).unwrap(), "1796734500T04");
        assert_eq!(claim(d.path(), NOW + 1).unwrap(), "1796734501T00");
    }

    #[test]
    fn without_the_last_key_the_files_still_count() {
        let d = tempfile::tempdir().unwrap();
        claim(d.path(), NOW).unwrap();
        let last = d.path().join("hist/.last");
        for (junk, want) in [(&b"what is this"[..], "1796734500T01"), (b"", "1796734500T02"), (b"\xff\xfe, and much longer", "1796734500T03")] {
            std::fs::write(&last, junk).unwrap();
            assert_eq!(claim(d.path(), NOW).unwrap(), want);
            assert_eq!(std::fs::read_to_string(&last).unwrap(), want);
        }
        std::fs::remove_file(&last).unwrap();
        assert_eq!(claim(d.path(), NOW).unwrap(), "1796734500T04");
    }

    /// As two processes would without the name lock.
    #[test]
    fn two_at_once_never_get_the_same() {
        let d = tempfile::tempdir().unwrap();
        let some = || (0..200).map(|_| claim(d.path(), NOW).unwrap()).collect::<Vec<_>>();
        let (a, b) = std::thread::scope(|on| {
            let (a, b) = (on.spawn(some), on.spawn(some));
            (a.join().unwrap(), b.join().unwrap())
        });
        let all: std::collections::HashSet<String> = a.into_iter().chain(b).collect();
        assert_eq!(all.len(), 400);
    }

    #[cfg(unix)]
    #[test]
    fn it_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let hist = d.path().join("hist");
        std::fs::create_dir(&hist).unwrap();
        std::fs::set_permissions(&hist, std::fs::Permissions::from_mode(0o755)).unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&hist), mode(&path(d.path(), &key)), mode(&hist.join(".last"))), (0o700, 0o600, 0o600));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_directory_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("elsewhere");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, d.path().join("hist")).unwrap();
        assert!(claim(d.path(), NOW).is_err());
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
    }
}
