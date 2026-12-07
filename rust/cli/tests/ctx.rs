//! `rapp ctx` as a process, with its data in a temp dir, a fake service IPC and a fake center service.

use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| panic!("{e}: {} / {}", self.stdout, self.stderr))
    }
}

async fn ctx(home: &Path, cwd: &Path, args: &[&str]) -> Run {
    let o = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .arg("ctx")
        .args(args)
        .current_dir(cwd)
        .env("RAPP_HOME", home)
        .env("RAPP_LOCAL", home.join("local"))
        .stdin(Stdio::null())
        .output()
        .await
        .unwrap();
    Run {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).into(),
        stderr: String::from_utf8_lossy(&o.stderr).into(),
    }
}

/// A data dir whose own copy of the projects has `hemory`; no service answers.
fn home() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("local")).unwrap();
    std::fs::create_dir_all(t.path().join("shared")).unwrap();
    std::fs::write(t.path().join("shared/workspace.json"), r#"{"projects":[{"id":"abcd1234","name":"hemory"}]}"#).unwrap();
    t
}

/// A fake service whose `state` names `url` as the center service.
async fn service(home: &Path, url: Option<String>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(home.join("local/ipc.token"), "tok\n").unwrap();
    std::fs::write(home.join("local/ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let (r, mut w) = tcp.into_split();
            let mut lines = BufReader::new(r).lines();
            let _ = lines.next_line().await;
            let _ = lines.next_line().await;
            let _ = w.write_all(format!("{}\n", json!({"ok": true, "url": url})).as_bytes()).await;
        }
    });
}

/// A center service that has no documents, or (`answers` false) hangs up on everyone. Counts the connections.
async fn center(answers: bool) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let count = Arc::new(AtomicUsize::new(0));
    let n = count.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            n.fetch_add(1, Ordering::SeqCst);
            if !answers {
                continue;
            }
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).await;
            let body = r#"{"at":0,"data":null}"#;
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}", body.len()).as_bytes()).await;
        }
    });
    (url, count)
}

fn repo(dir: &Path) {
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    std::fs::write(dir.join(".git/config"), "[remote \"origin\"]\n\turl = git@h:a/v.git\n").unwrap();
}

#[tokio::test]
async fn here_does_not_echo_an_address_given_as_the_directory() {
    let h = home();
    for addr in ["https://bruce:hunter2@github.com/a/b.git", "https://ghp_hunter2@github.com/a/b.git"] {
        let r = ctx(h.path(), h.path(), &["here", "hemory", addr]).await;
        assert_eq!(r.code, 1);
        assert!(r.stderr.contains("--repo") && !r.stderr.contains("hunter2"), "{}", r.stderr);
        let r = ctx(h.path(), h.path(), &["here", "hemory", addr, "--json"]).await;
        assert!(!r.stdout.contains("hunter2") && !r.stderr.contains("hunter2"), "{}", r.stdout);
        assert_eq!(r.json()["error"], "failed");
    }
}

#[tokio::test]
async fn nothing_is_called_missing_when_nobody_could_be_asked() {
    let (down, _) = center(false).await;
    for (url, reason) in [(None, "本机的 rApp 服务没有在运行"), (Some(None), "没有在用中心服务"), (Some(Some(down)), "连不上中心服务")] {
        let h = home();
        if let Some(url) = url {
            service(h.path(), url).await;
        }
        let git = h.path().join("git");
        repo(&git);
        for args in [&["ls", "hemory"][..], &["ls", "nope"], &["ls", "--all"], &["here", "nope"]] {
            let r = ctx(h.path(), &git, args).await;
            let said = format!("{}{}", r.stdout, r.stderr);
            assert_eq!(r.code, 1, "{args:?}: {said}");
            assert!(said.lines().next().unwrap().contains(reason), "{args:?}: {said}");
            assert!(!said.contains("rapp ctx here") && !said.contains("还没有"), "{args:?}: {said}");
            assert_eq!(said.contains("hemory (abcd1234)"), args[1] == "nope", "{args:?}: {said}");
            let j = ctx(h.path(), &git, &[args, &["--json"]].concat()).await;
            assert_eq!((j.code, j.json()["error"].clone()), (1, json!("center_unreachable")), "{args:?}");
        }
        // Without even its own copy of the projects.
        std::fs::remove_file(h.path().join("shared/workspace.json")).unwrap();
        let r = ctx(h.path(), &git, &["ls", "hemory"]).await;
        assert!(r.stderr.contains(reason) && !r.stderr.contains("还没有"), "{}", r.stderr);
    }
}

#[tokio::test]
async fn a_center_that_answered_keeps_its_plain_messages() {
    let h = home();
    let (url, _) = center(true).await;
    service(h.path(), Some(url)).await;
    let r = ctx(h.path(), h.path(), &["ls", "hemory"]).await;
    assert!(r.stderr.contains("还没有上下文仓库") && r.stderr.contains("rapp ctx here hemory"), "{}", r.stderr);
    assert_eq!(ctx(h.path(), h.path(), &["ls", "hemory", "--json"]).await.json()["error"], "unbound");
    let r = ctx(h.path(), h.path(), &["ls", "nope"]).await;
    assert!(r.stderr.starts_with("没有叫 nope 的项目。现有的项目："), "{}", r.stderr);
    let r = ctx(h.path(), h.path(), &["ls", "--all"]).await;
    assert!(r.stdout.starts_with("还没有项目记过上下文仓库"), "{}", r.stdout);
}

#[tokio::test]
async fn a_center_that_cannot_be_reached_is_asked_once_and_the_local_copy_is_enough() {
    let h = home();
    let (url, count) = center(false).await;
    service(h.path(), Some(url)).await;
    let git = h.path().join("git");
    repo(&git);
    let r = ctx(h.path(), &git, &["here", "hemory"]).await;
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("连不上中心服务") && r.stdout.contains("别的设备暂时看不到"), "{}", r.stdout);
    assert_eq!(count.swap(0, Ordering::SeqCst), 1);
    std::fs::write(git.join("CONTEXT.md"), "---\nentries: []\n---\n").unwrap();
    let r = ctx(h.path(), &git, &["ls", "hemory"]).await;
    assert_eq!((r.code, r.stderr.as_str()), (0, ""));
    assert!(r.stdout.starts_with("hemory\n") && !r.stdout.contains("中心服务"), "{}", r.stdout);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn here_says_when_the_directory_is_a_worktree() {
    let h = home();
    let (main, wt) = (h.path().join("main"), h.path().join("wt"));
    repo(&main);
    let meta = main.join(".git/worktrees/wt");
    std::fs::create_dir_all(&meta).unwrap();
    std::fs::write(meta.join("commondir"), "../..\n").unwrap();
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
    let sm = main.join("sm");
    std::fs::create_dir_all(main.join(".git/modules/sm")).unwrap();
    std::fs::copy(main.join(".git/config"), main.join(".git/modules/sm/config")).unwrap();
    std::fs::create_dir_all(&sm).unwrap();
    std::fs::write(sm.join(".git"), "gitdir: ../.git/modules/sm\n").unwrap();
    for (dir, is) in [(&main, false), (&sm, false), (&wt, true)] {
        let r = ctx(h.path(), dir, &["here", "hemory"]).await;
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(r.stdout.contains("git worktree") && r.stdout.contains("rapp ctx here hemory"), is, "{}", r.stdout);
        let j = ctx(h.path(), dir, &["here", "hemory", "--json"]).await.json();
        assert_eq!((j["worktree"].clone(), j["ok"].clone()), (json!(is), json!(true)));
    }
    let saved = std::fs::read_to_string(h.path().join("local/ctx.json")).unwrap();
    assert!(saved.contains("wt"), "{saved}");
}
