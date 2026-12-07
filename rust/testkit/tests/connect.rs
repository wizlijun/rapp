//! The connect string end to end (connect-string spec): A's service writes it, B's hub adds A from it.

mod common;

use common::*;
use rapp_wire::Connect;
use serde_json::{json, Value};
use std::net::SocketAddr;

/// Nothing listens there (discard port).
const DEAD: &str = "127.0.0.1:9";

/// A's own string, with `addrs` in place of this machine's LAN addresses.
async fn string_of(a: &TestService, addrs: &[SocketAddr]) -> String {
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"connect"})).await;
    let mut c = Connect::decode(r["text"].as_str().unwrap()).ok().unwrap();
    c.addrs = addrs.to_vec();
    c.encode()
}

fn add(text: &str) -> Value {
    json!({"cmd":"add_connect","text":text,"req":1})
}

fn added(a: &TestService) -> Value {
    json!({"event":"host_added","id":a.id,"name":"test-a","req":1})
}

/// The reply to the one request sent, past presence and the like.
async fn answer(hub: &mut Hub, cmd: Value) -> Value {
    hub.send(cmd).await;
    loop {
        let v = hub.next().await;
        if v["req"] == 1 {
            return v;
        }
    }
}

fn refused(a: &TestService) -> usize {
    let text = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap_or_default();
    text.lines().filter(|l| l.contains("bad password")).count()
}

#[tokio::test]
async fn the_service_writes_what_it_is() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let text = ipc.call(json!({"cmd":"connect"})).await["text"].as_str().unwrap().to_string();
    let c = Connect::decode(&text).ok().unwrap();
    assert_eq!((c.name.as_str(), c.id.as_str(), c.password.as_str()), ("test-a", a.id.as_str(), PASSWORD));
    assert!(c.addrs.iter().all(|x| x.port() == a.svc.port && !x.ip().is_loopback()), "{:?}", c.addrs);
    assert_eq!(ipc.call(json!({"cmd":"set_password","password":"new-pass"})).await["ok"], true);
    let text = ipc.call(json!({"cmd":"connect"})).await["text"].as_str().unwrap().to_string();
    assert_eq!(Connect::decode(&text).ok().unwrap().password, "new-pass");
    let log = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap_or_default();
    assert!(!log.contains("rapp-connect:") && !log.contains("new-pass"), "{log}");
}

#[tokio::test]
async fn reading_names_the_device_and_dials_nothing() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[DEAD.parse().unwrap()]).await;
    let r = hub.call(json!({"cmd":"read_connect","text":format!("给你：{text}"),"req":1})).await;
    assert_eq!(r, json!({"event":"connect_read","id":a.id,"name":"test-a","req":1}));
    for (text, why) in [("hello", "no connect string"), (&text[..60], "connect string incomplete")] {
        let r = hub.call(json!({"cmd":"read_connect","text":text,"req":1})).await;
        assert_eq!(r, json!({"event":"error","error":why,"req":1}));
    }
    hub.finish().await;
}

/// Neither side has a key: the LAN password login. A dead address first does not matter, and pasting again
/// leaves one device.
#[tokio::test]
async fn adds_without_any_key_past_a_dead_address() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[DEAD.parse().unwrap(), a_addr(&a.svc)]).await;
    for _ in 0..2 {
        assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    }
    let saved = saved_hosts(home.path());
    assert_eq!(saved.as_array().unwrap().len(), 1);
    assert_eq!(saved[0]["lan"], json!([a_addr(&a.svc).to_string()]));
    assert_eq!(answer(&mut hub, json!({"cmd":"apps","id":a.id,"req":1})).await["event"], "apps");
    hub.finish().await;
    let log = std::fs::read_to_string(home.path().join("logs/hub.log")).unwrap_or_default();
    assert!(!log.contains("rapp-connect:") && !log.contains(PASSWORD), "{log}");
    // Asking who answers leaves no refusal in A's log.
    let log = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap_or_default();
    assert!(!log.contains("refused") && !log.contains("auth_fail"), "{log}");
}

/// Another rApp at one of the addresses calls the password wrong: A is still found, on the LAN or the relay.
#[tokio::test]
async fn another_device_at_an_address_does_not_stop_it() {
    let rig = RelayRig::start().await;
    let other = service().await;
    ipc_once(&other.svc, other.home.path(), json!({"cmd":"set_password","password":"other-pass"})).await;
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[a_addr(&other.svc), a_addr(&a.svc)]).await;
    assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    hub.finish().await;

    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[a_addr(&other.svc)]).await;
    assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    hub.finish().await;
}

/// Added with a shared key once, and B has no key now: never by password, and it says so.
#[tokio::test]
async fn a_device_seen_with_a_key_is_not_added_by_password() {
    let a = service().await;
    let fp = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].clone();
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"test-a","password":"","lan":[a_addr(&a.svc).to_string()],"fp":fp}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[a_addr(&a.svc)]).await;
    let r = answer(&mut hub, add(&text)).await;
    assert_eq!(r, json!({"event":"error","error":"connect saved before","req":1}));
    assert_eq!(answer(&mut hub, json!({"cmd":"remove_host","id":a.id,"req":1})).await["event"], "hosts");
    assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    hub.finish().await;
}

/// B is on a relay of its own with another key: it stays there, its settings untouched.
#[tokio::test]
async fn another_key_on_b_is_left_alone() {
    let rig = RelayRig::start().await;
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let before = std::fs::read(home.path().join("service.json")).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[a_addr(&a.svc)]).await;
    assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    hub.finish().await;
    assert_eq!(std::fs::read(home.path().join("service.json")).unwrap(), before);
}

/// A password changed since the string was copied costs A one miss, however many addresses answer.
#[tokio::test]
async fn an_old_password_is_tried_once() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[a_addr(&a.svc), a_addr(&a.svc)]).await;
    ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_password","password":"new-pass"})).await;
    let r = answer(&mut hub, add(&text)).await;
    assert!(r["event"] == "error" && r["error"].as_str().unwrap().ends_with("bad password"), "{r}");
    hub.finish().await;
    assert_eq!(refused(&a), 1);
    assert!(!home.path().join("hosts.json").exists() || saved_hosts(home.path()) == json!([]));
}

/// Off A's LAN, with a relay both are on: found there by its ID.
#[tokio::test]
async fn off_the_lan_the_shared_relay_finds_it() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let text = string_of(&a, &[DEAD.parse().unwrap()]).await;
    assert_eq!(answer(&mut hub, add(&text)).await, added(&a));
    assert_eq!(saved_hosts(home.path())[0]["password"], json!(""), "reached over rapp/2: no password kept");
    hub.finish().await;
}

#[tokio::test]
async fn nothing_answers() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    for addrs in [vec![DEAD.parse().unwrap()], vec![]] {
        let r = answer(&mut hub, add(&string_of(&a, &addrs).await)).await;
        assert_eq!(r, json!({"event":"error","error":"connect unreachable","req":1}));
    }
    hub.finish().await;
}
