//! `rapp-service` — run by hand or by launchd/systemd with no arguments. Data root: `$RAPP_HOME`,
//! the `data-root` pointer file, or `~/rapp`.
//! Env: `RAPP_BIN_DIR` (where rapp-host lives), `RAPP_GUI` (the `rapp` GUI for `--cm`),
//! `RAPP_LOG_DIR` (where `service.log` goes; see `rapp_net::log::log_dir`),
//! `RAPP_DAEMON_SOCK` (macOS: `rapp-daemon`'s socket, tests only).
//! System mode (Windows `rapp-svc`, macOS `rapp-daemon`): `--resident <system|user>`, `--prelogin`
//! (desktop-only instance before login), `--occupied` (another user is at the screen).
//! Windows only: `--supervised` (started by `rapp-svc`): stdin is the supervisor's pipe; its end stops the service.
//! macOS: `--resident system` without `--prelogin` says `hello` to `rapp-daemon` first, so the
//! prelogin instance is stopped before this one goes online (design §5.3).

use rapp_service::{autolock, Opts, Service, WORKER_IDLE};
#[cfg(feature = "full")]
use rapp_service::{LoadOpts, SystemRunner, UpdateOpts};
#[cfg(any(feature = "full", target_os = "macos"))]
use std::sync::Arc;

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod instance;

#[tokio::main]
async fn main() {
    // `args_os` + lossy: a non-UTF-8 argument is a usage error (exit 2), as before, not a panic.
    let argv: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // The headless updater starts a new version this way before switching to it (headless design §5).
    if argv == ["--version"] {
        println!("rapp-service {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let args = match rapp_service::supervise::parse_args(&argv, cfg!(windows)) {
        Ok(args) => args,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    // Only `rapp-svc` (Windows) and `rapp-daemon` (macOS) can start hosts on the login screen.
    #[cfg(not(any(target_os = "macos", windows)))]
    if args.prelogin {
        eprintln!("rapp-service: prelogin is macOS/Windows only");
        std::process::exit(2);
    }
    // Claim ownership before migration, identity/token writes, or worker startup.
    // Keep it until process exit, including service shutdown and child cleanup.
    #[cfg(target_os = "linux")]
    let _instance = match instance::acquire() {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            eprintln!("rapp-service: already running for this user");
            return;
        }
        Err(e) => {
            eprintln!("rapp-service: single-instance guard: {e}");
            std::process::exit(1);
        }
    };
    // macOS: per data root (`instance::acquire`), so the root is resolved first; nothing is written yet.
    #[cfg(target_os = "macos")]
    let _instance = match instance::acquire(args.prelogin, &rapp_net::config::home()) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            eprintln!("rapp-service: already running for this user");
            return;
        }
        Err(e) => {
            eprintln!("rapp-service: single-instance guard: {e}");
            std::process::exit(1);
        }
    };
    #[cfg(windows)]
    let _instance = match instance::acquire(args.prelogin) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            eprintln!("rapp-service: already running for this user");
            return;
        }
        Err(e) => {
            eprintln!("rapp-service: single-instance guard: {e}");
            std::process::exit(1);
        }
    };
    let root = rapp_net::config::home();
    // Prelogin only reads the owner's data root: it never wipes, and only looks at the public marker (to let nobody in).
    // The Windows prelogin has the owner's `APPDATA`; the macOS daemon names the owner's dir in `RAPP_MARKER_DIR`.
    let marker_dir = std::env::var_os("RAPP_MARKER_DIR")
        .filter(|v| !v.is_empty() && args.prelogin)
        .map_or_else(rapp_net::config::platform_config_dir, Into::into);
    #[cfg(feature = "full")]
    let applock = rapp_applock::wipe::Places {
        data_root: root.clone(),
        marker_dir,
        log_dir: rapp_net::log::log_dir(),
        legacy_dir: rapp_net::config::legacy_dir(),
    };
    #[cfg(feature = "full")]
    let (marker_dir, legacy_dir) = (&applock.marker_dir, &applock.legacy_dir);
    #[cfg(not(feature = "full"))]
    let (marker_dir, legacy_dir) = (&marker_dir, &rapp_net::config::legacy_dir());
    if !args.prelogin {
        // A wipe that was cut short is finished before anything reads or migrates data.
        if let Err(e) = rapp_service::startup_prelude(marker_dir, &root, legacy_dir) {
            eprintln!("rapp-service: {e:#}");
            std::process::exit(1);
        }
    }
    let home = rapp_net::config::local(&root);
    #[cfg(all(unix, feature = "full"))]
    let update = if args.prelogin { None } else { update_opts(&home, args.resident) };
    let data_root = if args.prelogin { None } else { Some(root) };
    let opts = Opts {
        home,
        bin_dir: if args.prelogin { None } else { rapp_net::bins::bin_dir_from_env() },
        gui: if args.prelogin { None } else { std::env::var_os("RAPP_GUI").map(Into::into) },
        worker_idle: WORKER_IDLE,
        lock_grace: autolock::GRACE,
        log_dir: rapp_net::log::log_dir(),
        #[cfg(feature = "full")]
        runner: Arc::new(SystemRunner),
        // Only a service running from a `.app` updates itself.
        data_root,
        advertise_lan: None,
        forward_sum_every: rapp_service::forward_log::SUM_EVERY,
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: rapp_service::MAP_PORTS,
        own_ports: !args.prelogin,
        #[cfg(feature = "full")]
        load: if args.prelogin { None } else { Some(LoadOpts::system()) },
        #[cfg(feature = "full")]
        ai_usage: if args.prelogin { None } else { Some(rapp_service::AiUsageOpts::system()) },
        #[cfg(feature = "full")]
        host: if args.prelogin { None } else { Some(rapp_service::HostOpts::system()) },
        resident: args.resident,
        prelogin: args.prelogin,
        #[cfg(feature = "full")]
        applock: Some(applock),
        // The prelogin instance never updates itself: on macOS `rapp-daemon` does (Task 6).
        #[cfg(all(unix, feature = "full"))]
        update,
        #[cfg(all(windows, feature = "full"))]
        update: if args.prelogin {
            None
        } else {
            std::env::current_exe().ok().and_then(|e| {
                let dir = e.parent()?;
                let name = dir.file_name()?.to_str()?;
                if name.starts_with("app-") {
                    let system_mode = args.resident == Some(rapp_service::Resident::System);
                    Some(UpdateOpts::windows(dir.to_path_buf(), args.supervised, system_mode))
                } else {
                    None
                }
            })
        },
    };
    // Bound for the whole run: while it is open, `rapp-daemon` counts the owner online.
    #[cfg(target_os = "macos")]
    let _hello = if args.resident == Some(rapp_service::Resident::System) && !args.prelogin {
        say_hello().await
    } else {
        None
    };
    // macOS: hosts on the login window come through `rapp-daemon`; Windows defaults to `rapp-svc`.
    #[cfg(target_os = "macos")]
    let spawner: Option<rapp_service::SharedHostSpawner> =
        Some(Arc::new(rapp_service::prelogin::DaemonHostSpawner::new()));
    #[cfg(not(target_os = "macos"))]
    let spawner: Option<rapp_service::SharedHostSpawner> = None;
    let start_res = if args.prelogin {
        Service::start_prelogin(opts, rapp_service::Prelogin { occupied: args.occupied }, spawner).await
    } else {
        start(opts).await
    };
    match start_res {
        Ok(svc) => {
            // Ports and id are in service.log (`service_start`).
            #[cfg(feature = "full")]
            let restart = tokio::select! {
                _ = stopped(args.supervised) => false,
                _ = svc.restart_wanted() => true,
                _ = svc.wipe_wanted() => wipe_and_exit(&svc).await,
            };
            // The JetKVM build neither updates nor wipes itself (rapp-edge design §3.1).
            #[cfg(not(feature = "full"))]
            let restart = {
                stopped(args.supervised).await;
                false
            };
            svc.stop();
            if restart {
                // A new version is in place: exit 0 and launchd's KeepAlive starts it.
                std::process::exit(0);
            }
        }
        Err(e) => {
            eprintln!("rapp-service: {e:#}");
            std::process::exit(1);
        }
    }
}

/// The IPC `wipe` (its reply has been sent): stop, delete, and exit [`rapp_service::WIPED_EXIT`] so that the supervisor
/// (launchd, systemd, the Windows service) starts a fresh device. Exit 1 when something would not go: the marker stays
/// and the next start finishes it.
#[cfg(feature = "full")]
async fn wipe_and_exit(svc: &Service) -> ! {
    svc.stop();
    let Some(places) = svc.applock_places() else { std::process::exit(1) };
    let left = tokio::task::spawn_blocking(move || rapp_applock::wipe::run(&places)).await.unwrap_or_else(|e| vec![e.to_string()]);
    for l in &left {
        eprintln!("rapp-service: 清除没删掉 {l}");
    }
    std::process::exit(if left.is_empty() { rapp_service::WIPED_EXIT } else { 1 });
}

/// Only a service running from a `.app` (macOS) or, in the headless Linux package, from `<root>/<version>/` with a
/// `<root>/current` link updates itself.
#[cfg(all(unix, feature = "full"))]
fn update_opts(home: &std::path::Path, resident: Option<rapp_service::Resident>) -> Option<UpdateOpts> {
    update_opts_for(&std::env::current_exe().ok()?, home, resident)
}

/// [`update_opts`] for the program at `exe` (its resolved path).
#[cfg(all(unix, feature = "full"))]
fn update_opts_for(exe: &std::path::Path, home: &std::path::Path, resident: Option<rapp_service::Resident>) -> Option<UpdateOpts> {
    #[cfg(all(target_os = "linux", feature = "headless"))]
    if let Some(root) = rapp_update::headless::root_of(exe) {
        return Some(UpdateOpts::linux_headless(root, exe.parent()?.to_path_buf(), home.to_path_buf()));
    }
    let _ = home;
    rapp_update::bundle_of(exe).map(|b| UpdateOpts::system(b, resident))
}

#[cfg(all(test, unix, feature = "full"))]
mod tests {
    use super::update_opts_for;

    /// Headless design, anti-goal: only the headless package's service (built with `headless`, on Linux) updates itself
    /// from `/opt/rapp/<version>/`; Omarchy's service (no feature, `/usr/lib/rapp/` or a portable dir) stays off, and
    /// the Mac app still updates from its `.app`.
    #[test]
    fn who_updates_itself() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let root = t.path().join("opt");
        std::fs::create_dir_all(root.join("0.15.242")).unwrap();
        std::os::unix::fs::symlink("0.15.242", root.join("current")).unwrap();
        let headless = update_opts_for(&root.join("0.15.242/rapp-service"), &home, None);
        let switcher = headless.as_ref().and_then(|o| o.switcher.as_ref()).map(|s| (s.name(), s.feed().1, s.restarts_itself()));
        if cfg!(all(target_os = "linux", feature = "headless")) {
            assert_eq!(switcher, Some(("rapp-service", "linux-arm64-headless", true)));
            assert_eq!(headless.unwrap().bundle, root.join("0.15.242"));
        } else {
            assert!(headless.is_none(), "no headless updater without the feature on Linux");
        }
        for omarchy in ["/usr/lib/rapp/rapp-service", "/home/u/rapp-0.15.242-omarchy-x86_64/rapp-service"] {
            assert!(update_opts_for(std::path::Path::new(omarchy), &home, None).is_none(), "{omarchy}");
        }
        let mac = update_opts_for(std::path::Path::new("/Applications/rapp.app/Contents/MacOS/rapp-service"), &home, None);
        assert_eq!(mac.map(|o| o.bundle), Some(std::path::PathBuf::from("/Applications/rapp.app")));
    }
}

/// The owner's service on macOS follows the Mac's screen (the owner file decides whether it is the owner's).
#[cfg(target_os = "macos")]
async fn start(opts: Opts) -> anyhow::Result<Service> {
    Service::start_with_screen(opts, rapp_service::ScreenOpts::system()).await
}

#[cfg(not(target_os = "macos"))]
async fn start(opts: Opts) -> anyhow::Result<Service> {
    Service::start(opts).await
}

/// Reports to `rapp-daemon` before going online (design §5.3). Never blocks the owner's own
/// service: no daemon (user install, old install) or a refusal only gets a line on stderr; the
/// daemon still keeps prelogin off while the owner has a login session.
#[cfg(target_os = "macos")]
async fn say_hello() -> Option<rapp_service::daemon_link::HelloLink> {
    use rapp_service::daemon_link::{hello, HelloOutcome, HELLO_REPLY_WAIT};
    use rapp_svc_macos::paths::{sock_path, HELLO_CONNECT_TIMEOUT};
    match hello(&sock_path(), HELLO_CONNECT_TIMEOUT, HELLO_REPLY_WAIT).await {
        HelloOutcome::Ready(link) => Some(link),
        HelloOutcome::Absent => {
            eprintln!("rapp-service: no rapp-daemon to report to; starting on our own");
            None
        }
        HelloOutcome::Refused(why) => {
            eprintln!("rapp-service: rapp-daemon refused hello: {why}; starting anyway");
            None
        }
    }
}

/// ^C, or SIGTERM (launchd/systemd stopping the service).
/// Windows: ^C, or — only when `supervised` — the end of stdin (`rapp-svc` went away). Without
/// the flag stdin is never read: a service started by hand may have a closed stdin (Review Focus 5).
async fn stopped(supervised: bool) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    #[cfg(windows)]
    if supervised {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = rapp_service::supervise::closed(tokio::io::stdin()) => {}
        }
        return;
    }
    let _ = supervised;
    let _ = tokio::signal::ctrl_c().await;
}
