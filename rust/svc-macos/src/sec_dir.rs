//! The prelogin security event ledger's directory (security patrol spec §7.2.7): `rapp-service --prelogin` (root)
//! writes it, the owner's `rapp-service` reads it. Root's and `0700`, its files root's and `0600`; the owner reads
//! the directory and every file in it through an ACL, inherited by the files made later (what
//! `svc-windows`' `guard::prepare_sec_dir` does with a DACL). The owner can neither write nor remove anything there.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

const CHMOD: &str = "/bin/chmod";

/// What the owner may do with the directory itself.
fn dir_ace(owner: &str) -> String {
    format!("{owner} allow list,search,readattr,readextattr,readsecurity")
}

/// What the owner may do with the files made in it later (inherited by files only).
fn inherit_ace(owner: &str) -> String {
    format!("{owner} allow read,readattr,readextattr,readsecurity,file_inherit,only_inherit")
}

/// What the owner may do with a file already there.
fn file_ace(owner: &str) -> String {
    format!("{owner} allow read,readattr,readextattr,readsecurity")
}

/// The `chmod` runs that leave `dir` and its `files` readable by `owner` alone (every earlier ACL dropped first, so
/// a former owner reads nothing more). Without an owner, or with one that is no plausible login name, only the
/// dropping is left: root alone reads.
pub fn chmod_runs(dir: &Path, files: &[PathBuf], owner: Option<&str>) -> Vec<Vec<OsString>> {
    let paths = |first: Vec<OsString>, with_dir: bool| {
        let mut a = first;
        if with_dir {
            a.push(dir.into());
        }
        a.extend(files.iter().map(OsString::from));
        a
    };
    let mut runs = vec![paths(vec!["-N".into()], true)];
    let Some(owner) = owner.filter(|o| crate::owner::plausible_name(o)) else { return runs };
    runs.push(vec!["+a".into(), dir_ace(owner).into(), dir.into()]);
    runs.push(vec!["+a".into(), inherit_ace(owner).into(), dir.into()]);
    if !files.is_empty() {
        runs.push(paths(vec!["+a".into(), file_ace(owner).into()], false));
    }
    runs
}

/// Makes `dir` (mode `0700`; root's when run as root) and gives `owner` read access to it and to what is in it.
/// A symlink there is refused: nothing is changed through it.
pub fn prepare(dir: &Path, owner: Option<&str>) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let m = std::fs::symlink_metadata(dir)?;
    if !m.file_type().is_dir() {
        return Err(io::Error::other(format!("{} is not a directory", dir.display())));
    }
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        std::os::unix::fs::chown(dir, Some(0), Some(0))?;
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    files.sort();
    for args in chmod_runs(dir, &files, owner) {
        let out = std::process::Command::new(CHMOD).args(&args).output()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(io::Error::other(format!("chmod {:?}: {}", args.first(), err.trim())));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn me() -> String {
        // SAFETY: getpwuid on our own uid; the name is copied out before anything else calls it.
        unsafe {
            let pw = libc::getpwuid(libc::getuid());
            assert!(!pw.is_null());
            std::ffi::CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()
        }
    }

    /// The ACL lines `ls -le` shows for `p` (`user:bruce allow list,…`).
    fn acl(p: &Path) -> Vec<String> {
        let out = std::process::Command::new("/bin/ls").arg("-led").arg(p).output().unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.trim().split_once(": ").filter(|(n, _)| n.parse::<u32>().is_ok()).map(|(_, a)| a.to_string()))
            .collect()
    }

    #[test]
    fn runs_drop_every_acl_and_give_the_owner_read_only() {
        let (dir, files) = (Path::new("/s"), [PathBuf::from("/s/events-2026-12-30.jsonl")]);
        let s = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            chmod_runs(dir, &files, Some("bruce")),
            [
                s(&["-N", "/s", "/s/events-2026-12-30.jsonl"]),
                s(&["+a", "bruce allow list,search,readattr,readextattr,readsecurity", "/s"]),
                s(&["+a", "bruce allow read,readattr,readextattr,readsecurity,file_inherit,only_inherit", "/s"]),
                s(&["+a", "bruce allow read,readattr,readextattr,readsecurity", "/s/events-2026-12-30.jsonl"]),
            ]
        );
        assert_eq!(chmod_runs(dir, &[], Some("bruce")).len(), 3);
        // No owner, or a name that could say more than a name: root alone.
        assert_eq!(chmod_runs(dir, &files, None), [s(&["-N", "/s", "/s/events-2026-12-30.jsonl"])]);
        assert_eq!(chmod_runs(dir, &[], Some("b allow write,x")).len(), 1);
    }

    #[test]
    fn prepare_makes_the_dir_and_lets_the_owner_read_new_and_old_files() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("support").join("sec");
        let me = me();
        prepare(&dir, Some(&me)).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(acl(&dir).len(), 2, "{:?}", acl(&dir));
        assert!(acl(&dir).iter().any(|a| a == &format!("user:{me} allow list,search,readattr,readextattr,readsecurity")));
        // A file made later (as the ledger does, 0600) inherits read.
        let f = dir.join("events-2026-12-30.jsonl");
        std::fs::write(&f, "{}\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(acl(&f), [format!("user:{me} inherited allow read,readattr,readextattr,readsecurity")]);
        // Again (each start): nothing doubles, the file there gets its own entry.
        prepare(&dir, Some(&me)).unwrap();
        assert_eq!(acl(&dir).len(), 2, "{:?}", acl(&dir));
        assert_eq!(acl(&f), [format!("user:{me} allow read,readattr,readextattr,readsecurity")]);
        // No owner any more: nobody but root reads.
        prepare(&dir, None).unwrap();
        assert!(acl(&dir).is_empty() && acl(&f).is_empty(), "{:?} {:?}", acl(&dir), acl(&f));
    }

    #[test]
    fn prepare_refuses_a_symlink() {
        let t = tempfile::tempdir().unwrap();
        let target = t.path().join("elsewhere");
        std::fs::create_dir(&target).unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        let link = t.path().join("sec");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(prepare(&link, Some(&me())).is_err());
        assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o755);
        assert!(acl(&target).is_empty());
    }
}
