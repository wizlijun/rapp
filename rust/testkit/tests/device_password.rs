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
    // A let the hub in on the password (not on the key alone), and no rapp/1 was tried.
    let b = rapp_wire::Identity::load_or_create(home.path(), "device").unwrap();
    trust(a.home.path(), &b.fp, "logged_in").await;
    assert!(events(a.home.path(), "auth_fail").is_empty());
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
    let b = rapp_wire::Identity::load_or_create(home.path(), "device").unwrap();
    trust(a.home.path(), &b.fp, "logged_in").await;
    let r = hub.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD,"req":2})).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    assert_eq!(saved_hosts(home.path())[0]["password"], "");
    let r = hub.call(json!({"cmd":"login_host","id":"999999999","password":PASSWORD,"req":3})).await;
    assert_eq!(r, json!({"event":"error","error":"unknown host","req":3}));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    hub.finish().await;
}

// ---- A enforcing the password (Task 3) ----

use rapp_conn::mux::{Mux, Reader, Writer};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

const NEW_PASSWORD: &str = "b-pass-2";

/// A with `key` set (no relay).
async fn keyed(a: &TestService, key: &rapp_wire::Key) {
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await["ok"], true);
}

/// A fresh service holding a fresh key.
async fn keyed_service() -> (TestService, rapp_wire::Key) {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    keyed(&a, &key).await;
    (a, key)
}

/// A hub home holding `key`.
fn hub_home(key: &rapp_wire::Key) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"key": key.to_string()})).unwrap();
    home
}

/// A new device identity (B, C, ...), with the dir that holds it.
fn device() -> (tempfile::TempDir, rapp_wire::Identity) {
    let dir = tempfile::tempdir().unwrap();
    let id = rapp_wire::Identity::load_or_create(dir.path(), "device").unwrap();
    (dir, id)
}

fn at(a: &TestService) -> String {
    format!("{}@{}", a.id, a_addr(&a.svc))
}

/// The fingerprints in A's `paired.json` (none while there is no file).
fn paired_fps(a_home: &Path) -> Vec<String> {
    let Ok(bytes) = std::fs::read(a_home.join("paired.json")) else { return vec![] };
    let v: Value = serde_json::from_slice(&bytes).unwrap();
    v.as_array().unwrap().iter().map(|e| e["fp"].as_str().unwrap().to_string()).collect()
}

fn events(a_home: &Path, ev: &str) -> Vec<Value> {
    log_events(a_home).into_iter().filter(|v| v["ev"] == ev).collect()
}

/// `set_password` over IPC; its reply.
async fn set_password(a: &TestService, password: &str) -> Value {
    ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_password","password":password})).await
}

/// B on a `rapp/2` connection of its own, `request` after a hello with `password`: the reply.
async fn ask2(a: &TestService, id: &rapp_wire::Identity, key: &rapp_wire::Key, password: Option<&str>, request: Value) -> anyhow::Result<Value> {
    let conn = dial2(a_addr(&a.svc), id).await;
    let mut pipe = hello_and_send_with(&conn, id, &a.id, Some(key), password, request).await?;
    tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await?
}

/// B logged in on a `rapp/2` connection it keeps.
async fn logged_in(a: &TestService, id: &rapp_wire::Identity, key: &rapp_wire::Key) -> quinn::Connection {
    let conn = dial2(a_addr(&a.svc), id).await;
    let mut pipe = hello_and_send_with(&conn, id, &a.id, Some(key), Some(PASSWORD), json!({"op":"list_apps"})).await.unwrap();
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    conn
}

/// Waits for `conn` to be closed by A; the reason it gave.
async fn closed_reason(conn: &quinn::Connection) -> String {
    match tokio::time::timeout(WAIT, conn.closed()).await.expect("A closes the connection in time") {
        quinn::ConnectionError::ApplicationClosed(c) => String::from_utf8_lossy(&c.reason).into_owned(),
        e => panic!("closed otherwise: {e}"),
    }
}

/// A trust line with `result`, for B's fingerprint.
async fn trust(a_home: &Path, fp: &rapp_wire::Fp, result: &str) -> Value {
    let fp = fp.to_string();
    wait_log(a_home, "trust", |v| v["fp"] == fp.as_str() && v["result"] == result).await
}

#[tokio::test]
async fn legacy_host_with_a_wrong_password_is_refused_without_rapp1() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let old = json!([{"id":a.id,"name":"a","password":"wrong","lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &old).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().contains("bad password"), "{r}");
    wait_log(a.home.path(), "trust", |v| v["result"] == "refused" && v["reason"] == "bad password").await;
    assert!(events(a.home.path(), "auth_fail").is_empty(), "no rapp/1 fallback: {:?}", log_events(a.home.path()));
    assert_eq!(paired_fps(a.home.path()).len(), 0);
    hub.finish().await;
}

#[tokio::test]
async fn new_device_needs_password() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"req":1})).await;
    assert_eq!((&r["event"], &r["req"]), (&json!("error"), &json!(1)), "{r}");
    assert!(r["error"].as_str().unwrap().contains("password required"), "{r}");
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":"wrong","req":2})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().contains("bad password"), "{r}");
    assert!(!home.path().join("hosts.json").exists() || saved_hosts(home.path()) == json!([]), "nothing saved");
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":3})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":3}));
    let b = rapp_wire::Identity::load_or_create(home.path(), "device").unwrap();
    assert_eq!(paired_fps(a.home.path()), [b.fp.to_string()]);
    trust(a.home.path(), &b.fp, "logged_in").await;
    let reasons: Vec<Value> = events(a.home.path(), "trust").iter().filter(|v| v["result"] == "refused").map(|v| v["reason"].clone()).collect();
    assert_eq!(reasons, [json!("password required"), json!("bad password")]);
    assert!(events(a.home.path(), "auth_fail").is_empty(), "no rapp/1 fallback");
    // Logged in, the next connection needs no password.
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    trust(a.home.path(), &b.fp, "known").await;
    hub.finish().await;
}

#[tokio::test]
async fn paired_device_needs_no_password() {
    let rig = RelayRig::start().await;
    let (_bd, b) = device();
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        rapp_conn::Paired::load(&o.home).unwrap().add(&b.fp, "test-b").unwrap();
    })
    .await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    let r = ask2(&a, &b, &rig.key, None, json!({"op":"list_apps"})).await.unwrap();
    assert_eq!(r["ok"], true, "direct: {r}");
    let (_ep, conn) = relay_conn(&rig, &b, &rig.key).await;
    let mut pipe = relayed_request_with(&conn, &b, &a.id, &rig.key, None, json!({"op":"list_apps"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "relayed: {r}");
    let known = events(a.home.path(), "trust").into_iter().filter(|v| v["result"] == "known").count();
    assert_eq!(known, 2, "{:?}", events(a.home.path(), "trust"));
    assert_eq!(paired_fps(a.home.path()), [b.fp.to_string()]);
}

#[tokio::test]
async fn password_change_kicks_and_clears() {
    let (a, key) = keyed_service().await;
    let (_bd, b) = device();
    let conn = logged_in(&a, &b, &key).await;
    assert_eq!(paired_fps(a.home.path()), [b.fp.to_string()]);
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    assert!(closed_reason(&conn).await.contains("password changed"));
    assert_eq!(paired_fps(a.home.path()), Vec::<String>::new());
    let e = ask2(&a, &b, &key, None, json!({"op":"list_apps"})).await.unwrap_err();
    assert!(e.to_string().contains("password required"), "{e:#}");
    let ev = wait_log(a.home.path(), "password_changed", |_| true).await;
    assert!(ev["closed"].as_u64().unwrap() >= 1, "{ev}");
    assert_eq!(ev["cleared"], 1, "{ev}");
    // The new password logs in again.
    let r = ask2(&a, &b, &key, Some(NEW_PASSWORD), json!({"op":"list_apps"})).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
}

#[tokio::test]
async fn password_change_ends_relayed_channel() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let (_bd, b) = device();
    let (_ep, conn) = relay_conn(&rig, &b, &rig.key).await;
    let mut pipe = relayed_request(&conn, &b, &a.id, &rig.key, json!({"op":"mux"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r, json!({"ok":true}));
    let (r, w) = tokio::io::split(pipe);
    let mux = Mux::client(async move { Ok(Box::new(r) as Reader) }, Box::new(w) as Writer);
    let mut s = mux.open().unwrap();
    rapp_net::line::write_json(&mut s, &json!({"op":"watch_terms"})).await.unwrap();
    let first = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut s)).await.unwrap().unwrap();
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while rapp_net::line::read_json(&mut s).await.is_ok() {}
    })
    .await;
    assert!(ended.is_ok(), "the watch on the channel goes on after the password changed");
    wait_log(a.home.path(), "channel_end", |_| true).await;
}

#[tokio::test]
async fn same_password_kicks_nobody() {
    let (a, key) = keyed_service().await;
    let (_bd, b) = device();
    let conn = logged_in(&a, &b, &key).await;
    let before = std::fs::read(a.home.path().join("paired.json")).unwrap();
    assert_eq!(set_password(&a, PASSWORD).await, json!({"ok":true}));
    let r = req(&conn, json!({"op":"list_apps"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(conn.close_reason().is_none());
    assert_eq!(std::fs::read(a.home.path().join("paired.json")).unwrap(), before);
    assert!(events(a.home.path(), "password_changed").is_empty());
}

#[tokio::test]
async fn lockout_spares_paired_devices() {
    let (a, key) = keyed_service().await;
    let (_bd, b) = device();
    let b_conn = logged_in(&a, &b, &key).await;
    let (_cd, c) = device();
    for i in 0..rapp_conn::TRY_MAX {
        let e = ask2(&a, &c, &key, Some("wrong"), json!({"op":"ping"})).await.unwrap_err();
        assert!(e.to_string().contains("bad password"), "try {i}: {e:#}");
    }
    let e = ask2(&a, &c, &key, Some(PASSWORD), json!({"op":"ping"})).await.unwrap_err();
    assert!(e.to_string().contains("bad password"), "locked: {e:#}");
    assert_eq!(req(&b_conn, json!({"op":"list_apps"})).await["ok"], true);
    let r = ask2(&a, &b, &key, None, json!({"op":"list_apps"})).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(paired_fps(a.home.path()), [b.fp.to_string()]);
}

#[tokio::test]
async fn refused_host_halts_probes_and_login_recovers() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let a_fp = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].clone();
    let saved = json!([{"id":a.id,"name":"test-a","password":"","lan":[a_addr(&a.svc).to_string()],"fp":a_fp}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let every = Duration::from_millis(100);
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), every);
    let off = hub.wait_event("presence", WAIT, |v| v["id"] == a.id.as_str()).await;
    assert_eq!(off["online"], false, "{off}");
    assert!(off["error"].as_str().unwrap().contains("password required"), "{off}");
    wait_log(a.home.path(), "trust", |v| v["result"] == "refused").await;
    tokio::time::sleep(every * 6).await;
    let refused = events(a.home.path(), "trust").into_iter().filter(|v| v["result"] == "refused").count();
    assert_eq!(refused, 1, "probes kept knocking");
    hub.send(json!({"cmd":"login_host","id":a.id,"password":PASSWORD,"req":1})).await;
    let r = reply(&mut hub).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":1}));
    let on = hub.wait_event("presence", WAIT, |v| v["id"] == a.id.as_str() && v["online"] == true).await;
    assert!(on.get("error").is_none(), "{on}");
    hub.finish().await;
}

#[tokio::test]
async fn login_host_over_saved_lan() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().contains("password required"), "{r}");
    let r = hub.call(json!({"cmd":"login_host","id":a.id,"password":NEW_PASSWORD,"req":2})).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    hub.finish().await;
}

#[tokio::test]
async fn rapp1_password_change_closes() {
    let a = service().await;
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    assert!(closed_reason(&conn).await.contains("password changed"));
    let (_conn, r) = direct(&ep, a_addr(&a.svc), json!({"op":"auth","password":PASSWORD})).await;
    assert_eq!(r, json!({"ok":false,"error":"bad password"}));
    let ev = wait_log(a.home.path(), "password_changed", |_| true).await;
    assert_eq!((&ev["closed"], &ev["cleared"]), (&json!(1), &json!(0)), "{ev}");
}

#[tokio::test]
async fn broken_paired_falls_back_to_key() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    std::fs::write(home.path().join("paired.json"), "{nope").unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    let a = TestService { svc, home, bins, id };
    let key = rapp_wire::Key::new_local();
    keyed(&a, &key).await;
    let (_bd, b) = device();
    let r = ask2(&a, &b, &key, None, json!({"op":"list_apps"})).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(st["paired_unreadable"], true, "{st}");
    assert_eq!(std::fs::read(a.home.path().join("paired.json")).unwrap(), b"{nope");
    wait_log(a.home.path(), "paired_error", |_| true).await;
}
