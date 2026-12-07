//! The service's second local entrance: a Unix socket `<home>/ipc.sock` (same protocol as the
//! TCP one), and the program choosing it first.
#![cfg(unix)]

mod common;

use common::*;
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;

async fn start(home: &Path, bins: &Path) -> rapp_service::Service {
    service_json(home);
    start_service(home, bins, Duration::from_secs(60)).await
}

fn token_of(home: &Path) -> String {
    std::fs::read_to_string(home.join("ipc.token")).unwrap().trim().to_string()
}

/// Sends the token and `cmd` over the socket; the first line the service answers.
async fn over_sock(home: &Path, token: &str, cmd: Value) -> Value {
    let sock = UnixStream::connect(home.join("ipc.sock")).await.unwrap();
    let (r, mut w) = sock.into_split();
    w.write_all(format!("{}\n{cmd}\n", json!({"token": token})).as_bytes()).await.unwrap();
    let mut line = String::new();
    tokio::time::timeout(WAIT, BufReader::new(r).read_line(&mut line)).await.expect("a reply").unwrap();
    serde_json::from_str(&line).unwrap()
}

#[tokio::test]
async fn the_socket_answers_with_the_token_and_is_private() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let _svc = start(home.path(), bins.path()).await;
    let r = over_sock(home.path(), &token_of(home.path()), json!({"cmd":"emit","level":"info","text":"x"})).await;
    assert_eq!(r, json!({"ok":true,"sink":false}));
    let mode = std::fs::metadata(home.path().join("ipc.sock")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let r = over_sock(home.path(), "wrong", json!({"cmd":"status"})).await;
    assert_eq!(r, json!({"ok":false,"error":"bad token"}));
}

#[tokio::test]
async fn an_old_socket_file_is_replaced() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    drop(std::os::unix::net::UnixListener::bind(home.path().join("ipc.sock")).unwrap());
    assert!(home.path().join("ipc.sock").exists());
    let svc = start(home.path(), bins.path()).await;
    let r = over_sock(home.path(), &token_of(home.path()), json!({"cmd":"status"})).await;
    assert_eq!(r["ok"], true);
    let r = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
    assert_eq!(r["ok"], true);
}

#[tokio::test]
async fn something_else_there_is_kept_and_the_service_starts_anyway() {
    for dir in [true, false] {
        let (home, bins) = (tempfile::tempdir().unwrap(), bins());
        let path = home.path().join("ipc.sock");
        if dir {
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("keep"), "x").unwrap();
        } else {
            std::fs::write(&path, "keep").unwrap();
        }
        let svc = start(home.path(), bins.path()).await;
        let r = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await;
        assert_eq!(r["ok"], true);
        assert!(log_events(home.path()).iter().any(|e| e["ev"] == "ipc_sock_failed"), "dir={dir}");
        if dir {
            assert_eq!(std::fs::read_to_string(path.join("keep")).unwrap(), "x");
        } else {
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
        }
    }
}

// ---- the program ----

fn cli_bin() -> std::path::PathBuf {
    static BIN: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let dir = Path::new(env!("CARGO_BIN_EXE_fake-rapp-host")).parent().unwrap().to_path_buf();
        let mut build = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        build.args(["build", "-p", "rapp-cli", "--quiet"]);
        if dir.file_name().is_some_and(|n| n == "release") {
            build.arg("--release");
        }
        assert!(build.status().expect("cargo starts").success(), "cargo build -p rapp-cli failed");
        let bin = dir.join(format!("rapp-cli{}", std::env::consts::EXE_SUFFIX));
        assert!(bin.exists(), "{} was not built", bin.display());
        bin
    })
    .clone()
}

/// Runs `rapp-cli share` against `local`: whether it reached a service.
async fn reaches(local: &Path) -> bool {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let out = tokio::process::Command::new(bin)
        .arg("share")
        .env("RAPP_LOCAL", local)
        .stdin(std::process::Stdio::null())
        .output();
    let out = tokio::time::timeout(WAIT, out).await.expect("the program ends in time").unwrap();
    out.status.success()
}

/// A `local/` with the service's token; `tcp` says which IPC port `service.json` names.
fn local_of(home: &Path, ipc_port: u16) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("ipc.token"), token_of(home)).unwrap();
    std::fs::write(dir.path().join("service.json"), json!({"ipc_port": ipc_port}).to_string()).unwrap();
    dir
}

/// A TCP port nobody listens on.
fn dead_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port()
}

#[tokio::test]
async fn the_program_takes_the_socket_when_it_is_there() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let _svc = start(home.path(), bins.path()).await;
    let local = local_of(home.path(), dead_port());
    std::fs::write(local.path().join("ports.json"), json!({"port": 1, "ipc_port": dead_port()}).to_string()).unwrap();
    std::os::unix::fs::symlink(home.path().join("ipc.sock"), local.path().join("ipc.sock")).unwrap();
    assert!(reaches(local.path()).await);
}

#[tokio::test]
async fn the_program_uses_tcp_without_a_socket_or_without_a_listener() {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let svc = start(home.path(), bins.path()).await;
    let local = local_of(home.path(), svc.ipc_port);
    // No socket file.
    assert!(reaches(local.path()).await);
    // A file, but nobody behind it.
    drop(std::os::unix::net::UnixListener::bind(local.path().join("ipc.sock")).unwrap());
    assert!(reaches(local.path()).await);
}
