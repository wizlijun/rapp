//! The public relay's limits (spec 2026-12-27 public relay §3.1): TLS only, the longest stream, and
//! each tenant's pace and bytes per 24 hours.
mod common;

use std::time::{Duration, Instant};

use common::*;
use rapp_wire::line::read_json;
use rapp_wire::tls::{self, BiStream};
use rapp_wire::Identity;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::time::timeout;

const A_ID: &str = "123456789";
const C_ID: &str = "987654321";

async fn host(d: FakeDevice, id: &str) -> FakeDevice {
    assert_eq!(d.register(id, &[]).await, json!({"ok": true, "id": id}));
    d
}

async fn reply(st: &mut BufReader<BiStream>) -> Value {
    timeout(WAIT, read_json(st, 8192)).await.expect("a reply within WAIT").expect("a reply line")
}

/// Reads until the stream ends or fails; what arrived first.
async fn drain<R: AsyncRead + Unpin>(r: &mut R) -> Vec<u8> {
    let mut got = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match timeout(WAIT * 2, r.read(&mut buf)).await.expect("the stream ends within WAIT") {
            Ok(0) | Err(_) => return got,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
}

/// The `limit` audit records with `what`, waiting (within WAIT) until there is one.
async fn limit_lines(r: &TestRelay, what: &str) -> Vec<Value> {
    let t = Instant::now();
    loop {
        let lines: Vec<Value> = audit_lines(r, "limit").into_iter().filter(|l| l["what"] == what).collect();
        if !lines.is_empty() || t.elapsed() > WAIT {
            return lines;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// End-to-end TLS from `client` over `up` to `server` over `down`, then `n` bytes through it.
async fn tls_through<U, D>(up: U, down: D, client: &Identity, server: &Identity, n: usize) -> usize
where
    U: AsyncRead + AsyncWrite + Unpin + Send,
    D: AsyncRead + AsyncWrite + Unpin + Send,
{
    let acc = tokio_rustls::TlsAcceptor::from(tls::e2e_server(server).unwrap());
    let con = tokio_rustls::TlsConnector::from(tls::e2e_client(client).unwrap());
    let name = rustls::pki_types::ServerName::try_from(tls::SNI).unwrap();
    let (c, s) = timeout(WAIT, async { tokio::join!(con.connect(name, up), acc.accept(down)) }).await.unwrap();
    let (mut c, mut s) = (c.unwrap(), s.unwrap());
    let data: Vec<u8> = (0..n).map(|i| (i * 7) as u8).collect();
    let want = data.clone();
    let send = async move {
        c.write_all(&data).await.unwrap();
        c.shutdown().await.unwrap();
    };
    let recv = async move {
        let mut got = Vec::new();
        s.read_to_end(&mut got).await.unwrap();
        assert!(got == want, "bytes differ");
        got.len()
    };
    let ((), got) = timeout(WAIT * 4, async { tokio::join!(send, recv) }).await.unwrap();
    got
}

#[tokio::test]
async fn tls_only_relays_real_tls() {
    let r = start_relay(|c| c.limits.relay_tls_only = true).await;
    let (ida, idb) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let mut a = host(FakeDevice::enrolled_as(&r, same_identity(&ida)).await, A_ID).await;
    let b = FakeDevice::enrolled_as(&r, same_identity(&idb)).await;
    let up = b.relay_to(A_ID).await.unwrap();
    let (_, _, down) = a.next_relayed().await;
    assert_eq!(tls_through(up, down, &idb, &ida, 1 << 20).await, 1 << 20);
    assert!(audit_lines(&r, "limit").is_empty());
}

#[tokio::test]
async fn tls_only_cuts_plain_bytes_before_they_reach_the_target() {
    let r = start_relay(|c| c.limits.relay_tls_only = true).await;
    let mut a = host(FakeDevice::enrolled(&r).await, A_ID).await;
    let b = FakeDevice::enrolled(&r).await;
    let mut on_b = b.relay_to_with(A_ID, b"GET / HTTP/1.1\r\nHost: example.com\r\n\r\n").await.unwrap();
    assert!(drain(&mut on_b).await.is_empty());
    // A never gets the bytes: its stream is reset at once, so it may not even see the stream.
    if let Ok((_, _, mut on_a)) = timeout(Duration::from_secs(1), a.next_relayed()).await {
        assert!(drain(&mut on_a).await.is_empty());
    }
    let lines = limit_lines(&r, "relay_tls_only").await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["fp"], b.id.fp.to_string());
}

#[tokio::test]
async fn tls_only_also_checks_what_the_target_sends() {
    let r = start_relay(|c| c.limits.relay_tls_only = true).await;
    let mut a = host(FakeDevice::enrolled(&r).await, A_ID).await;
    let b = FakeDevice::enrolled(&r).await;
    let mut on_b = b.relay_to_with(A_ID, &[22, 3, 1, 0, 2, 1, 1]).await.unwrap();
    let (_, _, mut on_a) = a.next_relayed().await;
    let mut first = [0u8; 7];
    timeout(WAIT, on_a.read_exact(&mut first)).await.unwrap().unwrap();
    on_a.write_all(b"SSH-2.0-OpenSSH_9.6\r\n").await.unwrap();
    assert!(drain(&mut on_b).await.is_empty());
    assert_eq!(limit_lines(&r, "relay_tls_only").await.len(), 1);
}

#[tokio::test]
async fn a_stream_past_relay_max_secs_is_cut() {
    let r = start_relay(|c| c.limits.relay_max_secs = 1).await;
    let mut a = host(FakeDevice::enrolled(&r).await, A_ID).await;
    let b = FakeDevice::enrolled(&r).await;
    let t = Instant::now();
    let mut on_b = b.relay_to_with(A_ID, b"still here").await.unwrap();
    let (_, _, mut on_a) = a.next_relayed().await;
    assert_eq!(drain(&mut on_a).await, b"still here");
    let took = t.elapsed();
    assert!(took >= Duration::from_millis(900), "{took:?}");
    drain(&mut on_b).await;
    assert_eq!(limit_lines(&r, "relay_max_secs").await.len(), 1);
}

#[tokio::test]
async fn a_tenant_over_its_day_is_cut_and_refused_while_others_go_on() {
    let r = start_relay_without_key(|c| c.limits.relay_bytes_per_tenant_per_day = 100_000).await;
    let (k1, k2) = (new_user(&r, &new_tenant()).await, new_user(&r, &new_tenant()).await);
    let mut a = host(FakeDevice::enrolled_with(&r, &k1).await, A_ID).await;
    let b = FakeDevice::enrolled_with(&r, &k1).await;
    let mut on_b = b.relay_to(A_ID).await.unwrap();
    let (_, _, mut on_a) = a.next_relayed().await;
    let data = vec![7u8; 300_000];
    let write = async {
        let _ = on_b.write_all(&data).await;
        let _ = on_b.shutdown().await;
    };
    let ((), got) = tokio::join!(write, drain(&mut on_a));
    assert!(got.len() <= 100_000, "{} bytes crossed", got.len());
    assert_eq!(limit_lines(&r, "relay_bytes_per_tenant_per_day").await.len(), 1);

    let mut again = b.relay_to(A_ID).await.unwrap();
    assert_eq!(reply(&mut again).await, json!({"ok": false, "error": "limit"}));

    // Another tenant is not affected.
    let mut c = host(FakeDevice::enrolled_with(&r, &k2).await, C_ID).await;
    let d = FakeDevice::enrolled_with(&r, &k2).await;
    let mut on_d = d.relay_to_with(C_ID, b"hi").await.unwrap();
    let (_, _, mut on_c) = c.next_relayed().await;
    on_d.shutdown().await.unwrap();
    assert_eq!(drain(&mut on_c).await, b"hi");
}

#[tokio::test]
async fn a_tenant_pace_is_shared_by_its_streams() {
    let r = start_relay(|c| c.limits.relay_bps_per_tenant = 100_000).await;
    let mut a = host(FakeDevice::enrolled(&r).await, A_ID).await;
    let b = FakeDevice::enrolled(&r).await;
    let t = Instant::now();
    let mut ends = Vec::new();
    for _ in 0..2 {
        let on_b = b.relay_to(A_ID).await.unwrap();
        let (_, _, on_a) = a.next_relayed().await;
        ends.push((on_b, on_a));
    }
    let runs = ends.into_iter().map(|(mut on_b, mut on_a)| async move {
        let data = vec![1u8; 150_000];
        let write = async {
            on_b.write_all(&data).await.unwrap();
            on_b.shutdown().await.unwrap();
        };
        let ((), got) = tokio::join!(write, drain(&mut on_a));
        got.len()
    });
    let got = futures::future::join_all(runs).await;
    assert_eq!(got, [150_000, 150_000]);
    // 300 kB at 100 kB/s, the first 100 kB at once.
    let took = t.elapsed();
    assert!(took >= Duration::from_millis(1800), "{took:?}");
}
