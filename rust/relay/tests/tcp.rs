//! The TCP relay (spec 2026-12-03 relay multi-user §8.9, §21 "TCP 中继"), with the test-only TCP
//! device of `common::tcp`.

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::tcp::{tls_connect, Closed, TcpDevice};
use common::*;
use rapp_wire::msg::{Push, Req};
use rapp_wire::tls::{self, Expect};
use rapp_wire::{Fp, Identity};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// A device on either transport.
enum Dev {
    Q(FakeDevice),
    T(TcpDevice),
}

impl Dev {
    async fn dial(r: &TestRelay, tcp: bool) -> Dev {
        if tcp {
            Dev::T(TcpDevice::dial(r).await)
        } else {
            Dev::Q(FakeDevice::dial(r).await)
        }
    }

    async fn req(&self, req: &Req) -> Value {
        match self {
            Dev::Q(d) => d.req(req).await,
            Dev::T(d) => d.req(req).await,
        }
    }

    async fn enroll(&self, k: &rapp_wire::Key) -> Value {
        self.req(&Req::Enroll { join: join_hex(k) }).await
    }

    fn fp(&self) -> Fp {
        match self {
            Dev::Q(d) => d.id.fp,
            Dev::T(d) => d.id.fp,
        }
    }

    async fn next_push(&mut self) -> Push {
        match self {
            Dev::Q(d) => d.next_push().await,
            Dev::T(d) => d.next_push().await,
        }
    }

    async fn relay_to_with(&self, id: &str, first: &[u8]) -> Box<dyn Io> {
        match self {
            Dev::Q(d) => Box::new(d.relay_to_with(id, first).await.unwrap()),
            Dev::T(d) => Box::new(d.relay_to_with(id, first).await.unwrap()),
        }
    }

    async fn next_relayed(&mut self) -> (String, Fp, Box<dyn Io>) {
        match self {
            Dev::Q(d) => {
                let (p, f, s) = d.next_relayed().await;
                (p, f, Box::new(s))
            }
            Dev::T(d) => {
                let (p, f, s) = d.next_relayed().await;
                (p, f, Box::new(s))
            }
        }
    }
}

/// Addresses and fingerprints differ from run to run: names instead.
fn norm(v: Value, fps: &[(Fp, &str)]) -> Value {
    match v {
        Value::String(s) => {
            if let Some((_, n)) = fps.iter().find(|(f, _)| f.to_string() == s) {
                return json!(n);
            }
            if s.parse::<std::net::SocketAddr>().is_ok() && s.starts_with("127.0.0.1:") {
                return json!("<addr>");
            }
            Value::String(s)
        }
        Value::Array(a) => Value::Array(a.into_iter().map(|x| norm(x, fps)).collect()),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, x)| (k, norm(x, fps))).collect()),
        x => x,
    }
}

/// The whole of L2 between an initiator and a target, each on its transport: every reply and
/// push, normalized. The same on every pair of transports.
async fn l2_transcript(a_tcp: bool, b_tcp: bool) -> Vec<Value> {
    let r = start_relay(|_| {}).await;
    let mut out = Vec::new();
    let wrong = Dev::dial(&r, a_tcp).await;
    out.push(wrong.enroll(&rapp_wire::Key::new_for_relay(&r.relay.fp)).await);
    let mut a = Dev::dial(&r, a_tcp).await;
    let mut b = Dev::dial(&r, b_tcp).await;
    let fps = [(a.fp(), "<A>"), (b.fp(), "<B>")];
    let mut v = a.enroll(&r.key).await;
    v["version"] = json!("<v>");
    out.push(v);
    out.push(serde_json::to_value(a.next_push().await).unwrap());
    out.push(a.req(&Req::Register { id: "1".into(), lan: vec![], kind: None }).await);
    out.push(a.req(&Req::Connect { id: "123456789".into() }).await);
    assert_eq!(b.enroll(&r.key).await["ok"], true);
    out.push(serde_json::to_value(b.next_push().await).unwrap());
    out.push(b.req(&Req::Register { id: "123456789".into(), lan: vec!["192.168.1.5:22028".into()], kind: None }).await);
    out.push(a.req(&Req::Register { id: "987654321".into(), lan: vec![], kind: None }).await);
    out.push(a.req(&Req::Center { port: None }).await);
    out.push(b.req(&Req::Center { port: Some(8102) }).await);
    out.push(serde_json::to_value(a.next_push().await).unwrap());
    out.push(a.req(&Req::Connect { id: "111111111".into() }).await);
    out.push(a.req(&Req::Connect { id: "123456789".into() }).await);
    out.push(serde_json::to_value(b.next_push().await).unwrap());
    // A relayed stream, bytes both ways and a clean end.
    let mut up = a.relay_to_with("123456789", b"ping").await;
    let (peer, fp, mut down) = b.next_relayed().await;
    out.push(json!({"relayed": peer, "fp": fp.to_string()}));
    let mut buf = [0u8; 4];
    down.read_exact(&mut buf).await.unwrap();
    out.push(json!(String::from_utf8_lossy(&buf)));
    down.write_all(b"pong").await.unwrap();
    down.shutdown().await.unwrap();
    let mut back = Vec::new();
    timeout(WAIT, up.read_to_end(&mut back)).await.unwrap().unwrap();
    out.push(json!(String::from_utf8_lossy(&back)));
    up.shutdown().await.unwrap();
    // Revocation reaches the other one.
    assert!(r.relay.revoke(&b.fp()).await.changed);
    loop {
        if let Push::Revoked { fps: f } = a.next_push().await {
            out.push(json!(f.iter().map(|x| x.to_string()).collect::<Vec<_>>()));
            break;
        }
    }
    out.into_iter().map(|v| norm(v, &fps)).collect()
}

#[tokio::test]
async fn l2_is_the_same_on_every_pair_of_transports() {
    let quic = l2_transcript(false, false).await;
    assert!(quic.len() > 15, "{quic:?}");
    for (a, b) in [(true, true), (false, true), (true, false)] {
        let other = l2_transcript(a, b).await;
        assert_eq!(quic.len(), other.len());
        for (i, (q, t)) in quic.iter().zip(&other).enumerate() {
            assert_eq!(q, t, "step {i}, a_tcp={a} b_tcp={b}");
        }
    }
}

#[tokio::test]
async fn end_to_end_tls_works_across_quic_and_tcp() {
    let r = start_relay(|_| {}).await;
    let (ida, idb) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = FakeDevice::dial_as(&r, same_identity(&ida)).await.unwrap();
    assert_eq!(a.enroll(&r.key).await["ok"], true);
    let mut b = TcpDevice::dial_as(&r, same_identity(&idb)).await.unwrap();
    assert_eq!(b.enroll(&r.key).await["ok"], true);
    assert_eq!(b.register("246813579", &[]).await["ok"], true);
    for dir in 0..2 {
        let (up, down): (Box<dyn Io>, Box<dyn Io>) = if dir == 0 {
            let up = a.relay_to("246813579").await.unwrap();
            let (_, _, down) = b.next_relayed().await;
            (Box::new(up), Box::new(down))
        } else {
            assert_eq!(a.register("135792468", &[]).await["ok"], true);
            let mut a2 = a;
            let up = b.relay_to_with("135792468", &[]).await.unwrap();
            let (_, _, down) = a2.next_relayed().await;
            let res = e2e(Box::new(up), Box::new(down), &idb, &ida).await;
            assert_eq!(res, (2 << 20) as usize);
            return;
        };
        assert_eq!(e2e(up, down, &ida, &idb).await, (2 << 20) as usize);
    }
}

/// TLS from `client` (on `up`) to `server` (on `down`), then 2 MiB through it; the bytes the server got.
async fn e2e(up: Box<dyn Io>, down: Box<dyn Io>, client: &Identity, server: &Identity) -> usize {
    let acc = tokio_rustls::TlsAcceptor::from(tls::e2e_server(server).unwrap());
    let con = tokio_rustls::TlsConnector::from(tls::e2e_client(client).unwrap());
    let name = rustls::pki_types::ServerName::try_from(tls::SNI).unwrap();
    let (c, s) = tokio::join!(con.connect(name, up), acc.accept(down));
    let (mut c, mut s) = (c.unwrap(), s.unwrap());
    let data: Vec<u8> = (0..(2u32 << 20)).map(|i| (i * 7) as u8).collect();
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
    let ((), n) = timeout(Duration::from_secs(20), async { tokio::join!(send, recv) }).await.unwrap();
    n
}

#[tokio::test]
async fn the_same_device_on_tcp_replaces_its_quic_connection() {
    let r = start_relay(|_| {}).await;
    let id = Identity::generate().unwrap();
    let q = FakeDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(q.enroll(&r.key).await["ok"], true);
    assert_eq!(q.register("192837465", &[]).await["ok"], true);
    let t = TcpDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(t.register("192837465", &[]).await, json!({"ok": true, "id": "192837465"}));
    let e = timeout(WAIT, q.conn.closed()).await.unwrap();
    match e {
        quinn::ConnectionError::ApplicationClosed(c) => {
            assert_eq!((c.error_code.into_inner(), &c.reason[..]), (0, &b"replaced"[..]));
        }
        e => panic!("{e:?}"),
    }
    // And back: QUIC replaces TCP, which gets the close line.
    let q = FakeDevice::dial_as(&r, same_identity(&id)).await.unwrap();
    assert_eq!(q.register("192837465", &[]).await["ok"], true);
    assert_eq!(t.closed().await, Closed::Line(0, "replaced".into()));
    assert_eq!(audit_lines(&r, "register").iter().filter(|l| l["via"] == "tcp").count(), 1);
}

#[tokio::test]
async fn close_codes_arrive_as_a_close_line() {
    let r = start_relay(|_| {}).await;
    // Revoked.
    let d = TcpDevice::enrolled(&r).await;
    assert!(r.relay.revoke(&d.id.fp).await.changed);
    assert_eq!(d.closed().await, Closed::Line(2, "revoked".into()));
    // And at the handshake, next time.
    let back = TcpDevice::dial_as(&r, same_identity(&d.id)).await.unwrap();
    assert_eq!(back.closed().await, Closed::Line(2, "revoked".into()));
    // Wrong key: the reply, then 5.
    let w = TcpDevice::dial(&r).await;
    assert_eq!(w.enroll(&rapp_wire::Key::new_for_relay(&r.relay.fp)).await, json!({"ok": false, "error": "bad key"}));
    assert_eq!(w.closed().await, Closed::Line(5, "bad key".into()));
    // The key changed: 4.
    let k = TcpDevice::enrolled(&r).await;
    assert!(rapp_relay::admin::issue_key(r.data.path(), true).await.unwrap().is_some());
    assert_eq!(k.closed().await, Closed::Line(4, "key changed".into()));
    // Over the per-source cap: 3, after the handshake.
    let r = start_relay(|c| c.limits.max_conns_per_ip = 1).await;
    let _q = FakeDevice::enrolled(&r).await;
    let t = TcpDevice::dial(&r).await;
    assert_eq!(t.closed().await, Closed::Line(3, "limit".into()));
    assert_eq!(audit_lines(&r, "limit")[0]["what"], "max_conns_per_ip");
    // An enroll that never comes: closed with 0 after unenrolled_idle_secs.
    let r = start_relay(|c| c.limits.unenrolled_idle_secs = 1).await;
    let idle = TcpDevice::dial(&r).await;
    assert_eq!(idle.closed().await, Closed::Line(0, "enroll timeout".into()));
}

#[tokio::test]
async fn quic_and_tcp_count_together_against_the_connection_caps() {
    let r = start_relay(|c| c.limits.max_conns_per_ip = 2).await;
    let _a = FakeDevice::enrolled(&r).await;
    let b = TcpDevice::enrolled(&r).await;
    let c = FakeDevice::dial(&r).await;
    let e = timeout(WAIT, c.conn.closed()).await.unwrap();
    assert!(matches!(e, quinn::ConnectionError::ApplicationClosed(ref x) if x.error_code.into_inner() == 3), "{e:?}");
    let d = TcpDevice::dial(&r).await;
    assert_eq!(d.closed().await, Closed::Line(3, "limit".into()));
    assert!(b.is_open());
}

#[tokio::test]
async fn handshakes_that_are_not_a_device_fail() {
    let r = start_relay(|_| {}).await;
    let addr = r.relay.tcp_addr.unwrap();
    let id = Identity::generate().unwrap();
    let pin = Expect::Pin(r.relay.fp.prefix16());
    // The right setup gets through.
    assert!(tls_connect(addr, tls::tcp_client(&id, pin).unwrap()).await.is_ok());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = common::tcp::accept_any_server();
    let base = || rustls::ClientConfig::builder_with_provider(provider.clone()).with_protocol_versions(&[&rustls::version::TLS13]).unwrap();
    // No certificate.
    let mut no_cert = base().dangerous().with_custom_certificate_verifier(verifier.clone()).with_no_client_auth();
    no_cert.alpn_protocols = vec![tls::ALPN_RELAY_TCP.to_vec()];
    assert!(handshake_dies(addr, no_cert).await, "no certificate");
    // A certificate whose key the client does not hold.
    let other = Identity::generate().unwrap();
    let signer = provider.key_provider.load_private_key(rustls::pki_types::PrivateKeyDer::Pkcs8(other.key.clone_key())).unwrap();
    let mismatched = Arc::new(rustls::sign::CertifiedKey::new(vec![id.cert.clone()], signer));
    let mut wrong_key =
        base().dangerous().with_custom_certificate_verifier(verifier.clone()).with_client_cert_resolver(Arc::new(Fixed(mismatched)));
    wrong_key.alpn_protocols = vec![tls::ALPN_RELAY_TCP.to_vec()];
    assert!(handshake_dies(addr, wrong_key).await, "wrong key");
    // TLS 1.2.
    let mut old = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS12])
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_client_auth_cert(vec![id.cert.clone()], rustls::pki_types::PrivateKeyDer::Pkcs8(id.key.clone_key()))
        .unwrap();
    old.alpn_protocols = vec![tls::ALPN_RELAY_TCP.to_vec()];
    assert!(handshake_dies(addr, old).await, "tls 1.2");
    // Another ALPN, and none at all.
    for alpn in [vec![tls::ALPN_RELAY.to_vec()], vec![]] {
        let mut c = base()
            .dangerous()
            .with_custom_certificate_verifier(verifier.clone())
            .with_client_auth_cert(vec![id.cert.clone()], rustls::pki_types::PrivateKeyDer::Pkcs8(id.key.clone_key()))
            .unwrap();
        c.alpn_protocols = alpn.clone();
        assert!(handshake_dies(addr, c).await, "alpn {alpn:?}");
    }
    // With tcp_relay off, a TLS hello is closed at once.
    let r = start_relay(|c| c.tcp_relay = false).await;
    assert!(tls_connect(r.relay.tcp_addr.unwrap(), tls::tcp_client(&id, pin).unwrap()).await.is_err());
}

/// Always shows the same certificate and key, matching or not.
#[derive(Debug)]
struct Fixed(Arc<rustls::sign::CertifiedKey>);

impl rustls::client::ResolvesClientCert for Fixed {
    fn resolve(&self, _: &[&[u8]], _: &[rustls::SignatureScheme]) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }

    fn has_certs(&self) -> bool {
        true
    }
}

/// True when the handshake fails, or the relay ends the connection right after it.
async fn handshake_dies(addr: std::net::SocketAddr, cfg: rustls::ClientConfig) -> bool {
    match tls_connect(addr, Arc::new(cfg)).await {
        Err(_) => true,
        Ok(mut t) => {
            let mut b = [0u8; 1];
            matches!(timeout(WAIT, t.read(&mut b)).await, Ok(Ok(0) | Err(_)))
        }
    }
}

#[tokio::test]
async fn one_address_cannot_hold_more_than_32_tcp_sockets_before_the_handshake() {
    let r = start_relay(|_| {}).await;
    let addr = r.relay.tcp_addr.unwrap();
    let mut held = Vec::new();
    for _ in 0..32 {
        held.push(TcpStream::connect(addr).await.unwrap());
    }
    // Let the accept loop count all of them.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut extra = TcpStream::connect(addr).await.unwrap();
    let t0 = Instant::now();
    let mut b = [0u8; 1];
    let got = timeout(Duration::from_secs(2), extra.read(&mut b)).await.expect("closed at once");
    assert!(matches!(got, Ok(0) | Err(_)), "{got:?}");
    assert!(t0.elapsed() < Duration::from_secs(1), "{:?}", t0.elapsed());
    assert_eq!(audit_lines(&r, "limit")[0]["what"], "tcp_pending");
    // Once they are gone, a device gets in.
    drop(held);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let d = TcpDevice::enrolled(&r).await;
    assert!(d.is_open());
}

#[tokio::test]
async fn a_handshake_that_stalls_is_cut_off_after_10_s() {
    let r = start_relay(|_| {}).await;
    let mut st = TcpStream::connect(r.relay.tcp_addr.unwrap()).await.unwrap();
    // The start of a TLS record, then nothing.
    st.write_all(&[0x16, 0x03, 0x01]).await.unwrap();
    let t0 = Instant::now();
    let mut b = Vec::new();
    let _ = timeout(Duration::from_secs(15), st.read_to_end(&mut b)).await.expect("closed within 15 s");
    let e = t0.elapsed();
    assert!(e >= Duration::from_millis(9500) && e < Duration::from_secs(12), "{e:?}");
}

#[tokio::test]
async fn a_silent_peer_is_dropped_after_30_s_and_a_live_one_is_not() {
    // Longer than the idle timeout, so that is what ends the silent one.
    let r = start_relay(|c| c.limits.unenrolled_idle_secs = 60).await;
    let live = TcpDevice::enrolled(&r).await;
    // TLS done, then not a single yamux frame.
    let id = Identity::generate().unwrap();
    let mut silent = tls_connect(r.relay.tcp_addr.unwrap(), tls::tcp_client(&id, Expect::Pin(r.relay.fp.prefix16())).unwrap())
        .await
        .unwrap();
    let t0 = Instant::now();
    let mut sink = Vec::new();
    let _ = timeout(Duration::from_secs(40), silent.read_to_end(&mut sink)).await.expect("dropped");
    let e = t0.elapsed();
    assert!(e >= Duration::from_secs(29) && e < Duration::from_secs(33), "{e:?}");
    // The live one answered the relay's pings all along.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(live.is_open());
    assert_eq!(live.register("564738291", &[]).await["ok"], true);
}

#[tokio::test]
async fn stream_and_line_limits_hold_on_tcp() {
    let r = start_relay(|c| c.limits.request_timeout_secs = 30).await;
    let d = TcpDevice::enrolled(&r).await;
    // 128 streams that say nothing hold every place; the next one is reset.
    let mut held = Vec::new();
    for _ in 0..140 {
        let mut st = d.open().await.unwrap();
        st.write_all(b"{").await.unwrap();
        held.push(st);
    }
    let mut reset = 0;
    for st in held.iter_mut().skip(120) {
        let mut b = [0u8; 1];
        if let Ok(r) = timeout(Duration::from_millis(500), st.read(&mut b)).await {
            assert!(!matches!(r, Ok(1)), "a reply on a held stream");
            reset += 1;
        }
    }
    assert!(reset >= 12, "{reset}");
    drop(held);
    // A line over 8 KiB: the same answer as on QUIC.
    let q = FakeDevice::enrolled(&r).await;
    let mut long = b"{\"op\":\"register\",\"id\":\"".to_vec();
    long.resize(9000, b'1');
    long.extend_from_slice(b"\"}\n");
    let on_quic = q.raw(&long).await.ok();
    let on_tcp = d.raw(&long).await.ok();
    assert_eq!(on_quic, on_tcp);
}

#[tokio::test]
async fn a_target_that_does_not_read_holds_the_sender_back() {
    let r = start_relay(|_| {}).await;
    let a = FakeDevice::enrolled(&r).await;
    let mut b = TcpDevice::enrolled(&r).await;
    assert_eq!(b.register("102938475", &[]).await["ok"], true);
    let mut up = a.relay_to("102938475").await.unwrap();
    let (_, _, down) = b.next_relayed().await;
    // B never reads: A gets only so far, then waits; nothing piles up in the relay.
    let chunk = vec![7u8; 64 * 1024];
    let mut sent = 0usize;
    let until = Instant::now() + Duration::from_secs(3);
    while Instant::now() < until {
        match timeout(Duration::from_millis(300), up.get_mut().write_all(&chunk)).await {
            Ok(Ok(())) => sent += chunk.len(),
            _ => break,
        }
    }
    assert!(sent < 16 << 20, "{sent} bytes went in while nobody read");
    drop(down);
}

#[tokio::test]
async fn stop_closes_tcp_devices_too() {
    let r = start_relay(|_| {}).await;
    let mut d = TcpDevice::enrolled(&r).await;
    assert_eq!(d.next_revoked().await, vec![]);
    let TestRelay { relay, .. } = r;
    let t0 = Instant::now();
    relay.stop().await;
    assert!(t0.elapsed() < Duration::from_secs(3));
    assert!(matches!(d.next_push().await, Push::GoingAway { .. }));
    assert_eq!(d.closed().await, Closed::Line(0, "stop".into()));
}
