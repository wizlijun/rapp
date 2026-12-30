//! Test harness shared by the server tests: a relay on a temporary data dir and port, and fake
//! devices that dial it with their own identity.
#![allow(dead_code)]

pub mod tcp;

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{bail, Result};
use rapp_net::log::Log;
use rapp_relay::config::Config;
use rapp_relay::server::{Opts, Relay};
use rapp_wire::line::read_json;
use rapp_wire::msg::{DeviceKind, Push, Req};
use rapp_wire::tls::{self, BiStream, Expect};
use rapp_wire::{join_hash, Fp, Identity, Key};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::BufReader;
use tokio::sync::mpsc;

/// Upper bound for any single wait in a test, so a failure cannot hang the run.
pub const WAIT: Duration = Duration::from_secs(5);

pub struct TestRelay {
    pub relay: Relay,
    pub data: TempDir,
    pub key: Key,
    /// The configuration the relay was started with (reused by `restart`).
    pub config: Config,
}

fn opts(data: &TempDir, config: &Config) -> Opts {
    Opts {
        data: data.path().to_path_buf(),
        config: config.clone(),
        log: Log::file(data.path(), "relay.log"),
        enroll_from_env: false,
    }
}

/// A relay on `127.0.0.1:0` with a fresh data dir and no join hash: `key` is not set on it.
pub async fn start_relay_without_key(tweak: impl FnOnce(&mut Config)) -> TestRelay {
    let data = tempfile::tempdir().unwrap();
    let mut config =
        Config { listen: "127.0.0.1:0".parse().unwrap(), tcp: Some("127.0.0.1:0".parse().unwrap()), ..Config::default() };
    tweak(&mut config);
    let relay = Relay::start(opts(&data, &config)).await.expect("relay starts");
    let key = Key::new_for_relay(&relay.fp);
    TestRelay { relay, data, key, config }
}

/// A relay on `127.0.0.1:0` with a fresh data dir whose join hash is `key`'s.
pub async fn start_relay(tweak: impl FnOnce(&mut Config)) -> TestRelay {
    let r = start_relay_without_key(tweak).await;
    r.relay.registry().set_join_hash(&join_hash(&r.key.join())).unwrap();
    r
}

impl TestRelay {
    /// Stops the relay and starts a new one on the same data dir and config (new port).
    pub async fn restart(self) -> TestRelay {
        let TestRelay { relay, data, key, config } = self;
        relay.stop().await;
        let relay = Relay::start(opts(&data, &config)).await.expect("relay restarts");
        TestRelay { relay, data, key, config }
    }

    /// Stops the relay, runs `f` on its data dir (to edit what it wrote), and starts it again like `restart`.
    pub async fn restart_with(self, f: impl FnOnce(&std::path::Path)) -> TestRelay {
        let TestRelay { relay, data, key, config } = self;
        relay.stop().await;
        f(data.path());
        let relay = Relay::start(opts(&data, &config)).await.expect("relay restarts");
        TestRelay { relay, data, key, config }
    }

    /// The relay's run log so far.
    pub fn log_text(&self) -> String {
        std::fs::read_to_string(self.data.path().join("relay.log")).unwrap_or_default()
    }
}

/// Audit records of event `ev`, after flushing what is pending.
pub fn audit_lines(r: &TestRelay, ev: &str) -> Vec<Value> {
    r.relay.audit().flush();
    rapp_relay::audit::read(r.data.path(), None, None, Some(ev)).unwrap()
}

/// Another handle on the same key pair (Identity is not Clone).
pub fn same_identity(id: &Identity) -> Identity {
    Identity { cert: id.cert.clone(), key: id.key.clone_key(), fp: id.fp }
}

pub fn client_endpoint() -> quinn::Endpoint {
    quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap()
}

pub fn join_hex(key: &Key) -> String {
    data_encoding::HEXLOWER.encode(&key.join())
}

pub struct FakeDevice {
    pub id: Identity,
    pub conn: quinn::Connection,
    pub pushes: mpsc::UnboundedReceiver<(Push, Option<BiStream>)>,
    _endpoint: quinn::Endpoint,
}

impl FakeDevice {
    /// A new identity, pinning the relay's fingerprint.
    pub async fn dial(r: &TestRelay) -> FakeDevice {
        FakeDevice::dial_as(r, Identity::generate().unwrap()).await.expect("dial relay")
    }

    pub async fn dial_as(r: &TestRelay, id: Identity) -> Result<FakeDevice> {
        FakeDevice::dial_to(r.relay.addr, id, Expect::Pin(r.relay.fp.prefix16())).await
    }

    /// A device dialing a relay that runs elsewhere (another process), pinning its fingerprint.
    pub async fn dial_remote(addr: SocketAddr, relay_fp: &Fp, id: Identity) -> Result<FakeDevice> {
        FakeDevice::dial_with(addr, id, Expect::Pin(relay_fp.prefix16()), true).await
    }

    /// Dials `addr` from a fresh client endpoint; errors carry the `quinn::ConnectionError`.
    pub async fn dial_to(addr: SocketAddr, id: Identity, expect: Expect) -> Result<FakeDevice> {
        FakeDevice::dial_with(addr, id, expect, true).await
    }

    /// `auto_reply`: answer every `Incoming` with `{"ok":true}` (it still goes to `pushes`).
    async fn dial_with(addr: SocketAddr, id: Identity, expect: Expect, auto_reply: bool) -> Result<FakeDevice> {
        let endpoint = client_endpoint();
        let cc = tls::client_config(&id, tls::ALPN_RELAY, expect)?;
        let conn = tokio::time::timeout(WAIT, endpoint.connect_with(cc, addr, tls::SNI)?).await??;
        let (tx, pushes) = mpsc::unbounded_channel();
        tokio::spawn(pump(conn.clone(), tx, auto_reply));
        Ok(FakeDevice { id, conn, pushes, _endpoint: endpoint })
    }

    /// A new identity, connected and enrolled.
    pub async fn enrolled(r: &TestRelay) -> FakeDevice {
        FakeDevice::enrolled_as(r, Identity::generate().unwrap()).await
    }

    /// `id`, connected and enrolled (enrolling again is a no-op for a device the relay knows).
    pub async fn enrolled_as(r: &TestRelay, id: Identity) -> FakeDevice {
        let d = FakeDevice::dial_as(r, id).await.expect("dial relay");
        let v = d.enroll(&r.key).await;
        assert_eq!(v["ok"], true, "enroll: {v}");
        d
    }

    /// Like `enrolled`, but never answers `Incoming`.
    pub async fn enrolled_silent(r: &TestRelay) -> FakeDevice {
        let expect = Expect::Pin(r.relay.fp.prefix16());
        let id = Identity::generate().unwrap();
        let d = FakeDevice::dial_with(r.relay.addr, id, expect, false).await.expect("dial relay");
        let v = d.enroll(&r.key).await;
        assert_eq!(v["ok"], true, "enroll: {v}");
        d
    }

    pub async fn register(&self, id: &str, lan: &[&str]) -> Value {
        self.req(&Req::Register { id: id.into(), lan: lan.iter().map(|s| s.to_string()).collect(), kind: None }).await
    }

    /// `register` saying what the device is.
    pub async fn register_as(&self, id: &str, kind: DeviceKind) -> Value {
        self.req(&Req::Register { id: id.into(), lan: Vec::new(), kind: Some(kind) }).await
    }

    pub async fn revoke(&self, target: &str) -> Value {
        self.req(&Req::Revoke { target: target.into() }).await
    }

    pub async fn connect_to(&self, id: &str) -> Value {
        self.req(&Req::Connect { id: id.into() }).await
    }

    /// Sends a `relay` request and returns the stream without waiting for anything. On success
    /// the first bytes on it come from the target; on failure it carries one JSON line.
    pub async fn relay_to(&self, id: &str) -> Result<BufReader<BiStream>> {
        self.relay_to_with(id, &[]).await
    }

    /// Like `relay_to`, with `first` sent in the same write as the request line.
    pub async fn relay_to_with(&self, id: &str, first: &[u8]) -> Result<BufReader<BiStream>> {
        let (mut send, recv) = self.conn.open_bi().await?;
        let mut bytes = serde_json::to_vec(&Req::Relay { id: id.into() })?;
        bytes.push(b'\n');
        bytes.extend_from_slice(first);
        send.write_all(&bytes).await?;
        Ok(BufReader::new(tls::bi((send, recv))))
    }

    /// This device's address as the relay sees it.
    pub fn local_addr(&self) -> SocketAddr {
        self._endpoint.local_addr().unwrap()
    }

    /// The next push of any kind, within `WAIT`.
    pub async fn next_push(&mut self) -> Push {
        let got = tokio::time::timeout(WAIT, self.pushes.recv()).await.expect("a push within WAIT");
        got.expect("push channel open").0
    }

    /// The next `Incoming` as `(peer, fp)`, skipping other pushes.
    pub async fn next_incoming(&mut self) -> (String, Fp) {
        loop {
            if let Push::Incoming { peer, fp } = self.next_push().await {
                return (peer, fp);
            }
        }
    }

    /// The next `Relayed` as `(peer, fp, stream)`, skipping other pushes. The stream starts right
    /// after the `Relayed` line: what follows is the initiator's bytes.
    pub async fn next_relayed(&mut self) -> (String, Fp, BiStream) {
        loop {
            let got = tokio::time::timeout(WAIT, self.pushes.recv()).await.expect("a push within WAIT");
            if let (Push::Relayed { peer, fp }, Some(st)) = got.expect("push channel open") {
                return (peer, fp, st);
            }
        }
    }

    /// The next `Revoked` list, skipping other pushes.
    pub async fn next_revoked(&mut self) -> Vec<Fp> {
        loop {
            if let Push::Revoked { fps } = self.next_push().await {
                return fps;
            }
        }
    }

    /// Closes the connection (code 0) and waits until the close has gone out.
    pub async fn close(self) {
        self.conn.close(0u32.into(), b"bye");
        let _ = tokio::time::timeout(WAIT, self._endpoint.wait_idle()).await;
    }

    /// Opens a stream, writes `bytes` as they are, finishes, and reads one reply line.
    pub async fn raw(&self, bytes: &[u8]) -> Result<Value> {
        let (mut send, recv) = self.conn.open_bi().await?;
        send.write_all(bytes).await?;
        let _ = send.finish();
        let mut r = BufReader::new(recv);
        tokio::time::timeout(WAIT, read_json(&mut r, 64 * 1024)).await?
    }

    /// One request, one reply line.
    pub async fn req(&self, req: &Req) -> Value {
        let mut line = serde_json::to_vec(req).unwrap();
        line.push(b'\n');
        self.raw(&line).await.expect("request got a reply")
    }

    pub async fn enroll(&self, key: &Key) -> Value {
        self.req(&Req::Enroll { join: join_hex(key) }).await
    }
}

/// Hands every stream the relay opens to `tx`: bi streams with their first line read (a byte at a
/// time, so a `Relayed` stream is handed on right after its line), uni streams read whole. Ends
/// quietly when the connection does. With `auto_reply`, every `Incoming` is answered `{"ok":true}` before it is handed on.
async fn pump(conn: quinn::Connection, tx: mpsc::UnboundedSender<(Push, Option<BiStream>)>, auto_reply: bool) {
    loop {
        tokio::select! {
            bi = conn.accept_bi() => {
                let Ok((mut send, mut recv)) = bi else { return };
                let tx = tx.clone();
                tokio::spawn(async move {
                    if let Ok(p) = read_push(&mut recv).await {
                        if auto_reply && matches!(p, Push::Incoming { .. }) {
                            let mut line = json!({"ok": true}).to_string().into_bytes();
                            line.push(b'\n');
                            let _ = send.write_all(&line).await;
                            let _ = send.finish();
                        }
                        let _ = tx.send((p, Some(tls::bi((send, recv)))));
                    }
                });
            }
            uni = conn.accept_uni() => {
                let Ok(mut recv) = uni else { return };
                let tx = tx.clone();
                tokio::spawn(async move {
                    if let Ok(b) = recv.read_to_end(8192).await {
                        if let Ok(p) = serde_json::from_slice::<Push>(b.trim_ascii()) {
                            let _ = tx.send((p, None));
                        }
                    }
                });
            }
        }
    }
}

/// One line read a byte at a time, so the bytes after it stay in the stream.
async fn read_push(recv: &mut quinn::RecvStream) -> Result<Push> {
    let mut line = Vec::new();
    loop {
        let mut b = [0u8; 1];
        recv.read_exact(&mut b).await?;
        if b[0] == b'\n' {
            return Ok(serde_json::from_slice(&line)?);
        }
        line.push(b[0]);
        if line.len() > 8192 {
            bail!("push line too long");
        }
    }
}

// ------------------------------------------------------------ users (spec 2026-12-03 multi-user)

struct Len32;
impl ring::hkdf::KeyType for Len32 {
    fn len(&self) -> usize {
        32
    }
}

pub fn hkdf(ikm: &[u8], label: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    let label = [label.as_bytes()];
    ring::hkdf::Salt::new(ring::hkdf::HKDF_SHA256, &[]).extract(ikm).expand(&label, Len32).unwrap().fill(&mut out).unwrap();
    out
}

pub fn hex(b: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(b)
}

/// A fresh activation code's (id, seal) as hex, the way the admin CLI makes them.
pub fn new_activation() -> (String, String) {
    let code: [u8; 32] = std::array::from_fn(|_| rand_byte());
    (hex(&hkdf(&code, "rapp activate id/1")), hex(&hkdf(&code, "rapp activate seal/1")))
}

fn rand_byte() -> u8 {
    use ring::rand::SecureRandom;
    let mut b = [0u8; 1];
    ring::rand::SystemRandom::new().fill(&mut b).unwrap();
    b[0]
}

/// A random user id (64 hex).
pub fn new_tenant() -> String {
    hex(&std::array::from_fn::<u8, 32, _>(|_| rand_byte()))
}

/// The `box` the activation page sends: nonce ‖ AES-256-GCM(seal, key hash, aad = id), base64url.
pub fn seal_box(seal_hex: &str, id: &str, key_hash: &[u8; 32]) -> String {
    use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
    let seal = data_encoding::HEXLOWER.decode(seal_hex.as_bytes()).unwrap();
    let nonce: [u8; 12] = std::array::from_fn(|_| rand_byte());
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &seal).unwrap());
    let mut buf = key_hash.to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(id.as_bytes()), &mut buf).unwrap();
    let mut raw = nonce.to_vec();
    raw.extend_from_slice(&buf);
    data_encoding::BASE64URL_NOPAD.encode(&raw)
}

pub fn key_hash_bytes(k: &Key) -> [u8; 32] {
    data_encoding::HEXLOWER.decode(join_hash(&k.join()).as_bytes()).unwrap().try_into().unwrap()
}

/// One line to the activation entry and its reply (None: closed without one).
pub async fn tcp_line(addr: SocketAddr, line: &[u8]) -> Option<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut st = tokio::net::TcpStream::connect(addr).await.ok()?;
    st.write_all(line).await.ok()?;
    let mut out = Vec::new();
    tokio::time::timeout(WAIT, st.read_to_end(&mut out)).await.ok()?.ok()?;
    serde_json::from_slice(out.split(|&c| c == b'\n').next()?).ok()
}

pub async fn activate(r: &TestRelay, id: &str, b: &str) -> Option<Value> {
    let line = format!("{}\n", json!({"op": "activate", "id": id, "box": b}));
    tcp_line(r.relay.tcp_addr.expect("tcp on"), line.as_bytes()).await
}

pub async fn admin(r: &TestRelay, req: Value) -> Value {
    tokio::time::timeout(WAIT, rapp_relay::admin::call(r.data.path(), req)).await.expect("admin reply").expect("admin call")
}

/// Opens tenant `t` and activates it with a new key, the whole way: invite, box, TCP. The key.
pub async fn new_user(r: &TestRelay, t: &str) -> Key {
    let (id, seal) = new_activation();
    let v = admin(r, json!({"cmd": "tenant_invite", "tenant": t, "id": id, "seal": seal})).await;
    assert_eq!(v["ok"], true, "{v}");
    let key = Key::new_for_relay(&r.relay.fp);
    let v = activate(r, &id, &seal_box(&seal, &id, &key_hash_bytes(&key))).await.expect("a reply");
    assert_eq!(v["ok"], true, "{v}");
    key
}

impl FakeDevice {
    /// Dials and enrolls with `key`.
    pub async fn enrolled_with(r: &TestRelay, key: &Key) -> FakeDevice {
        let d = FakeDevice::dial(r).await;
        let v = d.enroll(key).await;
        assert_eq!(v["ok"], true, "{v}");
        d
    }
}
