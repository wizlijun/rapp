//! Two files change places (step 2 spec §6.1). Whatever a program wrote a moment before is then in its hand instead of gone:
//! renaming over a file loses it.

use std::fs::File;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

/// Why two files did not change places. Both are as they were.
#[derive(Debug)]
pub enum SwapErr {
    /// The disk cannot do it.
    Unsupported,
    /// `CrossesDevices`: they are on two disks.
    Io(Error),
}

/// Gives the open file `temp` what belongs to the file at `orig` besides its content and when that changed: the permissions,
/// the group, the attributes, the access list, and when it was made (not on Linux, which has no way to). On Windows [`swap`]
/// does that.
pub fn like(temp: &File, orig: &Path) -> std::io::Result<()> {
    os::like(temp, orig)
}

/// The files at `temp` and `orig` change places, at once for everybody who looks. `temp` is the old file then.
pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr> {
    os::swap(temp, orig)
}

/// The file at `temp` goes to `to`, where there must be none: `AlreadyExists` if there is.
pub fn place_new(temp: &Path, to: &Path) -> Result<(), SwapErr> {
    os::place_new(temp, to)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn c_path(p: &Path) -> Result<std::ffi::CString, SwapErr> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| SwapErr::Io(ErrorKind::InvalidInput.into()))
}

/// What the last system call failed with.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn failed() -> SwapErr {
    let e = Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ENOTSUP | libc::EINVAL | libc::ENOSYS) => SwapErr::Unsupported,
        _ => SwapErr::Io(e),
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::*;
    use std::os::fd::AsRawFd;

    pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr> {
        rename(temp, orig, libc::RENAME_SWAP)
    }

    pub fn place_new(temp: &Path, to: &Path) -> Result<(), SwapErr> {
        rename(temp, to, libc::RENAME_EXCL)
    }

    fn rename(from: &Path, to: &Path, flags: libc::c_uint) -> Result<(), SwapErr> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        // SAFETY: both are C strings that live until it returns.
        match unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), flags) } {
            0 => Ok(()),
            _ => Err(failed()),
        }
    }

    pub fn like(temp: &File, orig: &Path) -> std::io::Result<()> {
        let (orig, m) = crate::res::local::open_file(orig).map_err(Error::other)?;
        // SAFETY: both files are open until it returns, and it may be told no state.
        if unsafe { libc::fcopyfile(orig.as_raw_fd(), temp.as_raw_fd(), std::ptr::null_mut(), libc::COPYFILE_METADATA) } != 0 {
            return Err(Error::last_os_error());
        }
        // That leaves out who it belongs to, and takes the time of the change along.
        group(temp, &m)?;
        let made = std::fs::FileTimes::new().set_modified(std::time::SystemTime::now());
        let made = match m.created() {
            Ok(at) => std::os::macos::fs::FileTimesExt::set_created(made, at),
            Err(_) => made,
        };
        temp.set_times(made)
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::*;
    use std::os::fd::AsRawFd;

    pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr> {
        rename(temp, orig, libc::RENAME_EXCHANGE)
    }

    pub fn place_new(temp: &Path, to: &Path) -> Result<(), SwapErr> {
        rename(temp, to, libc::RENAME_NOREPLACE)
    }

    fn rename(from: &Path, to: &Path, flags: libc::c_uint) -> Result<(), SwapErr> {
        let (from, to) = (c_path(from)?, c_path(to)?);
        // SAFETY: both are C strings that live until it returns. The call itself, as an older glibc has no name for it.
        let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), flags) };
        match r {
            0 => Ok(()),
            _ => Err(failed()),
        }
    }

    pub fn like(temp: &File, orig: &Path) -> std::io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let (orig, m) = crate::res::local::open_file(orig).map_err(Error::other)?;
        group(temp, &m)?;
        // After the group, which takes the set-group bit away.
        temp.set_permissions(std::fs::Permissions::from_mode(m.permissions().mode() & 0o7777))?;
        attributes(&orig, temp)
    }

    /// Copies the extended attributes, the access list among them.
    fn attributes(from: &File, to: &File) -> std::io::Result<()> {
        // SAFETY (all four calls): the buffers have the sizes told, the names end in a zero, and both files are open.
        let names = read_all(|p, n| unsafe { libc::flistxattr(from.as_raw_fd(), p.cast(), n) })?;
        for name in names.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            let c = std::ffi::CString::new(name).expect("split at zeros");
            let value = read_all(|p, n| unsafe { libc::fgetxattr(from.as_raw_fd(), c.as_ptr(), p.cast(), n) })?;
            let r = unsafe { libc::fsetxattr(to.as_raw_fd(), c.as_ptr(), value.as_ptr().cast(), value.len(), 0) };
            // The labels of the system are its own to give: a new file has the ones for its place.
            if r != 0 && !name.starts_with(b"security.") && !name.starts_with(b"trusted.") {
                return Err(Error::last_os_error());
            }
        }
        Ok(())
    }

    /// What `get` puts into a buffer, once it was asked how much that is. None at all where there are no attributes.
    fn read_all(get: impl Fn(*mut u8, usize) -> isize) -> std::io::Result<Vec<u8>> {
        loop {
            let n = get(std::ptr::null_mut(), 0);
            if n < 0 {
                let e = Error::last_os_error();
                return if e.raw_os_error() == Some(libc::ENOTSUP) { Ok(vec![]) } else { Err(e) };
            }
            let mut buf = vec![0u8; n as usize];
            if n == 0 {
                return Ok(buf);
            }
            match get(buf.as_mut_ptr(), buf.len()) {
                n if n >= 0 => {
                    buf.truncate(n as usize);
                    return Ok(buf);
                }
                // It grew in between.
                _ if Error::last_os_error().raw_os_error() == Some(libc::ERANGE) => {}
                _ => return Err(Error::last_os_error()),
            }
        }
    }
}

/// Puts `temp` in the group of a file that is `m`, unless it is.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn group(temp: &File, m: &std::fs::Metadata) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    if temp.metadata()?.gid() == m.gid() {
        return Ok(());
    }
    std::os::unix::fs::fchown(temp, None, Some(m.gid()))
}

/// The name the old file has for a moment on Windows, where `temp` is to take its place.
fn third(temp: &Path) -> PathBuf {
    let mut old = temp.as_os_str().to_owned();
    old.push(".old");
    old.into()
}

/// Where the old file is after `temp` was swapped: at `temp`, or on Windows still under its third name.
pub fn taken_out(temp: &Path) -> PathBuf {
    let old = third(temp);
    if old.symlink_metadata().is_ok() { old } else { temp.into() }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_FUNCTION, ERROR_NOT_SAME_DEVICE, ERROR_NOT_SUPPORTED, ERROR_UNABLE_TO_MOVE_REPLACEMENT,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT_2,
    };
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, ReplaceFileW, MOVEFILE_WRITE_THROUGH, REPLACEFILE_WRITE_THROUGH};

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    fn failed() -> SwapErr {
        let e = Error::last_os_error();
        match e.raw_os_error().map(|c| c as u32) {
            Some(ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION | ERROR_CALL_NOT_IMPLEMENTED) => SwapErr::Unsupported,
            Some(ERROR_NOT_SAME_DEVICE | ERROR_UNABLE_TO_MOVE_REPLACEMENT) => SwapErr::Io(ErrorKind::CrossesDevices.into()),
            _ => SwapErr::Io(e),
        }
    }

    /// The one call that puts a file in the place of another keeps the old one under a third name, and gives the new one
    /// what belonged to the old one.
    pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr> {
        let old = third(temp);
        let (t, o, b) = (wide(temp), wide(orig), wide(&old));
        // SAFETY: the three names end in a zero and live until it returns; the rest is unused and null.
        let r = unsafe { ReplaceFileW(o.as_ptr(), t.as_ptr(), b.as_ptr(), REPLACEFILE_WRITE_THROUGH, std::ptr::null(), std::ptr::null()) };
        if r == 0 {
            let e = failed();
            if matches!(&e, SwapErr::Io(e) if e.raw_os_error() == Some(ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 as i32)) {
                // The old one has its third name already, and nothing is in its place.
                let _ = patient(|| place_new(&old, orig));
            }
            return Err(e);
        }
        // They are swapped; the old one is found by `taken_out` if something holds on to it all the while.
        let _ = patient(|| std::fs::rename(&old, temp));
        Ok(())
    }

    /// Tries `f` for a second: a scanner opens what is new, and lets go of it soon.
    fn patient<T, E>(f: impl Fn() -> Result<T, E>) -> Result<T, E> {
        for _ in 0..20 {
            if let Ok(v) = f() {
                return Ok(v);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        f()
    }

    pub fn place_new(temp: &Path, to: &Path) -> Result<(), SwapErr> {
        let (f, t) = (wide(temp), wide(to));
        // SAFETY: both names end in a zero and live until it returns.
        match unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), MOVEFILE_WRITE_THROUGH) } {
            0 => Err(failed()),
            _ => Ok(()),
        }
    }

    pub fn like(_temp: &File, _orig: &Path) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod os {
    use super::*;

    pub fn swap(_: &Path, _: &Path) -> Result<(), SwapErr> {
        Err(SwapErr::Unsupported)
    }

    pub fn place_new(_: &Path, _: &Path) -> Result<(), SwapErr> {
        Err(SwapErr::Unsupported)
    }

    pub fn like(_: &File, _: &Path) -> std::io::Result<()> {
        Err(ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn two_files_change_places() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a.md"), t.path().join("b.tmp"));
        fs::write(&a, "old").unwrap();
        fs::write(&b, "new").unwrap();
        swap(&b, &a).unwrap();
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (b"new".to_vec(), b"old".to_vec()));
        swap(&b, &a).unwrap();
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (b"old".to_vec(), b"new".to_vec()));
        assert_eq!(fs::read_dir(t.path()).unwrap().count(), 2);
        // With one of them gone nothing happens.
        fs::remove_file(&a).unwrap();
        assert!(matches!(swap(&b, &a), Err(SwapErr::Io(_))));
        assert_eq!(fs::read(&b).unwrap(), b"new");
    }

    #[test]
    fn a_new_one_takes_nobody_s_place() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a.md"), t.path().join("b.tmp"));
        fs::write(&b, "new").unwrap();
        place_new(&b, &a).unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"new");
        fs::write(&b, "newer").unwrap();
        let e = place_new(&b, &a).unwrap_err();
        assert!(matches!(&e, SwapErr::Io(e) if e.kind() == ErrorKind::AlreadyExists), "{e:?}");
        assert_eq!((fs::read(&a).unwrap(), fs::read(&b).unwrap()), (b"new".to_vec(), b"newer".to_vec()));
    }
}
