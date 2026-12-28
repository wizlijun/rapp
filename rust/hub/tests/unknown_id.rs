//! Security patrol spec §7.3 and acceptance 3 (§10): a host with a saved LAN address that the relay does not know.
//! The relay says `unknown id`: hub.log's `route` line says so, a probe's included (not `offline`), and what the
//! app is told keeps the reason. After two of those in a row, probes leave the relay alone about the host (an hour); the
//! user acting on it still asks. The relay here is a stand-in that counts the `connect`s it gets and knows no ID.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream};

const ID: &str = "500000001";
const UNKNOWN: &str = "unknown id: the relay doesn't know this ID";
const GONE: &str = "unknown id: this ID is gone (the relay knew it before)";

fn opts(home: &Path, presence_every: Duration) -> Opts {
    Opts {
        home: home.to_path_buf(),
        bin_dir: None,
        log: rapp_net::log::Log::file(&home.join("logs"), "hub.log"),
        presence_every: Some(presence_every),
        upgrade: UpgradeTimes::default(),
        name: Some("Duo".into()),
        owns_access: true,
        embed_only: true,
        dual_stack: false,
        log_dir: None,
        map_ports: None,
        quiet_paused: false,
        wait_folded: false,
        marker_dir: home.join("config"),
    }
}

/// A relay that takes every device and knows no ID: `connect` and `relay` are answered `unknown id` and counted.
struct Relay {
    addr: String,
    key: String,
    connects: Arc<AtomicUsize>,
    relays: Arc<AtomicUsize>,
    /// While set, `connect` is answered `offline`: the relay knows the ID (its device is not there now).
    knows: Arc<AtomicBool>,
}

impl Relay {
    async fn start(dir: &Path) -> Relay {
        let id = rapp_wire::Identity::load_or_create(dir, "relay").unwrap();
        let key = rapp_wire::Key::new_for_relay(&id.fp).to_string();
        let cfg = rapp_wire::tls::server_config(&id, rapp_wire::tls::ALPN_RELAY, 128).unwrap();
        let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
        let addr = ep.local_addr().unwrap().to_string();
        let (connects, relays) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let knows = Arc::new(AtomicBool::new(false));
        let (c, r, k) = (connects.clone(), relays.clone(), knows.clone());
        tokio::spawn(async move {
            while let Some(inc) = ep.accept().await {
                let (c, r, k) = (c.clone(), r.clone(), k.clone());
                tokio::spawn(async move {
                    let Ok(conn) = inc.await else { return };
                    while let Ok((mut send, recv)) = conn.accept_bi().await {
                        let (c, r, k) = (c.clone(), r.clone(), k.clone());
                        tokio::spawn(async move {
                            let mut line = String::new();
                            if BufReader::new(recv).read_line(&mut line).await.is_err() {
                                return;
                            }
                            let req: Value = serde_json::from_str(&line).unwrap_or_default();
                            let reply = match req["op"].as_str() {
                                Some("connect") => {
                                    c.fetch_add(1, Ordering::SeqCst);
                                    let error = if k.load(Ordering::SeqCst) { "offline" } else { "unknown id" };
                                    json!({"ok": false, "error": error})
                                }
                                Some("relay") => {
                                    r.fetch_add(1, Ordering::SeqCst);
                                    json!({"ok": false, "error": "unknown id"})
                                }
                                Some("enroll" | "register" | "center") => json!({"ok": true}),
                                _ => json!({"ok": false, "error": "bad request"}),
                            };
                            let _ = send.write_all(format!("{reply}\n").as_bytes()).await;
                            let _ = send.finish();
                            let _ = send.stopped().await;
                        });
                    }
                });
            }
        });
        Relay { addr, key, connects, relays, knows }
    }

    fn connects(&self) -> usize {
        self.connects.load(Ordering::SeqCst)
    }

    fn relays(&self) -> usize {
        self.relays.load(Ordering::SeqCst)
    }
}

/// A UDP socket on loopback that answers nothing: the host's saved LAN address, offline.
async fn silent() -> String {
    let sock = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let addr = sock.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while sock.recv_from(&mut buf).await.is_ok() {}
    });
    addr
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

    fn presence(&self) -> Vec<Value> {
        self.events.lock().unwrap().iter().filter(|v| v["event"] == "presence" && v["id"] == ID).cloned().collect()
    }

    /// Waits up to `wait` for `n` presence reports of the host.
    async fn presences(&self, n: usize, wait: Duration) -> Vec<Value> {
        let end = tokio::time::Instant::now() + wait;
        loop {
            let got = self.presence();
            if got.len() >= n || tokio::time::Instant::now() > end {
                return got;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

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

/// The lines named `ev` about the host, as hub.log has them now.
fn logged(home: &Path, ev: &str) -> Vec<Value> {
    std::fs::read_to_string(home.join("logs").join("hub.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["ev"] == ev && v["id"] == ID)
        .collect()
}

/// The `route` lines about the host through the relay.
fn relay_routes(home: &Path) -> Vec<Value> {
    logged(home, "route").into_iter().filter(|v| v["path"] == "relay").collect()
}

#[tokio::test]
async fn unknown_id_of_a_lan_host_is_said_and_probes_stop_asking_the_relay() {
    let (dir, relay_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = dir.path();
    let relay = Relay::start(relay_dir.path()).await;
    let lan = silent().await;
    std::fs::write(home.join("hosts.json"), json!([{"id": ID, "name": "Old Mac", "password": "", "lan": [lan]}]).to_string()).unwrap();
    std::fs::write(home.join("service.json"), json!({"relay": relay.addr, "key": relay.key}).to_string()).unwrap();
    let mut hub = Run::start(opts(home, Duration::from_millis(300)));
    // The first probe asks the relay, which does not know the ID: a probe writes that down, in the relay's words.
    let first = hub.presences(1, Duration::from_secs(15)).await;
    assert!(logged(home, "relay_hold").is_empty(), "one is not yet a hold");
    assert!(!first.is_empty(), "no presence report");
    assert_eq!(first[0]["online"], false, "{first:?}");
    assert_eq!(first[0]["error"], UNKNOWN, "the app is told the relay does not know the ID, not offline: {first:?}");
    assert_eq!(relay.connects(), 1);
    let routes = relay_routes(home);
    assert_eq!(routes.len(), 1, "one route line from the probe: {routes:?}");
    assert_eq!(routes[0]["result"], "unknown id", "{routes:?}");
    assert_eq!(routes[0]["probe"], true, "{routes:?}");

    // Later probes do not ask again, and still say why it is not there.
    let more = hub.presences(4, Duration::from_secs(15)).await;
    assert!(more.len() >= 4, "{more:?}");
    assert!(more.iter().all(|p| p["error"] == UNKNOWN), "{more:?}");
    assert_eq!(relay.connects(), 1, "a probe asked the relay again about an ID it does not know");

    // The user acts on the host: that asks the relay, and the answer keeps the relay's reason. Two in a row now.
    hub.send(json!({"cmd": "logs", "id": ID, "req": 1})).await;
    let answer = hub.answer(1, Duration::from_secs(15)).await.expect("an answer");
    assert_eq!(answer["error"], UNKNOWN, "{answer}");
    assert_eq!(relay.connects(), 2);
    let routes = relay_routes(home);
    assert_eq!(routes.len(), 2, "{routes:?}");
    assert_eq!(routes[1]["result"], "unknown id", "{routes:?}");
    assert!(routes[1]["probe"].is_null(), "the user's own connect is not a probe: {routes:?}");
    assert_eq!(logged(home, "relay_hold").len(), 1, "the second in a row holds the host");
    assert!(logged(home, "relay_hold")[0]["mins"] == 60);

    // For the hour after the second, probes leave the relay alone about it: no connect, no relayed stream.
    let seen = hub.presence().len();
    let later = hub.presences(seen + 5, Duration::from_secs(15)).await;
    assert!(later.len() >= seen + 5, "{later:?}");
    assert!(later[seen..].iter().all(|p| p["error"] == UNKNOWN), "{later:?}");
    assert_eq!((relay.connects(), relay.relays()), (2, 0), "probes asked the relay within the hour");
    assert_eq!(relay_routes(home).len(), 2, "a probe wrote a route line it did not ask for");

    // The user acting on it again still asks.
    hub.send(json!({"cmd": "logs", "id": ID, "req": 2})).await;
    let answer = hub.answer(2, Duration::from_secs(15)).await.expect("an answer");
    assert_eq!(answer["error"], UNKNOWN, "{answer}");
    assert_eq!(relay.connects(), 3);
}

#[tokio::test]
async fn an_id_the_relay_knew_and_then_did_not_is_said_to_be_gone() {
    let (dir, relay_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let home = dir.path();
    let relay = Relay::start(relay_dir.path()).await;
    relay.knows.store(true, Ordering::SeqCst);
    let lan = silent().await;
    std::fs::write(home.join("hosts.json"), json!([{"id": ID, "name": "Old Mac", "password": "", "lan": [lan]}]).to_string()).unwrap();
    std::fs::write(home.join("service.json"), json!({"relay": relay.addr, "key": relay.key}).to_string()).unwrap();
    let mut hub = Run::start(opts(home, Duration::from_secs(3600)));
    // The relay knows the ID; the host is off.
    hub.send(json!({"cmd": "logs", "id": ID, "req": 1})).await;
    let answer = hub.answer(1, Duration::from_secs(15)).await.expect("an answer");
    assert_eq!(answer["error"], "offline", "{answer}");
    // Then its ID is gone from the relay: now the hub is sure, and says so.
    relay.knows.store(false, Ordering::SeqCst);
    hub.send(json!({"cmd": "logs", "id": ID, "req": 2})).await;
    let answer = hub.answer(2, Duration::from_secs(15)).await.expect("an answer");
    assert_eq!(answer["error"], GONE, "{answer}");
}
