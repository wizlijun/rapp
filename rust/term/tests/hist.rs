#![cfg(unix)]
//! The timeline (`hist/<key>.jsonl`) that a real `rapp-term run` keeps. The programs are `sh` scripts that report their status (OSC 7501).

#[path = "common/fake.rs"]
mod fake;
#[path = "common/pty.rs"]
mod pty;

use fake::fake_bin;
use pty::{bash_window, key_of, short_dir, socket_of, wait_dir, wait_status, zsh_setup, zsh_window, Viewer, Window, WAIT};
use rapp_term::by::By;
use rapp_term::pty::saved::{self, Snapshot};
use rapp_term::pty::{hist, local};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Shell functions: `is <state>` reports it, and `take <bytes>` reads so many.
const FNS: &str = "is() { printf '\\033]7501;state=%s\\007' \"$1\"; }; take() { head -c \"$1\" >/dev/null; }; ";

fn sh(dir: &Path, script: &str) -> Window {
    Window::start(dir, &["--name", "t", "--", "/bin/sh", "-c", &format!("{FNS}{script}")])
}

/// The timeline of `key` so far, without the programs in front: when those are seen is up to the probe.
fn timeline(dir: &Path, key: &str) -> Vec<Value> {
    let lines = hist::page(dir, key, 0).map(|(l, _)| l).unwrap_or_default();
    lines.into_iter().filter(|l| l["t"] != "prog").collect()
}

/// The timeline once `ok` takes it.
async fn wait_timeline(dir: &Path, key: &str, ok: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let end = Instant::now() + WAIT;
    loop {
        let lines = timeline(dir, key);
        if ok(&lines) {
            return lines;
        }
        assert!(Instant::now() < end, "not the timeline that was waited for: {lines:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What the lines are, each in a word; input with its source and text.
fn short(lines: &[Value]) -> Vec<String> {
    let word = |l: &Value| match l["t"].as_str().unwrap() {
        "in" => format!("{} {}", l["src"].as_str().unwrap(), l["text"].as_str().unwrap_or("-")),
        "stop" => l["state"].as_str().unwrap().into(),
        "end" => format!("end {}", l["how"].as_str().unwrap()),
        t => t.into(),
    };
    lines.iter().map(word).collect()
}

/// Sends `data` as one text.
async fn say(v: &mut Viewer, data: &str, enter: bool) {
    v.send(json!({"t":"text","pane":"%0","data":data,"enter":enter})).await;
    v.until(|_, m| m["t"] == "pasted").await;
}

/// A viewer that has seen `text` on the screen. What the holder knows of the program's question is then up to date as well.
async fn viewer(dir: &Path, text: &str) -> Viewer {
    let mut v = Viewer::connect(dir, "t").await;
    v.open().await;
    v.wait_text(text, 1).await;
    v
}

/// The files of `hist/` and `saved/` that have `word` in them.
fn holding(dir: &Path, word: &str) -> Vec<String> {
    let files = ["hist", "saved"].iter().flat_map(|d| std::fs::read_dir(dir.join(d)).unwrap());
    files
        .map(|e| e.unwrap().path())
        .filter(|p| String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).contains(word))
        .map(|p| p.display().to_string())
        .collect()
}

#[tokio::test]
async fn one_text_and_the_screen_it_led_to() {
    let d = short_dir();
    let script = "printf ready; read x; is working; i=1; while [ $i -le 50 ]; do echo \"row $i\"; i=$((i+1)); \
                  [ $((i%10)) = 0 ] && sleep 0.1; done; echo the result; is done; sleep 60";
    let _w = sh(d.path(), script);
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "ready").await;
    for (data, more) in [("修一下", true), ("中文程序名", true), ("的崩溃", false)] {
        v.send(json!({"t":"text","pane":"%0","data":data,"enter":!more,"more":more})).await;
    }
    wait_timeline(d.path(), &key, |l| l.iter().any(|l| l["t"] == "stop")).await;
    // Nothing comes later.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let lines = timeline(d.path(), &key);
    assert_eq!(short(&lines), ["open", "text 修一下中文程序名的崩溃", "done"]);
    let screen = lines[2]["text"].as_str().unwrap();
    assert!(screen.ends_with("row 49\nrow 50\nthe result") && !screen.contains("row 1\n"), "{screen}");
    assert_eq!((lines[2].get("cut"), lines[2]["seq"].as_u64()), (None, Some(2)));
    let end = Instant::now() + WAIT;
    while saved::read(d.path(), &key).and_then(|s| s.first).as_deref() != Some("修一下中文程序名的崩溃") {
        assert!(Instant::now() < end, "the snapshot does not say what it was for");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The terminal's status says what it is for and when it was opened, as the list shows them.
#[tokio::test]
async fn the_list_says_what_it_is_for() {
    let d = short_dir();
    let opened = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let w = sh(d.path(), "printf ready; read x; sleep 60");
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "ready").await;
    say(&mut v, "修中文程序名崩溃", true).await;
    let end = Instant::now() + WAIT;
    while saved::read(d.path(), &key).and_then(|s| s.first).is_none() {
        assert!(Instant::now() < end, "the snapshot does not say what it was for");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (sock, token) = (socket_of(d.path(), w.pid()), local::token(d.path()).unwrap());
    let s = local::status(&sock, &token).await.unwrap();
    assert_eq!(s.first(), Some("修中文程序名崩溃"));
    assert!(s.started().abs_diff(opened) <= 5, "{} {opened}", s.started());
}

#[tokio::test]
async fn a_password_is_nowhere() {
    let d = short_dir();
    let script = "stty -echo; printf one; read x; printf two; read x; printf three; read x; printf four; read x; stty echo; printf five; read x; \
                  printf six; sleep 60";
    let mut w = sh(d.path(), script);
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "one").await;
    say(&mut v, "hunter2", true).await;
    v.wait_text("two", 1).await;
    w.type_in(b"hunter3\r");
    v.wait_text("three", 1).await;
    v.send(json!({"t":"type","pane":"%0","text":"hunter3\r"})).await;
    v.wait_text("four", 1).await;
    let (sock, token) = (socket_of(d.path(), w.pid()), local::token(d.path()).unwrap());
    local::reply(&sock, &token, &json!({"text":"hunter2","enter":true})).await.unwrap();
    v.wait_text("five", 1).await;
    say(&mut v, "shown", true).await;
    v.wait_text("six", 1).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 1).await;
    assert_eq!(short(&lines), ["open", "text shown"]);
    local::end(&sock, &token, None).await.unwrap();
    w.wait_exit();
    assert_eq!(holding(d.path(), "hunter"), [""; 0]);
    assert_eq!(saved::read(d.path(), &key).unwrap().first.as_deref(), Some("shown"));
}

/// On the other side of `ssh`, and where the program shows stars, only the words before the cursor tell.
#[tokio::test]
async fn nor_is_one_that_only_the_prompt_tells() {
    let d = short_dir();
    let script = "stty -echo -icanon min 1; printf '[sudo] password for x: '; take 8; printf '\\r\\nPassword: ***'; take 8; \
                  printf '\\r\\nuser@host $ '; take 7; printf '\\r\\n❯ '; take 7; printf '\\r\\nover'; sleep 60";
    let mut w = sh(d.path(), script);
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "password for x").await;
    say(&mut v, "hunter4", true).await;
    v.wait_text("Password: ***", 1).await;
    say(&mut v, "hunter5", true).await;
    v.wait_text("host $", 1).await;
    say(&mut v, "plain1", true).await;
    v.wait_text("❯", 1).await;
    say(&mut v, "plain2", true).await;
    v.wait_text("over", 1).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 2).await;
    assert_eq!(short(&lines), ["open", "text plain1", "text plain2"]);
    w.close();
    w.wait_exit();
    assert_eq!(holding(d.path(), "hunter"), [""; 0]);
}

/// The program shows its input again before the last piece comes.
#[tokio::test]
async fn a_text_that_was_hidden_for_one_piece_is_left_out() {
    let d = short_dir();
    let script = format!("stty -echo; printf one; while [ ! -e {}/go ]; do sleep 0.05; done; stty echo; printf two; read x; printf three; read x; sleep 60", d.path().display());
    let _w = sh(d.path(), &script);
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "one").await;
    v.send(json!({"t":"text","pane":"%0","data":"hunt","enter":false,"more":true})).await;
    // Answered, so the piece before it was taken.
    v.send(json!({"t":"keys","pane":"%0","keys":["NoSuchKey"]})).await;
    v.until(|_, m| m["t"] == "error").await;
    std::fs::write(d.path().join("go"), "").unwrap();
    v.wait_text("two", 1).await;
    say(&mut v, "er6", true).await;
    v.wait_text("three", 1).await;
    // That was about the one text.
    say(&mut v, "shown", true).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 1).await;
    assert_eq!(short(&lines), ["open", "text shown"]);
}

#[tokio::test]
async fn a_key_is_masked() {
    let d = short_dir();
    let _w = sh(d.path(), "printf ready; read x; is working; echo \"with $x\"; is blocked; sleep 60");
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "ready").await;
    say(&mut v, "用 sk-ant-REDACTED 试试", true).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 2).await;
    assert_eq!(short(&lines), ["open", "text 用 ‹密钥› 试试", "blocked"]);
    assert!(lines[2]["text"].as_str().unwrap().ends_with("with 用 ‹密钥› 试试"), "{}", lines[2]);
    assert_eq!(holding(d.path(), "sk-ant"), [""; 0]);
}

#[tokio::test]
async fn a_shell_at_its_prompt_says_the_command_itself() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    w.wait_output("\x1b]133;A;rapp=1");
    let mut v = viewer(&term, "%").await;
    say(&mut v, "echo hi", true).await;
    wait_timeline(&term, &key, |l| l.len() > 1).await;
    v.wait_text("%", 2).await;
    say(&mut v, "mysql -phunter2", true).await;
    wait_timeline(&term, &key, |l| l.len() > 2).await;
    // A program that asks: it is not the shell any more.
    v.wait_text("%", 3).await;
    say(&mut v, "cat", true).await;
    wait_timeline(&term, &key, |l| l.len() > 3).await;
    say(&mut v, "to cat", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 4).await;
    assert_eq!(short(&lines), ["open", "cmd echo hi", "cmd -", "cmd cat", "text to cat"]);
    drop(w);
    assert_eq!(holding(&term, "hunter"), [""; 0]);
    assert_eq!(saved::read(&term, &key).unwrap().first.as_deref(), Some("echo hi"));
}

/// Waits until the shell is at an empty prompt.
async fn at_prompt(dir: &Path) {
    let end = Instant::now() + WAIT;
    while wait_status(dir, "t").await.prompt() != Some(true) {
        assert!(Instant::now() < end, "never at a prompt");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// With `ignoreboth` bash's hook reports neither the same command again nor one behind a blank.
#[tokio::test]
async fn what_is_said_to_a_program_is_kept_though_its_run_was_not_reported() {
    let Some((_d, term, home, _w)) = bash_window("PS1='$ '\nHISTCONTROL=ignoreboth\n") else { return };
    let talk = home.path().join("talk");
    std::fs::write(&talk, "stty -echo -icanon min 1; printf 'box> '; head -c 6 >/dev/null; stty sane; echo over\n").unwrap();
    let key = key_of(&term, "t").await;
    let mut v = Viewer::connect(&term, "t").await;
    v.open().await;
    for (i, before) in ["", "", " "].iter().enumerate() {
        at_prompt(&term).await;
        say(&mut v, &format!("{before}sh {}", talk.display()), true).await;
        v.wait_text("box>", i + 1).await;
        say(&mut v, &format!("hello{i}"), false).await;
        v.wait_text("over", i + 1).await;
    }
    let lines = wait_timeline(&term, &key, |l| l.len() > 4).await;
    assert_eq!(short(&lines), ["open".into(), format!("cmd sh {}", talk.display()), "text hello0".into(), "text hello1".into(), "text hello2".into()]);
}

/// The next command, sent while one runs.
#[tokio::test]
async fn a_password_in_a_command_typed_ahead_is_nowhere() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    // The first one is sent before there is any prompt.
    std::fs::write(home.path().join(".zshrc"), "printf starting; sleep 1\nPS1='%# '\n").unwrap();
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "starting").await;
    say(&mut v, "mysql -phunter2", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 2).await;
    assert_eq!(short(&lines), ["open", "text -", "cmd -"]);
    at_prompt(&term).await;
    say(&mut v, "sleep 1", true).await;
    wait_timeline(&term, &key, |l| l.len() > 3).await;
    say(&mut v, "mysql -phunter3", true).await;
    say(&mut v, "K=hunter4 echo hi", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 7).await;
    assert_eq!(short(&lines)[3..], ["cmd sleep 1", "text -", "text echo hi", "cmd -", "cmd echo hi"]);
    drop(w);
    assert_eq!(holding(&term, "hunter"), [""; 0]);
    assert_eq!(saved::read(&term, &key).unwrap().first.as_deref(), Some("sleep 1"));
}

/// The second half of a line does not look like one with a password.
#[tokio::test]
async fn nor_is_one_that_is_sent_in_two_pieces() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "%").await;
    at_prompt(&term).await;
    say(&mut v, "sleep 2", true).await;
    wait_timeline(&term, &key, |l| l.len() > 1).await;
    say(&mut v, "mysql -uroot ", false).await;
    say(&mut v, "-phunter9", true).await;
    // That line has its end.
    say(&mut v, "echo hi", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 6).await;
    assert_eq!(short(&lines)[1..], ["cmd sleep 2", "text mysql -uroot", "text -", "text echo hi", "cmd -", "cmd echo hi"]);
    // The backslash has the line go on behind the Enter.
    at_prompt(&term).await;
    say(&mut v, "sleep 2", true).await;
    wait_timeline(&term, &key, |l| l.len() > 7).await;
    say(&mut v, "mysql -uroot \\", true).await;
    say(&mut v, "-phunter9", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 10).await;
    assert_eq!(short(&lines)[7..], ["cmd sleep 2", "text mysql -uroot \\", "text -", "cmd -"]);
    drop(w);
    assert_eq!(holding(&term, "hunter"), [""; 0]);
}

/// A script in `home` that works, says `over` and is done; the command that runs it.
fn stopper(home: &Path) -> String {
    let p = home.join("stop");
    std::fs::write(&p, format!("{FNS}is working; echo over; is done; sleep 0.5\n")).unwrap();
    format!("sh {}", p.display())
}

/// The screens of the stops.
fn screens(lines: &[Value]) -> Vec<String> {
    lines.iter().filter(|l| l["t"] == "stop").map(|l| l["text"].as_str().unwrap().to_string()).collect()
}

/// The commands before it are still on the screen of a program that stops, and those with a password were not kept.
#[tokio::test]
async fn a_password_in_a_command_is_not_in_the_screen_of_a_stop() {
    // The second is wrapped by zsh, the third in pieces of a few characters.
    for (cols, command) in [(80, "mysql -phunter2"), (24, "mysql -uroot -hdb.example.com -phunter2 shop"), (9, "mysql -uroot -phunter2"), (80, "K=hunter2 true"), (80, "for i in 1 2; do\nmysql \\\n-phunter2\ndone")] {
        let Some((_d, term, home)) = zsh_setup() else { return };
        let stop = stopper(home.path());
        let w = zsh_window(&term, home.path(), &["--name", "t"]);
        let key = key_of(&term, "t").await;
        w.wait_output("\x1b]133;A;rapp=1");
        w.resize(cols, 40);
        let mut v = viewer(&term, "%").await;
        for c in ["echo before", command, "history", &stop] {
            at_prompt(&term).await;
            say(&mut v, c, true).await;
        }
        let lines = wait_timeline(&term, &key, |l| !screens(l).is_empty()).await;
        let screen = screens(&lines).remove(0);
        assert!(screen.contains("echo before") && screen.contains("over") && screen.contains("‹密钥›"), "{cols}: {screen}");
        assert!(!screen.contains("hun") && !screen.contains("ter2"), "{cols}: {screen}");
        drop(w);
        assert_eq!(holding(&term, "hunter"), [""; 0]);
    }
}

/// bash reports it as one line, without the backslash and with `;` between the lines of a loop.
#[tokio::test]
async fn nor_is_one_of_several_lines_in_bash() {
    let Some((_d, term, home, _w)) = bash_window("PS1='$ '\nHISTFILE=\n") else { return };
    let stop = stopper(home.path());
    let key = key_of(&term, "t").await;
    let mut v = Viewer::connect(&term, "t").await;
    v.open().await;
    for lines in [&["true -uroot \\", "mysql -phunter2"][..], &["for i in 1 2", "do", "mysql -phunter2", "done"], &["history"], &[&stop]] {
        at_prompt(&term).await;
        // Line by line until bash has set up its editor.
        tokio::time::sleep(Duration::from_millis(300)).await;
        for l in lines {
            v.send(json!({"t":"type","pane":"%0","text":format!("{l}\r")})).await;
        }
    }
    let lines = wait_timeline(&term, &key, |l| !screens(l).is_empty()).await;
    let screen = screens(&lines).remove(0);
    assert!(screen.ends_with("over") && screen.matches("‹密钥›").count() == 4, "{screen}");
    assert_eq!(holding(&term, "hunter"), [""; 0]);
}

/// Sent while the program runs that stops, also in two pieces: the terminal shows it at once, and the shell has not seen it.
#[tokio::test]
async fn nor_is_one_that_was_typed_ahead() {
    for pieces in [&["mysql -phunter2"][..], &["mysql -uroot -p", "hunter2"], &["mysql -uroot \\\n-p", "hunter2"]] {
        let Some((_d, term, home)) = zsh_setup() else { return };
        let script = home.path().join("slow");
        std::fs::write(&script, format!("{FNS}is working; echo ready; while [ ! -e {}/go ]; do sleep 0.05; done; echo over; is done; sleep 2\n", home.path().display())).unwrap();
        let w = zsh_window(&term, home.path(), &["--name", "t"]);
        let key = key_of(&term, "t").await;
        let mut v = viewer(&term, "%").await;
        at_prompt(&term).await;
        say(&mut v, &format!("sh {}", script.display()), true).await;
        v.wait_text("ready", 1).await;
        for (n, p) in pieces.iter().enumerate() {
            say(&mut v, p, n + 1 == pieces.len()).await;
        }
        v.wait_text("hunter2", 1).await;
        std::fs::write(home.path().join("go"), "").unwrap();
        let lines = wait_timeline(&term, &key, |l| !screens(l).is_empty()).await;
        let screen = screens(&lines).remove(0);
        assert!(screen.contains("ready") && screen.ends_with("over") && screen.contains("‹密钥›"), "{pieces:?}: {screen}");
        drop(w);
        assert_eq!(holding(&term, "hunter"), [""; 0]);
    }
}

/// With a `DEBUG` trap of the user's bash's hook reports no runs, and what is sent at the prompt is all there is.
#[tokio::test]
async fn nor_is_one_in_two_pieces_at_a_prompt_that_reports_no_runs() {
    let Some((_d, term, _home, w)) = bash_window("PS1='$ '\ntrap 'X=1' DEBUG\n") else { return };
    let key = key_of(&term, "t").await;
    let mut v = Viewer::connect(&term, "t").await;
    v.open().await;
    at_prompt(&term).await;
    // Line by line until bash has set up its editor.
    tokio::time::sleep(Duration::from_millis(300)).await;
    say(&mut v, "true -uroot ", false).await;
    say(&mut v, "-phunter9", true).await;
    at_prompt(&term).await;
    say(&mut v, "echo hi", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 3).await;
    assert_eq!(short(&lines), ["open", "text true -uroot", "text -", "text echo hi"]);
    drop(w);
    assert_eq!(holding(&term, "hunter"), [""; 0]);
}

/// The hook does not mark a line that zsh filled itself as a new one, so the last run seems to go on.
#[tokio::test]
async fn nor_is_one_at_a_prompt_that_was_not_empty() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    std::fs::write(home.path().join(".zshrc"), "PS1='%# '\nprecmd() { print -z 'true; ' }\n").unwrap();
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "true;").await;
    for n in 1..3 {
        v.wait_text("true;", n).await;
        // The line is edited: the driver hands on key by key.
        tokio::time::sleep(Duration::from_millis(300)).await;
        say(&mut v, "mysql -phunter2", true).await;
        let lines = wait_timeline(&term, &key, |l| l.len() > 2 * n).await;
        assert_eq!(short(&lines)[2 * n - 1..], ["text -", "cmd -"]);
    }
    // Others keep their words: that the line is not known to be empty says nothing here.
    v.wait_text("true;", 3).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    say(&mut v, "echo hi", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 6).await;
    assert_eq!(short(&lines)[5..], ["text echo hi", "cmd true; echo hi"]);
    drop(w);
    assert_eq!(holding(&term, "hunter"), [""; 0]);
}

/// A title has the program in front looked up: another one than before.
#[tokio::test]
async fn another_program_in_front_does_not_hurry_the_screen() {
    let d = short_dir();
    let _w = sh(d.path(), "sleep 0.3; is blocked; exec /bin/bash -c 'printf \"\\033]0;title\\007\"; sleep 0.1; echo the question; sleep 60'");
    let key = key_of(d.path(), "t").await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 1).await;
    assert_eq!((short(&lines), &lines[1]["text"]), (vec!["open".to_string(), "blocked".into()], &json!("the question")));
    let all = hist::page(d.path(), &key, 0).unwrap().0;
    assert_eq!(all.iter().rev().take(2).map(|l| l["t"].as_str().unwrap()).collect::<Vec<_>>(), ["prog", "stop"]);
}

#[tokio::test]
async fn replies_are_texts_or_keys() {
    let d = short_dir();
    let w = sh(d.path(), "printf ready; exec cat");
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "ready").await;
    let (sock, token) = (socket_of(d.path(), w.pid()), local::token(d.path()).unwrap());
    local::reply(&sock, &token, &json!({"text":"one","enter":true,"keys":["x"]})).await.unwrap();
    local::say(&sock, &token, &json!({"seq":null,"text":"two","enter":true})).await.unwrap();
    local::reply(&sock, &token, &json!({"keys":["y"]})).await.unwrap();
    // Only the first key since the program stopped, whoever pressed it.
    local::say(&sock, &token, &json!({"seq":null,"enter":true})).await.unwrap();
    v.send(json!({"t":"keys","pane":"%0","keys":["z"]})).await;
    say(&mut v, "", true).await;
    say(&mut v, "three", true).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 4).await;
    assert_eq!(short(&lines), ["open", "text one", "text two", "keys -", "text three"]);
    let refused = local::reply(&sock, &token, &json!({"seq":7,"text":"no"})).await;
    assert!(refused.is_err());
    say(&mut v, "four", true).await;
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 5).await;
    assert_eq!(short(&lines)[5], "text four");
}

#[tokio::test]
async fn typing_in_the_window_is_told_after_each_stop() {
    let d = short_dir();
    let mut w = sh(d.path(), "printf one; read x; is working; is blocked; printf two; read x; is working; sleep 60");
    let key = key_of(d.path(), "t").await;
    w.wait_output("one");
    // What the window says by itself is no typing.
    w.type_in(b"\x1b[I");
    w.wait_output("^[[I");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(short(&timeline(d.path(), &key)), ["open"]);
    w.type_in(b"a");
    w.type_in(b"b\r");
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 2).await;
    assert_eq!(short(&lines), ["open", "keys -", "blocked"]);
    w.type_in(b"c\r");
    let lines = wait_timeline(d.path(), &key, |l| l.len() > 3).await;
    assert_eq!(short(&lines), ["open", "keys -", "blocked", "keys -"]);
    assert_eq!(saved::read(d.path(), &key).unwrap().first, None);
}

#[tokio::test]
async fn a_restored_terminal_goes_on_with_its_timeline() {
    let Some((_d, term, home)) = zsh_setup() else { return };
    let k = "00000000000000a1";
    let snap = Snapshot {
        v: 1,
        key: k.into(),
        name: "t".into(),
        shell: "/bin/zsh".into(),
        cmd: Some("echo RAN".into()),
        prog: Some("echo".into()),
        started: 1,
        saved: 2,
        first: Some("from before".into()),
        ..Default::default()
    };
    saved::write(&term, &snap).unwrap();
    // It has no timeline yet, as it is of an older version.
    let mut w = zsh_window(&term, home.path(), &["--restore", k]);
    wait_dir(&term);
    let _v = viewer(&term, "echo RAN").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(short(&timeline(&term, k)), ["resume"], "what was typed for the user is not from the user");
    // `echo` is no program that takes a conversation up.
    assert_eq!(timeline(&term, k)[0]["convo"], "none");
    assert_eq!(wait_status(&term, "t").await.filled.as_deref(), Some("none"));
    w.type_in(b"\r");
    let lines = wait_timeline(&term, k, |l| l.len() > 2).await;
    assert_eq!(short(&lines), ["resume", "keys -", "cmd echo RAN"]);
    w.close();
    w.wait_exit();
    assert_eq!(saved::read(&term, k).unwrap().first.as_deref(), Some("from before"));
    let _w = zsh_window(&term, home.path(), &["--restore", k]);
    let lines = wait_timeline(&term, k, |l| l.len() > 4).await;
    assert_eq!(short(&lines)[3..], ["end signal", "resume"]);
}

#[tokio::test]
async fn the_last_stop_is_kept_though_the_program_exits_at_once() {
    let d = short_dir();
    let mut w = sh(d.path(), "printf ready; read x; is working; echo last words; is done; exit 0");
    let key = key_of(d.path(), "t").await;
    let mut v = viewer(d.path(), "ready").await;
    say(&mut v, "go", true).await;
    assert_eq!(w.wait_exit(), 0);
    let lines = timeline(d.path(), &key);
    assert_eq!(short(&lines), ["open", "text go", "done", "end exited"]);
    assert!(lines[2]["text"].as_str().unwrap().ends_with("last words"), "{}", lines[2]);
}

/// What the program does on its way out is not what it stopped with.
#[tokio::test]
async fn a_terminal_that_is_ended_has_the_screen_from_before() {
    let d = short_dir();
    let mut w = sh(d.path(), "trap 'printf \"\\033[2J\"; is done; sleep 0.5; exit 0' HUP; echo my question; is blocked; while :; do sleep 0.1; done");
    let key = key_of(d.path(), "t").await;
    viewer(d.path(), "my question").await;
    let by = By { dev: "d1".into(), term: "term:pty:00000000000000c0".into(), name: "boss".into() };
    local::end(&socket_of(d.path(), w.pid()), &local::token(d.path()).unwrap(), Some(&by)).await.unwrap();
    w.wait_exit();
    w.wait_output("state=done");
    let lines = timeline(d.path(), &key);
    assert_eq!(short(&lines), ["open", "blocked", "end ended"]);
    assert_eq!((&lines[1]["text"], &lines[2]["by"]), (&json!("my question"), &serde_json::to_value(&by).unwrap()));
}

/// The files it may write are limited to a few KB: the timeline fails once it is as long, the snapshot is shorter.
#[tokio::test]
async fn a_timeline_that_cannot_be_written_any_more_holds_up_nothing() {
    let mut took = [Duration::MAX; 2];
    // The shortest of three: other work on the machine only makes it longer.
    for i in 0..6 {
        let t = full_disk(i % 2 == 1).await;
        took[i % 2] = took[i % 2].min(t);
    }
    assert!(took[1] < took[0] + Duration::from_millis(500), "{took:?}");
}

/// How long a terminal takes to end, whose timeline could not be written any more if `limited`.
async fn full_disk(limited: bool) -> Duration {
    let d = short_dir();
    let through = ["/bin/sh", "-c", if limited { "trap '' XFSZ; ulimit -f 8; exec \"$0\" \"$@\"" } else { "exec \"$0\" \"$@\"" }];
    let mut w = Window::start_through(&through, d.path(), &["--name", "t", "--", "/bin/cat"], &[], &[]);
    let key = key_of(d.path(), "t").await;
    let mut v = Viewer::connect(d.path(), "t").await;
    v.open().await;
    for i in 0..20 {
        say(&mut v, &format!("{}n{i}", "x ".repeat(400)), true).await;
        // Once as it is typed, once from cat.
        w.wait_output(&format!("n{i}\r\n"));
    }
    w.type_in(b"still here\r");
    w.wait_output("still here\r\nstill here");
    let t = Instant::now();
    w.type_in(b"\x04");
    assert_eq!(w.wait_exit(), 0);
    let took = t.elapsed();
    let size = std::fs::metadata(hist::path(d.path(), &key)).unwrap().len();
    assert!(if limited { (1000..=8192).contains(&size) } else { size > 16_000 }, "{size}");
    assert_eq!(saved::read(d.path(), &key).unwrap().end.unwrap().how, "exited");
    took
}

/// A term dir whose `term.json` is the test's own.
fn own_config() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = short_dir();
    let (term, config) = (d.path().join("t"), d.path().join("term.json"));
    (d, term, config)
}

/// What one terminal, the same each time but for the switch, sends to its window and gets from all who type.
async fn bytes_of(history: bool) -> (String, String) {
    let (d, term, config) = own_config();
    std::fs::write(config, json!({ "history": history }).to_string()).unwrap();
    let (go, got) = (d.path().join("go"), d.path().join("got"));
    // Nothing before the window has its title, which comes when the program in front was looked up.
    let script = format!(
        "{FNS}got={}; while [ ! -e {} ]; do sleep 0.05; done; \
         stty raw -echo; printf one; head -c 6 >$got; is working; echo rows; is blocked; printf two; head -c 1 >>$got; \
         is working; stty sane -echo; printf 'Password: '; read x; printf %s \"$x\" >>$got; is done; stty raw -echo; printf three; head -c 3 >>$got; \
         is idle; printf four; head -c 5 >>$got; exit 0",
        got.display(),
        go.display()
    );
    let mut w = Window::start(&term, &["--name", "t", "--", "/bin/sh", "-c", &script]);
    let key = key_of(&term, "t").await;
    let mut v = Viewer::connect(&term, "t").await;
    v.open().await;
    let (sock, token) = (socket_of(&term, w.pid()), local::token(&term).unwrap());
    w.wait_output("\x1b]0;");
    std::fs::write(go, "").unwrap();
    // In the first second, when nobody has looked at the file again.
    v.wait_text("one", 1).await;
    say(&mut v, "hello", true).await;
    v.wait_text("two", 1).await;
    w.type_in(b"y");
    v.wait_text("Password:", 1).await;
    local::reply(&sock, &token, &json!({"text":"hunter2","enter":true})).await.unwrap();
    v.wait_text("three", 1).await;
    v.send(json!({"t":"keys","pane":"%0","keys":["Up"]})).await;
    v.wait_text("four", 1).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    local::say(&sock, &token, &json!({"seq":wait_status(&term, "t").await.st.map(|s| s.seq),"text":"last","enter":true})).await.unwrap();
    assert_eq!(w.wait_exit(), 0);
    let (lines, snap) = (std::fs::read_to_string(hist::path(&term, &key)).unwrap(), saved::read(&term, &key).unwrap());
    assert_eq!((snap.end.unwrap().how.as_str(), snap.first.as_deref()), ("exited", history.then_some("hello")));
    assert_eq!(lines.is_empty(), !history, "{lines}");
    (w.last_output(), std::fs::read_to_string(got).unwrap())
}

#[tokio::test]
async fn off_changes_no_byte() {
    let (on, off) = (bytes_of(true).await, bytes_of(false).await);
    assert_eq!(on, off);
    assert_eq!(off.1, "hello\ryhunter2\x1b[Alast\r");
}

/// It may have said that nothing is to be recorded.
#[tokio::test]
async fn with_a_file_that_cannot_be_read_at_the_start_nothing_is_recorded() {
    let (_d, term, config) = own_config();
    std::fs::write(&config, r#"{"history":false"#).unwrap();
    let _w = sh(&term, "printf ready; exec cat");
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "ready").await;
    for said in ["one", "two"] {
        say(&mut v, said, true).await;
        v.wait_text(said, 2).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    assert_eq!(std::fs::read_to_string(hist::path(&term, &key)).unwrap(), "");
    std::fs::write(&config, r#"{"history":true}"#).unwrap();
    tokio::time::sleep(Duration::from_secs(2)).await;
    say(&mut v, "three", true).await;
    let lines = wait_timeline(&term, &key, |l| l.len() > 1).await;
    assert_eq!(short(&lines), ["open", "text three"]);
}

#[tokio::test]
async fn the_switch_is_for_open_terminals_too() {
    let (_d, term, config) = own_config();
    let _w = sh(&term, "printf ready; exec cat");
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "ready").await;
    say(&mut v, "one", true).await;
    wait_timeline(&term, &key, |l| l.len() > 1).await;
    // A file that cannot be read leaves it as it was.
    for (text, said) in [(r#"{"history":false}"#, "two"), ("{not json", "three"), (r#"{"history":true}"#, "four"), ("{not json", "five")] {
        std::fs::write(&config, text).unwrap();
        tokio::time::sleep(Duration::from_secs(2)).await;
        say(&mut v, said, true).await;
        v.wait_text(said, 2).await;
    }
    let lines = wait_timeline(&term, &key, |l| l.len() > 3).await;
    assert_eq!(short(&lines), ["open", "text one", "text four", "text five"]);
    assert_eq!(saved::read(&term, &key).unwrap().first.as_deref(), Some("one"));
}

/// No key could be claimed, so there is no timeline that is this terminal's.
#[tokio::test]
async fn without_a_timeline_of_its_own_none_is_made() {
    let d = short_dir();
    let hist_dir = d.path().join("hist");
    std::fs::write(&hist_dir, "").unwrap();
    let mut w = sh(d.path(), "printf ready; exec cat");
    let mut v = viewer(d.path(), "ready").await;
    std::fs::remove_file(&hist_dir).unwrap();
    std::fs::create_dir(&hist_dir).unwrap();
    say(&mut v, "hello", true).await;
    v.wait_text("hello", 2).await;
    w.type_in(b"\x04");
    w.wait_exit();
    assert_eq!(std::fs::read_dir(&hist_dir).unwrap().count(), 0);
}

/// The id the tests start claude with.
const U: &str = "6f1f3b1e-8d2a-4c1e-9a6b-2b5c7d9e0f11";

/// A zsh with the hook, its timeline switched on or off, and a fake `claude` ahead of all else in its `PATH`; and the log of that.
/// None when there is no zsh here.
fn with_claude(history: bool) -> Option<(tempfile::TempDir, PathBuf, tempfile::TempDir, Window, PathBuf)> {
    let (d, term, home) = zsh_setup()?;
    std::fs::write(d.path().join("term.json"), json!({ "history": history }).to_string()).unwrap();
    let (bin, log) = (home.path().join("bin"), home.path().join("claude.log"));
    std::fs::create_dir(&bin).unwrap();
    fake_bin(&bin, "claude", &log);
    // Behind the profile, which may put the system's directories first.
    // Without the default model's arguments (model tier spec §3, tested in shell_hook.rs): the log shows what was typed.
    std::fs::write(home.path().join(".zshrc"), format!("PS1='%# '\nPATH={}:$PATH\nunset RAPP_AI_CLAUDE RAPP_AI_CODEX RAPP_AI_AGY\n", bin.display())).unwrap();
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    Some((d, term, home, w, log))
}

/// The snapshot of `key` once `ok` takes it.
async fn wait_snapshot(dir: &Path, key: &str, ok: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let end = Instant::now() + WAIT;
    loop {
        let s = saved::read(dir, key);
        if let Some(s) = s.filter(&ok) {
            return s;
        }
        assert!(Instant::now() < end, "not the snapshot that was waited for: {:?}", saved::read(dir, key));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What the fake program got, once it has `n` lines: its arguments, then what it read.
async fn wait_log(log: &Path, n: usize) -> Vec<String> {
    let end = Instant::now() + WAIT;
    loop {
        let lines: Vec<String> = std::fs::read_to_string(log).unwrap_or_default().lines().map(String::from).collect();
        if lines.len() >= n {
            return lines;
        }
        assert!(Instant::now() < end, "the program got only {lines:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn claude_id(id: &str) -> Option<saved::Convo> {
    Some(saved::Convo { prog: "claude".into(), how: "id".into(), value: id.into() })
}

#[tokio::test]
async fn a_pinned_claude_is_in_the_snapshot() {
    let Some((_d, term, _home, _w, log)) = with_claude(true) else { return };
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "%").await;
    at_prompt(&term).await;
    say(&mut v, &format!("claude --session-id {U}"), true).await;
    let s = wait_snapshot(&term, &key, |s| s.convo.is_some()).await;
    assert_eq!((s.cmd.as_deref(), s.convo), (Some("claude"), claude_id(U)));
    assert_eq!(wait_log(&log, 1).await, [format!("--session-id {U}")], "the fake one runs");
    say(&mut v, "/clear", true).await;
    let s = wait_snapshot(&term, &key, |s| s.convo.is_none()).await;
    assert_eq!(s.cmd.as_deref(), Some("claude"));
    assert_eq!(wait_log(&log, 2).await[1], "/clear");
}

#[tokio::test]
async fn switched_off_has_no_convo() {
    let Some((_d, term, _home, _w, log)) = with_claude(false) else { return };
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "%").await;
    at_prompt(&term).await;
    say(&mut v, &format!("claude --session-id {U}"), true).await;
    wait_snapshot(&term, &key, |s| s.cmd.as_deref() == Some("claude")).await;
    assert_eq!(wait_log(&log, 1).await, [format!("--session-id {U}")]);
    // Long enough for the thread to have said so, had it been on.
    let until = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < until {
        assert_eq!(saved::read(&term, &key).unwrap().convo, None);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    say(&mut v, "/clear", true).await;
    wait_log(&log, 2).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(saved::read(&term, &key).unwrap().convo, None);
}

#[tokio::test]
async fn typed_in_the_window_voids_it() {
    let Some((_d, term, _home, mut w, log)) = with_claude(true) else { return };
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "%").await;
    at_prompt(&term).await;
    say(&mut v, &format!("claude --session-id {U}"), true).await;
    wait_snapshot(&term, &key, |s| s.convo.is_some()).await;
    say(&mut v, "hello", true).await;
    v.wait_text("got: hello", 1).await;
    let end = Instant::now() + WAIT;
    while wait_status(&term, "t").await.st.map(|s| s.state).as_deref() != Some("done") {
        assert!(Instant::now() < end, "the program never said it was done");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Said to the program, it is still that conversation.
    assert_eq!(saved::read(&term, &key).unwrap().convo, claude_id(U));
    // What is typed there is not seen: it may have been /clear.
    w.type_in(b"x");
    let s = wait_snapshot(&term, &key, |s| s.convo.is_none()).await;
    assert_eq!(s.cmd.as_deref(), Some("claude"));
    assert_eq!(wait_log(&log, 2).await, [format!("--session-id {U}"), "hello".to_string()]);
}
