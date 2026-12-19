//! The updater (online-update spec §4.3, plan Task 4): a timer that checks and downloads, the
//! "nobody is using rApp" test, the install, the restart request, and what the next service
//! does with the marker. External programs go through `state.runner`, always in `spawn_blocking`.
//!
//! "Nobody is using it" (K17) reads `ps -axo pid=,ppid=,comm=` (macOS: `ps -x -U <uid> -o …`, this account only,
//! multi-account design §6.2). Checked read-only on this Mac
//! (Task 4 Step 0, 2026-11-12): `comm` is the executable's full, untruncated path, e.g.
//! `/System/Library/CoreServices/loginwindow.app/Contents/MacOS/loginwindow`, so K17's match on
//! the `<bundle>/Contents/` prefix of `comm` is used as written. As a guard against a format
//! change, the output only counts when it shows this service itself under that prefix.

use crate::state::State;
use crate::UpdateOpts;
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use rapp_update::runner::{IOREG, OPEN, PS};
use rapp_update::said::{self, Part};
use rapp_update::{self as up, InstallError, Manifest, Marker, Runner, Stage};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

const LEFTOVER: &str =
    "上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app";
/// Code of [`LEFTOVER`] (i18n spec §2.3); its replies keep `code: "failed"` for the CLI and carry this as `error_code`.
const LEFTOVER_CODE: &str = "upd_leftover";
const STILL_OPEN: &str = "rApp 还开着";
/// Code of [`STILL_OPEN`]; also the status's `error_code` (the CLI reads it).
const STILL_OPEN_CODE: &str = "still_open";
const NOT_LAUNCHD: &str = "服务不是由系统启动的，请从 release 页面手动装 pkg";
/// Code of [`NOT_LAUNCHD`]; also the status's `error_code`.
const NOT_LAUNCHD_CODE: &str = "not_launchd";
const NEEDS_ADMIN: &str = "这次需要管理员密码";
/// Code of [`NEEDS_ADMIN`]; also the status's `error_code`.
const NEEDS_ADMIN_CODE: &str = "needs_admin";
const BAD_URL: &str = "更新地址不对";
/// Code of [`BAD_URL`].
const BAD_URL_CODE: &str = "upd_bad_url";
const NOTHING_TO_INSTALL: &str = "没有可装的新版本";
/// Code of [`NOTHING_TO_INSTALL`].
const NOTHING_TO_INSTALL_CODE: &str = "nothing_to_install";
const NO_PREVIOUS: &str = "没有上一版";
/// Code of [`NO_PREVIOUS`].
const NO_PREVIOUS_CODE: &str = "no_previous";
const BUSY: &str = "正在忙，请稍后再试";
const TAKE_OVER_FAILED: &str = "新版本没能启动，已回到上一版";
/// Code of [`TAKE_OVER_FAILED`] (`rapp-svc` says the same words with the same code).
const TAKE_OVER_FAILED_CODE: &str = "upd_take_over_failed";
/// Multi-account §6.2: this account cannot write the app another account installed.
const BY_INSTALLER: &str = "由安装 rApp 的账户升级";
/// The reply to a B that opens a session while the new version goes in.
pub const UPGRADING: &str = "远端正在升级，请稍后再连";
/// Code of [`UPGRADING`], for the refusals that send it (peer.rs, peek.rs, term.rs: not sent yet).
#[allow(dead_code)]
pub const UPGRADING_CODE: &str = "upd_upgrading";
/// The status `error_code`s other than `failed` (cli-update §5.4): the CLI fails with them.
const ERROR_CODES: [&str; 3] = [STILL_OPEN_CODE, NEEDS_ADMIN_CODE, NOT_LAUNCHD_CODE];
/// How often a manual install looks again for nobody using rApp (K20).
const MANUAL_POLL: Duration = Duration::from_millis(500);

/// The updater's state machine (K18). `busy`: a pipeline or an install is running.
#[derive(Clone, PartialEq)]
pub struct UpdState {
    /// off | idle | checking | downloading | ready | installing | failed | up_to_date
    pub state: &'static str,
    pub current: Option<String>,
    pub latest: Option<String>,
    pub progress: Option<u8>,
    pub error: Option<String>,
    /// `error`'s codes, kept with the text they were found for (sent only while `error` is still that text).
    error_parts: Option<(String, Vec<Part>)>,
    /// The stage of the last failure; None for a failed check.
    failed_stage: Option<Stage>,
    pub notes: Option<String>,
    /// The new app's signature differs from the running one: install only on confirmation.
    pub needs_confirm: bool,
    pub needs_admin: bool,
    /// The release page, for 打开安装包.
    pub page: Option<String>,
    pub busy: bool,
    pub ready_app: Option<PathBuf>,
    pub dr_current: Option<String>,
    /// The last manifest fetched by this service; the cache only keeps its version.
    manifest: Option<Manifest>,
    /// A marker for this very version was found at start: remove it once healthy.
    applied: bool,
    /// An install is about to go in: the GUI quits itself (cli-update §5.2).
    pub quit_gui: bool,
    /// Why the auto install is waiting, as last found.
    pub auto_wait: Option<String>,
    /// No auto install before this: the last one found rApp still open.
    auto_after: Option<Instant>,
    /// Windows: a version whose `take-over` failed and rolled back; skipped by automatic install.
    failed_auto_version: Option<String>,
    /// macOS user mode: this account cannot replace the app (another account installed it), so
    /// nothing is checked, downloaded or installed here (multi-account §6.2). Set once at start.
    by_installer: bool,
}

impl Default for UpdState {
    fn default() -> Self {
        UpdState {
            state: "off",
            current: None,
            latest: None,
            progress: None,
            error: None,
            error_parts: None,
            failed_stage: None,
            notes: None,
            needs_confirm: false,
            needs_admin: false,
            page: None,
            busy: false,
            ready_app: None,
            dr_current: None,
            manifest: None,
            applied: false,
            quit_gui: false,
            auto_wait: None,
            auto_after: None,
            failed_auto_version: None,
            by_installer: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Auto,
    Manual,
    Rollback,
}

/// Who asked for an install (the marker's and `update_applied`'s `by`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum By {
    Gui,
    Cli,
    Auto,
}

impl By {
    fn as_str(self) -> &'static str {
        match self {
            By::Gui => "gui",
            By::Cli => "cli",
            By::Auto => "auto",
        }
    }
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Mode::Auto => "auto",
            Mode::Manual => "manual",
            Mode::Rollback => "rollback",
        }
    }
}

/// Holds `UpdState::busy`; dropping it lets the next pipeline or install run.
struct Busy(Arc<State>);

impl Busy {
    fn begin(state: &Arc<State>) -> Option<Busy> {
        let mut u = state.update.lock().unwrap();
        if u.busy || u.state == "off" {
            return None;
        }
        u.busy = true;
        Some(Busy(state.clone()))
    }

    /// The new version is in place: nothing else runs until the restart.
    fn keep(self) {
        std::mem::forget(self);
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.update.lock().unwrap().busy = false;
    }
}

fn cache_file(state: &State) -> PathBuf {
    state.home.join("update.json")
}

/// The update options, with the screen-only `rapp-daemon` as the switcher when it is installed: it makes
/// `/Applications/rapp.app` root's, so this service can no longer swap it itself (follow-the-screen spec §5).
/// Looked up on every use, so installing or removing it takes effect without a restart.
fn opts(state: &State) -> Option<UpdateOpts> {
    let mut o = state.update_opts.clone()?;
    if o.switcher.is_none() {
        o.switcher = screen_switcher(&o.bundle);
    }
    Some(o)
}

#[cfg(target_os = "macos")]
fn screen_switcher(bundle: &std::path::Path) -> Option<Arc<dyn crate::Switcher>> {
    use rapp_svc_macos::paths;
    use std::path::Path;
    // SAFETY: getuid has no preconditions.
    let me = unsafe { libc::getuid() };
    let owner = Path::new(paths::OWNER_FILE);
    screen_switcher_at(bundle, Path::new(paths::APP), Path::new(paths::SCREEN_DAEMON_PLIST), owner, me, paths::screen_sock_path())
}

#[cfg(not(target_os = "macos"))]
fn screen_switcher(_bundle: &std::path::Path) -> Option<Arc<dyn crate::Switcher>> {
    None
}

/// Only for the installed app (`app`), while the screen-only daemon's plist is there and the owner file names this
/// service's uid `me` (another account's service still updates as before).
#[cfg(target_os = "macos")]
fn screen_switcher_at(
    bundle: &std::path::Path,
    app: &std::path::Path,
    plist: &std::path::Path,
    owner: &std::path::Path,
    me: u32,
    sock: PathBuf,
) -> Option<Arc<dyn crate::Switcher>> {
    (bundle == app && plist.exists() && crate::screen::owner_file_names(owner, me))
        .then(|| Arc::new(crate::update_mac::SocketSwitcher::at(sock)) as Arc<dyn crate::Switcher>)
}

/// The switcher, when it also knows the running version, idle time and processes and reopens
/// the GUI (Windows `rapp-svc`). macOS `rapp-daemon` only fetches and swaps; for the rest the
/// service looks at its own bundle, as in user mode.
fn own_switcher(o: &UpdateOpts) -> Option<Arc<dyn crate::Switcher>> {
    o.switcher.clone().filter(|sw| sw.runs_the_app())
}

fn previous_dir(state: &State) -> PathBuf {
    state.home.join("previous")
}

/// Changes the state; subscribers hear about it only if something changed.
fn modify(state: &State, f: impl FnOnce(&mut UpdState)) {
    let mut u = state.update.lock().unwrap();
    let before = u.clone();
    f(&mut u);
    let changed = *u != before;
    drop(u);
    if changed {
        state.notify();
    }
}

async fn blocking<T: Send + 'static>(state: &State, f: impl FnOnce(&dyn Runner) -> T + Send + 'static) -> T {
    let r = state.runner.clone();
    tokio::task::spawn_blocking(move || f(&*r)).await.expect("update task panicked")
}

/// Fixed words with their code (i18n spec §2.3), for [`fail`] to find.
fn said(code: &str, zh: &str) -> String {
    said::say(code, json!({}), zh)
}

/// `reason` with the codes it was said with, for the status's `error_codes`.
fn parts(reason: &str) -> Option<(String, Vec<Part>)> {
    said::parts_of(reason).map(|p| (reason.to_string(), p))
}

/// `update_failed {stage, reason}` and state `failed`. `reason` is never a URL (spec §7).
fn fail(state: &State, stage: Stage, reason: &str) {
    state.log.event(Lvl::Warn, "update_failed", json!({"stage": stage.as_str(), "reason": reason}));
    modify(state, |u| {
        u.state = "failed";
        u.error = Some(reason.to_string());
        u.error_parts = parts(reason);
        u.failed_stage = Some(stage);
        u.progress = None;
    });
}

/// A failed check. A verified download still on disk stays `ready` (log only): a transient
/// network error must not hide 立即升级.
fn check_failed(state: &State, reason: &str, was_ready: bool) {
    state.log.event(Lvl::Warn, "update_check", json!({"result": "failed", "reason": reason}));
    let has_switcher = opts(state).is_some_and(|o| o.switcher.is_some());
    modify(state, |u| {
        if was_ready && (has_switcher || u.ready_app.as_ref().is_some_and(|p| p.is_dir())) {
            u.state = "ready";
            u.error = None;
            return;
        }
        u.state = "failed";
        u.error = Some(reason.to_string());
        u.error_parts = parts(reason);
        u.failed_stage = None;
    });
}

/// `update_status` (spec §4.4 plus K19's fields).
pub fn status_json(state: &State) -> Value {
    let (auto_update, check_updates, proxy) = {
        let c = state.cfg.lock().unwrap();
        (c.auto_update(), c.check_updates(), c.update_proxy.clone())
    };
    let cache = up::load_cache(&cache_file(state));
    let dismissed = cache.latest_version.is_some() && cache.latest_version == cache.dismissed_version;
    let can_rollback = match opts(state).as_ref() {
        Some(o) if o.switcher.is_some() => o
            .switcher
            .as_ref()
            .unwrap()
            .status()
            .is_some_and(|s| s.previous.is_some()),
        Some(_) => up::previous_app(&previous_dir(state)).is_dir(),
        None => false,
    };
    // Read on every report, so a pkg run while the service is up clears it at once.
    let needs_reinstall = state
        .update_opts
        .as_ref()
        .and_then(|o| o.install_level.as_ref())
        .is_some_and(|f| up::needs_reinstall(std::fs::read_to_string(f).ok().as_deref()));
    let u = state.update.lock().unwrap();
    let codes = u.error_parts.as_ref().filter(|(t, _)| u.error.as_ref() == Some(t)).map(|(_, p)| p.as_slice());
    let mut v = json!({
        "state": u.state, "current": u.current, "latest": u.latest, "progress": u.progress, "error": u.error,
        "notes": u.notes, "auto_update": auto_update, "check_updates": check_updates,
        "needs_confirm": u.needs_confirm, "needs_admin": u.needs_admin, "page": u.page,
        "can_rollback": can_rollback, "dismissed": dismissed,
        "needs_reinstall": needs_reinstall, "reinstall_page": up::RELEASES_PAGE,
        "quit_gui": u.quit_gui, "auto_wait": u.auto_wait,
        "launchd": state.update_opts.as_ref().is_some_and(|o| o.launchd),
        "error_code": u.error.as_ref().map(|_| error_code(codes)),
        "proxy": proxy,
    });
    if let Some(p) = codes {
        v["error_codes"] = said::to_json(p);
    }
    if u.by_installer {
        v["by_installer"] = json!(true);
    }
    v
}

/// The app belongs to another account (multi-account §6.2): no update command runs here.
pub fn by_installer(state: &State) -> bool {
    state.update.lock().unwrap().by_installer
}

/// The reply to an update command when [`by_installer`].
pub fn not_owner() -> Value {
    code_err("not_owner", BY_INSTALLER)
}

/// Whether this account may swap `bundle`: the install renames the app inside its folder, so both
/// must be writable. False for an app another account installed (`postinstall` hands it to the
/// account at the screen) and for one that is missing.
#[cfg(target_os = "macos")]
fn can_replace(bundle: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let writable = |p: &std::path::Path| {
        let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
        // SAFETY: `c` is a valid NUL-terminated path for the duration of the call.
        unsafe { libc::access(c.as_ptr(), libc::W_OK) == 0 }
    };
    writable(bundle) && bundle.parent().is_some_and(writable)
}

/// Reads the running version and signature, then handles a marker left by the service that
/// installed this version (K15).
pub async fn on_start(state: &Arc<State>) {
    let Some(o) = opts(state) else { return };
    let (current, dr, svc_st) = if let Some(sw) = own_switcher(&o) {
        let st = tokio::task::spawn_blocking(move || sw.status()).await.ok().flatten();
        let cur = st
            .as_ref()
            .map(|s| s.version.clone())
            .or_else(|| Some(env!("CARGO_PKG_VERSION").to_string()));
        (cur, None, st)
    } else {
        let bundle = o.bundle.clone();
        let prev = previous_dir(state);
        let (cur, dr) = blocking(state, move |r| {
            up::adopt_legacy_previous(r, &prev);
            (up::bundle_version(r, &bundle), up::designated(r, &bundle))
        })
        .await;
        (cur, dr, None)
    };
    let latest = up::load_cache(&cache_file(state)).latest_version;
    if own_switcher(&o).is_none() {
        note_signature(state, dr.as_deref());
    }
    // Headless Linux: a version put back automatically stays out of automatic installs on every start.
    let put_back = match o.switcher.clone() {
        Some(sw) => tokio::task::spawn_blocking(move || sw.failed_version()).await.ok().flatten(),
        None => None,
    };
    // System mode swaps through `rapp-daemon` (root): only a service swapping its own bundle asks.
    #[cfg(target_os = "macos")]
    let by_installer = o.switcher.is_none() && !can_replace(&o.bundle);
    #[cfg(not(target_os = "macos"))]
    let by_installer = false;
    modify(state, |u| {
        u.by_installer = by_installer;
        u.state = if current.is_some() { "idle" } else { "off" };
        u.current = current.clone();
        u.dr_current = dr;
        u.latest = latest;
        if put_back.is_some() {
            u.failed_auto_version = put_back.clone();
        }
    });
    let Some(m) = up::read_marker(&state.home) else { return };
    let canon = |v: &str| up::canonical_version(v).unwrap_or_else(|| v.to_string());
    if current.as_deref().map(canon) == Some(canon(&m.to)) {
        let mut f = json!({"from": m.from, "to": m.to, "mode": m.mode});
        if !m.by.is_empty() {
            f["by"] = json!(m.by);
        }
        state.log.event(Lvl::Info, "update_applied", f);
        if m.gui_was_open {
            reopen_gui(state, &o).await;
        }
        state.update.lock().unwrap().applied = true;
        // K23: both were granted before the swap and the first check after it says otherwise.
        if own_switcher(&o).is_none() {
            let granted = |v: &Value| v["screen_recording"] == true && v["accessibility"] == true;
            if granted(&m.perms_before) && !granted(&state.permissions.lock().unwrap()) {
                *state.perms_lost.lock().unwrap() = true;
                state.notify();
            }
        }
    } else {
        up::clear_marker(&state.home);
        let to_canon = canon(&m.to);
        let rolled_back_by_svc = svc_st
            .as_ref()
            .and_then(|s| s.update.as_ref())
            .is_some_and(|(v, phase, _, _, _)| *phase == "failed" && canon(v) == to_canon)
            || put_back.as_deref().map(canon) == Some(to_canon.clone());
        if rolled_back_by_svc {
            modify(state, |u| {
                u.failed_auto_version = Some(to_canon.clone());
                u.latest = Some(to_canon.clone());
            });
            fail(state, Stage::Install, &said(TAKE_OVER_FAILED_CODE, TAKE_OVER_FAILED));
        } else {
            let to = &m.to;
            let why = match current.as_deref() {
                Some(now) => said::say("upd_restart_version", json!({"now": now, "want": to}), format!("重启后是 {now}，不是 {to}")),
                None => said::say("upd_restart_unknown", json!({"want": to}), format!("重启后是 未知，不是 {to}")),
            };
            fail(state, Stage::Restart, &why);
        }
    }
}

/// I-3: the designated requirement this service last ran under lives in `last-dr` (just the string).
/// When it is missing or differs and a permission reads ✗, the permissions were most likely lost to a
/// signing change (the ad-hoc to stable migration arrives by pkg, with no marker): say so (K23/K30).
fn note_signature(state: &State, dr: Option<&str>) {
    let Some(dr) = dr else { return };
    let file = state.home.join("last-dr");
    let known = std::fs::read_to_string(&file).ok();
    if known.as_deref().map(str::trim) == Some(dr) {
        return;
    }
    let perms = state.permissions.lock().unwrap().clone();
    if perms["screen_recording"] != true || perms["accessibility"] != true {
        *state.perms_lost.lock().unwrap() = true;
        state.notify();
    }
    if let Err(e) = std::fs::write(&file, dr) {
        state.log.event(Lvl::Warn, "update_note", json!({"reason": format!("last-dr: {e}")}));
    }
}

/// The updater's timer: the first check after `first_check`, then every `tick`; every
/// `idle_poll` a downloaded version tries to install itself. Does nothing when off.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let Some(o) = opts(&state) else { return };
        if state.update.lock().unwrap().state == "off" {
            return;
        }
        tokio::join!(remove_when_healthy(&state, &o), run(&state, &o));
    })
}

/// Whether this device's Host component is at work: then a release is to be known in minutes (update-notify,
/// SF-261214-03), so that the Host is woken to upgrade.
fn host_waits(state: &State) -> bool {
    state.host_now.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The time between two timers of [`run`]: `o.tick`, or less while the Host waits for new versions.
fn tick(state: &State, o: &UpdateOpts) -> Duration {
    if host_waits(state) {
        o.tick.min(Duration::from_secs(up::HOST_TICK_SECS))
    } else {
        o.tick
    }
}

/// How old the last fetch of `latest.json` may be before a timer fetches it again.
fn check_every(state: &State) -> u64 {
    if host_waits(state) {
        up::HOST_CHECK_EVERY_SECS
    } else {
        up::CHECK_EVERY_SECS
    }
}

/// The version on offer here (newer than the running one, not dismissed) as (latest, current), where `rapp update`
/// could install it: none when online update is off, the app is another account's, or the service was not started by
/// launchd / rapp-svc. Reads the cache: call it off the async threads.
pub fn offered(state: &State) -> Option<(String, String)> {
    let current = {
        let u = state.update.lock().unwrap();
        if u.state == "off" || u.by_installer {
            return None;
        }
        u.current.clone()?
    };
    if !state.update_opts.as_ref().is_some_and(|o| o.launchd) {
        return None;
    }
    let latest = up::offer(&up::load_cache(&cache_file(state)), &current)?;
    Some((latest, current))
}

async fn run(state: &Arc<State>, o: &UpdateOpts) {
    let start = Instant::now();
    let first = start + o.first_check;
    let mut last: Option<Instant> = None;
    let mut idle = tokio::time::interval_at(start + o.idle_poll, o.idle_poll);
    idle.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        // Worked out again after each idle poll: a Host switched on shortens the wait at once.
        let next_check = last.map_or(first, |l| l + tick(state, o));
        tokio::select! {
            _ = tokio::time::sleep_until(next_check) => {
                last = Some(Instant::now());
                let scheduled = state.cfg.lock().unwrap().check_updates() && !by_installer(state);
                if scheduled {
                    pipeline(state, false, None).await;
                }
            }
            _ = idle.tick() => {
                if !by_installer(state) {
                    try_auto(state, o).await;
                }
                #[cfg(target_os = "macos")]
                restart_for_disk_version(state, o).await;
            }
        }
    }
}

/// After `healthy_after`, the marker and the downloaded zips and unpacked apps go (K15).
async fn remove_when_healthy(state: &State, o: &UpdateOpts) {
    if !state.update.lock().unwrap().applied {
        return;
    }
    tokio::time::sleep(o.healthy_after).await;
    up::clear_marker(&state.home);
    let Ok(dir) = std::fs::read_dir(&o.cache_dir) else { return };
    for e in dir.flatten() {
        let (name, p) = (e.file_name().to_string_lossy().into_owned(), e.path());
        if name.starts_with("rapp-") && name.ends_with(".zip") {
            let _ = std::fs::remove_file(&p);
        } else if up::parse_version(&name).is_some() && p.is_dir() {
            let _ = std::fs::remove_dir_all(&p);
        }
    }
}

/// U-3c: anything else could be read by curl as an option.
fn url_ok(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://127.0.0.1:") || url.starts_with("http://127.0.0.1/")
}

/// The 检查更新 button / `rapp update`: forget the dismissed version and check now (K8),
/// optionally routing manifest fetch and download through `proxy`.
pub async fn check_now(state: &Arc<State>, proxy: Option<String>) {
    {
        let u = state.update.lock().unwrap();
        if state.update_opts.is_none() || u.busy || u.state == "off" || u.by_installer {
            return;
        }
    }
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    if c.dismissed_version.take().is_some() {
        if let Err(e) = up::save_cache(&p, &c) {
            state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
        }
    }
    pipeline(state, true, proxy).await;
}

/// Check (when due or `force`), download, verify, and leave the result in `ready` (K8, K11).
async fn pipeline(state: &Arc<State>, force: bool, proxy: Option<String>) {
    let Some(o) = opts(state) else { return };
    // `rapp update --proxy` wins over the one kept by `rapp update proxy`; with neither, straight out.
    let proxy = proxy.or_else(|| state.cfg.lock().unwrap().update_proxy.clone());
    let Some(_busy) = Busy::begin(state) else { return };
    let (current, have) = {
        let u = state.update.lock().unwrap();
        (u.current.clone(), u.manifest.as_ref().and_then(|m| up::canonical_version(&m.version)))
    };
    let Some(current) = current else { return };
    let was_ready = state.update.lock().unwrap().state == "ready";
    let now = up::now_secs();
    let cache = up::load_cache(&cache_file(state));
    let wanted = up::offer(&cache, &current);
    // A version waiting in the cache needs its manifest, which only lives in memory.
    let fetch = force || up::should_check_every(&cache, now, check_every(state)) || (wanted.is_some() && have != wanted);
    if fetch {
        let (url, platform) = if let Some(sw) = o.switcher.clone() {
            let (default_url, platform) = sw.feed();
            let override_url = tokio::task::spawn_blocking(move || sw.status().and_then(|s| s.update_url))
                .await
                .ok()
                .flatten();
            (override_url.unwrap_or_else(|| default_url.to_string()), platform)
        } else {
            (state.cfg.lock().unwrap().update_url(), up::MACOS_PLATFORM)
        };
        if !url_ok(&url) {
            return check_failed(state, &said(BAD_URL_CODE, BAD_URL), was_ready);
        }
        modify(state, |u| {
            u.state = "checking";
            u.error = None;
        });
        let dir = o.cache_dir.clone();
        let manifest_proxy = proxy.clone();
        match blocking(state, move |r| {
            up::fetch_manifest_for_with_proxy(r, &url, &dir, platform, manifest_proxy.as_deref())
        })
        .await
        {
            Err(reason) => return check_failed(state, &reason, was_ready),
            Ok(m) => {
                let latest = m.as_ref().and_then(|m| up::canonical_version(&m.version));
                let p = cache_file(state);
                let mut c = up::load_cache(&p);
                (c.latest_version, c.last_checked_at) = (latest.clone(), Some(now));
                if let Err(e) = up::save_cache(&p, &c) {
                    state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
                }
                let newer = latest.as_deref().is_some_and(|l| up::is_newer(l, &current));
                let mut f = json!({"result": if newer { "available" } else { "up_to_date" }});
                if let Some(l) = &latest {
                    f["latest"] = json!(l);
                }
                state.log.event(Lvl::Info, "update_check", f);
                state.update.lock().unwrap().manifest = m;
            }
        }
    }

    let cache = up::load_cache(&cache_file(state));
    let manifest = state.update.lock().unwrap().manifest.clone();
    let offered = up::offer(&cache, &current);
    let found = offered.zip(manifest).filter(|(v, m)| up::canonical_version(&m.version).as_ref() == Some(v));
    let Some((v, m)) = found else {
        let newer = cache.latest_version.as_deref().is_some_and(|l| up::is_newer(l, &current));
        return modify(state, |u| {
            u.state = if newer || cache.latest_version.is_none() { "idle" } else { "up_to_date" };
            u.latest = cache.latest_version.clone();
            (u.error, u.failed_stage, u.progress, u.ready_app) = (None, None, None, None);
            (u.needs_confirm, u.needs_admin, u.notes, u.page) = (false, false, None, None);
        });
    };
    {
        // Already downloaded and verified, or its install failed: wait for the button or the next real check.
        let u = state.update.lock().unwrap();
        let settled = u.state == "ready" || (u.state == "failed" && u.failed_stage == Some(Stage::Install));
        if !force && !fetch && settled && u.latest.as_deref() == Some(v.as_str()) {
            return;
        }
    }

    modify(state, |u| {
        u.state = "downloading";
        u.latest = Some(v.clone());
        u.notes = m.notes.clone();
        u.page = Some(up::release_page(&m.asset.url));
        (u.progress, u.error, u.failed_stage, u.ready_app) = (Some(0), None, None, None);
        (u.needs_confirm, u.needs_admin) = (false, false);
    });
    if let Some(sw) = o.switcher.clone() {
        let vv = v.clone();
        let sw_fetch = sw.clone();
        let sw_proxy = proxy.clone();
        if let Err(reason) = tokio::task::spawn_blocking(move || sw_fetch.fetch_with_proxy(&vv, sw_proxy.as_deref()))
            .await
            .unwrap_or_else(|_| Err(task_crashed("fetch")))
        {
            return fail(state, Stage::Download, &reason);
        }
        let poll = Duration::from_secs(1).min(o.idle_poll.max(Duration::from_millis(20)));
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        loop {
            let sw_poll = sw.clone();
            let st = tokio::task::spawn_blocking(move || sw_poll.status()).await.ok().flatten();
            let Some(st) = st else {
                let name = sw.name();
                return fail(state, Stage::Download, &said::say("upd_not_answering", json!({"name": name}), format!("{name} 未响应")));
            };
            if let Some((uv, phase, pct, err, needs_confirm)) = st.update {
                if uv == v {
                    match phase {
                        "fetching" => {
                            modify(state, |u| {
                                if u.state == "downloading" {
                                    u.progress = Some(pct);
                                }
                            });
                        }
                        "ready" => {
                            state.log.event(Lvl::Info, "update_download", json!({"version": v, "result": "ok"}));
                            let dismissed =
                                up::load_cache(&cache_file(state)).dismissed_version.as_deref() == Some(v.as_str());
                            modify(state, |u| {
                                u.progress = None;
                                u.needs_admin = false;
                                if dismissed {
                                    u.state = "idle";
                                } else {
                                    u.state = "ready";
                                    u.needs_confirm = needs_confirm;
                                }
                            });
                            return;
                        }
                        "failed" => {
                            let why = err.unwrap_or_else(|| said("upd_download_failed", "下载失败"));
                            return fail(state, Stage::Download, &why);
                        }
                        _ => {}
                    }
                }
            }
            if Instant::now() >= deadline {
                return fail(state, Stage::Download, &said("upd_download_timeout", "下载超时"));
            }
            tokio::time::sleep(poll).await;
        }
    }

    let progress = tokio::spawn(report_progress(state.clone(), up::part_path(&o.cache_dir, &v), m.asset.size));
    let (dir, mm, dl_proxy) = (o.cache_dir.clone(), m.clone(), proxy.clone());
    let res = blocking(state, move |r| up::download_with_proxy(r, &dir, &mm, dl_proxy.as_deref())).await;
    progress.abort();
    let zip = match res {
        Ok((zip, bytes)) => {
            state.log.event(Lvl::Info, "update_download", json!({"version": v, "result": "ok", "bytes": bytes}));
            zip
        }
        Err(f) => return fail(state, f.stage, &f.reason),
    };

    let dr = state.update.lock().unwrap().dr_current.clone().unwrap_or_default();
    let (dir, vv) = (o.cache_dir.clone(), v.clone());
    match blocking(state, move |r| up::verify(r, &zip, &dir, &vv, &dr)).await {
        Err(f) => fail(state, f.stage, &f.reason),
        Ok(ok) => {
            let dismissed = up::load_cache(&cache_file(state)).dismissed_version.as_deref() == Some(v.as_str());
            modify(state, |u| {
                u.progress = None;
                if dismissed {
                    u.state = "idle";
                } else {
                    u.state = "ready";
                    u.ready_app = Some(ok.app);
                    u.needs_confirm = ok.signature_changed;
                }
            });
        }
    }
}

/// The `.part` size as a percentage, once a second (K11).
async fn report_progress(state: Arc<State>, part: PathBuf, size: u64) {
    let mut every = tokio::time::interval(Duration::from_secs(1));
    loop {
        every.tick().await;
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let pct = (have.saturating_mul(100) / size.max(1)).min(99) as u8;
        modify(&state, |u| {
            if u.state == "downloading" {
                u.progress = Some(pct);
            }
        });
    }
}

/// A session may open unless the new version is going in (then A restarts in a moment). It
/// counts as remote use for the auto-update.
pub fn begin_open(state: &Arc<State>) -> Result<(), &'static str> {
    if state.update.lock().unwrap().state == "installing" {
        return Err(UPGRADING);
    }
    state.activity.touch();
    Ok(())
}

/// One `pid ppid comm` line of ps; `comm` may contain spaces.
fn ps_fields(line: &str) -> Option<(u32, u32, &str)> {
    let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
    let (ppid, comm) = rest.trim_start().split_once(char::is_whitespace)?;
    Some((pid.parse().ok()?, ppid.parse().ok()?, comm.trim()))
}

/// Bundle programs that never hold an install up (cli-update §5.1): a text terminal's `run`
/// keeps its shell across the swap, and `rapp update` itself runs as rapp-cli.
const NEVER_BLOCK: [&str; 2] = ["rapp-term", "rapp-cli"];

/// What ps / snapshot says about the bundle's processes other than this service and its children.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Procs {
    /// One that must be gone before the swap.
    pub blocking: bool,
    /// The GUI is among them.
    pub gui: bool,
    /// One that quitting the GUI would not take away: neither a GUI nor started under one.
    pub stray: bool,
}

/// None when the output does not show this service (`me`) under `<bundle>/Contents/`.
fn read_procs(ps: &str, me: u32, bundle: &str) -> Option<Procs> {
    let prefix = format!("{bundle}/Contents/");
    let gui = format!("{bundle}/Contents/MacOS/rapp");
    let procs: Vec<_> = ps.lines().filter_map(ps_fields).collect();
    if !procs.iter().any(|&(pid, _, comm)| pid == me && comm.starts_with(&prefix)) {
        return None;
    }
    let parent: std::collections::HashMap<u32, u32> = procs.iter().map(|&(pid, ppid, _)| (pid, ppid)).collect();
    let guis: Vec<u32> = procs.iter().filter(|&&(_, _, comm)| comm == gui).map(|&(pid, ..)| pid).collect();
    // The hub and its clients go with the GUI that started them.
    let under_gui = |mut pid: u32| {
        for _ in 0..8 {
            if guis.contains(&pid) {
                return true;
            }
            match parent.get(&pid) {
                Some(&pp) if pp > 1 => pid = pp,
                _ => return false,
            }
        }
        false
    };
    let mut p = Procs { blocking: false, gui: false, stray: false };
    for &(pid, ppid, comm) in &procs {
        let name = comm.rsplit('/').next().unwrap_or(comm);
        if pid == me || ppid == me || !comm.starts_with(&prefix) || NEVER_BLOCK.contains(&name) {
            continue;
        }
        p.blocking = true;
        p.gui |= comm == gui;
        p.stray |= !under_gui(pid);
    }
    Some(p)
}

/// `read_procs` on this Mac's ps, or `Switcher::procs` on Windows; None when unreadable.
async fn procs(state: &State) -> Option<Procs> {
    let o = &opts(state)?;
    if let Some(sw) = own_switcher(o) {
        let install = o.bundle.parent().unwrap_or(&o.bundle).to_path_buf();
        return tokio::task::spawn_blocking(move || sw.procs(&install)).await.ok().flatten();
    }
    let bundle = o.bundle.display().to_string();
    // macOS: only this account's processes. Another account may run rApp from the same app at the same
    // time (multi-account design §6.2); counting its processes would hold this account's install and its
    // restart into a new version up for as long as that account uses rApp. With one account nothing changes.
    #[cfg(target_os = "macos")]
    let args = {
        // SAFETY: getuid takes no pointers and cannot fail.
        let uid = unsafe { libc::getuid() };
        vec!["-x".to_string(), "-U".to_string(), uid.to_string(), "-o".to_string(), "pid=,ppid=,comm=".to_string()]
    };
    #[cfg(not(target_os = "macos"))]
    let args = vec!["-axo".to_string(), "pid=,ppid=,comm=".to_string()];
    match blocking(state, move |r| r.run(PS, &args)).await {
        Ok(out) if out.code == 0 => read_procs(&out.stdout, std::process::id(), &bundle),
        _ => None,
    }
}

/// Why the swap must wait: a bundle process that blocks it, or a ps that cannot be read.
async fn procs_in_use(state: &State) -> Option<String> {
    match procs(state).await {
        None => Some(said("upd_no_ps", "查不了进程表")),
        Some(p) if p.blocking => Some(said(STILL_OPEN_CODE, STILL_OPEN)),
        Some(_) => None,
    }
}

/// Why an auto install waits (cli-update §5.1), first reason only; None: nobody uses this machine.
async fn auto_busy(state: &State, o: &UpdateOpts) -> Option<String> {
    if let Some(why) = in_use(state, o).await {
        return Some(why);
    }
    match procs(state).await {
        None => Some("查不了进程表".into()),
        // Quitting the GUI would not free the bundle: asking it would only close it for nothing.
        Some(p) if p.stray => Some("还有别的 rApp 进程开着".into()),
        Some(_) => None,
    }
}

/// `auto_busy` without the process table: someone used this Mac, here or from far away.
async fn in_use(state: &State, o: &UpdateOpts) -> Option<String> {
    if !state.activity.quiet_for(o.quiet) {
        return Some("最近有远程操作".into());
    }
    if state.activity.windows() > 0 {
        return Some("本机开着远程窗口".into());
    }
    let idle = if let Some(sw) = own_switcher(o) {
        tokio::task::spawn_blocking(move || sw.idle()).await.ok().flatten()
    } else {
        let args: Vec<String> = up::IOREG_ARGS.iter().map(|a| a.to_string()).collect();
        match blocking(state, move |r| r.run(IOREG, &args)).await {
            Ok(out) if out.code == 0 => up::parse_hid_idle(&out.stdout),
            _ => None,
        }
    };
    match idle {
        None => Some("读不到本机空闲时间".into()),
        Some(d) if d < o.quiet => Some("最近本机有人操作".into()),
        Some(_) => None,
    }
}

/// The bundle holds another version than the one running; an unreadable one is no change.
#[cfg(target_os = "macos")]
fn disk_differs(disk: Option<&str>, running: &str) -> bool {
    match (disk.and_then(up::canonical_version), up::canonical_version(running)) {
        (Some(d), Some(r)) => d != r,
        _ => false,
    }
}

/// Multi-account §6.2: the account that installed rApp upgraded the bundle under this service
/// (or a pkg did). Once nobody has used this Mac for `quiet`, exit for launchd to start the new
/// version, as after an own install; whether this account can replace the app does not matter.
/// The process table is not asked: nothing is swapped here, only this service starts again.
/// System mode (`rapp-daemon`) is left as it is (§7).
#[cfg(target_os = "macos")]
async fn restart_for_disk_version(state: &Arc<State>, o: &UpdateOpts) {
    if o.switcher.is_some() || !o.launchd {
        return;
    }
    let running = {
        let u = state.update.lock().unwrap();
        if u.busy {
            return;
        }
        u.current.clone()
    };
    let Some(running) = running else { return };
    let bundle = o.bundle.clone();
    let disk = blocking(state, move |r| up::bundle_version(r, &bundle)).await;
    if !disk_differs(disk.as_deref(), &running) || in_use(state, o).await.is_some() {
        return;
    }
    // An install of our own that started meanwhile restarts by itself; none starts after this.
    let Some(busy) = Busy::begin(state) else { return };
    busy.keep();
    state.log.event(Lvl::Info, "restart_for_disk_version", json!({"running": running, "disk": disk}));
    state.restart.send_replace(true);
}

/// Every `idle_poll`: a ready version installs itself when allowed and nobody has used this Mac
/// for `quiet`. The GUI is asked to quit; when rApp is still open after that, it comes back and
/// the next try waits `auto_backoff`.
async fn try_auto(state: &Arc<State>, o: &UpdateOpts) {
    if !auto_allowed(state, o, "ready") {
        return set_auto_wait(state, None);
    }
    if state.update.lock().unwrap().auto_after.is_some_and(|t| Instant::now() < t) {
        return set_auto_wait(state, Some("刚才 rApp 没能关掉，过一会儿再试".into()));
    }
    let why = auto_busy(state, o).await;
    set_auto_wait(state, why.clone());
    if why.is_some() {
        return;
    }
    let Some(busy) = Busy::begin(state) else { return };
    if !auto_allowed(state, o, "ready") {
        return;
    }
    match quit_gui_and_wait(state, o, None, By::Auto).await {
        Ok(gui_was_open) => put_in_place(state, busy, Mode::Auto, By::Auto, gui_was_open, false).await,
        Err(_) => {
            state.log.event(Lvl::Info, "update_auto_skipped", json!({"reason": STILL_OPEN}));
            state.update.lock().unwrap().auto_after = Some(Instant::now() + o.auto_backoff);
        }
    }
}

/// Remembers (and logs once) why the auto install is waiting.
fn set_auto_wait(state: &State, why: Option<String>) {
    let same = state.update.lock().unwrap().auto_wait == why;
    if same {
        return;
    }
    if let Some(w) = &why {
        state.log.event(Lvl::Info, "update_auto_wait", json!({"reason": w}));
    }
    modify(state, |u| u.auto_wait = why);
}

/// The version in `latest` is still the one on offer (not dismissed, not superseded).
fn still_offered(state: &State) -> bool {
    let (current, latest) = {
        let u = state.update.lock().unwrap();
        (u.current.clone(), u.latest.clone())
    };
    let Some(current) = current else { return false };
    latest.is_some() && up::offer(&up::load_cache(&cache_file(state)), &current) == latest
}

/// Everything an auto install needs except "nobody is using this Mac" (U-4c). Checked again
/// after every await. A ready version that was dismissed meanwhile goes back to idle.
fn auto_allowed(state: &State, o: &UpdateOpts, want: &str) -> bool {
    if !still_offered(state) {
        modify(state, |u| {
            if u.state == "ready" {
                u.state = "idle";
                (u.ready_app, u.needs_confirm) = (None, false);
            }
        });
        return false;
    }
    if !o.launchd || !state.cfg.lock().unwrap().auto_update() {
        return false;
    }
    let u = state.update.lock().unwrap();
    if u.failed_auto_version.is_some() && u.failed_auto_version == u.latest {
        return false;
    }
    u.state == want && !u.needs_confirm && !u.needs_admin
}

/// U-3e: a leftover from a twice-failed install may be the only copy of a version, and
/// install's first step would delete it, so nothing installs until someone clears it.
fn leftover(state: &State) -> bool {
    let Some(o) = &opts(state) else { return false };
    if o.switcher.is_some() {
        return false;
    }
    let staged = o.bundle.parent().map(|d| d.join(".rapp-new.app"));
    let dir = previous_dir(state);
    let aside = [dir.join(up::ASIDE), dir.join(up::LEGACY_ASIDE)];
    let found = staged.iter().chain(&aside).any(|p| std::fs::symlink_metadata(p).is_ok());
    if found {
        fail(state, Stage::Install, &said(LEFTOVER_CODE, LEFTOVER));
    }
    found
}

async fn reopen_gui(state: &State, o: &UpdateOpts) {
    if let Some(sw) = own_switcher(o) {
        let dir = o.bundle.clone();
        let _ = tokio::task::spawn_blocking(move || sw.reopen_gui(&dir)).await;
        return;
    }
    let b = o.bundle.display().to_string();
    let _ = blocking(state, move |r| r.run(OPEN, &[b])).await;
}

/// The install is off: the GUI may stay, and comes back if it quit for this.
async fn give_back_gui(state: &State, o: &UpdateOpts, gui_was_open: bool) {
    modify(state, |u| u.quit_gui = false);
    if gui_was_open {
        reopen_gui(state, o).await;
    }
}

/// An error reply with its fixed `code` (cli-update §5.4) beside the Chinese text.
fn code_err(code: &str, msg: &str) -> Value {
    json!({"ok": false, "error": msg, "code": code})
}

fn page_err(code: &str, msg: &str, page: Option<String>) -> Value {
    json!({"ok": false, "error": msg, "code": code, "page": page})
}

/// LEFTOVER's refusal: `code` stays `failed` (the CLI fails with it), the words' code goes in `error_code`.
fn leftover_err() -> Value {
    json!({"ok": false, "error": LEFTOVER, "code": "failed", "error_code": LEFTOVER_CODE})
}

/// "<what> 任务异常": a blocking task of the updater panicked.
fn task_crashed(what: &str) -> String {
    said::say("upd_task_crashed", json!({"what": what}), format!("{what} 任务异常"))
}

/// The status's `error_code` (cli-update §5.4) from the failure's codes: one of [`ERROR_CODES`] when the failure
/// is just that, else `failed`.
fn error_code(codes: Option<&[Part]>) -> &'static str {
    match codes {
        Some([p]) => ERROR_CODES.into_iter().find(|c| *c == p.code).unwrap_or("failed"),
        _ => "failed",
    }
}

/// Swaps in the ready version (or `previous/` for a rollback), writes the marker and asks for the
/// restart (K12, K13, K15, K25). When the GUI was open, a failure opens it again.
async fn put_in_place(state: &Arc<State>, busy: Busy, mode: Mode, by: By, gui_was_open: bool, confirm: bool) {
    let Some(o) = opts(state) else { return };
    let manual = mode != Mode::Auto;
    let failed = |stage, reason: &str| {
        fail(state, stage, reason);
        let o = o.clone();
        async move { give_back_gui(state, &o, gui_was_open).await }
    };
    if let Some(sw) = o.switcher.clone() {
        let to = if mode == Mode::Rollback {
            let sw_p = sw.clone();
            let prev = tokio::task::spawn_blocking(move || sw_p.status().and_then(|s| s.previous))
                .await
                .ok()
                .flatten();
            match prev {
                Some(p) => p,
                None => return failed(Stage::Install, &said(NO_PREVIOUS_CODE, NO_PREVIOUS)).await,
            }
        } else {
            let latest = state.update.lock().unwrap().latest.clone();
            match latest {
                Some(v) => v,
                None => return failed(Stage::Install, &said(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL)).await,
            }
        };
        let from = state.update.lock().unwrap().current.clone().unwrap_or_default();
        let before = std::mem::replace(&mut state.update.lock().unwrap().state, "installing");
        state.notify();
        let mut why = procs_in_use(state).await;
        if why.is_none() && !manual {
            why = auto_busy(state, &o).await;
        }
        let wanted = match mode {
            Mode::Auto => auto_allowed(state, &o, "installing"),
            Mode::Manual => still_offered(state),
            Mode::Rollback => true,
        };
        if why.is_some() || !wanted {
            let gone = !still_offered(state);
            modify(state, |u| {
                u.state = before;
                if before == "ready" && gone {
                    (u.state, u.ready_app, u.needs_confirm) = ("idle", None, false);
                }
            });
            return match (manual, why) {
                (true, Some(why)) => failed(Stage::Install, &why).await,
                (true, None) => failed(Stage::Install, &said(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL)).await,
                (false, _) => give_back_gui(state, &o, gui_was_open).await,
            };
        }
        let canon = |v: &str| up::canonical_version(v).unwrap_or_else(|| v.to_string());
        let m = Marker {
            from: canon(&from),
            to: canon(&to),
            at: up::now_secs(),
            gui_was_open,
            mode: mode.as_str().into(),
            perms_before: state.permissions.lock().unwrap().clone(),
            by: by.as_str().into(),
        };
        if let Err(e) = up::write_marker(&state.home, &m) {
            state.log.msg(Lvl::Warn, format!("update: write marker: {e}"));
        }
        let res = if mode == Mode::Rollback {
            tokio::task::spawn_blocking(move || sw.rollback())
                .await
                .unwrap_or_else(|_| Err(task_crashed("rollback")))
        } else {
            let to_c = to.clone();
            tokio::task::spawn_blocking(move || sw.apply(&to_c, confirm))
                .await
                .unwrap_or_else(|_| Err(task_crashed("apply")))
        };
        match res {
            Ok(()) => {
                // `rapp-svc` stops this service via `take-over` (Windows), `rapp-daemon` via
                // `launchctl kickstart -k` (macOS); nothing else to do. The headless Linux package exits by
                // itself and systemd starts the new version.
                let restart = o.switcher.as_ref().is_some_and(|sw| sw.restarts_itself());
                busy.keep();
                if restart {
                    state.restart.send_replace(true);
                }
            }
            Err(reason) => {
                up::clear_marker(&state.home);
                failed(Stage::Install, &reason).await;
            }
        }
        return;
    }

    if leftover(state) {
        return give_back_gui(state, &o, gui_was_open).await;
    }
    let prev_dir = previous_dir(state);
    let (src, to) = if mode == Mode::Rollback {
        let src = up::previous_app(&prev_dir);
        let s = src.clone();
        match blocking(state, move |r| up::verify_local(r, &s).map(|_| up::bundle_version(r, &s))).await {
            Err(f) => return failed(f.stage, &f.reason).await,
            Ok(None) => return failed(Stage::Verify, &said("upd_previous_version_unreadable", "读不到上一版的版本号")).await,
            Ok(Some(v)) => (src, v),
        }
    } else {
        let ready = {
            let u = state.update.lock().unwrap();
            u.ready_app.clone().zip(u.latest.clone())
        };
        match ready {
            Some(r) => r,
            None => return failed(Stage::Install, &said(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL)).await,
        }
    };
    let from = state.update.lock().unwrap().current.clone().unwrap_or_default();
    // The last gate (fix round 1): from here on B's opens are refused, then everything is checked
    // once more after the last await, right before the swap. A manual install or rollback goes
    // in over open sessions: they drop with the restart.
    let before = std::mem::replace(&mut state.update.lock().unwrap().state, "installing");
    state.notify();
    let mut why = procs_in_use(state).await;
    if why.is_none() && !manual {
        why = auto_busy(state, &o).await;
    }
    if leftover(state) {
        return give_back_gui(state, &o, gui_was_open).await;
    }
    let wanted = match mode {
        Mode::Auto => auto_allowed(state, &o, "installing"),
        Mode::Manual => still_offered(state),
        Mode::Rollback => true,
    };
    if why.is_some() || !wanted {
        let gone = !still_offered(state);
        modify(state, |u| {
            u.state = before;
            if before == "ready" && gone {
                (u.state, u.ready_app, u.needs_confirm) = ("idle", None, false);
            }
        });
        return match (manual, why) {
            (true, Some(why)) => failed(Stage::Install, &why).await,
            // Dismissed or superseded while the GUI was going: `rapp update` must hear of it.
            (true, None) => failed(Stage::Install, &said(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL)).await,
            (false, _) => give_back_gui(state, &o, gui_was_open).await,
        };
    }
    let (bundle, pd) = (o.bundle.clone(), prev_dir.clone());
    match blocking(state, move |r| up::install(r, &src, &bundle, &pd)).await {
        Ok(()) => {
            let canon = |v: &str| up::canonical_version(v).unwrap_or_else(|| v.to_string());
            let m = Marker {
                from: canon(&from),
                to: canon(&to),
                at: up::now_secs(),
                gui_was_open,
                mode: mode.as_str().into(),
                perms_before: state.permissions.lock().unwrap().clone(),
                by: by.as_str().into(),
            };
            if let Err(e) = up::write_marker(&state.home, &m) {
                state.log.msg(Lvl::Warn, format!("update: write marker: {e}"));
            }
            busy.keep();
            state.restart.send_replace(true);
        }
        Err(InstallError::NeedsAdmin) if mode != Mode::Rollback => {
            state.log.event(Lvl::Warn, "update_failed", json!({"stage": "install", "reason": NEEDS_ADMIN}));
            modify(state, |u| {
                u.state = "ready";
                u.needs_admin = true;
            });
            give_back_gui(state, &o, gui_was_open).await;
        }
        Err(InstallError::NeedsAdmin) => {
            state.update.lock().unwrap().needs_admin = true;
            failed(Stage::Install, &said(NEEDS_ADMIN_CODE, NEEDS_ADMIN)).await;
        }
        Err(InstallError::Failed(reason)) => failed(Stage::Install, &reason).await,
    }
}

/// cli-update §5.2: raise `quit_gui`, then wait for the asking connection to close (at most
/// `gui_wait`) and for no bundle process that blocks the swap (at most `gui_wait` more).
/// Ok(whether the GUI was open, so it comes back after the restart). Still open: `quit_gui`
/// drops, the GUI comes back, Err. A GUI that asked itself was open, even if it is gone by the
/// time ps looks.
async fn quit_gui_and_wait(state: &Arc<State>, o: &UpdateOpts, closed: Option<watch::Receiver<()>>, by: By) -> Result<bool, bool> {
    // Read before the GUI hears `quit_gui`: it may be gone by the next ps.
    let gui_was_open = by == By::Gui || procs(state).await.is_some_and(|p| p.gui);
    modify(state, |u| u.quit_gui = true);
    if let Some(mut closed) = closed {
        // Nothing is ever sent: `changed` returns once the connection's sender is dropped.
        let _ = tokio::time::timeout(o.gui_wait, closed.changed()).await;
    }
    let deadline = Instant::now() + o.gui_wait;
    loop {
        if procs(state).await.is_some_and(|p| !p.blocking) {
            return Ok(gui_was_open);
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        tokio::time::sleep(MANUAL_POLL.min(deadline - now)).await;
    }
    give_back_gui(state, o, gui_was_open).await;
    Err(gui_was_open)
}

/// `update_apply` (K20). On ok the GUI quits; the install runs once rApp is closed.
pub async fn apply(state: &Arc<State>, confirm: bool, by: By, closed: watch::Receiver<()>) -> Value {
    let Some(o) = opts(state) else { return code_err(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL) };
    if by_installer(state) {
        return not_owner();
    }
    {
        let u = state.update.lock().unwrap();
        if u.state != "ready" {
            return code_err(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL);
        }
        if u.needs_confirm && !confirm {
            return code_err("needs_confirm", "需要确认");
        }
        if u.needs_admin {
            return page_err(NEEDS_ADMIN_CODE, NEEDS_ADMIN, u.page.clone());
        }
        if !o.launchd {
            return page_err(NOT_LAUNCHD_CODE, NOT_LAUNCHD, u.page.clone());
        }
    }
    if leftover(state) {
        return leftover_err();
    }
    // A pipeline or install already running would leave the GUI gone with nothing happening.
    let Some(busy) = Busy::begin(state) else { return code_err("busy", BUSY) };
    if state.update.lock().unwrap().state != "ready" {
        return code_err(NOTHING_TO_INSTALL_CODE, NOTHING_TO_INSTALL);
    }
    let state = state.clone();
    tokio::spawn(async move {
        match quit_gui_and_wait(&state, &o, Some(closed), by).await {
            Ok(gui_was_open) => put_in_place(&state, busy, Mode::Manual, by, gui_was_open, confirm).await,
            Err(_) => fail(&state, Stage::Install, &said(STILL_OPEN_CODE, STILL_OPEN)),
        }
    });
    ok(json!({}))
}

/// `update_rollback` (K13): swap with `previous/rapp.backup`, the same way as a manual install.
pub async fn rollback(state: &Arc<State>, by: By, closed: watch::Receiver<()>) -> Value {
    let Some(o) = opts(state) else { return code_err(NO_PREVIOUS_CODE, NO_PREVIOUS) };
    if by_installer(state) {
        return not_owner();
    }
    if !o.launchd {
        return page_err(NOT_LAUNCHD_CODE, NOT_LAUNCHD, state.update.lock().unwrap().page.clone());
    }
    let has_prev = if let Some(sw) = o.switcher.as_ref() {
        sw.status().is_some_and(|s| s.previous.is_some())
    } else {
        up::previous_app(&previous_dir(state)).is_dir()
    };
    if state.update.lock().unwrap().state == "off" || !has_prev {
        return code_err(NO_PREVIOUS_CODE, NO_PREVIOUS);
    }
    if leftover(state) {
        return leftover_err();
    }
    let Some(busy) = Busy::begin(state) else { return code_err("busy", BUSY) };
    // An earlier failure (a check, say) is not this rollback's: `rapp update rollback` reads
    // `failed` as its own.
    modify(state, |u| {
        if u.state == "failed" {
            u.state = "idle";
            (u.error, u.failed_stage) = (None, None);
        }
    });
    let state = state.clone();
    tokio::spawn(async move {
        match quit_gui_and_wait(&state, &o, Some(closed), by).await {
            Ok(gui_was_open) => {
                // I-2: the older service must not fetch and install the version it is leaving.
                let from = state.update.lock().unwrap().current.clone();
                if let Some(v) = from {
                    dismiss(&state, &v);
                }
                put_in_place(&state, busy, Mode::Rollback, by, gui_was_open, false).await;
            }
            Err(_) => fail(&state, Stage::Install, &said(STILL_OPEN_CODE, STILL_OPEN)),
        }
    });
    ok(json!({}))
}

/// `update_dismiss {version}`: that version is not offered again until 检查更新.
pub fn dismiss(state: &State, version: &str) -> Value {
    let Some(v) = up::canonical_version(version) else { return code_err("upd_version_invalid", "版本号不对") };
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    c.dismissed_version = Some(v.clone());
    if let Err(e) = up::save_cache(&p, &c) {
        return err(&format!("save cache: {e}"));
    }
    modify(state, |u| {
        if !u.busy && u.latest.as_deref() == Some(v.as_str()) && matches!(u.state, "ready" | "failed") {
            u.state = "idle";
            (u.error, u.failed_stage, u.ready_app) = (None, None, None);
            (u.needs_confirm, u.needs_admin) = (false, false);
        }
    });
    state.notify();
    ok(json!({}))
}

/// `set_update {auto_update?, check_updates?}`.
pub fn set(state: &State, auto_update: Option<bool>, check_updates: Option<bool>) -> Value {
    let mut cfg = state.cfg.lock().unwrap();
    if let Some(a) = auto_update {
        cfg.auto_update = Some(a);
    }
    if let Some(c) = check_updates {
        cfg.check_updates = Some(c);
    }
    if let Err(e) = cfg.save(&state.home) {
        return err(&format!("save config: {e:#}"));
    }
    drop(cfg);
    state.notify();
    ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the screen-only daemon installed, the installed app updates through its socket.
    #[cfg(target_os = "macos")]
    #[test]
    fn screen_daemon_takes_over_updates_of_the_installed_app() {
        let d = tempfile::tempdir().unwrap();
        let app = d.path().join("rapp.app");
        let plist = d.path().join("com.rapp.screen-daemon.plist");
        let sock = d.path().join("screen.sock");
        let owner = d.path().join("owner");
        std::fs::write(&owner, "uid=501\nname=bruce\n").unwrap();
        assert!(screen_switcher_at(&app, &app, &plist, &owner, 501, sock.clone()).is_none(), "not installed");
        std::fs::write(&plist, "").unwrap();
        let sw = screen_switcher_at(&app, &app, &plist, &owner, 501, sock.clone()).expect("installed");
        assert_eq!(sw.name(), "rapp-daemon");
        assert!(!sw.runs_the_app(), "the service still reads its own bundle");
        assert!(screen_switcher_at(&d.path().join("other.app"), &app, &plist, &owner, 501, sock.clone()).is_none(), "a copy elsewhere");
        assert!(screen_switcher_at(&app, &app, &plist, &owner, 502, sock.clone()).is_none(), "another account's service");
        std::fs::remove_file(&owner).unwrap();
        assert!(screen_switcher_at(&app, &app, &plist, &owner, 501, sock).is_none(), "no owner file");
    }

    #[test]
    fn ps_lines_with_spaces_in_the_path() {
        assert_eq!(
            ps_fields("  417     1 /Applications/My App.app/Contents/MacOS/My App"),
            Some((417, 1, "/Applications/My App.app/Contents/MacOS/My App"))
        );
        assert_eq!(ps_fields("x 1 /bin/sh"), None);
        assert_eq!(ps_fields("12"), None);
    }

    #[test]
    fn which_bundle_processes_block_and_which_is_the_gui() {
        let b = "/Applications/rApp.app";
        let ps = |extra: &str| format!("  10     1 {b}/Contents/MacOS/rapp-service\n  11    10 {b}/Contents/MacOS/rapp-host\n{extra}");
        let free = Some(Procs { blocking: false, gui: false, stray: false });
        // Its own children, text terminals, the CLI (by either path) and other apps never block.
        let quiet = format!(
            "  20     1 {b}/Contents/MacOS/rapp-term\n  21     1 {b}/Contents/MacOS/rapp-cli\n  22     1 {}\n  23     1 /bin/zsh\n",
            up::CLI_LINK
        );
        assert_eq!(read_procs(&ps(&quiet), 10, b), free);
        assert_eq!(
            read_procs(&ps(&format!("  30     1 {b}/Contents/MacOS/rapp\n")), 10, b),
            Some(Procs { blocking: true, gui: true, stray: false })
        );
        // The GUI's hub and the hub's clients go with it.
        let family = format!(
            "  30     1 {b}/Contents/MacOS/rapp\n  32    30 {b}/Contents/MacOS/rapp-hub\n  33    32 {b}/Contents/MacOS/rapp-client\n"
        );
        assert_eq!(read_procs(&ps(&family), 10, b), Some(Procs { blocking: true, gui: true, stray: false }));
        // One left behind by nobody stays whatever the GUI does.
        let helper = format!("  31     1 {b}/Contents/Helpers/x\n");
        assert_eq!(read_procs(&ps(&helper), 10, b), Some(Procs { blocking: true, gui: false, stray: true }));
        let orphan = format!("  30     1 {b}/Contents/MacOS/rapp\n  34     1 {b}/Contents/MacOS/rapp-client\n");
        assert_eq!(read_procs(&ps(&orphan), 10, b), Some(Procs { blocking: true, gui: true, stray: true }));
        // ps that does not show this service cannot be trusted.
        assert_eq!(read_procs(&ps(""), 99, b), None);
        assert_eq!(read_procs("", 10, b), None);
    }

    #[test]
    fn failure_texts_have_codes() {
        let one = |code: &str, zh: &str| said::parts_of(&said(code, zh));
        let codes = [
            one(STILL_OPEN_CODE, STILL_OPEN),
            one(NEEDS_ADMIN_CODE, NEEDS_ADMIN),
            one(NOT_LAUNCHD_CODE, NOT_LAUNCHD),
            one(LEFTOVER_CODE, LEFTOVER),
            None,
        ];
        assert_eq!(codes.each_ref().map(|c| error_code(c.as_deref())), ["still_open", "needs_admin", "not_launchd", "failed", "failed"]);
        assert_eq!(leftover_err(), json!({"ok": false, "error": LEFTOVER, "code": "failed", "error_code": "upd_leftover"}));
        assert_eq!([By::Gui, By::Cli, By::Auto].map(By::as_str), ["gui", "cli", "auto"]);
    }

    #[test]
    fn only_https_or_local_test_urls() {
        assert!(url_ok("https://github.com/x/latest.json"));
        assert!(url_ok("http://127.0.0.1:8080/latest.json"));
        for u in ["-K/etc/x", "http://example.com/x", "file:///etc/passwd", "http://127.0.0.1.evil/x", ""] {
            assert!(!url_ok(u), "{u}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn replacing_needs_write_access_to_the_app_and_its_folder() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Applications");
        let app = dir.join("rapp.app");
        std::fs::create_dir_all(&app).unwrap();
        let mode = |p: &std::path::Path, m| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        assert!(can_replace(&app));
        mode(&app, 0o555);
        assert!(!can_replace(&app), "the app itself is not ours");
        mode(&app, 0o755);
        mode(&dir, 0o555);
        assert!(!can_replace(&app), "its folder is not ours");
        mode(&dir, 0o755);
        assert!(!can_replace(&tmp.path().join("gone.app")), "missing");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_different_version_on_disk() {
        assert!(disk_differs(Some("0.5.0"), "0.4.1"));
        assert!(disk_differs(Some("0.4.0"), "0.4.1"), "older counts too: the installer rolled back");
        assert!(!disk_differs(Some("v0.4.1"), "0.4.1"));
        assert!(!disk_differs(Some("0.4.1"), "0.4.1"));
        assert!(!disk_differs(None, "0.4.1"), "unreadable is not a change");
        assert!(!disk_differs(Some("garbage"), "0.4.1"));
        assert!(!disk_differs(Some("0.5.0"), "garbage"));
    }

    #[test]
    fn rollback_mode_names() {
        assert_eq!([Mode::Auto, Mode::Manual, Mode::Rollback].map(Mode::as_str), ["auto", "manual", "rollback"]);
    }
}
