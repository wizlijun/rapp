//! The owner file: who the machine belongs to (`uid=501` / `name=bruce`).

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub uid: u32,
    pub name: String,
}

pub fn parse_owner(text: &str) -> Option<Owner> {
    let (mut uid, mut name) = (None, None);
    let (mut seen_uid, mut seen_name) = (false, false);
    for line in text.lines() {
        match line.split_once('=') {
            // A key given twice is not a choice the file can make: refuse the whole file.
            Some(("uid", _)) if seen_uid => return None,
            Some(("name", _)) if seen_name => return None,
            Some(("uid", v)) => {
                seen_uid = true;
                uid = v.trim().parse().ok();
            }
            Some(("name", v)) => {
                seen_name = true;
                name = Some(v.trim().to_string()).filter(|n| !n.is_empty());
            }
            _ => {}
        }
    }
    Some(Owner {
        uid: uid?,
        name: name?,
    })
}

pub fn format_owner(o: &Owner) -> String {
    format!("uid={}\nname={}\n", o.uid, o.name)
}

pub fn read_owner(path: &Path) -> Option<Owner> {
    parse_owner(&std::fs::read_to_string(path).ok()?)
}

/// The lowest uid `set-owner` accepts: macOS gives people 501 and up, services less.
pub const FIRST_PERSON_UID: u32 = 501;

/// A short login name as macOS makes them: letters, digits, `_`, `-`, `.`, not starting with
/// `-` or `.`. Anything else (`=`, newlines, `/`) is refused before any lookup.
pub fn plausible_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

/// Write the owner file atomically: a temp file beside it, fsync, mode 0644, rename. The
/// directory must be a [`crate::secure::trusted_dir`] of `dir_uid` (root in production).
#[cfg(unix)]
pub fn write_owner(path: &Path, o: &Owner, dir_uid: u32) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let dir = path
        .parent()
        .ok_or_else(|| format!("{} 没有上级目录", path.display()))?;
    crate::secure::trusted_dir(dir, dir_uid)?;
    let name = path
        .file_name()
        .ok_or_else(|| format!("{} 不是文件", path.display()))?;
    let tmp = dir.join(format!(".{}.tmp", name.to_string_lossy()));
    // One writer at a time: two `set-owner`s at once would share the temp file.
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    // Only `dir_uid` can write in `dir`: a leftover temp file is our own from a crash.
    let _ = std::fs::remove_file(&tmp);
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        f.write_all(format_owner(o).as_bytes())?;
        f.set_permissions(std::fs::Permissions::from_mode(0o644))?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)?;
        // The rename itself survives a power cut once the directory is synced too.
        std::fs::File::open(dir)?.sync_all()
    })();
    res.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("写不了 {}: {e}", path.display())
    })
}

/// The uid and canonical login name of `name` (`getpwnam_r`; macOS matches names without
/// regard to case, so the canonical name may differ from what was typed).
#[cfg(unix)]
pub fn user_by_name(name: &str) -> Option<(u32, String)> {
    use std::ffi::{CStr, CString};
    let cname = CString::new(name).ok()?;
    // SAFETY: passwd is plain data; all-zero is a valid initial value.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: cname is NUL-terminated; pw, buf and out are valid for the call; buf.len() is its
    // real size.
    let rc = unsafe {
        libc::getpwnam_r(
            cname.as_ptr(),
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() || pw.pw_name.is_null() {
        return None;
    }
    // SAFETY: on success pw_name points at a NUL-terminated string inside buf, still alive.
    let canon = unsafe { CStr::from_ptr(pw.pw_name) };
    Some((pw.pw_uid, canon.to_string_lossy().into_owned()))
}

/// The home directory of `uid` (`getpwuid_r`).
#[cfg(unix)]
pub fn home_of(uid: u32) -> Option<std::path::PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;
    // SAFETY: passwd is plain data; all-zero is a valid initial value.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0u8; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: pw, buf and out are valid for the call; buf.len() is its real size.
    let rc = unsafe {
        libc::getpwuid_r(
            uid as libc::uid_t,
            &mut pw,
            buf.as_mut_ptr().cast(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    // SAFETY: on success pw_dir points at a NUL-terminated string inside buf, still alive.
    let dir = unsafe { CStr::from_ptr(pw.pw_dir) };
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(
        dir.to_bytes(),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_and_roundtrip() {
        let o = parse_owner("uid=501\nname=bruce\nextra=1\n").unwrap();
        assert_eq!(
            o,
            Owner {
                uid: 501,
                name: "bruce".into()
            }
        );
        assert_eq!(parse_owner(&format_owner(&o)), Some(o));
        assert_eq!(parse_owner("uid=x\nname=a"), None);
        assert_eq!(parse_owner(""), None);
        assert_eq!(parse_owner("name=a"), None);
    }
    #[test]
    fn duplicate_keys_are_invalid() {
        assert_eq!(parse_owner("uid=501\nname=bruce\nuid=0\n"), None);
        assert_eq!(parse_owner("uid=501\nname=bruce\nname=root\n"), None);
        assert_eq!(parse_owner("uid=501\nuid=501\nname=bruce\n"), None);
    }
    #[test]
    fn plausible_names() {
        for ok in ["bruce", "a.b", "a_b-c", "x1", "_mbsetupuser"] {
            assert!(plausible_name(ok), "{ok}");
        }
        for bad in [
            "", "-x", ".x", "a\nuid=0", "a=b", "../x", "a/b", "a b", "名字",
        ] {
            assert!(!plausible_name(bad), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn user_by_name_root_and_me() {
        assert_eq!(user_by_name("root"), Some((0, "root".into())));
        assert_eq!(user_by_name("no-such-user-rapp-test"), None);
        assert_eq!(user_by_name("a\0b"), None);
        // SAFETY: getuid has no preconditions.
        let me = unsafe { libc::getuid() };
        let name = std::env::var("USER").unwrap();
        assert_eq!(user_by_name(&name).map(|u| u.0), Some(me));
    }

    #[cfg(unix)]
    #[test]
    fn write_owner_atomic_and_checked() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: getuid has no preconditions.
        let me = unsafe { libc::getuid() };
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("owner");
        std::fs::write(&p, "uid=1\nname=old\n").unwrap();
        let o = Owner {
            uid: 600,
            name: "x".into(),
        };
        write_owner(&p, &o, me).unwrap();
        assert_eq!(read_owner(&p), Some(o.clone()));
        let mode = std::fs::metadata(&p).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            1,
            "temp file left"
        );
        // A stale temp file (even a symlink planted there) is replaced, never followed.
        let target = d.path().join("target");
        std::fs::write(&target, "keep").unwrap();
        std::os::unix::fs::symlink(&target, d.path().join(".owner.tmp")).unwrap();
        write_owner(&p, &o, me).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
        // An untrusted directory is refused and the file left alone.
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        let e = write_owner(
            &p,
            &Owner {
                uid: 700,
                name: "y".into(),
            },
            me,
        )
        .unwrap_err();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(e.contains("别人能写"), "{e}");
        assert_eq!(read_owner(&p), Some(o));
        assert!(write_owner(
            &p,
            &Owner {
                uid: 700,
                name: "y".into()
            },
            me + 1
        )
        .is_err());
    }

    #[test]
    fn read_owner_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("owner");
        assert_eq!(read_owner(&p), None);
        std::fs::write(&p, "uid=7\nname=x\n").unwrap();
        assert_eq!(read_owner(&p).unwrap().uid, 7);
    }
}
