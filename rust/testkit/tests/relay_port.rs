//! A router or a carrier may stop passing one UDP flow to the relay for minutes while any other goes through. The device
//! must come back on another port, not knock on the dead one.

mod common;
use common::*;

use std::collections::{hash_map::Entry, HashMap};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::UdpSocket;

/// Passes datagrams to `relay` and back, except from the ports in `dead`. Every port that was seen is in `seen`.
struct Router {
    addr: String,
    seen: Arc<Mutex<Vec<u16>>>,
    dead: Arc<Mutex<Vec<u16>>>,
}

impl Router {
    async fn start(relay: SocketAddr) -> Router {
        let front = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (seen, dead) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
        let r = Router { addr: front.local_addr().unwrap().to_string(), seen: seen.clone(), dead: dead.clone() };
        tokio::spawn(async move {
            let mut flows: HashMap<SocketAddr, Arc<UdpSocket>> = HashMap::new();
            let mut b = vec![0u8; 65536];
            loop {
                let Ok((n, from)) = front.recv_from(&mut b).await else { continue };
                if dead.lock().unwrap().contains(&from.port()) {
                    continue;
                }
                if let Entry::Vacant(new) = flows.entry(from) {
                    seen.lock().unwrap().push(from.port());
                    let back = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
                    new.insert(back.clone());
                    let (front, dead) = (front.clone(), dead.clone());
                    tokio::spawn(async move {
                        let mut b = vec![0u8; 65536];
                        while let Ok((n, _)) = back.recv_from(&mut b).await {
                            if !dead.lock().unwrap().contains(&from.port()) {
                                let _ = front.send_to(&b[..n], from).await;
                            }
                        }
                    });
                }
                let _ = flows[&from].send_to(&b[..n], relay).await;
            }
        });
        r
    }

    fn ports(&self) -> Vec<u16> {
        self.seen.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn a_dead_flow_to_the_relay_is_left_for_another_port() {
    let rig = RelayRig::start().await;
    let router = Router::start(rig.addr.parse().unwrap()).await;
    let a = service_on_relay(&router.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |v| v["relay"] == "connected").await;
    let first = router.ports();
    assert_eq!(first.len(), 1, "{first:?}");
    router.dead.lock().unwrap().extend(&first);
    // Seen dead after 12 s and three probes; the dial after that goes through at once.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(45);
    while router.ports().len() < 2 {
        assert!(tokio::time::Instant::now() < deadline, "still on {first:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    wait_status(&mut ipc, |v| v["relay"] == "connected").await;
    let ports = router.ports();
    assert_ne!(ports[0], ports[1]);
}

#[tokio::test]
async fn a_stopped_service_leaves_the_relay_at_once() {
    let rig = RelayRig::start().await;
    let a = service_on_relay(&rig.addr, &rig.key).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |v| v["relay"] == "connected").await;
    let b = rapp_wire::Identity::generate().unwrap();
    let conn = rapp_conn::relay::RelayConn::dial(&b_endpoint(), &rig.addr, &rig.key, &b).await.unwrap();
    conn.connect_to(&a.id).await.unwrap();
    a.svc.stop();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    while conn.connect_to(&a.id).await.is_ok() {
        assert!(tokio::time::Instant::now() < deadline, "the relay still has it");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
