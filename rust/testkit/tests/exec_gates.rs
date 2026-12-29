#![cfg(any(target_os = "macos", target_os = "linux"))]
//! The gates with the real `rapp-cli`, service and `rapp-term` (exec-permission spec §4.4, §4.7): a command sent into a
//! shell waits on a card, the CLI says so with exit 7, a person allows it from another device as the phone does, and the
//! same command again gets what came of it.

mod common;

use common::term_rig::Rig;
use common::window::Windows;
use common::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[tokio::test]
async fn a_command_into_a_shell_waits_for_a_person() {
    let windows = Windows::new();
    std::fs::write(windows.root.join("gated"), "").unwrap();
    let r = Rig::start_on(windows).await;
    let a = r.open(None, &["--name", "a"]).await;
    let w = r.open(Some(&a), &["--name", "w"]).await;
    let waits = r.rapp(Some(&a), &["send", &w, "touch gated-ok", "--hold", "2", "--note", "要建一个空文件"]).await;
    assert_eq!(waits.code, 7, "{waits:?}");
    assert!(waits.out.contains("在等东家答复"), "{waits:?}");
    // As the phone does: the row says what is asked, and the answer is the card's key.
    let ls = r.rapp(None, &["ls", "--json"]).await;
    let v: Value = serde_json::from_str(&ls.out).unwrap();
    let row = v["terms"].as_array().unwrap().iter().find(|t| t["id"] == w).cloned().unwrap();
    assert_eq!((&row["ps"]["app"], &row["ps"]["ask"]["text"], &row["card"]["note"]), (&json!("rapp"), &json!("touch gated-ok"), &json!("要建一个空文件")), "{row}");
    let ep = b_endpoint();
    let (conn, auth) = direct(&ep, a_addr(&r.svc), json!({"op": "auth", "password": PASSWORD, "name": "phone-b"})).await;
    assert_eq!(auth["ok"], true, "{auth}");
    let ans = req(&conn, json!({"op": "reply_term", "term": w.rsplit('/').next().unwrap(), "seq": row["ps"]["seq"], "keys": ["Rapp-Allow-Once"]})).await;
    assert_eq!(ans["ok"], true, "{ans}");
    let made = r.root.join("gated-ok");
    let end = Instant::now() + Duration::from_secs(10);
    while !made.exists() {
        assert!(Instant::now() < end, "never ran");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let done = r.rapp(Some(&a), &["send", &w, "touch gated-ok", "--hold", "2", "--note", "要建一个空文件"]).await;
    assert_eq!(done.code, 0, "{done:?}");
    let files: Vec<_> = std::fs::read_dir(r.root.join("gate-root/local/audit")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(files.len(), 1);
    // The audit says who allowed it: the device the person answered on (here one with only a name, as on `rapp/1`).
    let text = std::fs::read_to_string(&files[0]).unwrap();
    let line: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!((&line["who"], &line["device"], &line["decision"]), (&json!("person"), &json!("phone-b"), &json!("allowed_once")), "{line}");
}
