#![cfg(windows)]
//! Tests for the Windows loopback TCP local channel (`pty::local` / `local_win`).

use rapp_term::pty::local::{self, Probe, Status};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

fn sample_status(name: &str, pid: u32) -> Status {
    Status {
        v: local::LOCAL_V,
        name: name.into(),
        command: "cmd.exe".into(),
        cols: 80,
        rows: 24,
        activity: 123,
        viewers: 0,
        pid,
        ticket: None,
        key: Some("0123456789abcdef".into()),
        ps: None,
        title: None,
        fg: Some("cmd".into()),
        cwd: Some("C:\\Users\\test".into()),
        shell: Some(true),
        tty: None,
        term_program: None,
        input: 0,
        typed: None,
        reply: true,
        prompt: None,
        unhooked: false,
        start_ask: false,
        by: None,
        st: None,
        say: true,
        base: None,
        resume: false,
        answer: None,
        shown: None,
        nested: false,
        filled: None,
        first: None,
        started: 0,
        ai: None,
        need: None,
    }
}

#[tokio::test]
async fn status_round_trip_over_tcp() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let tok = local::token(d.path()).unwrap();
    let (listener, path) = local::listen(d.path(), 42).await.unwrap();
    assert!(path.ends_with("pty\\42.port"));
    let want = sample_status("win-term", 42);
    let reply = want.clone();
    let t = tok.clone();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let (r, mut w) = s.split();
        let mut r = BufReader::new(r);
        let head = local::read_head(&mut r, &t).await.unwrap();
        assert_eq!((head.op.as_str(), head.v), ("status", local::LOCAL_V));
        let line = format!("{}\n", serde_json::to_string(&reply).unwrap());
        w.write_all(line.as_bytes()).await.unwrap();
    });
    let got = local::status(&path, &tok).await.unwrap();
    assert_eq!(got, want);
}

#[tokio::test]
async fn wrong_token_is_refused() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let (listener, path) = local::listen(d.path(), 43).await.unwrap();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let (r, mut w) = s.split();
        let e = local::read_head(&mut BufReader::new(r), "good-token").await.unwrap_err();
        w.write_all(format!("{{\"error\":\"{e}\"}}\n").as_bytes()).await.unwrap();
    });
    assert_eq!(local::status(&path, "wrong-token").await.unwrap_err(), Probe::Refused("bad token".into()));
}

#[tokio::test]
async fn stale_port_file_is_gone() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let tok = local::token(d.path()).unwrap();
    // Bind and immediately drop so the port is closed.
    let (listener, path) = local::listen(d.path(), 44).await.unwrap();
    drop(listener);
    assert!(path.exists());
    let (found, busy) = local::scan_all(d.path(), &tok).await;
    assert!(found.is_empty() && !busy);
    assert!(!path.exists(), "stale .port file should be removed");
}

#[tokio::test]
async fn a_stranger_on_a_recycled_port_is_not_a_holder() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let tok = local::token(d.path()).unwrap();
    // Plain TCP echo server pretending to be a stranger on a recycled port.
    let stranger = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = stranger.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = stranger.accept().await else { break };
            tokio::spawn(async move {
                let (r, mut w) = s.split();
                let mut r = BufReader::new(r);
                let mut line = String::new();
                while let Ok(n) = r.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let _ = w.write_all(line.as_bytes()).await;
                    line.clear();
                }
            });
        }
    });
    let path = local::endpoint_path(d.path(), 45).unwrap();
    local::write_port_file(&path, port).unwrap();
    let err = local::status(&path, &tok).await.unwrap_err();
    assert!(matches!(err, Probe::Refused(_)), "expected Refused, got {err:?}");
    let (found, _) = local::scan_all(d.path(), &tok).await;
    assert!(found.is_empty());
    assert!(path.exists(), "stranger's port file must not be deleted");
}

#[tokio::test]
async fn garbage_port_file_is_removed() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let tok = local::token(d.path()).unwrap();
    let bad_text = local::endpoint_path(d.path(), 46).unwrap();
    let bad_zero = local::endpoint_path(d.path(), 47).unwrap();
    std::fs::write(&bad_text, "not-a-port\n").unwrap();
    std::fs::write(&bad_zero, "0\n").unwrap();
    let (found, busy) = local::scan_all(d.path(), &tok).await;
    assert!(found.is_empty() && !busy);
    assert!(!bad_text.exists() && !bad_zero.exists());
}

#[test]
fn port_file_is_written_whole() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let path = local::endpoint_path(d.path(), 48).unwrap();
    local::write_port_file(&path, 10000).unwrap();

    let stop = Arc::new(AtomicBool::new(false));
    let p_write = path.clone();
    let stop_w = stop.clone();
    let writer = std::thread::spawn(move || {
        let mut n: u16 = 10001;
        while !stop_w.load(Ordering::Relaxed) {
            local::write_port_file(&p_write, n).unwrap();
            n = if n == 60000 { 10001 } else { n + 1 };
        }
    });

    for _ in 0..200 {
        let s = loop {
            match std::fs::read_to_string(&path) {
                Ok(s) => break s,
                Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("unexpected read error: {e}"),
            }
        };
        let port: u16 = s.trim().parse().unwrap_or_else(|_| panic!("observed partial/empty port file: {s:?}"));
        assert!(port >= 10000, "unexpected port: {port}");
    }
    stop.store(true, Ordering::Relaxed);
    writer.join().unwrap();
}

#[test]
fn name_lock_excludes_a_second_opener() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let a = local::name_lock(d.path()).unwrap();
    let lock_path = d.path().join("pty").join(".lock");
    let second = std::fs::OpenOptions::new().write(true).share_mode(0).open(&lock_path);
    assert!(second.is_err(), "second exclusive open must fail while lock is held");
    drop(a);
    let after = std::fs::OpenOptions::new().write(true).share_mode(0).open(&lock_path);
    assert!(after.is_ok(), "exclusive open must succeed after lock is dropped");
}
