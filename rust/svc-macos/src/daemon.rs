//! The root daemon (`rapp-daemon daemon`): watches the owner and the console, supervises the
//! `rapp-service --prelogin` child, and serves the local socket (design §5, §6).

mod hand;
mod log;
mod watch;

pub use crate::console::{MacSystem, System};

use crate::auth::{allowed, AuthCtx, SpawnAuth};
use crate::owner::Owner;
use crate::paths;
use crate::peer::peer_of;
use crate::proto::{decode_line, encode_line, Request, Response};
use hand::{HandSlot, SpawnEntry};
use log::Log;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::Notify;
use watch::Sup;

/// The first line of every connection must arrive within this long and fit in this many bytes.
const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_LINE: usize = 64 * 1024;

pub struct DaemonOpts {
    pub sock: PathBuf,
    pub owner_file: PathBuf,
    pub service_exe: PathBuf,
    pub log_dir: PathBuf,
    /// How often the owner / console state is re-read (production 1 s).
    pub poll: Duration,
    /// After the owner's service disconnects, prelogin waits this long (production 10 s).
    pub grace: Duration,
    pub sys: Arc<dyn System>,
    /// The uid allowed to `register-hand` (production 0).
    pub root_uid: u32,
    /// Who may `spawn-host` (production: the live prelogin child's pid).
    pub spawn_auth: SpawnAuth,
    /// First prelogin restart delay (production 1 s).
    pub backoff_first: Duration,
    /// SIGTERM → SIGKILL when stopping prelogin (production 2 s).
    pub stop_grace: Duration,
    /// How long the hand gets to answer a `spawn` (production 10 s).
    pub spawn_reply_timeout: Duration,
}

impl DaemonOpts {
    pub fn production() -> DaemonOpts {
        DaemonOpts {
            sock: paths::sock_path(),
            owner_file: PathBuf::from(paths::OWNER_FILE),
            service_exe: Path::new(paths::APP).join("Contents/MacOS/rapp-service"),
            log_dir: PathBuf::from(paths::LOG_DIR),
            poll: Duration::from_secs(1),
            grace: paths::HANDOFF_GRACE,
            sys: Arc::new(MacSystem),
            root_uid: 0,
            spawn_auth: SpawnAuth::PreloginPid,
            backoff_first: paths::BACKOFF_FIRST,
            stop_grace: Duration::from_secs(2),
            spawn_reply_timeout: hand::SPAWN_REPLY_TIMEOUT,
        }
    }
}

/// Everything connection handlers read; short critical sections only (never held across await).
#[derive(Default)]
struct State {
    owner: Option<Owner>,
    data_root: Option<PathBuf>,
    data_readable: bool,
    /// (pid, occupied) of the live prelogin child.
    prelogin: Option<(i32, bool)>,
    hello_conns: usize,
    last_disconnect: Option<Instant>,
    hand: Option<HandSlot>,
    next_hand_gen: u64,
    spawns: HashMap<u64, SpawnEntry>,
    next_spawn: u64,
}

struct Shared {
    opts: DaemonOpts,
    st: Mutex<State>,
    sup: tokio::sync::Mutex<Sup>,
    wake: Arc<Notify>,
    log: Log,
}

impl Shared {
    fn st(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn auth_ctx(&self) -> AuthCtx {
        let st = self.st();
        AuthCtx {
            owner_uid: st.owner.as_ref().map(|o| o.uid),
            prelogin_pid: st.prelogin.map(|p| p.0),
            root_uid: self.opts.root_uid,
            spawn: self.opts.spawn_auth,
        }
    }
}

/// Run until SIGTERM or SIGINT, then stop the prelogin child and return `Ok`.
pub async fn run(opts: DaemonOpts) -> anyhow::Result<()> {
    use tokio::signal::unix::{signal, SignalKind};
    // Install the handlers before anything else so an early SIGTERM is not fatal.
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    run_until(opts, async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    })
    .await
}

/// Run until `shutdown` completes; then stop (and reap) the prelogin child and remove the socket.
pub async fn run_until(
    opts: DaemonOpts,
    shutdown: impl std::future::Future<Output = ()>,
) -> anyhow::Result<()> {
    let log = Log::new(&opts.log_dir);
    log.line(&format!(
        "rapp-daemon {} starting, socket {}",
        env!("CARGO_PKG_VERSION"),
        opts.sock.display()
    ));
    let listener = match bind(&opts.sock) {
        Ok(l) => l,
        Err(e) => {
            log.line(&format!("bind {} failed: {e:#}", opts.sock.display()));
            return Err(e);
        }
    };
    let sh = Arc::new(Shared {
        sup: tokio::sync::Mutex::new(Sup::new(opts.backoff_first)),
        opts,
        st: Mutex::new(State {
            next_spawn: 1,
            ..State::default()
        }),
        wake: Arc::new(Notify::new()),
        log,
    });
    let serving = async {
        // Know the owner before answering anyone: auth reads it. Clients wait in the backlog.
        let first = watch::tick(&sh).await;
        tokio::select! {
            () = watch::main_loop(sh.clone(), first) => Ok(()),
            r = accept_loop(sh.clone(), listener) => r,
        }
    };
    let r = tokio::select! {
        r = serving => r,
        () = shutdown => {
            sh.log.line("shutting down");
            Ok(())
        }
    };
    watch::stop_for_shutdown(&sh).await;
    let _ = std::fs::remove_file(&sh.opts.sock);
    sh.log.line("stopped");
    r
}

fn bind(sock: &Path) -> anyhow::Result<UnixListener> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(dir) = sock.parent() {
        std::fs::create_dir_all(dir)?;
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } == 0 {
            std::os::unix::fs::chown(dir, Some(0), Some(0))?;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    if let Ok(m) = std::fs::symlink_metadata(sock) {
        if !m.is_dir() {
            std::fs::remove_file(sock)?;
        }
    }
    let l = UnixListener::bind(sock)?;
    std::fs::set_permissions(sock, std::fs::Permissions::from_mode(0o666))?;
    Ok(l)
}

async fn accept_loop(sh: Arc<Shared>, listener: UnixListener) -> anyhow::Result<()> {
    loop {
        match listener.accept().await {
            Ok((s, _)) => {
                tokio::spawn(serve(sh.clone(), s));
            }
            Err(e) => {
                sh.log.line(&format!("accept failed: {e}"));
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Socket
// ---------------------------------------------------------------------------------------------

fn cmd_name(r: &Request) -> &'static str {
    match r {
        Request::Status => "status",
        Request::Hello => "hello",
        Request::RegisterHand => "register-hand",
        Request::SpawnHost { .. } => "spawn-host",
        Request::FetchUpdate { .. } => "fetch-update",
        Request::ApplyUpdate { .. } => "apply-update",
        Request::Rollback => "rollback",
        Request::SetOwner { .. } => "set-owner",
    }
}

async fn write_line<T: serde::Serialize>(s: &mut UnixStream, v: &T) -> std::io::Result<()> {
    s.write_all(encode_line(v).as_bytes()).await
}

/// The first line, plus any bytes that came after it. Plain `read`: never `recv_fds` before auth.
async fn first_line(s: &mut UnixStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let read = async {
        let mut chunk = [0u8; 1024];
        loop {
            if let Some(nl) = buf.iter().position(|b| *b == b'\n') {
                let rest = buf.split_off(nl + 1);
                return String::from_utf8(std::mem::take(&mut buf))
                    .ok()
                    .map(|l| (l, rest));
            }
            if buf.len() > MAX_LINE {
                return None;
            }
            match s.read(&mut chunk).await {
                Ok(0) | Err(_) => return None,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
    };
    tokio::time::timeout(FIRST_LINE_TIMEOUT, read)
        .await
        .ok()
        .flatten()
}

/// Wait until the peer closes (or errors); anything it sends meanwhile is discarded.
async fn until_closed(s: &mut UnixStream) {
    let mut buf = [0u8; 256];
    while let Ok(n) = s.read(&mut buf).await {
        if n == 0 {
            break;
        }
    }
}

async fn serve(sh: Arc<Shared>, mut s: UnixStream) {
    let peer = match peer_of(s.as_raw_fd()) {
        Ok(p) => p,
        Err(e) => {
            sh.log.line(&format!("peer lookup failed: {e}"));
            return;
        }
    };
    let Some((line, rest)) = first_line(&mut s).await else {
        return;
    };
    let req: Request = match decode_line(&line) {
        Ok(r) => r,
        Err(_) => {
            sh.log.line(&format!(
                "bad request from uid {} pid {}",
                peer.uid, peer.pid
            ));
            let _ = write_line(&mut s, &Response::err("bad request")).await;
            return;
        }
    };
    let cmd = cmd_name(&req);
    if let Err(why) = allowed(&req, peer, &sh.auth_ctx()) {
        sh.log.line(&format!(
            "denied {cmd} from uid {} pid {}: {why}",
            peer.uid, peer.pid
        ));
        let _ = write_line(&mut s, &Response::err(why)).await;
        return;
    }
    if !matches!(req, Request::Status) {
        sh.log
            .line(&format!("{cmd} from uid {} pid {}", peer.uid, peer.pid));
    }
    match req {
        Request::Status => {
            let _ = write_line(&mut s, &status(&sh)).await;
        }
        Request::Hello => hello(&sh, s).await,
        Request::RegisterHand => hand::serve_hand(sh, s, rest).await,
        Request::SpawnHost { args } => hand::serve_spawn(sh, s, args).await,
        Request::FetchUpdate { .. }
        | Request::ApplyUpdate { .. }
        | Request::Rollback
        | Request::SetOwner { .. } => {
            let _ = write_line(&mut s, &Response::err("not supported yet")).await;
        }
    }
}

fn status(sh: &Shared) -> Response {
    let st = sh.st();
    let owner = st
        .owner
        .as_ref()
        .map_or(Value::Null, |o| json!({"uid": o.uid, "name": o.name}));
    let data_root = st.data_root.as_ref().map_or(Value::Null, |r| {
        Value::from(r.to_string_lossy().into_owned())
    });
    let (running, pid, occupied) = match st.prelogin {
        Some((pid, occ)) => (true, Value::from(pid), occ),
        None => (false, Value::Null, false),
    };
    Response::ok()
        .with("version", Value::from(env!("CARGO_PKG_VERSION")))
        .with("owner", owner)
        .with("data_root", data_root)
        .with("data_readable", Value::from(st.data_readable))
        .with(
            "prelogin",
            json!({"running": running, "pid": pid, "occupied": occupied}),
        )
        .with("hand", Value::from(st.hand.is_some()))
        .with("owner_online", Value::from(st.hello_conns > 0))
}

/// Marks the owner's service offline (with a fresh grace) when its hello connection ends.
struct HelloGuard<'a>(&'a Shared);

impl Drop for HelloGuard<'_> {
    fn drop(&mut self) {
        {
            let mut st = self.0.st();
            st.hello_conns -= 1;
            if st.hello_conns == 0 {
                st.last_disconnect = Some(Instant::now());
            }
        }
        self.0.log.line("owner service disconnected");
        self.0.wake.notify_one();
    }
}

/// §5.3 handoff: owner online → prelogin stopped and reaped → `ok`; hold until the service leaves.
async fn hello(sh: &Shared, mut s: UnixStream) {
    sh.st().hello_conns += 1;
    let _guard = HelloGuard(sh);
    watch::stop_for_owner(sh).await;
    if write_line(&mut s, &Response::ok()).await.is_err() {
        return;
    }
    until_closed(&mut s).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_names_match_the_wire() {
        for r in [
            Request::Status,
            Request::Hello,
            Request::RegisterHand,
            Request::SpawnHost { args: vec![] },
            Request::FetchUpdate {
                version: "1".into(),
            },
            Request::ApplyUpdate {
                version: "1".into(),
            },
            Request::Rollback,
            Request::SetOwner { name: "a".into() },
        ] {
            let v: Value = serde_json::to_value(&r).unwrap();
            assert_eq!(v["cmd"], cmd_name(&r));
        }
    }
}
