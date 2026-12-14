//! `rapp-svc user`: per-user supervisor that keeps `rapp-service.exe` running inside a job
//! object and serves `Status` / `Start` / `Stop` / `Restart` over the user named pipe.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rapp_net::log::{Log, Lvl};
use rapp_net::win::{current_user_sid, NamedMutex};
use serde_json::json;

use crate::backoff::Backoff;
use crate::client;
use crate::layout::{pipe_name, sibling};
use crate::pipe::PipeInstance;
use crate::proto::{Mode, Request, Response, Status};
use crate::supervise::{service_args, SupervisedChild};

pub const USER_MUTEX: &str = r"Local\com.rapp.svc.user";
const STOP_GRACE: Duration = Duration::from_secs(5);
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Configuration for the user-mode supervisor (injectable for tests).
pub struct UserConfig {
    pub service_exe: PathBuf,
    pub service_args: Vec<String>,
    pub extra_env: Vec<(String, String)>,
    pub pipe_name: String,
    pub user_sid: String,
    pub version: String,
    pub stop_grace: Duration,
    pub log: Log,
}

impl UserConfig {
    pub fn default_from_env() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let sid = current_user_sid()?;
        let log = Log::file(&rapp_net::log::log_dir(), "svc.log");
        Ok(Self {
            service_exe: sibling(&exe, "rapp-service"),
            service_args: service_args(Mode::User, false),
            extra_env: Vec::new(),
            pipe_name: pipe_name(Mode::User, &sid),
            user_sid: sid,
            version: env!("CARGO_PKG_VERSION").to_string(),
            stop_grace: STOP_GRACE,
            log,
        })
    }
}

struct Inner {
    desired_running: bool,
    child: Option<SupervisedChild>,
    restarts: u32,
    backoff: Backoff,
    retry_at: Option<Instant>,
    stopping: bool,
}

struct Shared {
    cfg: UserConfig,
    updater: Arc<crate::update::UpdateShared>,
    state: Mutex<Inner>,
    wake: Condvar,
    exit_requested: AtomicBool,
    shutdown: AtomicBool,
}

impl Shared {
    fn status(&self) -> Status {
        let st = self.state.lock().unwrap();
        let sw = crate::switch::read_switch_state(&self.updater.layout.switch_file());
        let update = self.updater.snapshot().or_else(|| {
            sw.failed.last().map(|v| crate::proto::Update {
                version: v.clone(),
                phase: crate::proto::Phase::Failed,
                progress: 0,
                error: Some("新版本没能启动，已回到上一版".into()),
                needs_confirm: false,
            })
        });
        Status {
            mode: Mode::User,
            owner: Some(self.cfg.user_sid.clone()),
            running: st.child.is_some(),
            pid: st.child.as_ref().map(SupervisedChild::pid),
            restarts: st.restarts,
            prelogin: false,
            version: self.cfg.version.clone(),
            update,
            previous: sw.previous,
            update_url: self.updater.update_url.clone(),
        }
    }

    fn spawn_child(&self, st: &mut Inner) -> Result<(), String> {
        if st.child.is_some() {
            return Ok(());
        }
        match SupervisedChild::spawn(&self.cfg.service_exe, &self.cfg.service_args, &self.cfg.extra_env) {
            Ok(child) => {
                let pid = child.pid();
                st.child = Some(child);
                st.retry_at = None;
                self.cfg.log.event(Lvl::Info, "svc_child_started", json!({"pid": pid}));
                Ok(())
            }
            Err(e) => {
                self.cfg.log.event(Lvl::Warn, "svc_child_start_failed", json!({"error": e.to_string()}));
                Err(format!("failed to start rapp-service: {e}"))
            }
        }
    }

    fn stop_child(&self) {
        let mut child = {
            let mut st = self.state.lock().unwrap();
            st.retry_at = None;
            st.child.take()
        };
        if let Some(ref mut c) = child {
            let pid = c.pid();
            let _ = c.stop(self.cfg.stop_grace);
            self.cfg.log.event(Lvl::Info, "svc_child_stopped", json!({"pid": pid}));
        }
    }

    fn handle_request(&self, req: Request) -> Response {
        match req {
            Request::Status => Response::status(self.status()),
            Request::Start => {
                let mut st = self.state.lock().unwrap();
                st.desired_running = true;
                st.retry_at = None;
                let res = self.spawn_child(&mut st);
                self.wake.notify_all();
                match res {
                    Ok(()) => Response::ok(),
                    Err(e) => Response::err(&e),
                }
            }
            Request::Stop => {
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = false;
                    st.retry_at = None;
                }
                self.stop_child();
                self.wake.notify_all();
                Response::ok()
            }
            Request::Restart => {
                {
                    let mut st = self.state.lock().unwrap();
                    st.desired_running = false;
                    st.retry_at = None;
                }
                self.stop_child();
                let mut st = self.state.lock().unwrap();
                st.desired_running = true;
                st.backoff = Backoff::new();
                let res = self.spawn_child(&mut st);
                self.wake.notify_all();
                match res {
                    Ok(()) => Response::ok(),
                    Err(e) => Response::err(&e),
                }
            }
            Request::FetchUpdate { version, proxy } => {
                crate::update::fetch_with_proxy(true, &self.updater, &version, proxy.as_deref())
            }
            Request::ApplyUpdate { version, confirm } => {
                let resp = crate::update::apply(true, &self.updater, &version, confirm);
                if resp.ok {
                    // User mode: take-over waits for us to stop our instance and exit.
                    self.exit_requested.store(true, Ordering::SeqCst);
                    self.wake.notify_all();
                }
                resp
            }
            Request::Rollback => {
                let resp = crate::update::rollback(true, &self.updater);
                if resp.ok {
                    self.exit_requested.store(true, Ordering::SeqCst);
                    self.wake.notify_all();
                }
                resp
            }
            _ => Response::err("not supported"),
        }
    }
}

/// Running user-mode supervisor handle (tests can drive and shut it down cleanly).
pub struct UserSupervisor {
    shared: Arc<Shared>,
    sup_thread: Option<JoinHandle<()>>,
    pipe_thread: Option<JoinHandle<()>>,
}

impl UserSupervisor {
    pub fn start(cfg: UserConfig) -> io::Result<Self> {
        let pipe = PipeInstance::create(&cfg.pipe_name, &cfg.user_sid)?;
        let exe_guess = cfg
            .service_exe
            .parent()
            .map(|d| d.join("rapp-svc.exe"))
            .unwrap_or_else(|| PathBuf::from("rapp-svc.exe"));
        let (layout, own_ver) = crate::switch::Layout::of_exe(&exe_guess).unwrap_or_else(|| {
            let install = cfg
                .service_exe
                .parent()
                .and_then(|d| d.parent())
                .unwrap_or_else(|| std::path::Path::new("."))
                .to_path_buf();
            (crate::switch::Layout::new(install), cfg.version.clone())
        });
        let cache_dir = {
            let base = std::env::var_os("LOCALAPPDATA")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("USERPROFILE")
                        .map(|u| PathBuf::from(u).join("AppData").join("Local"))
                })
                .unwrap_or_else(std::env::temp_dir);
            base.join("rapp").join("update")
        };
        let updater = Arc::new(crate::update::UpdateShared::new(
            Mode::User,
            layout,
            own_ver,
            cache_dir,
            crate::settings::read_user_update_url(),
            Arc::new(rapp_update::SystemRunner),
            crate::update::default_signer(),
        ));
        let shared = Arc::new(Shared {
            cfg,
            updater,
            state: Mutex::new(Inner {
                desired_running: true,
                child: None,
                restarts: 0,
                backoff: Backoff::new(),
                retry_at: None,
                stopping: false,
            }),
            wake: Condvar::new(),
            exit_requested: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
        });

        // Start child immediately; if it fails to launch, schedule backoff retry.
        {
            let mut st = shared.state.lock().unwrap();
            if shared.spawn_child(&mut st).is_err() {
                let delay = st.backoff.next();
                st.retry_at = Some(Instant::now() + delay);
            }
        }

        let s_sup = shared.clone();
        let sup_thread = thread::spawn(move || supervisor_loop(&s_sup));

        let s_pipe = shared.clone();
        let pipe_thread = thread::spawn(move || pipe_loop(&s_pipe, pipe));

        Ok(Self { shared, sup_thread: Some(sup_thread), pipe_thread: Some(pipe_thread) })
    }

    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if self.shared.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let mut st = self.shared.state.lock().unwrap();
            st.desired_running = false;
            st.stopping = true;
        }
        self.shared.wake.notify_all();
        client::wake_pipe(&self.shared.cfg.pipe_name);
        if let Some(t) = self.pipe_thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.sup_thread.take() {
            let _ = t.join();
        }
        self.shared.stop_child();
    }
}

impl Drop for UserSupervisor {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

fn supervisor_loop(shared: &Shared) {
    while !shared.shutdown.load(Ordering::SeqCst) && !shared.exit_requested.load(Ordering::SeqCst) {
        let mut st = shared.state.lock().unwrap();
        if st.stopping {
            break;
        }

        let mut exited: Option<(Option<i32>, Duration)> = None;
        if let Some(ref mut child) = st.child {
            match child.try_wait() {
                Ok(Some(status)) => {
                    exited = Some((status.code(), child.uptime()));
                }
                Ok(None) => {}
                Err(e) => {
                    shared.cfg.log.event(Lvl::Warn, "svc_wait_error", json!({"error": e.to_string()}));
                    exited = Some((Some(1), child.uptime()));
                }
            }
        }

        if let Some((code, uptime)) = exited {
            st.child = None;
            shared.cfg.log.event(
                Lvl::Info,
                "svc_child_exited",
                json!({"code": code, "uptime_ms": uptime.as_millis() as u64}),
            );
            if st.desired_running {
                st.backoff.ran_for(uptime);
                st.restarts = st.restarts.saturating_add(1);
                if code == Some(0) {
                    // Clean exit -> restart at once.
                    if shared.spawn_child(&mut st).is_err() {
                        let delay = st.backoff.next();
                        st.retry_at = Some(Instant::now() + delay);
                    }
                } else {
                    let delay = st.backoff.next();
                    st.retry_at = Some(Instant::now() + delay);
                }
            }
        } else if st.desired_running && st.child.is_none() {
            if let Some(at) = st.retry_at {
                if Instant::now() >= at && shared.spawn_child(&mut st).is_err() {
                    let delay = st.backoff.next();
                    st.retry_at = Some(Instant::now() + delay);
                }
            }
        }

        let _ = shared.wake.wait_timeout(st, POLL_INTERVAL);
    }
}

fn pipe_loop(shared: &Shared, pipe: PipeInstance) {
    while !shared.shutdown.load(Ordering::SeqCst) {
        if let Err(e) = pipe.accept_and_serve(|peer, req| {
            let op = req.op_name();
            let resp = shared.handle_request(req);
            shared.cfg.log.event(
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
        }) {
            if shared.shutdown.load(Ordering::SeqCst) {
                break;
            }
            shared.cfg.log.event(Lvl::Warn, "svc_pipe_error", json!({"error": e.to_string()}));
            thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Production entry point for `rapp-svc user`.
pub fn run() -> i32 {
    let _mutex = match NamedMutex::acquire(USER_MUTEX) {
        Ok(Some(m)) => m,
        Ok(None) => return 0, // Another user-mode rapp-svc is already running for this user.
        Err(e) => {
            eprintln!("rapp-svc: mutex failed: {e}");
            return 1;
        }
    };
    let cfg = match UserConfig::default_from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("rapp-svc: init failed: {e}");
            return 1;
        }
    };
    // Align `current`, `bin\rapp.exe`, shortcut, uninstall version, and leftovers at start.
    if let Ok(exe) = std::env::current_exe() {
        if let Some((layout, own_ver)) = crate::switch::Layout::of_exe(&exe) {
            let mut sys = crate::system::WinSystem;
            let changed = crate::switch::align(&mut sys, &layout, Mode::User, &own_ver);
            if !changed.is_empty() {
                cfg.log.event(
                    Lvl::Info,
                    "svc_aligned",
                    json!({"version": own_ver, "changed": changed}),
                );
            }
        }
    }
    cfg.log.event(Lvl::Info, "svc_user_start", json!({"pipe": cfg.pipe_name}));
    let mut sup = match UserSupervisor::start(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("rapp-svc: failed to start: {e}");
            return 1;
        }
    };
    // Wait until shutdown is triggered (e.g. ApplyUpdate / Rollback) and exit cleanly.
    if let Some(t) = sup.sup_thread.take() {
        let _ = t.join();
    }
    sup.shutdown();
    0
}
