//! Renaming this device (device-name spec §6.1, §6.3): IPC `set_name`, what then carries the new
//! name, and the name kept in the center service.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// The shared name cases (`in`, and `out` = the kept name or null).
fn samples() -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../services/center/api/samples/device-names.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn saved_name(home: &Path) -> Value {
    let cfg: Value = serde_json::from_slice(&std::fs::read(home.join("service.json")).unwrap()).unwrap();
    cfg["name"].clone()
}

#[tokio::test]
async fn set_name_keeps_the_sample_names_and_refuses_the_bad_ones() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let mut kept = "test-a".to_string();
    for c in samples() {
        let r = ipc.call(json!({"cmd":"set_name","name":c["in"]})).await;
        match c["out"].as_str() {
            Some(out) => {
                assert_eq!(r, json!({"ok":true}), "{}", c["in"]);
                kept = out.to_string();
            }
            None => assert_eq!(r, json!({"ok":false,"error":"bad name"}), "{}", c["in"]),
        }
        assert_eq!(saved_name(a.home.path()), json!(kept), "{}", c["in"]);
        assert_eq!(ipc.call(json!({"cmd":"status"})).await["name"], json!(kept), "{}", c["in"]);
    }
    for bad in [json!({"cmd":"set_name"}), json!({"cmd":"set_name","name":7})] {
        assert_eq!(ipc.call(bad).await, json!({"ok":false,"error":"bad name"}));
    }
    // The log says which device was renamed, never to what.
    let set = wait_log(a.home.path(), "name_set", |_| true).await;
    assert_eq!(set["id"], json!(a.id), "{set}");
    let text = std::fs::read_to_string(a.home.path().join("logs").join("service.log")).unwrap();
    assert!(!text.contains("书房") && !text.contains("办公室") && !text.contains("客厅"), "{text}");
}

#[tokio::test]
async fn after_set_name_the_hello_carries_the_new_name() {
    let key = rapp_wire::Key::new_local();
    let (a, _) = start_sharing_opts(|_| {}, (0, 0), true, Some(key.to_string().parse().unwrap())).await;
    let (b, _) = start_sharing_opts(|_| {}, (0, 0), true, Some(key.to_string().parse().unwrap())).await;
    let hosts = json!([{"id": b.id, "name": b.id, "lan": [a_addr(&b.svc).to_string()]}]);
    std::fs::write(a.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    login(&b, a.home.path()).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_name","name":" 书房 "})).await;
    assert_eq!(r, json!({"ok":true}));
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"hosts"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let seen = wait_log(b.home.path(), "trust", |v| v["id"] == json!(a.id)).await;
    assert_eq!(seen["name"], "书房", "{seen}");
}

#[tokio::test]
async fn set_name_rewrites_device_json_and_signs_the_next_commit() {
    let git_env = vec![
        ("GIT_CONFIG_GLOBAL".to_string(), "/dev/null".to_string()),
        ("GIT_CONFIG_NOSYSTEM".to_string(), "1".to_string()),
    ];
    let have_git = std::process::Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success());
    if !have_git {
        return;
    }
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
        data: Some(rapp_service::DataOpts {
            commit_every: Duration::from_millis(200),
            git_env: git_env.clone(),
            no_dev_tools: |_| false,
            ..rapp_service::DataOpts::system(root.clone())
        }),
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        resident: None,
        prelogin: false,
    })
    .await
    .unwrap();
    let id = ipc_once(&svc, &home, json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    let device = root.join("devices").join(&id).join("device.json");
    let name_in = |p: &Path| serde_json::from_slice::<Value>(&std::fs::read(p).unwrap()).unwrap()["name"].clone();
    assert_eq!(name_in(&device), "test-a");
    let r = ipc_once(&svc, &home, json!({"cmd":"set_name","name":"书房"})).await;
    assert_eq!(r, json!({"ok":true}));
    assert_eq!(name_in(&device), "书房", "rewritten at once");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").current_dir(&root).args(args).envs(git_env.clone()).output().unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let committed = |what: String, want: &'static str| {
        let git = &git;
        async move {
            let deadline = std::time::Instant::now() + WAIT;
            while !git(&["show", &format!("HEAD:{what}")]).contains(want) {
                assert!(std::time::Instant::now() < deadline, "{what} never committed");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    committed(format!("devices/{id}/device.json"), "书房").await;
    // The round that took it may have begun before the rename and signed with the old name; a
    // change made after it is signed with the new one.
    std::fs::write(root.join("clipboard").join("after.md"), "x").unwrap();
    committed("clipboard/after.md".into(), "x").await;
    assert_eq!(git(&["log", "-1", "--format=%s|%ae"]).trim(), "自动保存（书房）|书房");
    svc.stop();
}

// ---- the center service keeps this device's name ----

/// A port nothing listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// `GET <path>` on `127.0.0.1:<port>`, by hand: the JSON body, or None when nothing answers.
async fn http_get(port: u16, path: &str) -> Option<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let get = async {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let req = format!("GET {path} HTTP/1.1\r\nHost: rapp-state\r\nConnection: close\r\n\r\n");
        tcp.write_all(req.as_bytes()).await.ok()?;
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.ok()?;
        let (_, body) = text.split_once("\r\n\r\n")?;
        serde_json::from_str::<Value>(body.trim()).ok()
    };
    tokio::time::timeout(Duration::from_secs(5), get).await.ok().flatten()
}

/// Polls the center on `port` until it keeps `name` for `id`.
async fn center_has(port: u16, id: &str, name: &str) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let all = http_get(port, "/devices/v1/all").await;
        if all.as_ref().is_some_and(|v| v["devices"][id]["name"] == name) {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "the center does not have {name}: {all:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_center_gets_this_devices_name_when_it_is_reached_and_after_set_name() {
    let p = free_port();
    let services = json!({"center": {"on": false, "port": p, "store": "memory"}});
    let (a, _) = start_sharing(|h| std::fs::write(h.join("services.json"), services.to_string()).unwrap()).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"state","on":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    center_has(p, &a.id, "test-a").await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_name","name":"书房"})).await;
    assert_eq!(r, json!({"ok":true}));
    center_has(p, &a.id, "书房").await;
    let put = wait_log(a.home.path(), "own_name_put", |_| true).await;
    assert_eq!((put["id"].clone(), put["status"].clone()), (json!(a.id), json!(204)), "{put}");
    let text = std::fs::read_to_string(a.home.path().join("logs").join("service.log")).unwrap();
    assert!(!text.contains("书房"), "{text}");
}
