//! The owner's 「桌面」 follows the Mac's screen (follow-the-screen spec §4–§5).
//!
//! A `rapp-host screen` child in the owner's session says who is on the screen (the kernel's `IOConsoleUsers`)
//! and posts relayed input there. While someone else is on the screen, the owner's `desktop:` goes to a
//! capture-only host in that session, which the screen-only `rapp-daemon` starts (`spawn-screen-host`); its `post`
//! lines come through here to the child and never into a log (spec §5.7). When the screen changes, every session
//! that follows it is kicked, and `watch_screen` tells controllers, which open `desktop:` again.
//!
//! Only the owner follows: the owner file names this service's uid. With no owner file the bit is still set, so the
//! GUI can say the system component is missing; `installed` is false then and `desktop:` stays the own one. Without
//! the component no child runs: who is on the screen is read here from the kernel every `ScreenOpts::recheck`, so the
//! GUI can say the login window or another account is there.
//!
//! Following is opt-in (`open` with `follow`): an older client never asks, and keeps the owner's own desktop.

use crate::state::{Peer, State};
use anyhow::{Context, Result};
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::{pipe_lines, Lvl};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{oneshot, watch};

/// The only app that follows the screen: the whole desktop.
pub const DESKTOP: &str = "desktop:";
/// The end reason of a session moved because the screen changed.
pub const SCREEN_CHANGED: &str = "screen changed";
/// How long `hand_over` waits for `rapp-host screen` to answer.
const HAND_OVER_WAIT: Duration = Duration::from_secs(5);
/// How long the screen-only daemon may take to answer `status`.
#[cfg(target_os = "macos")]
const STATUS_WAIT: Duration = Duration::from_secs(2);
/// A watcher, and the `rapp-host screen` child, hear of the system component being installed or removed at most
/// this late (`ScreenOpts::recheck` of the real service).
#[cfg(target_os = "macos")]
const INSTALLED_EVERY: Duration = Duration::from_secs(10);
/// How long `rapp-host screen` may take to exit after its stdin closes, before it is killed.
const CHILD_STOP_WAIT: Duration = Duration::from_secs(2);
/// `rapp-host screen` is started again after it exits: after 1 s, doubling to a minute; back to 1 s once it ran a minute.
const RESTART_FIRST: Duration = Duration::from_secs(1);
const RESTART_MAX: Duration = Duration::from_secs(60);
/// `rapp-host screen` saying nobody known is on the screen counts only once it says so this long: a blink while the
/// screen switches must not end sessions or stop screen hosts.
const UNCLEAR_AFTER: Duration = Duration::from_millis(500);
/// How long a change waits for every `watch_screen` to send its line before following sessions are ended, so a
/// controller hears why its session closes before it closes.
const TELL_WAIT: Duration = Duration::from_millis(500);

/// Who is on the Mac's screen, as `rapp-host screen` last said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    LoginWindow,
    /// A person's session; `name` is the account's short name, when known.
    User { uid: u32, name: Option<String> },
    /// Not known (yet), or nobody we could follow.
    Unclear,
}

impl Screen {
    /// The screen in a `rapp-host screen` `screen` line; None for any other line.
    pub fn from_event(v: &Value) -> Option<Screen> {
        if v["event"] != "screen" {
            return None;
        }
        Some(match v["owner"].as_str() {
            Some("loginwindow") => Screen::LoginWindow,
            Some("user") => match v["uid"].as_u64().and_then(|u| u32::try_from(u).ok()).filter(|u| *u > 0) {
                Some(uid) => Screen::User { uid, name: v["name"].as_str().map(str::to_string) },
                None => Screen::Unclear,
            },
            _ => Screen::Unclear,
        })
    }

    /// The session to follow: 0 for the login window, the account's uid, or None.
    fn session(&self) -> Option<u32> {
        match self {
            Screen::LoginWindow => Some(0),
            Screen::User { uid, .. } => Some(*uid),
            Screen::Unclear => None,
        }
    }

    /// A `watch_screen` line's `screen`: `{"who","name"?,"own","installed","owner"?}`; `own`: it is `me` on the screen;
    /// `owner`: the owner file's name, so a client can say whose desktop 「看 … 的桌面」 is while someone else is on screen.
    pub fn json(&self, me: u32, installed: bool, owner: Option<&str>) -> Value {
        let mut v = match self {
            Screen::LoginWindow => json!({"who": "loginwindow", "own": false}),
            Screen::User { uid, name } => {
                let mut v = json!({"who": "user", "own": *uid == me});
                if let Some(name) = name {
                    v["name"] = json!(name);
                }
                v
            }
            Screen::Unclear => json!({"who": "unclear", "own": false}),
        };
        v["installed"] = json!(installed);
        if let Some(owner) = owner {
            v["owner"] = json!(owner);
        }
        v
    }
}

/// Where an `open` goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// This service's own worker for the app.
    Own,
    /// The capture-only host in session `uid` (0: the login window), keyed `screen@<uid>` among the workers.
    ScreenHost(u32),
}

/// `ScreenHost` only for the whole desktop, asked to `follow` the screen, with the system component `installed` (which
/// includes: the owner file names `me`), while the login window or another account is on the screen.
pub fn route(app: &str, follow: bool, me: u32, screen: &Screen, installed: bool) -> Route {
    if app != DESKTOP || !follow || !installed {
        return Route::Own;
    }
    match screen.session() {
        Some(uid) if uid != me => Route::ScreenHost(uid),
        _ => Route::Own,
    }
}

/// The line that has `rapp-host screen` post `data`, captured by the host of session `uid`, only while that session is on
/// the screen.
pub(crate) fn post_line(uid: u32, data: &Value) -> Value {
    let target = if uid == 0 { json!("loginwindow") } else { json!(uid) };
    json!({"cmd": "post", "for": target, "data": data})
}

/// The `hand_over` reply for a `handed_over` line.
fn handed_over_reply(v: &Value) -> Value {
    match v["result"].as_i64() {
        Some(0) => ok(json!({})),
        result => match v["error"].as_str() {
            Some(e) => err(e),
            None => err(&format!("CGSCreateLoginSession failed: {}", result.map_or("?".to_string(), |r| r.to_string()))),
        },
    }
}

/// The uid an owner file names.
fn owner_uid(text: &str) -> Option<u32> {
    #[cfg(target_os = "macos")]
    return rapp_svc_macos::owner::parse_owner(text).map(|o| o.uid);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = text;
        None
    }
}

/// The name an owner file gives.
fn owner_name(text: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    return rapp_svc_macos::owner::parse_owner(text).map(|o| o.name);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = text;
        None
    }
}

/// Whether this service follows the screen, by the owner file's text (None: there is no owner file).
fn follows_with(owner_file: Option<&str>, me: u32) -> bool {
    owner_file.is_none_or(|text| owner_uid(text) == Some(me))
}

/// Whether the owner file names `me`.
fn owner_is(owner_file: Option<&str>, me: u32) -> bool {
    owner_file.and_then(owner_uid) == Some(me)
}

/// Where the screen's parts are, and who this service runs as.
#[derive(Clone, Debug)]
pub struct ScreenOpts {
    /// `/Library/Application Support/rapp/owner` in the real service.
    pub owner_file: PathBuf,
    /// The screen-only daemon's socket (`rapp_svc_macos::paths::screen_sock_path`).
    pub sock: PathBuf,
    /// This service's uid.
    pub me: u32,
    /// How often the owner file and the screen-only daemon are looked at again (`INSTALLED_EVERY`); without the
    /// system component, also how often `console` is asked.
    pub recheck: Duration,
    /// Who is on the screen, read without `rapp-host screen` (the kernel's `IOConsoleUsers`): while the system component
    /// is not installed. Tests give their own.
    pub console: fn() -> Screen,
}

impl ScreenOpts {
    #[cfg(target_os = "macos")]
    pub fn system() -> ScreenOpts {
        use rapp_svc_macos::paths;
        // SAFETY: getuid has no preconditions.
        let me = unsafe { libc::getuid() };
        ScreenOpts {
            owner_file: PathBuf::from(paths::OWNER_FILE),
            sock: paths::screen_sock_path(),
            me,
            recheck: INSTALLED_EVERY,
            console: console_screen,
        }
    }
}

/// Who is on the screen, by the kernel (`rapp_svc_macos::console::screen_uid`): 0 is the login window.
#[cfg(target_os = "macos")]
pub fn console_screen() -> Screen {
    match rapp_svc_macos::console::screen_uid() {
        Some(0) => Screen::LoginWindow,
        Some(uid) => Screen::User { uid, name: user_name(uid) },
        None => Screen::Unclear,
    }
}

/// The short name of `uid` (`getpwuid_r`).
#[cfg(target_os = "macos")]
fn user_name(uid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: an all-zero passwd is valid; getpwuid_r fills it, pointing into `buf`, which outlives its use here.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: every pointer is valid for the call, and `buf.len()` is `buf`'s size.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pw.pw_name.is_null() {
        return None;
    }
    // SAFETY: getpwuid_r succeeded, so pw_name is a NUL-terminated string inside `buf`.
    let name = unsafe { std::ffi::CStr::from_ptr(pw.pw_name) }.to_string_lossy().into_owned();
    Some(name).filter(|n| !n.is_empty())
}

/// The screen as this service follows it (`State::screen`).
pub struct Follow {
    opts: ScreenOpts,
    now: watch::Sender<Screen>,
    /// How many times `now` changed; bumped while `now` is written, so a reader holding `now` sees the matching count.
    changes: AtomicU64,
    /// Each `watch_screen` (by its number) and the count of changes its last line went out with.
    told: Mutex<HashMap<u64, u64>>,
    /// Wakes a change waiting on `told`.
    told_tx: watch::Sender<()>,
    next_watcher: AtomicU64,
    /// What `installed` last found, for a watcher to send a change at once without asking the daemon.
    installed_now: AtomicBool,
    /// Lines for `rapp-host screen`'s stdin while it runs.
    child: Mutex<Option<UnboundedSender<String>>>,
    /// `hand_over` requests waiting for its `handed_over` line.
    handed: Mutex<Vec<oneshot::Sender<Value>>>,
}

impl Follow {
    pub fn new(opts: ScreenOpts) -> Follow {
        Follow {
            opts,
            now: watch::channel(Screen::Unclear).0,
            changes: AtomicU64::new(0),
            told: Mutex::default(),
            told_tx: watch::channel(()).0,
            next_watcher: AtomicU64::new(0),
            installed_now: AtomicBool::new(false),
            child: Mutex::default(),
            handed: Mutex::default(),
        }
    }

    /// The owner file's text; None when there is none. One that is there but cannot be read names no one.
    fn owner_text(&self) -> Option<String> {
        match std::fs::read_to_string(&self.opts.owner_file) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => Some(String::new()),
        }
    }

    /// The `follows_screen` bit: macOS, and no owner file or one that names this service's uid.
    pub fn follows(&self) -> bool {
        cfg!(target_os = "macos") && follows_with(self.owner_text().as_deref(), self.opts.me)
    }

    /// The owner file names this uid and the screen-only daemon answers `status`.
    async fn installed(&self) -> bool {
        let installed = owner_is(self.owner_text().as_deref(), self.opts.me) && daemon_answers(&self.opts.sock).await;
        self.installed_now.store(installed, Ordering::Relaxed);
        installed
    }

    /// Watcher `id` sent its line for change `seq`.
    fn told(&self, id: u64, seq: u64) {
        self.told.lock().unwrap().insert(id, seq);
        self.told_tx.send_replace(());
    }

    /// Waits, at most `TELL_WAIT`, until every watcher sent its line for change `seq`.
    async fn all_told(&self, seq: u64) {
        let mut rx = self.told_tx.subscribe();
        let _ = tokio::time::timeout(TELL_WAIT, async {
            while !self.told.lock().unwrap().values().all(|s| *s >= seq) {
                if rx.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;
    }

    /// Whether `rapp-host screen` should run: this service follows the screen and the component is installed.
    async fn wanted(&self) -> bool {
        self.follows() && self.installed().await
    }

    fn now(&self) -> Screen {
        self.now.borrow().clone()
    }

    /// Writes `line` to `rapp-host screen`; false when it is not running.
    fn tell(&self, line: &Value) -> bool {
        let child = self.child.lock().unwrap();
        child.as_ref().is_some_and(|tx| tx.send(format!("{line}\n")).is_ok())
    }

    /// Closes `rapp-host screen`'s stdin, so it exits (the service is stopping).
    pub fn stop(&self) {
        self.child.lock().unwrap().take();
    }
}

#[cfg(target_os = "macos")]
async fn daemon_answers(sock: &std::path::Path) -> bool {
    use rapp_svc_macos::{client, proto::Request};
    let sock = sock.to_path_buf();
    let asked = tokio::task::spawn_blocking(move || client::request(&sock, &Request::Status, STATUS_WAIT)).await;
    matches!(asked, Ok(Ok(r)) if r.ok)
}

#[cfg(not(target_os = "macos"))]
async fn daemon_answers(_sock: &std::path::Path) -> bool {
    false
}

/// What starts the capture-only host in session `uid`: `spawn-screen-host` on the screen-only daemon's socket, with
/// `env` for the host.
#[cfg(target_os = "macos")]
pub(crate) fn spawner(state: &State, uid: u32, env: Vec<(String, String)>) -> Result<crate::prelogin::SharedHostSpawner> {
    let follow = state.screen.as_ref().context("not following the screen")?;
    Ok(Arc::new(crate::prelogin::DaemonHostSpawner::at(&follow.opts.sock).for_screen(uid).with_env(env)))
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn spawner(_state: &State, _uid: u32, _env: Vec<(String, String)>) -> Result<crate::prelogin::SharedHostSpawner> {
    anyhow::bail!("the screen is followed on macOS only")
}

/// Whether this service advertises `follows_screen`.
pub fn follows(state: &State) -> bool {
    state.screen.as_ref().is_some_and(|f| f.follows())
}

/// Where an `open` of `app` goes, and, when it follows the screen, the screen it was routed on. Only an `open` that
/// asked to `follow` it does.
pub(crate) async fn choose(state: &State, app: &str, follow: bool) -> (Route, Option<Screen>) {
    let Some(f) = state.screen.as_ref().filter(|f| app == DESKTOP && follow && f.follows()) else {
        return (Route::Own, None);
    };
    if !f.installed().await {
        return (Route::Own, None);
    }
    let screen = f.now();
    (route(app, follow, f.opts.me, &screen, true), Some(screen))
}

/// A following session registered as `sid` after the screen it was routed on changed: it is moved too.
pub(crate) fn recheck(state: &State, sid: u64, routed_on: &Screen) {
    if state.screen.as_ref().is_some_and(|f| f.now() != *routed_on) {
        state.kick_for(sid, SCREEN_CHANGED);
    }
}

/// A `post` line of the host of session `uid`, on to `rapp-host screen`. Never logged: it carries keystrokes.
pub(crate) fn post(state: &State, uid: u32, data: &Value) {
    if let Some(f) = &state.screen {
        f.tell(&post_line(uid, data));
    }
}

/// `next` is on the screen. When that is a change: watchers hear of it first, then the sessions that followed the old
/// screen are kicked and screen hosts of other sessions are stopped.
async fn changed(state: &State, next: Screen) {
    let Some(f) = &state.screen else { return };
    let mut seq = 0;
    let moved = f.now.send_if_modified(|now| {
        let moved = *now != next;
        *now = next.clone();
        if moved {
            seq = f.changes.fetch_add(1, Ordering::SeqCst) + 1;
        }
        moved
    });
    if !moved {
        return;
    }
    let mut fields = next.json(f.opts.me, false, None);
    fields.as_object_mut().expect("object").remove("installed");
    state.log.event(Lvl::Info, "screen", fields);
    // Taken now: a session opened while the watchers are told was routed on `next` and stays.
    let following = state.following();
    f.all_told(seq).await;
    for sid in following {
        state.kick_for(sid, SCREEN_CHANGED);
    }
    crate::workers::stop_screen_hosts(state, next.session().filter(|uid| *uid != f.opts.me));
}

/// The system component went away, or its daemon stopped answering: watchers hear `installed:false` first, then every
/// following session is moved and every screen host stopped, as when the screen changes (even if it did not).
async fn component_gone(state: &State) {
    let Some(f) = &state.screen else { return };
    f.installed_now.store(false, Ordering::Relaxed);
    let mut seq = 0;
    f.now.send_modify(|_| seq = f.changes.fetch_add(1, Ordering::SeqCst) + 1);
    state.log.event(Lvl::Info, "screen_component_gone", json!({}));
    let following = state.following();
    f.all_told(seq).await;
    for sid in following {
        state.kick_for(sid, SCREEN_CHANGED);
    }
    crate::workers::stop_screen_hosts(state, None);
}

/// Whether the owner file at `path` names `me` (the screen-only daemon works for this service).
#[cfg(target_os = "macos")]
pub(crate) fn owner_file_names(path: &std::path::Path, me: u32) -> bool {
    owner_is(std::fs::read_to_string(path).ok().as_deref(), me)
}

/// Runs `rapp-host screen` while this service follows the screen and the system component is installed, starting it
/// again when it exits. Checked every `ScreenOpts::recheck`: installing, removing or changing the owner needs no
/// restart, and a Mac that never installed it runs no child; while it follows without the component, `console` says
/// who is on the screen, once a recheck.
pub(crate) fn spawn(state: Arc<State>) -> Option<tokio::task::JoinHandle<()>> {
    let follow = state.screen.clone()?;
    Some(tokio::spawn(async move {
        let mut wait = RESTART_FIRST;
        // Whether `rapp-host screen` ran since the component was last seen missing.
        let mut hosted = false;
        loop {
            if !follow.wanted().await {
                if std::mem::take(&mut hosted) {
                    component_gone(&state).await;
                }
                // No child says who is on the screen: the kernel does, while this service follows it (so the GUI can
                // say the component is missing); sessions routed on a screen host are moved.
                let next = if follow.follows() {
                    let console = follow.opts.console;
                    tokio::task::spawn_blocking(console).await.unwrap_or(Screen::Unclear)
                } else {
                    Screen::Unclear
                };
                changed(&state, next).await;
                tokio::time::sleep(follow.opts.recheck).await;
                continue;
            }
            hosted = true;
            let began = Instant::now();
            let ended = run_child(&state, &follow).await;
            follow.stop();
            match ended {
                Ok(Ended::NotWanted) => {
                    state.log.event(Lvl::Info, "screen_watch_stop", json!({}));
                    continue;
                }
                Ok(Ended::Exited(code)) => state.log.event(Lvl::Warn, "screen_watch_exit", json!({"code": code})),
                Err(e) => state.log.event(Lvl::Warn, "screen_watch_failed", json!({"err": format!("{e:#}")})),
            }
            if began.elapsed() >= RESTART_MAX {
                wait = RESTART_FIRST;
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(RESTART_MAX);
        }
    }))
}

/// How a run of `rapp-host screen` ended.
enum Ended {
    /// It exited by itself, with this code.
    Exited(Option<i32>),
    /// The owner file or the system component went away; it was stopped.
    NotWanted,
}

/// One run of `rapp-host screen --json`, until it exits or is no longer wanted.
async fn run_child(state: &Arc<State>, follow: &Follow) -> Result<Ended> {
    let mut command = crate::workers::host_command(state).await?;
    let mut child = command
        .args(["screen", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .context("start rapp-host screen")?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    pipe_lines(state.log.clone(), child.stderr.take().expect("piped stderr"), json!({"src": "host", "app": "screen"}));
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            if stdin.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    *follow.child.lock().unwrap() = Some(tx);
    let mut lines = BufReader::new(child.stdout.take().expect("piped stdout")).lines();
    let recheck = follow.opts.recheck;
    let mut check = tokio::time::interval_at(tokio::time::Instant::now() + recheck, recheck);
    // Since when the child has said nobody known is on the screen, while that is not yet believed.
    let mut unclear_since: Option<tokio::time::Instant> = None;
    loop {
        let line = tokio::select! {
            line = lines.next_line() => line,
            _ = tokio::time::sleep_until(unclear_since.unwrap_or_else(tokio::time::Instant::now) + UNCLEAR_AFTER),
                if unclear_since.is_some() => {
                unclear_since = None;
                changed(state, Screen::Unclear).await;
                continue;
            }
            _ = check.tick() => {
                if follow.wanted().await {
                    continue;
                }
                // Asked to go by closing its stdin; killed (on drop) if it does not.
                follow.stop();
                let _ = tokio::time::timeout(CHILD_STOP_WAIT, child.wait()).await;
                return Ok(Ended::NotWanted);
            }
        };
        let Ok(Some(line)) = line else { break };
        let v: Value = serde_json::from_str(&line).unwrap_or_default();
        if let Some(screen) = Screen::from_event(&v) {
            if screen == Screen::Unclear {
                if follow.now() != Screen::Unclear {
                    unclear_since.get_or_insert_with(tokio::time::Instant::now);
                }
            } else {
                unclear_since = None;
                changed(state, screen).await;
            }
            continue;
        }
        match v["event"].as_str() {
            Some("handed_over") => {
                for waiting in follow.handed.lock().unwrap().drain(..) {
                    let _ = waiting.send(v.clone());
                }
            }
            // Why, never how many: a count of dropped keys says how long a password was.
            Some("dropped") => {
                if let Some(reason) = v["reason"].as_str().filter(|r| matches!(*r, "held" | "not_on_screen")) {
                    state.log.event(Lvl::Info, "screen_input_dropped", json!({"reason": reason}));
                }
            }
            _ => {}
        }
    }
    Ok(Ended::Exited(child.wait().await.ok().and_then(|s| s.code())))
}

/// `watch_screen` and `hand_over` from another device. A service that does not follow the screen answers as an older one
/// would, or, when the owner file names someone else, `not the owner`.
pub(crate) async fn serve(state: &Arc<State>, mut s: Pipe, op: Op, peer: &Peer) -> Result<()> {
    let Some(follow) = state.screen.clone().filter(|f| f.follows()) else {
        let r = err(if state.screen.is_some() { "not the owner" } else { "unknown op" });
        return finish(&mut s, &r).await;
    };
    match op {
        Op::WatchScreen => watch_screen(&follow, &mut s).await,
        Op::HandOver => {
            let r = hand_over(&follow).await;
            crate::peer::log_request(state, peer, json!({"op": "hand_over"}), &r);
            finish(&mut s, &r).await
        }
        _ => finish(&mut s, &err("unknown op")).await,
    }
}

async fn finish(s: &mut Pipe, v: &Value) -> Result<()> {
    write_json(s, v).await?;
    s.shutdown().await?;
    Ok(())
}

/// The screen now and on every change (and every change of `installed`), until the other side closes. A change is
/// sent at once, with the `installed` last found; that is asked again every recheck.
async fn watch_screen(follow: &Follow, s: &mut Pipe) -> Result<()> {
    let mut rx = follow.now.subscribe();
    let recheck = follow.opts.recheck;
    let mut every = tokio::time::interval_at(tokio::time::Instant::now() + recheck, recheck);
    let mut sent = Value::Null;
    let mut buf = [0u8; 256];
    let id = follow.next_watcher.fetch_add(1, Ordering::Relaxed);
    let _gone = Untold(follow, id);
    let mut installed = follow.installed().await;
    loop {
        let (screen, seq) = {
            let now = rx.borrow_and_update();
            ((*now).clone(), follow.changes.load(Ordering::SeqCst))
        };
        let owner = follow.owner_text().as_deref().and_then(owner_name);
        let line = ok(json!({"screen": screen.json(follow.opts.me, installed, owner.as_deref())}));
        if line != sent {
            write_json(s, &line).await?;
            sent = line;
        }
        follow.told(id, seq);
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                let _ = s.shutdown().await;
                return Ok(());
            },
            r = rx.changed() => if r.is_err() {
                let _ = s.shutdown().await;
                return Ok(());
            } else {
                installed = follow.installed_now.load(Ordering::Relaxed);
            },
            _ = every.tick() => installed = follow.installed().await,
        }
    }
}

/// A watcher that ended is no longer waited for.
struct Untold<'a>(&'a Follow, u64);

impl Drop for Untold<'_> {
    fn drop(&mut self) {
        self.0.told.lock().unwrap().remove(&self.1);
        self.0.told_tx.send_replace(());
    }
}

/// Asks `rapp-host screen` to give the screen to the login window, and waits for its answer. Never without the
/// system component: nothing could show that login window to anyone.
async fn hand_over(follow: &Follow) -> Value {
    if !follow.installed().await {
        return err("not installed");
    }
    let (tx, rx) = oneshot::channel();
    {
        // Held while telling, so the answer cannot come before the waiter is there to take it.
        let mut handed = follow.handed.lock().unwrap();
        if !follow.tell(&json!({"cmd": "hand_over"})) {
            return err("rapp-host screen is not running");
        }
        handed.push(tx);
    }
    match tokio::time::timeout(HAND_OVER_WAIT, rx).await {
        Ok(Ok(v)) => handed_over_reply(&v),
        _ => err("rapp-host screen did not answer"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ME: u32 = 501;

    fn user(uid: u32) -> Screen {
        Screen::User { uid, name: Some(format!("u{uid}")) }
    }

    #[test]
    fn route_table() {
        let d = "desktop:";
        // The owner on the screen: their own worker.
        assert_eq!(route(d, true, ME, &user(ME), true), Route::Own);
        // The login window, or another account: the screen host of that session.
        assert_eq!(route(d, true, ME, &Screen::LoginWindow, true), Route::ScreenHost(0));
        assert_eq!(route(d, true, ME, &user(502), true), Route::ScreenHost(502));
        // Not asked to follow the screen (every older client, and 「看 <owner> 的桌面」): the owner's own desktop.
        assert_eq!(route(d, false, ME, &Screen::LoginWindow, true), Route::Own);
        assert_eq!(route(d, false, ME, &user(502), true), Route::Own);
        // The system component is not installed (or the owner file names someone else: `installed` is false then).
        assert_eq!(route(d, true, ME, &Screen::LoginWindow, false), Route::Own);
        assert_eq!(route(d, true, ME, &user(502), false), Route::Own);
        // Only the whole desktop follows; one display, or an app, never does.
        assert_eq!(route("desktop:12345", true, ME, &Screen::LoginWindow, true), Route::Own);
        assert_eq!(route("com.apple.Safari", true, ME, &Screen::LoginWindow, true), Route::Own);
        // Nobody known on the screen: nothing to follow.
        assert_eq!(route(d, true, ME, &Screen::Unclear, true), Route::Own);
    }

    #[test]
    fn screen_lines_from_rapp_host_screen() {
        let parse = |v: Value| Screen::from_event(&v);
        assert_eq!(parse(json!({"event":"screen","owner":"loginwindow"})), Some(Screen::LoginWindow));
        assert_eq!(parse(json!({"event":"screen","owner":"unclear"})), Some(Screen::Unclear));
        assert_eq!(
            parse(json!({"event":"screen","owner":"user","uid":502,"name":"rapptest"})),
            Some(Screen::User { uid: 502, name: Some("rapptest".into()) })
        );
        assert_eq!(parse(json!({"event":"screen","owner":"user","uid":502})), Some(Screen::User { uid: 502, name: None }));
        // A user without a uid, or uid 0, is no one we can follow.
        assert_eq!(parse(json!({"event":"screen","owner":"user"})), Some(Screen::Unclear));
        assert_eq!(parse(json!({"event":"screen","owner":"user","uid":0})), Some(Screen::Unclear));
        assert_eq!(parse(json!({"event":"screen","owner":"martian"})), Some(Screen::Unclear));
        assert_eq!(parse(json!({"event":"dropped","reason":"held","count":2})), None);
    }

    #[test]
    fn watch_line_shape() {
        assert_eq!(
            Screen::LoginWindow.json(ME, true, None),
            json!({"who":"loginwindow","own":false,"installed":true})
        );
        assert_eq!(user(ME).json(ME, false, None), json!({"who":"user","name":"u501","own":true,"installed":false}));
        assert_eq!(
            Screen::User { uid: 502, name: None }.json(ME, true, None),
            json!({"who":"user","own":false,"installed":true})
        );
        assert_eq!(Screen::Unclear.json(ME, true, None), json!({"who":"unclear","own":false,"installed":true}));
    }

    #[test]
    fn watch_line_names_the_owner() {
        assert_eq!(
            Screen::LoginWindow.json(ME, true, Some("bruce")),
            json!({"who":"loginwindow","own":false,"installed":true,"owner":"bruce"})
        );
        assert_eq!(
            user(ME).json(ME, true, Some("bruce")),
            json!({"who":"user","name":"u501","own":true,"installed":true,"owner":"bruce"})
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn user_names_by_uid() {
        assert_eq!(user_name(0).as_deref(), Some("root"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn owner_name_is_the_owner_files() {
        assert_eq!(owner_name("uid=501\nname=bruce\n").as_deref(), Some("bruce"));
        assert_eq!(owner_name("garbage"), None);
    }

    #[test]
    fn post_goes_to_the_session_it_was_captured_in() {
        assert_eq!(post_line(0, &json!("QUJD")), json!({"cmd":"post","for":"loginwindow","data":"QUJD"}));
        assert_eq!(post_line(502, &json!("QUJD")), json!({"cmd":"post","for":502,"data":"QUJD"}));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn owner_file_decides_who_follows() {
        assert!(follows_with(None, ME), "no owner file: say the component is missing");
        assert!(follows_with(Some("uid=501\nname=bruce\n"), ME));
        assert!(!follows_with(Some("uid=502\nname=other\n"), ME));
        assert!(!follows_with(Some("garbage"), ME), "an unreadable owner file names no one");
        assert!(!follows_with(Some(""), ME));
        assert!(owner_is(Some("uid=501\nname=bruce\n"), ME));
        assert!(!owner_is(None, ME));
    }

    #[test]
    fn hand_over_reply() {
        assert_eq!(handed_over_reply(&json!({"event":"handed_over","result":0})), json!({"ok":true}));
        assert_eq!(
            handed_over_reply(&json!({"event":"handed_over","result":-1,"error":"this account is not on the screen"})),
            json!({"ok":false,"error":"this account is not on the screen"})
        );
        assert_eq!(
            handed_over_reply(&json!({"event":"handed_over","result":1011})),
            json!({"ok":false,"error":"CGSCreateLoginSession failed: 1011"})
        );
    }
}
