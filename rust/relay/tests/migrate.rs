//! Upgrading a single-key relay's volume (spec 2026-12-03 relay multi-user §11, §21 "relay（M1）").

mod common;

use std::path::Path;

use common::*;
use rapp_net::log::Log;
use rapp_relay::config::Config;
use rapp_relay::server::{Opts, Relay};
use rapp_wire::Identity;
use serde_json::json;

/// Moves `users/default/*` back to the top of the volume: the layout before users.
fn to_old_layout(data: &Path) {
    let def = data.join("users/default");
    for e in std::fs::read_dir(&def).unwrap().flatten() {
        let to = data.join(e.file_name());
        if e.file_name() == "audit" {
            // One audit directory then: the user's lines go in with the relay's.
            for f in std::fs::read_dir(e.path()).unwrap().flatten() {
                let mut old = std::fs::read(to.join(f.file_name())).unwrap_or_default();
                old.extend(std::fs::read(f.path()).unwrap());
                std::fs::write(to.join(f.file_name()), old).unwrap();
            }
        } else {
            std::fs::rename(e.path(), to).unwrap();
        }
    }
    std::fs::remove_dir_all(data.join("users")).unwrap();
    let _ = std::fs::remove_file(data.join("revoked.json"));
}

async fn start(data: tempfile::TempDir, config: Config, key: rapp_wire::Key) -> TestRelay {
    let relay = Relay::start(Opts {
        data: data.path().to_path_buf(),
        config: config.clone(),
        log: Log::file(data.path(), "relay.log"),
        enroll_from_env: false,
    })
    .await
    .expect("relay starts");
    TestRelay { relay, data, key, config }
}

/// An old volume: one device in with the key and an ID, one revoked.
async fn old_volume() -> (tempfile::TempDir, Config, rapp_wire::Key, Identity, Identity) {
    let r = start_relay(|_| {}).await;
    let (good, bad) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let d = FakeDevice::dial_as(&r, same_identity(&good)).await.unwrap();
    assert_eq!(d.enroll(&r.key).await["ok"], true);
    assert_eq!(d.register("135792468", &[]).await["ok"], true);
    let b = FakeDevice::dial_as(&r, same_identity(&bad)).await.unwrap();
    assert_eq!(b.enroll(&r.key).await["ok"], true);
    assert!(r.relay.revoke(&bad.fp).await.changed);
    drop((d, b));
    let TestRelay { relay, data, key, config } = r;
    relay.stop().await;
    to_old_layout(data.path());
    assert!(data.path().join("join").exists() && data.path().join("devices.json").exists());
    (data, config, key, good, bad)
}

#[tokio::test]
async fn with_an_admin_the_old_key_and_devices_become_the_admins() {
    let (data, mut config, key, good, bad) = old_volume().await;
    let admin_id = new_tenant();
    config.admin = Some(admin_id.clone());
    let r = start(data, config, key).await;
    let dir = r.data.path().join("users").join(&admin_id);
    assert!(dir.join("join").exists() && dir.join("devices.json").exists() && dir.join("audit").is_dir());
    assert!(!r.data.path().join("join").exists() && !r.data.path().join("devices.json").exists());
    assert!(!r.data.path().join("users/.migrating").exists());
    // The device comes back with the old key, keeps its ID, and is now the admin's.
    let d = FakeDevice::dial_as(&r, same_identity(&good)).await.unwrap();
    assert_eq!(d.enroll(&r.key).await["ok"], true);
    assert_eq!(d.register("135792468", &[]).await, json!({"ok": true, "id": "135792468"}));
    assert_eq!(r.relay.registry().get(&good.fp).unwrap().tenant, admin_id);
    // The revoked one stays out.
    assert!(r.relay.registry().is_revoked(&bad.fp));
    let m = audit_lines(&r, "migrate");
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0]["to"], admin_id[..8]);
    // Its old audit is readable under the admin.
    let old = rapp_relay::audit::read_in(r.data.path(), Some(&admin_id), None, None, Some("enroll")).unwrap();
    assert!(!old.is_empty());
    // A second start does nothing more.
    let r = r.restart().await;
    assert_eq!(audit_lines(&r, "migrate").len(), 1);
    // The single-key commands are over.
    let e = rapp_relay::admin::issue_key(r.data.path(), true).await.err().unwrap();
    assert!(e.to_string().contains("多用户"), "{e}");
}

#[tokio::test]
async fn without_an_admin_everything_is_the_default_user_and_nothing_changes() {
    let (data, config, key, good, bad) = old_volume().await;
    let r = start(data, config, key).await;
    assert!(r.data.path().join("users/default/join").exists());
    let d = FakeDevice::dial_as(&r, same_identity(&good)).await.unwrap();
    assert_eq!(d.register("135792468", &[]).await, json!({"ok": true, "id": "135792468"}));
    assert!(r.relay.registry().is_revoked(&bad.fp));
    // rotate-key still works for the default user.
    assert!(rapp_relay::admin::issue_key(r.data.path(), true).await.unwrap().is_some());
}

#[tokio::test]
async fn a_move_stopped_half_way_finishes_on_the_next_start() {
    let (data, mut config, key, good, _) = old_volume().await;
    let admin_id = new_tenant();
    for steps in 1..4 {
        let copy = tempfile::tempdir().unwrap();
        copy_dir(data.path(), copy.path());
        let _ = rapp_relay::migrate::run_until(copy.path(), Some(&admin_id), steps);
        config.admin = Some(admin_id.clone());
        let r = start(copy, config.clone(), key.to_string().parse().unwrap()).await;
        let d = FakeDevice::dial_as(&r, same_identity(&good)).await.unwrap();
        assert_eq!(d.register("135792468", &[]).await, json!({"ok": true, "id": "135792468"}), "stopped after {steps}");
        assert_eq!(r.relay.registry().get(&good.fp).unwrap().tenant, admin_id);
        r.relay.stop().await;
    }
}

fn copy_dir(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&t).unwrap();
            copy_dir(&e.path(), &t);
        } else if e.file_type().unwrap().is_file() {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}
