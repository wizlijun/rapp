//! Linux process ownership, independent of data root, executable and port settings.
//! Windows: a named mutex per logon session (`Local\com.rapp.service.<session>`, spec §5.3).
//! macOS: an `flock` on a file in this user's own temp dir, one per data root. The taken port used to
//! keep a second service of the same data root out; once the ports move up (multi-account design §3.2)
//! this does. Per data root, not per user: a test service with its own `RAPP_HOME` (`scripts/e2e-local.py`,
//! `scripts/lib/rig.py`) is another device and may run beside the real one; the same device twice may not.
use std::io;
#[cfg(target_os = "linux")]
use std::os::linux::net::SocketAddrExt;
#[cfg(target_os = "linux")]
use std::os::unix::net::{SocketAddr, UnixListener};

#[cfg(target_os = "linux")]
pub fn acquire() -> io::Result<Option<UnixListener>> {
    // SAFETY: geteuid takes no pointers and cannot fail.
    let uid = unsafe { libc::geteuid() };
    bind(format!("com.rapp.service.{uid}").as_bytes())
}

#[cfg(target_os = "linux")]
fn bind(name: &[u8]) -> io::Result<Option<UnixListener>> {
    // Abstract sockets disappear even after SIGKILL; no stale PID/lock file to
    // unlink. UnixListener is CLOEXEC, so workers cannot inherit ownership.
    let address = SocketAddr::from_abstract_name(name)?;
    match UnixListener::bind_addr(&address) {
        Ok(listener) => Ok(Some(listener)),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => Ok(None),
        Err(e) => Err(e),
    }
}

/// One owner per user and data root (the prelogin instance, root, has its own): the lock goes with
/// the process, even when it is killed.
#[cfg(target_os = "macos")]
pub fn acquire(prelogin: bool, root: &std::path::Path) -> io::Result<Option<std::fs::File>> {
    lock(&user_temp_dir()?.join(lock_name(prelogin, root)))
}

/// `com.rapp.service[.prelogin].<hash of the data root>.lock`: the root as given and as resolved are
/// the same root (FNV-1a, stable across builds, so an old and a new service agree).
#[cfg(target_os = "macos")]
fn lock_name(prelogin: bool, root: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let hash = root.as_os_str().as_bytes().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("com.rapp.service{}.{hash:016x}.lock", if prelogin { ".prelogin" } else { "" })
}

/// This user's private temp dir (`confstr(_CS_DARWIN_USER_TEMP_DIR)`, under `/var/folders`).
#[cfg(target_os = "macos")]
fn user_temp_dir() -> io::Result<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0u8; libc::PATH_MAX as usize];
    // SAFETY: `buf` is valid for `buf.len()` bytes; confstr writes at most that many, NUL included.
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    if n == 0 || n > buf.len() {
        return Err(io::Error::other("no per-user temp dir"));
    }
    buf.truncate(n - 1);
    Ok(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&buf)))
}

/// `path` opened (created 0600, never through a symlink) and locked; None when another process
/// holds it. The descriptor is close-on-exec, so workers cannot inherit the lock.
#[cfg(target_os = "macos")]
fn lock(path: &std::path::Path) -> io::Result<Option<std::fs::File>> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_CLOEXEC | libc::O_NOFOLLOW)
        .open(path)?;
    // SAFETY: flock(2) on a descriptor owned by `file`; no memory is involved.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(Some(file));
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
        Ok(None)
    } else {
        Err(e)
    }
}

/// One owner per logon session: the mutex dies with the process, even when it is killed.
#[cfg(windows)]
pub fn acquire(prelogin: bool) -> io::Result<Option<rapp_net::win::NamedMutex>> {
    use rapp_service::supervise::mutex_name;
    rapp_net::win::NamedMutex::acquire(&mutex_name(rapp_net::win::session_id(), prelogin))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn ownership_is_exclusive_and_released_on_drop() {
        // A name of its own, so a service running on this machine does not get in the way.
        let name = format!(r"Local\rapp-service-test.{}", std::process::id());
        let acquire = || -> io::Result<_> { rapp_net::win::NamedMutex::acquire(&name) };
        let first = acquire().unwrap().unwrap();
        assert!(acquire().unwrap().is_none());
        drop(first);
        assert!(acquire().unwrap().is_some());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ownership_is_exclusive_and_released_on_drop() {
        let name = format!("rapp-service-test.{}", std::process::id());
        let first = bind(name.as_bytes()).unwrap().unwrap();
        assert!(bind(name.as_bytes()).unwrap().is_none());
        drop(first);
        assert!(bind(name.as_bytes()).unwrap().is_some());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn ownership_is_exclusive_and_released_on_drop() {
        // A file of its own, so a service running for this user does not get in the way.
        let path = user_temp_dir().unwrap().join(format!("rapp-service-test.{}.lock", std::process::id()));
        let first = lock(&path).unwrap().unwrap();
        assert!(lock(&path).unwrap().is_none());
        drop(first);
        assert!(lock(&path).unwrap().is_some());
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn one_lock_per_data_root() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert_eq!(lock_name(false, &a), lock_name(false, &a.join("../a")), "the same root, spelled two ways");
        assert_ne!(lock_name(false, &a), lock_name(false, &b));
        assert_ne!(lock_name(false, &a), lock_name(true, &a));
        assert!(lock_name(false, &a).starts_with("com.rapp.service."));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_lock_lives_in_this_users_own_temp_dir() {
        use std::os::unix::fs::MetadataExt;
        let dir = user_temp_dir().unwrap();
        let meta = std::fs::metadata(&dir).unwrap();
        // SAFETY: geteuid takes no pointers and cannot fail.
        assert_eq!(meta.uid(), unsafe { libc::geteuid() });
        assert_eq!(meta.mode() & 0o077, 0, "{}: private", dir.display());
    }
}
