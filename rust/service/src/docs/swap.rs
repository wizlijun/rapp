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
/// the group, the attributes, the access list, and when it was made (not on Linux, which has no way to). On Windows `temp` must
/// have been opened to change its access list too.
pub fn like(temp: &File, orig: &Path) -> std::io::Result<()> {
    os::like(temp, orig)
}

/// The files at `temp` and `orig` change places, at once for everybody who looks (on Windows in two steps: [`in_two`]). `temp`
/// is the old file then. On Windows it can also be `AlreadyExists`: another file took the place of the old one in between.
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

    /// Nothing here is in the way only for a moment (`passing`).
    pub fn denied(_: &Path) -> bool {
        false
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

    /// Nothing here is in the way only for a moment (`passing`).
    pub fn denied(_: &Path) -> bool {
        false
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

/// A Windows error code as a test makes it anywhere (`windows_error`): on macOS 5 is another error.
#[cfg(test)]
#[derive(Debug)]
pub struct WindowsCode(pub i32);

#[cfg(test)]
impl std::fmt::Display for WindowsCode {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "os error {} (Windows)", self.0)
    }
}

#[cfg(test)]
impl std::error::Error for WindowsCode {}

/// The error Windows gives with `code`, here too (tests): 5 is `PermissionDenied` as there.
#[cfg(test)]
pub fn windows_error(code: i32) -> Error {
    Error::new(if code == 5 { ErrorKind::PermissionDenied } else { ErrorKind::Other }, WindowsCode(code))
}

/// So long somebody in the way of a swap (`passing`) is waited for before it is given up: busy then.
const IN_USE: std::time::Duration = std::time::Duration::from_secs(1);

/// The Windows error code of `e`: none elsewhere, but in tests one made with `windows_error`.
fn windows_code(e: &Error) -> Option<i32> {
    #[cfg(test)]
    if let Some(c) = e.get_ref().and_then(|i| i.downcast_ref::<WindowsCode>()) {
        return Some(c.0);
    }
    if cfg!(windows) {
        e.raw_os_error()
    } else {
        None
    }
}

/// Windows: somebody else is in the way of a swap for a moment, and both files are as they were. 32 and 33: has one of them
/// open so that it may not be moved. 5 (access denied): renames a file to the same name at that moment, or deletes the one
/// there while somebody still has it open (step 2 spec §6.1); whose the file is was looked at before.
pub(super) fn passing(e: &Error) -> bool {
    matches!(windows_code(e), Some(32 | 33 | 5))
}

/// `once` until it is not in somebody's way (`passing`), for up to `IN_USE`.
pub(super) fn patiently(mut once: impl FnMut() -> Result<(), SwapErr>) -> Result<(), SwapErr> {
    let began = std::time::Instant::now();
    loop {
        match once() {
            Err(SwapErr::Io(e)) if passing(&e) && began.elapsed() < IN_USE => std::thread::sleep(std::time::Duration::from_millis(20)),
            r => return r,
        }
    }
}

/// Whether the file at `path` really may not be moved by us, and not only for a moment as `passing` says (Windows).
pub(super) fn denied(path: &Path) -> bool {
    os::denied(path)
}

/// The name the old file has for a moment on Windows, where `temp` is to take its place.
pub(super) fn third(temp: &Path) -> PathBuf {
    let mut old = temp.as_os_str().to_owned();
    old.push(".old");
    old.into()
}

/// Where the old file is after `temp` was swapped: at `temp`, or on Windows still under its third name.
pub fn taken_out(temp: &Path) -> PathBuf {
    let old = third(temp);
    if old.symlink_metadata().is_ok() { old } else { temp.into() }
}

/// The files at `temp` and `orig` change places in two steps, as on Windows, which has no call that does it in one: the old one
/// goes to its third name, then the new one to the name of the old one, never over another file. In between there is no file
/// by that name (step 2 spec §6.1). `between`: what happens then (tests).
///
/// `AlreadyExists`: somebody else's file took the empty place in between. It stays there, `temp` is as it was, and the old one
/// is out of its place, under its third name (`taken_out`). Any other error: both are as they were, unless the old one could
/// not go back either; then it is under its third name, and goes back when the service starts again.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(super) fn in_two(temp: &Path, orig: &Path, between: impl FnOnce()) -> Result<(), SwapErr> {
    let old = third(temp);
    place_new(orig, &old)?;
    between();
    match place_new(temp, orig) {
        Ok(()) => {
            // The old one takes the name of the new one; if something holds on to it all the while, `taken_out` finds it.
            let _ = patient(|| std::fs::rename(&old, temp));
            Ok(())
        }
        Err(SwapErr::Io(e)) if e.kind() == ErrorKind::AlreadyExists => Err(SwapErr::Io(e)),
        Err(e) => match back(&old, orig) {
            Err(SwapErr::Io(taken)) if taken.kind() == ErrorKind::AlreadyExists => Err(SwapErr::Io(taken)),
            _ => Err(e),
        },
    }
}

/// Tries `f` for a second: a scanner opens what is new, and lets go of it soon.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn patient<T, E>(f: impl Fn() -> Result<T, E>) -> Result<T, E> {
    for _ in 0..20 {
        if let Ok(v) = f() {
            return Ok(v);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    f()
}

/// The old one back in its place, unless another one has taken it.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn back(old: &Path, orig: &Path) -> Result<(), SwapErr> {
    let mut last = Ok(());
    for _ in 0..20 {
        last = place_new(old, orig);
        match &last {
            Err(SwapErr::Io(e)) if e.kind() != ErrorKind::AlreadyExists => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => return last,
        }
    }
    last
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{
        ERROR_ACCESS_DENIED, ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_FUNCTION, ERROR_NOT_SAME_DEVICE, ERROR_NOT_SUPPORTED,
    };
    use windows_sys::Win32::Security::{GetKernelObjectSecurity, SetKernelObjectSecurity, DACL_SECURITY_INFORMATION};
    use windows_sys::Win32::Storage::FileSystem::{
        FileBasicInfo, MoveFileExW, SetFileInformationByHandle, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL,
        FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_SYSTEM, FILE_BASIC_INFO, MOVEFILE_WRITE_THROUGH,
    };

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    fn failed() -> SwapErr {
        let e = Error::last_os_error();
        match e.raw_os_error().map(|c| c as u32) {
            Some(ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION | ERROR_CALL_NOT_IMPLEMENTED) => SwapErr::Unsupported,
            Some(ERROR_NOT_SAME_DEVICE) => SwapErr::Io(ErrorKind::CrossesDevices.into()),
            _ => SwapErr::Io(e),
        }
    }

    /// In two steps (`in_two`), once: who is in the way is waited for above (`patiently`). Not with `ReplaceFileW`: what it
    /// does with a file that somebody else put in the place in between is not told, and on Windows words were lost so.
    pub fn swap(temp: &Path, orig: &Path) -> Result<(), SwapErr> {
        in_two(temp, orig, || {})
    }

    /// Access denied all along: we may not take the file away (no leave to delete it). Not when it cannot be opened at all,
    /// as while it is deleted and somebody still has it open: that passes.
    pub fn denied(path: &Path) -> bool {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_READ_ATTRIBUTES: u32 = 0x80;
        const DELETE: u32 = 0x1_0000;
        const SHARE_ALL: u32 = 7;
        let open = |access| std::fs::OpenOptions::new().access_mode(access).share_mode(SHARE_ALL).open(path);
        if open(FILE_READ_ATTRIBUTES).is_err() {
            return false;
        }
        open(DELETE).is_err_and(|e| e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32))
    }

    pub fn place_new(temp: &Path, to: &Path) -> Result<(), SwapErr> {
        let (f, t) = (wide(temp), wide(to));
        // SAFETY: both names end in a zero and live until it returns.
        match unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), MOVEFILE_WRITE_THROUGH) } {
            0 => Err(failed()),
            _ => Ok(()),
        }
    }

    /// What `ReplaceFileW` gave the new file: the access list as it is (inherited entries too), when it was made, and the
    /// attributes hidden, system, archive and not indexed. Not the other streams (as the mark of where a file came from).
    pub fn like(temp: &File, orig: &Path) -> std::io::Result<()> {
        let (o, m) = crate::res::local::open_file(orig).map_err(Error::other)?;
        let mut need = 0u32;
        // SAFETY: asked with no room, it only says how much it needs.
        unsafe { GetKernelObjectSecurity(o.as_raw_handle(), DACL_SECURITY_INFORMATION, std::ptr::null_mut(), 0, &mut need) };
        if need > 0 {
            // Eight-byte words: a security descriptor is aligned.
            let mut sd = vec![0u64; (need as usize).div_ceil(8)];
            // SAFETY: the buffer has the room it said it needs; both files are open until it returns.
            let got = unsafe { GetKernelObjectSecurity(o.as_raw_handle(), DACL_SECURITY_INFORMATION, sd.as_mut_ptr().cast(), need, &mut need) };
            if got == 0 || unsafe { SetKernelObjectSecurity(temp.as_raw_handle(), DACL_SECURITY_INFORMATION, sd.as_mut_ptr().cast()) } == 0 {
                let e = Error::last_os_error();
                // A disk without access lists.
                if !matches!(e.raw_os_error().map(|c| c as u32), Some(ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION)) {
                    return Err(e);
                }
            }
        }
        let keep = m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED);
        let info = FILE_BASIC_INFO {
            CreationTime: m.creation_time() as i64,
            // Zero: as it is.
            LastAccessTime: 0,
            LastWriteTime: 0,
            ChangeTime: 0,
            FileAttributes: if keep == 0 { FILE_ATTRIBUTE_NORMAL } else { keep },
        };
        // SAFETY: the file is open, and `info` lives until it returns and is as big as told.
        let r = unsafe {
            SetFileInformationByHandle(temp.as_raw_handle(), FileBasicInfo, (&raw const info).cast(), std::mem::size_of::<FILE_BASIC_INFO>() as u32)
        };
        if r == 0 {
            return Err(Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod os {
    use super::*;

    pub fn denied(_: &Path) -> bool {
        false
    }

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
