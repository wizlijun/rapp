//! A video stream from a share, watched on another device's local port when the two can only reach each other
//! through the relay (tv-relay-stream): an MJPEG camera (one long multipart response) and HLS (a playlist and its
//! segments, a new connection each), alone and side by side.

mod common;
use common::*;

use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// What the camera on Tony A's Pi sends: 12 frames a second, about 50 KB each.
const FPS: u64 = 12;
const FRAME: usize = 50 * 1024;
/// How long the stream is watched: 90 s unless RAPP_TV_STREAM_SECS says otherwise (for trying it out).
fn watch_for() -> Duration {
    let secs = std::env::var("RAPP_TV_STREAM_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(90);
    Duration::from_secs(secs)
}

/// Reads an HTTP request's head (to the blank line); its path.
async fn request_path<R: AsyncBufReadExt + Unpin>(r: &mut R) -> Option<String> {
    let mut first = String::new();
    r.read_line(&mut first).await.ok()?;
    let path = first.split_whitespace().nth(1)?.to_string();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).await.ok()? == 0 {
            return None;
        }
        if line == "\r\n" || line == "\n" {
            return Some(path);
        }
    }
}

/// An MJPEG camera on 127.0.0.1: every GET is answered with a multipart/x-mixed-replace response that never ends,
/// FPS frames of FRAME bytes a second, as a Flask `video_feed` does (a write that blocks holds the next frame back).
async fn camera() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            tokio::spawn(async move {
                let (r, mut w) = c.into_split();
                let mut r = BufReader::new(r);
                if request_path(&mut r).await.is_none() {
                    return;
                }
                let head = "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nCache-Control: no-cache\r\n\r\n";
                if w.write_all(head.as_bytes()).await.is_err() {
                    return;
                }
                let mut tick = tokio::time::interval(Duration::from_micros(1_000_000 / FPS));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut n: u32 = 0;
                loop {
                    tick.tick().await;
                    let mut part = format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {FRAME}\r\n\r\n").into_bytes();
                    // The frame's number first, then filler: the reader checks that none is lost or out of order.
                    part.extend_from_slice(&n.to_be_bytes());
                    part.resize(part.len() + FRAME - 4, 0xA5);
                    part.extend_from_slice(b"\r\n");
                    if w.write_all(&part).await.is_err() {
                        return;
                    }
                    n += 1;
                }
            });
        }
    });
    port
}

/// What a watcher saw.
#[derive(Debug)]
struct Watched {
    frames: u64,
    /// The longest wait between two frames (from the response head to the first, too).
    gap: Duration,
    /// Still open at the end: the stream was not cut.
    open: bool,
    took: Duration,
}

impl Watched {
    fn fps(&self) -> f64 {
        self.frames as f64 / self.took.as_secs_f64()
    }
}

/// Opens 127.0.0.1:local, asks for /video_feed and reads frames for `dur`.
async fn watch(local: u16, dur: Duration) -> Watched {
    let c = TcpStream::connect(("127.0.0.1", local)).await.expect("the local port accepts");
    let (r, mut w) = c.into_split();
    w.write_all(b"GET /video_feed HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
    let mut r = BufReader::with_capacity(256 * 1024, r);
    let start = Instant::now();
    let end = tokio::time::Instant::now() + dur;
    let mut status = String::new();
    tokio::time::timeout(WAIT, r.read_line(&mut status)).await.expect("a response head in time").unwrap();
    assert!(status.starts_with("HTTP/1.1 200"), "{status:?}");
    let mut header = String::new();
    while header != "\r\n" {
        header.clear();
        assert!(r.read_line(&mut header).await.unwrap() > 0, "the head ends");
    }
    let (mut frames, mut gap, mut last) = (0u64, Duration::ZERO, Instant::now());
    let mut body = vec![0u8; FRAME + 2];
    let open = loop {
        let one = async {
            let mut line = String::new();
            // "--frame", the part's headers, the blank line.
            let mut len = None;
            loop {
                line.clear();
                if r.read_line(&mut line).await? == 0 {
                    return Ok::<bool, std::io::Error>(false);
                }
                if let Some(v) = line.strip_prefix("Content-Length: ") {
                    len = v.trim().parse::<usize>().ok();
                }
                if line == "\r\n" && len.is_some() {
                    break;
                }
            }
            assert_eq!(len, Some(FRAME));
            r.read_exact(&mut body).await?;
            Ok(true)
        };
        match tokio::time::timeout_at(end, one).await {
            Err(_) => break true,
            Ok(Ok(true)) => {
                let n = u32::from_be_bytes(body[..4].try_into().unwrap());
                assert_eq!(n as u64, frames, "frames in order, none lost");
                frames += 1;
                gap = gap.max(last.elapsed());
                last = Instant::now();
            }
            Ok(_) => break false,
        }
    };
    Watched { frames, gap, open, took: start.elapsed() }
}

/// HLS on 127.0.0.1: `/live.m3u8` names SEGMENTS segments of SEGMENT bytes, one HTTP/1.1 request a connection.
const SEGMENTS: usize = 6;
const SEGMENT: usize = 1024 * 1024;

fn segment(i: usize) -> Vec<u8> {
    (0..SEGMENT).map(|b| ((b * 7 + i * 13) % 251) as u8).collect()
}

fn playlist() -> String {
    let mut p = String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n");
    for i in 0..SEGMENTS {
        p += &format!("#EXTINF:2.0,\nseg{i}.ts\n");
    }
    p + "#EXT-X-ENDLIST\n"
}

async fn hls() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((c, _)) = l.accept().await {
            tokio::spawn(async move {
                let (r, mut w) = c.into_split();
                let mut r = BufReader::new(r);
                let Some(path) = request_path(&mut r).await else { return };
                let (kind, body) = match path.as_str() {
                    "/live.m3u8" => ("application/vnd.apple.mpegurl", playlist().into_bytes()),
                    p => match p.strip_prefix("/seg").and_then(|p| p.strip_suffix(".ts")).and_then(|n| n.parse().ok()) {
                        Some(i) if i < SEGMENTS => ("video/mp2t", segment(i)),
                        _ => {
                            let _ = w.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                            return;
                        }
                    },
                };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = w.write_all(head.as_bytes()).await;
                let _ = w.write_all(&body).await;
                let _ = w.shutdown().await;
            });
        }
    });
    port
}

/// GET `path` on 127.0.0.1:local over a new connection: the body.
async fn get(local: u16, path: &str) -> Vec<u8> {
    let mut c = TcpStream::connect(("127.0.0.1", local)).await.expect("the local port accepts");
    c.write_all(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
    let mut all = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), c.read_to_end(&mut all)).await.expect("the answer ends in time").unwrap();
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").expect("a head");
    let head = String::from_utf8_lossy(&all[..at]).to_string();
    assert!(head.starts_with("HTTP/1.1 200"), "{path}: {head}");
    all.split_off(at + 4)
}

/// The whole stream once: the playlist, then every segment it names, checked.
async fn play_hls(local: u16) -> Duration {
    let start = Instant::now();
    let list = String::from_utf8(get(local, "/live.m3u8").await).unwrap();
    let segs: Vec<&str> = list.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).collect();
    assert_eq!(segs.len(), SEGMENTS, "{list}");
    for (i, s) in segs.iter().enumerate() {
        assert!(get(local, &format!("/{s}")).await == segment(i), "segment {i} arrives whole");
    }
    start.elapsed()
}

/// A and B on one relay; neither registers a LAN address and B has no `hosts.json`: B reaches A only through the
/// relay. A shares `ports` as http; B's local port for each.
async fn relay_only(rig: &RelayRig, ports: &[u16]) -> (TestService, TestService, Vec<u16>) {
    let a = a_on_relay(rig, Some(vec![])).await;
    let b = a_on_relay(rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    assert!(!b.home.path().join("hosts.json").exists());
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":ports,"proto":"http"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = ipc_once(&b.svc, b.home.path(), json!({"cmd":"shares","to":a.id})).await;
    assert_eq!(r["ok"], true, "{r}");
    let rows: Vec<Value> = r["shares"].as_array().unwrap().clone();
    let locals = ports
        .iter()
        .map(|p| rows.iter().find(|s| s["port"] == *p).and_then(|s| s["local"].as_u64()).expect("a local port") as u16)
        .collect();
    (a, b, locals)
}

/// Every line of A's logs.
fn log_lines(a: &TestService) -> Vec<Value> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(a.home.path().join("logs")).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        all.extend(text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    }
    all
}

/// The paths of the forwards A's log says it opened (`forward_open`).
fn forward_paths(a: &TestService) -> Vec<String> {
    log_lines(a).into_iter().filter(|v| v["ev"] == "forward_open").filter_map(|v| v["path"].as_str().map(str::to_string)).collect()
}

fn assert_smooth(w: &Watched, what: &str) {
    assert_within(w, what, Duration::from_secs(1));
}

/// Not cut, at least 10 frames a second on average, no wait between two frames of `gap` or more.
fn assert_within(w: &Watched, what: &str, gap: Duration) {
    eprintln!("{what}: {} frames in {:.1} s, {:.2} fps, longest gap {} ms, open {}", w.frames, w.took.as_secs_f64(), w.fps(), w.gap.as_millis(), w.open);
    assert!(w.open, "{what}: the stream was cut: {w:?}");
    assert!(w.fps() >= 10.0, "{what}: {w:?}");
    assert!(w.gap < gap, "{what}: {w:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_mjpeg_camera_plays_through_the_relay_for_ninety_seconds() {
    let rig = RelayRig::start().await;
    let cam = camera().await;
    let (a, _b, local) = relay_only(&rig, &[cam]).await;
    let w = watch(local[0], watch_for()).await;
    assert_smooth(&w, "mjpeg through the relay");
    let paths = forward_paths(&a);
    assert!(!paths.is_empty() && paths.iter().all(|p| p == "relay"), "it went through the relay: {paths:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hls_plays_through_the_relay_and_a_camera_beside_it_keeps_its_frames() {
    let rig = RelayRig::start().await;
    let (cam, web) = (camera().await, hls().await);
    let (_a, _b, local) = relay_only(&rig, &[cam, web]).await;
    // Alone first.
    let took = play_hls(local[1]).await;
    eprintln!("hls alone: {SEGMENTS} segments of {} KB in {} ms", SEGMENT / 1024, took.as_millis());
    // Then the camera, with the HLS stream played over and over beside it for as long.
    let dur = watch_for().min(Duration::from_secs(30));
    let watching = tokio::spawn(watch(local[0], dur));
    let deadline = Instant::now() + dur;
    let mut rounds = 0;
    while Instant::now() < deadline {
        play_hls(local[1]).await;
        rounds += 1;
    }
    let w = watching.await.unwrap();
    eprintln!("hls beside the camera: {rounds} rounds");
    assert!(rounds >= 1);
    assert_smooth(&w, "mjpeg beside hls");
}

/// A session on A (a remote screen through the relay, from a device of its own): while one is open, A's forwards
/// through the relay yield to it (forward pacing, spec 2026-11-16).
struct Session {
    _s: rapp_conn::Pipe,
    _conn: rapp_conn::relay::RelayConn,
    _ep: quinn::Endpoint,
    _v: common::sharing::Visitor,
}

async fn session(rig: &RelayRig, a: &TestService) -> Session {
    let v = common::sharing::visitor();
    let (ep, conn) = relay_conn(rig, &v.id, &rig.key).await;
    let mut s = relayed_request(&conn, &v.id, &a.id, &rig.key, json!({"op":"open","app":"com.example.echo"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut s)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    s.write_all(format!("{}\n", r["token"].as_str().unwrap()).as_bytes()).await.unwrap();
    let mut ok = [0u8; 3];
    tokio::time::timeout(WAIT, s.read_exact(&mut ok)).await.unwrap().unwrap();
    assert_eq!(&ok, b"ok\n");
    Session { _s: s, _conn: conn, _ep: ep, _v: v }
}

/// A behind a home uplink (`session_priority`'s "wan": 20 Mbit/s, 15 ms each way, a 100 ms queue), B on the relay
/// directly; A shares `ports` as http. B's local port for each.
async fn relay_only_wan(rig: &RelayRig, ports: &[u16]) -> (TestService, TestService, Vec<u16>) {
    let mut p = rapp_testkit::weaknet::Profile::named("lan").unwrap();
    // RAPP_TV_UPLINK_KBPS: another uplink, for trying it out (20 Mbit/s unless it says otherwise).
    let kbps = std::env::var("RAPP_TV_UPLINK_KBPS").ok().and_then(|s| s.parse().ok()).unwrap_or(20_000);
    (p.rate_kbps, p.delay_ms, p.queue_ms, p.seed) = ((kbps, kbps), (15, 15), 100, 7);
    let via = rapp_testkit::weaknet::spawn_proxy(rig.addr.parse().unwrap(), p).await.to_string();
    let a = service_on_relay_with(&via, &rig.key, Some(vec![]), |_| {}).await;
    wait_status(&mut Ipc::open(&a.svc, a.home.path()).await, |s| s["relay"] == "connected").await;
    let b = a_on_relay(rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":ports,"proto":"http"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = ipc_once(&b.svc, b.home.path(), json!({"cmd":"shares","to":a.id})).await;
    let rows: Vec<Value> = r["shares"].as_array().unwrap().clone();
    let locals = ports
        .iter()
        .map(|p| rows.iter().find(|s| s["port"] == *p).and_then(|s| s["local"].as_u64()).expect("a local port") as u16)
        .collect();
    (a, b, locals)
}

/// With a session open the forwards yield to it (forward pacing): the camera may stop for a moment when the controller
/// halves its rate on queueing it sees, and comes back. Judged: not cut, 10 frames a second on average, no stop of 5 s.
/// Recorded, not judged: the longest stop (1.2 s in 90 s on a 20 Mbit/s uplink when this was written).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_behind_a_home_uplink_keeps_its_frames_while_a_session_is_open() {
    let rig = RelayRig::start().await;
    let cam = camera().await;
    let (a, _b, local) = relay_only_wan(&rig, &[cam]).await;
    let alone = watch(local[0], Duration::from_secs(10)).await;
    assert_smooth(&alone, "mjpeg behind the uplink, no session");
    let _s = session(&rig, &a).await;
    let w = watch(local[0], watch_for()).await;
    let paced = log_lines(&a).into_iter().filter(|v| v["ev"] == "pace" && v["on"] == true).count();
    eprintln!("forward pacing turned on {paced} times");
    assert!(paced >= 1, "the forward yielded to the session");
    assert_within(&w, "mjpeg behind the uplink, a session open", Duration::from_secs(5));
}

/// Whether a GET of /video_feed on 127.0.0.1:local gives a first frame within 3 s: what a player's retry sees.
async fn first_frame(local: u16) -> bool {
    let go = async {
        let mut c = TcpStream::connect(("127.0.0.1", local)).await.ok()?;
        c.write_all(b"GET /video_feed HTTP/1.1\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut got = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        while got.len() < FRAME + 200 {
            let n = c.read(&mut buf).await.ok()?;
            if n == 0 {
                return None;
            }
            got.extend_from_slice(&buf[..n]);
        }
        got.starts_with(b"HTTP/1.1 200").then_some(())
    };
    tokio::time::timeout(Duration::from_secs(3), go).await.ok().flatten().is_some()
}

/// A again on its home (its identity, ID and share table), on the same relay; once it is connected there.
async fn a_again(rig: &RelayRig, home: &std::path::Path, bins: &std::path::Path) -> rapp_service::Service {
    let svc = rapp_service::Service::start(rapp_service::Opts {
        home: home.to_path_buf(),
        bin_dir: Some(bins.to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: Some(vec![]),
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let _ = rig;
    wait_status(&mut Ipc::open(&svc, home).await, |s| s["relay"] == "connected").await;
    svc
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_camera_plays_again_soon_after_its_device_comes_back() {
    let rig = RelayRig::start().await;
    let cam = camera().await;
    let (a, _b, local) = relay_only(&rig, &[cam]).await;
    assert!(first_frame(local[0]).await);
    let TestService { svc, home, bins, .. } = a;
    let watching = tokio::spawn(watch(local[0], Duration::from_secs(20)));
    tokio::time::sleep(Duration::from_secs(1)).await;
    // A goes away (restarts, or its network drops) while the TV watches it.
    svc.stop();
    drop(svc);
    let w = watching.await.unwrap();
    assert!(!w.open, "the stream ends when A goes: {w:?}");
    // The player tries again every half second; A is back after 3 s.
    let retrying = tokio::spawn(async move {
        let start = Instant::now();
        loop {
            if first_frame(local[0]).await {
                return start.elapsed();
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    });
    tokio::time::sleep(Duration::from_secs(3)).await;
    let _a = a_again(&rig, home.path(), bins.path()).await;
    let back = Instant::now();
    let took = tokio::time::timeout(Duration::from_secs(40), retrying).await.expect("plays again").unwrap();
    let after = back.elapsed();
    eprintln!("frames again {} ms after the first retry, {} ms after A was back", took.as_millis(), after.as_millis());
    assert!(after < Duration::from_secs(5), "frames again only {} ms after A was back", after.as_millis());
}

/// The public relay's limits (`docker/relay/public/config.json`): one user's streams together at most 1.5 MB/s, 10 GB a
/// day, one stream at most 12 h, TLS records only.
fn public_limits(l: &mut rapp_relay::config::Limits) {
    let f: Value = serde_json::from_str(include_str!("../../../docker/relay/public/config.json")).unwrap();
    let n = |k: &str| f["limits"][k].as_u64().unwrap();
    l.relay_bps_per_tenant = n("relay_bps_per_tenant");
    l.relay_bps_total = n("relay_bps_total");
    l.relay_bytes_per_tenant_per_day = n("relay_bytes_per_tenant_per_day");
    l.relay_max_secs = n("relay_max_secs");
    l.relay_tls_only = f["limits"]["relay_tls_only"] == true;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_the_public_relay_a_camera_keeps_its_frames_beside_hls() {
    let rig = RelayRig::start_limits(public_limits).await;
    let (cam, web) = (camera().await, hls().await);
    let (_a, _b, local) = relay_only(&rig, &[cam, web]).await;
    let alone = watch(local[0], Duration::from_secs(10)).await;
    assert_smooth(&alone, "mjpeg on the public relay");
    let took = play_hls(local[1]).await;
    eprintln!("hls alone on the public relay: {SEGMENTS} segments of {} KB in {} ms", SEGMENT / 1024, took.as_millis());
    let dur = watch_for().min(Duration::from_secs(30));
    let watching = tokio::spawn(watch(local[0], dur));
    let deadline = Instant::now() + dur;
    let mut rounds = 0;
    while Instant::now() < deadline {
        play_hls(local[1]).await;
        rounds += 1;
    }
    let w = watching.await.unwrap();
    eprintln!("hls beside the camera on the public relay: {rounds} rounds");
    assert_smooth(&w, "mjpeg beside hls on the public relay");
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// A device on `rig` reached by the relay only, with the center service on `center` when given; once connected.
async fn on_relay_center(rig: &RelayRig, center: Option<u16>) -> TestService {
    let s = service_on_relay_with(&rig.addr, &rig.key, Some(vec![]), |o| {
        if let Some(port) = center {
            let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
            std::fs::write(o.home.join("services.json"), v.to_string()).unwrap();
        }
    })
    .await;
    wait_status(&mut Ipc::open(&s.svc, s.home.path()).await, |v| v["relay"] == "connected").await;
    s
}

/// Polls `s`'s IPC `cmd` until `done` holds (within 30 s).
async fn wait_ipc(s: &TestService, cmd: Value, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let r = ipc_once(&s.svc, s.home.path(), cmd.clone()).await;
        if done(&r) {
            return r;
        }
        assert!(tokio::time::Instant::now() < deadline, "{what}: {r}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The local port of a `play.url` (`http://127.0.0.1:<port>/…`).
fn port_of(url: &str) -> u16 {
    url.trim_start_matches("http://127.0.0.1:").split('/').next().unwrap().parse().unwrap()
}

/// rapp-tv spec R7.4 through the relay: the TV's Mac (B, which serves the center service) plays the camera A put on the
/// TV from a share; A takes the share away: `not shared`; A goes away: `offline`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tv_now_plays_a_camera_through_the_relay_and_says_why_not() {
    let rig = RelayRig::start().await;
    let cam = camera().await;
    let b = on_relay_center(&rig, Some(free_port())).await;
    wait_ipc(&b, json!({"cmd":"state"}), "B's center service runs", |r| r["running"] == true).await;
    let a = on_relay_center(&rig, None).await;
    login(&a, b.home.path()).await;
    wait_ipc(&a, json!({"cmd":"tv_ls"}), "A reaches B's center service", |r| r["ok"] == true).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[cam],"proto":"http"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let src = json!({"kind": "web", "as": "video", "local": true, "port": cam, "proto": "http", "path": "/video_feed"});
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"tv_show","for":null,"stay":true,"src":src,"title":"托尼的鱼缸"})).await;
    assert_eq!(r["ok"], true, "{r}");

    let now = json!({"cmd":"tv_now"});
    let r = wait_ipc(&b, now.clone(), "B plays it", |r| r["play"]["url"].is_string()).await;
    assert_eq!((&r["on"], &r["kind"], &r["by"]["device"], &r["why"]), (&json!(true), &json!("web"), &json!(a.id), &Value::Null), "{r}");
    let url = r["play"]["url"].as_str().unwrap().to_string();
    assert!(url.ends_with("/video_feed"), "{url}");
    assert!(first_frame(port_of(&url)).await, "the TV gets frames from {url}");

    // A takes the share away: still on the TV, but not shared.
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"unshare","port":cam})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = wait_ipc(&b, now.clone(), "not shared", |r| r["why"] == "not shared").await;
    assert_eq!((&r["on"], &r["play"]), (&json!(true), &Value::Null), "{r}");
    // Shared again: it plays again.
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[cam],"proto":"http"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = wait_ipc(&b, now.clone(), "plays again", |r| r["play"]["url"].is_string()).await;
    assert!(first_frame(port_of(r["play"]["url"].as_str().unwrap())).await, "{r}");

    // A goes away: offline.
    a.svc.stop();
    let r = wait_ipc(&b, now.clone(), "offline", |r| r["why"] == "offline").await;
    assert_eq!((&r["on"], &r["play"]), (&json!(true), &Value::Null), "{r}");
}

/// Whether the LAN goes first still: B knows A's address, and the camera goes by it, not through the relay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_the_lan_the_camera_does_not_go_through_the_relay() {
    let rig = RelayRig::start().await;
    let cam = camera().await;
    let a = a_on_relay(&rig, None).await;
    let b = a_on_relay(&rig, Some(vec![])).await;
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    login(&a, b.home.path()).await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[cam],"proto":"http"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = ipc_once(&b.svc, b.home.path(), json!({"cmd":"shares","to":a.id})).await;
    let local = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == cam).and_then(|s| s["local"].as_u64()).expect("a local port") as u16;
    let w = watch(local, Duration::from_secs(5)).await;
    assert_smooth(&w, "mjpeg on the lan");
    let paths = forward_paths(&a);
    assert!(!paths.is_empty() && paths.iter().all(|p| p == "lan"), "{paths:?}");
}
