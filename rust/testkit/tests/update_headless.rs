//! The headless Linux package's updater through `UpdateOpts::switcher` (headless design §5): a switcher that has the
//! service restart itself, a version put back automatically, and the kept update proxy. A fake `Switcher` and
//! `FakeRunner`, so it runs on every platform; the real `LinuxSwitcher` is run in scripts/test-linux-headless-update.sh.

mod common;

use common::*;
use rapp_service::{Procs, Runner, Service, SvcUpdate, Switcher, UpdateOpts};
use rapp_update::fake::{arg_after, FakeRunner};
use rapp_update::runner::{curl, Out};
use rapp_update::{Marker, LINUX_ARM64_HEADLESS_PLATFORM};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;

type Phase = (String, &'static str, u8, Option<String>, bool);

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Default)]
struct Seen {
    applied: Vec<String>,
    rollbacks: usize,
}

struct FakeSwitcher {
    version: String,
    restarts: bool,
    put_back: Option<String>,
    previous: Option<String>,
    seen: Mutex<Seen>,
    update: Mutex<Option<Phase>>,
}

impl FakeSwitcher {
    fn new(version: &str, restarts: bool, put_back: Option<&str>) -> Arc<Self> {
        Arc::new(FakeSwitcher {
            version: version.into(),
            restarts,
            put_back: put_back.map(String::from),
            previous: Some("0.15.0".into()),
            seen: Mutex::default(),
            update: Mutex::default(),
        })
    }

    fn applied(&self) -> Vec<String> {
        self.seen.lock().unwrap().applied.clone()
    }
}

impl Switcher for FakeSwitcher {
    fn status(&self) -> Option<SvcUpdate> {
        Some(SvcUpdate {
            update: self.update.lock().unwrap().clone(),
            previous: self.previous.clone(),
            update_url: None,
            version: self.version.clone(),
        })
    }
    fn fetch(&self, version: &str) -> Result<(), String> {
        *self.update.lock().unwrap() = Some((version.into(), "ready", 100, None, false));
        Ok(())
    }
    fn apply(&self, version: &str, _confirm: bool) -> Result<(), String> {
        self.seen.lock().unwrap().applied.push(version.into());
        Ok(())
    }
    fn rollback(&self) -> Result<(), String> {
        self.seen.lock().unwrap().rollbacks += 1;
        Ok(())
    }
    fn feed(&self) -> (&'static str, &'static str) {
        ("https://example.invalid/latest.json", LINUX_ARM64_HEADLESS_PLATFORM)
    }
    fn idle(&self) -> Option<Duration> {
        Some(Duration::MAX)
    }
    fn procs(&self, _install: &Path) -> Option<Procs> {
        Some(Procs { blocking: false, gui: false, stray: false })
    }
    fn restarts_itself(&self) -> bool {
        self.restarts
    }
    fn failed_version(&self) -> Option<String> {
        self.put_back.clone()
    }
}

struct Env {
    _tmp: TempDir,
    home: PathBuf,
    bins: TempDir,
    runner: Arc<FakeRunner>,
    switcher: Arc<FakeSwitcher>,
    svc: Option<Service>,
}

impl Env {
    fn new(latest: &str, switcher: Arc<FakeSwitcher>, cfg: Value) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        service_json(&home);
        let path = home.join("service.json");
        let mut c: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for (k, v) in cfg.as_object().unwrap() {
            c[k] = v.clone();
        }
        rapp_net::config::write_json(&path, &c).unwrap();
        let body = json!({"version": latest, "assets": {
            "macos-arm64": {"url": format!("https://x/rapp-{latest}-macos-arm64.zip"), "sha256": SHA, "size": 1},
            LINUX_ARM64_HEADLESS_PLATFORM: {"url": format!("https://x/rapp-{latest}-linux-arm64-headless.tar.gz"), "sha256": SHA, "size": 2},
        }})
        .to_string();
        let runner = Arc::new(FakeRunner::new().on(&curl(), move |a| {
            std::fs::write(arg_after(a, "-o").unwrap(), &body).unwrap();
            Out::ok("")
        }));
        Env { _tmp: tmp, home, bins: bins(), runner, switcher, svc: None }
    }

    async fn start(&mut self) {
        let opts = UpdateOpts {
            bundle: self.home.join("0.15.1"),
            launchd: true,
            cache_dir: self.home.join("cache"),
            first_check: Duration::from_millis(30),
            tick: Duration::from_secs(3600),
            idle_poll: Duration::from_millis(40),
            healthy_after: Duration::from_millis(200),
            gui_wait: Duration::from_millis(200),
            install_level: None,
            quiet: Duration::ZERO,
            auto_backoff: Duration::ZERO,
            switcher: Some(self.switcher.clone()),
        };
        let runner: Arc<dyn Runner> = self.runner.clone();
        self.svc = Some(start_service_with(&self.home, self.bins.path(), runner, Some(opts)).await);
    }

    fn svc(&self) -> &Service {
        self.svc.as_ref().unwrap()
    }

    async fn call(&self, cmd: Value) -> Value {
        ipc_once(self.svc(), &self.home, cmd).await
    }

    async fn update(&self) -> Value {
        self.call(json!({"cmd": "status"})).await["update"].clone()
    }

    async fn wait_until(&self, what: &str, ok: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !ok(self) {
            assert!(tokio::time::Instant::now() < deadline, "never: {what}");
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    }
}

/// Headless Linux: after the switch the service asks to exit (systemd starts the new version).
#[tokio::test]
async fn a_switcher_that_restarts_itself_gets_the_service_to_exit() {
    let sw = FakeSwitcher::new("0.15.1", true, None);
    let mut env = Env::new("0.15.2", sw.clone(), json!({}));
    env.start().await;
    let restart = env.svc().restart_wanted();
    env.wait_until("auto apply", |e| !e.switcher.applied().is_empty()).await;
    assert_eq!(sw.applied(), ["0.15.2"]);
    tokio::time::timeout(WAIT, restart).await.expect("the service asks to restart");
}

/// Windows `rapp-svc` and macOS `rapp-daemon` restart the service themselves: it never asks (unchanged).
#[tokio::test]
async fn other_switchers_still_restart_the_service_themselves() {
    let sw = FakeSwitcher::new("0.15.1", false, None);
    let mut env = Env::new("0.15.2", sw.clone(), json!({}));
    env.start().await;
    let restart = env.svc().restart_wanted();
    env.wait_until("auto apply", |e| !e.switcher.applied().is_empty()).await;
    assert!(tokio::time::timeout(Duration::from_millis(300), restart).await.is_err(), "no restart asked");
}

/// Headless design §5: a version systemd put back is never installed by itself again, on any start; by hand it is.
#[tokio::test]
async fn a_version_put_back_is_not_installed_automatically() {
    let sw = FakeSwitcher::new("0.15.1", true, Some("0.15.2"));
    let mut env = Env::new("0.15.2", sw.clone(), json!({}));
    env.start().await;
    let deadline = tokio::time::Instant::now() + WAIT;
    while env.update().await["state"] != "ready" {
        assert!(tokio::time::Instant::now() < deadline, "never ready");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(sw.applied().is_empty(), "no automatic install of the version put back");
    assert_eq!(env.call(json!({"cmd": "update_apply", "by": "cli"})).await["ok"], true);
    env.wait_until("manual apply", |e| !e.switcher.applied().is_empty()).await;
    assert_eq!(sw.applied(), ["0.15.2"]);
}

/// With the marker of the try still there, the start says what happened.
#[tokio::test]
async fn a_put_back_after_a_try_is_reported() {
    let sw = FakeSwitcher::new("0.15.1", true, Some("0.15.2"));
    let mut env = Env::new("0.15.2", sw.clone(), json!({}));
    let m = Marker {
        from: "0.15.1".into(),
        to: "0.15.2".into(),
        at: 100,
        gui_was_open: false,
        mode: "auto".into(),
        perms_before: json!({}),
        by: "auto".into(),
    };
    rapp_update::write_marker(&env.home, &m).unwrap();
    env.start().await;
    let u = env.update().await;
    assert_eq!(u["state"], "failed");
    assert_eq!(u["error"], "新版本没能启动，已回到上一版");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(sw.applied().is_empty());
}

/// `rapp update proxy`: kept in service.json, shown in the status, used by scheduled checks.
#[tokio::test]
async fn the_kept_proxy_is_used_by_scheduled_checks() {
    let sw = FakeSwitcher::new("0.15.1", true, None);
    let mut env = Env::new("0.15.1", sw.clone(), json!({"update_proxy": "socks5h://127.0.0.1:1080"}));
    env.start().await;
    env.wait_until("the first check", |e| e.runner.calls().iter().any(|(p, _)| *p == curl())).await;
    let (_, args) = env.runner.calls().into_iter().find(|(p, _)| *p == curl()).unwrap();
    assert_eq!(arg_after(&args, "--proxy"), Some("socks5h://127.0.0.1:1080"), "{args:?}");
    assert_eq!(env.update().await["proxy"], "socks5h://127.0.0.1:1080");

    assert_eq!(env.call(json!({"cmd": "set_update_proxy", "proxy": "ftp://x:1"})).await["error"], "bad proxy");
    assert_eq!(env.call(json!({"cmd": "set_update_proxy", "proxy": "http://127.0.0.1:7890"})).await["ok"], true);
    assert_eq!(env.update().await["proxy"], "http://127.0.0.1:7890");
    let saved: Value = serde_json::from_slice(&std::fs::read(env.home.join("service.json")).unwrap()).unwrap();
    assert_eq!(saved["update_proxy"], "http://127.0.0.1:7890");
    assert_eq!(env.call(json!({"cmd": "set_update_proxy", "proxy": null})).await["ok"], true);
    assert_eq!(env.update().await["proxy"], Value::Null);
}

/// Without a kept proxy the checks go straight out, as before.
#[tokio::test]
async fn no_proxy_unless_one_is_kept() {
    let sw = FakeSwitcher::new("0.15.1", true, None);
    let mut env = Env::new("0.15.1", sw, json!({}));
    env.start().await;
    env.wait_until("the first check", |e| e.runner.calls().iter().any(|(p, _)| *p == curl())).await;
    let (_, args) = env.runner.calls().into_iter().find(|(p, _)| *p == curl()).unwrap();
    assert!(!args.iter().any(|a| a == "--proxy"), "{args:?}");
}
