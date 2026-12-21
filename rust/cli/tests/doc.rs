//! `rapp doc` against a fake service: what it sends, what it prints and how it ends.

use serde_json::{json, Value};
use std::io::{Seek, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

struct Run {
    code: i32,
    out: String,
    err: String,
}

type Asked = Arc<Mutex<Vec<Value>>>;

/// A service that answers each command with what `says` makes of it, and what it was asked.
async fn service(local: &Path, says: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Asked {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(local.join("ipc.token"), "tok\n").unwrap();
    std::fs::write(local.join("ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
    let asked = Asked::default();
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let (r, mut w) = tcp.into_split();
            let mut lines = BufReader::new(r).lines();
            lines.next_line().await.unwrap();
            let cmd: Value = serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            let r = says(&cmd);
            seen.lock().unwrap().push(cmd);
            w.write_all(format!("{r}\n").as_bytes()).await.unwrap();
        }
    });
    asked
}

async fn rapp(dir: &Path, args: &[&str], input: &str) -> Run {
    let mut stdin = tempfile::tempfile().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    stdin.rewind().unwrap();
    let o = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .arg("doc")
        .args(args)
        .current_dir(dir)
        .env("RAPP_LOCAL", dir)
        .env("RAPP_TERM", "term:pty:t")
        .env("RAPP_DOC_WAIT_MS", "1500")
        .stdin(stdin)
        .output()
        .await
        .unwrap();
    Run { code: o.status.code().unwrap_or(-1), out: String::from_utf8(o.stdout).unwrap(), err: String::from_utf8(o.stderr).unwrap() }
}

fn dir() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("a.md"), "x").unwrap();
    d
}

/// `file` as `rapp doc` hands it over: links followed, and on Windows without the `\\?\` that gives a drive.
fn real(file: &Path) -> String {
    rapp_net::res_addr::plain_drive(&std::fs::canonicalize(file).unwrap().to_string_lossy()).to_string()
}

fn list() -> Value {
    let q = |key: &str, kind: &str| json!({"key": key, "kind": kind, "quote": "q", "heading": "", "line": 1, "state": "ok", "text": "t", "status": "open", "at": 0, "asks": [], "done": false, "folded": false});
    json!({"ok": true, "note_rev": "1a2b3c4d5e", "home": "beside", "items": [q("k1", "question"), q("k2", "note")]})
}

#[tokio::test]
async fn a_changed_file_is_not_answered() {
    let d = dir();
    let asked = service(d.path(), |c| if c["cmd"] == "doc_notes" { list() } else { json!({"ok": true, "key": "k1", "state": "ok"}) }).await;
    let r = rapp(d.path(), &["reply", "a.md", "1", "--at", "ffffffff"], "yes").await;
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("重新运行 rapp doc notes"), "{}", r.err);
    assert!(asked.lock().unwrap().iter().all(|c| c["cmd"] == "doc_notes"));
    let v: Value = serde_json::from_str(&rapp(d.path(), &["notes", "a.md", "--json"], "").await.out).unwrap();
    let at = v["at"].as_str().unwrap();
    let r = rapp(d.path(), &["reply", "a.md", "1", "--at", at, "--by", "claude/1"], "yes\n\nthree\n").await;
    assert_eq!(r.code, 0, "{}", r.err);
    let c = asked.lock().unwrap().pop().unwrap();
    assert_eq!((&c["cmd"], &c["act"], &c["by"], &c["term"]), (&json!("doc_note"), &json!({"do": "reply", "key": "k1", "text": "yes\n\nthree"}), &json!("claude/1"), &json!("term:pty:t")));
    assert_eq!(c["path"], json!(real(&d.path().join("a.md"))));
    // A note needs no answer, and a key no list.
    assert_eq!(rapp(d.path(), &["reply", "a.md", "2", "--at", at], "yes").await.code, 2);
    assert_eq!(rapp(d.path(), &["reply", "a.md", "1", "--at", at], " \n").await.code, 2);
    asked.lock().unwrap().clear();
    assert_eq!(rapp(d.path(), &["done", "a.md", "2026-12-21T10:00|why", "--say", "ok"], "").await.code, 0);
    let all = asked.lock().unwrap().clone();
    assert_eq!((all.len(), &all[0]["act"]), (1, &json!({"do": "done", "key": "2026-12-21T10:00|why", "text": "ok"})));
}

#[tokio::test]
async fn an_edit_that_conflicts() {
    let d = dir();
    let asked = service(d.path(), |_| json!({"ok": false, "error": "conflict", "now": "their words\nof two lines"})).await;
    let r = rapp(d.path(), &["edit", "a.md"], r#"{"old":"a","new":"b"}"#).await;
    assert_eq!((r.code, r.out.as_str()), (2, ""));
    assert!(r.err.contains("> their words\n> of two lines"), "{}", r.err);
    let r = rapp(d.path(), &["edit", "a.md", "--json"], r#"{"old":"a","new":"b"}"#).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, &v["error"], &v["now"]), (2, &json!("conflict"), &json!("their words\nof two lines")));
    asked.lock().unwrap().clear();
    assert_eq!(rapp(d.path(), &["edit", "a.md"], "not json").await.code, 2);
    assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_busy_repository_is_waited_for() {
    let d = dir();
    let asked = service(d.path(), |_| json!({"ok": false, "error": "busy"})).await;
    let r = rapp(d.path(), &["edit", "a.md"], r#"{"old":"a","new":"b"}"#).await;
    assert_eq!(r.code, 5, "{}", r.err);
    let mids: Vec<Value> = asked.lock().unwrap().iter().map(|c| c["mid"].clone()).collect();
    assert!(mids.len() > 1 && mids.iter().all(|m| *m == mids[0]), "asked again as the same one: {mids:?}");
    let d = dir();
    let times = std::sync::atomic::AtomicU32::new(0);
    let says = move |_: &Value| if times.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 { json!({"ok": false, "error": "busy"}) } else { json!({"ok": true, "n": 4, "rev": "r"}) };
    service(d.path(), says).await;
    let r = rapp(d.path(), &["edit", "a.md"], r#"{"old":"a","new":"b"}"#).await;
    assert_eq!((r.code, r.out.trim()), (0, "改好了，现在是第 4 版"), "{}", r.err);
}

#[tokio::test]
async fn open_hands_it_over_too() {
    let d = dir();
    let asked = service(d.path(), |_| json!({"ok": true})).await;
    assert_eq!(rapp(d.path(), &["open", "a.md"], "").await.code, 0);
    let all = asked.lock().unwrap().clone();
    let path = json!(real(&d.path().join("a.md")));
    assert_eq!((&all[0]["cmd"], &all[0]["path"], &all[0]["term"]), (&json!("doc_open"), &path, &json!("term:pty:t")));
    assert_eq!((&all[1]["cmd"], &all[1]["paths"]), (&json!("res_add"), &json!([path])));
}

#[tokio::test]
async fn nobody_is_there() {
    let d = dir();
    assert_eq!(rapp(d.path(), &["ls"], "").await.code, 3);
    let r = rapp(d.path(), &["reply", "a.md", "--json"], "").await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, &v["error"]), (2, &json!("usage")));
}
