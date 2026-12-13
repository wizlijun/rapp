//! `trust_ls`, `trust_close` and the audit line a close leaves (exec-permission spec §4.3, §4.9).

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

fn audit_lines(root: &Path) -> Vec<Value> {
    let dir = rapp_net::audit::dir(root);
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        out.extend(text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()));
    }
    out
}

#[tokio::test]
async fn trust_is_listed_and_closed_and_the_close_is_audited() {
    let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = data.path();
    let home = rapp_net::config::local(root);
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
    let open = |kind: &str| rapp_net::trust::Open { kind: kind.into(), since: 5, device: "d".into(), text: None };
    rapp_net::trust::open(root, open("read-only")).unwrap();
    rapp_net::trust::open(root, open("zqkind test")).unwrap();
    let svc = serve(root, bins.path()).await;

    let r = ipc_once(&svc, &home, json!({"cmd": "trust_ls"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let kinds: Vec<&str> = r["open"].as_array().unwrap().iter().map(|o| o["kind"].as_str().unwrap()).collect();
    // What was open stays, and the defaults the file had not had are added once.
    let mut want = vec!["read-only", "zqkind test"];
    want.extend(rapp_net::trust::DEFAULTS.iter().filter(|k| **k != "read-only"));
    assert_eq!(kinds, want);
    assert!(r.get("why").is_none(), "{r}");

    let r = ipc_once(&svc, &home, json!({"cmd": "trust_close", "kind": "zqkind test", "caller": "term:pty:00000000000000aa"})).await;
    assert_eq!((r["ok"].clone(), r["closed"].clone()), (json!(true), json!(true)), "{r}");
    assert!(!rapp_net::trust::Trust::load(root).0.has("zqkind test"));
    let lines = audit_lines(root);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let l = &lines[0];
    assert_eq!((&l["via"], &l["who"], &l["decision"], &l["kind"]), (&json!("trust"), &json!("term"), &json!("closed"), &json!(["zqkind test"])));
    assert_eq!(l["caller"]["id"], "term:pty:00000000000000aa");

    let r = ipc_once(&svc, &home, json!({"cmd": "trust_close", "kind": "zqkind test"})).await;
    assert_eq!(r["closed"], false, "{r}");
    assert_eq!(audit_lines(root).len(), 1, "nothing more is audited");
    let r = ipc_once(&svc, &home, json!({"cmd": "trust_close", "kind": " "})).await;
    assert_eq!(r["ok"], false, "{r}");

    // A file that cannot be used: nothing open, and why.
    std::fs::write(rapp_net::trust::path(root), "{").unwrap();
    let r = ipc_once(&svc, &home, json!({"cmd": "trust_ls"})).await;
    assert_eq!((r["open"].clone(), r["why"].is_string()), (json!([]), true), "{r}");

    let log = std::fs::read_to_string(home.join("logs/service.log")).unwrap_or_default();
    assert!(!log.contains("zqkind"), "{log}");
}

/// The page is for a person's device: one let in by password only is refused, and nothing is opened.
#[tokio::test]
async fn trust_is_for_a_key_trusted_device_only() {
    let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = data.path();
    let home = rapp_net::config::local(root);
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
    let svc = serve(root, bins.path()).await;
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&svc), json!({"op": "auth", "password": PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op": "trust"})).await["ok"], false);
    assert_eq!(req(&conn, json!({"op": "set_trust", "kind": "zqkind test", "open": true})).await["ok"], false);
    assert!(!rapp_net::trust::Trust::load(root).0.has("zqkind test"));
}

/// The defaults go into the file the gate and `rapp trust` read (the data root's), not under `local/local/`;
/// once, and one a person closed stays closed after a restart.
#[tokio::test]
async fn defaults_land_in_the_file_the_gate_reads() {
    let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let root = data.path();
    let home = rapp_net::config::local(root);
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
    let svc = serve(root, bins.path()).await;
    let t = rapp_net::trust::Trust::load(root).0;
    for k in rapp_net::trust::DEFAULTS {
        assert!(t.has(k), "{k}");
    }
    assert!(!rapp_net::trust::path(&home).exists(), "nothing under local/local/");
    let r = ipc_once(&svc, &home, json!({"cmd": "trust_close", "kind": "claude"})).await;
    assert_eq!(r["closed"], true, "{r}");
    drop(svc);
    let _svc = serve(root, bins.path()).await;
    assert!(!rapp_net::trust::Trust::load(root).0.has("claude"), "closed stays closed");
}
