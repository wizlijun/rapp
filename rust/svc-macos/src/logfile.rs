//! Size caps for the logs the system service writes itself (`daemon.log`, `hand.log`,
//! `prelogin.log`). Same threshold as `rapp-service` uses for `launchd.log`; but these files are
//! opened by us, so the old text moves to `<name>.1` instead of being emptied in place.

use std::path::Path;

/// A log over this size moves to `<name>.1` (replacing an older `.1`).
pub const LOG_MAX: u64 = 5 * 1024 * 1024;

/// `<name>.1` next to `path`.
pub fn rotated(path: &Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".1");
    path.with_file_name(name)
}

/// Renames `path` to `<name>.1` when it is a plain file bigger than `max`. A symlink or anything
/// else is left alone (the open after this refuses it). Errors are ignored: a log that can't be
/// rotated keeps growing rather than stopping the caller.
pub fn rotate_if_over(path: &Path, max: u64) {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() > max) {
        let _ = std::fs::rename(path, rotated(path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_only_plain_files_over_the_cap() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.log");
        rotate_if_over(&p, 4); // missing: nothing to do
        std::fs::write(&p, "1234").unwrap();
        rotate_if_over(&p, 4);
        assert!(p.exists(), "at the cap is not over it");
        std::fs::write(&p, "12345").unwrap();
        std::fs::write(rotated(&p), "old").unwrap();
        rotate_if_over(&p, 4);
        assert!(!p.exists());
        assert_eq!(std::fs::read_to_string(rotated(&p)).unwrap(), "12345");

        let target = d.path().join("big");
        std::fs::write(&target, "123456789").unwrap();
        let link = d.path().join("l.log");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        rotate_if_over(&link, 4);
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert!(!rotated(&link).exists());
    }
}
