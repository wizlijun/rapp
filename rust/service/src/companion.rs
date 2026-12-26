//! Companion services: programs `rapp-service` runs next to itself when `services.json` turns
//! them on. For now there is one, the center service (`rapp-center`).
//!
//! On: the program is started (`kill_on_drop`), asked `GET /v1/health` every 200 ms for at most
//! 5 s, then its port is shared (kind `"state"`) and it becomes this device's own sink. A start
//! that fails, or a crash later, is tried again after `outbox::backoff`; a run of 60 s resets it.
//! While it is tried again it stays this device's sink, so the outboxes wait and resend.
//! Off: the program is stopped, it is no sink any more, and its share is taken back: removed when
//! the companion made it, only unmarked when the user had shared the port (`take_back`).
//! `rapp-service` never links `rapp-center`: it only starts the program.

use crate::forward::{admit, Caller};
use crate::host::settings::Said;
use crate::outbox::send;
use crate::sharing::{self, Allow, By};
use crate::sink;
use crate::state::{Peer, State};
use rapp_net::line::err;
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::process::Child;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;

/// A program rApp can run beside itself.
pub struct Companion {
    /// The IPC `name` and the `name` in its log events.
    pub name: &'static str,
    /// Its key in `services.json`.
    pub key: &'static str,
    /// The key an older version wrote: read when `key` is not there, removed on the next write.
    pub old_key: Option<&'static str>,
    pub program: &'static str,
    /// The port it listens on unless `services.json` says another.
    pub port: u16,
    /// The `kind` its share carries.
    pub kind: &'static str,
    /// The note of its share, unless the port was shared already.
    pub note: &'static str,
    /// The note an older version gave its share: such a share is still the companion's own.
    pub old_note: Option<&'static str>,
}

pub const TABLE: &[Companion] = &[Companion {
    name: "state",
    key: "center",
    old_key: Some("state"),
    program: "rapp-center", port: 8102, kind: "state", note: "中心服务",
    old_note: Some("状态服务"),
}];

/// In the device's `local/` (its home).
const FILE: &str = "services.json";
/// The health check is tried this often after a start ...
const PROBE_EVERY: Duration = Duration::from_millis(200);
/// ... for at most this long.
const READY_WAIT: Duration = Duration::from_secs(5);
/// One health check (connect and answer).
const PROBE_WAIT: Duration = Duration::from_millis(500);
/// A program that ends this soon after its start, saying its address is in use, found the port taken.
const QUICK_EXIT: Duration = Duration::from_secs(1);
/// A run this long is stable: the backoff starts over.
const STABLE: Duration = Duration::from_secs(60);
/// `stored` asks the running service this long at most.
const STORED_WAIT: Duration = Duration::from_secs(3);
/// The most of `/v1/state` read for `stored`.
const STORED_MAX: usize = 8 << 20;
/// `set` waits this long at most for a start to succeed or fail.
const SET_WAIT: Duration = Duration::from_secs(7);

/// macOS: how far past its first port the center moves while other accounts' centers hold the
/// ports (8102 → 8117, multi-account design §3.4).
#[cfg(target_os = "macos")]
const CENTER_SHIFTS: u16 = 15;
/// macOS: tells whether a port is held by a process of this user.
#[cfg(target_os = "macos")]
const LSOF: &str = "/usr/sbin/lsof";

/// One entry of `services.json`. Only `on` must be there.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct ServiceCfg {
    pub on: bool,
    pub port: Option<u16>,
    pub store: Option<String>,
    pub keep_days: Option<u64>,
    pub keep_events: Option<usize>,
}

/// The command line of `rapp-center` for `c`: the data in `data` unless the store is `"memory"`.
pub fn args(c: &ServiceCfg, data: &Path) -> Vec<String> {
    let mut a = vec!["--port".to_string(), c.port.unwrap_or(TABLE[0].port).to_string()];
    if c.store.as_deref() != Some("memory") {
        a.extend(["--data".to_string(), data.to_string_lossy().into_owned()]);
    }
    a.extend(["--keep-days".to_string(), c.keep_days.unwrap_or(7).to_string()]);
    a.extend(["--keep-events".to_string(), c.keep_events.unwrap_or(1000).to_string()]);
    a
}

/// Where `rapp-center` keeps its data: `<home>/center`. An older version's `<home>/state` is moved
/// there when `center` is not there yet; when both are, `state` is left alone. Err (`<home>/state`,
/// why) when the move fails: the data stays where it is and is used from there.
pub fn data_dir(home: &Path) -> Result<PathBuf, (PathBuf, String)> {
    let (old, new) = (home.join("state"), home.join("center"));
    if new.exists() || !old.exists() {
        return Ok(new);
    }
    match std::fs::rename(&old, &new) {
        Ok(()) => Ok(new),
        Err(e) => Err((old, e.kind().to_string())),
    }
}

/// What a companion is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Off,
    /// Started, not answering yet.
    Starting,
    /// Answering its health check.
    Running,
    /// Failed or ended; tried again after the backoff.
    Waiting,
}

/// The supervisor of a companion that is on.
struct Run {
    task: JoinHandle<()>,
    stop: Arc<Notify>,
    retry: Arc<Notify>,
}

#[derive(Default)]
struct Slot {
    on: bool,
    /// The entry it was (or will be) started with.
    cfg: ServiceCfg,
    phase: Phase,
    /// Why the last start failed (Chinese, for the user, with its code).
    error: Option<Said>,
    /// The running program's pid.
    pid: Option<u32>,
    run: Option<Run>,
}

/// The companions of this service.
pub struct Companions {
    slots: Mutex<HashMap<&'static str, Slot>>,
    /// Bumped on every phase change.
    changed: watch::Sender<u64>,
    /// One `set` at a time.
    setting: tokio::sync::Mutex<()>,
}

impl Default for Companions {
    fn default() -> Self {
        Self::new()
    }
}

impl Companions {
    pub fn new() -> Companions {
        Companions { slots: Mutex::new(HashMap::new()), changed: watch::channel(0).0, setting: tokio::sync::Mutex::new(()) }
    }

    fn with<R>(&self, name: &'static str, f: impl FnOnce(&mut Slot) -> R) -> R {
        f(self.slots.lock().unwrap().entry(name).or_default())
    }

    /// The ports of the companions that are on, for `rapp who scan` (they are rApp's, not the user's).
    pub(crate) fn ports(&self) -> Vec<u16> {
        TABLE.iter().filter_map(|c| self.with(c.name, |s| s.on.then(|| s.cfg.port.unwrap_or(c.port)))).collect()
    }

    fn bump(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// Stops every companion now, without waiting: for `Service::stop`, after which the process
    /// may exit at once (a drop would come too late to end the programs).
    pub fn stop_all(&self) {
        for slot in self.slots.lock().unwrap().values_mut() {
            if let Some(run) = slot.run.take() {
                run.task.abort();
            }
            #[cfg(unix)]
            if let Some(pid) = slot.pid.take().and_then(|p| i32::try_from(p).ok()) {
                // SAFETY: kill(2) on a pid this service started; no memory is involved.
                unsafe {
                    libc::kill(pid, libc::SIGTERM);
                }
            }
            slot.phase = Phase::Off;
        }
    }
}

fn find(name: &str) -> Option<&'static Companion> {
    TABLE.iter().find(|c| c.name == name)
}

/// `services.json` as a map: an empty one when there is none. Err (why, for the log) when it is
/// not a JSON object or an entry of [`TABLE`] in it is not a [`ServiceCfg`].
fn read_file(home: &Path) -> Result<Map<String, Value>, Value> {
    let bytes = match std::fs::read(home.join(FILE)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(json!({"why": "read", "error": e.kind().to_string()})),
    };
    let map = match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(m)) => m,
        Ok(_) => return Err(json!({"why": "not an object"})),
        Err(e) => return Err(json!({"why": "json", "line": e.line(), "column": e.column()})),
    };
    for c in TABLE {
        for key in std::iter::once(c.key).chain(c.old_key) {
            if let Some(v) = map.get(key) {
                if let Err(e) = serde_json::from_value::<ServiceCfg>(v.clone()) {
                    return Err(json!({"why": "entry", "name": key, "error": e.to_string()}));
                }
            }
        }
    }
    Ok(map)
}

/// The entry of `c` in a valid map (its `key`, else its `old_key`): off when there is none.
fn cfg_in(map: &Map<String, Value>, c: &Companion) -> ServiceCfg {
    map.get(c.key).or_else(|| c.old_key.and_then(|k| map.get(k))).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

/// `read_file`, a broken file logged and taken as everything off.
fn load(state: &State) -> Option<Map<String, Value>> {
    match read_file(&state.home) {
        Ok(m) => Some(m),
        Err(why) => {
            state.log.event(Lvl::Warn, "services_json_invalid", why);
            None
        }
    }
}

/// `map` with `c` turned `on` under `c.key`, every other field and entry kept; a new entry when
/// there is none (or it is not an object). An entry under `c.old_key` gives its fields to `c.key`
/// when that has none, and is removed.
fn turned(mut map: Map<String, Value>, c: &Companion, on: bool) -> Map<String, Value> {
    let old = c.old_key.and_then(|k| map.remove(k));
    if !map.contains_key(c.key) {
        if let Some(old) = old {
            map.insert(c.key.into(), old);
        }
    }
    match map.get_mut(c.key) {
        Some(Value::Object(e)) => {
            e.insert("on".into(), json!(on));
        }
        _ => {
            map.insert(c.key.into(), json!({"on": on}));
        }
    }
    map
}

/// `center.backup` and `center.backup_full` of `services.json` (reliability spec §9.8): whether this device keeps the
/// light tier of the center's backups (default yes) and the full one (default no). A broken file reads as the defaults.
pub(crate) fn backup_switches(home: &Path) -> (bool, bool) {
    let map = read_file(home).unwrap_or_default();
    let c = &TABLE[0];
    let e = map.get(c.key).or_else(|| c.old_key.and_then(|k| map.get(k)));
    let flag = |k: &str, default: bool| e.and_then(|e| e.get(k)).and_then(Value::as_bool).unwrap_or(default);
    (flag("backup", true), flag("backup_full", false))
}

/// Sets `key` (`backup` or `backup_full`) of the center's entry in `services.json`, every other field kept; an entry
/// made for it is off. A file that cannot be read is not written over.
pub(crate) async fn set_backup_switch(state: &State, key: &str, on: bool) -> Result<(), String> {
    let c = &TABLE[0];
    let _one = state.companions.setting.lock().await;
    let map = read_file(&state.home).map_err(|why| format!("services.json 读不了：{why}"))?;
    rapp_net::config::write_json(&state.home.join(FILE), &Value::Object(backup_switched(map, key, on))).map_err(|e| format!("{e:#}"))
}

/// `map` with `key` of the center's entry set to `on`, under `center` (an old `state` entry moved there), `on` as it was.
fn backup_switched(map: Map<String, Value>, key: &str, on: bool) -> Map<String, Value> {
    let c = &TABLE[0];
    let is_on = cfg_in(&map, c).on;
    let mut map = turned(map, c, is_on);
    if let Some(Value::Object(e)) = map.get_mut(c.key) {
        e.insert(key.into(), json!(on));
    }
    map
}

/// At start: every companion `services.json` turns on is started.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    let map = load(&state).unwrap_or_default();
    for c in TABLE {
        let cfg = cfg_in(&map, c);
        let on = cfg.on;
        state.companions.with(c.name, |s| {
            s.cfg = cfg;
            s.on = on;
        });
        if on {
            start(&state, c);
        }
    }
    // The supervisors are their own tasks (`set` starts and stops them); nothing is left to do here.
    tokio::spawn(async {})
}

/// Starts the supervisor of `c` (its slot must be on).
fn start(state: &Arc<State>, c: &'static Companion) {
    let (stop, retry) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let cfg = state.companions.with(c.name, |s| s.cfg.clone());
    let task = tokio::spawn(supervise(state.clone(), c, cfg, stop.clone(), retry.clone()));
    state.companions.with(c.name, |s| {
        s.phase = Phase::Starting;
        s.run = Some(Run { task, stop, retry });
    });
    state.companions.bump();
}

/// The supervisor of `c` says what it is doing. Once the slot is off (`set` turned it off while
/// the supervisor was still ending) it stays `Off`, without an error.
fn phase(state: &State, c: &'static Companion, phase: Phase, error: Option<Said>) {
    state.companions.with(c.name, |s| {
        if !s.on {
            return;
        }
        s.phase = phase;
        s.error = error;
        if phase != Phase::Running && phase != Phase::Starting {
            s.pid = None;
        }
    });
    state.companions.bump();
    state.notify();
}

/// How one start ended.
enum Outcome {
    /// It never answered: (why for the log, reason for the user). The log's `why` is the reason's code too.
    Failed(&'static str, Said),
    /// It answered, then ended after running this long.
    Ended(Duration),
}

/// Keeps `c` running until stopped: a failed start or a crash is tried again after the backoff
/// (at once on `retry`).
async fn supervise(state: Arc<State>, c: &'static Companion, cfg: ServiceCfg, stop: Arc<Notify>, retry: Arc<Notify>) {
    // macOS: the port moves up while another account's center holds it (`after_taken`).
    #[cfg(target_os = "macos")]
    let (mut cfg, configured) = {
        let configured = cfg.port;
        (cfg, configured)
    };
    let mut fails = 0u32;
    let mut child: Option<Child> = None;
    loop {
        phase(&state, c, Phase::Starting, None);
        let outcome = tokio::select! {
            o = run_once(&state, c, &cfg, &mut child) => Some(o),
            _ = stop.notified() => None,
        };
        let Some(outcome) = outcome else { break };
        match outcome {
            Outcome::Failed(why, say) => {
                state.log.event(Lvl::Warn, "companion_failed", json!({"name": c.name, "why": why}));
                // Not answering: no share says it is here (one left by an earlier run neither).
                // `ready` shares it again once it answers. A crash after it ran keeps its share.
                take_back(&state, c, cfg.port.unwrap_or(c.port));
                #[cfg(target_os = "macos")]
                let say = if why == "port taken" {
                    match after_taken(&state, c, &mut cfg, configured).await {
                        Taken::Next => continue,
                        Taken::Mine => say,
                        Taken::All(say) => say,
                    }
                } else {
                    say
                };
                fails += 1;
                phase(&state, c, Phase::Waiting, Some(say));
            }
            Outcome::Ended(ran) => {
                if ran >= STABLE {
                    fails = 0;
                }
                fails += 1;
                phase(&state, c, Phase::Waiting, None);
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(crate::outbox::backoff(fails)) => {}
            _ = retry.notified() => {}
            _ = stop.notified() => break,
        }
    }
    // Stopped for good (`set` turned it off): the program (if one runs) ends now, not at some
    // drop later, and it is no sink any more.
    if let Some(mut ch) = child.take() {
        let _ = ch.kill().await;
        let code = ch.wait().await.ok().and_then(|s| s.code());
        state.log.event(Lvl::Info, "companion_exit", json!({"name": c.name, "code": code}));
    }
    sink::set_local(&state, None);
}

/// 「没有起来」: started, but it never answered (or never started).
fn not_started() -> Said {
    Said::coded("center_not_started", json!({}), "没有起来")
}

/// One start of `c`: the program, its health check, then (once it answers) its share and the
/// local sink, until it ends. `child` holds the program while it runs, so a stop can end it.
async fn run_once(state: &Arc<State>, c: &'static Companion, cfg: &ServiceCfg, child: &mut Option<Child>) -> Outcome {
    let port = cfg.port.unwrap_or(c.port);
    let not_found = || Outcome::Failed("not found", Said::coded("center_not_found", json!({"program": c.program}), format!("找不到 {}", c.program)));
    let Some(bin) = rapp_net::bins::find(c.program, state.bin_dir.as_deref()) else { return not_found() };
    let mut cmd = rapp_net::proc::tokio_command(bin);
    let data = if cfg.store.as_deref() == Some("memory") {
        state.home.join("center")
    } else {
        data_dir(&state.home).unwrap_or_else(|(dir, kind)| {
            state.log.event(Lvl::Warn, "center_dir_move_failed", json!({"error": kind}));
            dir
        })
    };
    cmd.args(args(cfg, &data))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let ch = match cmd.spawn() {
        Ok(ch) => child.insert(ch),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return not_found(),
        Err(_) => return Outcome::Failed("spawn", not_started()),
    };
    let pid = ch.id();
    state.companions.with(c.name, |s| s.pid = pid);
    state.log.event(Lvl::Info, "companion_start", json!({"name": c.name, "port": port, "pid": pid}));
    let last = Arc::new(Mutex::new(String::new()));
    let reader = ch.stderr.take().map(|err| tokio::spawn(keep_stderr(state.log_dir.join(format!("{}.log", c.program)), err, last.clone())));

    // Ready: the health check answers AND this program still runs `QUICK_EXIT` after its start.
    // Another `rapp-center` (or an old `rapp-state`) already on the port (a foreign one, or an orphan of an earlier run)
    // answers too, while this one ends at once with "address in use": that is not ours.
    let started = tokio::time::Instant::now();
    let (grace, deadline) = (started + QUICK_EXIT, started + READY_WAIT);
    let mut answered = false;
    loop {
        if answered && tokio::time::Instant::now() >= grace {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            if let Some(mut ch) = child.take() {
                let _ = ch.kill().await;
                let code = ch.wait().await.ok().and_then(|s| s.code());
                state.log.event(Lvl::Info, "companion_exit", json!({"name": c.name, "code": code}));
            }
            return Outcome::Failed("not ready", not_started());
        }
        let exited = tokio::select! {
            status = ch.wait() => Some(status),
            a = probe(port, answered, grace) => {
                answered = a;
                None
            }
        };
        let Some(status) = exited else { continue };
        // Measured when it ended, not when that was noticed.
        let quick = started.elapsed() < QUICK_EXIT;
        if let Some(r) = reader {
            let _ = tokio::time::timeout(Duration::from_millis(500), r).await;
        }
        *child = None;
        state.log.event(Lvl::Info, "companion_exit", json!({"name": c.name, "code": status.ok().and_then(|s| s.code())}));
        let line = last.lock().unwrap().clone();
        #[cfg(unix)]
        let port_taken = line.contains("Address already in use") || line.contains("AddrInUse");
        #[cfg(windows)]
        let port_taken =
            line.contains("Address already in use") || line.contains("AddrInUse") || line.contains("(os error 10048)");
        if quick && port_taken {
            return Outcome::Failed("port taken", Said::coded("center_port_taken", json!({"port": port}), format!("端口 {port} 被占用")));
        }
        return Outcome::Failed("exited", not_started());
    }

    ready(state, c, port);
    #[cfg(target_os = "macos")]
    keep_port(state, c, port);
    let up = Instant::now();
    phase(state, c, Phase::Running, None);
    let status = match child.as_mut() {
        Some(ch) => ch.wait().await.ok(),
        None => None,
    };
    *child = None;
    state.log.event(Lvl::Info, "companion_exit", json!({"name": c.name, "code": status.and_then(|s| s.code())}));
    // Its share and the local sink stay: the supervisor starts it again on the same port. Every
    // outbox meanwhile finds it down, keeps its cache and sends it once it answers again. Telling
    // the devices it is gone would make each of them drop its cache.
    Outcome::Ended(up.elapsed())
}

/// `c` answers on `port`: it is shared (unless the port was shared already: that note stays),
/// marked as kind `c.kind`, and made this device's own sink.
fn ready(state: &Arc<State>, c: &'static Companion, port: u16) {
    if state.shares.get(port).is_none() {
        let req = json!({"ports": [port], "note": c.note, "proto": "http"});
        if let Err(e) = sharing::share(state, &req, Allow::Names, &By::Local) {
            state.log.event(Lvl::Warn, "companion_share_failed", json!({"name": c.name, "port": port, "error": e}));
        }
    }
    match state.shares.set_kind(port, Some(c.kind)) {
        Ok(true) => sharing::sync_own(state),
        Ok(false) => {}
        Err(e) => state.log.event(Lvl::Warn, "companion_share_failed", json!({"name": c.name, "port": port, "error": format!("{e:#}")})),
    }
    sink::set_local(state, Some(port));
    state.log.event(Lvl::Info, "companion_ready", json!({"name": c.name}));
}

/// macOS: what to do once the center found its port taken.
#[cfg(target_os = "macos")]
enum Taken {
    /// Another account's: try the next port at once (`cfg` names it).
    Next,
    /// This user's own (an orphan of an earlier run), or not known: say the port is taken, as
    /// elsewhere. Moving would make two centers write one data dir.
    Mine,
    /// Every port up to the last is taken: say so.
    All(Said),
}

/// macOS (multi-account design §3.4): the port `cfg` names was taken. Moves `cfg` (and the slot,
/// for `status`) to the next port when another account holds it; otherwise back to the
/// `configured` one, which the next try after the backoff starts from.
#[cfg(target_os = "macos")]
async fn after_taken(state: &State, c: &'static Companion, cfg: &mut ServiceCfg, configured: Option<u16>) -> Taken {
    let tried = cfg.port.unwrap_or(c.port);
    let start = configured.unwrap_or(c.port);
    let (outcome, port) = if held_by_me(state, tried).await {
        (Taken::Mine, configured)
    } else {
        match next_center_port(tried, first_center_port(start, c.port)) {
            Some(next) => (Taken::Next, Some(next)),
            None => {
                let say = format!("端口 {start}–{tried} 都被占用");
                (Taken::All(Said::coded("center_ports_taken", json!({"from": start, "to": tried}), say)), configured)
            }
        }
    };
    cfg.port = port;
    state.companions.with(c.name, |s| s.cfg.port = port);
    outcome
}

/// The port after `tried`, while it is at most `CENTER_SHIFTS` past `first`.
#[cfg(target_os = "macos")]
fn next_center_port(tried: u16, first: u16) -> Option<u16> {
    let next = tried.checked_add(1)?;
    (next <= first.saturating_add(CENTER_SHIFTS)).then_some(next)
}

/// The first port of the range the center moves in, from where it starts: a port it moved to
/// earlier (written back) still counts from the default, so the range does not creep.
#[cfg(target_os = "macos")]
fn first_center_port(start: u16, default: u16) -> u16 {
    if (default..=default.saturating_add(CENTER_SHIFTS)).contains(&start) {
        default
    } else {
        start
    }
}

/// Whether a process of this user listens on TCP `port`. `lsof` run as this user does not see
/// another account's processes, so what it lists is this user's. When that cannot be told, it
/// counts as this user's.
#[cfg(target_os = "macos")]
async fn held_by_me(state: &State, port: u16) -> bool {
    // SAFETY: geteuid takes no pointers and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let args: Vec<String> =
        vec!["-nP".into(), "-a".into(), "-u".into(), uid.to_string(), format!("-iTCP:{port}"), "-sTCP:LISTEN".into(), "-t".into()];
    let runner = state.runner.clone();
    let out = tokio::task::spawn_blocking(move || runner.run(LSOF, &args)).await.ok().and_then(Result::ok);
    lsof_found(out.as_ref().map(|o| (o.code, o.stdout.as_str(), o.stderr.as_str()))).unwrap_or(true)
}

/// What `lsof -t` (code, stdout, stderr) says: Some(true) when it listed pids, Some(false) when it
/// ran cleanly and found none, None when that is not clear.
#[cfg(target_os = "macos")]
fn lsof_found(out: Option<(i32, &str, &str)>) -> Option<bool> {
    let (code, stdout, stderr) = out?;
    let pids: Vec<&str> = stdout.split_whitespace().collect();
    if !pids.is_empty() {
        return pids.iter().all(|p| p.parse::<u32>().is_ok()).then_some(true);
    }
    (matches!(code, 0 | 1) && stderr.trim().is_empty()).then_some(false)
}

/// macOS: `c` answers on `port`, which is not the one `services.json` names (it moved up,
/// multi-account design §3.4): the file names this one from now on, every other field kept.
#[cfg(target_os = "macos")]
fn keep_port(state: &State, c: &'static Companion, port: u16) {
    let Some(map) = load(state) else { return };
    let entry = cfg_in(&map, c);
    let want = entry.port.unwrap_or(c.port);
    if want == port {
        return;
    }
    let mut map = turned(map, c, entry.on);
    if let Some(Value::Object(e)) = map.get_mut(c.key) {
        e.insert("port".into(), json!(port));
    }
    match rapp_net::config::write_json(&state.home.join(FILE), &Value::Object(map)) {
        Ok(()) => state.log.event(Lvl::Info, "center_port_shifted", json!({"name": c.name, "want": want, "port": port})),
        Err(e) => state.log.event(Lvl::Warn, "center_port_save_failed", json!({"name": c.name, "port": port, "error": format!("{e:#}")})),
    }
}

/// Takes back what `ready` did to the share of `port` (one of kind `c.kind`): the share is removed
/// when the companion made it (its note is `c.note`, or `c.old_note` from an older version); a share the user made of that port stays,
/// an ordinary one again. Any other share is not touched.
fn take_back(state: &State, c: &'static Companion, port: u16) {
    let Some(share) = state.shares.get(port).filter(|s| s.kind.as_deref() == Some(c.kind)) else { return };
    if share.note == c.note || Some(share.note.as_str()) == c.old_note {
        if let Err(e) = sharing::unshare(state, &json!(port), &By::Local) {
            state.log.event(Lvl::Warn, "companion_unshare_failed", json!({"name": c.name, "port": port, "error": e}));
        }
        return;
    }
    match state.shares.set_kind(port, None) {
        Ok(true) => sharing::sync_own(state),
        Ok(false) => {}
        Err(e) => state.log.event(Lvl::Warn, "companion_unshare_failed", json!({"name": c.name, "port": port, "error": format!("{e:#}")})),
    }
}

/// Appends every stderr line of the program to `path`; `last` keeps the latest one.
async fn keep_stderr(path: std::path::PathBuf, err: tokio::process::ChildStderr, last: Arc<Mutex<String>>) {
    let mut file = tokio::fs::OpenOptions::new().create(true).append(true).open(&path).await.ok();
    let mut lines = tokio::io::BufReader::new(err).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Some(f) = file.as_mut() {
            let _ = f.write_all(format!("{line}\n").as_bytes()).await;
        }
        *last.lock().unwrap() = line;
    }
}

/// A connection to the state service on this device's `port`, past its health check.
async fn conn(port: u16) -> Option<send::Conn> {
    let go = async {
        let tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        send::connect(Box::new(tcp)).await.ok()
    };
    tokio::time::timeout(PROBE_WAIT, go).await.ok().flatten()
}

async fn healthy(port: u16) -> bool {
    conn(port).await.is_some()
}

/// One step of the start: until the service has `answered`, one health check (then the pause
/// before the next when it did not answer); after, the rest of the grace period. Whether it has
/// answered now.
async fn probe(port: u16, answered: bool, grace: tokio::time::Instant) -> bool {
    if answered {
        tokio::time::sleep_until(grace).await;
        return true;
    }
    if healthy(port).await {
        return true;
    }
    tokio::time::sleep(PROBE_EVERY).await;
    false
}

/// What the running service holds: counts from `GET /v1/state`, None when it does not answer.
async fn stored(port: u16) -> Option<Value> {
    let ask = async {
        let mut c = conn(port).await?;
        let (status, body) = c.get("/v1/state", STORED_MAX).await.ok()?;
        (status == 200).then(|| serde_json::from_slice::<Value>(&body).ok()).flatten()
    };
    let v = tokio::time::timeout(STORED_WAIT, ask).await.ok().flatten()?;
    Some(counts(&v))
}

/// `{"devices","sessions","queued","last"}` of a `/v1/state` reply; `last` is the device heard from
/// last (its name, else its ID, else its fingerprint) and when.
fn counts(v: &Value) -> Value {
    let devices = v["devices"].as_array().map(Vec::as_slice).unwrap_or_default();
    let sessions: usize = devices.iter().map(|d| d["sessions"].as_array().map_or(0, Vec::len)).sum();
    let last = devices.iter().filter(|d| d["last"].as_u64().is_some()).max_by_key(|d| d["last"].as_u64()).map(|d| {
        let who = [&d["device"], &d["id"], &d["fp"]].into_iter().find(|x| x.is_string()).cloned().unwrap_or(Value::Null);
        json!({"device": who, "at": d["last"]})
    });
    json!({"devices": devices.len(), "sessions": sessions, "queued": v["queued"].as_u64().unwrap_or(0), "last": last})
}

/// Turns `name` on or off: `services.json` first, then the program. The reply is `status`.
pub async fn set(state: &Arc<State>, name: &str, on: bool) -> Value {
    let Some(c) = find(name) else { return err("unknown service") };
    let _one = state.companions.setting.lock().await;
    let map = turned(load(state).unwrap_or_default(), c, on);
    if let Err(e) = rapp_net::config::write_json(&state.home.join(FILE), &Value::Object(map.clone())) {
        return err(&format!("{e:#}"));
    }
    let cfg = cfg_in(&map, c);
    if on {
        let alive = state.companions.with(c.name, |s| {
            s.on = true;
            match &s.run {
                Some(r) if !r.task.is_finished() => {
                    // On but not running: try again now, not after the backoff.
                    if s.phase == Phase::Waiting {
                        s.phase = Phase::Starting;
                        r.retry.notify_one();
                    }
                    true
                }
                _ => {
                    s.cfg = cfg;
                    s.run = None;
                    false
                }
            }
        });
        if alive {
            state.companions.bump();
        } else {
            start(state, c);
        }
        let mut rx = state.companions.changed.subscribe();
        let _ = tokio::time::timeout(SET_WAIT, async {
            while state.companions.with(c.name, |s| s.phase == Phase::Starting) {
                if rx.changed().await.is_err() {
                    return;
                }
            }
        })
        .await;
    } else {
        let (run, port) = state.companions.with(c.name, |s| {
            let port = s.cfg.port.unwrap_or(c.port);
            s.on = false;
            s.phase = Phase::Off;
            s.error = None;
            s.cfg = cfg;
            (s.run.take(), port)
        });
        if let Some(run) = run {
            run.stop.notify_one();
            let mut task = run.task;
            if tokio::time::timeout(Duration::from_secs(3), &mut task).await.is_err() {
                task.abort();
            }
        }
        state.companions.with(c.name, |s| s.pid = None);
        sink::set_local(state, None);
        take_back(state, c, port);
        state.companions.bump();
        state.notify();
    }
    status(state, c.name).await
}

/// The address apps reach the chosen sink at: its own port here, or the localhost map of a
/// remote one (`local_of` finds it by device and port).
pub(crate) fn sink_url(chosen: Option<&sink::Dest>, local_of: impl Fn(&str, u16) -> Option<u16>) -> Option<String> {
    match chosen? {
        sink::Dest::Local(p) => Some(format!("http://127.0.0.1:{p}")),
        sink::Dest::Remote { id, port } => local_of(id, *port).map(|n| format!("http://localhost:{n}")),
    }
}

/// The local port of the map for `port` of device `id`, when there is one.
fn mapped(maps: &crate::maps::Maps, id: &str, port: u16) -> Option<u16> {
    maps.list().into_iter().find(|m| m.id == id && m.port == port).map(|m| m.local)
}

/// The IPC `state` reply of `name`: on, port, share number, running, why not, what it holds,
/// the sinks known and the outbox.
pub async fn status(state: &Arc<State>, name: &str) -> Value {
    let Some(c) = find(name) else { return err("unknown service") };
    let (on, port, running, error) = state.companions.with(c.name, |s| (s.on, s.cfg.port.unwrap_or(c.port), s.phase == Phase::Running, s.error.clone()));
    let share = state.shares.get(port).filter(|s| s.kind.as_deref() == Some(c.kind)).and_then(|s| s.local);
    let stored = if running { stored(port).await } else { None };
    let url = match sink::chosen(state) {
        Some(sink::Dest::Remote { id, port }) => {
            // An existing map is only read: `ensure` would reset the number the sharer gave it.
            let mut local = mapped(&state.maps, &id, port);
            if local.is_none() {
                local = crate::maps::ensure_all(state, &id, &[(port, None)]).await.first().copied().flatten();
            }
            sink_url(Some(&sink::Dest::Remote { id, port }), |_, _| local)
        }
        other => sink_url(other.as_ref(), |_, _| None),
    };
    let mut r = sink::ipc(state);
    let mut extra = json!({"url": url, "on": on, "port": port, "share": share, "running": running, "stored": stored, "outbox": crate::outbox::status(state)});
    put_error(&mut extra, error.as_ref());
    if let (Some(m), Value::Object(e)) = (r.as_object_mut(), extra) {
        m.extend(e);
    }
    r
}

/// `error` of the `state` reply (null while there is none), with `error_code` / `error_args` (i18n spec §2.3).
fn put_error(v: &mut Value, error: Option<&Said>) {
    v["error"] = Value::Null;
    if let Some(e) = error {
        e.put(v, "error");
    }
}

/// Answers `set_service` from another device with one JSON line, then closes the stream. The
/// same rule as `share`: only a key-trusted device may. The reply is `set`'s, or `status`'s
/// when `on` is left out.
pub async fn serve(state: &Arc<State>, mut s: rapp_conn::Pipe, op: Op, peer: Peer) -> anyhow::Result<()> {
    let reply = answer(state, &op, &peer).await;
    rapp_net::line::write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

async fn answer(state: &Arc<State>, op: &Op, peer: &Peer) -> Value {
    let Op::SetService { name, on } = op else { return err("unknown op") };
    let fields = |extra: Value| {
        let mut f = By::Remote(peer).fields(extra);
        f["name"] = json!(name);
        f["on"] = json!(on);
        f
    };
    if let Err(d) = admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        state.log.event(Lvl::Warn, "service_refused", fields(json!({"reason": d.as_str()})));
        return err(d.as_str());
    }
    match on {
        None => status(state, name).await,
        Some(on) => {
            let r = set(state, name, *on).await;
            state.log.event(Lvl::Info, "service_set", fields(json!({"result": r["error"].as_str().unwrap_or("ok")})));
            r
        }
    }
}

/// IPC `{"cmd":"state","to"?,"name"?,"on"?}`: with `on`, `set`; without, `status`. A `to` that
/// is another device sends it `SetService` and returns its reply.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    match crate::share_cmds::target(state, cmd) {
        Err(e) => return e,
        Ok(Some((id, _))) => {
            let (name, on) = match (&cmd["name"], &cmd["on"]) {
                (Value::Null | Value::String(_), Value::Null | Value::Bool(_)) => {
                    (cmd["name"].as_str().unwrap_or("state").to_string(), cmd["on"].as_bool())
                }
                _ => return err("bad request"),
            };
            return match crate::share_cmds::ask_there(state, &id, &Op::SetService { name, on }).await {
                Ok((reply, _)) => reply,
                Err(e) => e,
            };
        }
        Ok(None) => {}
    }
    let name = cmd["name"].as_str().unwrap_or("state");
    match &cmd["on"] {
        Value::Null => status(state, name).await,
        Value::Bool(on) => set(state, name, *on).await,
        _ => err("bad request"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_it_did_not_start_carries_its_code() {
        let mut v = json!({});
        put_error(&mut v, None);
        assert_eq!(v, json!({"error": null}));
        put_error(&mut v, Some(&not_started()));
        assert_eq!(v, json!({"error": "没有起来", "error_code": "center_not_started", "error_args": {}}));
        let mut v = json!({});
        put_error(&mut v, Some(&Said::coded("center_port_taken", json!({"port": 8102}), "端口 8102 被占用")));
        assert_eq!((&v["error_code"], &v["error_args"]), (&json!("center_port_taken"), &json!({"port": 8102})));
    }

    #[test]
    fn sink_url_points_at_the_local_port_or_the_map() {
        use sink::Dest;
        assert_eq!(sink_url(Some(&Dest::Local(8102)), |_, _| None).as_deref(), Some("http://127.0.0.1:8102"));
        let r = Dest::Remote { id: "222".into(), port: 8102 };
        assert_eq!(sink_url(Some(&r), |id, p| (id == "222" && p == 8102).then_some(28003)).as_deref(), Some("http://localhost:28003"));
        assert_eq!(sink_url(Some(&r), |_, _| None), None);
        assert_eq!(sink_url(None, |_, _| Some(1)), None);
    }

    #[tokio::test]
    async fn looking_up_a_map_leaves_its_wanted_number_alone() {
        let home = tempfile::tempdir().unwrap();
        let (maps, _) = crate::maps::Maps::load(home.path(), 29700, 10);
        let serve = |_l: tokio::net::TcpListener, _p: u16| tokio::spawn(async {});
        assert_eq!(maps.ensure("222", 8102, Some(29703), &[], &[], &serve), Some(29703));
        let before = maps.list();
        assert_eq!(mapped(&maps, "222", 8102), Some(29703));
        assert_eq!(mapped(&maps, "222", 9), None);
        assert_eq!(maps.list(), before);
        assert_eq!(before[0].wanted, Some(29703));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_center_moves_up_to_15_ports_past_its_first() {
        assert_eq!(next_center_port(8102, 8102), Some(8103));
        assert_eq!(next_center_port(8116, 8102), Some(8117));
        assert_eq!(next_center_port(8117, 8102), None);
        assert_eq!(next_center_port(9000, 9000), Some(9001));
        assert_eq!(next_center_port(65535, 65530), None);
        // A port written back from an earlier move still counts from 8102: the range does not creep.
        assert_eq!(first_center_port(8102, 8102), 8102);
        assert_eq!(first_center_port(8103, 8102), 8102);
        assert_eq!(first_center_port(8117, 8102), 8102);
        assert_eq!(first_center_port(8118, 8102), 8118);
        assert_eq!(first_center_port(9000, 8102), 9000);
        assert_eq!(first_center_port(8101, 8102), 8101);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn lsof_says_whether_this_user_listens() {
        assert_eq!(lsof_found(Some((0, "4711\n", ""))), Some(true));
        assert_eq!(lsof_found(Some((0, "4711\n4712\n", "lsof: WARNING: can't stat()"))), Some(true));
        // Nothing of this user's: another account's (lsof run as this user cannot see it).
        assert_eq!(lsof_found(Some((1, "", ""))), Some(false));
        assert_eq!(lsof_found(Some((0, "", ""))), Some(false));
        // Not sure: lsof complained, failed otherwise, or did not run.
        assert_eq!(lsof_found(Some((1, "", "lsof: unacceptable port specification"))), None);
        assert_eq!(lsof_found(Some((2, "", ""))), None);
        assert_eq!(lsof_found(Some((0, "garbage", ""))), None);
        assert_eq!(lsof_found(None), None);
    }

    #[test]
    fn args_follow_the_file() {
        let home = Path::new("/h");
        let dir = home.join("center");
        let data = dir.to_string_lossy().into_owned();
        let on: ServiceCfg = serde_json::from_value(json!({"on": true})).unwrap();
        assert_eq!(args(&on, &dir), ["--port", "8102", "--data", data.as_str(), "--keep-days", "7", "--keep-events", "1000"]);
        let mem: ServiceCfg = serde_json::from_value(json!({"on": true, "port": 9000, "store": "memory", "keep_days": 2, "keep_events": 5})).unwrap();
        assert_eq!(args(&mem, &dir), ["--port", "9000", "--keep-days", "2", "--keep-events", "5"]);
        let disk: ServiceCfg = serde_json::from_value(json!({"on": false, "store": "disk"})).unwrap();
        assert!(args(&disk, &dir).contains(&"--data".to_string()));
    }

    #[test]
    fn turning_on_keeps_other_fields() {
        let dir = tempfile::tempdir().unwrap();
        let file = json!({"state": {"on": false, "x": 1}, "llm": {"on": true, "model": "m"}});
        std::fs::write(dir.path().join(FILE), file.to_string()).unwrap();
        let map = turned(read_file(dir.path()).unwrap(), &TABLE[0], true);
        assert_eq!(Value::Object(map.clone()), json!({"center": {"on": true, "x": 1}, "llm": {"on": true, "model": "m"}}));
        assert!(cfg_in(&map, &TABLE[0]).on);
        // No file: everything off; turning on writes a fresh entry.
        let none = tempfile::tempdir().unwrap();
        let map = read_file(none.path()).unwrap();
        assert_eq!(cfg_in(&map, &TABLE[0]), ServiceCfg::default());
        assert_eq!(Value::Object(turned(map, &TABLE[0], true)), json!({"center": {"on": true}}));
        // Broken: not JSON, not an object, or the entry is not a `ServiceCfg` (`on` missing, a bad port).
        for bad in ["{ nope", "[1]", r#"{"state":{"port":1}}"#, r#"{"state":{"on":true,"port":"x"}}"#] {
            std::fs::write(dir.path().join(FILE), bad).unwrap();
            assert!(read_file(dir.path()).is_err(), "{bad}");
        }
        // An entry of a service rApp does not know is not looked at.
        std::fs::write(dir.path().join(FILE), r#"{"llm":"anything"}"#).unwrap();
        assert!(read_file(dir.path()).is_ok());
    }

    #[test]
    fn backup_switches_default_and_keep_the_rest() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(backup_switches(home.path()), (true, false));
        let map = |v: Value| v.as_object().unwrap().clone();
        let m = backup_switched(map(json!({"center": {"on": true, "port": 9001}, "llm": {"on": true}})), "backup_full", true);
        assert_eq!(Value::Object(m.clone()), json!({"center": {"on": true, "port": 9001, "backup_full": true}, "llm": {"on": true}}));
        std::fs::write(home.path().join(FILE), Value::Object(m).to_string()).unwrap();
        assert_eq!(backup_switches(home.path()), (true, true));
        let m = backup_switched(map(json!({})), "backup", false);
        assert_eq!(Value::Object(m.clone()), json!({"center": {"on": false, "backup": false}}));
        std::fs::write(home.path().join(FILE), Value::Object(m).to_string()).unwrap();
        assert_eq!(backup_switches(home.path()), (false, false));
        // The old key moves to center; the center stays as it was.
        assert_eq!(Value::Object(backup_switched(map(json!({"state": {"on": true}})), "backup", true)), json!({"center": {"on": true, "backup": true}}));
        // A broken file reads as the defaults (and is not written over by set_backup_switch).
        std::fs::write(home.path().join(FILE), "{nope").unwrap();
        assert_eq!(backup_switches(home.path()), (true, false));
    }

    #[test]
    fn the_old_key_reads_as_center() {
        let map = json!({"state": {"on": true, "port": 9000}}).as_object().unwrap().clone();
        assert_eq!(cfg_in(&map, &TABLE[0]), ServiceCfg { on: true, port: Some(9000), ..Default::default() });
    }

    #[test]
    fn center_key_wins_and_old_key_goes_on_write() {
        let map = json!({"state": {"on": false}, "center": {"on": false, "port": 9001, "x": 1}, "llm": {"on": true}});
        let map = map.as_object().unwrap().clone();
        assert_eq!(cfg_in(&map, &TABLE[0]).port, Some(9001));
        assert_eq!(Value::Object(turned(map, &TABLE[0], true)), json!({"center": {"on": true, "port": 9001, "x": 1}, "llm": {"on": true}}));
    }

    #[test]
    fn turning_an_old_file_moves_its_fields_to_center() {
        let map = json!({"state": {"on": false, "port": 9002}}).as_object().unwrap().clone();
        assert_eq!(Value::Object(turned(map, &TABLE[0], true)), json!({"center": {"on": true, "port": 9002}}));
    }

    #[test]
    fn a_bad_old_key_is_still_invalid() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [r#"{"state":{"on":"x"}}"#, r#"{"center":{"on":true,"port":"x"}}"#] {
            std::fs::write(dir.path().join(FILE), bad).unwrap();
            assert!(read_file(dir.path()).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_state_dir_moves_to_center() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("state")).unwrap();
        std::fs::write(home.path().join("state/state.json"), b"{}").unwrap();
        assert_eq!(data_dir(home.path()), Ok(home.path().join("center")));
        assert!(home.path().join("center/state.json").exists());
        assert!(!home.path().join("state").exists());
    }

    #[test]
    fn both_dirs_keep_center() {
        let home = tempfile::tempdir().unwrap();
        for d in ["state", "center"] {
            std::fs::create_dir(home.path().join(d)).unwrap();
            std::fs::write(home.path().join(d).join("state.json"), d).unwrap();
        }
        assert_eq!(data_dir(home.path()), Ok(home.path().join("center")));
        assert_eq!(std::fs::read(home.path().join("state/state.json")).unwrap(), b"state");
        assert_eq!(std::fs::read(home.path().join("center/state.json")).unwrap(), b"center");
    }

    #[test]
    fn neither_dir_is_center() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(data_dir(home.path()), Ok(home.path().join("center")));
    }

    #[test]
    fn stored_counts_the_state() {
        assert_eq!(counts(&json!({"devices": [], "needs": [], "queued": 0})), json!({"devices": 0, "sessions": 0, "queued": 0, "last": null}));
        let v = json!({"devices": [
            {"fp": "aa", "last": 5, "sessions": [{}, {}], "device": "mac"},
            {"fp": "bb", "last": 9, "sessions": [{}], "id": "123456789"},
        ], "queued": 3});
        assert_eq!(counts(&v), json!({"devices": 2, "sessions": 3, "queued": 3, "last": {"device": "123456789", "at": 9}}));
    }
}
