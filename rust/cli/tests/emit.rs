//! `rapp emit` against a fake service IPC: why a line did not go, and `--strict`.

use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const TEXT: &str = "SECRET-EMIT-TEXT";

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

async fn rapp(local: &Path, extra: &[&str]) -> Run {
    let o = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(["emit", "done", TEXT])
        .args(extra)
        .env("RAPP_LOCAL", local)
        .env_remove("RAPP_TERM")
        .stdin(Stdio::null())
        .output()
        .await
        .unwrap();
    Run {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).into(),
        stderr: String::from_utf8_lossy(&o.stderr).into(),
    }
}

/// Writes the token and port files; with a reply, a fake service answers one command with it.
async fn setup(local: &Path, reply: Option<Value>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::fs::write(local.join("ipc.token"), "tok\n").unwrap();
    std::fs::write(local.join("ports.json"), json!({"ipc_port": port}).to_string()).unwrap();
    let Some(reply) = reply else {
        drop(l);
        return;
    };
    l.set_nonblocking(true).unwrap();
    let l = TcpListener::from_std(l).unwrap();
    tokio::spawn(async move {
        let Ok((tcp, _)) = l.accept().await else { return };
        let (r, mut w) = tcp.into_split();
        let mut lines = BufReader::new(r).lines();
        let first = lines.next_line().await.ok().flatten().unwrap_or_default();
        let t: Value = serde_json::from_str(&first).unwrap_or_default();
        if t["token"] != "tok" {
            return;
        }
        if lines.next_line().await.ok().flatten().is_some() {
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
    });
}

fn check_quiet(r: &Run) {
    assert!(!r.stdout.contains(TEXT) && !r.stderr.contains(TEXT), "{} / {}", r.stdout, r.stderr);
}

fn cases() -> Vec<(Option<Value>, Value, i32)> {
    vec![
        (None, json!({"sink": false, "why": "no_service"}), 3),
        (Some(json!({"ok": true, "sink": false})), json!({"sink": false, "why": "no_center"}), 3),
        (Some(json!({"ok": true, "sink": true})), json!({"sink": true, "why": "queued"}), 0),
    ]
}

#[tokio::test]
async fn json_says_why() {
    for (reply, want, _) in cases() {
        let dir = tempfile::tempdir().unwrap();
        setup(dir.path(), reply).await;
        let r = rapp(dir.path(), &["--json"]).await;
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(r.stdout.trim(), want.to_string());
        assert_eq!(r.stderr, "");
        check_quiet(&r);
    }
}

#[tokio::test]
async fn strict_exits_3_with_one_line() {
    let mut lines = Vec::new();
    for (reply, want, code) in cases() {
        let dir = tempfile::tempdir().unwrap();
        setup(dir.path(), reply).await;
        let r = rapp(dir.path(), &["--json", "--strict"]).await;
        assert_eq!(r.code, code, "{}", r.stderr);
        assert_eq!(r.stdout.trim(), want.to_string());
        check_quiet(&r);
        if code == 0 {
            assert_eq!(r.stderr, "");
        } else {
            assert_eq!(r.stderr.trim_end().lines().count(), 1, "{:?}", r.stderr);
            assert!(!r.stderr.trim().is_empty());
            lines.push(r.stderr);
        }
        // Without --json the same line goes to stderr and stdout stays empty.
        let dir = tempfile::tempdir().unwrap();
        setup(dir.path(), cases().remove(if code == 0 { 2 } else if want["why"] == "no_service" { 0 } else { 1 }).0).await;
        let r = rapp(dir.path(), &["--strict"]).await;
        assert_eq!(r.code, code);
        assert_eq!(r.stdout, "");
        check_quiet(&r);
    }
    assert_ne!(lines[0], lines[1]);
}

#[tokio::test]
async fn default_is_quiet_and_exits_0() {
    for (reply, _, _) in cases() {
        let dir = tempfile::tempdir().unwrap();
        setup(dir.path(), reply).await;
        let r = rapp(dir.path(), &[]).await;
        assert_eq!(r.code, 0);
        assert_eq!((r.stdout.as_str(), r.stderr.as_str()), ("", ""));
    }
}
