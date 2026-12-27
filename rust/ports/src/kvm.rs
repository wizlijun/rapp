//! KVM shares (rapp-edge design §4): a JetKVM's web page, with its video and keyboard/mouse, through rApp.
//!
//! The page and its signaling go over the share's TCP port as any web share. The video does not: the browser and
//! the JetKVM's WebRTC (pion) talk UDP to the addresses in their ICE candidates, and the JetKVM gives only its LAN
//! address, which a browser elsewhere cannot reach. So, on the visiting device, a connection to a KVM share that is
//! the signaling WebSocket (`SIGNALING`) is read as it goes:
//!
//! - The first message from the JetKVM must be `device-metadata` with a `deviceVersion` of `KNOWN` (0.5.x, as
//!   measured on 0.5.6). Anything else and the whole connection goes through unchanged: no guessing at a format.
//! - Each `new-ice-candidate` from the JetKVM whose address is one of the JetKVM's own (the forward's reply lists
//!   them) gets `127.0.0.1:<port>` instead, a UDP port opened here for it. Nothing else is changed.
//! - What the browser sends to that port goes to the JetKVM in a frame on a `kvm_udp` stream of the same rApp
//!   connection, and the JetKVM side (`serve_udp`) sends it on to the candidate's own address; replies come back
//!   the same way.
//!
//! A stream, not QUIC datagrams: through the relay the connection is a splice of streams (and over the TCP relay a
//! yamux stream), with no datagrams to carry. Frames are length-prefixed; a frame that cannot be queued is
//! dropped (`QUEUE`), as a congested UDP path would, so that a slow link loses packets instead of building up
//! delay. The size of a UDP payload is not limited by the link's MTU here; one above `FRAME_MAX` is dropped.
//!
//! One browser at a time per share (the JetKVM itself has one session): a second signaling connection is answered
//! `409` with the reason, here and on the device (`Device::enter`).

use crate::carry::Carrier;
use crate::maps::Map;
use rapp_conn::Pipe;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;

/// The path of the JetKVM's signaling WebSocket (measured on 0.5.6).
pub const SIGNALING: &str = "/webrtc/signaling/client";
/// The `deviceVersion` prefix whose messages are known.
pub const KNOWN: &str = "0.5.";
/// The longest HTTP head read before giving up on reading it (and passing the connection through).
const HEAD_MAX: usize = 16 * 1024;
/// The largest WebSocket message looked into; a longer one passes through unread.
const MESSAGE_MAX: u64 = 1 << 20;
/// Frames waiting for a stream, per direction; one more is dropped.
pub const QUEUE: usize = 512;
/// The largest UDP payload carried.
pub const FRAME_MAX: usize = u16::MAX as usize - 6;
/// The address of a control frame (one that carries a JSON note, not a datagram).
const CONTROL: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0);
/// How often a busy session tells `Carrier::traffic`.
const TICK: Duration = Duration::from_secs(5);

/// What the device side is told when a second browser opens the page, and what that browser gets.
pub const BUSY: &str = "busy";
const BUSY_PAGE: &str = "这台 JetKVM 已经有一个浏览器在看了：同一时间只能开一个。先关掉那个页面再试。\nThis JetKVM is already open in another browser. Only one at a time: close that one first.\n";

/// The JetKVM's own addresses, from a forward's reply: Some for a KVM share.
pub fn addrs(reply: &Value) -> Option<Vec<Ipv4Addr>> {
    let list = reply["kvm"]["addrs"].as_array()?;
    Some(list.iter().filter_map(|a| a.as_str()?.parse().ok()).collect())
}

/// The reply a device gives a forward to a KVM share: its own addresses.
pub fn reply(own: &[Ipv4Addr]) -> Value {
    json!({"kvm": {"addrs": own.iter().map(|a| a.to_string()).collect::<Vec<_>>()}})
}

// ----- candidates and messages -----

/// `candidate` (an ICE candidate line) with its address and port changed by `place` when it is a UDP candidate
/// on one of `own`: `place` gets the original address and gives the local port to use (None: leave it).
pub fn rewrite_candidate(candidate: &str, own: &[Ipv4Addr], place: &mut dyn FnMut(SocketAddrV4) -> Option<u16>) -> Option<String> {
    let mut f: Vec<&str> = candidate.split(' ').collect();
    // candidate:<foundation> <component> <transport> <priority> <address> <port> typ <type> …
    if f.len() < 8 || !f[0].starts_with("candidate:") || !f[2].eq_ignore_ascii_case("udp") || f[6] != "typ" {
        return None;
    }
    let ip: Ipv4Addr = f[4].parse().ok()?;
    let port: u16 = f[5].parse().ok()?;
    if !own.contains(&ip) {
        return None;
    }
    let local = place(SocketAddrV4::new(ip, port))?;
    let local = local.to_string();
    f[4] = "127.0.0.1";
    f[5] = &local;
    Some(f.join(" "))
}

/// What was made of the first message from the JetKVM.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// Nothing yet.
    First,
    /// `device-metadata` with a known version: candidates are rewritten.
    Known(String),
    /// Something else (the version when there was one): everything passes through.
    Unknown(Option<String>),
}

/// Reads the JetKVM's messages on one signaling connection (`message` each, in order).
pub struct Rewriter {
    own: Vec<Ipv4Addr>,
    pub seen: Seen,
}

impl Rewriter {
    pub fn new(own: Vec<Ipv4Addr>) -> Rewriter {
        Rewriter { own, seen: Seen::First }
    }

    /// One text message from the JetKVM: the text to send instead, when it is changed. The first message decides
    /// `seen`; `place` is as for `rewrite_candidate`.
    pub fn message(&mut self, text: &str, place: &mut dyn FnMut(SocketAddrV4) -> Option<u16>) -> Option<String> {
        let v: Option<Value> = serde_json::from_str(text).ok();
        if self.seen == Seen::First {
            self.seen = first(v.as_ref());
            return None;
        }
        if !matches!(self.seen, Seen::Known(_)) {
            return None;
        }
        let v = v?;
        if v["type"] != "new-ice-candidate" {
            return None;
        }
        let old = v["data"]["candidate"].as_str()?;
        let new = rewrite_candidate(old, &self.own, place)?;
        // Only the candidate's text changes; the rest of the message stays as the JetKVM wrote it.
        let (from, to) = (Value::from(old).to_string(), Value::from(new.as_str()).to_string());
        if text.matches(&from).count() == 1 {
            return Some(text.replacen(&from, &to, 1));
        }
        let mut v = v;
        v["data"]["candidate"] = json!(new);
        Some(v.to_string())
    }
}

fn first(v: Option<&Value>) -> Seen {
    let Some(v) = v else { return Seen::Unknown(None) };
    let version = v["data"]["deviceVersion"].as_str().map(str::to_string);
    match version {
        Some(ver) if v["type"] == "device-metadata" && ver.starts_with(KNOWN) => Seen::Known(ver),
        ver => Seen::Unknown(ver),
    }
}

// ----- HTTP heads -----

/// Reads from `r` until the end of an HTTP head (an empty line) or `HEAD_MAX` bytes or the end: all that was
/// read, and where the head ends in it (None: no whole head).
async fn read_head<R: AsyncRead + Unpin + ?Sized>(r: &mut R) -> io::Result<(Vec<u8>, Option<usize>)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            return Ok((buf, Some(i + 4)));
        }
        if buf.len() >= HEAD_MAX {
            return Ok((buf, None));
        }
        let n = r.read(&mut chunk).await?;
        if n == 0 {
            return Ok((buf, None));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The head is the browser asking for the signaling WebSocket.
pub fn is_signaling(head: &str) -> bool {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let path = target.split('?').next().unwrap_or("");
    let upgrade = lines.any(|l| {
        let (k, v) = l.split_once(':').unwrap_or((l, ""));
        k.trim().eq_ignore_ascii_case("upgrade") && v.trim().eq_ignore_ascii_case("websocket")
    });
    method == "GET" && path == SIGNALING && upgrade
}

/// The head without `Sec-WebSocket-Extensions`: no compression is agreed on, so the messages can be read.
pub fn without_extensions(head: &str) -> String {
    head.split("\r\n")
        .filter(|l| !l.split_once(':').is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("sec-websocket-extensions")))
        .collect::<Vec<_>>()
        .join("\r\n")
}

// ----- WebSocket frames -----

/// Copies WebSocket frames from `r` to `w` until the end, handing each whole, unmasked, uncompressed text
/// message to `text`, which may give the text to send instead. Everything else is copied as it came.
async fn frames<R, W>(r: &mut R, w: &mut W, mut text: impl FnMut(&str) -> Option<String>) -> io::Result<()>
where
    R: AsyncRead + Unpin + ?Sized,
    W: AsyncWrite + Unpin + ?Sized,
{
    loop {
        let mut h = [0u8; 2];
        match r.read_exact(&mut h).await {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        }
        let mut head = h.to_vec();
        let masked = h[1] & 0x80 != 0;
        let len = match h[1] & 0x7f {
            126 => {
                let mut b = [0u8; 2];
                r.read_exact(&mut b).await?;
                head.extend_from_slice(&b);
                u16::from_be_bytes(b) as u64
            }
            127 => {
                let mut b = [0u8; 8];
                r.read_exact(&mut b).await?;
                head.extend_from_slice(&b);
                u64::from_be_bytes(b)
            }
            n => n as u64,
        };
        if masked {
            let mut k = [0u8; 4];
            r.read_exact(&mut k).await?;
            head.extend_from_slice(&k);
        }
        // FIN, no RSV bits (no compression), opcode 1 (text), not masked (a server's frame).
        let readable = h[0] == 0x81 && !masked && len <= MESSAGE_MAX;
        if !readable {
            w.write_all(&head).await?;
            let copied = tokio::io::copy(&mut (&mut *r).take(len), w).await?;
            if copied < len {
                return Ok(());
            }
            w.flush().await?;
            continue;
        }
        let mut body = vec![0u8; len as usize];
        r.read_exact(&mut body).await?;
        let changed = std::str::from_utf8(&body).ok().and_then(&mut text);
        match changed {
            Some(t) => w.write_all(&text_frame(t.as_bytes())).await?,
            None => {
                w.write_all(&head).await?;
                w.write_all(&body).await?;
            }
        }
        w.flush().await?;
    }
}

/// A server's text frame (FIN, unmasked) carrying `body`.
pub fn text_frame(body: &[u8]) -> Vec<u8> {
    let mut f = vec![0x81u8];
    match body.len() {
        n if n < 126 => f.push(n as u8),
        n if n <= u16::MAX as usize => {
            f.push(126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(body);
    f
}

// ----- UDP frames on a stream -----

/// One datagram (or note) on a `kvm_udp` stream: 2 bytes of length (of what follows), the IPv4 address and port
/// it is to or from, the payload.
pub async fn write_frame<W: AsyncWrite + Unpin + ?Sized>(w: &mut W, addr: SocketAddrV4, data: &[u8]) -> io::Result<()> {
    if data.len() > FRAME_MAX {
        return Ok(());
    }
    let mut f = Vec::with_capacity(8 + data.len());
    f.extend_from_slice(&((6 + data.len()) as u16).to_be_bytes());
    f.extend_from_slice(&addr.ip().octets());
    f.extend_from_slice(&addr.port().to_be_bytes());
    f.extend_from_slice(data);
    w.write_all(&f).await
}

/// The next frame of a `kvm_udp` stream: its address, its payload in `data`. None at the end of the stream.
pub async fn read_frame<R: AsyncRead + Unpin + ?Sized>(r: &mut R, data: &mut Vec<u8>) -> io::Result<Option<SocketAddrV4>> {
    let mut n = [0u8; 2];
    match r.read_exact(&mut n).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u16::from_be_bytes(n) as usize;
    if n < 6 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "short kvm frame"));
    }
    let mut a = [0u8; 6];
    r.read_exact(&mut a).await?;
    data.resize(n - 6, 0);
    r.read_exact(data).await?;
    let addr = SocketAddrV4::new(Ipv4Addr::new(a[0], a[1], a[2], a[3]), u16::from_be_bytes([a[4], a[5]]));
    Ok(Some(addr))
}

type Frame = (SocketAddrV4, Vec<u8>);

/// Writes the frames that come on `rx` to `w` until `rx` closes or `w` fails.
async fn write_frames<W: AsyncWrite + Unpin>(mut w: W, mut rx: mpsc::Receiver<Frame>) {
    while let Some((addr, data)) = rx.recv().await {
        if write_frame(&mut w, addr, &data).await.is_err() {
            return;
        }
        // Several waiting: written together.
        while let Ok((addr, data)) = rx.try_recv() {
            if write_frame(&mut w, addr, &data).await.is_err() {
                return;
            }
        }
        if w.flush().await.is_err() {
            return;
        }
    }
}

/// Counts of one session's datagrams, for the log.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counts {
    pub sent: u64,
    pub got: u64,
    pub dropped: u64,
    pub refused: u64,
}

// ----- the device side -----

/// The KVM sessions of the device's shares: at most one per port, and what the last one made of the JetKVM's
/// signaling (`warn`: video may not connect).
#[derive(Default)]
pub struct Device {
    busy: Mutex<HashSet<u16>>,
    warn: Mutex<HashMap<u16, String>>,
}

/// A session's place on its port; given back on drop.
pub struct Held<'a>(&'a Device, u16);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.busy.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.1);
    }
}

/// What the share list says about a KVM share whose JetKVM signaling was not recognized.
pub const WARN: &str = "视频可能连不上";

impl Device {
    /// The session of `port`; None while another one is open.
    pub fn enter(&self, port: u16) -> Option<Held<'_>> {
        // Not `then_some(Held(…))`: that Held would be dropped under the lock, and give back the other's place.
        let new = self.busy.lock().unwrap_or_else(|e| e.into_inner()).insert(port);
        new.then(|| Held(self, port))
    }

    /// A note from the visiting side: `{"kvm":"ok"|"unknown","version":…}`.
    pub fn note(&self, port: u16, note: &Value) {
        let mut w = self.warn.lock().unwrap_or_else(|e| e.into_inner());
        match note["kvm"].as_str() {
            Some("ok") => {
                w.remove(&port);
            }
            Some("unknown") => {
                let why = match note["version"].as_str() {
                    Some(v) => format!("{WARN}（JetKVM {v} 的信令认不出）"),
                    None => format!("{WARN}（JetKVM 的信令认不出）"),
                };
                w.insert(port, why);
            }
            _ => {}
        }
    }

    /// Why video may not connect on `port`, when the last session found so.
    pub fn warn(&self, port: u16) -> Option<String> {
        self.warn.lock().unwrap_or_else(|e| e.into_inner()).get(&port).cloned()
    }
}

/// The device side of a `kvm_udp` stream `s`, until it ends: each frame's payload is sent from one UDP socket to
/// its address, when that is one of `own` (anything else is refused: the stream is not a way to reach other
/// machines); what comes back to that socket from an address it sent to goes back on the stream. `note` gets
/// the visiting side's notes.
pub async fn serve_udp<S>(s: S, own: Vec<Ipv4Addr>, note: impl Fn(&Value) + Send + 'static) -> io::Result<Counts>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let sock = Arc::new(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?);
    let (mut rd, wr) = tokio::io::split(s);
    let (tx, rx) = mpsc::channel::<Frame>(QUEUE);
    let sent_to: Arc<Mutex<HashSet<SocketAddrV4>>> = Arc::default();
    let counts = Arc::new(Mutex::new(Counts::default()));
    let writer = tokio::spawn(write_frames(wr, rx));
    let back = {
        let (sock, sent_to, counts) = (sock.clone(), sent_to.clone(), counts.clone());
        tokio::spawn(async move {
            let mut buf = vec![0u8; 65536];
            loop {
                let Ok((n, SocketAddr::V4(from))) = sock.recv_from(&mut buf).await else { continue };
                let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
                if !sent_to.lock().unwrap_or_else(|e| e.into_inner()).contains(&from) {
                    c.refused += 1;
                } else if tx.try_send((from, buf[..n].to_vec())).is_ok() {
                    c.got += 1;
                } else {
                    c.dropped += 1;
                }
            }
        })
    };
    let mut data = Vec::new();
    let end = loop {
        match read_frame(&mut rd, &mut data).await {
            Ok(None) => break Ok(()),
            Err(e) => break Err(e),
            Ok(Some(to)) if to == CONTROL => {
                if let Ok(v) = serde_json::from_slice::<Value>(&data) {
                    note(&v);
                }
            }
            Ok(Some(to)) if own.contains(to.ip()) => {
                sent_to.lock().unwrap_or_else(|e| e.into_inner()).insert(to);
                if sock.send_to(&data, to).await.is_ok() {
                    counts.lock().unwrap_or_else(|e| e.into_inner()).sent += 1;
                }
            }
            Ok(Some(_)) => counts.lock().unwrap_or_else(|e| e.into_inner()).refused += 1,
        }
    };
    back.abort();
    writer.abort();
    let c = *counts.lock().unwrap_or_else(|e| e.into_inner());
    end.map(|_| c)
}

// ----- the visiting side -----

static OPEN: LazyLock<Mutex<HashSet<(String, u16)>>> = LazyLock::new(Mutex::default);

/// A signaling session's place for its share on this device; given back on drop.
struct Open((String, u16));

impl Open {
    fn take(id: &str, port: u16) -> Option<Open> {
        let key = (id.to_string(), port);
        let new = OPEN.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone());
        new.then(|| Open(key))
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        OPEN.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.0);
    }
}

/// The local UDP ports of one session, one per candidate address of the JetKVM, and the browser's address on
/// each (the last one a datagram came from).
/// The browser's address on a local port: where the last datagram came from.
type Browser = Arc<Mutex<Option<SocketAddr>>>;

#[derive(Default)]
struct Ports {
    by_far: HashMap<SocketAddrV4, (Arc<UdpSocket>, Browser)>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Ports {
    /// The local port for the JetKVM's `far` address: the one it has, or a new one whose datagrams go to `tx`.
    fn place(&mut self, far: SocketAddrV4, tx: &mpsc::Sender<Frame>, counts: &Arc<Mutex<Counts>>) -> Option<u16> {
        if let Some((s, _)) = self.by_far.get(&far) {
            return s.local_addr().ok().map(|a| a.port());
        }
        let std = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        std.set_nonblocking(true).ok()?;
        let sock = Arc::new(UdpSocket::from_std(std).ok()?);
        let local = sock.local_addr().ok()?.port();
        let browser: Browser = Arc::default();
        let (s, b, tx, counts) = (sock.clone(), browser.clone(), tx.clone(), counts.clone());
        self.tasks.push(tokio::spawn(async move {
            let mut buf = vec![0u8; 65536];
            loop {
                let Ok((n, from)) = s.recv_from(&mut buf).await else { continue };
                *b.lock().unwrap_or_else(|e| e.into_inner()) = Some(from);
                let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
                if tx.try_send((far, buf[..n].to_vec())).is_ok() {
                    c.sent += 1;
                } else {
                    c.dropped += 1;
                }
            }
        }));
        self.by_far.insert(far, (sock, browser));
        Some(local)
    }

    /// Where a datagram from the JetKVM's `from` goes: its local socket and the browser's address there.
    fn back(&self, from: SocketAddrV4) -> Option<(Arc<UdpSocket>, SocketAddr)> {
        let (s, b) = self.by_far.get(&from)?;
        let b = (*b.lock().unwrap_or_else(|e| e.into_inner()))?;
        Some((s.clone(), b))
    }
}

impl Drop for Ports {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

async fn plain<C: Carrier>(c: &C, tcp: &mut TcpStream, far: &mut Pipe, read: &[u8]) {
    if far.write_all(read).await.is_err() {
        return;
    }
    let meter = rapp_net::quic::Meter::default();
    let _ = rapp_net::quic::splice_watched(tcp, far, &meter, rapp_net::quic::TRAFFIC_TICK, || c.traffic()).await;
}

async fn refuse_page(tcp: &mut TcpStream) {
    let page = format!(
        "HTTP/1.1 409 Conflict\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{BUSY_PAGE}",
        BUSY_PAGE.len()
    );
    let _ = tcp.write_all(page.as_bytes()).await;
    let _ = tcp.shutdown().await;
}

/// A connection to a KVM share of `map`'s device, whose forward `far` is open and whose own addresses are `own`:
/// the signaling WebSocket as the module says, anything else passed through.
pub(crate) async fn carry<C: Carrier>(c: &C, mut tcp: TcpStream, mut far: Pipe, map: &Map, own: Vec<Ipv4Addr>) {
    let Ok((read, end)) = read_head(&mut tcp).await else { return };
    let head = end.and_then(|e| std::str::from_utf8(&read[..e]).ok());
    let Some(head) = head.filter(|h| is_signaling(h)) else {
        return plain(c, &mut tcp, &mut far, &read).await;
    };
    let fields = |more: Value| {
        let mut v = json!({"id": map.id, "port": map.port, "local": map.local});
        if let (Some(v), Value::Object(m)) = (v.as_object_mut(), more) {
            v.extend(m);
        }
        v
    };
    let Some(_open) = Open::take(&map.id, map.port) else {
        c.log().event(Lvl::Warn, "kvm_busy", fields(json!({"where": "here"})));
        return refuse_page(&mut tcp).await;
    };
    let udp = match c.open_udp(&map.id, map.port).await {
        Ok(u) => u,
        Err(e) if e == BUSY => {
            c.log().event(Lvl::Warn, "kvm_busy", fields(json!({"where": "device"})));
            return refuse_page(&mut tcp).await;
        }
        Err(e) => {
            // An older device, or one that cannot open UDP: the page still works, the video does not.
            c.log().event(Lvl::Warn, "kvm_no_udp", fields(json!({"reason": e})));
            return plain(c, &mut tcp, &mut far, &read).await;
        }
    };
    let end = end.unwrap_or(read.len());
    let mut first = without_extensions(head).into_bytes();
    first.extend_from_slice(&read[end..]);
    if far.write_all(&first).await.is_err() {
        return;
    }
    c.log().event(Lvl::Info, "kvm_open", fields(json!({})));
    let began = Instant::now();
    let counts = Arc::new(Mutex::new(Counts::default()));
    let (urd, uwr) = tokio::io::split(udp);
    let (tx, rx) = mpsc::channel::<Frame>(QUEUE);
    let ports = Arc::new(Mutex::new(Ports::default()));
    let writer = tokio::spawn(write_frames(uwr, rx));
    let reader = {
        let (ports, counts) = (ports.clone(), counts.clone());
        tokio::spawn(async move {
            let mut urd = urd;
            let mut data = Vec::new();
            while let Ok(Some(from)) = read_frame(&mut urd, &mut data).await {
                let to = ports.lock().unwrap_or_else(|e| e.into_inner()).back(from);
                if let Some((s, browser)) = to {
                    if s.send_to(&data, browser).await.is_ok() {
                        counts.lock().unwrap_or_else(|e| e.into_inner()).got += 1;
                    }
                }
            }
        })
    };
    let (mut trd, mut twr) = tcp.into_split();
    let (mut frd, mut fwr) = tokio::io::split(far);
    let up = async {
        let _ = tokio::io::copy(&mut trd, &mut fwr).await;
        let _ = fwr.shutdown().await;
    };
    let mut rw = Rewriter::new(own);
    let mut last = Instant::now();
    let down = async {
        // The device's answer (101 Switching Protocols) as it is, then its frames.
        let Ok((read, end)) = read_head(&mut frd).await else { return };
        let Some(end) = end.filter(|&e| read[..e].starts_with(b"HTTP/1.1 101")) else {
            // Not upgraded: nothing to read into.
            if twr.write_all(&read).await.is_ok() {
                let _ = tokio::io::copy(&mut frd, &mut twr).await;
            }
            return;
        };
        if twr.write_all(&read[..end]).await.is_err() {
            return;
        }
        // Frames that came in with the head first.
        let mut rest = (&read[end..]).chain(&mut frd);
        let tx = tx.clone();
        let _ = frames(&mut rest, &mut twr, |text| {
            if last.elapsed() >= TICK {
                last = Instant::now();
                c.traffic();
            }
            let was_first = rw.seen == Seen::First;
            let mut place = |far: SocketAddrV4| ports.lock().unwrap_or_else(|e| e.into_inner()).place(far, &tx, &counts);
            let out = rw.message(text, &mut place);
            if was_first {
                let (kind, version) = match &rw.seen {
                    Seen::Known(v) => ("ok", Some(v.clone())),
                    Seen::Unknown(v) => ("unknown", v.clone()),
                    Seen::First => ("unknown", None),
                };
                let note = json!({"kvm": kind, "version": version});
                if let Ok(b) = serde_json::to_vec(&note) {
                    let _ = tx.try_send((CONTROL, b));
                }
                let lvl = if kind == "ok" { Lvl::Info } else { Lvl::Warn };
                c.log().event(lvl, "kvm_signaling", fields(json!({"seen": kind, "version": version})));
            }
            out
        })
        .await;
    };
    tokio::select! {
        _ = up => {}
        _ = down => {}
    }
    reader.abort();
    writer.abort();
    drop(ports);
    let k = *counts.lock().unwrap_or_else(|e| e.into_inner());
    let secs = began.elapsed().as_secs();
    c.log().event(Lvl::Info, "kvm_close", fields(json!({"secs": secs, "sent": k.sent, "got": k.got, "dropped": k.dropped})));
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAND: &str = "candidate:1291721842 1 udp 2130706431 192.168.8.188 38846 typ host ufrag abcd";
    const META: &str = r#"{"type":"device-metadata","data":{"deviceVersion":"0.5.6"}}"#;

    fn own() -> Vec<Ipv4Addr> {
        vec!["192.168.8.188".parse().unwrap()]
    }

    fn msg(c: &str) -> String {
        json!({"type": "new-ice-candidate", "data": {"candidate": c, "sdpMid": "0", "sdpMLineIndex": 0, "usernameFragment": null}}).to_string()
    }

    #[test]
    fn a_udp_candidate_on_the_jetkvm_goes_to_the_local_port() {
        let mut asked = vec![];
        let got = rewrite_candidate(CAND, &own(), &mut |a| {
            asked.push(a);
            Some(41000)
        });
        assert_eq!(got.as_deref(), Some("candidate:1291721842 1 udp 2130706431 127.0.0.1 41000 typ host ufrag abcd"));
        assert_eq!(asked, vec!["192.168.8.188:38846".parse().unwrap()]);
    }

    #[test]
    fn other_candidates_are_left_alone() {
        let mut place = |_| Some(41000);
        for c in [
            "candidate:1 1 udp 2130706431 10.0.0.9 38846 typ host",
            "candidate:1 1 tcp 2130706431 192.168.8.188 38846 typ host tcptype passive",
            "candidate:1 1 udp 2130706431 fe80::1 38846 typ host",
            "candidate:1 1 udp 2130706431 abc.local 38846 typ host",
            "",
            "candidate:1 1 udp",
        ] {
            assert_eq!(rewrite_candidate(c, &own(), &mut place), None, "{c}");
        }
    }

    #[test]
    fn known_metadata_then_candidates_are_rewritten_and_only_the_candidate_changes() {
        let mut rw = Rewriter::new(own());
        let mut place = |_| Some(41000);
        assert_eq!(rw.message(META, &mut place), None);
        assert_eq!(rw.seen, Seen::Known("0.5.6".into()));
        let original = msg(CAND);
        let got = rw.message(&original, &mut place).unwrap();
        assert_eq!(got, original.replace("192.168.8.188 38846", "127.0.0.1 41000"));
        // The JetKVM's other messages are not touched.
        let answer = r#"{"type":"answer","data":"c2Rw"}"#;
        assert_eq!(rw.message(answer, &mut place), None);
    }

    #[test]
    fn an_unknown_version_or_format_passes_everything_through() {
        for (first, seen) in [
            (r#"{"type":"device-metadata","data":{"deviceVersion":"0.6.0"}}"#, Seen::Unknown(Some("0.6.0".into()))),
            (r#"{"type":"hello"}"#, Seen::Unknown(None)),
            ("not json", Seen::Unknown(None)),
        ] {
            let mut rw = Rewriter::new(own());
            let mut place = |_| Some(41000);
            assert_eq!(rw.message(first, &mut place), None);
            assert_eq!(rw.seen, seen);
            assert_eq!(rw.message(&msg(CAND), &mut place), None, "{first}");
        }
    }

    #[test]
    fn signaling_heads() {
        let h = "GET /webrtc/signaling/client?x=1 HTTP/1.1\r\nHost: localhost:28001\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n\r\n";
        assert!(is_signaling(h));
        assert!(!is_signaling("GET / HTTP/1.1\r\nHost: x\r\n\r\n"));
        assert!(!is_signaling("GET /webrtc/signaling/client HTTP/1.1\r\nHost: x\r\n\r\n"));
        let stripped = without_extensions(h);
        assert!(!stripped.to_ascii_lowercase().contains("extensions"), "{stripped}");
        assert!(stripped.ends_with("\r\n\r\n") && stripped.contains("Upgrade: websocket"));
    }

    #[tokio::test]
    async fn frames_rewrite_text_and_copy_the_rest() {
        let long = "x".repeat(300);
        let mut input = text_frame(b"a");
        input.extend(text_frame(long.as_bytes()));
        input.extend([0x82, 2, 9, 9]); // binary
        input.extend([0x89, 0]); // ping
        let mut out = Vec::new();
        frames(&mut &input[..], &mut out, |t| (t == "a").then(|| "bb".to_string())).await.unwrap();
        let mut want = text_frame(b"bb");
        want.extend(text_frame(long.as_bytes()));
        want.extend([0x82, 2, 9, 9, 0x89, 0]);
        assert_eq!(out, want);
    }

    #[tokio::test]
    async fn udp_frames_round_trip() {
        let mut buf = Vec::new();
        let a: SocketAddrV4 = "192.168.8.188:38846".parse().unwrap();
        write_frame(&mut buf, a, b"hello").await.unwrap();
        write_frame(&mut buf, CONTROL, b"{}").await.unwrap();
        let mut r = &buf[..];
        let mut data = Vec::new();
        assert_eq!(read_frame(&mut r, &mut data).await.unwrap(), Some(a));
        assert_eq!(data, b"hello");
        assert_eq!(read_frame(&mut r, &mut data).await.unwrap(), Some(CONTROL));
        assert_eq!(read_frame(&mut r, &mut data).await.unwrap(), None);
    }

    #[test]
    fn one_session_per_port_on_the_device_and_its_warning() {
        let d = Device::default();
        let held = d.enter(80).unwrap();
        assert!(d.enter(80).is_none());
        assert!(d.enter(81).is_some());
        drop(held);
        assert!(d.enter(80).is_some());
        d.note(80, &json!({"kvm": "unknown", "version": "0.6.0"}));
        assert_eq!(d.warn(80).as_deref(), Some("视频可能连不上（JetKVM 0.6.0 的信令认不出）"));
        d.note(80, &json!({"kvm": "ok", "version": "0.5.6"}));
        assert_eq!(d.warn(80), None);
    }
}
