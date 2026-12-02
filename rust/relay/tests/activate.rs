//! The activation entry on the TCP port (spec 2026-12-03 relay multi-user §8.6, §21 "relay（M1）").

mod common;

use std::time::{Duration, Instant};

use common::*;
use rapp_wire::Key;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

fn line(v: Value) -> Vec<u8> {
    let mut b = v.to_string().into_bytes();
    b.push(b'\n');
    b
}

/// Reads to the end; None if the relay did not close within `WAIT`.
async fn read_all(st: &mut TcpStream) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    timeout(WAIT, st.read_to_end(&mut out)).await.ok()?.ok()?;
    Some(out)
}

async fn invited(r: &TestRelay) -> (String, String, String) {
    let t = new_tenant();
    let (id, seal) = new_activation();
    assert_eq!(admin(r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal})).await["ok"], true);
    (t, id, seal)
}

#[tokio::test]
async fn activation_installs_the_key_and_answers_with_a_proof() {
    let r = start_relay_without_key(|_| {}).await;
    let (t, id, seal) = invited(&r).await;
    let k = Key::new_for_relay(&r.relay.fp);
    let b = seal_box(&seal, &id, &key_hash_bytes(&k));
    let v = activate(&r, &id, &b).await.unwrap();
    let seal_b: [u8; 32] = data_encoding::HEXLOWER.decode(seal.as_bytes()).unwrap().try_into().unwrap();
    assert_eq!(v, json!({"ok": true, "proof": rapp_relay::activate::proof(&seal_b, &id)}));
    // The page retries the same box after a lost reply: same answer.
    assert_eq!(activate(&r, &id, &b).await.unwrap(), v);
    // Another key for the same code: invalid, the first one stays.
    let other = seal_box(&seal, &id, &key_hash_bytes(&Key::new_for_relay(&r.relay.fp)));
    assert_eq!(activate(&r, &id, &other).await.unwrap(), json!({"ok": false, "error": "invalid"}));
    let join = std::fs::read_to_string(r.data.path().join(format!("users/{t}/join"))).unwrap();
    assert_eq!(join.trim(), hex(&key_hash_bytes(&k)));
    assert_eq!(FakeDevice::dial(&r).await.enroll(&k).await["ok"], true);
    let lines = rapp_relay::audit::read_in(r.data.path(), Some(&t), None, None, Some("activate")).unwrap();
    assert_eq!(lines[0]["result"], "ok");
    assert!(lines[0]["from"].as_str().unwrap().starts_with("127.0.0.1:"));
}

#[tokio::test]
async fn every_wrong_request_gets_the_same_invalid_and_nothing_changes() {
    let r = start_relay_without_key(|_| {}).await;
    let (t, id, seal) = invited(&r).await;
    let k = key_hash_bytes(&Key::new_for_relay(&r.relay.fp));
    let good = seal_box(&seal, &id, &k);
    let mut flipped = data_encoding::BASE64URL_NOPAD.decode(good.as_bytes()).unwrap();
    flipped[20] ^= 1;
    let flipped = data_encoding::BASE64URL_NOPAD.encode(&flipped);
    let (other_id, other_seal) = new_activation();
    let cases = [
        (other_id.clone(), seal_box(&other_seal, &other_id, &k)), // an id nobody has
        (id.clone(), seal_box(&other_seal, &id, &k)),             // the wrong seal
        (id.clone(), flipped),                                    // a changed byte
        (id.clone(), seal_box(&seal, &other_id, &k)),             // sealed for another id
        (id.clone(), "AAAA".into()),                              // too short
    ];
    let mut times = Vec::new();
    for (i, b) in &cases {
        let t0 = Instant::now();
        assert_eq!(activate(&r, i, b).await, Some(json!({"ok": false, "error": "invalid"})), "{i} {b}");
        times.push(t0.elapsed());
    }
    assert!(times.iter().all(|d| *d < Duration::from_millis(300)), "{times:?}");
    assert_eq!(admin(&r, json!({"cmd": "tenant_get", "tenant": t})).await["state"], "pending");
    let invalid = audit_lines(&r, "activate");
    assert_eq!(invalid.len(), cases.len());
    assert!(invalid.iter().all(|l| l["result"] == "invalid" && l.get("tenant").is_none()), "{invalid:?}");
    // Still works after all that.
    assert_eq!(activate(&r, &id, &good).await.unwrap()["ok"], true);
}

#[tokio::test]
async fn malformed_lines_are_bad_requests() {
    let r = start_relay_without_key(|_| {}).await;
    let (_, id, seal) = invited(&r).await;
    let b = seal_box(&seal, &id, &[1; 32]);
    let addr = r.relay.tcp_addr.unwrap();
    for req in [
        b"{}\n".to_vec(),
        b"{not json\n".to_vec(),
        line(json!({"op": "activate", "id": id})),
        line(json!({"op": "other", "id": id, "box": b})),
        line(json!({"op": "activate", "id": id, "box": b, "extra": 1})),
        line(json!({"op": "activate", "id": id.to_uppercase(), "box": b})),
        line(json!({"op": "activate", "id": 5, "box": b})),
    ] {
        assert_eq!(tcp_line(addr, &req).await, Some(json!({"ok": false, "error": "bad request"})), "{}", String::from_utf8_lossy(&req));
    }
    // A line longer than 512 bytes: bad request, and nothing read past it.
    let mut long = format!("{{\"op\":\"activate\",\"id\":\"{id}\",\"box\":\"").into_bytes();
    long.resize(600, b'A');
    long.extend_from_slice(b"\"}\n");
    assert_eq!(tcp_line(addr, &long).await, Some(json!({"ok": false, "error": "bad request"})));
}

#[tokio::test]
async fn silence_or_a_slow_line_is_cut_off_after_3_s() {
    let r = start_relay_without_key(|_| {}).await;
    let addr = r.relay.tcp_addr.unwrap();
    // Nothing at all.
    let t0 = Instant::now();
    let mut st = TcpStream::connect(addr).await.unwrap();
    assert_eq!(read_all(&mut st).await, Some(vec![]));
    let e = t0.elapsed();
    assert!(e >= Duration::from_millis(2900) && e < Duration::from_secs(5), "{e:?}");
    // The first byte, then the rest too slowly: the 3 s count from the start.
    let t0 = Instant::now();
    let mut st = TcpStream::connect(addr).await.unwrap();
    st.write_all(b"{").await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    st.write_all(b"\"op\"").await.unwrap();
    assert_eq!(read_all(&mut st).await, Some(vec![]));
    let e = t0.elapsed();
    assert!(e >= Duration::from_millis(2900) && e < Duration::from_secs(5), "{e:?}");
}

#[tokio::test]
async fn other_first_bytes_are_closed_at_once() {
    let r = start_relay_without_key(|_| {}).await;
    let addr = r.relay.tcp_addr.unwrap();
    for first in [&b"GET / HTTP/1.1\r\n\r\n"[..], b"\x00", b"SSH-2.0-x\r\n"] {
        let t0 = Instant::now();
        let mut st = TcpStream::connect(addr).await.unwrap();
        st.write_all(first).await.unwrap();
        let got = read_all(&mut st).await;
        assert!(got.is_none_or(|b| b.is_empty()));
        assert!(t0.elapsed() < Duration::from_secs(1));
    }
}

#[tokio::test]
async fn the_per_source_rate_answers_busy() {
    let r = start_relay_without_key(|_| {}).await;
    let (other_id, other_seal) = new_activation();
    let b = seal_box(&other_seal, &other_id, &[1; 32]);
    let mut busy = 0;
    for _ in 0..61 {
        let v = activate(&r, &other_id, &b).await.unwrap();
        if v["error"] == "busy" {
            busy += 1;
        } else {
            assert_eq!(v["error"], "invalid");
        }
    }
    assert_eq!(busy, 1);
}

#[tokio::test]
async fn an_allow_list_turns_other_sources_away() {
    let r = start_relay_without_key(|c| c.activate.allow = vec!["10.0.0.0/8".parse().unwrap()]).await;
    let (_, id, seal) = invited(&r).await;
    let mut st = TcpStream::connect(r.relay.tcp_addr.unwrap()).await.unwrap();
    st.write_all(&line(json!({"op": "activate", "id": id, "box": seal_box(&seal, &id, &[1; 32])}))).await.unwrap();
    assert!(read_all(&mut st).await.is_none_or(|b| b.is_empty()));
    let r = start_relay_without_key(|c| c.activate.allow = vec!["127.0.0.0/8".parse().unwrap()]).await;
    let (_, id, seal) = invited(&r).await;
    assert_eq!(activate(&r, &id, &seal_box(&seal, &id, &[1; 32])).await.unwrap()["ok"], true);
}

#[tokio::test]
async fn an_expired_link_is_invalid() {
    let r = start_relay_without_key(|_| {}).await;
    let (t, id, seal) = invited(&r).await;
    // Rewrite the expiry into the past, as the clock would.
    let path = r.data.path().join(format!("users/{t}/activation"));
    let mut a: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    a["expires"] = json!("2000-01-01T00:00:00Z");
    std::fs::write(&path, a.to_string()).unwrap();
    let r = r.restart().await;
    assert_eq!(activate(&r, &id, &seal_box(&seal, &id, &[1; 32])).await.unwrap()["error"], "invalid");
    let g = admin(&r, json!({"cmd": "tenant_get", "tenant": t})).await;
    assert_eq!(g["state"], "pending");
}

#[tokio::test]
async fn tcp_off_means_no_port() {
    let r = start_relay_without_key(|c| c.tcp = None).await;
    assert!(r.relay.tcp_addr.is_none());
    let info = admin(&r, json!({"cmd": "info"})).await;
    assert_eq!((info["tcp"].as_str(), info["tcp_relay"].as_bool()), (Some("off"), Some(false)));
}
