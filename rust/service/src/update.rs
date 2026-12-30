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
/// A Host device puts a new version in once nobody typed here or from far away for this long (reliability step 1 §5.1)…
pub(crate) const HOST_TYPING_QUIET: Duration = Duration::from_secs(60);
/// …or once it has waited this long for the typing to stop.
pub(crate) const HOST_TYPING_MAX: Duration = Duration::from_secs(600);
/// Why a Host device's install waits.
const TYPING: &str = "最近 60 秒有人在打字";
/// Failed downloads and installs of one version after which a Host device tells its owner (§5.2)…
pub(crate) const HOST_FAILS: u32 = 3;
/// …or this many seconds after the version was first seen without it going in.
pub(crate) const HOST_NOT_YET: u64 = 24 * 3600;
/// The key of the 需要你 row that says a Host device could not upgrade.
pub(crate) const UPDATE_FAILED_KEY: &str = "host-update-failed";
/// Code of that row's text, 「这台没能升级到 <version>：<why>」.
const HOST_FAILED_CODE: &str = "upd_host_failed";
/// The why of that row when nothing failed and nothing else is known.
const NOT_YET: &str = "一天了还没装上";
/// Code of [`NOT_YET`].
const NOT_YET_CODE: &str = "upd_host_not_yet";
/// The why of that row at once when the new version's signature changed (森·太一 12-25, §5.2): not put in until confirmed.
const NEW_SIGNATURE: &str = "新版本的签名和原来的不一样，所以没装。要装就在 rApp 的「版本与升级」里点「仍然安装」，或运行 rapp update --yes";
/// Code of [`NEW_SIGNATURE`].
const NEW_SIGNATURE_CODE: &str = "upd_host_new_signature";
/// The key of the plain notice that a new version waits because automatic upgrades are off (森·太一 12-25, §5.1).
pub(crate) const UPDATE_OFF_KEY: &str = "host-update-off";
/// Code of that notice's text, 「有新版本 <version>，自动升级关着，要升就运行 rapp update」.
const AUTO_OFF_CODE: &str = "upd_host_auto_off";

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
    /// Failed downloads and installs of `latest` (reliability step 1 §5.2), kept in the cache too.
    fails: u32,
    /// The reason of the last of them.
    fail_why: Option<String>,
    /// When `latest` was first fetched (epoch seconds), kept in the cache.
    first_seen: Option<u64>,
    /// A Host device: the version found ready to install, and when.
    host_ready: Option<(String, u64)>,
    /// A Host device: when the install of the ready version first waited for typing to stop.
    host_waited: Option<u64>,
    /// The proxy last logged as in use (`update_proxy`), so that it is logged once.
    proxy_noted: Option<String>,
    /// How far this computer's clock is ahead of a server's, in seconds (behind: negative), from the `Date` of the last
    /// response the update fetched with one (sf-clock). None: no server said, and the clock is not judged by it.
    pub clock_skew: Option<i64>,
    /// The version on offer is held because this computer's clock is wrong (sf-clock): why, as said.
    clock_why: Option<String>,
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
            fails: 0,
            fail_why: None,
            first_seen: None,
            host_ready: None,
            host_waited: None,
            proxy_noted: None,
            clock_skew: None,
            clock_why: None,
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

/// `update_failed {stage, reason}` and state `failed`. `reason` is never a URL (spec §7). A failure of a version newer
/// than the running one counts towards telling a Host device's owner (reliability step 1 §5.2).
fn fail(state: &State, stage: Stage, reason: &str) {
    state.log.event(Lvl::Warn, "update_failed", json!({"stage": stage.as_str(), "reason": reason}));
    let mut counted = None;
    modify(state, |u| {
        u.state = "failed";
        u.error = Some(reason.to_string());
        u.error_parts = parts(reason);
        u.failed_stage = Some(stage);
        u.progress = None;
        if u.latest.as_deref().zip(u.current.as_deref()).is_some_and(|(l, c)| up::is_newer(l, c)) {
            u.fails += 1;
            u.fail_why = Some(reason.to_string());
            counted = Some((u.latest.clone(), u.fails));
        }
    });
    let Some((latest, fails)) = counted else { return };
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    if c.latest_version == latest {
        c.fails = fails;
        if let Err(e) = up::save_cache(&p, &c) {
            state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
        }
    }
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
    // sf-clock: how far this computer's clock is off, when a server said; held for it, when it is.
    if let Some(s) = u.clock_skew {
        v["clock_skew_s"] = json!(s);
    }
    if u.clock_why.is_some() {
        v["clock_wrong"] = json!(true);
    }
    // rt-update: the round table's window this rApp carries, and copies put in by hand that updates leave alone.
    if let Some(o) = state.update_opts.as_ref() {
        v["roundtable"] = crate::roundtable::carried(&o.bundle);
        v["roundtable_others"] = json!(crate::roundtable::others_here());
    }
    v
}

/// The `Date` a server answered with (epoch seconds), measured against this computer's clock now (sf-clock).
fn note_clock(state: &State, date: Option<u64>) {
    let Some(d) = date else { return };
    let skew = up::clock::skew(up::now_secs(), d);
    modify(state, |u| u.clock_skew = Some(skew));
}

/// Whether the downloaded version is held for this computer's clock (sf-clock, 东家 12-26): codesign said so
/// (`signature`), or the last server's `Date` is more than [`up::clock::SKEW_MAX_SECS`] away.
pub(crate) fn clock_holds(signature: bool, skew: Option<i64>) -> bool {
    signature || up::clock::skew_wrong(skew)
}

/// sf-clock: this computer's clock is wrong, so the download's signature cannot be judged. It does not go in and is
/// not counted as a failure (nor as a new signature); every timer checks again until the clock is right, then it goes
/// in as usual.
fn hold_for_clock(state: &State) {
    let (skew, first) = {
        let u = state.update.lock().unwrap();
        (u.clock_skew, u.clock_why.is_none())
    };
    let why = up::clock::clock_reason(skew);
    if first {
        state.log.event(Lvl::Warn, "update_clock", json!({"skew_s": skew, "version": state.update.lock().unwrap().latest}));
    }
    modify(state, |u| {
        u.state = "failed";
        u.error = Some(why.clone());
        u.error_parts = parts(&why);
        u.failed_stage = Some(Stage::Verify);
        (u.progress, u.ready_app, u.needs_confirm) = (None, None, false);
        u.clock_why = Some(why);
    });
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
    let cache = up::load_cache(&cache_file(state));
    let latest = cache.latest_version;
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
        (u.fails, u.first_seen) = (cache.fails, cache.first_seen);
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
/// SF-261214-03), and this service puts it in itself, without waking the Host (reliability step 1 §5.1, [`try_host`]).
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
                    if host_waits(state) {
                        try_host(state, o).await;
                    } else {
                        try_auto(state, o).await;
                    }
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
    // `rapp update --proxy` wins over the one kept by `rapp update proxy`; with neither, the system's (reliability step 1
    // §5.4), read only when something is to be fetched.
    let set_proxy = proxy.or_else(|| state.cfg.lock().unwrap().update_proxy.clone());
    let mut proxy: Option<Option<String>> = None;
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
    // Held for the clock: every timer fetches, to see the clock right again soon (sf-clock).
    let held = state.update.lock().unwrap().clock_why.is_some();
    let fetch =
        force || held || up::should_check_every(&cache, now, check_every(state)) || (wanted.is_some() && have != wanted);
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
        // The usual feed is asked at the website first, then GitHub (reliability step 1 §5.3); one set by hand (a test,
        // `update_url`, rapp-svc's) alone.
        let urls: Vec<String> = if url == up::DEFAULT_URL {
            up::MANIFEST_URLS.iter().map(|u| u.to_string()).collect()
        } else {
            vec![url]
        };
        modify(state, |u| {
            u.state = "checking";
            u.error = None;
        });
        let dir = o.cache_dir.clone();
        let manifest_proxy = resolve_proxy(state, &set_proxy, &mut proxy).await;
        let running = current.clone();
        match blocking(state, move |r| {
            let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
            up::fetch_manifest_any_dated(r, &urls, &dir, platform, manifest_proxy.as_deref(), &running)
        })
        .await
        {
            Err(reason) => return check_failed(state, &reason, was_ready),
            Ok((m, date)) => {
                note_clock(state, date);
                let latest = m.as_ref().and_then(|m| up::canonical_version(&m.version));
                let p = cache_file(state);
                let mut c = up::load_cache(&p);
                // A new version starts its own count: failures, and the day it may take (§5.2).
                if c.latest_version != latest {
                    (c.fails, c.first_seen) = (0, None);
                    state.update.lock().unwrap().fail_why = None;
                }
                if c.first_seen.is_none() && latest.as_deref().is_some_and(|l| up::is_newer(l, &current)) {
                    c.first_seen = Some(now);
                }
                (c.latest_version, c.last_checked_at) = (latest.clone(), Some(now));
                if let Some(m) = &m {
                    c.note_host(m);
                }
                if let Err(e) = up::save_cache(&p, &c) {
                    state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
                }
                {
                    let mut u = state.update.lock().unwrap();
                    (u.fails, u.first_seen) = (c.fails, c.first_seen);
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
            u.clock_why = None;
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
    let proxy = resolve_proxy(state, &set_proxy, &mut proxy).await;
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
                            // Windows has no word of the clock from its signature check: the server's Date alone.
                            if !dismissed && clock_holds(false, state.update.lock().unwrap().clock_skew) {
                                return hold_for_clock(state);
                            }
                            modify(state, |u| {
                                u.progress = None;
                                u.needs_admin = false;
                                if dismissed {
                                    u.state = "idle";
                                } else {
                                    u.state = "ready";
                                    u.needs_confirm = needs_confirm;
                                    u.clock_why = None;
                                }
                            });
                            return;
                        }
                        // rapp-daemon found codesign speaking of the clock (sf-clock).
                        "failed" if err.as_deref().and_then(said::parts_of).is_some_and(|p| p.iter().any(|p| p.code == up::clock::CLOCK_CODE)) => {
                            return hold_for_clock(state);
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
    let res = blocking(state, move |r| up::download_dated(r, &dir, &mm, dl_proxy.as_deref())).await;
    progress.abort();
    let zip = match res {
        Ok((zip, bytes, date)) => {
            note_clock(state, date);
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
            if !dismissed && clock_holds(ok.clock, state.update.lock().unwrap().clock_skew) {
                return hold_for_clock(state);
            }
            modify(state, |u| {
                u.progress = None;
                if dismissed {
                    u.state = "idle";
                } else {
                    u.state = "ready";
                    u.ready_app = Some(ok.app);
                    u.needs_confirm = ok.signature_changed;
                    u.clock_why = None;
                }
            });
        }
    }
}

/// The proxy for this pipeline: the one given or set, else the system's (reliability step 1 §5.4), read once into `got`.
/// The one in use is logged when it changes, host and port only.
async fn resolve_proxy(state: &State, set: &Option<String>, got: &mut Option<Option<String>>) -> Option<String> {
    if let Some(p) = got {
        return p.clone();
    }
    let (p, from) = match set {
        Some(p) => (Some(p.clone()), "set"),
        None => (blocking(state, up::system_proxy).await, "system"),
    };
    if let Some(url) = &p {
        note_proxy(state, from, url);
    }
    *got = Some(p.clone());
    p
}

/// `update_proxy {from, host, port}`, once for each proxy in use: never its account or password.
fn note_proxy(state: &State, from: &str, url: &str) {
    let (host, port) = proxy_host_port(url);
    let key = format!("{from} {host} {port:?}");
    {
        let mut u = state.update.lock().unwrap();
        if u.proxy_noted.as_deref() == Some(key.as_str()) {
            return;
        }
        u.proxy_noted = Some(key);
    }
    state.log.event(Lvl::Info, "update_proxy", json!({"from": from, "host": host, "port": port}));
}

/// The host and port of a proxy URL, without the scheme, the account and the path.
fn proxy_host_port(url: &str) -> (String, Option<u16>) {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or("");
    let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    if let Some((h, p)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
        return (h.to_string(), p.strip_prefix(':').and_then(|p| p.parse().ok()));
    }
    match rest.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().ok()),
        _ => (rest.to_string(), None),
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
/// keeps its shell across the swap, and `rapp update` itself runs as rapp-cli. The round table's window
/// (Contents/Helpers, rt-update) runs on from the old app too, so what is typed in it is not lost; rApp and
/// `rapp update` say afterwards that it is the old one, and closing and opening it again gives the new one.
const NEVER_BLOCK: [&str; 3] = ["rapp-term", "rapp-cli", "rapp-roundtable"];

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
    match hid_idle(state, o).await {
        None => Some("读不到本机空闲时间".into()),
        Some(d) if d < o.quiet => Some("最近本机有人操作".into()),
        Some(_) => None,
    }
}

/// The time since the last keyboard or mouse input at this machine (`ioreg`, or the switcher's); None when unreadable.
async fn hid_idle(state: &State, o: &UpdateOpts) -> Option<Duration> {
    if let Some(sw) = own_switcher(o) {
        return tokio::task::spawn_blocking(move || sw.idle()).await.ok().flatten();
    }
    let args: Vec<String> = up::IOREG_ARGS.iter().map(|a| a.to_string()).collect();
    match blocking(state, move |r| r.run(IOREG, &args)).await {
        Ok(out) if out.code == 0 => up::parse_hid_idle(&out.stdout),
        _ => None,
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

/// Every `idle_poll` on a device whose Host component is at work (reliability step 1 §5.1): a ready version goes in as
/// `rapp update --yes` puts it in (the GUI quits, the version is swapped, the GUI comes back after the restart), without
/// waiting for nobody to use rApp. Only typing holds it: see [`host_install_now`]. The Host is not woken for it.
async fn try_host(state: &Arc<State>, o: &UpdateOpts) {
    if !auto_allowed(state, o, "ready") {
        return set_auto_wait(state, None);
    }
    let now = up::now_secs();
    let ready_at = {
        let mut u = state.update.lock().unwrap();
        let v = u.latest.clone().unwrap_or_default();
        match &u.host_ready {
            Some((was, at)) if *was == v => *at,
            _ => {
                (u.host_ready, u.host_waited) = (Some((v, now)), None);
                now
            }
        }
    };
    let typing = typing(state, o).await;
    let waited = state.update.lock().unwrap().host_waited;
    if !host_install_now(ready_at, typing, waited, now) {
        if waited.is_none_or(|t| t < ready_at) {
            state.update.lock().unwrap().host_waited = Some(now);
        }
        return set_auto_wait(state, Some(TYPING.into()));
    }
    set_auto_wait(state, None);
    let Some(busy) = Busy::begin(state) else { return };
    if !auto_allowed(state, o, "ready") {
        return;
    }
    let latest = state.update.lock().unwrap().latest.clone();
    state.log.event(Lvl::Info, "update_host_install", json!({"version": latest, "typing": typing}));
    match quit_gui_and_wait(state, o, None, By::Auto).await {
        Ok(gui_was_open) => put_in_place(state, busy, Mode::Manual, By::Auto, gui_was_open, false).await,
        Err(_) => fail(state, Stage::Install, &said(STILL_OPEN_CODE, STILL_OPEN)),
    }
}

/// Someone typed in the last [`HOST_TYPING_QUIET`]: from far away (`remote_quiet` false), or at this machine
/// (`hid_idle` under it). An idle time that cannot be read is nobody typing.
fn typing_now(remote_quiet: bool, hid_idle: Option<Duration>) -> bool {
    !remote_quiet || hid_idle.is_some_and(|d| d < HOST_TYPING_QUIET)
}

async fn typing(state: &State, o: &UpdateOpts) -> bool {
    if !state.activity.quiet_for(HOST_TYPING_QUIET) {
        return true;
    }
    typing_now(true, hid_idle(state, o).await)
}

/// Whether a Host device puts in the version that became ready at `ready_at`, now (epoch seconds): at once unless
/// someone is `typing`; else once it has waited [`HOST_TYPING_MAX`] since `first_waited`, the first time this download
/// waited for typing (a wait from before `ready_at` was for another one).
pub(crate) fn host_install_now(ready_at: u64, typing: bool, first_waited: Option<u64>, now: u64) -> bool {
    if !typing {
        return true;
    }
    first_waited.filter(|&t| t >= ready_at).is_some_and(|t| now.saturating_sub(t) >= HOST_TYPING_MAX.as_secs())
}

/// What the owner is to hear of a Host device's upgrade (reliability step 1 §5.2).
#[derive(Debug, PartialEq)]
pub(crate) enum Due {
    /// 「这台没能升级到 <version>：…」.
    Tell(String),
    /// The version told of is in: the row goes.
    Clear,
}

/// `offered` (newer than `current`, not dismissed) failed `fails` times or was first seen 24 hours ago, or is
/// downloaded and `unconfirmed` (its signature changed: at once), and the owner was not `told` of it yet: tell. One
/// told of that runs now (or older): take it back.
pub(crate) fn notice_due(
    offered: Option<&str>,
    current: &str,
    fails: u32,
    first_seen: Option<u64>,
    unconfirmed: bool,
    told: Option<&str>,
    now: u64,
) -> Option<Due> {
    if told.is_some_and(|t| !up::is_newer(t, current)) {
        return Some(Due::Clear);
    }
    let v = offered?;
    if told == Some(v) {
        return None;
    }
    let late = first_seen.is_some_and(|f| now.saturating_sub(f) >= HOST_NOT_YET);
    (fails >= HOST_FAILS || late || unconfirmed).then(|| Due::Tell(v.to_string()))
}

/// With automatic upgrades off, the version on offer is told of once (森·太一 12-25, §5.1): the version, unless
/// `told` already.
pub(crate) fn auto_off_due(offered: Option<&str>, told: Option<&str>) -> Option<String> {
    offered.filter(|v| told != Some(*v)).map(str::to_string)
}

/// The plain notice (`info`, not 需要你) that `version` waits for automatic upgrades to be on, with its code.
fn auto_off_body(version: &str) -> Value {
    json!({
        "level": "info", "text": format!("有新版本 {version}，自动升级关着，要升就运行 rapp update"),
        "text_code": AUTO_OFF_CODE, "text_args": {"version": version},
    })
}

/// Why the version on offer is not in yet: the last failure, else what holds it.
fn not_installed_why(u: &UpdState) -> String {
    if let Some(w) = u.fail_why.as_ref().filter(|_| u.fails > 0) {
        return w.clone();
    }
    if let Some(e) = u.error.as_ref().filter(|_| u.state == "failed") {
        return e.clone();
    }
    if u.needs_admin {
        return said(NEEDS_ADMIN_CODE, NEEDS_ADMIN);
    }
    if u.needs_confirm {
        return said("needs_confirm", "需要确认");
    }
    u.auto_wait.clone().unwrap_or_else(|| said(NOT_YET_CODE, NOT_YET))
}

/// The 需要你 row: 「这台没能升级到 <version>：<why>」, with its code beside it when `why` has codes (i18n spec §2.3).
fn failed_body(version: &str, why: &str) -> Value {
    let mut body = json!({"level": "ask", "text": format!("这台没能升级到 {version}：{why}")});
    if let Some(p) = said::parts_of(why) {
        (body["text_code"], body["text_args"]) = (json!(HOST_FAILED_CODE), json!({"version": version}));
        body["text_why_codes"] = said::to_json(&p);
    }
    body
}

/// What a Host device's owner hears of its upgrade: under [`UPDATE_FAILED_KEY`], or [`UPDATE_OFF_KEY`] for `Off`.
#[derive(Debug)]
pub(crate) enum OwnerNotice {
    /// The 需要你 row to send, and the version it is for; `clock`: it says this computer's clock is wrong (sf-clock).
    Tell { version: String, body: Value, clock: bool },
    /// Take the row back.
    Clear,
    /// The clock is right again and the version passed its checks (sf-clock): take the row back, and do not tell of
    /// that version again.
    TakeBack,
    /// The plain notice that `version` waits because automatic upgrades are off.
    Off { version: String, body: Value },
}

/// What a Host device's owner is to hear of its upgrade now; None: nothing. Reads the cache: call it off the async
/// threads.
pub(crate) fn owner_notice(state: &State, now: u64) -> Option<OwnerNotice> {
    let (current, fails, first_seen, why, ready, unsigned, latest, clock, checked) = {
        let u = state.update.lock().unwrap();
        if u.state == "off" || u.by_installer {
            return None;
        }
        let ready = (u.state == "ready").then(|| u.latest.clone()).flatten();
        // Held for the clock (sf-clock): the reason, while it is what the status says.
        let clock = u.clock_why.clone().filter(|w| u.state == "failed" && u.error.as_ref() == Some(w));
        // Checked with the clock right: downloaded and verified, or going in.
        let checked = u.clock_why.is_none() && matches!(u.state, "ready" | "installing");
        let unsigned = u.needs_confirm && !u.needs_admin;
        (u.current.clone()?, u.fails, u.first_seen, not_installed_why(&u), ready, unsigned, u.latest.clone(), clock, checked)
    };
    let c = up::load_cache(&cache_file(state));
    let offered = up::offer(&c, &current);
    // The version on offer is downloaded and waits for its new signature to be confirmed.
    let unconfirmed = unsigned && ready.is_some() && ready == offered;
    // The version on offer is downloaded and held because this computer's clock is wrong: said at once (sf-clock).
    let clock = clock.filter(|_| latest.is_some() && latest == offered);
    let at_once = unconfirmed || clock.is_some();
    let due = notice_due(offered.as_deref(), &current, fails, first_seen, at_once, c.failed_told.as_deref(), now);
    if matches!(due, Some(Due::Clear)) {
        return Some(OwnerNotice::Clear);
    }
    // The row said the clock is wrong; the clock is right now and the same version passed its checks (sf-clock).
    if c.failed_told_clock && checked && latest.is_some() && c.failed_told == latest {
        return Some(OwnerNotice::TakeBack);
    }
    // Nothing more when this service cannot install by itself (not started by launchd / rapp-svc).
    if !state.update_opts.as_ref().is_some_and(|o| o.launchd) {
        return None;
    }
    // Automatic upgrades off: nothing goes in, as set; the owner hears of each version once, in a plain notice.
    if !state.cfg.lock().unwrap().auto_update() {
        let version = auto_off_due(offered.as_deref(), c.off_told.as_deref())?;
        return Some(OwnerNotice::Off { body: auto_off_body(&version), version });
    }
    match due? {
        Due::Clear => Some(OwnerNotice::Clear),
        Due::Tell(version) => {
            let why = match &clock {
                Some(w) => w.clone(),
                None if unconfirmed => said(NEW_SIGNATURE_CODE, NEW_SIGNATURE),
                None => why,
            };
            Some(OwnerNotice::Tell { body: failed_body(&version, &why), version, clock: clock.is_some() })
        }
    }
}

/// The owner was told of `version` (None: the row was taken back); `clock`: the row says the clock is wrong (sf-clock).
pub(crate) fn told_owner(state: &State, version: Option<String>, clock: bool) {
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    c.failed_told_clock = clock && version.is_some();
    c.failed_told = version;
    if let Err(e) = up::save_cache(&p, &c) {
        state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
    }
}

/// The row that said the clock is wrong was taken back (sf-clock). The version stays told: it is not told of again.
pub(crate) fn took_back(state: &State) {
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    c.failed_told_clock = false;
    if let Err(e) = up::save_cache(&p, &c) {
        state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
    }
}

/// The owner was told `version` waits for automatic upgrades to be on.
pub(crate) fn told_auto_off(state: &State, version: String) {
    let p = cache_file(state);
    let mut c = up::load_cache(&p);
    c.off_told = Some(version);
    if let Err(e) = up::save_cache(&p, &c) {
        state.log.msg(Lvl::Warn, format!("update: save cache: {e}"));
    }
}

/// The release's line for the Host and its version, when that version is `current` (reliability step 1 §5.2).
pub(crate) fn upgraded_line(c: &up::Cache, current: &str) -> Option<(String, String)> {
    let line = c.host.as_deref().map(str::trim).filter(|h| !h.is_empty())?;
    let v = up::canonical_version(current)?;
    (c.host_version.as_deref() == Some(v.as_str())).then(|| (v, line.to_string()))
}

/// The updater's cache (`update.json`). Call it off the async threads.
pub(crate) fn cache(state: &State) -> up::Cache {
    up::load_cache(&cache_file(state))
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
        // rt-update: the round table's window (Contents/Helpers) runs on from the old app across the swap; rApp says
        // afterwards that the old window is still open instead of holding the install up for it.
        let rt = format!("  40     1 {b}/Contents/Helpers/rapp-roundtable.app/Contents/MacOS/rapp-roundtable\n");
        assert_eq!(read_procs(&ps(&rt), 10, b), free);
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

    /// Reliability step 1 §5.1: a key in the last 60 s (here or from far away) holds a Host device's install; it goes
    /// in once that stops, or 10 minutes after it first waited; an idle time that cannot be read is nobody typing.
    #[test]
    fn a_host_device_waits_for_typing_to_stop_at_most_ten_minutes() {
        let s = Duration::from_secs;
        assert!(typing_now(true, Some(s(30))), "a key 30 s ago");
        assert!(!typing_now(true, Some(s(60))), "stopped for 60 s");
        assert!(typing_now(false, Some(s(3600))), "from far away in the last 60 s");
        assert!(!typing_now(true, None), "the idle time cannot be read");
        let (ready, max) = (10_000, HOST_TYPING_MAX.as_secs());
        assert!(!host_install_now(ready, true, None, ready + 5), "typing: wait");
        assert!(host_install_now(ready, false, Some(ready + 5), ready + 65), "stopped: in it goes");
        assert!(host_install_now(ready, false, None, ready), "nobody typing: at once");
        assert!(!host_install_now(ready, true, Some(ready + 5), ready + 5 + max - 1), "still typing");
        assert!(host_install_now(ready, true, Some(ready + 5), ready + 5 + max), "typing for 10 minutes: in all the same");
        assert!(!host_install_now(ready, true, Some(ready - 1), ready + max), "a wait from before this download");
        assert_eq!((HOST_TYPING_QUIET, HOST_TYPING_MAX), (s(60), s(600)));
    }

    /// Reliability step 1 §5.2: the third failure of a version tells the owner; the fourth does not; a newer version can
    /// again; once one told of is in, it is taken back.
    #[test]
    fn three_failures_tell_the_owner_once() {
        let now = 50_000;
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 2, Some(now), false, None, now), None);
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 3, Some(now), false, None, now), Some(Due::Tell("0.5.0".into())));
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 4, Some(now), false, Some("0.5.0"), now), None, "told already");
        assert_eq!(notice_due(Some("0.5.1"), "0.4.1", 3, Some(now), false, Some("0.5.0"), now), Some(Due::Tell("0.5.1".into())));
        assert_eq!(notice_due(Some("0.5.1"), "0.4.1", 0, Some(now), false, Some("0.5.0"), now), None, "the older one stays told");
        assert_eq!(notice_due(None, "0.5.0", 3, Some(now), false, Some("0.5.0"), now), Some(Due::Clear), "it is in");
        assert_eq!(notice_due(Some("0.5.1"), "0.5.0", 0, Some(now), false, Some("0.5.0"), now), Some(Due::Clear));
        assert_eq!(notice_due(None, "0.4.1", 9, Some(0), false, None, now), None, "nothing on offer (dismissed, say)");
        // A new signature waiting for a confirm: at once, no failure and no day needed (森·太一 12-25); once.
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 0, Some(now), true, None, now), Some(Due::Tell("0.5.0".into())));
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 0, Some(now), true, Some("0.5.0"), now), None);
        // The words: the reason's codes go with them, for the app to say it in its language.
        let b = failed_body("0.5.0", &said(STILL_OPEN_CODE, STILL_OPEN));
        assert_eq!(b["text"], "这台没能升级到 0.5.0：rApp 还开着");
        assert_eq!((&b["level"], &b["text_code"], &b["text_args"]), (&json!("ask"), &json!("upd_host_failed"), &json!({"version": "0.5.0"})));
        assert_eq!(b["text_why_codes"], json!([{"code": "still_open", "args": {}}]));
        // A reason without codes: only the Chinese, as the other notices do.
        let b = failed_body("0.5.0", "没有代码的原因");
        assert_eq!((b["text"].as_str(), b.get("text_code")), (Some("这台没能升级到 0.5.0：没有代码的原因"), None));
        assert_eq!(UPDATE_FAILED_KEY, "host-update-failed");
    }

    /// Reliability step 1 §5.2: a version first seen 24 hours ago and still not in tells the owner, failures or not.
    #[test]
    fn a_day_without_installing_tells_the_owner() {
        let seen = 1_000;
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 0, Some(seen), false, None, seen + HOST_NOT_YET - 1), None);
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 0, Some(seen), false, None, seen + HOST_NOT_YET), Some(Due::Tell("0.5.0".into())));
        assert_eq!(notice_due(Some("0.5.0"), "0.4.1", 0, None, false, None, u64::MAX), None, "never seen");
        assert_eq!(HOST_NOT_YET, 24 * 3600);
        let u = UpdState { state: "ready", ..UpdState::default() };
        assert_eq!(not_installed_why(&u), said(NOT_YET_CODE, NOT_YET));
        let u = UpdState { state: "ready", needs_confirm: true, ..UpdState::default() };
        assert_eq!(said::parts_of(&not_installed_why(&u)).unwrap()[0].code, "needs_confirm");
        let u = UpdState { state: "downloading", fails: 3, fail_why: Some("下载失败".into()), ..UpdState::default() };
        assert_eq!(not_installed_why(&u), "下载失败", "the last failure, while it tries again");
    }

    /// The release's line for the Host goes with the version it came with: only that version running here says it.
    #[test]
    fn the_host_line_is_for_its_version() {
        let mut c = up::Cache { host: Some("重装巡检技能".into()), host_version: Some("0.5.0".into()), ..Default::default() };
        assert_eq!(upgraded_line(&c, "0.5.0"), Some(("0.5.0".into(), "重装巡检技能".into())));
        assert_eq!(upgraded_line(&c, "v0.5.0"), Some(("0.5.0".into(), "重装巡检技能".into())));
        assert_eq!(upgraded_line(&c, "0.4.1"), None, "not running yet");
        c.host = Some("   ".into());
        assert_eq!(upgraded_line(&c, "0.5.0"), None);
        c.host = None;
        assert_eq!(upgraded_line(&c, "0.5.0"), None, "a release without a line says nothing");
    }

    #[test]
    fn a_proxy_is_logged_without_its_account() {
        assert_eq!(proxy_host_port("http://127.0.0.1:7890"), ("127.0.0.1".into(), Some(7890)));
        assert_eq!(proxy_host_port("socks5h://user:secret@proxy.lan:1080/"), ("proxy.lan".into(), Some(1080)));
        assert_eq!(proxy_host_port("http://[::1]:3128"), ("::1".into(), Some(3128)));
        assert_eq!(proxy_host_port("http://proxy.lan"), ("proxy.lan".into(), None));
    }

    /// A service on a temp directory whose updater finds 0.5.0 (0.4.1 runs), downloads and can install it; `scutil`
    /// says the system proxy is 127.0.0.1:7890. Returns the service, its directory, the runner and the Host's directory.
    #[cfg(target_os = "macos")]
    async fn updating(cfg: Value) -> (crate::Service, tempfile::TempDir, Arc<rapp_update::fake::FakeRunner>, PathBuf) {
        updating_signed(cfg, false).await
    }

    /// [`updating`]; with `other`, the downloaded app is signed by someone else (it waits for a confirm).
    #[cfg(target_os = "macos")]
    async fn updating_signed(cfg: Value, other: bool) -> (crate::Service, tempfile::TempDir, Arc<rapp_update::fake::FakeRunner>, PathBuf) {
        updating_with(cfg, other, FakeClock::default()).await
    }

    /// What the fakes say of this computer's clock (sf-clock): codesign calls the download's signature postdated, and
    /// the servers answer with a `Date` this many seconds ahead of this computer's clock (None: no `Date`). Changed
    /// while the service runs, as when the clock is set right.
    #[cfg(target_os = "macos")]
    #[derive(Clone, Default)]
    struct FakeClock {
        postdated: Arc<std::sync::atomic::AtomicBool>,
        server_ahead: Arc<std::sync::Mutex<Option<i64>>>,
    }

    #[cfg(target_os = "macos")]
    impl FakeClock {
        fn new(postdated: bool, server_ahead: Option<i64>) -> FakeClock {
            let c = FakeClock::default();
            c.set(postdated, server_ahead);
            c
        }

        fn set(&self, postdated: bool, server_ahead: Option<i64>) {
            self.postdated.store(postdated, std::sync::atomic::Ordering::SeqCst);
            *self.server_ahead.lock().unwrap() = server_ahead;
        }
    }

    /// [`updating_signed`], with the clock as `clock` says.
    #[cfg(target_os = "macos")]
    async fn updating_with(cfg: Value, other: bool, clock: FakeClock) -> (crate::Service, tempfile::TempDir, Arc<rapp_update::fake::FakeRunner>, PathBuf) {
        use rapp_update::fake::{arg_after, FakeRunner};
        use rapp_update::runner::{Out, CODESIGN, DF, DITTO, PLUTIL, SCUTIL};
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let home = root.join("local");
        std::fs::create_dir_all(&home).unwrap();
        let mut c = json!({"id": "123456789", "name": "Mac-A", "password": "p", "port": 0, "ipc_port": 0, "update_url": "https://example.invalid/latest.json"});
        for (k, v) in cfg.as_object().unwrap() {
            c[k] = v.clone();
        }
        std::fs::write(home.join("service.json"), c.to_string()).unwrap();
        let host = root.join("agent/host");
        std::fs::create_dir_all(&host).unwrap();
        let bundle = root.join("Applications/rapp.app");
        std::fs::create_dir_all(bundle.join("Contents")).unwrap();
        let cache = root.join("cache");
        let zip: Vec<u8> = (0..4096u32).map(|i| (i * 13 % 251) as u8).collect();
        std::fs::write(root.join("probe.zip"), &zip).unwrap();
        let sha = up::sha256_file(&root.join("probe.zip")).unwrap();
        let manifest = json!({"version": "0.5.0", "assets": {"macos-arm64": {
            "url": "https://example.invalid/releases/download/v0.5.0/rapp-0.5.0-macos-arm64.zip", "sha256": sha, "size": zip.len(),
        }}})
        .to_string();
        let (cache_p, cache_s, b) = (cache.clone(), cache.clone(), bundle.display().to_string());
        let (clock_s, clock_c) = (clock.clone(), clock);
        let dr = "designated => identifier \"com.rapp.rapp\" and anchor apple generic\n";
        let runner = FakeRunner::new()
            .on(PLUTIL, move |a| {
                let p = PathBuf::from(a.last().unwrap());
                match p.strip_prefix(&cache_p) {
                    Ok(rest) => Out::ok(format!("{}\n", rest.iter().next().unwrap().to_string_lossy())),
                    Err(_) => Out::ok("0.4.1\n"),
                }
            })
            .on(CODESIGN, move |a| match a[0].as_str() {
                _ if clock_s.postdated.load(std::sync::atomic::Ordering::SeqCst)
                    && std::path::Path::new(a.last().unwrap()).starts_with(&cache_s) =>
                {
                    Out::fail(1, format!("{}: postdated timestamp or bad system clock\n", a.last().unwrap()))
                }
                "--verify" => Out::ok(""),
                _ if other && std::path::Path::new(a.last().unwrap()).starts_with(&cache_s) => {
                    Out { code: 0, stdout: String::new(), stderr: dr.replace("generic", "generic and certificate leaf[subject.CN] = \"B\"") }
                }
                _ => Out { code: 0, stdout: String::new(), stderr: dr.into() },
            })
            .on(&rapp_update::runner::curl(), move |a| {
                if let Some(ahead) = *clock_c.server_ahead.lock().unwrap() {
                    let date = up::clock::format_http_date((up::now_secs() as i64 + ahead) as u64);
                    std::fs::write(arg_after(a, "-D").unwrap(), format!("HTTP/2 200\r\ndate: {date}\r\n\r\n")).unwrap();
                }
                let o = arg_after(a, "-o").unwrap();
                if o.ends_with("latest.json.tmp") {
                    std::fs::write(o, &manifest).unwrap();
                    return Out::ok("");
                }
                std::fs::OpenOptions::new().create(true).append(true).open(o).unwrap().write_all(&zip).unwrap();
                Out::ok("")
            })
            .on(DITTO, |a| {
                if a.len() == 4 && a[0] == "-x" {
                    std::fs::create_dir_all(std::path::Path::new(&a[3]).join("rapp.app/Contents")).unwrap();
                    return Out::ok("");
                }
                Out::fail(1, "")
            })
            .on(DF, |_| Out::ok("Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000000000 50 900000000 1% /\n"))
            .on(PS, move |_| Out::ok(format!("    1     0 /sbin/launchd\n{} 1 {b}/Contents/MacOS/rapp-service\n", std::process::id())))
            .on(IOREG, |_| Out::ok("    | |     \"HIDIdleTime\" = 1000000000000\n"))
            .on(OPEN, |_| Out::ok(""))
            .on(SCUTIL, |_| Out::ok("<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 7890\n  HTTPSProxy : 127.0.0.1\n}\n"));
        let runner = Arc::new(runner);
        let mut o = crate::term_cmd::tests::opts(&root);
        o.runner = runner.clone();
        o.update = Some(UpdateOpts {
            bundle,
            launchd: true,
            cache_dir: cache,
            first_check: Duration::from_millis(50),
            tick: Duration::from_millis(50),
            idle_poll: Duration::from_millis(50),
            healthy_after: Duration::from_secs(60),
            gui_wait: Duration::from_millis(300),
            install_level: None,
            quiet: Duration::from_secs(600),
            auto_backoff: Duration::ZERO,
            switcher: None,
        });
        (crate::Service::start(o).await.unwrap(), dir, runner, host)
    }

    /// The `--proxy` of each curl the runner saw.
    #[cfg(target_os = "macos")]
    fn proxies(r: &rapp_update::fake::FakeRunner) -> Vec<Option<String>> {
        let curl = rapp_update::runner::curl();
        let calls = r.calls().into_iter().filter(|(p, _)| *p == curl);
        calls.map(|(_, a)| rapp_update::fake::arg_after(&a, "--proxy").map(String::from)).collect()
    }

    /// Reliability step 1 §5.1, §5.4 (§11.1 items 8, 13): with the Host component at work the service installs a new
    /// version itself, though a remote window is open (an auto install would wait for that), and the Host is woken for
    /// nothing. Nobody set a proxy: the system's is used, and logged.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_host_device_installs_without_waking_the_host() {
        let (svc, _dir, runner, host) = updating(json!({})).await;
        *svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.clone(), name: "host".into(), program: String::new(), term: None });
        svc.state.activity.set_windows(1, 1);
        tokio::time::timeout(Duration::from_secs(20), svc.restart_wanted()).await.expect("installed");
        let m = up::read_marker(&svc.state.home).expect("marker");
        assert_eq!((m.from.as_str(), m.to.as_str()), ("0.4.1", "0.5.0"));
        assert!(rapp_patrol::round::wakes(&host).is_empty(), "the Host is woken for nothing");
        assert!(status_json(&svc.state).get("clock_skew_s").is_none(), "no Date: the clock is not judged");
        let p = proxies(&runner);
        assert!(!p.is_empty() && p.iter().all(|p| p.as_deref() == Some("http://127.0.0.1:7890")), "{p:?}");
    }

    /// Waits until the updater's state is one of `want`.
    #[cfg(target_os = "macos")]
    async fn until_state(svc: &crate::Service, want: &[&str]) {
        let end = Instant::now() + Duration::from_secs(20);
        while !want.contains(&svc.state.update.lock().unwrap().state) {
            assert!(Instant::now() < end, "never {want:?}: {}", svc.state.update.lock().unwrap().state);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// 森·太一 12-25 (§5.1): automatic upgrades off on a Host device: nothing goes in; the owner hears once a version, in a
    /// plain notice (`info`, not 需要你), and the Host is woken for nothing.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn with_automatic_upgrades_off_a_plain_notice_once_a_version() {
        let (svc, _dir, _runner, host) = updating(json!({"auto_update": false})).await;
        *svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.clone(), name: "host".into(), program: String::new(), term: None });
        until_state(&svc, &["ready"]).await;
        let Some(OwnerNotice::Off { version, body }) = owner_notice(&svc.state, up::now_secs()) else { panic!("no notice") };
        assert_eq!(version, "0.5.0");
        assert_eq!(body, json!({"level": "info", "text": "有新版本 0.5.0，自动升级关着，要升就运行 rapp update",
            "text_code": "upd_host_auto_off", "text_args": {"version": "0.5.0"}}));
        told_auto_off(&svc.state, version);
        assert!(owner_notice(&svc.state, up::now_secs()).is_none(), "once a version");
        // Not even after the day a Host device would otherwise say it did not upgrade.
        assert!(owner_notice(&svc.state, up::now_secs() + HOST_NOT_YET).is_none());
        assert!(tokio::time::timeout(Duration::from_millis(400), svc.restart_wanted()).await.is_err(), "nothing went in");
        assert!(up::read_marker(&svc.state.home).is_none());
        assert!(rapp_patrol::round::wakes(&host).is_empty(), "the Host is woken for nothing");
        assert_eq!(auto_off_due(Some("0.5.1"), Some("0.5.0")), Some("0.5.1".into()), "a newer one again");
        assert_eq!(auto_off_due(None, None), None);
    }

    /// 森·太一 12-25 (§5.2): the new version is signed by someone else: it does not go in, and the owner hears at once
    /// (not a day later) why and how to confirm; once a version.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_new_signature_tells_the_owner_at_once() {
        let (svc, _dir, _runner, host) = updating_signed(json!({}), true).await;
        *svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.clone(), name: "host".into(), program: String::new(), term: None });
        until_state(&svc, &["ready"]).await;
        assert!(svc.state.update.lock().unwrap().needs_confirm);
        let Some(OwnerNotice::Tell { version, body, clock: false }) = owner_notice(&svc.state, up::now_secs()) else { panic!("no notice") };
        assert_eq!(version, "0.5.0");
        assert_eq!(body["level"], "ask");
        assert_eq!(
            body["text"],
            "这台没能升级到 0.5.0：新版本的签名和原来的不一样，所以没装。要装就在 rApp 的「版本与升级」里点「仍然安装」，或运行 rapp update --yes"
        );
        assert_eq!((&body["text_code"], &body["text_why_codes"][0]["code"]), (&json!("upd_host_failed"), &json!("upd_host_new_signature")));
        told_owner(&svc.state, Some(version), false);
        assert!(owner_notice(&svc.state, up::now_secs()).is_none(), "once a version");
        assert!(tokio::time::timeout(Duration::from_millis(400), svc.restart_wanted()).await.is_err(), "it did not go in");
        assert!(up::read_marker(&svc.state.home).is_none());
        assert_eq!(svc.state.update.lock().unwrap().state, "ready", "still waiting for the confirm");
    }

    /// 森·太一 12-25 (§5.2): checks go on at the usual pace; a later check that finds the same version with the same
    /// new signature tells nobody again, and a service started again does not either.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_new_signature_is_told_once_however_often_it_is_checked() {
        let (svc, _dir, _runner, host) = updating_signed(json!({}), true).await;
        *svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.clone(), name: "host".into(), program: String::new(), term: None });
        until_state(&svc, &["ready"]).await;
        let Some(OwnerNotice::Tell { version, .. }) = owner_notice(&svc.state, up::now_secs()) else { panic!("no notice") };
        told_owner(&svc.state, Some(version), false);
        for _ in 0..3 {
            check_now(&svc.state, None).await;
            until_state(&svc, &["ready"]).await;
            assert!(svc.state.update.lock().unwrap().needs_confirm, "still the other signature");
            assert!(owner_notice(&svc.state, up::now_secs()).is_none(), "the same version again is not told again");
        }
        // What was told is kept on disk: read back as a service started again reads it.
        let cache = up::load_cache(&cache_file(&svc.state));
        let later = up::now_secs() + 2 * 24 * 3600;
        assert!(owner_notice(&svc.state, later).is_none(), "nor a day or two later: {cache:?}");
        assert!(up::read_marker(&svc.state.home).is_none(), "it did not go in");
    }

    /// Makes the service's device a Host device (its Host component at work).
    #[cfg(target_os = "macos")]
    fn as_host(svc: &crate::Service, host: &std::path::Path) {
        *svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.to_path_buf(), name: "host".into(), program: String::new(), term: None });
    }

    /// sf-clock (东家 12-26): either sign holds a download for the clock; neither does not.
    #[test]
    fn the_clock_holds_on_either_sign() {
        assert!(clock_holds(true, None), "codesign said so");
        assert!(clock_holds(true, Some(3)), "codesign said so, though the server's Date is close");
        assert!(clock_holds(false, Some(-7 * 3600)), "7 hours slow");
        assert!(clock_holds(false, Some(7 * 3600)), "7 hours fast");
        assert!(!clock_holds(false, Some(-300)), "5 minutes is not");
        assert!(!clock_holds(false, None), "no Date: no judgement");
    }

    /// sf-clock (东家 12-26): codesign calls the new version's signature postdated (this Mac's clock is behind). That is
    /// not a new signature: no confirm is asked and it is not counted as a failure; it does not go in; the owner hears at
    /// once that the clock is wrong, and once a version however often it is checked. No server said its Date: the status
    /// has no `clock_skew_s`.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_postdated_signature_is_the_clock_and_told_once() {
        let (svc, _dir, _runner, host) = updating_with(json!({}), false, FakeClock::new(true, None)).await;
        as_host(&svc, &host);
        until_state(&svc, &["failed"]).await;
        let s = status_json(&svc.state);
        assert_eq!((&s["needs_confirm"], &s["clock_wrong"]), (&json!(false), &json!(true)), "{s}");
        assert!(s.get("clock_skew_s").is_none(), "no Date, no skew: {s}");
        assert_eq!(s["error_codes"][0]["code"], "upd_clock_wrong", "{s}");
        let Some(OwnerNotice::Tell { version, body, clock: true }) = owner_notice(&svc.state, up::now_secs()) else {
            panic!("no clock notice")
        };
        assert_eq!((version.as_str(), &body["level"]), ("0.5.0", &json!("ask")));
        let text = body["text"].as_str().unwrap();
        assert!(text.starts_with("这台没能升级到 0.5.0：这台电脑的时间不对，新版本的签名看起来在未来，所以没装。把系统时间改成自动设置（系统设置 › 通用 › 日期与时间），改好后 rApp 会自己装。"), "{text}");
        assert_eq!((&body["text_code"], &body["text_why_codes"][0]["code"]), (&json!("upd_host_failed"), &json!("upd_clock_wrong")));
        told_owner(&svc.state, Some(version), true);
        for _ in 0..3 {
            check_now(&svc.state, None).await;
            until_state(&svc, &["failed"]).await;
            assert!(owner_notice(&svc.state, up::now_secs()).is_none(), "once a version");
        }
        assert!(owner_notice(&svc.state, up::now_secs() + 2 * 24 * 3600).is_none(), "nor days later");
        assert!(tokio::time::timeout(Duration::from_millis(400), svc.restart_wanted()).await.is_err(), "it did not go in");
        assert!(up::read_marker(&svc.state.home).is_none());
        let u = svc.state.update.lock().unwrap();
        assert_eq!((u.fails, u.needs_confirm), (0, false), "neither a failure nor a new signature");
    }

    /// sf-clock: the servers' Date is 7 hours ahead of this Mac (its clock is slow); codesign says nothing. Held, and told
    /// how far. Once the clock is right the next check finds it fine: it goes in by itself, the row is taken back, and
    /// that version is not told of again.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_clock_seven_hours_slow_holds_until_it_is_right() {
        let clock = FakeClock::new(false, Some(7 * 3600 + 120));
        let (svc, _dir, _runner, host) = updating_with(json!({}), false, clock.clone()).await;
        as_host(&svc, &host);
        until_state(&svc, &["failed"]).await;
        let s = status_json(&svc.state);
        let skew = s["clock_skew_s"].as_i64().expect("clock_skew_s");
        assert!((-(7 * 3600 + 135)..=-(7 * 3600 + 105)).contains(&skew), "{s}");
        assert!(s["error"].as_str().unwrap().starts_with("这台电脑的时间慢了约 7 小时，新版本的签名看起来在未来，所以没装。"), "{s}");
        assert_eq!(s["error_codes"][0]["args"], json!({"dir": "slow", "n": "7", "unit": "h", "os": "mac"}));
        let Some(OwnerNotice::Tell { version, clock: true, .. }) = owner_notice(&svc.state, up::now_secs()) else {
            panic!("no clock notice")
        };
        told_owner(&svc.state, Some(version), true);
        assert!(tokio::time::timeout(Duration::from_millis(300), svc.restart_wanted()).await.is_err(), "held");
        // The clock is set right: a server's Date and this Mac agree.
        clock.set(false, Some(2));
        tokio::time::timeout(Duration::from_secs(20), svc.restart_wanted()).await.expect("went in by itself");
        assert_eq!(up::read_marker(&svc.state.home).expect("marker").to, "0.5.0");
        assert!(matches!(owner_notice(&svc.state, up::now_secs()), Some(OwnerNotice::TakeBack)));
        took_back(&svc.state);
        assert!(owner_notice(&svc.state, up::now_secs()).is_none(), "taken back once");
        assert!(owner_notice(&svc.state, up::now_secs() + 2 * 24 * 3600).is_none(), "and that version is not told again");
        let s = status_json(&svc.state);
        assert!(s.get("clock_wrong").is_none() && s["clock_skew_s"].as_i64().is_some_and(|k| k.abs() < 60), "{s}");
    }

    /// sf-clock: five minutes off is not a wrong clock: it goes in as usual; the status says how far.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn five_minutes_off_goes_in_as_usual() {
        let (svc, _dir, _runner, host) = updating_with(json!({}), false, FakeClock::new(false, Some(-300))).await;
        as_host(&svc, &host);
        tokio::time::timeout(Duration::from_secs(20), svc.restart_wanted()).await.expect("installed");
        let s = status_json(&svc.state);
        assert!(s.get("clock_wrong").is_none(), "{s}");
        assert!(s["clock_skew_s"].as_i64().is_some_and(|k| (285..=315).contains(&k)), "{s}");
        assert!(owner_notice(&svc.state, up::now_secs()).is_none());
    }

    /// Reliability step 1 §5.4: a proxy set with `rapp update proxy` wins over the system's, which is not even asked.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_set_proxy_wins_over_the_system_one() {
        let (svc, _dir, runner, _host) = updating(json!({"update_proxy": "http://10.0.0.1:3128"})).await;
        let end = Instant::now() + Duration::from_secs(20);
        // Downloaded: it may be going in already (nobody uses this Mac).
        while !matches!(svc.state.update.lock().unwrap().state, "ready" | "installing") {
            assert!(Instant::now() < end, "never downloaded: {}", svc.state.update.lock().unwrap().state);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let p = proxies(&runner);
        assert!(!p.is_empty() && p.iter().all(|p| p.as_deref() == Some("http://10.0.0.1:3128")), "{p:?}");
        assert!(!runner.calls().iter().any(|(prog, _)| prog == rapp_update::runner::SCUTIL));
    }
}
