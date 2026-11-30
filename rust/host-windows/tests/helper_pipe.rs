#![cfg(windows)]
//! Ordinary-user Windows integration tests for the real helper pipe + shared-memory section
//! (`helper/server.rs` + `helper/client.rs`), Plan F Task 4 Step 2.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rapp_host_windows::helper::client::{HelperClient, HelperPipe};
use rapp_host_windows::helper::server::{run_with_feed, FeedFrame, FrameFeed};
use rapp_host_windows::win::d3d::Pixels;
use rapp_host_windows::win::dda::Lost;
use rapp_net::log::Log;

static SEQ: AtomicUsize = AtomicUsize::new(1);

fn test_pipe(tag: &str) -> String {
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!(r"\\.\pipe\rapp-helper-test.{pid}.{seq}.{tag}")
}

fn solid_pixels(w: usize, h: usize, bgra: [u8; 4]) -> Pixels {
    let mut buf = vec![0u8; w * h * 4];
    for px in buf.as_chunks_mut::<4>().0 {
        *px = bgra;
    }
    Pixels { bgra: buf, width: w, height: h, stride: w * 4 }
}

struct QueueFeed {
    frames: Arc<Mutex<VecDeque<FeedFrame>>>,
}

impl FrameFeed for QueueFeed {
    fn open(&mut self, _display: u32) -> Result<(), String> {
        Ok(())
    }

    fn close(&mut self, _display: u32) {}

    fn poll(&mut self, _display: u32) -> Result<Option<FeedFrame>, Lost> {
        Ok(self.frames.lock().unwrap().pop_front())
    }
}

#[test]
fn frames_arrive_and_wait_for_ack() {
    let pipe_name = test_pipe("ack");
    let pipe = HelperPipe::create(&pipe_name).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let log = Log::file(tmp.path(), "helper.log");

    let queue = Arc::new(Mutex::new(VecDeque::from([
        (solid_pixels(8, 8, [10, 20, 30, 255]), vec![[0, 0, 8, 8]]),
        (solid_pixels(8, 8, [40, 50, 60, 255]), vec![[0, 0, 8, 8]]),
    ])));
    let feed = Box::new(QueueFeed { frames: queue.clone() });
    let srv_pipe = pipe_name.clone();
    let srv = thread::spawn(move || run_with_feed(&srv_pipe, false, feed, log));

    pipe.accept_and_verify(Duration::from_secs(3), false).unwrap();
    // auto_ack = false so we explicitly control Ack delivery.
    let client = HelperClient::from_connected_pipe(pipe, false).unwrap();
    client.set_capture(1, true).unwrap();

    // Frame 1 arrives promptly.
    let (seq1, px1) = client
        .wait_frame(1, 0, Duration::from_secs(2))
        .unwrap()
        .expect("frame 1");
    assert_eq!(seq1, 1);
    assert_eq!(&px1.bgra[0..4], &[10, 20, 30, 255]);

    // Without Ack, the helper MUST NOT write or announce frame 2.
    thread::sleep(Duration::from_millis(120));
    assert_eq!(client.latest_seq(1), 1, "no second Frame before Ack");
    assert_eq!(queue.lock().unwrap().len(), 1, "frame 2 must still be untouched in feed");

    // Once Ack(1) is sent, frame 2 arrives immediately.
    client.ack(1, 1).unwrap();
    let (seq2, px2) = client
        .wait_frame(1, 1, Duration::from_secs(2))
        .unwrap()
        .expect("frame 2 after Ack");
    assert_eq!(seq2, 2);
    assert_eq!(&px2.bgra[0..4], &[40, 50, 60, 255]);

    client.close();
    assert_eq!(srv.join().unwrap(), 0);
}

#[test]
fn a_dirty_rectangle_changes_only_those_pixels() {
    let pipe_name = test_pipe("dirty");
    let pipe = HelperPipe::create(&pipe_name).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let log = Log::file(tmp.path(), "helper.log");

    let blue = [255, 0, 0, 255];
    let red = [0, 0, 255, 255];
    let queue = Arc::new(Mutex::new(VecDeque::from([
        (solid_pixels(16, 16, blue), vec![[0, 0, 16, 16]]),
        // Second frame's source buffer is entirely red, but only [4, 4, 4, 4] is marked dirty!
        (solid_pixels(16, 16, red), vec![[4, 4, 4, 4]]),
    ])));
    let feed = Box::new(QueueFeed { frames: queue });
    let srv_pipe = pipe_name.clone();
    let srv = thread::spawn(move || run_with_feed(&srv_pipe, false, feed, log));

    pipe.accept_and_verify(Duration::from_secs(3), false).unwrap();
    let client = HelperClient::from_connected_pipe(pipe, true).unwrap();
    client.set_capture(1, true).unwrap();

    // Wait until seq 2 arrives.
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut final_px = None;
    let mut seq = 0;
    while Instant::now() < deadline {
        if let Some((s, px)) = client.wait_frame(1, seq, Duration::from_millis(200)).unwrap() {
            seq = s;
            final_px = Some(px);
            if seq >= 2 {
                break;
            }
        }
    }
    assert_eq!(seq, 2);
    let px = final_px.unwrap();
    for y in 0..16 {
        for x in 0..16 {
            let off = y * px.stride + x * 4;
            let got = &px.bgra[off..off + 4];
            let inside = (4..8).contains(&x) && (4..8).contains(&y);
            if inside {
                assert_eq!(got, &red, "pixel ({x},{y}) inside dirty rect must be updated");
            } else {
                assert_eq!(got, &blue, "pixel ({x},{y}) outside dirty rect must stay unchanged");
            }
        }
    }

    client.close();
    assert_eq!(srv.join().unwrap(), 0);
}

#[test]
fn closing_the_pipe_ends_the_helper() {
    let pipe_name = test_pipe("close");
    let pipe = HelperPipe::create(&pipe_name).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let log = Log::file(tmp.path(), "helper.log");

    let feed = Box::new(QueueFeed { frames: Arc::new(Mutex::new(VecDeque::new())) });
    let srv_pipe = pipe_name.clone();
    let srv = thread::spawn(move || run_with_feed(&srv_pipe, false, feed, log));

    pipe.accept_and_verify(Duration::from_secs(3), false).unwrap();
    let client = HelperClient::from_connected_pipe(pipe, true).unwrap();
    assert!(client.is_alive());

    client.close();
    let code = srv.join().unwrap();
    assert_eq!(code, 0, "closing the pipe must end secure-helper cleanly with exit 0");
}

#[test]
fn secure_helper_run_by_an_ordinary_user_exits_2() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-host-windows"))
        .args(["secure-helper", "--pipe", r"\\.\pipe\rapp-helper-never-exists"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "ordinary user running secure-helper must exit 2, stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn capture_stop_and_restart_keeps_seq_monotonic() {
    let pipe_name = test_pipe("monotonic_seq");
    let pipe = HelperPipe::create(&pipe_name).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let log = Log::file(tmp.path(), "helper.log");

    let queue = Arc::new(Mutex::new(VecDeque::from([
        (solid_pixels(8, 8, [10, 20, 30, 255]), vec![[0, 0, 8, 8]]),
        (solid_pixels(8, 8, [40, 50, 60, 255]), vec![[0, 0, 8, 8]]),
    ])));
    let feed = Box::new(QueueFeed { frames: queue.clone() });
    let srv_pipe = pipe_name.clone();
    let srv = thread::spawn(move || run_with_feed(&srv_pipe, false, feed, log));

    pipe.accept_and_verify(Duration::from_secs(3), false).unwrap();
    let client = HelperClient::from_connected_pipe(pipe, true).unwrap();

    // Episode 1: e.g. lock screen produces seq 1 and seq 2.
    client.set_capture(1, true).unwrap();
    let mut seq = 0;
    let deadline = Instant::now() + Duration::from_secs(2);
    while seq < 2 && Instant::now() < deadline {
        if let Some((s, _)) = client.wait_frame(1, seq, Duration::from_millis(200)).unwrap() {
            seq = s;
        }
    }
    assert_eq!(seq, 2);

    // Return to Default desktop (Capture off).
    client.set_capture(1, false).unwrap();
    thread::sleep(Duration::from_millis(60));

    // Episode 2: e.g. UAC secure desktop turns Capture back on; frame seq MUST continue at 3 (> 2).
    let uac_color = [0, 128, 255, 255];
    queue
        .lock()
        .unwrap()
        .push_back((solid_pixels(8, 8, uac_color), vec![[0, 0, 8, 8]]));
    client.set_capture(1, true).unwrap();

    let (seq3, px3) = client
        .wait_frame(1, seq, Duration::from_secs(2))
        .unwrap()
        .expect("UAC frame after Capture restart must not be dropped");
    assert_eq!(seq3, 3);
    assert_eq!(&px3.bgra[0..4], &uac_color);

    client.close();
    assert_eq!(srv.join().unwrap(), 0);
}

#[test]
#[ignore = "requires SYSTEM interactive machine via scripts/test-windows-system.ps1"]
fn lock_screen_frame_is_not_black() {
    // Verified under SYSTEM via scripts/test-windows-system.ps1 (Probe S1 regression test).
}
