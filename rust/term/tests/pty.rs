#![cfg(unix)]
//! `rapp-term run` in a terminal window of its own (a pty the test holds), seen through its local socket.

#[path = "common/pty.rs"]
mod pty;

use pty::{bash_window, key_of, process_exists, reporter, short_dir, socket_of, wait_dir, wait_status, zsh_setup, zsh_window, Viewer, Window, BIN, SEALED, STAY, WAIT};
use rapp_term::key;
use rapp_term::pty::{hist, local};
use serde_json::json;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::test]
async fn status_reports_the_name_command_and_window_size() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    assert_eq!((s.command.as_str(), s.cols, s.rows, s.viewers), ("/bin/cat", 100, 30, 0));
    assert_eq!((s.pid, s.ticket), (w.pid(), None));
}

#[tokio::test]
async fn a_ticket_is_reported() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--name", "t", "--ticket", "abc", "--", "/bin/cat"]);
    assert_eq!(wait_status(d.path(), "t").await.ticket.as_deref(), Some("abc"));
}

#[tokio::test]
async fn the_holders_term_program_is_reported() {
    let d = short_dir();
    let _g = Window::start_env(d.path(), &["--name", "g", "--", "/bin/cat"], &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let _e = Window::start_env(d.path(), &["--name", "e", "--", "/bin/cat"], &[("TERM_PROGRAM", String::new())], &[]);
    let _u = Window::start_env(d.path(), &["--name", "u", "--", "/bin/cat"], &[], &["TERM_PROGRAM"]);
    assert_eq!(wait_status(d.path(), "g").await.term_program.as_deref(), Some("ghostty"));
    assert_eq!(wait_status(d.path(), "e").await.term_program, None);
    assert_eq!(wait_status(d.path(), "u").await.term_program, None);
}

#[tokio::test]
async fn remote_typing_shows_in_both_the_window_and_the_viewer() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"type","pane":"%0","text":"hi\r"})).await;
    w.wait_output("hi");
    // Echoed by the pty, then written back by cat.
    v.wait_text("hi", 2).await;
}

#[tokio::test]
async fn the_local_keyboard_still_works() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    w.type_in(b"yo\r");
    v.wait_text("yo", 2).await;
    w.wait_output("yo");
}

#[tokio::test]
async fn a_viewer_leaving_never_ends_run() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut a = Viewer::connect(d.path(), "t").await;
    let mut b = Viewer::connect(d.path(), "t").await;
    a.open().await;
    b.open().await;
    drop(a);
    b.send(json!({"t":"type","pane":"%0","text":"x"})).await;
    b.wait_text("x", 1).await;
    let mut c = Viewer::connect(d.path(), "t").await;
    assert_eq!(c.open().await["full"], true);
    assert_eq!(c.count("x"), 1);
    assert!(w.alive());
    // The one that left is no longer counted; the two still here are.
    let end = Instant::now() + WAIT;
    while wait_status(d.path(), "t").await.viewers != 2 {
        assert!(Instant::now() < end, "the viewers were never counted as 2");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_window_resize_reaches_the_viewer() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    let first = v.open().await;
    assert_eq!((first["cols"].as_u64(), first["rows"].as_u64()), (Some(100), Some(30)));
    w.resize(120, 40);
    let seen = v.until(|_, m| m["t"] == "panes").await;
    let panes = seen.last().unwrap();
    assert_eq!((panes["panes"][0]["cols"].as_u64(), panes["panes"][0]["rows"].as_u64()), (Some(120), Some(40)));
    let s = v.until(|_, m| m["t"] == "screen").await.pop().unwrap();
    assert_eq!((s["cols"].as_u64(), s["rows"].as_u64(), s["full"].as_bool()), (Some(120), Some(40), Some(true)));
    let st = wait_status(d.path(), "t").await;
    assert_eq!((st.cols, st.rows), (120, 40));
}

#[tokio::test]
async fn a_viewer_cannot_change_the_size() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"refit","pane":"%0","cols":50,"rows":10})).await;
    let seen = v.until(|_, m| m["t"] == "error").await;
    assert_eq!(seen.last().unwrap()["error"], "bad message");
    let s = wait_status(d.path(), "t").await;
    assert_eq!((s.cols, s.rows), (100, 30));
}

#[tokio::test]
async fn a_view_without_fit_never_resizes_the_window() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!w.output().contains("\x1b[8;"), "{:?}", w.output());
}

#[tokio::test]
async fn a_fit_view_resizes_the_window() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"view","pane":"%0","cols":90,"rows":20,"fit":true})).await;
    w.wait_output("\x1b[8;20;90t");
}

/// Ghostty ignores `ESC[8;r;ct`: the size goes to the viewer, for its service to make the window.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_ghostty_window_s_size_goes_to_the_viewer() {
    let d = short_dir();
    let w = Window::start_env(d.path(), &["--name", "t", "--", "/bin/cat"], &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"view","pane":"%0","cols":90,"rows":20,"fit":true})).await;
    let seen = v.until(|_, m| m["t"] == "window").await;
    assert_eq!(seen.last().unwrap(), &json!({"t":"window","cols":90,"rows":20}));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!w.output().contains("\x1b[8;"), "{:?}", w.output());
}

#[tokio::test]
async fn a_reset_sends_the_window_home_to_the_standard_size_and_back_to_the_viewer_s() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"view","pane":"%0","cols":90,"rows":20,"fit":true})).await;
    w.wait_output("\x1b[8;20;90t");
    v.send(json!({"t":"reset","pane":"%0"})).await;
    w.wait_output("\x1b[3;0;0t\x1b[8;24;80t\x1b[8;20;90t");
}

/// A Ghostty window takes none of it: the whole reset goes to the viewer that asked, for its service.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_ghostty_window_s_reset_goes_to_the_viewer() {
    let d = short_dir();
    let w = Window::start_env(d.path(), &["--name", "t", "--", "/bin/cat"], &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"reset","pane":"%0"})).await;
    let seen = v.until(|_, m| m["t"] == "window").await;
    assert_eq!(seen.last().unwrap(), &json!({"t":"window","cols":80,"rows":24,"home":true}));
    assert!(!w.output().contains("\x1b[3;"), "{:?}", w.output());
}

#[tokio::test]
async fn typing_from_a_second_viewer_takes_over_after_two_seconds() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut a = Viewer::connect(d.path(), "t").await;
    a.open().await;
    a.send(json!({"t":"view","pane":"%0","cols":90,"rows":20,"fit":true})).await;
    w.wait_output("\x1b[8;20;90t");
    // open() sent fit:false first, so A's fit view is already a false-to-true op; this extra keys is harmless and
    // makes A's operation the latest, so A holds the seat for two seconds.
    a.send(json!({"t":"keys","pane":"%0","keys":["a"]})).await;
    let mut b = Viewer::connect(d.path(), "t").await;
    b.open().await;
    b.send(json!({"t":"view","pane":"%0","cols":70,"rows":15,"fit":true})).await;
    b.send(json!({"t":"keys","pane":"%0","keys":["a"]})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!w.output().contains("\x1b[8;15;70t"), "{:?}", w.output());
    tokio::time::sleep(Duration::from_secs(2)).await;
    b.send(json!({"t":"keys","pane":"%0","keys":["a"]})).await;
    w.wait_output("\x1b[8;15;70t");
}

#[tokio::test]
async fn names_count_up() {
    let d = short_dir();
    let _a = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let _b = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    wait_status(d.path(), "t").await;
    wait_status(d.path(), "t-2").await;
    let token = local::token(d.path()).unwrap();
    let names: Vec<String> = local::scan(d.path(), &token).await.into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["t", "t-2"]);
}

#[tokio::test]
async fn the_name_defaults_to_the_program() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--", "/bin/cat", "-u"]);
    assert_eq!(wait_status(d.path(), "cat").await.command, "/bin/cat -u");
}

#[tokio::test]
async fn the_program_exiting_ends_run_and_removes_its_socket() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    let sock = socket_of(d.path(), w.pid());
    assert!(sock.exists());
    // The window is in raw mode while run holds it.
    assert_eq!(w.lflag() & (libc::ICANON | libc::ECHO), 0);
    v.send(json!({"t":"keys","pane":"%0","keys":["Ctrl-D"]})).await;
    let seen = v.until(|_, m| m["t"] == "error").await;
    assert_eq!(seen.last().unwrap()["error"], "session ended");
    assert!(v.next().await.is_null());
    assert_eq!(w.wait_exit(), 0);
    assert!(!sock.exists());
    // And back to how it was.
    assert_ne!(w.lflag() & libc::ICANON, 0);
}

#[tokio::test]
async fn the_exit_code_is_the_program_s() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", "read x; exit 7"]);
    wait_status(d.path(), "t").await;
    w.type_in(b"\r");
    assert_eq!(w.wait_exit(), 7);
}

#[tokio::test]
async fn the_last_output_reaches_the_viewer_before_the_end() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", "read x; echo BYE"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.send(json!({"t":"type","pane":"%0","text":"\r"})).await;
    let seen = v.until(|_, m| m["t"] == "error").await;
    assert_eq!(seen.last().unwrap()["error"], "session ended");
    assert_eq!(v.count("BYE"), 1, "{:?}", v.lines);
    assert_eq!(w.wait_exit(), 0);
}

#[tokio::test]
async fn closing_the_window_ends_run() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    wait_status(d.path(), "t").await;
    let sock = socket_of(d.path(), w.pid());
    let kids = w.children();
    assert_eq!(kids.len(), 1, "{kids:?}");
    w.close();
    // 128 + SIGHUP.
    assert_eq!(w.wait_exit(), 129);
    assert!(!sock.exists());
    let end = Instant::now() + WAIT;
    while process_exists(kids[0]) {
        assert!(Instant::now() < end, "cat outlived run");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn sigterm_ends_run_and_its_program() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    let kids = w.children();
    unsafe { libc::kill(w.pid() as i32, libc::SIGTERM) };
    let seen = v.until(|_, m| m["t"] == "error").await;
    assert_eq!(seen.last().unwrap()["error"], "session ended");
    assert_eq!(w.wait_exit(), 143);
    assert!(!socket_of(d.path(), w.pid()).exists());
    assert!(!kids.is_empty() && !process_exists(kids[0]));
}

/// SIGINT and SIGQUIT sent to run's pid end it like SIGTERM, the window put back on the way out.
#[tokio::test]
async fn sigint_and_sigquit_end_run_like_sigterm() {
    for (sig, code) in [(libc::SIGINT, 130), (libc::SIGQUIT, 131)] {
        let d = short_dir();
        let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
        let mut v = Viewer::connect(d.path(), "t").await;
        v.open().await;
        let kids = w.children();
        unsafe { libc::kill(w.pid() as i32, sig) };
        let seen = v.until(|_, m| m["t"] == "error").await;
        assert_eq!(seen.last().unwrap()["error"], "session ended");
        assert_eq!(w.wait_exit(), code);
        assert!(!socket_of(d.path(), w.pid()).exists());
        assert!(!kids.is_empty() && !process_exists(kids[0]));
    }
}

#[tokio::test]
async fn an_unfinished_synchronized_update_still_reaches_a_viewer() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", "printf '\\033[?2026hSYNC'; cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    v.wait_text("SYNC", 1).await;
}

#[tokio::test]
async fn the_local_protocol_refuses_a_bad_token_and_an_unknown_op() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    wait_status(d.path(), "t").await;
    let sock = socket_of(d.path(), w.pid());
    let token = local::token(d.path()).unwrap();
    for (op, token, want) in [
        ("status", "nope", json!({"error":"bad token"})),
        ("dance", token.as_str(), json!({"error":"unsupported","v":2})),
    ] {
        let s = local::connect(&sock, op, token).await.unwrap();
        let mut r = BufReader::new(s);
        let mut line = String::new();
        tokio::time::timeout(WAIT, r.read_line(&mut line)).await.unwrap().unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&line).unwrap(), want);
        line.clear();
        assert_eq!(tokio::time::timeout(WAIT, r.read_line(&mut line)).await.unwrap().unwrap(), 0);
    }
    // Still there.
    wait_status(d.path(), "t").await;
}

#[test]
fn without_a_terminal_it_refuses() {
    let d = short_dir();
    let out = Command::new(BIN)
        .args(["run", "--dir"])
        .arg(d.path())
        .args(["--", "/bin/cat"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("rapp-term run needs a terminal window"));
}

#[tokio::test]
async fn two_runs_with_the_same_name_after_a_rename_stay_apart() {
    let d = short_dir();
    let _a = Window::start(d.path(), &["--name", "a", "--", "/bin/cat"]);
    let _b = Window::start(d.path(), &["--name", "b", "--", "/bin/sh", "-c", "echo bee; cat"]);
    let (sa, sb) = (wait_status(d.path(), "a").await, wait_status(d.path(), "b").await);
    let (ka, kb) = (sa.key.clone().unwrap(), sb.key.clone().unwrap());
    assert!(ka != kb && key::ok(&ka), "{ka} {kb}");
    let token = local::token(d.path()).unwrap();
    local::rename(&socket_of(d.path(), sb.pid), &token, "a").await.unwrap();
    // Both are called `a` now; each id still reaches its own program.
    let statuses = local::scan(d.path(), &token).await;
    assert_eq!(statuses.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["a", "a"]);
    // Equal names keep one order, scan after scan.
    let order = |v: &[local::Status]| v.iter().map(|s| s.pid).collect::<Vec<_>>();
    for _ in 0..10 {
        assert_eq!(order(&local::scan(d.path(), &token).await), order(&statuses));
    }
    assert_eq!(statuses.iter().find(|s| s.key.as_ref() == Some(&kb)).unwrap().pid, sb.pid);
    let mut vb = Viewer::connect_op_at(&socket_of(d.path(), sb.pid), d.path(), "view").await;
    vb.open().await;
    vb.wait_text("bee", 1).await;
    let mut va = Viewer::connect_op_at(&socket_of(d.path(), sa.pid), d.path(), "view").await;
    va.open().await;
    assert_eq!(va.count("bee"), 0);
    // A bad name is refused by the run itself: nothing left once it is on one line (name-line).
    assert_eq!(
        local::rename(&socket_of(d.path(), sa.pid), &token, "\u{7} \u{2028}").await.unwrap_err(),
        local::Probe::Refused("invalid name".into())
    );
}

#[tokio::test]
async fn end_op_answers_then_exits() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    let token = local::token(d.path()).unwrap();
    let kids = w.children();
    local::end(&socket_of(d.path(), w.pid()), &token, None).await.unwrap();
    let seen = v.until(|_, m| m["t"] == "error").await;
    assert_eq!(seen.last().unwrap()["error"], "session ended");
    // 128 + SIGHUP, like a closed window.
    assert_eq!(w.wait_exit(), 129);
    assert!(!kids.is_empty() && !process_exists(kids[0]));
}

#[tokio::test]
async fn end_op_kills_stubborn_child() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", "trap '' HUP; sleep 100"]);
    wait_status(d.path(), "t").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let token = local::token(d.path()).unwrap();
    let kids = w.children();
    assert_eq!(kids.len(), 1, "{kids:?}");
    local::end(&socket_of(d.path(), w.pid()), &token, None).await.unwrap();
    assert_eq!(w.wait_exit(), 129);
    let end = Instant::now() + WAIT;
    while process_exists(kids[0]) {
        assert!(Instant::now() < end, "the stubborn child outlived run");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn no_marker_without_a_ticket() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    wait_status(d.path(), "t").await;
    let token = local::token(d.path()).unwrap();
    local::end(&socket_of(d.path(), w.pid()), &token, None).await.unwrap();
    w.wait_exit();
    assert!(std::fs::read_dir(d.path().join("ended")).map(|mut r| r.next().is_none()).unwrap_or(true));
}

#[tokio::test]
async fn a_ticketed_run_leaves_a_marker_named_for_its_tty() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--ticket", "abc", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    let tty = s.tty.clone().expect("a tty");
    let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let token = local::token(d.path()).unwrap();
    local::end(&socket_of(d.path(), w.pid()), &token, None).await.unwrap();
    w.wait_exit();
    let name = tty.rsplit('/').next().unwrap();
    let text = std::fs::read_to_string(d.path().join("ended").join(name)).expect("the marker");
    assert!(text.trim().parse::<u64>().unwrap() >= before, "{text}");
}

// Snapshots (`saved/<key>.json`) and `--restore`: a real zsh through the hook, with a home of its own.

use rapp_term::by::{self, By};
use rapp_term::pty::saved::{self, Snapshot};
use rapp_term::pty::st::St;
use std::path::Path;

/// The snapshot of `key`, waiting up to `within` for one that `ok` takes.
fn wait_snapshot(term: &Path, key: &str, within: Duration, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let end = Instant::now() + within;
    loop {
        let s = saved::read(term, key);
        if let Some(s) = s.filter(|s| ok(s)) {
            return s;
        }
        assert!(Instant::now() < end, "no such snapshot of {key} within {within:?}: {:?}", saved::read(term, key));
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn holder_writes_snapshot_with_cwd() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let mut w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    // Written at start.
    let first = wait_snapshot(&term, &key, WAIT, |_| true);
    assert_eq!((first.key.as_str(), first.name.as_str(), first.shell.as_str(), first.named), (key.as_str(), "t", "/bin/zsh", true));
    w.wait_output("\x1b]133;A");
    w.type_in(b"cd /tmp\r");
    let s = wait_snapshot(&term, &key, Duration::from_secs(5), |s| s.cwd.as_deref().is_some_and(|c| c.ends_with("/tmp")));
    assert_eq!(s.started, first.started);
    let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(saved::path(&term, &key)).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600);
}

/// How the terminal of `key`, which is over, ended.
fn how(term: &Path, key: &str) -> String {
    let s = saved::read(term, key).expect("its snapshot stays");
    let end = s.end.expect("an end");
    assert_eq!(s.saved, end.at);
    end.how
}

#[tokio::test]
async fn exit_keeps_the_snapshot_and_says_so() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let mut w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    wait_snapshot(&term, &key, WAIT, |_| true);
    w.wait_output("\x1b]133;A");
    w.type_in(b"exit\r");
    assert_eq!(w.wait_exit(), 0);
    assert_eq!(how(&term, &key), "exited");
}

#[tokio::test]
async fn sighup_keeps_snapshot() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let mut w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    wait_snapshot(&term, &key, WAIT, |_| true);
    w.close();
    assert_eq!(w.wait_exit(), 129);
    assert_eq!(how(&term, &key), "signal");
}

#[tokio::test]
async fn a_signal_and_an_end_are_told_apart() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let key = key_of(d.path(), "t").await;
    wait_snapshot(d.path(), &key, WAIT, |_| true);
    unsafe { libc::kill(w.pid() as i32, libc::SIGTERM) };
    assert_eq!(w.wait_exit(), 143);
    assert_eq!(how(d.path(), &key), "signal");

    let mut w = Window::start(d.path(), &["--name", "u", "--", "/bin/cat"]);
    let key = key_of(d.path(), "u").await;
    wait_snapshot(d.path(), &key, WAIT, |_| true);
    let token = local::token(d.path()).unwrap();
    local::end(&socket_of(d.path(), w.pid()), &token, None).await.unwrap();
    assert_eq!(w.wait_exit(), 129);
    assert_eq!(how(d.path(), &key), "ended");
}

/// What the program says on its way out is not how it was.
#[tokio::test]
async fn the_end_has_the_state_from_before_and_who_ended_it() {
    let script = "trap 'printf \"\\033]7501;state=done\\007\"; sleep 0.3; exit 0' HUP; \
                  printf '\\033]7501;state=blocked:kind=permission\\007'; while :; do sleep 0.1; done";
    for whose in [Some(by("boss")), None] {
        let d = short_dir();
        let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", script]);
        let key = key_of(d.path(), "t").await;
        wait_ps(d.path(), |s| s == Some("blocked")).await;
        let token = local::token(d.path()).unwrap();
        local::end(&socket_of(d.path(), w.pid()), &token, whose.as_ref()).await.unwrap();
        w.wait_exit();
        w.wait_output("state=done");
        let end = saved::read(d.path(), &key).unwrap().end.unwrap();
        assert_eq!((end.how.as_str(), end.state.as_deref(), end.by), ("ended", Some("blocked"), whose));
    }
}

#[tokio::test]
async fn a_restored_terminal_has_no_end_and_keeps_what_it_was_for() {
    let d = short_dir();
    let k = "00000000000000b6";
    let end = saved::End { how: "signal".into(), at: 2, ..Default::default() };
    let snap = Snapshot { v: 1, key: k.into(), name: "t".into(), started: 1, saved: 2, end: Some(end), first: Some("修崩溃".into()), cleared: true, ..Default::default() };
    saved::write(d.path(), &snap).unwrap();
    let mut w = Window::start(d.path(), &["--restore", k, "--", "/bin/cat"]);
    assert_eq!(key_of(d.path(), "t").await, k);
    let s = wait_snapshot(d.path(), k, WAIT, |s| s.saved != 2);
    assert_eq!((s.end, s.first.as_deref(), s.cleared, s.started), (None, Some("修崩溃"), false, 1));
    w.type_in(b"\x04");
    w.wait_exit();
    assert_eq!(how(d.path(), k), "exited");
    assert_eq!(saved::read(d.path(), k).unwrap().first.as_deref(), Some("修崩溃"));
}

#[tokio::test]
async fn restore_reuses_key_and_prefills_without_running() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000a1";
    let cwd = home.path().join("work dir");
    std::fs::create_dir(&cwd).unwrap();
    let snap = Snapshot {
        v: 1,
        key: k.into(),
        name: "work".into(),
        named: true,
        shell: "/bin/zsh".into(),
        cwd: Some(cwd.display().to_string()),
        cmd: Some("echo RAN".into()),
        prog: Some("echo".into()),
        started: 1234,
        saved: 1300,
        ..Default::default()
    };
    saved::write(&term, &snap).unwrap();
    let _w = zsh_window(&term, home.path(), &["--restore", k]);
    wait_dir(&term);
    let st = wait_status(&term, "work").await;
    assert_eq!(st.key.as_deref(), Some(k));
    let mut v = Viewer::connect(&term, "work").await;
    v.open().await;
    v.wait_text("echo RAN", 1).await;
    // Typed, not run: for three seconds no line says RAN alone.
    let end = Instant::now() + Duration::from_secs(3);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let _ = tokio::time::timeout(left, v.next()).await;
        assert!(!v.lines.values().any(|l| l.trim() == "RAN"), "{:?}", v.lines);
    }
    assert_eq!(v.count("echo RAN"), 1, "{:?}", v.lines);
    // Opened in the saved directory; the snapshot goes on under the same key, its start kept, the command still there.
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300);
    assert_eq!((s.started, s.name.as_str(), s.named, s.cmd.as_deref()), (1234, "work", true, Some("echo RAN")));
    let real = cwd.canonicalize().unwrap();
    assert!(s.cwd.as_deref().is_some_and(|c| Path::new(c).canonicalize().ok() == Some(real.clone())), "{:?}", s.cwd);
}

/// A saved terminal `k` called `work` that ran `claude`, whose program had reported `argv` in `cwd`.
fn save_reported(term: &Path, k: &str, argv: &[&str], cwd: &Path) -> Snapshot {
    let resume = saved::Resume { argv: argv.iter().map(|a| a.to_string()).collect(), cwd: Some(cwd.display().to_string()), at: 1200 };
    let snap = Snapshot {
        v: 1,
        key: k.into(),
        name: "work".into(),
        shell: "/bin/zsh".into(),
        cmd: Some("claude".into()),
        prog: Some("claude".into()),
        started: 1234,
        saved: 1300,
        resume: Some(resume),
        ..Default::default()
    };
    saved::write(term, &snap).unwrap();
    snap
}

#[tokio::test]
async fn restore_fills_what_the_program_reported() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000a6";
    let (cwd, other) = (home.path().join("work dir"), home.path().join("other"));
    std::fs::create_dir(&cwd).unwrap();
    std::fs::create_dir(&other).unwrap();
    let snap = save_reported(&term, k, &["echo", "a b", "it's", "!!"], &cwd);
    let mut w = zsh_window(&term, home.path(), &["--cwd", other.to_str().unwrap(), "--restore", k]);
    wait_dir(&term);
    let mut v = Viewer::connect(&term, "work").await;
    v.open().await;
    v.wait_text(r"echo 'a b' 'it'\''s' '!!'", 1).await;
    // Typed, not run.
    let end = Instant::now() + Duration::from_secs(3);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let _ = tokio::time::timeout(left, v.next()).await;
        assert_eq!(v.count("a b it's"), 0, "{:?}", v.lines);
    }
    // In the directory reported, and still known as long as it waits.
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300 && s.cwd.is_some());
    assert_eq!((s.cmd.as_deref(), &s.resume), (Some("claude"), &snap.resume));
    assert_eq!(Path::new(&s.cwd.unwrap()).canonicalize().unwrap(), cwd.canonicalize().unwrap());
    // Run, it is a command like any other.
    w.type_in(b"\r");
    v.wait_text("a b it's !!", 1).await;
    wait_snapshot(&term, k, WAIT, |s| s.resume.is_none() && s.cmd.is_none());
}

#[tokio::test]
async fn a_resume_that_cannot_be_filled_now_is_kept() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000a9";
    // On a volume that is not there yet, say.
    let snap = save_reported(&term, k, &["claude", "--resume", "x"], &home.path().join("later"));
    let mut w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output("claude --continue");
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300);
    assert_eq!((s.cmd.as_deref(), &s.resume), (Some("claude"), &snap.resume));
    // Past a few more writes: the shell has reported its directory since.
    let s = wait_snapshot(&term, k, WAIT, |s| s.cwd.is_some());
    assert_eq!(s.resume, snap.resume);
    // The user goes on with something else.
    w.type_in(b"\x15true\r");
    wait_snapshot(&term, k, WAIT, |s| s.resume.is_none() && s.cmd.is_none());
}

/// The name of the program is no command to save: the next restore would type it as it is.
#[tokio::test]
async fn a_resume_with_no_command_beside_it_is_kept_alone() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000ac";
    let mut snap = save_reported(&term, k, &["/x/a;echo RAN", "y"], home.path());
    (snap.cmd, snap.prog) = (None, None);
    saved::write(&term, &snap).unwrap();
    let w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output("'/x/a;echo RAN' y");
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300 && s.cwd.is_some());
    assert_eq!((&s.cmd, &s.prog, &s.resume), (&None, &None, &snap.resume));
    drop(w);
    // Its directory is gone by the next time: there is nothing else to type, and it still waits.
    let gone = saved::Resume { cwd: Some(home.path().join("later").display().to_string()), ..snap.resume.unwrap() };
    let snap = Snapshot { resume: Some(gone), saved: 1300, pid: None, ..s };
    saved::write(&term, &snap).unwrap();
    let mut w = zsh_window(&term, home.path(), &["--restore", k]);
    let end = Instant::now() + WAIT;
    while wait_status(&term, "work").await.prompt != Some(true) {
        assert!(Instant::now() < end, "never at an empty prompt: {:?}", w.output());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300);
    assert_eq!((&s.cmd, &s.prog, &s.resume), (&None, &None, &snap.resume));
    assert!(!w.output().contains("RAN"), "{:?}", w.output());
    // The user goes on with something else.
    w.type_in(b"true\r");
    wait_snapshot(&term, k, WAIT, |s| s.resume.is_none() && s.cmd.is_none());
}

/// A bash with `locale`, its line in vi mode and its prompt `ps1`, that restores `k`.
fn bash_restoring(term: &Path, home: &Path, k: &str, locale: &str, ps1: &str) -> Window {
    std::fs::write(home.join(".bash_profile"), format!("PS1='{ps1}'\nset -o vi\n")).unwrap();
    let env = [("HOME", home.display().to_string()), ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()), ("TERM", "xterm-256color".into()), ("LC_ALL", locale.into())];
    Window::start_env(term, &["--restore", k, "--", "/bin/bash", "-l"], &env, &SEALED)
}

#[tokio::test]
async fn a_bash_without_utf8_gets_nothing_it_would_take_for_keys() {
    nothing_typed_in_bash("C").await;
}

/// A UTF-8 locale by its name, but no system has it: bash is in the C locale.
#[cfg(not(target_env = "musl"))]
#[tokio::test]
async fn nor_does_one_whose_locale_is_not_installed() {
    nothing_typed_in_bash("xx_XX.UTF-8").await;
}

async fn nothing_typed_in_bash(locale: &str) {
    if !Path::new("/bin/bash").is_file() {
        eprintln!("note: /bin/bash is not installed here; the test is skipped");
        return;
    }
    let (d, home) = (short_dir(), tempfile::tempdir().unwrap());
    let term = d.path().join("t");
    let k = "00000000000000aa";
    // The last byte of 不 is ESC Ctrl-M there, which runs the line.
    let mut snap = save_reported(&term, k, &["echo", "RAN", "不"], home.path());
    (snap.cmd, snap.prog) = (Some("echo RAN 不".into()), Some("echo".into()));
    saved::write(&term, &snap).unwrap();
    let mut w = bash_restoring(&term, home.path(), k, locale, "$ ");
    wait_dir(&term);
    // The prompt is known to be empty, as nothing is still to be typed.
    let end = Instant::now() + WAIT;
    while wait_status(&term, "work").await.prompt != Some(true) {
        assert!(Instant::now() < end, "never at an empty prompt: {:?}", w.output());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!w.output().contains("RAN"), "{:?}", w.output());
    assert_eq!(wait_status(&term, "work").await.prompt, Some(true));
    // It waits as if it were typed.
    let s = wait_snapshot(&term, k, WAIT, |s| s.saved != 1300);
    assert_eq!((&s.cmd, &s.prog, &s.resume), (&snap.cmd, &snap.prog, &snap.resume));
    w.type_in(b"echo O''K\r");
    w.wait_output("OK");
    wait_snapshot(&term, k, WAIT, |s| s.resume.is_none() && s.cmd.is_none());
}

#[tokio::test]
async fn the_longest_line_reaches_bash_whole() {
    if !Path::new("/bin/bash").is_file() {
        eprintln!("note: /bin/bash is not installed here; the test is skipped");
        return;
    }
    let (d, home) = (short_dir(), tempfile::tempdir().unwrap());
    let term = d.path().join("t");
    let k = "00000000000000ab";
    let out = home.path().join("out");
    // 1000 bytes, with what a shell would take from its history if the quotes did not hold.
    let start = r"printf '%s\n' 'it'\''s' '!!' ";
    let long = "x".repeat(1000 - start.len());
    save_reported(&term, k, &["printf", "%s\\n", "it's", "!!", &long], home.path());
    // The prompt takes its time behind the mark, so the line is typed while the terminal driver still collects lines.
    let mut w = bash_restoring(&term, home.path(), k, "C", "$(sleep 1)GO> ");
    let end = Instant::now() + WAIT;
    while !w.output().split_once("GO> ").is_some_and(|(_, line)| line.matches('x').count() >= long.len()) {
        assert!(Instant::now() < end, "never typed whole: {:?}", w.output());
        std::thread::sleep(Duration::from_millis(50));
    }
    w.type_in(format!(" > {}\r", out.display()).as_bytes());
    let end = Instant::now() + WAIT;
    while !std::fs::read_to_string(&out).unwrap_or_default().ends_with("x\n") {
        assert!(Instant::now() < end, "never ran: {:?}", w.output());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(std::fs::read_to_string(&out).unwrap(), format!("it's\n!!\n{long}\n"));
}

#[tokio::test]
async fn with_program_resume_off_restore_fills_the_old_command() {
    let Some((d, term, home)) = zsh_setup() else { return };
    std::fs::write(d.path().join("term.json"), r#"{"programResume":false}"#).unwrap();
    let k = "00000000000000a7";
    save_reported(&term, k, &["echo", "reported"], home.path());
    let w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output("claude --continue");
    assert!(!w.output().contains("reported"), "{:?}", w.output());
    wait_snapshot(&term, k, WAIT, |s| s.saved != 1300 && s.resume.is_none() && s.cmd.as_deref() == Some("claude"));
}

/// Whether the tests run as root, whose terminals take no reports.
fn no_reports() -> bool {
    // SAFETY: only reads who runs the test.
    let root = unsafe { libc::geteuid() } == 0;
    if root {
        eprintln!("note: root gets no token; the test is skipped");
    }
    root
}

/// What is stored after the command of a restored terminal, `reported` or the old one, reported and ended at once, while
/// another program that reported lives on. None: not tried here.
fn stored_after_the_first_died(reported: bool) -> Option<Snapshot> {
    if no_reports() {
        return None;
    }
    let (d, term, home) = zsh_setup()?;
    let (first, second, up) = (d.path().join("first"), d.path().join("second"), d.path().join("up"));
    let gone = d.path().join("gone");
    // The first ends once the second has reported as well.
    std::fs::write(&second, reporter(&["second"], &gone, &format!("echo $$ > {}; {STAY}", up.display()))).unwrap();
    let then = format!("/bin/sh {} & until [ -s {} ]; do sleep 0.1; done; echo EN''DED", second.display(), up.display());
    std::fs::write(&first, reporter(&["first"], &gone, &then)).unwrap();
    let k = "00000000000000a8";
    let line = format!("/bin/sh {}", first.display());
    // With its directory gone the reported command is not typed, but the old one.
    let cwd = if reported { home.path().to_path_buf() } else { home.path().join("later") };
    let mut snap = save_reported(&term, k, &["/bin/sh", first.to_str().unwrap()], &cwd);
    if !reported {
        snap.cmd = Some(line.clone());
        saved::write(&term, &snap).unwrap();
    }
    let mut w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output(&line);
    w.type_in(b"\r");
    w.wait_output("ENDED");
    let pid: i32 = std::fs::read_to_string(&up).unwrap().trim().parse().unwrap();
    // Longer than a record stays without its process and a change waits to be written.
    std::thread::sleep(Duration::from_secs(6));
    let (alive, s) = (process_exists(pid), saved::read(&term, k));
    unsafe { libc::kill(pid, libc::SIGHUP) };
    assert!(alive);
    Some(s.expect("a snapshot"))
}

#[test]
fn a_restored_command_that_dies_at_once_leaves_nothing_to_fill() {
    if let Some(s) = stored_after_the_first_died(true) {
        assert_eq!(s.resume, None);
    }
}

#[test]
fn an_old_command_that_dies_at_once_takes_no_other_report_along() {
    if let Some(s) = stored_after_the_first_died(false) {
        assert_eq!(s.resume.map(|r| r.argv), Some(vec!["second".to_string()]));
    }
}

#[tokio::test]
async fn two_terminals_in_one_directory_keep_their_own() {
    if no_reports() {
        return;
    }
    let d = short_dir();
    let work = d.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let start = |name: &str, argv: &[&str]| {
        let script = reporter(argv, &d.path().join(name), STAY);
        Window::start(d.path(), &["--name", name, "--cwd", work.to_str().unwrap(), "--", "/bin/sh", "-c", &script])
    };
    let one = ["claude", "--resume", "0b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4"];
    let two = ["claude", "--resume", "1b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4"];
    let _w = (start("a", &one), start("b", &two));
    for (name, argv) in [("a", one), ("b", two)] {
        let s = wait_snapshot(d.path(), &key_of(d.path(), name).await, WAIT, |s| s.resume.is_some());
        let r = s.resume.unwrap();
        assert_eq!(r.argv, argv, "{name}");
        assert_eq!(Path::new(&r.cwd.unwrap()), work.canonicalize().unwrap(), "{name}");
    }
}

#[tokio::test]
async fn a_clear_on_the_way_out_keeps_the_snapshot() {
    if no_reports() {
        return;
    }
    // How the holder is ended; none: its window closes.
    for (sig, code) in [(Some(libc::SIGTERM), 143), (Some(libc::SIGHUP), 129), (None, 129)] {
        let d = short_dir();
        let cleared = d.path().join("cleared");
        let script = reporter(&["claude", "--resume", "x"], &cleared, STAY);
        let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", &script]);
        let key = key_of(d.path(), "t").await;
        let before = wait_snapshot(d.path(), &key, WAIT, |s| s.resume.is_some());
        match sig {
            Some(sig) => {
                unsafe { libc::kill(w.pid() as i32, sig) };
            }
            None => w.close(),
        }
        assert_eq!(w.wait_exit(), code, "{sig:?}");
        assert!(cleared.exists(), "{sig:?}: the program was not given the time");
        assert_eq!(how(d.path(), &key), "signal", "{sig:?}");
        let after = saved::read(d.path(), &key).unwrap();
        assert_eq!(Snapshot { saved: before.saved, end: None, ..after }, before, "{sig:?}");
        if sig.is_some() {
            w.wait_output(":clear=1:mac=");
        }
    }
}

#[tokio::test]
async fn restore_never_answers_a_startup_question() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    // A startup file that asks before the first prompt, for longer than the 2 s an unhooked shell is given.
    std::fs::write(home.path().join(".zshrc"), "PS1='%# '\nread -k 1 'ans?[Y/n] '\necho \"GOT<$ans>\"\n").unwrap();
    let k = "00000000000000a5";
    let snap = Snapshot { v: 1, key: k.into(), name: "ask".into(), shell: "/bin/zsh".into(), cmd: Some("echo RAN".into()), prog: Some("echo".into()), started: 1, saved: 2, ..Default::default() };
    saved::write(&term, &snap).unwrap();
    let mut w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output("[Y/n]");
    std::thread::sleep(Duration::from_secs(3));
    assert!(!w.output().contains("GOT<"), "the command answered the question: {:?}", w.output());
    w.type_in(b"n");
    w.wait_output("GOT<n>");
    // Typed at the prompt that follows. Who echoes it, the terminal at once or zsh once it has drawn its prompt, differs.
    let end = Instant::now() + WAIT;
    let typed = |out: &str| Some(out.split_once("GOT<n>")?.1.split_once("133;A;rapp=1\x07")?.1.contains("echo RAN"));
    while typed(&w.output()) != Some(true) {
        assert!(Instant::now() < end, "never typed at the prompt: {:?}", w.output());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A key as new terminals get them.
fn timed(key: &str) -> bool {
    key::ok(key) && key.as_bytes().get(10) == Some(&b'T')
}

#[tokio::test]
async fn new_terminals_get_keys_with_the_time() {
    let d = short_dir();
    let secs = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let before = secs();
    let out = d.path().join("out");
    let script = format!("printf %s \"$RAPP_TERM\" > {}; sleep 30", out.display());
    let _a = Window::start(d.path(), &["--name", "a", "--", "/bin/sh", "-c", &script]);
    // Started together, most likely in one second.
    let _b = Window::start(d.path(), &["--name", "b", "--", "/bin/cat"]);
    let _c = Window::start(d.path(), &["--name", "c", "--", "/bin/cat"]);
    let keys = [key_of(d.path(), "a").await, key_of(d.path(), "b").await, key_of(d.path(), "c").await];
    assert_eq!(keys.iter().collect::<std::collections::HashSet<_>>().len(), 3, "{keys:?}");
    for k in &keys {
        assert!(timed(k) && (before..=secs() + 1).contains(&k[..10].parse().unwrap()), "{k}");
        assert!(hist::path(d.path(), k).is_file(), "{k}");
    }
    let end = Instant::now() + WAIT;
    while std::fs::read_to_string(&out).unwrap_or_default().is_empty() {
        assert!(Instant::now() < end, "the program never wrote");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(std::fs::read_to_string(&out).unwrap(), format!("term:pty:{}", keys[0]));
}

#[tokio::test]
async fn a_restored_terminal_keeps_its_key_old_or_new() {
    let d = short_dir();
    for (k, name) in [("00000000000000b5", "old"), ("1796734500T0A", "new")] {
        saved::write(d.path(), &Snapshot { v: 1, key: k.into(), name: name.into(), started: 1, saved: 2, ..Default::default() }).unwrap();
        let _w = Window::start(d.path(), &["--restore", k, "--", "/bin/cat"]);
        assert_eq!(key_of(d.path(), name).await, k);
    }
}

#[tokio::test]
async fn a_terminal_opens_though_hist_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    // Without the permission to write there, which run may give itself again.
    let d = short_dir();
    std::fs::create_dir(d.path().join("hist")).unwrap();
    std::fs::set_permissions(d.path().join("hist"), std::fs::Permissions::from_mode(0o500)).unwrap();
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let key = key_of(d.path(), "t").await;
    assert!(timed(&key), "{key}");
    // And where nothing helps.
    let d = short_dir();
    std::fs::write(d.path().join("hist"), "").unwrap();
    let mut a = Window::start(d.path(), &["--name", "a", "--", "/bin/cat"]);
    let _b = Window::start(d.path(), &["--name", "b", "--", "/bin/cat"]);
    let (ka, kb) = (key_of(d.path(), "a").await, key_of(d.path(), "b").await);
    assert!(timed(&ka) && timed(&kb) && ka != kb, "{ka} {kb}");
    a.type_in(b"still here\r");
    a.wait_output("still here");
}

#[tokio::test]
async fn restore_unknown_key_starts_fresh() {
    let d = short_dir();
    let k = "00000000000000b2";
    let _w = Window::start(d.path(), &["--restore", k, "--", "/bin/cat"]);
    let key = key_of(d.path(), "cat").await;
    assert!(key != k && saved::key_ok(&key), "{key}");
    wait_snapshot(d.path(), &key, WAIT, |_| true);
    assert!(!saved::path(d.path(), k).exists());
}

#[tokio::test]
async fn restore_of_an_unreadable_snapshot_stops_and_keeps_it() {
    if unsafe { libc::geteuid() } == 0 {
        eprintln!("note: root reads any file; the test is skipped");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let d = short_dir();
    let k = "00000000000000b3";
    let mut a = Window::start(d.path(), &["--name", "a", "--", "/bin/cat"]);
    let ka = key_of(d.path(), "a").await;
    wait_snapshot(d.path(), &ka, WAIT, |_| true);
    // The same snapshot under another key, then made unreadable: run must not start a new terminal beside it.
    let mut s = saved::read(d.path(), &ka).unwrap();
    s.key = k.into();
    saved::write(d.path(), &s).unwrap();
    a.type_in(b"\x04");
    a.wait_exit();
    let p = saved::path(d.path(), k);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut w = Window::start(d.path(), &["--restore", k, "--", "/bin/cat"]);
    assert_ne!(w.wait_exit(), 0, "{:?}", w.output());
    assert!(w.output().contains("could not be read"), "{:?}", w.output());
    assert!(p.exists());
    assert!(std::fs::read_dir(d.path().join("saved")).unwrap().count() == 2, "a's and that one, no new terminal's snapshot");
}

#[tokio::test]
async fn restore_of_a_busy_holders_key_takes_a_new_one() {
    let d = short_dir();
    // A holder (this test) too busy to answer: its socket takes connections and never replies.
    let sock = rapp_term::pty::local::socket_path(d.path(), std::process::id()).unwrap();
    std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
    let _busy = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    let k = "00000000000000b4";
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let snap = Snapshot { v: 1, key: k.into(), name: "busy".into(), pid: Some(std::process::id()), saved: now, ..Default::default() };
    saved::write(d.path(), &snap).unwrap();
    let _w = Window::start(d.path(), &["--restore", k, "--", "/bin/cat"]);
    let key = key_of(d.path(), "cat").await;
    assert!(key != k && saved::key_ok(&key), "{key}");
    assert_eq!(saved::read(d.path(), k), Some(snap), "the busy one's snapshot is its own still");
}

#[tokio::test]
async fn restore_of_a_live_key_takes_a_new_one() {
    let d = short_dir();
    let _a = Window::start(d.path(), &["--name", "a", "--", "/bin/cat"]);
    let ka = key_of(d.path(), "a").await;
    wait_snapshot(d.path(), &ka, WAIT, |_| true);
    let _b = Window::start(d.path(), &["--name", "b", "--restore", &ka, "--", "/bin/cat"]);
    let kb = key_of(d.path(), "b").await;
    assert_ne!(ka, kb);
}

#[tokio::test]
async fn a_child_killed_by_a_signal_keeps_the_snapshot() {
    let d = short_dir();
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let key = key_of(d.path(), "t").await;
    wait_snapshot(d.path(), &key, WAIT, |_| true);
    // The holder's child (cat), killed from outside: an out-of-memory kill, a shutdown that reached it first.
    let out = Command::new("/usr/bin/pgrep").args(["-P", &w.pid().to_string()]).output().unwrap();
    let child: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().expect("one child");
    unsafe { libc::kill(child, libc::SIGKILL) };
    assert_eq!(w.wait_exit(), 1);
    assert_eq!(how(d.path(), &key), "signal");
}

/// Waits until `ok` takes the state the program in `t` reported, none when it has no status.
async fn wait_ps(term: &Path, ok: impl Fn(Option<&str>) -> bool) {
    let end = Instant::now() + WAIT;
    loop {
        let ps = wait_status(term, "t").await.ps;
        if ok(ps.as_ref().map(|p| p.state.as_str())) {
            return;
        }
        assert!(Instant::now() < end, "still {ps:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_killed_program_leaves_no_question() {
    let d = short_dir();
    // A shell the hook is not for: no prompt mark ends the question.
    let mut w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh"]);
    wait_status(d.path(), "t").await;
    w.type_in(b"/bin/sh -c 'printf \"\\033]7501;state=blocked:kind=permission\\007\"; exec sleep 30'\r");
    wait_ps(d.path(), |s| s == Some("blocked")).await;
    let end = Instant::now() + WAIT;
    while wait_status(d.path(), "t").await.fg.as_deref() != Some("sleep") {
        assert!(Instant::now() < end, "sleep never came to the front");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let shell = w.children()[0];
    let out = Command::new("pgrep").args(["-P", &shell.to_string()]).output().unwrap();
    let sleep: i32 = String::from_utf8_lossy(&out.stdout).trim().parse().expect("one child");
    // Two probes with it in front change nothing; they have seen it there, which the clean-up needs.
    tokio::time::sleep(Duration::from_millis(2200)).await;
    wait_ps(d.path(), |s| s == Some("blocked")).await;
    unsafe { libc::kill(sleep, libc::SIGKILL) };
    wait_ps(d.path(), |s| s.is_none()).await;
    assert!(w.alive());
}

#[tokio::test]
async fn a_live_program_under_a_shell_without_job_control_keeps_its_question() {
    let d = short_dir();
    // `sleep` shares the group of the shell, which is all a probe sees.
    let script = "printf '\\033]7501;state=blocked:kind=permission\\007'; /bin/sleep 30; :";
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", script]);
    wait_ps(d.path(), |s| s == Some("blocked")).await;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let s = wait_status(d.path(), "t").await;
    assert_eq!((s.fg.as_deref(), s.shell, s.ps.map(|p| p.state).as_deref()), (Some("sh"), Some(true), Some("blocked")));
}

fn by(name: &str) -> By {
    By { dev: "d1".into(), term: "term:pty:00000000000000c0".into(), name: name.into() }
}

#[tokio::test]
async fn by_comes_from_the_environment_and_stays_out_of_the_program() {
    let d = short_dir();
    let out = d.path().join("out");
    let script = format!("printf %s \"${{RAPP_TERM_BY-none}}\" > {}; sleep 30", out.display());
    let env = [(by::ENV, serde_json::to_string(&by("it's")).unwrap())];
    let _w = Window::start_env(d.path(), &["--name", "t", "--", "/bin/sh", "-c", &script], &env, &[]);
    let s = wait_status(d.path(), "t").await;
    assert_eq!((s.by(), s.new_holder()), (Some(&by("it's")), true));
    let end = Instant::now() + WAIT;
    while std::fs::read_to_string(&out).unwrap_or_default().is_empty() {
        assert!(Instant::now() < end, "the program never wrote");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "none");
    let snap = wait_snapshot(d.path(), s.key.as_deref().unwrap(), WAIT, |_| true);
    assert_eq!(snap.by, Some(by("it's")));
    // One that cannot be read is none.
    let _u = Window::start_env(d.path(), &["--name", "u", "--", "/bin/cat"], &[(by::ENV, "{\"dev\":1}".into())], &[]);
    assert_eq!(wait_status(d.path(), "u").await.by(), None);
}

#[tokio::test]
async fn a_restored_terminal_keeps_by() {
    let d = short_dir();
    let env = [(by::ENV, serde_json::to_string(&by("other")).unwrap())];
    // Whoever opens it again, it is whose it was: the one that opened it, or nobody's.
    for (k, name, was) in [("00000000000000c1", "a", Some(by("boss"))), ("00000000000000c2", "b", None)] {
        let snap = Snapshot { v: 1, key: k.into(), name: name.into(), by: was.clone(), started: 1, saved: 2, ..Default::default() };
        saved::write(d.path(), &snap).unwrap();
        let _w = Window::start_env(d.path(), &["--restore", k, "--", "/bin/cat"], &env, &[]);
        wait_dir(d.path());
        let s = wait_status(d.path(), name).await;
        assert_eq!((s.key.as_deref(), s.by()), (Some(k), was.as_ref()));
        assert_eq!(wait_snapshot(d.path(), k, WAIT, |s| s.saved != 2).by, was);
    }
}

/// The terminal the Host component keeps is named `host`; it never runs a command, so a restored one is filled in like any
/// other and its shell is not at an empty prompt (the Host does not add a command behind it).
#[tokio::test]
async fn a_restored_host_terminal_is_filled_and_not_run() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000d1";
    let snap = Snapshot { name: "host".into(), ..save_reported(&term, k, &["echo", "hostcmd"], home.path()) };
    saved::write(&term, &snap).unwrap();
    let w = zsh_window(&term, home.path(), &["--restore", k]);
    w.wait_output("echo hostcmd");
    let end = Instant::now() + WAIT;
    let s = loop {
        let s = wait_status(&term, "host").await;
        if s.prompt() == Some(false) && s.resume() {
            break s;
        }
        assert!(Instant::now() < end, "never filled: {:?} {:?}", s.prompt(), s.resume());
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!((s.prompt(), s.resume()), (Some(false), true));
    // Typed, not run: no line of output of it.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(!w.output().contains("\nhostcmd"), "{:?}", w.output());
}

/// The status of `t`, waiting for a state with a `seq` over `after` that is not `working`.
async fn settled(term: &Path, after: u64) -> St {
    let end = Instant::now() + WAIT;
    loop {
        let st = wait_status(term, "t").await.st();
        if let Some(st) = st.clone().filter(|s| s.seq > after && s.state != "working") {
            return st;
        }
        assert!(Instant::now() < end, "never settled: {st:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_plain_shell_has_a_state() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let mut w = zsh_window(&term, home.path(), &["--name", "t"]);
    wait_dir(&term);
    assert_eq!(settled(&term, 0).await, St { state: "idle".into(), seq: 1 });
    w.type_in(b"echo ok\r");
    assert_eq!(settled(&term, 2).await, St { state: "done".into(), seq: 3 });
}

#[tokio::test]
async fn bash_with_a_debug_trap_saves_the_program_in_front() {
    // bash-preexec, starship: a DEBUG trap already set, so the hook reports no runs and says so.
    let Some((_d, term, _home, mut w)) = bash_window("PS1='$ '\ntrap ':' DEBUG\n") else { return };
    let key = key_of(&term, "t").await;
    w.wait_output("norun=");
    w.wait_output("\x1b]133;A");
    w.type_in(b"sleep 30\r");
    let s = wait_snapshot(&term, &key, WAIT, |s| s.cmd.is_some());
    assert_eq!((s.cmd.as_deref(), s.prog.as_deref(), s.shell.as_str()), (Some("sleep 30"), Some("sleep"), "/bin/bash"));
}

#[tokio::test]
async fn bash_hooked_never_saves_a_line_kept_out_of_history() {
    let Some((_d, term, _home, mut w)) = bash_window("PS1='$ '\nHISTCONTROL=ignorespace\n") else { return };
    let key = key_of(&term, "t").await;
    w.wait_output("\x1b]133;A");
    w.type_in(b" sleep 30\r");
    // Past the quiet time a change would be written after; the program in front is not read for a hooked bash.
    std::thread::sleep(Duration::from_secs(4));
    let s = saved::read(&term, &key).expect("a snapshot");
    assert_eq!((s.cmd, s.prog), (None, None));
}

/// The status of the `run` named `name` once `ok` holds for it.
async fn status_until(dir: &std::path::Path, name: &str, ok: impl Fn(&local::Status) -> bool) -> local::Status {
    let end = Instant::now() + WAIT;
    loop {
        let s = wait_status(dir, name).await;
        if ok(&s) {
            return s;
        }
        assert!(Instant::now() < end, "never came: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// An AI CLI in front says which model it runs on: from its arguments and its settings file at first, from the status line's
/// record of this terminal once there is one of this run (model-tier plan, segment 2).
#[tokio::test]
async fn the_ai_cli_in_front_tells_its_model() {
    use rapp_term::pty::ai::Ai;
    let d = short_dir();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".claude")).unwrap();
    std::fs::write(home.path().join(".claude/settings.json"), r#"{"modelSettings": {"claude-sonnet-5-5": {"effortLevel": "low"}}}"#).unwrap();
    // A program that goes by `claude`, with a model on its command line.
    let script = "exec -a claude /bin/sh -c 'sleep 60; :' --model claude-sonnet-5-5";
    let env = [("HOME", home.path().to_string_lossy().into_owned())];
    let _w = Window::start_env(d.path(), &["--name", "t", "--", "/bin/bash", "-c", script], &env, &["ANTHROPIC_MODEL", "CLAUDE_CODE_EFFORT_LEVEL", "CLAUDE_CONFIG_DIR"]);
    let ai = |m: &str, e: &str| Some(Ai { prog: "claude".into(), model: Some(m.into()), effort: Some(e.into()) });
    let s = status_until(d.path(), "t", |s| s.ai.is_some()).await;
    assert_eq!((s.fg.as_deref(), s.ai.clone()), (Some("claude"), ai("claude-sonnet-5-5", "low")));
    // What the status line wrote of this run wins.
    let key = s.key.clone().unwrap();
    let rec = rapp_term::pty::ai::record_path(home.path(), &key);
    std::fs::create_dir_all(rec.parent().unwrap()).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    std::fs::write(&rec, json!({"at": now, "prog": "claude", "model": "claude-opus-5-5", "effort": "high"}).to_string()).unwrap();
    status_until(d.path(), "t", |s| s.ai == ai("claude-opus-5-5", "high")).await;
}
