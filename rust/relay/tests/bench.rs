//! Idle memory of the relay with 100 registered devices (spec §9.4). The test is `#[ignore]`d: it
//! sleeps 10 s. Run with `cargo test -p rapp-relay --release --test bench -- --ignored --nocapture`.
//!
//! The relay runs as a child process and is measured by its own `wait4` rusage, so the fake devices'
//! QUIC work (in this process) does not count against it.
mod common;

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use common::tcp::TcpDevice;
use common::FakeDevice;
use rapp_relay::admin;
use rapp_wire::{Fp, Identity};
use serde_json::{json, Value};

/// A relay child process. Killed on drop unless `finish` reaped it.
struct Proc {
    pid: libc::pid_t,
    reaped: bool,
}

struct Usage {
    rss_mb: f64,
    /// User + system time.
    cpu_secs: f64,
}

impl Proc {
    /// Spawns `cmd` and waits for a stderr JSON line mentioning `marker`; returns it too.
    #[allow(clippy::zombie_processes)] // reaped by `wait4` in `finish` (or `waitpid` in drop), never by `Child`
    fn spawn(mut cmd: Command, marker: &str) -> (Proc, Value) {
        let mut child = cmd.stderr(Stdio::piped()).stdout(Stdio::null()).stdin(Stdio::null()).spawn().expect("spawn");
        let proc = Proc { pid: child.id() as libc::pid_t, reaped: false };
        let stderr = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel();
        let marker = marker.to_string();
        // Keeps draining after the marker so the child never blocks on a full pipe.
        std::thread::spawn(move || {
            let mut tx = Some(tx);
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(t) = &tx {
                    if line.contains(&marker) {
                        if let Ok(v) = serde_json::from_str::<Value>(&line) {
                            let _ = t.send(v);
                            tx = None;
                        }
                    }
                }
            }
        });
        let line = rx.recv_timeout(Duration::from_secs(20)).expect("relay announced itself on stderr");
        // `child` is dropped without waiting: only `wait4` below reaps it.
        (proc, line)
    }

    /// SIGTERM, then this child's own rusage.
    async fn finish(mut self) -> Usage {
        let pid = self.pid;
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let ru = tokio::task::spawn_blocking(move || unsafe {
            let mut status = 0;
            let mut ru: libc::rusage = std::mem::zeroed();
            assert_eq!(libc::wait4(pid, &mut status, 0, &mut ru), pid, "wait4");
            ru
        })
        .await
        .unwrap();
        self.reaped = true;
        let bytes = if cfg!(target_os = "macos") { ru.ru_maxrss as f64 } else { ru.ru_maxrss as f64 * 1024.0 };
        let tv = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
        Usage { rss_mb: bytes / (1024.0 * 1024.0), cpu_secs: tv(ru.ru_utime) + tv(ru.ru_stime) }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        if !self.reaped {
            unsafe {
                libc::kill(self.pid, libc::SIGKILL);
                libc::waitpid(self.pid, std::ptr::null_mut(), 0);
            }
        }
    }
}

struct BenchRelay {
    proc: Proc,
    _data: tempfile::TempDir,
    addr: SocketAddr,
    tcp: SocketAddr,
    fp: Fp,
    key: rapp_wire::Key,
}

/// Starts `rapp-relay` on a fresh data dir with a key installed, like the `key` subcommand does.
async fn start_relay(env: &[(&str, &str)]) -> BenchRelay {
    let data = tempfile::tempdir().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rapp-relay"));
    cmd.arg("--data").arg(data.path()).env("RAPP_RELAY_LISTEN", "127.0.0.1:0").env("RAPP_RELAY_TCP", "127.0.0.1:0");
    for (k, v) in env {
        cmd.env(k, v);
    }
    let (proc, _) = Proc::spawn(cmd, "\"listening\"");
    let info = admin::call(data.path(), json!({"cmd": "info"})).await.unwrap();
    let fp: Fp = info["fp"].as_str().unwrap().parse().unwrap();
    let addr: SocketAddr = info["listen"].as_str().unwrap().parse().unwrap();
    let tcp: SocketAddr = info["tcp"].as_str().unwrap().parse().unwrap();
    let key = admin::issue_key(data.path(), false).await.unwrap().expect("a new key");
    BenchRelay { proc, _data: data, addr, tcp, fp, key }
}

impl BenchRelay {
    async fn device(&self) -> FakeDevice {
        let d = FakeDevice::dial_remote(self.addr, &self.fp, Identity::generate().unwrap()).await.unwrap();
        let v = d.enroll(&self.key).await;
        assert_eq!(v["ok"], true, "enroll: {v}");
        d
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn idle_memory_with_100_devices() {
    let env = [
        ("RAPP_RELAY_LIMIT_MAX_CONNS_PER_IP", "1000"),
        ("RAPP_RELAY_LIMIT_ENROLL_PER_IP_PER_MIN", "1000"),
        // All 100 are one user's.
        ("RAPP_RELAY_LIMIT_MAX_DEVICES_PER_TENANT", "1000"),
    ];
    let r = start_relay(&env).await;
    let mut devices = Vec::new();
    for i in 0..100 {
        let d = r.device().await;
        let id = format!("{}", 100_000_000 + i);
        assert_eq!(d.register(&id, &["192.168.1.5:22028"]).await["ok"], true);
        devices.push(d);
    }
    tokio::time::sleep(Duration::from_secs(10)).await;
    let u = r.proc.finish().await;
    drop(devices);
    println!("rss_mb={:.1}", u.rss_mb);
    assert!(u.rss_mb < 50.0, "idle relay peaked at {:.1} MB (limit 50)", u.rss_mb);
}

/// Bytes per relayed run of `tcp_vs_quic`.
const BULK: usize = 256 << 20;

/// One relay process, two devices on `tcp` or QUIC, `BULK` bytes from one to the other
/// through the relay. Mbit/s, and the relay's CPU seconds per Gbit.
async fn bulk(tcp: bool) -> (f64, f64) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let r = start_relay(&[]).await;
    let id = "135792468";
    let chunk = vec![0x5au8; 64 * 1024];
    let (secs, got) = if tcp {
        let a = TcpDevice::dial_to(r.tcp, &r.fp, Identity::generate().unwrap(), true).await.unwrap();
        let mut b = TcpDevice::dial_to(r.tcp, &r.fp, Identity::generate().unwrap(), true).await.unwrap();
        assert_eq!(a.enroll(&r.key).await["ok"], true);
        assert_eq!(b.enroll(&r.key).await["ok"], true);
        assert_eq!(b.register(id, &[]).await["ok"], true);
        let mut up = a.relay_to_with(id, &[]).await.unwrap();
        let (_, _, mut down) = b.next_relayed().await;
        let t0 = std::time::Instant::now();
        let send = async {
            for _ in 0..BULK / chunk.len() {
                up.get_mut().write_all(&chunk).await.unwrap();
            }
            up.get_mut().shutdown().await.unwrap();
        };
        let recv = async {
            let mut n = 0usize;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let k = down.read(&mut buf).await.unwrap();
                if k == 0 {
                    break n;
                }
                n += k;
            }
        };
        let ((), n) = tokio::join!(send, recv);
        (t0.elapsed().as_secs_f64(), n)
    } else {
        let a = r.device().await;
        let mut b = r.device().await;
        assert_eq!(b.register(id, &[]).await["ok"], true);
        let mut up = a.relay_to(id).await.unwrap();
        let (_, _, mut down) = b.next_relayed().await;
        let t0 = std::time::Instant::now();
        let send = async {
            for _ in 0..BULK / chunk.len() {
                up.get_mut().write_all(&chunk).await.unwrap();
            }
            up.get_mut().shutdown().await.unwrap();
        };
        let recv = async {
            let mut n = 0usize;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let k = down.read(&mut buf).await.unwrap();
                if k == 0 {
                    break n;
                }
                n += k;
            }
        };
        let ((), n) = tokio::join!(send, recv);
        (t0.elapsed().as_secs_f64(), n)
    };
    assert_eq!(got, BULK);
    let u = r.proc.finish().await;
    let gbit = BULK as f64 * 8.0 / 1e9;
    (gbit * 1000.0 / secs, u.cpu_secs / gbit)
}

/// §8.9.5 (spec 2026-12-03 relay multi-user): on a lossless link (loopback), TCP relaying moves at
/// least 80 % of QUIC's bytes per second and costs the relay at most 120 % of QUIC's CPU per bit.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn tcp_vs_quic() {
    let (q_mbps, q_cpu) = bulk(false).await;
    let (t_mbps, t_cpu) = bulk(true).await;
    println!("quic: {q_mbps:.0} Mbit/s, {q_cpu:.2} cpu-s/Gbit");
    println!("tcp:  {t_mbps:.0} Mbit/s, {t_cpu:.2} cpu-s/Gbit");
    println!("tcp/quic: throughput {:.2}, cpu per bit {:.2}", t_mbps / q_mbps, t_cpu / q_cpu);
    assert!(t_mbps >= 0.8 * q_mbps, "tcp {t_mbps:.0} Mbit/s < 80 % of quic {q_mbps:.0}");
    assert!(t_cpu <= 1.2 * q_cpu, "tcp {t_cpu:.2} cpu-s/Gbit > 120 % of quic {q_cpu:.2}");
}
