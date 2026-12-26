//! Windows updater integration tests through `UpdateOpts::switcher` (Plan G Task 6).
//! Uses a fake `Switcher` and `FakeRunner` so every scenario runs on macOS, Linux, and Windows.

mod common;

use common::*;
use rapp_service::{Procs, Runner, Service, SvcUpdate, Switcher, UpdateOpts};
use rapp_update::fake::{arg_after, FakeRunner};
use rapp_update::runner::{curl, Out};
use rapp_update::{Marker, MANIFEST_URLS, WINDOWS_URL};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

struct FakeSwitcherState {
    version: String,
    previous: Option<String>,
    update_url: Option<String>,
    update: Option<(String, &'static str, u8, Option<String>, bool)>,
    /// Sequence of updates yielded on consecutive `status()` calls after `fetch()`.
    poll_script: Vec<(String, &'static str, u8, Option<String>, bool)>,
    idle: Duration,
    procs: Procs,
    fetched: Vec<String>,
    applied: Vec<(String, bool)>,
    rollbacks: usize,
    reopened: usize,
}

struct FakeSwitcher {
    st: Mutex<FakeSwitcherState>,
}

impl FakeSwitcher {
    fn new(version: &str) -> Arc<Self> {
        Arc::new(Self {
            st: Mutex::new(FakeSwitcherState {
                version: version.into(),
                previous: None,
                update_url: None,
                update: None,
                poll_script: Vec::new(),
                idle: Duration::from_secs(3600),
                procs: Procs {
                    blocking: false,
                    gui: false,
                    stray: false,
                },
                fetched: Vec::new(),
                applied: Vec::new(),
                rollbacks: 0,
                reopened: 0,
            }),
        })
    }
}

impl Switcher for FakeSwitcher {
    fn status(&self) -> Option<SvcUpdate> {
        let mut g = self.st.lock().unwrap();
        if !g.poll_script.is_empty() {
            g.update = Some(g.poll_script.remove(0));
        }
        Some(SvcUpdate {
            update: g.update.clone(),
            previous: g.previous.clone(),
            update_url: g.update_url.clone(),
            version: g.version.clone(),
        })
    }

    fn fetch(&self, version: &str) -> Result<(), String> {
        let mut g = self.st.lock().unwrap();
        g.fetched.push(version.to_string());
        if g.poll_script.is_empty() && g.update.is_none() {
            g.update = Some((version.to_string(), "ready", 100, None, false));
        }
        Ok(())
    }

    fn apply(&self, version: &str, confirm: bool) -> Result<(), String> {
        let mut g = self.st.lock().unwrap();
        g.applied.push((version.to_string(), confirm));
        Ok(())
    }

    fn rollback(&self) -> Result<(), String> {
        let mut g = self.st.lock().unwrap();
        g.rollbacks += 1;
        Ok(())
    }

    fn idle(&self) -> Option<Duration> {
        Some(self.st.lock().unwrap().idle)
    }

    fn procs(&self, _install: &Path) -> Option<Procs> {
        Some(self.st.lock().unwrap().procs.clone())
    }

    fn reopen_gui(&self, _version_dir: &Path) {
        self.st.lock().unwrap().reopened += 1;
    }
}

fn manifest_json(version: &str) -> String {
    json!({
        "version": version,
        "notes": "Windows 新版",
        "assets": {
            "windows-x64": {
                "url": format!("https://github.com/wizlijun/rapp/releases/download/v{version}/rapp-{version}-windows-x64.zip"),
                "sha256": SHA,
                "size": 1024,
            }
        }
    })
    .to_string()
}

struct WinEnv {
    _tmp: TempDir,
    home: PathBuf,
    bins: TempDir,
    version_dir: PathBuf,
    cache: PathBuf,
    runner: Arc<FakeRunner>,
    switcher: Arc<FakeSwitcher>,
    quiet: Duration,
    svc: Option<Service>,
    /// How far the servers' `Date` is ahead of this computer's clock, in seconds; None: curl writes no headers (sf-clock).
    server_ahead: Arc<Mutex<Option<i64>>>,
}

impl WinEnv {
    fn new(current: &str, latest: &str, switcher: Arc<FakeSwitcher>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        service_json(&home);
        let version_dir = tmp.path().join("install").join(format!("app-{current}"));
        std::fs::create_dir_all(&version_dir).unwrap();
        let cache = tmp.path().join("cache");

        let m_body = manifest_json(latest);
        let server_ahead: Arc<Mutex<Option<i64>>> = Arc::default();
        let ahead = server_ahead.clone();
        let runner = Arc::new(FakeRunner::new().on(&curl(), move |a| {
            if let (Some(s), Some(head)) = (*ahead.lock().unwrap(), arg_after(a, "-D")) {
                let date = rapp_update::clock::format_http_date((rapp_update::now_secs() as i64 + s) as u64);
                std::fs::write(head, format!("HTTP/1.1 200 OK\r\nDate: {date}\r\n\r\n")).unwrap();
            }
            let out = arg_after(a, "-o").unwrap();
            std::fs::write(out, &m_body).unwrap();
            Out::ok("")
        }));

        Self {
            _tmp: tmp,
            home,
            bins: bins(),
            version_dir,
            cache,
            runner,
            switcher,
            quiet: Duration::ZERO,
            svc: None,
            server_ahead,
        }
    }

    async fn start(&mut self) {
        let opts = UpdateOpts {
            bundle: self.version_dir.clone(),
            launchd: true,
            cache_dir: self.cache.clone(),
            first_check: Duration::from_millis(30),
            tick: Duration::from_millis(50),
            idle_poll: Duration::from_millis(40),
            healthy_after: Duration::from_millis(200),
            gui_wait: Duration::from_millis(200),
            install_level: None,
            quiet: self.quiet,
            auto_backoff: Duration::ZERO,
            switcher: Some(self.switcher.clone()),
        };
        let runner: Arc<dyn Runner> = self.runner.clone();
        self.svc = Some(start_service_with(&self.home, self.bins.path(), runner, Some(opts)).await);
    }

    async fn call(&self, cmd: Value) -> Value {
        ipc_once(self.svc.as_ref().unwrap(), &self.home, cmd).await
    }

    async fn update(&self) -> Value {
        self.call(json!({"cmd": "status"})).await["update"].clone()
    }

    async fn wait_state(&self, want: &str) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let u = self.update().await;
            if u["state"] == want {
                return u;
            }
            assert!(tokio::time::Instant::now() < deadline, "never reached {want}: {u}");
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
}

#[tokio::test]
async fn windows_download_goes_through_fetch_and_polls_progress() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().poll_script = vec![
        ("0.16.0".into(), "fetching", 35, None, false),
        ("0.16.0".into(), "fetching", 80, None, false),
        ("0.16.0".into(), "ready", 100, None, false),
    ];
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    // Disable auto_update so we can observe `ready` cleanly.
    let cfg_path = env.home.join("service.json");
    let mut cfg: Value = serde_json::from_slice(&std::fs::read(&cfg_path).unwrap()).unwrap();
    cfg["auto_update"] = json!(false);
    rapp_net::config::write_json(&cfg_path, &cfg).unwrap();

    env.start().await;
    let u = env.wait_state("ready").await;
    assert_eq!(u["latest"], "0.16.0");
    assert_eq!(u["needs_admin"], false);
    assert_eq!(u["needs_reinstall"], false);
    assert_eq!(sw.st.lock().unwrap().fetched, vec!["0.16.0"]);
}

#[tokio::test]
async fn windows_auto_install_waits_for_the_idle_rule_then_applies() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().idle = Duration::from_secs(5); // active user!
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    env.quiet = Duration::from_secs(600);
    env.start().await;

    env.wait_state("ready").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(sw.st.lock().unwrap().applied.is_empty(), "must wait while user is active");

    // User becomes idle -> automatic install calls switcher.apply("0.16.0", false).
    sw.st.lock().unwrap().idle = Duration::from_secs(900);
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if !sw.st.lock().unwrap().applied.is_empty() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "auto apply never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(sw.st.lock().unwrap().applied, vec![("0.16.0".into(), false)]);
}

/// sf-clock (东家 12-26): the server's `Date` says this computer's clock is 7 hours slow. Windows' signature check says
/// nothing of the clock, so the `Date` alone holds the version: not applied, and the status says why and how far. Once
/// the clock is right it goes in by itself.
#[tokio::test]
async fn a_clock_hours_off_holds_the_install_until_it_is_right() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().idle = Duration::from_secs(900);
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    *env.server_ahead.lock().unwrap() = Some(7 * 3600 + 60);
    env.start().await;
    let u = env.wait_state("failed").await;
    assert_eq!(u["error_codes"][0]["code"], "upd_clock_wrong", "{u}");
    assert_eq!(u["error_codes"][0]["args"]["dir"], "slow", "{u}");
    assert_eq!((&u["clock_wrong"], &u["needs_confirm"]), (&json!(true), &json!(false)), "{u}");
    assert!(u["clock_skew_s"].as_i64().is_some_and(|s| s <= -7 * 3600), "{u}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(sw.st.lock().unwrap().applied.is_empty(), "held for the clock");
    // The clock is set right.
    *env.server_ahead.lock().unwrap() = Some(1);
    let deadline = tokio::time::Instant::now() + WAIT;
    while sw.st.lock().unwrap().applied.is_empty() {
        assert!(tokio::time::Instant::now() < deadline, "never went in: {}", env.update().await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(sw.st.lock().unwrap().applied, vec![("0.16.0".into(), false)]);
}

/// sf-clock: five minutes off is not a wrong clock: it goes in as usual.
#[tokio::test]
async fn five_minutes_off_still_installs() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().idle = Duration::from_secs(900);
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    *env.server_ahead.lock().unwrap() = Some(300);
    env.start().await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while sw.st.lock().unwrap().applied.is_empty() {
        assert!(tokio::time::Instant::now() < deadline, "never went in: {}", env.update().await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(env.update().await.get("clock_wrong").is_none());
}

#[tokio::test]
async fn manual_install_ignores_remote_sessions() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().idle = Duration::from_secs(1);
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    env.quiet = Duration::from_secs(600);
    let cfg_path = env.home.join("service.json");
    let mut cfg: Value = serde_json::from_slice(&std::fs::read(&cfg_path).unwrap()).unwrap();
    cfg["auto_update"] = json!(false);
    rapp_net::config::write_json(&cfg_path, &cfg).unwrap();

    env.start().await;
    env.wait_state("ready").await;

    // Report an open remote window so auto-install would be blocked; manual apply must still proceed.
    assert_eq!(env.call(json!({"cmd": "gui_windows", "count": 2})).await["ok"], true);
    assert_eq!(env.call(json!({"cmd": "update_apply", "by": "cli"})).await["ok"], true);

    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if !sw.st.lock().unwrap().applied.is_empty() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "manual apply never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(sw.st.lock().unwrap().applied, vec![("0.16.0".into(), false)]);
}

#[tokio::test]
async fn failed_take_over_is_shown_and_not_retried_automatically() {
    let sw = FakeSwitcher::new("0.15.0");
    sw.st.lock().unwrap().update = Some((
        "0.16.0".into(),
        "failed",
        0,
        Some("新版本没能启动，已回到上一版".into()),
        false,
    ));
    let mut env = WinEnv::new("0.15.0", "0.16.0", sw.clone());
    // Write a marker saying we tried to upgrade to 0.16.0, but came back on 0.15.0.
    rapp_update::write_marker(
        &env.home,
        &Marker {
            from: "0.15.0".into(),
            to: "0.16.0".into(),
            at: 100,
            gui_was_open: false,
            mode: "auto".into(),
            perms_before: json!({}),
            by: "auto".into(),
        },
    )
    .unwrap();

    env.start().await;
    let u = env.update().await;
    assert_eq!(u["state"], "failed");
    assert_eq!(u["error"], "新版本没能启动，已回到上一版");

    // Even after waiting, auto-install must NOT retry 0.16.0 automatically.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(sw.st.lock().unwrap().applied.is_empty());
}

#[tokio::test]
async fn rollback_offered_only_with_previous() {
    let sw = FakeSwitcher::new("0.16.0");
    let mut env = WinEnv::new("0.16.0", "0.16.0", sw.clone());
    env.start().await;

    assert_eq!(env.update().await["can_rollback"], false);
    assert_eq!(env.call(json!({"cmd": "update_rollback"})).await["code"], "no_previous");

    sw.st.lock().unwrap().previous = Some("0.15.0".into());
    assert_eq!(env.update().await["can_rollback"], true);
    assert_eq!(env.call(json!({"cmd": "update_rollback"})).await["ok"], true);

    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if sw.st.lock().unwrap().rollbacks > 0 {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "rollback never called");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(sw.st.lock().unwrap().rollbacks, 1);
}

#[tokio::test]
async fn config_update_url_is_ignored_with_a_switcher() {
    let sw = FakeSwitcher::new("0.15.0");
    let mut env = WinEnv::new("0.15.0", "0.15.0", sw.clone());
    // Put a rogue update_url in service.json: must be completely ignored on Windows!
    let cfg_path = env.home.join("service.json");
    let mut cfg: Value = serde_json::from_slice(&std::fs::read(&cfg_path).unwrap()).unwrap();
    cfg["update_url"] = json!("https://attacker.invalid/latest.json");
    rapp_net::config::write_json(&cfg_path, &cfg).unwrap();

    env.start().await;
    env.wait_state("up_to_date").await;

    let curl_bin = curl();
    let calls: Vec<Vec<String>> = env
        .runner
        .calls()
        .into_iter()
        .filter(|(p, _)| p == &curl_bin)
        .map(|(_, a)| a)
        .collect();
    assert!(!calls.is_empty());
    // The usual feed is asked at the website first, then GitHub (reliability step 1 §5.3), the same order as on a
    // Mac. Off Windows `WINDOWS_URL` is not this build's default feed, so it is asked alone.
    let want: Vec<&str> = if cfg!(windows) { MANIFEST_URLS.to_vec() } else { vec![WINDOWS_URL] };
    assert_eq!(want.last(), Some(&WINDOWS_URL), "GitHub is asked last");
    let fetched: Vec<&str> = calls.iter().map(|a| a.last().unwrap().as_str()).collect();
    assert_eq!(fetched[0], want[0], "{fetched:?}");
    for url in &fetched {
        assert!(want.contains(url), "{url} is not one of {want:?}");
        assert!(!url.contains("attacker.invalid"));
    }

    // Now set the registry override reported by `rapp-svc` -> THAT one IS used.
    sw.st.lock().unwrap().update_url = Some("https://mirror.example/win/latest.json".into());
    assert_eq!(env.call(json!({"cmd": "update_check"})).await["ok"], true);
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let calls: Vec<String> = env
            .runner
            .calls()
            .into_iter()
            .filter(|(p, _)| p == &curl_bin)
            .filter_map(|(_, a)| a.last().cloned())
            .collect();
        if calls.iter().any(|u| u == "https://mirror.example/win/latest.json") {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "override url never fetched: {calls:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
