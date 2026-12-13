//! The app's hub holds `<local>/hub.lock` for as long as it runs (app-lock R13), so a command-line wipe can tell the
//! app is open and never deletes under it. The lock is the system's: it goes with the process, a kill -9 too.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

pub const FILE: &str = "hub.lock";

/// Held while it lives; dropping it lets go.
#[derive(Debug)]
pub struct Held {
    _file: File,
}

/// Takes the lock in `local`. `WouldBlock`: another hub holds it.
pub fn hold(local: &Path) -> io::Result<Held> {
    std::fs::create_dir_all(local)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(local.join(FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Held { _file: file }),
        Err(TryLockError::WouldBlock) => Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "another rApp hub holds it",
        )),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// A hub holds the lock in `local` now. No lock file, or one that cannot be locked at all: no.
pub fn held(local: &Path) -> bool {
    let Ok(file) = File::open(local.join(FILE)) else {
        return false;
    };
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_while_it_lives_and_free_after() {
        let t = tempfile::tempdir().unwrap();
        let local = t.path().join("local");
        assert!(!held(&local), "no file: nobody");
        let h = hold(&local).unwrap();
        assert!(held(&local));
        assert_eq!(
            hold(&local).unwrap_err().kind(),
            io::ErrorKind::WouldBlock,
            "one hub at a time"
        );
        drop(h);
        assert!(!held(&local), "let go with the hub");
        let _again = hold(&local).unwrap();
    }
}
