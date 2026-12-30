use std::sync::{Arc, Mutex};
use std::time::Duration;

use rapp_conn::relay::{
    is_bad_key, is_key_changed, refused_key, relay_said_no, Pushed, RelayConn, BAD_KEY, CLOSE_BAD_KEY, KEY_CHANGED,
    FORWARD_PRIORITY,
};
use rapp_wire::msg::DeviceKind;
// Only the key-change tests use it, and they need the relay's admin socket (unix only).
#[cfg(unix)]
use rapp_conn::relay::CLOSE_KEY_CHANGED;
use rapp_conn::{e2e_accept, e2e_connect};
use rapp_net::log::Log;
use rapp_relay::config::Config;
use rapp_relay::server::{Opts, Relay};
use rapp_wire::{join_hash, Fp, Identity, Key};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

const WAIT: Duration = Duration::from_secs(5);
const A_ID: &str = "123456789";

struct Rig {
    relay: Relay,
    // Read only by the key-change tests (unix only); everywhere it keeps the data dir alive.
    #[cfg_attr(not(unix), allow(dead_code))]
    data: TempDir,
    key: Key,
    addr: String,
}

async fn start() -> Rig {
    let data = tempfile::tempdir().unwrap();
    let config = Config { listen: "127.0.0.1:0".parse().unwrap(), tcp: None, ..Config::default() };
    let opts = Opts {
        data: data.path().to_path_buf(),
        config,
        log: Log::file(data.path(), "relay.log"),
        enroll_from_env: false,
    };
    let relay = Relay::start(opts).await.expect("relay starts");
    let key = Key::new_for_relay(&relay.fp);
    relay.registry().set_join_hash(&join_hash(&key.join())).unwrap();
    let addr = relay.addr.to_string();
    Rig { relay, data, key, addr }
}

fn endpoint() -> quinn::Endpoint {
    quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap()
}

async fn dial(r: &Rig, ep: &quinn::Endpoint, id: &Identity) -> RelayConn {
    tokio::time::timeout(WAIT, RelayConn::dial(ep, &r.addr, &r.key, id)).await.unwrap().unwrap()
}

async fn push(c: &RelayConn) -> Pushed {
    tokio::time::timeout(WAIT, c.next_push()).await.expect("a push within WAIT").unwrap()
}

/// The next push that is not the `Revoked` the relay sends on admitting a device.
async fn push_skipping_revoked(c: &RelayConn) -> Pushed {
    loop {
        match push(c).await {
            Pushed::Revoked(_) => continue,
            p => return p,
        }
    }
}

#[tokio::test]
async fn register_then_connect() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &["10.0.0.5:22028".to_string()], None).await.unwrap();
    let b = dial(&r, &eb, &ib).await;
    // The relay waits for A's answer before it replies to B.
    let answer = async {
        match push_skipping_revoked(&a).await {
            Pushed::Incoming { mut reply, .. } => {
                reply.write_all(b"{\"ok\":true}\n").await.unwrap();
                reply.flush().await.unwrap();
            }
            _ => panic!("expected Incoming"),
        }
    };
    let (found, ()) = tokio::join!(tokio::time::timeout(WAIT, b.connect_to(A_ID)), answer);
    let found = found.unwrap().unwrap();
    assert_eq!(found.lan, vec!["10.0.0.5:22028".to_string()]);
    assert!(!found.public.is_empty());
}

#[tokio::test]
async fn relay_bytes_both_ways() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &[], None).await.unwrap();
    let b = dial(&r, &eb, &ib).await;

    let mut bs = tokio::time::timeout(WAIT, b.relay_to(A_ID)).await.unwrap().unwrap();
    bs.write_all(b"hello").await.unwrap();
    let Pushed::Relayed { mut stream, .. } = push_skipping_revoked(&a).await else { panic!("expected Relayed") };
    let mut buf = [0u8; 5];
    tokio::time::timeout(WAIT, stream.read_exact(&mut buf)).await.unwrap().unwrap();
    assert_eq!(&buf, b"hello");
    stream.write_all(b"world").await.unwrap();
    tokio::time::timeout(WAIT, bs.read_exact(&mut buf)).await.unwrap().unwrap();
    assert_eq!(&buf, b"world");

    // A TLS handshake right behind the relayed line: no byte of it was eaten.
    let bs2 = tokio::time::timeout(WAIT, b.relay_to(A_ID)).await.unwrap().unwrap();
    let accept = async {
        let Pushed::Relayed { stream, .. } = push_skipping_revoked(&a).await else { panic!("expected Relayed") };
        e2e_accept(stream, &ia).await
    };
    let (acc, con) = tokio::time::timeout(WAIT, async { tokio::join!(accept, e2e_connect(bs2, &ib)) }).await.unwrap();
    let ((_, af), (_, bf)) = (acc.unwrap(), con.unwrap());
    assert_eq!((af.peer, bf.peer), (ib.fp, ia.fp));
}

#[tokio::test]
async fn wrong_relay_half() {
    let r = start().await;
    let key = Key { relay: Some([7u8; 16]), root: r.key.root };
    let err = RelayConn::dial(&endpoint(), &r.addr, &key, &Identity::generate().unwrap()).await.err().unwrap();
    assert_eq!(err.to_string(), "relay identity mismatch");
}

#[tokio::test]
async fn no_relay_half() {
    let r = start().await;
    let err =
        RelayConn::dial(&endpoint(), &r.addr, &Key::new_local(), &Identity::generate().unwrap()).await.err().unwrap();
    assert_eq!(err.to_string(), "relay not set: add the host as id@ip");
}

#[tokio::test]
async fn unreachable_relay() {
    let r = start().await;
    let addr = r.addr.clone();
    r.relay.stop().await;
    let err = RelayConn::dial(&endpoint(), &addr, &r.key, &Identity::generate().unwrap()).await.err().unwrap();
    assert!(err.to_string().starts_with("relay unreachable: "), "{err}");
}

#[tokio::test]
async fn wrong_root_half() {
    let r = start().await;
    let key = Key { relay: r.key.relay, root: [9u8; 16] };
    let ep = endpoint();
    let a = RelayConn::dial(&ep, &r.addr, &key, &Identity::generate().unwrap()).await.unwrap();
    let err = tokio::time::timeout(WAIT, a.register(A_ID, &[], None)).await.unwrap().unwrap_err();
    assert_eq!(err.to_string(), BAD_KEY);
    assert!(is_bad_key(&err) && !is_key_changed(&err), "{err:#}");
    assert_eq!(a.refused(), Some(BAD_KEY));
    // The relay then closes the connection with code 5; what is asked on it after says `bad key`.
    match push(&a).await {
        Pushed::Closed { code, reason } => assert_eq!((code, reason.as_str()), (CLOSE_BAD_KEY, BAD_KEY)),
        _ => panic!("expected Closed"),
    }
}

#[tokio::test]
async fn unknown_and_offline() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let b = dial(&r, &eb, &ib).await;
    let err = tokio::time::timeout(WAIT, b.connect_to("987654321")).await.unwrap().unwrap_err();
    assert_eq!(err.to_string(), "unknown id");
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &[], None).await.unwrap();
    a.close();
    tokio::time::timeout(WAIT, ea.wait_idle()).await.unwrap();
    // The relay notices the close asynchronously.
    let mut last = String::new();
    let deadline = tokio::time::Instant::now() + WAIT;
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(WAIT, b.connect_to(A_ID)).await.unwrap() {
            Err(e) => {
                last = e.to_string();
                if last == "offline" {
                    break;
                }
            }
            Ok(_) => last = "ok".into(),
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(last, "offline");
}

#[tokio::test]
async fn relay_to_unknown_id_fails_on_first_read() {
    let r = start().await;
    let ib = Identity::generate().unwrap();
    let b = dial(&r, &endpoint(), &ib).await;
    let mut s = tokio::time::timeout(WAIT, b.relay_to("987654321")).await.unwrap().unwrap();
    let mut buf = [0u8; 1];
    let err = tokio::time::timeout(WAIT, s.read(&mut buf)).await.unwrap().unwrap_err();
    assert_eq!(err.to_string(), "unknown id");
}

// Rotates the key through the relay's admin socket, which exists only on unix.
#[cfg(unix)]
#[tokio::test]
async fn rotate_key_closes_every_device_with_code_4() {
    let r = start().await;
    let ep = endpoint();
    let a = dial(&r, &ep, &Identity::generate().unwrap()).await;
    let b = dial(&r, &ep, &Identity::generate().unwrap()).await;
    a.register(A_ID, &[], None).await.unwrap();
    b.register("987654321", &[], None).await.unwrap();
    let rotated = tokio::time::timeout(WAIT, rapp_relay::admin::issue_key(r.data.path(), true)).await.unwrap();
    assert!(rotated.unwrap().is_some());
    for c in [&a, &b] {
        match push_skipping_revoked(c).await {
            Pushed::Closed { code, reason } => assert_eq!((code, reason.as_str()), (4, "key changed")),
            _ => panic!("expected the connection to be closed"),
        }
    }
}

// Rotates the key through the relay's admin socket, which exists only on unix.
#[cfg(unix)]
#[tokio::test]
async fn requests_after_a_key_change_say_key_changed() {
    let r = start().await;
    let ep = endpoint();
    let id = Identity::generate().unwrap();
    let a = dial(&r, &ep, &id).await;
    a.register(A_ID, &[], None).await.unwrap();
    let rotated = tokio::time::timeout(WAIT, rapp_relay::admin::issue_key(r.data.path(), true)).await.unwrap();
    assert!(rotated.unwrap().is_some());
    assert!(matches!(push_skipping_revoked(&a).await, Pushed::Closed { code: CLOSE_KEY_CHANGED, .. }));
    // On the connection the relay closed for the key change.
    let e = tokio::time::timeout(WAIT, a.connect_to("987654321")).await.unwrap().unwrap_err();
    assert_eq!(e.to_string(), KEY_CHANGED);
    // Dialed anew with the old key: the relay says it, and the requests after say it too (the relay
    // closes a connection whose enroll failed).
    let again = dial(&r, &ep, &id).await;
    let e = tokio::time::timeout(WAIT, again.register(A_ID, &[], None)).await.unwrap().unwrap_err();
    assert!(is_key_changed(&e), "{e:#}");
    assert!(matches!(push_skipping_revoked(&again).await, Pushed::Closed { .. }));
    let e = tokio::time::timeout(WAIT, again.connect_to("987654321")).await.unwrap().unwrap_err();
    assert_eq!(e.to_string(), KEY_CHANGED);
}

#[tokio::test]
async fn a_refused_key_is_told_by_its_exact_text_only() {
    assert_eq!(refused_key(&anyhow::anyhow!(KEY_CHANGED)), Some(KEY_CHANGED));
    assert_eq!(refused_key(&anyhow::anyhow!(BAD_KEY).context("register")), Some(BAD_KEY));
    let io = anyhow::Error::from(std::io::Error::other(KEY_CHANGED));
    assert!(is_key_changed(&io));
    // An error that merely mentions the text is something else.
    assert_eq!(refused_key(&anyhow::anyhow!("connection lost: key changed?")), None);
    assert_eq!(refused_key(&anyhow::anyhow!("unknown id")), None);
}

// Rotates the key through the relay's admin socket, which exists only on unix.
#[cfg(unix)]
#[tokio::test]
async fn an_open_relayed_stream_says_key_changed_after_a_rotate() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &[], None).await.unwrap();
    let b = dial(&r, &eb, &ib).await;
    let bs = tokio::time::timeout(WAIT, b.relay_to(A_ID)).await.unwrap().unwrap();
    let accept = async {
        let Pushed::Relayed { stream, .. } = push_skipping_revoked(&a).await else { panic!("expected Relayed") };
        e2e_accept(stream, &ia).await
    };
    let (acc, con) = tokio::time::timeout(WAIT, async { tokio::join!(accept, e2e_connect(bs, &ib)) }).await.unwrap();
    let ((_a_pipe, _), (mut b_pipe, _)) = (acc.unwrap(), con.unwrap());
    let rotated = tokio::time::timeout(WAIT, rapp_relay::admin::issue_key(r.data.path(), true)).await.unwrap();
    assert!(rotated.unwrap().is_some());
    // B's end of the tunnel: a read fails with `key changed`, not `connection lost`.
    let mut buf = [0u8; 16];
    let e = tokio::time::timeout(WAIT, b_pipe.read(&mut buf)).await.expect("read ends").unwrap_err();
    assert_eq!(e.to_string(), KEY_CHANGED, "{e:?}");
    assert_eq!(b.refused(), Some(KEY_CHANGED));
    // And so does a write, once the connection is gone.
    let mut write_err = None;
    for _ in 0..50 {
        if let Err(e) = b_pipe.write_all(&[0u8; 1024]).await.and(b_pipe.flush().await) {
            write_err = Some(e);
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(write_err.expect("a write fails").to_string(), KEY_CHANGED);
}

#[tokio::test]
async fn going_away_is_pushed() {
    let r = start().await;
    let a = dial(&r, &endpoint(), &Identity::generate().unwrap()).await;
    a.register(A_ID, &[], None).await.unwrap();
    let stop = tokio::spawn(r.relay.stop());
    assert!(matches!(push_skipping_revoked(&a).await, Pushed::GoingAway { .. }));
    let _ = tokio::time::timeout(WAIT, stop).await;
}

#[tokio::test]
async fn big_revoked_line_is_read() {
    let r = start().await;
    let a = dial(&r, &endpoint(), &Identity::generate().unwrap()).await;
    a.register(A_ID, &[], None).await.unwrap();
    let reg = r.relay.registry();
    let mut last = Fp([0; 32]);
    for i in 0..300u32 {
        let mut b = [0u8; 32];
        b[..4].copy_from_slice(&i.to_be_bytes());
        b[4] = 1;
        last = Fp(b);
        reg.enroll(last, "default").unwrap();
        if i < 299 {
            reg.revoke(&last);
        }
    }
    r.relay.revoke(&last).await;
    let got = loop {
        match push(&a).await {
            Pushed::Revoked(v) if v.len() == 300 => break v,
            Pushed::Revoked(_) => continue,
            _ => panic!("unexpected push"),
        }
    };
    assert_eq!(got.len(), 300);
}

#[tokio::test]
async fn an_unreadable_revoked_push_closes_the_connection() {
    // A relay that sends a `revoked` push which is not JSON.
    let sid = Identity::generate().unwrap();
    let sc = rapp_wire::tls::server_config(&sid, rapp_wire::tls::ALPN_RELAY, 8).unwrap();
    let srv = quinn::Endpoint::server(sc, "127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = srv.local_addr().unwrap().to_string();
    let serve = tokio::spawn(async move {
        let conn = srv.accept().await.unwrap().await.unwrap();
        let mut uni = conn.open_uni().await.unwrap();
        uni.write_all(b"{\"op\":\"revoked\",\"fps\":[\n").await.unwrap();
        uni.finish().unwrap();
        let _ = tokio::time::timeout(WAIT, conn.closed()).await;
    });
    let key = Key { relay: Some(sid.fp.prefix16()), root: [1u8; 16] };
    let a = tokio::time::timeout(WAIT, RelayConn::dial(&endpoint(), &addr, &key, &Identity::generate().unwrap()))
        .await
        .unwrap()
        .unwrap();
    match push(&a).await {
        Pushed::Closed { code, reason } => assert_eq!((code, reason.as_str()), (0, "bad push")),
        _ => panic!("expected Closed"),
    }
    serve.abort();
}

/// A relay from before `kind` and `revoke`: it takes `enroll` and a `register` without `kind`, answers anything
/// else `bad request` (its `deny_unknown_fields`), and keeps every request line it got.
async fn old_relay() -> (String, Key, Arc<Mutex<Vec<serde_json::Value>>>, tokio::task::JoinHandle<()>) {
    fake_relay(|v| {
        let fields = v.as_object().map(|o| o.len()).unwrap_or(0);
        match v["op"].as_str() {
            Some("enroll") => "{\"ok\":true}\n",
            Some("register") if fields == 3 => "{\"ok\":true,\"id\":\"123456789\"}\n",
            _ => "{\"ok\":false,\"error\":\"bad request\"}\n",
        }
    })
    .await
}

/// A relay that answers each request line `answer`'s answer, and keeps every line it got.
async fn fake_relay(
    answer: fn(&serde_json::Value) -> &'static str,
) -> (String, Key, Arc<Mutex<Vec<serde_json::Value>>>, tokio::task::JoinHandle<()>) {
    let sid = Identity::generate().unwrap();
    let sc = rapp_wire::tls::server_config(&sid, rapp_wire::tls::ALPN_RELAY, 8).unwrap();
    let srv = quinn::Endpoint::server(sc, "127.0.0.1:0".parse().unwrap()).unwrap();
    let addr = srv.local_addr().unwrap().to_string();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let got = seen.clone();
    let serve = tokio::spawn(async move {
        let conn = srv.accept().await.unwrap().await.unwrap();
        while let Ok((mut send, recv)) = conn.accept_bi().await {
            let mut line = String::new();
            tokio::io::BufReader::new(recv).read_line(&mut line).await.unwrap();
            let v: serde_json::Value = serde_json::from_str(&line).unwrap();
            let answer = answer(&v);
            got.lock().unwrap().push(v);
            send.write_all(answer.as_bytes()).await.unwrap();
            let _ = send.finish();
        }
    });
    (addr, Key { relay: Some(sid.fp.prefix16()), root: [1u8; 16] }, seen, serve)
}

#[tokio::test]
async fn an_old_relay_is_sent_register_without_kind() {
    let (addr, key, seen, serve) = old_relay().await;
    let a = tokio::time::timeout(WAIT, RelayConn::dial(&endpoint(), &addr, &key, &Identity::generate().unwrap()))
        .await
        .unwrap()
        .unwrap();
    a.register(A_ID, &[], Some(DeviceKind::Computer)).await.expect("registered without kind");
    a.register(A_ID, &[], Some(DeviceKind::Computer)).await.expect("registered again");
    let ops: Vec<(String, bool)> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|v| (v["op"].as_str().unwrap().to_string(), v.get("kind").is_some()))
        .collect();
    let register = |kind| ("register".to_string(), kind);
    // Said once, refused; from then on this connection says no kind.
    assert_eq!(ops, vec![register(true), register(false), register(false)]);
    // And `revoke` is the relay's own `bad request`.
    let e = a.revoke("223456789").await.unwrap_err();
    assert_eq!(e.to_string(), "bad request");
    assert!(relay_said_no(&e));
    serve.abort();
}

/// A `bad request` that is not about `kind` (a new relay that refuses the `register` for something else: without `kind`
/// it is refused too) does not make the connection stop saying it.
#[tokio::test]
async fn a_bad_request_not_about_kind_keeps_kind() {
    let (addr, key, seen, serve) = fake_relay(|v| match v["op"].as_str() {
        Some("enroll") => "{\"ok\":true}\n",
        _ => "{\"ok\":false,\"error\":\"bad request\"}\n",
    })
    .await;
    let a = tokio::time::timeout(WAIT, RelayConn::dial(&endpoint(), &addr, &key, &Identity::generate().unwrap()))
        .await
        .unwrap()
        .unwrap();
    for _ in 0..2 {
        let e = a.register(A_ID, &[], Some(DeviceKind::Computer)).await.unwrap_err();
        assert_eq!(e.to_string(), "bad request");
    }
    let kinds: Vec<bool> = seen.lock().unwrap().iter().filter(|v| v["op"] == "register").map(|v| v.get("kind").is_some()).collect();
    assert_eq!(kinds, vec![true, false, true, false]);
    serve.abort();
}

#[tokio::test]
async fn kind_is_recorded_and_a_new_computer_may_not_revoke() {
    let r = start().await;
    let ia = Identity::generate().unwrap();
    let a = dial(&r, &endpoint(), &ia).await;
    a.register(A_ID, &[], Some(DeviceKind::Computer)).await.unwrap();
    assert_eq!(r.relay.registry().get(&ia.fp).unwrap().kind, Some(DeviceKind::Computer));
    let b = dial(&r, &endpoint(), &Identity::generate().unwrap()).await;
    b.register("223456789", &[], Some(DeviceKind::Phone)).await.unwrap();
    // Enrolled just now: not yet.
    let e = a.revoke("223456789").await.unwrap_err();
    assert_eq!(e.to_string(), "not a computer");
    assert!(relay_said_no(&e));
}

#[tokio::test]
async fn probe_gets_an_answer_and_never_trips_a_limit() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &["10.0.0.5:22028".to_string()], None).await.unwrap();
    let b = dial(&r, &eb, &ib).await;
    b.ensure_enrolled().await.unwrap();
    for _ in 0..80 {
        let rtt = b.probe(WAIT).await.expect("an answer");
        assert!(rtt < WAIT);
    }
    // Neither a lockout nor a per-target limit: a real request still goes through.
    let answer = async {
        match push_skipping_revoked(&a).await {
            Pushed::Incoming { mut reply, .. } => {
                reply.write_all(b"{\"ok\":true}\n").await.unwrap();
                reply.flush().await.unwrap();
            }
            _ => panic!("expected Incoming"),
        }
    };
    let (found, ()) = tokio::join!(tokio::time::timeout(WAIT, b.connect_to(A_ID)), answer);
    found.unwrap().unwrap();
    let s = b.stats();
    assert!(s.rx_datagrams > 0 && s.sent > 0);
}

#[tokio::test]
async fn probe_of_a_stopped_relay_times_out() {
    let r = start().await;
    let ep = endpoint();
    let b = dial(&r, &ep, &Identity::generate().unwrap()).await;
    b.ensure_enrolled().await.unwrap();
    let Rig { relay, data: _data, .. } = r;
    relay.stop().await;
    assert!(b.probe(Duration::from_millis(500)).await.is_err());
}

#[tokio::test]
async fn an_enrolled_connection_outlives_the_unenrolled_idle_deadline() {
    let data = tempfile::tempdir().unwrap();
    let mut config = Config { listen: "127.0.0.1:0".parse().unwrap(), tcp: None, ..Config::default() };
    config.limits.unenrolled_idle_secs = 1;
    let opts = Opts { data: data.path().to_path_buf(), config, log: Log::file(data.path(), "relay.log"), enroll_from_env: false };
    let relay = Relay::start(opts).await.unwrap();
    let key = Key::new_for_relay(&relay.fp);
    relay.registry().set_join_hash(&join_hash(&key.join())).unwrap();
    let ep = endpoint();
    let addr = relay.addr.to_string();
    let idle = RelayConn::dial(&ep, &addr, &key, &Identity::generate().unwrap()).await.unwrap();
    let kept = RelayConn::dial(&ep, &addr, &key, &Identity::generate().unwrap()).await.unwrap();
    kept.ensure_enrolled().await.unwrap();
    kept.ensure_enrolled().await.unwrap(); // a no-op the second time
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(idle.is_closed());
    assert!(!kept.is_closed());
    kept.probe(WAIT).await.unwrap();
}

#[tokio::test]
async fn a_pushed_stream_takes_its_priority_on_the_next_write() {
    let r = start().await;
    let (ea, eb) = (endpoint(), endpoint());
    let (ia, ib) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let a = dial(&r, &ea, &ia).await;
    a.register(A_ID, &[], None).await.unwrap();
    let b = dial(&r, &eb, &ib).await;

    let mut bs = tokio::time::timeout(WAIT, b.relay_to_at(A_ID, FORWARD_PRIORITY)).await.unwrap().unwrap();
    bs.write_all(b"h").await.unwrap();
    let Pushed::Relayed { mut stream, prio, .. } = push_skipping_revoked(&a).await else { panic!("expected Relayed") };
    assert_eq!(prio.applied(), None);
    let mut buf = [0u8; 1];
    tokio::time::timeout(WAIT, stream.read_exact(&mut buf)).await.unwrap().unwrap();
    assert_eq!(&buf, b"h");
    prio.set(FORWARD_PRIORITY);
    stream.write_all(b"x").await.unwrap();
    stream.flush().await.unwrap();
    assert_eq!(prio.applied(), Some(FORWARD_PRIORITY));
    tokio::time::timeout(WAIT, bs.read_exact(&mut buf)).await.unwrap().unwrap();
    assert_eq!(&buf, b"x");
}

/// The next `Centers` push, skipping the `Revoked` sent on admission.
async fn centers(c: &RelayConn) -> (u64, Vec<(String, u16)>) {
    match push_skipping_revoked(c).await {
        Pushed::Centers { seq, centers } => (seq, centers.into_iter().map(|c| (c.id, c.port)).collect()),
        _ => panic!("expected Centers"),
    }
}

/// A serves the center service: B, which asked for the list, hears of it, and of its going; C, which never asked, is
/// sent nothing (an older device closes on a push it does not know) and stays connected.
#[tokio::test]
async fn the_center_list_goes_to_those_that_asked() {
    let r = start().await;
    let (ea, eb, ec) = (endpoint(), endpoint(), endpoint());
    let (ia, ib, ic) = (Identity::generate().unwrap(), Identity::generate().unwrap(), Identity::generate().unwrap());
    let b = dial(&r, &eb, &ib).await;
    b.register("223456789", &[], None).await.unwrap();
    b.center(None).await.unwrap();
    // On asking, B is sent the list as it is: empty.
    let (s0, list) = centers(&b).await;
    assert!(list.is_empty());
    let c = dial(&r, &ec, &ic).await;
    c.register("323456789", &[], None).await.unwrap();
    let a = dial(&r, &ea, &ia).await;
    a.center(Some(8102)).await.unwrap();
    a.register(A_ID, &[], None).await.unwrap();
    let (s1, list) = centers(&b).await;
    assert!(s1 > s0);
    assert_eq!(list, [(A_ID.to_string(), 8102)]);
    // A asked before it registered: it was sent the list then (empty), and again once registered (in either order).
    let (x, y) = (centers(&a).await, centers(&a).await);
    let newer = if x.0 > y.0 { x.1 } else { y.1 };
    assert_eq!(newer, [(A_ID.to_string(), 8102)], "A asked too, so it hears of itself");
    a.center(None).await.unwrap();
    assert!(centers(&b).await.1.is_empty());
    a.center(Some(8103)).await.unwrap();
    assert_eq!(centers(&b).await.1, [(A_ID.to_string(), 8103)]);
    a.close();
    assert!(centers(&b).await.1.is_empty(), "gone with its connection");
    // C was pushed nothing but the revocation list, and is still connected.
    loop {
        match tokio::time::timeout(Duration::from_millis(300), c.next_push()).await {
            Ok(Ok(Pushed::Revoked(_))) => continue,
            Ok(p) => panic!("C was pushed something: {:?}", p.map(|_| ())),
            Err(_) => break,
        }
    }
    assert!(!c.is_closed());
    assert!(c.center(Some(0)).await.is_err(), "port 0 is refused");
}
