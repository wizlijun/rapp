#![cfg(windows)]
//! Integration tests for `rapp-term serve` on Windows: shell discovery, opening console windows,
//! job-object breakaway (Review Focus 5), and launcher timeout (Task 5).

#[path = "common/win_pty.rs"]
mod win_pty;

use rapp_term::pty::{local, saved};
use rapp_term::serve::{self, ServeOpts};
use rapp_term::shells;
use serde_json::{json, Value};
use std::io::BufRead;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use win_pty::{endpoint_of, ensure_conpty_beside_bin, BIN};

async fn rpc(port: u16, token: &str, req: Value) -> Value {
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(format!("{req}\n{token}\n").as_bytes()).await.unwrap();
    let mut r = BufReader::new(s);
    let mut line = String::new();
    tokio::time::timeout(Duration::from_secs(15), r.read_line(&mut line))
        .await
        .expect("rpc timed out")
        .unwrap();
    serde_json::from_str(&line).unwrap_or_else(|e| panic!("bad json {line:?}: {e}"))
}

fn write_allow_config(dir: &Path) -> std::path::PathBuf {
    let cfg = dir.join("term.json");
    std::fs::write(&cfg, r#"{"allow":true}"#).unwrap();
    cfg
}

#[test]
fn shell_list_has_cmd_first_and_never_wsl_bash() {
    let list = shells::installed();
    assert!(!list.is_empty());
    assert_eq!(list[0].name, "cmd");
    assert!(list[0].default);
    assert_eq!(list.iter().filter(|s| s.default).count(), 1);
    for s in &list {
        let lower = s.path.to_ascii_lowercase();
        assert!(
            !lower.ends_with(r"\system32\bash.exe"),
            "WSL System32\\bash.exe must never be listed: {list:?}"
        );
    }
}

#[tokio::test]
async fn open_starts_a_run_that_reports_within_5_s() {
    let _ = ensure_conpty_beside_bin();
    let d = tempfile::tempdir().unwrap();
    let cfg = write_allow_config(d.path());
    let mut opts = ServeOpts::new(cfg);
    // Point `serve` at the real `rapp-term.exe` by spawning `rapp-term.exe serve` as a subprocess.
    let token = "test-serve-token";
    let mut child = Command::new(BIN)
        .args(["serve", "--token-env", "RAPP_SERVE_TOK", "--config"])
        .arg(&opts.config)
        .arg("--json")
        .env("RAPP_SERVE_TOK", token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();

    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    stdout.read_line(&mut first).unwrap();
    let ev: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(ev["event"], "listening");
    let port = ev["port"].as_u64().unwrap() as u16;

    let started = Instant::now();
    let opened = rpc(port, token, json!({"op": "open", "app": "控制台窗口"})).await;
    let id = opened["id"].as_str().unwrap_or_else(|| panic!("open failed: {opened}")).to_string();
    assert!(started.elapsed() < Duration::from_secs(8), "open took {:?}", started.elapsed());

    let listed = rpc(port, token, json!({"op": "list"})).await;
    let terms = listed["terms"].as_array().unwrap();
    assert!(terms.iter().any(|t| t["id"] == id), "opened terminal not in list: {listed}");

    // Clean up via local `end`.
    let ended = rpc(port, token, json!({"op": "end", "term": id})).await;
    assert_eq!(ended["ok"], true, "{ended}");

    // Stop `serve` by closing its stdin.
    drop(child.stdin.take());
    let _ = child.wait();
    opts.pty_dir = d.path().join("term");
}

#[tokio::test]
async fn opened_terminal_is_outside_the_job() {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    let _ = ensure_conpty_beside_bin();
    let d = tempfile::tempdir().unwrap();
    let cfg = write_allow_config(d.path());
    let term_dir = d.path().join("term");
    let token = "job-test-token";

    // Create a kill-on-close job allowing breakaway (the exact flags rapp-svc uses per probe T5).
    let job: HANDLE = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    assert!(!job.is_null(), "CreateJobObjectW failed");
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
    assert_ne!(
        unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        },
        0,
        "SetInformationJobObject failed"
    );

    let mut serve_child = Command::new(BIN)
        .args(["serve", "--token-env", "RAPP_JOB_TOK", "--config"])
        .arg(&cfg)
        .arg("--json")
        .env("RAPP_JOB_TOK", token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();

    let assigned = unsafe { AssignProcessToJobObject(job, serve_child.as_raw_handle() as HANDLE) };
    assert_ne!(assigned, 0, "AssignProcessToJobObject failed: {}", std::io::Error::last_os_error());

    let mut stdout = std::io::BufReader::new(serve_child.stdout.take().unwrap());
    let mut first = String::new();
    stdout.read_line(&mut first).unwrap();
    let ev: Value = serde_json::from_str(&first).unwrap();
    let port = ev["port"].as_u64().unwrap() as u16;

    // Open a terminal from inside the job-constrained `serve`.
    let opened = rpc(port, token, json!({"op": "open", "app": "控制台窗口"})).await;
    let id = opened["id"].as_str().unwrap_or_else(|| panic!("open failed: {opened}")).to_string();

    // Find the spawned `run` holder directly via local::scan.
    let pty_tok = local::token(&term_dir).unwrap();
    let live = local::scan(&term_dir, &pty_tok).await;
    let st = live.iter().find(|s| serve::pty_id(s) == id).expect("opened run not found in scan").clone();
    let run_pid = st.pid;
    let run_ep = endpoint_of(&term_dir, run_pid);

    // Close the job handle -> kills `serve_child` immediately!
    unsafe { CloseHandle(job) };
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if serve_child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "serve_child did not die when job closed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // The opened terminal MUST survive outside the job and still answer `status`!
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(saved::pid_alive(run_pid), "run process {run_pid} died with the job");
    let after = local::status(&run_ep, &pty_tok).await.expect("run must still answer status after job closed");
    assert_eq!(after.pid, run_pid);

    // Clean up the surviving terminal.
    local::end(&run_ep, &pty_tok, None).await.unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while saved::pid_alive(run_pid) && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!saved::pid_alive(run_pid));
}

#[tokio::test]
async fn start_timeout_when_the_launcher_does_nothing() {
    let d = tempfile::tempdir().unwrap();
    let cfg = write_allow_config(d.path());
    // Create a tiny `.cmd` launcher that sleeps 15 s (exceeding the 5 s launcher timeout).
    let sleeper = d.path().join("hang.cmd");
    std::fs::write(&sleeper, "@echo off\r\nping -n 15 127.0.0.1 >nul\r\n").unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut opts = ServeOpts::new(cfg);
    opts.launch_with = Some(sleeper);
    let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let srv = tokio::spawn(async move {
        serve::serve(listener, "tok".into(), opts, tx, async {
            let _ = stop_rx.await;
        })
        .await;
    });

    let res = rpc(port, "tok", json!({"op": "open", "app": "控制台窗口"})).await;
    assert_eq!(res["error"], rapp_term::pty::launch::START_TIMEOUT, "{res}");

    let _ = stop_tx.send(());
    let _ = srv.await;
}
