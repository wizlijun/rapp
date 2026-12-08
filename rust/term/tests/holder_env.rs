#![cfg(unix)]
//! What the program `rapp-term run` starts finds in its environment.

#[path = "common/pty.rs"]
mod pty;

use pty::{short_dir, wait_status, Window, WAIT};
use std::path::Path;
use std::time::{Duration, Instant};

/// What is in `out`, once something is. It is written in one printf, so any content is the whole value.
fn written(out: &Path) -> String {
    let end = Instant::now() + WAIT;
    loop {
        let s = std::fs::read_to_string(out).unwrap_or_default();
        if !s.is_empty() {
            return s;
        }
        assert!(Instant::now() < end, "the program never wrote its variable");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
async fn child_sees_rapp_term() {
    let d = short_dir();
    let out = d.path().join("out");
    let script = format!("printf %s \"$RAPP_TERM\" > {}; sleep 30", out.display());
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", &script]);
    let key = wait_status(d.path(), "t").await.key.expect("a new run has a key");
    assert_eq!(written(&out), format!("term:pty:{key}"));
}

/// The OSC 7577 token a program sees, or `none`, in a `run` that was itself started with one.
fn token_seen(dir: &Path, name: &str) -> String {
    let out = dir.join(name);
    let script = format!("printf %s \"${{OSC7577_TOKEN-none}}\" > {}; exec sleep 30", out.display());
    let env = [("OSC7577_TOKEN", "outer".to_string())];
    let _w = Window::start_env(&dir.join("t"), &["--name", name, "--", "/bin/sh", "-c", &script], &env, &[]);
    written(&out)
}

#[test]
fn each_terminal_has_a_token_of_its_own() {
    // SAFETY: only reads who runs the test.
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("note: root gets no token; the test is skipped");
        return;
    }
    let d = short_dir();
    let (a, b) = (token_seen(d.path(), "a"), token_seen(d.path(), "b"));
    for t in [&a, &b] {
        assert_eq!(t.len(), 43);
        assert!(t.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')));
    }
    assert_ne!(a, b);
}

#[test]
fn with_program_resume_off_there_is_no_token() {
    let d = short_dir();
    std::fs::write(d.path().join("term.json"), r#"{"programResume":false}"#).unwrap();
    assert_eq!(token_seen(d.path(), "a"), "none");
}
