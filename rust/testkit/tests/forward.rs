//! Port sharing, the sharing side: `forward` and `list_shares` over `rapp/2` (port-sharing plan 1a, Task 4).

mod common;
use common::sharing::*;
use common::*;

use quinn::Endpoint;
use rapp_conn::Pipe;
use rapp_net::line::read_json;
use rapp_net::quic::ALPN_PEER;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// A port nothing listens on.
async fn dead_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    l.local_addr().unwrap().port()
}

#[tokio::test]
async fn forward_reaches_the_shared_port_and_echoes() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (r, mut s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    s.write_all(b"hello").await.unwrap();
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, s.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello");
}

#[tokio::test]
async fn a_port_that_is_not_shared_is_refused() {
    let (a, key) = start_sharing(|_| {}).await;
    let port = dead_port().await;
    let (r, _, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":false,"error":"not shared"}));
    let l = wait_log(a.home.path(), "forward_refused", |v| v["port"] == port).await;
    assert_eq!(l["reason"], "not shared");
}

#[tokio::test]
async fn a_share_for_someone_else_is_not_allowed_and_not_listed() {
    let (port, _echo) = echo().await;
    let other = rapp_wire::Fp([7; 32]).to_string();
    assert_eq!(other.len(), 64);
    let (a, key) = sharing(json!([{"port": port, "allow": [other]}, {"port": 9}])).await;
    let b = visitor();
    let (r, _, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[{"port":9,"proto":"http"}]}));
}

#[tokio::test]
async fn list_shares_shows_the_note_and_what_is_allowed_to_this_device() {
    let b = visitor();
    let shares = json!([
        {"port": 11434, "note": "模型"},
        {"port": 8000, "allow": [b.id.fp.to_string()], "raw": true},
        {"port": 22, "allow": [rapp_wire::Fp([7; 32]).to_string()]},
    ]);
    let (a, key) = sharing(shares).await;
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[{"port":8000,"proto":"http"},{"port":11434,"note":"模型","proto":"http"}]}));
}

#[tokio::test]
async fn nothing_listening_is_refused() {
    let port = dead_port().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (r, _, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":false,"error":"refused"}));
    let l = wait_log(a.home.path(), "forward_refused", |v| v["port"] == port).await;
    assert_eq!(l["reason"], "refused");
}

#[tokio::test]
async fn a_password_connection_cannot_forward_or_list() {
    let (port, _echo) = echo().await;
    let (a, _key) = sharing_ports(&[port]).await;
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), ALPN_PEER).await;
    let r = req(&conn, json!({"op":"auth","password":PASSWORD,"name":"old-b"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"forward","port":port})).await, json!({"ok":false,"error":"not supported"}));
    assert_eq!(req(&conn, json!({"op":"list_shares"})).await, json!({"ok":false,"error":"not supported"}));
}

#[tokio::test]
async fn the_local_fallback_is_ipv6_loopback() {
    let Ok(l) = TcpListener::bind("[::1]:0").await else {
        eprintln!("no IPv6 loopback here: skipped");
        return;
    };
    let (port, _echo) = echo_on(l);
    let (a, key) = sharing_ports(&[port]).await;
    let (r, mut s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    s.write_all(b"via ::1").await.unwrap();
    s.shutdown().await.unwrap();
    assert_eq!(read_all(&mut s, WAIT).await, b"via ::1");
}

#[tokio::test]
async fn half_close_is_kept() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (r, s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    let (mut rd, mut wr) = tokio::io::split(s);
    let sent: Vec<u8> = (0..1 << 20).map(|i| (i % 251) as u8).collect();
    let data = sent.clone();
    let writer = tokio::spawn(async move {
        wr.write_all(&data).await.unwrap();
        wr.shutdown().await.unwrap();
        wr
    });
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, rd.read_to_end(&mut got)).await.expect("echo ends in time").unwrap();
    writer.await.unwrap();
    assert_eq!(got.len(), 1 << 20);
    assert!(got == sent, "the echo differs from what was sent");
}

#[tokio::test]
async fn local_service_that_closes_at_once() {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let _closer = tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            drop(c);
        }
    });
    let (a, key) = sharing_ports(&[port]).await;
    let (r, mut s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    let mut b = [0u8; 16];
    let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut b)).await.expect("ends within 2 s").unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn a_reader_that_stalls_does_not_grow_memory() {
    const TOTAL: usize = 64 << 20;
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let _firehose = tokio::spawn(async move {
        let (mut c, _) = l.accept().await.unwrap();
        let chunk = vec![0x5au8; 1 << 20];
        for _ in 0..TOTAL / chunk.len() {
            c.write_all(&chunk).await.unwrap();
        }
        c.shutdown().await.unwrap();
    });
    let (a, key) = sharing_ports(&[port]).await;
    let (r, mut s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut n = 0usize;
    let mut buf = vec![0u8; 1 << 16];
    tokio::time::timeout(Duration::from_secs(120), async {
        loop {
            match s.read(&mut buf).await.unwrap() {
                0 => break,
                k => {
                    assert!(buf[..k].iter().all(|&b| b == 0x5a));
                    n += k;
                }
            }
        }
    })
    .await
    .expect("all of it arrives in time");
    assert_eq!(n, TOTAL);
}

#[tokio::test]
async fn a_finished_forward_is_recorded() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let b = visitor();
    let (r, mut s, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":true}));
    // The access is on record while the stream is still open.
    let open = wait_log(a.home.path(), "forward_open", |v| v["port"] == port).await;
    assert_eq!((&open["fp"], &open["path"]), (&json!(b.id.fp.to_string()), &json!("lan")), "{open}");
    assert!(log_events(a.home.path()).iter().all(|v| v["ev"] != "forward"));
    s.write_all(b"hello").await.unwrap();
    s.shutdown().await.unwrap();
    assert_eq!(read_all(&mut s, WAIT).await, b"hello");
    drop(s);
    let l = wait_log(a.home.path(), "forward", |v| v["port"] == port).await;
    assert_eq!((&l["bytes_in"], &l["bytes_out"]), (&json!(5), &json!(5)), "{l}");
    assert_eq!(l["fp"], b.id.fp.to_string());
}

#[tokio::test]
async fn an_unreadable_shares_file_starts_empty_and_says_so() {
    let (a, key) = start_sharing(|home| std::fs::write(home.join("shares.json"), b"{not json").unwrap()).await;
    let (r, _, _conn) = forward(&a, &key, &visitor(), 9).await;
    assert_eq!(r, json!({"ok":false,"error":"not shared"}));
    wait_log(a.home.path(), "shares_unreadable", |_| true).await;
    assert_eq!(std::fs::read(a.home.path().join("shares.json")).unwrap(), b"{not json");
}

// ---- Outbound: one request to another device, LAN first, then the relay (Task 5) ----

use rapp_conn::dial::{NotReached, Outbound, Target, Via};
use rapp_net::msg::Op;
use std::sync::Arc;

/// An `Outbound` that dials as the device whose identity is kept in `home`.
fn outbound(home: &Path) -> Outbound {
    let identity = Arc::new(rapp_wire::Identity::load_or_create(home, "device").unwrap());
    Outbound::new(b_endpoint(), identity, "test-b".into())
}

/// The fingerprint a service shows, as `status` reports it.
async fn fp_of(a: &TestService) -> String {
    ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].as_str().unwrap().to_string()
}

/// The `NotReached` text of `e`, if it is one.
fn not_reached(e: &anyhow::Error) -> Option<&'static str> {
    e.downcast_ref::<NotReached>().map(|n| n.0)
}

#[tokio::test]
async fn outbound_reaches_a_device_on_the_lan_address() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let b = tempfile::tempdir().unwrap();
    login(&a, b.path()).await;
    let out = outbound(b.path());
    let lan = [a_addr(&a.svc).to_string()];
    let to = Target { id: &a.id, lan: &lan, known: None };
    let sent = out.request(&Via { relay: None, key: &rig.key }, &to, &Op::Ping).await.unwrap();
    assert_eq!(sent.reply["ok"], true, "{}", sent.reply);
    // 127.0.0.1 is a private address by the hub's `direct_path` rule.
    assert_eq!(sent.path, "lan");
    assert_eq!(sent.fp.to_string(), fp_of(&a).await);
    out.close();
}

#[tokio::test]
async fn outbound_goes_through_the_relay_when_there_is_no_address() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let b = tempfile::tempdir().unwrap();
    login(&a, b.path()).await;
    let out = outbound(b.path());
    let before = rig.streams();
    let to = Target { id: &a.id, lan: &[], known: None };
    let sent = out.request(&Via { relay: Some(&rig.addr), key: &rig.key }, &to, &Op::Ping).await.unwrap();
    assert_eq!(sent.reply["ok"], true, "{}", sent.reply);
    assert_eq!(sent.path, "relay");
    assert_eq!(sent.fp.to_string(), fp_of(&a).await);
    // The relay writes a stream down when it ends; the request went on a channel, which ends
    // when it is closed.
    drop(sent);
    out.close();
    let deadline = tokio::time::Instant::now() + WAIT;
    while rig.streams() == before {
        assert!(tokio::time::Instant::now() < deadline, "nothing went through the relay");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(rig.streams(), before + 1);
}

#[tokio::test]
async fn a_second_request_reuses_the_direct_connection() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let b = tempfile::tempdir().unwrap();
    let b_fp = rapp_wire::Identity::load_or_create(b.path(), "device").unwrap().fp.to_string();
    login(&a, b.path()).await;
    let out = outbound(b.path());
    let lan = [a_addr(&a.svc).to_string()];
    let to = Target { id: &a.id, lan: &lan, known: None };
    let via = Via { relay: None, key: &rig.key };
    for _ in 0..2 {
        let sent = out.request(&via, &to, &Op::Ping).await.unwrap();
        assert_eq!((&sent.reply["ok"], sent.path), (&json!(true), "lan"), "{}", sent.reply);
    }
    wait_log(a.home.path(), "trust", |v| v["fp"] == b_fp).await;
    // The login made the first line; the two requests made one more between them.
    wait_log(a.home.path(), "trust", |v| v["fp"] == b_fp && v["result"] == "known").await;
    let trusts = log_events(a.home.path()).into_iter().filter(|v| v["ev"] == "trust" && v["fp"] == b_fp && v["result"] == "known").count();
    assert_eq!(trusts, 1, "{:?}", log_events(a.home.path()));
    out.close();
}

#[tokio::test]
async fn an_id_the_relay_does_not_know_and_one_that_is_offline() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let b = tempfile::tempdir().unwrap();
    login(&a, b.path()).await;
    let out = outbound(b.path());
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    let e = out.request(&via, &Target { id: "999999999", lan: &[], known: None }, &Op::Ping).await.err().unwrap();
    assert_eq!(not_reached(&e), Some("unknown id"), "{e:#}");
    assert_eq!(e.to_string(), "unknown id");
    let to = Target { id: &a.id, lan: &[], known: None };
    assert_eq!(out.request(&via, &to, &Op::Ping).await.unwrap().reply["ok"], true);
    a.svc.stop();
    // The relay learns A is gone a moment after.
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = out.request(&via, &to, &Op::Ping).await;
        if let Err(e) = &r {
            if not_reached(e) == Some("offline") {
                assert_eq!(e.to_string(), "offline");
                break;
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "{:?}", r.map(|s| s.reply));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    out.close();
}

#[tokio::test]
async fn a_device_with_another_key_is_not_trusted() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let b = tempfile::tempdir().unwrap();
    let out = outbound(b.path());
    let other = rapp_wire::Key::new_local();
    // An address that does not answer, tried at the same time, does not hide the refusal.
    let (_socks, silent) = silent_addrs(1);
    let lan = [silent[0].clone(), a_addr(&a.svc).to_string()];
    let to = Target { id: &a.id, lan: &lan, known: None };
    let r = out.request(&Via { relay: None, key: &other }, &to, &Op::Ping).await;
    let e = r.err().expect("an error, not a reply");
    assert_eq!(not_reached(&e), None, "{e:#}");
    assert_eq!(e.to_string(), "not trusted");
    wait_log(a.home.path(), "trust", |v| v["result"] == "refused").await;
    out.close();
}

/// A `rapp/2` device on `127.0.0.1` that says it is `id` and trusts `key`: it welcomes the hello
/// and answers its `ping`, then closes the connection when the next stream comes. Its address.
fn fails_after_hello(id: String, key: rapp_wire::Key) -> (std::net::SocketAddr, quinn::Endpoint, tempfile::TempDir) {
    let home = tempfile::tempdir().unwrap();
    let me = rapp_wire::Identity::generate().unwrap();
    let cfg = rapp_wire::tls::device_server_config(&me, &[rapp_wire::tls::ALPN_DEVICE]).unwrap();
    let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
    let (addr, server, paired) = (ep.local_addr().unwrap(), ep.clone(), rapp_conn::Paired::broken(home.path()));
    tokio::spawn(async move {
        while let Some(incoming) = server.accept().await {
            let Ok(conn) = incoming.await else { continue };
            let Ok(pair) = conn.accept_bi().await else { continue };
            let mut pipe: Pipe = Box::new(rapp_net::quic::bi(pair));
            let facts = rapp_conn::quic_facts(&conn, &me.fp, rapp_conn::Role::Server).unwrap();
            let hello = rapp_conn::Me { id: &id, name: "fake-a", key: Some(&key) };
            rapp_conn::hello_server(&mut pipe, &facts, &hello, &paired, &rapp_conn::Door { password: "", tries: &rapp_conn::Tries::new(), wrong_delay: std::time::Duration::ZERO, generation: 0 }).await.unwrap();
            assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "ping");
            rapp_net::line::write_json(&mut pipe, &json!({"ok": true})).await.unwrap();
            pipe.shutdown().await.unwrap();
            let _ = conn.accept_bi().await;
            conn.close(0u32.into(), b"fake");
        }
    });
    (addr, ep, home)
}

#[tokio::test]
async fn a_lan_link_whose_request_fails_gives_way_to_the_relay() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let key = rapp_wire::Key { relay: rig.key.relay, root: rig.key.root };
    let (fake, _ep, _home) = fails_after_hello(a.id.clone(), key);
    let b = tempfile::tempdir().unwrap();
    login(&a, b.path()).await;
    let out = outbound(b.path());
    let lan = [fake.to_string()];
    let to = Target { id: &a.id, lan: &lan, known: None };
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    let sent = out.request(&via, &to, &Op::Ping).await.unwrap();
    assert_eq!((&sent.reply["ok"], sent.path), (&json!(true), "relay"), "{}", sent.reply);
    assert_eq!(sent.fp.to_string(), fp_of(&a).await);
    out.close();
}

/// `n` addresses on `127.0.0.1` that take packets and never answer, as a LAN address does once
/// its device has left. The sockets must be kept for the addresses to stay silent.
fn silent_addrs(n: usize) -> (Vec<std::net::UdpSocket>, Vec<String>) {
    let socks: Vec<_> = (0..n).map(|_| std::net::UdpSocket::bind("127.0.0.1:0").unwrap()).collect();
    let addrs = socks.iter().map(|s| s.local_addr().unwrap().to_string()).collect();
    (socks, addrs)
}

#[tokio::test]
async fn silent_lan_addresses_cost_one_wait_and_the_relay_still_answers() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let (_socks, lan) = silent_addrs(3);

    let dir = tempfile::tempdir().unwrap();
    login(&a, dir.path()).await;
    let out = outbound(dir.path());
    let to = Target { id: &a.id, lan: &lan, known: None };
    let began = std::time::Instant::now();
    let sent = out.request(&Via { relay: Some(&rig.addr), key: &rig.key }, &to, &Op::Ping).await.unwrap();
    let took = began.elapsed();
    assert_eq!((&sent.reply["ok"], sent.path), (&json!(true), "relay"), "{}", sent.reply);
    // The three were waited for (they are silent, not refusing), all at the same time.
    assert!(took >= Duration::from_millis(900), "the LAN addresses were not tried: {took:?}");
    assert!(took < Duration::from_millis(2500), "took {took:?}");
    out.close();

    // The same through a service: its `hosts` lists what A offers, not `offline`.
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let hosts = json!([{"id": a.id, "name": "a", "lan": lan}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let r = without_local(ipc_once(&b.svc, b.home.path(), json!({"cmd":"hosts"})).await);
    assert_eq!(r, json!({"ok":true,"hosts":[{"id": a.id, "name": "a", "shares": [{"port": port, "proto": "tcp", "proto_auto": true, "web": false}]}]}));
}

#[tokio::test]
async fn relayed_requests_in_a_row_ask_the_relay_where_the_device_is_once() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let dir = tempfile::tempdir().unwrap();
    login(&a, dir.path()).await;
    let out = outbound(dir.path());
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    // One LAN address that is dead: the first request waits for it, the next ones do not try it again.
    let (_socks, lan) = silent_addrs(1);
    let to = Target { id: &a.id, lan: &lan, known: None };
    let before = relay_connects(&rig, "ok");
    for i in 0..5 {
        let began = std::time::Instant::now();
        let sent = out.request(&via, &to, &Op::Ping).await.unwrap();
        let took = began.elapsed();
        assert_eq!((&sent.reply["ok"], sent.path), (&json!(true), "relay"), "{}", sent.reply);
        if i == 0 {
            assert!(took >= Duration::from_millis(900), "the LAN address was not tried: {took:?}");
        } else {
            assert!(took < Duration::from_millis(900), "request {i} tried the dead LAN address again: {took:?}");
        }
    }
    assert_eq!(relay_connects(&rig, "ok") - before, 1, "one `connect` for five relayed requests");

    // A relayed request that fails forgets what the relay said: the next one asks again.
    a.svc.stop();
    let deadline = tokio::time::Instant::now() + WAIT;
    while relay_connects(&rig, "offline") == 0 {
        let r = out.request(&via, &to, &Op::Ping).await;
        assert!(tokio::time::Instant::now() < deadline, "the relay was not asked again: {:?}", r.map(|s| s.reply));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(relay_connects(&rig, "ok") - before, 1);
    out.close();
}

// ---- the local IPC: shares, share, unshare (Task 7) ----

const SENSITIVE_WARN: &str = "分享这个端口，等于把这台机器能到的网络也交出去";

async fn ipc(a: &TestService) -> Ipc {
    Ipc::open(&a.svc, a.home.path()).await
}

/// The ports in a `shares` reply.
fn ports_of(r: &Value) -> Vec<u64> {
    r["shares"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|s| s["port"].as_u64().unwrap()).collect()
}

/// The ports in `home/shares.json`.
fn saved_ports(home: &Path) -> Vec<u64> {
    let Ok(b) = std::fs::read(home.join("shares.json")) else { return vec![] };
    let v: Value = serde_json::from_slice(&b).unwrap();
    v.as_array().unwrap().iter().map(|s| s["port"].as_u64().unwrap()).collect()
}

#[tokio::test]
async fn share_then_shares_then_unshare() {
    let (port, _echo) = echo().await;
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    let r = c.call(json!({"cmd":"share","ports":[port]})).await;
    assert_eq!(r["ok"], true, "{r}");
    // The default range has no number to give: no address.
    assert_eq!(r["shared"], json!([{"port": port, "proto": "tcp", "proto_auto": true, "addr": ""}]), "{r}");
    assert!(r["shared"][0].get("warn").is_none(), "{r}");
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!((&r["ok"], &r["id"]), (&json!(true), &json!(a.id)), "{r}");
    assert!(r["relay"].is_string(), "{r}");
    assert_eq!(ports_of(&r), [port as u64]);
    // This device reaches its own share on its number; the default range gives none.
    assert_eq!((&r["shares"][0]["listening"], &r["shares"][0]["addr"], &r["shares"][0]["local"]), (&json!(true), &json!(""), &Value::Null), "{r}");
    assert_eq!(r["shares"][0]["allow"], json!([]), "{r}");
    assert_eq!(saved_ports(a.home.path()), [port as u64]);
    assert_eq!(c.call(json!({"cmd":"unshare","port":port})).await, json!({"ok":true,"was":true}));
    assert_eq!(c.call(json!({"cmd":"unshare","port":port})).await, json!({"ok":true,"was":false}));
    assert!(saved_ports(a.home.path()).is_empty());
    assert!(ports_of(&c.call(json!({"cmd":"shares"})).await).is_empty());
    let l = wait_log(a.home.path(), "share", |v| v["port"] == port).await;
    assert_eq!(l["allow"], 0, "{l}");
    wait_log(a.home.path(), "unshare", |v| v["port"] == port).await;
}

#[tokio::test]
async fn shares_says_when_nothing_listens_and_keeps_the_note() {
    let port = dead_port().await;
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    assert_eq!(c.call(json!({"cmd":"share","ports":[port],"note":"模型"})).await["ok"], true);
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!((&r["shares"][0]["listening"], &r["shares"][0]["note"]), (&json!(false), &json!("模型")), "{r}");
}

// The probe looks where a forward would connect: `[::1]` when `127.0.0.1` does not accept.
#[tokio::test]
async fn shares_sees_a_service_that_listens_on_ipv6_loopback_only() {
    let Ok(l) = TcpListener::bind("[::1]:0").await else {
        eprintln!("no IPv6 loopback here: skipped");
        return;
    };
    let (port, _echo) = echo_on(l);
    let (a, _key) = sharing_ports(&[port]).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"shares"})).await;
    assert_eq!((&r["shares"][0]["port"], &r["shares"][0]["listening"]), (&json!(port), &json!(true)), "{r}");
}

#[tokio::test]
async fn sharing_a_sensitive_port_warns_and_still_shares() {
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    let r = c.call(json!({"cmd":"share","ports":[8000, 22]})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["shared"][0].get("warn").is_none(), "{r}");
    assert_eq!(r["shared"][1]["port"], 22, "{r}");
    assert_eq!(r["shared"][1]["warn"], SENSITIVE_WARN, "{r}");
    assert_eq!(ports_of(&c.call(json!({"cmd":"shares"})).await), [22, 8000]);
}

#[tokio::test]
async fn bad_ports_are_refused_before_anything_is_saved() {
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    let bad = json!({"ok":false,"error":"bad port"});
    for ports in [json!([8000, 0]), json!([8000, 70000]), json!(["x"]), json!([]), json!([8000, -1]), json!([8000.5]), json!(8000)] {
        assert_eq!(c.call(json!({"cmd":"share","ports":ports})).await, bad, "{ports}");
        assert!(ports_of(&c.call(json!({"cmd":"shares"})).await).is_empty(), "{ports}");
    }
    assert_eq!(c.call(json!({"cmd":"share"})).await, bad);
    assert!(saved_ports(a.home.path()).is_empty());
    assert!(log_events(a.home.path()).iter().all(|v| v["ev"] != "share"));
}

#[tokio::test]
async fn the_65th_share_is_refused_and_nothing_of_it_is_saved() {
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    let first: Vec<u16> = (10001..=10063).collect();
    assert_eq!(c.call(json!({"cmd":"share","ports":first})).await["ok"], true);
    assert_eq!(c.call(json!({"cmd":"share","ports":[20001, 20002]})).await, json!({"ok":false,"error":"limit"}));
    assert_eq!(saved_ports(a.home.path()).len(), 63);
    assert_eq!(c.call(json!({"cmd":"share","ports":[20001]})).await["ok"], true);
}

#[tokio::test]
async fn allow_names_a_known_device_or_is_refused() {
    let (port, _echo) = echo().await;
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    // B connects once, so A's paired.json has B under the name B said.
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[]}));
    let mut c = ipc(&a).await;
    let r = c.call(json!({"cmd":"share","ports":[port],"allow":["test-b"]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!(r["shares"][0]["allow"], json!([{"fp": b.id.fp.to_string(), "name": "test-b"}]), "{r}");
    let saved: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("shares.json")).unwrap()).unwrap();
    assert_eq!(saved[0]["allow"], json!([b.id.fp.to_string()]));
    let l = wait_log(a.home.path(), "share", |v| v["port"] == port).await;
    assert_eq!(l["allow"], 1, "{l}");
    // B may use it; the fingerprint prefix means B too
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[{"port":port,"proto":"tcp"}]}));
    let prefix = &b.id.fp.to_string()[..8].to_ascii_uppercase();
    assert_eq!(c.call(json!({"cmd":"share","ports":[port],"allow":[prefix]})).await["ok"], true);
    assert_eq!(c.call(json!({"cmd":"share","ports":[port],"allow":["nobody"]})).await,
               json!({"ok":false,"error":"unknown device: nobody"}));
    // a blank entry names no device
    for blank in ["", "  "] {
        assert_eq!(c.call(json!({"cmd":"share","ports":[port + 1],"allow":[blank]})).await,
                   json!({"ok":false,"error":format!("unknown device: {blank}")}), "{blank:?}");
    }
    // nothing of a refused share is saved
    assert_eq!(c.call(json!({"cmd":"share","ports":[port, port + 1],"allow":["test-b","nobody"]})).await["ok"], false);
    assert_eq!(saved_ports(a.home.path()), [port as u64]);
}

#[tokio::test]
async fn an_allow_that_means_two_devices_is_ambiguous() {
    let (a, key) = start_sharing(|_| {}).await;
    // two devices that both say they are `test-b`
    for b in [visitor(), visitor()] {
        let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[8000],"allow":["test-b"]})).await;
    assert_eq!(r, json!({"ok":false,"error":"ambiguous device: test-b"}));
    assert!(saved_ports(a.home.path()).is_empty());
}

#[tokio::test]
async fn unshare_cuts_what_is_running() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (r, mut s, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
    s.write_all(b"hello").await.unwrap();
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, s.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello");
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"unshare","port":port})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    let mut b = [0u8; 16];
    let read = tokio::time::timeout(Duration::from_secs(2), s.read(&mut b)).await.expect("cut within 2 s");
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
}

#[tokio::test]
async fn narrowing_allow_cuts_the_forward_of_a_device_it_leaves_out() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    // B and C each have a forward running (and A knows both from their hellos).
    let (b, c) = (visitor(), visitor());
    let (r, mut to_b, _b_conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":true}));
    let (r, _to_c, _c_conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
    to_b.write_all(b"hello").await.unwrap();
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, to_b.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello");
    // From now on only C.
    let only_c = c.id.fp.to_string()[..8].to_string();
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port],"allow":[only_c]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(Duration::from_secs(2), to_b.read(&mut buf)).await.expect("cut within 2 s");
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    // B cannot come back; C can.
    let (r, _, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));
    let (r, _, _conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
}

#[tokio::test]
async fn sharing_again_without_allow_keeps_the_restriction() {
    let (port, _echo) = echo().await;
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    // B connects once, so A's paired.json has B under the name B said.
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut c = ipc(&a).await;
    let restricted = json!([{"port": port, "allow": ["test-b"], "proto": "tcp", "proto_auto": true, "addr": ""}]);
    let r = c.call(json!({"cmd":"share","ports":[port],"allow":["test-b"],"note":"模型","raw":true})).await;
    assert_eq!((&r["ok"], &r["shared"]), (&json!(true), &restricted), "{r}");
    let (r, mut s, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r, json!({"ok":true}));

    // Again, with nothing but the port: the share stays as it is, and the reply says who it is for.
    let r = c.call(json!({"cmd":"share","ports":[port]})).await;
    assert_eq!((&r["ok"], &r["shared"]), (&json!(true), &restricted), "{r}");
    let saved = || -> Value { serde_json::from_slice(&std::fs::read(a.home.path().join("shares.json")).unwrap()).unwrap() };
    assert_eq!(saved(), json!([{"port": port, "note": "模型", "allow": [b.id.fp.to_string()], "raw": true, "proto": "tcp"}]));
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!((&r["shares"][0]["allow"], &r["shares"][0]["note"]), (&json!([{"fp": b.id.fp.to_string(), "name": "test-b"}]), &json!("模型")), "{r}");
    // Another device is still kept out, and B's forward was not cut: `allow` did not change.
    let (r, _, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));
    tokio::time::sleep(Duration::from_millis(300)).await;
    s.write_all(b"still").await.unwrap();
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, s.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"still");

    // A field that is given replaces that field only.
    let r = c.call(json!({"cmd":"share","ports":[port],"note":"","raw":false})).await;
    assert_eq!((&r["ok"], &r["shared"]), (&json!(true), &restricted), "{r}");
    assert_eq!(saved(), json!([{"port": port, "allow": [b.id.fp.to_string()], "proto": "tcp"}]));
    // A port that was not shared starts open to every trusted device: no `allow` in the reply.
    let r = c.call(json!({"cmd":"share","ports":[port, 8000]})).await;
    assert_eq!(r["shared"][0], restricted[0], "{r}");
    assert_eq!(r["shared"][1], json!({"port": 8000, "proto": "http", "proto_auto": true, "addr": ""}), "{r}");
    // The restriction goes with `unshare`, then `share`.
    assert_eq!(c.call(json!({"cmd":"unshare","port":port})).await, json!({"ok":true,"was":true}));
    let r = c.call(json!({"cmd":"share","ports":[port]})).await;
    assert!(r["shared"][0].get("allow").is_none(), "{r}");
    let (r, _, _conn) = forward(&a, &key, &visitor(), port).await;
    assert_eq!(r, json!({"ok":true}));
}

// ---- the local IPC: hosts and pipe, the simple local cases (Task 8 covers them end to end) ----

#[tokio::test]
async fn hosts_is_empty_without_a_hosts_file() {
    let a = service().await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"hosts"})).await, json!({"ok":true,"hosts":[]}));
}

// A on `rig` sharing an echo port; B, another service on `rig`, whose `hosts.json` names A with its LAN address.
#[tokio::test]
async fn pipe_carries_the_port_and_bytes_right_behind_the_command() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    // The token line, the pipe command and the first bytes in one write.
    let token = std::fs::read_to_string(b.home.path().join("ipc.token")).unwrap();
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", b.svc.ipc_port)).await.unwrap();
    let cmd = json!({"cmd":"pipe","to":format!("{}.rapp", a.id),"port":port});
    tcp.write_all(format!("{}\n{cmd}\nhello", json!({"token": token.trim()})).as_bytes()).await.unwrap();
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        let mut one = [0u8; 1];
        tokio::time::timeout(WAIT, tcp.read_exact(&mut one)).await.expect("reply in time").unwrap();
        line.push(one[0]);
    }
    let r: Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(r, json!({"ok":true,"path":"lan"}));
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, tcp.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello");
    // the IPC connection is the port's stream now: a half-close goes through, and the end comes back
    tcp.write_all(b" world").await.unwrap();
    tcp.shutdown().await.unwrap();
    let mut rest = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut rest)).await.unwrap().unwrap();
    assert_eq!(rest, b" world");
    // and B's hosts lists what A offers B
    let r = without_local(ipc_once(&b.svc, b.home.path(), json!({"cmd":"hosts"})).await);
    assert_eq!(r, json!({"ok":true,"hosts":[{"id": a.id, "name": "a", "shares": [{"port": port, "proto": "tcp", "proto_auto": true, "web": false}]}]}));
}

#[tokio::test]
async fn a_device_that_gave_no_name_shows_its_fingerprint_prefix() {
    let fp = rapp_wire::Fp([0x12; 32]).to_string();
    let entry = json!([{"fp": fp, "name": "", "since": "2026-11-15T00:00:00Z"}]);
    let (a, _key) = start_sharing(|home| std::fs::write(home.join("paired.json"), entry.to_string()).unwrap()).await;
    let mut c = ipc(&a).await;
    assert_eq!(c.call(json!({"cmd":"share","ports":[8000],"allow":[""]})).await,
               json!({"ok":false,"error":"unknown device: "}));
    assert_eq!(c.call(json!({"cmd":"share","ports":[8000],"allow":[&fp[..8]]})).await["ok"], true);
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!(r["shares"][0]["allow"], json!([{"fp": fp, "name": &fp[..8]}]), "{r}");
}

// A name in paired.json is what another device said: the replies carry it made safe to show, on one line (name-line:
// a control character is a space, none at the ends).
#[tokio::test]
async fn allow_names_in_the_replies_have_no_control_characters() {
    let fp = rapp_wire::Fp([0x34; 32]).to_string();
    let entry = json!([{"fp": fp, "name": "mi\u{1b}[31mni\n", "since": "2026-11-15T00:00:00Z"}]);
    let (a, _key) = start_sharing(|home| std::fs::write(home.join("paired.json"), entry.to_string()).unwrap()).await;
    let mut c = ipc(&a).await;
    let r = c.call(json!({"cmd":"share","ports":[8000],"allow":[&fp[..8]]})).await;
    assert_eq!((&r["ok"], &r["shared"][0]["allow"]), (&json!(true), &json!(["mi [31mni"])), "{r}");
    let r = c.call(json!({"cmd":"shares"})).await;
    assert_eq!(r["shares"][0]["allow"], json!([{"fp": fp, "name": "mi [31mni"}]), "{r}");
}

// ---- pipe end to end, over the LAN and over the relay (Task 8) ----
//
// `pipe_over_the_lan` and `bytes_sent_right_behind_the_command_are_not_lost` of the plan are
// `pipe_carries_the_port_and_bytes_right_behind_the_command` above: it pipes over the LAN path,
// sends the token line, the command and the first bytes in one write, and checks the echo.

/// Opens B's IPC, sends the token line and a `pipe` command, and reads back the first line only
/// (byte by byte, so nothing of what follows is taken). The reply and the TCP connection.
async fn pipe(ipc_port: u16, token: &str, to: &str, port: u16) -> (Value, tokio::net::TcpStream) {
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", ipc_port)).await.unwrap();
    let cmd = json!({"cmd":"pipe","to":to,"port":port});
    tcp.write_all(format!("{}\n{cmd}\n", json!({"token": token})).as_bytes()).await.unwrap();
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        let mut one = [0u8; 1];
        let n = tokio::time::timeout(WAIT, tcp.read(&mut one)).await.expect("reply in time").unwrap();
        assert_eq!(n, 1, "the connection ended before the reply: {:?}", String::from_utf8_lossy(&line));
        line.push(one[0]);
    }
    (serde_json::from_slice(&line).unwrap(), tcp)
}

fn token_of(home: &Path) -> String {
    std::fs::read_to_string(home.join("ipc.token")).unwrap().trim().to_string()
}

/// A and B on one relay, neither registering a LAN address and B with no `hosts.json`, so a
/// pipe from B to A can only go through the relay. A shares an echo port.
struct OverRelay {
    rig: RelayRig,
    a: TestService,
    b: TestService,
    port: u16,
    _echo: JoinHandle<()>,
}

async fn over_relay() -> OverRelay {
    over_relay_on(RelayRig::start().await).await
}

async fn over_relay_on(rig: RelayRig) -> OverRelay {
    let (port, echo) = echo().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    assert!(!b.home.path().join("hosts.json").exists());
    OverRelay { rig, a, b, port, _echo: echo }
}

impl OverRelay {
    async fn pipe(&self) -> (Value, tokio::net::TcpStream) {
        pipe(self.b.svc.ipc_port, &token_of(self.b.home.path()), &format!("{}.rapp", self.a.id), self.port).await
    }
}

/// Waits until the relay has written down more than `before` streams.
async fn streams_grow(rig: &RelayRig, before: u64) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while rig.streams() <= before {
        assert!(tokio::time::Instant::now() < deadline, "nothing went through the relay");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Writes `sent`, finishes writing, and reads the connection to its end.
async fn echo_through(tcp: tokio::net::TcpStream, sent: &[u8]) -> Vec<u8> {
    let (mut rd, mut wr) = tcp.into_split();
    let data = sent.to_vec();
    let writer = tokio::spawn(async move {
        wr.write_all(&data).await.unwrap();
        wr.shutdown().await.unwrap();
        wr
    });
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, rd.read_to_end(&mut got)).await.expect("the echo ends in time").unwrap();
    writer.await.unwrap();
    got
}

#[tokio::test]
async fn pipe_over_the_relay() {
    let t = over_relay().await;
    let before = t.rig.streams();
    let (r, mut tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    tcp.write_all(b"hello").await.unwrap();
    let mut got = [0u8; 5];
    tokio::time::timeout(WAIT, tcp.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello");
    // The relay writes a stream down when it ends; the forward went on B's channel to A, which
    // ends when B stops.
    drop(tcp);
    t.b.svc.stop();
    streams_grow(&t.rig, before).await;
}

#[tokio::test]
async fn half_close_survives_the_relay() {
    let t = over_relay().await;
    let (r, tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    let sent: Vec<u8> = (0..1 << 20).map(|i| (i % 251) as u8).collect();
    let got = echo_through(tcp, &sent).await;
    assert_eq!(got.len(), 1 << 20);
    assert!(got == sent, "the echo differs from what was sent");
}

/// Every regular file under `dir`, recursively (not the relay's admin socket).
fn files_under(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let kind = e.file_type().unwrap();
        if kind.is_dir() {
            out.extend(files_under(&e.path()));
        } else if kind.is_file() {
            out.push(e.path());
        }
    }
    out
}

#[tokio::test]
async fn the_relay_saw_nothing_it_could_read() {
    let t = over_relay().await;
    let before = t.rig.streams();
    let (r, tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    let marker = b"rapp-marker:7f3c9e21a4b8d056e1f2";
    assert_eq!(marker.len(), 32);
    assert_eq!(echo_through(tcp, marker).await, marker);
    // B's channel to A ends when B stops; `streams` flushes the audit, so what the relay keeps
    // is on disk once it has grown.
    t.b.svc.stop();
    streams_grow(&t.rig, before).await;
    let files = files_under(t.rig.data.path());
    assert!(!files.is_empty());
    let port_fields = [format!("\"port\":{}", t.port), format!("\"port\": {}", t.port)];
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        assert!(!bytes.windows(marker.len()).any(|w| w == marker), "{} holds the marker", f.display());
        let text = String::from_utf8_lossy(&bytes);
        for field in &port_fields {
            assert!(!text.contains(field.as_str()), "{} holds {field}", f.display());
        }
        assert!(!text.contains("forward"), "{} mentions forward", f.display());
    }
}

/// `cmd` on `c` answers the error `want`, and the same connection still answers `status`.
async fn check(c: &mut Ipc, cmd: Value, want: &str) {
    assert_eq!(c.call(cmd.clone()).await, json!({"ok":false,"error":want}), "{cmd}");
    assert_eq!(c.call(json!({"cmd":"status"})).await["ok"], true, "after {cmd}");
}

/// Retries `cmd` on `c` until its reply is `want` (within `WAIT`).
async fn call_until(c: &mut Ipc, cmd: Value, want: Value) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = c.call(cmd.clone()).await;
        if r == want {
            return;
        }
        assert!(tokio::time::Instant::now() < deadline, "{cmd} still answers {r}, not {want}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn pipe_errors() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    let mut a_ipc = ipc(&a).await;
    let to_a = format!("{}.rapp", a.id);
    // B starts with no key in its service.json.
    let b = service().await;
    login(&a, b.home.path()).await;
    let mut c = ipc(&b).await;
    let pipe_to = |to: &str, port: u16| json!({"cmd":"pipe","to":to,"port":port});
    let error = |e: &str| json!({"ok":false,"error":e});
    check(&mut c, pipe_to("gpu1.rapp", 22), "unknown name").await;
    check(&mut c, pipe_to(&to_a, 22), "no key").await;
    check(&mut c, pipe_to(&to_a, 0), "bad port").await;

    // B on the relay, with no hosts.json: everything goes by the relay.
    let r = c.call(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    assert_eq!(r["ok"], true, "{r}");
    check(&mut c, pipe_to("999999999.rapp", 22), "offline").await;

    let shared = dead_port().await;
    check(&mut c, pipe_to(&to_a, shared), "not shared").await;
    // shared with another device only: one that A knows, so that `allow` can name it
    let other = visitor();
    let (r, _, _conn) = ask(&a, &rig.key, &other, json!({"op":"list_shares"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let prefix = other.id.fp.to_string()[..8].to_string();
    let r = a_ipc.call(json!({"cmd":"share","ports":[shared],"allow":[prefix]})).await;
    assert_eq!(r["ok"], true, "{r}");
    check(&mut c, pipe_to(&to_a, shared), "not allowed").await;
    // shared with everyone, nothing listening (sharing again keeps `allow`: unshare first)
    assert_eq!(a_ipc.call(json!({"cmd":"unshare","port":shared})).await["ok"], true);
    assert_eq!(a_ipc.call(json!({"cmd":"share","ports":[shared]})).await["ok"], true);
    check(&mut c, pipe_to(&to_a, shared), "refused").await;

    // any other failure is the dialer's text: a device whose key differs is not trusted
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let other_key = rapp_wire::Key::new_local();
    let r = c.call(json!({"cmd":"set_relay","relay":"","key":other_key.to_string()})).await;
    assert_eq!(r["ok"], true, "{r}");
    check(&mut c, pipe_to(&to_a, shared), "not trusted").await;

    // a device the relay knows, but that is down
    std::fs::remove_file(b.home.path().join("hosts.json")).unwrap();
    let r = c.call(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    assert_eq!(r["ok"], true, "{r}");
    drop(a_ipc);
    a.svc.stop();
    // The relay learns A is gone a moment after.
    call_until(&mut c, pipe_to(&to_a, shared), error("offline")).await;
    assert_eq!(c.call(json!({"cmd":"status"})).await["ok"], true);
}

#[tokio::test]
async fn hosts_lists_what_each_device_offers_this_one() {
    let rig = RelayRig::start().await;
    let (p, _echo) = echo().await;
    let q = dead_port().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    // Q only for another device, one that A knows so that `allow` can name it
    let other = visitor();
    let (r, _, _conn) = ask(&a, &rig.key, &other, json!({"op":"list_shares"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut a_ipc = ipc(&a).await;
    assert_eq!(a_ipc.call(json!({"cmd":"share","ports":[p]})).await["ok"], true);
    let prefix = other.id.fp.to_string()[..8].to_string();
    assert_eq!(a_ipc.call(json!({"cmd":"share","ports":[q],"allow":[prefix]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let made_up = "999999999";
    let hosts = json!([{"id": a.id, "name": "a"}, {"id": made_up, "name": "ghost"}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let r = without_local(ipc_once(&b.svc, b.home.path(), json!({"cmd":"hosts"})).await);
    assert_eq!(r["ok"], true, "{r}");
    let entry = |id: &str| r["hosts"].as_array().unwrap().iter().find(|h| h["id"] == id).cloned().unwrap_or_else(|| panic!("{id}: {r}"));
    assert_eq!(entry(&a.id), json!({"id": a.id, "name": "a", "shares": [{"port": p, "proto": "tcp", "proto_auto": true, "web": false}]}));
    // The relay does not know it: said as such (hosts-probe spec §5), not `offline`.
    assert_eq!(entry(made_up), json!({"id": made_up, "name": "ghost", "error": "unknown id"}));
    assert_eq!(r["hosts"].as_array().unwrap().len(), 2, "{r}");
}

/// A `local/` directory the program can find a service by: the service's token, and the IPC port
/// the test's service picked (its own `service.json` says 0).
fn cli_local(svc: &TestService) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ipc.token"), token_of(svc.home.path())).unwrap();
    std::fs::write(dir.path().join("service.json"), json!({"ipc_port": svc.svc.ipc_port}).to_string()).unwrap();
    dir
}

/// Runs `rapp-cli args` against `local`, feeding `stdin` and then closing it.
async fn cli(local: &Path, args: &[&str], stdin: &[u8]) -> std::process::Output {
    // A cold build must not stop the single-thread runtime's relay keepalives.
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut child = tokio::process::Command::new(bin)
        .args(args)
        .env("RAPP_LOCAL", local)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(stdin).await.unwrap();
    drop(input);
    tokio::time::timeout(WAIT, child.wait_with_output()).await.expect("the program ends in time").unwrap()
}

/// `cli_local`, but the program can only reach the service by its socket: `service.json` names a port nobody listens on.
#[cfg(unix)]
async fn cli_local_sock(svc: &TestService) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ipc.token"), token_of(svc.home.path())).unwrap();
    std::fs::write(dir.path().join("service.json"), json!({"ipc_port": dead_port().await}).to_string()).unwrap();
    std::os::unix::fs::symlink(svc.home.path().join("ipc.sock"), dir.path().join("ipc.sock")).unwrap();
    dir
}

/// `pipe` over the socket: stdin to the port, the port to stdout, and the half-close that ends it.
#[cfg(unix)]
#[tokio::test]
async fn the_cli_pipes_over_the_socket() {
    let rig = over_relay().await;
    let b_local = cli_local_sock(&rig.b).await;
    let out = cli(b_local.path(), &["pipe", &format!("{}.rapp", rig.a.id), &rig.port.to_string()], b"hello").await;
    assert_eq!(out.stdout, b"hello");
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
}

/// What `rapp share <port>` prints last: the share number is the same on every device.
const ELSEWHERE: &str = "在别的设备上也用这个地址";

#[tokio::test]
async fn the_cli_shares_and_pipes() {
    let rig = over_relay().await;
    let (a_local, b_local) = (cli_local(&rig.a), cli_local(&rig.b));
    let (port, _echo) = echo().await;
    let out = cli(a_local.path(), &["share", &port.to_string()], b"").await;
    // The echo server says nothing, so the protocol is not detected as http or ssh: it is tcp.
    let first = String::from_utf8_lossy(&out.stdout).to_string();
    let addr = first.lines().next().and_then(|l| l.split(" → ").nth(1)).and_then(|a| a.split('（').next()).unwrap_or("").to_string();
    assert!(addr.starts_with("tcp://localhost:"), "{first:?}");
    assert_eq!(first, format!("已分享：{port} → {addr}（探测到 tcp）\n{ELSEWHERE}\n"));
    assert_eq!(out.status.code(), Some(0));

    let out = cli(a_local.path(), &["share"], b"").await;
    assert!(String::from_utf8_lossy(&out.stdout).contains(&format!("\n{port}  {addr}  有服务在听")), "{}", String::from_utf8_lossy(&out.stdout));

    // On B the share has an address: a local port of B. (`hosts` goes by B's device list.)
    std::fs::write(rig.b.home.path().join("hosts.json"), json!([{"id": rig.a.id, "name": "a"}]).to_string()).unwrap();
    let out = cli(b_local.path(), &["hosts"], b"").await;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(text.starts_with(&format!("a  {}  ", rig.a.id)), "{text:?}");
    // One line per port A shares; this one's ends with where it is reached.
    let line = text.lines().find(|l| l.contains(&format!("  {port}  "))).unwrap_or_else(|| panic!("{text:?}"));
    let seen = line.split_whitespace().find(|w| w.starts_with("tcp://")).unwrap_or("").to_string();
    // Both rigs are one computer, and A itself holds the share number: B yields and says so.
    let number = addr.rsplit(':').next().unwrap();
    assert!(line.ends_with(&format!("（{number} 被占）")), "{line:?}");
    let addr_b = seen;
    let local: u16 = addr_b.rsplit(':').next().unwrap().parse().unwrap();
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", local)).await.unwrap();
    tcp.write_all(b"by hand").await.unwrap();
    tcp.shutdown().await.unwrap();
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut got)).await.unwrap().unwrap();
    assert_eq!(got, b"by hand");

    let out = cli(b_local.path(), &["pipe", &format!("{}.rapp", rig.a.id), &port.to_string()], b"hello").await;
    assert_eq!(out.stdout, b"hello");
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));

    // B has connected, so A knows it by the name it gave. A share narrowed to B says so, and
    // sharing the port again with nothing but the port keeps it narrowed.
    let narrowed = format!("已分享：{port} → {addr}（探测到 tcp）\n只给：test-a\n{ELSEWHERE}\n");
    let out = cli(a_local.path(), &["share", &port.to_string(), "--allow", "test-a"], b"").await;
    assert_eq!(String::from_utf8_lossy(&out.stdout), narrowed, "{}", String::from_utf8_lossy(&out.stderr));
    let out = cli(a_local.path(), &["share", &port.to_string()], b"").await;
    assert_eq!(String::from_utf8_lossy(&out.stdout), narrowed);
    // An option with no port is an error, not the table.
    let out = cli(a_local.path(), &["share", "--raw"], b"").await;
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("要写端口\n"), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stdout.is_empty());

    let out = cli(b_local.path(), &["pipe", &rig.a.id, "9"], b"").await;
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stderr), format!("{0} 没有分享 9。在 {0} 上运行 rapp share 9\n", rig.a.id));

    let out = cli(a_local.path(), &["unshare", &port.to_string()], b"").await;
    assert_eq!(out.status.code(), Some(0));
    let out = cli(b_local.path(), &["pipe", &rig.a.id, &port.to_string()], b"").await;
    assert_eq!(out.status.code(), Some(1));

    let empty = tempfile::tempdir().unwrap();
    let out = cli(empty.path(), &["share"], b"").await;
    assert_eq!(out.status.code(), Some(3), "not running has its own exit code");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "本机的 rApp 服务没有在运行\n");
}

// ---- the forward measurement (Task 10) ----

#[tokio::test]
async fn measure_the_forward_over_the_relay() {
    // 100 forwards to one device in a few seconds: more than the relay's default of 60 a minute.
    let t = over_relay_on(RelayRig::start_with_connect_limit(1000).await).await;
    let plan = rapp_testkit::Plan {
        ipc_port: t.b.svc.ipc_port,
        token: token_of(t.b.home.path()),
        to: format!("{}.rapp", t.a.id),
        port: t.port,
        n: 50,
        parallel: 6,
    };
    let report = rapp_testkit::measure(&plan).await.unwrap();
    assert_eq!(report.open_seq.len(), 50);
    assert_eq!(report.open_par.len(), 50);
    assert_eq!(report.first_byte.len(), 50);
    // Nothing registered a LAN address, so every forward went through the relay.
    assert_eq!(report.path.keys().collect::<Vec<_>>(), ["relay"]);
    assert_eq!(report.path["relay"], 100);
    let lines = report.lines();
    assert_eq!(lines.len(), 4);
    assert!(lines[0].starts_with("open_seq") && lines[3].starts_with("path") && lines[3].ends_with("relay=100"), "{lines:?}");
    eprintln!("{}", lines.join("\n"));
}

/// B is 25 ms from the relay each way (a 50 ms round trip), A is not delayed. A round trip between
/// the two devices over the relay is about 50 ms. 1a needs two for every forward (about 100 ms);
/// with the channel built, one.
#[tokio::test]
async fn opening_over_the_channel_costs_one_round_trip() {
    // Windows's default timer tick is 15.625 ms, rounding a 25 ms one-way sleep to ~31 ms (+25%).
    // 60 ms aligns closely with 4 ticks (62.5 ms) so the same 1.5x / 1.7x RTT bounds hold cleanly.
    const ONE_WAY_MS: u32 = if cfg!(windows) { 60 } else { 25 };
    const RTT_MS: f64 = (ONE_WAY_MS * 2) as f64;
    let mut p = rapp_testkit::weaknet::Profile::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("profiles/lan.json")).unwrap();
    p.delay_ms = (ONE_WAY_MS, ONE_WAY_MS);
    p.seed = 1;
    let mut medians = Vec::new();
    for (group, channels) in [("old", false), ("channel", true)] {
        let (port, _echo) = echo().await;
        let rig = RelayRig::start_with_connect_limit(1000).await;
        let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec![]), |o| o.channels = channels).await;
        wait_status(&mut Ipc::open(&a.svc, a.home.path()).await, |s| s["relay"] == "connected").await;
        assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
        let through = rapp_testkit::weaknet::spawn_proxy(rig.addr.parse().unwrap(), p.clone()).await;
        let b = service_on_relay_with(&through.to_string(), &rig.key, Some(vec![]), |_| {}).await;
        login(&a, b.home.path()).await;
        wait_status(&mut Ipc::open(&b.svc, b.home.path()).await, |s| s["relay"] == "connected").await;
        let (token, to) = (token_of(b.home.path()), format!("{}.rapp", a.id));
        // The first forward builds the channel (or finds out that A is an old sharer).
        let (r, mut first) = pipe(b.svc.ipc_port, &token, &to, port).await;
        assert_eq!(r, json!({"ok":true,"path":"relay"}));
        say_hi(&mut first).await;
        let plan = rapp_testkit::Plan { ipc_port: b.svc.ipc_port, token, to, port, n: 50, parallel: 6 };
        let report = rapp_testkit::measure(&plan).await.unwrap();
        eprintln!("[{group}]\n{}", report.lines().join("\n"));
        // `measure` counts the sequential and the parallel opens together (n each).
        assert_eq!(report.path["relay"], 100, "{:?}", report.path);
        let seq = rapp_testkit::quantile_ms(&report.open_seq, 0.5);
        let par = rapp_testkit::quantile_ms(&report.open_par, 0.5);
        medians.push((seq, par));
        if channels {
            assert!(seq <= 1.5 * RTT_MS, "channel open_seq median {seq} ms");
            assert!(par <= 1.5 * RTT_MS, "channel open_par median {par} ms");
            assert_eq!(count(a.home.path(), "channel"), 1, "{:?}", log_events(a.home.path()));
        } else {
            assert!(seq >= 1.7 * RTT_MS, "old open_seq median {seq} ms: the delay is not applied, or 1a is not two round trips");
        }
    }
    eprintln!("medians (open_seq, open_par): old {:?}, channel {:?}", medians[0], medians[1]);
}

#[tokio::test]
async fn a_local_share_and_unshare_are_logged_as_local() {
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    assert_eq!(c.call(json!({"cmd":"share","ports":[8000]})).await["ok"], true);
    let l = wait_log(a.home.path(), "share", |v| v["port"] == 8000).await;
    assert_eq!(l["by"], "local", "{l}");
    assert_eq!(c.call(json!({"cmd":"unshare","port":8000})).await, json!({"ok":true,"was":true}));
    let l = wait_log(a.home.path(), "unshare", |v| v["port"] == 8000).await;
    assert_eq!(l["by"], "local", "{l}");
}

#[tokio::test]
async fn ipc_allow_takes_a_full_fingerprint_it_does_not_know() {
    let (a, _key) = start_sharing(|_| {}).await;
    let mut c = ipc(&a).await;
    let fp = rapp_wire::Identity::generate().unwrap().fp.to_string();
    assert_eq!(fp.len(), 64);
    let r = c.call(json!({"cmd":"share","ports":[8000],"allow":[fp]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let saved: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("shares.json")).unwrap()).unwrap();
    assert_eq!(saved[0]["allow"], json!([fp]), "{saved}");
    let r = c.call(json!({"cmd":"share","ports":[8001],"allow":["abababab"]})).await;
    assert_eq!(r, json!({"ok":false,"error":"unknown device: abababab"}));
}

// ---- the channel over the relay (port-sharing 1b, Task 4) ----

use rapp_conn::mux::{Mux, Reader, Writer};
use rapp_conn::relay::RelayConn;

/// A sharer on `rig` sharing `ports`, once it is connected to the relay.
async fn relay_sharer(rig: &RelayRig, ports: &[u16], channels: bool) -> TestService {
    let shares: Vec<Value> = ports.iter().map(|p| json!({"port": p})).collect();
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        share_file(&o.home, json!(shares));
        o.channels = channels;
    })
    .await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    a
}

/// A visitor's relay connection with a new identity.
async fn relay_visitor(rig: &RelayRig) -> (Visitor, Endpoint, RelayConn) {
    let b = visitor();
    let (ep, conn) = relay_conn(rig, &b.id, &rig.key).await;
    (b, ep, conn)
}

/// Hand-built channel: `relayed_request` sends `mux`, reads `{"ok":true}`, then the pipe is split
/// and a client `Mux` runs on it.
async fn raw_channel(rig: &RelayRig, a: &TestService) -> (Visitor, Endpoint, RelayConn, Mux) {
    let (b, ep, conn) = relay_visitor(rig).await;
    let mut pipe = relayed_request(&conn, &b.id, &a.id, &rig.key, json!({"op":"mux"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r, json!({"ok":true}));
    let (r, w) = tokio::io::split(pipe);
    let mux = Mux::client(async move { Ok(Box::new(r) as Reader) }, Box::new(w) as Writer);
    (b, ep, conn, mux)
}

/// A forward request on a new substream; returns the reply and the stream.
async fn sub_request(mux: &Mux, req: Value) -> (Value, rapp_conn::mux::MuxStream) {
    let mut s = mux.open().unwrap();
    rapp_net::line::write_json(&mut s, &req).await.unwrap();
    let r = tokio::time::timeout(WAIT, read_json(&mut s)).await.unwrap().unwrap();
    (r, s)
}

#[tokio::test]
async fn a_channel_carries_forwards_to_two_ports() {
    let (p1, _e1) = echo().await;
    let (p2, _e2) = echo().await;
    let rig = RelayRig::start().await;
    let a = relay_sharer(&rig, &[p1, p2], true).await;
    let (_b, _ep, conn, mux) = raw_channel(&rig, &a).await;
    for p in [p1, p2] {
        let (r, mut s) = sub_request(&mux, json!({"op":"forward","port":p})).await;
        assert_eq!(r["ok"], true, "{r}");
        s.write_all(b"hi").await.unwrap();
        let mut got = [0u8; 2];
        tokio::time::timeout(WAIT, s.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(&got, b"hi");
    }
    let logs = log_events(a.home.path());
    let n = |ev: &str| logs.iter().filter(|v| v["ev"] == ev).count();
    assert_eq!((n("channel"), n("trust")), (1, 1), "{logs:?}");
    let mut ports: Vec<u64> = logs.iter().filter(|v| v["ev"] == "forward_open").map(|v| v["port"].as_u64().unwrap()).collect();
    ports.sort();
    let mut want = vec![p1 as u64, p2 as u64];
    want.sort();
    assert_eq!(ports, want);
    drop(mux);
    conn.close();
    let end = wait_log(a.home.path(), "channel_end", |_| true).await;
    assert_eq!(end["streams"], 2, "{end}");
    assert!(end["reason"].as_str().is_some_and(|r| !r.is_empty()), "{end}");
    assert!(end["secs"].is_u64(), "{end}");
    assert!(end["fp"].as_str().is_some_and(|f| f.len() == 64), "{end}");
    let open = logs.iter().find(|v| v["ev"] == "channel").unwrap();
    assert_eq!(open["fp"], end["fp"]);
}

#[tokio::test]
async fn mux_is_unknown_elsewhere() {
    let (port, _echo) = echo().await;
    let rig = RelayRig::start().await;
    let a = relay_sharer(&rig, &[port], true).await;
    let (_b, _ep, _conn, mux) = raw_channel(&rig, &a).await;
    let (r, _s) = sub_request(&mux, json!({"op":"mux"})).await;
    assert_eq!(r["error"], "unknown op", "{r}");
    let (r, _s) = sub_request(&mux, json!({"op":"forward","port":port})).await;
    assert_eq!(r["ok"], true, "{r}");
}

#[tokio::test]
async fn a_sharer_without_channels_says_unknown_op() {
    let rig = RelayRig::start().await;
    let a = relay_sharer(&rig, &[], false).await;
    let (b, _ep, conn) = relay_visitor(&rig).await;
    let mut pipe = relayed_request(&conn, &b.id, &a.id, &rig.key, json!({"op":"mux"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["error"], "unknown op", "{r}");
    assert!(!log_events(a.home.path()).iter().any(|v| v["ev"] == "channel"));
}

#[tokio::test]
async fn a_lone_forward_is_still_served() {
    let (port, _echo) = echo().await;
    let rig = RelayRig::start().await;
    let a = relay_sharer(&rig, &[port], true).await;
    let (b, _ep, conn) = relay_visitor(&rig).await;
    let mut pipe = relayed_request(&conn, &b.id, &a.id, &rig.key, json!({"op":"forward","port":port})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    pipe.write_all(b"old").await.unwrap();
    let mut got = [0u8; 3];
    tokio::time::timeout(WAIT, pipe.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"old");
}

#[tokio::test]
async fn mux_on_a_direct_connection_is_unknown() {
    let (a, key) = start_sharing(|_| {}).await;
    let (r, _, _conn) = ask(&a, &key, &visitor(), json!({"op":"mux"})).await;
    assert_eq!(r["error"], "unknown op", "{r}");
}

#[tokio::test]
async fn hello_then_close_logs_one_trust_line() {
    let rig = RelayRig::start().await;
    let a = relay_sharer(&rig, &[], true).await;
    let (b, _ep, conn) = relay_visitor(&rig).await;
    let stream = conn.relay_to(&a.id).await.unwrap();
    let (mut pipe, facts) = rapp_conn::e2e_connect(stream, &b.id).await.unwrap();
    let me = rapp_conn::Me { id: "", name: "test-b", key: Some(&rig.key) };
    rapp_conn::send_hello_with(&mut pipe, &facts, &me, Some(PASSWORD)).await.unwrap();
    pipe.shutdown().await.unwrap();
    drop(pipe);
    wait_log(a.home.path(), "trust", |_| true).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let trust: Vec<Value> = log_events(a.home.path()).into_iter().filter(|v| v["ev"] == "trust").collect();
    assert_eq!(trust.len(), 1, "{trust:?}");
    assert_ne!(trust[0]["result"], "refused", "{trust:?}");
}

// ---- one channel per device pair, the visiting side (port-sharing 1b, Task 5) ----

/// Writes "hi" on `tcp` and reads the echo back.
async fn say_hi(tcp: &mut tokio::net::TcpStream) {
    tcp.write_all(b"hi").await.unwrap();
    let mut got = [0u8; 2];
    tokio::time::timeout(WAIT, tcp.read_exact(&mut got)).await.expect("the echo comes in time").unwrap();
    assert_eq!(&got, b"hi");
}

/// How many `ev` lines the service in `home` has logged, counting the `repeat` lines the log
/// writes in place of the same line again. The `trust` line of a test's `login` is not counted.
fn count(home: &Path, ev: &str) -> usize {
    let (mut n, mut last) = (0, String::new());
    for v in log_events(home) {
        if v["ev"] == "trust" && v["result"] == "logged_in" {
            last.clear();
            continue;
        }
        match v["ev"].as_str().unwrap_or("") {
            "repeat" if last == ev => n += v["repeat"].as_u64().unwrap_or(0) as usize,
            "repeat" => {}
            e => {
                n += usize::from(e == ev);
                last = e.to_string();
            }
        }
    }
    n
}

#[tokio::test]
async fn forwards_share_one_channel() {
    let t = over_relay().await;
    for _ in 0..3 {
        let (r, mut tcp) = t.pipe().await;
        assert_eq!(r, json!({"ok":true,"path":"relay"}));
        say_hi(&mut tcp).await;
    }
    let home = t.a.home.path();
    assert_eq!((count(home, "channel"), count(home, "trust")), (1, 1), "{:?}", log_events(home));
}

#[tokio::test]
async fn a_stale_fingerprint_the_key_vouches_for_keeps_the_channel() {
    // B's hosts.json remembers another fingerprint for A (A was reinstalled since): the key vouches
    // for the new one, as on every other path, and the channel stays.
    let t = over_relay().await;
    let stale = rapp_wire::Fp([0x12; 32]).to_string();
    let hosts = json!([{"id": t.a.id, "name": "a", "fp": stale}]);
    std::fs::write(t.b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let before = t.rig.streams();
    let (r, mut one) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut one).await;
    let (r, mut two) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut two).await;
    // The first forward was not cut by the second's request.
    say_hi(&mut one).await;
    let home = t.a.home.path();
    assert_eq!((count(home, "channel"), count(home, "channel_end"), count(home, "trust")), (1, 0, 1), "{:?}", log_events(home));
    drop((one, two));
    // The relay records a stream when it ends: close the channel, then it has seen just that one.
    t.b.svc.stop();
    streams_grow(&t.rig, before).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(t.rig.streams() - before, 1);
}

#[tokio::test]
async fn a_changed_hosts_entry_rebuilds_the_channel() {
    let t = over_relay().await;
    let (r, mut tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut tcp).await;
    // hosts.json now records A's fingerprint: what B knows A by changed since the channel was built.
    let hosts = json!([{"id": t.a.id, "name": "a", "fp": fp_of(&t.a).await}]);
    std::fs::write(t.b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    for _ in 0..2 {
        let (r, mut tcp) = t.pipe().await;
        assert_eq!(r, json!({"ok":true,"path":"relay"}));
        say_hi(&mut tcp).await;
    }
    let home = t.a.home.path();
    wait_log(home, "channel_end", |_| true).await;
    assert_eq!(count(home, "channel"), 2, "{:?}", log_events(home));
}

#[tokio::test]
async fn fifty_at_once_share_one_channel() {
    // The relay's default limits: 32 relayed streams per device, 60 connects a minute.
    let t = over_relay().await;
    let (ipc_port, token, to, port) = (t.b.svc.ipc_port, token_of(t.b.home.path()), format!("{}.rapp", t.a.id), t.port);
    let pipes: Vec<_> = (0..50)
        .map(|_| {
            let (token, to) = (token.clone(), to.clone());
            tokio::spawn(async move {
                let (r, mut tcp) = pipe(ipc_port, &token, &to, port).await;
                assert_eq!(r, json!({"ok":true,"path":"relay"}));
                say_hi(&mut tcp).await;
                tcp
            })
        })
        .collect();
    let mut open = Vec::new();
    for p in pipes {
        open.push(p.await.unwrap());
    }
    let home = t.a.home.path();
    assert_eq!(count(home, "channel"), 1, "{:?}", log_events(home));
    assert_eq!(count(home, "trust"), 1, "{:?}", log_events(home));
    t.rig.relay.as_ref().unwrap().audit().flush();
    let relayed = rapp_relay::audit::read(t.rig.data.path(), None, None, Some("relayed")).unwrap_or_default();
    assert!(!relayed.iter().any(|v| v["result"] == "limit"), "{relayed:?}");
}

#[tokio::test]
async fn half_close_survives_the_channel() {
    let t = over_relay().await;
    let (r, mut tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut tcp).await;
    // The second one goes on the channel the first has built.
    let (r, tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    let sent: Vec<u8> = (0..1 << 20).map(|i| (i % 251) as u8).collect();
    let got = echo_through(tcp, &sent).await;
    assert_eq!(got.len(), 1 << 20);
    assert!(got == sent, "the echo differs from what was sent");
    assert_eq!(count(t.a.home.path(), "channel"), 1);
}

#[tokio::test]
async fn unshare_cuts_only_that_port() {
    let (p1, _e1) = echo().await;
    let (p2, _e2) = echo().await;
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[p1, p2]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let (token, to) = (token_of(b.home.path()), format!("{}.rapp", a.id));
    let (r, mut one) = pipe(b.svc.ipc_port, &token, &to, p1).await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut one).await;
    let (r, mut two) = pipe(b.svc.ipc_port, &token, &to, p2).await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut two).await;
    assert_eq!(count(a.home.path(), "channel"), 1, "{:?}", log_events(a.home.path()));
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"unshare","port":p1})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(WAIT, one.read(&mut buf)).await.expect("p1 is cut in time");
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    // p2's forward on the same channel goes on, and p2 still opens new ones.
    say_hi(&mut two).await;
    let (r, mut three) = pipe(b.svc.ipc_port, &token, &to, p2).await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut three).await;
    assert_eq!(count(a.home.path(), "channel"), 1);
}

#[tokio::test]
async fn an_old_sharer_falls_back_once() {
    let (port, _echo) = echo().await;
    let rig = RelayRig::start().await;
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec![]), |o| o.channels = false).await;
    wait_status(&mut Ipc::open(&a.svc, a.home.path()).await, |s| s["relay"] == "connected").await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let (token, to) = (token_of(b.home.path()), format!("{}.rapp", a.id));
    for _ in 0..2 {
        let (r, mut tcp) = pipe(b.svc.ipc_port, &token, &to, port).await;
        assert_eq!(r, json!({"ok":true,"path":"relay"}));
        say_hi(&mut tcp).await;
    }
    // One try of a channel, then one stream for each forward.
    let home = a.home.path();
    assert_eq!((count(home, "trust"), count(home, "channel")), (3, 0), "{:?}", log_events(home));
}

#[tokio::test]
async fn a_dead_channel_is_rebuilt() {
    let mut t = over_relay().await;
    let (r, mut tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut tcp).await;
    t.rig.restart().await;
    for s in [&t.a, &t.b] {
        wait_status(&mut Ipc::open(&s.svc, s.home.path()).await, |st| st["relay"] == "connected").await;
    }
    let (r, mut tcp) = t.pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut tcp).await;
    let home = t.a.home.path();
    wait_log(home, "channel_end", |_| true).await;
    assert_eq!(count(home, "channel"), 2, "{:?}", log_events(home));
}

// ---- a device on the relay that misbehaves (port-sharing 1b, Task 5) ----

use std::sync::atomic::{AtomicUsize, Ordering};

/// A device on `rig` with an ID and identity of its own, trusting the relay's key: lookups are
/// answered, and each relayed stream is handed to `serve` with its number (from 0) on a task of
/// its own. Its ID, the streams so far, and what keeps it on the relay.
async fn fake_on_relay<F, Fut>(rig: &RelayRig, serve: F) -> (String, Arc<AtomicUsize>, (Endpoint, RelayConn))
where
    F: Fn(usize, Pipe, FakeA) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let id = "876543219".to_string();
    let me = Arc::new(rapp_wire::Identity::generate().unwrap());
    let (ep, conn) = relay_conn(rig, &me, &rig.key).await;
    conn.register(&id, &[], None).await.unwrap();
    let streams = Arc::new(AtomicUsize::new(0));
    let (pushes, n, key) = (conn.clone(), streams.clone(), Arc::new(rapp_wire::Key { relay: rig.key.relay, root: rig.key.root }));
    let fake = FakeA { id: id.clone(), me, key };
    tokio::spawn(async move {
        loop {
            match pushes.next_push().await {
                Ok(rapp_conn::relay::Pushed::Incoming { mut reply, .. }) => {
                    let _ = reply.write_all(b"{\"ok\":true}\n").await;
                    let _ = reply.flush().await;
                }
                Ok(rapp_conn::relay::Pushed::Relayed { stream, .. }) => {
                    tokio::spawn(serve(n.fetch_add(1, Ordering::SeqCst), stream, fake.clone()));
                }
                Ok(rapp_conn::relay::Pushed::Closed { .. }) | Err(_) => return,
                Ok(_) => {}
            }
        }
    });
    (id, streams, (ep, conn))
}

#[derive(Clone)]
struct FakeA {
    id: String,
    me: Arc<rapp_wire::Identity>,
    key: Arc<rapp_wire::Key>,
}

impl FakeA {
    /// TLS and the hello on a relayed stream, as a sharer answers them: the pipe is at the request.
    async fn greeted(&self, stream: Pipe) -> Pipe {
        let (mut pipe, facts) = rapp_conn::e2e_accept(stream, &self.me).await.unwrap();
        let home = tempfile::tempdir().unwrap();
        let hello = rapp_conn::Me { id: &self.id, name: "fake-a", key: Some(&self.key) };
        let paired = rapp_conn::Paired::broken(home.path());
        rapp_conn::hello_server(&mut pipe, &facts, &hello, &paired, &rapp_conn::Door { password: "", tries: &rapp_conn::Tries::new(), wrong_delay: std::time::Duration::ZERO, generation: 0 }).await.unwrap();
        pipe
    }

    /// `greeted`, and the request `mux` read: the pipe is at its reply.
    async fn asked_mux(&self, stream: Pipe) -> Pipe {
        let mut pipe = self.greeted(stream).await;
        assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "mux");
        pipe
    }

    /// `asked_mux`, answered as a sharer does; the channel.
    async fn channel(&self, stream: Pipe) -> (Mux, rapp_conn::mux::Incoming) {
        let mut pipe = self.asked_mux(stream).await;
        rapp_net::line::write_json(&mut pipe, &json!({"ok": true})).await.unwrap();
        let (r, w) = tokio::io::split(pipe);
        Mux::server(Box::new(r) as Reader, Box::new(w) as Writer)
    }
}

/// Answers a substream's request with `{"ok":true}` and keeps it open.
async fn answer_ok(mut s: rapp_conn::mux::MuxStream) {
    if read_json(&mut s).await.is_ok() {
        let _ = rapp_net::line::write_json(&mut s, &json!({"ok": true})).await;
        let mut rest = Vec::new();
        let _ = s.read_to_end(&mut rest).await;
    }
}

#[tokio::test]
async fn a_burst_shares_the_failure_of_its_channel() {
    // Online at the relay, and never a word of TLS: the channel's opening fails after
    // `REPLY_WAIT`, once for all the requests that waited for it.
    let rig = RelayRig::start().await;
    let held = Arc::new(std::sync::Mutex::new(Vec::new()));
    let keep = held.clone();
    let (id, streams, _a) = fake_on_relay(&rig, move |_, stream, _| {
        keep.lock().unwrap().push(stream);
        async {}
    })
    .await;
    let b = tempfile::tempdir().unwrap();
    let out = Arc::new(outbound(b.path()));
    let began = std::time::Instant::now();
    let wait = rapp_conn::dial::REPLY_WAIT;
    let all = tokio::time::timeout(wait * 2, burst(&out, &rig, &id, 4)).await.expect("the burst ends within about one REPLY_WAIT");
    assert_eq!(all, vec![Some("no reply".to_string()); 4]);
    assert!(began.elapsed() < wait + Duration::from_secs(10), "{:?}", began.elapsed());
    assert_eq!(streams.load(Ordering::SeqCst), 1);
    // One that comes after the failure tries afresh.
    let to = Target { id: &id, lan: &[], known: None };
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    let _ = tokio::time::timeout(Duration::from_secs(2), out.request(&via, &to, &Op::Ping)).await;
    assert_eq!(streams.load(Ordering::SeqCst), 2);
    out.close();
}

/// `n` requests at once from `out` to `id` over `rig`; their errors' texts (None: it got through).
async fn burst(out: &Arc<Outbound>, rig: &RelayRig, id: &str, n: usize) -> Vec<Option<String>> {
    let tries: Vec<_> = (0..n)
        .map(|_| {
            let (out, id, key) = (out.clone(), id.to_string(), rapp_wire::Key { relay: rig.key.relay, root: rig.key.root });
            let relay = rig.addr.clone();
            tokio::spawn(async move {
                let to = Target { id: &id, lan: &[], known: None };
                out.request(&Via { relay: Some(&relay), key: &key }, &to, &Op::Ping).await.err().map(|e| e.to_string())
            })
        })
        .collect();
    let mut got = Vec::new();
    for t in tries {
        got.push(t.await.unwrap());
    }
    got
}

#[tokio::test]
async fn a_burst_shares_a_channel_that_fails_once_open() {
    // TLS and the welcome, and `mux` refused: the channel is open (and gone on with) before it
    // fails, once for all the requests that went on it or waited for it.
    let rig = RelayRig::start().await;
    let (id, streams, _a) = fake_on_relay(&rig, |_, stream, fake| async move {
        let mut pipe = fake.asked_mux(stream).await;
        let _ = rapp_net::line::write_json(&mut pipe, &json!({"ok": false, "error": "busy"})).await;
        let mut rest = Vec::new();
        let _ = pipe.read_to_end(&mut rest).await;
    })
    .await;
    let b = tempfile::tempdir().unwrap();
    let out = Arc::new(outbound(b.path()));
    let all = tokio::time::timeout(rapp_conn::dial::REPLY_WAIT, burst(&out, &rig, &id, 4)).await.expect("in time");
    assert_eq!(all, vec![Some("busy".to_string()); 4]);
    assert_eq!(streams.load(Ordering::SeqCst), 1);
    out.close();
}

#[tokio::test]
async fn a_channel_cut_under_a_request_is_rebuilt_once() {
    // The first channel answers one request and is cut when the next one comes: the visitor did
    // not see it end before sending on it.
    let rig = RelayRig::start().await;
    let (id, streams, _a) = fake_on_relay(&rig, |n, stream, fake| async move {
        let (mux, mut incoming) = fake.channel(stream).await;
        let mut subs = 0;
        while let Some(s) = incoming.next().await {
            subs += 1;
            if n == 0 && subs == 2 {
                mux.close();
                return;
            }
            tokio::spawn(answer_ok(s));
        }
    })
    .await;
    let b = tempfile::tempdir().unwrap();
    let out = outbound(b.path());
    let to = Target { id: &id, lan: &[], known: None };
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    let first = out.request(&via, &to, &Op::Ping).await.unwrap();
    assert_eq!(first.reply, json!({"ok":true}));
    let second = out.request(&via, &to, &Op::Ping).await.unwrap();
    assert_eq!((second.reply, second.path), (json!({"ok":true}), "relay"));
    assert_eq!(second.fp, first.fp);
    assert_eq!(streams.load(Ordering::SeqCst), 2);
    out.close();
}

/// `v` as the reply on `pipe`, kept open until the visitor has gone.
async fn say(mut pipe: Pipe, v: Value) {
    let _ = rapp_net::line::write_json(&mut pipe, &v).await;
    let _ = pipe.read_to_end(&mut Vec::new()).await;
}

/// The text of the error (None: it got through) of a `term_cmd` `cmd` from `out` to `id` over `rig`.
async fn term_cmd(out: &Outbound, rig: &RelayRig, id: &str, cmd: &str) -> Option<String> {
    let op = Op::TermCmd { cmd: cmd.into(), caller: None, args: json!({}) };
    let to = Target { id, lan: &[], known: None };
    out.request(&Via { relay: Some(&rig.addr), key: &rig.key }, &to, &op).await.err().map(|e| e.to_string())
}

#[tokio::test]
async fn a_once_request_on_a_channel_that_is_cut_is_not_sent_again() {
    // The first channel answers the ping and is cut by the `term_cmd`, the second would answer it.
    for (cmd, error, times) in [("open", Some("unsure"), 1), ("ls", None, 2)] {
        let rig = RelayRig::start().await;
        let seen = Arc::new(AtomicUsize::new(0));
        let count = seen.clone();
        let (id, streams, _a) = fake_on_relay(&rig, move |n, stream, fake| {
            let count = count.clone();
            async move {
                let (mux, mut incoming) = fake.channel(stream).await;
                while let Some(mut s) = incoming.next().await {
                    if read_json(&mut s).await.unwrap()["op"] == "term_cmd" {
                        count.fetch_add(1, Ordering::SeqCst);
                        if n == 0 {
                            mux.close();
                            return;
                        }
                    }
                    tokio::spawn(say(Box::new(s), json!({"ok": true})));
                }
            }
        })
        .await;
        let b = tempfile::tempdir().unwrap();
        let out = outbound(b.path());
        let (to, via) = (Target { id: &id, lan: &[], known: None }, Via { relay: Some(&rig.addr), key: &rig.key });
        out.request(&via, &to, &Op::Ping).await.unwrap();
        assert_eq!(term_cmd(&out, &rig, &id, cmd).await.as_deref(), error, "{cmd}");
        assert_eq!((seen.load(Ordering::SeqCst), streams.load(Ordering::SeqCst)), (times, times), "{cmd}");
        out.close();
    }
}

#[tokio::test]
async fn a_once_request_to_an_older_device_goes_alone_and_once() {
    // `mux` is an unknown op, and what came behind it is not read; the request comes on the next stream.
    for (answers, error) in [(true, None), (false, Some("unsure"))] {
        let rig = RelayRig::start().await;
        let (id, streams, _a) = fake_on_relay(&rig, move |n, stream, fake| async move {
            if n == 0 {
                return say(fake.asked_mux(stream).await, json!({"ok": false, "error": "unknown op"})).await;
            }
            let mut pipe = fake.greeted(stream).await;
            assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "term_cmd");
            if answers {
                say(pipe, json!({"ok": true})).await;
            }
        })
        .await;
        let b = tempfile::tempdir().unwrap();
        let out = outbound(b.path());
        assert_eq!(term_cmd(&out, &rig, &id, "open").await.as_deref(), error, "{answers}");
        assert_eq!(streams.load(Ordering::SeqCst), 2, "{answers}");
        out.close();
    }
}

#[tokio::test]
async fn a_once_request_that_is_refused_says_why() {
    // On a channel, and alone to an older device: the hello is refused, so nothing was done.
    for older in [false, true] {
        let rig = RelayRig::start().await;
        let (id, _streams, _a) = fake_on_relay(&rig, move |n, stream, fake| async move {
            if older && n == 0 {
                return say(fake.asked_mux(stream).await, json!({"ok": false, "error": "unknown op"})).await;
            }
            let (mut pipe, _) = rapp_conn::e2e_accept(stream, &fake.me).await.unwrap();
            assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "hello");
            say(pipe, json!({"ok": false, "error": "password required"})).await;
        })
        .await;
        let b = tempfile::tempdir().unwrap();
        let out = outbound(b.path());
        assert_eq!(term_cmd(&out, &rig, &id, "open").await.as_deref(), Some("password required"), "{older}");
        out.close();
    }
}

// ---- forward pacing (port-sharing forward-pacing plan, Task 3) ----

/// A relay with A (sharing `port`, pacing as given) and B, both connected.
async fn pacing_pair(pacing: bool, port: u16) -> (RelayRig, TestService, TestService) {
    let rig = RelayRig::start().await;
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec![]), |o| o.pacing = pacing).await;
    wait_status(&mut Ipc::open(&a.svc, a.home.path()).await, |s| s["relay"] == "connected").await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = service_on_relay_with(&rig.addr, &rig.key, Some(vec![]), |_| {}).await;
    login(&a, b.home.path()).await;
    wait_status(&mut Ipc::open(&b.svc, b.home.path()).await, |s| s["relay"] == "connected").await;
    (rig, a, b)
}

/// B's forward to A's `port` through the relay, held open by the returned stream.
async fn held_forward(b: &TestService, a: &TestService, port: u16) -> tokio::net::TcpStream {
    let token = std::fs::read_to_string(b.home.path().join("ipc.token")).unwrap().trim().to_string();
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", b.svc.ipc_port)).await.unwrap();
    let cmd = json!({"cmd":"pipe","to":format!("{}.rapp", a.id),"port":port});
    tcp.write_all(format!("{}\n{cmd}\n", json!({"token": token})).as_bytes()).await.unwrap();
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        let mut one = [0u8; 1];
        assert_eq!(tokio::time::timeout(WAIT, tcp.read(&mut one)).await.unwrap().unwrap(), 1);
        line.push(one[0]);
    }
    let reply: Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(reply, json!({"ok":true,"path":"relay"}));
    tcp
}

/// A session on A from another device, through the relay, up to `ok\n`.
async fn a_session(rig: &RelayRig, a: &TestService) -> (Pipe, Visitor, rapp_conn::relay::RelayConn) {
    let v = visitor();
    let (_ep, conn) = relay_conn(rig, &v.id, &rig.key).await;
    let mut s = relayed_request(&conn, &v.id, &a.id, &rig.key, json!({"op":"open","app":"com.example.echo"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut s)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    s.write_all(format!("{}\n", r["token"].as_str().unwrap()).as_bytes()).await.unwrap();
    let mut ok = [0u8; 3];
    tokio::time::timeout(WAIT, s.read_exact(&mut ok)).await.unwrap().unwrap();
    assert_eq!(&ok, b"ok\n");
    (s, v, conn)
}

fn pace_lines(a: &TestService) -> Vec<Value> {
    log_events(a.home.path()).into_iter().filter(|v| v["ev"] == "pace").collect()
}

#[tokio::test]
async fn a_session_turns_pacing_on_and_off() {
    let (port, _echo) = echo().await;
    let (rig, a, b) = pacing_pair(true, port).await;
    let _fwd = held_forward(&b, &a, port).await;
    let (s, _v, _conn) = a_session(&rig, &a).await;
    let on = wait_log(a.home.path(), "pace", |v| v["on"] == true).await;
    assert!(on["kbps"].as_u64().unwrap() >= 256, "{on}");
    assert!(on["base_ms"].is_u64(), "{on}");
    drop(s);
    let off = wait_log(a.home.path(), "pace", |v| v["on"] == false).await;
    assert!(off["secs"].is_u64() && off["kbps"].is_u64(), "{off}");
}

/// 1 MiB: at the floor (256 kbit/s) 33 s, and still about 6 s ramping up from it at 5% a tick (9.5 s measured for 4 MiB).
const BULK: usize = 1 << 20;
/// What a forward that is not held back moves BULK in, here, with room for a busy machine.
const UNPACED: Duration = Duration::from_secs(3);

/// A local port that sends `n` bytes of 7 to whoever connects.
async fn source(n: usize) -> (u16, tokio::task::JoinHandle<()>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let task = tokio::spawn(async move {
        while let Ok((mut tcp, _)) = l.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(&vec![7u8; n]).await;
                let _ = tcp.shutdown().await;
            });
        }
    });
    (port, task)
}

/// BULK through `pipe` to the echo and back: how long, from the first byte written to the last read.
async fn echo_bulk<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(pipe: S) -> Duration {
    let (mut r, mut w) = tokio::io::split(pipe);
    let t = std::time::Instant::now();
    let writer = tokio::spawn(async move { w.write_all(&vec![7u8; BULK]).await.unwrap() });
    let mut got = vec![0u8; BULK];
    tokio::time::timeout(Duration::from_secs(60), r.read_exact(&mut got)).await.unwrap().unwrap();
    writer.await.unwrap();
    assert!(got.iter().all(|&b| b == 7));
    t.elapsed()
}

/// 峻哥 2026-12-31「转发免限速」: the phone with a terminal open through the relay turned pacing on, and its own forward
/// (the 8101 it listens to speech on) was held at 256 kbit/s. With pacing on for that session, a forward from the same
/// device, on its own stream, runs at full speed (pace-fair).
#[tokio::test]
async fn a_forward_from_the_device_with_a_session_is_not_paced() {
    let (source_port, _source) = source(BULK).await;
    let (rig, a, _b) = pacing_pair(true, source_port).await;
    let (_s, v, conn) = a_session(&rig, &a).await;
    let on = wait_log(a.home.path(), "pace", |v| v["on"] == true).await;
    assert!(on["kbps"].as_u64().unwrap() >= 256, "{on}");
    // One way, A to the device (the way pacing holds back): an echo both ways on a lone relayed stream sometimes stalls,
    // with pacing off too (pace-fair report §5).
    let mut pipe = relayed_request(&conn, &v.id, &a.id, &rig.key, json!({"op":"forward","port":source_port})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let t = std::time::Instant::now();
    let mut got = vec![0u8; BULK];
    tokio::time::timeout(Duration::from_secs(60), pipe.read_exact(&mut got)).await.unwrap().unwrap();
    let took = t.elapsed();
    assert!(got.iter().all(|&b| b == 7));
    println!("took {took:?}");
    assert!(took < UNPACED, "{BULK} bytes took {took:?} with pacing on");
    assert_eq!(pace_lines(&a).last().unwrap()["on"], true, "the session still paces");
}

/// The same through a channel from that device: the channel and its forwards are not paced either.
#[tokio::test]
async fn a_channel_from_the_device_with_a_session_is_not_paced() {
    let (port, _echo) = echo().await;
    let (rig, a, _b) = pacing_pair(true, port).await;
    let (_s, v, conn) = a_session(&rig, &a).await;
    wait_log(a.home.path(), "pace", |v| v["on"] == true).await;
    let mut pipe = relayed_request(&conn, &v.id, &a.id, &rig.key, json!({"op":"mux"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r, json!({"ok":true}));
    let (r, w) = tokio::io::split(pipe);
    let mux = Mux::client(async move { Ok(Box::new(r) as Reader) }, Box::new(w) as Writer);
    let (r, s) = sub_request(&mux, json!({"op":"forward","port":port})).await;
    assert_eq!(r["ok"], true, "{r}");
    let took = echo_bulk(s).await;
    println!("took {took:?}");
    assert!(took < UNPACED, "{BULK} bytes took {took:?} with pacing on");
}

/// Another device's forward (B's `rapp pipe`, a channel) while a session paces A: full speed too.
#[tokio::test]
async fn another_devices_forward_is_not_paced_by_a_session() {
    let (port, _echo) = echo().await;
    let (rig, a, b) = pacing_pair(true, port).await;
    let fwd = held_forward(&b, &a, port).await;
    let (_s, _v, _conn) = a_session(&rig, &a).await;
    wait_log(a.home.path(), "pace", |v| v["on"] == true).await;
    let took = echo_bulk(fwd).await;
    println!("took {took:?}");
    assert!(took < UNPACED, "{BULK} bytes took {took:?} with pacing on");
}

#[tokio::test]
async fn a_failed_open_does_not_leave_pacing_on() {
    let (port, _echo) = echo().await;
    let (rig, a, _b) = pacing_pair(true, port).await;
    // The worker refuses to start: the open fails.
    std::fs::write(a.bins.path().join("perms"), r#"{"screen_recording":false,"accessibility":true}"#).unwrap();
    let v = visitor();
    let (_ep, conn) = relay_conn(&rig, &v.id, &rig.key).await;
    let mut s = relayed_request(&conn, &v.id, &a.id, &rig.key, json!({"op":"open","app":"com.example.echo"})).await;
    let r = tokio::time::timeout(WAIT, read_json(&mut s)).await.unwrap().unwrap();
    assert_eq!(r["ok"], false, "{r}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let lines = pace_lines(&a);
    if let Some(last) = lines.last() {
        assert_eq!(last["on"], false, "pacing left on: {lines:?}");
    }
}

#[tokio::test]
async fn pacing_off_logs_nothing() {
    let (port, _echo) = echo().await;
    let (rig, a, b) = pacing_pair(false, port).await;
    let _fwd = held_forward(&b, &a, port).await;
    let (s, _v, _conn) = a_session(&rig, &a).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    drop(s);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(pace_lines(&a).is_empty(), "{:?}", pace_lines(&a));
}

// ---- back on the LAN while a channel is busy (fix/forward-lan) ----

/// A UDP relay in front of `to` that passes packets while it is open and drops them while it is shut: a LAN that
/// goes away and comes back at the same address. One visitor at a time.
struct Gate {
    addr: std::net::SocketAddr,
    open: Arc<std::sync::atomic::AtomicBool>,
    task: JoinHandle<()>,
}

impl Gate {
    async fn shut_before(to: std::net::SocketAddr) -> Gate {
        let outside = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let inside = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        inside.connect(to).await.unwrap();
        let addr = outside.local_addr().unwrap();
        let open = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let is_open = open.clone();
        let task = tokio::spawn(async move {
            let (mut a, mut b) = (vec![0u8; 65536], vec![0u8; 65536]);
            let mut visitor = None;
            loop {
                tokio::select! {
                    r = outside.recv_from(&mut a) => {
                        let Ok((n, from)) = r else { return };
                        if is_open.load(std::sync::atomic::Ordering::SeqCst) {
                            visitor = Some(from);
                            let _ = inside.send(&a[..n]).await;
                        }
                    }
                    r = inside.recv(&mut b) => {
                        let Ok(n) = r else { continue };
                        if let Some(v) = visitor.filter(|_| is_open.load(std::sync::atomic::Ordering::SeqCst)) {
                            let _ = outside.send_to(&b[..n], v).await;
                        }
                    }
                }
            }
        });
        Gate { addr, open, task }
    }

    fn set(&self, open: bool) {
        self.open.store(open, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Writes "hi" on a forward to the echo and reads it back.
async fn hi(pipe: &mut Pipe) {
    pipe.write_all(b"hi").await.unwrap();
    pipe.flush().await.unwrap();
    let mut got = [0u8; 2];
    tokio::time::timeout(WAIT, pipe.read_exact(&mut got)).await.expect("the echo comes in time").unwrap();
    assert_eq!(&got, b"hi");
}

/// Pings from `out` until one goes by `path`, within `within`; the paths on the way.
async fn until_path(out: &Outbound, via: &Via<'_>, to: &Target<'_>, path: &str, within: Duration) -> Vec<&'static str> {
    let deadline = tokio::time::Instant::now() + within;
    let mut went = Vec::new();
    loop {
        let sent = out.request(via, to, &Op::Ping).await.unwrap();
        went.push(sent.path);
        if sent.path == path {
            return went;
        }
        assert!(tokio::time::Instant::now() < deadline, "never by {path}: {went:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A forward kept open holds the channel (it never idles out), and the LAN, away when it was opened, answers again:
/// the requests after go on the LAN, the forward on the channel runs on. The LAN goes away again: back on the channel.
#[tokio::test]
async fn a_busy_channel_gives_way_to_the_lan_when_it_answers_again() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = tempfile::tempdir().unwrap();
    login(&a, b.path()).await;
    let out = outbound(b.path()).with_lan_every(Duration::from_millis(300));
    let gate = Gate::shut_before(a_addr(&a.svc)).await;
    let lan = [gate.addr.to_string()];
    let to = Target { id: &a.id, lan: &lan, known: None };
    let via = Via { relay: Some(&rig.addr), key: &rig.key };
    let old = out.request(&via, &to, &Op::Forward { port }).await.unwrap();
    assert_eq!((&old.reply["ok"], old.path), (&json!(true), "relay"), "{}", old.reply);
    let mut old = old.pipe;
    hi(&mut old).await;

    gate.set(true);
    let went = until_path(&out, &via, &to, "lan", WAIT).await;
    assert_eq!(went[0], "relay", "{went:?}");
    let new = out.request(&via, &to, &Op::Forward { port }).await.unwrap();
    assert_eq!((&new.reply["ok"], new.path), (&json!(true), "lan"), "{}", new.reply);
    let mut new = new.pipe;
    hi(&mut new).await;
    hi(&mut old).await;

    // A request on the LAN link that does not answer waits `REPLY_WAIT`, then goes on the channel.
    gate.set(false);
    until_path(&out, &via, &to, "relay", rapp_conn::dial::REPLY_WAIT + WAIT * 2).await;
    hi(&mut old).await;
    out.close();
}

/// B reaches A on its channel and A's LAN answers again, but the next try is `LAN_EVERY` away; a hello from A that
/// comes in on B's LAN has B try at once. Through two services, as on the computers.
#[tokio::test]
async fn a_hello_from_the_device_on_the_lan_has_the_lan_tried_at_once() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let a = a_on_relay(&rig, Some(vec![])).await;
    assert_eq!(ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[port]})).await["ok"], true);
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    login(&b, a.home.path()).await;
    let gate = Gate::shut_before(a_addr(&a.svc)).await;
    common::devices::lists(b.home.path(), &a.id, &[gate.addr.to_string()]);
    let to_a = format!("{}.rapp", a.id);
    let token = token_of(b.home.path());
    let b_pipe = || pipe(b.svc.ipc_port, &token, &to_a, port);
    let (r, mut old) = b_pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}));
    say_hi(&mut old).await;
    gate.set(true);
    let (r, _second) = b_pipe().await;
    assert_eq!(r, json!({"ok":true,"path":"relay"}), "the LAN was tried again before LAN_EVERY");

    // A asks B something on B's LAN.
    let out = outbound(a.home.path()).with_id(a.id.clone());
    let lan = [a_addr(&b.svc).to_string()];
    let sent = out.request(&Via { relay: None, key: &rig.key }, &Target { id: &b.id, lan: &lan, known: None }, &Op::Ping).await.unwrap();
    assert_eq!(sent.path, "lan");

    let deadline = tokio::time::Instant::now() + WAIT;
    let mut went = Vec::new();
    loop {
        let (r, mut tcp) = b_pipe().await;
        went.push(r["path"].clone());
        if r["path"] == "lan" {
            say_hi(&mut tcp).await;
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "never on the LAN: {went:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(went.len() < 10, "{went:?}");
    say_hi(&mut old).await;
    out.close();
}
