#![cfg(unix)]
//! A real `rapp-term run` put away (`park`): what it refuses, the tag it gives a program at rest, and how it ends. The programs are
//! `sh` scripts that report their status (OSC 7501).

#[path = "common/fake.rs"]
mod fake;
#[path = "common/pty.rs"]
mod pty;

use fake::{fake_agy, fake_bin_unrenamed, fake_bin_waits, fake_codex_keys};
use pty::{key_of, short_dir, socket_of, wait_dir, wait_status, zsh_setup, zsh_window, Viewer, Window, WAIT};
use rapp_term::by::By;
use rapp_term::pty::saved::{self, Snapshot};
use rapp_term::pty::{hist, local};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `is <state>` reports it.
const FNS: &str = "is() { printf '\\033]7501;state=%s\\007' \"$1\"; }; ";

/// A term dir (`<tmp>/t`) whose timeline is switched on.
fn term_dir() -> (tempfile::TempDir, PathBuf) {
    let d = short_dir();
    std::fs::write(d.path().join("term.json"), json!({ "history": true }).to_string()).unwrap();
    let term = d.path().join("t");
    (d, term)
}

fn sh(term: &Path, script: &str) -> Window {
    Window::start(term, &["--name", "t", "--", "/bin/sh", "-c", &format!("{FNS}{script}")])
}

async fn park(term: &Path, by: Option<&By>, force: bool) -> Value {
    let s = wait_status(term, "t").await;
    local::park(&socket_of(term, s.pid), &local::token(term).unwrap(), by, force).await.unwrap()
}

/// Until the state is `state`.
async fn wait_state(term: &Path, state: &str) {
    let end = Instant::now() + WAIT;
    while wait_status(term, "t").await.st.map(|s| s.state).as_deref() != Some(state) {
        assert!(Instant::now() < end, "never {state}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// How long `run` takes to be gone; it fails after `most`.
fn gone_within(w: &mut Window, since: Instant, most: Duration) -> Duration {
    while w.alive() {
        assert!(since.elapsed() < most, "still there after {most:?}");
        std::thread::sleep(Duration::from_millis(10));
    }
    since.elapsed()
}

/// The timeline of `key`, each line in a word, without the programs in front.
fn timeline(term: &Path, key: &str) -> Vec<String> {
    let lines = hist::page(term, key, 0).map(|(l, _)| l).unwrap_or_default();
    let word = |l: &Value| match l["t"].as_str().unwrap() {
        "in" => format!("{} {}", l["src"].as_str().unwrap(), l["text"].as_str().unwrap_or("-")),
        "stop" => l["state"].as_str().unwrap().into(),
        "end" => format!("end {}", l["how"].as_str().unwrap()),
        t => t.into(),
    };
    lines.iter().filter(|l| l["t"] != "prog").map(word).collect()
}

fn snapshot(term: &Path, key: &str) -> Snapshot {
    saved::read(term, key).expect("a snapshot")
}

#[tokio::test]
async fn park_refuses_a_working_program() {
    let (_d, term) = term_dir();
    let _w = sh(&term, "is working; sleep 60");
    wait_dir(&term);
    wait_state(&term, "working").await;
    let got = park(&term, None, false).await;
    assert_eq!((got["error"].as_str(), got["state"].as_str()), (Some("busy"), Some("working")), "{got}");
    // It is still there, and answers.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(wait_status(&term, "t").await.st.unwrap().state, "working");
}

#[tokio::test]
async fn force_parks_it_anyway() {
    let (_d, term) = term_dir();
    let mut w = sh(&term, "is working; sleep 60");
    let key = key_of(&term, "t").await;
    wait_state(&term, "working").await;
    let by = By { dev: "d1".into(), term: "term:pty:00000000000000c0".into(), name: "boss".into() };
    let at = Instant::now();
    let got = park(&term, Some(&by), true).await;
    assert_eq!(got, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_secs(2));
    let end = snapshot(&term, &key).end.unwrap();
    assert_eq!((end.how.as_str(), end.by.as_ref()), ("parked", Some(&by)));
    assert!(!snapshot(&term, &key).restorable());
    assert_eq!(timeline(&term, &key).last().map(String::as_str), Some("end parked"));
}

/// A zsh with the hook and a fake `codex` ahead of all else in its `PATH`, started at rest (`idle`); its key and its log.
/// None when there is no zsh here.
async fn with_codex() -> Option<(tempfile::TempDir, PathBuf, tempfile::TempDir, Window, String, PathBuf)> {
    with_codex_waits("").await
}

/// [`with_codex`] whose `codex` runs `waits` before it stops ([`fake_bin_waits`]).
async fn with_codex_waits(waits: &str) -> Option<(tempfile::TempDir, PathBuf, tempfile::TempDir, Window, String, PathBuf)> {
    with_codex_made(|bin, log| {
        fake_bin_waits(bin, "codex", log, waits);
    })
    .await
}

/// [`with_codex`] whose `codex` `make` writes into the directory it is given, with the log it is given.
async fn with_codex_made(make: impl FnOnce(&Path, &Path)) -> Option<(tempfile::TempDir, PathBuf, tempfile::TempDir, Window, String, PathBuf)> {
    with_made("codex -a on-request", make).await
}

/// [`with_codex_made`] that runs `cmd`, a program `make` wrote.
async fn with_made(cmd: &str, make: impl FnOnce(&Path, &Path)) -> Option<(tempfile::TempDir, PathBuf, tempfile::TempDir, Window, String, PathBuf)> {
    let (d, term, home) = zsh_setup()?;
    std::fs::write(d.path().join("term.json"), json!({ "history": true }).to_string()).unwrap();
    let (bin, log) = (home.path().join("bin"), home.path().join("codex.log"));
    std::fs::create_dir(&bin).unwrap();
    make(&bin, &log);
    // Without the default model's arguments (model tier spec §3, tested in shell_hook.rs): the log shows what was typed.
    std::fs::write(home.path().join(".zshrc"), format!("PS1='%# '\nPATH={}:$PATH\nunset RAPP_AI_CLAUDE RAPP_AI_CODEX RAPP_AI_AGY\n", bin.display())).unwrap();
    let w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    let mut v = viewer(&term, "%").await;
    at_prompt(&term).await;
    say(&mut v, cmd).await;
    wait_log(&log, 1).await;
    wait_state(&term, "idle").await;
    Some((d, term, home, w, key, log))
}

async fn viewer(dir: &Path, text: &str) -> Viewer {
    let mut v = Viewer::connect(dir, "t").await;
    v.open().await;
    v.wait_text(text, 1).await;
    v
}

/// Sends `data` as one text, with Enter.
async fn say(v: &mut Viewer, data: &str) {
    v.send(json!({"t":"text","pane":"%0","data":data,"enter":true})).await;
    v.until(|_, m| m["t"] == "pasted").await;
}

async fn at_prompt(dir: &Path) {
    let end = Instant::now() + WAIT;
    while wait_status(dir, "t").await.prompt() != Some(true) {
        assert!(Instant::now() < end, "never at a prompt");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// What the fake program got, once it has `n` lines: its arguments, then what it read.
async fn wait_log(log: &Path, n: usize) -> Vec<String> {
    let end = Instant::now() + WAIT;
    loop {
        let lines = read_log(log);
        if lines.len() >= n {
            return lines;
        }
        assert!(Instant::now() < end, "the program got only {lines:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn read_log(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log).unwrap_or_default().lines().map(String::from).collect()
}

fn codex_tag(value: &str) -> Option<saved::Convo> {
    Some(saved::Convo { prog: "codex".into(), how: "tag".into(), value: value.into() })
}

#[tokio::test]
async fn park_tags_a_codex_at_rest() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex().await else { return };
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    let took = gone_within(&mut w, at, Duration::from_millis(3500));
    let tag = format!("rapp-{key}");
    assert_eq!(read_log(&log), ["-a on-request".to_string(), format!("/rename {tag}")], "took {took:?}");
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", codex_tag(&tag)));
}

/// Codex reads key by key: what comes in one piece with an Enter in it is a paste, whose Enter is a new line in its box. The tag
/// goes as `rapp term send` sends a text, and the Enter that sends it on its own (验收第 1 条).
#[tokio::test]
async fn park_tags_a_codex_that_reads_keys() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex_made(|bin, log| {
        fake_codex_keys(bin, log);
    })
    .await
    else {
        return;
    };
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    let took = gone_within(&mut w, at, Duration::from_millis(4000));
    let tag = format!("rapp-{key}");
    assert_eq!(read_log(&log), ["-a on-request".to_string(), format!("/rename {tag}")], "took {took:?}: {}", w.output());
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", codex_tag(&tag)));
}

/// A tag the program does not show it took is not trusted: taken up by it, the program would find no such conversation. The
/// end waits for it no longer than 3 s, and it is taken up as the last one there.
#[tokio::test]
async fn a_tag_that_does_not_show_is_not_kept() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex_made(|bin, log| {
        fake_bin_unrenamed(bin, "codex", log);
    })
    .await
    else {
        return;
    };
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_millis(5000));
    assert_eq!(read_log(&log), ["-a on-request".to_string(), format!("/rename rapp-{key}")]);
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", None));
}

/// Antigravity takes up a conversation by its id only: the tag that took is looked up in its own list, and that id kept.
#[tokio::test]
async fn park_keeps_the_id_an_agy_tag_names() {
    let id = "5238833b-f43e-4d70-bbf0-314fda88c1a5";
    let Some((_d, term, _home, mut w, key, log)) = with_made("agy --effort low", |bin, log| {
        fake_agy(bin, log, Some(id));
    })
    .await
    else {
        return;
    };
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_millis(5000));
    assert_eq!(read_log(&log), ["--effort low".to_string(), format!("/rename rapp-{key}")]);
    let s = snapshot(&term, &key);
    let want = saved::Convo { prog: "agy".into(), how: "id".into(), value: id.into() };
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", Some(want)));
}

/// A tag the list does not show is not kept: Antigravity would open an empty conversation by it.
#[tokio::test]
async fn an_agy_tag_not_in_its_list_is_not_kept() {
    let Some((_d, term, _home, mut w, key, log)) = with_made("agy", |bin, log| {
        fake_agy(bin, log, None);
    })
    .await
    else {
        return;
    };
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    let took = gone_within(&mut w, at, Duration::from_millis(5500));
    assert_eq!(read_log(&log), [String::new(), format!("/rename rapp-{key}")]);
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", None), "took {took:?}");
}

#[tokio::test]
async fn a_second_park_at_once_is_busy() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex().await else { return };
    let at = Instant::now();
    // The first tags the conversation and waits for the program to take that in; the second comes meanwhile.
    let (a, b) = tokio::join!(park(&term, None, false), async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        park(&term, None, false).await
    });
    assert_eq!((a, b["error"].as_str()), (json!({ "ok": true }), Some("busy")));
    gone_within(&mut w, at, Duration::from_millis(3500));
    assert_eq!(read_log(&log), ["-a on-request".to_string(), format!("/rename rapp-{key}")]);
    assert_eq!(snapshot(&term, &key).end.unwrap().how, "parked");
}

#[tokio::test]
async fn park_leaves_a_draft_alone() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex().await else { return };
    w.type_in(b"ab");
    // Until the holder has it.
    let end = Instant::now() + WAIT;
    while wait_status(&term, "t").await.input == 0 || !w.output().contains("ab") {
        assert!(Instant::now() < end, "the keys never got there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_secs(2));
    assert_eq!(read_log(&log), ["-a on-request"]);
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", None));
}

/// A draft typed into the window while codex worked is in its box still after it stopped, and the stop is newer than the draft:
/// no tag goes behind it. It is put away all the same, with no handle.
#[tokio::test]
async fn park_leaves_a_draft_typed_while_it_worked_alone() {
    let waits = "case \"$line\" in slow) sleep 2;; esac\n";
    let Some((_d, term, _home, mut w, key, log)) = with_codex_waits(waits).await else { return };
    let mut v = viewer(&term, "%").await;
    say(&mut v, "slow").await;
    // What it prints once it said it works: the holder has taken that in by the time the window shows this.
    let end = Instant::now() + WAIT;
    while !w.output().contains("got: slow") {
        assert!(Instant::now() < end, "it never worked");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(v);
    w.type_in(b"zq");
    let end = Instant::now() + WAIT;
    while !w.output().contains("zq") {
        assert!(Instant::now() < end, "the keys never got there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(wait_status(&term, "t").await.st.map(|s| s.state).as_deref(), Some("working"), "typed while it worked");
    wait_state(&term, "done").await;
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_secs(2));
    assert_eq!(read_log(&log), ["-a on-request", "slow"]);
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", None));
}

#[tokio::test]
async fn park_keeps_the_users_name() {
    let Some((_d, term, _home, mut w, key, log)) = with_codex().await else { return };
    let mut v = viewer(&term, "%").await;
    say(&mut v, "/rename 修 bug 的那次").await;
    wait_log(&log, 2).await;
    wait_state(&term, "done").await;
    drop(v);
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_millis(3500));
    assert_eq!(read_log(&log), ["-a on-request", "/rename 修 bug 的那次"]);
    assert_eq!(snapshot(&term, &key).convo, codex_tag("修 bug 的那次"));
}

#[tokio::test]
async fn park_of_a_plain_shell() {
    let Some((d, term, home)) = zsh_setup() else { return };
    std::fs::write(d.path().join("term.json"), json!({ "history": true }).to_string()).unwrap();
    let mut w = zsh_window(&term, home.path(), &["--name", "t"]);
    let key = key_of(&term, "t").await;
    at_prompt(&term).await;
    let at = Instant::now();
    assert_eq!(park(&term, None, false).await, json!({ "ok": true }));
    gone_within(&mut w, at, Duration::from_secs(2));
    assert_eq!(timeline(&term, &key), ["open", "end parked"]);
    let s = snapshot(&term, &key);
    assert_eq!((s.end.unwrap().how.as_str(), s.convo), ("parked", None));
}
