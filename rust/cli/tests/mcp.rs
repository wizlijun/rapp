//! `rapp mcp` as the Claude app runs it (rapp-mcp spec 2026-12-29 §8): the program itself on stdio, against a fake service IPC.
//! Only JSON-RPC on stdout; what it asks of the service is only what the four tools need, a line from the Claude app; in a card
//! marked 外部风险 it does not start.

use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const HERE: &str = "term:pty:00000000000000aa";

/// A fake service on TCP that answers every connection's one command with `answer`, and keeps what it was asked.
async fn service(local: &Path, answer: fn(&Value) -> Value) -> Arc<Mutex<Vec<Value>>> {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::fs::write(local.join("ipc.token"), "tok\n").unwrap();
    std::fs::write(local.join("ports.json"), json!({"ipc_port": port}).to_string()).unwrap();
    l.set_nonblocking(true).unwrap();
    let l = TcpListener::from_std(l).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = asked.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let kept = kept.clone();
            tokio::spawn(async move {
                let (r, mut w) = tcp.into_split();
                let mut lines = BufReader::new(r).lines();
                let first: Value = serde_json::from_str(&lines.next_line().await.ok().flatten().unwrap_or_default()).unwrap_or_default();
                if first["token"] != "tok" {
                    return;
                }
                let Some(cmd) = lines.next_line().await.ok().flatten().and_then(|l| serde_json::from_str::<Value>(&l).ok()) else { return };
                kept.lock().unwrap().push(cmd.clone());
                let _ = w.write_all(format!("{}\n", answer(&cmd)).as_bytes()).await;
                // Open until the other end is done, as the service is.
                let _ = lines.next_line().await;
            });
        }
    });
    asked
}

fn usual(cmd: &Value) -> Value {
    match cmd["cmd"].as_str() {
        Some("risk_check") => json!({"ok": true}),
        Some("chat_ls") => json!({"ok": true, "hosts": [
            {"device": "250068177", "device_name": "Taichi Mori", "local": true, "name": "森·太一", "status": "idle", "term": HERE},
            {"device": "183996212", "device_name": "Xiaobu", "local": false, "name": "小布", "status": "working", "term": "term:pty:00000000000000bb"}]}),
        Some("host_send") => json!({"ok": true, "device": cmd["device"], "term": HERE, "name": "森·太一", "seq": 4, "how": "say"}),
        Some("term_read") => json!({"ok": true, "text": "收到，马上看\n"}),
        _ => json!({"ok": false, "error": "unknown cmd"}),
    }
}

struct Run {
    code: Option<i32>,
    replies: Vec<Value>,
    stdout: String,
    stderr: String,
}

/// Runs `rapp mcp` with `local` as its service's, sends `msgs`, waits for `want` replies, then closes stdin.
async fn mcp(local: &Path, msgs: &[Value], want: usize) -> Run {
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .arg("mcp")
        .env("RAPP_LOCAL", local)
        .env_remove("RAPP_TERM")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for m in msgs {
        stdin.write_all(format!("{m}\n").as_bytes()).await.unwrap();
    }
    stdin.flush().await.unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap()).lines();
    let (mut replies, mut stdout) = (Vec::new(), String::new());
    let got = tokio::time::timeout(Duration::from_secs(30), async {
        while replies.len() < want {
            let Some(l) = out.next_line().await.unwrap() else { break };
            stdout += &l;
            stdout.push('\n');
            replies.push(serde_json::from_str::<Value>(&l).unwrap_or_else(|e| panic!("not JSON on stdout ({e}): {l}")));
        }
    })
    .await;
    assert!(got.is_ok(), "no answer in time: {stdout}");
    drop(stdin);
    while let Ok(Some(l)) = out.next_line().await {
        stdout += &l;
        stdout.push('\n');
    }
    let o = tokio::time::timeout(Duration::from_secs(20), child.wait_with_output()).await.expect("ends once stdin is closed").unwrap();
    Run { code: o.status.code(), replies, stdout, stderr: String::from_utf8_lossy(&o.stderr).into() }
}

fn init() -> Value {
    json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}})
}

fn tool(id: u64, name: &str, args: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}})
}

fn by_id(replies: &[Value], id: u64) -> &Value {
    replies.iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("no {id}: {replies:?}"))
}

#[tokio::test]
async fn the_claude_app_talks_to_a_host_through_it() {
    let dir = tempfile::tempdir().unwrap();
    let asked = service(dir.path(), usual).await;
    let msgs = [
        init(),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        tool(3, "hosts", json!({})),
        tool(4, "say", json!({"text": "把 RAPP-261229-01 看一下"})),
        tool(5, "read", json!({"lines": 10})),
        json!({"jsonrpc": "2.0", "id": 6, "method": "ping"}),
        json!({"jsonrpc": "2.0", "id": 7, "method": "nope"}),
    ];
    let r = mcp(dir.path(), &msgs, 7).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    assert_eq!(r.replies.len(), 7, "the notification is not answered: {}", r.stdout);
    assert_eq!(by_id(&r.replies, 1)["result"]["protocolVersion"], "2025-11-25");
    let names: Vec<&str> = by_id(&r.replies, 2)["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["hosts", "say", "read", "wait"]);
    for id in [3, 4, 5] {
        assert_eq!(by_id(&r.replies, id)["result"]["isError"], false, "{}", by_id(&r.replies, id));
    }
    assert!(by_id(&r.replies, 5)["result"]["content"][0]["text"].as_str().unwrap().contains("收到，马上看"));
    assert_eq!(by_id(&r.replies, 6)["result"], json!({}));
    assert_eq!(by_id(&r.replies, 7)["error"]["code"], -32601);
    let asked = asked.lock().unwrap().clone();
    let cmds: Vec<&str> = asked.iter().map(|c| c["cmd"].as_str().unwrap()).collect();
    assert!(cmds.iter().all(|c| ["risk_check", "chat_ls", "host_send", "term_read"].contains(c)), "{cmds:?}");
    assert_eq!(cmds[0], "risk_check", "checked before anything");
    let send = asked.iter().find(|c| c["cmd"] == "host_send").unwrap();
    assert_eq!(*send, json!({"cmd": "host_send", "device": null, "text": "把 RAPP-261229-01 看一下", "from": "mcp"}));
    let read = asked.iter().find(|c| c["cmd"] == "term_read").unwrap();
    assert_eq!(*read, json!({"cmd": "term_read", "device": null, "term": HERE, "lines": 10}));
}

/// In a card marked 外部风险 (the service says so at the first command): it ends with 6 and says nothing on stdout.
#[tokio::test]
async fn it_does_not_start_in_a_risk_card() {
    let dir = tempfile::tempdir().unwrap();
    let asked = service(dir.path(), |_| json!({"ok": false, "error": "risk card", "msg": "外部风险卡片不能做这件事"})).await;
    let r = mcp(dir.path(), &[init()], 0).await;
    assert_eq!(r.code, Some(6), "{}", r.stderr);
    assert_eq!(r.stdout, "");
    assert!(r.stderr.contains("外部风险卡片不能做这件事"), "{}", r.stderr);
    let cmds: Vec<Value> = asked.lock().unwrap().iter().map(|c| c["cmd"].clone()).collect();
    assert_eq!(cmds, [json!("risk_check")]);
}

/// No service: it still speaks MCP, and a tool says that the service is not running.
#[tokio::test]
async fn without_the_service_a_tool_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let r = mcp(dir.path(), &[init(), tool(2, "hosts", json!({}))], 2).await;
    assert_eq!(r.code, Some(0), "{}", r.stderr);
    let hosts = &by_id(&r.replies, 2)["result"];
    assert_eq!((&hosts["isError"], &hosts["structuredContent"]["error"]), (&json!(true), &json!("not_running")), "{hosts}");
}

#[test]
fn config_prints_both_and_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli")).args(["mcp", "config"]).env("HOME", home.path()).output().unwrap();
    assert!(o.status.success());
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.contains("claude_desktop_config.json") && out.contains(r"%APPDATA%\Claude"), "{out}");
    assert_eq!(out.matches(r#""args": ["#).count(), 2, "{out}");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0, "nothing written");
}
