//! The security check, phase 1, end to end: a device on the relay keeps asking for an ID that is not there; the
//! service's `sec_scan` (what `rapp sec scan` asks) reports it from the relay's digest (spec 2026-12-28 §10).

mod common;

use common::*;
use rapp_conn::relay::RelayConn;
use serde_json::{json, Value};

const GONE_ID: &str = "512345678";

#[tokio::test]
async fn scan_reports_relay_findings_and_sends_nothing() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    // A device nobody here knows enrolls and asks for an ID that is not there until it is locked.
    let id = rapp_wire::Identity::generate().unwrap();
    let ep = b_endpoint();
    let stranger = RelayConn::dial(&ep, &rig.addr, &rig.key, &id).await.unwrap();
    for _ in 0..6 {
        let _ = stranger.connect_to(GONE_ID).await;
    }
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let v = ipc.call(json!({"cmd": "sec_scan", "since": 60})).await;
    assert_eq!(v["ok"], true, "{v}");
    let findings = v["report"]["findings"].as_array().unwrap();
    let f: Vec<&Value> = findings.iter().filter(|f| f["subject"]["fp"] == id.fp.to_string()).collect();
    assert_eq!(f.len(), 1, "{v}");
    let rules: Vec<&str> = f[0]["rule"].as_array().unwrap().iter().filter_map(|r| r.as_str()).collect();
    assert_eq!(rules, ["L1", "L2", "L4"], "{v}");
    assert_eq!(f[0]["level"], "高");
    assert_eq!(f[0]["target"], GONE_ID);
    assert_eq!(f[0]["count"], 5, "five unknown ids, then it was locked");
    // The service itself is a device of the family: not a finding.
    let own = ipc.call(json!({"cmd": "status"})).await["fp"].as_str().unwrap().to_string();
    assert!(findings.iter().all(|f| f["subject"]["fp"] != own.as_str()), "{v}");
    assert_eq!(v["report"]["coverage"], json!([]));
    // A bad window is refused.
    assert_eq!(ipc.call(json!({"cmd": "sec_scan", "since": 0})).await["ok"], false);
    assert_eq!(ipc.call(json!({"cmd": "sec_scan", "since": 2881})).await["ok"], false);
    // Ten more runs (the relay's budget answers `limit` to most): nothing is sent anywhere (spec §10 item 5).
    for _ in 0..10 {
        let v = ipc.call(json!({"cmd": "sec_scan", "since": 60})).await;
        assert_eq!(v["ok"], true, "{v}");
    }
    let sent: Vec<Value> = log_events(a.home.path())
        .into_iter()
        .filter(|e| ["emit", "host_send", "outbox_sent", "push_sent"].contains(&e["ev"].as_str().unwrap_or("")))
        .collect();
    assert!(sent.is_empty(), "{sent:?}");
    stranger.close();
}

#[tokio::test]
async fn scan_without_a_relay_says_so() {
    let a = service().await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let v = ipc.call(json!({"cmd": "sec_scan"})).await;
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["report"]["findings"], json!([]));
    assert_eq!(v["report"]["coverage"], json!(["没有设中继，查不到中继那边"]));
}
