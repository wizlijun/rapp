//! `rapp-daemon agent`: what a LaunchAgent does in one session, by uid.
//!
//! - root (the login-window "hand"): registers with the daemon and starts `rapp-host` on request.
//! - the owner: becomes `rapp-service`.
//! - anyone else: exits.
//!
//! With `--hand-only` (the screen-only daemon's agent): the login window and every person's
//! session (uid >= 501) but the owner's runs a hand; the owner's and system accounts' exit (its `rapp-service` runs as before and talks to the daemon itself).

use crate::owner::Owner;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Hand,
    Service,
    Other,
}

pub fn role(uid: u32, owner: Option<&Owner>, hand_only: bool) -> Role {
    let is_owner = owner.is_some_and(|o| o.uid == uid);
    let person = uid >= crate::owner::FIRST_PERSON_UID;
    match (uid, hand_only, is_owner) {
        (0, _, _) => Role::Hand,
        (_, true, true) => Role::Other,
        (_, true, false) if person => Role::Hand,
        (_, true, false) => Role::Other,
        (_, false, true) => Role::Service,
        (_, false, false) => Role::Other,
    }
}

/// Where a hand of `uid` keeps `hand.log`: root in `paths::LOG_DIR`, anyone else under their
/// own `~/Library/Logs/rapp` (`home` looks the home up). The caller creates the directory.
pub fn hand_log_dir(
    uid: u32,
    home: impl FnOnce(u32) -> Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    if uid == 0 {
        Some(std::path::PathBuf::from(crate::paths::LOG_DIR))
    } else {
        home(uid).map(|h| h.join(SERVICE_LOG_DIR))
    }
}

/// The hand's log, in `paths::LOG_DIR`. The agent plist names no log file: the same plist runs the owner's
/// `rapp-service`, which keeps its own log under `~/Library/Logs/rapp`, so the hand opens its own.
pub const HAND_LOG: &str = "hand.log";

/// Open `<dir>/hand.log` for appending: created 0644 when missing, never through a symlink.
/// Over [`crate::logfile::LOG_MAX`] it first moves to `hand.log.1`.
#[cfg(unix)]
pub fn open_hand_log(dir: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    crate::logfile::rotate_if_over(&dir.join(HAND_LOG), crate::logfile::LOG_MAX);
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o644)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(dir.join(HAND_LOG))
}

/// Make `fd` (stderr in production) write to `f`.
#[cfg(unix)]
pub fn dup_onto(f: &std::fs::File, fd: std::os::fd::RawFd) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: dup2 between two fds this process owns; the result does not carry O_CLOEXEC.
    if unsafe { libc::dup2(f.as_raw_fd(), fd) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// The hand's first step: from here on stderr goes to `<dir>/hand.log`. On failure stderr stays as launchd
/// left it, and the error is the caller's to report there.
#[cfg(unix)]
pub fn hand_log_to_stderr(dir: &std::path::Path) -> std::io::Result<()> {
    dup_onto(&open_hand_log(dir)?, libc::STDERR_FILENO)
}

/// The owner's `rapp-service` log that launchd wrote in user mode (`StandardOutPath`/`StandardErrorPath`):
/// `rapp-service` trims it at start and the log screen tails it. The system agent plist names no log, so the
/// agent opens it itself before it execs the service.
pub const SERVICE_LOG_DIR: &str = "Library/Logs/rapp";
pub const SERVICE_LOG: &str = "launchd.log";

/// The home directory of `uid` from the user database (not `$HOME`, which launchd may not set).
#[cfg(unix)]
pub fn home_of(uid: libc::uid_t) -> Option<std::path::PathBuf> {
    use std::ffi::CStr;
    use std::os::unix::ffi::OsStrExt;
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: zeroed passwd is a valid out-parameter; getpwuid_r fills it with pointers into `buf`.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call and `buf.len()` is its size.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return None;
    }
    // SAFETY: pw_dir points into `buf`, NUL-terminated by getpwuid_r.
    let dir = unsafe { CStr::from_ptr(pw.pw_dir) };
    if dir.to_bytes().is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(
        dir.to_bytes(),
    )))
}

/// Open `<home>/Library/Logs/rapp/launchd.log` for appending, making the directory if needed. Created 0600,
/// the mode `rapp-service` gives it anyway; never opened through a symlink.
#[cfg(unix)]
pub fn open_service_log(home: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = home.join(SERVICE_LOG_DIR);
    std::fs::create_dir_all(&dir)?;
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(dir.join(SERVICE_LOG))
}

/// Before exec'ing `rapp-service` as the owner: stdout and stderr go to the owner's `launchd.log`. On
/// failure both stay as launchd left them, and the error is the caller's to report there.
#[cfg(unix)]
pub fn service_log_to_stdio(uid: libc::uid_t) -> std::io::Result<()> {
    let home = home_of(uid).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("no home for uid {uid}"),
        )
    })?;
    let f = open_service_log(&home)?;
    dup_onto(&f, libc::STDOUT_FILENO)?;
    dup_onto(&f, libc::STDERR_FILENO)
}

#[cfg(unix)]
pub use hand_impl::{hand, hand_with, HandOpts};

#[cfg(unix)]
mod hand_impl {
    use crate::fdpass::send_fds;
    use crate::paths::{BACKOFF_FIRST, BACKOFF_MAX, SPAWN_HOST_CONCURRENCY};
    use crate::proto::{encode_line, Request};
    use serde_json::{json, Value};
    use std::collections::HashMap;
    use std::os::fd::{AsRawFd, OwnedFd, RawFd};
    use std::path::Path;
    use std::process::Stdio;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::io::Interest;
    use tokio::net::UnixStream;
    use tokio::process::Command;
    use tokio::sync::oneshot;
    use tokio::task::JoinSet;

    const MAX_LINE: usize = 1024 * 1024;

    /// One `spawn`: the host's arguments and what it adds to its environment.
    struct Job {
        args: Vec<String>,
        env: Vec<(String, String)>,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct HandOpts {
        pub backoff_first: Duration,
        pub backoff_max: Duration,
        /// SIGTERM to SIGKILL.
        pub kill_grace: Duration,
    }

    impl HandOpts {
        pub fn production() -> Self {
            HandOpts {
                backoff_first: BACKOFF_FIRST,
                backoff_max: BACKOFF_MAX,
                kill_grace: Duration::from_secs(2),
            }
        }
    }

    /// Never returns on its own: connect, serve, and on loss kill every child, then reconnect.
    pub async fn hand(sock: &Path, host_exe: &Path) -> anyhow::Result<()> {
        hand_with(sock, host_exe, HandOpts::production()).await
    }

    pub async fn hand_with(sock: &Path, host_exe: &Path, opts: HandOpts) -> anyhow::Result<()> {
        let mut delay = opts.backoff_first;
        loop {
            match UnixStream::connect(sock).await {
                Ok(s) => {
                    let (registered, res) = session(s, host_exe, &opts).await;
                    if registered {
                        delay = opts.backoff_first;
                    }
                    if let Err(e) = res {
                        eprintln!("rapp-daemon hand: {e:#}");
                    }
                }
                Err(e) => eprintln!("rapp-daemon hand: connect: {e}"),
            }
            tokio::time::sleep(delay).await;
            delay = (delay * 2).min(opts.backoff_max);
        }
    }

    struct Conn {
        s: UnixStream,
        write_lock: tokio::sync::Mutex<()>,
    }

    impl Conn {
        async fn send(&self, line: &str, fds: &[RawFd]) -> std::io::Result<()> {
            let _g = self.write_lock.lock().await;
            let mut bytes = line.as_bytes();
            let mut fds = fds;
            while !bytes.is_empty() {
                self.s.writable().await?;
                let r = self.s.try_io(Interest::WRITABLE, || {
                    if fds.is_empty() {
                        let n = self.s.try_write(bytes)?;
                        Ok(n)
                    } else {
                        // The fds ride the first sendmsg; send_fds errors on a short write, so
                        // the fd-carrying message must go whole (it is a few dozen bytes).
                        send_fds(self.s.as_raw_fd(), bytes, fds)?;
                        Ok(bytes.len())
                    }
                });
                match r {
                    Ok(n) => {
                        bytes = &bytes[n..];
                        fds = &[];
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(())
        }
    }

    /// Every child that has not been reaped yet; the sender is taken when a kill is requested.
    /// An entry lives until its task has reaped the child, so `len()` is the live count.
    type Kills = Arc<Mutex<HashMap<u64, Option<oneshot::Sender<()>>>>>;

    /// Returns whether registration succeeded, and how the session ended. Children are all dead
    /// when this returns.
    async fn session(
        s: UnixStream,
        host_exe: &Path,
        opts: &HandOpts,
    ) -> (bool, anyhow::Result<()>) {
        let conn = Arc::new(Conn {
            s,
            write_lock: tokio::sync::Mutex::new(()),
        });
        if let Err(e) = conn.send(&encode_line(&Request::RegisterHand), &[]).await {
            return (false, Err(e.into()));
        }
        let kills: Kills = Arc::new(Mutex::new(HashMap::new()));
        let mut tasks: JoinSet<()> = JoinSet::new();
        let mut registered = false;
        let mut buf: Vec<u8> = Vec::new();
        let res = read_loop(
            &conn,
            host_exe,
            opts,
            &kills,
            &mut tasks,
            &mut registered,
            &mut buf,
        )
        .await;
        // Connection lost: the daemon has told the requesters `exited null`, so nothing we
        // started may outlive it.
        for k in kills.lock().unwrap().values_mut() {
            if let Some(k) = k.take() {
                let _ = k.send(());
            }
        }
        while tasks.join_next().await.is_some() {}
        (registered, res)
    }

    async fn read_loop(
        conn: &Arc<Conn>,
        host_exe: &Path,
        opts: &HandOpts,
        kills: &Kills,
        tasks: &mut JoinSet<()>,
        registered: &mut bool,
        buf: &mut Vec<u8>,
    ) -> anyhow::Result<()> {
        let mut chunk = [0u8; 4096];
        loop {
            while let Some(nl) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=nl).collect();
                let v: Value = match serde_json::from_slice(&line) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if !*registered {
                    anyhow::ensure!(v["ok"] == json!(true), "register refused: {v}");
                    *registered = true;
                    eprintln!("rapp-daemon hand: registered");
                    continue;
                }
                if let Some(id) = v["spawn"].as_u64() {
                    let args: Vec<String> = v["args"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    // Only the names the daemon lets through (the token); anything else is dropped.
                    let env: Vec<(String, String)> = v["env"]
                        .as_object()
                        .map(|m| {
                            m.iter()
                                .filter(|(k, _)| {
                                    crate::proto::SCREEN_HOST_ENV.contains(&k.as_str())
                                })
                                .filter_map(|(k, x)| x.as_str().map(|x| (k.clone(), x.into())))
                                .collect()
                        })
                        .unwrap_or_default();
                    start(conn, host_exe, opts, kills, tasks, id, Job { args, env }).await?;
                } else if let Some(id) = v["kill"].as_u64() {
                    if let Some(k) = kills.lock().unwrap().get_mut(&id).and_then(Option::take) {
                        let _ = k.send(());
                    }
                }
            }
            conn.s.readable().await?;
            match conn.s.try_read(&mut chunk) {
                Ok(0) => anyhow::bail!("daemon closed the connection"),
                Ok(n) => {
                    buf.extend_from_slice(&chunk[..n]);
                    anyhow::ensure!(buf.len() <= MAX_LINE, "line too long");
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn blocking(fd: &OwnedFd) {
        // SAFETY: fcntl on an fd we own; clears O_NONBLOCK so the receiver sees a plain pipe.
        unsafe {
            let fl = libc::fcntl(fd.as_raw_fd(), libc::F_GETFL);
            if fl >= 0 {
                libc::fcntl(fd.as_raw_fd(), libc::F_SETFL, fl & !libc::O_NONBLOCK);
            }
        }
    }

    async fn start(
        conn: &Arc<Conn>,
        host_exe: &Path,
        opts: &HandOpts,
        kills: &Kills,
        tasks: &mut JoinSet<()>,
        id: u64,
        job: Job,
    ) -> anyhow::Result<()> {
        let Job { args, env } = job;
        let fail = |msg: String| encode_line(&json!({"spawned": id, "error": msg}));
        let refuse = {
            let live = kills.lock().unwrap();
            if live.contains_key(&id) {
                Some("duplicate id")
            } else if live.len() >= SPAWN_HOST_CONCURRENCY {
                Some("too many")
            } else {
                None
            }
        };
        if let Some(why) = refuse {
            conn.send(&fail(why.into()), &[]).await?;
            return Ok(());
        }
        let spawned = Command::new(host_exe)
            .args(&args)
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                eprintln!("rapp-daemon hand: spawn {id} failed: {e}");
                conn.send(&fail(format!("spawn failed: {e}")), &[]).await?;
                return Ok(());
            }
        };
        let Some(pid) = child.id().filter(|p| *p > 0) else {
            // Already gone: nothing to signal, nothing to hand over.
            let _ = child.wait().await;
            conn.send(&fail("spawn failed: no pid".into()), &[]).await?;
            return Ok(());
        };
        let fds = (|| -> std::io::Result<[OwnedFd; 3]> {
            let missing = || std::io::Error::other("missing pipe");
            Ok([
                child.stdin.take().ok_or_else(missing)?.into_owned_fd()?,
                child.stdout.take().ok_or_else(missing)?.into_owned_fd()?,
                child.stderr.take().ok_or_else(missing)?.into_owned_fd()?,
            ])
        })();
        let fds = match fds {
            Ok(f) => f,
            Err(e) => {
                let _ = child.kill().await;
                conn.send(&fail(format!("spawn failed: {e}")), &[]).await?;
                return Ok(());
            }
        };
        fds.iter().for_each(blocking);
        let raw: Vec<RawFd> = fds.iter().map(|f| f.as_raw_fd()).collect();
        let sent = conn
            .send(&encode_line(&json!({"spawned": id, "pid": pid})), &raw)
            .await;
        drop(fds); // the daemon holds its own copies now
        if let Err(e) = sent {
            let _ = child.kill().await;
            return Err(e.into());
        }
        eprintln!("rapp-daemon hand: spawn {id} pid {pid}");
        let (ktx, krx) = oneshot::channel();
        kills.lock().unwrap().insert(id, Some(ktx));
        let (conn, kills, grace) = (conn.clone(), kills.clone(), opts.kill_grace);
        tasks.spawn(async move {
            let status = tokio::select! {
                s = child.wait() => s,
                // A dropped sender means "no kill", not a kill.
                _ = async { if krx.await.is_err() { std::future::pending::<()>().await } } => {
                    // SAFETY: plain signal to our own, not yet reaped, child.
                    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
                    match tokio::time::timeout(grace, child.wait()).await {
                        Ok(s) => s,
                        Err(_) => match child.kill().await {
                            Ok(()) => child.wait().await,
                            Err(e) => Err(e),
                        },
                    }
                }
            };
            kills.lock().unwrap().remove(&id);
            let code = status.ok().and_then(|s| s.code());
            eprintln!("rapp-daemon hand: exited {id} code {code:?}");
            let _ = conn
                .send(&encode_line(&json!({"exited": id, "code": code})), &[])
                .await;
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o(uid: u32) -> Owner {
        Owner {
            uid,
            name: "x".into(),
        }
    }

    #[cfg(unix)]
    #[test]
    fn hand_log_appends_0644() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(HAND_LOG);
        open_hand_log(d.path())
            .unwrap()
            .write_all(b"one\n")
            .unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o644
        );
        open_hand_log(d.path())
            .unwrap()
            .write_all(b"two\n")
            .unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "one\ntwo\n");
    }

    #[cfg(unix)]
    #[test]
    fn hand_log_refuses_a_symlink() {
        let d = tempfile::tempdir().unwrap();
        let target = d.path().join("elsewhere");
        std::fs::write(&target, "keep").unwrap();
        std::os::unix::fs::symlink(&target, d.path().join(HAND_LOG)).unwrap();
        assert!(open_hand_log(d.path()).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn hand_log_over_the_cap_is_rotated() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(HAND_LOG);
        std::fs::write(d.path().join("hand.log.1"), "older").unwrap();
        std::fs::File::create(&p).unwrap().set_len(5 * 1024 * 1024 + 1).unwrap();
        open_hand_log(d.path()).unwrap().write_all(b"fresh\n").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "fresh\n");
        assert_eq!(std::fs::metadata(d.path().join("hand.log.1")).unwrap().len(), 5 * 1024 * 1024 + 1);
    }

    #[cfg(unix)]
    #[test]
    fn hand_log_missing_dir_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(open_hand_log(&d.path().join("none")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn dup_onto_redirects_the_fd() {
        use std::os::fd::AsRawFd;
        let d = tempfile::tempdir().unwrap();
        let log = open_hand_log(d.path()).unwrap();
        // A stand-in for stderr, so the test harness keeps its own.
        let other = std::fs::File::create(d.path().join("other")).unwrap();
        dup_onto(&log, other.as_raw_fd()).unwrap();
        let msg = b"via the fd\n";
        // SAFETY: plain write to an fd we own.
        let n = unsafe { libc::write(other.as_raw_fd(), msg.as_ptr().cast(), msg.len()) };
        assert_eq!(n, msg.len() as isize);
        assert_eq!(
            std::fs::read_to_string(d.path().join(HAND_LOG)).unwrap(),
            "via the fd\n"
        );
        assert_eq!(std::fs::read_to_string(d.path().join("other")).unwrap(), "");
    }

    #[cfg(unix)]
    #[test]
    fn service_log_made_under_the_home_0600_appending() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        open_service_log(home.path())
            .unwrap()
            .write_all(b"one\n")
            .unwrap();
        open_service_log(home.path())
            .unwrap()
            .write_all(b"two\n")
            .unwrap();
        let path = home.path().join(SERVICE_LOG_DIR).join(SERVICE_LOG);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn service_log_refuses_a_symlink() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join(SERVICE_LOG_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let target = home.path().join("elsewhere");
        std::fs::write(&target, "keep").unwrap();
        std::os::unix::fs::symlink(&target, dir.join(SERVICE_LOG)).unwrap();
        assert!(open_service_log(home.path()).is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep");
    }

    #[cfg(unix)]
    #[test]
    fn home_of_current_uid_is_a_dir() {
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        assert!(home_of(uid).unwrap().is_dir());
        assert!(home_of(u32::MAX - 7).is_none());
    }

    #[test]
    fn role_table() {
        assert_eq!(role(0, Some(&o(501)), false), Role::Hand);
        assert_eq!(role(0, None, false), Role::Hand);
        assert_eq!(role(501, Some(&o(501)), false), Role::Service);
        assert_eq!(role(502, Some(&o(501)), false), Role::Other);
        assert_eq!(role(501, None, false), Role::Other);
        // --hand-only: a hand in every session but the owner's
        assert_eq!(role(0, Some(&o(501)), true), Role::Hand);
        assert_eq!(role(501, Some(&o(501)), true), Role::Other);
        assert_eq!(role(502, Some(&o(501)), true), Role::Hand);
        assert_eq!(role(502, None, true), Role::Hand);
        for system in [1, 88, 200, 500] {
            assert_eq!(role(system, Some(&o(501)), true), Role::Other, "{system}");
            assert_eq!(role(system, None, true), Role::Other, "{system}");
        }
    }

    #[test]
    fn hand_log_dir_by_uid() {
        let home = |uid: u32| (uid == 502).then(|| std::path::PathBuf::from("/Users/x"));
        assert_eq!(
            hand_log_dir(0, home),
            Some(std::path::PathBuf::from(crate::paths::LOG_DIR))
        );
        assert_eq!(
            hand_log_dir(502, home),
            Some(std::path::PathBuf::from("/Users/x/Library/Logs/rapp"))
        );
        assert_eq!(hand_log_dir(503, home), None);
    }
}
