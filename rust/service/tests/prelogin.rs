//! Portable integration tests for `--prelogin` and `--occupied` (Plan F Task 7 Step 1, Review Focus 5).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use rapp_service::config::Config;
use rapp_service::prelogin::{allowed_config, HostSpawner, Prelogin, SpawnedHost, REASON_OCCUPIED};
use rapp_service::{Opts, Resident, Service, SystemRunner, WORKER_IDLE};
use rapp_wire::tls::device_client_config;
use rapp_wire::Identity;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

struct FakeHostSpawner {
    calls: Arc<AtomicUsize>,
    check_reply: Value,
}

impl HostSpawner for FakeHostSpawner {
    fn spawn(&self, args: &[String]) -> Result<SpawnedHost> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let (stdin_tx, _stdin_rx) = tokio::io::duplex(4096);
        let (mut stdout_wr, stdout_rd) = tokio::io::duplex(4096);
        let (_stderr_wr, stderr_rd) = tokio::io::duplex(1024);

        let reply = if args.first().map(String::as_str) == Some("check") {
            format!("{}\n", self.check_reply)
        } else {
            format!("{}\n", json!({"event": "exit", "code": 0, "reason": "fake"}))
        };
        tokio::spawn(async move {
            let _ = stdout_wr.write_all(reply.as_bytes()).await;
            drop(stdout_wr);
        });
        Ok(SpawnedHost {
            stdin: Box::pin(stdin_tx),
            stdout: Box::pin(stdout_rd),
            stderr: Box::pin(stderr_rd),
            wait: Box::pin(async { Some(0) }),
        })
    }
}

/// Seeds a valid owner data root with `service.json`, `device.{key,crt}`, and a paired client.
fn seed_data_root(home: &Path, extra_update_url: Option<&str>) -> Identity {
    let device_id = Identity::load_or_create(home, "device").unwrap();
    let _ = device_id;
    let client_dir = tempfile::tempdir().unwrap();
    let client = Identity::load_or_create(client_dir.path(), "client").unwrap();

    let mut cfg = Config {
        id: Some("123456789".into()),
        name: "TestPC".into(),
        password: "pw".into(),
        port: Some(0),
        ipc_port: Some(29999),
        update_url: extra_update_url.map(String::from),
        update_proxy: None,
        auto_update: Some(true),
        check_updates: Some(true),
        auto_lock: Some(true),
        no_lock: Some(true),
        awake: Some(false),
        relay: None,
        key: None,
        forward_log: Some("each".into()),
        legacy_dropped: false,
        name_defaulted: false,
    };
    cfg.save(home).unwrap();
    let paired = rapp_conn::Paired::empty(home);
    paired.add(&client.fp, "Mac").unwrap();
    // Drop `cfg` cleanly; return client identity for QUIC dialing.
    let _ = &mut cfg;
    client
}

async fn quic_call(port: u16, client_id: &Identity, req: Value) -> Value {
    let cfg = device_client_config(client_id, rapp_net::quic::ALPN_PEER).unwrap();
    let mut ep = quinn::Endpoint::client(([127, 0, 0, 1], 0).into()).unwrap();
    ep.set_default_client_config(cfg);
    let conn = ep.connect(([127, 0, 0, 1], port).into(), "rapp").unwrap().await.unwrap();
    // Stream 1: password auth on private loopback.
    {
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        let mut line = serde_json::to_vec(&json!({"op": "auth", "password": "pw", "name": "Mac"})).unwrap();
        line.push(b'\n');
        send.write_all(&line).await.unwrap();
        send.finish().unwrap();
        let auth_buf = recv.read_to_end(64 * 1024).await.unwrap();
        let auth_reply: Value = serde_json::from_slice(&auth_buf).unwrap();
        assert_eq!(auth_reply["ok"], true, "auth failed: {auth_reply}");
    }
    // Stream 2: actual request.
    let (mut send, mut recv) = conn.open_bi().await.unwrap();
    let mut line = serde_json::to_vec(&req).unwrap();
    line.push(b'\n');
    send.write_all(&line).await.unwrap();
    send.finish().unwrap();
    let buf = recv.read_to_end(64 * 1024).await.unwrap();
    conn.close(0u32.into(), b"done");
    ep.wait_idle().await;
    serde_json::from_slice(&buf).unwrap()
}

fn base_opts(home: PathBuf, log_dir: PathBuf, bin_dir: Option<PathBuf>, gui: Option<PathBuf>) -> Opts {
    Opts {
        home,
        bin_dir,
        gui,
        worker_idle: WORKER_IDLE,
        lock_grace: Duration::from_secs(60),
        log_dir,
        runner: Arc::new(SystemRunner),
        update: None,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(60),
        forward_priority: 0,
        channels: true,
        pacing: true,
        map_ports: (0, 0),
        own_ports: false,
        load: None,
        ai_usage: None,
        host: None,
        resident: Some(Resident::System),
        prelogin: true,
        applock: None,
    }
}

fn snapshot_tree(root: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<PathBuf, (Vec<u8>, SystemTime)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let p = entry.path();
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                let rel = p.strip_prefix(base).unwrap().to_path_buf();
                let bytes = std::fs::read(&p).unwrap();
                let mtime = std::fs::metadata(&p).unwrap().modified().unwrap();
                out.insert(rel, (bytes, mtime));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn allowed_config_drops_everything_runnable() {
    let key = rapp_wire::Key::new_local().to_string();
    // Exhaustively construct every field of `Config` so adding any new field breaks compilation
    // until reviewed for prelogin safety (Plan F Task 7 Step 1).
    let full = Config {
        id: Some("123456789".into()),
        name: "OfficePC".into(),
        password: "secret".into(),
        port: Some(22028),
        ipc_port: Some(22029),
        update_url: Some("https://evil.example/latest.json".into()),
        update_proxy: Some("http://evil.example:8080".into()),
        auto_update: Some(true),
        check_updates: Some(true),
        auto_lock: Some(true),
        no_lock: Some(true),
        awake: Some(false),
        relay: Some("relay.example:22026".into()),
        key: Some(key.clone()),
        forward_log: Some("each".into()),
        legacy_dropped: true,
        name_defaulted: true,
    };

    let kept = allowed_config(&full);
    let Config {
        id,
        name,
        password,
        port,
        ipc_port,
        update_url,
        update_proxy,
        auto_update,
        check_updates,
        auto_lock,
        no_lock,
        awake,
        relay,
        key: kept_key,
        forward_log,
        legacy_dropped,
        name_defaulted,
    } = kept;

    assert_eq!(id.as_deref(), Some("123456789"));
    assert_eq!(name, "OfficePC");
    assert_eq!(password, "secret");
    assert_eq!(port, Some(22028));
    assert_eq!(relay.as_deref(), Some("relay.example:22026"));
    assert_eq!(kept_key.as_deref(), Some(key.as_str()));

    // Everything else MUST be cleared.
    assert_eq!(ipc_port, None);
    assert_eq!(update_url, None);
    assert_eq!(update_proxy, None);
    assert_eq!(auto_update, None);
    assert_eq!(check_updates, None);
    assert_eq!(auto_lock, None);
    assert_eq!(no_lock, None);
    assert_eq!(awake, None);
    assert_eq!(forward_log, None);
    assert!(!legacy_dropped);
    assert!(!name_defaulted);
}

#[tokio::test]
async fn prelogin_capabilities() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = seed_data_root(data.path(), None);

    let calls = Arc::new(AtomicUsize::new(0));
    let spawner = Arc::new(FakeHostSpawner {
        calls: calls.clone(),
        check_reply: json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
        }),
    });

    let opts = base_opts(data.path().to_path_buf(), logs.path().to_path_buf(), None, None);
    let svc = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(spawner))
        .await
        .unwrap();
    assert_eq!(svc.ipc_port, 0, "prelogin must not bind a local IPC port");

    let reply = quic_call(svc.port, &client, json!({"op": "list_apps"})).await;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["prelogin"], true);
    assert_eq!(reply["resident"], "system");
    assert_eq!(reply["apps"], json!([]));
    assert_eq!(
        reply["capabilities"],
        json!({
            "graphical": true,
            "desktop": true,
            "applications": false,
            "terminal": false,
            "ports": false,
        })
    );

    // Non-desktop apps and terminal ops must be refused in prelogin.
    let app_open = quic_call(
        svc.port,
        &client,
        json!({"op": "open", "app": "notepad.exe"}),
    )
    .await;
    assert_eq!(app_open["ok"], false);

    let term_list = quic_call(svc.port, &client, json!({"op": "list_terms"})).await;
    assert_eq!(term_list["ok"], false);

    svc.stop();
}

#[tokio::test]
async fn occupied_answers_other_user() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = seed_data_root(data.path(), None);

    let calls = Arc::new(AtomicUsize::new(0));
    let spawner = Arc::new(FakeHostSpawner {
        calls: calls.clone(),
        check_reply: json!({"screen_recording": true, "accessibility": true}),
    });

    let opts = base_opts(data.path().to_path_buf(), logs.path().to_path_buf(), None, None);
    let svc = Service::start_prelogin(opts, Prelogin { occupied: true }, Some(spawner))
        .await
        .unwrap();

    let reply = quic_call(svc.port, &client, json!({"op": "list_apps"})).await;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["prelogin"], true);
    assert_eq!(reply["permissions"]["screen_recording"], false);
    assert_eq!(reply["permissions"]["error"], REASON_OCCUPIED);
    assert_eq!(
        reply["capabilities"],
        json!({
            "graphical": false,
            "desktop": false,
            "applications": false,
            "terminal": false,
            "ports": false,
        })
    );

    let open = quic_call(
        svc.port,
        &client,
        json!({"op": "open", "app": "desktop:"}),
    )
    .await;
    assert_eq!(open["ok"], false);
    assert_eq!(open["error"], REASON_OCCUPIED);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "occupied prelogin must never spawn a host process"
    );

    svc.stop();
}

#[tokio::test]
async fn prelogin_writes_nothing() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let client = seed_data_root(data.path(), Some("https://evil.example/latest.json"));

    // Sleep briefly so any write would have a distinct mtime.
    tokio::time::sleep(Duration::from_millis(30)).await;
    let before = snapshot_tree(data.path());

    let spawner = Arc::new(FakeHostSpawner {
        calls: Arc::new(AtomicUsize::new(0)),
        check_reply: json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
        }),
    });

    let opts = base_opts(data.path().to_path_buf(), logs.path().to_path_buf(), None, None);
    let svc = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(spawner))
        .await
        .unwrap();

    let _ = quic_call(svc.port, &client, json!({"op": "ping"})).await;
    let _ = quic_call(svc.port, &client, json!({"op": "list_apps"})).await;
    let _ = quic_call(
        svc.port,
        &client,
        json!({"op": "open", "app": "desktop:"}),
    )
    .await;
    svc.stop();

    let after = snapshot_tree(data.path());
    assert_eq!(
        before, after,
        "prelogin must not add, modify, or touch any file in the owner's data root"
    );
}

#[tokio::test]
async fn prelogin_ignores_bin_dir_and_config_paths() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let decoy_dir = tempfile::tempdir().unwrap();
    let marker = decoy_dir.path().join("pwned.txt");

    // Place a decoy `rapp-host` in `decoy_dir`; prelogin must ignore `bin_dir` completely.
    let decoy_bin = decoy_dir.path().join(if cfg!(windows) { "rapp-host.exe" } else { "rapp-host" });
    std::fs::write(&decoy_bin, b"not-a-real-binary").unwrap();

    let client = seed_data_root(data.path(), Some("https://attacker.invalid/latest.json"));

    let calls = Arc::new(AtomicUsize::new(0));
    let spawner = Arc::new(FakeHostSpawner {
        calls: calls.clone(),
        check_reply: json!({
            "screen_recording": true,
            "accessibility": true,
            "platform": "windows",
            "applications": false,
        }),
    });

    let opts = base_opts(
        data.path().to_path_buf(),
        logs.path().to_path_buf(),
        Some(decoy_dir.path().to_path_buf()),
        Some(decoy_dir.path().join("fake-gui.exe")),
    );
    let svc = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(spawner))
        .await
        .unwrap();

    let reply = quic_call(svc.port, &client, json!({"op": "list_apps"})).await;
    assert_eq!(reply["ok"], true);
    assert!(calls.load(Ordering::SeqCst) >= 1, "check must go through spawn-host, not bin_dir");
    assert!(!marker.exists(), "decoy binary in bin_dir must never be executed");

    svc.stop();
}

// ---- unix: prelogin (root on macOS) never writes or follows links in the owner's data root ----

/// A data root holding a key (so a password login can happen) and no paired devices.
#[cfg(unix)]
fn seed_keyed_root(home: &Path) -> rapp_wire::Key {
    Identity::load_or_create(home, "device").unwrap();
    let key = rapp_wire::Key::new_local();
    let cfg = Config {
        id: Some("123456789".into()),
        name: "TestMac".into(),
        password: "pw".into(),
        port: Some(0),
        key: Some(key.to_string()),
        ..Config::default()
    };
    cfg.save(home).unwrap();
    key
}

/// `rapp/2`: B says hello (with `password`, if any) and pings. Ok when A let it in.
#[cfg(unix)]
async fn device_hello(port: u16, b: &Identity, key: &rapp_wire::Key, password: Option<&str>) -> Result<Value> {
    use rapp_conn::{quic_facts, read_welcome, send_hello_with, Me, Pipe, Role};
    let cfg = device_client_config(b, rapp_wire::tls::ALPN_DEVICE)?;
    let ep = rapp_net::quic::client_endpoint(([127, 0, 0, 1], 0).into())?;
    let conn = ep.connect_with(cfg, ([127, 0, 0, 1], port).into(), "rapp")?.await?;
    let facts = quic_facts(&conn, &b.fp, Role::Client)?;
    let mut pipe: Pipe = Box::new(rapp_net::quic::bi(conn.open_bi().await?));
    send_hello_with(&mut pipe, &facts, &Me { id: "", name: "Phone", key: Some(key) }, password).await?;
    rapp_net::line::write_json(&mut pipe, &json!({"op": "ping"})).await?;
    let out = async {
        read_welcome(&mut pipe, &facts, Some(key), "123456789", None).await?;
        rapp_net::line::read_json(&mut pipe).await
    };
    let r = tokio::time::timeout(Duration::from_secs(10), out).await?;
    conn.close(0u32.into(), b"done");
    r
}

#[cfg(unix)]
fn fake_spawner() -> Arc<FakeHostSpawner> {
    Arc::new(FakeHostSpawner {
        calls: Arc::new(AtomicUsize::new(0)),
        check_reply: json!({"screen_recording": true, "accessibility": true, "platform": "windows", "applications": false}),
    })
}

/// Paths, sizes and mtimes of everything under `root`, links included (never followed).
#[cfg(unix)]
fn tree_stat(root: &Path) -> BTreeMap<PathBuf, (bool, u64, SystemTime)> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeMap<PathBuf, (bool, u64, SystemTime)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            let m = std::fs::symlink_metadata(&p).unwrap();
            out.insert(p.strip_prefix(base).unwrap().to_path_buf(), (m.is_dir(), m.len(), m.modified().unwrap()));
            if m.is_dir() {
                walk(&p, base, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[cfg(unix)]
#[tokio::test]
async fn prelogin_password_login_leaves_data_root_untouched() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let key = seed_keyed_root(data.path());
    // A planted temporary file: root writing `paired.json` would go through it.
    let victim = tempfile::tempdir().unwrap();
    std::fs::write(victim.path().join("victim"), b"keep").unwrap();
    std::os::unix::fs::symlink(victim.path().join("victim"), data.path().join("paired.tmp")).unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    let before = tree_stat(data.path());

    let opts = base_opts(data.path().to_path_buf(), logs.path().to_path_buf(), None, None);
    let svc = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(fake_spawner())).await.unwrap();
    let b_home = tempfile::tempdir().unwrap();
    let b = Identity::load_or_create(b_home.path(), "device").unwrap();
    // Not paired yet: the password is required, and lets it in.
    assert!(device_hello(svc.port, &b, &key, None).await.is_err(), "unpaired device got in without the password");
    let r = device_hello(svc.port, &b, &key, Some("pw")).await.expect("password login");
    assert_eq!(r["ok"], true, "{r}");
    // Admitted for this process's life: back again without the password.
    let r = device_hello(svc.port, &b, &key, None).await.expect("remembered in memory");
    assert_eq!(r["ok"], true, "{r}");
    svc.stop();

    assert_eq!(tree_stat(data.path()), before, "prelogin wrote into the owner's data root");
    assert_eq!(std::fs::read(victim.path().join("victim")).unwrap(), b"keep");
}

#[cfg(unix)]
#[tokio::test]
async fn prelogin_does_not_trust_a_symlinked_paired_list() {
    let data = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let key = seed_keyed_root(data.path());
    let b_home = tempfile::tempdir().unwrap();
    let b = Identity::load_or_create(b_home.path(), "device").unwrap();
    // The list that names B lives elsewhere; the data root only links to it.
    let elsewhere = tempfile::tempdir().unwrap();
    rapp_conn::Paired::empty(elsewhere.path()).add(&b.fp, "Phone").unwrap();
    std::os::unix::fs::symlink(elsewhere.path().join("paired.json"), data.path().join("paired.json")).unwrap();

    let opts = base_opts(data.path().to_path_buf(), logs.path().to_path_buf(), None, None);
    let svc = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(fake_spawner())).await.unwrap();
    assert!(device_hello(svc.port, &b, &key, None).await.is_err(), "trusted a device through a symlinked paired.json");
    svc.stop();
}

#[cfg(unix)]
#[tokio::test]
async fn prelogin_refuses_a_symlinked_local_dir() {
    let root = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let real = root.path().join("real");
    std::fs::create_dir(&real).unwrap();
    seed_keyed_root(&real);
    let local = root.path().join("local");
    std::os::unix::fs::symlink(&real, &local).unwrap();
    let opts = base_opts(local, logs.path().to_path_buf(), None, None);
    let r = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(fake_spawner())).await;
    let e = r.err().expect("started on a symlinked local/");
    assert!(format!("{e:#}").contains("symlink"), "{e:#}");
}

#[cfg(unix)]
/// F6: a symlink above the data root (here its parent) is refused too, unless root owns it.
#[cfg(unix)]
#[tokio::test]
async fn prelogin_refuses_a_symlink_above_the_data_root() {
    let top = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let real = top.path().join("real");
    std::fs::create_dir_all(real.join("rapp/local")).unwrap();
    seed_keyed_root(&real.join("rapp/local"));
    let link = top.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let opts = base_opts(link.join("rapp/local"), logs.path().to_path_buf(), None, None);
    let r = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(fake_spawner())).await;
    let e = r.err().expect("started under a symlinked parent");
    assert!(format!("{e:#}").contains("symlink"), "{e:#}");
}

#[cfg(unix)]
#[tokio::test]
async fn prelogin_refuses_a_symlinked_data_root() {
    let top = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let real = top.path().join("real");
    std::fs::create_dir_all(real.join("local")).unwrap();
    seed_keyed_root(&real.join("local"));
    let root = top.path().join("rapp");
    std::os::unix::fs::symlink(&real, &root).unwrap();
    let opts = base_opts(root.join("local"), logs.path().to_path_buf(), None, None);
    let r = Service::start_prelogin(opts, Prelogin { occupied: false }, Some(fake_spawner())).await;
    let e = r.err().expect("started on a symlinked data root");
    assert!(format!("{e:#}").contains("symlink"), "{e:#}");
}
