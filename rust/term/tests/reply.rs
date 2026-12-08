#![cfg(unix)]
//! A `reply` on the run's local socket, with no view open.

#[path = "common/pty.rs"]
mod pty;

use pty::{short_dir, socket_of, wait_status, Viewer, Window, WAIT};
use rapp_term::pty::local::{self, Probe};
use serde_json::json;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

async fn reply(dir: &std::path::Path, pid: u32, r: serde_json::Value) -> Result<(), Probe> {
    local::reply(&socket_of(dir, pid), &local::token(dir).unwrap(), &r).await
}

#[tokio::test]
async fn reply_writes_text_then_enter_then_keys() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    reply(d.path(), s.pid, json!({"text":"abc","enter":true,"keys":["x","Enter"]})).await.unwrap();
    w.wait_output("abc\r\nx\r\n");
}

#[tokio::test]
async fn reply_keeps_window_size() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    // Someone on the Mac has it open and the window follows them.
    let mut mac = Viewer::connect(d.path(), "t").await;
    mac.open().await;
    mac.send(json!({"t":"view","pane":"%0","cols":90,"rows":20,"fit":true})).await;
    w.wait_output("\x1b[8;20;90t");
    let before = wait_status(d.path(), "t").await;
    // Past the hand-over time, so any viewer's input would now take the seat.
    tokio::time::sleep(Duration::from_millis(2200)).await;
    reply(d.path(), w.pid(), json!({"text":"hello","enter":true})).await.unwrap();
    w.wait_output("hello\r\n");
    // The Mac's view sees it as it sees any output.
    mac.wait_text("hello", 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let after = wait_status(d.path(), "t").await;
    assert_eq!((after.cols, after.rows, after.viewers), (before.cols, before.rows, 1));
    assert_eq!(w.output().matches("\x1b[8;").count(), 1, "{:?}", w.output());
    // The Mac still holds the seat: its next size is followed at once.
    mac.send(json!({"t":"view","pane":"%0","cols":80,"rows":18,"fit":true})).await;
    w.wait_output("\x1b[8;18;80t");
}

#[tokio::test]
async fn reply_with_no_viewer_never_resizes() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    reply(d.path(), s.pid, json!({"keys":["y","Enter"]})).await.unwrap();
    w.wait_output("y\r\n");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!w.output().contains("\x1b[8;"), "{:?}", w.output());
    assert_eq!(wait_status(d.path(), "t").await.viewers, 0);
}

/// A program that asks once (OSC 7501 blocked), reads one line, says it is working, then echoes.
const ASKS: &str = r#"printf '\033]7501;state=blocked:kind=permission\007'; read a; printf 'got[%s]\n' "$a"; printf '\033]7501;state=working\007'; exec cat"#;

/// `run` named `t` with `script`, in a shell by another name: what is taken for the terminal's own shell, back in front,
/// loses its question after two probes.
fn asking(dir: &std::path::Path, script: &str) -> Window {
    let sh = dir.join("asks");
    std::os::unix::fs::symlink("/bin/sh", &sh).unwrap();
    Window::start(dir, &["--name", "t", "--", sh.to_str().unwrap(), "-c", script])
}

async fn wait_ps(dir: &std::path::Path, state: &str) -> u64 {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(p) = wait_status(dir, "t").await.ps.filter(|p| p.state == state) {
            return p.seq;
        }
        assert!(Instant::now() < end, "never {state}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn reply_refuses_changed_seq() {
    let d = short_dir();
    let w = asking(d.path(), ASKS);
    let seq = wait_ps(d.path(), "blocked").await;
    let pid = w.pid();
    assert_eq!(reply(d.path(), pid, json!({"seq": seq + 7, "keys":["y","Enter"]})).await, Err(Probe::Refused("changed".into())));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!w.output().contains("got["), "{:?}", w.output());
    reply(d.path(), pid, json!({"seq": seq, "keys":["y","Enter"]})).await.unwrap();
    w.wait_output("got[y]");
    let next = wait_ps(d.path(), "working").await;
    assert!(next > seq);
    // The same card a second time: the question is gone.
    assert_eq!(reply(d.path(), pid, json!({"seq": seq, "keys":["y","Enter"]})).await, Err(Probe::Refused("changed".into())));
}

#[tokio::test]
async fn reply_refuses_after_typing() {
    let d = short_dir();
    let mut w = asking(d.path(), ASKS);
    let seq = wait_ps(d.path(), "blocked").await;
    // Typed but not yet sent: the program has not moved on, its status has not changed.
    w.type_in(b"n");
    let end = Instant::now() + WAIT;
    while wait_status(d.path(), "t").await.input == 0 {
        assert!(Instant::now() < end);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(reply(d.path(), w.pid(), json!({"seq": seq, "keys":["Enter"]})).await, Err(Probe::Refused("typed".into())));
}

/// What the window itself sends (here: it came to the front, and a click) is not typing.
#[tokio::test]
async fn a_windows_own_reports_are_not_typing() {
    for (then, want) in [("", Ok(())), ("n", Err(Probe::Refused("typed".into())))] {
        let d = short_dir();
        let mut w = asking(d.path(), ASKS);
        let seq = wait_ps(d.path(), "blocked").await;
        for (report, echo) in [("\x1b[I", "^[[I"), ("\x1b[<0;12;3M\x1b[<0;12;3m", "3m")] {
            w.type_in(report.as_bytes());
            // It reaches the program all the same.
            w.wait_output(echo);
        }
        assert_eq!(wait_status(d.path(), "t").await.input, 0);
        if !then.is_empty() {
            w.type_in(then.as_bytes());
            let end = Instant::now() + WAIT;
            while wait_status(d.path(), "t").await.input == 0 {
                assert!(Instant::now() < end);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        assert_eq!(reply(d.path(), w.pid(), json!({"seq": seq, "keys":["y","Enter"]})).await, want);
    }
}

fn now_ns() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
}

/// Run by hand: `cargo test -p rapp-term --test reply -- --ignored --nocapture`.
#[tokio::test]
#[ignore]
async fn measure_reply_to_program_latency() {
    let d = short_dir();
    let log = d.path().join("got.log");
    let prog = format!(
        "import sys,time\nf=open({:?},'a')\nfor l in iter(sys.stdin.readline,''):\n  f.write(f'{{time.time_ns()}} {{l.strip()}}\\n'); f.flush()\n",
        log.to_str().unwrap()
    );
    let w = Window::start(d.path(), &["--name", "t", "--", "/usr/bin/python3", "-u", "-c", &prog]);
    let s = wait_status(d.path(), "t").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut sent = Vec::new();
    for i in 0..50 {
        let t = now_ns();
        reply(d.path(), s.pid, json!({"text": format!("m{i}"), "enter": true})).await.unwrap();
        sent.push(t);
        let end = Instant::now() + WAIT;
        while std::fs::read_to_string(&log).unwrap_or_default().lines().count() <= i {
            assert!(Instant::now() < end, "line {i} never came");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
    let got: Vec<u128> = std::fs::read_to_string(&log).unwrap().lines().map(|l| l.split(' ').next().unwrap().parse().unwrap()).collect();
    let mut us: Vec<f64> = got.iter().zip(&sent).map(|(g, s)| (*g as f64 - *s as f64) / 1000.0).collect();
    us.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("reply→program (local socket, n={}): median {:.0} us, max {:.0} us", us.len(), us[us.len() / 2], us[us.len() - 1]);
    assert!(!w.output().contains("\x1b[8;"));
}

#[tokio::test]
async fn reply_too_long_unknown_key_and_empty() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    let long = "x".repeat(3001);
    assert_eq!(reply(d.path(), s.pid, json!({"text": long})).await, Err(Probe::Refused("too long".into())));
    assert_eq!(reply(d.path(), s.pid, json!({"keys":["Nope-Nope"]})).await, Err(Probe::Refused("unknown key".into())));
    assert_eq!(reply(d.path(), s.pid, json!({})).await, Err(Probe::Refused("empty".into())));
    assert_eq!(reply(d.path(), s.pid, json!({"text": ""})).await, Err(Probe::Refused("empty".into())));
}

// ---- `read` and `say`: what the `rapp term` commands use ----

async fn say(dir: &std::path::Path, pid: u32, s: serde_json::Value) -> Result<serde_json::Value, Probe> {
    local::say(&socket_of(dir, pid), &local::token(dir).unwrap(), &s).await
}

#[tokio::test]
async fn a_read_is_no_viewer_and_resizes_nothing() {
    let d = short_dir();
    let w = Window::start(d.path(), &["--name", "t", "--", "/bin/sh", "-c", "for i in $(seq 60); do echo L$i; done; printf '> \\033[2mghost\\033[22m\\033[3G'; exec cat"]);
    w.wait_output("ghost\x1b[22m\x1b[3G");
    let before = wait_status(d.path(), "t").await;
    let (sock, tok) = (socket_of(d.path(), before.pid), local::token(d.path()).unwrap());
    let end = Instant::now() + WAIT;
    // The window has the output a moment before the emulator.
    let p = loop {
        let p = local::read(&sock, &tok, 0).await.unwrap();
        if p["cut"] == "ghost" {
            break p;
        }
        assert!(Instant::now() < end, "{p}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!((&p["ok"], &p["st"], &p["cx"]), (&json!(true), &json!(null), &json!(2)));
    assert_eq!((&p["cols"], &p["rows"], &p["cy"]), (&json!(before.cols), &json!(before.rows), &json!(before.rows - 1)));
    let rows = |p: &serde_json::Value| p["text"].as_str().unwrap().lines().map(String::from).collect::<Vec<_>>();
    let screen = rows(&p);
    assert_eq!((screen.len(), screen.last().unwrap().as_str()), (usize::from(before.rows), ">"));
    let more = rows(&local::read(&sock, &tok, 2).await.unwrap());
    assert_eq!((more.len(), &more[2..]), (screen.len() + 2, &screen[..]));
    let after = wait_status(d.path(), "t").await;
    assert_eq!((before.viewers, after.viewers), (0, 0));
    assert_eq!((after.cols, after.rows), (before.cols, before.rows));
    assert!(!w.output().contains("\x1b[8;"), "{:?}", w.output());
}

#[tokio::test]
async fn say_answers_a_question_only_when_told_to() {
    let d = short_dir();
    let w = asking(d.path(), ASKS);
    wait_ps(d.path(), "blocked").await;
    let pid = w.pid();
    let seq = wait_status(d.path(), "t").await.st().unwrap().seq;
    let refused = |e: &str| Err(Probe::Refused(e.into()));
    assert_eq!(say(d.path(), pid, json!({"seq": seq, "text": "n", "enter": true})).await, refused("asking"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!w.output().contains("got["), "{:?}", w.output());
    let answer = json!({"seq": seq, "answer": true, "text": "y", "enter": true});
    assert_eq!(say(d.path(), pid, answer.clone()).await, Ok(json!({"ok": true, "seq": seq})));
    w.wait_output("got[y]");
    wait_ps(d.path(), "working").await;
    assert_eq!(say(d.path(), pid, answer).await, refused("changed"));
    let p = local::read(&socket_of(d.path(), pid), &local::token(d.path()).unwrap(), 0).await.unwrap();
    assert_eq!(p["st"], json!({"state": "working", "seq": seq + 1}));
}

/// An old holder answers any op it does not know with `unsupported`; the status of such a run has no reply bit.
#[tokio::test]
async fn old_holder_says_old_run() {
    let d = short_dir();
    let _w = Window::start(d.path(), &["--name", "t", "--", "/bin/cat"]);
    let s = wait_status(d.path(), "t").await;
    assert!(s.reply);
    let mut j = serde_json::to_value(&s).unwrap();
    j.as_object_mut().unwrap().remove("reply");
    assert!(!serde_json::from_value::<rapp_term::pty::local::Status>(j).unwrap().reply);
    // The unknown op itself:
    let sock = socket_of(d.path(), s.pid);
    let tok = local::token(d.path()).unwrap();
    let mut c = tokio::net::UnixStream::connect(&sock).await.unwrap();
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    c.write_all(format!("{}\n{tok}\n", json!({"op":"nope","v":1})).as_bytes()).await.unwrap();
    let mut line = String::new();
    tokio::io::BufReader::new(c).read_line(&mut line).await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&line).unwrap()["error"], "unsupported");
}

/// Two questions in the same state (so `since` stays): the second still takes a reply after the first was answered.
const ASKS_TWICE: &str = r#"printf '\033]7501;state=blocked:kind=permission:msg=b25l\007'; read a; printf 'got1[%s]\n' "$a"; printf '\033]7501;state=blocked:kind=permission:msg=dHdv\007'; read b; printf 'got2[%s]\n' "$b"; exec cat"#;

#[tokio::test]
async fn a_second_blocked_question_takes_a_reply_after_the_first_was_answered() {
    let d = short_dir();
    let w = asking(d.path(), ASKS_TWICE);
    let seq1 = wait_ps(d.path(), "blocked").await;
    let pid = w.pid();
    reply(d.path(), pid, json!({"seq": seq1, "keys":["y","Enter"]})).await.unwrap();
    w.wait_output("got1[y]");
    let end = Instant::now() + WAIT;
    let seq2 = loop {
        let p = wait_status(d.path(), "t").await.ps;
        if let Some(p) = p.filter(|p| p.seq > seq1) {
            break p.seq;
        }
        assert!(Instant::now() < end, "no second question");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    tokio::time::sleep(Duration::from_millis(20)).await;
    reply(d.path(), pid, json!({"seq": seq2, "keys":["z","Enter"]})).await.unwrap();
    w.wait_output("got2[z]");
}

// ---- `when: "prompt"`: only at an empty prompt of a hooked shell ----

/// `run` named `t` in `dir/t` with zsh (bash where there is none) and a home of its own; more arguments for `run` in `args`.
fn shell_window(dir: &std::path::Path, args: &[&str]) -> Window {
    shell_window_rc(dir, args, "PS1='$ '\n")
}

/// [`shell_window`] with `rc` as the shell's startup file.
fn shell_window_rc(dir: &std::path::Path, args: &[&str], rc: &str) -> Window {
    let shell = ["/bin/zsh", "/usr/bin/zsh", "/bin/bash"].into_iter().find(|p| std::path::Path::new(p).is_file()).unwrap();
    window_of(shell, dir, args, rc)
}

/// [`shell_window_rc`] with the shell `shell`.
fn window_of(shell: &str, dir: &std::path::Path, args: &[&str], rc: &str) -> Window {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    for f in [".zshrc", ".bash_profile"] {
        std::fs::write(home.join(f), rc).unwrap();
    }
    let env = [
        ("HOME", home.display().to_string()),
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()),
        ("TERM", "xterm-256color".into()),
    ];
    let args = [args, &["--", shell, "-l"]].concat();
    Window::start_env(&dir.join("t"), &args, &env, &["ZDOTDIR", "RAPP_ZDOTDIR", "RAPP_BASH_LOGIN"])
}

/// Waits until the run `t` says `prompt` is `want`.
async fn wait_prompt(dir: &std::path::Path, want: bool) {
    let end = Instant::now() + WAIT;
    while wait_status(dir, "t").await.prompt != Some(want) {
        assert!(Instant::now() < end, "prompt never {want}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn not_empty() -> Result<(), Probe> {
    Err(Probe::Refused("not at an empty prompt".into()))
}

#[tokio::test]
async fn prompt_is_true_only_at_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    local::ensure_dirs(&t).unwrap();
    let mut w = shell_window(d.path(), &["--name", "t"]);
    wait_prompt(&t, true).await;
    w.type_in(b"e");
    wait_prompt(&t, false).await;
    w.type_in(b"cho D-$((1+1))\r");
    w.wait_output("D-2");
    wait_prompt(&t, true).await;
    // While a program runs, and whatever it is sent.
    w.type_in(b"/bin/cat\r");
    let end = Instant::now() + WAIT;
    while wait_status(&t, "t").await.fg.as_deref() != Some("cat") {
        assert!(Instant::now() < end, "cat never came to the front");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(wait_status(&t, "t").await.prompt, Some(false));
    assert_eq!(reply(&t, w.pid(), json!({"text":"x","when":"prompt"})).await, not_empty());
    w.type_in(b"\x04");
    wait_prompt(&t, true).await;
}

#[tokio::test]
async fn a_prompt_reply_runs_at_an_empty_prompt_and_never_behind_half_a_line() {
    let d = short_dir();
    let t = d.path().join("t");
    local::ensure_dirs(&t).unwrap();
    let mut w = shell_window(d.path(), &["--name", "t"]);
    wait_prompt(&t, true).await;
    let run = json!({"text":"echo R-$((2+3))","enter":true,"when":"prompt"});
    w.type_in(b"echo H-");
    wait_prompt(&t, false).await;
    assert_eq!(reply(&t, w.pid(), run.clone()).await, not_empty());
    w.type_in(b"$((3+4))\r");
    w.wait_output("H-7");
    wait_prompt(&t, true).await;
    assert!(!w.output().contains("R-$") && !w.output().contains("R-5"), "{:?}", w.output());
    reply(&t, w.pid(), run).await.unwrap();
    w.wait_output("R-5");
}

#[tokio::test]
async fn a_shell_without_the_hook_is_never_at_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    local::ensure_dirs(&t).unwrap();
    std::fs::write(d.path().join("term.json"), r#"{"shellHook":false}"#).unwrap();
    let mut w = shell_window(d.path(), &["--name", "t"]);
    w.type_in(b"echo D-$((1+1))\r");
    w.wait_output("D-2");
    assert_eq!(wait_status(&t, "t").await.prompt, Some(false));
    assert_eq!(reply(&t, w.pid(), json!({"text":"x","when":"prompt"})).await, not_empty());
}

#[tokio::test]
async fn a_restored_command_is_not_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    local::ensure_dirs(&t).unwrap();
    let key = "00000000000000b1";
    let snap = rapp_term::pty::saved::Snapshot {
        v: 1,
        key: key.into(),
        name: "t".into(),
        cmd: Some("echo pre-typed".into()),
        started: 1,
        saved: 1,
        ..Default::default()
    };
    rapp_term::pty::saved::write(&t, &snap).unwrap();
    let mut w = shell_window(d.path(), &["--restore", key]);
    let end = Instant::now() + WAIT;
    while !w.output().contains("pre-typed") {
        assert_ne!(wait_status(&t, "t").await.prompt, Some(true), "before it was typed");
        assert!(Instant::now() < end, "never pre-typed: {:?}", w.output());
    }
    assert_eq!(wait_status(&t, "t").await.prompt, Some(false));
    assert_eq!(reply(&t, w.pid(), json!({"text":"x","when":"prompt"})).await, not_empty());
    // Run by the user: the next line is empty.
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
}

// ---- A prompt drawn again is not a new line ----

/// A zsh prompt that carries a mark of its own, as some terminal apps' integrations add, and a key that draws it again.
const MARKED: &str = r#"
PS1=$'%{\e]133;A\a%}$ '
redraw() { zle reset-prompt }
zle -N redraw
bindkey '^X^R' redraw
"#;

/// [`shell_window`] with zsh and `rc` as its .zshrc, at its first prompt; none where there is no zsh.
async fn zsh_window(d: &std::path::Path, rc: &str) -> Option<Window> {
    if !["/bin/zsh", "/usr/bin/zsh"].iter().any(|p| std::path::Path::new(p).is_file()) {
        eprintln!("note: no zsh here; this test is skipped");
        return None;
    }
    let t = d.join("t");
    local::ensure_dirs(&t).unwrap();
    let w = shell_window_rc(d, &["--name", "t"], rc);
    wait_prompt(&t, true).await;
    // The mark comes a little before the line editor, and until that runs the keys are the terminal driver's.
    w.wait_output("\x1b[?2004h");
    Some(w)
}

/// Neither says nor acts as if the line were empty.
async fn assert_filled(t: &std::path::Path, w: &Window) {
    let host = json!({"text":"echo HOST","enter":true,"when":"prompt"});
    assert_eq!(wait_status(t, "t").await.prompt, Some(false), "{:?}", w.output());
    assert_eq!(reply(t, w.pid(), host).await, not_empty());
}

/// Waits until the window has the prompt's own mark more than `n` times.
fn wait_marks(w: &Window, n: usize) {
    let end = Instant::now() + WAIT;
    while marks(w) <= n {
        assert!(Instant::now() < end, "never drawn again: {:?}", w.output());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn marks(w: &Window) -> usize {
    w.output().matches("\x1b]133;A\x07").count()
}

/// fzf's Ctrl-R: a widget in which Enter only confirms a choice, which then fills the line. An older one also runs
/// the prompt hooks, ours among them, before it draws the prompt again.
#[tokio::test]
async fn a_picked_line_is_not_an_empty_prompt() {
    for hooks in ["", "local f; for f in $precmd_functions; do $f; done"] {
        let d = short_dir();
        let t = d.path().join("t");
        let rc = format!(
            "{MARKED}pick() {{ print -n 'PICK?'; local k; read -sk 1 k; BUFFER='echo PICKED '; CURSOR=$#BUFFER; {hooks}\nzle reset-prompt }}\n\
             zle -N pick\nbindkey '^X^T' pick\n"
        );
        let Some(mut w) = zsh_window(d.path(), &rc).await else { return };
        w.type_in(b"\x18\x14");
        w.wait_output("PICK?");
        w.type_in(b"\r");
        w.wait_output("echo PICKED");
        assert_filled(&t, &w).await;
        w.type_in(b"$((1+1))\r");
        w.wait_output("PICKED 2");
        wait_prompt(&t, true).await;
        assert!(!w.output().contains("HOST"), "{:?}", w.output());
    }
}

/// The line ends in a pasted text do not end the line.
#[tokio::test]
async fn a_pasted_text_of_two_lines_is_not_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    let Some(mut w) = zsh_window(d.path(), MARKED).await else { return };
    w.type_in(b"\x1b[200~echo A-$((1+1))\recho B-$((1+2))\x1b[201~");
    w.wait_output("echo B-$((1+2))");
    let n = marks(&w);
    w.type_in(b"\x18\x12");
    wait_marks(&w, n);
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    w.wait_output("B-3");
    wait_prompt(&t, true).await;
    assert!(w.output().contains("A-2") && !w.output().contains("HOST"), "{:?}", w.output());
}

/// What zsh itself puts in a new line (`print -z`, push-line, HIST_VERIFY) is there before anyone types, and the
/// hook, which has to take it out to see it, puts it back as it was.
#[tokio::test]
async fn a_line_zsh_fills_itself_is_not_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    // A leading and a trailing space, a backslash, a line end and characters of several bytes.
    let rc = r#"PS1='$ '
put() { print -rz -- $' print -r -- \'<a\\n  \n中文 b>\' ' }
"#;
    let Some(mut w) = zsh_window(d.path(), rc).await else { return };
    w.type_in(b"put\r");
    w.wait_output("b>");
    assert_filled(&t, &w).await;
    w.type_in(b"> $HOME/out\r");
    wait_prompt(&t, true).await;
    assert_eq!(std::fs::read_to_string(d.path().join("home/out")).unwrap(), "<a\\n  \n中文 b>\n");
}

/// Two lines held back with push-line, the second an empty one, come back one prompt each, in their places.
#[tokio::test]
async fn an_empty_line_zsh_holds_back_keeps_its_place() {
    let d = short_dir();
    let t = d.path().join("t");
    let Some(mut w) = zsh_window(d.path(), "PS1='$ '\nbindkey -e\n").await else { return };
    w.type_in(b"echo PUSHED\x1bq\x1bqtrue");
    wait_prompt(&t, false).await;
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
    let run = json!({"text":"echo R-$((1+1))","enter":true,"when":"prompt"});
    reply(&t, w.pid(), run).await.unwrap();
    w.wait_output("R-2");
    assert!(!w.output().contains("PUSHEDecho"), "{:?}", w.output());
    wait_after(&w, "R-2", "echo PUSHED");
    assert_filled(&t, &w).await;
    w.type_in(b"$((1+2))\r");
    w.wait_output("PUSHED3");
    wait_prompt(&t, true).await;
}

/// Several lines waiting, an empty one among them: each comes in its turn, as it was.
#[tokio::test]
async fn lines_waiting_in_zsh_come_one_by_one_as_they_were() {
    let d = short_dir();
    let t = d.path().join("t");
    let rc = r#"PS1='$ '
put() {
  print -rz -- $'print -r -- \'3\\\\n\\\n\n x\' >> $HOME/out'
  print -rz -- ''
  print -rz -- $' print -r -- \'1\\t \' >> $HOME/out '
}
"#;
    let Some(mut w) = zsh_window(d.path(), rc).await else { return };
    let out = || std::fs::read_to_string(d.path().join("home/out")).unwrap_or_default();
    w.type_in(b"put\r");
    wait_after(&w, "7502;run;cHV0", "/out");
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
    assert_eq!(out(), "1\\t \n");
    w.type_in(b"echo E-$((1+1))\r");
    w.wait_output("E-2");
    wait_after(&w, "E-2", "/out");
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
    assert_eq!(out(), "1\\t \n3\\\\n\\\n\n x\n");
}

/// Waits until the window shows `text` after the first `mark`.
fn wait_after(w: &Window, mark: &str, text: &str) {
    wait_in_order(w, &[mark, text]);
}

/// Waits until the window shows `texts`, each somewhere after the one before.
fn wait_in_order(w: &Window, texts: &[&str]) {
    let end = Instant::now() + WAIT;
    while texts.iter().try_fold(w.output().as_str(), |rest, t| rest.split_once(t).map(|(_, after)| after)).is_none() {
        assert!(Instant::now() < end, "never {texts:?}: {:?}", w.output());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `s` without the window titles the holder sets, which can come at any time.
fn without_titles(s: &str) -> String {
    let mut parts = s.split("\x1b]0;");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, p| out + p.split_once('\x07').map_or("", |(_, rest)| rest))
}

/// [`shell_window`] with bash and `rc`; none where there is no bash.
fn bash_window(d: &std::path::Path, rc: &str) -> Option<Window> {
    if !std::path::Path::new("/bin/bash").is_file() {
        eprintln!("note: no bash here; this test is skipped");
        return None;
    }
    local::ensure_dirs(&d.join("t")).unwrap();
    // On macOS the terminal driver would take Ctrl-O.
    Some(window_of("/bin/bash", d, &["--name", "t"], &format!("PS1='$ '\nHISTFILE=\nstty discard undef\n{rc}\n")))
}

/// Types `keys` in bash at an empty prompt, once readline has drawn it.
async fn bash_line(t: &std::path::Path, w: &mut Window, keys: &str) {
    wait_prompt(t, true).await;
    let end = Instant::now() + WAIT;
    while !without_titles(&w.output()).ends_with("$ ") {
        assert!(Instant::now() < end, "{:?}", w.output());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Seen by the holder before the rest goes, so that the next wait is not for this same prompt.
    w.type_in(&keys.as_bytes()[..1]);
    wait_prompt(t, false).await;
    w.type_in(&keys.as_bytes()[1..]);
}

/// bash's Ctrl-O runs the line and puts the next one of the history in the new line, after the hook marked it.
#[tokio::test]
async fn the_line_after_ctrl_o_in_bash_is_not_an_empty_prompt() {
    let d = short_dir();
    let t = d.path().join("t");
    let Some(mut w) = bash_window(d.path(), "") else { return };
    for l in ["echo A-$((1+1))\r", "echo B-$((1+2))\r", "echo C-$((1+3))\r"] {
        bash_line(&t, &mut w, l).await;
    }
    w.wait_output("C-4");
    // Once, then twice at a time.
    bash_line(&t, &mut w, "\x1b[A\x1b[A\x1b[A\x0f").await;
    wait_in_order(&w, &["C-4", "A-2", "$ echo B-$((1+2))"]);
    assert_filled(&t, &w).await;
    w.type_in(b" D-$((1+4))\r");
    w.wait_output("B-3 D-5");
    bash_line(&t, &mut w, "echo E-$((1+5))\r").await;
    w.wait_output("E-6");
    bash_line(&t, &mut w, "\x1b[A\x1b[A\x1b[A\x0f\x0f").await;
    wait_in_order(&w, &["E-6", "B-3 D-5", "$ echo E-$((1+5))"]);
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
    assert!(!w.output().contains("HOST"), "{:?}", w.output());
}

/// Enter for a command that Ctrl-O ran is not Enter for the line that comes behind it.
#[tokio::test]
async fn an_answer_between_two_ctrl_o_does_not_empty_the_line() {
    let d = short_dir();
    let t = d.path().join("t");
    let Some(mut w) = bash_window(d.path(), "") else { return };
    bash_line(&t, &mut w, "echo A-$((1+1))\r").await;
    bash_line(&t, &mut w, "read -p Q-$((1+2))? x\r").await;
    w.wait_output("Q-3?");
    w.type_in(b"n\r");
    bash_line(&t, &mut w, "echo C-$((1+3))\r").await;
    w.wait_output("C-4");
    bash_line(&t, &mut w, "\x1b[A\x1b[A\x1b[A\x0f\x0f").await;
    wait_after(&w, "C-4", "Q-3?");
    w.type_in(b"y\r");
    wait_in_order(&w, &["C-4", "Q-3?y", "$ echo C-$((1+3))"]);
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    wait_prompt(&t, true).await;
}

/// Ctrl-O that fills no line: the terminal driver takes it (macOS, unless told not to), or the shell is zsh, whose hook
/// sees the new line itself. The next command's prompt is empty, however often the key was pressed.
#[tokio::test]
async fn ctrl_o_that_fills_nothing_does_not_count() {
    if cfg!(target_os = "macos") {
        let d = short_dir();
        let t = d.path().join("t");
        let Some(mut w) = bash_window(d.path(), "stty discard '^O'") else { return };
        bash_line(&t, &mut w, " \x0f\x0f\x0f").await;
        w.type_in(b"echo A-$((1+1))\r");
        w.wait_output("A-2");
        wait_prompt(&t, true).await;
    }
    let d = short_dir();
    let t = d.path().join("t");
    let Some(mut w) = zsh_window(d.path(), "bindkey -e").await else { return };
    w.type_in(b"echo B-$((1+2))\recho C-$((1+3))\r");
    w.wait_output("C-4");
    wait_prompt(&t, true).await;
    wait_after(&w, "C-4", "\x1b[?2004h");
    // Runs the first, and has the second in the new line.
    w.type_in(b"\x10\x10\x0f");
    wait_in_order(&w, &["C-4", "B-3", "echo C-$((1+3))", "\x1b[?2004h"]);
    assert_filled(&t, &w).await;
    w.type_in(b"\r");
    wait_in_order(&w, &["C-4", "B-3", "C-4"]);
    wait_prompt(&t, true).await;
}

/// In a program the key is the program's (Claude Code has one), also when bash did not report the run: the same line
/// again with HISTCONTROL=ignoreboth, a DEBUG trap of the user's own, a line kept out of the history.
#[tokio::test]
async fn ctrl_o_in_a_program_leaves_the_next_prompt_empty() {
    for rc in ["", "HISTCONTROL=ignoreboth", "trap 'X=1' DEBUG", "HISTIGNORE='*sh*'"] {
        let d = short_dir();
        let t = d.path().join("t");
        let Some(mut w) = bash_window(d.path(), rc) else { return };
        for n in 1..=2 {
            bash_line(&t, &mut w, "/bin/sh -c 'echo U-$((1+1)); read x'\r").await;
            let end = Instant::now() + WAIT;
            while w.output().matches("U-2").count() < n {
                assert!(Instant::now() < end, "{rc}: {:?}", w.output());
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // At once: the once-a-second look at who is in front need not have seen the program yet.
            w.type_in(b"\x0f");
            tokio::time::sleep(Duration::from_millis(50)).await;
            w.type_in(b"\r");
            eprintln!("{rc:?}, run {n}");
            wait_prompt(&t, true).await;
        }
    }
}

// ---- Typed before the prompt was there ----

/// Waits until `prog` is in front.
async fn wait_fg(t: &std::path::Path, prog: &str) {
    let end = Instant::now() + WAIT;
    while wait_status(t, "t").await.fg.as_deref() != Some(prog) {
        assert!(Instant::now() < end, "{prog} never came to the front");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// zsh and bash windows with `rc` after a plain prompt, those that are here.
fn both_shells(rc: &str) -> Vec<(tempfile::TempDir, Window)> {
    let shells = ["/bin/zsh", "/bin/bash"].into_iter().filter(|s| std::path::Path::new(s).is_file());
    let window = |s| {
        let d = short_dir();
        local::ensure_dirs(&d.path().join("t")).unwrap();
        let w = window_of(s, d.path(), &["--name", "t"], &format!("PS1='$ '\nHISTFILE=\n{rc}\n"));
        (d, w)
    };
    shells.map(window).collect()
}

/// Half a line typed while a command runs is in the next line; that line run, the one after it is empty again.
#[tokio::test]
async fn half_a_line_typed_ahead_is_not_an_empty_prompt() {
    // (typed at the prompt, typed once sleep runs, what is then left in the line)
    for (line, ahead, left) in [
        ("sleep 2\r", &["echo "][..], "$ echo "),
        ("sleep 2\r", &["ec", "ho "], "$ echo "),
        ("sleep 2\r", &["echo A-$((1+1))\recho "], "$ echo "),
        // In one write: the shell still reads key by key when it comes.
        ("sleep 2\recho ", &[], "$ echo "),
    ] {
        for (d, mut w) in both_shells("") {
            let t = d.path().join("t");
            wait_prompt(&t, true).await;
            w.type_in(line.as_bytes());
            wait_fg(&t, "sleep").await;
            for a in ahead {
                w.type_in(a.as_bytes());
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let end = Instant::now() + WAIT;
            while wait_status(&t, "t").await.fg.as_deref() == Some("sleep") || !plain(&w).ends_with(left) {
                assert!(Instant::now() < end, "{line:?} {ahead:?}: {:?}", w.output());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            assert_filled(&t, &w).await;
            w.type_in(b"B-$((1+2))\r");
            w.wait_output("B-3");
            wait_prompt(&t, true).await;
            assert!(!w.output().contains("HOST"), "{:?}", w.output());
        }
    }
}

/// What the window shows, without escape sequences and what a backspace went back over.
fn plain(w: &Window) -> String {
    let out = without_titles(&w.output());
    let mut shown = String::new();
    let mut rest = out.as_str();
    while let Some((before, seq)) = rest.split_once('\x1b') {
        shown += before;
        let end = match seq.as_bytes().first() {
            Some(b']') => seq.find('\x07'),
            _ => seq.char_indices().skip(1).find(|(_, c)| c.is_ascii_alphabetic()).map(|(i, _)| i),
        };
        rest = end.map_or("", |i| &seq[i + 1..]);
    }
    let mut out = String::new();
    for c in (shown + rest).chars() {
        if c == '\x08' {
            out.pop();
        } else {
            out.push(c);
        }
    }
    out
}

/// Before the shell's first prompt too.
#[tokio::test]
async fn typed_while_the_shell_starts_is_not_an_empty_prompt() {
    for (d, mut w) in both_shells("echo UP-$((1+1)); sleep 1") {
        let t = d.path().join("t");
        w.wait_output("UP-2");
        w.type_in(b"echo ");
        let end = Instant::now() + WAIT;
        while !plain(&w).ends_with("$ echo ") {
            assert!(Instant::now() < end, "{:?}", w.output());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_filled(&t, &w).await;
        w.type_in(b"B-$((1+2))\r");
        w.wait_output("B-3");
        wait_prompt(&t, true).await;
    }
}

/// Whole lines, a dropped one, and the keys that stop a command leave nothing behind.
#[tokio::test]
async fn nothing_left_typed_ahead_is_an_empty_prompt() {
    for (keys, shows) in [
        (&["echo A-$((1+1))\r"][..], "A-2"),
        (&["echo A-", "$((1+1))", "\r"], "A-2"),
        (&["half", "\x15"], ""),
        (&["half\x03"], ""),
        (&["half", "\x03"], ""),
        (&["\x1a"], ""),
        (&["\x1c"], ""),
    ] {
        for (d, mut w) in both_shells("") {
            let t = d.path().join("t");
            wait_prompt(&t, true).await;
            w.type_in(b"sleep 2\r");
            wait_fg(&t, "sleep").await;
            for k in keys {
                w.type_in(k.as_bytes());
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            w.wait_output(shows);
            eprintln!("{keys:?}");
            wait_prompt(&t, true).await;
        }
    }
}

/// The Host can always be started again after it ran as Claude Code does, whatever was typed: while it was starting,
/// into it, sent or not; and whatever the window answered it once it was gone.
#[tokio::test]
async fn a_program_that_reads_keys_leaves_an_empty_prompt() {
    // Like Claude Code: the terminal as it was for a moment, then key by key until a `q`.
    let prog = "echo W-$((1+1)); sleep 1; s=$(stty -g); stty raw -echo; echo UP-$((1+2)); \
                while [ \"$(dd bs=1 count=1 2>/dev/null)\" != q ]; do :; done; stty \"$s\"; echo OUT-$((1+3)); sleep 1";
    for end in ["q", "\x03q", "\x1b[200~two\rlines\x1b[201~q"] {
        // The prompt takes a while to draw, after the hook's mark: its first key comes before the line editor.
        for (d, mut w) in both_shells("setopt prompt_subst 2>/dev/null; PS1='$(sleep 0.5)$ '") {
            let t = d.path().join("t");
            std::fs::write(d.path().join("home/p.sh"), prog).unwrap();
            wait_prompt(&t, true).await;
            w.type_in(b"/");
            wait_prompt(&t, false).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            w.type_in(b"bin/sh p.sh\r");
            w.wait_output("W-2");
            w.type_in(b"hel");
            w.wait_output("UP-3");
            w.type_in(b"lo\r");
            tokio::time::sleep(Duration::from_millis(100)).await;
            w.type_in(b"not sent");
            tokio::time::sleep(Duration::from_millis(100)).await;
            w.type_in(end.as_bytes());
            w.wait_output("OUT-4");
            w.type_in(b"\x1b[I");
            w.type_in(b"\x1b[?62;22c");
            eprintln!("{end:?}");
            wait_prompt(&t, true).await;
        }
    }
}
