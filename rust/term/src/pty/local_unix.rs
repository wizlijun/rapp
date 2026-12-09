//! Unix transport for `pty::local`: `UnixStream` / `UnixListener` over `pty/<pid>.sock`.

use anyhow::{anyhow, bail, Context};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::net::{UnixListener, UnixStream};

pub type Stream = UnixStream;
pub type Listener = UnixListener;

/// macOS limits a unix socket path to 104 bytes, the terminating NUL included.
const SOCKET_PATH_MAX: usize = 104;

/// Creates `term/`, `pty/`, `launch/`, `ended/`, `saved/` and `shell/`, all 0700 (also when they exist already).
pub fn ensure_dirs(term_dir: &Path) -> anyhow::Result<()> {
    let subs = ["pty", "launch", "ended", "saved", "shell"].map(|s| term_dir.join(s));
    for d in std::iter::once(term_dir.to_path_buf()).chain(subs) {
        std::fs::create_dir_all(&d).with_context(|| format!("cannot create {}", d.display()))?;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700))
            .with_context(|| format!("cannot protect {}", d.display()))?;
    }
    Ok(())
}

/// The token in `pty.token`; made (32 hex characters, 0600) when there is none yet, or when the file is broken.
pub fn token(term_dir: &Path) -> anyhow::Result<String> {
    let path = term_dir.join("pty.token");
    for _ in 0..20 {
        match std::fs::read_to_string(&path) {
            Ok(s) if s.trim().len() >= super::TOKEN_LEN => return Ok(s.trim().to_string()),
            // Empty or short: someone is writing it right now, or it is broken and made again. Nothing: make it.
            Ok(_) if super::broken_token(&path) => match std::fs::remove_file(&path) {
                Ok(()) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e).with_context(|| format!("cannot remove {}", path.display())),
            },
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut raw = [0u8; 16];
                std::fs::File::open("/dev/urandom")?.read_exact(&mut raw)?;
                let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
                match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path) {
                    Ok(mut f) => {
                        std::io::Write::write_all(&mut f, hex.as_bytes())?;
                        return Ok(hex);
                    }
                    // Someone else got there first: read theirs.
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e).with_context(|| format!("cannot write {}", path.display())),
                }
            }
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("the token file stays empty: {}", path.display())
}

/// `pty/<pid>.sock`, which must fit a unix socket address.
pub fn socket_path(term_dir: &Path, pid: u32) -> anyhow::Result<PathBuf> {
    let p = term_dir.join("pty").join(format!("{pid}.sock"));
    if p.as_os_str().len() >= SOCKET_PATH_MAX {
        return Err(anyhow!("the socket path is too long: {}", p.display()));
    }
    Ok(p)
}

/// Platform-neutral alias for `socket_path`.
pub fn endpoint_path(term_dir: &Path, pid: u32) -> anyhow::Result<PathBuf> {
    socket_path(term_dir, pid)
}

/// Listens on `pty/<pid>.sock`, replacing any leftover file. Called with [`name_lock`] held.
/// Between bind and listen a socket refuses, and a scan would remove it as a dead holder's. So it is bound as
/// `<pid>.new`, which no scan looks at (and which is no longer than the name it gets), and renamed once it listens.
pub async fn listen(term_dir: &Path, pid: u32) -> anyhow::Result<(Listener, PathBuf)> {
    let path = endpoint_path(term_dir, pid)?;
    // Left by holders killed half way. With the lock held nobody else is on the way.
    for old in files(term_dir, "new") {
        let _ = std::fs::remove_file(old);
    }
    let new = path.with_extension("new");
    let listener = UnixListener::bind(&new).with_context(|| format!("cannot listen on {}", path.display()))?;
    let shown = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o600))
        .and_then(|()| std::fs::rename(&new, &path));
    if let Err(e) = shown {
        let _ = std::fs::remove_file(&new);
        return Err(e).with_context(|| format!("cannot listen on {}", path.display()));
    }
    Ok((listener, path))
}

pub(super) async fn dial(path: &Path) -> std::io::Result<Stream> {
    UnixStream::connect(path).await
}

/// Connects to `path` and writes the request head for `op`.
pub async fn connect(path: &Path, op: &str, token: &str) -> std::io::Result<Stream> {
    let mut s = dial(path).await?;
    super::send_head(&mut s, op, token).await?;
    Ok(s)
}

/// Whether a failed connect means nobody listens (on macOS, a refused one only unless [`listens`]). Any other error (too
/// many files, a full backlog on Linux, no access) says nothing about the process behind the socket, so its file must stay.
pub fn gone(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound)
}

/// Whether the process that the refusing socket `path` is named after listens on it all the same. macOS refuses when the
/// backlog is full too, as it gets with a holder that is stopped or stuck. The process's own sockets are looked at: its pid
/// may be another process's by now, another holder's even.
#[cfg(target_os = "macos")]
pub(super) fn listens(path: &Path) -> bool {
    let pid = path.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<i32>().ok()).filter(|p| *p > 0);
    let Some(pid) = pid else { return false };
    match listening(pid) {
        Ok(bound) => bound.iter().any(|b| same_socket(b, path)),
        // No such process, or another user's: not the holder. Anything else says nothing.
        Err(e) => !matches!(e.raw_os_error(), Some(libc::ESRCH | libc::EPERM)),
    }
}

/// Linux refuses only where nobody listens: with a full backlog the caller waits.
#[cfg(not(target_os = "macos"))]
pub(super) fn listens(_path: &Path) -> bool {
    false
}

/// Whether a socket bound as `bound` is the one at `path`: `listen` gives it another extension first, and its directory may
/// be written in another way. One that cannot be looked up (relative, moved since) is taken for the same.
#[cfg(target_os = "macos")]
fn same_socket(bound: &Path, path: &Path) -> bool {
    let dir = |p: &Path| p.parent().filter(|d| d.is_absolute()).and_then(|d| std::fs::canonicalize(d).ok());
    let named = bound.file_stem() == path.file_stem() && bound.extension().is_some_and(|x| x == "new" || x == "sock");
    named && dir(bound).zip(dir(path)).is_none_or(|(a, b)| a == b)
}

/// The addresses of the unix sockets process `pid` listens on, as they were bound.
#[cfg(target_os = "macos")]
fn listening(pid: i32) -> std::io::Result<Vec<PathBuf>> {
    use std::os::unix::ffi::OsStrExt;
    // `struct socket_fdinfo` of <sys/proc_info.h>, which the libc crate does not have: its size, and where in it are
    // `soi_options`, `soi_kind` and `unsi_addr` (a `sockaddr_un`: length, family, path).
    const SIZE: usize = 792;
    const OPTIONS: usize = 188;
    const KIND: usize = 256;
    const ADDR: usize = 280;
    const PROC_PIDFDSOCKETINFO: i32 = 3;
    const SOCKINFO_UN: i32 = 3;

    let one = std::mem::size_of::<libc::proc_fdinfo>();
    let mut fds: Vec<libc::proc_fdinfo> = Vec::new();
    let mut room = 256;
    loop {
        fds.clear();
        fds.reserve(room);
        // For a process with no file open it returns 0 and leaves errno as it was.
        // SAFETY: this thread's own errno.
        unsafe { *libc::__error() = 0 };
        // SAFETY: `fds` has room for that many bytes.
        let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, fds.as_mut_ptr().cast(), (room * one) as i32) };
        if n <= 0 {
            let e = std::io::Error::last_os_error();
            return if e.raw_os_error() == Some(0) { Ok(Vec::new()) } else { Err(e) };
        }
        let n = n as usize / one;
        // SAFETY: the kernel wrote `n` of them.
        unsafe { fds.set_len(n) };
        // A full list may be cut short.
        if n < room {
            break;
        }
        room *= 2;
    }
    let mut bound = Vec::new();
    for fd in fds.iter().filter(|f| f.proc_fdtype == libc::PROX_FDTYPE_SOCKET as u32) {
        let mut info = [0u8; SIZE];
        // SAFETY: `info` is as long as said.
        let n = unsafe { libc::proc_pidfdinfo(pid, fd.proc_fd, PROC_PIDFDSOCKETINFO, info.as_mut_ptr().cast(), SIZE as i32) };
        let kind = i32::from_ne_bytes([info[KIND], info[KIND + 1], info[KIND + 2], info[KIND + 3]]);
        let options = i16::from_ne_bytes([info[OPTIONS], info[OPTIONS + 1]]);
        if n as usize != SIZE || kind != SOCKINFO_UN || i32::from(options) & libc::SO_ACCEPTCONN == 0 {
            continue;
        }
        let end = ADDR + (info[ADDR] as usize).max(2);
        let addr = info[ADDR + 2..end].split(|b| *b == 0).next().unwrap_or_default();
        bound.push(PathBuf::from(std::ffi::OsStr::from_bytes(addr)));
    }
    Ok(bound)
}

/// The socket files under `pty/`.
pub fn endpoints(term_dir: &Path) -> Vec<PathBuf> {
    files(term_dir, "sock")
}

fn files(term_dir: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(term_dir.join("pty")) else {
        return Vec::new();
    };
    dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == extension)).collect()
}

/// Opens `pty/.lock` and locks it; dropping the file releases the lock. Held while a name is picked and bound.
pub fn name_lock(term_dir: &Path) -> anyhow::Result<std::fs::File> {
    let (f, path) = lock_file(term_dir)?;
    f.lock().with_context(|| format!("cannot lock {}", path.display()))?;
    Ok(f)
}

/// [`name_lock`], an error when it is not to be had within `wait`.
pub fn name_lock_within(term_dir: &Path, wait: Duration) -> anyhow::Result<std::fs::File> {
    let (f, path) = lock_file(term_dir)?;
    let end = Instant::now() + wait;
    loop {
        match f.try_lock() {
            Ok(()) => return Ok(f),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(e).with_context(|| format!("cannot lock {}", path.display())),
        }
    }
}

fn lock_file(term_dir: &Path) -> anyhow::Result<(std::fs::File, PathBuf)> {
    let path = term_dir.join("pty/.lock");
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    Ok((f, path))
}
