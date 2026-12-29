//! Components (components spec 2026-12-01): `components`, `watch_components` and `set_component` between devices and on
//! the local IPC, and 系统资源 switched off and on again (§9).

mod common;
use common::sharing::*;
use common::*;

use quinn::{Connection, Endpoint};
use rapp_net::line::{read_json, write_json};
use rapp_net::quic::{bi, BiStream, ALPN_PEER};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// B, authenticated by password (the endpoint must outlive the connection).
async fn b(a: &TestService) -> (Endpoint, Connection) {
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    (ep, conn)
}

async fn next(s: &mut BiStream) -> Value {
    tokio::time::timeout(WAIT, read_json(s)).await.expect("a line in time").unwrap()
}

fn item<'a>(list: &'a Value, id: &str) -> &'a Value {
    list["components"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("no {id}: {list}"))
}

/// `req` until the reply is ok: the sampler's first tick may not have come yet.
async fn load_ok(conn: &Connection) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = req(conn, json!({"op":"load"})).await;
        if r["ok"] == true {
            return r;
        }
        assert_eq!(r["error"], "no data", "{r}");
        assert!(tokio::time::Instant::now() < deadline, "never any data: {r}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn set_local(a: &TestService, cmd: Value) -> Value {
    let mut cmd = cmd;
    cmd["cmd"] = json!("set_component");
    ipc_once(&a.svc, a.home.path(), cmd).await
}

fn saved(home: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join("components.json")).unwrap()).unwrap()
}

/// The Host's profile (Host profile spec §4.7): as `ai_usage_tasks`, not for a device logged in by password; asked over
/// the IPC while the Host component is off, `component_off`.
#[tokio::test]
async fn the_host_profile_takes_a_trusted_device() {
    let a = service().await;
    let (_ep, conn) = b(&a).await;
    assert_eq!(req(&conn, json!({"op":"host_profile"})).await, json!({"ok":false,"error":"not supported"}));
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"host_profile"})).await;
    assert_eq!(r, json!({"ok":false,"error":"component_off","component":"host"}));
}

/// A service with the Host component (off) and a data root of its own: the Host's default directory is
/// `<data root>/agent/<id>`.
async fn with_host() -> (TestService, tempfile::TempDir) {
    let (home, bins, root) = (tempfile::tempdir().unwrap(), bins(), tempfile::tempdir().unwrap());
    service_json(home.path());
    let svc = rapp_service::Service::start(rapp_service::Opts {
        home: home.path().to_path_buf(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.path().join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: Some(root.path().to_path_buf()),
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: (0, 0),
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: Some(rapp_service::HostOpts { checks: false, ..rapp_service::HostOpts::system() }),
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    (TestService { svc, home, bins, id }, root)
}

/// The Host's settings (Host settings spec §6): as `host_profile`, not for a device logged in by password. Over the IPC a
/// Host is put to work in the default directory, then its `rapp-host.json` is read and changed there.
#[tokio::test]
async fn host_settings_take_a_trusted_device_and_put_a_host_to_work() {
    let (a, root) = with_host().await;
    let dir = root.path().join("agent").join(&a.id);
    let (_ep, conn) = b(&a).await;
    let init = json!({"dir": dir, "harness": "claude", "name": "小汇", "since": "2026-12-01", "call": "峻哥"});
    let mut asks = vec![json!({"op":"host_get"}), json!({"op":"host_set","call":"x"})];
    asks.push(json!({"op":"host_init"}));
    asks[2].as_object_mut().unwrap().extend(init.as_object().unwrap().clone());
    for ask in asks {
        assert_eq!(req(&conn, ask.clone()).await, json!({"ok":false,"error":"not supported"}), "{ask}");
    }
    for ev in ["host_get_refused", "host_set_refused", "host_init_refused"] {
        wait_log(a.home.path(), ev, |_| true).await;
    }
    assert!(!dir.exists(), "nothing done for it");

    // No Host yet: nothing to read.
    let got = ipc_once(&a.svc, a.home.path(), json!({"cmd":"host_get"})).await;
    assert_eq!((&got["ok"], &got["config"], &got["rev"]), (&json!(true), &Value::Null, &Value::Null), "{got}");
    assert_eq!(got["dir"], json!(dir));

    let mut cmd = init.clone();
    cmd["cmd"] = json!("host_init");
    let r = ipc_once(&a.svc, a.home.path(), cmd).await;
    let steps: Vec<&str> = r["steps"].as_array().unwrap().iter().map(|s| s["step"].as_str().unwrap()).collect();
    assert_eq!(steps, ["dir", "config", "docs", "skills", "component"], "{r}");
    assert!(r["steps"].as_array().unwrap()[..4].iter().all(|s| s["ok"] == true), "{r}");
    // Only where the component runs is it switched on.
    let supported = cfg!(any(target_os = "macos", target_os = "linux", windows));
    assert_eq!(r["ok"], supported, "{r}");
    assert!(dir.join("MISSION.md").is_file() && dir.join(".rapp-host/greet").is_file());
    if supported {
        let list = ipc_once(&a.svc, a.home.path(), json!({"cmd":"components"})).await;
        let host = item(&list, "host");
        assert_eq!(host["on"], true, "{host}");
        assert_eq!(host["config"], json!({"dir": dir, "start": ["claude"], "name": "小汇", "patrol": true}));
    }
    wait_log(a.home.path(), "host_init", |v| v["ok"] == supported).await;

    let got = ipc_once(&a.svc, a.home.path(), json!({"cmd":"host_get"})).await;
    assert_eq!(got["config"]["profile"], json!({"name": "小汇", "since": "2026-12-01", "call": "峻哥"}), "{got}");
    let rev = got["rev"].clone();
    let set = json!({"cmd":"host_set","rev": rev,"set":{"every_minutes": 30}});
    let r = ipc_once(&a.svc, a.home.path(), set.clone()).await;
    assert_eq!(r["ok"], true, "{r}");
    let got = ipc_once(&a.svc, a.home.path(), json!({"cmd":"host_get"})).await;
    assert_eq!((&got["rev"], &got["config"]["every_minutes"]), (&r["rev"], &json!(30)));
    // The same again, at the old revision: stale, with the file as it is.
    let r = ipc_once(&a.svc, a.home.path(), set).await;
    assert_eq!((&r["error"], &r["rev"], &r["config"]["every_minutes"]), (&json!("stale"), &got["rev"], &json!(30)), "{r}");
    let logged = wait_log(a.home.path(), "host_set", |v| v["result"] == "stale").await;
    assert_eq!(logged["keys"], json!(["every_minutes"]));
}

#[tokio::test]
async fn load_is_a_component_on_by_default() {
    let a = service().await;
    let (_ep, conn) = b(&a).await;
    load_ok(&conn).await;
    let r = req(&conn, json!({"op":"components"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let load = item(&r, "load");
    assert_eq!((&load["on"], &load["default"], &load["supported"]), (&json!(true), &json!(true), &json!(true)), "{r}");
    assert_eq!(load["name"], "系统资源");
    assert_eq!(load["status"], "running", "{r}");
    assert!(!a.home.path().join("components.json").exists(), "nothing written until a change");
    // The local IPC lists the same.
    let l = ipc_once(&a.svc, a.home.path(), json!({"cmd":"components"})).await;
    assert_eq!(item(&l, "load")["on"], true, "{l}");
    // And follows it: the connection carries the list from then on.
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let first = ipc.call(json!({"cmd":"watch_components"})).await;
    assert_eq!(item(&first, "load")["on"], true, "{first}");
    set_local(&a, json!({"id":"load","on":false})).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let line = tokio::time::timeout_at(deadline, ipc.next()).await.expect("a line in time");
        if item(&line, "load")["on"] == false {
            break;
        }
    }
    let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["components_unreadable"], false, "{st}");
}

#[tokio::test]
async fn switching_load_off_ends_its_watch_and_answers_off() {
    let a = service().await;
    let (_ep, conn) = b(&a).await;
    load_ok(&conn).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"watch_load"})).await.unwrap();
    assert_eq!(next(&mut s).await["ok"], true);

    let r = set_local(&a, json!({"id":"load","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!((&r["component"]["on"], &r["component"]["status"]), (&json!(false), &json!("off")), "{r}");
    assert_eq!(saved(a.home.path())["components"]["load"]["on"], false);
    // The open watch ends with `component_off` (sample lines may come first).
    let off = json!({"ok":false,"error":"component_off","component":"load"});
    loop {
        let line = next(&mut s).await;
        if line["ok"] != true {
            assert_eq!(line, off);
            break;
        }
    }
    let mut rest = Vec::new();
    let read = tokio::time::timeout(WAIT, tokio::io::AsyncReadExt::read_to_end(&mut s, &mut rest)).await;
    assert!(read.is_ok(), "the watch did not end");
    // Every way of asking says it is off, not unknown.
    assert_eq!(req(&conn, json!({"op":"load"})).await, off);
    assert_eq!(req(&conn, json!({"op":"watch_load"})).await, off);
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"load"})).await, off);
    let all = ipc_once(&a.svc, a.home.path(), json!({"cmd":"load_all"})).await;
    assert_eq!(all["devices"][0]["error"], "component_off", "{all}");
    let set = wait_log(a.home.path(), "component_set", |v| v["id"] == "load").await;
    assert_eq!((&set["on"], &set["by"]), (&json!(false), &json!("local")), "{set}");

    // On again: data comes back, from a fresh history.
    let r = set_local(&a, json!({"id":"load","on":true})).await;
    assert_eq!(r["component"]["on"], true, "{r}");
    let back = load_ok(&conn).await;
    assert!(back["headroom"].is_u64(), "{back}");
}

#[tokio::test]
async fn the_switch_survives_a_restart() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    std::fs::write(home.path().join("components.json"), r#"{"version":1,"components":{"load":{"on":false}}}"#).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let a = TestService { id: String::new(), svc, home, bins };
    let (_ep, conn) = b(&a).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(req(&conn, json!({"op":"load"})).await["error"], "component_off");
    let r = req(&conn, json!({"op":"components"})).await;
    assert_eq!((&item(&r, "load")["on"], &item(&r, "load")["status"]), (&json!(false), &json!("off")), "{r}");
}

#[tokio::test]
async fn a_broken_components_json_runs_the_defaults() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    std::fs::write(home.path().join("components.json"), "{not json").unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let a = TestService { id: String::new(), svc, home, bins };
    let (_ep, conn) = b(&a).await;
    load_ok(&conn).await;
    let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["components_unreadable"], true, "{st}");
    assert_eq!(std::fs::read_to_string(a.home.path().join("components.json")).unwrap(), "{not json");
    wait_log(a.home.path(), "components_unreadable", |_| true).await;
}

#[tokio::test]
async fn watch_components_follows_every_change() {
    let a = service().await;
    let (_ep, conn) = b(&a).await;
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &json!({"op":"watch_components"})).await.unwrap();
    let first = next(&mut s).await;
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(item(&first, "load")["on"], true);
    set_local(&a, json!({"id":"load","on":false})).await;
    loop {
        let line = next(&mut s).await;
        assert_eq!(line["ok"], true, "{line}");
        if item(&line, "load")["on"] == false && item(&line, "load")["status"] == "off" {
            break;
        }
    }
}

#[tokio::test]
async fn a_password_connection_cannot_switch_a_component() {
    let (a, _key) = start_sharing(|_| {}).await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), ALPN_PEER).await;
    let r = req(&conn, json!({"op":"auth","password":PASSWORD,"name":"old-b"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = req(&conn, json!({"op":"set_component","id":"load","on":false})).await;
    assert_eq!(r, json!({"ok":false,"error":"not supported"}));
    let l = wait_log(a.home.path(), "component_refused", |_| true).await;
    assert_eq!((&l["reason"], &l["id"]), (&json!("not supported"), &json!("load")), "{l}");
    assert!(!a.home.path().join("components.json").exists());
    // Reading is open to it.
    assert_eq!(req(&conn, json!({"op":"components"})).await["ok"], true);
}

#[tokio::test]
async fn b_switches_a_component_and_is_named_for_it() {
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    let r = ask(&a, &key, &b, json!({"op":"set_component","id":"load","on":false})).await.0;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["component"]["on"], false, "{r}");
    let set = wait_log(a.home.path(), "component_set", |v| v["id"] == "load").await;
    assert!(set["by"].is_string() && set["by"] != "local", "{set}");
    assert!(!set["peer"].as_str().unwrap_or_default().is_empty(), "{set}");
    let r = ask(&a, &key, &b, json!({"op":"set_component","id":"nothing","on":true})).await.0;
    assert_eq!(r, json!({"ok":false,"error":"unknown component"}));
    let r = ask(&a, &key, &b, json!({"op":"set_component","id":"load","config":{"x":1},"rev":0})).await.0;
    assert!(r["error"].as_str().unwrap().starts_with("bad config"), "{r}");
    let r = ask(&a, &key, &b, json!({"op":"set_component","id":"load"})).await.0;
    assert_eq!(r, json!({"ok":false,"error":"on or config required"}));
}

fn hub_trusting(key: &rapp_wire::Key) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"relay": "", "key": key.to_string()})).unwrap();
    home
}

/// The hub's answer to the request sent with `req`.
async fn answer(hub: &mut Hub, v: Value) -> Value {
    let req = v["req"].clone();
    hub.send(v).await;
    tokio::time::timeout(WAIT, async {
        loop {
            let r = hub.next().await;
            if r["req"] == req {
                return r;
            }
        }
    })
    .await
    .expect("an answer in time")
}

#[tokio::test]
async fn a_trusted_hub_lists_and_switches() {
    let (a, key) = start_sharing(|_| {}).await;
    let h = hub_trusting(&key);
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(h.path().join("hosts.json"), hosts.to_string()).unwrap();
    login(&a, h.path()).await;
    let mut hub = Hub::start(h.path(), a.bins.path());
    let (_, r) = hub.call_learning_fp(json!({"cmd":"components","id":a.id,"req":1}), &a.id).await;
    assert_eq!((&r["event"], &r["id"]), (&json!("components"), &json!(a.id)), "{r}");
    assert_eq!(r["components"][0]["id"], "load", "{r}");
    let r = answer(&mut hub, json!({"cmd":"set_component","id":a.id,"component":"load","on":false,"req":2})).await;
    assert_eq!((&r["event"], &r["component"]["on"]), (&json!("set_component"), &json!(false)), "{r}");
    // Settings read at an old rev: the newest come back for the GUI to show.
    let r = answer(&mut hub, json!({"cmd":"set_component","id":a.id,"component":"load","config":{"x":1},"rev":5,"req":3})).await;
    assert_eq!((&r["event"], &r["stale"], &r["component"]["rev"]), (&json!("set_component"), &json!(true), &json!(0)), "{r}");
    let r = answer(&mut hub, json!({"cmd":"set_component","id":a.id,"component":"load","on":"yes","req":4})).await;
    assert_eq!(r, json!({"event":"error","error":"bad on","req":4}));
    hub.finish().await;
}

#[tokio::test]
async fn components_by_device_name_on_the_ipc() {
    let a = service().await;
    let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    let (id, name) = (st["id"].as_str().unwrap().to_string(), st["name"].as_str().unwrap().to_string());
    for d in [id.clone(), name.to_uppercase()] {
        let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"components","device":d})).await;
        assert_eq!((&r["ok"], &r["device"], &r["name"]), (&json!(true), &json!(id), &json!(name)), "{r}");
        assert_eq!(item(&r, "load")["on"], true);
    }
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_component","device":id,"id":"load","on":false})).await;
    assert_eq!(r["component"]["on"], false, "{r}");
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"components","device":"nobody"})).await;
    assert_eq!(r, json!({"ok":false,"error":"unknown name"}));
}
