//! The owner's seat in `chat_ls` (owner-face spec): `owner_avatar` from the picture rApp keeps on this device
//! (`devices/<id>/owner-face.json`), none without one; `call` none while no Host is seated. No center service: this
//! device's copy is the only one.

mod common;
use common::*;

use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

async fn serve(root: &Path, bins: &Path) -> rapp_service::Service {
    let home = rapp_net::config::local(root);
    rapp_service::Service::start(rapp_service::Opts {
        home: home.clone(),
        bin_dir: Some(bins.to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: Some(root.to_path_buf()),
        advertise_lan: Some(vec![]),
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: (0, 0),
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap()
}

/// A PNG's first bytes (enough to be taken for one), in base64.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUg==";

#[tokio::test]
async fn the_owners_picture_comes_with_the_seats() {
    let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = data.path();
    let home = rapp_net::config::local(root);
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
    let svc = serve(root, bins.path()).await;
    let id = ipc_once(&svc, &home, json!({"cmd": "status"})).await["id"].as_str().unwrap().to_string();

    // Nothing set, no Host: neither field.
    let r = ipc_once(&svc, &home, json!({"cmd": "chat_ls"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r.get("owner_avatar").is_none(), "{r}");
    assert!(r.get("call").is_none(), "{r}");

    // rApp here set one.
    let file = rapp_net::config::device(root, &id).join("owner-face.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let doc = json!({"mime": "image/png", "data": PNG, "set": 1_767_000_000_000u64});
    std::fs::write(&file, json!({"at": 1_767_000_000_000u64, "doc": doc}).to_string()).unwrap();
    let r = ipc_once(&svc, &home, json!({"cmd": "chat_ls"})).await;
    let a = &r["owner_avatar"];
    assert_eq!(a["mime"], "image/png", "{r}");
    assert_eq!(a["data"], PNG);
    let sum = a["sha256"].as_str().unwrap();
    assert!(sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit()), "{sum}");

    // Cleared there: gone here.
    std::fs::write(&file, json!({"at": 1_767_000_000_001u64, "doc": {"data": null, "set": 2}}).to_string()).unwrap();
    let r = ipc_once(&svc, &home, json!({"cmd": "chat_ls"})).await;
    assert!(r.get("owner_avatar").is_none(), "{r}");
    // Not a picture: none either, never a stand-in.
    std::fs::write(&file, json!({"at": 3, "doc": {"data": "bm90IGEgcGljdHVyZQ=="}}).to_string()).unwrap();
    let r: Value = ipc_once(&svc, &home, json!({"cmd": "chat_ls"})).await;
    assert!(r.get("owner_avatar").is_none(), "{r}");
}
