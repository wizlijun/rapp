//! Phones and pads register their device id with the relay (device id plan, Task 4; spec
//! 2026-12-02 §4.2): only the hub that owns `service.json` does, it writes `relay-registered.json`,
//! says `id_taken` once when another device holds the id, and closes what the relay pushes to it.

mod common;

use common::*;
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A phone's home: `service.json` with the relay, the key and the device id; returns its fingerprint too.
fn phone_home(rig: &RelayRig, id: &str) -> (TempDir, String) {
    let home = tempfile::tempdir().unwrap();
    let cfg = json!({"relay": rig.addr, "key": rig.key.to_string(), "id": id});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let fp = rapp_wire::Identity::load_or_create(home.path(), "device").unwrap().fp.to_string();
    (home, fp)
}

/// The fingerprint the relay has `id` registered to.
fn holder(rig: &RelayRig, id: &str) -> Option<String> {
    rig.relay.as_ref().expect("relay running").registry().by_id(id).map(|d| d.fp.to_string())
}

async fn wait_holder(rig: &RelayRig, id: &str, fp: &str) {
    let deadline = Instant::now() + WAIT;
    while holder(rig, id).as_deref() != Some(fp) {
        assert!(Instant::now() < deadline, "{id} never registered to {fp}: {:?}", holder(rig, id));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn registered_file(home: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(home.join("relay-registered.json")).ok()?).ok()
}

async fn wait_registered_file(home: &Path, want: &Value) {
    let deadline = Instant::now() + WAIT;
    while registered_file(home).as_ref() != Some(want) {
        assert!(Instant::now() < deadline, "relay-registered.json: {:?}", registered_file(home));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn hub_events(home: &Path, ev: &str) -> Vec<Value> {
    read_log(home, "hub.log").into_iter().filter(|v| v["ev"] == ev).collect()
}

/// How many `register` requests the relay audited for `fp`.
fn registers_by(rig: &RelayRig, fp: &str) -> usize {
    rig.relay.as_ref().expect("relay running").audit().flush();
    let lines = rapp_relay::audit::read(rig.data.path(), None, None, None).unwrap_or_default();
    lines.iter().filter(|v| v["ev"] == "register" && v["fp"] == fp).count()
}

#[tokio::test]
async fn a_hub_that_owns_access_registers_its_id() {
    let rig = RelayRig::start().await;
    let id = rapp_net::crypto::random_id();
    let (home, fp) = phone_home(&rig, &id);
    let before = std::fs::read(home.path().join("service.json")).unwrap();
    let bins = bins();
    let hub = Hub::start_owning(home.path(), bins.path());
    wait_holder(&rig, &id, &fp).await;
    wait_registered_file(home.path(), &json!({"relay": rig.addr, "id": id})).await;
    // Nothing was on file: the hub dialed the relay for this at once.
    let due = hub_events(home.path(), "relay_register_due");
    assert_eq!(due.len(), 1, "{due:?}");
    assert_eq!(due[0]["id"], json!(id));
    // The hub never writes service.json.
    assert_eq!(std::fs::read(home.path().join("service.json")).unwrap(), before);
    hub.finish().await;
}

#[tokio::test]
async fn the_desktop_hub_never_registers() {
    let rig = RelayRig::start().await;
    let id = rapp_net::crypto::random_id();
    let (home, _) = phone_home(&rig, &id);
    let bins = bins();
    let mut hub = Hub::start(home.path(), bins.path());
    // Connected and enrolled: whatever it would register, it would have by now.
    hub.wait_net(WAIT, |v| v["level"] == "strong" || v["level"] == "ok").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(holder(&rig, &id), None);
    assert_eq!(registered_file(home.path()), None);
    assert!(hub_events(home.path(), "relay_register_due").is_empty());
    hub.finish().await;
}

#[tokio::test]
async fn a_taken_id_is_said_once_and_not_registered_again() {
    let mut rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let taken = a.id.clone();
    let a_fp = holder(&rig, &taken).expect("a registered");
    let (home, fp) = phone_home(&rig, &taken);
    let before = std::fs::read(home.path().join("service.json")).unwrap();
    let bins = bins();
    let mut hub = Hub::start_owning(home.path(), bins.path());
    let ev = hub.wait_event("id_taken", WAIT, |_| true).await;
    assert_eq!(ev, json!({"event":"id_taken","id":taken}));
    assert_eq!(holder(&rig, &taken), Some(a_fp.clone()));
    assert_eq!(registered_file(home.path()), None);
    // The hub leaves service.json to the app.
    assert_eq!(std::fs::read(home.path().join("service.json")).unwrap(), before);
    // The dial at start and the network monitor may both have asked on the same connection.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let tried = registers_by(&rig, &fp);
    assert!(tried >= 1, "{tried}");

    // A new connection to the relay: the id is not tried again in this run.
    rig.stop().await;
    hub.wait_net(Duration::from_secs(20), |v| v["level"] == "down").await;
    rig.restart().await;
    hub.wait_net(Duration::from_secs(10), |v| v["level"] == "strong" || v["level"] == "ok").await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(registers_by(&rig, &fp), tried);
    let rest = hub.finish().await;
    assert!(rest.iter().all(|v| v["event"] != "id_taken"), "{rest:?}");
    assert_eq!(hub_events(home.path(), "id_taken").len(), 1);
    drop(a);
}

#[tokio::test]
async fn a_matching_relay_registered_json_needs_no_dial_at_start() {
    let rig = RelayRig::start().await;
    let id = rapp_net::crypto::random_id();
    let (home, fp) = phone_home(&rig, &id);
    let on_file = json!({"relay": rig.addr, "id": id});
    rapp_net::config::write_json(&home.path().join("relay-registered.json"), &on_file).unwrap();
    let bins = bins();
    let hub = Hub::start_owning(home.path(), bins.path());
    // It still registers on its own connection to the relay, just with no dial of its own for it.
    wait_holder(&rig, &id, &fp).await;
    assert!(hub_events(home.path(), "relay_register_due").is_empty());
    assert_eq!(registered_file(home.path()), Some(on_file));
    hub.finish().await;
}

#[tokio::test]
async fn streams_the_relay_pushes_to_a_phone_are_closed() {
    let rig = RelayRig::start().await;
    let id = rapp_net::crypto::random_id();
    let (home, fp) = phone_home(&rig, &id);
    let bins = bins();
    let hub = Hub::start_owning(home.path(), bins.path());
    wait_holder(&rig, &id, &fp).await;

    let other_home = tempfile::tempdir().unwrap();
    let other = rapp_wire::Identity::load_or_create(other_home.path(), "device").unwrap();
    let (_ep, c) = relay_conn(&rig, &other, &rig.key).await;

    // A lookup: the hub hangs up instead of answering, so the relay says offline.
    let e = c.connect_to(&id).await.unwrap_err();
    assert_eq!(e.to_string(), "offline");
    wait_log_in(home.path(), "hub.log", "relay_incoming_closed", |v| v["kind"] == "connect").await;

    // A relayed stream: closed, so the other end reads its end.
    let mut pipe = c.relay_to(&id).await.unwrap();
    pipe.write_all(b"hello\n").await.unwrap();
    pipe.flush().await.unwrap();
    let mut buf = [0u8; 64];
    let read = tokio::time::timeout(Duration::from_secs(5), pipe.read(&mut buf)).await;
    assert!(matches!(read, Ok(Ok(0)) | Ok(Err(_))), "{read:?}");
    wait_log_in(home.path(), "hub.log", "relay_incoming_closed", |v| v["kind"] == "relay").await;
    hub.finish().await;
}
