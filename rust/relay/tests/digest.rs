//! The tenant's digest `audit_digest` and what feeds it (security check spec 2026-12-28 §7.1, §10 items 4 and 15).
mod common;

use common::*;
use rapp_wire::msg::Req;
use rapp_wire::Identity;
use serde_json::Value;
use tokio::time::timeout;

const A_ID: &str = "123456789";
const GONE_ID: &str = "512345678";

async fn digest(d: &FakeDevice, since: u32) -> Value {
    d.req(&Req::AuditDigest { since, cursor: None }).await
}

fn fps_in(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for list in ["groups", "devices", "enrolls", "lockouts", "revoked"] {
        for x in v["digest"][list].as_array().into_iter().flatten() {
            out.extend(x["fp"].as_str().map(String::from));
        }
    }
    out
}

fn fails_of(v: &Value, fp: &str) -> u64 {
    v["digest"]["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| g["fp"] == fp && g["result"] == "unknown id" && g["to"] == GONE_ID)
        .map(|g| g["n"].as_u64().unwrap())
        .sum()
}

#[tokio::test]
async fn digest_counts_own_tenant_only() {
    let r = start_relay_without_key(|_| {}).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let a = FakeDevice::enrolled_with(&r, &ka).await;
    let b = FakeDevice::enrolled_with(&r, &kb).await;
    for _ in 0..3 {
        assert_eq!(a.connect_to(GONE_ID).await["error"], "unknown id");
    }
    // B's device, behind the same address, fails until it is locked.
    for _ in 0..7 {
        b.connect_to(GONE_ID).await;
    }
    let v = digest(&a, 60).await;
    assert_eq!(v["ok"], true, "{v}");
    let (fa, fb) = (a.id.fp.to_string(), b.id.fp.to_string());
    assert_eq!(fails_of(&v, &fa), 3, "{v}");
    let fps = fps_in(&v);
    assert!(fps.contains(&fa));
    assert!(!fps.contains(&fb), "another tenant's device is not in this one's digest: {v}");
    assert!(!v.to_string().contains(&fb));
    // Nor is B's lock A's: A still gets its answer (spec §10 item 15; with Q2-A no address is locked).
    assert_eq!(a.connect_to(GONE_ID).await["error"], "unknown id");
    assert_eq!(v["digest"]["devices"].as_array().unwrap().len(), 1);
    // B sees its own lock.
    let v = digest(&b, 60).await;
    let locks = v["digest"]["lockouts"].as_array().unwrap();
    assert!(!locks.is_empty() && locks.iter().all(|l| l["kind"] == "fp" && l["fp"] == fb.as_str()), "{v}");
}

#[tokio::test]
async fn neighbours_are_not_locked() {
    // Two enrolled devices behind one address (here 127.0.0.1): one asking for an ID that is not there ten times does
    // not lock the other out (spec §10 item 4, Q2-A).
    let r = start_relay(|_| {}).await;
    let host = FakeDevice::enrolled(&r).await;
    assert_eq!(host.register(A_ID, &[]).await["ok"], true);
    let phone = FakeDevice::enrolled(&r).await;
    let mac = FakeDevice::enrolled(&r).await;
    for _ in 0..10 {
        phone.connect_to(GONE_ID).await;
    }
    assert!(phone.connect_to(GONE_ID).await["error"].as_str().unwrap().starts_with("locked"), "the phone itself is locked");
    let v = timeout(WAIT, mac.connect_to(A_ID)).await.unwrap();
    assert_eq!(v["ok"], true, "{v}");
    let relay_locks: Vec<Value> = audit_lines(&r, "lockout").into_iter().filter(|l| l["tenant"].is_null()).collect();
    assert!(relay_locks.iter().all(|l| l["key"].as_str().unwrap().starts_with("fp:")), "{relay_locks:?}");
}

#[tokio::test]
async fn digest_shows_enrolls_devices_and_lockouts() {
    let r = start_relay(|_| {}).await;
    let phone = FakeDevice::enrolled(&r).await;
    assert_eq!(phone.register_as("938893344", rapp_wire::msg::DeviceKind::Phone).await["ok"], true);
    for _ in 0..5 {
        phone.connect_to(GONE_ID).await;
    }
    let v = digest(&phone, 60).await;
    let fp = phone.id.fp.to_string();
    let d = &v["digest"];
    assert_eq!(d["enrolls"][0]["fp"], fp.as_str(), "{v}");
    assert_eq!(d["enrolls"][0]["result"], "ok");
    assert_eq!(d["enrolls"][0]["ip"], "127.0.0.1");
    assert_eq!(d["devices"][0]["fp"], fp.as_str());
    assert_eq!(d["devices"][0]["id"], "938893344");
    assert!(d["devices"][0]["enrolled_at"].is_string());
    assert_eq!(d["devices"][0]["kind"], "phone", "{v}");
    assert_eq!(d["lockouts"][0]["kind"], "fp");
    assert_eq!(d["lockouts"][0]["secs"], 1);
    assert_eq!(fails_of(&v, &fp), 5);
    // The rules on it: a device that enrolled just now and nobody knows, asking for an ID that is not there until it
    // is locked: one finding, high.
    let digest: rapp_sec::Digest = serde_json::from_value(d.clone()).unwrap();
    let rep = rapp_sec::scan(&digest, &rapp_sec::Known::default(), "relay");
    assert_eq!(rep.findings.len(), 1, "{:?}", rep.findings);
    assert_eq!(rep.findings[0].rule, ["L1", "L2", "L4"]);
    assert_eq!(rep.findings[0].level, "高");
    // This machine knows it: the same as a setting gone wrong.
    let known = rapp_sec::Known { mine: [fp.clone()].into(), ..Default::default() };
    let rep = rapp_sec::scan(&digest, &known, "relay");
    assert_eq!((rep.findings[0].rule.clone(), rep.findings[0].level.as_str()), (vec!["L1".to_string(), "L2".into()], "中"));
}

#[tokio::test]
async fn revoked_device_is_in_the_tenant_audit() {
    let r = start_relay(|_| {}).await;
    let watcher = FakeDevice::enrolled(&r).await;
    let id = Identity::generate().unwrap();
    let gone = FakeDevice::enrolled_as(&r, same_identity(&id)).await;
    assert!(r.relay.revoke(&id.fp).await.changed);
    drop(gone);
    // It comes back twice within a minute: audited once.
    for _ in 0..2 {
        if let Ok(d) = FakeDevice::dial_as(&r, same_identity(&id)).await {
            let _ = timeout(WAIT, d.conn.closed()).await;
        }
    }
    let lines: Vec<Value> = audit_lines(&r, "revoked");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["tenant"], "default");
    assert_eq!(lines[0]["fp"], id.fp.to_string());
    let v = digest(&watcher, 60).await;
    assert_eq!(v["digest"]["revoked"][0]["fp"], id.fp.to_string(), "{v}");
}

#[tokio::test]
async fn digest_is_rate_limited_and_bounded() {
    let r = start_relay(|_| {}).await;
    let d = FakeDevice::enrolled(&r).await;
    assert_eq!(digest(&d, 0).await["error"], "bad request");
    assert_eq!(digest(&d, 2881).await["error"], "bad request");
    assert_eq!(digest(&d, 2880).await["ok"], true);
    assert_eq!(digest(&d, 60).await["ok"], true);
    assert_eq!(digest(&d, 60).await["error"], "limit");
    // The pages after a first one are not counted.
    let next = d.req(&Req::AuditDigest { since: 60, cursor: Some("k:junk".into()) }).await;
    assert_eq!(next["ok"], true, "{next}");
    // Another device has its own budget.
    let e = FakeDevice::enrolled(&r).await;
    assert_eq!(digest(&e, 60).await["ok"], true);
}

#[tokio::test]
async fn unenrolled_cannot_ask() {
    let r = start_relay(|_| {}).await;
    let d = FakeDevice::dial(&r).await;
    assert_eq!(digest(&d, 60).await["error"], "not enrolled");
}

#[tokio::test]
async fn digest_survives_restart() {
    let r = start_relay(|_| {}).await;
    let id = Identity::generate().unwrap();
    let phone = FakeDevice::enrolled_as(&r, same_identity(&id)).await;
    for _ in 0..3 {
        phone.connect_to(GONE_ID).await;
    }
    phone.close().await;
    let r = r.restart().await;
    let phone = FakeDevice::enrolled_as(&r, id).await;
    let v = digest(&phone, 60).await;
    assert_eq!(fails_of(&v, &phone.id.fp.to_string()), 3, "{v}");
}

#[tokio::test]
async fn moved_device_old_connection_is_closed_and_reads_no_old_digest() {
    // Device X is in A with two connections; on the second it brings B's key and moves (security check spec §7.1):
    // the first one, still A's, is closed and never reads A's digest again.
    let r = start_relay_without_key(|_| {}).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let stay = FakeDevice::enrolled_with(&r, &ka).await;
    let id = Identity::generate().unwrap();
    let old = FakeDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(old.enroll(&ka).await["ok"], true);
    let new = FakeDevice::dial_as(&r, id).await.unwrap();
    assert_eq!(new.enroll(&ka).await["ok"], true);
    assert_eq!(new.enroll(&kb).await["ok"], true);
    let fa = stay.id.fp.to_string();
    let closed = timeout(WAIT, old.conn.closed()).await.expect("the old connection is closed");
    match closed {
        quinn::ConnectionError::ApplicationClosed(c) => assert_eq!(&c.reason[..], b"moved"),
        e => panic!("closed by the relay, not {e:?}"),
    }
    let mut line = serde_json::to_vec(&Req::AuditDigest { since: 60, cursor: None }).unwrap();
    line.push(b'\n');
    if let Ok(v) = old.raw(&line).await {
        assert_ne!(v["ok"], true, "{v}");
        assert!(!v.to_string().contains(&fa), "{v}");
    }
    // The new connection reads B's digest: nothing of A's.
    let v = digest(&new, 60).await;
    assert_eq!(v["ok"], true, "{v}");
    assert!(!fps_in(&v).contains(&fa) && !v.to_string().contains(&fa), "{v}");
    assert!(fps_in(&v).contains(&new.id.fp.to_string()), "{v}");
    // A's device stays up.
    assert_eq!(digest(&stay, 60).await["ok"], true);
}
