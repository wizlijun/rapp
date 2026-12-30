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

/// T50: this system's piece, both with --all; nothing written.
#[test]
fn config_prints_this_systems_piece_and_changes_nothing() {
    let home = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli")).args(args).env("HOME", home.path()).env("USERPROFILE", home.path())
            .env_remove("RAPP_HOME").env_remove("RAPP_LOCAL").output().unwrap();
        assert!(o.status.success());
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let one = run(&["mcp", "config"]);
    let all = run(&["mcp", "config", "--all"]);
    assert!(one.contains("claude_desktop_config.json"), "{one}");
    let pieces = if cfg!(any(target_os = "macos", windows)) { 1 } else { 2 };
    assert_eq!(one.matches(r#""args": ["mcp"]"#).count(), pieces, "{one}");
    assert_eq!(all.matches(r#""args": ["mcp"]"#).count(), 2, "{all}");
    assert!(all.contains(r"%APPDATA%\Claude") && all.contains("~/Library/Application Support/Claude"), "{all}");
    assert!(all.ends_with("不想手工改：rapp mcp install\n装好后：rapp mcp check\n"), "{all}");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0, "nothing written");
}

/// T51: the start mark is stderr's first line; stdout is the protocol only; service=down without one.
#[tokio::test]
async fn the_start_mark() {
    let mark = |s: &str| -> (String, String) {
        let first = s.lines().next().unwrap_or_default().to_string();
        let parts: Vec<&str> = first.split(' ').collect();
        assert_eq!(parts.len(), 5, "{first}");
        assert_eq!((parts[0], parts[1]), ("rapp-mcp", "start"), "{first}");
        assert_eq!(parts[2], format!("version={}", env!("CARGO_PKG_VERSION")), "{first}");
        let at = parts[4].strip_prefix("at=").unwrap();
        let b = at.as_bytes();
        assert!(at.len() == 20 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':' && b[19] == b'Z', "{first}");
        assert!(at.chars().filter(|c| c.is_ascii_digit()).count() == 14, "{first}");
        (parts[3].to_string(), first)
    };
    let dir = tempfile::tempdir().unwrap();
    service(dir.path(), usual).await;
    let r = mcp(dir.path(), &[init()], 1).await;
    assert_eq!(mark(&r.stderr).0, "service=up");
    assert!(r.stdout.lines().all(|l| serde_json::from_str::<Value>(l).is_ok()), "{}", r.stdout);
    let none = tempfile::tempdir().unwrap();
    let r = mcp(none.path(), &[init()], 1).await;
    assert_eq!(mark(&r.stderr).0, "service=down");
}

// ---------- rapp mcp install / uninstall (install/check spec §7, §8, §13.1) ----------

const OWNER: &str = "owner-token-must-not-show";
const SECRET: &str = "sk-notemd-secret-123";

fn notemd() -> String {
    format!("{{\n    \"command\": \"/opt/notemd/bin/notemd-mcp\",\n    \"args\": [\"serve\"],\n    \"env\": {{\"NOTEMD_TOKEN\": \"{SECRET}\"}}\n  }}")
}

/// A home of its own: rApp's data at ~/rapp (its owner.token there), Claude's directory made or not.
struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new(claude: bool) -> Home {
        let h = Home { dir: tempfile::tempdir().unwrap() };
        std::fs::create_dir_all(h.local()).unwrap();
        std::fs::write(h.local().join("owner.token"), format!("{OWNER}\n")).unwrap();
        if claude {
            std::fs::create_dir_all(h.claude_dir().unwrap()).unwrap();
        }
        h
    }
    fn path(&self) -> &Path {
        self.dir.path()
    }
    fn local(&self) -> std::path::PathBuf {
        self.path().join("rapp").join("local")
    }
    /// Where Claude's file is on this system; None where there is no Claude (Linux).
    fn claude_dir(&self) -> Option<std::path::PathBuf> {
        if cfg!(target_os = "macos") {
            Some(self.path().join("Library").join("Application Support").join("Claude"))
        } else if cfg!(windows) {
            Some(self.path().join("AppData").join("Roaming").join("Claude"))
        } else {
            None
        }
    }
    fn file(&self) -> std::path::PathBuf {
        self.claude_dir().unwrap().join("claude_desktop_config.json")
    }
    fn backup(&self) -> std::path::PathBuf {
        self.claude_dir().unwrap().join("claude_desktop_config.json.rapp-backup")
    }
    fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Out {
        let mut c = std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"));
        c.args(args)
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .env("APPDATA", self.path().join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", self.path().join("AppData").join("Local"))
            .env_remove("RAPP_HOME")
            .env_remove("RAPP_LOCAL")
            .env_remove("RAPP_TERM")
            .current_dir(self.path());
        for (k, v) in env {
            c.env(k, v);
        }
        let o = c.output().unwrap();
        let out = Out { code: o.status.code(), stdout: String::from_utf8_lossy(&o.stdout).into(), stderr: String::from_utf8_lossy(&o.stderr).into() };
        // P1, P2: nothing of the other items' values, nor a token, ever.
        let all = format!("{}{}", out.stdout, out.stderr);
        for never in [SECRET, OWNER, "notemd-mcp", "tok\n"] {
            assert!(!all.contains(never), "{never} said: {all}");
        }
        out
    }
}

#[derive(Debug)]
struct Out {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

/// What install writes as the command here (R6.5).
fn command() -> String {
    let link = if cfg!(windows) { r"C:\Program Files\rapp\bin\rapp.exe" } else { "/usr/local/bin/rapp" };
    if cfg!(any(target_os = "macos", windows)) && Path::new(link).exists() {
        link.into()
    } else {
        env!("CARGO_BIN_EXE_rapp-cli").into()
    }
}

impl Home {
    fn log_dir(&self) -> std::path::PathBuf {
        if cfg!(target_os = "macos") {
            self.path().join("Library").join("Logs").join("Claude")
        } else {
            self.path().join("AppData").join("Roaming").join("Claude").join("logs")
        }
    }
}

/// Every file under `dir`: its bytes and modification time.
fn snapshot(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let m = std::fs::symlink_metadata(&p).unwrap();
        if m.is_dir() {
            v.extend(snapshot(&p));
        } else if m.is_file() {
            v.push((p.clone(), std::fs::read(&p).unwrap(), m.modified().unwrap()));
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

// ---------- rapp mcp check (§9, §13.2) ----------

/// T32, T37, T40, T41: installed and started since: six good lines; the trial asked only risk_check and chat_ls; not a byte changed.
#[tokio::test(flavor = "multi_thread")]
async fn check_all_good() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let asked = service(&h.local(), usual).await;
    let item = json!({"command": env!("CARGO_BIN_EXE_rapp-cli"), "args": ["mcp"], "env": {"RAPP_LOCAL": h.local()}});
    std::fs::write(h.file(), format!("{{\n  \"mcpServers\": {{\n    \"notemd\": {},\n    \"rapp\": {item}\n  }}\n}}\n", notemd())).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
    std::fs::create_dir_all(h.log_dir()).unwrap();
    std::fs::write(h.log_dir().join("mcp-server-rapp.log"), format!("x [rapp] [info] Initializing server...\nx [rapp] rapp-mcp start version={} service=up at={at}\nx [rapp] [info] Message from client\n", env!("CARGO_PKG_VERSION"))).unwrap();
    let before = snapshot(h.path());
    let o = h.run(&["mcp", "check"], &[]);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(lines[0].starts_with(&format!("✓ rapp {}，", env!("CARGO_PKG_VERSION"))), "{o:?}");
    assert_eq!(lines[1], "✓ 本机服务在运行");
    assert_eq!(lines[2], format!("✓ Claude 的配置里有 rapp：{}", env!("CARGO_BIN_EXE_rapp-cli")));
    assert!(lines[3].starts_with("✓ 配置改了以后，Claude 起过 rapp（"), "{o:?}");
    assert_eq!(lines[4], "✓ 试跑通了：4 个工具，看到 2 位 Host");
    assert!(lines[5].starts_with("✓ Claude 上次 ") && lines[5].ends_with("没有报错"), "{o:?}");
    assert_eq!(&lines[6..], ["", "都好了。在 Claude 里新开一个对话，说“列出我的 Host”。", "Claude 里还是没有：在 Claude 的设置里找“开发者”或“扩展”里的本机 MCP 服务，看 rapp 那一行的状态。"]);
    let cmds: Vec<String> = asked.lock().unwrap().iter().map(|c| c["cmd"].as_str().unwrap_or_default().to_string()).collect();
    assert!(cmds.contains(&"chat_ls".to_string()) && cmds.iter().all(|c| c == "risk_check" || c == "chat_ls"), "{cmds:?}");
    assert_eq!(snapshot(h.path()), before, "R9.1: nothing written");
}

/// T38, T39, T41: not installed: ✗ and exit 1; --json is one object with the same levels; other items' values never said.
#[tokio::test(flavor = "multi_thread")]
async fn check_not_installed_text_and_json() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    std::fs::write(h.file(), format!("{{\"mcpServers\": {{\"notemd\": {}}}}}", notemd())).unwrap();
    let before = snapshot(h.path());
    let t0 = std::time::Instant::now();
    let o = h.run(&["mcp", "check"], &[]);
    assert!(t0.elapsed() < std::time::Duration::from_secs(25), "R9.4");
    assert_eq!(o.code, Some(1), "{o:?}");
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines[1], "✗ 本机的 rApp 服务没有在运行 → 打开 rApp；还不行就重新安装 rApp");
    assert_eq!(lines[2], "✗ Claude 的配置里没有 rapp → rapp mcp install");
    assert_eq!(lines[3], "? 先把上一项弄好");
    assert!(lines[4].contains("（按将要装的那一项）"), "{o:?}");
    assert_eq!(lines[5], "? Claude 还没起过 rapp");
    let j = h.run(&["mcp", "check", "--json"], &[]);
    assert_eq!(j.code, Some(1));
    let v: Value = serde_json::from_str(j.stdout.trim()).unwrap_or_else(|e| panic!("{e}: {}", j.stdout));
    assert_eq!(j.stdout.trim().lines().count(), 1);
    assert_eq!(v["ok"], false);
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
    let checks = v["checks"].as_array().unwrap();
    let ids: Vec<&str> = checks.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["program", "service", "config", "restart", "trial", "log"]);
    for c in checks {
        for k in ["id", "level", "what", "why", "fix", "args"] {
            assert!(c.get(k).is_some(), "{k} in {c}");
        }
    }
    let marks: Vec<&str> = lines[..6].iter().map(|l| l.split(' ').next().unwrap()).collect();
    let levels: Vec<&str> = checks.iter().map(|c| match c["level"].as_str().unwrap() { "ok" => "✓", "warn" => "!", "fail" => "✗", _ => "?" }).collect();
    assert_eq!(marks, levels);
    assert_eq!(v["steps"], checks.iter().filter(|c| c["level"] == "fail" || c["level"] == "warn").count());
    assert_eq!(snapshot(h.path()), before, "R9.1: nothing written");
}

/// T34 (whole command): a configured program that hangs on --version is given up on; the command is over in 25 seconds.
#[cfg(unix)]
#[test]
fn check_with_a_program_that_hangs() {
    use std::os::unix::fs::PermissionsExt;
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let s = h.path().join("hang");
    std::fs::write(&s, "#!/bin/sh\nsleep 100 &\nexec sleep 100\n").unwrap();
    std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(h.file(), json!({"mcpServers": {"rapp": {"command": s, "args": ["mcp"]}}}).to_string()).unwrap();
    let t0 = std::time::Instant::now();
    let o = h.run(&["mcp", "check"], &[]);
    assert!(t0.elapsed() < std::time::Duration::from_secs(25), "{:?}", t0.elapsed());
    assert!(o.stdout.lines().nth(2).unwrap().starts_with("! 看不出 ~/hang 是哪个版本 → rapp mcp install"), "{o:?}");
}

fn rapp_of(h: &Home) -> Value {
    let v: Value = serde_json::from_slice(&std::fs::read(h.file()).unwrap()).unwrap();
    v["mcpServers"]["rapp"].clone()
}

fn mtime(p: &Path) -> std::time::SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

#[cfg(unix)]
fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
fn chmod(p: &Path, m: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
}

/// T1: no Claude directory: nothing made, M-NO-CLAUDE, 1. Uninstall: nothing to take out, 0 (R8.2).
#[test]
fn install_without_claude() {
    let h = Home::new(false);
    let Some(dir) = h.claude_dir() else { return };
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(1), "{o:?}");
    assert!(o.stderr.contains("没找到 Claude 桌面版（") && o.stderr.contains("不在）。先装 Claude 桌面版并打开一次。"), "{o:?}");
    assert!(!dir.exists() && !dir.parent().unwrap().exists());
    let o = h.run(&["mcp", "uninstall"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("本来就没装："), "{o:?}");
    assert!(!dir.exists());
}

/// T2: no file: a new one with only rapp, 0600, no backup.
#[test]
fn install_into_a_new_file() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert_eq!(rapp_of(&h), json!({"command": command(), "args": ["mcp"]}));
    let v: Value = serde_json::from_slice(&std::fs::read(h.file()).unwrap()).unwrap();
    assert_eq!(v.as_object().unwrap().len(), 1);
    assert!(!h.backup().exists());
    #[cfg(unix)]
    assert_eq!(mode(&h.file()), 0o600);
    if cfg!(target_os = "macos") {
        assert!(o.stdout.starts_with("要改的文件：~/Library/Application Support/Claude/claude_desktop_config.json\n"), "{o:?}");
    }
    assert!(o.stdout.contains(&format!("加一项 rapp：{} mcp\n", command().replace(&h.path().display().to_string(), "~"))) || o.stdout.contains("加一项 rapp："), "{o:?}");
    assert!(o.stdout.contains("\n\n加好了。\n") && o.stdout.ends_with("重开以后运行 rapp mcp check。\n"), "{o:?}");
    assert!(!o.stdout.contains("RAPP_HOME") && rapp_of(&h).get("env").is_none(), "T17: no env when not set");
}

/// T3, T4, T12, T21: a blank file and one with another item; the other byte for byte, a backup of what was there.
#[test]
fn install_beside_others_with_a_backup() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    std::fs::write(h.file(), " \n").unwrap();
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert_eq!(std::fs::read(h.backup()).unwrap(), b" \n");
    let before = format!("{{\n  \"mcpServers\": {{\n    \"notemd\": {}\n  }},\n  \"globalShortcut\": \"Alt+Space\"\n}}\n", notemd());
    std::fs::write(h.file(), &before).unwrap();
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("里面原有的 1 项（notemd）不动。\n改之前的样子存成了同目录的 claude_desktop_config.json.rapp-backup\n"), "{o:?}");
    let after = std::fs::read_to_string(h.file()).unwrap();
    assert!(after.contains(&notemd()), "{after}");
    assert!(after.find("\"notemd\"").unwrap() < after.find("\"rapp\"").unwrap() && after.find("\"rapp\"").unwrap() < after.find("globalShortcut").unwrap(), "{after}");
    assert_eq!(std::fs::read_to_string(h.backup()).unwrap(), before, "T12: the last one replaced");
    assert_eq!(rapp_of(&h)["command"], command());
}

/// T6: already the same: not a byte, not the time, no backup; M-SAME, 0.
#[test]
fn install_twice_changes_nothing() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    assert_eq!(h.run(&["mcp", "install"], &[]).code, Some(0));
    let (bytes, t) = (std::fs::read(h.file()).unwrap(), mtime(&h.file()));
    std::thread::sleep(std::time::Duration::from_millis(20));
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("已经装好了：") && o.stdout.ends_with("运行 rapp mcp check 看通没通。\n"), "{o:?}");
    assert!(!o.stdout.contains("加好了") && !o.stdout.contains("Claude 正开着"), "{o:?}");
    assert_eq!((std::fs::read(h.file()).unwrap(), mtime(&h.file())), (bytes, t));
    assert!(!h.backup().exists());
}

/// T7 and T16: an old item put right, keeping its other keys; --dry-run changes nothing in three cases.
#[test]
fn install_fixes_and_dry_run_looks_only() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    // Nothing there: nothing made.
    let o = h.run(&["mcp", "install", "--dry-run"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.ends_with("只是看看，什么都没改。\n") && o.stdout.contains("加一项 rapp："), "{o:?}");
    assert_eq!(std::fs::read_dir(h.claude_dir().unwrap()).unwrap().count(), 0);
    for text in [
        format!("{{\"mcpServers\": {{\"notemd\": {}}}}}", notemd()),
        format!("{{\"mcpServers\": {{\"notemd\": {}, \"rapp\": {{\"command\": \"/old/rapp\", \"x\": 1, \"env\": {{\"K\": \"v\"}}}}}}}}", notemd()),
    ] {
        std::fs::write(h.file(), &text).unwrap();
        let o = h.run(&["mcp", "install", "--dry-run"], &[]);
        assert_eq!(o.code, Some(0), "{o:?}");
        assert!(o.stdout.ends_with("只是看看，什么都没改。\n"), "{o:?}");
        assert_eq!(std::fs::read_to_string(h.file()).unwrap(), text);
        assert_eq!(std::fs::read_dir(h.claude_dir().unwrap()).unwrap().count(), 1, "no backup");
    }
    let o = h.run(&["mcp", "install"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("把 rapp 这一项改对：/old/rapp → ") && o.stdout.contains("\n\n改好了。\n"), "{o:?}");
    assert_eq!(rapp_of(&h), json!({"command": command(), "x": 1, "env": {"K": "v"}, "args": ["mcp"]}));
}

/// T9, T10: not JSON or the wrong shape: not a byte written, no backup, 1.
#[test]
fn install_leaves_a_bad_file_alone() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    for (text, says) in [
        ("{\n  \"a\": 1\n  \"b\": 2\n}", "第 3 行第 3 列不是合法的 JSON，没有改。"),
        ("{\n  // x\n  \"a\": 1\n}", "第 2 行"),
        ("{\"a\": 1,}", "不是合法的 JSON"),
        ("[]", "最外层不是一组设置"),
        ("{\"mcpServers\": \"x\"}", "里的 mcpServers 不是一组设置，没有改。"),
        ("{\"mcpServers\": {}, \"mcpServers\": {}}", "里有两个 mcpServers，没有改。"),
        ("{\"mcpServers\": {\"rapp\": 1, \"rapp\": 2}}", "里有两个 rapp，没有改。"),
    ] {
        std::fs::write(h.file(), text).unwrap();
        let o = h.run(&["mcp", "install"], &[]);
        assert_eq!(o.code, Some(1), "{text}: {o:?}");
        assert!(o.stderr.contains(says), "{text}: {o:?}");
        assert_eq!(std::fs::read_to_string(h.file()).unwrap(), text);
        assert!(!h.backup().exists());
    }
}

/// T11: a BOM is read, and not written back.
#[test]
fn install_reads_a_bom() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    std::fs::write(h.file(), b"\xEF\xBB\xBF{\"a\": 1}").unwrap();
    assert_eq!(h.run(&["mcp", "install"], &[]).code, Some(0));
    let b = std::fs::read(h.file()).unwrap();
    assert!(!b.starts_with(b"\xEF\xBB\xBF") && b.ends_with(b"}\n"));
    assert_eq!(rapp_of(&h)["args"], json!(["mcp"]));
}

/// T13: a link: still a link, the file it points to changed.
#[cfg(unix)]
#[test]
fn install_through_a_link() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let real = h.path().join("dotfiles").join("claude.json");
    std::fs::create_dir_all(real.parent().unwrap()).unwrap();
    std::fs::write(&real, "{}").unwrap();
    std::os::unix::fs::symlink(&real, h.file()).unwrap();
    assert_eq!(h.run(&["mcp", "install"], &[]).code, Some(0));
    assert!(std::fs::symlink_metadata(h.file()).unwrap().file_type().is_symlink());
    let v: Value = serde_json::from_slice(&std::fs::read(&real).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["rapp"]["args"], json!(["mcp"]));
}

/// T14: the directory cannot be written: the file as it was, no temporary file left, M-WRITE-FAIL, 1.
#[cfg(unix)]
#[test]
fn install_into_a_read_only_directory() {
    let h = Home::new(true);
    let Some(dir) = h.claude_dir() else { return };
    // A backup that can still be written over, so the temporary file is what fails.
    std::fs::write(h.file(), "{\"a\": 1}").unwrap();
    std::fs::write(h.backup(), "old").unwrap();
    chmod(&dir, 0o555);
    let o = h.run(&["mcp", "install"], &[]);
    chmod(&dir, 0o755);
    assert_eq!(o.code, Some(1), "{o:?}");
    assert!(o.stderr.contains("写不进 ") && o.stderr.contains("原来的文件没动。"), "{o:?}");
    assert_eq!(std::fs::read_to_string(h.file()).unwrap(), "{\"a\": 1}");
    let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
    assert_eq!(names.len(), 2, "no temporary file: {names:?}");
    // No file at all: nothing made.
    std::fs::remove_file(h.file()).unwrap();
    std::fs::remove_file(h.backup()).unwrap();
    chmod(&dir, 0o555);
    let o = h.run(&["mcp", "install"], &[]);
    chmod(&dir, 0o755);
    assert_eq!(o.code, Some(1), "{o:?}");
    assert!(o.stderr.contains("写不进 "), "{o:?}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

/// T17: RAPP_HOME set (relative): written as an absolute path, and said.
#[test]
fn install_writes_the_data_directory() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let data = h.path().join("elsewhere");
    std::fs::create_dir_all(data.join("local")).unwrap();
    std::fs::write(data.join("local").join("owner.token"), OWNER).unwrap();
    let o = h.run(&["mcp", "install"], &[("RAPP_HOME", "elsewhere")]);
    assert_eq!(o.code, Some(0), "{o:?}");
    let abs = std::fs::canonicalize(&data).unwrap();
    let got = rapp_of(&h)["env"]["RAPP_HOME"].as_str().unwrap().to_string();
    assert!(Path::new(&got).is_absolute() && std::fs::canonicalize(&got).unwrap() == abs, "{got}");
    assert!(o.stdout.contains("Claude 起 rapp 时不带这个终端里的设置，所以把 RAPP_HOME=") && o.stdout.contains(" 也写进去。"), "{o:?}");
}

/// T18: without the owner's token: nothing written, also with --dry-run.
#[test]
fn install_only_from_the_owners_terminal() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let token = h.local().join("owner.token");
    std::fs::remove_file(&token).unwrap();
    for args in [&["mcp", "install"][..], &["mcp", "install", "--dry-run"], &["mcp", "uninstall"], &["mcp", "uninstall", "--dry-run"]] {
        let o = h.run(args, &[]);
        assert_eq!((o.code, o.stderr.trim()), (Some(1), "先升级本机的 rApp 服务"), "{args:?}");
    }
    std::fs::write(&token, "").unwrap();
    for args in [&["mcp", "install"][..], &["mcp", "install", "--dry-run"]] {
        let o = h.run(args, &[]);
        assert_eq!((o.code, o.stderr.trim()), (Some(1), "这件事只能你自己在终端里做：它往你的 Claude 应用里装东西，Host 和它开的程序不能碰"), "{args:?}");
    }
    #[cfg(unix)]
    {
        std::fs::write(&token, OWNER).unwrap();
        chmod(&token, 0o000);
        let unreadable = std::fs::read(&token).is_err();
        let o = h.run(&["mcp", "install"], &[]);
        chmod(&token, 0o600);
        if unreadable {
            assert_eq!(o.code, Some(1), "{o:?}");
            assert!(o.stderr.contains("这件事只能你自己在终端里做"), "{o:?}");
        }
    }
    assert_eq!(std::fs::read_dir(h.claude_dir().unwrap()).unwrap().count(), 0);
}

/// T19: in a card marked 外部风险: install, uninstall and check end with 6 and write nothing.
#[tokio::test]
async fn nothing_in_a_risk_card() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    service(&h.local(), |_| json!({"ok": false, "error": "risk card"})).await;
    std::fs::write(h.file(), "{}").unwrap();
    for args in [&["mcp", "install"][..], &["mcp", "uninstall"], &["mcp", "check"], &["mcp", "install", "--dry-run"]] {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let path = h.path().to_path_buf();
        let o = tokio::task::spawn_blocking({
            move || {
                std::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli")).args(&args).env("HOME", &path).env("USERPROFILE", &path)
                    .env("APPDATA", path.join("AppData").join("Roaming")).env_remove("RAPP_HOME").env_remove("RAPP_LOCAL").output().unwrap()
            }
        })
        .await
        .unwrap();
        assert_eq!(o.status.code(), Some(6), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(std::fs::read_to_string(h.file()).unwrap(), "{}");
        assert!(!h.backup().exists());
    }
}

/// T20: uninstall takes rapp only; the others byte for byte, an empty mcpServers kept; not there is 0.
#[test]
fn uninstall_takes_only_rapp() {
    let h = Home::new(true);
    if h.claude_dir().is_none() {
        return;
    }
    let text = format!("{{\n  \"mcpServers\": {{\n    \"notemd\": {},\n    \"rapp\": {{\"command\": \"/x\", \"args\": [\"mcp\"]}}\n  }}\n}}\n", notemd());
    std::fs::write(h.file(), &text).unwrap();
    let o = h.run(&["mcp", "uninstall"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("拿掉 rapp 这一项。\n里面原有的 1 项（notemd）不动。\n改之前的样子存成了同目录") && o.stdout.contains("\n\n拿掉了。\n"), "{o:?}");
    assert!(!o.stdout.contains("rapp mcp check"), "R8.3: {o:?}");
    let after = std::fs::read_to_string(h.file()).unwrap();
    assert!(after.contains(&notemd()) && !after.contains("\"rapp\""), "{after}");
    let o = h.run(&["mcp", "uninstall"], &[]);
    assert_eq!(o.code, Some(0), "{o:?}");
    assert!(o.stdout.contains("本来就没装："), "{o:?}");
    assert_eq!(std::fs::read_to_string(h.file()).unwrap(), after);
    std::fs::write(h.file(), "{\"mcpServers\": {\"rapp\": 1}}").unwrap();
    h.run(&["mcp", "uninstall"], &[]);
    assert_eq!(std::fs::read_to_string(h.file()).unwrap(), "{\n  \"mcpServers\": {}\n}\n");
}
