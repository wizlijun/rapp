#![cfg(any(target_os = "macos", target_os = "linux"))]
//! `rapp term ls|open|send|read|wait|end` as a program in a terminal runs them (spec 2026-12-07-rapp-term-commands §9, part 1):
//! the real `rapp-cli`, service and `rapp-term`, with windows of the test's own (`common/window.rs`). What takes the real
//! Terminal, Claude Code or its sandbox is in `tasks/todo.md`.

mod common;

use common::cli_bin;
use common::term_rig::{opened, Rig};
use common::window::{kill, ID, LONG};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

/// 1. Run in the terminal A itself, not only with its id.
#[tokio::test]
async fn open_is_the_callers() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    assert_eq!(r.row(&a).await.by, "-");
    let at = r.root.display();
    let line = format!("RAPP_LOCAL='{at}/l' '{}' term open --name w -- zsh > '{at}/out'", cli_bin().display());
    let seq = r.ok(None, &["send", &a, &line]).await;
    assert_eq!(r.ok(None, &["wait", &a, "--after", seq.trim()]).await, "done\n");
    let w = r.row(&opened(&std::fs::read_to_string(r.root.join("out")).unwrap())).await;
    assert_ne!(w.id, a);
    assert_eq!((&*w.name, &*w.state, &*w.fg, &*w.cwd), ("w", "idle", "zsh", r.root.to_str().unwrap()));
    assert_eq!(w.by, format!("{ID}/{a}(a)"));
    assert_eq!(r.lines("launches"), ["1", "1"], "the app stays where it is");
}

/// 2.
#[tokio::test]
async fn a_second_w() {
    let r = Rig::start().await;
    let listen = ["--name", "w", "--", "/bin/bash", "listen.sh"];
    let (one, two) = (r.open(None, &listen).await, r.open(None, &listen).await);
    assert_ne!(one, two);
    assert_eq!((r.row(&one).await.name, r.row(&two).await.name), ("w".into(), "w-2".into()));
    let said = r.refused(None, &["send", "w", "to either"], 1).await;
    assert!(said.contains(&one) && said.contains(&two), "{said}");
    // Each has its own id, with the device or without.
    r.ok(None, &["send", &one, "to one"]).await;
    r.ok(None, &["send", &format!("{ID}/{two}"), "to two"]).await;
    let mut got = r.until_lines("got", 2).await;
    got.sort();
    assert_eq!(got, ["to one", "to two"]);
}

/// 3. One command right after the other, as the Host runs them.
#[tokio::test]
async fn echo_wait_read() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    // As with a start-up file of some size: `open` is the one to wait for it.
    r.shells_first("sleep 1");
    for n in 1..=5 {
        let w = r.open(Some(&a), &["--name", "w", "--", "zsh"]).await;
        let seq = r.ok(Some(&a), &["send", &w, &format!("echo ok-{n}")]).await;
        assert!(seq.trim().parse::<u64>().is_ok(), "round {n}: {seq:?}");
        assert_eq!(r.ok(Some(&a), &["wait", &w, "--after", seq.trim()]).await, "done\n", "round {n}");
        let text = r.ok(Some(&a), &["read", &w]).await;
        // A line of its own: the command line has the words too.
        assert!(text.lines().any(|l| l == format!("ok-{n}")), "round {n}: {text}");
        assert_eq!(r.ok(Some(&a), &["end", &w]).await, "");
    }
}

/// 4.
#[tokio::test]
async fn too_long_sends_nothing() {
    let r = Rig::start().await;
    let w = r.open(None, &["--name", "w", "--", "/bin/bash", "listen.sh"]).await;
    // Bytes count, not characters.
    for text in ["z".repeat(3001), "中".repeat(1001)] {
        let said = r.refused(None, &["send", &w, &text], 2).await;
        assert!(said.contains("3000") && said.len() < 200, "{said}");
    }
    r.ok(None, &["send", &w, "short"]).await;
    assert_eq!(r.until_lines("got", 1).await, ["short"]);
}

/// 5, with a script for Claude Code. It keeps what it gets, in order: what was refused would be before the next answer.
#[tokio::test]
async fn a_question_needs_answer() {
    let r = Rig::start().await;
    let (a, b) = (r.open(None, &["--name", "a"]).await, r.open(None, &["--name", "b"]).await);
    let (w, seq) = r.asking(&a, &[]).await;
    let before = r.row(&w).await;
    assert_eq!((&before.state, &before.seq), (&"blocked".to_string(), &seq));

    r.refused(Some(&a), &["send", &w, "plain"], 4).await;
    r.refused(Some(&a), &["send", &w, "", "--no-enter", "--keys", "Enter"], 4).await;
    let old = (seq.parse::<u64>().unwrap() - 1).to_string();
    r.refused(Some(&a), &["send", &w, "too old", "--answer", &old], 3).await;
    r.refused(Some(&b), &["send", &w, "not mine", "--answer", &seq], 5).await;
    r.refused(None, &["send", &w, "whose", "--answer", &seq], 5).await;
    // No key: a program may take the Enter behind it for a yes.
    r.refused(Some(&a), &["send", &w, "no", "--answer", &seq], 2).await;
    assert_eq!(r.row(&w).await, before, "the question stands");

    assert_eq!(r.ok(Some(&a), &["send", &w, "1", "--answer", &seq]).await, format!("{seq}\n"));
    r.refused(Some(&a), &["send", &w, "1", "--answer", &seq], 3).await;
    let next = r.next_question(&w, &seq).await;
    assert_ne!(next, seq);
    r.refused(Some(&a), &["send", &w, "yes again", "--answer", &seq], 3).await;
    r.ok(Some(&a), &["send", &w, "and yes", "--answer", &next]).await;
    assert_eq!(r.ok(None, &["wait", &w, "--after", &next]).await, "idle\n");
    assert_eq!(r.lines("got"), ["1", "and yes"]);
}

/// 6.
#[tokio::test]
async fn others_cannot_end() {
    let r = Rig::start().await;
    let (a, b) = (r.open(None, &["--name", "a"]).await, r.open(None, &["--name", "b"]).await);
    let w = r.open(Some(&a), &["--name", "w", "--", "zsh"]).await;
    let before = r.row(&w).await;
    for me in [Some(&*b), Some(&*w), None] {
        r.refused(me, &["end", &w], 5).await;
        r.refused(me, &["send", &w, "exit", "--answer", &before.seq], 5).await;
    }
    // Nobody's, so not A's either.
    r.refused(Some(&a), &["end", &b], 5).await;
    assert_eq!(r.row(&w).await, before);
    assert_eq!(r.ok(Some(&a), &["end", "w"]).await, "");
    r.until_names(&["a", "b"]).await;
    let gone = r.rapp(Some(&a), &["wait", &w]).await;
    assert_eq!((gone.code, &*gone.out), (1, "gone\n"), "{gone:?}");
}

/// 7.
#[tokio::test]
async fn the_reopened_parent_can() {
    let r = Rig::start().await;
    let (a, b) = (r.open(None, &["--name", "a"]).await, r.open(None, &["--name", "b"]).await);
    let w = r.open(Some(&a), &["--name", "w", "--", "zsh"]).await;
    r.ok(None, &["send", &a, "exit"]).await;
    r.until_names(&["b", "w"]).await;
    // A process that still has the old id is in no terminal.
    r.refused(Some(&a), &["end", &w], 5).await;
    let again = r.open(None, &["--name", "a"]).await;
    assert_ne!(again, a);
    r.refused(Some(&b), &["end", &w], 5).await;
    assert_eq!(r.row(&w).await.by, format!("{ID}/{a}(a)"));
    r.ok(Some(&again), &["end", &w]).await;
    r.until_names(&["a", "b"]).await;
}

/// 7, run in a terminal with the id of one that is gone: a program keeps the `RAPP_TERM` it was started with when it is
/// taken up again in another terminal (host send spec §4.1). It is the terminal it runs in, and no more than that one.
#[tokio::test]
async fn a_stale_rapp_term_is_the_terminal_it_runs_in() {
    let r = Rig::start().await;
    let (a, b) = (r.open(None, &["--name", "a"]).await, r.open(None, &["--name", "b"]).await);
    let w = r.open(Some(&a), &["--name", "w", "--", "zsh"]).await;
    r.ok(None, &["send", &a, "exit"]).await;
    r.until_names(&["b", "w"]).await;
    let again = r.open(None, &["--name", "a"]).await;
    // In B, whose W is not: still not B's.
    assert_eq!(end_with_id_in(&r, &b, &a, &w).await, "5");
    assert_eq!(r.row(&w).await.by, format!("{ID}/{a}(a)"));
    // In A opened again, which W is.
    assert_eq!(end_with_id_in(&r, &again, &a, &w).await, "0");
    r.until_names(&["a", "b"]).await;
}

/// The exit code of `rapp term end <w>` with `RAPP_TERM` set to `id`, typed in the terminal `at`.
async fn end_with_id_in(r: &Rig, at: &str, id: &str, w: &str) -> String {
    let root = r.root.display();
    let line = format!("RAPP_TERM='{id}' RAPP_LOCAL='{root}/l' '{}' term end '{w}'; echo $? > '{root}/out'", cli_bin().display());
    let _ = std::fs::remove_file(r.root.join("out"));
    let seq = r.ok(None, &["send", at, &line]).await;
    assert_eq!(r.ok(None, &["wait", at, "--after", seq.trim()]).await, "done\n");
    std::fs::read_to_string(r.root.join("out")).unwrap().trim().to_string()
}

/// 8.
#[tokio::test]
async fn the_ninth() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    let mut last = String::new();
    for _ in 0..8 {
        last = r.open(Some(&a), &["--name", "w"]).await;
    }
    let said = r.refused(Some(&a), &["open", "--name", "ninth"], 3).await;
    assert!(said.contains("同时在干活的不超过 8 个，常驻的不算（常驻最多 4 个）"), "{said}");
    assert_eq!((r.ls().await.len(), r.lines("launches").len()), (9, 9), "no window was opened for it");
    r.ok(Some(&a), &["end", &last]).await;
    r.open(Some(&a), &["--name", "ninth"]).await;
}

/// SF-261213-28: one opened to stay (`--keep`) is not among the 8, `ls` says so, and `keep` marks one afterwards.
#[tokio::test]
async fn kept_ones_are_not_among_the_eight() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    let mut work = Vec::new();
    for _ in 0..8 {
        work.push(r.open(Some(&a), &["--name", "w"]).await);
    }
    r.refused(Some(&a), &["open", "--name", "ninth"], 3).await;
    let mut kept = Vec::new();
    for _ in 0..4 {
        kept.push(r.open(Some(&a), &["--name", "stay", "--keep"]).await);
    }
    let said = r.refused(Some(&a), &["open", "--name", "stay", "--keep"], 3).await;
    assert!(said.contains("常驻最多 4 个"), "{said}");
    let said = r.refused(Some(&a), &["keep", &work[0]], 3).await;
    assert!(said.contains("常驻最多 4 个，没有标"), "{said}");
    let said = r.refused(None, &["keep", &kept[0], "--off"], 5).await;
    assert!(said.contains("标常驻"), "{said}");
    // What the report shows (SF-261213-28 acceptance): `cargo test --test term_cmds kept_ones -- --nocapture`.
    println!("rapp term ls:\n{}", r.ok(None, &["ls"]).await);
    println!("rapp term ls --json:\n{}", r.ok(None, &["ls", "--json"]).await);
    for row in r.ls().await {
        let want = if kept.contains(&row.id) { "常驻" } else { "-" };
        assert_eq!(row.keep, want, "{row:?}");
    }
    let json: serde_json::Value = serde_json::from_str(&r.ok(None, &["ls", "--json"]).await).unwrap();
    for t in json["terms"].as_array().unwrap() {
        assert_eq!(t["keep"] == true, kept.iter().any(|k| *k == t["id"]), "{t}");
    }
    // One kept no more: 9 at work, none ended, the next open is refused; one of the work ones kept: a place comes free.
    assert_eq!(r.ok(Some(&a), &["keep", &kept[0], "--off"]).await, format!("{ID}/{}\n", kept[0]));
    assert_eq!(r.row(&kept[0]).await.keep, "-");
    r.refused(Some(&a), &["open", "--name", "ninth"], 3).await;
    r.ok(Some(&a), &["keep", &work[0]]).await;
    assert_eq!(r.row(&work[0]).await.keep, "常驻");
    r.refused(Some(&a), &["open", "--name", "ninth"], 3).await;
    r.ok(Some(&a), &["end", &kept[1]]).await;
    r.ok(Some(&a), &["keep", &work[1]]).await;
    r.open(Some(&a), &["--name", "ninth"]).await;
}

/// 10, its second half.
#[tokio::test]
async fn without_the_service_it_is_exit_3() {
    let r = Rig::start().await;
    assert_eq!(r.ok(None, &["ls"]).await, "", "none, and it is known");
    let w = r.open(None, &["--name", "w"]).await;
    r.svc.stop();
    for args in [&["ls"][..], &["open"], &["send", &w, "x"], &["read", &w], &["wait", &w], &["end", &w]] {
        r.refused(Some(&w), args, 3).await;
        let ran = r.rapp(Some(&w), &[args, &["--json"]].concat()).await;
        let v: Value = serde_json::from_str(&ran.out).unwrap();
        assert_eq!((ran.code, &v["ok"], &v["error"]), (3, &json!(false), &json!("not_running")), "{args:?}");
    }
    assert_eq!(r.lines("launches").len(), 1);
}

/// Every file in `dir` that has one of `words` in it.
fn with_words(dir: &Path, words: &[&str], found: &mut Vec<String>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            with_words(&path, words, found);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let text = String::from_utf8_lossy(&bytes);
            found.extend(words.iter().filter(|w| text.contains(**w)).map(|w| format!("{w} in {}", path.display())));
        }
    }
}

/// 11.
#[tokio::test]
async fn the_trace_has_three_lines_and_no_words() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    let (w, seq) = r.asking(&a, &["zqrun"]).await;
    r.refused(Some(&a), &["send", &w, "zqsaid"], 4).await;
    assert!(r.ok(Some(&a), &["read", &w]).await.contains("zqshown 1"));
    r.ok(Some(&a), &["send", &w, "1", "--answer", &seq]).await;
    let next = r.next_question(&w, &seq).await;
    r.ok(Some(&a), &["send", &w, "zqanswer", "--answer", &next]).await;
    r.ok(Some(&a), &["wait", &w, "--after", &next]).await;
    r.ok(Some(&a), &["send", &w, "zqsaid"]).await;
    r.ok(Some(&a), &["end", &w]).await;

    let mut lines = r.trace();
    for l in &mut lines {
        assert!(l.as_object_mut().unwrap().remove("ts").unwrap().is_u64());
    }
    let line = |op: &str, caller: Value, term: &str| json!({"op": op, "caller": caller, "term": term, "result": "ok"});
    let me = json!({"dev": ID, "term": a});
    let of_w = |op: &str| line(op, me.clone(), &w);
    assert_eq!(lines, [line("open", Value::Null, &a), of_w("open"), of_w("answer"), of_w("answer"), of_w("end")]);

    // A terminal's snapshot has its last command, whoever typed it, and stays when it ends, with whose command that was.
    let saved = r.home().join("term/saved").join(format!("{}.json", w.strip_prefix("term:pty:").unwrap()));
    let end = Instant::now() + LONG;
    let ended = loop {
        let s: Value = serde_json::from_slice(&std::fs::read(&saved).unwrap()).unwrap();
        if s.get("end").is_some() {
            break s["end"].clone();
        }
        assert!(Instant::now() < end, "it never says how the terminal ended: {s}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!((&ended["how"], &ended["by"]), (&json!("ended"), &json!({"dev": ID, "term": a, "name": "a"})));
    // So has its timeline, with what was sent to it and what it showed. `hist` and `show` tell it, and nothing else has any of it.
    let key = w.strip_prefix("term:pty:").unwrap();
    let timeline = r.home().join("term/hist").join(format!("{key}.jsonl"));
    let hist = r.ok(Some(&a), &["hist"]).await;
    let cells: Vec<&str> = hist.trim_end_matches('\n').split('\t').collect();
    assert!(cells.len() == 6 && cells[0] == key && cells[2] == "ended" && hist.lines().count() == 1, "{hist}");
    let shown = r.ok(Some(&a), &["show", &key.to_lowercase()]).await;
    assert!(shown.contains(" in text zqanswer\n") && shown.contains("\n    zqshown 1\n"), "{shown}");
    let shown: Value = serde_json::from_str(&r.ok(None, &["show", &a, "--json"]).await).unwrap();
    assert_eq!((&shown["live"], &shown["term"]), (&json!(true), &json!(a)));
    // No keys: they stay.
    r.ok(None, &["restore", "--forget"]).await;
    assert!(saved.exists() && timeline.exists());
    assert_eq!(r.ok(None, &["restore", "--forget", &key.to_lowercase()]).await, "已删掉 1 份\n");
    assert!(!saved.exists() && !timeline.exists());
    assert_eq!(r.trace().len(), lines.len());
    r.svc.stop();
    let mut found = Vec::new();
    for dir in ["l", "devices"] {
        with_words(&r.root.join(dir), &["zqrun", "zqsaid", "zqanswer", "zqshown", "ask.sh"], &mut found);
    }
    assert_eq!(found, [""; 0]);
}

/// Ctrl-C while `open` waits: for its new terminal's prompt, for that one's first state, for its turn.
#[tokio::test]
async fn ctrl_c_during_open() {
    let r = Rig::start().await;
    let a = r.open(None, &["--name", "a"]).await;
    let hold = r.root.join("no-prompt");
    r.shells_first(&format!("while [ -e '{}' ]; do sleep 0.1; done", hold.display()));
    let run = ["open", "--name", "w", "--", "touch", "ran"];
    let interrupt = |c: &mut tokio::process::Child| {
        assert!(c.try_wait().unwrap().is_none(), "it ended by itself: too late to test anything");
        assert!(kill("-INT", &c.id().unwrap().to_string()));
    };
    let failed = |l: &Value| assert_eq!((&l["op"], &l["result"]), (&json!("open"), &json!("failed")), "{l}");

    std::fs::write(&hold, "").unwrap();
    for args in [&run[..], &run[..3]] {
        let mut open = r.command(Some(&a), args).spawn().unwrap();
        r.until_names(&["a", "w"]).await;
        let n = r.trace().len();
        interrupt(&mut open);
        assert!(!open.wait().await.unwrap().success());
        r.until_names(&["a"]).await;
        failed(&r.until_traced(n + 1).await[n]);
    }
    std::fs::remove_file(&hold).unwrap();

    // The first has the turn until its window is given up.
    let (n, windows) = (r.trace().len(), r.lines("launches").len());
    std::fs::write(r.root.join("no-window"), "").unwrap();
    let mut first = r.command(Some(&a), &["open", "--name", "first"]).spawn().unwrap();
    r.until_lines("launches", windows + 1).await;
    let mut second = r.command(Some(&a), &run).spawn().unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    interrupt(&mut second);
    assert!(!second.wait().await.unwrap().success());
    failed(&r.until_traced(n + 1).await[n]);
    assert!(first.try_wait().unwrap().is_none(), "too late to test anything");
    std::fs::remove_file(r.root.join("no-window")).unwrap();
    assert_eq!(first.wait().await.unwrap().code(), Some(3));
    r.open(Some(&a), &["--name", "third"]).await;
    r.until_names(&["a", "third"]).await;
    assert_eq!(r.lines("launches").len(), windows + 2, "none for the second");
    assert!(!r.root.join("ran").exists());
}
