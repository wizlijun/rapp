//! Temporary port leases, the sharing side: `share` with `lease`, `unshare` with `lease`, and what `list_shares` / `shares` say about them.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn fp_hex(b: u8) -> String {
    rapp_wire::Fp([b; 32]).to_string()
}

fn file_bytes(home: &Path) -> Vec<u8> {
    std::fs::read(home.join("shares.json")).unwrap()
}

fn saved_port(home: &Path, port: u16) -> Value {
    let all: Value = serde_json::from_slice(&file_bytes(home)).unwrap();
    all.as_array().unwrap().iter().find(|s| s["port"] == port).cloned().unwrap_or(Value::Null)
}

/// `ask`, keeping only the reply.
async fn say(a: &TestService, key: &rapp_wire::Key, b: &Visitor, request: Value) -> Value {
    ask(a, key, b, request).await.0
}

fn lease_req(port: u16, lease: Value) -> Value {
    json!({"op":"share","ports":[port],"proto":"http","lease":lease})
}

/// Writes `what` on the stream and reads it back.
async fn echoes(s: &mut rapp_conn::Pipe, what: &[u8]) {
    s.write_all(what).await.unwrap();
    let mut got = vec![0u8; what.len()];
    tokio::time::timeout(WAIT, s.read_exact(&mut got)).await.expect("echo in time").unwrap();
    assert_eq!(got, what);
}

#[tokio::test]
async fn a_lease_shares_with_the_caller_only() {
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    let mut req = lease_req(5301, json!({"term":"term:pty:a"}));
    // Whom a lease is for is the connection's device, whatever `allow` says.
    req["allow"] = json!([fp_hex(9)]);
    let r = say(&a, &key, &b, req).await;
    assert_eq!(r["ok"], true, "{r}");
    let item = &r["shared"][0];
    assert_eq!((&item["port"], &item["lease"]), (&json!(5301), &json!({"term":"term:pty:a"})), "{r}");
    assert_eq!((&item["proto"], &item["proto_auto"]), (&json!("http"), &json!(false)), "{r}");
    let saved = saved_port(a.home.path(), 5301);
    assert_eq!(saved["allow"], json!([b.id.fp.to_string()]), "{saved}");
    assert_eq!(saved["lease"], json!({"term":"term:pty:a"}), "{saved}");

    let r = say(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r["lease"], true, "{r}");
    let listed = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == 5301).cloned().unwrap_or_else(|| panic!("{r}"));
    assert_eq!(listed["lease"], true, "{r}");

    let l = wait_log(a.home.path(), "share", |v| v["port"] == 5301).await;
    assert_eq!(l["lease"], true, "{l}");
    let all = serde_json::to_string(&log_events(a.home.path())).unwrap();
    assert!(!all.contains("term:pty:a"), "{all}");

    // A lease without a terminal: `shares` marks it too.
    let r = say(&a, &key, &b, lease_req(5302, json!({}))).await;
    assert_eq!(r["shared"][0]["lease"], json!({}), "{r}");
    let r = say(&a, &key, &b, json!({"op":"shares"})).await;
    let row = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == 5302).cloned().unwrap_or_else(|| panic!("{r}"));
    assert_eq!(row["lease"], true, "{r}");
}

// A lease whose terminal is not running here (a test home runs none) ends on the next `shares` read.
#[cfg(unix)]
#[tokio::test]
async fn a_lease_ends_with_its_terminal() {
    let (a, key) = start_sharing(|home| std::fs::create_dir_all(home.join("term")).unwrap()).await;
    let b = visitor();
    let r = say(&a, &key, &b, lease_req(5311, json!({"term":"term:pty:gone"}))).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_port(a.home.path(), 5311)["port"], 5311);
    let r = say(&a, &key, &b, json!({"op":"shares"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["shares"].as_array().unwrap().iter().all(|s| s["port"] != 5311), "{r}");
    assert_eq!(saved_port(a.home.path(), 5311), Value::Null);
    let l = wait_log(a.home.path(), "lease_end", |v| v["port"] == 5311).await;
    assert_eq!(l["why"], "ended", "{l}");
}

#[tokio::test]
async fn ordinary_shares_say_no_lease() {
    let (a, key) = sharing(json!([{"port": 5310}])).await;
    let b = visitor();
    let r = say(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[{"port":5310,"proto":"http"}]}));
    let r = say(&a, &key, &b, json!({"op":"shares"})).await;
    assert_eq!(r["shares"][0].get("lease"), None, "{r}");
}

#[tokio::test]
async fn a_second_visitor_joins_without_cutting_the_first() {
    let (port, _echo) = echo().await;
    let (a, key) = start_sharing(|_| {}).await;
    let (b, c) = (visitor(), visitor());
    let r = say(&a, &key, &b, lease_req(port, json!({"term":"term:pty:a"}))).await;
    assert_eq!(r["ok"], true, "{r}");
    let (r, mut s, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":true}));
    echoes(&mut s, b"hello").await;
    let r = say(&a, &key, &c, lease_req(port, json!({"term":"term:pty:z"}))).await;
    assert_eq!(r["ok"], true, "{r}");
    // the lease is the first one's: joining does not change it
    assert_eq!(r["shared"][0]["lease"], json!({"term":"term:pty:a"}), "{r}");
    assert_eq!(saved_port(a.home.path(), port)["allow"], json!([b.id.fp.to_string(), c.id.fp.to_string()]));
    echoes(&mut s, b"again").await;
}

#[tokio::test]
async fn an_open_share_is_used_as_is() {
    let (a, key) = sharing(json!([{"port": 5303}])).await;
    let before = file_bytes(a.home.path());
    let r = say(&a, &key, &visitor(), lease_req(5303, json!({"term":"term:pty:a"}))).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["shared"][0]["lease"], false, "{r}");
    assert_eq!(file_bytes(a.home.path()), before);
}

#[tokio::test]
async fn an_ordinary_share_for_the_caller_is_used_as_is() {
    let b = visitor();
    let (a, key) = sharing(json!([{"port": 5309, "allow": [b.id.fp.to_string()]}])).await;
    let before = file_bytes(a.home.path());
    let r = say(&a, &key, &b, lease_req(5309, json!({}))).await;
    assert_eq!(r["shared"][0]["lease"], false, "{r}");
    assert_eq!(file_bytes(a.home.path()), before);
}

#[tokio::test]
async fn an_ordinary_share_for_others_is_left_alone() {
    let (a, key) = sharing(json!([{"port": 5304, "allow": [fp_hex(7)]}])).await;
    let before = file_bytes(a.home.path());
    let r = say(&a, &key, &visitor(), lease_req(5304, json!({"term":"term:pty:a"}))).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));
    assert_eq!(file_bytes(a.home.path()), before);
}

#[tokio::test]
async fn bad_leases() {
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    let bad = json!({"ok":false,"error":"bad lease"});
    assert_eq!(say(&a, &key, &b, lease_req(5305, json!(5))).await, bad);
    assert_eq!(say(&a, &key, &b, lease_req(5305, json!({"term":5}))).await, bad);
    assert_eq!(say(&a, &key, &b, lease_req(5305, json!({"term":"a".repeat(201)}))).await, bad);
    let two = json!({"op":"share","ports":[5305,5306],"proto":"http","lease":{}});
    assert_eq!(say(&a, &key, &b, two).await, json!({"ok":false,"error":"bad port"}));
    // the longest term is fine
    let r = say(&a, &key, &b, lease_req(5305, json!({"term":"a".repeat(200)}))).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_port(a.home.path(), 5306), Value::Null);
}

#[tokio::test]
async fn unlease_takes_only_the_caller_off_a_temp_share() {
    let (a, key) = sharing(json!([{"port": 5308}])).await;
    let (b, c) = (visitor(), visitor());
    for v in [&b, &c] {
        let r = say(&a, &key, v, lease_req(5307, json!({}))).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let unlease = json!({"op":"unshare","port":5307,"lease":true});
    assert_eq!(say(&a, &key, &b, unlease.clone()).await, json!({"ok":true,"was":true}));
    assert_eq!(saved_port(a.home.path(), 5307)["allow"], json!([c.id.fp.to_string()]));
    assert_eq!(say(&a, &key, &b, unlease.clone()).await, json!({"ok":true,"was":false}));
    assert_eq!(say(&a, &key, &c, unlease).await, json!({"ok":true,"was":true}));
    assert_eq!(saved_port(a.home.path(), 5307), Value::Null);
    // an ordinary share is not a lease to give back
    let r = say(&a, &key, &b, json!({"op":"unshare","port":5308,"lease":true})).await;
    assert_eq!(r, json!({"ok":true,"was":false}));
    assert_eq!(saved_port(a.home.path(), 5308)["port"], 5308);
}

#[tokio::test]
async fn unlease_cuts_only_the_callers_forward() {
    let (port, _echo) = echo().await;
    let (a, key) = start_sharing(|_| {}).await;
    let (b, c) = (visitor(), visitor());
    for v in [&b, &c] {
        let r = say(&a, &key, v, lease_req(port, json!({}))).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let (_, mut sb, _cb) = forward(&a, &key, &b, port).await;
    let (_, mut sc, _cc) = forward(&a, &key, &c, port).await;
    echoes(&mut sb, b"b").await;
    echoes(&mut sc, b"c").await;
    let r = say(&a, &key, &b, json!({"op":"unshare","port":port,"lease":true})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    let mut buf = [0u8; 8];
    let n = tokio::time::timeout(Duration::from_secs(2), sb.read(&mut buf)).await.expect("ends within 2 s");
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
    echoes(&mut sc, b"still").await;
}

// ---- the visiting side: B leases a port of A through its own IPC ----
// Lease ports 5331-5335: nothing else of the tests uses them, and nothing is to listen on them.

fn connects(port: u16) -> bool {
    std::net::TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(200)).is_ok()
}

async fn until(what: &str, pred: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !pred() {
        assert!(tokio::time::Instant::now() < deadline, "never: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// B's `maps.json`; empty when there is none.
fn b_maps(b: &TestService) -> Vec<Value> {
    let read = std::fs::read(b.home.path().join("maps.json")).ok();
    read.map(|bytes| serde_json::from_slice(&bytes).unwrap()).unwrap_or_default()
}

/// The row of `port` in a list of shares.
fn row_of(shares: &Value, port: u16) -> Value {
    shares.as_array().into_iter().flatten().find(|s| s["port"] == port).cloned().unwrap_or_else(|| panic!("no {port}: {shares}"))
}

fn lease_cmd(to: &str, port: u16) -> Value {
    json!({"cmd":"lease","to":to,"port":port,"proto":"http","term":"term:pty:a"})
}

#[tokio::test]
async fn b_leases_on_the_same_number() {
    let port = 5331;
    assert!(!connects(port), "something listens on {port}");
    let (a, b, me, _) = a_and_b_key().await;
    let r = b_ipc(&b, lease_cmd(&a.id, port)).await;
    assert_eq!(r, json!({"ok":true,"port":port,"local":port,"temp":true}));
    assert_eq!(saved_port(a.home.path(), port)["allow"], json!([me]));
    assert!(connects(port));
    assert!(b_maps(&b).iter().all(|m| m["port"] != port && m["local"] != port), "{:?}", b_maps(&b));
    for r in [b_ipc(&b, json!({"cmd":"hosts"})).await["hosts"][0]["shares"].clone(), b_ipc(&b, json!({"cmd":"shares","to":a.id})).await["shares"].clone()] {
        let row = row_of(&r, port);
        assert_eq!((&row["local"], &row["lease"]), (&json!(port), &json!(true)), "{row}");
        assert_eq!(row.get("wanted"), None, "{row}");
    }
    // The refreshes left the map where it was.
    assert!(connects(port));
}

#[tokio::test]
async fn a_taken_number_falls_back_to_the_range() {
    let (port, _echo) = echo().await;
    let (a, b, _, _) = a_and_b_key().await;
    let r = b_ipc(&b, json!({"cmd":"lease","to":a.id,"port":port,"proto":"http"})).await;
    assert_eq!((&r["ok"], &r["port"], &r["temp"]), (&json!(true), &json!(port), &json!(true)), "{r}");
    let local = r["local"].as_u64().unwrap_or_else(|| panic!("{r}"));
    assert!((29400..29410).contains(&local), "{r}");
    // The echo has the sharer's port here too (one machine): the lease yielded, and the log says to what.
    let l = wait_log(b.home.path(), "map_yielded", |v| v["port"] == port).await;
    assert_eq!((&l["wanted"], &l["local"], &l["lease"], &l["by"], &l["at"]), (&json!(port), &json!(local), &json!(true), &json!("program"), &json!("lease")), "{l}");
    let mut c = tokio::net::TcpStream::connect(("127.0.0.1", local as u16)).await.unwrap();
    c.write_all(b"hi").await.unwrap();
    c.shutdown().await.unwrap();
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, c.read_to_end(&mut got)).await.expect("echo in time").unwrap();
    assert_eq!(got, b"hi");
}

#[tokio::test]
async fn a_port_already_offered_is_used_without_sharing() {
    let port = 5332;
    let (a, b, _, _) = a_and_b_key().await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let before = file_bytes(a.home.path());
    let r = b_ipc(&b, lease_cmd(&a.id, port)).await;
    assert_eq!((&r["ok"], &r["port"], &r["temp"]), (&json!(true), &json!(port), &json!(false)), "{r}");
    assert!(r["local"].is_u64(), "{r}");
    assert_eq!(file_bytes(a.home.path()), before);
}

#[tokio::test]
async fn b_unleases() {
    let port = 5333;
    assert!(!connects(port), "something listens on {port}");
    let (a, b, _, _) = a_and_b_key().await;
    let r = b_ipc(&b, lease_cmd(&a.id, port)).await;
    assert_eq!(r, json!({"ok":true,"port":port,"local":port,"temp":true}));
    let l = wait_log(b.home.path(), "lease_mapped", |v| v["port"] == port).await;
    assert_eq!((&l["id"], &l["local"], &l["at"]), (&json!(a.id), &json!(port), &json!("lease")), "{l}");
    let r = b_ipc(&b, json!({"cmd":"unlease","to":a.id,"port":port})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    let l = wait_log(b.home.path(), "lease_map_gone", |v| v["port"] == port).await;
    assert_eq!((&l["local"], &l["at"]), (&json!(port), &json!("unlease")), "{l}");
    assert_eq!(saved_port(a.home.path(), port), Value::Null);
    until("the lease map is closed", || !connects(port)).await;
    let r = b_ipc(&b, json!({"cmd":"unlease","to":a.id,"port":port})).await;
    assert_eq!(r, json!({"ok":true,"was":false}));
}

/// Without a lease map here nothing is sent: an older sharer would take it for a plain `unshare`.
/// The device cannot be reached, and the answer is still `was` false, at once.
#[tokio::test]
async fn unlease_without_a_lease_sends_nothing() {
    let (b, _) = start_sharing(|_| {}).await;
    let r = b_ipc(&b, json!({"cmd":"unlease","to":"123456789","port":5335})).await;
    assert_eq!(r, json!({"ok":true,"was":false}));
}

#[tokio::test]
async fn lease_to_this_device_is_a_no_op() {
    let (b, _) = start_sharing(|_| {}).await;
    let r = b_ipc(&b, lease_cmd(&b.id, 5334)).await;
    assert_eq!(r, json!({"ok":true,"port":5334,"local":5334,"temp":false}));
    assert!(!b.home.path().join("shares.json").exists());
    let r = b_ipc(&b, json!({"cmd":"lease","to":b.id,"port":5334,"proto":"ssh"})).await;
    assert_eq!(r, json!({"ok":false,"error":"bad proto"}));
}

#[tokio::test]
async fn bad_lease_commands() {
    let (b, _) = start_sharing(|_| {}).await;
    let cases = [
        (json!({"cmd":"lease","to":"123456789","port":0,"proto":"http"}), "bad port"),
        (json!({"cmd":"lease","to":"123456789","port":5335}), "bad proto"),
        (json!({"cmd":"lease","to":"gpu1","port":5335,"proto":"https"}), "unknown name"),
        (json!({"cmd":"lease","port":5335,"proto":"https"}), "unknown name"),
        (json!({"cmd":"unlease","to":"gpu1","port":5335}), "unknown name"),
        (json!({"cmd":"unlease","to":"123456789","port":"x"}), "bad port"),
        // Not in hosts.json and no relay: it cannot be reached.
        (json!({"cmd":"lease","to":"123456789","port":5335,"proto":"https"}), "offline"),
    ];
    for (cmd, error) in cases {
        assert_eq!(b_ipc(&b, cmd.clone()).await, json!({"ok":false,"error":error}), "{cmd}");
    }
}
