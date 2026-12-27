//! A KVM share between two real services (rapp-edge design §4): A shares a fake JetKVM's web port as `kvm`, B maps
//! it (`hosts`), and a browser on B's local port gets the JetKVM's candidate rewritten to a UDP port of B, whose
//! datagrams reach the JetKVM's UDP port through A and come back. Only the JetKVM is fake.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::net::Ipv4Addr;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

fn text_frame(body: &[u8]) -> Vec<u8> {
    let mut f = vec![0x81u8];
    if body.len() < 126 {
        f.push(body.len() as u8);
    } else {
        f.push(126);
        f.extend_from_slice(&(body.len() as u16).to_be_bytes());
    }
    f.extend_from_slice(body);
    f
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

async fn text(s: &mut TcpStream) -> String {
    let mut h = [0u8; 2];
    tokio::time::timeout(WAIT, s.read_exact(&mut h)).await.unwrap().unwrap();
    assert_eq!(h[0], 0x81);
    let len = if h[1] == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b).await.unwrap();
        u16::from_be_bytes(b) as usize
    } else {
        h[1] as usize
    };
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.unwrap();
    String::from_utf8(body).unwrap()
}

fn ice(ip: Ipv4Addr, port: u16) -> String {
    let c = format!("candidate:1291721842 1 udp 2130706431 {ip} {port} typ host ufrag abcd");
    json!({"type":"new-ice-candidate","data":{"candidate": c,"sdpMid":"0","sdpMLineIndex":0,"usernameFragment":null}}).to_string()
}

/// The fake JetKVM on `ip`: its web port (signaling as measured on 0.5.6) and its UDP echo's port.
async fn jetkvm(ip: Ipv4Addr) -> (u16, u16) {
    let echo = UdpSocket::bind((ip, 0)).await.unwrap();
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
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            tokio::spawn(async move {
                let head = read_head(&mut s).await;
                if !head.starts_with("GET /webrtc/signaling/client") {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello").await;
                    return;
                }
                let mut out = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n".to_vec();
                out.extend(text_frame(br#"{"type":"device-metadata","data":{"deviceVersion":"0.5.6"}}"#));
                out.extend(text_frame(ice(ip, udp).as_bytes()));
                s.write_all(&out).await.unwrap();
                let mut sink = Vec::new();
                let _ = s.read_to_end(&mut sink).await;
            });
        }
    });
    (web, udp)
}

fn row_of(shares: &Value, port: u16) -> Value {
    shares.as_array().into_iter().flatten().find(|s| s["port"] == port).cloned().unwrap_or_else(|| panic!("no {port} in {shares}"))
}

#[tokio::test]
async fn a_browser_on_b_reaches_the_jetkvm_behind_a_video_and_all() {
    let Some(ip) = rapp_net::addr::local_ipv4s().into_iter().next() else {
        eprintln!("no address besides loopback: a JetKVM's candidate cannot be one of this machine's");
        return;
    };
    let (web, udp) = jetkvm(ip).await;
    let (a, b, _, _) = a_and_b_key().await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd": "share", "ports": [web], "proto": "kvm"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let hosts = b_ipc(&b, json!({"cmd": "hosts"})).await;
    let row = row_of(&hosts["hosts"][0]["shares"], web);
    assert_eq!(row["proto"], "kvm", "{row}");
    let local = row["local"].as_u64().unwrap_or_else(|| panic!("{row}")) as u16;
    assert_eq!(row["addr"], format!("http://localhost:{local}"), "{row}");
    // The page itself.
    let mut page = TcpStream::connect(("127.0.0.1", local)).await.unwrap();
    page.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").await.unwrap();
    let mut got = String::new();
    tokio::time::timeout(WAIT, page.read_to_string(&mut got)).await.unwrap().unwrap();
    assert!(got.ends_with("hello"), "{got}");
    // The signaling: the JetKVM's own candidate now points to a UDP port of B.
    let mut s = TcpStream::connect(("127.0.0.1", local)).await.unwrap();
    s.write_all(b"GET /webrtc/signaling/client HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").await.unwrap();
    let answer = tokio::time::timeout(WAIT, read_head(&mut s)).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 101"), "{answer}");
    assert!(text(&mut s).await.contains("device-metadata"));
    let cand = text(&mut s).await;
    let v: Value = serde_json::from_str(&cand).unwrap();
    let f: Vec<String> = v["data"]["candidate"].as_str().unwrap().split(' ').map(String::from).collect();
    assert_eq!(f[4], "127.0.0.1", "{cand}");
    let to: u16 = f[5].parse().unwrap();
    assert_eq!(cand, ice(ip, udp).replace(&format!("{ip} {udp}"), &format!("127.0.0.1 {to}")));
    // The browser's datagrams: B → A (a kvm_udp stream) → the JetKVM's UDP port, and back.
    let browser = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut buf = [0u8; 64];
    let mut ok = false;
    for i in 0..20 {
        browser.send_to(format!("ping-{i}").as_bytes(), ("127.0.0.1", to)).await.unwrap();
        if let Ok(Ok((n, _))) = tokio::time::timeout(std::time::Duration::from_millis(500), browser.recv_from(&mut buf)).await {
            assert!(buf[..n].starts_with(b"echo:ping-"), "{:?}", &buf[..n]);
            ok = true;
            break;
        }
    }
    assert!(ok, "no datagram came back through A");
    // A second browser is refused while this one is open.
    let mut two = TcpStream::connect(("127.0.0.1", local)).await.unwrap();
    two.write_all(b"GET /webrtc/signaling/client HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n").await.unwrap();
    let refused = tokio::time::timeout(WAIT, read_head(&mut two)).await.unwrap();
    assert!(refused.starts_with("HTTP/1.1 409"), "{refused}");
}
