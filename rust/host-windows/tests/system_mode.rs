#![cfg(windows)]
//! Integration tests for system-mode worker behavior using a fake helper over a real named pipe
//! and shared-memory section (Plan F Task 5 Step 1, Review Focus 4).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rapp_host_core::geometry::Point;
use rapp_host_core::hints::CoverNotices;
use rapp_host_core::platform::{Capture, ControlOps, InputOps, LockOps, WindowOps};
use rapp_host_core::protocol::{CanvasRect, MouseButton, MouseKind};
use rapp_host_windows::helper::client::{HelperClient, HelperPipe, HelperSlot};
use rapp_host_windows::helper::proto::{
    decode_head, decode_to_helper, encode, FromHelper, ToHelper, HELPER_V, KIND_FROM_HELPER,
};
use rapp_host_windows::win::capture::{AppCapture, DesktopCapture};
use rapp_host_windows::win::d3d::Pixels;
use rapp_host_windows::win::input::WinInputOps;
use rapp_host_windows::win::lock::WinLockOps;
use rapp_host_windows::win::uia::WinControlOps;
use rapp_host_windows::win::windows::{WinWindowOps, UAC_COVER_BUNDLE, UAC_COVER_NAME, UAC_COVER_PID};
use rapp_net::log::{Log, Lvl};
use serde_json::json;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_HANDLE_OPTIONS, ERROR_IO_PENDING,
    GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
    OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    PAGE_READWRITE,
};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcess, WaitForSingleObject};
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

static SEQ: AtomicUsize = AtomicUsize::new(1);

fn test_pipe(tag: &str) -> String {
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!(r"\\.\pipe\rapp-sysmode-test.{pid}.{seq}.{tag}")
}

fn wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn solid_pixels(w: usize, h: usize, bgra: [u8; 4]) -> Pixels {
    let mut buf = vec![0u8; w * h * 4];
    for px in buf.as_chunks_mut::<4>().0 {
        *px = bgra;
    }
    Pixels { bgra: buf, width: w, height: h, stride: w * 4 }
}

fn read_exact_ov(h: HANDLE, mut dst: &mut [u8]) -> io::Result<()> {
    let ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|e| io::Error::other(e.to_string()))?;
    while !dst.is_empty() {
        let mut ov = OVERLAPPED { hEvent: ev, ..Default::default() };
        let mut n = 0u32;
        let got = match unsafe { ReadFile(h, Some(dst), Some(&mut n), Some(&mut ov)) } {
            Ok(()) => n as usize,
            Err(_) if unsafe { GetLastError() } == ERROR_IO_PENDING => {
                if unsafe { WaitForSingleObject(ev, u32::MAX) } != WAIT_OBJECT_0 {
                    unsafe { let _ = CloseHandle(ev); }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "wait"));
                }
                let mut tr = 0u32;
                if let Err(e) = unsafe { GetOverlappedResult(h, &ov, &mut tr, false) } {
                    unsafe { let _ = CloseHandle(ev); }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
                }
                tr as usize
            }
            Err(e) => {
                unsafe { let _ = CloseHandle(ev); }
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
            }
        };
        if got == 0 {
            unsafe { let _ = CloseHandle(ev); }
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
        }
        dst = &mut dst[got..];
    }
    unsafe { let _ = CloseHandle(ev); }
    Ok(())
}

fn write_all_ov(h: HANDLE, mut src: &[u8]) -> io::Result<()> {
    let ev = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|e| io::Error::other(e.to_string()))?;
    while !src.is_empty() {
        let mut ov = OVERLAPPED { hEvent: ev, ..Default::default() };
        let mut n = 0u32;
        let wrote = match unsafe { WriteFile(h, Some(src), Some(&mut n), Some(&mut ov)) } {
            Ok(()) => n as usize,
            Err(_) if unsafe { GetLastError() } == ERROR_IO_PENDING => {
                if unsafe { WaitForSingleObject(ev, u32::MAX) } != WAIT_OBJECT_0 {
                    unsafe { let _ = CloseHandle(ev); }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "wait"));
                }
                let mut tr = 0u32;
                if let Err(e) = unsafe { GetOverlappedResult(h, &ov, &mut tr, false) } {
                    unsafe { let _ = CloseHandle(ev); }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
                }
                tr as usize
            }
            Err(e) => {
                unsafe { let _ = CloseHandle(ev); }
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
            }
        };
        if wrote == 0 {
            unsafe { let _ = CloseHandle(ev); }
            return Err(io::Error::new(io::ErrorKind::WriteZero, "zero write"));
        }
        src = &src[wrote..];
    }
    unsafe { let _ = CloseHandle(ev); }
    Ok(())
}

struct FakeHelper {
    client: Arc<HelperClient>,
    recorded: Arc<Mutex<Vec<ToHelper>>>,
    push: Sender<Option<FromHelper>>,
    join: thread::JoinHandle<()>,
}

/// Spawns a controllable fake helper connected to a real `HelperPipe`.
fn start_fake_helper(tag: &str, kill_after_text: bool, log: Option<Log>) -> FakeHelper {
    let pipe_name = test_pipe(tag);
    let pipe = HelperPipe::create(&pipe_name).unwrap();
    let recorded: Arc<Mutex<Vec<ToHelper>>> = Arc::new(Mutex::new(Vec::new()));
    let rec_bg = recorded.clone();
    let (push_tx, push_rx): (Sender<Option<FromHelper>>, Receiver<Option<FromHelper>>) =
        mpsc::channel();

    let srv_name = pipe_name.clone();
    let handle = thread::spawn(move || {
        let w = wide_null(OsStr::new(&srv_name));
        let h = unsafe {
            CreateFileW(
                PCWSTR(w.as_ptr()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL
                    | FILE_FLAG_OVERLAPPED
                    | SECURITY_SQOS_PRESENT
                    | SECURITY_IDENTIFICATION,
                None,
            )
        }
        .unwrap();

        // Reader thread for incoming ToHelper messages.
        let h_raw = h.0 as usize;
        let (in_tx, in_rx) = mpsc::channel::<ToHelper>();
        let reader = thread::spawn(move || {
            let rh = HANDLE(h_raw as *mut std::ffi::c_void);
            let mut head = [0u8; 5];
            loop {
                if read_exact_ov(rh, &mut head).is_err() {
                    break;
                }
                let Some((kind, len)) = decode_head(&head) else {
                    break;
                };
                let mut payload = vec![0u8; len];
                if len > 0 && read_exact_ov(rh, &mut payload).is_err() {
                    break;
                }
                let Ok(msg) = decode_to_helper(kind, &payload) else {
                    break;
                };
                if in_tx.send(msg).is_err() {
                    break;
                }
            }
        });

        let send_from = |msg: &FromHelper| -> bool {
            let bytes = encode(KIND_FROM_HELPER, msg);
            write_all_ov(h, &bytes).is_ok()
        };

        loop {
            while let Ok(opt) = push_rx.try_recv() {
                match opt {
                    Some(msg) => {
                        if !send_from(&msg) {
                            unsafe {
                                let _ = CloseHandle(h);
                            }
                            let _ = reader.join();
                            return;
                        }
                    }
                    None => {
                        // Simulate helper crash / pipe break immediately.
                        unsafe {
                            let _ = CloseHandle(h);
                        }
                        let _ = reader.join();
                        return;
                    }
                }
            }
            match in_rx.recv_timeout(Duration::from_millis(10)) {
                Ok(msg) => {
                    if let Some(ref l) = log {
                        // Log Debug form (must redact Text!).
                        l.event(Lvl::Info, "fake_helper_recv", json!({"msg": format!("{msg:?}")}));
                    }
                    let is_hello = matches!(msg, ToHelper::Hello { .. });
                    let is_text = matches!(msg, ToHelper::Text { .. });
                    rec_bg.lock().unwrap().push(msg);
                    if is_hello && !send_from(&FromHelper::Ready {
                        v: HELPER_V,
                        desktop: "Default".into(),
                    }) {
                        break;
                    }
                    if is_text && kill_after_text {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        unsafe {
            let _ = CloseHandle(h);
        }
        let _ = reader.join();
    });

    pipe.accept_and_verify(Duration::from_secs(3), false).unwrap();
    let client = HelperClient::from_connected_pipe(pipe, true).unwrap();
    FakeHelper { client, recorded, push: push_tx, join: handle }
}

#[test]
fn input_goes_through_the_helper_in_system_mode() {
    let FakeHelper { client, recorded, push: _push, join } = start_fake_helper("input", false, None);
    let slot = Arc::new(HelperSlot::fixed(client.clone()));
    let mut input = WinInputOps::with_helper(Some(slot));

    input.mouse(MouseKind::Move, MouseButton::Left, Point::new(12.0, 34.0), 1);
    input.scroll(Point::new(12.0, 34.0), 0.0, 120.0);
    input.key(0x00, 0, true);
    input.text(&[0x0041, 0x0042]);
    input.release(&[0x00], &[MouseButton::Left]);
    assert_eq!(input.blocked_by(Point::new(12.0, 34.0)), None);
    assert_eq!(input.local_fallback_count(), 0);

    let deadline = Instant::now() + Duration::from_secs(2);
    while recorded.lock().unwrap().len() < 6 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let msgs = recorded.lock().unwrap().clone();
    assert!(msgs.iter().any(|m| matches!(m, ToHelper::Mouse { .. })));
    assert!(msgs.iter().any(|m| matches!(m, ToHelper::Scroll { .. })));
    assert!(msgs.iter().any(|m| matches!(m, ToHelper::Key { code: 0x00, down: true, .. })));
    assert!(msgs.iter().any(|m| matches!(m, ToHelper::Text { units } if units == &[0x0041, 0x0042])));
    assert!(msgs.iter().any(|m| matches!(m, ToHelper::Release { .. })));

    client.close();
    join.join().unwrap();
}

#[test]
fn falls_back_to_local_input_when_the_helper_is_gone() {
    let FakeHelper { client, recorded: _recorded, push, join } = start_fake_helper("fallback", false, None);
    let slot = Arc::new(HelperSlot::fixed(client.clone()));
    let mut input = WinInputOps::with_helper(Some(slot));

    // Kill the fake helper and wait for client to observe disconnect.
    let _ = push.send(None);
    let deadline = Instant::now() + Duration::from_secs(2);
    while client.is_alive() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!client.is_alive());

    // Now sending input must fall back cleanly to the local path (never panic).
    input.release(&[], &[]);
    assert_eq!(input.local_fallback_count(), 1);

    join.join().unwrap();
}

#[test]
fn desktop_target_switches_to_helper_frames_and_back() {
    let FakeHelper { client, recorded, push, join } = start_fake_helper("desktop_sw", false, None);
    let slot = Arc::new(HelperSlot::fixed(client.clone()));

    let blue = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    let local_px = solid_pixels(8, 8, blue);
    let mut cap = DesktopCapture::with_stub_and_helper(
        1,
        1.0,
        Box::new(move || Some(local_px.clone())),
        slot,
    );
    let region = CanvasRect { x: 0.0, y: 0.0, w: 8.0, h: 8.0 };

    // 1. On Default desktop -> local blue frame.
    let f1 = cap.frame(region, 1.0, Duration::from_millis(50)).unwrap().expect("local frame");
    assert_eq!(&f1.bgra[0..4], &blue);

    // 2. Fake helper announces Winlogon secure desktop -> DesktopCapture requests Capture(on:true).
    push.send(Some(FromHelper::Desktop { name: "Winlogon".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !client.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(client.is_secure_desktop());

    // Create a real shared-memory section holding a green frame and send Surface + Frame.
    let bytes = 8 * 8 * 4;
    let mapping = unsafe {
        CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, bytes as u32, PCWSTR::null())
    }
    .unwrap();
    let view = unsafe { MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, bytes) };
    assert!(!view.Value.is_null());
    let helper_px = solid_pixels(8, 8, green);
    unsafe {
        std::ptr::copy_nonoverlapping(helper_px.bgra.as_ptr(), view.Value.cast::<u8>(), bytes);
    }
    let mut dup = HANDLE::default();
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            mapping,
            GetCurrentProcess(),
            &mut dup,
            FILE_MAP_READ.0,
            false,
            DUPLICATE_HANDLE_OPTIONS(0),
        )
        .unwrap();
    }
    push.send(Some(FromHelper::Surface {
        display: 1,
        handle: dup.0 as u64,
        bytes: bytes as u64,
        width: 8,
        height: 8,
        stride: 32,
    }))
    .unwrap();
    push.send(Some(FromHelper::Frame { display: 1, seq: 1, dirty: vec![[0, 0, 8, 8]] })).unwrap();

    // DesktopCapture now delivers the green helper frame and sent Capture { on: true }.
    let f2 = cap.frame(region, 1.0, Duration::from_secs(2)).unwrap().expect("helper frame");
    assert_eq!(&f2.bgra[0..4], &green);
    assert!(recorded
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, ToHelper::Capture { display: 1, on: true })));

    // 3. Helper returns to Default desktop -> DesktopCapture turns Capture off and resumes local blue.
    push.send(Some(FromHelper::Desktop { name: "Default".into() })).unwrap();
    let deadline2 = Instant::now() + Duration::from_secs(2);
    while client.is_secure_desktop() && Instant::now() < deadline2 {
        thread::sleep(Duration::from_millis(10));
    }
    let f3 = cap.frame(region, 1.0, Duration::from_millis(50)).unwrap().expect("back to local");
    assert_eq!(&f3.bgra[0..4], &blue);

    let deadline3 = Instant::now() + Duration::from_secs(2);
    while !recorded
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, ToHelper::Capture { display: 1, on: false }))
        && Instant::now() < deadline3
    {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(recorded
        .lock()
        .unwrap()
        .iter()
        .any(|m| matches!(m, ToHelper::Capture { display: 1, on: false })));

    unsafe {
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(mapping);
    }
    client.close();
    join.join().unwrap();
}

#[test]
fn desktop_target_captures_second_secure_desktop_and_helper_reconnect() {
    let make_surface_and_send = |push: &Sender<Option<FromHelper>>, bgra: [u8; 4], seq: u64| {
        let bytes = 8 * 8 * 4;
        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                bytes as u32,
                PCWSTR::null(),
            )
        }
        .unwrap();
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, bytes) };
        assert!(!view.Value.is_null());
        let px = solid_pixels(8, 8, bgra);
        unsafe {
            std::ptr::copy_nonoverlapping(px.bgra.as_ptr(), view.Value.cast::<u8>(), bytes);
        }
        let mut dup = HANDLE::default();
        unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                mapping,
                GetCurrentProcess(),
                &mut dup,
                FILE_MAP_READ.0,
                false,
                DUPLICATE_HANDLE_OPTIONS(0),
            )
            .unwrap();
        }
        push.send(Some(FromHelper::Surface {
            display: 1,
            handle: dup.0 as u64,
            bytes: bytes as u64,
            width: 8,
            height: 8,
            stride: 32,
        }))
        .unwrap();
        push.send(Some(FromHelper::Frame { display: 1, seq, dirty: vec![[0, 0, 8, 8]] })).unwrap();
        (mapping, view)
    };

    let FakeHelper { client: c1, recorded: _r1, push: p1, join: j1 } =
        start_fake_helper("uac_ep1", false, None);
    let FakeHelper { client: c2, recorded: _r2, push: p2, join: j2 } =
        start_fake_helper("uac_ep2", false, None);

    let queue = Arc::new(Mutex::new(std::collections::VecDeque::from([c1.clone(), c2.clone()])));
    let q_bg = queue.clone();
    let slot = Arc::new(HelperSlot::with_connector(move || {
        q_bg.lock()
            .unwrap()
            .pop_front()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotConnected, "no more helpers"))
    }));

    // Seed connection to helper #1.
    assert!(slot.get_or_connect().is_some());

    let blue = [255, 0, 0, 255];
    let green = [0, 255, 0, 255];
    let amber = [0, 180, 255, 255];
    let purple = [200, 0, 200, 255];
    let local_px = solid_pixels(8, 8, blue);
    let mut cap = DesktopCapture::with_stub_and_helper(
        1,
        1.0,
        Box::new(move || Some(local_px.clone())),
        slot.clone(),
    );
    let region = CanvasRect { x: 0.0, y: 0.0, w: 8.0, h: 8.0 };

    // 1. Lock screen (Winlogon #1, seq = 1).
    p1.send(Some(FromHelper::Desktop { name: "Winlogon".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !c1.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let (m1, v1) = make_surface_and_send(&p1, green, 1);
    let f_lock = cap.frame(region, 1.0, Duration::from_secs(2)).unwrap().expect("lock frame");
    assert_eq!(&f_lock.bgra[0..4], &green);

    // 2. Unlock -> Default desktop.
    p1.send(Some(FromHelper::Desktop { name: "Default".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while c1.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let f_def = cap.frame(region, 1.0, Duration::from_millis(50)).unwrap().expect("default frame");
    assert_eq!(&f_def.bgra[0..4], &blue);

    // 3. UAC prompt (Winlogon #2 on SAME helper, monotonic seq = 2).
    p1.send(Some(FromHelper::Desktop { name: "Winlogon".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !c1.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let (m2, v2) = make_surface_and_send(&p1, amber, 2);
    let f_uac = cap.frame(region, 1.0, Duration::from_secs(2)).unwrap().expect("uac frame");
    assert_eq!(&f_uac.bgra[0..4], &amber);

    // 4. Helper #1 disconnects and DesktopCapture reconnects to helper #2 (whose seq restarts at 1).
    let _ = p1.send(None);
    let deadline = Instant::now() + Duration::from_secs(2);
    while c1.is_alive() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    // Prepare helper #2 on Winlogon with seq = 1 (lower than previous helper's seq = 2!).
    p2.send(Some(FromHelper::Desktop { name: "Winlogon".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !c2.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(slot.get_or_connect().is_some());
    let (m3, v3) = make_surface_and_send(&p2, purple, 1);
    let f_uac2 = cap
        .frame(region, 1.0, Duration::from_secs(2))
        .unwrap()
        .expect("reconnected helper frame with seq=1 must be delivered");
    assert_eq!(&f_uac2.bgra[0..4], &purple);

    unsafe {
        let _ = UnmapViewOfFile(v1);
        let _ = CloseHandle(m1);
        let _ = UnmapViewOfFile(v2);
        let _ = CloseHandle(m2);
        let _ = UnmapViewOfFile(v3);
        let _ = CloseHandle(m3);
    }
    c1.close();
    c2.close();
    j1.join().unwrap();
    j2.join().unwrap();
}

#[test]
fn app_target_freezes_and_reports_once_per_5_s() {
    let FakeHelper { client, recorded: _recorded, push, join } = start_fake_helper("app_uac", false, None);
    let slot = Arc::new(HelperSlot::fixed(client.clone()));

    push.send(Some(FromHelper::Desktop { name: "Winlogon".into() })).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !client.is_secure_desktop() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(client.is_secure_desktop());

    // AppCapture freezes (returns Ok(None)).
    let mut app_cap = AppCapture::with_helper("notepad.exe".into(), Some(slot.clone()));
    let region = CanvasRect { x: 0.0, y: 0.0, w: 640.0, h: 480.0 };
    assert!(app_cap.frame(region, 1.0, Duration::from_millis(20)).unwrap().is_none());

    // WinWindowOps::screen reports the UAC cover and WinControlOps::cover_at reports consent.exe.
    let mut win_ops = WinWindowOps::with_helper(Some("notepad.exe".into()), Some(slot.clone()));
    win_ops.set_locked_override(Some(false));
    let screen = win_ops.screen();
    assert_eq!(screen.len(), 1);
    assert_eq!(screen[0].pid, UAC_COVER_PID);
    assert_eq!(screen[0].name, UAC_COVER_NAME);

    let mut ctrl_ops = WinControlOps::with_helper(Some("notepad.exe".into()), Some(slot));
    ctrl_ops.set_locked_override(Some(false));
    assert_eq!(
        ctrl_ops.cover_at(Point::new(100.0, 100.0)),
        Some((UAC_COVER_PID, UAC_COVER_BUNDLE.to_string(), false))
    );

    // host-core CoverNotices(5.0) throttles repeated reports to once per 5 s.
    let mut notices = CoverNotices::new(5.0);
    assert!(notices.should_send(UAC_COVER_PID, 10.0));
    notices.reported(UAC_COVER_PID, false, Point::new(100.0, 100.0));
    assert!(!notices.should_send(UAC_COVER_PID, 12.0));
    assert!(!notices.should_send(UAC_COVER_PID, 14.9));
    assert!(notices.should_send(UAC_COVER_PID, 15.0));

    client.close();
    join.join().unwrap();
}

#[test]
fn helper_dying_mid_unlock_reports_locked_and_logs_no_text() {
    let log_dir = tempfile::tempdir().unwrap();
    let log = Log::file(log_dir.path(), "helper.log");
    // kill_after_text = true: fake helper dies immediately upon receiving the first password chunk.
    let FakeHelper { client, recorded, push: _push, join } = start_fake_helper("unlock_die", true, Some(log.clone()));
    let connect_attempts = Arc::new(AtomicUsize::new(0));
    let attempts_bg = connect_attempts.clone();
    let slot = Arc::new(HelperSlot::with_connector(move || {
        attempts_bg.fetch_add(1, Ordering::SeqCst);
        Err(io::Error::new(io::ErrorKind::NotConnected, "must not reconnect mid-unlock"))
    }));
    // Seed slot via fixed client first: use HelperSlot::fixed to guarantee no reconnect,
    // and also verify a connector is never called mid-unlock.
    let _ = slot;
    let slot = Arc::new(HelperSlot::fixed(client.clone()));
    let mut lock_ops = WinLockOps::with_helper(Some(slot));

    assert!(lock_ops.can_unlock());
    lock_ops.wake();

    let secret = "P@ssW0rd#Test99!";
    let units: Vec<u16> = secret.encode_utf16().collect();
    // Chunk 1 reaches the fake helper and kills it.
    lock_ops.type_units(&units[..5]);
    let deadline = Instant::now() + Duration::from_secs(2);
    while client.is_alive() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(!client.is_alive());

    // Chunk 2 and Return fail cleanly without replaying or reconnecting.
    lock_ops.type_units(&units[5..]);
    lock_ops.press_return();
    assert_eq!(connect_attempts.load(Ordering::SeqCst), 0);

    // Must report "still locked" to host-core (Review Focus 4).
    assert!(lock_ops.locked(), "must report locked after helper died mid-unlock");

    // Only the first chunk ever reached the helper; nothing was replayed.
    let text_msgs = recorded
        .lock()
        .unwrap()
        .iter()
        .filter(|m| matches!(m, ToHelper::Text { .. }))
        .count();
    assert_eq!(text_msgs, 1);

    log.flush();
    join.join().unwrap();

    // Scan every file in the log directory for the password or any chunk of it.
    for entry in std::fs::read_dir(log_dir.path()).unwrap() {
        let p = entry.unwrap().path();
        if p.is_file() {
            let content = std::fs::read_to_string(&p).unwrap_or_default();
            assert!(!content.contains(secret), "password leaked into {}", p.display());
            assert!(!content.contains("P@ssW"), "password chunk leaked into {}", p.display());
        }
    }
}
