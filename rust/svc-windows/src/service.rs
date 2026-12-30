//! `rapp-svc service`: the Windows SCM system service (SYSTEM) that follows login sessions,
//! supervises `rapp-service` (as owner or prelogin), checks install-dir ACLs, and serves
//! privileged favours over `\\.\pipe\rapp-svc` (Plan F Task 2).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rapp_net::log::{Log, Lvl};
use serde_json::json;
use windows_sys::Win32::Foundation::{ERROR_CALL_NOT_IMPLEMENTED, NO_ERROR};
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
    SERVICE_ACCEPT_SESSIONCHANGE, SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP,
    SERVICE_CONTROL_INTERROGATE, SERVICE_CONTROL_SESSIONCHANGE, SERVICE_CONTROL_SHUTDOWN,
    SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_START_PENDING, SERVICE_STATUS,
    SERVICE_STATUS_HANDLE, SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS,
};

use crate::backoff::Backoff;
use crate::elevate::{self, Stdio};
use crate::guard;
use crate::layout::{self, pipe_name, service_args, sibling};
use crate::peer::Peer;
use crate::pipe::{serve, Access, ReopenHandle};
use crate::proto::{Mode, Request, Response, Status};
use crate::sessions::{self, Want};
use crate::settings::{self, may_claim, Registry, Settings, Store};
use crate::supervise::{JobObject, SupervisedProcess};

pub const SERVICE_NAME: &str = "rapp";
const STOP_GRACE: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(200);

fn wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// System-wide log directory (`%ProgramData%\rapp\logs`, spec §13.1).
pub fn system_log_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("rapp").join("logs")
}

/// System-wide update cache directory (`%ProgramData%\rapp\update`, spec §12.3).
pub fn system_update_cache_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("rapp").join("update")
}

/// The prelogin security event ledger (`%ProgramData%\rapp\sec`, security patrol spec §7.2.7).
pub fn system_sec_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    layout::sec_dir_of(&base)
}

/// Prelogin `LOCALAPPDATA` directory (`%ProgramData%\rapp\prelogin`).
pub fn prelogin_local_appdata() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("rapp").join("prelogin")
}

/// Builds the controlled environment for `rapp-service --prelogin` (Plan F Task 7).
/// Returns `None` if the owner's user profile is missing (owner has never logged in).
pub fn prelogin_env(owner_sid: &str) -> Option<Vec<(String, String)>> {
    let profile = settings::profile_image_path(owner_sid)?;
    if !profile.is_dir() {
        return None;
    }
    let appdata = profile.join("AppData").join("Roaming");
    let local_appdata = prelogin_local_appdata();
    let log_dir = system_log_dir();
    let sec_dir = system_sec_dir();
    Some(vec![
        ("USERPROFILE".into(), profile.to_string_lossy().into_owned()),
        ("APPDATA".into(), appdata.to_string_lossy().into_owned()),
        ("LOCALAPPDATA".into(), local_appdata.to_string_lossy().into_owned()),
        ("RAPP_LOG_DIR".into(), log_dir.to_string_lossy().into_owned()),
        ("RAPP_SEC_EVENTS_DIR".into(), sec_dir.to_string_lossy().into_owned()),
    ])
}

/// Computes the initial pipe `Access` from persisted `Settings` and current time.
pub fn pipe_access_for(s: &Settings, now: u64) -> Access {
    if let Some(ref owner) = s.owner {
        Access::OwnerAndSystem(owner.clone())
    } else if s.claim_until.is_some_and(|u| u > 0 && now <= u) {
        Access::SystemAndInteractive
    } else {
        Access::SystemOnly
    }
}

struct WakeHub {
    status_handle: Mutex<usize>,
    stop: AtomicBool,
    lock: Mutex<u64>,
    cv: Condvar,
}

impl WakeHub {
    fn new() -> Self {
        Self {
            status_handle: Mutex::new(0),
            stop: AtomicBool::new(false),
            lock: Mutex::new(0),
            cv: Condvar::new(),
        }
    }

    fn signal(&self) {
        let mut seq = self.lock.lock().unwrap();
        *seq = seq.wrapping_add(1);
        self.cv.notify_all();
    }

    fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.signal();
    }

    fn wait_timeout(&self, dur: Duration) {
        let guard = self.lock.lock().unwrap();
        let _ = self.cv.wait_timeout(guard, dur);
    }
}

static HUB: OnceLock<Arc<WakeHub>> = OnceLock::new();

fn hub() -> &'static Arc<WakeHub> {
    HUB.get_or_init(|| Arc::new(WakeHub::new()))
}

fn report_status(state: u32, wait_hint_ms: u32, exit_code: u32) {
    let raw = *hub().status_handle.lock().unwrap();
    if raw == 0 {
        return;
    }
    let handle = raw as SERVICE_STATUS_HANDLE;
    let controls = if state == SERVICE_RUNNING {
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN | SERVICE_ACCEPT_SESSIONCHANGE
    } else {
        0
    };
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: controls,
        dwWin32ExitCode: exit_code,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: wait_hint_ms,
    };
    // SAFETY: `handle` came from `RegisterServiceCtrlHandlerExW`.
    unsafe {
        SetServiceStatus(handle, &status);
    }
}

unsafe extern "system" fn ctrl_handler(
    control: u32,
    _event_type: u32,
    _event_data: *mut std::ffi::c_void,
    _context: *mut std::ffi::c_void,
) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            report_status(SERVICE_STOP_PENDING, 20_000, NO_ERROR);
            hub().request_stop();
            NO_ERROR
        }
        SERVICE_CONTROL_SESSIONCHANGE => {
            hub().signal();
            NO_ERROR
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

struct Inner {
    settings: Settings,
    pipe_access: Access,
    desired_running: bool,
    running_want: Option<Want>,
    child: Option<SupervisedProcess>,
    restarts: u32,
    backoff: Backoff,
    retry_at: Option<Instant>,
    /// Active helper job per login session (Task 3).
    helpers: std::collections::HashMap<u32, JobObject>,
    /// Active prelogin spawned `rapp-host` jobs (Task 7, max 4).
    spawned_hosts: Vec<JobObject>,
    /// Last time `tick` checked whether a prelogin automatic update is due.
    last_prelogin_poll: Option<Instant>,
}

struct ServiceRuntime {
    exe: PathBuf,
    store: Arc<dyn Store>,
    log: Log,
    version: String,
    updater: Arc<crate::update::UpdateShared>,
    reopener: Mutex<Option<ReopenHandle>>,
    state: Mutex<Inner>,
}

impl ServiceRuntime {
    fn new(exe: PathBuf, store: Arc<dyn Store>, log: Log) -> Self {
        let settings = store.load();
        let pipe_access = pipe_access_for(&settings, now_unix());
        let (layout, own_version) = crate::switch::Layout::of_exe(&exe).unwrap_or_else(|| {
            let install = install_dir_of(&exe).unwrap_or_else(|| exe.parent().unwrap_or(Path::new(".")).to_path_buf());
            (crate::switch::Layout::new(install), env!("CARGO_PKG_VERSION").to_string())
        });
        let cache_dir = system_update_cache_dir();
        let updater = Arc::new(crate::update::UpdateShared::new(
            Mode::System,
            layout,
            own_version.clone(),
            cache_dir,
            settings.update_url.clone(),
            Arc::new(rapp_update::SystemRunner),
            crate::update::default_signer(),
        ));
        Self {
            exe,
            store,
            log,
            version: own_version,
            updater,
            reopener: Mutex::new(None),
            state: Mutex::new(Inner {
                settings,
                pipe_access,
                desired_running: true,
                running_want: None,
                child: None,
                restarts: 0,
                backoff: Backoff::new(),
                retry_at: None,
                helpers: std::collections::HashMap::new(),
                spawned_hosts: Vec::new(),
                last_prelogin_poll: None,
            }),
        }
    }

    fn status(&self) -> Status {
        let st = self.state.lock().unwrap();
        let prelogin =
            st.child.is_some() && matches!(st.running_want, Some(Want::Prelogin { .. }));
        let sw = crate::switch::read_switch_state(&self.updater.layout.switch_file());
        let update = self.updater.snapshot().or_else(|| {
            sw.failed.last().map(|v| crate::update::taken_back(v.clone()))
        });
        Status {
            mode: Mode::System,
            owner: st.settings.owner.clone(),
            running: st.child.is_some(),
            pid: st.child.as_ref().map(SupervisedProcess::pid),
            restarts: st.restarts,
            prelogin,
            version: self.version.clone(),
            update,
            previous: sw.previous,
            update_url: self.updater.update_url.clone(),
        }
    }

    fn peer_is_owner_system_or_admin(peer: &Peer, owner: Option<&str>) -> bool {
        peer.is_system
            || peer.is_admin
            || owner.is_some_and(|o| peer.sid.eq_ignore_ascii_case(o))
    }

    fn can_read_status(peer: &Peer, settings: &Settings, now: u64) -> bool {
        if Self::peer_is_owner_system_or_admin(peer, settings.owner.as_deref()) {
            return true;
        }
        settings.owner.is_none()
            && settings.claim_until.is_some_and(|u| u > 0 && now <= u)
            && peer.interactive
    }

    fn stop_child(&self) {
        let mut child = {
            let mut st = self.state.lock().unwrap();
            st.retry_at = None;
            st.running_want = None;
            st.child.take()
        };
        if let Some(ref mut c) = child {
            let pid = c.pid();
            let _ = c.stop(STOP_GRACE);
            self.log.event(Lvl::Info, "svc_child_stopped", json!({"pid": pid}));
        }
    }

    fn stop_all_aux(&self) {
        crate::favours::stop_all_helpers();
        crate::favours::stop_all_spawned_hosts();
        let mut st = self.state.lock().unwrap();
        for (_, job) in st.helpers.drain() {
            let _ = job.terminate(0);
        }
        for job in st.spawned_hosts.drain(..) {
            let _ = job.terminate(0);
        }
    }

    fn spawn_for_want(&self, st: &mut Inner, want: &Want) -> Result<(), String> {
        if st.child.is_some() {
            return Ok(());
        }
        let service_exe = sibling(&self.exe, "rapp-service");
        let job = JobObject::new().map_err(|e| format!("job object: {e}"))?;
        match want {
            Want::Idle => Ok(()),
            Want::Owner { session } => {
                let Some(ref owner) = st.settings.owner else {
                    return Err("no owner".into());
                };
                let args = service_args(Mode::System, false);
                match elevate::start_as_user_in_job(
                    *session,
                    owner,
                    &service_exe,
                    &args,
                    Stdio::StdinOnly,
                    Some(&job),
                ) {
                    Ok(started) => {
                        let pid = started.pid;
                        st.child = Some(SupervisedProcess::from_started(job, started));
                        st.running_want = Some(want.clone());
                        st.retry_at = None;
                        self.log.event(
                            Lvl::Info,
                            "svc_child_started",
                            json!({"pid": pid, "kind": "owner", "session": session}),
                        );
                        Ok(())
                    }
                    Err(e) => {
                        self.log.event(
                            Lvl::Warn,
                            "svc_child_start_failed",
                            json!({"kind": "owner", "session": session, "error": e.to_string()}),
                        );
                        Err(format!("start owner service: {e}"))
                    }
                }
            }
            Want::Prelogin { occupied } => {
                let Some(ref owner) = st.settings.owner else {
                    return Err("no owner".into());
                };
                let Some(env) = prelogin_env(owner) else {
                    self.log.event(
                        Lvl::Info,
                        "svc_prelogin_skipped",
                        json!({"reason": "owner profile missing"}),
                    );
                    return Err("owner profile missing".into());
                };
                // Its security event ledger: the owner's service reads it (security patrol spec §7.2.7).
                let sec_dir = system_sec_dir();
                if let Err(e) = guard::prepare_sec_dir(&sec_dir, Some(owner)) {
                    self.log.event(
                        Lvl::Warn,
                        "svc_sec_dir_error",
                        json!({"dir": sec_dir.to_string_lossy(), "error": e.to_string()}),
                    );
                }
                let mut args = service_args(Mode::System, true);
                if *occupied {
                    args.push("--occupied".into());
                }
                match elevate::start_as_system_in_job(
                    0,
                    &service_exe,
                    &args,
                    &env,
                    Stdio::StdinOnly,
                    Some(&job),
                ) {
                    Ok(started) => {
                        let pid = started.pid;
                        st.child = Some(SupervisedProcess::from_started(job, started));
                        st.running_want = Some(want.clone());
                        st.retry_at = None;
                        self.log.event(
                            Lvl::Info,
                            "svc_child_started",
                            json!({"pid": pid, "kind": "prelogin", "occupied": occupied}),
                        );
                        Ok(())
                    }
                    Err(e) => {
                        self.log.event(
                            Lvl::Warn,
                            "svc_child_start_failed",
                            json!({"kind": "prelogin", "error": e.to_string()}),
                        );
                        Err(format!("start prelogin service: {e}"))
                    }
                }
            }
        }
    }

    fn handle_request(&self, peer: &Peer, req: Request) -> Response {
        let op = req.op_name();
        let resp = self.dispatch(peer, req);
        self.log.event(
            Lvl::Info,
            "svc_pipe_req",
            json!({
                "sid": peer.sid,
                "session": peer.session,
                "op": op,
                "ok": resp.ok,
                "error": resp.error,
            }),
        );
        resp
    }

    fn dispatch(&self, peer: &Peer, req: Request) -> Response {
        match req {
            Request::ClaimOwner => {
                let mut st = self.state.lock().unwrap();
                if let Err(why) = may_claim(&st.settings, now_unix(), peer.interactive) {
                    return Response::err(why);
                }
                st.settings.owner = Some(peer.sid.clone());
                st.settings.claim_until = None;
                if let Err(e) = self.store.save(&st.settings) {
                    return Response::err(&format!("save settings: {e}"));
                }
                let next_access = Access::OwnerAndSystem(peer.sid.clone());
                st.pipe_access = next_access.clone();
                if let Some(reopener) = self.reopener.lock().unwrap().as_ref() {
                    reopener.schedule(next_access);
                }
                hub().signal();
                Response::ok()
            }
            Request::Status => {
                let allowed = {
                    let st = self.state.lock().unwrap();
                    Self::can_read_status(peer, &st.settings, now_unix())
                };
                if !allowed {
                    return Response::err("access denied");
                }
                Response::status(self.status())
            }
            Request::Start => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                if !Self::peer_is_owner_system_or_admin(peer, owner.as_deref()) {
                    return Response::err("access denied");
                }
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = true;
                    st.retry_at = None;
                }
                hub().signal();
                Response::ok()
            }
            Request::Stop => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                if !Self::peer_is_owner_system_or_admin(peer, owner.as_deref()) {
                    return Response::err("access denied");
                }
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = false;
                    st.retry_at = None;
                }
                self.stop_child();
                hub().signal();
                Response::ok()
            }
            Request::Restart => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                if !Self::peer_is_owner_system_or_admin(peer, owner.as_deref()) {
                    return Response::err("access denied");
                }
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = false;
                    st.retry_at = None;
                }
                self.stop_child();
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = true;
                    st.backoff = Backoff::new();
                }
                hub().signal();
                Response::ok()
            }
            Request::Helper { pipe } => {
                let (owner, prelogin_pid) = {
                    let st = self.state.lock().unwrap();
                    let pre_pid = if matches!(st.running_want, Some(Want::Prelogin { .. })) {
                        st.child.as_ref().map(SupervisedProcess::pid)
                    } else {
                        None
                    };
                    (st.settings.owner.clone(), pre_pid)
                };
                let Some(owner) = owner else {
                    return Response::err("no owner");
                };
                crate::favours::helper(peer, &owner, prelogin_pid, &pipe)
            }
            Request::Sas => {
                let (owner, prelogin_pid) = {
                    let st = self.state.lock().unwrap();
                    let pre_pid = if matches!(st.running_want, Some(Want::Prelogin { .. })) {
                        st.child.as_ref().map(SupervisedProcess::pid)
                    } else {
                        None
                    };
                    (st.settings.owner.clone(), pre_pid)
                };
                let Some(owner) = owner else {
                    return Response::err("no owner");
                };
                let effective_pre_pid = if crate::favours::is_spawned_host_pid(peer.pid) {
                    Some(peer.pid)
                } else {
                    prelogin_pid
                };
                let sess = sessions::read();
                let policy = settings::read_sas_policy();
                crate::favours::sas_with_prelogin(peer, &owner, effective_pre_pid, &sess, policy)
            }
            Request::Reattach => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                let Some(owner) = owner else {
                    return Response::err("no owner");
                };
                let sess = sessions::read();
                crate::favours::reattach(peer, &owner, &sess)
            }
            Request::SpawnHost { args } => {
                let (prelogin_pid, occupied) = {
                    let st = self.state.lock().unwrap();
                    match st.running_want {
                        Some(Want::Prelogin { occupied }) => {
                            (st.child.as_ref().map(SupervisedProcess::pid), occupied)
                        }
                        _ => (None, false),
                    }
                };
                crate::favours::spawn_host(peer, prelogin_pid, occupied, &args)
            }
            Request::SpawnTerm { args, cwd, background } => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                let Some(owner) = owner else {
                    return Response::err("no owner");
                };
                crate::favours::spawn_term(peer, &owner, &args, cwd.as_deref(), background)
            }
            Request::FetchUpdate { version, proxy } => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                let ok = Self::peer_is_owner_system_or_admin(peer, owner.as_deref());
                crate::update::fetch_with_proxy(ok, &self.updater, &version, proxy.as_deref())
            }
            Request::ApplyUpdate { version, confirm } => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                let ok = Self::peer_is_owner_system_or_admin(peer, owner.as_deref());
                crate::update::apply(ok, &self.updater, &version, confirm)
            }
            Request::Rollback => {
                let owner = self.state.lock().unwrap().settings.owner.clone();
                let ok = Self::peer_is_owner_system_or_admin(peer, owner.as_deref());
                crate::update::rollback(ok, &self.updater)
            }
        }
    }

    fn tick(&self) {
        // 1. Tighten pipe ACL if the claim window expired with no owner.
        {
            let mut st = self.state.lock().unwrap();
            let desired_access = pipe_access_for(&st.settings, now_unix());
            if desired_access != st.pipe_access {
                st.pipe_access = desired_access.clone();
                if let Some(reopener) = self.reopener.lock().unwrap().as_ref() {
                    reopener.reopen_now(desired_access);
                }
            }
        }

        // 2. Close helpers whose `rapp-host` has stopped (they do not have to exit on their own).
        crate::favours::reap_helpers();

        // 2b. Check if the currently running child has exited.
        let mut exited: Option<(u32, Duration)> = None;
        {
            let st = self.state.lock().unwrap();
            if let Some(ref child) = st.child {
                match child.try_wait() {
                    Ok(Some(code)) => exited = Some((code, child.uptime())),
                    Ok(None) => {}
                    Err(e) => {
                        self.log.event(Lvl::Warn, "svc_wait_error", json!({"error": e.to_string()}));
                        exited = Some((1, child.uptime()));
                    }
                }
            }
        }
        if let Some((code, uptime)) = exited {
            let mut st = self.state.lock().unwrap();
            st.child = None;
            st.running_want = None;
            self.log.event(
                Lvl::Info,
                "svc_child_exited",
                json!({"code": code, "uptime_ms": uptime.as_millis() as u64}),
            );
            if st.desired_running {
                st.backoff.ran_for(uptime);
                st.restarts = st.restarts.saturating_add(1);
                if code == 0 {
                    st.retry_at = Some(Instant::now());
                } else {
                    let delay = st.backoff.next();
                    st.retry_at = Some(Instant::now() + delay);
                }
            }
        }

        // 3. Read live login sessions and reconcile against `want()`.
        let owner = self.state.lock().unwrap().settings.owner.clone();
        let wanted = sessions::want(owner.as_deref(), &sessions::read());

        let need_stop = {
            let st = self.state.lock().unwrap();
            if !st.desired_running {
                st.child.is_some()
            } else {
                st.child.is_some() && st.running_want.as_ref() != Some(&wanted)
            }
        };
        if need_stop {
            self.stop_child();
            // Clear prelogin spawned hosts whenever prelogin ends or transitions.
            crate::favours::stop_all_spawned_hosts();
            let mut st = self.state.lock().unwrap();
            for job in st.spawned_hosts.drain(..) {
                let _ = job.terminate(0);
            }
        }

        // 4. Start the wanted child if desired and not waiting on backoff.
        let prelogin_check_owner = {
            let mut st = self.state.lock().unwrap();
            if st.desired_running && st.child.is_none() && wanted != Want::Idle {
                let ready = st.retry_at.is_none_or(|at| Instant::now() >= at);
                if ready && self.spawn_for_want(&mut st, &wanted).is_err() {
                    let delay = st.backoff.next();
                    st.retry_at = Some(Instant::now() + delay);
                }
            }
            // 5. Before-login automatic update check (spec §12.3, Plan G Task 6).
            if matches!(st.running_want, Some(Want::Prelogin { occupied: false }))
                && st
                    .last_prelogin_poll
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
            {
                st.last_prelogin_poll = Some(Instant::now());
                st.settings.owner.clone()
            } else {
                None
            }
        };
        if let Some(owner_sid) = prelogin_check_owner {
            let live = crate::favours::live_spawned_host_count();
            if live == 0 && !self.updater.is_fetching() {
                let upd = self.updater.clone();
                std::thread::spawn(move || {
                    crate::update::run_prelogin_check(&upd, &owner_sid, live);
                });
            }
        }
    }
}

fn install_dir_of(exe: &Path) -> Option<PathBuf> {
    layout::version_dir_of(exe)?.parent().map(Path::to_path_buf)
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut *mut u16) {
    let name_w = wide_null(OsStr::new(SERVICE_NAME));
    // SAFETY: registers our SCM control handler for `SERVICE_NAME`.
    let handle = unsafe {
        RegisterServiceCtrlHandlerExW(name_w.as_ptr(), Some(ctrl_handler), std::ptr::null_mut())
    };
    if handle.is_null() {
        return;
    }
    *hub().status_handle.lock().unwrap() = handle as usize;
    report_status(SERVICE_START_PENDING, 20_000, NO_ERROR);

    let log = Log::file(&system_log_dir(), "svc.log");
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            log.event(Lvl::Error, "svc_init_failed", json!({"error": e.to_string()}));
            report_status(SERVICE_STOPPED, 0, 1);
            return;
        }
    };

    // Spec §5.1 & §18.2 #6: check and repair install-directory ACLs at every start.
    if let Some(dir) = install_dir_of(&exe) {
        match guard::align(&dir) {
            Ok(true) => {
                log.event(
                    Lvl::Warn,
                    "svc_guard_repaired",
                    json!({"dir": dir.to_string_lossy()}),
                );
            }
            Ok(false) => {}
            Err(e) => {
                log.event(
                    Lvl::Warn,
                    "svc_guard_error",
                    json!({"dir": dir.to_string_lossy(), "error": e.to_string()}),
                );
            }
        }
    }

    // Spec §12.3: align `current`, `bin\rapp.exe`, shortcut, firewall, uninstall version, and leftovers.
    if let Some((layout, own_ver)) = crate::switch::Layout::of_exe(&exe) {
        let mut sys = crate::system::WinSystem;
        let changed = crate::switch::align(&mut sys, &layout, Mode::System, &own_ver);
        if !changed.is_empty() {
            log.event(
                Lvl::Info,
                "svc_aligned",
                json!({"version": own_ver, "changed": changed}),
            );
        }
    }

    let rt = Arc::new(ServiceRuntime::new(exe, Arc::new(Registry), log.clone()));
    let initial_access = rt.state.lock().unwrap().pipe_access.clone();
    let pipe_path = pipe_name(Mode::System, "");

    let mut last_bind_err = None;
    let mut server_opt = None;
    for _ in 0..60 {
        let rt_pipe = rt.clone();
        match serve(&pipe_path, initial_access.clone(), move |peer, req| {
            rt_pipe.handle_request(peer, req)
        }) {
            Ok(s) => {
                server_opt = Some(s);
                break;
            }
            Err(e) => {
                last_bind_err = Some(e);
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
    let Some(server) = server_opt else {
        let msg = last_bind_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown pipe bind error".into());
        log.event(Lvl::Error, "svc_pipe_bind_failed", json!({"error": msg}));
        report_status(SERVICE_STOPPED, 0, 1);
        return;
    };
    *rt.reopener.lock().unwrap() = Some(server.reopener());

    log.event(Lvl::Info, "svc_system_start", json!({"pipe": pipe_path}));
    report_status(SERVICE_RUNNING, 0, NO_ERROR);

    while !hub().stop.load(Ordering::SeqCst) {
        rt.tick();
        if hub().stop.load(Ordering::SeqCst) {
            break;
        }
        hub().wait_timeout(POLL_INTERVAL);
    }

    report_status(SERVICE_STOP_PENDING, 20_000, NO_ERROR);
    server.shutdown();
    rt.stop_child();
    rt.stop_all_aux();
    log.event(Lvl::Info, "svc_system_stop", json!({}));
    log.flush();
    report_status(SERVICE_STOPPED, 0, NO_ERROR);
}

/// Entry point for `rapp-svc service` invoked by Windows Service Control Manager.
pub fn run() -> i32 {
    let mut name_w = wide_null(OsStr::new(SERVICE_NAME));
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name_w.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: std::ptr::null_mut(),
            lpServiceProc: None,
        },
    ];
    // SAFETY: `table` is properly null-terminated and lives for the entire dispatcher call.
    let ok = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
    if ok == 0 {
        let err = io::Error::last_os_error();
        eprintln!("rapp-svc service: StartServiceCtrlDispatcherW failed: {err}");
        return 1;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_peer(sid: &str, is_system: bool, is_admin: bool, interactive: bool) -> Peer {
        Peer {
            sid: sid.to_string(),
            session: if is_system { 0 } else { 1 },
            pid: 1234,
            image: PathBuf::from(r"C:\Program Files\rapp\app-1.0.0\rapp-svc.exe"),
            is_system,
            is_admin,
            interactive,
        }
    }

    #[test]
    fn status_and_control_permissions_cover_install_upgrade_and_isolation() {
        let alice = "S-1-5-21-1-2-3-1001";
        let bob = "S-1-5-21-1-2-3-1002";
        let sys_peer = mk_peer(crate::peer::SYSTEM_SID, true, true, false);
        let admin_peer = mk_peer(bob, false, true, true);
        let alice_peer = mk_peer(alice, false, false, true);
        let bob_std = mk_peer(bob, false, false, true);

        // Fresh install: no owner yet, claim window open.
        let claim_open = Settings {
            owner: None,
            mode: Some(Mode::System),
            claim_until: Some(2000),
            sas_policy_before: None,
            update_url: None,
        };
        assert!(ServiceRuntime::can_read_status(&admin_peer, &claim_open, 1500));
        assert!(ServiceRuntime::can_read_status(&alice_peer, &claim_open, 1500));
        assert!(ServiceRuntime::can_read_status(&sys_peer, &claim_open, 1500));

        // Claim window expired with no owner: only SYSTEM and elevated Admin may read status.
        assert!(ServiceRuntime::can_read_status(&admin_peer, &claim_open, 2500));
        assert!(ServiceRuntime::can_read_status(&sys_peer, &claim_open, 2500));
        assert!(!ServiceRuntime::can_read_status(&alice_peer, &claim_open, 2500));

        // Owned by Alice: Alice, SYSTEM, and elevated Admin allowed; non-elevated Bob refused.
        let owned = Settings {
            owner: Some(alice.into()),
            mode: Some(Mode::System),
            claim_until: None,
            sas_policy_before: None,
            update_url: None,
        };
        assert!(ServiceRuntime::can_read_status(&alice_peer, &owned, 3000));
        assert!(ServiceRuntime::can_read_status(&sys_peer, &owned, 3000));
        assert!(ServiceRuntime::can_read_status(&admin_peer, &owned, 3000));
        assert!(!ServiceRuntime::can_read_status(&bob_std, &owned, 3000));
        assert!(!ServiceRuntime::peer_is_owner_system_or_admin(&bob_std, Some(alice)));
        assert!(ServiceRuntime::peer_is_owner_system_or_admin(&admin_peer, Some(alice)));
    }
}
