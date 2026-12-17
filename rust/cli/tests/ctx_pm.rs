//! The project manager as a process: `rapp ctx pm`, `rapp ctx ls` and `rapp host send --project`, with the data in a temp
//! dir, a fake service IPC (which records what it is asked) and a fake center service that keeps what is written.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

const HERE: &str = "250068177";
const B: &str = "537063009";
const OFF: &str = "111111111";
const HEMORY: &str = "abcd1234";
const RAPP: &str = "efgh5678";

struct Run {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Run {
    fn json(&self) -> Value {
        serde_json::from_str(self.stdout.trim()).unwrap_or_else(|e| panic!("{e}: {} / {}", self.stdout, self.stderr))
    }
}

async fn rapp(home: &Path, args: &[&str]) -> Run {
    let o = tokio::process::Command::new(env!("CARGO_BIN_EXE_rapp-cli"))
        .args(args)
        .current_dir(home)
        .env("RAPP_HOME", home)
        .env("RAPP_LOCAL", home.join("local"))
        .env_remove("RAPP_TERM")
        .stdin(Stdio::null())
        .output()
        .await
        .unwrap();
    Run { code: o.status.code().unwrap_or(-1), stdout: String::from_utf8_lossy(&o.stdout).into(), stderr: String::from_utf8_lossy(&o.stderr).into() }
}

/// A data dir of this device (`HERE`) whose own copy of the projects has hemory and rapp.
fn home() -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("local")).unwrap();
    std::fs::create_dir_all(t.path().join("shared")).unwrap();
    std::fs::write(t.path().join("local/service.json"), json!({"id": HERE}).to_string()).unwrap();
    let projects = json!({"projects": [{"id": HEMORY, "name": "hemory"}, {"id": RAPP, "name": "rapp"}]});
    std::fs::write(t.path().join("shared/workspace.json"), projects.to_string()).unwrap();
    t
}

/// The center service's documents by name, and how many writes it took.
#[derive(Default)]
struct Store {
    docs: HashMap<String, (u64, Value)>,
    puts: usize,
}

/// A center service that keeps its documents, and knows the devices `HERE`, `B` and `OFF` by name.
async fn center(store: Arc<Mutex<Store>>) -> String {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    tokio::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let store = store.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let (head, body) = loop {
                    let n = s.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..end]).to_string();
                        let lower = head.to_ascii_lowercase();
                        let len = lower.split("content-length: ").nth(1).and_then(|r| r.split("\r\n").next()).and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break (head, buf[end + 4..end + 4 + len].to_vec());
                        }
                    }
                };
                let mut words = head.split_whitespace();
                let (method, path) = (words.next().unwrap_or("").to_string(), words.next().unwrap_or("").to_string());
                let (status, reply) = match (method.as_str(), path.as_str()) {
                    ("GET", "/devices/v1/all") => ("200 OK", json!({"devices": {HERE: {"name": "Mac-A", "at": 1}, B: {"name": "Mac-B", "at": 1}, OFF: {"name": "Mac-C", "at": 1}}})),
                    ("GET", p) if p.starts_with("/prefs/v1/") => {
                        let name = &p["/prefs/v1/".len()..];
                        let (at, data) = store.lock().unwrap().docs.get(name).cloned().unwrap_or((0, Value::Null));
                        ("200 OK", json!({"at": at, "data": data}))
                    }
                    ("PUT", p) if p.starts_with("/prefs/v1/") => {
                        let name = p["/prefs/v1/".len()..].to_string();
                        let v: Value = serde_json::from_slice(&body).unwrap();
                        let mut st = store.lock().unwrap();
                        st.puts += 1;
                        st.docs.insert(name, (v["at"].as_u64().unwrap(), v["data"].clone()));
                        ("204 No Content", Value::Null)
                    }
                    _ => ("404 Not Found", json!({"error": "not found"})),
                };
                let body = if reply.is_null() { String::new() } else { reply.to_string() };
                let _ = s.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            });
        }
    });
    url
}

/// A fake service: `state` names `url` as the center service; `term_ls` has a Host here and on `B`, `OFF` is offline;
/// `host_send` is taken. Every command asked is kept.
async fn service(home: &Path, url: Option<String>) -> Arc<Mutex<Vec<Value>>> {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    std::fs::write(home.join("local/ipc.token"), "tok\n").unwrap();
    std::fs::write(home.join("local/ports.json"), json!({"ipc_port": l.local_addr().unwrap().port()}).to_string()).unwrap();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let keep = asked.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = l.accept().await {
            let (r, mut w) = tcp.into_split();
            let mut lines = BufReader::new(r).lines();
            let _ = lines.next_line().await;
            let Ok(Some(line)) = lines.next_line().await else { continue };
            let cmd: Value = serde_json::from_str(&line).unwrap_or_default();
            keep.lock().unwrap().push(cmd.clone());
            let host = |name: &str| json!([{"id": "term:pty:w", "name": "w"}, {"id": "term:pty:h", "name": name, "host_agent": true}]);
            let reply = match (cmd["cmd"].as_str().unwrap_or(""), cmd["device"].as_str()) {
                ("state", _) => json!({"ok": true, "url": url}),
                ("term_ls", None) => json!({"ok": true, "terms": host("森·太一")}),
                ("term_ls", Some(B)) => json!({"ok": true, "device": B, "device_name": "Mac-B", "terms": host("高桥·健二")}),
                ("term_ls", Some(d)) => json!({"ok": false, "error": "offline", "device": d, "device_name": d}),
                ("host_send", d) => json!({"ok": true, "term": "h", "name": "高桥·健二", "seq": 1, "device": d, "device_name": "Mac-B"}),
                _ => json!({"ok": false, "error": "unknown cmd"}),
            };
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
    });
    asked
}

/// A device with a center service whose `context` document has hemory's repo and another field to keep.
async fn setup() -> (tempfile::TempDir, Arc<Mutex<Store>>, Arc<Mutex<Vec<Value>>>) {
    let h = home();
    let store = Arc::new(Mutex::new(Store::default()));
    let ctx = json!({"v": 1, "projects": {HEMORY: {"repo": "git@h:a/hemory.git", "devices": [HERE]}}});
    store.lock().unwrap().docs.insert("context".into(), (5, ctx));
    let url = center(store.clone()).await;
    let asked = service(h.path(), Some(url)).await;
    (h, store, asked)
}

fn context(store: &Arc<Mutex<Store>>) -> Value {
    store.lock().unwrap().docs["context"].1.clone()
}

fn sends(asked: &Arc<Mutex<Vec<Value>>>) -> Vec<Value> {
    asked.lock().unwrap().iter().filter(|c| c["cmd"] == "host_send").cloned().collect()
}

#[tokio::test]
async fn set_show_and_clear() {
    let (h, store, _) = setup().await;
    let r = rapp(h.path(), &["ctx", "pm", "hemory", B]).await;
    assert_eq!(r.code, 0, "{} / {}", r.stdout, r.stderr);
    assert_eq!(r.stdout.trim(), "hemory 的项目经理：高桥·健二 · Mac-B（537063009），在线");
    // Only the id is kept, beside what was there.
    let doc = context(&store);
    assert_eq!(doc["projects"][HEMORY], json!({"repo": "git@h:a/hemory.git", "devices": [HERE], "pm": B}));

    let r = rapp(h.path(), &["ctx", "pm", "hemory"]).await;
    assert_eq!((r.code, r.stdout.trim()), (0, "hemory\n项目经理    高桥·健二 · Mac-B（537063009），在线"), "{}", r.stderr);

    // Setting it again to the same writes nothing.
    let puts = store.lock().unwrap().puts;
    assert_eq!(rapp(h.path(), &["ctx", "pm", "hemory", B]).await.code, 0);
    assert_eq!(store.lock().unwrap().puts, puts);

    // This device, and one that is offline.
    let r = rapp(h.path(), &["ctx", "pm", "rapp", HERE]).await;
    assert_eq!(r.stdout.trim(), "rapp 的项目经理：森·太一 · Mac-A（250068177），就是这台，在线", "{}", r.stderr);
    let r = rapp(h.path(), &["ctx", "pm", "rapp", OFF]).await;
    assert_eq!(r.stdout.trim(), "rapp 的项目经理：Mac-C（111111111），不在线\n原来是 250068177", "{}", r.stderr);

    let r = rapp(h.path(), &["ctx", "pm", "hemory", "--clear"]).await;
    assert_eq!((r.code, r.stdout.trim()), (0, "hemory 不再有项目经理（原来是 537063009）"), "{}", r.stderr);
    assert_eq!(context(&store)["projects"][HEMORY], json!({"repo": "git@h:a/hemory.git", "devices": [HERE]}));
    assert_eq!(context(&store)["projects"][RAPP]["pm"], OFF);
    let r = rapp(h.path(), &["ctx", "pm", "hemory", "--clear"]).await;
    assert_eq!((r.code, r.stdout.trim()), (0, "hemory 本来就没有项目经理"));

    let r = rapp(h.path(), &["ctx", "pm", "hemory"]).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("hemory 还没有项目经理") && r.stderr.contains("rapp ctx pm hemory <设备号>"), "{}", r.stderr);
}

#[tokio::test]
async fn ls_and_json_carry_the_pm() {
    let (h, _, _) = setup().await;
    assert_eq!(rapp(h.path(), &["ctx", "pm", "hemory", B]).await.code, 0);
    assert_eq!(rapp(h.path(), &["ctx", "pm", "rapp", HERE]).await.code, 0);

    let j = rapp(h.path(), &["ctx", "pm", "hemory", "--json"]).await.json();
    let want = json!({"device": B, "device_name": "Mac-B", "host_name": "高桥·健二", "online": true, "here": false});
    assert_eq!(j, json!({"ok": true, "project": {"id": HEMORY, "name": "hemory"}, "pm": want}));
    let j = rapp(h.path(), &["ctx", "pm", "rapp", OFF, "--json"]).await.json();
    assert_eq!((&j["before"], &j["pm"]["online"], &j["pm"]["device_name"]), (&json!(HERE), &json!(false), &json!("Mac-C")));
    assert_eq!(rapp(h.path(), &["ctx", "pm", "rapp", HERE]).await.code, 0);

    // hemory's repo is not on this device: the line still says who its project manager is.
    let r = rapp(h.path(), &["ctx", "ls", "hemory"]).await;
    assert_eq!(r.code, 8, "{}", r.stderr);
    let mut lines = r.stderr.lines();
    assert_eq!((lines.next(), lines.next()), (Some("hemory"), Some("项目经理    高桥·健二 · Mac-B（537063009），在线")), "{}", r.stderr);
    let j = rapp(h.path(), &["ctx", "ls", "hemory", "--json"]).await.json();
    assert_eq!((&j["error"], &j["pm"]), (&json!("not_here"), &want));

    // --all lists rapp, which has only a project manager.
    let r = rapp(h.path(), &["ctx", "ls", "--all"]).await;
    assert!(r.stdout.contains("项目经理    森·太一 · Mac-A（250068177），就是这台，在线"), "{}", r.stdout);
    let j = rapp(h.path(), &["ctx", "ls", "--all", "--json"]).await.json();
    let pms: Vec<(Value, Value)> = j["projects"].as_array().unwrap().iter().map(|p| (p["project"]["name"].clone(), p["pm"]["device"].clone())).collect();
    assert_eq!(pms, [(json!("hemory"), json!(B)), (json!("rapp"), json!(HERE))]);
}

#[tokio::test]
async fn send_project_goes_to_the_pm() {
    let (h, _, asked) = setup().await;
    assert_eq!(rapp(h.path(), &["ctx", "pm", "hemory", B]).await.code, 0);
    let r = rapp(h.path(), &["host", "send", "--project", "hemory", "--", "看一下 hemory 的发版"]).await;
    assert_eq!(r.code, 0, "{} / {}", r.stdout, r.stderr);
    assert_eq!(r.stdout.trim(), "送到了 Host（Mac-B 高桥·健二 #h），hemory 的项目经理");
    let sent = sends(&asked);
    assert_eq!(sent.len(), 1);
    assert_eq!((&sent[0]["device"], &sent[0]["text"]), (&json!(B), &json!("看一下 hemory 的发版")));

    let j = rapp(h.path(), &["host", "send", "--project", "hemory", "--json", "x"]).await.json();
    assert_eq!((&j["ok"], &j["device"], &j["pm"], &j["project"]["name"]), (&json!(true), &json!(B), &json!(B), &json!("hemory")));

    // A project whose project manager is this device: to this device's Host.
    assert_eq!(rapp(h.path(), &["ctx", "pm", "rapp", HERE]).await.code, 0);
    assert_eq!(rapp(h.path(), &["host", "send", "--project", "rapp", "x"]).await.code, 0);
    assert_eq!(sends(&asked).last().unwrap()["device"], HERE);
}

#[tokio::test]
async fn send_without_a_pm_says_how_to_set_one() {
    let (h, _, asked) = setup().await;
    let r = rapp(h.path(), &["host", "send", "--project", "hemory", "x"]).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("hemory 还没有项目经理") && r.stderr.contains("rapp ctx pm hemory <设备号>"), "{}", r.stderr);
    let j = rapp(h.path(), &["host", "send", "--project", "hemory", "--json", "x"]).await.json();
    assert_eq!((&j["ok"], &j["error"], &j["project"]["id"]), (&json!(false), &json!("no_pm"), &json!(HEMORY)));
    let r = rapp(h.path(), &["host", "send", "--project", "nope", "x"]).await;
    assert!(r.code != 0 && r.stderr.contains("没有叫 nope 的项目"), "{}", r.stderr);
    assert!(sends(&asked).is_empty());
}

#[tokio::test]
async fn only_devices_of_the_key_set_or_are_set() {
    // A device of the key may only name a device of the key.
    let (h, store, _) = setup().await;
    let r = rapp(h.path(), &["ctx", "pm", "hemory", "999999999"]).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("不是这把钥匙下的设备"), "{}", r.stderr);
    assert_eq!(rapp(h.path(), &["ctx", "pm", "hemory", "999999999", "--json"]).await.json()["error"], "not_same_key");
    assert_eq!(store.lock().unwrap().puts, 0);

    // A device without the key's center service cannot set, clear or read one; nothing is written anywhere.
    let h2 = home();
    let asked = service(h2.path(), None).await;
    for args in [&["ctx", "pm", "hemory", B][..], &["ctx", "pm", "hemory", "--clear"], &["ctx", "pm", "hemory"]] {
        let r = rapp(h2.path(), args).await;
        assert_eq!(r.code, 1, "{args:?}");
        assert!(r.stderr.contains("只有同一把钥匙"), "{args:?}: {}", r.stderr);
        assert_eq!(rapp(h2.path(), &[args, &["--json"]].concat()).await.json()["error"], "no_center", "{args:?}");
    }
    let r = rapp(h2.path(), &["host", "send", "--project", "hemory", "x"]).await;
    assert!(r.code == 1 && r.stderr.contains("只有同一把钥匙"), "{}", r.stderr);
    assert!(sends(&asked).is_empty());
    assert!(!h2.path().join("local/ctx.json").exists());

    // Not a device id at all.
    let r = rapp(h.path(), &["ctx", "pm", "hemory", "12"]).await;
    assert!(r.code == 2 && r.stderr.contains("9 位数字"), "{}", r.stderr);
    let r = rapp(h.path(), &["ctx", "pm", "hemory", B, "--clear"]).await;
    assert_eq!(r.code, 2, "{}", r.stderr);
}
