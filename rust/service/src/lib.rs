//! rapp-service (spec §3): A side. Authenticates B, runs `rapp-host` workers, serves local IPC.

// The JetKVM build (`--no-default-features --features edge`, rapp-edge design §3.1) leaves out whole modules; what only
// they used is left over there, on purpose.
#![cfg_attr(not(feature = "full"), allow(dead_code, unused_imports, unused_variables, unused_mut, unused_assignments))]

mod activity;
#[cfg(feature = "full")]
pub mod ai_usage;
#[cfg(feature = "full")]
mod app_cmd;
mod app_left;
#[cfg(feature = "full")]
mod auth;
pub mod autolock;
#[cfg(feature = "full")]
mod awake;
#[cfg(feature = "full")]
pub mod canvas;
#[cfg(feature = "full")]
mod chat;
#[cfg(feature = "full")]
mod center_doc;
mod channel;
mod cm;
#[cfg(feature = "full")]
mod companion;
#[cfg(feature = "full")]
pub mod components;
pub mod config;
mod conns;
mod data;
#[cfg(feature = "full")]
mod diag;
#[cfg(feature = "full")]
#[doc(hidden)]
pub mod docs;
#[cfg(target_os = "macos")]
pub mod daemon_link;
mod forward;
#[cfg(feature = "full")]
pub mod gather;
#[cfg(feature = "full")]
mod center_backup;
#[cfg(feature = "full")]
mod host;
mod hosts_probe;
mod id_change;
pub mod forward_log;
mod ipc;
mod labels;
#[cfg(feature = "full")]
mod push;
#[cfg(feature = "full")]
pub mod load;
mod maps;
#[cfg(feature = "full")]
mod metric;
mod no_lock;
mod numbers;
mod origin;
#[cfg(feature = "full")]
mod outbox;
mod own;
mod own_name;
mod pace;
#[cfg(feature = "full")]
mod peek;
mod peer;
mod pipe;
mod pipe_guard;
#[cfg(target_os = "macos")]
pub mod ports;
pub mod prelogin;
mod probe;
mod public_watch;
mod relay_link;
mod relay_out;
#[cfg(feature = "full")]
mod res;
#[cfg(feature = "full")]
mod view;
pub mod screen;
mod share_cmds;
mod said;
mod sec;
mod sharing;
mod shares;
#[cfg(feature = "full")]
mod sink;
mod state;
pub mod supervise;
#[cfg(feature = "full")]
pub mod system_checks;
mod term;
mod term_cmd;
mod trust_cmd;
#[cfg(feature = "full")]
mod roundtable;
#[cfg(feature = "full")]
mod update;
#[cfg(feature = "full")]
mod who;
#[cfg(feature = "full")]
mod voice;
#[cfg(all(target_os = "macos", feature = "full"))]
pub mod update_mac;
#[cfg(feature = "full")]
pub mod update_win;
mod workers;

#[cfg(not(target_os = "macos"))]
use anyhow::Context;
use anyhow::Result;
use serde_json::json;
use config::{Config, DEFAULT_IPC_PORT, DEFAULT_PORT};
use rapp_net::log::{Log, Lvl};
use rapp_net::quic::ALPN_PEER;
use rapp_wire::tls::{device_server_config, ALPN_DEVICE};
use rapp_wire::Identity;
use state::State;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

#[cfg(feature = "full")]
pub use ai_usage::AiUsageOpts;
#[cfg(feature = "full")]
pub use host::{HostOpts, Waits};
#[cfg(feature = "full")]
pub use load::LoadOpts;
pub use prelogin::{HostSpawner, Prelogin, SharedHostSpawner, SpawnedHost, REASON_OCCUPIED};
pub use screen::ScreenOpts;
#[cfg(feature = "full")]
pub use rapp_update::{Runner, SystemRunner};
#[cfg(feature = "full")]
#[doc(hidden)]
pub use res::link::fake as link_fake;
pub use supervise::Resident;
#[cfg(feature = "full")]
pub use update::Procs;

/// Bridge between `rapp-service`'s updater and the process that swaps the app: `rapp-svc` on
/// Windows (Plan G Task 6), `rapp-daemon` in macOS system mode (`update_mac`).
#[cfg(feature = "full")]
pub trait Switcher: Send + Sync {
    fn status(&self) -> Option<SvcUpdate>;
    fn fetch(&self, version: &str) -> Result<(), String>;
    fn fetch_with_proxy(&self, version: &str, _proxy: Option<&str>) -> Result<(), String> {
        self.fetch(version)
    }
    fn apply(&self, version: &str, confirm: bool) -> Result<(), String>;
    fn rollback(&self) -> Result<(), String>;

    /// Its name in error texts.
    fn name(&self) -> &'static str {
        "rapp-svc"
    }

    /// The manifest URL used when `status` has none, and the asset platform.
    fn feed(&self) -> (&'static str, &'static str) {
        (rapp_update::WINDOWS_URL, rapp_update::WINDOWS_PLATFORM)
    }

    /// Whether it also reports the running version and idle time, lists processes and reopens
    /// the GUI (`rapp-svc`). When false the service does those itself, as without a switcher.
    fn runs_the_app(&self) -> bool {
        true
    }

    fn idle(&self) -> Option<Duration> {
        #[cfg(windows)]
        {
            update_win::idle()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn procs(&self, install: &std::path::Path) -> Option<Procs> {
        #[cfg(windows)]
        {
            update_win::procs_for(install)
        }
        #[cfg(not(windows))]
        {
            let _ = install;
            None
        }
    }

    fn reopen_gui(&self, version_dir: &std::path::Path) {
        #[cfg(windows)]
        update_win::reopen_gui(version_dir);
        #[cfg(not(windows))]
        let _ = version_dir;
    }

    /// After a successful `apply` or `rollback` the service itself must exit for the new version to start (the
    /// headless Linux package: systemd starts it again). False: the switcher restarts the service (Windows
    /// `rapp-svc`, macOS `rapp-daemon`).
    fn restarts_itself(&self) -> bool {
        false
    }

    /// A version that was put back automatically because it would not start (headless design §5): never installed
    /// automatically again, on any start of the service. None: the switcher keeps no such version.
    fn failed_version(&self) -> Option<String> {
        None
    }
}

#[cfg(all(target_os = "macos", feature = "full"))]
fn daemon_switcher(resident: Option<Resident>) -> Option<Arc<dyn Switcher>> {
    (resident == Some(Resident::System))
        .then(|| Arc::new(update_mac::SocketSwitcher::new()) as Arc<dyn Switcher>)
}

#[cfg(all(unix, not(target_os = "macos"), feature = "full"))]
fn daemon_switcher(_resident: Option<Resident>) -> Option<Arc<dyn Switcher>> {
    None
}

// Its tests run on any Unix (linux-tests): what it does is files, `tar` and the new service, as `rapp_update::headless`.
#[cfg(all(feature = "full", any(all(target_os = "linux", feature = "headless"), all(test, unix))))]
pub mod update_linux;

/// Snapshot of `rapp-svc`'s upgrade state returned by [`Switcher::status`].
#[cfg(feature = "full")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SvcUpdate {
    pub update: Option<(String, &'static str, u8, Option<String>, bool)>,
    pub previous: Option<String>,
    pub update_url: Option<String>,
    pub version: String,
}

pub const WORKER_IDLE: Duration = Duration::from_secs(60);
/// The local ports given to other devices' shares in the real service: the first one, and how many.
pub const MAP_PORTS: (u16, u16) = (maps::FIRST, maps::COUNT);
/// What the service exits with after the IPC `wipe` has finished. Not 0: the Linux systemd unit (`Restart=on-failure`)
/// and the macOS system agent (`KeepAlive {SuccessfulExit: false}`) restart only on a non-zero exit; the macOS user
/// agent (`KeepAlive true`) restart on any exit; the Windows user supervisor restarts it after its crash backoff.
pub const WIPED_EXIT: i32 = 75;

/// The start of a service that is not prelogin: finish a wipe that was cut short, then prepare the data dir.
/// An unfinished wipe is an error and nothing else is touched: no half-wiped device goes on with its old identity.
pub fn startup_prelude(marker_dir: &Path, root: &Path, legacy: &Path) -> Result<()> {
    // The JetKVM build has no app lock, so no wipe to finish (rapp-edge design §3.1).
    #[cfg(not(feature = "full"))]
    let _ = marker_dir;
    #[cfg(feature = "full")]
    if let Some(left) = rapp_applock::wipe::resume_if_marked(marker_dir).filter(|l| !l.is_empty()) {
        anyhow::bail!("清除没做完：\n  {}", left.join("\n  "));
    }
    rapp_net::datadir::prepare(root, legacy).map_err(|e| e.context(format!("数据目录 {}", root.display())))?;
    Ok(())
}

/// The service's log in `Opts::log_dir` (observability spec §3).
pub const LOG_FILE: &str = "service.log";
/// In `local/`: the token [`ipc::OWNER_ONLY`] want beside `ipc.token`'s (SF-261213-31 ①). New at every start, as that one.
pub const OWNER_TOKEN: &str = "owner.token";
/// launchd's catch-all for panics and pre-log output; emptied at start once past this.
const LAUNCHD_LOG_MAX: u64 = 5 * 1024 * 1024;

pub struct Opts {
    pub home: PathBuf,
    pub bin_dir: Option<PathBuf>,
    pub gui: Option<PathBuf>,
    pub worker_idle: Duration,
    /// How long after the last counted session ends A is locked (`autolock::GRACE` in the real service).
    pub lock_grace: Duration,
    /// Where `service.log` goes (`rapp_net::log::log_dir()` in the real service).
    pub log_dir: PathBuf,
    /// Runs every external program of the updater (`SystemRunner` in the real service).
    #[cfg(feature = "full")]
    pub runner: Arc<dyn Runner>,
    /// None turns the updater off (not running from a `.app`).
    #[cfg(feature = "full")]
    pub update: Option<UpdateOpts>,
    /// The data root, for `devices/<id>/device.json`; None: none is written (the testkit).
    pub data_root: Option<PathBuf>,
    /// The LAN addresses registered on the relay; None: this machine's own (`rapp_net::addr::lan_addrs`).
    pub advertise_lan: Option<Vec<String>>,
    /// How often the `forward_sum` lines are written (`forward_log::SUM_EVERY` in the real service).
    pub forward_sum_every: Duration,
    /// The priority of forwarded traffic on the relay connection (`rapp_conn::relay::FORWARD_PRIORITY`
    /// in the real service). Only the testkit and measurements set anything else.
    pub forward_priority: i32,
    /// False: `mux` is an unknown op, as on an older version (true in the real service).
    pub channels: bool,
    /// False: forwards are never paced (true in the real service; the measurements' control group sets false).
    pub pacing: bool,
    /// The local ports given to other devices' shares: the first one, and how many (`MAP_PORTS`
    /// in the real service; a test that counts on its ports sets its own).
    pub map_ports: (u16, u16),
    /// True: this device's own shares are served on their share numbers (true in the real
    /// service). A test whose devices share one machine turns it off on a sharer, so that a
    /// visitor can take a number only when the sharer is not listening on it.
    pub own_ports: bool,
    /// None: no load sampling (`LoadOpts::system()` in the real service).
    #[cfg(feature = "full")]
    pub load: Option<LoadOpts>,
    /// None: no AI usage component (`AiUsageOpts::system()` in the real service).
    #[cfg(feature = "full")]
    pub ai_usage: Option<AiUsageOpts>,
    /// None: no Host component (`HostOpts::system()` in the real service). It needs `data_root`.
    #[cfg(feature = "full")]
    pub host: Option<HostOpts>,
    /// Resident mode (`--resident <system|user>`): Windows and macOS system mode; None on Linux,
    /// the macOS user mode and manual runs.
    pub resident: Option<Resident>,
    /// Pre-login desktop-only instance (`--prelogin`: Windows phase F, macOS `rapp-daemon`).
    pub prelogin: bool,
    /// Where the app lock's wipe works and where its public-computer marker is (None: no gate, no wipe; the testkit
    /// unless a test sets it). With the `public` marker there, nobody may connect in, and those already in are shown
    /// out. `--prelogin` sets it for the gate only: it has no IPC, so it never wipes.
    #[cfg(feature = "full")]
    pub applock: Option<rapp_applock::wipe::Places>,
}

/// Where the running app is and the updater's timings (online-update plan Task 4).
#[cfg(feature = "full")]
#[derive(Clone)]
pub struct UpdateOpts {
    /// The `.app` this service runs from (macOS) or `app-<version>` dir (Windows).
    pub bundle: PathBuf,
    /// Started by launchd (macOS) or `rapp-svc` (Windows): only then does an upgrade restart cleanly.
    pub launchd: bool,
    pub cache_dir: PathBuf,
    pub first_check: Duration,
    pub tick: Duration,
    /// How often a downloaded version tries to install by itself.
    pub idle_poll: Duration,
    /// How long a new version must run before its marker and zip are removed.
    pub healthy_after: Duration,
    /// How long a manual install waits for the GUI to go, and then for nobody to be using rapp.
    pub gui_wait: Duration,
    /// The file the pkg writes its install level to; `None` skips the check (install-level spec).
    pub install_level: Option<PathBuf>,
    /// An auto install waits until nobody used this Mac, here or from far away, for this long.
    pub quiet: Duration,
    /// After an auto install found rApp still open once the GUI was asked to quit, the next try
    /// waits this long, so the GUI does not quit and come back every `idle_poll`.
    pub auto_backoff: Duration,
    /// Windows supervisor bridge (`None` on macOS/Linux: keeps existing behavior untouched).
    pub switcher: Option<Arc<dyn Switcher>>,
}

#[cfg(feature = "full")]
impl std::fmt::Debug for UpdateOpts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpdateOpts")
            .field("bundle", &self.bundle)
            .field("launchd", &self.launchd)
            .field("cache_dir", &self.cache_dir)
            .field("has_switcher", &self.switcher.is_some())
            .finish()
    }
}

#[cfg(feature = "full")]
impl UpdateOpts {
    /// macOS system mode (`resident == Some(System)`) swaps through `rapp-daemon`; otherwise the
    /// service swaps its own bundle.
    #[cfg(unix)]
    pub fn system(bundle: PathBuf, resident: Option<Resident>) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        UpdateOpts {
            bundle,
            launchd: std::os::unix::process::parent_id() == 1,
            cache_dir: home.join("Library/Caches/rapp/update"),
            first_check: Duration::from_secs(30),
            tick: Duration::from_secs(3600),
            idle_poll: Duration::from_secs(60),
            healthy_after: Duration::from_secs(30),
            gui_wait: Duration::from_secs(10),
            install_level: Some(PathBuf::from(rapp_update::INSTALL_LEVEL_FILE)),
            quiet: Duration::from_secs(600),
            auto_backoff: Duration::from_secs(30 * 60),
            switcher: daemon_switcher(resident),
        }
    }

    /// The headless Linux package (headless design §5): `root` is the install root (`/opt/rapp`) and `version_dir` the
    /// `<root>/<version>` this service runs from. Started by systemd (`INVOCATION_ID`, or a parent of 1) plays
    /// launchd's part; [`update_linux::LinuxSwitcher`] downloads, unpacks and switches.
    #[cfg(all(target_os = "linux", feature = "headless"))]
    pub fn linux_headless(root: PathBuf, version_dir: PathBuf, home: PathBuf) -> Self {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
            .join("rapp/update");
        let systemd = std::env::var_os("INVOCATION_ID").is_some_and(|v| !v.is_empty());
        UpdateOpts {
            bundle: version_dir,
            launchd: systemd || std::os::unix::process::parent_id() == 1,
            cache_dir: cache.clone(),
            first_check: Duration::from_secs(30),
            tick: Duration::from_secs(3600),
            idle_poll: Duration::from_secs(60),
            healthy_after: Duration::from_secs(30),
            gui_wait: Duration::from_secs(10),
            install_level: None,
            quiet: Duration::from_secs(600),
            auto_backoff: Duration::from_secs(30 * 60),
            switcher: Some(Arc::new(update_linux::LinuxSwitcher::new(root, home, cache))),
        }
    }

    /// Windows: `version_dir` is the `app-<version>` directory this service runs from; `supervised`
    /// (started by `rapp-svc`) plays launchd's part. Even in `system_mode`, `rapp-service` runs
    /// as the signed-in user while `rapp-svc` (`SYSTEM`) owns `%ProgramData%\rapp\update` for
    /// package downloads; keep `rapp-service`'s own manifest cache under the user-writable
    /// `%LOCALAPPDATA%\rapp\update` so `curl` can write `latest.json.tmp` without Access Denied.
    #[cfg(windows)]
    pub fn windows(version_dir: PathBuf, supervised: bool, system_mode: bool) -> Self {
        UpdateOpts {
            bundle: version_dir,
            launchd: supervised,
            cache_dir: supervise::update_cache_dir_from(&|k: &str| std::env::var_os(k).map(PathBuf::from), false),
            first_check: Duration::from_secs(30),
            tick: Duration::from_secs(3600),
            idle_poll: Duration::from_secs(60),
            healthy_after: Duration::from_secs(30),
            gui_wait: Duration::from_secs(10),
            install_level: None,
            quiet: Duration::from_secs(600),
            auto_backoff: Duration::from_secs(30 * 60),
            switcher: Some(Arc::new(update_win::PipeSwitcher::new(system_mode))),
        }
    }
}

pub struct Service {
    /// UDP port of the peer endpoint.
    pub port: u16,
    pub ipc_port: u16,
    /// Which group of `service.json`'s ports these are: k > 0 when they moved up because the
    /// ports before were taken (macOS, multi-account design §3.2); always 0 elsewhere.
    pub shifted: u16,
    state: Arc<State>,
    tasks: Vec<JoinHandle<()>>,
    stopped: std::sync::atomic::AtomicBool,
}

impl Service {
    pub async fn start(opts: Opts) -> Result<Service> {
        let pre = opts.prelogin.then_some(Prelogin { occupied: false });
        Self::start_inner(opts, pre, None, None).await
    }

    /// `start`, with the owner's `desktop:` following the Mac's screen (macOS, follow-the-screen spec §4–§5): the
    /// real service passes `ScreenOpts::system()`. Not for `--prelogin`.
    pub async fn start_with_screen(opts: Opts, screen: ScreenOpts) -> Result<Service> {
        anyhow::ensure!(!opts.prelogin, "prelogin does not follow the screen");
        Self::start_inner(opts, None, None, Some(screen)).await
    }

    /// Starts `rapp-service` in `--prelogin` mode (Windows, macOS): strictly read-only on
    /// `opts.home`, no IPC/sync/autolock/outbox/term/ports/updates, workers via `spawn-host`.
    /// `spawner`: None takes `rapp-svc`'s on Windows; macOS passes `DaemonHostSpawner`.
    pub async fn start_prelogin(
        opts: Opts,
        prelogin: Prelogin,
        spawner: Option<SharedHostSpawner>,
    ) -> Result<Service> {
        Self::start_inner(opts, Some(prelogin), spawner, None).await
    }

    async fn start_inner(
        opts: Opts,
        prelogin_mode: Option<Prelogin>,
        prelogin_spawner: Option<SharedHostSpawner>,
        screen: Option<ScreenOpts>,
    ) -> Result<Service> {
        if let Some(pre) = prelogin_mode {
            return Self::start_prelogin_inner(opts, pre, prelogin_spawner).await;
        }
        let launchd = opts.log_dir.join("launchd.log");
        empty_if_over(&launchd, LAUNCHD_LOG_MAX);
        make_private(&launchd);
        #[cfg(feature = "full")]
        let log = Log::file(&opts.log_dir, LOG_FILE);
        // The JetKVM build keeps its log small (rapp-edge design §3.4): 1 MB, and the one old file.
        #[cfg(not(feature = "full"))]
        let log = Log::file_with_limit(&opts.log_dir, LOG_FILE, 1 << 20);
        let cfg = Config::load_or_init(&opts.home)?;
        // What a Host may do from the start (exec-permission spec §4.3, defaults): once, kept closed once closed.
        // Into the data root's file, the one the gate reads (`opts.home` is its `local/`); none before login.
        if let Some(root) = &opts.data_root {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            match rapp_net::trust::add_defaults(root, now) {
                Ok(added) if !added.is_empty() => log.event(Lvl::Info, "trust_defaults", json!({"added": added})),
                Ok(_) => {}
                Err(e) => log.event(Lvl::Warn, "trust_defaults_error", json!({"err": format!("{e:#}")})),
            }
        }
        if cfg.legacy_dropped {
            log.event(Lvl::Info, "relay_legacy_dropped", json!({}));
        }
        let (port, ipc_port) = (cfg.port.unwrap_or(DEFAULT_PORT), cfg.ipc_port.unwrap_or(DEFAULT_IPC_PORT));
        let identity = Arc::new(Identity::load_or_create(&opts.home, "device")?);
        let paired = rapp_conn::Paired::load(&opts.home).unwrap_or_else(|e| {
            log.event(Lvl::Warn, "paired_error", json!({"err": format!("{e:#}")}));
            // Unreadable: the key alone vouches, and the file is left as it is (spec §5.4).
            rapp_conn::Paired::broken(&opts.home)
        });
        let (shares, unreadable) = shares::Shares::load(&opts.home);
        if let Some(why) = unreadable {
            log.event(Lvl::Warn, "shares_unreadable", json!({"err": why}));
        }
        let (labels, unreadable) = labels::Labels::load(&opts.home);
        if let Some(why) = unreadable {
            log.event(Lvl::Warn, "labels_unreadable", json!({"err": why}));
        }
        let (maps, unreadable) = maps::Maps::load(&opts.home, opts.map_ports.0, opts.map_ports.1);
        if let Some(why) = unreadable {
            log.event(Lvl::Warn, "maps_unreadable", json!({"err": why}));
        }
        #[cfg(feature = "full")]
        let (sinks, unreadable) = sink::Sinks::load(&opts.home);
        #[cfg(feature = "full")]
        if let Some(why) = unreadable {
            log.event(Lvl::Warn, "state_sinks_unreadable", json!({"err": why}));
        }
        #[cfg(feature = "full")]
        sinks.set_log(log.clone());
        #[cfg(feature = "full")]
        let (res, unreadable) = res::Grants::load(&opts.home);
        #[cfg(feature = "full")]
        if let Some(why) = unreadable {
            log.event(Lvl::Warn, "res_lists_unreadable", json!({"err": why}));
        }
        let server = device_server_config(&identity, &[ALPN_DEVICE, ALPN_PEER])?;
        #[cfg(not(target_os = "macos"))]
        let endpoint = quinn::Endpoint::server(server, ([0, 0, 0, 0], port).into()).with_context(|| format!("bind udp port {port}"))?;
        #[cfg(not(target_os = "macos"))]
        let port = endpoint.local_addr()?.port();
        #[cfg(not(target_os = "macos"))]
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", ipc_port)).await.with_context(|| format!("bind ipc 127.0.0.1:{ipc_port}"))?;
        #[cfg(not(target_os = "macos"))]
        let ipc_port = listener.local_addr()?.port();
        #[cfg(not(target_os = "macos"))]
        let shifted = 0;
        // macOS: another account's rApp may hold these; the pair moves up together, and the group
        // bound is kept in `ports.json` for the next start and for the GUI and CLI (multi-account
        // design §3.2).
        #[cfg(target_os = "macos")]
        let (endpoint, port, listener, ipc_port, shifted) = {
            let want = (port, ipc_port);
            let (endpoint, listener) = ports::bind(&server, want, ports::read(&opts.home)).await?;
            let got = (endpoint.local_addr()?.port(), listener.local_addr()?.port());
            if let Err(e) = ports::write(&opts.home, got) {
                log.event(Lvl::Warn, "ports_write_failed", json!({"err": format!("{e:#}")}));
            }
            let shifted = ports::shift_of(want, got);
            if shifted > 0 {
                log.event(Lvl::Info, "port_shifted", json!({"want": [want.0, want.1], "port": got.0, "ipc_port": got.1}));
            }
            (endpoint, got.0, listener, got.1, shifted)
        };
        let ipc_token = ipc::Tokens { ipc: rapp_net::crypto::random_hex(16), owner: rapp_net::crypto::random_hex(16) };
        // The owner's first: a program that finds the new `ipc.token` finds the owner's that goes with it.
        rapp_net::config::write_private(&opts.home.join(OWNER_TOKEN), ipc_token.owner.as_bytes())?;
        rapp_net::config::write_private(&opts.home.join("ipc.token"), ipc_token.ipc.as_bytes())?;
        // The sandbox a crew the Host starts runs in (SF-261213-31 ③): written new each start, from where this service is.
        if let Some(root) = &opts.data_root {
            let local = rapp_net::config::local(root);
            let mut locals = vec![opts.home.clone()];
            if !locals.contains(&local) {
                locals.push(local.clone());
            }
            let home = rapp_net::config::user_home().unwrap_or_else(|| PathBuf::from("/"));
            let v = rapp_term::gate::crew::settings(&locals, root, &home);
            if let Err(e) = rapp_net::config::write_private(&local.join(rapp_term::gate::crew::FILE), rapp_term::gate::crew::text(&v).as_bytes()) {
                log.event(Lvl::Warn, "crew_sandbox_write_failed", json!({"err": format!("{e:#}")}));
            }
        }
        // The socket entrance for programs in a sandbox. Failing to bind never keeps the service from starting.
        #[cfg(unix)]
        let ipc_sock = match ipc::bind_sock(&opts.home.join("ipc.sock")) {
            Ok(l) => Some(l),
            Err(e) => {
                log.event(Lvl::Warn, "ipc_sock_failed", json!({"err": format!("{e:#}")}));
                None
            }
        };

        // macOS: a new data root whose ports moved (another account's rApp runs on this Mac) is
        // named `<host>-<account>` (multi-account design §6.1). A name it had is kept.
        #[cfg(target_os = "macos")]
        let cfg = {
            let mut cfg = cfg;
            if cfg.name_defaulted && shifted > 0 {
                cfg.name = config::default_name(&cfg.name, &config::account_name(), true);
                if let Err(e) = cfg.save(&opts.home) {
                    log.event(Lvl::Warn, "config_save_failed", json!({"err": format!("{e:#}")}));
                }
            }
            cfg
        };
        let client_ep = rapp_net::quic::client_endpoint(([0, 0, 0, 0], 0).into())?;
        let name = cfg.name.clone();
        // 系统资源 is a component (components spec §9); `opts.load` is its sampler.
        #[cfg(feature = "full")]
        let components = {
            let mut list: Vec<Arc<dyn components::Component<State>>> = Vec::new();
            if let Some(l) = opts.load.clone() {
                list.push(Arc::new(load::component::LoadComponent(l)));
            }
            if opts.ai_usage.is_some() {
                list.push(Arc::new(ai_usage::AiUsageComponent));
            }
            if let (Some(h), Some(root)) = (opts.host, &opts.data_root) {
                // What an earlier run left of the Host's terminal: the component marks it again once it runs one.
                host::skills::mark_host_now(&opts.home, None);
                // A device that gets another id restarts its service (`id_change`).
                list.push(Arc::new(host::HostComponent::new(h, root, cfg.id.as_deref())));
            }
            // Files are handed over only where there is a data root.
            if opts.data_root.is_some() {
                list.push(Arc::new(docs::component::DocsComponent));
            }
            components::Components::new(&opts.home, list, log.clone(), components::Timing::default())
        };
        let own_id = cfg.id.clone().unwrap_or_default();
        let sec_ledger = Arc::new(sec::ledger::Ledger::new(sec::ledger::dir(&opts.home)));
        let state = State {
            tries: rapp_conn::Tries::new(),
            conns: crate::conns::Conns::default(),
            #[cfg(feature = "full")]
            gather: gather::Gather::new(opts.home.join("gather")),
            #[cfg(feature = "full")]
            backups: Default::default(),
            #[cfg(feature = "full")]
            docs: Arc::new(docs::Docs::new(&opts.home)),
            home: opts.home,
            bin_dir: opts.bin_dir,
            gui: opts.gui,
            endpoint: endpoint.clone(),
            relay_endpoint: Mutex::default(),
            port,
            cfg: Mutex::new(cfg),
            sessions: Mutex::default(),
            permissions: Mutex::new(serde_json::Value::Null),
            perms_lost: Mutex::new(false),
            workers: workers::Workers::new(opts.worker_idle),
            changed: tokio::sync::watch::channel(0).0,
            no_lock: no_lock::NoLock::default(),
            #[cfg(feature = "full")]
            awake: awake::Awake::default(),
            cm: Mutex::new(None),
            log: log.clone(),
            log_dir: opts.log_dir,
            #[cfg(feature = "full")]
            runner: opts.runner,
            #[cfg(feature = "full")]
            update: Mutex::default(),
            #[cfg(feature = "full")]
            update_opts: opts.update,
            restart: tokio::sync::watch::channel(false).0,
            #[cfg(feature = "full")]
            applock: opts.applock,
            #[cfg(feature = "full")]
            wipe: tokio::sync::watch::channel(false).0,
            identity: identity.clone(),
            paired,
            relay: Mutex::new(("off", None)),
            relay_settings: tokio::sync::watch::channel(0).0,
            forward_log: forward_log::ForwardLog::new(log.clone(), sec_ledger.clone()),
            sec_ledger,
            shares,
            kvm: Default::default(),
            labels,
            maps,
            numbers: numbers::Numbers::new(),
            #[cfg(feature = "full")]
            sinks,
            #[cfg(feature = "full")]
            outbox: outbox::Outbox::new(),
            #[cfg(feature = "full")]
            companions: companion::Companions::new(),
            own: own::Own::new(opts.own_ports),
            probed: probe::Probed::default(),
            forwards: forward::Forwards::new(),
            forward_priority: opts.forward_priority,
            channels: opts.channels,
            pacer: pace::Pacer::new(opts.pacing),
            own_name: own_name::OwnName::new(&name, opts.data_root.clone()),
            outbound: rapp_conn::dial::Outbound::new(client_ep, identity.clone(), name).with_id(own_id).with_rebind(),
            pipe_guard: Default::default(),
            hosts_probe: Default::default(),
            activity: Default::default(),
            #[cfg(feature = "full")]
            views: Default::default(),
            #[cfg(feature = "full")]
            push: Default::default(),
            #[cfg(feature = "full")]
            load: opts.load.is_some().then(|| Arc::new(load::Load::new())),
            #[cfg(feature = "full")]
            ai_usage: opts.ai_usage.clone().map(|o| Arc::new(ai_usage::Shared::new(o))),
            #[cfg(feature = "full")]
            components,
            resident: opts.resident,
            prelogin: false,
            prelogin_mode: None,
            prelogin_spawner: None,
            system_checks: Default::default(),
            #[cfg(feature = "full")]
            res,
            #[cfg(feature = "full")]
            previews: Default::default(),
            #[cfg(feature = "full")]
            auth: Default::default(),
            screen: screen.map(|o| Arc::new(screen::Follow::new(o))),
            #[cfg(feature = "full")]
            host_now: Mutex::default(),
            #[cfg(feature = "full")]
            host_down: Default::default(),
            #[cfg(feature = "full")]
            host_ctl: crate::host::Ctl::default(),
            #[cfg(feature = "full")]
            host_tries: Default::default(),
            #[cfg(feature = "full")]
            host_queue: Default::default(),
            #[cfg(feature = "full")]
            maze_view: Default::default(),
            #[cfg(feature = "full")]
            metric_now: Default::default(),
            #[cfg(feature = "full")]
            // Never in unit tests: they set their own, so none reads the owner's real export.
            rt_home: Mutex::new(if cfg!(test) { None } else { chat::rt_export::own_home() }),
            #[cfg(feature = "full")]
            voice: Default::default(),
            #[cfg(feature = "full")]
            chat_board: Default::default(),
            started_at: crate::state::unix_now(),
        };
        let id = state.cfg.lock().unwrap().id.clone();
        let version = env!("CARGO_PKG_VERSION");
        state.log.event(Lvl::Info, "service_start", json!({"version": version, "id": id, "port": port, "ipc_port": ipc_port}));
        let checked = workers::check(&state, false).await.unwrap_or_else(|| {
            if cfg!(target_os = "linux") && workers::capabilities(&state)["graphical"] == false {
                serde_json::Value::Null
            } else {
                json!({"screen_recording": false, "accessibility": false})
            }
        });
        state.set_permissions(checked);
        let state = Arc::new(state);
        // A device whose center service is known keeps its maps too: it need not be on the host list (center spec §11).
        #[cfg_attr(not(feature = "full"), allow(unused_mut))]
        #[cfg(feature = "full")]
        let known = pipe::known_ids(&state.home).map(|mut ids| {
            ids.extend(state.sinks.remote().into_iter().map(|(id, _)| id));
            ids
        });
        #[cfg(not(feature = "full"))]
        let known = pipe::known_ids(&state.home);
        for m in state.maps.start(known.as_deref(), &maps::serve(&state)) {
            state.log.event(Lvl::Warn, "map_port_taken", json!({"id": m.id, "port": m.port, "local": m.local}));
        }
        // Numbered shares listen at once; the ones that still lack a number are numbered after.
        sharing::sync_own(&state);
        #[cfg(feature = "full")]
        update::on_start(&state).await;
        // Not in `tasks`: `stop` lets it close the child's stdin instead of aborting it; it ends by itself then.
        drop(no_lock::spawn(state.clone()));
        // Same: `stop` makes it let go of the hold and end by itself.
        #[cfg(feature = "full")]
        drop(awake::spawn(state.clone()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut tasks = vec![
            tokio::spawn(numbers::on_start(state.clone())),
            tokio::spawn(peer::accept_loop(state.clone(), endpoint)),
            tokio::spawn(ipc::serve(state.clone(), listener, ipc_token.clone())),
            autolock::spawn(state.clone(), opts.lock_grace),
            relay_link::spawn(state.clone(), opts.advertise_lan),
            relay_out::spawn(state.clone()),
            spawn_forward_sums(state.clone(), opts.forward_sum_every),
        ];
        #[cfg(feature = "full")]
        tasks.extend([
            update::spawn(state.clone()),
            sink::spawn(state.clone()),
            // Center services the relay no longer lists are tried before they are dropped (reliability spec §4.1).
            sink::spawn_probe(state.clone()),
            outbox::spawn(state.clone()),
            push::spawn(state.clone()),
            gather::spawn(state.clone()),
            // A copy of the center service's data now and then (reliability spec §9).
            center_backup::spawn(state.clone()),
            // The owner typing here goes to the center service for the Hosts' maze (spec 2026-12-20 §8).
            host::maze::seen::spawn(state.clone()),
            // This device's two bars to the center service, as often as somebody looks (roundtable spec §10.3).
            metric::now::spawn(state.clone()),
            own_name::spawn(state.clone()),
            companion::spawn(state.clone()),
            auth::spawn(state.clone()),
            // The security check's time table and lease (security patrol spec §5.1, §5.4).
            sec::sched::spawn(state.clone()),
        ]);
        // `rapp-host screen`, while this service follows the screen.
        tasks.extend(screen::spawn(state.clone()));
        tasks.extend(public_watch::spawn(state.clone(), public_watch::EVERY));
        #[cfg(unix)]
        if let Some(sock) = ipc_sock {
            tasks.push(tokio::spawn(ipc::serve_sock(state.clone(), sock, ipc_token.clone())));
        }
        if let (Some(root), Some(id)) = (&opts.data_root, id.as_deref()) {
            let name = state.own_name.name.get();
            if let Err(e) = data::write_device_json(root, id, &name) {
                state.log.event(Lvl::Warn, "data_error", json!({"step": "device.json", "err": format!("{e:#}")}));
            }
        }
        // Lines held for the Host's turn by the run before go nowhere now; they are told of (round-table spec §9).
        #[cfg(feature = "full")]
        host::send::void_after_restart(&state);
        // The components that are on (系统资源 by default); `stop` cuts them off.
        #[cfg(feature = "full")]
        state.components.start_all(&state);
        #[cfg(all(target_os = "macos", feature = "full"))]
        if opts.resident == Some(Resident::System) {
            tasks.push(system_checks::spawn(state.clone()));
        }
        // The headless Linux package: its own checks (Linux alignment check #6), when it runs from its install root.
        #[cfg(all(target_os = "linux", feature = "headless", feature = "full"))]
        if let Some(root) = std::env::current_exe().ok().and_then(|e| rapp_update::headless::root_of(&e)) {
            tasks.push(system_checks::spawn_linux(state.clone(), root));
        }
        // The Linux desktop's own (linux-parity #15).
        #[cfg(all(target_os = "linux", not(feature = "headless"), feature = "full"))]
        tasks.push(system_checks::spawn_desktop(state.clone()));
        Ok(Service { port, ipc_port, shifted, state, tasks, stopped: Default::default() })
    }

    /// Read-only `--prelogin` startup path (spec §7.6, Plan F Task 7):
    /// writes NOTHING into `opts.home`, starts no IPC / sync / autolock / outbox / ports / updates,
    /// ignores `opts.bin_dir` and `opts.gui`, and serves desktop sessions via `spawn-host`.
    async fn start_prelogin_inner(
        opts: Opts,
        pre: Prelogin,
        spawner: Option<SharedHostSpawner>,
    ) -> Result<Service> {
        let log = Log::file(&opts.log_dir, LOG_FILE);
        // On unix this instance is root (macOS system mode) reading the owner's data root: a
        // symlinked root or `local/` makes it unreadable, like any other read failure below, so
        // the start fails and the daemon runs no prelogin (design §5.6).
        #[cfg(unix)]
        if let Err(e) = prelogin::check_no_symlinks(&opts.home) {
            log.event(Lvl::Warn, "data_root_unreadable", json!({"err": format!("{e:#}")}));
            return Err(e);
        }
        let raw_cfg = Config::load_readonly(&opts.home)?;
        let cfg = prelogin::allowed_config(&raw_cfg);
        let port = cfg.port.unwrap_or(DEFAULT_PORT);
        let identity = Arc::new(prelogin::load_identity(&opts.home)?);
        // unix: a password login admits the device for this process only; nothing is written to
        // the owner's data root, and a symlinked `paired.json` is not followed.
        #[cfg(unix)]
        let paired = {
            let (paired, why) = rapp_conn::Paired::load_readonly(&opts.home);
            if let Some(err) = why {
                log.event(Lvl::Warn, "paired_error", json!({"err": err}));
            }
            paired
        };
        #[cfg(not(unix))]
        let paired = rapp_conn::Paired::load(&opts.home).unwrap_or_else(|e| {
            log.event(Lvl::Warn, "paired_error", json!({"err": format!("{e:#}")}));
            rapp_conn::Paired::empty(&opts.home)
        });
        // Read without following links and never saved: prelogin serves none of the requests
        // that change them.
        let (shares, _) = shares::Shares::load_readonly(&opts.home);
        let (labels, _) = labels::Labels::load_readonly(&opts.home);
        let (maps, _) = maps::Maps::load_readonly(&opts.home, opts.map_ports.0, opts.map_ports.1);
        #[cfg(feature = "full")]
        let (sinks, _) = sink::Sinks::load_readonly(&opts.home);

        let server = device_server_config(&identity, &[ALPN_DEVICE, ALPN_PEER])?;
        #[cfg(not(target_os = "macos"))]
        let endpoint = quinn::Endpoint::server(server, ([0, 0, 0, 0], port).into())
            .with_context(|| format!("bind udp port {port}"))?;
        // macOS: moves up as the owner's service does (multi-account design §3.2), its last port
        // read without following links and `ports.json` never written.
        #[cfg(target_os = "macos")]
        let endpoint = ports::bind_udp(&server, port, ports::read_nofollow(&opts.home).map(|p| p.0)).await?;
        #[cfg(target_os = "macos")]
        let shifted = ports::shift_of((port, 0), (endpoint.local_addr()?.port(), 0));
        #[cfg(not(target_os = "macos"))]
        let shifted = 0;
        let port = endpoint.local_addr()?.port();
        let client_ep = rapp_net::quic::client_endpoint(([0, 0, 0, 0], 0).into())?;
        let name = cfg.name.clone();
        let own_id = cfg.id.clone().unwrap_or_default();

        #[cfg(windows)]
        let effective_spawner = spawner.or_else(|| Some(Arc::new(prelogin::SvcHostSpawner)));
        #[cfg(not(windows))]
        let effective_spawner = spawner;

        #[cfg(feature = "full")]
        let components = components::Components::none(log.clone());
        let sec_ledger = Arc::new(sec::ledger::Ledger::for_prelogin(&opts.home));
        let state = State {
            tries: rapp_conn::Tries::new(),
            conns: crate::conns::Conns::default(),
            #[cfg(feature = "full")]
            gather: gather::Gather::new(opts.home.join("gather")),
            #[cfg(feature = "full")]
            backups: Default::default(),
            #[cfg(feature = "full")]
            docs: Arc::new(docs::Docs::new(&opts.home)),
            home: opts.home,
            // Prelogin ignores `RAPP_BIN_DIR` and config paths (Plan F Task 7).
            bin_dir: None,
            gui: None,
            endpoint: endpoint.clone(),
            relay_endpoint: Mutex::default(),
            port,
            cfg: Mutex::new(cfg),
            sessions: Mutex::default(),
            permissions: Mutex::new(serde_json::Value::Null),
            perms_lost: Mutex::new(false),
            workers: workers::Workers::new(opts.worker_idle),
            changed: tokio::sync::watch::channel(0).0,
            no_lock: no_lock::NoLock::default(),
            #[cfg(feature = "full")]
            awake: awake::Awake::default(),
            cm: Mutex::new(None),
            log: log.clone(),
            log_dir: opts.log_dir,
            #[cfg(feature = "full")]
            runner: opts.runner,
            #[cfg(feature = "full")]
            update: Mutex::default(),
            #[cfg(feature = "full")]
            update_opts: None,
            restart: tokio::sync::watch::channel(false).0,
            #[cfg(feature = "full")]
            applock: opts.applock,
            #[cfg(feature = "full")]
            wipe: tokio::sync::watch::channel(false).0,
            identity: identity.clone(),
            paired,
            relay: Mutex::new(("off", None)),
            relay_settings: tokio::sync::watch::channel(0).0,
            forward_log: forward_log::ForwardLog::new(log.clone(), sec_ledger.clone()),
            sec_ledger,
            shares,
            kvm: Default::default(),
            labels,
            maps,
            numbers: numbers::Numbers::new(),
            #[cfg(feature = "full")]
            sinks,
            #[cfg(feature = "full")]
            outbox: outbox::Outbox::new(),
            #[cfg(feature = "full")]
            companions: companion::Companions::new(),
            own: own::Own::new(false),
            probed: probe::Probed::default(),
            forwards: forward::Forwards::new(),
            forward_priority: opts.forward_priority,
            channels: opts.channels,
            pacer: pace::Pacer::new(opts.pacing),
            own_name: own_name::OwnName::new(&name, None),
            outbound: rapp_conn::dial::Outbound::new(client_ep, identity.clone(), name).with_id(own_id).with_rebind(),
            pipe_guard: Default::default(),
            hosts_probe: Default::default(),
            activity: Default::default(),
            #[cfg(feature = "full")]
            views: Default::default(),
            #[cfg(feature = "full")]
            push: Default::default(),
            #[cfg(feature = "full")]
            load: None,
            #[cfg(feature = "full")]
            ai_usage: None,
            #[cfg(feature = "full")]
            components,
            resident: opts.resident.or(Some(Resident::System)),
            prelogin: true,
            prelogin_mode: Some(pre),
            prelogin_spawner: effective_spawner,
            system_checks: Default::default(),
            #[cfg(feature = "full")]
            res: Default::default(),
            #[cfg(feature = "full")]
            previews: Default::default(),
            #[cfg(feature = "full")]
            auth: Default::default(),
            screen: None,
            #[cfg(feature = "full")]
            host_now: Mutex::default(),
            #[cfg(feature = "full")]
            host_down: Default::default(),
            #[cfg(feature = "full")]
            host_ctl: crate::host::Ctl::default(),
            #[cfg(feature = "full")]
            host_tries: Default::default(),
            #[cfg(feature = "full")]
            host_queue: Default::default(),
            #[cfg(feature = "full")]
            maze_view: Default::default(),
            #[cfg(feature = "full")]
            metric_now: Default::default(),
            #[cfg(feature = "full")]
            rt_home: Mutex::new(None),
            #[cfg(feature = "full")]
            voice: Default::default(),
            #[cfg(feature = "full")]
            chat_board: Default::default(),
            started_at: crate::state::unix_now(),
        };
        let id = state.cfg.lock().unwrap().id.clone();
        let version = env!("CARGO_PKG_VERSION");
        state.log.event(
            Lvl::Info,
            "service_start",
            json!({"version": version, "id": id, "port": port, "prelogin": true, "occupied": pre.occupied}),
        );
        let checked = if pre.occupied {
            Prelogin::occupied_permissions()
        } else {
            workers::check(&state, false)
                .await
                // "platform":"windows" is the "fixed-reason host" tag, also used by macOS prelogin.
                .unwrap_or_else(|| json!({"screen_recording": false, "accessibility": true, "platform": "windows", "applications": false}))
        };
        state.set_permissions(checked);
        let state = Arc::new(state);
        let mut tasks = vec![
            tokio::spawn(peer::accept_loop(state.clone(), endpoint)),
            relay_link::spawn(state.clone(), opts.advertise_lan),
        ];
        tasks.extend(public_watch::spawn(state.clone(), public_watch::EVERY));
        Ok(Service { port, ipc_port: 0, shifted, state, tasks, stopped: Default::default() })
    }

    /// What 「实时文档」 is looking at (tests).
    #[doc(hidden)]
    #[cfg(feature = "full")]
    /// How long a smaller center service must be known before this device switches to it (`sink::SWITCH_AFTER` in the
    /// real service); only the testkit sets less.
    pub fn set_sink_switch_after(&self, after: Duration) {
        self.state.sinks.set_switch_after(after);
    }

    #[cfg(feature = "full")]
    pub fn docs(&self) -> &docs::Docs {
        &self.state.docs
    }

    /// Resolves once a new version has been put in place and this service should exit.
    /// Completes once the IPC `wipe` was asked for.
    #[cfg(feature = "full")]
    pub fn wipe_wanted(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut rx = self.state.wipe.subscribe();
        async move {
            if rx.wait_for(|r| *r).await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    /// The places a wipe works on (`Opts::applock`).
    #[cfg(feature = "full")]
    pub fn applock_places(&self) -> Option<rapp_applock::wipe::Places> {
        self.state.applock.clone()
    }

    pub fn restart_wanted(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let mut rx = self.state.restart.subscribe();
        async move {
            if rx.wait_for(|r| *r).await.is_err() {
                std::future::pending::<()>().await;
            }
        }
    }

    /// Ends open sessions in the log first, so a stop (SIGTERM, ^C) leaves no session unclosed.
    pub fn stop(&self) {
        if self.stopped.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        for (sid, s) in self.state.end_all() {
            let mut f = s.peer.session_fields(&s.app, s.side, sid);
            (f["secs"], f["reason"]) = (json!(now.saturating_sub(s.since)), json!("service stopped"));
            self.state.log.event(Lvl::Info, "session_end", f);
        }
        self.state.forward_log.flush();
        self.state.sec_ledger.flush();
        self.state.log.event(Lvl::Info, "service_stop", json!({}));
        self.state.log.flush();
        self.state.no_lock.stop();
        #[cfg(feature = "full")]
        self.state.awake.stop();
        #[cfg(feature = "full")]
        self.state.components.stop_all();
        self.state.notify();
        for t in &self.tasks {
            t.abort();
        }
        #[cfg(feature = "full")]
        self.state.companions.stop_all();
        // Its own state service is gone with it (in memory only: the tell loop is stopped).
        #[cfg(feature = "full")]
        crate::sink::set_local(&self.state, None);
        self.state.maps.stop();
        self.state.own.stop();
        self.state.outbound.close();
        self.state.endpoint.close(0u32.into(), b"service stopped");
        if let Some(ep) = self.state.relay_endpoint.lock().unwrap().take() {
            ep.close(0u32.into(), b"service stopped");
        }
        self.state.workers.close_all();
        if let Some(screen) = &self.state.screen {
            screen.stop();
        }
    }
}

/// Writes the `forward_sum` lines every `every`, then ends the leases that are over (`sharing::sweep`).
fn spawn_forward_sums(state: Arc<State>, every: Duration) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(every);
        tick.tick().await;
        loop {
            tick.tick().await;
            state.forward_log.flush();
            sharing::sweep(&state).await;
        }
    })
}

/// Truncates `path` once it is bigger than `max` (launchd keeps appending to the same file).
fn empty_if_over(path: &std::path::Path, max: u64) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > max) {
        let _ = std::fs::OpenOptions::new().write(true).open(path).and_then(|f| f.set_len(0));
    }
}

/// launchd creates its log 0644; it can hold panic text, so keep it owner-only.
fn make_private(path: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path.exists() {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_update_opts_always_uses_user_writable_cache_dir() {
        let expected = supervise::update_cache_dir_from(&|k: &str| std::env::var_os(k).map(PathBuf::from), false);
        let sys = UpdateOpts::windows(PathBuf::from("app-0.15.102"), true, true);
        let usr = UpdateOpts::windows(PathBuf::from("app-0.15.102"), true, false);
        assert_eq!(sys.cache_dir, expected);
        assert_eq!(usr.cache_dir, expected);
        assert!(sys.switcher.is_some());
    }
}
