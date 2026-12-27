//! A KVM share end to end (rapp-edge design §4), with a fake JetKVM: a web server whose signaling WebSocket sends
//! the messages measured on JetKVM 0.5.6 (§4.5), and a UDP echo where its candidate points. The visiting side is
//! the real one (`carry` → `kvm::carry`), the device side's UDP is the real `kvm::serve_udp`; only the rApp
//! connection between them is a local stream.

use rapp_conn::Pipe;
use rapp_net::log::Log;
use rapp_ports::kvm::{self, text_frame};
use rapp_ports::{Carrier, Maps};
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

const WAIT: Duration = Duration::from_secs(10);

/// The fake JetKVM: its web port, its UDP echo's port, and the heads its web server was sent.
struct Jet {
    web: u16,
    udp: u16,
    heads: Arc<Mutex<Vec<String>>>,
}

fn candidate(ip: &str, port: u16) -> String {
    format!("candidate:1291721842 1 udp 2130706431 {ip} {port} typ host ufrag abcd")
}

fn ice(c: &str) -> String {
    json!({"type":"new-ice-candidate","data":{"candidate": c,"sdpMid":"0","sdpMLineIndex":0,"usernameFragment":null}}).to_string()
}

/// What the fake JetKVM says on its signaling socket: metadata with `version`, its own candidate, one of another
/// machine, an answer.
fn said(version: &str, udp: u16) -> Vec<String> {
    vec![
        json!({"type":"device-metadata","data":{"deviceVersion": version}}).to_string(),
        ice(&candidate("127.0.0.1", udp)),
        ice(&candidate("10.9.9.9", 1234)),
        json!({"type":"answer","data":"c2Rw"}).to_string(),
    ]
}

async fn read_head<R: AsyncRead + Unpin>(r: &mut R) -> String {
    let mut buf = Vec::new();
    let mut b = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if r.read(&mut b).await.unwrap() == 0 {
            break;
        }
        buf.push(b[0]);
    }
    String::from_utf8(buf).unwrap()
}

async fn jetkvm(version: &'static str) -> Jet {
    let echo = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let udp = echo.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = echo.recv_from(&mut buf).await {
            let mut back = b"echo:".to_vec();
            back.extend_from_slice(&buf[..n]);
            let _ = echo.send_to(&back, from).await;
        }
    });
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web = l.local_addr().unwrap().port();
    let heads: Arc<Mutex<Vec<String>>> = Arc::default();
    let h = heads.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let h = h.clone();
            tokio::spawn(async move {
                let head = read_head(&mut s).await;
                h.lock().unwrap().push(head.clone());
                if head.starts_with("GET /webrtc/signaling/client") {
                    // The answer and the first messages in one write, as they may well come.
                    let mut out = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: x\r\n\r\n".to_vec();
                    for m in said(version, udp) {
                        out.extend(text_frame(m.as_bytes()));
                    }
                    s.write_all(&out).await.unwrap();
                    let mut sink = Vec::new();
                    let _ = s.read_to_end(&mut sink).await;
                } else {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").await;
                }
            });
        }
    });
    Jet { web, udp, heads }
}

/// The visiting device, whose forwards all go to the fake JetKVM's web port, and whose `kvm_udp` is served by the
/// real device side with `own` as the JetKVM's addresses.
struct Visitor {
    maps: Maps,
    log: Log,
    web: u16,
    kvm: bool,
    notes: Arc<Mutex<Vec<Value>>>,
}

impl Carrier for Visitor {
    fn maps(&self) -> &Maps {
        &self.maps
    }
    fn log(&self) -> &Log {
        &self.log
    }
    async fn open(&self, _id: &str, _port: u16) -> Result<Pipe, String> {
        Ok(Box::new(TcpStream::connect(("127.0.0.1", self.web)).await.map_err(|e| e.to_string())?))
    }
    async fn open_reply(&self, id: &str, port: u16) -> Result<(Pipe, Value), String> {
        let reply = if self.kvm { kvm::reply(&[Ipv4Addr::LOCALHOST]) } else { json!({}) };
        Ok((self.open(id, port).await?, reply))
    }
    async fn open_udp(&self, _id: &str, _port: u16) -> Result<Pipe, String> {
        let (near, far) = tokio::io::duplex(1 << 16);
        let notes = self.notes.clone();
        tokio::spawn(kvm::serve_udp(far, vec![Ipv4Addr::LOCALHOST], move |n| notes.lock().unwrap().push(n.clone())));
        Ok(Box::new(near))
    }
}

/// A visitor whose map of port 80 of a device (its ID made of `local`, so that tests running together do not
/// share a session) is on `local`.
fn visitor(home: &std::path::Path, local: u16, web: u16, kvm: bool) -> Arc<Visitor> {
    let id = format!("1234{local}");
    let (maps, _) = Maps::load(home, local, 4);
    let log = Log::file(home, "t.log");
    let v = Arc::new(Visitor { maps, log, web, kvm, notes: Arc::default() });
    let serve = rapp_ports::serve(v.clone(), None);
    assert_eq!(v.maps.ensure(&id, 80, Some(local), &[], &[], &serve), Some(local));
    v
}

/// The browser's side of the signaling: the head it sends, the answer's head, and the text messages read.
async fn open_signaling(local: u16) -> (TcpStream, String) {
    let mut s = TcpStream::connect(("127.0.0.1", local)).await.unwrap();
    let head = format!("GET /webrtc/signaling/client HTTP/1.1\r\nHost: localhost:{local}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Extensions: permessage-deflate; client_max_window_bits\r\n\r\n");
    s.write_all(head.as_bytes()).await.unwrap();
    let answer = tokio::time::timeout(WAIT, read_head(&mut s)).await.unwrap();
    (s, answer)
}

async fn text(s: &mut TcpStream) -> String {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).await.unwrap();
    assert_eq!(h[0], 0x81, "a whole text frame");
    let len = match h[1] {
        126 => {
            let mut b = [0u8; 2];
            s.read_exact(&mut b).await.unwrap();
            u16::from_be_bytes(b) as usize
        }
        n => n as usize,
    };
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.unwrap();
    String::from_utf8(body).unwrap()
}

async fn messages(s: &mut TcpStream, n: usize) -> Vec<String> {
    let mut v = Vec::new();
    for _ in 0..n {
        v.push(tokio::time::timeout(WAIT, text(s)).await.unwrap());
    }
    v
}

/// The local port the candidate in an `ice` message points to, on 127.0.0.1.
fn port_in(m: &str) -> u16 {
    let v: Value = serde_json::from_str(m).unwrap();
    let f: Vec<&str> = v["data"]["candidate"].as_str().unwrap().split(' ').collect();
    assert_eq!(f[4], "127.0.0.1", "{m}");
    f[5].parse().unwrap()
}

async fn wait_for(what: &str, mut ok: impl FnMut() -> bool) {
    let end = tokio::time::Instant::now() + WAIT;
    while !ok() {
        assert!(tokio::time::Instant::now() < end, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn the_jetkvms_candidate_is_rewritten_and_udp_goes_both_ways() {
    let home = tempfile::tempdir().unwrap();
    let jet = jetkvm("0.5.6").await;
    let v = visitor(home.path(), 29840, jet.web, true);
    let (mut s, answer) = open_signaling(29840).await;
    assert!(answer.starts_with("HTTP/1.1 101"), "{answer}");
    let got = messages(&mut s, 4).await;
    let want = said("0.5.6", jet.udp);
    // Metadata, the other machine's candidate and the answer: as the JetKVM sent them.
    assert_eq!((&got[0], &got[2], &got[3]), (&want[0], &want[2], &want[3]));
    // Its own candidate: the same message but for the address, now a local port of the visitor.
    let local = port_in(&got[1]);
    assert_ne!(local, jet.udp);
    assert_eq!(got[1], want[1].replace(&format!("127.0.0.1 {}", jet.udp), &format!("127.0.0.1 {local}")));
    // Compression was not asked of the JetKVM, so its messages stay readable.
    let sent = jet.heads.lock().unwrap()[0].to_ascii_lowercase();
    assert!(sent.contains("upgrade: websocket") && !sent.contains("sec-websocket-extensions"), "{sent}");
    // The browser's datagrams reach the JetKVM's port and its answers come back to the browser.
    let browser = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    for i in 0..3 {
        let ping = format!("stun-{i}");
        browser.send_to(ping.as_bytes(), ("127.0.0.1", local)).await.unwrap();
        let mut buf = [0u8; 64];
        let (n, from) = tokio::time::timeout(WAIT, browser.recv_from(&mut buf)).await.unwrap().unwrap();
        assert_eq!(&buf[..n], format!("echo:{ping}").as_bytes());
        assert_eq!(from.port(), local, "the answer comes from the port the candidate named");
    }
    wait_for("the note", || !v.notes.lock().unwrap().is_empty()).await;
    assert_eq!(v.notes.lock().unwrap()[0], json!({"kvm": "ok", "version": "0.5.6"}));
    v.maps.stop();
}

#[tokio::test]
async fn an_unknown_jetkvm_version_passes_through_unchanged() {
    let home = tempfile::tempdir().unwrap();
    let jet = jetkvm("0.6.0").await;
    let v = visitor(home.path(), 29850, jet.web, true);
    let (mut s, answer) = open_signaling(29850).await;
    assert!(answer.starts_with("HTTP/1.1 101"), "{answer}");
    assert_eq!(messages(&mut s, 4).await, said("0.6.0", jet.udp));
    wait_for("the note", || !v.notes.lock().unwrap().is_empty()).await;
    assert_eq!(v.notes.lock().unwrap()[0], json!({"kvm": "unknown", "version": "0.6.0"}));
    // What the device makes of that note: the share is marked.
    let d = kvm::Device::default();
    d.note(80, &v.notes.lock().unwrap()[0]);
    assert_eq!(d.warn(80).as_deref(), Some("视频可能连不上（JetKVM 0.6.0 的信令认不出）"));
    v.maps.stop();
}

#[tokio::test]
async fn a_second_browser_is_refused_with_the_reason_until_the_first_one_leaves() {
    let home = tempfile::tempdir().unwrap();
    let jet = jetkvm("0.5.6").await;
    let v = visitor(home.path(), 29860, jet.web, true);
    let (mut first, _) = open_signaling(29860).await;
    messages(&mut first, 4).await;
    let (mut second, answer) = open_signaling(29860).await;
    assert!(answer.starts_with("HTTP/1.1 409"), "{answer}");
    let mut page = String::new();
    second.read_to_string(&mut page).await.unwrap();
    assert!(page.contains("同一时间只能开一个"), "{page}");
    drop(first);
    // Once the first one has gone, the next one gets in.
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let (_s, answer) = open_signaling(29860).await;
        if answer.starts_with("HTTP/1.1 101") {
            break;
        }
        assert!(tokio::time::Instant::now() < end, "still refused: {answer}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    v.maps.stop();
}

#[tokio::test]
async fn the_kvm_page_itself_and_a_share_that_is_not_kvm_go_through_as_they_are() {
    let home = tempfile::tempdir().unwrap();
    let jet = jetkvm("0.5.6").await;
    let kvm = visitor(home.path(), 29870, jet.web, true);
    let get = |local: u16| async move {
        let mut s = TcpStream::connect(("127.0.0.1", local)).await.unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").await.unwrap();
        let mut got = String::new();
        tokio::time::timeout(WAIT, s.read_to_string(&mut got)).await.unwrap().unwrap();
        got
    };
    assert!(get(29870).await.ends_with("hello"));
    kvm.maps.stop();
    // Not a KVM share: even the signaling path goes through untouched, extensions and candidates and all.
    let home2 = tempfile::tempdir().unwrap();
    let plain = visitor(home2.path(), 29880, jet.web, false);
    let (mut s, _) = open_signaling(29880).await;
    assert_eq!(messages(&mut s, 4).await, said("0.5.6", jet.udp));
    let heads = jet.heads.lock().unwrap().clone();
    assert!(heads.iter().any(|h| h.to_ascii_lowercase().contains("sec-websocket-extensions")), "{heads:?}");
    assert!(plain.notes.lock().unwrap().is_empty());
    plain.maps.stop();
}
