//! chat-unknown (峻哥（owner）12-31: 小三's picture was missing from the round table): a Host another device seated, whose
//! device is not in this one's `hosts.json` but is reached all the same (by the relay, as `rapp term ls` and `rapp host
//! send` reach it), is shown as it is by `chat ls`, not as `offline` with `unknown device`. Only one that cannot be
//! reached is offline; a seat that names no device at all is still `unknown device`.

mod common;

use common::*;
use serde_json::{json, Value};
use std::time::Duration;

/// Its Host's terminal, as the fake rapp-term lists it.
const HOST_KEY: &str = "1798000001T00";

async fn on_relay(rig: &RelayRig, term: Option<Value>) -> TestService {
    // An address nobody answers on: the devices reach each other by the relay only.
    let s = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        if let Some(t) = &term {
            std::fs::write(o.home.join("term.json"), t.to_string()).unwrap();
        }
    })
    .await;
    wait_status(&mut Ipc::open(&s.svc, s.home.path()).await, |v| v["relay"] == "connected").await;
    s
}

fn of<'a>(r: &'a Value, id: &str) -> &'a Value {
    r["hosts"].as_array().and_then(|h| h.iter().find(|h| h["device"] == id)).unwrap_or_else(|| panic!("{id} in {r}"))
}

#[tokio::test]
async fn a_seated_host_reached_by_the_relay_is_not_an_unknown_device() {
    let rig = RelayRig::start().await;
    let row = json!({"key": HOST_KEY, "name": "小三", "host_agent": true});
    let b = on_relay(&rig, Some(json!({"allow": true, "fake_rows": [row]}))).await;
    let a = on_relay(&rig, None).await;
    let b_id = ipc_once(&b.svc, b.home.path(), json!({"cmd": "status"})).await["id"].as_str().unwrap().to_string();
    assert!(!a.home.path().join("hosts.json").exists(), "A has never added B");
    // `rapp term ls` reaches it.
    let ls = ipc_once(&a.svc, a.home.path(), json!({"cmd": "term_ls", "device": b_id})).await;
    assert_eq!(ls["ok"], true, "{ls}");
    assert!(ls["terms"].as_array().unwrap().iter().any(|t| t["host_agent"] == true), "{ls}");

    // Seated by another device: B; a device nobody holds; a seat that names no device.
    const NOBODY: &str = "300000009";
    let seats = json!({"v": 1, "seats": [b_id, NOBODY, "d0"], "names": {b_id.clone(): {"name": "小三", "device_name": "1+2"}}});
    std::fs::write(a.home.path().join("chat.json"), seats.to_string()).unwrap();

    // The first answers may say it was not read yet (`slow`, chat-ls-fast); then it is there.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    let r = loop {
        let r = ipc_once(&a.svc, a.home.path(), json!({"cmd": "chat_ls"})).await;
        assert_eq!(r["ok"], true, "{r}");
        let h = of(&r, &b_id);
        assert_ne!(h["error"], "unknown device", "{h}");
        if h["status"] != "offline" {
            break r;
        }
        assert!(tokio::time::Instant::now() < deadline, "B never shown on duty: {r}");
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    let h = of(&r, &b_id);
    assert_eq!((&h["name"], &h["seat"], &h["local"], &h["error"]), (&json!("小三"), &json!(0), &json!(false), &Value::Null), "{h}");
    assert_eq!(h["term"], format!("term:pty:{HOST_KEY}"), "{h}");
    // Not reached: offline, for that reason, and not `unknown device`.
    let nobody = of(&r, NOBODY);
    assert_eq!(nobody["status"], "offline", "{nobody}");
    assert_ne!(nobody["error"], "unknown device", "{nobody}");
    // No device at all: as before.
    assert_eq!(of(&r, "d0")["error"], "unknown device");

    // Its timeline and the group chat find it too.
    let log = ipc_once(&a.svc, a.home.path(), json!({"cmd": "chat_log", "device": b_id})).await;
    assert_ne!(log["error"], "unknown device", "{log}");
    let all = ipc_once(&a.svc, a.home.path(), json!({"cmd": "chat_log", "all": true})).await;
    assert_eq!(all["ok"], true, "{all}");
    assert!(all["hosts"].as_array().unwrap().iter().any(|h| h["device"] == b_id.as_str()), "{all}");
}
