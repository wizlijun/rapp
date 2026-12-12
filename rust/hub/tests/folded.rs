//! `{"cmd":"folded","ids":[..]}` (SF-261212-11): a device the user folded in the GUI is dialed by nobody, neither the
//! presence round nor the ask for its shares, from the start on; off the list it is dialed again. The "devices"
//! here are UDP sockets that count what reaches them and never answer.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, DuplexStream};

fn opts(home: &Path) -> Opts {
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
        map_ports: Some((29798, 4)),
        quiet_paused: false,
        await_folded: true,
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

    async fn reaches(&self, n: usize, wait: Duration) -> bool {
        let end = tokio::time::Instant::now() + wait;
        while self.got() < n && tokio::time::Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.got() >= n
    }
}

async fn send(w: &mut DuplexStream, v: Value) {
    w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
}

#[tokio::test]
async fn a_folded_device_is_dialed_by_nobody_until_it_is_off_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let (folded, open) = (Silent::start().await, Silent::start().await);
    std::fs::write(
        dir.path().join("hosts.json"),
        json!([{"id":"h1","name":"h1","lan":[folded.addr]},{"id":"h2","name":"h2","lan":[open.addr]}]).to_string(),
    )
    .unwrap();
    let (cmd_r, mut w) = tokio::io::duplex(1 << 16);
    let (mut out_r, out_w) = tokio::io::duplex(1 << 16);
    tokio::spawn(rapp_hub::run(opts(dir.path()), cmd_r, out_w));
    tokio::spawn(async move {
        let _ = tokio::io::copy(&mut out_r, &mut tokio::io::sink()).await;
    });

    // Nothing is dialed before the GUI has said which are folded.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!((folded.got(), open.got()), (0, 0), "dialed before the list was said");

    send(&mut w, json!({"cmd":"folded","ids":["h1"]})).await;
    assert!(open.reaches(1, Duration::from_secs(5)).await, "the open one is asked as before");
    // Longer than one probe of the open one takes to give up, so later rounds have run.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(folded.got(), 0, "a folded device was dialed");

    send(&mut w, json!({"cmd":"folded","ids":[]})).await;
    assert!(folded.reaches(1, Duration::from_secs(20)).await, "off the list, it is asked again");
}
