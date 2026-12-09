#![cfg(windows)]
//! Integration tests for `rapp-term.exe run` in bundled ConPTY + pass-through outer console (Tasks 2 & 3).

#[path = "common/win_pty.rs"]
mod win_pty;

use base64::Engine as _;
use rapp_term::pty::conpty::MISSING_DLL;
use rapp_term::pty::local;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use win_pty::{endpoint_of, ensure_conpty_beside_bin, wait_status_pid, WinViewer, WinWindow, BIN, WAIT};

fn self_helper_args(test_name: &str) -> [String; 5] {
    [
        std::env::current_exe().unwrap().to_string_lossy().into_owned(),
        "--exact".into(),
        test_name.into(),
        "--ignored".into(),
        "--nocapture".into(),
    ]
}

/// Child helper for `osc_7501_and_7502_pass_through`: prints both sequences and waits for input before exiting.
#[test]
#[ignore]
fn helper_osc_7501_7502() {
    let dir = std::env::var("RAPP_TEST_CWD").unwrap_or_else(|_| r"C:\test\中文 dir".into());
    let b64 = base64::engine::general_purpose::STANDARD.encode(dir.as_bytes());
    let mut out = std::io::stdout().lock();
    let seq = format!(
        "\x1b]7501;state=blocked:kind=permission:app=claude-code\x07\x1b]7502;state;cwd={b64}\x07READY_OSC\r\n"
    );
    out.write_all(seq.as_bytes()).unwrap();
    out.flush().unwrap();
    let mut buf = [0u8; 16];
    let _ = std::io::stdin().read(&mut buf);
}

/// Child helper for `invalid_utf8_and_split_characters`: writes invalid UTF-8 bytes then a 4-byte emoji split
/// across two writes 50 ms apart.
#[test]
#[ignore]
fn helper_invalid_and_split_utf8() {
    use windows_sys::Win32::Storage::FileSystem::WriteFile;
    use windows_sys::Win32::System::Console::{GetStdHandle, SetConsoleOutputCP, STD_OUTPUT_HANDLE};

    unsafe { SetConsoleOutputCP(65001) };
    let h = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
    let write_raw = |b: &[u8]| {
        let mut written = 0u32;
        unsafe { WriteFile(h, b.as_ptr(), b.len() as u32, &mut written, std::ptr::null_mut()) };
    };
    write_raw(&[0xff, 0xfe]);
    write_raw(b"A");
    write_raw(&[0xf0, 0x9f]); // first two bytes of 😀 (U+1F600)
    std::thread::sleep(Duration::from_millis(50));
    write_raw(&[0x98, 0x80]); // last two bytes of 😀
    write_raw(b"Z_DONE\r\n");
    let mut buf = [0u8; 16];
    let _ = std::io::stdin().read(&mut buf);
}

/// Child helper for `console_modes_are_restored_on_exit`: runs `rapp-term.exe run` as a child inside the same
/// console and records the console modes & code pages before and after.
#[test]
#[ignore]
fn helper_check_console_modes() {
    use windows_sys::Win32::System::Console::{
        GetConsoleCP, GetConsoleMode, GetConsoleOutputCP, GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };

    let snapshot = || -> (u32, u32, u32, u32) {
        let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let h_out = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let mut in_m = 0u32;
        let mut out_m = 0u32;
        assert_ne!(unsafe { GetConsoleMode(h_in, &mut in_m) }, 0);
        assert_ne!(unsafe { GetConsoleMode(h_out, &mut out_m) }, 0);
        let in_cp = unsafe { GetConsoleCP() };
        let out_cp = unsafe { GetConsoleOutputCP() };
        (in_m, out_m, in_cp, out_cp)
    };

    let dir = std::env::var("RAPP_TEST_DIR").unwrap();
    let result_file = std::env::var("RAPP_TEST_RESULT").unwrap();
    let before = snapshot();
    let status = Command::new(BIN)
        .args(["run", "--dir", &dir, "--", "cmd.exe", "/c", "echo mode_check"])
        .status()
        .unwrap();
    let after = snapshot();
    std::fs::write(
        result_file,
        format!("exit={:?}\nbefore={before:?}\nafter={after:?}\nmatch={}\n", status.code(), before == after),
    )
    .unwrap();
}

/// Child helper for `input_is_vt`: switches its own inner stdin to VT raw mode, reads raw bytes until `\n`,
/// and writes them to `RAPP_TEST_INPUT_LOG`.
#[test]
#[ignore]
fn helper_capture_vt_input() {
    use windows_sys::Win32::Storage::FileSystem::ReadFile;
    use windows_sys::Win32::System::Console::{
        GetStdHandle, SetConsoleCP, SetConsoleMode, ENABLE_VIRTUAL_TERMINAL_INPUT, STD_INPUT_HANDLE,
    };

    let log = std::env::var("RAPP_TEST_INPUT_LOG").unwrap();
    let target_len: usize = std::env::var("RAPP_TEST_TARGET_LEN").unwrap().parse().unwrap();
    let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
    unsafe {
        SetConsoleCP(65001);
        SetConsoleMode(h_in, ENABLE_VIRTUAL_TERMINAL_INPUT);
    }
    print!("VT_READY\r\n");
    std::io::stdout().flush().unwrap();

    let mut got = Vec::with_capacity(target_len);
    let mut chunk = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(8);
    while got.len() < target_len && Instant::now() < deadline {
        let mut n = 0u32;
        let ok = unsafe { ReadFile(h_in, chunk.as_mut_ptr(), chunk.len() as u32, &mut n, std::ptr::null_mut()) };
        if ok == 0 || n == 0 {
            break;
        }
        got.extend_from_slice(&chunk[..n as usize]);
    }
    std::fs::write(log, &got).unwrap();
}

#[tokio::test]
async fn echo_reaches_the_viewer() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--name", "echo", "--", "cmd.exe", "/c", "echo hello & ping -n 2 127.0.0.1 >nul"]);
    let st = wait_status_pid(d.path(), win.pid()).await;
    assert_eq!(st.name, "echo");
    let mut viewer = WinViewer::connect_pid(d.path(), win.pid()).await;
    viewer.open().await;
    viewer.wait_text("hello").await;
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn exit_code_is_the_programs() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--", "cmd.exe", "/c", "exit 7"]);
    assert_eq!(win.wait_exit(), 7);
}

#[tokio::test]
async fn osc_7501_and_7502_pass_through() {
    let d = tempfile::tempdir().unwrap();
    let helper = self_helper_args("helper_osc_7501_7502");
    let want_cwd = r"C:\projects\测试 dir";
    let mut win = WinWindow::start_with_env(
        d.path(),
        &["--name", "osc", "--", &helper[0], &helper[1], &helper[2], &helper[3], &helper[4]],
        &[("RAPP_TEST_CWD", want_cwd)],
    );
    win.wait_output("READY_OSC");
    let tok = local::token(d.path()).unwrap();
    let ep = endpoint_of(d.path(), win.pid());
    let end = Instant::now() + WAIT;
    let st = loop {
        if let Ok(s) = local::status(&ep, &tok).await {
            if s.ps.is_some() && s.cwd.as_deref() == Some(want_cwd) {
                break s;
            }
        }
        assert!(Instant::now() < end, "OSC 7501/7502 never showed in status");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let ps = st.ps.unwrap();
    assert_eq!((ps.state.as_str(), ps.kind.as_deref(), ps.app.as_deref()), ("blocked", Some("permission"), Some("claude-code")));
    assert_eq!(st.cwd.as_deref(), Some(want_cwd));
    win.type_in(b"\r");
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn invalid_utf8_and_split_characters() {
    let d = tempfile::tempdir().unwrap();
    let helper = self_helper_args("helper_invalid_and_split_utf8");
    let mut win = WinWindow::start(
        d.path(),
        &["--name", "utf8", "--", &helper[0], &helper[1], &helper[2], &helper[3], &helper[4]],
    );
    let _ = wait_status_pid(d.path(), win.pid()).await;
    let mut viewer = WinViewer::connect_pid(d.path(), win.pid()).await;
    viewer.open().await;
    viewer.wait_text("Z_DONE").await;
    let screen = viewer.screen_text();
    assert!(screen.contains("A😀Z_DONE"), "viewer grid missed split 4-byte emoji: {screen:?}");
    win.wait_output("Z_DONE");
    let outer = win.output();
    assert!(outer.contains("A😀Z_DONE"), "outer window missed split 4-byte emoji: {outer:?}");
    win.type_in(b"\r");
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn resize_follows() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start_with_size(d.path(), &["--name", "rsz", "--", "cmd.exe"], 100, 30, &[]);
    let st = wait_status_pid(d.path(), win.pid()).await;
    assert_eq!((st.cols, st.rows), (100, 30));
    win.resize(72, 20);
    let tok = local::token(d.path()).unwrap();
    let ep = endpoint_of(d.path(), win.pid());
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        if let Ok(s) = local::status(&ep, &tok).await {
            if (s.cols, s.rows) == (72, 20) {
                break;
            }
        }
        assert!(Instant::now() < end, "resize did not propagate to status within 2 s");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    local::end(&ep, &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn ctrl_c_goes_to_the_program() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--name", "ctrlc", "--", "cmd.exe"]);
    let _ = wait_status_pid(d.path(), win.pid()).await;
    let mut viewer = WinViewer::connect_pid(d.path(), win.pid()).await;
    viewer.open().await;
    win.type_in(b"ping -t 127.0.0.1\r");
    // Wait for ping's actual reply ("TTL="), not the echoed command line ("127.0.0.1").
    viewer.wait_text("TTL=").await;
    // Send Ctrl+C (0x03) as raw VT input into the outer window.
    win.type_in(&[0x03]);
    tokio::time::sleep(Duration::from_millis(300)).await;
    // cmd.exe and `run` must still be alive and responsive after ping stops.
    win.type_in(b"echo AFTER_CTRL_C\r");
    viewer.wait_text("AFTER_CTRL_C").await;
    let tok = local::token(d.path()).unwrap();
    local::end(&endpoint_of(d.path(), win.pid()), &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
}

#[tokio::test]
async fn closing_the_window_gives_129_and_removes_the_port_file() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--name", "closeme", "--", "cmd.exe"]);
    let _ = wait_status_pid(d.path(), win.pid()).await;
    let ep = endpoint_of(d.path(), win.pid());
    assert!(ep.exists());
    win.close();
    assert_eq!(win.wait_exit(), 129);
    assert!(!ep.exists(), ".port file should be removed when window closes");
}

#[tokio::test]
async fn end_request_gives_0() {
    let d = tempfile::tempdir().unwrap();
    let mut win = WinWindow::start(d.path(), &["--name", "endme", "--", "cmd.exe"]);
    let _ = wait_status_pid(d.path(), win.pid()).await;
    let tok = local::token(d.path()).unwrap();
    let ep = endpoint_of(d.path(), win.pid());
    local::end(&ep, &tok, None).await.unwrap();
    assert_eq!(win.wait_exit(), 0);
    assert!(!ep.exists(), ".port file should be removed on end");
}

#[test]
fn missing_conpty_dll_refuses_to_start() {
    let bin_dir = tempfile::tempdir().unwrap();
    let term_dir = tempfile::tempdir().unwrap();
    let lone_exe = bin_dir.path().join("rapp-term.exe");
    std::fs::copy(BIN, &lone_exe).unwrap();
    let out = Command::new(&lone_exe)
        .args(["run", "--dir"])
        .arg(term_dir.path())
        .args(["--", "cmd.exe", "/c", "echo hi"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains(MISSING_DLL), "expected {MISSING_DLL:?}, got {stderr:?}");
}

#[test]
fn console_modes_are_restored_on_exit() {
    let _ = ensure_conpty_beside_bin();
    let d = tempfile::tempdir().unwrap();
    let res_path = d.path().join("modes.txt");
    let helper = self_helper_args("helper_check_console_modes");
    let mut win = WinWindow::spawn_raw(
        &helper[0],
        &helper[1..],
        100,
        30,
        &[
            ("RAPP_TEST_DIR", &d.path().to_string_lossy()),
            ("RAPP_TEST_RESULT", &res_path.to_string_lossy()),
        ],
    );
    assert_eq!(win.wait_exit(), 0);
    let report = std::fs::read_to_string(&res_path).unwrap();
    assert!(report.contains("exit=Some(0)"), "{report}");
    assert!(report.contains("match=true"), "console modes/codepages were not restored:\n{report}");
}

#[tokio::test]
async fn input_is_vt() {
    let d = tempfile::tempdir().unwrap();
    let log = d.path().join("vt_in.bin");
    let helper = self_helper_args("helper_capture_vt_input");
    // 3 bytes for Arrow Up (ESC [ A) + 10,000-byte pasted payload.
    let mut expected = Vec::with_capacity(3 + 10_000);
    expected.extend_from_slice(b"\x1b[A");
    for i in 0..10_000usize {
        expected.push(b'a' + (i % 26) as u8);
    }
    let mut win = WinWindow::start_with_env(
        d.path(),
        &["--name", "vtin", "--", &helper[0], &helper[1], &helper[2], &helper[3], &helper[4]],
        &[
            ("RAPP_TEST_INPUT_LOG", &log.to_string_lossy()),
            ("RAPP_TEST_TARGET_LEN", &expected.len().to_string()),
        ],
    );
    win.wait_output("VT_READY");
    // Send Arrow Up first, then paste the 10,000-character line in chunks.
    win.type_in(b"\x1b[A");
    for chunk in expected[3..].chunks(512) {
        win.type_in(chunk);
    }
    assert_eq!(win.wait_exit(), 0);
    let got = std::fs::read(&log).unwrap();
    assert_eq!(got.len(), expected.len(), "length mismatch: got {} want {}", got.len(), expected.len());
    assert_eq!(got, expected, "VT arrow or 10,000-char paste corrupted/reordered");
}
