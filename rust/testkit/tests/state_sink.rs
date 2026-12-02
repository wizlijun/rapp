//! Where the state service is: a device that sees one in a share list tells the devices it knows.
//! A knows B and C (`hosts.json`); B and C know nobody.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::time::Duration;

/// A service on a fresh home, trusting `key`, with local ports from `first` on and, when given,
/// `shares` as its `shares.json`.
async fn start_on(first: u16, key: &rapp_wire::Key, shares: Option<Value>) -> TestService {
    let prepare = |home: &std::path::Path| {
        if let Some(shares) = shares {
            share_file(home, shares);
        }
    };
    start_sharing_opts(prepare, (first, 10), true, Some(key.to_string().parse().unwrap())).await.0
}

/// `a`'s `hosts.json` lists `others`, and `a` has logged in to each of them.
async fn knows(a: &TestService, others: &[&TestService]) {
    let hosts: Vec<Value> = others.iter().map(|o| json!({"id": o.id, "name": o.id, "lan": [a_addr(&o.svc).to_string()]})).collect();
    std::fs::write(a.home.path().join("hosts.json"), Value::Array(hosts).to_string()).unwrap();
    for o in others {
        login(o, a.home.path()).await;
    }
}

async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

/// The IDs in `s`'s IPC `state` sinks.
async fn sinks(s: &TestService) -> Vec<String> {
    let r = ipc(s, json!({"cmd":"state"})).await;
    assert_eq!(r["ok"], true, "{r}");
    r["sinks"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|x| x["id"].as_str().unwrap_or("").to_string()).collect()
}

/// Waits until `s`'s sinks are `want` (as a set).
async fn wait_sinks(s: &TestService, want: &[&str]) {
    let mut want: Vec<String> = want.iter().map(|w| w.to_string()).collect();
    want.sort();
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let mut got = sinks(s).await;
        got.sort();
        if got == want {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "sinks {got:?}, want {want:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn state_share(local: u16) -> Value {
    json!([{"port": 8102, "local": local, "kind": "state"}])
}

/// A knows B (sharing a state service) and C.
async fn three(first: u16) -> (TestService, TestService, TestService) {
    let key = rapp_wire::Key::new_local();
    let a = start_on(first, &key, None).await;
    let b = start_on(first + 10, &key, Some(state_share(first + 15))).await;
    let c = start_on(first + 20, &key, None).await;
    knows(&a, &[&b, &c]).await;
    (a, b, c)
}

#[tokio::test]
async fn a_sink_seen_in_shares_spreads() {
    let (a, b, c) = three(29200).await;
    assert!(sinks(&c).await.is_empty());
    let r = ipc(&a, json!({"cmd":"hosts"})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_sinks(&a, &[&b.id]).await;
    wait_sinks(&c, &[&b.id]).await;
    // B is not told about itself.
    assert!(sinks(&b).await.is_empty());
    let l = wait_log(a.home.path(), "state_sink", |v| v["id"] == b.id.as_str()).await;
    assert_eq!((l["port"].clone(), l["on"].clone(), l["from"].clone()), (json!(8102), json!(true), json!("shares")), "{l}");
    let l = wait_log(c.home.path(), "state_sink", |v| v["id"] == b.id.as_str()).await;
    assert_eq!(l["from"], "notice", "{l}");
    wait_log(a.home.path(), "state_sink_told", |v| v["sent"] == 1 && v["failed"] == 0).await;
    // Learned sinks are kept on disk.
    let saved: Value = serde_json::from_slice(&std::fs::read(c.home.path().join("state-sinks.json")).unwrap()).unwrap();
    assert_eq!(saved, json!([{"id": b.id, "port": 8102}]));
}

#[tokio::test]
async fn an_unshared_sink_is_forgotten_everywhere() {
    let (a, b, c) = three(29230).await;
    ipc(&a, json!({"cmd":"hosts"})).await;
    wait_sinks(&c, &[&b.id]).await;
    let r = ipc(&b, json!({"cmd":"unshare","port":8102})).await;
    assert_eq!(r["ok"], true, "{r}");
    ipc(&a, json!({"cmd":"hosts"})).await;
    wait_sinks(&a, &[]).await;
    wait_sinks(&c, &[]).await;
    let l = wait_log(c.home.path(), "state_sink", |v| v["on"] == false).await;
    assert_eq!((l["id"].as_str(), l["from"].as_str()), (Some(b.id.as_str()), Some("notice")), "{l}");
}

#[tokio::test]
async fn two_sinks_pick_the_same_one() {
    let key = rapp_wire::Key::new_local();
    let a = start_on(29260, &key, None).await;
    let b = start_on(29270, &key, Some(state_share(29275))).await;
    let c = start_on(29280, &key, Some(state_share(29285))).await;
    knows(&a, &[&b, &c]).await;
    ipc(&a, json!({"cmd":"hosts"})).await;
    wait_sinks(&a, &[&b.id, &c.id]).await;
    wait_sinks(&b, &[&c.id]).await;
    wait_sinks(&c, &[&b.id]).await;
    let r = ipc(&a, json!({"cmd":"state"})).await;
    let smaller = std::cmp::min(&b.id, &c.id);
    let chosen: Vec<&Value> = r["sinks"].as_array().unwrap().iter().filter(|s| s["chosen"] == true).collect();
    assert_eq!(chosen.len(), 1, "{r}");
    assert_eq!((chosen[0]["id"].as_str(), chosen[0]["local"].as_bool()), (Some(smaller.as_str()), Some(false)), "{r}");
    assert_eq!(chosen[0]["port"], 8102, "{r}");
}

#[tokio::test]
async fn no_sink_no_notice() {
    let key = rapp_wire::Key::new_local();
    let a = start_on(29100, &key, None).await;
    let b = start_on(29110, &key, Some(json!([{"port": 8102, "local": 29115}]))).await;
    let c = start_on(29120, &key, None).await;
    knows(&a, &[&b, &c]).await;
    let r = ipc(&a, json!({"cmd":"hosts"})).await;
    assert_eq!(r["hosts"][0]["shares"][0]["port"], 8102, "{r}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    for s in [&b, &c] {
        assert!(!log_events(s.home.path()).iter().any(|v| v["ev"] == "state_sink"), "{:?}", log_events(s.home.path()));
    }
    let a_log = log_events(a.home.path());
    assert!(!a_log.iter().any(|v| v["ev"] == "state_sink_told" || v["ev"] == "state_sink"), "{a_log:?}");
    assert!(sinks(&a).await.is_empty());
    assert!(!c.home.path().join("state-sinks.json").exists());
}

/// A lists B but never logged in to it, and B shares its center service (and something else). A still finds B's
/// center service and reaches it through a map of its own (center spec §11: the relay key is the gate for it); B lets
/// A in as a guest and pairs nothing.
#[tokio::test]
async fn a_center_is_reached_without_logging_in() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let key = rapp_wire::Key::new_local();
    let (center, _e1) = echo().await;
    let (other, _e2) = echo().await;
    let b = start_on(29510, &key, Some(json!([{"port": center, "local": 29515, "kind": "state"}, {"port": other, "local": 29516}]))).await;
    let a = start_on(29500, &key, None).await;
    let hosts = json!([{"id": b.id, "name": b.id, "lan": [a_addr(&b.svc).to_string()]}]);
    std::fs::write(a.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let r = ipc(&a, json!({"cmd":"hosts"})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_sinks(&a, &[&b.id]).await;
    let deadline = tokio::time::Instant::now() + WAIT;
    let url = loop {
        let r = ipc(&a, json!({"cmd":"state"})).await;
        if let Some(u) = r["url"].as_str() {
            break u.to_string();
        }
        assert!(tokio::time::Instant::now() < deadline, "no url: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let port: u16 = url.rsplit(':').next().unwrap().parse().unwrap_or_else(|_| panic!("{url}"));
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(b"hi").await.unwrap();
    tcp.shutdown().await.unwrap();
    let mut back = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut back)).await.unwrap().unwrap();
    assert_eq!(back, b"hi", "through {url}");
    assert!(!b.home.path().join("paired.json").exists() || std::fs::read_to_string(b.home.path().join("paired.json")).unwrap().trim() == "[]");
}

/// C has a host list, but B (the center service) is not on it: what C hears of B stays (center spec §11: the relay
/// key is all the center service asks for, no ID added by hand). Only a device taken off the list is forgotten.
#[tokio::test]
async fn a_center_heard_of_stays_off_the_host_list() {
    let key = rapp_wire::Key::new_local();
    let a = start_on(29530, &key, None).await;
    let b = start_on(29540, &key, Some(state_share(29545))).await;
    let c = start_on(29550, &key, None).await;
    knows(&a, &[&b, &c]).await;
    let hosts = json!([{"id": a.id, "name": a.id, "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(c.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    ipc(&a, json!({"cmd":"hosts"})).await;
    wait_log(c.home.path(), "state_sink", |v| v["id"] == b.id.as_str() && v["on"] == true).await;
    // C's own tell round follows the change at once; give it time to run.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(sinks(&c).await, std::slice::from_ref(&b.id));
    let gone: Vec<Value> = log_events(c.home.path()).into_iter().filter(|v| v["ev"] == "state_sink" && v["from"] == "hosts").collect();
    assert!(gone.is_empty(), "{gone:?}");
}
