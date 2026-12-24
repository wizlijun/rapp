//! The group chat on the local IPC (round-table spec §7.3, plan Task 19): `chat_log {all}` with nobody on duty, and
//! `chat_note` refused outside the Host's terminal. No center service here, so no notes.

mod common;

use common::*;
use serde_json::{json, Value};

async fn call(a: &TestService, cmd: Value) -> Value {
    ipc_once(&a.svc, a.home.path(), cmd).await
}

#[tokio::test]
async fn the_group_chat_without_hosts_or_a_center() {
    let a = service().await;
    let r = call(&a, json!({"cmd": "chat_log", "all": true})).await;
    assert_eq!((&r["ok"], &r["all"], &r["notes"], &r["rows"], &r["hosts"]), (&json!(true), &json!(true), &json!("no_center"), &json!([]), &json!([])), "{r}");
    assert_eq!(r["pair"], Value::Null);
    let r = call(&a, json!({"cmd": "chat_log", "all": true, "pair": [a.id, a.id]})).await;
    assert_eq!(r, json!({"ok": false, "error": "usage"}));
    let r = call(&a, json!({"cmd": "chat_log", "all": true, "pair": [a.id, "nobody-like-this"]})).await;
    assert_eq!(r, json!({"ok": false, "error": "unknown device"}));
    let r = call(&a, json!({"cmd": "chat_log", "all": true, "pair": "x"})).await;
    assert_eq!(r, json!({"ok": false, "error": "usage"}));
}

#[tokio::test]
async fn a_note_from_outside_a_host_terminal_is_refused() {
    let a = service().await;
    // The test runs in no terminal of rApp's: a command line, a script.
    let r = call(&a, json!({"cmd": "chat_note", "text": "登录那件事也写上"})).await;
    assert_eq!(r, json!({"ok": false, "error": "not host"}));
    // Naming a terminal that is not there does not make it one.
    let r = call(&a, json!({"cmd": "chat_note", "text": "x", "caller": "term:pty:1798109422T00"})).await;
    assert_eq!(r, json!({"ok": false, "error": "not host"}));
    assert_eq!(call(&a, json!({"cmd": "chat_note", "text": "  "})).await, json!({"ok": false, "error": "empty"}));
}
