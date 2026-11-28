//! A hub that goes quiet in the background (Android, spec §2.3) against a real relay: a pause and a resume
//! that race the work in flight leave the hub as the resume left it.

mod common;

use common::*;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A UDP relay between the hub and `to`. While held it keeps what the hub sends; `release` sends that on
/// and passes everything after it straight through.
struct HoldingProxy {
    addr: String,
    held: Arc<AtomicUsize>,
    open: Arc<AtomicBool>,
    queue: Arc<Mutex<Vec<Vec<u8>>>>,
    up: Arc<tokio::net::UdpSocket>,
    to: SocketAddr,
}

impl HoldingProxy {
    async fn start(to: &str) -> HoldingProxy {
        let to: SocketAddr = to.parse().unwrap();
        let down = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let up = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let addr = down.local_addr().unwrap().to_string();
        let (held, open, queue) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::new())));
        let hub_at: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
        {
            let (down, up, held, open, queue, hub_at) = (down.clone(), up.clone(), held.clone(), open.clone(), queue.clone(), hub_at.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                while let Ok((n, from)) = down.recv_from(&mut buf).await {
                    *hub_at.lock().unwrap() = Some(from);
                    if open.load(Ordering::SeqCst) {
                        let _ = up.send_to(&buf[..n], to).await;
                    } else {
                        held.fetch_add(1, Ordering::SeqCst);
                        queue.lock().unwrap().push(buf[..n].to_vec());
                    }
                }
            });
        }
        {
            let (down, up) = (down.clone(), up.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                while let Ok((n, _)) = up.recv_from(&mut buf).await {
                    let at = *hub_at.lock().unwrap();
                    if let Some(at) = at {
                        let _ = down.send_to(&buf[..n], at).await;
                    }
                }
            });
        }
        HoldingProxy { addr, held, open, queue, up, to }
    }

    fn held(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }

    async fn release(&self) {
        self.open.store(true, Ordering::SeqCst);
        let queued = std::mem::take(&mut *self.queue.lock().unwrap());
        for d in queued {
            let _ = self.up.send_to(&d, self.to).await;
        }
    }
}

/// The app goes to the background while presence is dialing the relay, and comes back after the sweep
/// has begun but before that dial would have ended. The resume clears the hush, so the resumed round
/// dials the relay again: the device comes up online, and is never reported offline after the resume.
/// (The pause cuts presence's dial at once, so the sweep never waits for the relay here; the resume
/// landing in that wait is `pause::tests::a_resume_while_the_sweep_waits_for_the_relay_leaves_everything_open`.)
#[tokio::test]
async fn a_resume_wins_over_the_sweep_of_the_pause_before_it() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let proxy = HoldingProxy::start(&rig.addr).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &proxy.addr, &rig.key);
    let hosts = json!([{"id":a.id,"name":"test-a","password":"","lan":[],"route":"relay"}]);
    std::fs::write(home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let mut hub = Hub::start_quiet_with_presence(home.path(), a.bins.path(), Duration::from_secs(60));

    // Presence's first round is dialing the relay (the proxy holds what it sends).
    let end = tokio::time::Instant::now() + Duration::from_secs(5);
    while proxy.held() == 0 {
        assert!(tokio::time::Instant::now() < end, "presence did not dial the relay");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    hub.send(json!({"cmd":"presence","paused":true})).await;
    // Past the 1 s grace: the sweep has begun.
    tokio::time::sleep(Duration::from_millis(1400)).await;
    hub.send(json!({"cmd":"presence","paused":false})).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    proxy.release().await;

    let end = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut seen: Vec<Value> = Vec::new();
    loop {
        let v = tokio::time::timeout_at(end, hub.next()).await.unwrap_or_else(|_| panic!("A online after the resume; saw {seen:?}"));
        if v["event"] != "presence" {
            continue;
        }
        assert_eq!(v["online"], true, "reported offline after the resume: {v}; before it {seen:?}");
        seen.push(v);
        break;
    }
    hub.finish().await;
}
