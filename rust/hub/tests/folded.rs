//! `{"cmd":"folded","ids":[…]}` (SF-261212-11): a device the user folded in the GUI is dialed by nothing the hub does on
//! its own: not the presence round, not the ask for shares, not the wait for an offline device, and not at start
//! (the hub waits for the list). What the GUI itself asks of it still goes out. Off the list, it is dialed again.
//! The "devices" here are UDP sockets on loopback that count what reaches them and never answer.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

fn opts(home: &Path, map_ports: Option<(u16, u16)>, wait_folded: bool) -> Opts {
    Opts {
        home: home.to_path_buf(),
        bin_dir: None,
        log: rapp_net::log::Log::file(&home.join("logs"), "hub.log"),
        presence_every: Some(Duration::from_millis(200)),
        upgrade: UpgradeTimes::default(),
        name: Some("Tab".into()),
        owns_access: true,
        embed_only: true,
        dual_stack: false,
        log_dir: None,
        map_ports,
        quiet_paused: false,
        wait_folded,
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

    /// Waits up to `wait` for anything to reach it.
    async fn reached(&self, wait: Duration) -> bool {
        let end = tokio::time::Instant::now() + wait;
        while self.got() == 0 && tokio::time::Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.got() > 0
    }
}

/// A hub over `hosts` (in this order, which is the order of each presence round), and the events it wrote.
struct Run {
    w: DuplexStream,
    events: Arc<Mutex<Vec<Value>>>,
    _dir: tempfile::TempDir,
}

impl Run {
    fn start(hosts: &[(&str, &Silent)], map_ports: Option<(u16, u16)>, wait_folded: bool) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let list: Vec<Value> = hosts.iter().map(|(id, s)| json!({"id": id, "name": id, "lan": [s.addr]})).collect();
        std::fs::write(dir.path().join("hosts.json"), Value::Array(list).to_string()).unwrap();
        let (cmd_r, w) = tokio::io::duplex(1 << 16);
        let (out_r, out_w) = tokio::io::duplex(1 << 16);
        tokio::spawn(rapp_hub::run(opts(dir.path(), map_ports, wait_folded), cmd_r, out_w));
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
        Run { w, events, _dir: dir }
    }

    async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    /// The `ports_asked` lines of hub.log.
    fn ports_asked(&self) -> Vec<Value> {
        std::fs::read_to_string(self._dir.path().join("logs").join("hub.log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["ev"] == "ports_asked")
            .collect()
    }

    fn presence_of(&self, id: &str) -> usize {
        self.events.lock().unwrap().iter().filter(|v| v["event"] == "presence" && v["id"] == id).count()
    }

    async fn event(&self, pick: impl Fn(&Value) -> bool, wait: Duration) -> Option<Value> {
        let end = tokio::time::Instant::now() + wait;
        loop {
            if let Some(v) = self.events.lock().unwrap().iter().find(|v| pick(v)).cloned() {
                return Some(v);
            }
            if tokio::time::Instant::now() >= end {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

/// At start nothing is dialed until the GUI has said which are folded; then the folded one (first in every round, so a
/// round that reached the open one went past it) is never dialed, by the presence round or by the ask for shares, and
/// no `presence` is said of it. Taken off the list, the next round dials it.
#[tokio::test]
async fn a_folded_device_is_not_dialed_from_the_start_and_is_again_once_opened() {
    let (folded, open) = (Silent::start().await, Silent::start().await);
    let mut run = Run::start(&[("h1", &folded), ("h2", &open)], Some((29810, 4)), true);

    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!((folded.got(), open.got()), (0, 0), "dialed before the GUI said which are folded");

    run.send(json!({"cmd":"folded","ids":["h1"]})).await;
    assert!(open.reached(Duration::from_secs(5)).await, "the open device is asked as before");
    // The ask for shares goes to every device at once, beside the first round: time for it to have gone out.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(folded.got(), 0, "a folded device was dialed");
    assert_eq!(run.presence_of("h1"), 0, "presence said of a folded device");
    // No key is set here, so the ask for shares dials nothing: its log line says whom it asked.
    let asks = run.ports_asked();
    assert!(!asks.is_empty(), "no ask for shares yet");
    assert!(asks.iter().all(|a| a["asked"] == 1), "a folded device was asked for its shares: {asks:?}");

    run.send(json!({"cmd":"folded","ids":[]})).await;
    assert!(folded.reached(Duration::from_secs(30)).await, "opened again, it is not dialed");
}

/// Folded while the hub was already dialing it: nothing more goes out to it by itself, but what the GUI asks of it
/// (here its apps) still does.
#[tokio::test]
async fn folding_stops_the_rounds_but_not_what_the_gui_asks() {
    let (dev, other) = (Silent::start().await, Silent::start().await);
    let mut run = Run::start(&[("h1", &dev), ("h2", &other)], None, false);
    assert!(dev.reached(Duration::from_secs(5)).await, "not dialed while open");

    run.send(json!({"cmd":"folded","ids":["h1"]})).await;
    // The probe under way gives up on its own; after that a whole round of the other device passes.
    let before = other.got();
    let end = tokio::time::Instant::now() + Duration::from_secs(30);
    while other.got() == before && tokio::time::Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let settled = dev.got();
    let presence = run.presence_of("h1");
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(dev.got(), settled, "a folded device is still dialed by the rounds");
    assert_eq!(run.presence_of("h1"), presence, "presence still said of a folded device");

    run.send(json!({"cmd":"apps","id":"h1","req":7})).await;
    assert!(
        tokio::time::timeout(Duration::from_secs(5), async {
            while dev.got() == settled {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .is_ok(),
        "the GUI's own request did not go out"
    );
}

/// The wait for an offline device (`watch`) does not dial a folded one.
#[tokio::test]
async fn a_folded_device_is_not_waited_for() {
    let dev = Silent::start().await;
    // No presence round: only the watch could dial it.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hosts.json"), json!([{"id":"h1","name":"h1","lan":[dev.addr]}]).to_string()).unwrap();
    let mut o = opts(dir.path(), None, false);
    o.presence_every = None;
    let (cmd_r, mut w) = tokio::io::duplex(1 << 16);
    let (_out_r, out_w) = tokio::io::duplex(1 << 16);
    tokio::spawn(rapp_hub::run(o, cmd_r, out_w));
    w.write_all(b"{\"cmd\":\"folded\",\"ids\":[\"h1\"]}\n{\"cmd\":\"watch\",\"id\":\"h1\",\"on\":true}\n").await.unwrap();
    // The watch asks first after 5 s.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(dev.got(), 0, "the watch dialed a folded device");
}

/// A `folded` without a list is refused, and changes nothing.
#[tokio::test]
async fn a_malformed_folded_is_refused() {
    let dev = Silent::start().await;
    let mut run = Run::start(&[("h1", &dev)], None, false);
    run.send(json!({"cmd":"folded","req":3})).await;
    let e = run.event(|v| v["req"] == 3, Duration::from_secs(5)).await.expect("no answer");
    assert_eq!(e["event"], "error");
    assert!(dev.reached(Duration::from_secs(5)).await, "a malformed list folded the device");
}
