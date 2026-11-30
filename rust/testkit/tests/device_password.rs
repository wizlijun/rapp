//! Device passwords (spec 2026-11-30-rapp-device-password): the hub carrying the password in its
//! `rapp/2` hello, driven over its stdin/stdout against a real service with fake workers.

mod common;

use common::*;
use serde_json::json;

/// A saved the old way (`hosts.json` with the password in clear, no fingerprint): the first
/// `rapp/2` hello carries that password, and once A is reached its fingerprint is kept and the
/// password dropped from `hosts.json`.
#[tokio::test]
async fn legacy_host_password_is_used_once_then_dropped() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await["ok"], true);
    let home = tempfile::tempdir().unwrap();
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"key": key.to_string()})).unwrap();
    let old = json!([{"id":a.id,"name":"a","password":PASSWORD,"lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &old).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let (fp, r) = hub.call_learning_fp(json!({"cmd":"apps","id":a.id}), &a.id).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    let a_fp = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].clone();
    assert_eq!(fp, a_fp);
    let saved = saved_hosts(home.path());
    assert_eq!((&saved[0]["fp"], &saved[0]["password"]), (&a_fp, &json!("")), "{saved}");
    hub.finish().await;
}

/// Added over `rapp/2` with its password, a host is saved without it; `login_host` says hello again
/// with the password typed, to saved hosts only.
#[tokio::test]
async fn password_is_carried_never_stored_and_login_host_says_hello_again() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await["ok"], true);
    let home = tempfile::tempdir().unwrap();
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"key": key.to_string()})).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let at = format!("{}@{}", a.id, a_addr(&a.svc));
    let r = hub.call(json!({"cmd":"add_host","id":at,"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    assert_eq!(saved_hosts(home.path())[0]["password"], "", "never stored for a host added over rapp/2");
    let r = hub.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD,"req":2})).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    assert_eq!(saved_hosts(home.path())[0]["password"], "");
    let r = hub.call(json!({"cmd":"login_host","id":"999999999","password":PASSWORD,"req":3})).await;
    assert_eq!(r, json!({"event":"error","error":"unknown host","req":3}));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    hub.finish().await;
}
