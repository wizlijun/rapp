//! Finding the center service through the relay (center spec §11): two devices on one relay that never added or
//! logged in to each other. X serves the center service; Y hears of it from the relay and reaches it.

mod common;
use common::*;

use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

async fn on_relay(rig: &RelayRig, map_ports: (u16, u16), center: Option<u16>) -> TestService {
    // An address nobody answers on: the devices reach each other by the relay only.
    let s = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        o.map_ports = map_ports;
        if let Some(port) = center {
            let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
            std::fs::write(o.home.join("services.json"), v.to_string()).unwrap();
        }
    })
    .await;
    let mut ipc = Ipc::open(&s.svc, s.home.path()).await;
    wait_status(&mut ipc, |v| v["relay"] == "connected").await;
    s
}

/// Polls `s`'s IPC `state` until `done` holds.
async fn wait_state(s: &TestService, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = ipc_once(&s.svc, s.home.path(), json!({"cmd":"state"})).await;
        if done(&r) {
            return r;
        }
        assert!(tokio::time::Instant::now() < deadline, "{what}: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn sink_ids(r: &Value) -> Vec<String> {
    r["sinks"].as_array().map(|a| a.iter().filter_map(|s| s["id"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// One HTTP GET of `path` on `url` (`http://host:port`): the status line.
async fn get(url: &str, path: &str) -> String {
    let addr = url.trim_start_matches("http://").replace("localhost", "127.0.0.1");
    let mut tcp = tokio::time::timeout(WAIT, tokio::net::TcpStream::connect(&addr)).await.unwrap().unwrap();
    tcp.write_all(format!("GET {path} HTTP/1.0\r\nHost: x\r\n\r\n").as_bytes()).await.unwrap();
    let mut back = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut back)).await.unwrap().unwrap();
    String::from_utf8_lossy(&back).lines().next().unwrap_or("").to_string()
}

#[tokio::test]
async fn a_center_on_the_relay_is_found_and_reached_without_adding_its_device() {
    let rig = RelayRig::start().await;
    let x = on_relay(&rig, (29600, 10), Some(free_port())).await;
    wait_state(&x, "X's center service runs", |r| r["running"] == true).await;
    let y = on_relay(&rig, (29610, 10), None).await;
    assert!(!y.home.path().join("hosts.json").exists());
    let r = wait_state(&y, "Y finds X's center service", |r| sink_ids(r) == [x.id.clone()] && r["url"].is_string()).await;
    let url = r["url"].as_str().unwrap().to_string();
    let line = get(&url, "/v1/routes").await;
    assert!(line.contains(" 200"), "{line} from {url}");
    let l = wait_log(y.home.path(), "state_sink", |v| v["id"] == x.id.as_str()).await;
    assert_eq!((&l["from"], &l["on"]), (&json!("relay"), &json!(true)), "{l}");
    // X let Y in as a guest of its center service alone: nothing is paired.
    assert!(!x.home.path().join("paired.json").exists() || std::fs::read_to_string(x.home.path().join("paired.json")).unwrap().trim() == "[]");
    // X turns its center service off: Y forgets it.
    let r = ipc_once(&x.svc, x.home.path(), json!({"cmd":"state","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_state(&y, "Y forgets X's center service", |r| sink_ids(r).is_empty()).await;
}

/// A phone (no service of its own) on the same relay, that never added X: the relay's list gives its hub a map to X's
/// center service, of kind `state`, which the app takes as the center service's address.
#[tokio::test]
async fn a_phone_maps_a_center_on_the_relay_without_adding_its_device() {
    let rig = RelayRig::start().await;
    let x = on_relay(&rig, (29620, 10), Some(free_port())).await;
    let port = wait_state(&x, "X's center service runs", |r| r["running"] == true).await["port"].as_u64().unwrap();
    let home = tempfile::tempdir().unwrap();
    let cfg = json!({"relay": rig.addr, "key": rig.key.to_string(), "id": rapp_net::crypto::random_id()});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let mut hub = Hub::start_phone(home.path(), x.bins.path(), (29630, 10));
    let is_x = |m: &Value| m["id"] == x.id.as_str() && m["port"] == port && m["kind"] == "state";
    let ev = hub.wait_event("ports", WAIT, |v| v["maps"].as_array().is_some_and(|a| a.iter().any(is_x))).await;
    let local = ev["maps"].as_array().unwrap().iter().find(|m| is_x(m)).unwrap()["local"].as_u64().unwrap();
    let line = get(&format!("http://localhost:{local}"), "/v1/routes").await;
    assert!(line.contains(" 200"), "{line}");
    let r = ipc_once(&x.svc, x.home.path(), json!({"cmd":"state","on":false})).await;
    assert_eq!(r["ok"], true, "{r}");
    hub.wait_event("ports", WAIT, |v| v["maps"].as_array().is_some_and(|a| !a.iter().any(|m| m["id"] == x.id.as_str()))).await;
}
