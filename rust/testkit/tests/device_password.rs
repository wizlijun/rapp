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

/// SF-261213-31 ①: a device that comes in on the password is told in A's `status` (`paired_new`, for 「需要你」), with
/// its real fingerprint and when; a new password forgets it, and the reminder with it.
#[tokio::test]
async fn a_device_paired_with_the_password_is_told() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await["ok"], true);
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["paired_new"], json!([]));
    let home = tempfile::tempdir().unwrap();
    rapp_net::config::write_json(&home.path().join("service.json"), &json!({"key": key.to_string()})).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let at = format!("{}@{}", a.id, a_addr(&a.svc));
    let r = hub.call(json!({"cmd":"add_host","id":at,"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    let b = rapp_wire::Identity::load_or_create(home.path(), "device").unwrap();
    let st = ipc.call(json!({"cmd":"status"})).await;
    let new = st["paired_new"].as_array().cloned().unwrap_or_default();
    assert_eq!(new.len(), 1, "{st}");
    assert_eq!(new[0]["fp"], b.fp.to_string(), "{st}");
    assert!(new[0]["since"].as_str().is_some_and(|s| s.ends_with('Z')), "{st}");
    hub.finish().await;
    assert_eq!(ipc.call(json!({"cmd":"set_password","password":"other-pass-3"})).await["ok"], true);
    assert_eq!(ipc.call(json!({"cmd":"status"})).await["paired_new"], json!([]));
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

/// `paired.json` cannot be written: the change still forgets every device and kicks it, and says
/// the list on disk was left behind.
#[tokio::test]
async fn password_change_with_an_unwritable_list_still_kicks() {
    let (a, key) = keyed_service().await;
    let (_bd, b) = device();
    let conn = logged_in(&a, &b, &key).await;
    // The temporary file the write needs is a directory, so writing `[]` fails.
    std::fs::create_dir(a.home.path().join("paired.tmp")).unwrap();
    let r = set_password(&a, NEW_PASSWORD).await;
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["error"].as_str().unwrap().starts_with("password saved"), "{r}");
    assert!(closed_reason(&conn).await.contains("password changed"));
    let e = ask2(&a, &b, &key, None, json!({"op":"list_apps"})).await.unwrap_err();
    assert!(e.to_string().contains("password required"), "{e:#}");
    assert_eq!(events(a.home.path(), "paired_error").len(), 1);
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
    // One Warn for the lock, not one per refused try.
    let locked = events(a.home.path(), "password_locked");
    assert_eq!(locked.len(), 1, "{locked:?}");
    assert_eq!((&locked[0]["lvl"], &locked[0]["fp"]), (&json!("warn"), &json!(c.fp.to_string())), "{locked:?}");
}

/// A hello begun before the password changes and finished after it, carrying the old password:
/// A must not let it in on the password it read at the start, nor keep the connection.
#[tokio::test]
async fn hello_held_open_across_a_password_change_is_refused() {
    use tokio::io::AsyncReadExt;
    let (a, key) = keyed_service().await;
    let (_bd, b) = device();
    let conn = dial2(a_addr(&a.svc), &b).await;
    let facts = rapp_conn::quic_facts(&conn, &b.fp, rapp_conn::Role::Client).unwrap();
    // The hello as B would write it, with the old password, split so A has started on it.
    let (x, mut y) = tokio::io::duplex(64 * 1024);
    let mut sink: rapp_conn::Pipe = Box::new(x);
    rapp_conn::send_hello_with(&mut sink, &facts, &rapp_conn::Me { id: "", name: "test-b", key: Some(&key) }, Some(PASSWORD)).await.unwrap();
    drop(sink);
    let mut hello = Vec::new();
    y.read_to_end(&mut hello).await.unwrap();
    let (mut send, recv) = conn.open_bi().await.unwrap();
    send.write_all(&hello[..1]).await.unwrap();
    // A accepts the stream and reads its settings while the rest of the hello is still on its way.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    send.write_all(&hello[1..]).await.unwrap();
    send.write_all(b"{\"op\":\"list_apps\"}\n").await.unwrap();
    let mut pipe: rapp_conn::Pipe = Box::new(rapp_net::quic::bi((send, recv)));
    let welcome = tokio::time::timeout(WAIT, rapp_conn::read_welcome(&mut pipe, &facts, Some(&key), &a.id, None)).await.unwrap();
    if welcome.is_ok() {
        // Let in on the hello: the connection must still be cut, and the request not served.
        let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap();
        assert!(r.is_err() || r.as_ref().unwrap()["ok"] != true, "served after the change: {r:?}");
    }
    let _ = tokio::time::timeout(WAIT, conn.closed()).await.expect("A closes the connection");
    assert!(paired_fps(a.home.path()).is_empty(), "{:?}", paired_fps(a.home.path()));
    let e = ask2(&a, &b, &key, None, json!({"op":"ping"})).await.unwrap_err();
    assert!(e.to_string().contains("password required"), "{e:#}");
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

/// A host reached only through the relay: a probe only asks the relay whether it is there, so it
/// never hears A ask for the password. Once a session heard it, presence says the host is offline
/// and why, every round, until `login_host` gets in.
#[tokio::test]
async fn relay_only_host_needing_its_password_stays_offline_until_login() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let a_fp = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].clone();
    let saved = json!([{"id":a.id,"name":"test-a","password":"","lan":[],"fp":a_fp}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let every = Duration::from_millis(200);
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), every);
    let id = a.id.clone();
    hub.wait_event("presence", WAIT, |v| v["id"] == id.as_str() && v["online"] == true).await;
    hub.send(json!({"cmd":"apps","id":a.id,"req":1})).await;
    let r = answer(&mut hub, 1).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().contains("password required"), "{r}");
    // Rounds that started before the refusal may still say online; after it, every round says why.
    let off = hub.wait_event("presence", WAIT, |v| v["id"] == id.as_str() && v["online"] == false).await;
    assert!(off["error"].as_str().unwrap().contains("password required"), "{off}");
    for _ in 0..3 {
        let p = hub.wait_event("presence", WAIT, |v| v["id"] == id.as_str()).await;
        assert_eq!(p["online"], false, "{p}");
        assert!(p["error"].as_str().unwrap().contains("password required"), "{p}");
    }
    hub.send(json!({"cmd":"login_host","id":a.id,"password":PASSWORD,"req":2})).await;
    let r = answer(&mut hub, 2).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    let on = hub.wait_event("presence", WAIT, |v| v["id"] == id.as_str() && v["online"] == true).await;
    assert!(on.get("error").is_none(), "{on}");
    hub.finish().await;
}

/// The answer to request `req`, past the events the hub pushes meanwhile (presence, the watches
/// an online host gets).
async fn answer(hub: &mut Hub, req: u64) -> Value {
    loop {
        let r = hub.next().await;
        if r["req"] == req {
            return r;
        }
    }
}

/// The GUI side of an embedded session: token line, `ok`, then an echoed `word`.
async fn gui_connect(port: u64, token: &str, word: &str) -> tokio::net::TcpStream {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    tcp.write_all(format!("{token}\n").as_bytes()).await.unwrap();
    let mut line = String::new();
    let mut r = BufReader::new(&mut tcp);
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, "ok\n");
    line.clear();
    r.get_mut().write_all(format!("{word}\n").as_bytes()).await.unwrap();
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, format!("{word}\n"));
    tcp
}

/// A session straight to A (no relay) ends when A's password changes, and says so: A closed the
/// connection for that reason, so the app can tell the user 「对方改了密码」.
#[tokio::test]
async fn direct_session_kicked_by_a_password_change_says_so() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","embed":true,"req":"o"})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("opened"), &json!("lan")), "{r}");
    let (sid, port, token) = (r["sid"].clone(), r["port"].as_u64().unwrap(), r["token"].as_str().unwrap().to_string());
    let _tcp = gui_connect(port, &token, "ping").await;
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let closed = hub.wait_event("closed", WAIT, |v| v["sid"] == sid).await;
    assert_eq!(closed["reason"], "password changed", "{closed}");
    hub.finish().await;
}

/// An event name and what an event of that name must be.
type Want<'a> = (&'a str, &'a dyn Fn(&Value) -> bool);

/// Events until `want` (event name, pred) have all been seen, within `within`; the ones found, in
/// `want`'s order. Other events are dropped (none may be an error).
async fn events_until(hub: &mut Hub, within: Duration, want: &[Want<'_>]) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + within;
    let mut found: Vec<Option<Value>> = vec![None; want.len()];
    while found.iter().any(Option::is_none) {
        let v = tokio::time::timeout_at(deadline, hub.next())
            .await
            .unwrap_or_else(|_| panic!("in time: {:?} of {:?}", found, want.iter().map(|w| w.0).collect::<Vec<_>>()));
        assert_ne!(v["event"], "error", "{v}");
        for (i, (ev, pred)) in want.iter().enumerate() {
            if found[i].is_none() && v["event"] == *ev && pred(&v) {
                found[i] = Some(v.clone());
                break;
            }
        }
    }
    found.into_iter().map(Option::unwrap).collect()
}

/// Well under the 30 s a watch waits before it asks again, and the presence round of these tests.
const PROMPTLY: Duration = Duration::from_secs(8);
const LONG_ROUND: Duration = Duration::from_secs(120);

/// A host reached only through the relay, logged in, with its watches open: A's password changes
/// and A cuts the relayed streams without a word. The hub asks A once at once, hears it wants its
/// password, and presence says so without waiting for a round; `login_host` brings it back.
#[tokio::test]
async fn relay_host_whose_password_changed_goes_offline_at_once() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let a_fp = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].clone();
    let saved = json!([{"id":a.id,"name":"test-a","password":"","lan":[],"fp":a_fp}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":1}));
    hub.finish().await;

    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), LONG_ROUND);
    let id = a.id.clone();
    let on = |v: &Value| v["id"] == id.as_str() && v["online"] == true;
    let listed = |v: &Value| v["id"] == id.as_str() && v.get("terms").is_some() && v.get("req").is_none();
    events_until(&mut hub, WAIT, &[("presence", &on), ("terms", &listed)]).await;
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let off = hub.wait_event("presence", PROMPTLY, |v| v["id"] == id.as_str() && v["online"] == false).await;
    assert!(off["error"].as_str().unwrap().contains("password required"), "{off}");
    hub.send(json!({"cmd":"login_host","id":a.id,"password":NEW_PASSWORD,"req":2})).await;
    let r = answer(&mut hub, 2).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    let on = hub.wait_event("presence", PROMPTLY, |v| v["id"] == id.as_str() && v["online"] == true).await;
    assert!(on.get("error").is_none(), "{on}");
    hub.finish().await;
}

/// A host reached directly, with an embedded session open: A's password changes and closes the
/// connection for that reason. Presence says so at once (「对方改了密码」), not at the next round;
/// `login_host` brings it back.
#[tokio::test]
async fn direct_host_kicked_by_a_password_change_goes_offline_at_once() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    hub.finish().await;

    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), LONG_ROUND);
    let id = a.id.clone();
    hub.wait_event("presence", WAIT, |v| v["id"] == id.as_str() && v["online"] == true).await;
    hub.send(json!({"cmd":"open","id":a.id,"app":"com.example.echo","embed":true,"req":"o"})).await;
    let r = hub.wait_event("opened", WAIT, |v| v["req"] == "o").await;
    assert_eq!(r["path"], "lan", "{r}");
    let (sid, port, token) = (r["sid"].clone(), r["port"].as_u64().unwrap(), r["token"].as_str().unwrap().to_string());
    let _tcp = gui_connect(port, &token, "ping").await;
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let off = |v: &Value| v["id"] == id.as_str() && v["online"] == false;
    let closed = |v: &Value| v["sid"] == sid;
    let got = events_until(&mut hub, PROMPTLY, &[("presence", &off), ("closed", &closed)]).await;
    assert_eq!(got[0]["error"], "password changed", "{}", got[0]);
    assert_eq!(got[1]["reason"], "password changed", "{}", got[1]);
    hub.send(json!({"cmd":"login_host","id":a.id,"password":NEW_PASSWORD,"req":2})).await;
    let r = answer(&mut hub, 2).await;
    assert_eq!(r, json!({"event":"logged_in","id":a.id,"name":"test-a","req":2}));
    let on = hub.wait_event("presence", PROMPTLY, |v| v["id"] == id.as_str() && v["online"] == true).await;
    assert!(on.get("error").is_none(), "{on}");
    hub.finish().await;
}

/// Only an embedded session is open (the host was added after the first presence round, so no
/// watch runs and no round comes): A's password change still reaches presence at once, through the
/// session's end. Directly, A said why; through the relay the hub asks A once.
async fn session_alone_reports_a_password_change(relay: bool) {
    let rig = RelayRig::start().await;
    let (a, home, add) = if relay {
        let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
        let home = tempfile::tempdir().unwrap();
        hub_relay(home.path(), &rig.addr, &rig.key);
        let id = a.id.clone();
        (a, home, id)
    } else {
        let (a, key) = keyed_service().await;
        let home = hub_home(&key);
        let at = at(&a);
        (a, home, at)
    };
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), LONG_ROUND);
    hub.send(json!({"cmd":"add_host","id":add,"password":PASSWORD,"req":1})).await;
    assert_eq!(answer(&mut hub, 1).await["event"], "host_added");
    hub.send(json!({"cmd":"open","id":a.id,"app":"com.example.echo","embed":true,"req":"o"})).await;
    let r = hub.wait_event("opened", WAIT, |v| v["req"] == "o").await;
    assert_eq!(r["path"], if relay { "relay" } else { "lan" }, "{r}");
    let (sid, port, token) = (r["sid"].clone(), r["port"].as_u64().unwrap(), r["token"].as_str().unwrap().to_string());
    let _tcp = gui_connect(port, &token, "ping").await;
    assert_eq!(set_password(&a, NEW_PASSWORD).await["ok"], true);
    let id = a.id.clone();
    let off = |v: &Value| v["id"] == id.as_str() && v["online"] == false;
    let closed = |v: &Value| v["sid"] == sid;
    let got = events_until(&mut hub, PROMPTLY, &[("presence", &off), ("closed", &closed)]).await;
    let (why, reason) = if relay { ("password required", "connection closed") } else { ("password changed", "password changed") };
    assert_eq!((&got[0]["error"], &got[1]["reason"]), (&json!(why), &json!(reason)), "{got:?}");
    hub.send(json!({"cmd":"login_host","id":a.id,"password":NEW_PASSWORD,"req":2})).await;
    assert_eq!(answer(&mut hub, 2).await["event"], "logged_in");
    hub.wait_event("presence", PROMPTLY, |v| v["id"] == id.as_str() && v["online"] == true).await;
    hub.finish().await;
}

#[tokio::test]
async fn direct_session_alone_reports_a_password_change_at_once() {
    session_alone_reports_a_password_change(false).await;
}

#[tokio::test]
async fn relayed_session_alone_reports_a_password_change_at_once() {
    session_alone_reports_a_password_change(true).await;
}

/// A renamed device (本机名 changed on A) is saved under its new name by B's hub the next time it says hello to
/// A, and the app is told with a `hosts` event before the answer.
#[tokio::test]
async fn a_renamed_host_is_saved_under_its_new_name_on_the_next_hello() {
    let (a, key) = keyed_service().await;
    let home = hub_home(&key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    hub.finish().await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"set_name","name":"书房"})).await["ok"], true);
    let mut hub = Hub::start(home.path(), a.bins.path());
    hub.send(json!({"cmd":"apps","id":a.id})).await;
    let hosts = hub.next().await;
    assert_eq!((&hosts["event"], &hosts["hosts"][0]["name"]), (&json!("hosts"), &json!("书房")), "{hosts}");
    let r = hub.next().await;
    assert_eq!(r["event"], "apps", "{r}");
    assert_eq!(saved_hosts(home.path())[0]["name"], "书房");
    hub.finish().await;
}

// ---- the center service's guests (center spec §11) ----

/// Phase 0 (`2026-12-16-rapp-host-comm-security-design.md`): a key-verified guest reaches shares, forwards and
/// Host/terminal collaboration channels without a prior device-password login, while GUI desktop/app listing, vault
/// secrets (`auth_get`), trust policy (`trust`, `set_trust`) and Host cron `approve` still require a paired device,
/// and the guest is not added to `paired.json`.
#[tokio::test]
async fn a_center_guest_reaches_host_comm_and_shares_but_not_desktop_or_redlines() {
    use common::sharing::{echo, share_file};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (center, _e1) = echo().await;
    let (other, _e2) = echo().await;
    let (a, key) = common::sharing::start_sharing(|home| {
        share_file(home, json!([{"port": center, "kind": "state"}, {"port": other}]));
    })
    .await;
    let (_bd, b) = device();
    let ask = |request: Value| {
        let (a, b, key) = (&a, &b, &key);
        async move {
            let conn = dial2(a_addr(&a.svc), b).await;
            let mut pipe = hello_and_send_guest(&conn, b, &a.id, key, request).await.unwrap();
            let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap().unwrap();
            (r, pipe, conn)
        }
    };
    assert_eq!(ask(json!({"op":"ping"})).await.0["ok"], true);
    // Redlines still gated behind device-password pairing:
    for blocked in [
        json!({"op":"list_apps"}),
        json!({"op":"list_installed"}),
        json!({"op":"auth_get"}),
        json!({"op":"trust"}),
        json!({"op":"set_trust","kind":"read-only","open":true}),
        json!({"op":"host_cron","act":"approve","job":"j1","rev":"r1"}),
    ] {
        let (r, ..) = ask(blocked.clone()).await;
        assert!(r["error"].as_str().unwrap_or("").contains("password required"), "{blocked}: {r}");
    }
    // Shares, forwards and Host/terminal collaboration channels are open to key-verified guests in Phase 0:
    let (r, ..) = ask(json!({"op":"list_shares"})).await;
    let mut ports: Vec<u64> = r["shares"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|s| s["port"].as_u64().unwrap()).collect();
    ports.sort();
    let mut want = vec![center as u64, other as u64];
    want.sort();
    assert_eq!(ports, want, "{r}");
    for port in [center, other] {
        let (r, mut pipe, _conn) = ask(json!({"op":"forward","port":port})).await;
        assert_eq!(r["ok"], true, "{r}");
        pipe.write_all(b"hi").await.unwrap();
        pipe.shutdown().await.unwrap();
        let mut back = Vec::new();
        tokio::time::timeout(WAIT, pipe.read_to_end(&mut back)).await.unwrap().unwrap();
        assert_eq!(back, b"hi");
    }
    trust(a.home.path(), &b.fp, "guest").await;
    assert!(paired_fps(a.home.path()).is_empty(), "a guest is not paired");
    assert!(!events(a.home.path(), "guest_refused").is_empty());
}
