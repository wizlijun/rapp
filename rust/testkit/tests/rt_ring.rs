//! The round table's rings on the local IPC (rt-ring 12-25): `chat_seat first`, the rows behind the first ring by when
//! each Host started, and a seat whose device this one does not know. No center service: the seats are this device's file.

mod common;

use common::*;
use serde_json::{json, Value};

async fn call(a: &TestService, cmd: Value) -> Value {
    ipc_once(&a.svc, a.home.path(), cmd).await
}

#[tokio::test]
async fn the_first_ring_and_the_rows_behind() {
    let a = service().await;
    // Seated by another device: seven this one does not know, two with their start and names kept.
    let seats = json!({"v": 1, "seats": ["d0", "d1", "d2", "d3", "d4", "d5", "late", "early", "x"],
        "joined": {"late": "2026-12-20", "early": "2026-12-04"},
        "names": {"early": {"name": "阿树", "device_name": "NAS"}}, "later": {"kept": true}});
    std::fs::write(a.home.path().join("chat.json"), seats.to_string()).unwrap();

    let r = call(&a, json!({"cmd": "chat_ls"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["first"], 6);
    let hosts = r["hosts"].as_array().unwrap();
    let order: Vec<&str> = hosts.iter().map(|h| h["device"].as_str().unwrap()).collect();
    // Behind the first ring by their start, the one with none last.
    assert_eq!(order, ["d0", "d1", "d2", "d3", "d4", "d5", "early", "late", "x"]);
    for (n, h) in hosts.iter().enumerate() {
        assert_eq!((h["seat"].clone(), h["status"].clone(), h["error"].clone()), (json!(n), json!("offline"), json!("unknown device")), "{h}");
    }
    let early = &hosts[6];
    assert_eq!((early["name"].clone(), early["device_name"].clone(), early["joined"].clone()), (json!("阿树"), json!("NAS"), json!("2026-12-04")));
    assert_eq!((hosts[8]["name"].clone(), hosts[8]["joined"].clone()), (json!("x"), Value::Null));

    // Three in the first ring: d3, d4, d5 go behind, after those with a start.
    let r = call(&a, json!({"cmd": "chat_seat", "op": "first", "first": 3})).await;
    assert_eq!(r["first"], 3, "{r}");
    let r = call(&a, json!({"cmd": "chat_ls"})).await;
    let order: Vec<&str> = r["hosts"].as_array().unwrap().iter().map(|h| h["device"].as_str().unwrap()).collect();
    assert_eq!(order, ["d0", "d1", "d2", "early", "late", "d3", "d4", "d5", "x"]);
    // Out of 3…8: refused, nothing changes.
    for n in [2, 9] {
        let r = call(&a, json!({"cmd": "chat_seat", "op": "first", "first": n})).await;
        assert_eq!(r, json!({"ok": false, "error": "bad first"}));
    }
    assert_eq!(call(&a, json!({"cmd": "chat_seat", "op": "first"})).await["error"], "usage");
    // What this version does not know stays in the file.
    let kept: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("chat.json")).unwrap()).unwrap();
    assert_eq!((kept["first"].clone(), kept["later"].clone()), (json!(3), json!({"kept": true})));
    let r = call(&a, json!({"cmd": "chat_seat", "op": "ls"})).await;
    assert_eq!((r["first"].clone(), r["seats"][3]["name"].clone(), r["seats"][3]["joined"].clone()), (json!(3), json!("NAS"), json!("2026-12-04")));
}
