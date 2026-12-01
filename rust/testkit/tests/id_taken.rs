//! The relay says `id taken` (device id plan, Task 3): the service takes a new id, writes it with
//! `id-changed.json`, and asks to be restarted.

mod common;

use common::*;
use serde_json::{json, Value};

#[tokio::test]
async fn a_taken_id_is_replaced_and_the_service_asks_for_a_restart() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let taken = a.id.clone();
    let key: rapp_wire::Key = rig.key.to_string().parse().unwrap();
    let b = service_on_relay_with(&rig.addr, &key, Some(vec!["127.0.0.1:1".into()]), |o| {
        let cfg = json!({"id": taken, "name": "test-b", "password": PASSWORD, "port": 0, "ipc_port": 0,
            "relay": rig.addr, "key": key.to_string(), "extra": 7});
        rapp_net::config::write_json(&o.home.join("service.json"), &cfg).unwrap();
    })
    .await;
    assert_eq!(b.id, taken);
    tokio::time::timeout(WAIT, b.svc.restart_wanted()).await.expect("restart requested");
    let cfg: Value = serde_json::from_slice(&std::fs::read(b.home.path().join("service.json")).unwrap()).unwrap();
    let new = cfg["id"].as_str().unwrap();
    assert!(rapp_net::crypto::is_valid_id(new) && new != taken, "{cfg}");
    assert_eq!(cfg["extra"], 7);
    let ch: Value = serde_json::from_slice(&std::fs::read(b.home.path().join("id-changed.json")).unwrap()).unwrap();
    assert_eq!((&ch["from"], &ch["to"], &ch["n"]), (&json!(taken), &json!(new), &json!(1)));
    let ev = wait_log(b.home.path(), "id_regenerated", |_| true).await;
    assert_eq!((&ev["from"], &ev["to"]), (&json!(taken), &json!(new)));
}
