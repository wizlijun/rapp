//! Windows transport for `pty::local`: loopback TCP (`127.0.0.1:0`) with `pty\<pid>.port`.

use anyhow::{bail, Context};
use rand::RngCore;
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawSocket;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
use windows_sys::Win32::Networking::WinSock::{
    WSAIoctl, SIO_TCP_INITIAL_RTO, SOCKET, TCP_INITIAL_RTO_PARAMETERS,
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};

pub type Stream = TcpStream;
pub type Listener = TcpListener;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

/// Atomically replaces `dst` with `src` using `MoveFileExW`, retrying briefly on transient sharing/access races
/// when a concurrent reader has `dst` open.
pub(crate) fn move_replace(src: &Path, dst: &Path) -> std::io::Result<()> {
    let src_w = wide(src);
    let dst_w = wide(dst);
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    for attempt in 0..40 {
        let ok = unsafe { MoveFileExW(src_w.as_ptr(), dst_w.as_ptr(), flags) };
        if ok != 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        let code = err.raw_os_error().map(|c| c as u32);
        if attempt < 39 && matches!(code, Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)) {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        return Err(err);
    }
    unreachable!()
}

/// Moves `src` to `dst` only if `dst` does not exist yet.
fn move_create_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    let src_w = wide(src);
    let dst_w = wide(dst);
    let ok = unsafe { MoveFileExW(src_w.as_ptr(), dst_w.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Creates `term\`, `pty\`, `launch\`, `ended\`, `saved\` and `shell\`, all private to this user.
pub fn ensure_dirs(term_dir: &Path) -> anyhow::Result<()> {
    let subs = ["pty", "launch", "ended", "saved", "shell"].map(|s| term_dir.join(s));
    for d in std::iter::once(term_dir.to_path_buf()).chain(subs) {
        std::fs::create_dir_all(&d).with_context(|| format!("cannot create {}", d.display()))?;
        rapp_net::private::dir(&d).with_context(|| format!("cannot protect {}", d.display()))?;
    }
    Ok(())
}

/// The token in `pty.token`; made (32 hex characters, private ACL) when there is none yet, or when the file is broken.
pub fn token(term_dir: &Path) -> anyhow::Result<String> {
    let path = term_dir.join("pty.token");
    for _ in 0..20 {
        match std::fs::read_to_string(&path) {
            Ok(s) if s.trim().len() >= super::TOKEN_LEN => return Ok(s.trim().to_string()),
            Ok(_) if super::broken_token(&path) => match std::fs::remove_file(&path) {
                Ok(()) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e).with_context(|| format!("cannot remove {}", path.display())),
            },
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let mut raw = [0u8; 16];
                rand::rng().fill_bytes(&mut raw);
                let hex: String = raw.iter().map(|b| format!("{b:02x}")).collect();
                let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
                let tmp = term_dir.join(format!(".pty.token.{}.{seq}.tmp", std::process::id()));
                let write_res = (|| -> std::io::Result<()> {
                    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
                    f.write_all(hex.as_bytes())?;
                    f.sync_all()?;
                    drop(f);
                    rapp_net::private::file(&tmp)?;
                    move_create_new(&tmp, &path)
                })();
                match write_res {
                    Ok(()) => return Ok(hex),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        let _ = std::fs::remove_file(&tmp);
                    }
                    Err(e) => {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(e).with_context(|| format!("cannot write {}", path.display()));
                    }
                }
            }
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    bail!("the token file stays empty: {}", path.display())
}

/// `pty\<pid>.port`.
pub fn endpoint_path(term_dir: &Path, pid: u32) -> anyhow::Result<PathBuf> {
    Ok(term_dir.join("pty").join(format!("{pid}.port")))
}

/// Writes `port` atomically to `path` via a temporary file in the same directory and `MoveFileExW`.
pub fn write_port_file(path: &Path, port: u16) -> std::io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".port.{}.{seq}.tmp", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(format!("{port}\n").as_bytes())?;
        f.sync_all()?;
        drop(f);
        move_replace(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Binds `127.0.0.1:0` and atomically writes `pty\<pid>.port`.
pub async fn listen(term_dir: &Path, pid: u32) -> anyhow::Result<(Listener, PathBuf)> {
    let path = endpoint_path(term_dir, pid)?;
    let listener = TcpListener::bind("127.0.0.1:0").await.context("cannot bind local port")?;
    let port = listener.local_addr().context("cannot read local port")?.port();
    write_port_file(&path, port).with_context(|| format!("cannot write {}", path.display()))?;
    Ok((listener, path))
}

fn read_port_file(path: &Path) -> std::io::Result<u16> {
    let mut last_err = None;
    let text = 'read: {
        for attempt in 0..10 {
            match std::fs::read_to_string(path) {
                Ok(s) => break 'read s,
                Err(e) => {
                    let code = e.raw_os_error().map(|c| c as u32);
                    if attempt < 9 && matches!(code, Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)) {
                        std::thread::sleep(Duration::from_millis(5));
                        last_err = Some(e);
                        continue;
                    }
                    return Err(e);
                }
            }
        }
        return Err(last_err.unwrap_or_else(|| std::io::Error::other("cannot read port file")));
    };
    let port: u16 = text
        .trim()
        .parse()
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidData, "bad port file"))?;
    if port == 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "zero port"));
    }
    Ok(port)
}

pub(super) async fn dial(path: &Path) -> std::io::Result<Stream> {
    let port = read_port_file(path)?;
    let sock = TcpSocket::new_v4()?;
    // Windows retries SYN on loopback for ~1–2 s before returning WSAECONNREFUSED; shorten initial RTO so
    // stale .port files fail fast without stalling scans. Best-effort: ignore if unsupported.
    let rto = TCP_INITIAL_RTO_PARAMETERS { Rtt: 20, MaxSynRetransmissions: 1 };
    let mut bytes_returned = 0u32;
    unsafe {
        WSAIoctl(
            sock.as_raw_socket() as SOCKET,
            SIO_TCP_INITIAL_RTO,
            &rto as *const _ as *const _,
            std::mem::size_of::<TCP_INITIAL_RTO_PARAMETERS>() as u32,
            std::ptr::null_mut(),
            0,
            &mut bytes_returned,
            std::ptr::null_mut(),
            None,
        );
    }
    let stream = sock.connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// Connects to the holder described by `path` and writes the request head for `op`.
pub async fn connect(path: &Path, op: &str, token: &str) -> std::io::Result<Stream> {
    let mut s = dial(path).await?;
    super::send_head(&mut s, op, token).await?;
    Ok(s)
}

/// Whether a failed connect means nobody listens (or the port file is unparseable garbage).
pub fn gone(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
    )
}

/// The port files under `pty\`.
pub fn endpoints(term_dir: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(term_dir.join("pty")) else {
        return Vec::new();
    };
    dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "port")).collect()
}

/// Opens `pty\.lock` with share mode none; dropping the file releases the lock. Held while a name is picked and bound.
pub fn name_lock(term_dir: &Path) -> anyhow::Result<std::fs::File> {
    name_lock_within(term_dir, Duration::from_secs(10))
}

/// [`name_lock`], an error when it is not to be had within `wait`.
pub fn name_lock_within(term_dir: &Path, wait: Duration) -> anyhow::Result<std::fs::File> {
    let path = term_dir.join("pty").join(".lock");
    let deadline = Instant::now() + wait;
    loop {
        match std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(&path) {
            Ok(f) => return Ok(f),
            Err(e) if e.raw_os_error().map(|c| c as u32) == Some(ERROR_SHARING_VIOLATION) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => return Err(e).with_context(|| format!("cannot lock {}", path.display())),
        }
    }
}
