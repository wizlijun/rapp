//! The root daemon (`rapp-daemon daemon`): watches the owner and the console, supervises the
//! `rapp-service --prelogin` child, and serves the local socket (design §5, §6).
//!
//! `--screen-only` (follow-the-screen spec §5): no prelogin; the hands (one per session, keyed by
//! uid) and `spawn-screen-host` for the owner's service. It owns `/Applications/rapp.app` as root, so
//! it also takes the owner's `fetch-update` / `apply-update` / `rollback` as full system mode does
//! (no hourly no-login check: the owner's service asks).

mod hand;
mod log;
mod watch;

pub use crate::console::{MacSystem, System};

use crate::auth::{allowed, AuthCtx, SpawnAuth};
use crate::owner::Owner;
use crate::paths;
use crate::peer::peer_of;
use crate::proto::{decode_line, encode_line, Request, Response};
use crate::update::{auto_update_on, Checked, Updater};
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

/// The first line of every connection must arrive within this long (production) and fit in this
/// many bytes.
const FIRST_LINE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_LINE: usize = 64 * 1024;
/// Connections that have not sent their first line yet. The socket is 0666: past this many,
/// new ones are closed at once instead of each holding an fd for the first-line timeout.
const MAX_PENDING: usize = 64;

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
    /// The installed app that updates replace (production `/Applications/rapp.app`).
    pub app: PathBuf,
    /// Holds `update-url`, `previous/` and `cache/update/` (production
    /// `/Library/Application Support/rapp`); must be owned by `root_uid` and not group/other
    /// writable, or updates are refused.
    pub support_dir: PathBuf,
    /// Every external program the update runs.
    pub runner: Arc<dyn rapp_update::runner::Runner>,
    /// How often the no-login update check runs (production 1 h).
    pub update_tick: Duration,
    /// How long a new connection may take to send its first line (production 10 s).
    pub first_line_timeout: Duration,
    /// `--screen-only`: never starts prelogin and has no hourly no-login update check; updates
    /// only when the owner's service asks.
    pub screen_only: bool,
    /// Which `hands` slot a `register-hand` fills (production: by the peer's uid).
    pub hand_key: HandKey,
}

/// The `hands` slot of a hand whose peer is `peer_uid`: root's is the login window (0), anyone
/// else's is their own uid.
pub fn hand_slot(peer_uid: u32, root_uid: u32) -> u32 {
    if peer_uid == root_uid {
        hand::LOGIN_WINDOW
    } else {
        peer_uid
    }
}

/// Which `hands` slot a `register-hand` fills.
#[derive(Clone)]
pub enum HandKey {
    /// The peer's uid, with `root_uid` as slot 0, the login window (production).
    PeerUid,
    /// Whatever this holds at registration (integration tests: every test connection has one uid).
    Given(Arc<Mutex<u32>>),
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
            app: PathBuf::from(paths::APP),
            support_dir: PathBuf::from(paths::SUPPORT_DIR),
            runner: Arc::new(rapp_update::SystemRunner),
            update_tick: Duration::from_secs(3600),
            first_line_timeout: FIRST_LINE_TIMEOUT,
            screen_only: false,
            hand_key: HandKey::PeerUid,
        }
    }

    /// `rapp-daemon daemon --screen-only`, on its own socket.
    pub fn screen_only() -> DaemonOpts {
        DaemonOpts {
            sock: paths::screen_sock_path(),
            screen_only: true,
            ..DaemonOpts::production()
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
    /// Live hello connections: id → (peer uid, kick). Only the current owner's count as online.
    hellos: HashMap<u64, (u32, Arc<Notify>)>,
    next_hello: u64,
    last_disconnect: Option<Instant>,
    /// Registered hands by the uid of their session (0 = the login window).
    hands: HashMap<u32, HandSlot>,
    next_hand_gen: u64,
    spawns: HashMap<u64, SpawnEntry>,
    next_spawn: u64,
    /// The last tick wanted prelogin (nobody logged in): the hourly update check may run.
    want_prelogin: bool,
    /// The owner has a GUI session (last tick).
    owner_session: bool,
}

impl State {
    /// Nobody would notice a swap now: nobody logged in, the owner's service is not connected
    /// and no host is live (a `spawn-host` entry lasts until its prelogin connection ends).
    fn quiet(&self) -> bool {
        self.want_prelogin && !self.owner_session && !self.owner_online() && self.spawns.is_empty()
    }

    /// The current owner's service holds a hello connection.
    fn owner_online(&self) -> bool {
        self.owner
            .as_ref()
            .is_some_and(|o| self.hellos.values().any(|(uid, _)| *uid == o.uid))
    }

    fn hello_uids(&self) -> Vec<u32> {
        self.hellos.values().map(|(uid, _)| *uid).collect()
    }

    /// The owner changed: close the hello connections of anyone else (their service sees EOF).
    fn kick_foreign_hellos(&self) {
        let Some(o) = &self.owner else { return };
        for (uid, kick) in self.hellos.values() {
            if *uid != o.uid {
                kick.notify_one();
            }
        }
    }
}

struct Shared {
    opts: DaemonOpts,
    st: Mutex<State>,
    sup: tokio::sync::Mutex<Sup>,
    wake: Arc<Notify>,
    log: Log,
    up: Arc<Updater>,
    /// An update was swapped in: `run_until` returns so launchd starts the new daemon.
    restart: Notify,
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
            screen_only: self.opts.screen_only,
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
    let up = Arc::new(Updater::new(
        opts.app.clone(),
        opts.support_dir.clone(),
        opts.root_uid,
        opts.runner.clone(),
    ));
    let sh = Arc::new(Shared {
        up,
        restart: Notify::new(),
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
            () = update_loop(sh.clone()), if !sh.opts.screen_only => Ok(()),
        }
    };
    let r = tokio::select! {
        r = serving => r,
        () = sh.restart.notified() => {
            sh.log.line("restarting after update");
            Ok(())
        }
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
    let pending = Arc::new(tokio::sync::Semaphore::new(MAX_PENDING));
    let mut refused: u64 = 0;
    loop {
        match listener.accept().await {
            Ok((s, _)) => match pending.clone().try_acquire_owned() {
                Ok(permit) => {
                    tokio::spawn(serve(sh.clone(), s, permit));
                }
                Err(_) => {
                    drop(s);
                    refused += 1;
                    sh.log.noisy(
                        "full",
                        &format!(
                            "too many connections without a first line ({MAX_PENDING}): closed one, {refused} so far"
                        ),
                    );
                }
            },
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
        Request::SpawnScreenHost { .. } => "spawn-screen-host",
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
async fn first_line(s: &mut UnixStream, within: Duration) -> Option<(String, Vec<u8>)> {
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
    tokio::time::timeout(within, read)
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

/// `pending` is one of the [`MAX_PENDING`] slots; it is given back once the first line is in,
/// so long-lived connections (hello, register-hand, spawn-host) never hold one.
async fn serve(sh: Arc<Shared>, mut s: UnixStream, pending: tokio::sync::OwnedSemaphorePermit) {
    let peer = match peer_of(s.as_raw_fd()) {
        Ok(p) => p,
        Err(e) => {
            sh.log.noisy("peer", &format!("peer lookup failed: {e}"));
            return;
        }
    };
    let got = first_line(&mut s, sh.opts.first_line_timeout).await;
    drop(pending);
    let Some((line, rest)) = got else {
        return;
    };
    let req: Request = match decode_line(&line) {
        Ok(r) => r,
        Err(_) => {
            sh.log.noisy(
                "bad",
                &format!("bad request from uid {} pid {}", peer.uid, peer.pid),
            );
            let _ = write_line(&mut s, &Response::err("bad request")).await;
            return;
        }
    };
    let cmd = cmd_name(&req);
    if let Err(why) = allowed(&req, peer, &sh.auth_ctx()) {
        sh.log.noisy(
            "denied",
            &format!("denied {cmd} from uid {} pid {}: {why}", peer.uid, peer.pid),
        );
        let _ = write_line(&mut s, &Response::err(why)).await;
        return;
    }
    if sh.opts.screen_only && matches!(req, Request::SpawnHost { .. }) {
        sh.log.line(&format!(
            "refused {cmd} from uid {} pid {}: screen only",
            peer.uid, peer.pid
        ));
        let _ = write_line(&mut s, &Response::err("screen only")).await;
        return;
    }
    if !matches!(req, Request::Status) {
        sh.log
            .line(&format!("{cmd} from uid {} pid {}", peer.uid, peer.pid));
    }
    match req {
        Request::Status => {
            let _ = write_line(&mut s, &status(&sh).await).await;
        }
        Request::Hello => hello(&sh, s, peer.uid).await,
        Request::RegisterHand => {
            let key = match &sh.opts.hand_key {
                HandKey::PeerUid => hand_slot(peer.uid, sh.opts.root_uid),
                HandKey::Given(k) => *k.lock().unwrap_or_else(|e| e.into_inner()),
            };
            hand::serve_hand(sh, s, rest, key).await
        }
        Request::SpawnHost { args } => {
            hand::serve_spawn(sh, s, args, Default::default(), hand::LOGIN_WINDOW, None).await
        }
        Request::SpawnScreenHost { uid, args, env } => {
            hand::serve_screen_spawn(sh, s, uid, args, env).await
        }
        Request::FetchUpdate { version, proxy } => fetch_update(&sh, &mut s, version, proxy).await,
        Request::ApplyUpdate { version } => swap(&sh, &mut s, Some(version)).await,
        Request::Rollback => swap(&sh, &mut s, None).await,
        Request::SetOwner { name } => {
            let r = set_owner(&sh, name).await;
            let _ = write_line(&mut s, &r).await;
        }
    }
}

/// §5.2 `sudo rapp owner <name>`: a person's account (uid ≥ 501) becomes the owner. The file is
/// replaced atomically; the next tick moves prelogin onto the new owner's data root.
async fn set_owner(sh: &Arc<Shared>, name: String) -> Response {
    let found = if crate::owner::plausible_name(&name) {
        let sys = sh.opts.sys.clone();
        let n = name.clone();
        tokio::task::spawn_blocking(move || sys.user(&n))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let Some((uid, canon)) = found.filter(|(uid, _)| *uid >= crate::owner::FIRST_PERSON_UID) else {
        sh.log.line(&format!("set-owner {name:?}: no such user"));
        return Response::err("no such user");
    };
    let o = Owner { uid, name: canon };
    let path = sh.opts.owner_file.clone();
    let dir_uid = sh.opts.root_uid;
    let o2 = o.clone();
    let wrote = tokio::task::spawn_blocking(move || crate::owner::write_owner(&path, &o2, dir_uid))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    if let Err(e) = wrote {
        sh.log.line(&format!("set-owner {} failed: {e}", o.name));
        return Response::err(e);
    }
    {
        let mut st = sh.st();
        st.owner = Some(o.clone());
        st.kick_foreign_hellos();
    }
    sh.log
        .line(&format!("owner is now {} (uid {})", o.name, o.uid));
    sh.wake.notify_one();
    Response::ok().with("owner", serde_json::json!({"uid": o.uid, "name": o.name}))
}

async fn status(sh: &Shared) -> Response {
    let up = sh.up.clone();
    let fields = tokio::task::spawn_blocking(move || up.status_fields())
        .await
        .unwrap_or_default();
    let mut r = status_base(sh);
    r.extra.extend(fields);
    r
}

fn status_base(sh: &Shared) -> Response {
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
        .with(
            "hand",
            Value::from(st.hands.contains_key(&hand::LOGIN_WINDOW)),
        )
        .with("hands", {
            let mut uids: Vec<u32> = st.hands.keys().copied().collect();
            uids.sort_unstable();
            Value::from(uids)
        })
        .with("owner_online", Value::from(st.owner_online()))
}

// ---------------------------------------------------------------------------------------------
// Updates (design §8)
// ---------------------------------------------------------------------------------------------

/// Answers at once; the download and checks run in the background, progress shows in `status`.
async fn fetch_update(sh: &Arc<Shared>, s: &mut UnixStream, version: String, proxy: Option<String>) {
    match sh.up.start_fetch(&version) {
        Ok(start) => {
            let _ = write_line(s, &Response::ok()).await;
            if start {
                let sh = sh.clone();
                tokio::task::spawn_blocking(move || match sh.up.run_fetch_with_proxy(&version, proxy.as_deref()) {
                    Ok(()) => sh
                        .log
                        .line(&format!("update {version} downloaded and verified")),
                    Err(e) => sh.log.line(&format!("update {version} fetch failed: {e}")),
                });
            }
        }
        Err(resp) => {
            let _ = write_line(s, &resp).await;
        }
    }
}

/// `apply-update` (`Some(version)`) or `rollback`: swap, answer, restart the owner's service,
/// then return from `run_until` so launchd starts the daemon from the new app.
async fn swap(sh: &Arc<Shared>, s: &mut UnixStream, version: Option<String>) {
    let up = sh.up.clone();
    let what = version.clone();
    let r = tokio::task::spawn_blocking(move || match &what {
        Some(v) => up.apply(v),
        None => up.rollback(),
    })
    .await
    .unwrap_or_else(|e| Err(Response::err(format!("update task failed: {e}"))));
    let label = version
        .as_deref()
        .map_or("rollback".to_string(), |v| format!("update {v}"));
    if let Err(resp) = r {
        sh.log.line(&format!(
            "{label} refused: {}",
            resp.error.as_deref().unwrap_or("")
        ));
        let _ = write_line(s, &resp).await;
        return;
    }
    sh.log.line(&format!("{label} swapped in"));
    let _ = write_line(s, &Response::ok()).await;
    let owner_uid = sh.st().owner.as_ref().map(|o| o.uid);
    if let Some(uid) = owner_uid {
        kickstart(sh, uid).await;
    }
    sh.restart.notify_one();
}

/// Restart the owner's service from the new app (best effort; a failure is only logged).
async fn kickstart(sh: &Arc<Shared>, uid: u32) {
    let up = sh.up.clone();
    match tokio::task::spawn_blocking(move || up.kickstart(uid)).await {
        Ok(Ok(())) => sh
            .log
            .line(&format!("kickstarted the service of uid {uid}")),
        Ok(Err(e)) => sh.log.line(&format!("kickstart uid {uid} failed: {e}")),
        Err(e) => sh.log.line(&format!("kickstart uid {uid} failed: {e}")),
    }
}

/// While nobody is logged in (prelogin wanted), check for a newer version every `update_tick`
/// unless the owner turned `auto_update` off; a newer one is swapped in and the daemon restarts.
async fn update_loop(sh: Arc<Shared>) {
    loop {
        tokio::time::sleep(sh.opts.update_tick).await;
        let root = {
            let st = sh.st();
            st.data_root
                .clone()
                .filter(|_| st.quiet() && st.owner.is_some())
        };
        let Some(root) = root else {
            continue;
        };
        let up = sh.up.clone();
        let json = rapp_net::config::local(&root).join("service.json");
        let sh2 = sh.clone();
        let r = tokio::task::spawn_blocking(move || {
            if !auto_update_on(&json) {
                return Ok(None);
            }
            // Someone may have logged in or connected during the download.
            up.check_once(env!("CARGO_PKG_VERSION"), || sh2.st().quiet())
                .map(Some)
        })
        .await;
        match r {
            Ok(Ok(Some(Checked::Applied(v)))) => {
                sh.log.line(&format!("auto update {v} swapped in"));
                // The owner logged in right as it swapped: their service restarts from it too.
                let owner = {
                    let st = sh.st();
                    st.owner
                        .as_ref()
                        .map(|o| o.uid)
                        .filter(|_| st.owner_session || st.owner_online())
                };
                if let Some(uid) = owner {
                    kickstart(&sh, uid).await;
                }
                sh.restart.notify_one();
            }
            Ok(Ok(Some(Checked::Deferred(v)))) => sh.log.line(&format!(
                "auto update {v} downloaded, not swapped: someone logged in or a host is live"
            )),
            Ok(Ok(Some(Checked::Refused(v)))) => sh.log.line(&format!(
                "auto update {v} skipped: refused before (signer changed)"
            )),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => sh.log.line(&format!("auto update check failed: {e}")),
            Err(e) => sh.log.line(&format!("auto update check failed: {e}")),
        }
    }
}

/// Marks the owner's service offline (with a fresh grace) when its hello connection ends.
struct HelloGuard<'a> {
    sh: &'a Shared,
    id: u64,
}

impl Drop for HelloGuard<'_> {
    fn drop(&mut self) {
        let (uid, was_owner, owner_left) = {
            let mut st = self.sh.st();
            let uid = st.hellos.remove(&self.id).map_or(0, |(uid, _)| uid);
            let was_owner = st.owner.as_ref().is_some_and(|o| o.uid == uid);
            let owner_left = was_owner && !st.owner_online();
            if owner_left {
                st.last_disconnect = Some(Instant::now());
            }
            (uid, was_owner, owner_left)
        };
        if owner_left {
            self.sh.log.line("owner service disconnected");
        } else if !was_owner {
            self.sh
                .log
                .line(&format!("hello of uid {uid} (not the owner) closed"));
        }
        self.sh.wake.notify_one();
    }
}

/// §5.3 handoff: owner online → prelogin stopped and reaped → `ok`; hold until the service leaves,
/// or until the owner changes to someone else (then the connection is closed).
async fn hello(sh: &Shared, mut s: UnixStream, uid: u32) {
    let kick = Arc::new(Notify::new());
    let id = {
        let mut st = sh.st();
        let id = st.next_hello;
        st.next_hello += 1;
        st.hellos.insert(id, (uid, kick.clone()));
        id
    };
    let _guard = HelloGuard { sh, id };
    watch::stop_for_owner(sh).await;
    if write_line(&mut s, &Response::ok()).await.is_err() {
        return;
    }
    tokio::select! {
        () = until_closed(&mut s) => {}
        () = kick.notified() => {
            sh.log.line(&format!("closing the hello of uid {uid}: no longer the owner"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_slot_table() {
        assert_eq!(hand_slot(0, 0), 0);
        assert_eq!(hand_slot(502, 0), 502);
        assert_eq!(hand_slot(501, 0), 501);
        // Tests run the daemon with root_uid = their own uid.
        assert_eq!(hand_slot(1234, 1234), 0);
        assert_eq!(hand_slot(0, 1234), 0);
    }

    #[test]
    fn cmd_names_match_the_wire() {
        for r in [
            Request::Status,
            Request::Hello,
            Request::RegisterHand,
            Request::SpawnHost { args: vec![] },
            Request::SpawnScreenHost {
                uid: 0,
                args: vec![],
                env: Default::default(),
            },
            Request::FetchUpdate {
                version: "1".into(),
                proxy: None,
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
