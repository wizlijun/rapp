//! Pre-login desktop-only mode (`rapp-service --prelogin [--occupied]`, Plan F Task 7; macOS
//! system mode, design §5.6).
//!
//! Runs as SYSTEM (Windows) or root (macOS, started by `rapp-daemon`) before anyone logs in:
//! strictly read-only on the owner's data root (`service.json` and the device identity never
//! through a symlink on unix),
//! ignores `RAPP_BIN_DIR` and config paths, disables IPC/sync/autolock/outbox/term/ports/updates,
//! and serves only desktop sessions (or reports `"other user"` when occupied).

use std::pin::Pin;
use std::sync::Arc;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::config::Config;

pub const REASON_OCCUPIED: &str = "other user";

/// Pre-login runtime policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prelogin {
    pub occupied: bool,
}

impl Prelogin {
    /// Fixed capabilities advertised in `list_apps` while in prelogin mode.
    pub fn capabilities(self) -> Value {
        if self.occupied {
            json!({
                "graphical": false,
                "desktop": false,
                "applications": false,
                "terminal": false,
                "ports": false,
            })
        } else {
            json!({
                "graphical": true,
                "desktop": true,
                "applications": false,
                "terminal": false,
                "ports": false,
            })
        }
    }

    /// Fixed `permissions` object when another user occupies the physical console (spec §7.2).
    pub fn occupied_permissions() -> Value {
        json!({
            "screen_recording": false,
            "accessibility": true,
            // A "fixed-reason host" tag, not the OS: macOS prelogin answers with it too, so the
            // GUI shows `error` instead of the macOS permission steps.
            "platform": "windows",
            "applications": false,
            "error": REASON_OCCUPIED,
        })
    }

    /// Checks whether `app` may be opened in this prelogin state.
    pub fn allows_app(self, app: &str) -> Result<(), &'static str> {
        if self.occupied {
            return Err(REASON_OCCUPIED);
        }
        if app == "desktop:" || app.starts_with("desktop:") {
            Ok(())
        } else {
            Err("prelogin only supports desktop sessions")
        }
    }
}

/// Returns a sanitized view of `full` containing ONLY relay, device identity, and peer port.
/// Clears every optional setting that controls updates, autolock, IPC, or logging behavior so
/// a SYSTEM prelogin process never trusts runnable/writable paths from the owner's data root.
///
/// Exhaustively destructures `Config` so adding any new field requires an explicit decision here.
pub fn allowed_config(full: &Config) -> Config {
    let Config {
        id,
        name,
        password,
        port,
        ipc_port: _,
        update_url: _,
        auto_update: _,
        check_updates: _,
        auto_lock: _,
        no_lock: _,
        relay,
        key,
        forward_log: _,
        legacy_dropped: _,
        name_defaulted: _,
    } = full;
    Config {
        id: id.clone(),
        name: name.clone(),
        password: password.clone(),
        port: *port,
        ipc_port: None,
        update_url: None,
        auto_update: None,
        check_updates: None,
        auto_lock: None,
        no_lock: None,
        relay: relay.clone(),
        key: key.clone(),
        forward_log: None,
        legacy_dropped: false,
        name_defaulted: false,
    }
}

/// A `rapp-host` process obtained through `spawn-host` (or an injectable fake in tests).
pub struct SpawnedHost {
    pub stdin: Pin<Box<dyn AsyncWrite + Send>>,
    pub stdout: Pin<Box<dyn AsyncRead + Send>>,
    pub stderr: Pin<Box<dyn AsyncRead + Send>>,
    /// Waits for exit (with 2 s grace termination on drop/stop); returns exit code if known.
    pub wait: Pin<Box<dyn std::future::Future<Output = Option<i32>> + Send>>,
}

/// Strategy for spawning console `rapp-host` workers in `--prelogin` mode: `SvcHostSpawner`
/// (Windows), `DaemonHostSpawner` (macOS), or a fake in tests.
pub trait HostSpawner: Send + Sync {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost>;
}

pub type SharedHostSpawner = Arc<dyn HostSpawner>;

/// Calls `spawner.spawn` on a blocking thread: the macOS one waits on the daemon socket and the
/// Windows one on a named pipe, so neither may hold up a runtime worker. Blocking threads still
/// carry the runtime handle, which both use to set up their async pipes.
pub(crate) async fn spawn_host(spawner: &SharedHostSpawner, args: Vec<String>) -> Result<SpawnedHost> {
    let spawner = spawner.clone();
    tokio::task::spawn_blocking(move || spawner.spawn(&args))
        .await
        .map_err(|e| anyhow::anyhow!("spawn-host task: {e}"))?
}

/// Windows production spawner using `rapp-svc` `Request::SpawnHost` over `\\.\pipe\rapp-svc`.
#[cfg(windows)]
pub struct SvcHostSpawner;

#[cfg(windows)]
impl HostSpawner for SvcHostSpawner {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost> {
        use anyhow::{anyhow, bail};
        use rapp_svc_windows::client;
        use rapp_svc_windows::proto::Request;
        use std::os::windows::io::FromRawHandle;
        use std::time::Duration;
        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, TerminateProcess, WaitForSingleObject,
        };

        let resp = client::request(
            r"\\.\pipe\rapp-svc",
            &Request::SpawnHost { args: args.to_vec() },
            Duration::from_secs(10),
        )
        .map_err(|e| anyhow!("spawn-host rpc: {e}"))?;
        if !resp.ok {
            bail!("{}", resp.error.unwrap_or_else(|| "spawn-host refused".into()));
        }
        let sp = resp.spawned.ok_or_else(|| anyhow!("spawn-host missing handles"))?;

        struct OwnedProc(HANDLE);
        // SAFETY: Win32 process handle is thread-safe for wait/terminate and closed once on final Drop.
        unsafe impl Send for OwnedProc {}
        unsafe impl Sync for OwnedProc {}
        impl Drop for OwnedProc {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe {
                        CloseHandle(self.0);
                    }
                }
            }
        }

        // SAFETY: `rapp-svc` duplicated these handles directly into our process.
        let stdin_file = unsafe { std::fs::File::from_raw_handle(sp.stdin as *mut _) };
        let stdout_file = unsafe { std::fs::File::from_raw_handle(sp.stdout as *mut _) };
        let stderr_file = unsafe { std::fs::File::from_raw_handle(sp.stderr as *mut _) };
        let proc_arc = Arc::new(OwnedProc(sp.process as HANDLE));
        let proc_for_stdin = proc_arc.clone();

        // Bridge blocking anonymous pipe handles to async tokio duplex streams so
        // closing stdin cleanly drops the OS write end and triggers EOF on the child.
        let (stdin_tx, mut stdin_rx) = tokio::io::duplex(16 * 1024);
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = [0u8; 4096];
            let mut file = Some(stdin_file);
            loop {
                match stdin_rx.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let chunk = buf[..n].to_vec();
                        let Some(mut f) = file.take() else { break };
                        let res = tokio::task::spawn_blocking(move || {
                            use std::io::Write;
                            let ok = f.write_all(&chunk).is_ok();
                            (f, ok)
                        })
                        .await;
                        match res {
                            Ok((f, true)) => file = Some(f),
                            _ => break,
                        }
                    }
                }
            }
            drop(file);
            // Dropping `file` closes the write end of stdin -> child sees EOF.
            // Give child 2 s to exit cleanly, then TerminateProcess (Plan F Task 7).
            let _ = tokio::task::spawn_blocking(move || unsafe {
                if WaitForSingleObject(proc_for_stdin.0, 2_000) != WAIT_OBJECT_0 {
                    TerminateProcess(proc_for_stdin.0, 1);
                }
            })
            .await;
        });

        let (mut stdout_wr, stdout_rd) = tokio::io::duplex(64 * 1024);
        let rt_handle = tokio::runtime::Handle::current();
        let rt_out = rt_handle.clone();
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut file = stdout_file;
            let mut buf = [0u8; 4096];
            loop {
                match file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = buf[..n].to_vec();
                        let ok = rt_out.block_on(async {
                            use tokio::io::AsyncWriteExt;
                            stdout_wr.write_all(&data).await.is_ok()
                        });
                        if !ok {
                            break;
                        }
                    }
                }
            }
        });

        let (mut stderr_wr, stderr_rd) = tokio::io::duplex(16 * 1024);
        let rt_err = rt_handle;
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut file = stderr_file;
            let mut buf = [0u8; 4096];
            loop {
                match file.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = buf[..n].to_vec();
                        let ok = rt_err.block_on(async {
                            use tokio::io::AsyncWriteExt;
                            stderr_wr.write_all(&data).await.is_ok()
                        });
                        if !ok {
                            break;
                        }
                    }
                }
            }
        });

        let wait = Box::pin(async move {
            tokio::task::spawn_blocking(move || unsafe {
                WaitForSingleObject(proc_arc.0, u32::MAX);
                let mut c = 0u32;
                let ok = GetExitCodeProcess(proc_arc.0, &mut c) != 0;
                ok.then_some(c as i32)
            })
            .await
            .ok()
            .flatten()
        });

        Ok(SpawnedHost {
            stdin: Box::pin(stdin_tx),
            stdout: Box::pin(stdout_rd),
            stderr: Box::pin(stderr_rd),
            wait,
        })
    }
}

/// macOS production spawner: `spawn-host` over `rapp-daemon`'s socket (design §5.4). The daemon
/// hands the request to the login window's agent, which starts `rapp-host` there and passes its
/// stdin/stdout/stderr pipes back with the reply line. One connection per host: the daemon sends
/// `{"exited":id,"code":…}` on it when the host ends, and closing it (dropping `wait`) makes the
/// daemon kill the host.
#[cfg(target_os = "macos")]
pub struct DaemonHostSpawner {
    sock: std::path::PathBuf,
    /// `spawn-screen-host` for this session (0: the login window) instead of `spawn-host`.
    screen: Option<u32>,
    /// `spawn-screen-host`'s `env` for the host (its token), kept off its command line.
    env: Vec<(String, String)>,
}

#[cfg(target_os = "macos")]
impl DaemonHostSpawner {
    /// The daemon's socket (`RAPP_DAEMON_SOCK`, else `/var/run/rapp/daemon.sock`).
    pub fn new() -> Self {
        Self::at(rapp_svc_macos::paths::sock_path())
    }

    /// A spawner talking to the socket at `sock` (tests).
    pub fn at(sock: impl Into<std::path::PathBuf>) -> Self {
        DaemonHostSpawner { sock: sock.into(), screen: None, env: Vec::new() }
    }

    /// The owner's service asking the screen-only daemon (`SCREEN_SOCK`, or `RAPP_SCREEN_SOCK`) for a capture-only host in
    /// session `uid` while it is on the screen (follow-the-screen).
    pub fn screen(uid: u32) -> Self {
        Self::at(rapp_svc_macos::paths::screen_sock_path()).for_screen(uid)
    }

    /// This spawner, asking with `spawn-screen-host` for session `uid`.
    pub fn for_screen(mut self, uid: u32) -> Self {
        self.screen = Some(uid);
        self
    }

    /// This spawner, giving the screen host `env` (`spawn-screen-host` only; none: the line has no `env`).
    pub fn with_env(mut self, env: Vec<(String, String)>) -> Self {
        self.env = env;
        self
    }

    /// The request line. `spawn-screen-host` is written here, not by `Request`, so its `env` goes only when there is
    /// one: a daemon that predates it then refuses it by name (`unknown field`), and the caller asks again without.
    fn request_line(&self, args: &[String]) -> String {
        use rapp_svc_macos::proto::{encode_line, Request};
        let Some(uid) = self.screen else {
            return encode_line(&Request::SpawnHost { args: args.to_vec() });
        };
        let mut line = format!(r#"{{"cmd":"spawn-screen-host","uid":{uid},"args":{}"#, json!(args));
        if !self.env.is_empty() {
            let env: serde_json::Map<String, Value> = self.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
            line.push_str(&format!(r#","env":{}"#, Value::Object(env)));
        }
        line.push_str("}
");
        line
    }
}

#[cfg(target_os = "macos")]
impl Default for DaemonHostSpawner {
    fn default() -> Self {
        Self::new()
    }
}

/// How long the spawn reply may take; the daemon gives up on the login window after 10 s.
#[cfg(target_os = "macos")]
const SPAWN_REPLY_WAIT: std::time::Duration = std::time::Duration::from_secs(15);
#[cfg(target_os = "macos")]
const SPAWN_LINE_MAX: usize = 64 * 1024;

#[cfg(target_os = "macos")]
impl HostSpawner for DaemonHostSpawner {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost> {
        use anyhow::{anyhow, bail, Context};
        use rapp_svc_macos::fdpass::recv_fds;
        use rapp_svc_macos::proto::{decode_line, Response};
        use std::io::Write;
        use std::os::fd::AsRawFd;
        use std::os::unix::net::UnixStream;
        use tokio::net::unix::pipe;

        let what = if self.screen.is_some() { "spawn-screen-host" } else { "spawn-host" };
        // A local connect does not wait: with no listener, or a full backlog, it fails at once.
        let mut s = UnixStream::connect(&self.sock)
            .with_context(|| format!("{what}: connect {}", self.sock.display()))?;
        s.set_read_timeout(Some(SPAWN_REPLY_WAIT))?;
        s.set_write_timeout(Some(std::time::Duration::from_secs(2)))?;
        s.write_all(self.request_line(args).as_bytes()).with_context(|| format!("{what}: send"))?;

        // The fds come with the reply line's bytes, so read with recvmsg until the line is whole.
        let mut got: Vec<u8> = Vec::new();
        let mut fds = Vec::new();
        let mut buf = [0u8; 4096];
        let nl = loop {
            if let Some(i) = got.iter().position(|&b| b == b'\n') {
                break i;
            }
            if got.len() > SPAWN_LINE_MAX {
                bail!("{what}: reply too long");
            }
            let (n, more) = recv_fds(s.as_raw_fd(), &mut buf, 3 - fds.len().min(3)).map_err(|e| {
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) {
                    anyhow!("{what}: rapp-daemon did not answer within {SPAWN_REPLY_WAIT:?}")
                } else {
                    anyhow!("{what}: read reply: {e}")
                }
            })?;
            fds.extend(more);
            if n == 0 {
                bail!("{what}: rapp-daemon closed the connection");
            }
            got.extend_from_slice(&buf[..n]);
        };
        let rest = got.split_off(nl + 1);
        let line = String::from_utf8_lossy(&got).into_owned();
        let resp: Response = decode_line(&line).map_err(|_| anyhow!("{what}: bad reply: {}", line.trim_end()))?;
        if !resp.ok {
            bail!("{}", resp.error.unwrap_or_else(|| format!("{what} refused")));
        }
        let id = resp.extra.get("id").and_then(|v| v.as_u64()).ok_or_else(|| anyhow!("{what}: reply without id"))?;
        let Ok([stdin, stdout, stderr]) = <[std::os::fd::OwnedFd; 3]>::try_from(fds) else {
            bail!("{what}: expected 3 pipes with the reply");
        };
        let stdin = pipe::Sender::from_owned_fd(stdin).with_context(|| format!("{what}: stdin pipe"))?;
        let stdout = pipe::Receiver::from_owned_fd(stdout).with_context(|| format!("{what}: stdout pipe"))?;
        let stderr = pipe::Receiver::from_owned_fd(stderr).with_context(|| format!("{what}: stderr pipe"))?;

        // No SO_RCVTIMEO reset: it means nothing once nonblocking, and macOS refuses setsockopt
        // (EINVAL) after the daemon has already closed, e.g. a host that exited at once.
        s.set_nonblocking(true)?;
        let conn = tokio::net::UnixStream::from_std(s)?;
        Ok(SpawnedHost {
            stdin: Box::pin(stdin),
            stdout: Box::pin(stdout),
            stderr: Box::pin(stderr),
            wait: Box::pin(wait_exited(conn, rest, id)),
        })
    }
}

/// Reads `conn` until `{"exited":id,"code":…}` and returns that code; EOF or a read error means
/// the exit code is unknown. Dropping the future closes `conn`, which makes the daemon kill the host.
#[cfg(target_os = "macos")]
async fn wait_exited(mut conn: tokio::net::UnixStream, mut got: Vec<u8>, id: u64) -> Option<i32> {
    use tokio::io::AsyncReadExt;
    let mut buf = [0u8; 1024];
    loop {
        while let Some(i) = got.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = got.drain(..=i).collect();
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                if v["exited"].as_u64() == Some(id) {
                    return v["code"].as_i64().and_then(|c| i32::try_from(c).ok());
                }
            }
        }
        if got.len() > SPAWN_LINE_MAX {
            return None;
        }
        match conn.read(&mut buf).await {
            Ok(0) | Err(_) => return None,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
}

/// `<home>/device.{crt,key}`, strictly read-only and never through a symlink (macOS design §5.6:
/// prelogin runs as root over a data root the owner can write).
pub fn load_identity(home: &std::path::Path) -> Result<rapp_wire::Identity> {
    use anyhow::Context;
    let read = |name: &str| {
        let p = home.join(name);
        rapp_net::config::read_nofollow(&p).with_context(|| format!("read {} (symlinks are not followed)", p.display()))
    };
    let (crt, key) = (read("device.crt")?, read("device.key")?);
    rapp_wire::Identity::from_parts(crt, key).with_context(|| format!("load {}", home.join("device.crt").display()))
}

/// The owner's data root (`home`'s parent) and `home` (its `local/`) must be real directories,
/// and no directory above them may be a symlink that root does not own: the root-run prelogin
/// instance treats any of these as an unreadable data root.
#[cfg(unix)]
pub fn check_no_symlinks(home: &std::path::Path) -> Result<()> {
    use anyhow::{anyhow, bail};
    use std::os::unix::fs::MetadataExt;
    // home (`local/`), the data root, then every directory above it. Prelogin reads only files
    // directly in `local/`. Above the root, a symlink root owns is part of the system layout
    // (`/var` → `/private/var`); any other one could have been planted by the owner.
    let dirs = home.ancestors().filter(|p| !p.as_os_str().is_empty());
    for (i, dir) in dirs.enumerate() {
        let m = std::fs::symlink_metadata(dir).map_err(|e| anyhow!("stat {}: {e}", dir.display()))?;
        if m.file_type().is_symlink() && (i < 2 || m.uid() != 0) {
            bail!("data root unreadable: {} is a symlink", dir.display());
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn prelogin_reads_do_not_follow_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("local");
        std::fs::create_dir(&home).unwrap();
        let elsewhere = d.path().join("elsewhere.json");
        std::fs::write(&elsewhere, r#"{"name":"from-the-link-target","password":"p"}"#).unwrap();
        std::os::unix::fs::symlink(&elsewhere, home.join("service.json")).unwrap();
        assert!(Config::load_readonly(&home).is_err(), "followed the symlink");
        // A plain file still reads.
        std::fs::remove_file(home.join("service.json")).unwrap();
        std::fs::copy(&elsewhere, home.join("service.json")).unwrap();
        assert_eq!(Config::load_readonly(&home).unwrap().name, "from-the-link-target");
        // Missing is still "not set yet".
        std::fs::remove_file(home.join("service.json")).unwrap();
        assert_eq!(Config::load_readonly(&home).unwrap().name, "");
    }

    #[test]
    fn prelogin_identity_does_not_follow_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real");
        let home = d.path().join("local");
        std::fs::create_dir_all(&home).unwrap();
        rapp_wire::Identity::load_or_create(&real, "device").unwrap();
        for f in ["device.key", "device.crt"] {
            std::fs::copy(real.join(f), home.join(f)).unwrap();
        }
        assert!(load_identity(&home).is_ok());
        std::fs::remove_file(home.join("device.key")).unwrap();
        std::os::unix::fs::symlink(real.join("device.key"), home.join("device.key")).unwrap();
        assert!(load_identity(&home).is_err(), "followed the symlink");
    }

    #[cfg(target_os = "macos")]
    mod daemon_spawner {
        use super::super::*;
        use rapp_svc_macos::fdpass::send_fds;
        use std::io::{BufRead, Write};
        use std::os::fd::{AsRawFd, FromRawFd};
        use std::os::unix::net::UnixListener;
        use std::time::Duration;
        use tokio::io::AsyncReadExt;

        fn pipe() -> (std::fs::File, std::fs::File) {
            let mut fds = [0; 2];
            // SAFETY: fds has room for two ints.
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            // SAFETY: pipe just returned these two fresh fds, owned by us.
            unsafe { (std::fs::File::from_raw_fd(fds[0]), std::fs::File::from_raw_fd(fds[1])) }
        }

        /// A fake daemon: one connection, `reply` decides what it does after reading the request.
        fn fake_daemon(
            sock: &std::path::Path,
            reply: impl FnOnce(std::os::unix::net::UnixStream, String) + Send + 'static,
        ) -> std::thread::JoinHandle<()> {
            let l = UnixListener::bind(sock).unwrap();
            std::thread::spawn(move || {
                let (s, _) = l.accept().unwrap();
                let mut line = String::new();
                std::io::BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
                reply(s, line);
            })
        }

        #[tokio::test]
        async fn daemon_host_spawner_roundtrip() {
            let d = tempfile::tempdir().unwrap();
            let sock = d.path().join("d.sock");
            let daemon = fake_daemon(&sock, |mut s, line| {
                assert_eq!(line, "{\"cmd\":\"spawn-host\",\"args\":[\"serve\",\"--json\"]}\n");
                let (in_r, in_w) = pipe();
                let (out_r, mut out_w) = pipe();
                let (err_r, err_w) = pipe();
                send_fds(
                    s.as_raw_fd(),
                    b"{\"ok\":true,\"id\":1,\"pid\":4242}\n",
                    &[in_w.as_raw_fd(), out_r.as_raw_fd(), err_r.as_raw_fd()],
                )
                .unwrap();
                drop((in_w, out_r, err_r, err_w));
                out_w.write_all(b"listening\n").unwrap();
                drop(out_w);
                std::thread::sleep(Duration::from_millis(50));
                s.write_all(b"{\"exited\":1,\"code\":3}\n").unwrap();
                drop(in_r);
            });
            let host = DaemonHostSpawner::at(&sock)
                .spawn(&["serve".to_string(), "--json".to_string()])
                .unwrap();
            let SpawnedHost { stdin, mut stdout, mut stderr, wait } = host;
            let mut out = String::new();
            stdout.read_to_string(&mut out).await.unwrap();
            assert_eq!(out, "listening\n");
            let mut err = String::new();
            stderr.read_to_string(&mut err).await.unwrap();
            assert_eq!(err, "");
            let code = tokio::time::timeout(Duration::from_secs(5), wait).await.unwrap();
            assert_eq!(code, Some(3));
            drop(stdin);
            daemon.join().unwrap();
        }

        /// The owner's service asks the screen-only daemon with `spawn-screen-host` and the session's uid.
        #[tokio::test]
        async fn daemon_screen_spawner_asks_for_the_session() {
            let d = tempfile::tempdir().unwrap();
            let sock = d.path().join("screen.sock");
            let daemon = fake_daemon(&sock, |mut s, line| {
                assert_eq!(line, "{\"cmd\":\"spawn-screen-host\",\"uid\":0,\"args\":[\"serve\",\"--relay-input\"]}\n");
                s.write_all(b"{\"ok\":false,\"error\":\"login window not ready\"}\n").unwrap();
            });
            let args = ["serve".to_string(), "--relay-input".to_string()];
            let e = DaemonHostSpawner::at(&sock).for_screen(0).spawn(&args).err().unwrap();
            // The daemon's own words, nothing added: B shows them.
            assert_eq!(format!("{e:#}"), "login window not ready");
            daemon.join().unwrap();
        }

        /// The screen host's token goes in `env`, never on its command line; `spawn-host` has no `env`.
        #[tokio::test]
        async fn daemon_screen_spawner_sends_env() {
            let d = tempfile::tempdir().unwrap();
            let sock = d.path().join("screen.sock");
            let daemon = fake_daemon(&sock, |mut s, line| {
                let v: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(
                    v,
                    json!({"cmd":"spawn-screen-host","uid":502,"args":["serve","--token-env","RAPP_TOKEN"],"env":{"RAPP_TOKEN":"abc"}})
                );
                s.write_all(b"{\"ok\":false,\"error\":\"bad request: unknown field `env`\"}\n").unwrap();
            });
            let args = ["serve", "--token-env", "RAPP_TOKEN"].map(String::from);
            let env = vec![("RAPP_TOKEN".to_string(), "abc".to_string())];
            let e = DaemonHostSpawner::at(&sock).for_screen(502).with_env(env.clone()).spawn(&args).err().unwrap();
            assert_eq!(format!("{e:#}"), "bad request: unknown field `env`");
            daemon.join().unwrap();
            let plain = DaemonHostSpawner::at(&sock).with_env(env).request_line(&args);
            assert_eq!(plain, "{\"cmd\":\"spawn-host\",\"args\":[\"serve\",\"--token-env\",\"RAPP_TOKEN\"]}\n");
        }

        #[tokio::test]
        async fn daemon_host_spawner_eof_is_unknown_exit() {
            let d = tempfile::tempdir().unwrap();
            let sock = d.path().join("d.sock");
            let daemon = fake_daemon(&sock, |s, _| {
                let (_in_r, in_w) = pipe();
                let (out_r, _out_w) = pipe();
                let (err_r, _err_w) = pipe();
                send_fds(
                    s.as_raw_fd(),
                    b"{\"ok\":true,\"id\":7,\"pid\":1}\n",
                    &[in_w.as_raw_fd(), out_r.as_raw_fd(), err_r.as_raw_fd()],
                )
                .unwrap();
                // Another spawn's exit is not ours; then the daemon goes away.
                (&s).write_all(b"{\"exited\":8,\"code\":0}\n").unwrap();
            });
            let host = DaemonHostSpawner::at(&sock).spawn(&["x".to_string()]).unwrap();
            daemon.join().unwrap();
            let code = tokio::time::timeout(Duration::from_secs(5), host.wait).await.unwrap();
            assert_eq!(code, None);
        }

        #[tokio::test]
        async fn daemon_host_spawner_dropping_closes_the_connection() {
            let d = tempfile::tempdir().unwrap();
            let sock = d.path().join("d.sock");
            let (tx, rx) = std::sync::mpsc::channel();
            let daemon = fake_daemon(&sock, move |s, _| {
                let (_in_r, in_w) = pipe();
                let (out_r, _out_w) = pipe();
                let (err_r, _err_w) = pipe();
                send_fds(
                    s.as_raw_fd(),
                    b"{\"ok\":true,\"id\":2,\"pid\":1}\n",
                    &[in_w.as_raw_fd(), out_r.as_raw_fd(), err_r.as_raw_fd()],
                )
                .unwrap();
                let mut rest = Vec::new();
                use std::io::Read;
                let _ = (&s).read_to_end(&mut rest);
                tx.send(()).unwrap();
            });
            let host = DaemonHostSpawner::at(&sock).spawn(&["x".to_string()]).unwrap();
            drop(host);
            rx.recv_timeout(Duration::from_secs(2)).expect("daemon sees the close");
            daemon.join().unwrap();
        }

        #[tokio::test]
        async fn daemon_host_spawner_errors() {
            let d = tempfile::tempdir().unwrap();
            let none = DaemonHostSpawner::at(d.path().join("none.sock")).spawn(&["x".to_string()]);
            assert!(none.is_err());

            let sock = d.path().join("d.sock");
            let daemon = fake_daemon(&sock, |mut s, _| {
                s.write_all(b"{\"ok\":false,\"error\":\"login window not ready\"}\n").unwrap();
            });
            let e = DaemonHostSpawner::at(&sock).spawn(&["x".to_string()]).err().unwrap();
            assert!(format!("{e:#}").contains("login window not ready"), "{e:#}");
            daemon.join().unwrap();

            // ok without the three fds is an error, not a host with missing pipes.
            let sock2 = d.path().join("d2.sock");
            let daemon = fake_daemon(&sock2, |mut s, _| {
                s.write_all(b"{\"ok\":true,\"id\":1,\"pid\":1}\n").unwrap();
            });
            assert!(DaemonHostSpawner::at(&sock2).spawn(&["x".to_string()]).is_err());
            daemon.join().unwrap();
        }
    }
}
