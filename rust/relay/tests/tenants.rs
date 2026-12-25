//! Several users on one relay (spec 2026-12-03 relay multi-user §8, §21 "relay（M1）"): each user's
//! key enrolls into its own directory, users are isolated, reset and remove touch one user only.

mod common;

use std::time::{Duration, Instant};

use common::*;
use rapp_relay::store::DEFAULT;
use rapp_wire::msg::{Push, Req};
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

fn close_code(e: &quinn::ConnectionError) -> Option<u64> {
    match e {
        quinn::ConnectionError::ApplicationClosed(c) => Some(c.error_code.into_inner()),
        _ => None,
    }
}

async fn closed_with(d: &FakeDevice) -> Option<u64> {
    close_code(&timeout(WAIT, d.conn.closed()).await.expect("closed within WAIT"))
}

/// No push of the kind `pick` matches arrives within a short while.
async fn quiet(d: &mut FakeDevice, pick: impl Fn(&Push) -> bool) {
    let until = Instant::now() + Duration::from_millis(400);
    while let Ok(Some((p, _))) = tokio::time::timeout_at(until.into(), d.pushes.recv()).await {
        assert!(!pick(&p), "unexpected push {p:?}");
    }
}

#[tokio::test]
async fn two_users_enroll_into_their_own_directories() {
    let r = start_relay_without_key(|_| {}).await;
    let (a, b) = (new_tenant(), new_tenant());
    let (ka, kb) = (new_user(&r, &a).await, new_user(&r, &b).await);
    let da = FakeDevice::enrolled_with(&r, &ka).await;
    let db = FakeDevice::enrolled_with(&r, &kb).await;
    let reg = r.relay.registry();
    assert_eq!(reg.get(&da.id.fp).unwrap().tenant, a);
    assert_eq!(reg.get(&db.id.fp).unwrap().tenant, b);
    let text = std::fs::read_to_string(r.data.path().join(format!("users/{a}/devices.json"))).unwrap();
    assert!(text.contains(&da.id.fp.to_string()) && !text.contains(&db.id.fp.to_string()));
    assert!(!text.contains("tenant"), "the directory says whose it is: {text}");
    // The enroll line is in the user's own audit.
    let lines = rapp_relay::audit::read_in(r.data.path(), Some(&a), None, None, Some("enroll")).unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["fp"], da.id.fp.to_string());
    // A key nobody has: bad key, counted against the source.
    let wrong = Key::new_for_relay(&r.relay.fp);
    assert_eq!(FakeDevice::dial(&r).await.enroll(&wrong).await, json!({"ok": false, "error": "bad key"}));
}

#[tokio::test]
async fn a_wrong_key_counts_towards_the_lock_whichever_user_exists() {
    let r = start_relay_without_key(|c| c.limits.lock_after = 2).await;
    let ka = new_user(&r, &new_tenant()).await;
    for _ in 0..2 {
        let v = FakeDevice::dial(&r).await.enroll(&Key::new_for_relay(&r.relay.fp)).await;
        assert_eq!(v["error"], "bad key");
    }
    let v = FakeDevice::dial(&r).await.enroll(&ka).await;
    assert!(v["error"].as_str().unwrap().starts_with("locked"), "{v}");
    assert_eq!(audit_lines(&r, "lockout").len(), 1);
}

#[tokio::test]
async fn a_device_bringing_another_users_key_moves_and_the_old_users_devices_are_told() {
    let r = start_relay_without_key(|_| {}).await;
    let (a, b) = (new_tenant(), new_tenant());
    let (ka, kb) = (new_user(&r, &a).await, new_user(&r, &b).await);
    let mover = FakeDevice::enrolled_with(&r, &ka).await;
    assert_eq!(mover.register("111111111", &[]).await["ok"], true);
    let mut stay = FakeDevice::enrolled_with(&r, &ka).await;
    assert_eq!(stay.register("222222222", &[]).await["ok"], true);
    assert_eq!(stay.next_revoked().await, vec![]);
    let other = FakeDevice::enrolled_with(&r, &kb).await;

    // The same connection enrolls with B's key.
    assert_eq!(mover.enroll(&kb).await["ok"], true);
    let reg = r.relay.registry();
    assert_eq!(reg.get(&mover.id.fp).unwrap().tenant, b);
    assert_eq!(reg.get(&mover.id.fp).unwrap().id.as_deref(), Some("111111111"));
    assert_eq!(stay.next_revoked().await, vec![mover.id.fp]);
    // Now B's devices reach it and A's do not.
    assert_eq!(other.connect_to("111111111").await["ok"], true);
    assert_eq!(stay.connect_to("111111111").await, json!({"ok": false, "error": "unknown id"}));
    assert_eq!(rapp_relay::audit::read_in(r.data.path(), Some(&a), None, None, Some("device_moved")).unwrap().len(), 1);
    assert_eq!(rapp_relay::audit::read_in(r.data.path(), Some(&b), None, None, Some("device_moved")).unwrap().len(), 1);
    // A fresh connection is B's from the start, keeps its ID.
    drop(mover);
    let again = FakeDevice::dial_as(&r, Identity::generate().unwrap()).await.unwrap();
    assert_eq!(again.enroll(&ka).await["ok"], true);
}

#[tokio::test]
async fn each_user_has_its_own_device_cap() {
    let r = start_relay_without_key(|c| c.limits.max_devices_per_tenant = 1).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let _a1 = FakeDevice::enrolled_with(&r, &ka).await;
    assert_eq!(FakeDevice::dial(&r).await.enroll(&ka).await, json!({"ok": false, "error": "limit"}));
    let _b1 = FakeDevice::enrolled_with(&r, &kb).await;
    let limits = audit_lines(&r, "limit");
    assert_eq!(limits[0]["what"], "max_devices_per_tenant");
}

#[tokio::test]
async fn another_users_id_looks_exactly_like_one_nobody_has() {
    let r = start_relay_without_key(|c| c.limits.lock_after = 4).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let a = FakeDevice::enrolled_with(&r, &ka).await;
    let b = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(b.register("333333333", &[]).await["ok"], true);
    let mut times = Vec::new();
    for id in ["333333333", "444444444"] {
        let t = Instant::now();
        assert_eq!(a.connect_to(id).await, json!({"ok": false, "error": "unknown id"}), "{id}");
        times.push(t.elapsed());
        let mut st = a.relay_to(id).await.unwrap();
        let mut line = String::new();
        timeout(WAIT, tokio::io::AsyncBufReadExt::read_line(&mut st, &mut line)).await.unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), json!({"ok": false, "error": "unknown id"}), "{id}");
    }
    assert!(times.iter().all(|t| *t < Duration::from_millis(500)), "{times:?}");
    // Four failures: both kinds count the same, and the initiator is locked now.
    let v = a.connect_to("333333333").await;
    assert!(v["error"].as_str().unwrap().starts_with("locked"), "{v}");
    // ID registration stays global (§8.3): B's ID is taken for A too.
    assert_eq!(a.register("333333333", &[]).await["error"], "id taken");
}

#[tokio::test]
async fn revocations_and_center_lists_stay_within_a_user() {
    let r = start_relay_without_key(|_| {}).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let mut a = FakeDevice::enrolled_with(&r, &ka).await;
    assert_eq!(a.next_revoked().await, vec![]);
    assert_eq!(a.req(&Req::Center { port: None }).await["ok"], true);
    let mut b1 = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(b1.next_revoked().await, vec![]);
    let b2 = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(b2.register("555555555", &[]).await["ok"], true);
    assert_eq!(b2.req(&Req::Center { port: Some(8102) }).await["ok"], true);
    assert!(r.relay.revoke(&b2.id.fp).await.changed);
    assert_eq!(b1.next_revoked().await, vec![b2.id.fp]);
    // A hears neither B's revocation nor B's center.
    quiet(&mut a, |p| match p {
        Push::Revoked { .. } => true,
        Push::Centers { centers, .. } => centers.iter().any(|c| c.id == "555555555"),
        _ => false,
    })
    .await;
}

#[tokio::test]
async fn reset_cuts_off_one_user_and_the_new_key_brings_the_device_back_with_its_id() {
    let r = start_relay_without_key(|_| {}).await;
    let (a, b) = (new_tenant(), new_tenant());
    let (ka, kb) = (new_user(&r, &a).await, new_user(&r, &b).await);
    let ida = Identity::generate().unwrap();
    let da = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(da.enroll(&ka).await["ok"], true);
    assert_eq!(da.register("666666666", &[]).await["ok"], true);
    let b1 = FakeDevice::enrolled_with(&r, &kb).await;
    let mut b2 = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(b2.register("777777777", &[]).await["ok"], true);
    let mut up = b1.relay_to_with("777777777", b"ping").await.unwrap();
    let (_, _, mut down) = b2.next_relayed().await;
    let mut buf = [0u8; 4];
    down.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"ping");

    let (id, seal) = new_activation();
    let v = admin(&r, json!({"cmd": "tenant_reset", "tenant": a, "id": id, "seal": seal, "by": "ops"})).await;
    assert_eq!((v["ok"].as_bool(), v["stale"].as_u64()), (Some(true), Some(1)), "{v}");
    assert_eq!(closed_with(&da).await, Some(4));
    // B is untouched: its splice still moves bytes both ways.
    down.write_all(b"pong").await.unwrap();
    up.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"pong");
    assert!(b1.conn.close_reason().is_none());
    // The old key: key changed.
    let d = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(d.enroll(&ka).await, json!({"ok": false, "error": "key changed"}));
    assert_eq!(admin(&r, json!({"cmd": "tenant_get", "tenant": a})).await["state"], "pending");
    // The new key from the new link: back in, same ID.
    let ka2 = Key::new_for_relay(&r.relay.fp);
    assert_eq!(activate(&r, &id, &seal_box(&seal, &id, &key_hash_bytes(&ka2))).await.unwrap()["ok"], true);
    let d = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(d.enroll(&ka2).await["ok"], true);
    assert_eq!(d.register("666666666", &[]).await, json!({"ok": true, "id": "666666666"}));
    let rec = rapp_relay::audit::read_in(r.data.path(), Some(&a), None, None, Some("tenant_reset")).unwrap();
    assert_eq!((rec[0]["stale"].as_u64(), rec[0]["by"].as_str()), (Some(1), Some("ops")));
}

#[tokio::test]
async fn the_only_user_reset_still_tells_its_old_devices_key_changed() {
    // No key left on the relay at all: a stale device still hears "key changed", a new one "no key".
    let r = start_relay_without_key(|_| {}).await;
    let a = new_tenant();
    let ka = new_user(&r, &a).await;
    let ida = Identity::generate().unwrap();
    let da = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(da.enroll(&ka).await["ok"], true);
    let (id, seal) = new_activation();
    let v = admin(&r, json!({"cmd": "tenant_reset", "tenant": a, "id": id, "seal": seal})).await;
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(closed_with(&da).await, Some(4));
    let d = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(d.enroll(&ka).await, json!({"ok": false, "error": "key changed"}));
    let other = FakeDevice::dial(&r).await;
    assert_eq!(other.enroll(&ka).await, json!({"ok": false, "error": "no key"}));
}

#[tokio::test]
async fn remove_revokes_frees_ids_and_keeps_the_directory_aside() {
    let r = start_relay_without_key(|_| {}).await;
    let (a, b) = (new_tenant(), new_tenant());
    let (ka, kb) = (new_user(&r, &a).await, new_user(&r, &b).await);
    let ida = Identity::generate().unwrap();
    let da = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(da.enroll(&ka).await["ok"], true);
    assert_eq!(da.register("888888888", &[]).await["ok"], true);
    let v = admin(&r, json!({"cmd": "tenant_remove", "tenant": a})).await;
    assert_eq!(v, json!({"ok": true, "revoked": 1}));
    assert_eq!(closed_with(&da).await, Some(2));
    assert_eq!(admin(&r, json!({"cmd": "tenant_get", "tenant": a})).await["state"], "none");
    assert_eq!(admin(&r, json!({"cmd": "tenant_remove", "tenant": a})).await["error"], "no tenant");
    let db = FakeDevice::enrolled_with(&r, &kb).await;
    assert_eq!(db.register("888888888", &[]).await["ok"], true, "the ID is free");
    // The removed user's device cannot come back with anyone's key.
    let back = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(closed_with(&back).await, Some(2));
    let removed: Vec<String> = std::fs::read_dir(r.data.path().join("removed"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(removed.len() == 1 && removed[0].starts_with(&a), "{removed:?}");
    assert!(!r.data.path().join("users").join(&a).exists());
    let line = &audit_lines(&r, "tenant_remove")[0];
    assert_eq!((&line["revoked"], &line["tenant"]), (&json!(1), &json!(a)), "{line}");
}

#[tokio::test]
async fn a_revoked_device_cannot_come_back_with_another_users_key() {
    let r = start_relay_without_key(|_| {}).await;
    let (ka, kb) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let id = Identity::generate().unwrap();
    let d = FakeDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(d.enroll(&ka).await["ok"], true);
    assert!(r.relay.revoke(&id.fp).await.changed);
    assert_eq!(closed_with(&d).await, Some(2));
    let d = FakeDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(closed_with(&d).await, Some(2));
    let _ = kb;
}

#[tokio::test]
async fn a_broken_user_directory_is_set_aside_and_the_others_are_served() {
    let r = start_relay_without_key(|_| {}).await;
    let (a, b) = (new_tenant(), new_tenant());
    let (ka, kb) = (new_user(&r, &a).await, new_user(&r, &b).await);
    drop(FakeDevice::enrolled_with(&r, &ka).await);
    let idb = Identity::generate().unwrap();
    let db = FakeDevice::dial_as(&r, same_identity(&idb)).await.unwrap();
    assert_eq!(db.enroll(&kb).await["ok"], true);
    drop(db);
    let path = r.data.path().join(format!("users/{a}/devices.json"));
    let r = {
        let TestRelay { relay, data, key, config } = r;
        relay.stop().await;
        std::fs::write(&path, "{broken").unwrap();
        let relay = rapp_relay::server::Relay::start(rapp_relay::server::Opts {
            data: data.path().to_path_buf(),
            config: config.clone(),
            log: rapp_net::log::Log::file(data.path(), "relay.log"),
            enroll_from_env: false,
        })
        .await
        .unwrap();
        TestRelay { relay, data, key, config }
    };
    assert!(r.data.path().join(format!("users/{a}.bad")).is_dir());
    let db = FakeDevice::dial_as(&r, same_identity(&idb)).await.unwrap();
    assert_ne!(db.register("999999999", &[]).await["error"], "not enrolled");
    assert_eq!(FakeDevice::dial(&r).await.enroll(&ka).await["error"], "bad key");
    assert!(r.log_text().contains("tenant_unreadable"));
}

#[tokio::test]
async fn the_admin_api_refuses_what_it_does_not_know() {
    let r = start_relay_without_key(|c| c.limits.max_tenants = 2).await;
    let t = new_tenant();
    let (id, seal) = new_activation();
    for bad in ["default", "abc", "../../etc", &t.to_uppercase(), &format!("{t}0")] {
        for cmd in ["tenant_get", "tenant_remove"] {
            assert_eq!(admin(&r, json!({"cmd": cmd, "tenant": bad})).await["error"], "bad tenant", "{cmd} {bad}");
        }
        let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": bad, "id": id, "seal": seal})).await;
        assert_eq!(v["error"], "bad tenant", "{bad}");
    }
    let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": "x", "seal": seal})).await;
    assert_eq!(v["error"], "bad id");
    let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": "x"})).await;
    assert_eq!(v["error"], "bad seal");
    // Fields it does not know, e.g. an expiry or an email: refused, nothing created.
    for extra in [json!({"expires": "2099-01-01T00:00:00Z"}), json!({"email": "a@b.c"}), json!({"by": 5})] {
        let mut req = json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal});
        req.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(admin(&r, req).await["error"], "bad request");
    }
    assert_eq!(admin(&r, json!({"cmd": "info", "x": 1})).await["error"], "bad request");
    assert_eq!(admin(&r, json!({"cmd": "tenant_get", "tenant": t})).await, json!({"ok": true, "state": "none"}));
    // Pending, then a second invite replaces the link.
    let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal, "by": "alice-admin"})).await;
    assert!(v["expires"].is_string(), "{v}");
    assert_eq!(admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal})).await["error"], "id in use");
    let g = admin(&r, json!({"cmd": "tenant_get", "tenant": t})).await;
    assert_eq!((g["state"].as_str(), g["devices"].as_u64(), g["online"].as_u64()), (Some("pending"), Some(0), Some(0)));
    assert_eq!(g["expires"], v["expires"]);
    let (id2, seal2) = new_activation();
    assert_eq!(admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id2, "seal": seal2})).await["ok"], true);
    let k = Key::new_for_relay(&r.relay.fp);
    assert_eq!(activate(&r, &id, &seal_box(&seal, &id, &key_hash_bytes(&k))).await.unwrap()["error"], "invalid");
    assert_eq!(activate(&r, &id2, &seal_box(&seal2, &id2, &key_hash_bytes(&k))).await.unwrap()["ok"], true);
    let g = admin(&r, json!({"cmd": "tenant_get", "tenant": t})).await;
    assert_eq!(g, json!({"ok": true, "state": "active", "devices": 0, "online": 0}));
    let (id3, seal3) = new_activation();
    let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id3, "seal": seal3})).await;
    assert_eq!(v["error"], "tenant active");
    let v = admin(&r, json!({"cmd": "tenant_reset", "tenant": new_tenant(), "id": id3, "seal": seal3})).await;
    assert_eq!(v["error"], "no tenant");
    // The tenant cap counts pending ones too.
    assert_eq!(admin(&r, json!({"cmd": "tenant_invite", "tenant": new_tenant(), "id": id3, "seal": seal3})).await["ok"], true);
    let (id4, seal4) = new_activation();
    let v = admin(&r, json!({"cmd": "tenant_invite", "tenant": new_tenant(), "id": id4, "seal": seal4})).await;
    assert_eq!(v["error"], "limit");
    let list = admin(&r, json!({"cmd": "tenants"})).await;
    assert_eq!(list["tenants"].as_array().unwrap().len(), 2);
    let info = admin(&r, json!({"cmd": "info"})).await;
    assert_eq!((info["api"].as_u64(), info["tenants"].as_u64(), info["ttl_hours"].as_u64()), (Some(2), Some(2), Some(24)));
    assert_eq!(info["tcp"], r.relay.tcp_addr.unwrap().to_string());
    assert_eq!(info["tcp_relay"], true);
    let d = FakeDevice::enrolled_with(&r, &k).await;
    let devs = admin(&r, json!({"cmd": "devices", "tenant": t})).await;
    assert_eq!(devs["devices"][0]["fp"], d.id.fp.to_string());
    assert_eq!(devs["devices"][0]["tenant"], t);
    let inv = rapp_relay::audit::read_in(r.data.path(), Some(&t), None, None, Some("tenant_invite")).unwrap();
    assert_eq!(inv[0]["by"], "alice-admin");
    let audit = admin(&r, json!({"cmd": "audit", "tenant": t, "event": "activate"})).await;
    assert_eq!(audit["records"].as_array().unwrap().len(), 1, "{audit}");
}

#[tokio::test]
async fn the_single_key_commands_stop_once_users_exist() {
    let r = start_relay_without_key(|_| {}).await;
    new_user(&r, &new_tenant()).await;
    let e = rapp_relay::admin::issue_key(r.data.path(), false).await.err().unwrap();
    assert!(e.to_string().contains("多用户"), "{e}");
    let e = rapp_relay::admin::issue_key(r.data.path(), true).await.err().unwrap();
    assert!(e.to_string().contains("多用户"), "{e}");
    // The default user keeps working beside others.
    let r = start_relay(|_| {}).await;
    new_user(&r, &new_tenant()).await;
    assert!(rapp_relay::admin::issue_key(r.data.path(), true).await.unwrap().is_some());
    assert!(r.data.path().join(format!("users/{DEFAULT}/join")).exists());
}

#[tokio::test]
async fn rapp_relay_api_forwards_lines_and_keeps_going_after_a_bad_one() {
    let r = start_relay_without_key(|_| {}).await;
    let t = new_tenant();
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-relay"))
        .arg("--data")
        .arg(r.data.path())
        .arg("api")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let input = format!(
        "{}\nnot json\n[1]\n\n{}\n{}\n",
        json!({"cmd": "info"}),
        json!({"cmd": "nope"}),
        json!({"cmd": "tenant_get", "tenant": t})
    );
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).await.unwrap();
    drop(stdin);
    let out = timeout(WAIT, child.wait_with_output()).await.unwrap().unwrap();
    assert!(out.status.success());
    let lines: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert_eq!(lines[0]["api"], 2);
    assert_eq!((lines[1]["error"].as_str(), lines[2]["error"].as_str(), lines[3]["error"].as_str()), (Some("bad request"), Some("bad request"), Some("bad request")));
    assert_eq!(lines[4], json!({"ok": true, "state": "none"}));
}

#[tokio::test]
async fn the_volume_holds_only_hashes() {
    let r = start_relay_without_key(|_| {}).await;
    let email = "alice@example.com";
    let t = hex(ring::hmac::sign(&ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &r.relay.fp.0), format!("rapp user/1\0{email}").as_bytes()).as_ref());
    let code: [u8; 32] = [42; 32];
    let (id, seal) = (hex(&hkdf(&code, "rapp activate id/1")), hex(&hkdf(&code, "rapp activate seal/1")));
    assert_eq!(admin(&r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal})).await["ok"], true);
    let k = Key::new_for_relay(&r.relay.fp);
    assert_eq!(activate(&r, &id, &seal_box(&seal, &id, &key_hash_bytes(&k))).await.unwrap()["ok"], true);
    let d = FakeDevice::enrolled_with(&r, &k).await;
    assert_eq!(d.register("123123123", &[]).await["ok"], true);
    let TestRelay { relay, data, .. } = r;
    relay.stop().await;
    let mut names: Vec<String> = std::fs::read_dir(data.path().join("users").join(&t))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["activation", "audit", "devices.json", "join"]);
    let b32 = data_encoding::BASE32_NOPAD;
    let secrets = [
        email.to_string(),
        hex(&code),
        b32.encode(&code).to_ascii_lowercase(),
        k.to_string(),
        hex(&k.root),
        hex(&k.join()),
        hex(&k.trust()),
    ];
    let mut stack = vec![data.path().to_path_buf()];
    let mut files = 0;
    while let Some(p) = stack.pop() {
        for e in std::fs::read_dir(&p).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else if e.file_type().unwrap().is_file() {
                files += 1;
                let text = String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).into_owned();
                for s in &secrets {
                    assert!(!text.contains(s.as_str()), "{s} in {:?}", e.path());
                }
            }
        }
    }
    assert!(files > 5);
}

#[tokio::test]
async fn the_audit_command_reads_all_one_user_or_the_relays_own() {
    let r = start_relay_without_key(|_| {}).await;
    let t = new_tenant();
    new_user(&r, &t).await;
    let all = admin(&r, json!({"cmd": "audit"})).await;
    let evs = |v: &Value| v["records"].as_array().unwrap().iter().map(|l| l["ev"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(evs(&all).contains(&"relay_start".to_string()) && evs(&all).contains(&"activate".to_string()), "{all}");
    let mine = evs(&admin(&r, json!({"cmd": "audit", "tenant": t})).await);
    assert!(mine.contains(&"activate".to_string()) && !mine.contains(&"relay_start".to_string()), "{mine:?}");
    let relay = evs(&admin(&r, json!({"cmd": "audit", "tenant": "relay"})).await);
    assert!(relay.contains(&"relay_start".to_string()) && !relay.contains(&"activate".to_string()), "{relay:?}");
    assert_eq!(admin(&r, json!({"cmd": "audit", "tenant": "x"})).await["error"], "bad tenant");
    assert_eq!(admin(&r, json!({"cmd": "audit", "since": "7x"})).await["error"], "bad since");
}

/// The next `Centers` push as `(seq, ids)`, skipping other pushes.
async fn next_centers(d: &mut FakeDevice) -> (u64, Vec<String>) {
    loop {
        if let Push::Centers { seq, centers } = d.next_push().await {
            return (seq, centers.into_iter().map(|c| c.id).collect());
        }
    }
}

/// No `Centers` push without `id` arrives within `within`. The newest list seen, if any.
async fn no_list_without(d: &mut FakeDevice, id: &str, within: Duration) -> Option<Vec<String>> {
    let until = Instant::now() + within;
    let mut newest = None;
    while let Ok(Some((p, _))) = tokio::time::timeout_at(until.into(), d.pushes.recv()).await {
        if let Push::Centers { centers, .. } = p {
            let ids: Vec<String> = centers.into_iter().map(|c| c.id).collect();
            assert!(ids.iter().any(|i| i == id), "a list without {id}: {ids:?}");
            newest = Some(ids);
        }
    }
    newest
}

/// A device that serves the center service opens a new connection while the old one is still up (reliability
/// step 1 spec §11.1 item 6): registering on it does not push a list that lacks it only because it has not said
/// `center` there yet; once it has, the list still holds it.
#[tokio::test]
async fn a_reconnect_does_not_push_a_list_without_the_center() {
    let r = start_relay(|_| {}).await;
    const A: &str = "111111111";
    let a = FakeDevice::enrolled(&r).await;
    assert_eq!(a.register(A, &[]).await["ok"], true);
    assert_eq!(a.req(&Req::Center { port: Some(8102) }).await["ok"], true);
    let mut b = FakeDevice::enrolled(&r).await;
    assert_eq!(b.register("222222222", &[]).await["ok"], true);
    assert_eq!(b.req(&Req::Center { port: None }).await["ok"], true);
    assert_eq!(next_centers(&mut b).await.1, [A]);
    let mut a2 = FakeDevice::enrolled_as(&r, same_identity(&a.id)).await;
    assert_eq!(a2.register(A, &[]).await["ok"], true);
    no_list_without(&mut b, A, Duration::from_secs(2)).await;
    assert_eq!(a2.req(&Req::Center { port: Some(8102) }).await["ok"], true);
    assert_eq!(next_centers(&mut a2).await.1, [A], "the new connection hears of itself");
    // The old connection going away takes nothing with it: the new one holds the ID and the port.
    a.close().await;
    no_list_without(&mut b, A, Duration::from_secs(1)).await;
    assert_eq!(b.register("222222222", &[]).await["ok"], true);
    assert_eq!(b.req(&Req::Center { port: None }).await["ok"], true);
    assert_eq!(next_centers(&mut b).await.1, [A], "B, asking again, still sees A");
}

/// Saying `center` again on the same connection gets the list again, newer, even when nothing changed: a device
/// that lost a push makes up for it so.
#[tokio::test]
async fn asking_again_gets_the_list_again() {
    let r = start_relay(|_| {}).await;
    let mut a = FakeDevice::enrolled(&r).await;
    assert_eq!(a.register("111111111", &[]).await["ok"], true);
    assert_eq!(a.req(&Req::Center { port: Some(8102) }).await["ok"], true);
    let (s1, list) = next_centers(&mut a).await;
    assert_eq!(list, ["111111111"]);
    assert_eq!(a.req(&Req::Center { port: Some(8102) }).await["ok"], true);
    let (s2, list) = next_centers(&mut a).await;
    assert!(s2 > s1, "{s2} > {s1}");
    assert_eq!(list, ["111111111"]);
}
