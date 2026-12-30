//! rapp-service (spec §2.3, §3) driven by a raw QUIC "B" and the IPC socket.

mod common;

use common::*;
use rapp_net::line::{read_json, write_json};
use rapp_net::quic::bi;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const APPS: &str = r#"[{"app":"com.example.echo","name":"Echo"},{"app":"com.apple.Safari","name":"Safari"}]"#;

/// What a service with the fake `rapp-term` says it can do.
fn caps(graphical: bool) -> Value {
    let mut c = json!({"graphical":graphical,"terminal":true,"ports":true});
    if cfg!(any(unix, windows)) {
        c["reply"] = json!(true);
    }
    // Picture sessions take `clip_set`.
    if graphical {
        c["clip_set"] = json!(true);
    }
    // Sessions' handed-over files go with terminals.
    c["res"] = json!(true);
    // So does `rapp term` from another device.
    c["term_cmd"] = json!(true);
    // Installed apps: graphical macOS and Windows hosts (Linux requires host permissions `platform: linux` + `applications: true`).
    if graphical && cfg!(any(target_os = "macos", windows)) {
        c["installed"] = json!(true);
        // The remote menu's "Paste" takes the controller's text: macOS and Windows picture sessions.
        c["clip_menu"] = json!(true);
    }
    c
}

fn apps() -> Value {
    serde_json::from_str(APPS).unwrap()
}

fn perms(screen_recording: bool, accessibility: bool) -> Value {
    json!({"screen_recording": screen_recording, "accessibility": accessibility})
}

/// What the fake `rapp-host` reports from now on.
fn set_perms(bins: &std::path::Path, v: &Value) {
    std::fs::write(bins.join("perms"), v.to_string()).unwrap();
}

/// Sends the worker token over an `open` stream and checks bytes go both ways.
async fn echo_through(s: &mut rapp_net::quic::BiStream, worker_token: &str) {
    let mut r = BufReader::new(s);
    r.get_mut().write_all(format!("{worker_token}\n").as_bytes()).await.unwrap();
    let mut line = String::new();
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, "ok\n");
    r.get_mut().write_all(b"hello bytes\n").await.unwrap();
    line.clear();
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, "hello bytes\n");
}

#[tokio::test]
async fn reports_status() {
    let a = service().await;
    assert_eq!(a.id.len(), 9);
    let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["ok"], true);
    assert_eq!(st["id"], a.id.as_str());
    assert_eq!(st["name"], "test-a");
    assert_eq!(st["password"], PASSWORD);
    assert!(st["lan_ids"].is_array());
    assert_eq!(st["port"], a.svc.port, "advertise the actual bound UDP port, not the IPC port");
    assert_eq!(
        (&st["relay"], &st["relay_error"], &st["relay_addr"], &st["has_key"]),
        (&json!("off"), &Value::Null, &Value::Null, &json!(false)),
        "{st}"
    );
    assert_eq!(st["fp"].as_str().unwrap().len(), 64);
    assert_eq!(st["permissions"], json!({"screen_recording":true,"accessibility":true}));
    assert_eq!(st["sessions"], json!([]));
    let cfg: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("service.json")).unwrap()).unwrap();
    assert_eq!(cfg["id"], a.id.as_str());

    let mut bad = Ipc::open_with(&a.svc, "nope").await;
    assert_eq!(bad.next().await["error"], "bad token");
    assert_eq!(bad.next().await, Value::Null);
}

#[tokio::test]
async fn first_start_generates_id_and_password() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    // Only the ports are preset (never the real 22028/22029); everything else is generated.
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"port":0,"ipc_port":0})).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let cfg: Value = serde_json::from_slice(&std::fs::read(home.path().join("service.json")).unwrap()).unwrap();
    assert_eq!(cfg["password"].as_str().unwrap().len(), 8);
    // The service picks its own ID.
    assert!(rapp_net::crypto::is_valid_id(cfg["id"].as_str().unwrap()));
    assert!(!cfg["name"].as_str().unwrap().is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for f in ["service.json", "ipc.token"] {
            let mode = std::fs::metadata(home.path().join(f)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{f}");
        }
    }
    #[cfg(windows)]
    for f in ["service.json", "ipc.token"] {
        assert_eq!(rapp_net::private::acl(&home.path().join(f)).unwrap(), rapp_net::private::private_acl().unwrap(), "{f}");
    }
    let st = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    // B reaches A by `id@ip`: one per local IPv4, port shown as it is not 22028.
    let want_tail = format!(":{}", svc.port);
    let lan_ids = st["lan_ids"].as_array().expect("lan_ids");
    for l in lan_ids {
        let l = l.as_str().unwrap();
        let (id, addr) = rapp_net::addr::split_host_ref(l).unwrap();
        assert_eq!(id, cfg["id"].as_str().unwrap());
        assert!(addr.unwrap().ends_with(&want_tail), "{l}");
    }
    let ips = rapp_net::addr::local_ipv4s();
    assert_eq!(lan_ids.len(), ips.len());
}

#[tokio::test]
async fn direct_auth_failures_and_lan_password() {
    let a = service().await;
    let ep = b_endpoint();
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":"wrong"})).await;
    assert_eq!(r, json!({"ok":false,"error":"bad password"}));
    let (c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"list_apps"})).await;
    assert_eq!(r["ok"], false);
    tokio::time::timeout(WAIT, c.closed()).await.expect("unauthenticated connection closed");
    // Loopback is a private source: password auth is accepted.
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    // The reply names the host, so B can check an `id@ip` it was given.
    assert_eq!(r, json!({"ok":true,"id":a.id,"name":"test-a"}));
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["apps"], apps());
}

#[tokio::test]
async fn open_splices_bytes_to_worker_and_kick_ends_it() {
    let a = service().await;
    let mut sub = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(sub.call(json!({"cmd":"subscribe"})).await, json!({"ok":true}));

    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let wt = r["token"].as_str().unwrap().to_string();
    echo_through(&mut s, &wt).await;
    assert!(host_log(a.bins.path()).contains("start com.example.echo"));

    assert_eq!(sub.next().await, json!({"event":"changed"}));
    let st = sub.call(json!({"cmd":"status"})).await;
    let sessions = st["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 1, "{st}");
    assert_eq!(sessions[0]["app"], "com.example.echo");
    assert_eq!(sessions[0]["path"], "lan");
    // A password connection declares no name; it is a viewing session, not a side one.
    assert_eq!(sessions[0]["name"], Value::Null);
    assert_eq!(sessions[0]["side"], false);
    assert!(sessions[0]["since"].as_u64().unwrap() > 1_700_000_000);
    let sid = sessions[0]["sid"].clone();

    // A second session on the same app reuses the worker.
    let mut s2 = bi(conn.open_bi().await.unwrap());
    write_json(&mut s2, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    assert_eq!(read_json(&mut s2).await.unwrap()["token"], wt.as_str());
    drop(s2);

    assert_eq!(sub.call(json!({"cmd":"kick","sid":sid})).await, json!({"ok":true}));
    let mut rest = Vec::new();
    let n = tokio::time::timeout(WAIT, s.read_to_end(&mut rest)).await.expect("stream ended");
    let _ = n; // either EOF or reset is fine
    assert_eq!(sub.call(json!({"cmd":"kick","sid":999})).await["ok"], false);
    assert_eq!(host_log(a.bins.path()).matches("start ").count(), 1);
}

#[tokio::test]
async fn open_unknown_worker_binary_is_an_error() {
    let a = service().await;
    std::fs::remove_file(a.bins.path().join(format!("rapp-host{}", std::env::consts::EXE_SUFFIX))).unwrap();
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let r = req(&conn, json!({"op":"open","app":"com.example.echo"})).await;
    assert_eq!(r["ok"], false);
}

#[tokio::test]
async fn idle_worker_gets_stdin_closed() {
    let a = service_with_idle(Duration::from_millis(300)).await;
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let wt = read_json(&mut s).await.unwrap()["token"].as_str().unwrap().to_string();
    echo_through(&mut s, &wt).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!host_log(a.bins.path()).contains("exit"), "busy worker must stay");
    s.writer_mut().finish().unwrap();
    drop(s);
    let deadline = tokio::time::Instant::now() + WAIT;
    while !host_log(a.bins.path()).contains("exit com.example.echo") {
        assert!(tokio::time::Instant::now() < deadline, "idle worker not closed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The next open starts a fresh worker.
    let r = req(&conn, json!({"op":"open","app":"com.example.echo"})).await;
    assert_eq!(r["ok"], true);
    assert_ne!(r["token"], wt.as_str());
}

#[tokio::test]
async fn set_password_via_ipc() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_password","password":"new-pass"})).await, json!({"ok":true}));
    let ep = b_endpoint();
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":"new-pass"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["error"], "bad password");
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!(st["password"], "new-pass");
    let cfg: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("service.json")).unwrap()).unwrap();
    assert_eq!(cfg["password"], "new-pass");
    assert!(cfg.get("relay").is_none());
}

/// 本机名 from the overview: put on one line (name-line: a line break or other control character is a space) and
/// trimmed, saved, shown in `status` and given to devices at once; a name that is empty after that, or overlong, is
/// refused and changes nothing.
#[tokio::test]
async fn set_name_via_ipc() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_name","name":"  书房 Mac  "})).await, json!({"ok":true}));
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["name"], "书房 Mac");
    let cfg: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("service.json")).unwrap()).unwrap();
    assert_eq!(cfg["name"], "书房 Mac");
    let ep = b_endpoint();
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r, json!({"ok":true,"id":a.id,"name":"书房 Mac"}));
    // The rule is the center's (`clean_device_name`, shared samples): bidi marks are allowed there.
    for bad in [json!(""), json!("   "), json!(" \n\u{2028}\t "), json!("微".repeat(65)), json!(null)] {
        let r = ipc.call(json!({"cmd":"set_name","name":bad})).await;
        assert_eq!(r, json!({"ok":false,"error":"bad name"}), "{bad}");
    }
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["name"], "书房 Mac");
    // A line break is not refused: it is saved as a space.
    assert_eq!(ipc.call(json!({"cmd":"set_name","name":"a\nb"})).await, json!({"ok":true}));
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["name"], "a b");
    let cfg: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("service.json")).unwrap()).unwrap();
    assert_eq!(cfg["name"], "a b");
    assert_eq!(ipc.call(json!({"cmd":"set_name","name":"微".repeat(64)})).await, json!({"ok":true}));
}

#[tokio::test]
async fn old_service_json_with_relay_fields_still_loads() {
    // A 0.5.5 service.json: relay1's address and operator key, and a secret that 0.6 no longer uses.
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let old_key = "k3y-from-0.5.5";
    std::fs::write(
        home.path().join("service.json"),
        json!({"relay":"203.0.113.7:21116","key":old_key,"id":"123456789","secret":"ab".repeat(32),
               "name":"old-a","password":"pw12","port":0,"ipc_port":0})
        .to_string(),
    )
    .unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let st = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    assert_eq!((&st["id"], &st["name"], &st["password"]), (&json!("123456789"), &json!("old-a"), &json!("pw12")));
    // relay1's key is not a 0.6 key: it goes, and the relay with it.
    assert_eq!((&st["relay_addr"], &st["has_key"], &st["relay"]), (&Value::Null, &json!(false), &json!("off")));
    assert_eq!(ipc_once(&svc, home.path(), json!({"cmd":"show_key"})).await, json!({"ok":true,"key":null}));
    let cfg = service_json_value(home.path());
    assert!(cfg.get("relay").is_none() && cfg.get("key").is_none() && cfg.get("secret").is_none(), "{cfg}");
    let ev = wait_log(home.path(), "relay_legacy_dropped", |_| true).await;
    assert!(!ev.to_string().contains("203.0.113.7"), "{ev}");
    let log = std::fs::read_to_string(home.path().join("logs/service.log")).unwrap();
    assert!(!log.contains(old_key), "the log has the old key");
}

#[tokio::test]
async fn token_only_auth_from_an_old_b_is_refused() {
    let a = service().await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), rapp_net::quic::ALPN_PEER).await;
    let r = req(&conn, json!({"op":"auth","token":"t"})).await;
    assert_eq!(r["error"], "auth required");
    wait_log(a.home.path(), "auth_fail", |_| true).await;
}

#[tokio::test]
async fn permissions_command_checks_and_prompts() {
    let a = service().await;
    set_perms(a.bins.path(), &perms(false, true));
    let mut sub = Ipc::open(&a.svc, a.home.path()).await;
    sub.call(json!({"cmd":"subscribe"})).await;

    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let r = ipc.call(json!({"cmd":"permissions"})).await;
    assert_eq!(r, json!({"ok":true,"permissions":perms(false, true)}));
    assert_eq!(sub.next().await, json!({"event":"changed"}));
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["permissions"], perms(false, true));
    assert!(!host_log(a.bins.path()).contains("check --prompt"));

    let r = ipc.call(json!({"cmd":"permissions","prompt":true})).await;
    assert_eq!(r["permissions"], perms(false, true));
    assert!(host_log(a.bins.path()).contains("check --prompt"));
}

type Tccutil = Box<dyn Fn(&[String]) -> rapp_update::runner::Out + Send + Sync>;

/// A service whose runner scripts `/usr/bin/tccutil` with `tccutil` (None: not installed).
async fn with_tccutil(
    tccutil: Option<Tccutil>,
    bins: &std::path::Path,
) -> (rapp_service::Service, tempfile::TempDir, std::sync::Arc<rapp_update::fake::FakeRunner>) {
    let home = tempfile::tempdir().unwrap();
    service_json(home.path());
    let mut runner = rapp_update::fake::FakeRunner::new();
    if let Some(f) = tccutil {
        runner = runner.on(rapp_update::runner::TCCUTIL, f);
    }
    let runner = std::sync::Arc::new(runner);
    let svc = start_service_with(home.path(), bins, runner.clone(), None).await;
    (svc, home, runner)
}

fn tccutil_calls(r: &rapp_update::fake::FakeRunner) -> Vec<Vec<String>> {
    r.calls().into_iter().filter(|(p, _)| p == rapp_update::runner::TCCUTIL).map(|(_, a)| a).collect()
}

#[cfg(not(any(target_os = "linux", windows)))]
fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[tokio::test]
#[cfg(not(any(target_os = "linux", windows)))]
async fn permissions_reset_runs_tccutil_for_rapp_only() {
    let bins = bins();
    set_perms(bins.path(), &perms(true, true));
    let b = bins.path().to_path_buf();
    let (svc, home, runner) = with_tccutil(
        Some(Box::new(move |_| {
            set_perms(&b, &perms(false, false));
            rapp_update::runner::Out::ok("")
        })),
        bins.path(),
    )
    .await;
    let r = ipc_once(&svc, home.path(), json!({"cmd":"permissions_reset"})).await;
    assert_eq!(
        r,
        json!({"ok":true,"screen_recording_reset":true,"accessibility_reset":true,"permissions":perms(false, false)})
    );
    assert_eq!(
        tccutil_calls(&runner),
        vec![strs(&["reset", "ScreenCapture", "com.rapphub.rapp"]), strs(&["reset", "Accessibility", "com.rapphub.rapp"])]
    );
    assert!(host_log(bins.path()).contains("check --prompt"));
    let ev = wait_log(home.path(), "permissions_reset", |_| true).await;
    assert_eq!(
        ev.as_object().unwrap().keys().filter(|k| !["ts", "lvl", "ev"].contains(&k.as_str())).count(),
        0,
        "{ev}"
    );
}

#[tokio::test]
#[cfg(not(any(target_os = "linux", windows)))]
async fn accessibility_reset_failure_is_reported() {
    let bins = bins();
    set_perms(bins.path(), &perms(true, true));
    let b = bins.path().to_path_buf();
    let (svc, home, _) = with_tccutil(
        Some(Box::new(move |a| {
            if a[1] == "ScreenCapture" {
                set_perms(&b, &perms(false, true));
            }
            rapp_update::runner::Out::ok("")
        })),
        bins.path(),
    )
    .await;
    let r = ipc_once(&svc, home.path(), json!({"cmd":"permissions_reset"})).await;
    assert_eq!((&r["screen_recording_reset"], &r["accessibility_reset"]), (&json!(true), &json!(false)), "{r}");
    assert_eq!(r["permissions"], perms(false, true));
}

#[tokio::test]
async fn tccutil_missing_reports_false() {
    let bins = bins();
    set_perms(bins.path(), &perms(true, true));
    let (svc, home, runner) = with_tccutil(None, bins.path()).await;
    let r = ipc_once(&svc, home.path(), json!({"cmd":"permissions_reset"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!((&r["screen_recording_reset"], &r["accessibility_reset"]), (&json!(false), &json!(false)), "{r}");
    if cfg!(any(target_os = "linux", windows)) {
        assert!(tccutil_calls(&runner).is_empty());
        assert!(!host_log(bins.path()).contains("check --prompt"));
    } else {
        assert!(host_log(bins.path()).contains("check --prompt"));
    }
}

/// Windows has no tccutil: even one the runner would answer is never called.
#[tokio::test]
#[cfg(windows)]
async fn permissions_reset_never_runs_tccutil_on_windows() {
    let bins = bins();
    set_perms(bins.path(), &perms(true, true));
    let (svc, home, runner) =
        with_tccutil(Some(Box::new(|_| rapp_update::runner::Out::ok(""))), bins.path()).await;
    let r = ipc_once(&svc, home.path(), json!({"cmd":"permissions_reset"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!((&r["screen_recording_reset"], &r["accessibility_reset"]), (&json!(false), &json!(false)), "{r}");
    assert!(tccutil_calls(&runner).is_empty());
    assert!(!host_log(bins.path()).contains("check --prompt"));
}

#[tokio::test]
async fn failed_check_keeps_last_known_permissions() {
    let a = service().await;
    set_perms(a.bins.path(), &perms(true, false));
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"permissions"})).await["permissions"], perms(true, false));
    std::fs::write(a.bins.path().join("perms"), "broken").unwrap();
    assert_eq!(ipc.call(json!({"cmd":"permissions"})).await["permissions"], perms(true, false));
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["permissions"], perms(true, false));
}

#[tokio::test]
async fn list_apps_reports_and_stores_permissions() {
    let a = service().await;
    set_perms(a.bins.path(), &perms(true, false));
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let r = req(&conn, json!({"op":"list_apps"})).await;
    // What this machine is: a dev box may be Omarchy, so any of the four a service reports.
    let os = r["os"].as_str().unwrap_or_default().to_owned();
    assert!(["macos", "windows", "linux", "omarchy"].contains(&os.as_str()), "{r}");
    assert_eq!(r, json!({"ok":true,"apps":apps(),"permissions":perms(true, false),"capabilities":caps(true),"os":os,"version":env!("CARGO_PKG_VERSION")}));
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["permissions"], perms(true, false));
}

/// `list_installed` (plan 2026-12-04-rapp-installed-apps): the host's list as it gave it, read once a minute.
#[tokio::test]
async fn list_installed_is_kept_a_minute() {
    let a = service().await;
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let want = json!([{"app":"com.example.notes","name":"Notes","uses":3,"last":100},{"app":"com.example.echo","name":"Echo"}]);
    let r = req(&conn, json!({"op":"list_installed"})).await;
    assert_eq!(r, json!({"ok":true,"apps":want}));
    let r = req(&conn, json!({"op":"list_installed"})).await;
    assert_eq!(r["apps"], want);
    let runs = std::fs::read_to_string(a.bins.path().join("installed.log")).unwrap();
    assert_eq!(runs.lines().count(), 1, "{runs}");
}

#[tokio::test]
async fn resident_appears_only_with_the_argument() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    set_perms(bins.path(), &perms(true, true));
    let svc = rapp_service::Service::start(rapp_service::Opts {
        home: home.path().to_path_buf(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.path().join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(common::fake_load()),
        ai_usage: None,
        host: None,
        resident: Some(rapp_service::Resident::User),
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&svc), json!({"op":"auth","password":PASSWORD})).await;
    let r = req(&conn, json!({"op":"list_apps"})).await;
    assert_eq!(r["resident"], "user");
    assert!(r.get("prelogin").is_none());
    let st = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["resident"], "user");
    assert!(st.get("prelogin").is_none());
}

#[tokio::test]
async fn open_without_permission_says_so_and_rechecks() {
    let a = service().await;
    set_perms(a.bins.path(), &perms(false, false));
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let r = req(&conn, json!({"op":"open","app":"com.example.echo"})).await;
    assert_eq!(r["ok"], false);
    let e = r["error"].as_str().unwrap();
    assert!(e.contains("missing permission: Screen Recording, Accessibility"), "{e}");
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["permissions"], perms(false, false));
}

// ---- observability (spec §4.1, §6) ----

/// Opens `app` on an authenticated direct connection and pushes bytes through it.
async fn open_echo(conn: &quinn::Connection) -> (rapp_net::quic::BiStream, String) {
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let wt = r["token"].as_str().unwrap().to_string();
    echo_through(&mut s, &wt).await;
    (s, wt)
}

#[tokio::test]
async fn logs_who_connected_what_they_opened_and_how_it_ended() {
    let a = service().await;
    let home = a.home.path();
    assert_eq!(ipc_once(&a.svc, home, json!({"cmd":"set_auto_lock","on":false})).await["ok"], true);
    let ep = b_endpoint();
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":"wrong-pw","name":"mbp"})).await;
    assert_eq!(r["ok"], false);
    let fail = wait_log(home, "auth_fail", |_| true).await;
    assert_eq!(fail["lvl"], "warn");
    assert_eq!(fail["reason"], "bad password");
    assert_eq!(fail["name"], "mbp");
    assert_eq!(fail["path"], "lan");
    assert!(fail["peer"].as_str().unwrap().starts_with("127.0.0.1:"), "{fail}");

    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD,"name":"mbp"})).await;
    let (s, wt) = open_echo(&conn).await;
    let req = wait_log(home, "request", |v| v["op"] == "open").await;
    assert_eq!((&req["app"], &req["result"], &req["name"]), (&json!("com.example.echo"), &json!("ok"), &json!("mbp")));
    let start = wait_log(home, "session_start", |_| true).await;
    let sid = start["sid"].clone();
    assert_eq!(
        (&start["app"], &start["path"], &start["name"]),
        (&json!("com.example.echo"), &json!("lan"), &json!("mbp"))
    );
    // The worker's stderr text and its transfer event, tagged with the session.
    let host_line = wait_log(home, "log", |v| v["src"] == "host").await;
    assert_eq!(host_line["app"], "com.example.echo");
    assert!(host_line["msg"].as_str().unwrap().contains("serving"), "{host_line}");
    let t = wait_log(home, "transfer", |_| true).await;
    assert_eq!((&t["sid"], &t["kind"], &t["bytes"], &t["name"]), (&sid, &json!("files"), &json!(5), &json!("a.txt")));

    assert_eq!(ipc_once(&a.svc, home, json!({"cmd":"kick","sid":sid})).await["ok"], true);
    wait_log(home, "kick", |v| v["sid"] == sid).await;
    let end = wait_log(home, "session_end", |_| true).await;
    assert_eq!(end["sid"], sid);
    assert_eq!(end["reason"], "kicked");
    assert_eq!(end["name"], "mbp");
    // B sent its worker token plus "hello bytes\n"; the worker sent "ok\n" plus the echo.
    assert!(end["up"].as_u64().unwrap() > 0 && end["down"].as_u64().unwrap() > 0, "{end}");
    assert!(end["secs"].is_u64(), "{end}");
    drop(s);

    // A refused open is in 访问记录; a successful one is not (its session lines are).
    set_perms(a.bins.path(), &perms(false, true));
    assert!(req_open_fails(&conn).await);
    wait_log(home, "request", |v| v["result"] != "ok").await;

    let h = ipc_once(&a.svc, home, json!({"cmd":"history","limit":10})).await;
    assert_eq!(h["ok"], true, "{h}");
    let evs: Vec<&str> = h["events"].as_array().unwrap().iter().map(|e| e["ev"].as_str().unwrap()).collect();
    assert_eq!(evs, ["request", "session_end", "session_start", "auth_fail"], "{h}");
    let h = ipc_once(&a.svc, home, json!({"cmd":"history","limit":2})).await;
    assert_eq!(h["events"].as_array().unwrap().len(), 2);

    let st = ipc_once(&a.svc, home, json!({"cmd":"status"})).await;
    assert_eq!(st["log_dir"], home.join("logs").to_str().unwrap());

    // Never a secret in the log (spec §0).
    let ipc_token = std::fs::read_to_string(home.join("ipc.token")).unwrap();
    let text = std::fs::read_to_string(home.join("logs").join("service.log")).unwrap();
    for secret in [PASSWORD, "wrong-pw", wt.as_str(), ipc_token.trim()] {
        assert!(!text.contains(secret), "{secret:?} in service.log:\n{text}");
    }
}

/// Opens an app with no worker yet, so the (fake) host's permission check decides.
async fn req_open_fails(conn: &quinn::Connection) -> bool {
    req(conn, json!({"op":"open","app":"com.apple.Safari"})).await["ok"] == false
}

#[tokio::test]
async fn logs_start_and_worker_exit() {
    let a = service_with_idle(Duration::from_millis(200)).await;
    let start = wait_log(a.home.path(), "service_start", |_| true).await;
    assert_eq!(start["port"], a.svc.port);
    assert_eq!(start["id"], a.id.as_str());
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let (mut s, _) = open_echo(&conn).await;
    s.writer_mut().finish().unwrap();
    drop(s);
    let end = wait_log(a.home.path(), "session_end", |_| true).await;
    assert_eq!(end["reason"], "closed");
    assert!(end.get("name").is_none(), "{end}");
    let exit = wait_log(a.home.path(), "worker_exit", |_| true).await;
    assert_eq!(
        (&exit["app"], &exit["code"], &exit["reason"]),
        (&json!("com.example.echo"), &json!(0), &json!("stdin closed"))
    );
}

#[tokio::test]
async fn oversized_launchd_log_is_emptied_at_start() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let logs = home.path().join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("launchd.log"), vec![b'x'; 5 * 1024 * 1024 + 1]).unwrap();
    let _svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!(std::fs::metadata(logs.join("launchd.log")).unwrap().len(), 0);
}

// ---- review fixes (O7) ----

#[tokio::test]
async fn a_host_refusal_is_in_history_as_rejected() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    assert_eq!(read_json(&mut s).await.unwrap()["ok"], true);
    // The worker refuses B's hello (here: the wrong worker token).
    s.write_all(b"not-the-token\n").await.unwrap();
    let start = wait_log(home, "session_start", |_| true).await;
    wait_log(home, "rejected", |_| true).await;
    let h = ipc_once(&a.svc, home, json!({"cmd":"history","limit":10})).await;
    let rej = h["events"].as_array().unwrap().iter().find(|e| e["ev"] == "rejected").cloned();
    let rej = rej.unwrap_or_else(|| panic!("no rejected in {h}"));
    assert_eq!((&rej["sid"], &rej["reason"]), (&start["sid"], &json!("bad token")));
}

#[tokio::test]
async fn a_self_declared_name_is_cleaned_and_capped() {
    let a = service().await;
    let ep = b_endpoint();
    let dirty = format!("\u{202e}mb\np{}", "a".repeat(1000));
    let (_c, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":"wrong","name":dirty})).await;
    assert_eq!(r["ok"], false);
    let fail = wait_log(a.home.path(), "auth_fail", |_| true).await;
    // On one line (name-line): the bidi mark goes, the line break is a space; then 64 characters.
    assert_eq!(fail["name"], format!("mb p{}", "a".repeat(60)));
}

#[tokio::test]
async fn a_malformed_auth_line_is_logged_as_an_attempt() {
    let a = service().await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), rapp_net::quic::ALPN_PEER).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    s.write_all(b"not json\n").await.unwrap();
    let fail = wait_log(a.home.path(), "auth_fail", |_| true).await;
    assert_eq!(fail["reason"], "bad request");
}

#[tokio::test]
async fn stopping_the_service_ends_open_sessions_in_the_log() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD,"name":"mbp"})).await;
    let (_s, _) = open_echo(&conn).await;
    let start = wait_log(home, "session_start", |_| true).await;
    a.svc.stop();
    let end = wait_log(home, "session_end", |_| true).await;
    assert_eq!((&end["sid"], &end["reason"], &end["name"]), (&start["sid"], &json!("service stopped"), &json!("mbp")));
    wait_log(home, "service_stop", |_| true).await;
    // The aborted splice does not write a second end line.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(log_events(home).iter().filter(|e| e["ev"] == "session_end").count(), 1);
}

#[cfg(unix)]
#[tokio::test]
async fn launchd_log_is_made_private_at_start() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("logs");
    std::fs::create_dir(&logs).unwrap();
    let launchd = logs.join("launchd.log");
    std::fs::write(&launchd, "old panic\n").unwrap();
    std::fs::set_permissions(&launchd, std::fs::Permissions::from_mode(0o644)).unwrap();
    let bins = bins();
    service_json(home.path());
    let _svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!(std::fs::metadata(&launchd).unwrap().permissions().mode() & 0o777, 0o600);
}

// ---- several B devices (multi-client plan, Task 4) ----

/// A direct LAN connection that calls itself `name`.
async fn b_named(ep: &quinn::Endpoint, a: &TestService, name: &str) -> quinn::Connection {
    let (conn, r) = direct(ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD,"name":name})).await;
    assert_eq!(r["ok"], true, "{r}");
    conn
}

/// Opens `app` and pushes the worker token plus a line through it.
async fn open_app(conn: &quinn::Connection, app: &str) -> rapp_net::quic::BiStream {
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":app})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    echo_through(&mut s, r["token"].as_str().unwrap()).await;
    s
}

/// Sends one line to the (fake) worker and reads its echo.
async fn say(s: &mut rapp_net::quic::BiStream, line: &str) {
    let sent = format!("{line}\n");
    s.write_all(sent.as_bytes()).await.unwrap();
    let mut back = vec![0; sent.len()];
    tokio::time::timeout(WAIT, s.read_exact(&mut back)).await.expect("echo").unwrap();
    assert_eq!(back, sent.as_bytes());
}

/// The worker stdin lines the fake host logged for `app`, parsed.
fn stdin_lines(bins: &std::path::Path, app: &str) -> Vec<Value> {
    let prefix = format!("stdin {app} ");
    host_log(bins).lines().filter_map(|l| l.strip_prefix(&prefix)).map(|l| serde_json::from_str(l).unwrap()).collect()
}

async fn wait_until(what: &str, f: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !f() {
        assert!(tokio::time::Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn takeover_logs_the_old_session_as_taken_over_by_the_new_device() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    let mut s1 = open_app(&one, "com.example.echo").await;
    let first_sid = wait_log(home, "session_start", |v| v["name"] == "b-one").await["sid"].clone();
    let _s2 = open_app(&two, "com.example.echo").await;
    let second_sid = wait_log(home, "session_start", |v| v["name"] == "b-two").await["sid"].clone();
    // The worker heard each device's name before that device got its `ok`.
    let peers = stdin_lines(a.bins.path(), "com.example.echo");
    let names: Vec<&Value> = peers.iter().filter(|v| v["cmd"] == "peer").map(|v| &v["name"]).collect();
    assert_eq!(names, [&json!("b-one"), &json!("b-two")], "{peers:?}");
    assert!(peers.iter().all(|v| v["port"].as_u64().is_some_and(|p| p > 0)), "{peers:?}");

    // The worker closed the old connection; old B sees EOF and closes its side, as a real B does.
    let mut rest = Vec::new();
    tokio::time::timeout(WAIT, s1.read_to_end(&mut rest)).await.expect("old session ended").unwrap();
    s1.writer_mut().finish().unwrap();
    let end = wait_log(home, "session_end", |v| v["sid"] == first_sid).await;
    assert_eq!((&end["reason"], &end["by"], &end["name"]), (&json!("taken over"), &json!("b-two"), &json!("b-one")));
    let start = wait_log(home, "session_start", |v| v["sid"] == second_sid).await;
    assert_eq!(start["name"], "b-two");
    let h = ipc_once(&a.svc, home, json!({"cmd":"history","limit":10})).await;
    let evs = h["events"].as_array().unwrap();
    assert!(
        evs.iter().any(|e| e["ev"] == "session_end" && e["sid"] == first_sid && e["reason"] == "taken over"),
        "{h}"
    );
}

#[tokio::test]
async fn a_peek_at_an_app_in_use_names_who_and_leaves_it_alone() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    let mut s1 = open_app(&one, "com.example.echo").await;
    wait_log(home, "session_start", |v| v["name"] == "b-one").await;
    let r = req(&two, json!({"op":"peek","app":"com.example.echo","rules":"{}"})).await;
    assert_eq!(r["in_use"]["name"], "b-one", "{r}");
    // Nothing went to the worker and the session goes on.
    let stdin = stdin_lines(a.bins.path(), "com.example.echo");
    assert!(stdin.iter().all(|v| v["cmd"] != "probe"), "{stdin:?}");
    say(&mut s1, "still here").await;
    // Nobody on it, and no rules: nothing to learn, nothing opened.
    let r = req(&two, json!({"op":"peek","app":"com.example.other"})).await;
    assert_eq!(r, json!({"ok": true}), "{r}");
    // A look writes nothing in 访问记录.
    assert!(log_events(home).iter().all(|e| e["op"] != "peek"), "{:?}", log_events(home));
}

#[tokio::test]
async fn takeover_is_recorded_even_when_old_b_resets_its_stream() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    let mut s1 = open_app(&one, "com.example.echo").await;
    let first_sid = wait_log(home, "session_start", |v| v["name"] == "b-one").await["sid"].clone();
    let _s2 = open_app(&two, "com.example.echo").await;
    // Old B is still sending when the worker drops it: it resets instead of finishing.
    s1.writer_mut().reset(0u32.into()).unwrap();
    s1.reader_mut().stop(0u32.into()).unwrap();
    let end = wait_log(home, "session_end", |v| v["sid"] == first_sid).await;
    assert_eq!((&end["reason"], &end["by"]), (&json!("taken over"), &json!("b-two")), "{end}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(log_events(home).iter().filter(|e| e["ev"] == "session_end").count(), 1);
}

#[tokio::test]
async fn input_on_one_app_tells_other_apps_to_yield() {
    let a = service().await;
    let ep = b_endpoint();
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    let mut echo = open_app(&one, "com.example.echo").await;
    let _safari = open_app(&two, "com.apple.Safari").await;
    let want = json!({"cmd":"yield","by":"b-one"});
    let yields = || stdin_lines(a.bins.path(), "com.apple.Safari").into_iter().filter(|v| *v == want).count();
    say(&mut echo, "input").await;
    wait_until("first yield", || yields() == 1).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    say(&mut echo, "input").await;
    wait_until("second yield", || yields() == 2).await;
    // Whole line as serde_json writes it.
    let line = format!("stdin com.apple.Safari {want}");
    assert_eq!(host_log(a.bins.path()).lines().filter(|l| *l == line).count(), 2);
    assert!(stdin_lines(a.bins.path(), "com.example.echo").iter().all(|v| v["cmd"] != "yield"));
}

#[tokio::test]
async fn same_device_does_not_yield_to_itself() {
    let a = service().await;
    let ep = b_endpoint();
    let one = b_named(&ep, &a, "b-one").await;
    let mut echo = open_app(&one, "com.example.echo").await;
    let _safari = open_app(&one, "com.apple.Safari").await;
    say(&mut echo, "input").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let log = host_log(a.bins.path());
    assert!(log.contains("stdin com.apple.Safari"), "{log}");
    assert!(!log.contains(r#""cmd":"yield""#), "{log}");
}

#[tokio::test]
async fn input_on_an_app_without_a_live_session_yields_to_nobody() {
    let a = service().await;
    let ep = b_endpoint();
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    // echo has only a side connection (not a live session); Safari has a live one.
    let mut echo = bi(one.open_bi().await.unwrap());
    write_json(&mut echo, &json!({"op":"open","app":"com.example.echo","side":true})).await.unwrap();
    let r = read_json(&mut echo).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    echo_through(&mut echo, r["token"].as_str().unwrap()).await;
    let _safari = open_app(&two, "com.apple.Safari").await;
    say(&mut echo, "input").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let log = host_log(a.bins.path());
    assert!(log.contains("stdin com.apple.Safari"), "{log}");
    assert!(!log.contains(r#""cmd":"yield""#), "{log}");
}

#[tokio::test]
async fn input_blocked_is_logged_once_a_minute_without_content() {
    let a = service().await;
    let home = a.home.path();
    let ep = b_endpoint();
    let one = b_named(&ep, &a, "b-one").await;
    let mut s = open_app(&one, "com.example.echo").await;
    let sid = wait_log(home, "session_start", |_| true).await["sid"].clone();
    say(&mut s, "blocked b-two").await;
    say(&mut s, "blocked b-two").await;
    let v = wait_log(home, "input_blocked", |_| true).await;
    let mut keys: Vec<&str> =
        v.as_object().unwrap().keys().map(String::as_str).filter(|k| !["ts", "lvl", "ev"].contains(k)).collect();
    keys.sort();
    assert_eq!(keys, ["app", "by", "sid"], "{v}");
    assert_eq!((&v["app"], &v["sid"], &v["by"]), (&json!("com.example.echo"), &sid, &json!("b-two")));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(log_events(home).iter().filter(|e| e["ev"] == "input_blocked").count(), 1);
    let h = ipc_once(&a.svc, home, json!({"cmd":"history","limit":10})).await;
    assert!(h["events"].as_array().unwrap().iter().any(|e| e["ev"] == "input_blocked"), "{h}");
}

#[tokio::test]
async fn service_with_a_data_dir_writes_its_device_json_and_no_git() {
    let (dir, bins) = (tempfile::tempdir().unwrap(), bins());
    let root = dir.path().join("rapp");
    rapp_net::datadir::prepare(&root, &dir.path().join("no-legacy")).unwrap();
    let home = rapp_net::config::local(&root);
    service_json(&home);
    let svc = rapp_service::Service::start(rapp_service::Opts {
        home: home.clone(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: dir.path().join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: Some(root.clone()),
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(common::fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let id = ipc_once(&svc, &home, json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    let shown = std::fs::read_to_string(root.join("devices").join(&id).join("device.json")).unwrap().to_lowercase();
    assert!(shown.contains("test-a"), "{shown}");
    for word in ["password", "secret", "key"] {
        assert!(!shown.contains(word), "{word} in device.json");
    }
    // rapp no longer keeps the data root in git (center-sync spec §7.8).
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!root.join(".git").exists() && !root.join(".gitignore").exists());
    svc.stop();
}

// ---- relay and key settings, rapp/2 (relay device plan 2a, Task 4) ----

fn new_key() -> rapp_wire::Key {
    rapp_wire::Key::new_local()
}

fn id_of(dir: &std::path::Path) -> rapp_wire::Identity {
    rapp_wire::Identity::load_or_create(dir, "device").unwrap()
}

fn service_json_value(home: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join("service.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn set_relay_saves_and_masks() {
    let a = service().await;
    let key = new_key().to_string();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let r = ipc.call(json!({"cmd":"set_relay","relay":"vps:22026","key":key})).await;
    assert_eq!(r, json!({"ok":true}));
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!(
        (&st["relay_addr"], &st["has_key"], &st["relay"]),
        (&json!("vps:22026"), &json!(true), &json!("connecting"))
    );
    assert!(!st.to_string().contains(&key), "status leaks the key: {st}");
    assert_eq!(ipc.call(json!({"cmd":"show_key"})).await, json!({"ok":true,"key":key}));
    let cfg = service_json_value(a.home.path());
    assert_eq!((&cfg["relay"], &cfg["key"]), (&json!("vps:22026"), &json!(key)));
    // Empty clears both; show_key then says null.
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":""})).await, json!({"ok":true}));
    assert_eq!(ipc.call(json!({"cmd":"show_key"})).await, json!({"ok":true,"key":null}));
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!((&st["relay_addr"], &st["has_key"]), (&Value::Null, &json!(false)));
    let cfg = service_json_value(a.home.path());
    assert!(cfg.get("relay").is_none() && cfg.get("key").is_none(), "{cfg}");
}

#[tokio::test]
async fn set_relay_rejects_bad_key_and_bad_address() {
    let a = service().await;
    let key = new_key().to_string();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"vps:22026","key":key})).await["ok"], true);
    let before = std::fs::read(a.home.path().join("service.json")).unwrap();
    let r = ipc.call(json!({"cmd":"set_relay","relay":"other:22026","key":"rappxyz"})).await;
    assert_eq!(r, json!({"ok":false,"error":"bad key"}));
    for bad in ["nocolon", "host:0", "host:70000", "host:abc", ":22026", "host:"] {
        let r = ipc.call(json!({"cmd":"set_relay","relay":bad,"key":key})).await;
        assert_eq!(r, json!({"ok":false,"error":"bad address"}), "{bad}");
    }
    assert_eq!(std::fs::read(a.home.path().join("service.json")).unwrap(), before);
}

#[tokio::test]
async fn rapp2_same_key_pairs() {
    let a = service().await;
    let key = new_key();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await;

    let b_dir = tempfile::tempdir().unwrap();
    let b = id_of(b_dir.path());
    let conn = dial2(a_addr(&a.svc), &b).await;
    let r = req2(&conn, &b, &a.id, Some(&key), json!({"op":"list_apps"})).await.unwrap();
    assert_eq!(r["apps"], apps());
    let paired: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("paired.json")).unwrap()).unwrap();
    assert_eq!((&paired[0]["fp"], &paired[0]["name"]), (&json!(b.fp.to_string()), &json!("test-b")));
    let t = wait_log(a.home.path(), "trust", |v| v["result"] == "logged_in").await;
    assert_eq!((&t["fp"], &t["name"], &t["path"]), (&json!(b.fp.to_string()), &json!("test-b"), &json!("lan")));

    // An open on a later stream of the same connection: the session shows the path.
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"open","app":"com.example.echo"})).await.unwrap();
    let r = read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!(st["sessions"][0]["path"], "lan");

    // Next time the stored fingerprint is enough: no key on either side.
    let conn2 = dial2(a_addr(&a.svc), &b).await;
    let r = req2(&conn2, &b, &a.id, None, json!({"op":"list_apps"}));
    // B has no key and no stored host fp, so it cannot accept A's reply; A did accept B though.
    assert!(r.await.is_err());
    wait_log(a.home.path(), "trust", |v| v["result"] == "known").await;
}

#[tokio::test]
async fn rapp2_without_cert_is_refused() {
    let a = service().await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), rapp_wire::tls::ALPN_DEVICE).await;
    tokio::time::timeout(WAIT, conn.closed()).await.expect("connection closed");
    let t = wait_log(a.home.path(), "trust", |v| v["result"] == "refused").await;
    assert!(t["reason"].as_str().is_some_and(|r| !r.is_empty()), "{t}");
}

#[tokio::test]
async fn rapp2_different_key_refused() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    ipc.call(json!({"cmd":"set_relay","relay":"","key":new_key().to_string()})).await;
    let b_dir = tempfile::tempdir().unwrap();
    let b = id_of(b_dir.path());
    let conn = dial2(a_addr(&a.svc), &b).await;
    let other = new_key();
    let e = req2(&conn, &b, &a.id, Some(&other), json!({"op":"list_apps"})).await.expect_err("refused");
    assert!(format!("{e:#}").contains("not trusted"), "{e:#}");
    let t = wait_log(a.home.path(), "trust", |v| v["result"] == "refused").await;
    // The device is known by its fingerprint by then (security patrol spec §7.2.2), in the log and the security ledger.
    assert_eq!(t["fp8"], json!(b.fp.short()), "{t}");
    let ledger: String = std::fs::read_dir(a.home.path().join("sec")).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    let line: Value = serde_json::from_str(ledger.lines().find(|l| l.contains(r#""ev":"trust""#)).unwrap()).unwrap();
    assert_eq!((&line["result"], &line["fp8"], &line["path"]), (&json!("refused"), &json!(b.fp.short()), &json!("lan")), "{line}");
    tokio::time::timeout(WAIT, conn.closed()).await.expect("connection closed");
    assert!(!log_events(a.home.path()).iter().any(|v| v["ev"] == "request"), "request was served");
    assert!(!a.home.path().join("paired.json").exists());
}

#[tokio::test]
async fn rapp1_password_still_works() {
    let a = service().await;
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true);
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["apps"], apps());
}

#[tokio::test]
async fn secrets_not_logged() {
    let a = service().await;
    let key = new_key();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    ipc.call(json!({"cmd":"set_relay","relay":"vps:22026","key":key.to_string()})).await;
    ipc.call(json!({"cmd":"show_key"})).await;
    let b_dir = tempfile::tempdir().unwrap();
    let b = id_of(b_dir.path());
    let conn = dial2(a_addr(&a.svc), &b).await;
    req2(&conn, &b, &a.id, Some(&key), json!({"op":"list_apps"})).await.unwrap();
    let conn = dial2(a_addr(&a.svc), &b).await;
    let _ = req2(&conn, &b, &a.id, Some(&new_key()), json!({"op":"list_apps"})).await;
    wait_log(a.home.path(), "trust", |v| v["result"] == "logged_in").await;
    let log = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap();
    let trust_hex: String = key.trust().iter().map(|b| format!("{b:02x}")).collect();
    assert!(!log.contains(&key.to_string()) && !log.contains(&trust_hex));
    // The device password came in the hello: it is not written down either.
    assert!(!log.contains(PASSWORD), "password in service.log");
}

// ---- the relay connection ----

#[tokio::test]
async fn registers_on_the_relay() {
    let rig = RelayRig::start().await;
    let a = service_on_relay(&rig.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let st = wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    assert_eq!(st["relay_error"], Value::Null);
    let b_dir = tempfile::tempdir().unwrap();
    let (_ep, b) = relay_conn(&rig, &id_of(b_dir.path()), &rig.key).await;
    let found = tokio::time::timeout(WAIT, b.connect_to(&a.id)).await.unwrap().unwrap();
    assert_eq!(found.lan, vec!["127.0.0.1:1".to_string()]);
}

#[tokio::test]
async fn relayed_request_reaches_the_service() {
    let rig = RelayRig::start().await;
    let a = service_on_relay(&rig.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    let b_dir = tempfile::tempdir().unwrap();
    let bid = id_of(b_dir.path());
    let (_ep, b) = relay_conn(&rig, &bid, &rig.key).await;

    let mut pipe = relayed_request(&b, &bid, &a.id, &rig.key, json!({"op":"list_apps"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["apps"], apps());
    let paired: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("paired.json")).unwrap()).unwrap();
    assert_eq!(paired[0]["fp"], json!(bid.fp.to_string()));

    let mut pipe = relayed_request(&b, &bid, &a.id, &rig.key, json!({"op":"open","app":"com.example.echo"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!(st["sessions"][0]["path"], "relay");
    // The name B declared in its hello, for the GUI's 正在被接入 cards.
    assert_eq!(st["sessions"][0]["name"], "test-b", "{st}");
    assert_eq!(st["sessions"][0]["side"], false);
    let t = wait_log(a.home.path(), "trust", |v| v["path"] == "relay").await;
    assert_eq!(t["fp"], json!(bid.fp.to_string()));
}

#[tokio::test]
async fn relay_restart_reregisters_within_5s() {
    let mut rig = RelayRig::start().await;
    let a = service_on_relay(&rig.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    rig.restart().await;
    // Not `connected` from the old connection: wait for it to drop first, then to come back.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    let b_dir = tempfile::tempdir().unwrap();
    let (_ep, b) = relay_conn(&rig, &id_of(b_dir.path()), &rig.key).await;
    loop {
        if tokio::time::timeout(Duration::from_secs(1), b.connect_to(&a.id)).await.is_ok_and(|r| r.is_ok()) {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "A did not register again within 5 s");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!(st["relay"], "connected", "{st}");
}

#[tokio::test]
async fn wrong_relay_half_reports_mismatch() {
    let rig = RelayRig::start().await;
    let key = rapp_wire::Key { relay: Some([7u8; 16]), root: rig.key.root };
    let a = service_on_relay(&rig.addr, &key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let st = wait_status(&mut ipc, |s| s["relay_error"] == "relay identity mismatch").await;
    assert_eq!(st["relay"], "connecting");
    // rapp/1 with the password still works.
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["apps"], apps());
}

#[tokio::test]
async fn wrong_root_half_reports_bad_key() {
    let rig = RelayRig::start().await;
    let key = rapp_wire::Key { relay: rig.key.relay, root: [9u8; 16] };
    let a = service_on_relay(&rig.addr, &key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let st = wait_status(&mut ipc, |s| s["relay_error"] == "bad key").await;
    // It stops: the relay would lock it out if it kept trying.
    assert_eq!(st["relay"], "error");
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["apps"], apps());
}

#[tokio::test]
async fn set_relay_reconnects() {
    let rig = RelayRig::start().await;
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["relay"], "off");
    let r = ipc.call(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    wait_log(a.home.path(), "relay", |v| v["state"] == "connected").await;
    let r = ipc.call(json!({"cmd":"set_relay","relay":"","key":""})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_status(&mut ipc, |s| s["relay"] == "off").await;
    // The connection was closed: A is offline on the relay.
    let b_dir = tempfile::tempdir().unwrap();
    let (_ep, b) = relay_conn(&rig, &id_of(b_dir.path()), &rig.key).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = tokio::time::timeout(WAIT, b.connect_to(&a.id)).await.unwrap();
        if r.is_err() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "A is still registered");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn relay_secrets_not_logged() {
    let rig = RelayRig::start().await;
    let a = service_on_relay(&rig.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    ipc.call(json!({"cmd":"show_key"})).await;
    // A device the relay already enrolled registers whatever the root half says; a wrong relay half
    // is what fails, and its text goes into the log.
    let bad = rapp_wire::Key { relay: Some([7u8; 16]), root: [9u8; 16] };
    ipc.call(json!({"cmd":"set_relay","relay":rig.addr,"key":bad.to_string()})).await;
    wait_status(&mut ipc, |s| s["relay_error"] == "relay identity mismatch").await;
    wait_log(a.home.path(), "relay", |v| v["error"] == "relay identity mismatch").await;
    let log = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap();
    let hex = |b: [u8; 32]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    for key in [&rig.key, &bad] {
        for secret in [key.to_string(), hex(key.trust()), hex(key.join())] {
            assert!(!log.contains(&secret), "service.log has a secret of the key");
        }
    }
}

// ---- auto-lock (grace is 1 s in tests) ----

fn lock_lines(bins: &std::path::Path) -> usize {
    std::fs::read_to_string(bins.join("lock.log")).map(|t| t.lines().count()).unwrap_or(0)
}

/// Ends a session from B's side and waits until A has logged `n` session ends in all.
async fn close_app(home: &std::path::Path, mut s: rapp_net::quic::BiStream, n: usize) {
    s.writer_mut().finish().unwrap();
    drop(s);
    wait_until("session_end", || log_events(home).iter().filter(|v| v["ev"] == "session_end").count() >= n).await;
}

async fn no_lock_for_a_while(bins: &std::path::Path, home: &std::path::Path) {
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(lock_lines(bins), 0, "{:?}", log_events(home));
}

#[tokio::test]
async fn auto_lock_after_last_app_closes() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    let b = b_named(&ep, &a, "b-one").await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    wait_log(home, "auto_lock", |_| true).await;
    assert_eq!(lock_lines(a.bins.path()), 1);
    let h = ipc_once(&a.svc, home, json!({"cmd":"history"})).await;
    assert!(h["events"].as_array().unwrap().iter().any(|e| e["ev"] == "auto_lock"), "{h}");
}

#[tokio::test]
async fn reopen_within_grace_does_not_lock() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    let b = b_named(&ep, &a, "b-one").await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    let s2 = open_app(&b, "com.example.echo").await;
    no_lock_for_a_while(a.bins.path(), home).await;
    close_app(home, s2, 2).await;
    wait_log(home, "auto_lock", |_| true).await;
    assert_eq!(lock_lines(a.bins.path()), 1);
}

#[tokio::test]
async fn two_devices_lock_only_when_both_closed() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    let (one, two) = (b_named(&ep, &a, "b-one").await, b_named(&ep, &a, "b-two").await);
    let s1 = open_app(&one, "com.example.echo").await;
    let s2 = open_app(&two, "com.apple.Safari").await;
    close_app(home, s2, 1).await;
    no_lock_for_a_while(a.bins.path(), home).await;
    close_app(home, s1, 2).await;
    wait_log(home, "auto_lock", |_| true).await;
    assert_eq!(lock_lines(a.bins.path()), 1);
}

#[tokio::test]
async fn switch_off_and_toggle_during_grace() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    let st = ipc_once(&a.svc, home, json!({"cmd":"status"})).await;
    assert_eq!(st["auto_lock"], true, "{st}");
    let b = b_named(&ep, &a, "b-one").await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    let r = ipc_once(&a.svc, home, json!({"cmd":"set_auto_lock","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    no_lock_for_a_while(a.bins.path(), home).await;
    let st = ipc_once(&a.svc, home, json!({"cmd":"status"})).await;
    assert_eq!(st["auto_lock"], false, "{st}");
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 2).await;
    no_lock_for_a_while(a.bins.path(), home).await;
    let r = ipc_once(&a.svc, home, json!({"cmd":"set_auto_lock"})).await;
    assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("on required")), "{r}");
}

#[tokio::test]
async fn no_lock_at_start() {
    let a = service_for_autolock().await;
    no_lock_for_a_while(a.bins.path(), a.home.path()).await;
}

#[tokio::test]
async fn lock_failure_is_recorded() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    let b = b_named(&ep, &a, "b-one").await;
    std::fs::write(a.bins.path().join("lock-fail"), "").unwrap();
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    wait_log(home, "auto_lock_failed", |v| v["error"] == "forced").await;
    let h = ipc_once(&a.svc, home, json!({"cmd":"history"})).await;
    assert!(h["events"].as_array().unwrap().iter().any(|e| e["ev"] == "auto_lock_failed"), "{h}");

    std::fs::remove_file(a.bins.path().join("lock-fail")).unwrap();
    std::fs::write(a.bins.path().join("already-locked"), "").unwrap();
    let before = lock_lines(a.bins.path());
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 2).await;
    wait_until("another lock call", || lock_lines(a.bins.path()) > before).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(!log_events(home).iter().any(|v| v["ev"] == "auto_lock"), "{:?}", log_events(home));
}

// ---- 不锁屏 (the fake `rapp-host stay-awake` writes `start` / `exit` to `stay-awake.log`) ----

/// The child is the fake `rapp-host stay-awake` on macOS and Windows; Linux runs `systemd-inhibit`.
const HOST_AWAKE: bool = cfg!(any(target_os = "macos", target_os = "windows"));

fn awake_log(bins: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(bins.join("stay-awake.log")).unwrap_or_default().lines().map(str::to_string).collect()
}

fn awake_count(bins: &std::path::Path, word: &str) -> usize {
    awake_log(bins).iter().filter(|l| *l == word).count()
}

async fn set_no_lock(a: &TestService, on: bool) {
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_no_lock","on":on})).await;
    assert_eq!(r["ok"], true, "{r}");
}

#[tokio::test]
async fn set_no_lock_holds_and_releases() {
    let a = service().await;
    let (home, bins) = (a.home.path(), a.bins.path());
    let mut ipc = Ipc::open(&a.svc, home).await;
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!((&st["no_lock"], &st["no_lock_held"]), (&json!(false), &json!(false)), "{st}");
    set_no_lock(&a, true).await;
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("service.json")).unwrap()).unwrap();
    assert_eq!(saved["no_lock"], true, "{saved}");
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["no_lock"], true);
    if HOST_AWAKE {
        wait_status(&mut ipc, |s| s["no_lock_held"] == true).await;
        wait_until("stay-awake start", || awake_count(bins, "start") == 1).await;
    }
    set_no_lock(&a, false).await;
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["no_lock"], false);
    if HOST_AWAKE {
        wait_status(&mut ipc, |s| s["no_lock_held"] == false).await;
        wait_until("stay-awake exit", || awake_count(bins, "exit") == 1).await;
    }
    let set = wait_log(home, "no_lock_set", |v| v["on"] == false).await;
    assert_eq!(set["by"], "local", "{set}");
    let h = ipc.call(json!({"cmd":"history"})).await;
    let sets: Vec<&Value> = h["events"].as_array().unwrap().iter().filter(|e| e["ev"] == "no_lock_set").collect();
    assert_eq!(sets.iter().map(|e| e["on"].clone()).collect::<Vec<_>>(), [json!(false), json!(true)], "newest first: {h}");
    let r = ipc.call(json!({"cmd":"set_no_lock"})).await;
    assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("on required")), "{r}");
}

/// 有活在跑时不睡 (awake spec §2.3): on by default, saved when switched, nothing held without a terminal at work.
#[tokio::test]
async fn set_awake_saves_and_shows() {
    let a = service().await;
    let home = a.home.path();
    let mut ipc = Ipc::open(&a.svc, home).await;
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!((&st["awake"], &st["awake_held"], &st["awake_busy"]), (&json!(true), &json!(false), &json!(0)), "{st}");
    let r = ipc.call(json!({"cmd":"set_awake","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(home.join("service.json")).unwrap()).unwrap();
    assert_eq!(saved["awake"], false, "{saved}");
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["awake"], false);
    let set = wait_log(home, "awake_set", |v| v["on"] == false).await;
    assert_eq!(set["by"], "local", "{set}");
    let r = ipc.call(json!({"cmd":"set_awake"})).await;
    assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("on required")), "{r}");
    assert!(!log_events(home).iter().any(|v| v["ev"] == "awake_hold"), "no terminal at work: {:?}", log_events(home));
}

#[tokio::test]
async fn no_lock_skips_auto_lock() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    set_no_lock(&a, true).await;
    let b = b_named(&ep, &a, "b-one").await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    no_lock_for_a_while(a.bins.path(), home).await;
}

#[tokio::test]
async fn turning_no_lock_off_does_not_lock() {
    let a = service_for_autolock().await;
    let (home, ep) = (a.home.path(), b_endpoint());
    set_no_lock(&a, true).await;
    let b = b_named(&ep, &a, "b-one").await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 1).await;
    set_no_lock(&a, false).await;
    no_lock_for_a_while(a.bins.path(), home).await;
    let s = open_app(&b, "com.example.echo").await;
    close_app(home, s, 2).await;
    wait_log(home, "auto_lock", |_| true).await;
    assert_eq!(lock_lines(a.bins.path()), 1);
}

#[tokio::test]
async fn no_lock_on_at_start_holds() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0, "no_lock": true});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let mut ipc = Ipc::open(&svc, home.path()).await;
    wait_status(&mut ipc, |s| s["no_lock"] == true).await;
    if HOST_AWAKE {
        wait_status(&mut ipc, |s| s["no_lock_held"] == true).await;
        wait_until("stay-awake start", || awake_count(bins.path(), "start") == 1).await;
    }
}

#[tokio::test]
async fn no_lock_flip_flop_keeps_one_child() {
    let a = service().await;
    let bins = a.bins.path();
    for on in [true, false, true] {
        set_no_lock(&a, on).await;
    }
    if !HOST_AWAKE {
        return;
    }
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["no_lock_held"] == true).await;
    // One child left running: every start but one has its exit (an earlier child may still be on its way out).
    let one_left = || {
        let (starts, exits) = (awake_count(bins, "start"), awake_count(bins, "exit"));
        starts >= 1 && exits == starts - 1
    };
    wait_until("one child left", one_left).await;
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["no_lock_held"], true);
    // And none leaked: off, every child that started has exited.
    set_no_lock(&a, false).await;
    wait_until("every child exited", || awake_count(bins, "start") == awake_count(bins, "exit")).await;
    wait_status(&mut ipc, |s| s["no_lock_held"] == false).await;
}

#[tokio::test]
async fn no_lock_child_exits_with_service() {
    if !HOST_AWAKE {
        return;
    }
    let a = service().await;
    let bins = a.bins.path();
    set_no_lock(&a, true).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["no_lock_held"] == true).await;
    wait_until("stay-awake start", || awake_count(bins, "start") == 1).await;
    a.svc.stop();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while awake_log(bins).last().map(String::as_str) != Some("exit") {
        assert!(tokio::time::Instant::now() < deadline, "{:?}", awake_log(bins));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn stay_awake_failure_is_logged() {
    if !HOST_AWAKE {
        return;
    }
    let a = service().await;
    let home = a.home.path();
    std::fs::write(a.bins.path().join("stay-awake-fail"), "").unwrap();
    set_no_lock(&a, true).await;
    let fail = wait_log(home, "no_lock_hold_failed", |_| true).await;
    assert_eq!(fail["code"], 1, "{fail}");
    assert_eq!(fail["lvl"], "warn", "{fail}");
    let st = ipc_once(&a.svc, home, json!({"cmd":"status"})).await;
    assert_eq!((&st["no_lock"], &st["no_lock_held"]), (&json!(true), &json!(false)), "{st}");
    assert_eq!(awake_count(a.bins.path(), "start"), 0);
    let h = ipc_once(&a.svc, home, json!({"cmd":"history"})).await;
    assert!(h["events"].as_array().unwrap().iter().any(|e| e["ev"] == "no_lock_hold_failed"), "{h}");
    // The retry 1 s later fails too, and is not logged: one line per streak.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let st = ipc_once(&a.svc, home, json!({"cmd":"status"})).await;
    assert_eq!(st["no_lock_held"], false, "{st}");
    // The log folds an identical next line into a `repeat` count, written out by the next other line.
    set_no_lock(&a, false).await;
    let log = log_events(home);
    let fails = log.iter().filter(|v| v["ev"] == "no_lock_hold_failed").count();
    assert_eq!(fails, 1, "{log:?}");
    assert!(!log.iter().any(|v| v["ev"] == "repeat"), "{log:?}");
    // Switching off ends the streak: on again, the first failure is logged afresh.
    set_no_lock(&a, true).await;
    wait_until("a fresh failure line", || log_events(home).iter().filter(|v| v["ev"] == "no_lock_hold_failed").count() == 2).await;
}

/// A missing helper is a failure like any other: retried with the backoff, one line per streak, and a fresh
/// line when the user switches off and on again.
#[tokio::test]
async fn no_lock_without_rapp_host_retries_and_logs_once_per_streak() {
    if !HOST_AWAKE {
        return;
    }
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let host_name = format!("rapp-host{}", std::env::consts::EXE_SUFFIX);
    std::fs::remove_file(bins.path().join(&host_name)).unwrap();
    service_json(home.path());
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let set = |on: bool| {
        let (svc, home) = (&svc, home.path());
        async move {
            let r = ipc_once(svc, home, json!({"cmd":"set_no_lock","on":on})).await;
            assert_eq!(r["ok"], true, "{r}");
        }
    };
    let fails = || log_events(home.path()).into_iter().filter(|v| v["ev"] == "no_lock_hold_failed").collect::<Vec<_>>();
    set(true).await;
    let fail = wait_log(home.path(), "no_lock_hold_failed", |_| true).await;
    assert_eq!((&fail["code"], &fail["stderr"]), (&Value::Null, &json!("could not start the keep-awake helper")), "{fail}");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(fails().len(), 1, "the retry is not logged: {:?}", fails());
    set(false).await;
    set(true).await;
    wait_until("a second line", || fails().len() == 2).await;
    let mut ipc = Ipc::open(&svc, home.path()).await;
    let st = ipc.call(json!({"cmd":"status"})).await;
    assert_eq!((&st["no_lock"], &st["no_lock_held"]), (&json!(true), &json!(false)), "{st}");
    // The helper comes back: a retry holds, without the switch going off and on.
    std::fs::copy(env!("CARGO_BIN_EXE_fake-rapp-host"), bins.path().join(&host_name)).unwrap();
    wait_status(&mut ipc, |s| s["no_lock_held"] == true).await;
    assert_eq!(fails().len(), 2, "{:?}", fails());
}

/// A client-only Linux package still serves terminals and shared ports. Missing a
/// graphical host is a capability boundary, not a failed macOS permission check.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn linux_without_graphical_host_lists_capabilities_and_still_serves_terms_and_ports() {
    let home = tempfile::tempdir().unwrap();
    let bins = bins();
    std::fs::remove_file(bins.path().join(format!("rapp-host{}", std::env::consts::EXE_SUFFIX))).unwrap();
    service_json(home.path());
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let st = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["permissions"], Value::Null);
    assert_eq!(st["capabilities"], caps(false));
    let ep = b_endpoint();
    let (c, auth) = direct(&ep, a_addr(&svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(auth["ok"], true);
    let apps = req(&c, json!({"op":"list_apps"})).await;
    assert_eq!(apps["ok"], true);
    assert_eq!(apps["apps"], json!([]));
    assert_eq!(apps["capabilities"], st["capabilities"]);
    assert_eq!(req(&c, json!({"op":"open","app":"desktop:"})).await,
        json!({"ok":false,"error":"graphical sessions are not supported on this device"}));
    assert_eq!(req(&c, json!({"op":"list_terms"})).await["ok"], true);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let shared = ipc_once(&svc, home.path(), json!({"cmd":"share","ports":[port]})).await;
    assert_eq!(shared["ok"], true, "{shared}");
    // Password-only legacy connections still cannot enumerate shared ports.
    assert_eq!(req(&c, json!({"op":"list_shares"})).await, json!({"ok":false,"error":"not supported"}));
    let key = rapp_wire::Key::new_local();
    let configured = ipc_once(&svc, home.path(), json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await;
    assert_eq!(configured["ok"], true);
    let visitor = common::sharing::visitor();
    let trusted = dial2(a_addr(&svc), &visitor.id).await;
    let mut stream = hello_and_send(&trusted, &visitor.id, st["id"].as_str().unwrap(), Some(&key), json!({"op":"list_shares"})).await.unwrap();
    let shares = read_json(&mut stream).await.unwrap();
    assert_eq!(shares["ok"], true);
    assert!(shares["shares"].as_array().unwrap().iter().any(|s| s["port"] == port), "{shares}");
    let perms = ipc_once(&svc, home.path(), json!({"cmd":"permissions","prompt":true})).await;
    assert_eq!(perms["permissions"], Value::Null);
}

#[tokio::test]
async fn logs_over_the_peer_link() {
    let a = service().await;
    let dir = a.home.path().join("logs");
    std::fs::create_dir_all(&dir).unwrap();
    let at = |s: u64| rapp_net::log::timestamp(std::time::SystemTime::now() - Duration::from_secs(s));
    let l1 = json!({"ts":at(2),"lvl":"info","ev":"first_marker"}).to_string();
    let l2 = json!({"ts":at(1),"lvl":"info","ev":"second_marker"}).to_string();
    std::fs::write(dir.join("service.log"), format!("{l1}\n{l2}\n")).unwrap();
    let ep = b_endpoint();
    let (conn, _) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    let r = req(&conn, json!({"op":"logs"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let raws: Vec<String> = r["events"].as_array().unwrap().iter().map(|e| e["raw"].to_string()).collect();
    assert!(raws.iter().any(|x| x.contains("first_marker")), "{r}");
    assert!(raws.iter().any(|x| x.contains("second_marker")), "{r}");
    assert_eq!(req(&conn, json!({"op":"logs"})).await["ok"], true);
    // A successful logs request writes nothing: polling must not fill the log it shows.
    let text = std::fs::read_to_string(dir.join("service.log")).unwrap();
    assert!(!text.contains("\"op\":\"logs\""), "{text}");
}

#[tokio::test]
async fn logs_needs_auth() {
    let a = service().await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), rapp_net::quic::ALPN_PEER).await;
    let r = req(&conn, json!({"op":"logs"})).await;
    assert_eq!(r["error"], "auth required");
}

/// `rapp app` runs `rapp-host app` with one request on its stdin (the fake keeps each in `app.log`). A send is asked of the owner
/// on the terminal it was typed in: from outside one it is 5, and the host is never asked to send (the whole send is in the
/// end-to-end test of the commands).
#[cfg(target_os = "macos")]
#[tokio::test]
async fn app_commands_run_rapp_host_app() {
    let a = service().await;
    let ask = |cmd: Value| ipc_once(&a.svc, a.home.path(), cmd);
    let ls = ask(json!({"cmd": "app_ls"})).await;
    assert_eq!((&ls["ok"], &ls["code"], ls["apps"].as_array().map(Vec::len)), (&json!(true), &json!(0), Some(3)), "{ls}");
    let r = ask(json!({"cmd": "app_send", "app": "Claude", "text": "你好\n  第二行", "chat": "rapp-test"})).await;
    assert_eq!((&r["ok"], &r["error"], &r["code"]), (&json!(false), &json!("no_caller"), &json!(5)), "{r}");
    // Nothing was sent, so there is nothing to wait for or read.
    for cmd in ["app_wait", "app_read"] {
        let r = ask(json!({"cmd": cmd, "app": "claude"})).await;
        assert_eq!((&r["error"], &r["code"]), (&json!("chat"), &json!(14)), "{cmd} {r}");
    }
    let asked: Vec<Value> = std::fs::read_to_string(a.bins.path().join("app.log")).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let verbs: Vec<&str> = asked.iter().map(|v| v["verb"].as_str().unwrap()).collect();
    assert_eq!(verbs, ["ls", "ls", "ls"]);
}
