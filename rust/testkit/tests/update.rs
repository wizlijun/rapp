//! The updater inside rapp-service (online-update plan Task 4): checks, downloads, waits until
//! nobody uses rApp, installs and asks for a restart. Every external program is a FakeRunner
//! script; the "bundle" and every other path live in a temp dir.

mod common;

use common::*;
use rapp_net::line::{read_json, write_json};
use rapp_net::quic::bi;
use rapp_service::{Runner, Service, UpdateOpts};
use rapp_update::fake::{arg_after, FakeRunner};
use rapp_update::runner::{Out, CODESIGN, DF, DITTO, IOREG, OPEN, PLUTIL, PS};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const DR: &str = r#"identifier "com.rapp.rapp" and anchor apple generic and certificate leaf[subject.CN] = "A""#;
const OTHER_DR: &str = r#"identifier "com.rapp.rapp" and anchor apple generic and certificate leaf[subject.CN] = "B""#;
const URL: &str = "https://example.invalid/latest.json";
const POLL: Duration = Duration::from_millis(50);
const DF_PLENTY: &str =
    "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000000000 50 900000000 1% /\n";

fn zip_bytes() -> Vec<u8> {
    (0..4096u32).map(|i| (i * 13 % 251) as u8).collect()
}

fn make_app(app: &Path, marker: &str) {
    std::fs::create_dir_all(app.join("Contents")).unwrap();
    std::fs::write(app.join("Contents/marker"), marker).unwrap();
}

fn marker_of(app: &Path) -> String {
    std::fs::read_to_string(app.join("Contents/marker")).unwrap_or_default()
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

struct Knobs {
    /// The version the running bundle reports (a bundle holding the `prev` marker reports 0.4.0).
    current: &'static str,
    /// The version in the manifest.
    version: &'static str,
    /// The downloaded app's designated requirement.
    new_dr: &'static str,
    curl_code: i32,
    /// The zip arrives in two halves with this pause between them.
    split: Option<Duration>,
    launchd: bool,
    /// How long a manual install waits for the GUI's connection to close.
    gui_wait: Duration,
    /// Extra `service.json` fields.
    cfg: Value,
    /// `UpdateOpts.quiet`: zero means nobody's use ever holds an auto install.
    quiet: Duration,
    /// `UpdateOpts.auto_backoff`.
    auto_backoff: Duration,
}

impl Default for Knobs {
    fn default() -> Self {
        Knobs {
            current: "0.4.1",
            version: "0.5.0",
            new_dr: DR,
            curl_code: 0,
            split: None,
            launchd: true,
            gui_wait: Duration::from_millis(300),
            cfg: json!({}),
            quiet: Duration::ZERO,
            auto_backoff: Duration::ZERO,
        }
    }
}

struct Env {
    _tmp: TempDir,
    home: PathBuf,
    bins: TempDir,
    bundle: PathBuf,
    cache: PathBuf,
    runner: Arc<FakeRunner>,
    /// Extra lines the fake ps prints.
    ps_extra: Arc<Mutex<Vec<String>>>,
    /// Non-zero: the fake ps fails with this exit code.
    ps_code: Arc<AtomicI32>,
    /// Non-zero: the fake curl fails with this exit code (switchable after start).
    curl_fail: Arc<AtomicI32>,
    /// What the fake ioreg reports as the time since the last keyboard or mouse input, in ns.
    hid_idle: Arc<AtomicU64>,
    /// Non-zero: the fake ioreg fails with this exit code.
    ioreg_code: Arc<AtomicI32>,
    launchd: bool,
    gui_wait: Duration,
    quiet: Duration,
    auto_backoff: Duration,
    /// `UpdateOpts.install_level`; None skips the check.
    install_level: Option<PathBuf>,
    svc: Option<Service>,
}

impl Env {
    fn new(k: Knobs) -> Env {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let bundle = tmp.path().join("Applications/rapp.app");
        make_app(&bundle, "current");
        let cache = tmp.path().join("cache");
        service_json(&home);
        let path = home.join("service.json");
        let mut cfg: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        cfg["update_url"] = json!(URL);
        for (key, v) in k.cfg.as_object().unwrap() {
            cfg[key] = v.clone();
        }
        rapp_net::config::write_json(&path, &cfg).unwrap();

        let ps_extra: Arc<Mutex<Vec<String>>> = Arc::default();
        let ps_code = Arc::new(AtomicI32::new(0));
        let curl_fail = Arc::new(AtomicI32::new(0));
        let hid_idle = Arc::new(AtomicU64::new(1_000_000_000_000));
        let ioreg_code = Arc::new(AtomicI32::new(0));
        let (idle, code) = (hid_idle.clone(), ioreg_code.clone());
        let runner = fake(&k, &bundle, &cache, &home, tmp.path(), ps_extra.clone(), ps_code.clone(), curl_fail.clone())
            .on(IOREG, move |a| {
                assert_eq!(a, rapp_update::IOREG_ARGS);
                match code.load(Ordering::SeqCst) {
                    0 => Out::ok(format!("    | |     \"HIDIdleTime\" = {}\n", idle.load(Ordering::SeqCst))),
                    c => Out::fail(c, ""),
                }
            });
        let runner = Arc::new(runner);
        Env {
            _tmp: tmp,
            home,
            bins: bins(),
            bundle,
            cache,
            runner,
            ps_extra,
            ps_code,
            curl_fail,
            hid_idle,
            ioreg_code,
            launchd: k.launchd,
            gui_wait: k.gui_wait,
            quiet: k.quiet,
            auto_backoff: k.auto_backoff,
            install_level: None,
            svc: None,
        }
    }

    async fn start(&mut self) {
        let opts = UpdateOpts {
            bundle: self.bundle.clone(),
            launchd: self.launchd,
            cache_dir: self.cache.clone(),
            first_check: Duration::from_millis(50),
            tick: Duration::from_millis(50),
            idle_poll: POLL,
            healthy_after: Duration::from_millis(200),
            gui_wait: self.gui_wait,
            install_level: self.install_level.clone(),
            quiet: self.quiet,
            auto_backoff: self.auto_backoff,
            switcher: None,
        };
        let runner: Arc<dyn Runner> = self.runner.clone();
        self.svc = Some(start_service_with(&self.home, self.bins.path(), runner, Some(opts)).await);
    }

    /// An Env where someone just used the keyboard: no auto install until `hid_idle` grows.
    fn someone_at_the_mac(k: Knobs) -> Env {
        let e = Env::new(Knobs { quiet: Duration::from_secs(600), ..k });
        e.hid_idle.store(1_000_000_000, Ordering::SeqCst);
        e
    }

    fn svc(&self) -> &Service {
        self.svc.as_ref().unwrap()
    }

    async fn call(&self, cmd: Value) -> Value {
        ipc_once(self.svc(), &self.home, cmd).await
    }

    async fn update(&self) -> Value {
        self.call(json!({"cmd":"status"})).await["update"].clone()
    }

    async fn wait_state(&self, want: &str) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let u = self.update().await;
            if u["state"] == want {
                return u;
            }
            assert!(tokio::time::Instant::now() < deadline, "never {want}: {u}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    async fn wait_restart(&self) {
        tokio::time::timeout(WAIT, self.svc().restart_wanted()).await.expect("restart requested");
    }

    /// No restart within `d`.
    async fn no_restart_for(&self, d: Duration) {
        assert!(tokio::time::timeout(d, self.svc().restart_wanted()).await.is_err(), "restart requested");
    }

    fn calls_of(&self, prog: &str) -> Vec<Vec<String>> {
        self.runner.calls().into_iter().filter(|(p, _)| p == prog).map(|(_, a)| a).collect()
    }

    fn applied(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.home.join("update-applied.json")).unwrap()).unwrap()
    }

    fn previous(&self) -> PathBuf {
        self.home.join("previous/rapp.backup")
    }

    /// Waits until the status's `quit_gui` is `want`.
    async fn wait_quit_gui(&self, want: bool) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let u = self.update().await;
            if u["quit_gui"] == want {
                return u;
            }
            assert!(tokio::time::Instant::now() < deadline, "quit_gui never {want}: {u}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// The reasons `update_auto_wait` logged so far.
    fn auto_waits(&self) -> Vec<Value> {
        log_events(&self.home).into_iter().filter(|v| v["ev"] == "update_auto_wait").map(|v| v["reason"].clone()).collect()
    }

    /// Waits for an `update_auto_wait` with this reason.
    async fn wait_log_wait(&self, reason: &str) {
        wait_log(&self.home, "update_auto_wait", |v| v["reason"] == reason).await;
    }

    /// The fake plutil now reads 0.4.0 from the bundle's Info.plist (see `fake`).
    #[cfg(target_os = "macos")]
    fn disk_version_changes(&self) {
        std::fs::write(self.bundle.join("Contents/marker"), "prev").unwrap();
    }

    fn gui_line(&self) -> String {
        format!("  999     1 {}/Contents/MacOS/rapp", s(&self.bundle))
    }
}

#[allow(clippy::too_many_arguments)]
fn fake(
    k: &Knobs,
    bundle: &Path,
    cache: &Path,
    home: &Path,
    tmp: &Path,
    ps_extra: Arc<Mutex<Vec<String>>>,
    ps_code: Arc<AtomicI32>,
    curl_fail: Arc<AtomicI32>,
) -> FakeRunner {
    // sha and size of the zip the fake curl serves.
    let zip = zip_bytes();
    let probe = tmp.join("probe.zip");
    std::fs::write(&probe, &zip).unwrap();
    let sha = rapp_update::sha256_file(&probe).unwrap();
    let v = k.version;
    let manifest = json!({
        "version": v, "notes": "修了一些问题",
        "assets": {"macos-arm64": {
            "url": format!("https://example.invalid/releases/download/v{v}/rapp-{v}-macos-arm64.zip"),
            "sha256": sha, "size": zip.len(),
        }},
    })
    .to_string();
    let (curl_code, split) = (k.curl_code, k.split);
    let (cache_p, cache_c) = (cache.to_path_buf(), cache.to_path_buf());
    let prev = home.join("previous");
    let current = k.current;
    let new_dr = k.new_dr.to_string();
    let bundle = s(bundle);
    FakeRunner::new()
        .on(PLUTIL, move |a| {
            let p = PathBuf::from(a.last().unwrap());
            if let Ok(rest) = p.strip_prefix(&cache_p) {
                return Out::ok(format!("{}\n", rest.iter().next().unwrap().to_string_lossy()));
            }
            let rolled_back = std::fs::read_to_string(p.with_file_name("marker")).is_ok_and(|m| m == "prev");
            Out::ok(if p.starts_with(&prev) || rolled_back { "0.4.0\n".into() } else { format!("{current}\n") })
        })
        .on(CODESIGN, move |a| {
            if a[0] == "--verify" {
                return Out::ok("");
            }
            let dr = if Path::new(a.last().unwrap()).starts_with(&cache_c) { new_dr.as_str() } else { DR };
            Out { code: 0, stdout: String::new(), stderr: format!("Executable=/x\ndesignated => {dr}\n") }
        })
        .on(&rapp_update::runner::curl(), move |a| {
            if curl_code != 0 {
                return Out::fail(curl_code, "");
            }
            let late = curl_fail.load(Ordering::SeqCst);
            if late != 0 {
                return Out::fail(late, "");
            }
            let o = arg_after(a, "-o").unwrap();
            if o.ends_with("latest.json.tmp") {
                std::fs::write(o, &manifest).unwrap();
                return Out::ok("");
            }
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(o).unwrap();
            match split {
                Some(pause) => {
                    f.write_all(&zip[..zip.len() / 2]).unwrap();
                    f.flush().unwrap();
                    std::thread::sleep(pause);
                    f.write_all(&zip[zip.len() / 2..]).unwrap();
                }
                None => f.write_all(&zip).unwrap(),
            }
            Out::ok("")
        })
        .on(DITTO, |a| {
            if a.len() == 4 && a[0] == "-x" {
                make_app(&Path::new(&a[3]).join("rapp.app"), "new");
                return Out::ok("");
            }
            Out::fail(1, "")
        })
        .on(DF, |_| Out::ok(DF_PLENTY))
        .on(PS, move |_| {
            let code = ps_code.load(Ordering::SeqCst);
            if code != 0 {
                return Out::fail(code, "");
            }
            let me = std::process::id();
            let mut out = format!(
                "    1     0 /sbin/launchd\n{me} 1 {bundle}/Contents/MacOS/rapp-service\n4242 {me} {bundle}/Contents/MacOS/rapp-host\n"
            );
            for l in ps_extra.lock().unwrap().iter() {
                out.push_str(l);
                out.push('\n');
            }
            Out::ok(out)
        })
        .on(OPEN, |_| Out::ok(""))
}

/// Sends the worker token over an `open` stream and checks bytes go both ways.
async fn open_echo(conn: &quinn::Connection) -> rapp_net::quic::BiStream {
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let wt = r["token"].as_str().unwrap().to_string();
    let mut r = BufReader::new(&mut s);
    r.get_mut().write_all(format!("{wt}\n").as_bytes()).await.unwrap();
    let mut line = String::new();
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, "ok\n");
    s
}

/// A B session on A's echo app; the session ends when the returned pieces are dropped.
async fn session(svc: &Service) -> (quinn::Endpoint, quinn::Connection, rapp_net::quic::BiStream) {
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(svc), json!({"op":"auth","password":PASSWORD,"name":"mbp"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let s = open_echo(&conn).await;
    (ep, conn, s)
}

#[tokio::test]
async fn not_in_bundle_is_off() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let runner = Arc::new(FakeRunner::new());
    let svc = start_service_with(home.path(), bins.path(), runner.clone(), None).await;
    let st = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["update"]["state"], "off", "{st}");
    let u = ipc_once(&svc, home.path(), json!({"cmd":"update_status"})).await;
    assert_eq!((&u["ok"], &u["state"]), (&json!(true), &json!("off")), "{u}");
    assert_eq!(u["needs_reinstall"], false, "a dev build never asks for the pkg: {u}");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(runner.calls().is_empty(), "{:?}", runner.calls());
}

/// Takes write access away from a directory; gives it back when dropped, so the temp dir can go.
#[cfg(target_os = "macos")]
struct ReadOnly(PathBuf);

#[cfg(target_os = "macos")]
impl ReadOnly {
    fn new(dir: &Path) -> ReadOnly {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        ReadOnly(dir.to_path_buf())
    }
}

#[cfg(target_os = "macos")]
impl Drop for ReadOnly {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

#[tokio::test]
async fn an_app_this_account_can_replace_says_nothing_of_its_installer() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    e.start().await;
    let u = e.update().await;
    assert!(u.get("by_installer").is_none(), "{u}");
}

/// Multi-account §6.2: an app this account cannot write into (another account installed it) is
/// never checked, downloaded or installed here; every asking command says so.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn an_app_owned_by_another_account_is_left_to_it() {
    let mut e = Env::new(Knobs::default());
    let _ro = ReadOnly::new(e.bundle.parent().unwrap());
    e.start().await;
    let u = e.update().await;
    assert_eq!((&u["by_installer"], &u["state"]), (&json!(true), &json!("idle")), "{u}");
    for cmd in [
        json!({"cmd":"update_check","wait":true}),
        json!({"cmd":"update_check"}),
        json!({"cmd":"update_apply","by":"cli"}),
        json!({"cmd":"update_rollback","by":"cli"}),
    ] {
        let r = e.call(cmd.clone()).await;
        assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("not_owner")), "{cmd}: {r}");
        assert_eq!(r["error"], "由安装 rApp 的账户升级", "{r}");
    }
    // first_check and tick are 50 ms: a few rounds of the timer.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(e.calls_of(&rapp_update::runner::curl()).is_empty(), "never checks: {:?}", e.runner.calls());
    let u = e.update().await;
    assert_eq!((&u["state"], &u["latest"]), (&json!("idle"), &Value::Null), "{u}");
    // The installer's account upgrades the app: this one follows once nobody uses the Mac.
    e.disk_version_changes();
    e.wait_restart().await;
}

/// Multi-account §6.2: the version in the bundle is not the one running (another account
/// upgraded it). Once nobody uses this Mac the service exits, and launchd starts the new one.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_new_version_on_disk_restarts_when_nobody_uses_the_mac() {
    let quiet = json!({"check_updates": false, "auto_update": false});
    let mut e = Env::new(Knobs { cfg: quiet, ..Default::default() });
    e.start().await;
    e.no_restart_for(Duration::from_millis(300)).await;
    e.disk_version_changes();
    e.wait_restart().await;
    let ev = wait_log(&e.home, "restart_for_disk_version", |_| true).await;
    assert_eq!((&ev["running"], &ev["disk"]), (&json!("0.4.1"), &json!("0.4.0")), "{ev}");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_new_version_on_disk_waits_while_someone_uses_the_mac() {
    let quiet = json!({"check_updates": false, "auto_update": false});
    let mut e = Env::someone_at_the_mac(Knobs { cfg: quiet, ..Default::default() });
    e.start().await;
    e.disk_version_changes();
    e.no_restart_for(Duration::from_millis(400)).await;
    e.hid_idle.store(1_000_000_000_000, Ordering::SeqCst);
    e.wait_restart().await;
}

/// Without launchd nothing would start the new version: keep running.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_new_version_on_disk_without_launchd_keeps_running() {
    let quiet = json!({"check_updates": false, "auto_update": false});
    let mut e = Env::new(Knobs { cfg: quiet, launchd: false, ..Default::default() });
    e.start().await;
    e.disk_version_changes();
    e.no_restart_for(Duration::from_millis(400)).await;
}

#[tokio::test]
async fn reinstall_follows_the_level_file() {
    let mut e = Env::new(Knobs::default());
    let f = e.home.join("install-level");
    e.install_level = Some(f.clone());
    e.start().await;
    let u = e.update().await;
    assert_eq!(u["needs_reinstall"], true, "no level file yet: {u}");
    assert_eq!(u["reinstall_page"], "https://github.com/wizlijun/rapp/releases/latest", "{u}");
    std::fs::write(&f, "1\n").unwrap();
    assert_eq!(e.update().await["needs_reinstall"], false, "the pkg ran while the service was up");
    std::fs::write(&f, "0\n").unwrap();
    assert_eq!(e.update().await["needs_reinstall"], true, "an older installer");
    let u = e.call(json!({"cmd":"update_status"})).await;
    assert_eq!(u["needs_reinstall"], true, "update_status says it too: {u}");
}

#[tokio::test]
async fn no_level_check_never_asks_for_a_reinstall() {
    let mut e = Env::new(Knobs::default());
    e.start().await;
    assert_eq!(e.update().await["needs_reinstall"], false);
}

#[tokio::test]
async fn idle_installs_writes_marker_and_requests_restart() {
    let mut e = Env::new(Knobs::default());
    e.start().await;
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    assert_eq!(marker_of(&e.previous()), "current");
    let m = e.applied();
    assert_eq!(
        (&m["from"], &m["to"], &m["mode"], &m["gui_was_open"]),
        (&json!("0.4.1"), &json!("0.5.0"), &json!("auto"), &json!(false)),
        "{m}"
    );
    let ev = log_events(&e.home);
    let check =
        ev.iter().position(|v| v["ev"] == "update_check" && v["result"] == "available" && v["latest"] == "0.5.0");
    let dl = ev.iter().position(|v| v["ev"] == "update_download" && v["version"] == "0.5.0" && v["result"] == "ok");
    assert!(check.is_some() && dl.is_some() && check < dl, "{ev:?}");
    assert!(ev[dl.unwrap()]["bytes"].as_u64() == Some(zip_bytes().len() as u64), "{ev:?}");
    // Nobody had rApp open, so nothing was reopened.
    assert!(e.calls_of(OPEN).is_empty());
}

fn write_perms(e: &Env, v: Value) {
    std::fs::write(e.bins.path().join("perms"), v.to_string()).unwrap();
}

fn both(v: bool) -> Value {
    json!({"screen_recording": v, "accessibility": v})
}

#[tokio::test]
async fn permissions_lost_after_update_set_and_cleared() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    write_perms(&e, both(false));
    let marker = json!({"from":"0.4.0","to":"0.4.1","at":1,"gui_was_open":false,"mode":"auto","perms_before":both(true)});
    std::fs::write(e.home.join("update-applied.json"), marker.to_string()).unwrap();
    e.start().await;
    assert_eq!(e.call(json!({"cmd":"status"})).await["permissions_lost_after_update"], true);

    let mut sub = Ipc::open(e.svc(), &e.home).await;
    sub.call(json!({"cmd":"subscribe"})).await;
    write_perms(&e, both(true));
    let r = e.call(json!({"cmd":"permissions"})).await;
    assert_eq!(r["permissions"], both(true));
    assert_eq!(sub.next().await, json!({"event":"changed"}));
    assert_eq!(e.call(json!({"cmd":"status"})).await["permissions_lost_after_update"], false);
}

#[tokio::test]
async fn no_marker_and_same_signature_means_not_lost() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    write_perms(&e, both(false));
    std::fs::write(e.home.join("last-dr"), DR).unwrap();
    e.start().await;
    assert_eq!(e.call(json!({"cmd":"status"})).await["permissions_lost_after_update"], false);
}

/// Final review I-3: the pkg upgrade from 0.4.1 leaves no marker, but the signature changed.
#[tokio::test]
async fn changed_signature_with_missing_permission_means_lost() {
    for (known, perms, lost) in [
        (Some(OTHER_DR), both(false), true),
        (None, json!({"screen_recording": true, "accessibility": false}), true),
        (Some(OTHER_DR), both(true), false),
        (None, both(true), false),
    ] {
        let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
        write_perms(&e, perms.clone());
        if let Some(k) = known {
            std::fs::write(e.home.join("last-dr"), k).unwrap();
        }
        e.start().await;
        let st = e.call(json!({"cmd":"status"})).await;
        assert_eq!(st["permissions_lost_after_update"], lost, "{known:?} {perms}");
        // The current signature is recorded either way; a second start is quiet.
        assert_eq!(std::fs::read_to_string(e.home.join("last-dr")).unwrap(), DR);
        e.start().await;
        let again = e.call(json!({"cmd":"status"})).await["permissions_lost_after_update"].clone();
        assert_eq!(again, false, "{known:?} {perms}");
    }
}

#[tokio::test]
async fn install_records_perms_before() {
    let mut e = Env::new(Knobs::default());
    write_perms(&e, json!({"screen_recording": true, "accessibility": false}));
    e.start().await;
    let before = e.call(json!({"cmd":"status"})).await["permissions"].clone();
    e.wait_restart().await;
    assert_eq!(before, json!({"screen_recording": true, "accessibility": false}));
    assert_eq!(e.applied()["perms_before"], before);
}

/// cli-update §5.1: an open but idle remote session no longer holds the auto install; only
/// remote use in the last `quiet` does (opening the session is such use).
#[tokio::test]
async fn idle_session_does_not_block_auto_install() {
    let quiet = Duration::from_millis(800);
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), quiet, ..Default::default() });
    e.start().await;
    let (_ep, _conn, _s) = session(e.svc()).await;
    let opened = tokio::time::Instant::now();
    assert_eq!(e.call(json!({"cmd":"update_check"})).await["ok"], true);
    e.wait_state("ready").await;
    e.no_restart_for(quiet.saturating_sub(opened.elapsed()).saturating_sub(Duration::from_millis(200))).await;
    assert_eq!(marker_of(&e.bundle), "current");
    assert!(e.auto_waits().contains(&json!("最近有远程操作")), "{:?}", e.auto_waits());
    // The session is still open.
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    assert_eq!(e.applied()["by"], "auto");
}

/// cli-update §5.1: someone at the keyboard or mouse in the last `quiet`, or an ioreg that
/// cannot be read, holds the auto install.
#[tokio::test]
async fn local_input_blocks_auto_install() {
    let mut e = Env::new(Knobs { quiet: Duration::from_secs(600), ..Default::default() });
    e.hid_idle.store(5_000_000_000, Ordering::SeqCst);
    e.start().await;
    e.wait_state("ready").await;
    e.no_restart_for(POLL * 4).await;
    assert_eq!(e.update().await["auto_wait"], "最近本机有人操作");
    e.ioreg_code.store(1, Ordering::SeqCst);
    e.wait_log_wait("读不到本机空闲时间").await;
    e.no_restart_for(POLL * 2).await;
    assert_eq!(marker_of(&e.bundle), "current");
    e.ioreg_code.store(0, Ordering::SeqCst);
    e.hid_idle.store(601_000_000_000, Ordering::SeqCst);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
}

/// cli-update §5.1: a GUI with remote windows open (other than text terminals) holds it, and
/// the count goes with the GUI's connection.
#[tokio::test]
async fn remote_windows_block_auto_install() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    e.start().await;
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"gui_windows","count":1})).await["ok"], true);
    e.call(json!({"cmd":"update_check"})).await;
    e.wait_state("ready").await;
    e.no_restart_for(POLL * 4).await;
    assert_eq!(e.update().await["auto_wait"], "本机开着远程窗口");
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
}

/// cli-update §5.2: the auto install asks the GUI to quit, installs once it is gone, and the
/// marker brings it back after the restart.
#[tokio::test]
async fn auto_quits_the_gui_and_brings_it_back() {
    let mut e = Env::new(Knobs { gui_wait: Duration::from_secs(5), ..Default::default() });
    e.ps_extra.lock().unwrap().push(e.gui_line());
    e.start().await;
    e.wait_quit_gui(true).await;
    assert_eq!(marker_of(&e.bundle), "current");
    // The GUI quits.
    e.ps_extra.lock().unwrap().clear();
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    let m = e.applied();
    assert_eq!((&m["mode"], &m["by"], &m["gui_was_open"]), (&json!("auto"), &json!("auto"), &json!(true)), "{m}");
}

/// cli-update §5.2: a GUI that does not quit is opened again, the version stays ready and the
/// next try waits `auto_backoff`.
#[tokio::test]
async fn auto_backs_off_when_the_gui_stays() {
    let mut e = Env::new(Knobs { auto_backoff: Duration::from_secs(60), ..Default::default() });
    e.ps_extra.lock().unwrap().push(e.gui_line());
    e.start().await;
    e.wait_quit_gui(true).await;
    let u = e.wait_quit_gui(false).await;
    assert_eq!(u["state"], "ready", "{u}");
    assert!(e.calls_of(OPEN).contains(&vec![s(&e.bundle)]), "{:?}", e.calls_of(OPEN));
    wait_log(&e.home, "update_auto_skipped", |v| v["reason"] == "rApp 还开着").await;
    let opens = e.calls_of(OPEN).len();
    for _ in 0..8 {
        tokio::time::sleep(POLL).await;
        assert_eq!(e.update().await["quit_gui"], false);
    }
    assert_eq!(e.calls_of(OPEN).len(), opens);
    assert_eq!(marker_of(&e.bundle), "current");
}

/// cli-update §5.1: text terminals keep their shells across the swap, and `rapp update` runs as
/// rapp-cli (by either path): neither holds an install.
#[tokio::test]
async fn terminals_and_the_cli_never_block() {
    let mut e = Env::new(Knobs::default());
    let b = s(&e.bundle);
    e.ps_extra.lock().unwrap().extend([
        format!("  777   776 {}", rapp_update::CLI_LINK),
        format!("  778     1 {b}/Contents/MacOS/rapp-term"),
        format!("  779   778 {b}/Contents/MacOS/rapp-cli"),
    ]);
    e.start().await;
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    assert_eq!(e.applied()["gui_was_open"], false);
}

#[tokio::test]
async fn ps_failure_counts_as_in_use() {
    let mut e = Env::new(Knobs::default());
    e.ps_code.store(1, Ordering::SeqCst);
    e.start().await;
    e.wait_state("ready").await;
    e.no_restart_for(POLL * 4).await;
    assert_eq!(marker_of(&e.bundle), "current");
    assert!(!e.calls_of(PS).is_empty(), "ps was asked");
}

#[tokio::test]
async fn not_launchd_never_installs() {
    let mut e = Env::new(Knobs { launchd: false, ..Default::default() });
    e.start().await;
    e.wait_state("ready").await;
    e.no_restart_for(POLL * 4).await;
    let r = e.call(json!({"cmd":"update_apply"})).await;
    assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("not_launchd")), "{r}");
    assert!(r["page"].as_str().is_some_and(|p| !p.is_empty()), "{r}");
    assert_eq!(e.update().await["launchd"], false);
    assert_eq!(e.call(json!({"cmd":"update_rollback"})).await["code"], "not_launchd");
    e.no_restart_for(POLL * 4).await;
    assert_eq!(marker_of(&e.bundle), "current");
}

#[tokio::test]
async fn auto_update_off_downloads_but_waits() {
    let mut e = Env::new(Knobs { cfg: json!({"auto_update": false}), ..Default::default() });
    e.start().await;
    let u = e.wait_state("ready").await;
    assert_eq!((&u["auto_update"], &u["latest"], &u["current"]), (&json!(false), &json!("0.5.0"), &json!("0.4.1")));
    assert_eq!(u["notes"], "修了一些问题");
    e.no_restart_for(POLL * 4).await;
    assert_eq!(marker_of(&e.bundle), "current");

    let mut gui = Ipc::open(e.svc(), &e.home).await;
    let r = gui.call(json!({"cmd":"update_apply"})).await;
    assert_eq!(r, json!({"ok": true}));
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    let m = e.applied();
    assert_eq!((&m["mode"], &m["gui_was_open"]), (&json!("manual"), &json!(true)), "{m}");
}

#[tokio::test]
async fn signature_change_waits_for_confirm() {
    let mut e = Env::new(Knobs { new_dr: OTHER_DR, ..Default::default() });
    e.start().await;
    let u = e.wait_state("ready").await;
    assert_eq!(u["needs_confirm"], true, "{u}");
    e.no_restart_for(POLL * 4).await;
    assert_eq!(marker_of(&e.bundle), "current");

    let mut gui = Ipc::open(e.svc(), &e.home).await;
    let no = json!({"ok": false, "error": "需要确认", "code": "needs_confirm"});
    assert_eq!(gui.call(json!({"cmd":"update_apply"})).await, no);
    let r = gui.call(json!({"cmd":"update_apply","confirm_signature_change":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    assert_eq!(e.applied()["mode"], "manual");
}

#[tokio::test]
async fn manual_apply_goes_in_over_open_sessions() {
    // People upgrade A from B through a rApp session: the session must not block it. Someone
    // at the Mac keeps the auto install out of the way.
    let mut e = Env::someone_at_the_mac(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    e.start().await;
    let (_ep, _conn, _s) = session(e.svc()).await;
    e.call(json!({"cmd":"update_check"})).await;
    e.wait_state("ready").await;
    let r = e.call(json!({"cmd":"update_apply"})).await;
    assert_eq!(r, json!({"ok": true}));
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    assert_eq!(e.applied()["mode"], "manual");
}

/// cli-update §5.1: `rapp update` installs right away, whatever the keyboard, the mouse and
/// the remote side did; with no GUI running, none is opened after the restart.
#[tokio::test]
async fn cli_apply_ignores_recent_use() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), quiet: Duration::from_secs(600), ..Default::default() });
    e.hid_idle.store(1_000_000_000, Ordering::SeqCst);
    e.start().await;
    let (_ep, _conn, _s) = session(e.svc()).await;
    // `"wait": true` replies once the check (and download) is done.
    assert_eq!(e.call(json!({"cmd":"update_check","wait":true})).await, json!({"ok": true}));
    assert_eq!(e.update().await["state"], "ready");
    let r = e.call(json!({"cmd":"update_apply","by":"cli"})).await;
    assert_eq!(r, json!({"ok": true}));
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
    let m = e.applied();
    assert_eq!((&m["mode"], &m["by"], &m["gui_was_open"]), (&json!("manual"), &json!("cli"), &json!(false)), "{m}");
}

/// cli-update §5.2: a manual install with the GUI open asks it to quit too, and brings it back.
#[tokio::test]
async fn cli_apply_quits_the_gui() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), gui_wait: Duration::from_secs(5), ..Default::default() });
    e.ps_extra.lock().unwrap().push(e.gui_line());
    e.start().await;
    e.call(json!({"cmd":"update_check","wait":true})).await;
    assert_eq!(e.call(json!({"cmd":"update_apply","by":"cli"})).await, json!({"ok": true}));
    e.wait_quit_gui(true).await;
    e.ps_extra.lock().unwrap().clear();
    e.wait_restart().await;
    let m = e.applied();
    assert_eq!((&m["by"], &m["gui_was_open"]), (&json!("cli"), &json!(true)), "{m}");
}

#[tokio::test]
async fn rollback_goes_in_over_open_sessions() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    make_app(&e.previous(), "prev");
    e.start().await;
    let (_ep, _conn, _s) = session(e.svc()).await;
    assert_eq!(e.call(json!({"cmd":"update_rollback"})).await, json!({"ok": true}));
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "prev");
    assert_eq!(e.applied()["mode"], "rollback");
}

#[tokio::test]
async fn manual_apply_reopens_gui_when_still_in_use() {
    let mut e = Env::someone_at_the_mac(Knobs::default());
    e.ps_extra.lock().unwrap().push(e.gui_line());
    e.start().await;
    e.wait_state("ready").await;
    // The GUI keeps its connection open and never quits.
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"update_apply"})).await["ok"], true);
    let u = e.wait_state("failed").await;
    assert_eq!((&u["error"], &u["error_code"], &u["quit_gui"]), (&json!("rApp 还开着"), &json!("still_open"), &json!(false)), "{u}");
    assert!(e.calls_of(OPEN).contains(&vec![s(&e.bundle)]), "{:?}", e.calls_of(OPEN));
    assert_eq!(marker_of(&e.bundle), "current");
    drop(gui);
}

#[tokio::test]
async fn dismiss_hides_that_version_and_check_clears_it() {
    let mut e = Env::someone_at_the_mac(Knobs::default());
    e.start().await;
    e.wait_state("ready").await;
    assert_eq!(e.call(json!({"cmd":"update_dismiss","version":"0.5.0"})).await["ok"], true);
    let u = e.update().await;
    assert_eq!(u["dismissed"], true, "{u}");
    assert_ne!(u["state"], "ready", "{u}");
    e.hid_idle.store(u64::MAX, Ordering::SeqCst);
    e.no_restart_for(POLL * 5).await;
    assert_eq!(marker_of(&e.bundle), "current");

    assert_eq!(e.call(json!({"cmd":"update_check"})).await, json!({"ok": true}));
    e.wait_restart().await;
    let cache: Value = serde_json::from_slice(&std::fs::read(e.home.join("update.json")).unwrap()).unwrap();
    assert_eq!(cache["dismissed_version"], Value::Null, "{cache}");
    assert_eq!(marker_of(&e.bundle), "new");
}

#[tokio::test]
async fn check_failure_keeps_cache_and_logs() {
    let mut e = Env::new(Knobs { curl_code: 22, ..Default::default() });
    e.start().await;
    let ev = wait_log(&e.home, "update_check", |v| v["result"] == "failed").await;
    assert_eq!(ev["reason"], "curl 退出码 22", "{ev}");
    let u = e.wait_state("failed").await;
    assert_eq!(u["error"], "curl 退出码 22");
    assert!(!e.home.join("update.json").exists());
}

#[tokio::test]
async fn failed_check_keeps_a_ready_download_ready() {
    let mut e = Env::new(Knobs { cfg: json!({"auto_update": false}), ..Default::default() });
    e.start().await;
    e.wait_state("ready").await;
    e.curl_fail.store(22, Ordering::SeqCst);
    assert_eq!(e.call(json!({"cmd":"update_check"})).await["ok"], true);
    wait_log(&e.home, "update_check", |v| v["result"] == "failed").await;
    // The next tick would quietly download again after a flip to failed, so count downloads too.
    tokio::time::sleep(POLL * 4).await;
    let downloads = log_events(&e.home).iter().filter(|v| v["ev"] == "update_download").count();
    assert_eq!(downloads, 1, "a failed check re-downloaded the ready version");
    let u = e.update().await;
    assert_eq!((&u["state"], &u["error"], &u["latest"]), (&json!("ready"), &Value::Null, &json!("0.5.0")), "{u}");
}

#[tokio::test]
async fn bad_update_url_never_reaches_curl() {
    let mut e = Env::new(Knobs { cfg: json!({"update_url": "-K/etc/x"}), ..Default::default() });
    e.start().await;
    let u = e.wait_state("failed").await;
    assert_eq!(u["error"], "更新地址不对", "{u}");
    assert_eq!(e.call(json!({"cmd":"update_check"})).await["ok"], true);
    tokio::time::sleep(POLL * 3).await;
    assert!(e.calls_of(&rapp_update::runner::curl()).is_empty(), "{:?}", e.calls_of(&rapp_update::runner::curl()));
    assert!(!e.home.join("update.json").exists());
}

#[tokio::test]
async fn leftovers_from_a_failed_install_block_every_install() {
    let mut e = Env::new(Knobs::default());
    let staged = e.bundle.parent().unwrap().join(".rapp-new.app");
    make_app(&staged, "left");
    make_app(&e.previous(), "prev");
    e.start().await;
    let u = e.wait_state("failed").await;
    assert_eq!(u["error"], "上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app", "{u}");
    let f = wait_log(&e.home, "update_failed", |_| true).await;
    assert_eq!((&f["stage"], &f["reason"]), (&json!("install"), &json!("上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app")));
    let r = e.call(json!({"cmd":"update_rollback"})).await;
    assert_eq!(r["ok"], false, "{r}");
    e.no_restart_for(POLL * 4).await;
    assert_eq!(
        (marker_of(&e.bundle), marker_of(&staged), marker_of(&e.previous())),
        ("current".into(), "left".into(), "prev".into())
    );
}

#[tokio::test]
async fn old_previous_left_aside_blocks_rollback() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    make_app(&e.previous(), "prev");
    let aside = e.home.join("previous/.rapp-old.app");
    make_app(&aside, "older");
    e.start().await;
    let r = e.call(json!({"cmd":"update_rollback"})).await;
    assert_eq!(r, json!({"ok": false, "code": "failed", "error_code": "upd_leftover", "error": "上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app"}));
    e.no_restart_for(POLL * 4).await;
    assert_eq!((marker_of(&e.bundle), marker_of(&aside)), ("current".into(), "older".into()));
}

#[tokio::test]
async fn marker_on_start_logs_applied_and_reopens_gui() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    let m = json!({"from":"0.4.0","to":"0.4.1","at":1,"gui_was_open":true,"mode":"manual"});
    rapp_net::config::write_json(&e.home.join("update-applied.json"), &m).unwrap();
    std::fs::create_dir_all(&e.cache).unwrap();
    std::fs::write(e.cache.join("rapp-0.4.1.zip"), b"zip").unwrap();
    make_app(&e.cache.join("0.4.1/rapp.app"), "unpacked");
    e.start().await;
    let ev = wait_log(&e.home, "update_applied", |_| true).await;
    assert_eq!((&ev["from"], &ev["to"], &ev["mode"]), (&json!("0.4.0"), &json!("0.4.1"), &json!("manual")), "{ev}");
    assert!(e.calls_of(OPEN).contains(&vec![s(&e.bundle)]), "{:?}", e.calls_of(OPEN));
    assert!(e.home.join("update-applied.json").exists(), "kept until healthy_after");

    let deadline = tokio::time::Instant::now() + WAIT;
    while e.home.join("update-applied.json").exists() {
        assert!(tokio::time::Instant::now() < deadline, "marker never removed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!e.cache.join("rapp-0.4.1.zip").exists());
    assert!(!e.cache.join("0.4.1").exists());
}

#[tokio::test]
async fn marker_with_wrong_version_logs_restart_failure() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    let m = json!({"from":"0.4.1","to":"0.9.9","at":1,"gui_was_open":true,"mode":"auto"});
    rapp_net::config::write_json(&e.home.join("update-applied.json"), &m).unwrap();
    e.start().await;
    let ev = wait_log(&e.home, "update_failed", |_| true).await;
    assert_eq!((&ev["stage"], &ev["reason"]), (&json!("restart"), &json!("重启后是 0.4.1，不是 0.9.9")), "{ev}");
    assert!(!e.home.join("update-applied.json").exists());
    assert!(e.calls_of(OPEN).is_empty());
    assert!(log_events(&e.home).iter().all(|v| v["ev"] != "update_applied"));
}

#[tokio::test]
async fn progress_is_reported() {
    let mut e = Env::someone_at_the_mac(Knobs { split: Some(Duration::from_millis(1200)), ..Default::default() });
    e.start().await;
    let mut sub = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(sub.call(json!({"cmd":"subscribe"})).await["ok"], true);
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let ev = sub.next().await;
        assert_eq!(ev["event"], "changed", "{ev}");
        let u = sub.call(json!({"cmd":"status"})).await["update"].clone();
        let done = u["state"] == "ready";
        seen.push(u);
        if done {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{seen:?}");
    }
    assert!(
        seen.iter()
            .any(|u| u["state"] == "downloading" && u["progress"].as_u64().is_some_and(|p| (1..=99).contains(&p))),
        "{seen:?}"
    );
    assert_eq!(seen.last().unwrap()["progress"], Value::Null);
}

#[tokio::test]
async fn rollback_swaps_and_restarts() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    make_app(&e.previous(), "prev");
    e.start().await;
    assert_eq!(e.update().await["can_rollback"], true);
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"update_rollback"})).await, json!({"ok": true}));
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "prev");
    assert_eq!(marker_of(&e.previous()), "current");
    let m = e.applied();
    assert_eq!((&m["from"], &m["to"], &m["mode"]), (&json!("0.4.1"), &json!("0.4.0"), &json!("rollback")), "{m}");
}

/// A `previous/rapp.app` left by an older version is renamed at start, so login can't open it
/// next to the new one, and 回到上一版 still finds it.
#[tokio::test]
async fn legacy_previous_app_is_adopted_at_start() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    let legacy = e.home.join("previous/rapp.app");
    make_app(&legacy, "prev");
    e.start().await;
    assert!(!legacy.exists());
    assert_eq!(marker_of(&e.previous()), "prev");
    assert_eq!(e.update().await["can_rollback"], true);
}

/// A new-style leftover aside blocks rollback too.
#[tokio::test]
async fn backup_left_aside_blocks_rollback() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    make_app(&e.previous(), "prev");
    make_app(&e.home.join("previous/.rapp-old.backup"), "older");
    e.start().await;
    let r = e.call(json!({"cmd":"update_rollback"})).await;
    assert_eq!(r, json!({"ok": false, "code": "failed", "error_code": "upd_leftover", "error": "上次升级没收拾干净：请手动删除 rapp.app 同目录的 .rapp-new.app，或 previous 里的 .rapp-old.backup / .rapp-old.app"}));
}

/// Final review I-2: after 回到上一版 the restarted older service must not fetch and install the
/// version it was rolled back from, even with checks and auto-update on.
#[tokio::test]
async fn rollback_is_not_undone_by_the_next_check() {
    let mut e = Env::new(Knobs { current: "0.5.0", cfg: json!({"check_updates": true}), ..Default::default() });
    make_app(&e.previous(), "prev");
    e.start().await;
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"update_rollback"})).await, json!({"ok": true}));
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "prev");

    // The older service starts: current 0.4.0, the manifest still says 0.5.0.
    e.start().await;
    let before = e.calls_of(DITTO).len();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(600);
    while tokio::time::Instant::now() < deadline {
        let u = e.update().await;
        assert!(!matches!(u["state"].as_str(), Some("downloading" | "ready" | "installing")), "{u}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let u = e.update().await;
    assert_eq!((&u["current"], &u["latest"], &u["dismissed"]), (&json!("0.4.0"), &json!("0.5.0"), &json!(true)), "{u}");
    assert_eq!(e.calls_of(DITTO).len(), before, "{:?}", e.calls_of(DITTO));
    e.no_restart_for(Duration::from_millis(100)).await;
}

#[tokio::test]
async fn update_logs_never_contain_urls() {
    let mut e = Env::new(Knobs::default());
    e.start().await;
    e.wait_restart().await;
    // The page the GUI may open is in status, never in the log.
    assert!(e.update().await["page"].as_str().is_some_and(|p| p.contains("example.invalid")));
    let text = std::fs::read_to_string(e.home.join("logs/service.log")).unwrap();
    assert!(text.contains("update_download"), "{text}");
    assert!(!text.contains("example.invalid") && !text.contains("https://"), "{text}");
}

#[tokio::test]
async fn set_update_persists() {
    let mut e = Env::new(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    e.start().await;
    assert_eq!(e.update().await["auto_update"], true);
    assert_eq!(e.call(json!({"cmd":"set_update","auto_update":false})).await, json!({"ok": true}));
    let cfg: Value = serde_json::from_slice(&std::fs::read(e.home.join("service.json")).unwrap()).unwrap();
    assert_eq!((&cfg["auto_update"], &cfg["check_updates"]), (&json!(false), &json!(false)), "{cfg}");
    let u = e.update().await;
    assert_eq!((&u["auto_update"], &u["check_updates"]), (&json!(false), &json!(false)), "{u}");
    assert_eq!(e.call(json!({"cmd":"set_update","check_updates":true})).await["ok"], true);
    assert_eq!(e.update().await["check_updates"], true);
}

/// Fix round 1, Important 1 (c): once the new version is going in, B's open is refused.
#[tokio::test]
async fn open_while_installing_is_refused() {
    let mut e = Env::new(Knobs::default());
    e.start().await;
    e.wait_restart().await;
    // In the real service the process exits now; here it stays, still `installing`.
    assert_eq!(e.update().await["state"], "installing");
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(e.svc()), json!({"op":"auth","password":PASSWORD,"name":"mbp"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r, json!({"ok": false, "error": "远端正在升级，请稍后再连"}));
    assert!(!host_log(e.bins.path()).contains("start com.example.echo"), "no rapp-host for it");
}

/// Fix round 1, Important 2: a refused apply must not use up the connection's close signal,
/// so the next apply on the same connection still waits for the GUI to go.
#[tokio::test]
async fn second_apply_on_one_connection_waits_for_close() {
    let mut e = Env::new(Knobs { new_dr: OTHER_DR, gui_wait: Duration::from_secs(5), ..Default::default() });
    e.start().await;
    e.wait_state("ready").await;
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    let no = json!({"ok": false, "error": "需要确认", "code": "needs_confirm"});
    assert_eq!(gui.call(json!({"cmd":"update_apply"})).await, no);
    let r = gui.call(json!({"cmd":"update_apply","confirm_signature_change":true})).await;
    assert_eq!(r, json!({"ok": true}));
    // The connection is still open: nothing goes in yet, although nobody else uses rapp.
    e.no_restart_for(Duration::from_millis(500)).await;
    assert_eq!(marker_of(&e.bundle), "current");
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "new");
}

/// U-4c: a dismiss that lands while a check holds the pipeline leaves `ready` in memory but the
/// version dismissed in the cache. Simulated deterministically by writing the cache directly:
/// the version must not install, and the state goes back to idle.
#[tokio::test]
async fn dismissed_in_cache_never_installs() {
    let mut e = Env::someone_at_the_mac(Knobs { cfg: json!({"check_updates": false}), ..Default::default() });
    e.start().await;
    e.call(json!({"cmd":"update_check"})).await;
    e.wait_state("ready").await;

    let p = e.home.join("update.json");
    let mut c: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    c["dismissed_version"] = json!("0.5.0");
    rapp_net::config::write_json(&p, &c).unwrap();
    e.hid_idle.store(u64::MAX, Ordering::SeqCst);
    e.no_restart_for(POLL * 6).await;
    assert_eq!(marker_of(&e.bundle), "current");
    assert_eq!(e.update().await["state"], "idle");
}

/// cli-update §5.1: the GUI reports its remote windows on its own connection.
#[tokio::test]
async fn gui_windows_is_acknowledged() {
    let mut e = Env::new(Knobs::default());
    e.start().await;
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"gui_windows","count":2})).await, json!({"ok": true}));
    assert_eq!(gui.call(json!({"cmd":"gui_windows"})).await["ok"], false);
}

/// Review I2: a bundle process quitting the GUI would not take away (an orphaned client) means
/// the GUI is never asked to go for an install that cannot happen.
#[tokio::test]
async fn stray_process_waits_without_quitting_the_gui() {
    let mut e = Env::new(Knobs::default());
    let b = s(&e.bundle);
    e.ps_extra.lock().unwrap().push(format!("  880     1 {b}/Contents/MacOS/rapp-client"));
    e.start().await;
    e.wait_log_wait("还有别的 rApp 进程开着").await;
    for _ in 0..4 {
        tokio::time::sleep(POLL).await;
        assert_eq!(e.update().await["quit_gui"], false);
    }
    assert_eq!(marker_of(&e.bundle), "current");
}

/// Review I1: an earlier failed check is not reported as the rollback's failure.
#[tokio::test]
async fn rollback_clears_an_earlier_failure() {
    let mut e = Env::new(Knobs { curl_code: 22, ..Default::default() });
    make_app(&e.previous(), "prev");
    e.start().await;
    e.wait_state("failed").await;
    let mut gui = Ipc::open(e.svc(), &e.home).await;
    assert_eq!(gui.call(json!({"cmd":"update_rollback"})).await, json!({"ok": true}));
    let u = e.update().await;
    assert_ne!(u["state"], "failed", "{u}");
    assert!(u["error"].is_null(), "{u}");
    drop(gui);
    e.wait_restart().await;
    assert_eq!(marker_of(&e.bundle), "prev");
}
