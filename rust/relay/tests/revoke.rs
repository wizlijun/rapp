//! `revoke` from a device (security check spec 2026-12-28 §7.2, P4 plan design 1–2): only a computer of the tenant,
//! enrolled and known as a computer at least 72 hours ago, revokes another device of its own tenant, at most 3 a day.
mod common;

use std::path::Path;
use std::time::{Duration, SystemTime};

use common::*;
use rapp_wire::msg::DeviceKind;
use rapp_wire::{Fp, Identity};
use serde_json::Value;
use tokio::time::timeout;

const MAC_ID: &str = "111111111";
const PHONE_ID: &str = "222222222";

/// Sets `fields` (`enrolled_at`, `kind_at`: those the record has) of each of `fps` to `hours` ago in every tenant's
/// `devices.json` under `data`.
fn backdate(data: &Path, fps: &[Fp], fields: &[&str], hours: u64) {
    let at = rapp_net::log::timestamp(SystemTime::now() - Duration::from_secs(hours * 3600));
    let fps: Vec<String> = fps.iter().map(|f| f.to_string()).collect();
    for dir in std::fs::read_dir(data.join("users")).unwrap().flatten() {
        let path = dir.path().join("devices.json");
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let mut v: Value = serde_json::from_str(&text).unwrap();
        for d in v["devices"].as_array_mut().unwrap() {
            if fps.iter().any(|f| d["fp"] == f.as_str()) {
                for &k in fields {
                    if d.get(k).is_some() {
                        d[k] = at.clone().into();
                    }
                }
            }
        }
        std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    }
}

/// The relay again with `ids` enrolled (and given their kind) `hours` ago.
async fn aged(r: TestRelay, ids: &[&Identity], hours: u64) -> TestRelay {
    aged_only(r, ids, &["enrolled_at", "kind_at"], hours).await
}

/// The relay again with `fields` of `ids` set to `hours` ago.
async fn aged_only(r: TestRelay, ids: &[&Identity], fields: &[&str], hours: u64) -> TestRelay {
    let fps: Vec<Fp> = ids.iter().map(|i| i.fp).collect();
    r.restart_with(|data| backdate(data, &fps, fields, hours)).await
}

/// A device that registered `id` as `kind`, on a relay restarted with it enrolled 73 hours ago: (relay, identity).
async fn old_device(r: TestRelay, id: &str, kind: Option<DeviceKind>) -> (TestRelay, Identity) {
    let me = Identity::generate().unwrap();
    let d = FakeDevice::enrolled_as(&r, same_identity(&me)).await;
    let v = match kind {
        Some(k) => d.register_as(id, k).await,
        None => d.register(id, &[]).await,
    };
    assert_eq!(v["ok"], true, "{v}");
    d.close().await;
    (aged(r, &[&me], 73).await, me)
}

async fn again(r: &TestRelay, id: &Identity) -> FakeDevice {
    FakeDevice::dial_as(r, same_identity(id)).await.expect("dial again")
}

fn close_code(e: quinn::ConnectionError) -> u64 {
    match e {
        quinn::ConnectionError::ApplicationClosed(c) => c.error_code.into_inner(),
        e => panic!("closed by the relay, not {e:?}"),
    }
}

#[tokio::test]
async fn a_computer_revokes_a_device_of_its_tenant() {
    let r = start_relay(|_| {}).await;
    let (r, mac_id) = old_device(r, MAC_ID, Some(DeviceKind::Computer)).await;
    let mac = again(&r, &mac_id).await;
    let phone = FakeDevice::enrolled(&r).await;
    assert_eq!(phone.register_as(PHONE_ID, DeviceKind::Phone).await["ok"], true);
    let mut watcher = FakeDevice::enrolled(&r).await;
    let gone = phone.id.fp;

    let v = mac.revoke(PHONE_ID).await;
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["changed"], true, "{v}");
    assert_eq!(v["fp"], gone.to_string());
    let code = close_code(timeout(WAIT, phone.conn.closed()).await.expect("the phone is cut off"));
    assert_eq!(code, 2);
    loop {
        if watcher.next_revoked().await.contains(&gone) {
            break;
        }
    }
    let lines = audit_lines(&r, "revoke");
    let line = lines.iter().find(|l| l["fp"] == gone.to_string()).expect("audited");
    assert_eq!(line["tenant"], "default", "{line}");
    assert_eq!(line["by"], mac_id.fp.to_string(), "{line}");
    assert_eq!(line["via"], "device", "{line}");
    assert!(line["from"].as_str().unwrap().starts_with("127.0.0.1:"), "{line}");
    // Again: nothing changes, by fingerprint prefix too.
    let v = mac.revoke(&gone.to_string()[..12]).await;
    assert_eq!((v["ok"].clone(), v["changed"].clone()), (true.into(), false.into()), "{v}");
    assert_eq!(audit_lines(&r, "revoke").len(), 1);
    // And it cannot come back.
    if let Ok(d) = FakeDevice::dial_as(&r, same_identity(&phone.id)).await {
        assert_eq!(close_code(timeout(WAIT, d.conn.closed()).await.unwrap()), 2);
    }
}

#[tokio::test]
async fn only_a_computer_enrolled_72_hours_ago_may_revoke() {
    let r = start_relay(|_| {}).await;
    let target = Identity::generate().unwrap();
    let t = FakeDevice::enrolled_as(&r, same_identity(&target)).await;
    assert_eq!(t.register("999999999", &[]).await["ok"], true);
    t.close().await;
    let phone = Identity::generate().unwrap();
    let p = FakeDevice::enrolled_as(&r, same_identity(&phone)).await;
    assert_eq!(p.register_as(PHONE_ID, DeviceKind::Phone).await["ok"], true);
    p.close().await;
    let plain = Identity::generate().unwrap();
    let p = FakeDevice::enrolled_as(&r, same_identity(&plain)).await;
    assert_eq!(p.register(MAC_ID, &[]).await["ok"], true);
    p.close().await;
    let r = aged(r, &[&target, &phone, &plain], 100).await;
    // A computer that enrolled just now (a phone's key brought by a new key pair, say).
    let new = FakeDevice::enrolled(&r).await;
    assert_eq!(new.register_as("333333333", DeviceKind::Computer).await["ok"], true);
    for (who, why) in [(again(&r, &phone).await, "phone"), (again(&r, &plain).await, "no kind"), (new, "new computer")] {
        let v = who.revoke("999999999").await;
        assert_eq!(v["error"], "not a computer", "{why}: {v}");
    }
    assert!(audit_lines(&r, "revoke").is_empty());
    assert!(!r.relay.registry().get(&target.fp).unwrap().revoked);
    // 71 hours is not enough either.
    let r = aged(r, &[&plain], 71).await;
    let p = again(&r, &plain).await;
    assert_eq!(p.register_as(MAC_ID, DeviceKind::Computer).await["ok"], true);
    assert_eq!(p.revoke("999999999").await["error"], "not a computer");
}

/// A device enrolled long ago that never said what it is (a phone that never registered, say) and now says
/// `computer` (someone with its private key, say) waits 72 hours from then.
#[tokio::test]
async fn the_72_hours_count_from_when_it_said_computer() {
    let r = start_relay(|_| {}).await;
    let target = Identity::generate().unwrap();
    let t = FakeDevice::enrolled_as(&r, same_identity(&target)).await;
    assert_eq!(t.register("999999999", &[]).await["ok"], true);
    t.close().await;
    let me = Identity::generate().unwrap();
    FakeDevice::enrolled_as(&r, same_identity(&me)).await.close().await;
    let r = aged(r, &[&target, &me], 200).await;
    let d = again(&r, &me).await;
    assert_eq!(d.register_as(MAC_ID, DeviceKind::Computer).await["ok"], true);
    assert!(r.relay.registry().get(&me.fp).unwrap().kind_at.is_some());
    assert_eq!(d.revoke("999999999").await["error"], "not a computer", "enrolled 200 hours ago, a computer just now");
    d.close().await;
    let r = aged_only(r, &[&me], &["kind_at"], 71).await;
    let d = again(&r, &me).await;
    assert_eq!(d.revoke("999999999").await["error"], "not a computer", "71 hours");
    d.close().await;
    let r = aged_only(r, &[&me], &["kind_at"], 73).await;
    let d = again(&r, &me).await;
    let v = d.revoke("999999999").await;
    assert_eq!(v["changed"], true, "73 hours: {v}");
}

/// A computer that someone else controls cannot revoke the whole family: 3 a day; one revoked already does not count.
#[tokio::test]
async fn three_a_day() {
    let r = start_relay(|_| {}).await;
    let (r, mac_id) = old_device(r, MAC_ID, Some(DeviceKind::Computer)).await;
    let mac = again(&r, &mac_id).await;
    let reg = r.relay.registry();
    let fps: Vec<Fp> = (1..=4u8).map(|n| Fp([n; 32])).collect();
    for fp in &fps {
        reg.enroll(*fp, "default").unwrap();
    }
    for fp in &fps[..3] {
        let v = mac.revoke(&fp.to_string()).await;
        assert_eq!(v["changed"], true, "{v}");
    }
    let v = mac.revoke(&fps[0].to_string()).await;
    assert_eq!((v["ok"].clone(), v["changed"].clone()), (true.into(), false.into()), "one revoked already: {v}");
    assert_eq!(mac.revoke(&fps[3].to_string()).await["error"], "limit");
    assert!(!reg.get(&fps[3]).unwrap().revoked);
    assert!(audit_lines(&r, "limit").iter().any(|l| l["what"] == "revoke_per_day"));
    assert_eq!(audit_lines(&r, "revoke").len(), 3);
}

#[tokio::test]
async fn the_first_kind_stays() {
    let r = start_relay(|_| {}).await;
    let me = Identity::generate().unwrap();
    let d = FakeDevice::enrolled_as(&r, same_identity(&me)).await;
    assert_eq!(d.register_as(PHONE_ID, DeviceKind::Phone).await["ok"], true);
    assert_eq!(d.register_as(PHONE_ID, DeviceKind::Computer).await["ok"], true);
    d.close().await;
    let r = aged(r, &[&me], 100).await;
    let d = again(&r, &me).await;
    assert_eq!(d.register_as(PHONE_ID, DeviceKind::Computer).await["ok"], true);
    assert_eq!(r.relay.registry().get(&me.fp).unwrap().kind, Some(DeviceKind::Phone));
    let other = FakeDevice::enrolled(&r).await;
    assert_eq!(d.revoke(&other.id.fp.to_string()).await["error"], "not a computer");
}

#[tokio::test]
async fn a_computer_cannot_revoke_itself() {
    let r = start_relay(|_| {}).await;
    let (r, mac_id) = old_device(r, MAC_ID, Some(DeviceKind::Computer)).await;
    let mac = again(&r, &mac_id).await;
    assert_eq!(mac.revoke(MAC_ID).await["error"], "own device");
    assert_eq!(mac.revoke(&mac_id.fp.to_string()[..8]).await["error"], "own device");
    assert!(!r.relay.registry().get(&mac_id.fp).unwrap().revoked);
}

#[tokio::test]
async fn another_tenants_device_is_unknown() {
    let r = start_relay_without_key(|_| {}).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let mac_id = Identity::generate().unwrap();
    let d = FakeDevice::dial_as(&r, same_identity(&mac_id)).await.unwrap();
    assert_eq!(d.enroll(&ka).await["ok"], true);
    assert_eq!(d.register_as(MAC_ID, DeviceKind::Computer).await["ok"], true);
    d.close().await;
    let r = aged(r, &[&mac_id], 100).await;
    let mac = again(&r, &mac_id).await;
    let theirs = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(theirs.register(PHONE_ID, &[]).await["ok"], true);
    let fp = theirs.id.fp.to_string();
    // Five: the most a minute.
    for target in [PHONE_ID, fp.as_str(), &fp[..8], "444444444", "nothing"] {
        let v = mac.revoke(target).await;
        assert_eq!(v["error"], "unknown device", "{target}: {v}");
    }
    assert!(!r.relay.registry().get(&theirs.id.fp).unwrap().revoked);
    assert!(timeout(Duration::from_millis(300), theirs.conn.closed()).await.is_err(), "still up");
}

#[tokio::test]
async fn a_prefix_of_two_is_ambiguous() {
    let r = start_relay(|_| {}).await;
    let (r, mac_id) = old_device(r, MAC_ID, Some(DeviceKind::Computer)).await;
    let mac = again(&r, &mac_id).await;
    let reg = r.relay.registry();
    let (mut a, mut b) = ([0x5au8; 32], [0x5au8; 32]);
    a[31] = 1;
    b[31] = 2;
    reg.enroll(Fp(a), "default").unwrap();
    reg.enroll(Fp(b), "default").unwrap();
    assert_eq!(mac.revoke("5a5a5a5a").await["error"], "ambiguous");
    assert!(!reg.get(&Fp(a)).unwrap().revoked && !reg.get(&Fp(b)).unwrap().revoked);
    let v = mac.revoke(&Fp(b).to_string()).await;
    assert_eq!(v["changed"], true, "{v}");
    assert!(reg.get(&Fp(b)).unwrap().revoked && !reg.get(&Fp(a)).unwrap().revoked);
}

#[tokio::test]
async fn five_a_minute() {
    let r = start_relay(|_| {}).await;
    let (r, mac_id) = old_device(r, MAC_ID, Some(DeviceKind::Computer)).await;
    let mac = again(&r, &mac_id).await;
    for _ in 0..5 {
        assert_eq!(mac.revoke("444444444").await["error"], "unknown device");
    }
    assert_eq!(mac.revoke("444444444").await["error"], "limit");
    assert!(audit_lines(&r, "limit").iter().any(|l| l["what"] == "revoke_per_min"));
}

#[tokio::test]
async fn unenrolled_cannot_revoke_and_new_relays_say_they_can() {
    let r = start_relay(|_| {}).await;
    let d = FakeDevice::dial(&r).await;
    assert_eq!(d.revoke("444444444").await["error"], "not enrolled");
    let v = d.enroll(&r.key).await;
    let features: Vec<&str> = v["relay"]["features"].as_array().unwrap().iter().filter_map(|f| f.as_str()).collect();
    assert!(features.contains(&"revoke") && features.contains(&"kind") && features.contains(&"audit_digest"), "{v}");
}
