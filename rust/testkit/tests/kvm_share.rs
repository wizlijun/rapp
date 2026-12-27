//! KVM shares, the sharing side (rapp-edge design §4): a forward to one says the device's addresses; `kvm_udp`
//! passes the checkpoint as a forward does, only for a KVM share, one at a time, and carries datagrams to this
//! device's own addresses only; the visitor's note marks the share.

mod common;
use common::sharing::*;
use common::*;

use rapp_conn::Pipe;
use serde_json::{json, Value};
use std::net::{Ipv4Addr, SocketAddrV4};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UdpSocket;

async fn frame(p: &mut Pipe, to: SocketAddrV4, data: &[u8]) {
    let mut f = ((6 + data.len()) as u16).to_be_bytes().to_vec();
    f.extend_from_slice(&to.ip().octets());
    f.extend_from_slice(&to.port().to_be_bytes());
    f.extend_from_slice(data);
    p.write_all(&f).await.unwrap();
    p.flush().await.unwrap();
}

async fn read_frame(p: &mut Pipe) -> (SocketAddrV4, Vec<u8>) {
    let mut n = [0u8; 2];
    tokio::time::timeout(WAIT, p.read_exact(&mut n)).await.unwrap().unwrap();
    let mut rest = vec![0u8; u16::from_be_bytes(n) as usize];
    p.read_exact(&mut rest).await.unwrap();
    let a = SocketAddrV4::new(Ipv4Addr::new(rest[0], rest[1], rest[2], rest[3]), u16::from_be_bytes([rest[4], rest[5]]));
    (a, rest[6..].to_vec())
}

fn kvm_udp(port: u16) -> Value {
    json!({"op": "kvm_udp", "port": port})
}

#[tokio::test]
async fn a_forward_to_a_kvm_share_says_the_devices_addresses_and_a_plain_one_does_not() {
    let (port, _echo) = echo().await;
    let (plain, _echo2) = echo().await;
    let (a, key) = sharing(json!([{"port": port, "proto": "kvm"}, {"port": plain}])).await;
    let b = visitor();
    let (r, _, _conn) = forward(&a, &key, &b, port).await;
    assert_eq!(r["ok"], true, "{r}");
    let addrs = r["kvm"]["addrs"].as_array().expect("addresses");
    assert!(addrs.iter().all(|a| a.as_str().unwrap().parse::<Ipv4Addr>().is_ok()), "{r}");
    let (r, _, _conn) = forward(&a, &key, &b, plain).await;
    assert_eq!(r, json!({"ok": true}));
    // The visitor's list says what it speaks; it is a web page.
    let (r, _, _conn) = ask(&a, &key, &b, json!({"op": "list_shares"})).await;
    let item = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == port).cloned().unwrap();
    assert_eq!(item["proto"], "kvm", "{r}");
}

#[tokio::test]
async fn kvm_udp_is_only_for_a_kvm_share_that_is_shared_with_the_caller() {
    let (kvm, _e1) = echo().await;
    let (web, _e2) = echo().await;
    let other = rapp_wire::Fp([7; 32]).to_string();
    let (mine, _e3) = echo().await;
    let (a, key) = sharing(json!([{"port": kvm, "proto": "kvm"}, {"port": web}, {"port": mine, "proto": "kvm", "allow": [other]}])).await;
    let b = visitor();
    let (r, _, _c) = ask(&a, &key, &b, kvm_udp(9)).await;
    assert_eq!(r, json!({"ok": false, "error": "not shared"}));
    let (r, _, _c) = ask(&a, &key, &b, kvm_udp(web)).await;
    assert_eq!(r, json!({"ok": false, "error": "not kvm"}));
    let (r, _, _c) = ask(&a, &key, &b, kvm_udp(mine)).await;
    assert_eq!(r, json!({"ok": false, "error": "not allowed"}));
    let (r, _, _c) = ask(&a, &key, &b, kvm_udp(kvm)).await;
    assert_eq!(r, json!({"ok": true}));
}

#[tokio::test]
async fn one_session_at_a_time_and_the_next_one_after_it_ends() {
    let (kvm, _e) = echo().await;
    let (a, key) = sharing(json!([{"port": kvm, "proto": "kvm"}])).await;
    let b = visitor();
    let (r, first, c1) = ask(&a, &key, &b, kvm_udp(kvm)).await;
    assert_eq!(r, json!({"ok": true}));
    let (r, _, _c) = ask(&a, &key, &b, kvm_udp(kvm)).await;
    assert_eq!(r, json!({"ok": false, "error": "busy"}));
    drop(first);
    drop(c1);
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let (r, _, _c) = ask(&a, &key, &b, kvm_udp(kvm)).await;
        if r == json!({"ok": true}) {
            break;
        }
        assert!(tokio::time::Instant::now() < end, "still {r}");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn datagrams_go_to_the_devices_own_address_and_back_but_nowhere_else() {
    let (kvm, _e) = echo().await;
    let (a, key) = sharing(json!([{"port": kvm, "proto": "kvm"}])).await;
    let b = visitor();
    let (r, mut s, _c) = ask(&a, &key, &b, kvm_udp(kvm)).await;
    assert_eq!(r, json!({"ok": true}));
    // Loopback is not one of the addresses a candidate carries: refused, nothing comes back.
    let lo = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let lo_at = SocketAddrV4::new(Ipv4Addr::LOCALHOST, lo.local_addr().unwrap().port());
    frame(&mut s, lo_at, b"nope").await;
    let mut buf = [0u8; 64];
    assert!(tokio::time::timeout(std::time::Duration::from_millis(500), lo.recv_from(&mut buf)).await.is_err());
    // An address of this machine's own (when it has one besides loopback): there and back.
    let Some(ip) = rapp_net::addr::local_ipv4s().into_iter().next() else {
        eprintln!("no address besides loopback: the round trip is not tested here");
        return;
    };
    let pion = UdpSocket::bind((ip, 0)).await.unwrap();
    let at = SocketAddrV4::new(ip, pion.local_addr().unwrap().port());
    frame(&mut s, at, b"binding-request").await;
    let (n, from) = tokio::time::timeout(WAIT, pion.recv_from(&mut buf)).await.unwrap().unwrap();
    assert_eq!(&buf[..n], b"binding-request");
    pion.send_to(b"binding-response", from).await.unwrap();
    let (src, data) = read_frame(&mut s).await;
    assert_eq!((src, data.as_slice()), (at, &b"binding-response"[..]));
}

#[tokio::test]
async fn an_unrecognized_signaling_marks_the_share_until_a_recognized_one() {
    let (kvm, _e) = echo().await;
    let (a, key) = sharing(json!([{"port": kvm, "proto": "kvm"}])).await;
    let b = visitor();
    let listed = |r: &Value| r["shares"].as_array().unwrap().iter().find(|s| s["port"] == kvm).cloned().unwrap();
    let (r, mut s, c) = ask(&a, &key, &b, kvm_udp(kvm)).await;
    assert_eq!(r, json!({"ok": true}));
    frame(&mut s, SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0), br#"{"kvm":"unknown","version":"0.6.0"}"#).await;
    let end = tokio::time::Instant::now() + WAIT;
    let item = loop {
        let (r, _, _c) = ask(&a, &key, &b, json!({"op": "list_shares"})).await;
        let item = listed(&r);
        if item.get("warn").is_some() || tokio::time::Instant::now() > end {
            break item;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(item["warn"], "视频可能连不上（JetKVM 0.6.0 的信令认不出）", "{item}");
    // The stream stays open, as a session's does: dropping it now would reset it, note and all.
    frame(&mut s, SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0), br#"{"kvm":"ok","version":"0.5.6"}"#).await;
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let (r, _, _c) = ask(&a, &key, &b, json!({"op": "list_shares"})).await;
        if listed(&r).get("warn").is_none() {
            break;
        }
        assert!(tokio::time::Instant::now() < end, "still marked: {r}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    drop((s, c));
}
