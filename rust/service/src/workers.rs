//! `rapp-host` workers (spec §3) and the device's one `rapp-term serve` (keyed `TERM`):
//! one per app, started on demand, stdin closed after
//! `idle` without sessions, forgotten when they exit (never restarted).

use crate::state::{Peer, State};
use anyhow::{anyhow, bail, Context, Result};
use rapp_net::crypto::random_hex;
use rapp_net::log::{pipe_lines, Lvl};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

/// The key of the device's one `rapp-term serve` in the worker table (spec §6); every term id is longer.
pub const TERM: &str = "term:";

const START_WAIT: Duration = Duration::from_secs(15);
const RUN_WAIT: Duration = Duration::from_secs(15);
/// At most one `input_blocked` access-log line per session in this time (R11).
const BLOCKED_EVERY: Duration = Duration::from_secs(60);

struct Worker {
    gen: u64,
    port: u16,
    token: String,
    /// Lines for the worker's stdin (one task owns it). Dropping it closes stdin once what is
    /// queued is written, which makes the worker exit.
    stdin: Option<UnboundedSender<String>>,
    sessions: usize,
    idle_since: Option<Instant>,
}

pub struct Workers {
    idle: Duration,
    map: Mutex<HashMap<String, Worker>>,
    next_gen: Mutex<u64>,
    spawn_lock: tokio::sync::Mutex<()>,
    /// The last `list-installed` answer and when it came (kept `INSTALLED_KEEP`).
    installed: tokio::sync::Mutex<Option<(Instant, Value)>>,
}

impl Workers {
    pub fn new(idle: Duration) -> Workers {
        Workers {
            idle,
            map: Mutex::default(),
            next_gen: Mutex::new(0),
            spawn_lock: Default::default(),
            installed: Default::default(),
        }
    }

    /// Closes every worker's stdin.
    pub fn close_all(&self) {
        for w in self.map.lock().unwrap().values_mut() {
            w.stdin = None;
        }
    }
}

/// Closes `app`'s worker stdin, so it exits; the next session starts a new one.
pub fn stop(state: &State, app: &str) {
    if let Some(w) = state.workers.map.lock().unwrap().get_mut(app) {
        w.stdin = None;
    }
}

/// The worker for `app` is, from now on, whatever answers to `token` on `port`: a test's own.
#[cfg(test)]
pub(crate) fn stand_in(state: &State, app: &str, port: u16, token: &str) {
    let stdin = Some(tokio::sync::mpsc::unbounded_channel().0);
    let worker = Worker { gen: 0, port, token: token.into(), stdin, sessions: 0, idle_since: None };
    state.workers.map.lock().unwrap().insert(app.into(), worker);
}

/// No worker is started, or given to a session, until this is dropped.
#[cfg(test)]
pub(crate) async fn hold_starts(state: &State) -> tokio::sync::MutexGuard<'_, ()> {
    state.workers.spawn_lock.lock().await
}

/// Writes one line to `app`'s worker stdin. False when there is no worker or its stdin is closed.
pub fn tell(state: &State, app: &str, line: String) -> bool {
    let map = state.workers.map.lock().unwrap();
    map.get(app).and_then(|w| w.stdin.as_ref()).is_some_and(|tx| tx.send(line + "\n").is_ok())
}

/// The worker keyed `key` had input: every other worker with a live session yields to its device (R1), unless both
/// sessions are the same device (R9: both named, same name). A screen host and the owner's own desktop are two.
fn tell_others(state: &State, key: &str) {
    let Some((_, source)) = state.live_session(key) else { return };
    let from = source.name;
    let line = json!({"cmd": "yield", "by": from.as_deref().unwrap_or("")}).to_string();
    let same = |p: &Peer| from.is_some() && p.name == from;
    for (other, peer) in state.live_sessions() {
        if other != key && !same(&peer) {
            tell(state, &other, line.clone());
        }
    }
}

fn host_bin(state: &State) -> Result<PathBuf> {
    if state.prelogin {
        // Prelogin ignores `RAPP_BIN_DIR` and config paths: only looks beside its own executable.
        let exe = std::env::current_exe().context("current_exe")?;
        let dir = exe.parent().ok_or_else(|| anyhow!("current_exe has no parent"))?;
        let name = if cfg!(windows) { "rapp-host.exe" } else { "rapp-host" };
        let path = dir.join(name);
        if path.is_file() {
            return Ok(path);
        }
        bail!("rapp-host not found beside rapp-service");
    }
    rapp_net::bins::find("rapp-host", state.bin_dir.as_deref()).ok_or_else(|| anyhow!("rapp-host not found"))
}

/// Whether replies without a view work here: `rapp-term` is there on macOS, Linux, or Windows.
fn reply_capable(terminal: bool) -> bool {
    terminal && cfg!(any(unix, windows))
}

/// Installed capabilities, independent of whether a particular session is enabled.
/// Linux can serve terminals and ports without a graphical host worker.
pub fn capabilities(state: &State) -> Value {
    if let Some(pre) = state.prelogin_mode {
        return pre.capabilities();
    }
    let mut caps = capabilities_from(
        host_bin(state).is_ok(),
        rapp_net::bins::find("rapp-term", state.bin_dir.as_deref()).is_some(),
        &state.permissions.lock().unwrap(),
        state.prelogin,
    );
    // The owner's `desktop:` can follow the Mac's screen (`watch_screen`, `hand_over`, `open` with `follow`).
    if crate::screen::follows(state) {
        caps["follows_screen"] = json!(true);
    }
    caps
}

fn capabilities_from(graphical: bool, terminal: bool, perms: &Value, prelogin: bool) -> Value {
    let caps = capabilities_base(graphical, terminal, perms, prelogin);
    let mac = cfg!(target_os = "macos") && perms["platform"].is_null();
    let win = cfg!(windows) && (perms["platform"].is_null() || perms["platform"] == "windows");
    let linux_apps = cfg!(target_os = "linux") && perms["platform"] == "linux" && perms["applications"] == true;
    let caps = with_clip_menu(caps, graphical && !prelogin && (mac || win));
    with_installed(caps, graphical && !prelogin && (mac || win || linux_apps))
}

/// `clip_menu`: the host takes `clipHold` and writes it when its own menu's "Paste" is clicked (macOS and
/// Windows picture sessions; Linux hosts never get it).
fn with_clip_menu(mut caps: Value, supported: bool) -> Value {
    if supported {
        caps["clip_menu"] = json!(true);
    }
    caps
}

/// `installed`: `list_installed` works here (macOS, Windows, and Linux desktop hosts with application capture).
fn with_installed(mut caps: Value, supported: bool) -> Value {
    if supported {
        caps["installed"] = json!(true);
    }
    caps
}

fn capabilities_base(graphical: bool, terminal: bool, perms: &Value, prelogin: bool) -> Value {
    if prelogin {
        return json!({
            "graphical": true,
            "desktop": true,
            "applications": false,
            "terminal": false,
            "ports": false,
        });
    }
    let mut caps = json!({
        "graphical": graphical,
        "terminal": terminal,
        "ports": true,
    });
    // Picture sessions take `clip_set` (write this to your clipboard, no paste key).
    if graphical {
        caps["clip_set"] = json!(true);
    }
    // Only where it works: a missing bit means no.
    if reply_capable(caps["terminal"] == true) {
        caps["reply"] = json!(true);
    }
    // Sessions' handed-over files (res_list/res_dir/res_get/res_put/res_open/res_link) and `rapp term` from another device (term_cmd) go with
    // terminals.
    if terminal {
        caps["res"] = json!(true);
        caps["term_cmd"] = json!(true);
    }
    // Additional fields are advertised only by the new Linux desktop worker;
    // older/native workers retain their existing capability contract.
    #[allow(clippy::if_same_then_else)]
    if perms["platform"] == "linux" {
        caps["desktop"] = json!(true);
        caps["applications"] = json!(perms["applications"] == true);
    } else if perms["platform"] == "windows" {
        caps["desktop"] = json!(true);
        caps["applications"] = json!(perms["applications"] == true);
    }
    caps
}

/// What this device is, for the system mark under its column in B's overview: `macos`, `windows`, `omarchy`,
/// `linux`, else `unknown`. Omarchy is known by its shell config, a system path whoever runs the service.
pub fn os_name() -> &'static str {
    static OS: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    OS.get_or_init(|| os_from(std::env::consts::OS, std::path::Path::new("/usr/share/omarchy/shell").exists()))
}

pub(crate) fn os_from(target: &str, omarchy: bool) -> &'static str {
    match target {
        "macos" => "macos",
        "windows" => "windows",
        "linux" if omarchy => "omarchy",
        "linux" => "linux",
        _ => "unknown",
    }
}

fn client_only_linux(state: &State) -> bool {
    cfg!(target_os = "linux") && state.prelogin_spawner.is_none() && host_bin(state).is_err()
}

/// A `rapp-host` command with the desktop session's environment.
pub(crate) async fn host_command(state: &State) -> Result<Command> {
    let mut command = rapp_net::proc::tokio_command(host_bin(state)?);
    desktop_environment(&mut command).await;
    Ok(command)
}

/// Runs `rapp-host <args> --json` and returns its first non-event JSON line.
async fn run_json(state: &State, args: &[&str]) -> Result<Value> {
    run_json_for(state, args, RUN_WAIT).await
}

async fn run_json_for(state: &State, args: &[&str], wait: Duration) -> Result<Value> {
    if let Some(ref spawner) = state.prelogin_spawner {
        let mut owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
        owned.push("--json".to_string());
        let spawned = crate::prelogin::spawn_host(spawner, owned).await?;
        drop(spawned.stdin);
        let mut lines = BufReader::new(spawned.stdout).lines();
        let found = tokio::time::timeout(wait, async {
            while let Some(l) = lines.next_line().await? {
                if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    if v.is_object() && v.get("event").is_none() {
                        return Ok(v);
                    }
                }
            }
            bail!("rapp-host {} gave no result", args[0])
        })
        .await
        .map_err(|_| anyhow!("rapp-host {} timed out", args[0]))??;
        return Ok(found);
    }
    let mut command = host_command(state).await?;
    let out = command.args(args).arg("--json").stdin(Stdio::null()).kill_on_drop(true).output();
    let out = tokio::time::timeout(wait, out).await.map_err(|_| anyhow!("rapp-host {} timed out", args[0]))??;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v.is_object() && v.get("event").is_none())
        .ok_or_else(|| anyhow!("rapp-host {} gave no result", args[0]))
}

/// `rapp-host lock`: Ok(true) locked now, Ok(false) was already locked, Err with the host's `error`.
pub async fn lock(state: &State) -> Result<bool> {
    let v = run_json(state, &["lock"]).await?;
    if v["ok"] == true {
        return Ok(v["already"] != true);
    }
    Err(anyhow!("{}", v["error"].as_str().unwrap_or("rapp-host lock failed")))
}

fn permissions(v: &Value) -> Value {
    let mut p = json!({"screen_recording": v["screen_recording"] == true, "accessibility": v["accessibility"] == true});
    if v["platform"] == "linux" {
        p["platform"] = json!("linux");
        #[cfg(target_os = "linux")]
        if let Some(apps) = v["applications"].as_bool() {
            p["applications"] = json!(apps);
        }
        if let Some(error) = v["error"].as_str() { p["error"] = json!(error); }
    } else if v["platform"] == "windows" {
        p["platform"] = json!("windows");
        if let Some(apps) = v["applications"].as_bool() {
            p["applications"] = json!(apps);
        }
        if let Some(error) = v["error"].as_str() {
            p["error"] = json!(error);
        }
    }
    p
}

/// `rapp-host check`; with `prompt`, macOS is asked for what is missing, so rApp shows up in System Settings.
/// None when the check itself failed (that says nothing about the permissions).
pub async fn check(state: &State, prompt: bool) -> Option<Value> {
    if state.prelogin_mode.is_some_and(|p| p.occupied) {
        return Some(crate::prelogin::Prelogin::occupied_permissions());
    }
    if client_only_linux(state) { return None; }
    let args: &[&str] = if prompt { &["check", "--prompt"] } else { &["check"] };
    match run_json(state, args).await {
        Ok(v) => Some(permissions(&v)),
        Err(e) => {
            state.log.msg(Lvl::Warn, format!("{e:#}"));
            None
        }
    }
}

/// Checks again and stores the result; a failed check keeps the last known one.
pub async fn refresh_permissions(state: &State, prompt: bool) -> Value {
    if let Some(v) = check(state, prompt).await {
        state.set_permissions(v);
    }
    state.permissions.lock().unwrap().clone()
}

/// Resets rApp's own TCC records (never another app's: only `BUNDLE_ID`), then checks again with a
/// prompt so rApp shows up in System Settings. A `_reset` is true only if tccutil exited 0 and the
/// permission really reads as missing afterwards.
pub async fn reset_permissions(state: &State) -> Value {
    // tccutil is macOS only; Windows has no such records to reset and answers as Linux does.
    if cfg!(any(target_os = "linux", windows)) {
        let perms = refresh_permissions(state, false).await;
        return json!({"screen_recording_reset": false, "accessibility_reset": false, "permissions": perms});
    }
    #[cfg_attr(not(feature = "full"), allow(unused_mut))]
    let mut ran = [false; 2];
    #[cfg(feature = "full")]
    for (i, service) in ["ScreenCapture", "Accessibility"].into_iter().enumerate() {
        let args = ["reset", service, rapp_update::BUNDLE_ID].map(String::from);
        let runner = state.runner.clone();
        let out = tokio::task::spawn_blocking(move || runner.run(rapp_update::runner::TCCUTIL, &args)).await;
        ran[i] = matches!(out, Ok(Ok(o)) if o.code == 0);
    }
    state.log.event(Lvl::Info, "permissions_reset", json!({}));
    let perms = refresh_permissions(state, true).await;
    json!({
        "screen_recording_reset": ran[0] && perms["screen_recording"] != true,
        "accessibility_reset": ran[1] && perms["accessibility"] != true,
        "permissions": perms,
    })
}

/// The shareable apps, plus A's permissions when the host reports them (it stores those too).
pub async fn list_apps(state: &State) -> Result<(Value, Option<Value>)> {
    if let Some(pre) = state.prelogin_mode {
        if pre.occupied {
            let p = crate::prelogin::Prelogin::occupied_permissions();
            state.set_permissions(p.clone());
            return Ok((json!([]), Some(p)));
        }
        let perms = check(state, false).await;
        if let Some(p) = &perms {
            state.set_permissions(p.clone());
        }
        return Ok((json!([]), perms));
    }
    if client_only_linux(state) { return Ok((json!([]), None)); }
    let v = run_json(state, &["list-apps"]).await?;
    let perms = v.get("permissions").filter(|p| p.is_object()).map(permissions);
    if let Some(p) = &perms {
        state.set_permissions(p.clone());
    }
    Ok((v["apps"].clone(), perms))
}

/// How long a `list-installed` answer is kept: reading the app folders and Spotlight takes most of a second.
const INSTALLED_KEEP: Duration = Duration::from_secs(60);

/// The most installed apps sent (the most recently used first, as the host orders them): keeps the reply well under
/// the 64 KiB line limit.
pub(crate) const INSTALLED_MAX: usize = 300;

/// The apps of a `list-installed` answer, cut to `INSTALLED_MAX`; the host's `error` when it cannot list them.
pub(crate) fn installed_apps(v: &Value) -> Result<Value> {
    if let Some(apps) = v["apps"].as_array() {
        return Ok(Value::Array(apps.iter().take(INSTALLED_MAX).cloned().collect()));
    }
    Err(anyhow!("{}", v["error"].as_str().unwrap_or("rapp-host list-installed gave no apps")))
}

/// The apps installed on this device, running or not (plan 2026-12-04-rapp-installed-apps), at most a minute old.
pub async fn list_installed(state: &State) -> Result<Value> {
    if state.prelogin_mode.is_some() || state.prelogin {
        bail!("not supported before login");
    }
    if client_only_linux(state) {
        bail!("not supported");
    }
    let mut kept = state.workers.installed.lock().await;
    if let Some((_, apps)) = kept.as_ref().filter(|(at, _)| at.elapsed() < INSTALLED_KEEP) {
        return Ok(apps.clone());
    }
    let apps = installed_apps(&run_json(state, &["list-installed"]).await?)?;
    *kept = Some((Instant::now(), apps.clone()));
    Ok(apps)
}

/// Whether this device has `rapp-host` at all.
pub(crate) fn host_found(state: &State) -> bool {
    host_bin(state).is_ok()
}

/// `rapp-host app` did not start: it was asked nothing.
#[derive(Debug)]
pub(crate) struct NotStarted;

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("rapp-host app did not start")
    }
}

impl std::error::Error for NotStarted {}

/// The longest first line taken from `rapp-host app`: a reply is far shorter.
const APP_LINE_MAX: u64 = 1 << 20;

/// `rapp-host app` (`crate::app_cmd`) with `request` on its stdin, which is then closed: the first line it prints (at most
/// [`APP_LINE_MAX`] bytes; what follows is read to the end and thrown away), as JSON, and its exit code. After `wait` it is killed. Neither the request
/// nor the reply goes into any log: they have the words sent and read. The error is [`NotStarted`] when it was asked nothing.
pub(crate) async fn run_app(state: &State, request: &Value, wait: Duration) -> Result<(Value, i32)> {
    use tokio::io::AsyncReadExt;
    let mut command = host_command(state).await.map_err(|_| anyhow::Error::new(NotStarted))?;
    command.arg("app").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let mut child = command.spawn().map_err(|_| anyhow::Error::new(NotStarted))?;
    let (mut stdin, stdout) = child.stdin.take().zip(child.stdout.take()).ok_or_else(|| anyhow!("rapp-host app has no pipes"))?;
    let request = request.to_string();
    // One that ends before it has read all of it says so in its reply.
    let give = async move {
        let _ = stdin.write_all(request.as_bytes()).await;
        let _ = stdin.shutdown().await;
    };
    // What follows the line is taken too, and thrown away: a host that writes more is not stopped by a closed pipe.
    let take = async move {
        let (mut line, mut out) = (Vec::new(), BufReader::new(stdout));
        (&mut out).take(APP_LINE_MAX).read_until(b'\n', &mut line).await?;
        tokio::io::copy(&mut out, &mut tokio::io::sink()).await?;
        Ok::<_, std::io::Error>(line)
    };
    let ran = async move {
        let ((), line) = tokio::join!(give, take);
        let line = line?;
        Ok::<_, std::io::Error>((line, child.wait().await?))
    };
    let (line, status) = tokio::time::timeout(wait, ran).await.map_err(|_| anyhow!("rapp-host app timed out"))??;
    let code = status.code().ok_or_else(|| anyhow!("rapp-host app was stopped"))?;
    if line.len() as u64 >= APP_LINE_MAX && !line.ends_with(b"\n") {
        bail!("rapp-host app said too much");
    }
    let reply = serde_json::from_slice(&line).map_err(|_| anyhow!("rapp-host app gave no reply"))?;
    Ok((reply, code))
}

/// How long `rapp-host open-file` may take: it waits 20 s for the app itself.
const OPEN_FILE_WAIT: Duration = Duration::from_secs(25);

/// Whether `open_file` works here: macOS, Linux and Windows hosts open files.
pub fn opens_files(state: &State) -> bool {
    cfg!(any(target_os = "macos", target_os = "linux", windows)) && !state.prelogin && host_bin(state).is_ok()
}

/// Opens the file at `path` with this device's default app for it: `{"app","name"}`, or why not, in words without the
/// path. Whether it may be opened is the caller's to check (`res::there`).
pub async fn open_file(state: &State, path: &str) -> Result<Value, &'static str> {
    let v = run_json_for(state, &["open-file", path], OPEN_FILE_WAIT).await.map_err(|_| "failed")?;
    match (v["app"].as_str(), v["name"].as_str(), v["error"].as_str()) {
        (Some(app), Some(name), None) => Ok(json!({"app": app, "name": name})),
        (.., Some("no app")) => Err("no app"),
        (.., Some("runnable")) => Err("runnable"),
        _ => Err("failed"),
    }
}

/// A viewing session counted on a worker (`start_session`).
pub struct Opened {
    pub port: u16,
    pub token: String,
    /// The worker's key, for `tell` and `end_session`: the app, or `screen@<uid>` for a screen host.
    pub key: String,
    /// The generation of the worker it is counted on, for `end_counted`: a later worker under the same key keeps its
    /// own count.
    pub gen: u64,
    /// The screen the session was routed on, when it follows the screen (`crate::screen`).
    pub follows: Option<crate::screen::Screen>,
}

/// The worker key of the capture-only host in session `uid` (0: the login window).
pub(crate) fn screen_key(uid: u32) -> String {
    format!("{SCREEN_PREFIX}{uid}")
}

const SCREEN_PREFIX: &str = "screen@";

/// How long a screen host may take to start: the GUI shows the owner's own desktop after 5 s (spec §4).
const SCREEN_START_WAIT: Duration = Duration::from_secs(5);

/// The worker for `app` (`follow`: whatever is on the Mac's screen, opt-in; else the owner's own), starting one if
/// needed; counts a session.
pub async fn start_session(state: &Arc<State>, app: &str, follow: bool) -> Result<Opened> {
    let (route, follows) = crate::screen::choose(state, app, follow).await;
    let key = match route {
        crate::screen::Route::Own => app.to_string(),
        crate::screen::Route::ScreenHost(uid) => screen_key(uid),
    };
    let start = match route {
        crate::screen::Route::Own => Start::App,
        crate::screen::Route::ScreenHost(uid) => Start::Screen(uid),
    };
    let (port, token, gen) = start_worker(state, &key, start).await?;
    Ok(Opened { port, token, key, gen, follows })
}

/// What a new worker is.
#[derive(Clone, Copy)]
enum Start {
    /// This service's own worker for the app (its key).
    App,
    /// The capture-only host in session `uid`, from the screen-only daemon.
    Screen(u32),
}

/// Port and token of the worker for `app`, starting one if needed; counts a session, and gives the generation of
/// the worker it is counted on, for `end_counted`.
pub async fn start_counted(state: &Arc<State>, app: &str) -> Result<(u16, String, u64)> {
    start_worker(state, app, Start::App).await
}

async fn start_worker(state: &Arc<State>, app: &str, start: Start) -> Result<(u16, String, u64)> {
    if let (Some(pre), Start::App) = (state.prelogin_mode, start) {
        pre.allows_app(app).map_err(|why| anyhow!("{why}"))?;
    }
    if app != TERM && client_only_linux(state) {
        bail!("graphical sessions are not supported on this device");
    }
    let w = &state.workers;
    let _guard = w.spawn_lock.lock().await;
    if let Some(wk) = w.map.lock().unwrap().get_mut(app).filter(|wk| wk.stdin.is_some()) {
        wk.sessions += 1;
        wk.idle_since = None;
        return Ok((wk.port, wk.token.clone(), wk.gen));
    }
    let gen = {
        let mut g = w.next_gen.lock().unwrap();
        *g += 1;
        *g
    };
    let (port, token, stdin) = match start {
        Start::App => spawn(state, app, gen).await?,
        Start::Screen(uid) => spawn_screen_host(state, uid, gen).await?,
    };
    let worker = Worker { gen, port, token: token.clone(), stdin: Some(stdin), sessions: 1, idle_since: None };
    w.map.lock().unwrap().insert(app.to_string(), worker);
    Ok((port, token, gen))
}

/// Closes the stdin of every screen host but the one of session `keep`: the screen moved away from them.
pub(crate) fn stop_screen_hosts(state: &State, keep: Option<u32>) {
    let keep = keep.map(screen_key);
    for (key, w) in state.workers.map.lock().unwrap().iter_mut() {
        if key.starts_with(SCREEN_PREFIX) && Some(key) != keep.as_ref() {
            w.stdin = None;
        }
    }
}

/// The arguments of a capture-only screen host: its input leaves on stdout as `post` lines (`--relay-input`). The
/// token comes in its environment (`RAPP_TOKEN`, which the daemon is given apart), not on its command line where
/// `ps` shows it to everyone.
fn screen_host_args() -> Vec<String> {
    ["serve", "--app", crate::screen::DESKTOP, "--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN", "--json", "--relay-input"]
        .map(String::from)
        .to_vec()
}

/// Starts the capture-only host in session `uid` through the screen-only daemon, within `SCREEN_START_WAIT`. The
/// daemon's own words (`login window not ready`) are the error, so B can show them.
async fn spawn_screen_host(state: &Arc<State>, uid: u32, gen: u64) -> Result<(u16, String, UnboundedSender<String>)> {
    let token = random_hex(16);
    let started = async {
        let env = vec![("RAPP_TOKEN".to_string(), token.clone())];
        let spawner = crate::screen::spawner(state, uid, env)?;
        let spawned = crate::prelogin::spawn_host(&spawner, screen_host_args()).await?;
        let key = screen_key(uid);
        let port = run_spawned(state, spawned, crate::screen::DESKTOP, &key, gen, Some(uid)).await?;
        anyhow::Ok(port)
    };
    let (port, stdin) = tokio::time::timeout(SCREEN_START_WAIT, started).await.map_err(|_| anyhow!("screen host did not start"))??;
    Ok((port, token, stdin))
}

/// Ends a session `start_counted` (or `start_session`: `Opened::key`, `Opened::gen`) counted on worker `gen`; nothing when that worker is gone (a later one keeps
/// its own count).
pub fn end_counted(state: &Arc<State>, app: &str, gen: u64) {
    end(state, app, Some(gen))
}

fn end(state: &Arc<State>, app: &str, gen: Option<u64>) {
    let mut map = state.workers.map.lock().unwrap();
    let Some(wk) = map.get_mut(app).filter(|wk| gen.is_none_or(|g| wk.gen == g)) else { return };
    wk.sessions = wk.sessions.saturating_sub(1);
    if wk.sessions == 0 {
        wk.idle_since = Some(Instant::now());
        let (state, app, gen) = (state.clone(), app.to_string(), wk.gen);
        tokio::spawn(async move {
            tokio::time::sleep(state.workers.idle).await;
            let mut map = state.workers.map.lock().unwrap();
            if let Some(wk) = map.get_mut(&app).filter(|wk| wk.gen == gen) {
                if wk.idle_since.is_some_and(|t| t.elapsed() >= state.workers.idle) {
                    wk.stdin = None;
                }
            }
        });
    }
}

/// The program for `app`'s worker, its arguments and its stderr tag: `rapp-term` for `TERM`, else `rapp-host`.
fn worker_cmd(state: &State, app: &str) -> (&'static str, Vec<String>, Value) {
    let listen = ["--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN"];
    if app == TERM {
        let mut args: Vec<String> = ["serve"].into_iter().chain(listen).map(String::from).collect();
        args.extend(["--config".into(), crate::term::path(state).to_string_lossy().into_owned(), "--json".into()]);
        return ("rapp-term", args, json!({"src": "term"}));
    }
    let args = ["serve", "--app", app].into_iter().chain(listen).chain(["--json"]).map(String::from).collect();
    ("rapp-host", args, json!({"src": "host", "app": app}))
}

async fn spawn(state: &Arc<State>, app: &str, gen: u64) -> Result<(u16, String, UnboundedSender<String>)> {
    let token = random_hex(16);
    if let Some(ref spawner) = state.prelogin_spawner {
        let args: Vec<String> = [
            "serve",
            "--app",
            app,
            "--bind",
            "127.0.0.1",
            "--port",
            "0",
            "--token",
            &token,
            "--json",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let spawned = crate::prelogin::spawn_host(spawner, args).await.context("spawn-host rapp-host")?;
        let (port, tx) = run_spawned(state, spawned, app, app, gen, None).await?;
        return Ok((port, token, tx));
    }
    let (name, args, tag) = worker_cmd(state, app);
    let bin = rapp_net::bins::find(name, state.bin_dir.as_deref()).ok_or_else(|| anyhow!("{name} not found"))?;
    let mut command = rapp_net::proc::tokio_command(bin);
    desktop_environment(&mut command).await;
    let mut child = command.args(args)
        .env("RAPP_TOKEN", &token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| format!("start {name}"))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stderr = child.stderr.take().expect("piped stderr");
    pipe_lines(state.log.clone(), stderr, tag);
    let mut lines = BufReader::new(child.stdout.take().expect("piped stdout")).lines();
    let port = tokio::time::timeout(START_WAIT, async {
        while let Some(l) = lines.next_line().await? {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            match v["event"].as_str() {
                Some("listening") => return v["port"].as_u64().map(|p| p as u16).context("listening without port"),
                Some("exit") => bail!("{name} exited: {}", v["reason"].as_str().unwrap_or("?")),
                _ => {}
            }
        }
        bail!("{name} exited before listening")
    })
    .await
    .map_err(|_| anyhow!("{name} did not start"))??;

    // One task owns the worker's stdin (R16): when every sender is gone it drains what is
    // queued, then drops stdin, so the worker sees EOF.
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(l) = rx.recv().await {
            if stdin.write_all(l.as_bytes()).await.is_err() {
                break;
            }
        }
    });

    let (state, app) = (state.clone(), app.to_string());
    tokio::spawn(async move {
        let mut said = None;
        let mut blocked_logged: HashMap<u64, Instant> = HashMap::new();
        while let Ok(Some(l)) = lines.next_line().await {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            match v["event"].as_str() {
                Some("exit") => said = Some(v),
                Some(ev @ ("transfer" | "rejected" | "unlock")) => transcribe(&state, &app, ev, &v),
                Some("input") => {
                    state.activity.touch();
                    tell_others(&state, &app);
                }
                // Remote use that tells no one else (a text terminal's keys).
                Some("activity") => state.activity.touch(),
                Some("input_blocked") => log_blocked(&state, &app, &v, &mut blocked_logged),
                Some("ended") if app == TERM => crate::term::ended(&state, &v),
                Some("session") if v["state"] == "ended" => {
                    if let Some(by) = taken_over_by(v["reason"].as_str().unwrap_or("")) {
                        state.mark_taken_over(&app, by);
                    }
                }
                _ => {}
            }
        }
        let status = child.wait().await.ok().and_then(|s| s.code());
        let code = said.as_ref().and_then(|v| v["code"].as_i64()).or(status.map(i64::from));
        let reason = said.as_ref().and_then(|v| v["reason"].as_str()).unwrap_or("exited").to_string();
        let lvl = if code == Some(0) { Lvl::Info } else { Lvl::Warn };
        state.log.event(lvl, "worker_exit", json!({"app": app, "code": code, "reason": reason}));
        let mut map = state.workers.map.lock().unwrap();
        if map.get(&app).is_some_and(|w| w.gen == gen) {
            map.remove(&app);
        }
    });
    Ok((port, token, tx))
}

/// Waits for a host started through a spawner (`spawn-host`, `spawn-screen-host`) to listen, then follows its stdout:
/// `app` is what its sessions opened, `key` its place among the workers. `relay`: a screen host of that session,
/// whose `post` lines go on to `rapp-host screen` (never into a log).
async fn run_spawned(
    state: &Arc<State>,
    spawned: crate::prelogin::SpawnedHost,
    app: &str,
    key: &str,
    gen: u64,
    relay: Option<u32>,
) -> Result<(u16, UnboundedSender<String>)> {
    let mut stdin = spawned.stdin;
    pipe_lines(state.log.clone(), spawned.stderr, json!({"src": "host", "app": key}));
    let mut lines = BufReader::new(spawned.stdout).lines();
    let port = tokio::time::timeout(START_WAIT, async {
        while let Some(l) = lines.next_line().await? {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            match v["event"].as_str() {
                Some("listening") => {
                    return v["port"].as_u64().map(|p| p as u16).context("listening without port");
                }
                Some("exit") => bail!("rapp-host exited: {}", v["reason"].as_str().unwrap_or("?")),
                _ => {}
            }
        }
        bail!("rapp-host exited before listening")
    })
    .await
    .map_err(|_| anyhow!("rapp-host did not start"))??;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(l) = rx.recv().await {
            if stdin.write_all(l.as_bytes()).await.is_err() {
                break;
            }
        }
    });

    let (state, app, key) = (state.clone(), app.to_string(), key.to_string());
    let wait_fut = spawned.wait;
    tokio::spawn(async move {
        let mut said = None;
        let mut blocked_logged: HashMap<u64, Instant> = HashMap::new();
        while let Ok(Some(l)) = lines.next_line().await {
            let v: Value = serde_json::from_str(&l).unwrap_or_default();
            match v["event"].as_str() {
                Some("exit") => said = Some(v),
                // Keys and clicks for the screen (a password among them): on to `rapp-host screen`, nowhere else.
                Some("post") => {
                    if let Some(uid) = relay {
                        crate::screen::post(&state, uid, &v["data"]);
                    }
                }
                Some(ev @ ("transfer" | "rejected" | "unlock")) => transcribe(&state, &key, ev, &v),
                Some("input") => {
                    state.activity.touch();
                    tell_others(&state, &key);
                }
                Some("activity") => state.activity.touch(),
                #[cfg(feature = "full")]
                Some("probing") => crate::peek::marked(&app, v["port"].as_u64()),
                Some("input_blocked") => log_blocked(&state, &key, &v, &mut blocked_logged),
                Some("session") if v["state"] == "ended" => {
                    if let Some(by) = taken_over_by(v["reason"].as_str().unwrap_or("")) {
                        state.mark_taken_over(&key, by);
                    }
                }
                _ => {}
            }
        }
        let status = wait_fut.await;
        let code = said.as_ref().and_then(|v| v["code"].as_i64()).or(status.map(i64::from));
        let reason = said.as_ref().and_then(|v| v["reason"].as_str()).unwrap_or("exited").to_string();
        let lvl = if code == Some(0) { Lvl::Info } else { Lvl::Warn };
        state.log.event(lvl, "worker_exit", json!({"app": key, "code": code, "reason": reason}));
        let mut map = state.workers.map.lock().unwrap();
        if map.get(&key).is_some_and(|w| w.gen == gen) {
            map.remove(&key);
        }
    });
    Ok((port, tx))
}

/// A systemd service may precede graphical login or outlive a compositor restart.
/// Query the user manager off the async runtime before every desktop-worker launch.
async fn desktop_environment(command: &mut Command) {
    #[cfg(target_os = "linux")]
    if let Ok(env) = tokio::task::spawn_blocking(rapp_term::pty::launch::desktop_env).await {
        command.envs(env);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}

/// A worker's session-ended reason `taken over by N` → Some(Some(N)), `taken over` → Some(None).
fn taken_over_by(reason: &str) -> Option<Option<String>> {
    if reason == "taken over" {
        return Some(None);
    }
    let name = rapp_net::log::clean_name(reason.strip_prefix("taken over by ")?);
    Some(Some(name).filter(|n| !n.is_empty()))
}

/// `input_blocked {app, sid, by}` for the app's live session, at most once a minute per session
/// (R11). Nothing else from the event is copied.
fn log_blocked(state: &State, app: &str, v: &Value, logged: &mut HashMap<u64, Instant>) {
    let Some((sid, _)) = state.live_session(app) else { return };
    let now = Instant::now();
    logged.retain(|_, t| now.duration_since(*t) < BLOCKED_EVERY);
    if logged.contains_key(&sid) {
        return;
    }
    logged.insert(sid, now);
    let by = v["by"].as_str().map(rapp_net::log::clean_name).unwrap_or_default();
    state.log.event(Lvl::Info, "input_blocked", json!({"app": app, "sid": sid, "by": by}));
}

/// A worker's `transfer` / `rejected` / `unlock` stdout event as a log line, tagged with the app's current session.
/// Only the named fields are copied, so nothing the host adds later can carry content into the log.
fn transcribe(state: &State, app: &str, ev: &str, v: &Value) {
    let mut fields = json!({"app": app});
    for k in ["dir", "kind", "bytes", "name", "reason"] {
        if let Some(x) = v.get(k) {
            fields[k] = x.clone();
        }
    }
    if let Some(sid) = state.session_for(app) {
        fields["sid"] = json!(sid);
    }
    let lvl = if ev == "rejected" { Lvl::Warn } else { Lvl::Info };
    state.log.event(lvl, ev, fields);
}

#[cfg(test)]
mod screen_host_tests {
    use super::{screen_host_args, screen_key};

    /// The screen-only daemon starts only a relay-input `serve` (Task 4's rule); the token is in its environment.
    #[test]
    fn screen_host_args_relay_input() {
        assert_eq!(
            screen_host_args(),
            ["serve", "--app", "desktop:", "--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN", "--json", "--relay-input"]
        );
    }

    #[test]
    fn screen_hosts_are_keyed_by_session() {
        assert_eq!(screen_key(0), "screen@0");
        assert_eq!(screen_key(502), "screen@502");
        // Never an app's key: those are bundle ids, `desktop:…` and `term:…`.
        assert!(!rapp_term::id::is_term(&screen_key(0)));
    }
}

#[cfg(test)]
mod reply_cap_tests {
    use super::reply_capable;

    #[test]
    fn capabilities_has_reply_when_terminal() {
        assert_eq!(reply_capable(true), cfg!(any(unix, windows)));
        assert!(!reply_capable(false));
    }
}

#[cfg(test)]
mod os_tests {
    use super::{os_from, os_name};

    #[test]
    fn os_from_maps_targets() {
        assert_eq!(os_from("macos", false), "macos");
        assert_eq!(os_from("windows", false), "windows");
        assert_eq!(os_from("linux", false), "linux");
        assert_eq!(os_from("linux", true), "omarchy");
        assert_eq!(os_from("macos", true), "macos");
        assert_eq!(os_from("freebsd", false), "unknown");
    }

    #[test]
    fn os_name_is_this_build() {
        assert_eq!(os_name(), os_name());
        assert!(["macos", "windows", "linux", "omarchy"].contains(&os_name()), "{}", os_name());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_permissions_preserve_applications_flag() {
        use super::permissions;
        use serde_json::json;
        let yes = permissions(&json!({"screen_recording": true, "accessibility": true, "platform": "linux", "applications": true}));
        assert_eq!(yes["applications"], json!(true));
        let no = permissions(&json!({"screen_recording": true, "accessibility": true, "platform": "linux", "applications": false}));
        assert_eq!(no["applications"], json!(false));
    }

    #[test]
    fn windows_permissions_keep_applications() {
        use super::permissions;
        use serde_json::json;
        let ok = permissions(&json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "windows",
            "applications": true,
        }));
        assert_eq!(ok, json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "windows",
            "applications": true,
        }));
        let err = permissions(&json!({
            "screen_recording": false,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
            "error": "no display",
        }));
        assert_eq!(err, json!({
            "screen_recording": false,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
            "error": "no display",
        }));
    }

    #[test]
    fn windows_capabilities_report_desktop_and_applications() {
        use super::capabilities_from;
        use serde_json::json;
        let perms = json!({"platform": "windows", "applications": true});
        let caps = capabilities_from(true, true, &perms, false);
        assert_eq!(caps["graphical"], json!(true));
        assert_eq!(caps["desktop"], json!(true));
        assert_eq!(caps["applications"], json!(true));
        assert_eq!(caps["terminal"], json!(true));
        assert_eq!(caps["ports"], json!(true));
    }

    #[test]
    fn linux_arm_is_unchanged() {
        use super::{capabilities_from, permissions};
        use serde_json::json;
        let p = permissions(&json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "linux",
            "applications": true,
            "error": "no display",
        }));
        assert_eq!(p["platform"], json!("linux"));
        assert_eq!(p["error"], json!("no display"));
        assert_eq!(p.get("applications").is_some(), cfg!(target_os = "linux"));
        let caps = capabilities_from(true, false, &p, false);
        assert_eq!(caps["desktop"], json!(true));
        assert_eq!(caps["applications"], json!(cfg!(target_os = "linux")));
    }

    /// Installed apps are listed on macOS, Windows, and Linux hosts with application capture.
    #[test]
    fn installed_only_on_a_graphical_mac() {
        use super::capabilities_from;
        use serde_json::json;
        let caps = capabilities_from(true, true, &json!({}), false);
        assert_eq!(caps.get("installed").cloned(), cfg!(any(target_os = "macos", windows)).then(|| json!(true)));
        let linux_apps = json!({"platform": "linux", "applications": true});
        assert_eq!(
            capabilities_from(true, true, &linux_apps, false).get("installed").cloned(),
            cfg!(target_os = "linux").then(|| json!(true))
        );
        let linux_desktop_only = json!({"platform": "linux", "applications": false});
        assert!(capabilities_from(true, true, &linux_desktop_only, false).get("installed").is_none());
        assert!(capabilities_from(false, true, &json!({}), false).get("installed").is_none());
        assert!(capabilities_from(true, true, &json!({}), true).get("installed").is_none());
        let windows = json!({"platform": "windows", "applications": true});
        assert_eq!(capabilities_from(true, true, &windows, false).get("installed").cloned(), cfg!(windows).then(|| json!(true)));
    }

    #[test]
    fn installed_list_is_cut_to_its_most_recent() {
        use super::{installed_apps, INSTALLED_MAX};
        use serde_json::json;
        let many: Vec<_> = (0..INSTALLED_MAX + 5).map(|i| json!({"app": format!("x.{i}"), "name": "N"})).collect();
        let v = installed_apps(&json!({"apps": many})).unwrap();
        assert_eq!(v.as_array().unwrap().len(), INSTALLED_MAX);
        assert_eq!(v[0]["app"], "x.0");
        // A host that cannot list them says why.
        let e = installed_apps(&json!({"ok": false, "error": "not supported"})).unwrap_err();
        assert_eq!(e.to_string(), "not supported");
        assert!(installed_apps(&json!({"what": 1})).is_err());
    }

    #[test]
    fn res_capability_follows_terminal() {
        use super::capabilities_from;
        use serde_json::json;
        assert_eq!(capabilities_from(true, true, &json!({}), false)["res"], true);
        assert!(capabilities_from(true, false, &json!({}), false).get("res").is_none());
        assert!(capabilities_from(true, true, &json!({}), true).get("res").is_none());
    }

    #[test]
    fn term_cmd_capability_follows_terminal() {
        use super::capabilities_from;
        use serde_json::json;
        assert_eq!(capabilities_from(false, true, &json!({}), false)["term_cmd"], true);
        assert!(capabilities_from(true, false, &json!({}), false).get("term_cmd").is_none());
        assert!(capabilities_from(true, true, &json!({}), true).get("term_cmd").is_none());
    }

    #[test]
    fn clip_set_capability_follows_the_picture() {
        use super::capabilities_from;
        use serde_json::json;
        assert_eq!(capabilities_from(true, false, &json!({}), false)["clip_set"], true);
        assert!(capabilities_from(false, true, &json!({}), false).get("clip_set").is_none());
        assert!(capabilities_from(true, true, &json!({}), true).get("clip_set").is_none());
    }

    #[test]
    fn sf_261212_06_clip_menu_on_mac_and_windows_pictures_only() {
        use super::capabilities_from;
        use serde_json::json;
        let here = cfg!(any(target_os = "macos", windows)).then(|| json!(true));
        assert_eq!(capabilities_from(true, false, &json!({}), false).get("clip_menu").cloned(), here);
        assert!(capabilities_from(false, true, &json!({}), false).get("clip_menu").is_none());
        assert!(capabilities_from(true, true, &json!({}), true).get("clip_menu").is_none());
        let windows = json!({"platform": "windows", "applications": true});
        assert_eq!(capabilities_from(true, true, &windows, false).get("clip_menu").cloned(), cfg!(windows).then(|| json!(true)));
        // Linux hosts, even with application capture, never take it.
        let linux = json!({"platform": "linux", "applications": true});
        assert!(capabilities_from(true, true, &linux, false).get("clip_menu").is_none());
    }

    #[test]
    fn prelogin_capabilities_are_fixed() {
        use super::capabilities_from;
        use serde_json::json;
        let perms = json!({"platform": "windows", "applications": true});
        let caps = capabilities_from(true, true, &perms, true);
        assert_eq!(caps, json!({
            "graphical": true,
            "desktop": true,
            "applications": false,
            "terminal": false,
            "ports": false,
        }));
    }
}
