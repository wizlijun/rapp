//! macOS: the service's ports move together when they are taken, and stay where they moved
//! (multi-account design §3.2).
#![cfg(target_os = "macos")]

mod common;
use common::*;

use serde_json::{json, Value};
use std::net::{TcpListener, UdpSocket};
use std::path::Path;
use std::time::Duration;

fn udp_free(p: u16) -> bool {
    UdpSocket::bind(("0.0.0.0", p)).is_ok()
}

fn tcp_free(p: u16) -> bool {
    TcpListener::bind(("127.0.0.1", p)).is_ok()
}

/// A base pair (P, P+1) off rApp's own ports, whose first two groups are free now.
fn base_pair() -> (u16, u16) {
    loop {
        let p = UdpSocket::bind("0.0.0.0:0").unwrap().local_addr().unwrap().port();
        if (22000..22100).contains(&p) || p > 65000 {
            continue;
        }
        if udp_free(p) && udp_free(p + 2) && tcp_free(p + 1) && tcp_free(p + 3) {
            return (p, p + 1);
        }
    }
}

fn service_json_on(home: &Path, (port, ipc_port): (u16, u16)) {
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": port, "ipc_port": ipc_port});
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
}

fn ports_json(home: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join("ports.json")).unwrap()).unwrap()
}

/// Waits until a stopped service has let go of `(udp, tcp)`.
async fn until_free((udp, tcp): (u16, u16)) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !(udp_free(udp) && tcp_free(tcp)) {
        assert!(tokio::time::Instant::now() < deadline, "{udp}/{tcp} still taken");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn free_ports_are_used_as_they_are() {
    let (p, i) = base_pair();
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json_on(home.path(), (p, i));
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.port, svc.ipc_port, svc.shifted), (p, i, 0));
    assert_eq!(ports_json(home.path()), json!({"port": p, "ipc_port": i}));
    svc.stop();
    assert!(log_events(home.path()).iter().all(|v| v["ev"] != "port_shifted"));
}

#[tokio::test]
async fn a_taken_port_moves_both_and_the_next_start_stays_there() {
    let (p, i) = base_pair();
    let hold = UdpSocket::bind(("0.0.0.0", p)).unwrap();
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json_on(home.path(), (p, i));
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.port, svc.ipc_port, svc.shifted), (p + 2, i + 2, 1));
    assert_eq!(ports_json(home.path()), json!({"port": p + 2, "ipc_port": i + 2}));
    let l = wait_log(home.path(), "port_shifted", |_| true).await;
    assert_eq!((l["want"].clone(), l["port"].clone(), l["ipc_port"].clone()), (json!([p, i]), json!(p + 2), json!(i + 2)), "{l}");
    // The local IPC answers on the moved port.
    let r = ipc_once(&svc, home.path(), json!({"cmd": "status"})).await;
    assert_eq!(r["port"], p + 2, "{r}");
    svc.stop();
    drop(svc);
    drop(hold);
    until_free((p + 2, i + 2)).await;
    assert!(udp_free(p), "the first group is free again");
    // Remembered: the moved group, though the first one is free now.
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.port, svc.ipc_port, svc.shifted), (p + 2, i + 2, 1));
    svc.stop();
}

fn saved_name(home: &Path) -> Value {
    let cfg: Value = serde_json::from_slice(&std::fs::read(home.join("service.json")).unwrap()).unwrap();
    cfg["name"].clone()
}

fn account() -> String {
    let out = std::process::Command::new("id").arg("-un").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A new data root whose ports moved (another account's rApp runs here) is named
/// `<host>-<account>` (multi-account design §6.1); one whose ports did not, or that has a name,
/// keeps the usual.
#[tokio::test]
async fn a_new_data_root_on_moved_ports_is_named_after_the_account() {
    let (p, i) = base_pair();
    let hold = UdpSocket::bind(("0.0.0.0", p)).unwrap();
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let cfg = json!({"password": PASSWORD, "port": p, "ipc_port": i});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!(svc.shifted, 1);
    let want = format!("{}-{}", rapp_net::config::hostname(), account());
    assert_eq!(saved_name(home.path()), json!(want));
    assert_eq!(ipc_once(&svc, home.path(), json!({"cmd": "status"})).await["name"], json!(want));
    svc.stop();
    drop(hold);

    // Not moved: the host name, as before.
    let (p, i) = base_pair();
    let home = tempfile::tempdir().unwrap();
    let cfg = json!({"password": PASSWORD, "port": p, "ipc_port": i});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.shifted, saved_name(home.path())), (0, json!(rapp_net::config::hostname())));
    svc.stop();

    // Named already: kept, moved or not.
    let (p, i) = base_pair();
    let hold = UdpSocket::bind(("0.0.0.0", p)).unwrap();
    let home = tempfile::tempdir().unwrap();
    service_json_on(home.path(), (p, i));
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.shifted, saved_name(home.path())), (1, json!("test-a")));
    svc.stop();
    drop(hold);
}

#[tokio::test]
async fn a_taken_ipc_port_moves_the_udp_port_too() {
    let (p, i) = base_pair();
    let hold = TcpListener::bind(("127.0.0.1", i)).unwrap();
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json_on(home.path(), (p, i));
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.port, svc.ipc_port), (p + 2, i + 2));
    svc.stop();
    drop(hold);
}

#[tokio::test]
async fn a_zero_port_stays_the_systems_and_the_other_moves() {
    let (_, i) = base_pair();
    let hold = TcpListener::bind(("127.0.0.1", i)).unwrap();
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json_on(home.path(), (0, i));
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    assert_eq!((svc.ipc_port, svc.shifted), (i + 2, 1));
    assert_ne!(svc.port, 0);
    assert_eq!(ports_json(home.path()), json!({"port": svc.port, "ipc_port": i + 2}));
    svc.stop();
    drop(hold);
}
