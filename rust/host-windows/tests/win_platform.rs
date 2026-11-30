#![cfg(windows)]

use std::process::Command;

use rapp_host_core::clipboard::ClipSource;
use rapp_host_core::clock::SystemClock;
use rapp_host_core::focus::{PanelMiss, Query};
use rapp_host_core::geometry::{Point, Rect};
use rapp_host_core::platform::{
    ClipboardOps, ControlOps, LockOps, Platform, RawWindow,
};
use rapp_host_core::protocol::WindowKind;
use rapp_host_core::query::QueryDeadline;
use rapp_host_core::state::detectors::TextReader;
use rapp_host_core::transfers::ReceivedItem;
use rapp_host_windows::win::clipboard::WinClipboardOps;
use rapp_host_windows::win::lock::WinLockOps;
use rapp_host_windows::win::ocr::WinOcrReader;
use rapp_host_windows::win::platform::WindowsPlatform;
use rapp_host_windows::win::uia::WinControlOps;

#[test]
fn displays_has_a_primary_with_nonzero_id() {
    let p = WindowsPlatform::new();
    let displays = p.displays();
    if displays.is_empty() {
        eprintln!("skipping: no display attached on this machine");
        return;
    }
    assert!(displays[0].main, "primary display must come first");
    for d in &displays {
        assert_ne!(d.id, 0);
        assert!(d.frame.w() > 0.0 && d.frame.h() > 0.0);
    }
}

#[test]
fn permissions_report_windows_contract() {
    let p = WindowsPlatform::new();
    let perms = p.permissions();
    assert_eq!(perms.platform, "windows");
    assert!(perms.accessibility);
    assert!(perms.applications);
    if !p.displays().is_empty() && perms.error.is_none() {
        assert!(perms.screen_recording);
    }
}

#[test]
fn cli_version_check_and_list_apps_json() {
    let bin = env!("CARGO_BIN_EXE_rapp-host-windows");

    // version --json
    let out = Command::new(bin).args(["version", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().expect("version line");
    assert!(first.contains("\"platform\":\"windows\""), "got: {first}");
    assert!(first.contains("\"protocol\":16"), "got: {first}");

    // check --json
    let out = Command::new(bin).args(["check", "--json"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().expect("check line");
    assert!(first.contains("\"platform\":\"windows\""), "got: {first}");
    assert!(first.contains("\"accessibility\":true"), "got: {first}");
    assert!(first.contains("\"applications\":true"), "got: {first}");

    // list-apps --json
    let out = Command::new(bin).args(["list-apps", "--json"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().expect("list-apps line");
    assert!(first.contains("\"apps\":["), "got: {first}");
    assert!(first.contains("\"permissions\":{"), "got: {first}");
    if !WindowsPlatform::new().displays().is_empty() {
        assert!(first.contains("\"app\":\"desktop:\""), "expected desktop entry: {first}");
        assert!(first.contains("\"displays\":["), "expected displays array: {first}");
    }
}

#[test]
fn lock_state_and_stay_awake() {
    let mut lock = WinLockOps::new();
    assert!(!lock.can_unlock(), "user mode must not claim unlock support");
    assert!(lock.stay_awake(true).is_none());
    assert!(lock.stay_awake(false).is_none());
}

#[test]
fn cli_stay_awake_holds_until_stdin_eof() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let bin = env!("CARGO_BIN_EXE_rapp-host-windows");

    // Extra argument still returns usage error (exit 2) through host-core CLI parser.
    let bad = Command::new(bin).args(["stay-awake", "extra"]).output().unwrap();
    assert_eq!(bad.status.code(), Some(2));

    let mut child = Command::new(bin)
        .args(["stay-awake", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let stdin = child.stdin.take().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line.trim(), r#"{"ok":true}"#);

    // Still running while stdin stays open.
    std::thread::sleep(Duration::from_millis(80));
    assert!(child.try_wait().unwrap().is_none(), "stay-awake exited before stdin closed");

    // Closing stdin releases the hold and exits 0 promptly.
    drop(stdin);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(0));
            break;
        }
        assert!(Instant::now() < deadline, "stay-awake did not exit after stdin EOF");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn uia_expired_deadline_returns_blocked_and_never_close_respected() {
    let mut uia = WinControlOps::new(None);
    let clock = SystemClock;
    let raw = RawWindow {
        id: 1,
        rect: Rect::new(0.0, 0.0, 800.0, 600.0),
        title: "test".to_string(),
        kind: WindowKind::Normal,
        resizable: true,
        close_button: true,
        title_bar: 30.0,
        owner: 0,
        minimized: false,
        foreground: false,
        appeared: 0.0,
    };
    let expired = QueryDeadline::new(0.0, 0.0);
    assert_eq!(
        uia.focus_chain(&Query::Keyboard, &raw, expired, &clock),
        Err(PanelMiss::Blocked)
    );
    assert!(!uia.close_cover(0, Point::new(0.0, 0.0)));
    assert!(!uia.close_cover(rapp_host_windows::win::windows::UAC_COVER_PID, Point::new(0.0, 0.0)));
}

#[test]
fn ocr_reader_availability_is_consistent() {
    if let Some(reader) = WinOcrReader::try_new() {
        assert!(reader.ready());
    } else {
        eprintln!("note: zh-Hans or en-US OCR language pack not installed; Parts.text is None");
    }
}

#[test]
fn clipboard_round_trip_and_snapshot_restore() {
    let mut clip = WinClipboardOps::new();
    let saved = clip.snapshot();

    struct Guard {
        saved: Option<rapp_host_core::platform::ClipSnapshot>,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(s) = self.saved.take() {
                let _ = WinClipboardOps::new().restore(s);
            }
        }
    }
    let _guard = Guard { saved };

    // Text round trip with CRLF, Chinese, emoji
    let sample = "Hello 你好 🚀\r\nLine 2";
    let seq = match clip.write(&ReceivedItem::Text(sample.to_string())) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("skipping clipboard test (clipboard busy: {e})");
            return;
        }
    };
    assert_eq!(clip.change_count(), seq);
    let read = clip.read().expect("read text");
    assert!(!read.concealed);
    assert_eq!(read.source, ClipSource::Text);
    assert_eq!(read.text.as_deref(), Some(sample));

    // HTML round trip
    let frag = "<b>你好 🚀</b>";
    let _ = clip
        .write(&ReceivedItem::Data {
            uti: "public.html".to_string(),
            bytes: frag.as_bytes().to_vec(),
        })
        .expect("write html");
    let read_html = clip.read().expect("read html");
    assert_eq!(read_html.source, ClipSource::Data { uti: "public.html".to_string() });
    assert_eq!(read_html.data.as_deref(), Some(frag.as_bytes()));
}

#[test]
fn desktop_capture_opens_and_polls_cleanly_even_when_locked() {
    let mons = rapp_host_windows::win::displays::enumerate_monitors();
    if mons.is_empty() {
        return;
    }
    let mon = &mons[0];
    let mut cap = rapp_host_windows::win::capture::DesktopCapture::open_with_helper(mon.id, None)
        .expect("DesktopCapture must open without E_ACCESSDENIED even on a locked screen");
    let region = rapp_host_core::protocol::CanvasRect {
        x: 0.0,
        y: 0.0,
        w: (mon.frame.w() as f32).max(1.0),
        h: (mon.frame.h() as f32).max(1.0),
    };
    let res = rapp_host_core::platform::Capture::frame(
        &mut cap,
        region,
        1.0,
        std::time::Duration::from_millis(50),
    );
    assert!(res.is_ok(), "frame() on locked/unlocked desktop should not error: {res:?}");
}
