#![cfg(windows)]

use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rapp_net::log::Log;
use rapp_net::win::current_user_sid;
use rapp_svc_windows::client;
use rapp_svc_windows::pipe::PipeInstance;
use rapp_svc_windows::proto::{Mode, Request};
use rapp_svc_windows::supervise::SupervisedChild;
use rapp_svc_windows::user::{UserConfig, UserSupervisor};

static PIPE_SEQ: AtomicUsize = AtomicUsize::new(1);

fn unique_pipe(tag: &str) -> String {
    let pid = std::process::id();
    let seq = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
    format!(r"\\.\pipe\rapp-svc.test.{pid}.{seq}.{tag}")
}

fn fake_child_args() -> Vec<String> {
    vec![
        "--exact".into(),
        "fake_child_entry".into(),
        "--nocapture".into(),
        "--test-threads=1".into(),
    ]
}

/// Self-hosted child process entry used by the supervisor tests below.
/// When invoked normally by `cargo test` without `RAPP_SVC_TEST_MODE`, returns immediately.
#[test]
fn fake_child_entry() {
    let Ok(mode) = std::env::var("RAPP_SVC_TEST_MODE") else {
        return;
    };
    if let Ok(path) = std::env::var("RAPP_SVC_TEST_PID_FILE") {
        let _ = std::fs::write(&path, std::process::id().to_string());
    }
    match mode.as_str() {
        "exit0" => std::process::exit(0),
        "exit1" => std::process::exit(1),
        "wait_stdin" => {
            let mut buf = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut buf);
            if let Ok(path) = std::env::var("RAPP_SVC_TEST_EOF_FILE") {
                let _ = std::fs::write(&path, "eof");
            }
            std::process::exit(0);
        }
        "sleep" => {
            std::thread::sleep(Duration::from_secs(60));
            std::process::exit(0);
        }
        "parent_supervisor" => {
            // Spawns a sleeping grandchild inside a SupervisedChild (Job Object) and stays alive
            // until externally killed so the test can assert KILL_ON_JOB_CLOSE kills the grandchild.
            let pid_file = std::env::var("RAPP_SVC_GRANDCHILD_PID_FILE").unwrap();
            let exe = std::env::current_exe().unwrap();
            let child = SupervisedChild::spawn(
                &exe,
                &fake_child_args(),
                &[
                    ("RAPP_SVC_TEST_MODE".into(), "sleep".into()),
                    ("RAPP_SVC_TEST_PID_FILE".into(), pid_file),
                ],
            )
            .unwrap();
            let _keep = child;
            std::thread::sleep(Duration::from_secs(60));
        }
        _ => {}
    }
}

fn make_config(pipe_name: String, mode: &str, extra_env: Vec<(String, String)>) -> (tempfile::TempDir, UserConfig) {
    let tmp = tempfile::tempdir().unwrap();
    let log = Log::file(tmp.path(), "svc.log");
    let sid = current_user_sid().unwrap();
    let mut env = vec![("RAPP_SVC_TEST_MODE".to_string(), mode.to_string())];
    env.extend(extra_env);
    let cfg = UserConfig {
        service_exe: std::env::current_exe().unwrap(),
        service_args: fake_child_args(),
        extra_env: env,
        pipe_name,
        user_sid: sid,
        version: "0.0.0-test".into(),
        stop_grace: Duration::from_secs(2),
        log,
    };
    (tmp, cfg)
}

fn is_pid_alive(pid: u32) -> bool {
    let out = rapp_net::proc::command("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    text.contains(&pid.to_string())
}

#[test]
fn clean_exit_restarts_at_once() {
    let pipe = unique_pipe("clean");
    let (_tmp, cfg) = make_config(pipe.clone(), "exit0", vec![]);
    let start = Instant::now();
    let sup = UserSupervisor::start(cfg).unwrap();

    // Child exits 0 repeatedly; restarts must climb quickly (< 1 s for multiple restarts).
    let mut restarts = 0u32;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let resp = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap();
        assert!(resp.ok);
        restarts = resp.status.unwrap().restarts;
        if restarts >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    let elapsed = start.elapsed();
    sup.shutdown();
    assert!(restarts >= 2, "expected >= 2 fast restarts on exit 0, got {restarts}");
    assert!(elapsed < Duration::from_secs(2), "clean exit restart should not back off (took {elapsed:?})");
}

#[test]
fn crash_restarts_after_one_second() {
    let pipe = unique_pipe("crash");
    let (_tmp, cfg) = make_config(pipe.clone(), "exit1", vec![]);
    let start = Instant::now();
    let sup = UserSupervisor::start(cfg).unwrap();

    // Wait briefly for the first crash (restarts == 1, child stopped waiting for 1s backoff).
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let resp = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap();
        let st = resp.status.unwrap();
        if st.restarts >= 1 && !st.running {
            break;
        }
        assert!(Instant::now() < deadline, "first crash did not happen in time");
        std::thread::sleep(Duration::from_millis(25));
    }

    // Should NOT have crashed a second time before ~0.8s (1s backoff).
    std::thread::sleep(Duration::from_millis(400));
    let mid = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap().status.unwrap();
    assert_eq!(mid.restarts, 1, "should still be in 1s backoff");

    // After ~1s total, child restarts and crashes a second time (restarts >= 2).
    let deadline2 = Instant::now() + Duration::from_secs(3);
    let mut restarts = mid.restarts;
    while Instant::now() < deadline2 {
        let st = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap().status.unwrap();
        restarts = st.restarts;
        if restarts >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let elapsed = start.elapsed();
    sup.shutdown();
    assert!(restarts >= 2, "expected restart after 1s backoff, got {restarts}");
    assert!(elapsed >= Duration::from_millis(900), "backoff was too short: {elapsed:?}");
}

#[test]
fn stop_closes_stdin_and_the_child_exits() {
    let tmp = tempfile::tempdir().unwrap();
    let eof_file: PathBuf = tmp.path().join("eof.txt");
    let pipe = unique_pipe("stop");
    let (_log_tmp, cfg) = make_config(
        pipe.clone(),
        "wait_stdin",
        vec![("RAPP_SVC_TEST_EOF_FILE".into(), eof_file.to_string_lossy().into_owned())],
    );
    let sup = UserSupervisor::start(cfg).unwrap();

    // Confirm running.
    let st = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap().status.unwrap();
    assert_eq!(st.mode, Mode::User);
    assert!(st.running);
    assert!(st.pid.is_some());

    // Unsupported op returns ok: false, "not supported".
    let unsup = client::request(&pipe, &Request::Sas, Duration::from_secs(2)).unwrap();
    assert!(!unsup.ok);
    assert_eq!(unsup.error.as_deref(), Some("not supported"));

    // Stop closes stdin -> child writes eof_file and exits cleanly.
    let stop_resp = client::request(&pipe, &Request::Stop, Duration::from_secs(5)).unwrap();
    assert!(stop_resp.ok);
    assert_eq!(std::fs::read_to_string(&eof_file).unwrap_or_default(), "eof");

    // Supervisor stays alive and reports running: false.
    let st2 = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap().status.unwrap();
    assert!(!st2.running);
    assert!(st2.pid.is_none());

    // Start brings it back up.
    let start_resp = client::request(&pipe, &Request::Start, Duration::from_secs(5)).unwrap();
    assert!(start_resp.ok);
    let st3 = client::request(&pipe, &Request::Status, Duration::from_secs(2)).unwrap().status.unwrap();
    assert!(st3.running);
    assert!(st3.pid.is_some());

    sup.shutdown();
}

#[test]
fn killing_rapp_svc_kills_the_child() {
    let tmp = tempfile::tempdir().unwrap();
    let pid_file = tmp.path().join("grandchild.pid");
    let exe = std::env::current_exe().unwrap();

    let mut parent = rapp_net::proc::command(&exe)
        .args(fake_child_args())
        .env("RAPP_SVC_TEST_MODE", "parent_supervisor")
        .env("RAPP_SVC_GRANDCHILD_PID_FILE", &pid_file)
        .spawn()
        .unwrap();

    // Wait for the grandchild to write its PID.
    let deadline = Instant::now() + Duration::from_secs(5);
    let grandchild_pid: u32 = loop {
        if let Ok(text) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                break pid;
            }
        }
        assert!(Instant::now() < deadline, "grandchild did not start in time");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert!(is_pid_alive(grandchild_pid), "grandchild {grandchild_pid} should be running");

    // Hard-kill the parent supervisor (simulating rapp-svc being killed).
    parent.kill().unwrap();
    let _ = parent.wait();

    // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE must terminate the grandchild promptly.
    let dead_deadline = Instant::now() + Duration::from_secs(5);
    while is_pid_alive(grandchild_pid) {
        assert!(
            Instant::now() < dead_deadline,
            "grandchild {grandchild_pid} survived parent kill (job object did not kill it)"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn pipe_refuses_another_user() {
    let sid = current_user_sid().unwrap();
    let pipe_name = unique_pipe("dacl");
    let pipe = PipeInstance::create(&pipe_name, &sid).unwrap();
    let mut sids = pipe.dacl_allow_sids().unwrap();
    sids.sort();
    let mut expected = vec![sid, "S-1-5-18".to_string()];
    expected.sort();
    assert_eq!(sids, expected, "pipe DACL must allow only current user and SYSTEM");
}
