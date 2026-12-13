#![cfg(unix)]
//! `reply_term` from a hub through an in-process relay to a service on A and the real `rapp-term` there: the
//! program gets the text and Return, the window keeps its size, and a seq that no longer holds is refused.

mod common;

use common::live_term::{bins_real, Win};
use common::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// The session named `reply`, as the hub lists it.
async fn listed(hub: &mut Hub, id: &str) -> Value {
    let end = Instant::now() + WAIT;
    loop {
        let r = hub.call(json!({"cmd":"terms","id":id,"req":"t"})).await;
        if let Some(t) = r["terms"].as_array().into_iter().flatten().find(|t| t["name"] == "reply") {
            return t.clone();
        }
        assert!(Instant::now() < end, "no reply session: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn reply_term_end_to_end() {
    let rig = RelayRig::start().await;
    let (bins, scratch) = (bins_real(), tempfile::tempdir().unwrap());
    let dir = bins.path().to_path_buf();
    // A dead LAN address: the hub can only go through the relay.
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| o.bin_dir = Some(dir)).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    std::fs::write(a.home.path().join("term.json"), r#"{"allow":true}"#).unwrap();
    let win = Win::start(&a.home.path().join("term"), scratch.path(), "reply");
    let hub_home = tempfile::tempdir().unwrap();
    hub_relay(hub_home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(hub_home.path(), bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");

    let row = listed(&mut hub, &a.id).await;
    assert_eq!(row["reply"], true, "{row}");
    let term = row["id"].as_str().unwrap().to_string();

    // Text and Return arrive; the answer names the terminal.
    let r = hub.call(json!({"cmd":"reply_term","id":a.id,"term":term,"text":"hello","enter":true,"req":2})).await;
    assert_eq!(r["event"], "term_replied", "{r}");
    assert_eq!(r["term"], term.as_str(), "{r}");
    assert_eq!(win.wait_lines(1).await, ["hello"]);

    // A seq that no longer holds: refused with the reason, nothing sent.
    let r = hub.call(json!({"cmd":"reply_term","id":a.id,"term":term,"seq":99,"keys":["x","Enter"],"req":3})).await;
    assert_eq!((&r["event"], &r["error"]), (&json!("error"), &json!("changed")), "{r}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(win.lines(), ["hello"]);

    // A's window was never resized.
    assert!(!win.output().contains("\x1b[8;"), "a resize reached the window");
    // Never the text in A's log, only that a reply came.
    let log = std::fs::read_to_string(a.home.path().join("logs/service.log")).unwrap_or_default();
    assert!(log.contains("reply_term") && !log.contains("hello"), "{log}");
    hub.finish().await;
}


/// The user folded A on this side (SF-261212-11): the hub leaves A alone, but an answer sent to it on purpose (「需要你」,
/// SF-261213-29) still goes, over a link of its own that is not kept, and A stays folded.
#[tokio::test]
async fn reply_term_reaches_a_folded_device() {
    let rig = RelayRig::start().await;
    let (bins, scratch) = (bins_real(), tempfile::tempdir().unwrap());
    let dir = bins.path().to_path_buf();
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| o.bin_dir = Some(dir)).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    std::fs::write(a.home.path().join("term.json"), r#"{"allow":true}"#).unwrap();
    let win = Win::start(&a.home.path().join("term"), scratch.path(), "reply");
    let hub_home = tempfile::tempdir().unwrap();
    hub_relay(hub_home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(hub_home.path(), bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    let term = listed(&mut hub, &a.id).await["id"].as_str().unwrap().to_string();

    hub.send(json!({"cmd":"folded","ids":[a.id]})).await;
    // Let the fold take: the link to A goes.
    tokio::time::sleep(Duration::from_millis(500)).await;
    hub.take_paths();
    let r = hub.call(json!({"cmd":"reply_term","id":a.id,"term":term,"text":"folded","enter":true,"req":2})).await;
    assert_eq!(r["event"], "term_replied", "{r}");
    assert_eq!(win.wait_lines(1).await, ["folded"]);
    // Nothing of it stays: no way to A is kept, as one would be for a device that is open.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let r = hub.call(json!({"cmd":"terms","id":a.id,"req":3})).await;
    assert_ne!(r["event"], "error", "{r}");
    assert!(hub.take_paths().iter().all(|p| p["id"] != a.id.as_str()), "a link to the folded device was kept");
    let log = std::fs::read_to_string(hub_home.path().join("logs/hub.log")).unwrap_or_default();
    assert!(log.contains("\"folded\""), "{log}");
    hub.finish().await;
}
