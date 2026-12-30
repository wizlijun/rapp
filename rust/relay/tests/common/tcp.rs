//! A device on the TCP relay (spec 2026-12-03 relay multi-user §8.9, api/tcp.md), only for tests:
//! TLS 1.3 with its certificate, yamux as the client, the `close` line.

use std::future::poll_fn;
use std::net::SocketAddr;
use std::task::Poll;

use anyhow::{anyhow, bail, Result};
use rapp_wire::line::read_json;
use rapp_wire::msg::{Push, Req};
use rapp_wire::tls::{self, Expect};
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot, watch};
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt, TokioAsyncReadCompatExt};

use super::{join_hex, TestRelay, WAIT};

pub type TStream = Compat<yamux::Stream>;

/// How a TCP connection ended, as the device saw it.
#[derive(Clone, Debug, PartialEq)]
pub enum Closed {
    /// The relay's `close` line: code and reason.
    Line(u64, String),
    /// Gone without one.
    Lost,
}

pub struct TcpDevice {
    pub id: Identity,
    opens: mpsc::UnboundedSender<oneshot::Sender<yamux::Result<yamux::Stream>>>,
    pub pushes: mpsc::UnboundedReceiver<(Push, Option<TStream>)>,
    close: watch::Receiver<Option<Closed>>,
    kill: Option<oneshot::Sender<()>>,
    pub local: SocketAddr,
}

/// TLS to `addr` with `id`'s certificate, pinning `expect`.
pub async fn tls_connect(
    addr: SocketAddr,
    cfg: std::sync::Arc<rustls::ClientConfig>,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>> {
    let tcp = TcpStream::connect(addr).await?;
    let name = rustls::pki_types::ServerName::try_from(tls::SNI)?.to_owned();
    Ok(tokio::time::timeout(WAIT, tokio_rustls::TlsConnector::from(cfg).connect(name, tcp)).await??)
}

impl TcpDevice {
    pub async fn dial(r: &TestRelay) -> TcpDevice {
        TcpDevice::dial_as(r, Identity::generate().unwrap()).await.expect("dial relay over tcp")
    }

    pub async fn dial_as(r: &TestRelay, id: Identity) -> Result<TcpDevice> {
        TcpDevice::dial_with(r, id, true).await
    }

    /// `auto_reply`: answer every `incoming` with `{"ok":true}`.
    pub async fn dial_with(r: &TestRelay, id: Identity, auto_reply: bool) -> Result<TcpDevice> {
        let addr = r.relay.tcp_addr.ok_or_else(|| anyhow!("tcp off"))?;
        TcpDevice::dial_to(addr, &r.relay.fp, id, auto_reply).await
    }

    /// A relay that runs elsewhere (another process), pinning its fingerprint.
    pub async fn dial_to(addr: SocketAddr, relay_fp: &rapp_wire::Fp, id: Identity, auto_reply: bool) -> Result<TcpDevice> {
        let cfg = tls::tcp_client(&id, Expect::Pin(relay_fp.prefix16()))?;
        let tls = tls_connect(addr, cfg).await?;
        let local = tls.get_ref().0.local_addr()?;
        let conn = yamux::Connection::new(tls.compat(), yamux::Config::default(), yamux::Mode::Client);
        let (opens, open_rx) = mpsc::unbounded_channel();
        let (push_tx, pushes) = mpsc::unbounded_channel();
        let (close_tx, close) = watch::channel(None);
        let (kill, kill_rx) = oneshot::channel();
        tokio::spawn(drive(conn, open_rx, push_tx, close_tx, kill_rx, auto_reply));
        Ok(TcpDevice { id, opens, pushes, close, kill: Some(kill), local })
    }

    /// Dials and enrolls with `key`.
    pub async fn enrolled_with(r: &TestRelay, key: &Key) -> TcpDevice {
        let d = TcpDevice::dial(r).await;
        let v = d.enroll(key).await;
        assert_eq!(v["ok"], true, "{v}");
        d
    }

    pub async fn enrolled(r: &TestRelay) -> TcpDevice {
        TcpDevice::enrolled_with(r, &r.key).await
    }

    pub async fn open(&self) -> Result<TStream> {
        let (tx, rx) = oneshot::channel();
        self.opens.send(tx).map_err(|_| anyhow!("connection gone"))?;
        Ok(tokio::time::timeout(WAIT, rx).await??.map_err(|e| anyhow!("{e}"))?.compat())
    }

    /// Opens a stream, writes `bytes`, ends the write side, reads one reply line.
    pub async fn raw(&self, bytes: &[u8]) -> Result<Value> {
        let mut st = self.open().await?;
        st.write_all(bytes).await?;
        st.shutdown().await?;
        let mut r = BufReader::new(st);
        tokio::time::timeout(WAIT, read_json(&mut r, 64 * 1024)).await?
    }

    pub async fn req(&self, req: &Req) -> Value {
        let mut line = serde_json::to_vec(req).unwrap();
        line.push(b'\n');
        self.raw(&line).await.expect("request got a reply")
    }

    pub async fn enroll(&self, key: &Key) -> Value {
        self.req(&Req::Enroll { join: join_hex(key) }).await
    }

    pub async fn register(&self, id: &str, lan: &[&str]) -> Value {
        self.req(&Req::Register { id: id.into(), lan: lan.iter().map(|s| s.to_string()).collect(), kind: None }).await
    }

    pub async fn connect_to(&self, id: &str) -> Value {
        self.req(&Req::Connect { id: id.into() }).await
    }

    /// A `relay` request with `first` in the same write; the stream as it is.
    pub async fn relay_to_with(&self, id: &str, first: &[u8]) -> Result<BufReader<TStream>> {
        let mut st = self.open().await?;
        let mut bytes = serde_json::to_vec(&Req::Relay { id: id.into() })?;
        bytes.push(b'\n');
        bytes.extend_from_slice(first);
        st.write_all(&bytes).await?;
        Ok(BufReader::new(st))
    }

    pub async fn next_push(&mut self) -> Push {
        let got = tokio::time::timeout(WAIT, self.pushes.recv()).await.expect("a push within WAIT");
        got.expect("push channel open").0
    }

    pub async fn next_revoked(&mut self) -> Vec<rapp_wire::Fp> {
        loop {
            if let Push::Revoked { fps } = self.next_push().await {
                return fps;
            }
        }
    }

    pub async fn next_relayed(&mut self) -> (String, rapp_wire::Fp, TStream) {
        loop {
            let got = tokio::time::timeout(WAIT, self.pushes.recv()).await.expect("a push within WAIT");
            if let (Push::Relayed { peer, fp }, Some(st)) = got.expect("push channel open") {
                return (peer, fp, st);
            }
        }
    }

    /// How the connection ended (waits up to `within`).
    pub async fn closed_within(&self, within: std::time::Duration) -> Closed {
        let mut c = self.close.clone();
        let got = tokio::time::timeout(within, c.wait_for(|x| x.is_some())).await.expect("closed in time");
        let seen = got.unwrap().clone();
        seen.expect("set")
    }

    pub async fn closed(&self) -> Closed {
        self.closed_within(WAIT).await
    }

    pub fn is_open(&self) -> bool {
        self.close.borrow().is_none()
    }

    /// Drops the connection without a word (TCP FIN, nothing else).
    pub fn kill(&mut self) {
        if let Some(k) = self.kill.take() {
            let _ = k.send(());
        }
    }
}

async fn drive(
    mut conn: yamux::Connection<Compat<tokio_rustls::client::TlsStream<TcpStream>>>,
    mut opens: mpsc::UnboundedReceiver<oneshot::Sender<yamux::Result<yamux::Stream>>>,
    pushes: mpsc::UnboundedSender<(Push, Option<TStream>)>,
    close: watch::Sender<Option<Closed>>,
    mut kill: oneshot::Receiver<()>,
    auto_reply: bool,
) {
    enum Ev {
        In(yamux::Stream),
        Gone,
        Open(oneshot::Sender<yamux::Result<yamux::Stream>>),
        Opened(yamux::Result<yamux::Stream>),
        Kill,
    }
    let mut waiting: std::collections::VecDeque<oneshot::Sender<yamux::Result<yamux::Stream>>> = Default::default();
    let close = std::sync::Arc::new(close);
    loop {
        let want = !waiting.is_empty();
        let ev = poll_fn(|cx| {
            match conn.poll_next_inbound(cx) {
                Poll::Ready(Some(Ok(s))) => return Poll::Ready(Ev::In(s)),
                Poll::Ready(_) => return Poll::Ready(Ev::Gone),
                Poll::Pending => {}
            }
            if want {
                if let Poll::Ready(r) = conn.poll_new_outbound(cx) {
                    return Poll::Ready(Ev::Opened(r));
                }
            }
            if let Poll::Ready(Some(tx)) = opens.poll_recv(cx) {
                return Poll::Ready(Ev::Open(tx));
            }
            if std::pin::Pin::new(&mut kill).poll(cx).is_ready() {
                return Poll::Ready(Ev::Kill);
            }
            Poll::Pending
        })
        .await;
        match ev {
            Ev::In(s) => {
                let (pushes, close) = (pushes.clone(), close.clone());
                tokio::spawn(async move {
                    let mut st = s.compat();
                    let Ok(line) = read_line(&mut st).await else { return };
                    let Ok(v) = serde_json::from_slice::<Value>(&line) else { return };
                    if v["op"] == "close" {
                        let code = v["code"].as_u64().unwrap_or(u64::MAX);
                        let reason = v["reason"].as_str().unwrap_or_default().to_string();
                        close.send_if_modified(|c| {
                            c.is_none().then(|| *c = Some(Closed::Line(code, reason))).is_some()
                        });
                        return;
                    }
                    let Ok(p) = serde_json::from_value::<Push>(v) else { return };
                    match p {
                        Push::Incoming { .. } => {
                            if auto_reply {
                                let mut line = json!({"ok": true}).to_string().into_bytes();
                                line.push(b'\n');
                                let _ = st.write_all(&line).await;
                                let _ = st.shutdown().await;
                            }
                            let _ = pushes.send((p, Some(st)));
                        }
                        Push::Relayed { .. } => {
                            let _ = pushes.send((p, Some(st)));
                        }
                        // One line on a stream the device only reads.
                        _ => {
                            let _ = pushes.send((p, None));
                        }
                    }
                });
            }
            Ev::Gone | Ev::Kill => break,
            Ev::Open(tx) => waiting.push_back(tx),
            Ev::Opened(r) => {
                if let Some(tx) = waiting.pop_front() {
                    let _ = tx.send(r);
                }
            }
        }
    }
    drop(conn);
    // Lets a close line that is still being read land first.
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    close.send_if_modified(|c| c.is_none().then(|| *c = Some(Closed::Lost)).is_some());
}

use std::future::Future;

/// One line, a byte at a time, so what follows stays in the stream.
async fn read_line(st: &mut TStream) -> Result<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let mut b = [0u8; 1];
        st.read_exact(&mut b).await?;
        if b[0] == b'\n' {
            return Ok(line);
        }
        line.push(b[0]);
        if line.len() > 8192 {
            bail!("line too long");
        }
    }
}

/// Accepts any server certificate (still checking its TLS 1.3 handshake signature): for clients
/// the relay must turn away on its own.
pub fn accept_any_server() -> std::sync::Arc<dyn rustls::client::danger::ServerCertVerifier> {
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::crypto::WebPkiSupportedAlgorithms;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{DigitallySignedStruct, SignatureScheme};

    #[derive(Debug)]
    struct AnyServer(WebPkiSupportedAlgorithms);

    impl ServerCertVerifier for AnyServer {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.0.supported_schemes()
        }
    }

    std::sync::Arc::new(AnyServer(rustls::crypto::ring::default_provider().signature_verification_algorithms))
}
