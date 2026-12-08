#![cfg(windows)]
//! Integration tests for Windows foreground program detection, shell hooks, and snapshot restore (Task 4).

#[path = "common/win_pty.rs"]
mod win_pty;

use rapp_term::pty::{local, saved};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use win_pty::{endpoint_of, wait_status_pid, WinWindow, WAIT};

#[tokio::test]
async fn foreground_is_the_newest_descendant() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--name", "fgtest", "--", "cmd.exe"]);
    let st = wait_status_pid(d.path(), win.pid()).await;
    let tok = local::token(d.path()).unwrap();
    let ep = endpoint_of(d.path(), win.pid());

    // Wait for first fg probe: cmd itself.
    let end = Instant::now() + WAIT;
    loop {
        let s = local::status(&ep, &tok).await.unwrap();
        if s.fg.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("cmd")) && s.shell == Some(true) {
            break;
        }
        assert!(Instant::now() < end, "initial fg never showed cmd: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Start ping inside cmd -> foreground should become ping (shell = false).
    win.type_in(b"ping -n 10 127.0.0.1\r");
    let end = Instant::now() + WAIT;
    loop {
        let s = local::status(&ep, &tok).await.unwrap();
        if s.fg.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("ping")) && s.shell == Some(false) {
            break;
        }
        assert!(Instant::now() < end, "fg never switched to ping: {s:?} (st={st:?})");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // Stop ping -> foreground returns to cmd (shell = true).
    win.type_in(&[0x03]);
    let end = Instant::now() + WAIT;
    loop {
        let s = local::status(&ep, &tok).await.unwrap();
        if s.fg.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("cmd")) && s.shell == Some(true) {
            break;
        }
        assert!(Instant::now() < end, "fg never returned to cmd after Ctrl+C: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    local::end(&ep, &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn directory_from_the_powershell_hook() {
    let d = tempfile::tempdir().unwrap();
    let sub = d.path().join("target dir");
    std::fs::create_dir(&sub).unwrap();
    let ps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    if !std::path::Path::new(ps).is_file() {
        eprintln!("note: Windows PowerShell not found at {ps}; skipping");
        return;
    }
    let mut win = WinWindow::start(d.path(), &["--name", "pshook", "--", ps]);
    let _ = wait_status_pid(d.path(), win.pid()).await;
    let tok = local::token(d.path()).unwrap();
    let ep = endpoint_of(d.path(), win.pid());

    // Wait for initial PowerShell prompt.
    win.wait_output("> ");
    let cmd = format!("cd '{}'\r", sub.to_string_lossy().replace('\'', "''"));
    win.type_in(cmd.as_bytes());

    let want = sub.canonicalize().unwrap();
    let end = Instant::now() + Duration::from_secs(6);
    loop {
        if let Ok(s) = local::status(&ep, &tok).await {
            if let Some(c) = &s.cwd {
                if std::path::Path::new(c).canonicalize().ok().as_ref() == Some(&want) {
                    break;
                }
            }
        }
        assert!(
            Instant::now() < end,
            "PowerShell hook never reported cwd {:?}; output: {:?}",
            want,
            win.output()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    local::end(&ep, &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn directory_falls_back_to_the_start_directory_for_cmd() {
    let d = tempfile::tempdir().unwrap();
    let start_dir = d.path().join("cmd_start");
    std::fs::create_dir(&start_dir).unwrap();
    let start_s = start_dir.to_string_lossy().into_owned();
    let mut win = WinWindow::start(d.path(), &["--name", "cmdcwd", "--cwd", &start_s, "--", "cmd.exe"]);
    let st = wait_status_pid(d.path(), win.pid()).await;
    let want = start_dir.canonicalize().unwrap();
    let got = std::path::Path::new(st.cwd.as_deref().expect("cmd cwd missing")).canonicalize().unwrap();
    assert_eq!(got, want);
    let tok = local::token(d.path()).unwrap();
    local::end(&endpoint_of(d.path(), win.pid()), &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn snapshot_survives_and_restores() {
    let d = tempfile::tempdir().unwrap();
    local::ensure_dirs(d.path()).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let boot = saved::boot_time().expect("boot_time works on Windows");
    assert!(boot > 1_000_000_000 && boot <= now);

    // 1. A snapshot whose holder is gone (dead pid, no .port file) -> offered for restore.
    let mut dead_child = std::process::Command::new("cmd.exe").args(["/c", "exit 0"]).spawn().unwrap();
    let dead_pid = dead_child.id();
    dead_child.wait().unwrap();
    let dead_key = "0123456789abcde1";
    saved::write(
        d.path(),
        &saved::Snapshot {
            v: 1,
            key: dead_key.into(),
            name: "gone".into(),
            shell: r"C:\Windows\System32\cmd.exe".into(),
            started: now - 100,
            saved: now - 10,
            pid: Some(dead_pid),
            ..Default::default()
        },
    )
    .unwrap();

    // 2. A snapshot whose holder is alive and answering (in `live`) -> NOT offered.
    let live_key = "0123456789abcde2";
    saved::write(
        d.path(),
        &saved::Snapshot {
            v: 1,
            key: live_key.into(),
            name: "live".into(),
            shell: r"C:\Windows\System32\cmd.exe".into(),
            started: now - 90,
            saved: now - 5,
            pid: Some(std::process::id()),
            ..Default::default()
        },
    )
    .unwrap();

    // 3. A snapshot whose holder is busy (not in `live`, but pid is alive and .port exists since boot) -> NOT offered, NOT pruned.
    let (_busy_listener, _busy_path) = local::listen(d.path(), std::process::id()).await.unwrap();
    let busy_key = "0123456789abcde3";
    saved::write(
        d.path(),
        &saved::Snapshot {
            v: 1,
            key: busy_key.into(),
            name: "busy".into(),
            shell: r"C:\Windows\System32\cmd.exe".into(),
            started: now - 80,
            saved: now,
            pid: Some(std::process::id()),
            ..Default::default()
        },
    )
    .unwrap();

    let live: HashSet<String> = [live_key.to_string()].into();
    let offered = saved::restorable(d.path(), &live, Some(boot), now);
    assert_eq!(offered.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), [dead_key]);
    assert!(saved::read(d.path(), busy_key).is_some(), "busy holder snapshot must not be pruned");
    assert!(saved::read(d.path(), live_key).is_some(), "live holder snapshot must not be pruned");
}
