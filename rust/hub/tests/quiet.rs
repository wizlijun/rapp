//! `quiet_paused` (Android spec §2.3), past the hush: nothing dials while the app is in the background, a
//! request from the GUI included, and work in flight when the pause lands stops there. The "devices" here
//! are UDP sockets that count what reaches them and never answer.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

fn opts(home: &Path, presence_every: Option<Duration>) -> Opts {
    Opts {
        home: home.to_path_buf(),
        bin_dir: None,
        log: rapp_net::log::Log::file(&home.join("logs"), "hub.log"),
        presence_every,
        upgrade: UpgradeTimes::default(),
        name: Some("Tab".into()),
        owns_access: true,
        embed_only: true,
        dual_stack: false,
        log_dir: None,
        map_ports: None,
        quiet_paused: true,
        await_folded: false,
        marker_dir: home.join("config"),
    }
}

/// A UDP socket on loopback that counts the datagrams it gets and answers none.
struct Silent {
    addr: String,
    got: Arc<AtomicUsize>,
}

impl Silent {
    async fn start() -> Silent {
        let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = sock.local_addr().unwrap().to_string();
        let got = Arc::new(AtomicUsize::new(0));
        let g = got.clone();
        tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            while sock.recv_from(&mut buf).await.is_ok() {
                g.fetch_add(1, Ordering::SeqCst);
            }
        });
        Silent { addr, got }
    }

    fn got(&self) -> usize {
        self.got.load(Ordering::SeqCst)
    }
}

struct Run {
    w: DuplexStream,
    events: Arc<Mutex<Vec<Value>>>,
}

impl Run {
    fn start(o: Opts) -> Run {
        let (cmd_r, w) = tokio::io::duplex(1 << 16);
        let (out_r, out_w) = tokio::io::duplex(1 << 16);
        tokio::spawn(rapp_hub::run(o, cmd_r, out_w));
        let events = Arc::new(Mutex::new(Vec::new()));
        let e = events.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(out_r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    e.lock().unwrap().push(v);
                }
            }
        });
        Run { w, events }
    }

    async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    fn events(&self, ev: &str) -> Vec<Value> {
        self.events.lock().unwrap().iter().filter(|v| v["event"] == ev).cloned().collect()
    }

    /// The answer to `req`, within `wait`.
    async fn answer(&self, req: i64, wait: Duration) -> Option<Value> {
        let end = tokio::time::Instant::now() + wait;
        while tokio::time::Instant::now() < end {
            if let Some(v) = self.events.lock().unwrap().iter().find(|v| v["req"] == req) {
                return Some(v.clone());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        None
    }
}

fn hosts(home: &Path, hosts: Value) {
    std::fs::write(home.join("hosts.json"), hosts.to_string()).unwrap();
}

/// The 日志 screen open on a device keeps asking for its logs every 5 s, in the background too: once the hub
/// is hushed, such a request dials neither the device nor the relay, and fails at once as offline.
#[tokio::test]
async fn hushed_hub_dials_nobody_for_a_gui_request() {
    let dir = tempfile::tempdir().unwrap();
    let (lan, relay) = (Silent::start().await, Silent::start().await);
    hosts(dir.path(), json!([{"id":"h1","name":"h1","lan":[lan.addr]}]));
    let mut hub = Run::start(opts(dir.path(), None));
    hub.send(json!({"cmd":"presence","paused":true})).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // A relay and key set now: a request would look the device up there as well as on its LAN.
    let relay_fp = rapp_wire::Identity::load_or_create(dir.path(), "relay").unwrap().fp;
    let key = rapp_wire::Key::new_for_relay(&relay_fp);
    let settings = json!({"relay": relay.addr, "key": key.to_string()});
    std::fs::write(dir.path().join("service.json"), settings.to_string()).unwrap();

    hub.send(json!({"cmd":"logs","id":"h1","req":7})).await;
    let answer = hub.answer(7, Duration::from_secs(7)).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!((lan.got(), relay.got()), (0, 0), "dialed in the background (lan, relay); answer {answer:?}");
    let answer = answer.expect("an answer");
    assert_eq!(answer["event"], "error", "{answer}");
    let error = answer["error"].as_str().unwrap_or_default();
    assert!(error.starts_with("offline: in the background"), "{answer}");
}

/// Coming back, the app sends `presence false` and at once reopens its sessions. Every command after the
/// resume on the same connection must see it: none is refused as "in the background". The hub runs on
/// several threads, as in the app, and the two lines arrive in one write, so the only order is theirs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_right_after_the_resume_is_never_refused_as_background() {
    let dir = tempfile::tempdir().unwrap();
    // No LAN address and no relay: a request fails at once, as offline but not as background.
    hosts(dir.path(), json!([{"id":"h1","name":"h1","lan":[]}]));
    let mut hub = Run::start(opts(dir.path(), None));
    for req in 1..=40 {
        hub.send(json!({"cmd":"presence","paused":true})).await;
        tokio::time::sleep(Duration::from_millis(5)).await;
        let back = format!("{}\n{}\n", json!({"cmd":"presence","paused":false}), json!({"cmd":"logs","id":"h1","req":req}));
        hub.w.write_all(back.as_bytes()).await.unwrap();
        let answer = hub.answer(req, Duration::from_secs(5)).await.expect("an answer");
        let error = answer["error"].as_str().unwrap_or_default();
        assert!(!error.contains("background"), "try {req}: refused as background after the resume: {answer}");
    }
}

/// Presence probes hosts one after another. A pause in the middle of a round ends it there: the host being
/// probed is let go, the next is not dialed, and nobody is reported offline for it.
#[tokio::test]
async fn a_pause_mid_round_stops_the_round_and_reports_nobody_offline() {
    let dir = tempfile::tempdir().unwrap();
    let (s1, s2) = (Silent::start().await, Silent::start().await);
    hosts(dir.path(), json!([{"id":"h1","name":"h1","lan":[s1.addr]},{"id":"h2","name":"h2","lan":[s2.addr]}]));
    let mut hub = Run::start(opts(dir.path(), Some(Duration::from_secs(60))));
    // The first round has begun once one of them is dialed.
    let end = tokio::time::Instant::now() + Duration::from_secs(5);
    while s1.got() + s2.got() == 0 {
        assert!(tokio::time::Instant::now() < end, "no probe began");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    hub.send(json!({"cmd":"presence","paused":true})).await;
    let next = if s1.got() > 0 { &s2 } else { &s1 };
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(next.got(), 0, "the next host was dialed after the pause");
    assert_eq!(hub.events("presence"), Vec::<Value>::new(), "presence reported in the background");
}
