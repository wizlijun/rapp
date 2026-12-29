#![cfg(any(target_os = "macos", target_os = "linux"))]
//! The Host component (spec 2026-12-07) in a running service, with the real `rapp-term` and windows of the test's own
//! (`common/window.rs`). The Host is a small script that says its status, keeps every line it gets, and stops at a question
//! while the test wants it to; it keeps its status at a line while the test wants that, and runs `go.sh` once when the
//! test puts one there.

mod common;

use common::window::{kill, launch_sh, script, Windows, ID, LONG};
use common::*;
use rapp_service::{HostOpts, Service, Waits};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// In the start command, so that the log can be searched for it.
const WORD: &str = "zqword";

/// A service with the component. Of its files, `starts` has the directory of each start of the Host, `got` what it was
/// sent, `pids` its own.
struct Rig {
    // Before the windows: dropped, it stops.
    svc: Service,
    windows: Windows,
}

impl std::ops::Deref for Rig {
    type Target = Windows;

    fn deref(&self) -> &Windows {
        &self.windows
    }
}

/// Every second counts as a minute of the settings.
fn host_opts() -> HostOpts {
    HostOpts {
        tick: Duration::from_millis(200),
        minute: 1,
        waits: Waits { open_failed: [1; 3], typed: 1, ran: 1, first_push: 1, others: 0, ..Waits::default() },
        desktop: || true,
        checks: false,
        home: None,
    }
}

impl Rig {
    async fn start(opts: HostOpts, prepare: impl FnOnce(&Path)) -> Rig {
        Rig::start_on(Windows::new(), opts, prepare).await
    }

    /// [`Rig::start`] on the device of `windows`.
    async fn start_on(windows: Windows, opts: HostOpts, prepare: impl FnOnce(&Path)) -> Rig {
        Rig::start_with(windows, opts, None, prepare).await
    }

    /// [`Rig::start_on`] with the app lock's places.
    async fn start_with(windows: Windows, opts: HostOpts, applock: Option<rapp_applock::wipe::Places>, prepare: impl FnOnce(&Path)) -> Rig {
        Rig::start_full(windows, opts, applock, None, prepare).await
    }

    /// [`Rig::start_with`] with an updater: its programs and timings.
    async fn start_full(
        windows: Windows,
        opts: HostOpts,
        applock: Option<rapp_applock::wipe::Places>,
        update: Option<(Arc<dyn rapp_service::Runner>, rapp_service::UpdateOpts)>,
        prepare: impl FnOnce(&Path),
    ) -> Rig {
        let (root, at) = (&windows.root, windows.root.display());
        std::fs::create_dir_all(root.join("agent").join(&windows.id)).unwrap();
        script(
            &root.join("host.sh"),
            &format!(
                "echo $$ >> '{at}/pids'\npwd >> '{at}/starts'\n[ -e '{at}/slow' ] && sleep 3\nsaid=\n\
                 while [ -t 0 ]; do\n\
                 want=idle\n[ -e '{at}/ask' ] && want=blocked:kind=permission\n\
                 [ \"$want\" = \"$said\" ] || printf '\\033]7501;state=%s\\007' \"$want\"\nsaid=$want\n\
                 [ -e '{at}/go.sh' ] && mv '{at}/go.sh' '{at}/going.sh' && /bin/bash '{at}/going.sh'\n\
                 if IFS= read -r -t 1 line; then\n\
                 printf '%s\\n' \"$line\" >> '{at}/got'\n\
                 [ -e '{at}/still' ] || {{ printf '\\033]7501;state=working\\007'; said=; }}\nfi\ndone\n"
            ),
        );
        prepare(root);
        // The AI tool's status command runs here, not in the user's own home.
        let opts = HostOpts { home: Some(root.clone()), ..opts };
        let svc = match update {
            Some((runner, u)) => windows.service_full(Some(opts), applock, runner, Some(u)).await,
            None => windows.service_with(Some(opts), applock).await,
        };
        Rig { svc, windows }
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home(), cmd).await
    }

    async fn set(&self, mut cmd: Value) -> Value {
        (cmd["cmd"], cmd["id"]) = (json!("set_component"), json!("host"));
        self.ipc(cmd).await
    }

    /// The component as it is listed.
    async fn item(&self) -> Value {
        let r = self.ipc(json!({"cmd": "components"})).await;
        r["components"].as_array().unwrap().iter().find(|c| c["id"] == "host").cloned().unwrap_or(Value::Null)
    }

    async fn wait_item(&self, status: &str, reason: Option<&str>) {
        self.wait_item_fix(status, reason, None).await;
    }

    /// Like `wait_item`; with `fix` set, the item's `fix` (the technical how-to) must match too.
    async fn wait_item_fix(&self, status: &str, reason: Option<&str>, fix: Option<&str>) {
        let end = Instant::now() + LONG;
        loop {
            let c = self.item().await;
            if c["status"] == status && c["reason"].as_str() == reason && (fix.is_none() || c["fix"].as_str() == fix) {
                return;
            }
            assert!(Instant::now() < end, "never {status} {reason:?} {fix:?}: {c}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn until(&self, what: &str, f: impl Fn(&Rig) -> bool) {
        let end = Instant::now() + LONG;
        while !f(self) {
            assert!(Instant::now() < end, "never: {what}; {} {:?}", self.item().await, log_events(&self.home()));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The terminals' rows, as another device sees them.
    async fn rows(&self) -> Vec<Value> {
        let ep = b_endpoint();
        let (conn, r) = direct(&ep, a_addr(&self.svc), json!({"op": "auth", "password": PASSWORD})).await;
        assert_eq!(r["ok"], true, "{r}");
        let r = req(&conn, json!({"op": "list_terms"})).await;
        r["terms"].as_array().cloned().unwrap_or_default()
    }

    /// The names of the terminals, as another device sees them.
    async fn terminals(&self) -> Vec<String> {
        let ep = b_endpoint();
        let (conn, r) = direct(&ep, a_addr(&self.svc), json!({"op": "auth", "password": PASSWORD})).await;
        assert_eq!(r["ok"], true, "{r}");
        let r = req(&conn, json!({"op": "list_terms"})).await;
        r["terms"].as_array().unwrap_or(&vec![]).iter().map(|t| t["name"].as_str().unwrap().into()).collect()
    }

    fn settings(&self) -> Value {
        settings(&self.root)
    }
}

/// The script as the Host: a line every 2 seconds.
fn settings(root: &Path) -> Value {
    json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "say": {"every_minutes": 2, "text": "巡检"}})
}

/// Settings saved by this version, of a component that is on.
fn saved(root: &Path, config: Value) {
    saved_entry(root, json!({"on": true, "rev": 1, "config": config, "config_version": 2}));
}

fn saved_entry(root: &Path, entry: Value) {
    let v = json!({"version": 1, "components": {"host": entry}});
    std::fs::write(root.join("l/components.json"), v.to_string()).unwrap();
}

fn saved_file(root: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(root.join("l/components.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn the_host_is_opened_patrolled_and_started_again() {
    let a = Rig::start(host_opts(), |_| {}).await;
    let r = a.set(json!({"on": true, "config": a.settings(), "rev": 0})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the first patrol", |a| !a.lines("got").is_empty()).await;
    assert_eq!(a.lines("got")[0], "巡检");
    let dir = a.root.join("agent").join(ID);
    assert_eq!(a.lines("starts"), [dir.to_str().unwrap()], "in its own directory");
    assert_eq!(a.terminals().await, ["host"]);
    a.wait_item("running", None).await;
    a.until("the next patrol", |a| a.lines("got").len() >= 2).await;

    // It ends: started again in the same terminal.
    assert!(kill("-TERM", &a.lines("pids")[0]));
    a.until("a second start", |a| a.lines("starts").len() == 2).await;
    let n = a.lines("got").len();
    a.until("a patrol of the new one", |a| a.lines("got").len() > n).await;
    assert_eq!((a.lines("launches"), a.terminals().await), (vec!["1".to_string()], vec!["host".to_string()]), "the app stays where it is");

    // Switched off: the Host stays, and hears nothing more.
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    // The script may still have to read what it was sent before (what is sent after: `Slow`).
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let n = a.lines("got").len();
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!((a.lines("got").len(), a.lines("starts").len()), (n, 2));
    assert!(kill("-0", &a.lines("pids")[1]), "the Host runs on");
    assert_eq!(a.terminals().await, ["host"]);
    assert!(a.lines("got").iter().all(|l| l == "巡检"), "{:?}", a.lines("got"));

    for ev in ["host_open", "host_type", "host_push"] {
        wait_log(&a.home(), ev, |v| v["ok"] == true).await;
    }
    let log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    for secret in [WORD, "host.sh", "巡检", dir.to_str().unwrap()] {
        assert!(!log.contains(secret), "{secret} is in the log: {log}");
    }
}

// ---- switched off while something is sent ----

/// A `rapp-term serve` of the test's own: one terminal at an empty prompt, and each reply goes out only `after` it was
/// asked for, also when the asker is gone by then.
struct Slow {
    port: u16,
    asked: Arc<AtomicUsize>,
    /// The texts that went out.
    sent: Arc<Mutex<Vec<String>>>,
}

impl Slow {
    async fn start(after: Duration) -> Slow {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow = Slow { port: l.local_addr().unwrap().port(), asked: Arc::default(), sent: Arc::default() };
        let (asked, sent) = (slow.asked.clone(), slow.sent.clone());
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (asked, sent) = (asked.clone(), sent.clone());
                tokio::spawn(async move {
                    let mut s = BufReader::new(s);
                    let (mut req, mut token) = (String::new(), String::new());
                    s.read_line(&mut req).await.unwrap();
                    s.read_line(&mut token).await.unwrap();
                    let req: Value = serde_json::from_str(&req).unwrap();
                    let row = json!({"id": "term:pty:1", "name": "host", "fg": "zsh", "shell": true, "prompt": true});
                    let answer = if req["op"] == "reply" {
                        asked.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(after).await;
                        sent.lock().unwrap().push(req["text"].as_str().unwrap().into());
                        json!({})
                    } else {
                        json!({"terms": [row], "busy": false})
                    };
                    let _ = s.write_all(format!("{answer}\n").as_bytes()).await;
                });
            }
        });
        slow
    }

    /// The service with this in place of rapp-term, once a start command was asked for and has not gone out.
    async fn rig(&self) -> Rig {
        let a = Rig::start(host_opts(), |root| {
            let says = json!({"event": "listening", "port": self.port});
            script(&root.join("serve.sh"), &format!("#!/bin/sh\necho '{says}'\nexec cat >/dev/null\n"));
            saved(root, settings(root));
        })
        .await;
        a.until("a start command is asked for", |_| self.asked.load(Ordering::SeqCst) > 0).await;
        assert_eq!(self.sent().len(), 0, "too late to test anything");
        a
    }

    fn sent(&self) -> Vec<String> {
        self.sent.lock().unwrap().clone()
    }
}

#[tokio::test]
async fn nothing_is_sent_once_off_is_answered() {
    let slow = Slow::start(Duration::from_secs(1)).await;
    let a = slow.rig().await;
    let r = a.set(json!({"on": false})).await;
    let n = slow.sent().len();
    assert_eq!(r["component"]["status"], "off", "{r}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!((n, slow.sent().len(), slow.asked.load(Ordering::SeqCst)), (1, 1, 1));
    // How it ended is known, though the component was to stop.
    wait_log(&a.home(), "host_type", |v| v["ok"] == true).await;
}

#[tokio::test]
async fn the_old_command_is_not_sent_once_new_settings_are_answered() {
    let slow = Slow::start(Duration::from_secs(1)).await;
    let a = slow.rig().await;
    let mut new = a.settings();
    new["start"][2] = json!("zqnew");
    let r = a.set(json!({"config": new, "rev": 1})).await;
    let n = slow.sent().len();
    assert_eq!(r["ok"], true, "{r}");
    a.until("the new command", |_| slow.sent().iter().any(|l| l.contains("zqnew"))).await;
    let sent = slow.sent();
    assert!(sent[n..].iter().all(|l| l.contains("zqnew")), "{n} {sent:?}");
}

#[tokio::test]
async fn a_reply_that_takes_too_long_does_not_hold_up_the_switch() {
    let slow = Slow::start(Duration::from_secs(60)).await;
    let a = slow.rig().await;
    let began = Instant::now();
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    assert!(began.elapsed() < Duration::from_secs(4), "{:?}", began.elapsed());
    assert!(!log_events(&a.home()).iter().any(|v| v["ev"] == "component_stuck"));
}

// ---- the terminal's name follows the profile's (name-line) ----

/// A `rapp-term serve` of the test's own with one terminal at an empty prompt, whose name the requests change: what
/// it was renamed to, and the names it was asked for, kept.
struct Named {
    port: u16,
    name: Arc<Mutex<String>>,
    renamed: Arc<Mutex<Vec<String>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Named {
    async fn start(name: &str) -> Named {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let n = Named { port: l.local_addr().unwrap().port(), name: Arc::new(Mutex::new(name.into())), renamed: Arc::default(), asked: Arc::default() };
        let (name, renamed, asked) = (n.name.clone(), n.renamed.clone(), n.asked.clone());
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (name, renamed, asked) = (name.clone(), renamed.clone(), asked.clone());
                tokio::spawn(async move {
                    let mut s = BufReader::new(s);
                    let (mut req, mut token) = (String::new(), String::new());
                    s.read_line(&mut req).await.unwrap();
                    s.read_line(&mut token).await.unwrap();
                    let req: Value = serde_json::from_str(&req).unwrap();
                    let now = name.lock().unwrap().clone();
                    let row = json!({"id": "term:pty:1", "name": now, "fg": "zsh", "shell": true, "prompt": true});
                    let answer = match req["op"].as_str() {
                        Some("named") => {
                            let want = req["name"].as_str().unwrap_or_default().to_string();
                            asked.lock().unwrap().push(want.clone());
                            json!({"ok": true, "busy": false, "terms": if want == now { vec![row] } else { vec![] }})
                        }
                        Some("rename") => {
                            let to = req["name"].as_str().unwrap().to_string();
                            renamed.lock().unwrap().push(to.clone());
                            *name.lock().unwrap() = to;
                            json!({"ok": true})
                        }
                        Some("open_named") => {
                            *name.lock().unwrap() = req["name"].as_str().unwrap().into();
                            json!({"id": "term:pty:1"})
                        }
                        Some("reply") | Some("mark_host") => json!({"ok": true}),
                        _ => json!({"terms": [row], "busy": false}),
                    };
                    let _ = s.write_all(format!("{answer}\n").as_bytes()).await;
                });
            }
        });
        n
    }

    fn renamed(&self) -> Vec<String> {
        self.renamed.lock().unwrap().clone()
    }
}

/// The profile's name (on one line) becomes the Host's terminal's, and its settings keep it: the next run looks for the
/// terminal by it. Renamed again when the file is edited by hand and a round reads it; never opened a second time.
#[tokio::test]
async fn the_host_terminal_follows_the_profile_name() {
    let fake = Named::start("host").await;
    let first = json!({"every_minutes": 2, "profile": {"name": "小三\u{2028}xi 小加"}}).to_string();
    let a = Rig::start(host_opts(), |root| {
        let says = json!({"event": "listening", "port": fake.port});
        script(&root.join("serve.sh"), &format!("#!/bin/sh\necho '{says}'\nexec cat >/dev/null\n"));
        std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), &first).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    let name_saved = |a: &Rig| saved_file(&a.root)["components"]["host"]["config"]["name"].clone();
    a.until("the terminal takes the profile's name", |a| name_saved(a) == "小三 xi 小加").await;
    assert_eq!(fake.renamed(), ["小三 xi 小加"]);
    a.until("the next run looks for it by that name", |_| fake.asked.lock().unwrap().last().is_some_and(|n| n == "小三 xi 小加")).await;
    let dir = a.root.join("agent").join(ID);
    let seen: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(".rapp-host/profile-name.json")).unwrap()).unwrap();
    assert_eq!(seen["profile"], "小三 xi 小加");
    assert_eq!(std::fs::read_to_string(dir.join("rapp-host.json")).unwrap(), first, "the file is left as it was");

    // Renamed in the file by hand: a round reads it.
    std::fs::write(dir.join("rapp-host.json"), json!({"every_minutes": 2, "profile": {"name": "小三"}}).to_string()).unwrap();
    a.until("the terminal follows the file", |a| name_saved(a) == "小三").await;
    assert_eq!(fake.renamed(), ["小三 xi 小加", "小三"]);
    // Nothing more while the profile stays as it is.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(fake.renamed().len(), 2, "{:?}", fake.renamed());
    assert!(!log_events(&a.home()).iter().any(|v| v["ev"] == "host_open"), "never a second terminal");
    wait_log(&a.home(), "host_term_name", |v| v["ok"] == true).await;
}

/// host-rename-fix: settings that give the Host's terminal a new name (what 「终端名」 of the app did before it followed
/// 「名字」) open no second terminal. The new run finds none by the new name, renames the one the run before saw, and the
/// Host goes on in it.
#[tokio::test]
async fn a_new_terminal_name_in_the_settings_renames_the_host_terminal() {
    let fake = Named::start("host").await;
    let a = Rig::start(host_opts(), |root| {
        let says = json!({"event": "listening", "port": fake.port});
        script(&root.join("serve.sh"), &format!("#!/bin/sh\necho '{says}'\nexec cat >/dev/null\n"));
        std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), json!({"every_minutes": 2}).to_string()).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    // The Host runs in its terminal: the start command went to it.
    wait_log(&a.home(), "host_type", |v| v["ok"] == true).await;
    let item = a.item().await;
    let mut config = item["config"].clone();
    config["name"] = json!("boss");
    let r = a.set(json!({"config": config, "rev": item["rev"]})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the terminal takes the new name", |_| fake.renamed() == ["boss"]).await;
    a.until("the next looks find it by that name", |_| fake.asked.lock().unwrap().last().is_some_and(|n| n == "boss")).await;
    wait_log(&a.home(), "host_term_adopt", |v| v["ok"] == true).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(fake.renamed(), ["boss"], "renamed once");
    assert_eq!(*fake.name.lock().unwrap(), "boss");
    assert!(!log_events(&a.home()).iter().any(|v| v["ev"] == "host_open"), "never a second terminal");
}

/// The same with another directory too: the old terminal is not taken up, as its Host works in the old one; a new one
/// is opened as before (a gap the spec names).
#[tokio::test]
async fn a_new_name_and_directory_leave_the_old_terminal_alone() {
    let fake = Named::start("host").await;
    let a = Rig::start(host_opts(), |root| {
        let says = json!({"event": "listening", "port": fake.port});
        script(&root.join("serve.sh"), &format!("#!/bin/sh\necho '{says}'\nexec cat >/dev/null\n"));
        std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), json!({"every_minutes": 2}).to_string()).unwrap();
        std::fs::create_dir_all(root.join("other")).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    wait_log(&a.home(), "host_type", |v| v["ok"] == true).await;
    let item = a.item().await;
    let mut config = item["config"].clone();
    (config["name"], config["dir"]) = (json!("boss"), json!(a.root.join("other")));
    let r = a.set(json!({"config": config, "rev": item["rev"]})).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_log(&a.home(), "host_open", |v| v["ok"] == true).await;
    assert!(fake.renamed().is_empty(), "{:?}", fake.renamed());
    assert!(!log_events(&a.home()).iter().any(|v| v["ev"] == "host_term_adopt"));
}

// ---- the reminder ----

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The `emit` events the center service on `port` has, oldest first.
async fn emits(port: u16) -> Vec<Value> {
    let get = async {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        tcp.write_all(b"GET /v1/queue?limit=200 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.ok()?;
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.ok()?;
        serde_json::from_str::<Value>(text.split_once("\r\n\r\n")?.1.trim()).ok()
    };
    let v = tokio::time::timeout(Duration::from_secs(5), get).await.ok().flatten().unwrap_or_default();
    v["events"].as_array().into_iter().flatten().rev().filter(|e| e["t"] == "emit").cloned().collect()
}

/// Waits for the levels of the `emit` events to be `want`; the events.
async fn wait_emits(a: &Rig, port: u16, want: &[&str]) -> Vec<Value> {
    let end = Instant::now() + LONG;
    loop {
        let got = emits(port).await;
        if got.iter().map(|e| e["level"].as_str().unwrap()).eq(want.iter().copied()) {
            return got;
        }
        assert!(Instant::now() < end, "never {want:?}: {got:?} {}", a.item().await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A question is for 需要你, as any terminal's: the component sends no `ask` of its own, and no line goes to it.
#[tokio::test]
async fn a_question_sends_nothing() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        saved(root, settings(root));
    })
    .await;
    let ask = a.root.join("ask");
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    // A run before this one may have left a reminder.
    wait_emits(&a, port, &["clear"]).await;

    std::fs::write(&ask, "").unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let n = a.lines("got").len();
    // Three of its minutes, and more.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(a.lines("got").len(), n, "nothing is sent to a question");
    assert_eq!(emits(port).await.len(), 1, "nothing is told");

    std::fs::remove_file(&ask).unwrap();
    a.until("lines again", |a| a.lines("got").len() > n).await;
    a.set(json!({"on": false})).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(emits(port).await.len(), 1);
}

/// What was typed and is not sent holds the lines up, and the user is told; once it is deleted they go on, though the
/// Host has said nothing meanwhile.
#[tokio::test]
async fn typing_holds_the_patrols_up_only_while_it_is_in_the_box() {
    let port = free_port();
    let opts = HostOpts { waits: Waits { unsent: 2, ..host_opts().waits }, ..host_opts() };
    let a = Rig::start(opts, |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        // It reads key by key and has an input box like Claude Code's.
        let at = root.display();
        script(
            &root.join("box.sh"),
            &format!(
                "stty -echo -icanon\nline=\nprintf '\\033]7501;state=idle\\007'\n\
                 while [ -t 0 ]; do\n\
                 printf '\\033[H\\033[J────\\n❯ %s\\n────\\033[2;%dH' \"$line\" $((3 + ${{#line}}))\n\
                 IFS= read -r -n 1 c || continue\n\
                 case \"$c\" in\n\
                 '') printf '%s\\n' \"$line\" >> '{at}/got'\nline=\n\
                 printf '\\033]7501;state=working\\007\\033]7501;state=idle\\007' ;;\n\
                 $'\\177') line=${{line%?}} ;;\n\
                 *) line=$line$c ;;\nesac\ndone\n"
            ),
        );
        saved(root, json!({"start": ["/bin/bash", root.join("box.sh")], "say": {"every_minutes": 2, "text": "巡检"}}));
    })
    .await;
    a.until("a patrol", |a| !a.lines("got").is_empty()).await;
    wait_emits(&a, port, &["clear"]).await;

    let send = |text: &str, keys: &[&str]| json!({"cmd": "term_send", "term": "host", "text": text, "enter": false, "keys": keys});
    let r = a.ipc(send("x", &[])).await;
    assert_eq!(r["ok"], true, "{r}");
    a.wait_item("degraded", Some("Host 的输入框里有没发出去的字，定时任务的话先停了")).await;
    let n = a.lines("got").len();
    let got = wait_emits(&a, port, &["clear", "ask"]).await;
    let text = "host 的定时任务停了，输入框里可能有没发出去的字，去看一下";
    assert_eq!((&got[1]["key"], &got[1]["text"]), (&json!("host-say-stuck"), &json!(text)), "{got:?}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!((a.lines("got").len(), emits(port).await.len()), (n, 2), "nothing is sent, and it is told once");

    let r = a.ipc(send("", &["Backspace"])).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("patrols again", |a| a.lines("got").len() > n + 1).await;
    let got = wait_emits(&a, port, &["clear", "ask", "clear"]).await;
    assert_eq!(got[2]["key"], "host-say-stuck");
    a.wait_item("running", None).await;
    assert!(a.lines("got").iter().all(|l| l == "巡检"), "{:?}", a.lines("got"));
}

/// One turn at work longer than `stuck_minutes` is told once under a key of its own, with the line it began with, and taken
/// back when the turn ends (reliability step 1 §6.2). Its minutes are real ones (`HostOpts::minute` does not count for
/// them): this test takes a minute.
#[tokio::test]
async fn a_turn_at_work_too_long_is_told_once_and_taken_back() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        // At work from each line it gets until the test puts `done` there.
        let at = root.display();
        script(
            &root.join("turn.sh"),
            &format!(
                "printf '\\033]7501;state=idle\\007'\nwhile [ -t 0 ]; do\n\
                 IFS= read -r line || continue\nprintf '%s\\n' \"$line\" >> '{at}/got'\n\
                 printf '\\033]7501;state=working\\007'\nwhile [ ! -e '{at}/done' ]; do sleep 0.2; done\n\
                 rm -f '{at}/done'\nprintf '\\033]7501;state=idle\\007'\ndone\n"
            ),
        );
        std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), r#"{"version": 1, "stuck_minutes": 1}"#).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("turn.sh")], "say": {"every_minutes": 2, "text": "巡检"}}));
    })
    .await;
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    wait_emits(&a, port, &["clear"]).await;
    // A minute at work, and some more.
    let end = Instant::now() + Duration::from_secs(100);
    let told = loop {
        let got = emits(port).await;
        if let Some(e) = got.iter().find(|e| e["key"] == "host-stuck-turn") {
            break e.clone();
        }
        assert!(Instant::now() < end, "never told: {got:?} {}", a.item().await);
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    assert_eq!((&told["level"], &told["text"]), (&json!("ask"), &json!("host 这一轮已经 1 分钟了：巡检")), "{told}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(emits(port).await.iter().filter(|e| e["key"] == "host-stuck-turn").count(), 1, "once a turn");
    assert_eq!(a.lines("got"), ["巡检"], "nothing goes to a Host at work");
    std::fs::write(a.root.join("done"), "").unwrap();
    until_emit(&a, port, |e| e["key"] == "host-stuck-turn" && e["level"] == "clear").await;
}

// ---- when it does nothing ----

#[tokio::test]
async fn another_program_with_the_name_is_left_alone() {
    let a = Rig::start(host_opts(), |_| {}).await;
    let heard = a.root.join("heard");
    let file = a.root.join("other.command");
    let (bin, dir) = (term_bin(), a.home().join("term"));
    let run = format!("exec '{}' run --dir '{}' --name host -- /usr/bin/tee '{}'\n", bin.display(), dir.display(), heard.display());
    std::fs::write(&file, run).unwrap();
    assert!(Command::new(a.root.join("launch.sh")).arg("Terminal").arg(&file).status().unwrap().success());
    a.until("tee runs", |_| heard.exists()).await;
    a.set(json!({"on": true, "config": a.settings(), "rev": 0})).await;
    a.wait_item("degraded", Some("叫这个名字的终端里在跑别的程序")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(std::fs::read_to_string(&heard).unwrap(), "");
    assert_eq!((a.lines("launches").len(), a.terminals().await), (1, vec!["host".to_string()]));
}

#[tokio::test]
async fn bad_saved_settings_do_nothing_until_they_are_put_right() {
    let a = Rig::start(host_opts(), |root| saved(root, json!({"start": [], "name": WORD}))).await;
    a.wait_item("degraded", Some("设置有错，Host 先不动")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(a.lines("launches").len(), 0, "not even with the defaults");
    let log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    assert!(log.contains("component_bad_config") && !log.contains(WORD), "{log}");
    let r = a.set(json!({"config": a.settings(), "rev": 1})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
}

#[tokio::test]
async fn a_directory_that_comes_back_is_enough() {
    let a = Rig::start(host_opts(), |root| {
        let mut v = settings(root);
        v["dir"] = json!(root.join("disk"));
        saved(root, v);
    })
    .await;
    a.wait_item("degraded", Some("Host 的目录不见了")).await;
    assert_eq!(a.lines("launches").len(), 0);
    let disk = a.root.join("disk");
    std::fs::create_dir(&disk).unwrap();
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    assert_eq!(a.lines("starts"), [disk.to_str().unwrap()]);
    a.wait_item("running", None).await;
}

#[tokio::test]
async fn no_terminals_or_no_desktop_is_said() {
    let opts = HostOpts { desktop: || false, ..host_opts() };
    let a = Rig::start(opts, |root| {
        std::fs::write(root.join("l/term.json"), r#"{"allow":false}"#).unwrap();
        saved(root, settings(root));
    })
    .await;
    a.wait_item("degraded", Some("文字终端没有打开")).await;
    let r = a.ipc(json!({"cmd": "set_term", "allow": true})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.wait_item("degraded", Some("桌面没有登录，开不出终端窗口")).await;
    assert_eq!(a.lines("launches").len(), 0);
}

#[tokio::test]
async fn a_desktop_check_that_hangs_is_not_waited_for() {
    let hangs = || {
        std::thread::sleep(Duration::from_secs(45));
        true
    };
    let a = Rig::start(HostOpts { desktop: hangs, ..host_opts() }, |root| saved(root, settings(root))).await;
    a.until("a window is asked for", |a| !a.lines("launches").is_empty()).await;
}

#[tokio::test]
async fn it_can_be_switched_off_while_a_window_is_awaited() {
    let a = Rig::start(host_opts(), |root| {
        std::fs::write(root.join("no-window"), "").unwrap();
        saved(root, settings(root));
    })
    .await;
    a.until("a window is asked for", |a| !a.lines("launches").is_empty()).await;
    let began = Instant::now();
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());
    assert!(!log_events(&a.home()).iter().any(|v| v["ev"] == "component_stuck"));
}

#[tokio::test]
async fn it_is_off_by_default_and_takes_no_bad_settings() {
    let a = Rig::start(host_opts(), |_| {}).await;
    let c = a.item().await;
    let want = json!({
        "id": "host", "name": "Host", "desc": "开机后让这台电脑的 Host 回到岗位，到点做它的定时任务",
        "name_code": "comp_name_host", "desc_code": "comp_desc_host",
        "on": false, "default": false, "status": "off", "supported": true, "config_version": 2, "rev": 0,
    });
    assert_eq!(c, want);
    for bad in [
        json!([WORD]),
        json!({WORD: 1}),
        json!({"start": []}),
        json!({"start": ["a\nzqword"]}),
        json!({"dir": "zqword"}),
        json!({"dir": "/zqword/none"}),
        json!({"name": "zqword:1"}),
        json!({"say": {"every_minutes": 0, "text": "zqword"}}),
        json!({"say": {"every_minutes": 1, "text": "zqword\n"}}),
        json!({"patrol_minutes": 15}),
        json!({"blocked_minutes": 2}),
    ] {
        let r = a.set(json!({"on": true, "config": bad, "rev": 0})).await;
        let e = r["error"].as_str().unwrap_or_default();
        assert!(e.starts_with("bad config: ") && !e.contains(WORD), "{bad}: {r}");
    }
    // Settings of the version before say what to write instead.
    let r = a.set(json!({"config": {"patrol_minutes": 15}, "rev": 0})).await;
    assert!(r["error"].as_str().unwrap_or_default().contains("write say"), "{r}");
    let r = a.set(json!({"config": {"blocked_minutes": 2}, "rev": 0})).await;
    assert!(r["error"].as_str().unwrap_or_default().contains("removed"), "{r}");
    assert_eq!(a.item().await, want, "nothing was switched or saved");
    assert_eq!(a.lines("launches").len(), 0);
}

// ---- the settings of version 1 ----

/// Settings saved by the version before are turned once, and the Host goes on as it did; that version's reminder is
/// taken back once.
#[tokio::test]
async fn an_old_config_is_upgraded_and_runs_as_before() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        let old = json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol_minutes": 2, "blocked_minutes": 1});
        saved_entry(root, json!({"on": true, "rev": 1, "config": old}));
    })
    .await;
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    assert_eq!(a.lines("got")[0], "巡检");
    let entry = saved_file(&a.root)["components"]["host"].clone();
    let start = json!(["/bin/bash", a.root.join("host.sh"), WORD]);
    let want = json!({"on": true, "rev": 2, "config_version": 2, "config": {"start": start, "say": {"every_minutes": 2, "text": "巡检"}}});
    assert_eq!(entry, want);
    let got = wait_emits(&a, port, &["clear", "clear"]).await;
    let mut keys: Vec<&str> = got.iter().map(|e| e["key"].as_str().unwrap()).collect();
    keys.sort();
    assert_eq!(keys, ["host-blocked", "host-say-stuck"]);
    assert_eq!(a.item().await["status"], "running");
}

/// Upgraded again after a restart: nothing more is changed, and the old reminder is not taken back again.
#[tokio::test]
async fn an_upgraded_config_stays_as_it_is() {
    let a = Rig::start(host_opts(), |root| {
        let old = json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol_minutes": 2});
        saved_entry(root, json!({"on": true, "config": old}));
    })
    .await;
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    let first = std::fs::read(a.root.join("l/components.json")).unwrap();
    let Rig { svc, windows } = a;
    svc.stop();
    drop(svc);
    let a = Rig { svc: windows.service(Some(host_opts())).await, windows };
    let n = a.lines("got").len();
    a.until("a line from the new service", |a| a.lines("got").len() > n).await;
    assert_eq!(std::fs::read(a.root.join("l/components.json")).unwrap(), first);
    assert_eq!(log_events(&a.home()).iter().filter(|v| v["ev"] == "component_upgraded").count(), 1);
}

/// The first line after `host_init` (Host settings spec §5): sent once the Host is there, its file then gone; never again.
#[tokio::test]
async fn greet_sent_once_when_present() {
    let a = Rig::start(host_opts(), |root| {
        let state = root.join("agent").join(ID).join(".rapp-host");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join("greet"), "你刚上岗\n").unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD]}));
    })
    .await;
    a.until("the greeting", |a| !a.lines("got").is_empty()).await;
    assert_eq!(a.lines("got"), ["你刚上岗"]);
    let greet = a.root.join("agent").join(ID).join(".rapp-host/greet");
    a.until("its file is gone", |_| !greet.exists()).await;
    wait_log(&a.home(), "host_greet", |v| v["ok"] == true).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(a.lines("got"), ["你刚上岗"], "once");
}

/// One that is off with no settings, switched on later: nobody calls it.
#[tokio::test]
async fn without_say_nothing_is_sent() {
    let a = Rig::start(host_opts(), |root| saved_entry(root, json!({"on": false}))).await;
    let r = a.set(json!({"on": true, "config": {"start": ["/bin/bash", a.root.join("host.sh"), WORD]}, "rev": 0})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(a.lines("got").is_empty(), "{:?}", a.lines("got"));
    // It is still looked after.
    assert!(kill("-TERM", &a.lines("pids")[0]));
    a.until("a second start", |a| a.lines("starts").len() == 2).await;
    a.wait_item("running", None).await;
}

// ---- the mark ----

/// While the component is on, its terminal's row says that it is the Host Agent terminal, to other devices too.
#[tokio::test]
async fn the_host_is_marked_while_the_component_is_on() {
    // Marked only while the patrol runs, in a Host directory that is there (host-xiaodi spec).
    let a = Rig::start(host_opts(), |root| {
        let mut s = settings(root);
        (s["patrol"], s["dir"]) = (json!(true), json!(root));
        saved(root, s)
    })
    .await;
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    let end = Instant::now() + LONG;
    loop {
        let rows = a.rows().await;
        if rows.iter().any(|r| r["name"] == "host" && r["host_agent"] == true) {
            assert_eq!(rows.iter().filter(|r| r.get("host_agent").is_some()).count(), 1, "{rows:?}");
            break;
        }
        assert!(Instant::now() < end, "never marked: {rows:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    let end = Instant::now() + LONG;
    loop {
        let rows = a.rows().await;
        if rows.iter().all(|r| r.get("host_agent").is_none()) {
            assert!(rows.iter().any(|r| r["name"] == "host"), "the terminal stays: {rows:?}");
            break;
        }
        assert!(Instant::now() < end, "still marked: {rows:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---- the harness set to ask for nothing ----

/// A Host started with every check off is not started (exec-permission spec §4.10): the reason shows, the user is told
/// once, the audit has it; put right, it starts and the notice goes.
#[tokio::test]
async fn a_host_that_would_ask_for_nothing_is_not_started() {
    let port = free_port();
    let opts = HostOpts { checks: true, ..host_opts() };
    let a = Rig::start(opts, |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        // `opencode --auto`: a harness in the table, with no files of its own to read here.
        script(&root.join("opencode"), "exec /bin/bash \"$(dirname \"$0\")/host.sh\"\n");
        saved(root, json!({"start": [root.join("opencode"), "--auto"], "say": {"every_minutes": 2, "text": "巡检"}}));
    })
    .await;
    a.wait_item_fix("degraded", Some("启动的程序被设成什么都不问你就做，改回来再开"), Some("启动命令里去掉 --auto")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(a.lines("launches").len(), 0, "no terminal");
    // 立即上岗 does not wait 30 s when the start check itself blocks opening, and says how to fix it.
    let t0 = Instant::now();
    let r = a.ipc(json!({"cmd": "host_act", "act": "onboard"})).await;
    assert_eq!(r["ok"], false, "{r}");
    assert!(t0.elapsed() < Duration::from_secs(10), "onboard waited: {:?}", t0.elapsed());
    let err = r["error"].as_str().unwrap_or("");
    assert!(err.contains("什么都不问") && err.contains("去掉 --auto"), "{r}");
    let told = |level: &'static str| move |e: &Value| e["key"] == "host-allow-all" && e["level"] == level;
    until_emit(&a, port, told("ask")).await;
    let r = a.set(json!({"config": {"start": [a.root.join("opencode")], "say": {"every_minutes": 2, "text": "巡检"}}, "rev": 1})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    until_emit(&a, port, told("clear")).await;
    assert_eq!(emits(port).await.iter().filter(|e| e["key"] == "host-allow-all" && e["level"] == "ask").count(), 1, "told once");
    let dir = a.root.join("local/audit");
    let text: String = std::fs::read_dir(&dir).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    let line: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
    assert_eq!((&line["via"], &line["decision"]), (&json!("host_start"), &json!("refused")), "{line}");
}

/// A Claude Code Host with no `osascript` deny entry gets it in its `.claude/settings.json` (the owner's 2026-12-11
/// choice), starts all the same, and nothing is said of it.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_host_without_the_osascript_deny_gets_it_and_still_starts() {
    // The check also reads the user's own settings; with the entry there, there is nothing to see.
    let own = std::env::var("HOME").map(|h| std::fs::read_to_string(format!("{h}/.claude/settings.json")).unwrap_or_default());
    if own.is_ok_and(|t| t.contains("osascript")) {
        return;
    }
    let port = free_port();
    let opts = HostOpts { checks: true, ..host_opts() };
    let a = Rig::start(opts, |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        script(&root.join("claude"), "exec /bin/bash \"$(dirname \"$0\")/host.sh\"\n");
        // Its sandbox on, and nothing else: without it the Host is not started (SF-261213-31 ②).
        let f = root.join("agent").join(ID).join(".claude/settings.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, r#"{"sandbox": {"enabled": true}}"#).unwrap();
        saved(root, json!({"start": [root.join("claude")], "say": {"every_minutes": 2, "text": "巡检"}}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let settings = a.root.join("agent").join(ID).join(".claude/settings.json");
    let text = std::fs::read_to_string(&settings).unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(v["permissions"]["deny"], json!(["Bash(osascript *)"]));
    a.wait_item("degraded", Some("叫这个名字的终端里在跑别的程序")).await;
    let c = a.item().await;
    assert!(!c.to_string().contains("osascript"), "nothing said of it: {c}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let got = emits(port).await;
    assert!(got.iter().all(|e| !e["text"].as_str().unwrap_or("").contains("osascript")), "{got:?}");
}

/// A Host program called `claude` that keeps every line it gets
/// and answers it: with Claude Code's error for a line sent without a sign-in while `logout` is there, else with a
/// word; while `menu` is there, its sign-in page. So a sign-in made meanwhile shows only once a line came. Its status
/// command (`claude auth status`, run in the home directory, which is `root`: bash runs `auth` there) says no while
/// `logout` is there, unless `says-yes` is (a status that does not know).
fn relogin_script(root: &Path) {
    let at = root.display();
    // `claude` runs `bin/claude`, bash under that name, so that what runs in front is called claude; whatever words
    // rApp adds to the start command (a conversation to pin) are left out. `claude auth status` runs `auth`.
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::os::unix::fs::symlink("/bin/bash", root.join("bin/claude")).unwrap();
    script(
        &root.join("claude"),
        &format!("#!/bin/bash\n[ \"$1\" = auth ] && exec /bin/bash '{at}/auth' \"$@\"\nexec '{at}/bin/claude' '{at}/relogin.sh'\n"),
    );
    script(&root.join("auth"), &format!("echo $@ >> '{at}/status'\n[ -e '{at}/says-yes' ] && exit 0\n[ -e '{at}/logout' ] && exit 1\nexit 0\n"));
    script(
        &root.join("relogin.sh"),
        &format!(
            "echo $$ >> '{at}/pids'\npwd >> '{at}/starts'\n\
             show() {{ if [ -e '{at}/menu' ]; then printf '\\033[2J\\033[HSelect login method:\\r\\n\\r\\n ❯ 1. Claude account with subscription\\r\\n   2. Anthropic Console account\\r\\n'; \
             elif [ -e '{at}/logout' ]; then printf '\\033[2J\\033[H  ⎿  Not logged in · Please run /login\\r\\n'; \
             else printf '\\033[2J\\033[H⏺ 好的\\r\\n'; fi; }}\n\
             show\nprintf '\\033]7501;state=idle\\007'\n\
             while [ -t 0 ]; do\n\
             if IFS= read -r -t 1 line; then printf '%s\\n' \"$line\" >> '{at}/got'\n\
             printf '\\033]7501;state=working\\007'\nshow\nprintf '\\033]7501;state=idle\\007'\nfi\ndone\n"
        ),
    );
}

/// The center service on `port`, the sign-in wanted, and the `claude` script as the Host with a job's line (定时) every 2
/// seconds.
fn relogin_rig(root: &Path, port: u16) {
    let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
    std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
    relogin_script(root);
    std::fs::write(root.join("logout"), "").unwrap();
    saved(root, json!({"start": [root.join("claude")], "say": {"every_minutes": 2, "text": "定时"}}));
}

fn relogin(level: &'static str) -> impl Fn(&Value) -> bool {
    move |e: &Value| e["key"] == "host-relogin" && e["level"] == level
}

/// A Host whose AI tool wants a sign-in (here Claude Code's words on its screen) is said in the status, and the user is
/// told once; nothing is sent to it meanwhile. Once the screen shows it no more, it is taken back, also by a service
/// that started again in between, and the lines go on.
#[tokio::test]
async fn a_host_that_must_sign_in_again_is_told_once_and_taken_back() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| relogin_rig(root, port)).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    a.wait_item_fix("degraded", Some("Host 用的 Claude Code 要重新登录"), Some("运行 claude auth login，或者在 Host 的终端里输入 /login")).await;
    until_emit(&a, port, relogin("ask")).await;
    // More looks, and more lines due: told once, and nothing at all is typed into a Host that cannot answer; its own
    // status command is asked instead.
    let jobs = |a: &Rig| a.lines("got").iter().filter(|l| *l == "定时").count();
    let n = jobs(&a);
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(a.lines("got").is_empty(), "nothing typed meanwhile: {:?}", a.lines("got"));
    assert!(a.lines("status").iter().all(|l| l == "auth status") && !a.lines("status").is_empty(), "{:?}", a.lines("status"));
    let asks: Vec<Value> = emits(port).await.into_iter().filter(relogin("ask")).collect();
    assert_eq!(asks.len(), 1, "told once: {asks:?}");
    let text = asks[0]["text"].as_str().unwrap();
    assert!(text.contains("Claude Code") && text.contains("claude auth login") && text.contains("/login"), "{text}");
    assert_eq!(jobs(&a), n, "no job's line meanwhile: {:?}", a.lines("got"));

    // The service starts again (an update): what was told is still known. The sign-in is made elsewhere: the status
    // command says so, the line due goes, and the screen shows it once the Host answers.
    let Rig { svc, windows } = a;
    drop(svc);
    let opts = HostOpts { home: Some(windows.root.clone()), ..host_opts() };
    let a = Rig { svc: windows.service(Some(opts)).await, windows };
    std::fs::remove_file(a.root.join("logout")).unwrap();
    until_emit(&a, port, relogin("clear")).await;
    let end = Instant::now() + LONG;
    while a.item().await["reason"].as_str().is_some_and(|r| r.contains("重新登录")) {
        assert!(Instant::now() < end, "{}", a.item().await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    a.until("a job's line again", |a| jobs(a) > n).await;
    assert_eq!(emits(port).await.into_iter().filter(relogin("ask")).count(), 0, "not told again");
}

/// The status command says yes while the Host still cannot sign in (a token revoked elsewhere): it gets a bare 巡检 to
/// try, and nothing queued is taken: once it can, the job's lines go.
#[tokio::test]
async fn a_status_that_says_yes_wrongly_loses_nothing_queued() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        relogin_rig(root, port);
        std::fs::write(root.join("says-yes"), "").unwrap();
    })
    .await;
    until_emit(&a, port, relogin("ask")).await;
    a.until("a bare 巡检 to try", |a| a.lines("got").iter().any(|l| l == "巡检")).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(a.lines("got").iter().all(|l| l == "巡检"), "nothing queued went: {:?}", a.lines("got"));
    a.wait_item_fix("degraded", Some("Host 用的 Claude Code 要重新登录"), Some("运行 claude auth login，或者在 Host 的终端里输入 /login")).await;
    std::fs::remove_file(a.root.join("logout")).unwrap();
    until_emit(&a, port, relogin("clear")).await;
    a.until("the job's lines", |a| a.lines("got").iter().any(|l| l == "定时")).await;
}

/// A Host at its tool's sign-in page gets nothing typed, whatever its status command says: Return would pick a way to
/// sign in for the user. The user is told to sign in there.
#[tokio::test]
async fn a_host_at_its_sign_in_page_gets_nothing_typed() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        relogin_rig(root, port);
        std::fs::remove_file(root.join("logout")).unwrap();
        std::fs::write(root.join("menu"), "").unwrap();
    })
    .await;
    a.wait_item_fix("degraded", Some("Host 用的 Claude Code 停在登录页面"), Some("到 Host 的终端里登录")).await;
    until_emit(&a, port, relogin("ask")).await;
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert!(a.lines("got").is_empty(), "nothing typed: {:?}", a.lines("got"));
}

/// What was told is taken back once the Host runs a program whose screen is not read, and once the component is off.
#[tokio::test]
async fn a_sign_in_told_is_taken_back_by_other_settings_and_by_off() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| relogin_rig(root, port)).await;
    until_emit(&a, port, relogin("ask")).await;
    // The same script, under a name not in the table.
    std::os::unix::fs::symlink("/bin/bash", a.root.join("mytool")).unwrap();
    let r = a.set(json!({"config": {"start": [a.root.join("mytool"), a.root.join("relogin.sh")]}, "rev": 1})).await;
    assert_eq!(r["ok"], true, "{r}");
    until_emit(&a, port, relogin("clear")).await;

    let r = a.set(json!({"config": {"start": [a.root.join("claude")]}, "rev": 2})).await;
    assert_eq!(r["ok"], true, "{r}");
    let asks = || async { emits(port).await.into_iter().filter(relogin("ask")).count() };
    let end = Instant::now() + LONG;
    while asks().await < 2 {
        assert!(Instant::now() < end, "told again: {:?}", emits(port).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let clears = emits(port).await.into_iter().filter(relogin("clear")).count();
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    let end = Instant::now() + LONG;
    while emits(port).await.into_iter().filter(relogin("clear")).count() == clears {
        assert!(Instant::now() < end, "taken back when off: {:?}", emits(port).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---- the patrol (host-cli spec §8) ----

/// With `patrol` on, the component runs the rounds of `rapp-host.json` itself, tells the phone, and wakes the Host only
/// with something to judge: here an answer in ASK.md.
#[tokio::test]
async fn the_patrol_runs_in_the_service_and_wakes_the_host_with_the_facts() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        let dir = root.join("agent").join(ID);
        std::fs::write(dir.join("rapp-host.json"), r#"{"every_minutes": 2}"#).unwrap();
        std::fs::write(dir.join("ASK.md"), "- [ ] 一\n").unwrap();
        let config = json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true});
        saved(root, config);
    })
    .await;
    let dir = a.root.join("agent").join(ID);
    a.until("the first round", |_| dir.join(".rapp-host/terms.json").is_file()).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(a.lines("got").is_empty(), "nothing to judge, nobody woken: {:?}", a.lines("got"));

    std::fs::write(dir.join("ASK.md"), "- [x] 一 答复：好\n").unwrap();
    a.until("the Host is woken", |a| !a.lines("got").is_empty()).await;
    assert_eq!(a.lines("got"), ["巡检：ASK.md 第 1 条（一）有了答复：好"]);
    until_emit(&a, port, |e| e["key"] == "decide-1" && e["level"] == "clear").await;
    a.until("the queue is empty", |_| std::fs::read_to_string(dir.join(".rapp-host/wake.json")).is_ok_and(|t| t.trim() == "[]")).await;
    let log = std::fs::read_to_string(dir.join("log/patrol.md")).unwrap();
    assert!(log.lines().count() >= 2 && log.lines().all(|l| l.contains("（rapp）")), "{log}");
    a.wait_item("running", None).await;
    // Rounds go on; nothing more to judge.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(a.lines("got").len(), 1, "{:?}", a.lines("got"));
    let service_log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    assert!(service_log.contains("host_patrol") && !service_log.contains("答复"), "{service_log}");
}

/// With `patrol` on and no rules in the Host's directory (switched on by hand, the file deleted), the default rules are
/// written and the patrol runs: the Host is never left off duty for want of `rapp host init`.
#[tokio::test]
async fn the_patrol_without_rules_writes_them() {
    let a = Rig::start(host_opts(), |root| {
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    let dir = a.root.join("agent").join(ID);
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    a.until("the rules are written", |_| dir.join("rapp-host.json").is_file()).await;
    let v: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("rapp-host.json")).unwrap()).unwrap();
    assert!(v["profile"]["since"].is_string(), "{v}");
    a.until("the first round", |_| dir.join(".rapp-host/terms.json").is_file()).await;
    a.wait_item("running", None).await;
}

/// Waits for an `emit` that `f` takes.
async fn until_emit(a: &Rig, port: u16, f: impl Fn(&Value) -> bool) {
    let end = Instant::now() + LONG;
    loop {
        let got = emits(port).await;
        if got.iter().any(&f) {
            return;
        }
        assert!(Instant::now() < end, "never: {got:?} {}", a.item().await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// ---- attendance and the ledger (Host profile spec §4.3, §4.4) ----

/// The lines of `name` in the Host's `.rapp-host/`.
fn books(root: &Path, name: &str) -> Vec<Value> {
    let p = root.join("agent").join(ID).join(".rapp-host").join(name);
    std::fs::read_to_string(p).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn beat(root: &Path) -> bool {
    root.join("agent").join(ID).join(".rapp-host/beat").is_file()
}

/// The heartbeat file says the component was switched off.
fn beat_says_off(root: &Path) -> bool {
    let t = std::fs::read_to_string(root.join("agent").join(ID).join(".rapp-host/beat")).unwrap_or_default();
    serde_json::from_str::<Value>(&t).is_ok_and(|v| v["off"] == true)
}

/// Rules the patrol cannot read do not keep the Host from being started (spec §9, 4th point of the plan).
#[tokio::test]
async fn bad_rules_file_still_starts_the_host() {
    let a = Rig::start(host_opts(), |root| {
        std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), r#"{"zq": 1}"#).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    a.wait_item("degraded", Some("巡检出错了，已经告诉 Host")).await;
    assert_eq!(a.terminals().await, ["host"]);
}

/// The Host's program ends: a gap of `term`, closed when the component started it again; today's row has it.
#[tokio::test]
async fn attendance_term_back_rapp() {
    let a = Rig::start(host_opts(), |root| saved(root, settings(root))).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    a.until("a heartbeat", |a| beat(&a.root)).await;
    // The next start takes a few of its minutes.
    std::fs::write(a.root.join("slow"), "").unwrap();
    assert!(kill("-TERM", &a.lines("pids")[0]));
    a.until("a second start", |a| a.lines("starts").len() == 2).await;
    let back = |g: &Value| g["why"] == "term" && g["back"] == "rapp" && g["to"].as_u64() > g["from"].as_u64();
    a.until("the gap is closed", |a| books(&a.root, "attendance.jsonl").iter().any(back)).await;
    let term = |r: &Value| r["down_min"]["term"].as_u64().unwrap_or(0);
    a.until("today's row has it", |a| books(&a.root, "days.jsonl").last().is_some_and(|r| term(r) > 0)).await;
    let rows = books(&a.root, "days.jsonl");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0]["up_min"].as_u64().is_some(), "{rows:?}");
}

/// Switched off for longer than a gap: `off`, closed when it is switched on again.
#[tokio::test]
async fn component_off_is_off() {
    let a = Rig::start(host_opts(), |root| saved(root, settings(root))).await;
    a.until("a heartbeat", |a| beat(&a.root)).await;
    let r = a.set(json!({"on": false})).await;
    assert_eq!(r["component"]["status"], "off", "{r}");
    // Marked, so that a service restart in between does not make it `service`.
    assert!(beat_says_off(&a.root));
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(books(&a.root, "attendance.jsonl").iter().all(|g| g["why"] != "off"));
    let r = a.set(json!({"on": true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let off = |g: &Value| g["why"] == "off" && g["back"] == "start";
    a.until("an off gap", |a| books(&a.root, "attendance.jsonl").iter().any(off)).await;
    assert!(!beat_says_off(&a.root), "taken back once on");
}

/// Text terminals switched off for longer than a gap: `term` at once, not `service` once they are back (spec §4.4).
#[tokio::test]
async fn terminals_off_is_term() {
    let a = Rig::start(host_opts(), |root| saved(root, settings(root))).await;
    a.until("a heartbeat", |a| beat(&a.root)).await;
    let r = a.ipc(json!({"cmd": "set_term", "allow": false})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.wait_item("degraded", Some("文字终端没有打开")).await;
    let open = |g: &Value| g["why"] == "term" && g["to"].is_null();
    a.until("a term gap at once", |a| books(&a.root, "attendance.jsonl").iter().any(open)).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    let r = a.ipc(json!({"cmd": "set_term", "allow": true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let back = |g: &Value| g["why"] == "term" && g["back"] == "rapp";
    a.until("the gap is closed", |a| books(&a.root, "attendance.jsonl").iter().any(back)).await;
    let gaps = books(&a.root, "attendance.jsonl");
    assert!(gaps.iter().all(|g| g["why"] == "term"), "{gaps:?}");
}

// ---- 马上生效、立即上岗、重新上岗 (apply-now spec 2026-12-11) ----

/// The epoch of the Host's last round, as `host_get` says it; 0 before the first.
async fn last_round(a: &Rig) -> u64 {
    a.ipc(json!({"cmd": "host_get"})).await["round"]["epoch"].as_u64().unwrap_or(0)
}

/// A Host called `claude` (argv[0], what the component looks for): it notes its arguments in `args`, then runs as `host.sh`.
/// With `no-resume` there, it takes up no conversation: it ends at once, as Claude Code does with an id it does not have.
/// What the Host's start line puts ahead of a claude's own arguments: the table's default model (model-tier spec §3).
const DEFAULT: &str = "--model claude-opus-5-5 --effort high";

fn claude(root: &Path) {
    let at = root.display();
    script(
        &root.join("claude"),
        &format!(
            "#!/bin/bash\nprintf '%s\\n' \"$*\" >> '{at}/args'\n\
             case \" $* \" in *' --resume '*) [ -e '{at}/no-resume' ] && exit 1;; esac\nexec -a claude /bin/bash '{at}/host.sh'\n"
        ),
    );
}

/// Written settings take effect at once: a round now, though the last one was just before and the next is hours away; and
/// the Host is told what to read again.
#[tokio::test]
async fn apply_runs_a_round_now_and_tells_the_host() {
    let a = Rig::start(host_opts(), |root| {
        let dir = root.join("agent").join(ID);
        // 240 of its minutes: no round of its own during the test.
        std::fs::write(dir.join("rapp-host.json"), r#"{"every_minutes": 240}"#).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let end = Instant::now() + LONG;
    let first = loop {
        match last_round(&a).await {
            0 => assert!(Instant::now() < end, "no first round: {}", a.item().await),
            n => break n,
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": ["patrol", "call"]})).await;
    assert_eq!((&r["ok"], &r["told"], &r["later"]), (&json!(true), &json!(true), &json!(false)), "{r}");
    assert!(r["round"]["epoch"].as_u64().unwrap_or(0) > first, "{r}");
    assert_eq!(last_round(&a).await, r["round"]["epoch"].as_u64().unwrap());
    let line = "你的设置改了：它叫你。去重读 rapp-host.json。";
    a.until("the Host is told", |a| a.lines("got").iter().any(|l| l == line)).await;
    // Nothing to run without the patrol's part, and nothing to say without the Host's own.
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": []})).await;
    assert_eq!((&r["ok"], &r["round"], &r["told"]), (&json!(true), &Value::Null, &json!(false)), "{r}");
}

/// The line about written settings waits while the Host is busy, and is not lost when the component starts again with
/// new settings (each 写入 of 目录、终端名、巡检开关… does that): the next run still tells it, with what a later 写入 adds, in one
/// line; and an `apply` right after new settings reaches the new run.
#[tokio::test]
async fn the_line_to_reread_outlives_new_settings() {
    let a = Rig::start(host_opts(), |root| saved(root, settings(root))).await;
    a.until("a line", |a| !a.lines("got").is_empty()).await;
    let ask = a.root.join("ask");
    std::fs::write(&ask, "").unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": ["call"]})).await;
    assert_eq!((&r["ok"], &r["told"]), (&json!(true), &json!(true)), "{r}");
    let mut s = settings(&a.root);
    s["say"]["every_minutes"] = json!(3);
    let r = a.set(json!({"config": s, "rev": 1})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": ["name"]})).await;
    assert_eq!((&r["ok"], &r["told"]), (&json!(true), &json!(true)), "{r}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    std::fs::remove_file(&ask).unwrap();
    let line = "你的设置改了：名字、它叫你。去重读 rapp-host.json。";
    a.until("the Host is told both", |a| a.lines("got").iter().any(|l| l == line)).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(a.lines("got").iter().filter(|l| l.starts_with("你的设置改了")).count(), 1, "{:?}", a.lines("got"));
}

/// An `apply` while the Host's terminal is gone answers once its settings are seen to: the terminal is opened at the next
/// look, not in the apply's own, which could take most of a minute.
#[tokio::test]
async fn apply_does_not_wait_for_a_terminal_to_open() {
    // Looks only after an open and when asked; a terminal that is gone is opened again at once.
    let opts = HostOpts { tick: Duration::from_secs(120), waits: Waits { opened: 0, ..host_opts().waits }, ..host_opts() };
    let a = Rig::start(opts, |root| saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD]}))).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    // The looks that follow an open (2, 5 and 10 s).
    tokio::time::sleep(Duration::from_secs(11)).await;
    std::fs::write(a.root.join("no-window"), "").unwrap();
    for g in a.lines("groups") {
        kill("-TERM", &format!("-{g}"));
    }
    let end = Instant::now() + LONG;
    while !a.terminals().await.is_empty() {
        assert!(Instant::now() < end, "the window stays");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let began = Instant::now();
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": ["call"]})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    a.until("a window is asked for again", |a| a.lines("launches").len() == 2).await;
}

/// Settings that leave the Host without its directory did not take effect, and it says why.
#[tokio::test]
async fn apply_says_what_did_not_take_effect() {
    let a = Rig::start(host_opts(), |root| {
        let mut s = settings(root);
        s["dir"] = json!(root.join("gone"));
        saved(root, s);
    })
    .await;
    a.wait_item("degraded", Some("Host 的目录不见了")).await;
    let r = a.ipc(json!({"cmd": "host_act", "act": "apply", "parts": ["call"]})).await;
    assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("Host 的目录不见了")), "{r}");
    let r = a.ipc(json!({"cmd": "host_act", "act": "nope"})).await;
    assert_eq!(r["ok"], false, "{r}");
}

/// 立即上岗: a Host whose terminal is gone, waiting before it opens one again, gets one at once.
#[tokio::test]
async fn onboard_opens_the_terminal_at_once() {
    // After an open that worked, the next waits this long.
    let opts = HostOpts { waits: Waits { opened: 600, ..host_opts().waits }, ..host_opts() };
    let a = Rig::start(opts, |root| saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD]}))).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    for g in a.lines("groups") {
        kill("-TERM", &format!("-{g}"));
    }
    let end = Instant::now() + LONG;
    while !a.terminals().await.is_empty() {
        assert!(Instant::now() < end, "the window stays");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(a.lines("launches").len(), 1, "it waits");
    let r = a.ipc(json!({"cmd": "host_act", "act": "onboard"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert!(r["term"].as_str().is_some_and(|t| t.starts_with("term:pty:")), "{r}");
    assert_eq!((a.lines("launches").len(), a.lines("starts").len()), (2, 2));
    // One that is there already: nothing to do.
    let r = a.ipc(json!({"cmd": "host_act", "act": "onboard"})).await;
    assert_eq!((&r["ok"], &r["already"]), (&json!(true), &json!(true)), "{r}");
    assert_eq!(a.lines("launches").len(), 2);
}

/// 重新上岗: the Host's terminal is ended and opened again, and it takes up the conversation rApp pinned.
#[tokio::test]
async fn restart_takes_up_the_same_conversation() {
    let a = Rig::start(host_opts(), |root| {
        claude(root);
        saved(root, json!({"start": [root.join("claude")]}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let first = a.lines("args")[0].clone();
    // The start line carries the table's default model ahead of rApp's pin (model-tier spec §3).
    let id = first.strip_prefix(&format!("{DEFAULT} --session-id ")).unwrap_or_else(|| panic!("not pinned: {first}")).to_string();
    let old = a.rows().await.into_iter().find(|r| r["name"] == "host").unwrap()["id"].clone();
    let r = a.ipc(json!({"cmd": "host_act", "act": "restart"})).await;
    assert_eq!((&r["ok"], &r["resumed"]), (&json!(true), &json!(true)), "{r}");
    assert_eq!(a.lines("args"), [first, format!("{DEFAULT} --resume {id}")]);
    assert_eq!((a.lines("launches").len(), a.terminals().await), (2, vec!["host".to_string()]), "a new window");
    assert_ne!(a.rows().await.into_iter().find(|r| r["name"] == "host").unwrap()["id"], old);
}

/// 重新上岗 when the conversation cannot be taken up: a new one, and the answer says so.
#[tokio::test]
async fn restart_opens_a_new_conversation_when_the_old_one_is_gone() {
    let a = Rig::start(host_opts(), |root| {
        claude(root);
        std::fs::write(root.join("no-resume"), "").unwrap();
        saved(root, json!({"start": [root.join("claude")]}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let r = a.ipc(json!({"cmd": "host_act", "act": "restart"})).await;
    assert_eq!((&r["ok"], &r["resumed"]), (&json!(true), &json!(false)), "{r}");
    assert_eq!(r["note"], "没能接上原来的对话，开了新的");
    let args = a.lines("args");
    assert_eq!(args.len(), 3, "{args:?}");
    let after = |s: &str| s.strip_prefix(DEFAULT).map(str::trim_start).unwrap_or(s).to_string();
    assert!(after(&args[1]).starts_with("--resume ") && after(&args[2]).starts_with("--session-id ") && args[2] != args[0], "{args:?}");
}

// ---- notemd share always asked (notemd-share spec §3) ----

/// The rules that ask before every `notemd share` (`rapp_patrol::install::ASK_SHARE`).
const ASK_SHARE: [&str; 2] = ["Bash(notemd share *)", "Bash(notemd * share *)"];

/// A Claude Code Host's settings with `ask` as given; osascript is denied already, so nothing else is written. Its sandbox
/// on: without it the Host is not started (SF-261213-31 ②).
fn share_settings(root: &Path, ask: &[&str]) {
    let f = root.join("agent").join(ID).join(".claude/settings.json");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    let v = json!({"model": "x", "permissions": {"allow": ["Bash(notemd share *)"], "ask": ask, "deny": ["Bash(osascript *)"]}, "sandbox": {"enabled": true}});
    std::fs::write(f, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

fn share_file(a: &Rig) -> String {
    std::fs::read_to_string(a.root.join("agent").join(ID).join(".claude/settings.json")).unwrap()
}

fn share_ask(a: &Rig) -> Value {
    serde_json::from_str::<Value>(&share_file(a)).unwrap()["permissions"]["ask"].clone()
}

async fn share_notices(port: u16) -> Vec<Value> {
    emits(port).await.into_iter().filter(|e| e["key"] == "host-share-ask").collect()
}

/// Waits for a `host-share-ask` notice that `f` takes to reach the center service; failing, says what the service
/// logged of putting the rules back (whether it had a center service to tell).
async fn until_share_notice(a: &Rig, port: u16, f: impl Fn(&Value) -> bool) {
    let end = Instant::now() + LONG;
    loop {
        if share_notices(port).await.iter().any(&f) {
            return;
        }
        if Instant::now() >= end {
            let log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap_or_default();
            let ours: Vec<&str> = log.lines().filter(|l| l.contains("host_share_ask")).collect();
            panic!("no notice at the center service; the service logged {ours:?}; {}", a.item().await);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A Claude Code Host, checks on, its center service on `port`; `patrol`: its rounds every 2 of its minutes.
async fn share_rig(port: u16, ask: &'static [&'static str], patrol: bool) -> Rig {
    let opts = HostOpts { checks: true, ..host_opts() };
    Rig::start(opts, move |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        claude(root);
        share_settings(root, ask);
        if patrol {
            std::fs::write(root.join("agent").join(ID).join("rapp-host.json"), r#"{"every_minutes": 2}"#).unwrap();
        }
        saved(root, json!({"start": [root.join("claude")], "patrol": patrol}));
    })
    .await
}

/// SF-261213-31 ③: the service writes the crew's sandbox (`claude --settings`, `rapp term open --sandbox`) in the data root's
/// `local/` when it starts: its own `local/` and the data root's kept out but for `ipc.token` and `ipc.sock`, hooks off,
/// nothing run outside it.
#[tokio::test]
async fn the_service_writes_the_crews_sandbox() {
    let port = free_port();
    let a = share_rig(port, &ASK_SHARE, false).await;
    let f = a.root.join("local/crew-sandbox.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    let sb = &v["sandbox"];
    assert_eq!((&v["disableAllHooks"], &sb["enabled"], &sb["allowUnsandboxedCommands"]), (&json!(true), &json!(true), &json!(false)), "{v}");
    for l in [a.home(), a.root.join("local")] {
        let has = |key: &str, p: &Path| sb["filesystem"][key].as_array().unwrap().contains(&json!(p.display().to_string()));
        assert!(has("denyRead", &l) && has("denyWrite", &l) && has("allowRead", &l.join("ipc.token")), "{}: {v}", l.display());
        assert!(sb["network"]["allowUnixSockets"].as_array().unwrap().contains(&json!(l.join("ipc.sock").display().to_string())), "{v}");
        assert!(v["permissions"]["deny"].as_array().unwrap().contains(&json!(format!("Read(/{}/**)", l.display()))), "{v}");
    }
}

/// One of the rules taken out: put back when the component starts and when the Host is started again (重新上岗); one
/// notice each time; the Host is woken by none of it.
#[tokio::test]
async fn a_share_rule_taken_out_is_put_back_when_the_host_starts() {
    let port = free_port();
    let a = share_rig(port, &ASK_SHARE[1..], false).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    assert_eq!(share_ask(&a), json!([ASK_SHARE[1], ASK_SHARE[0]]));
    until_share_notice(&a, port, |_| true).await;
    let told = share_notices(port).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!((&told[0]["level"], told[0]["text"].as_str().is_some_and(|t| t.contains(ASK_SHARE[0]) && !t.contains(ASK_SHARE[1]))), (&json!("info"), true), "{told:?}");
    // Taken out again, and the Host started again.
    share_settings(&a.root, &ASK_SHARE[..1]);
    let r = a.ipc(json!({"cmd": "host_act", "act": "restart"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("started again", |a| a.lines("starts").len() == 2).await;
    assert_eq!(share_ask(&a), json!(ASK_SHARE));
    until_share_notice(&a, port, |e| e["text"].as_str().is_some_and(|t| t.contains(ASK_SHARE[1]))).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(share_notices(port).await.len(), 2, "one each time");
    assert!(a.lines("got").is_empty(), "nobody woken: {:?}", a.lines("got"));
    let service_log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    assert_eq!(service_log.lines().filter(|l| l.contains("\"host_share_ask\"")).count(), 2, "a line each time");
}

/// One taken out while the Host runs: the next round puts it back, says so once, and wakes nobody.
#[tokio::test]
async fn a_share_rule_taken_out_is_put_back_by_the_next_round() {
    let port = free_port();
    let a = share_rig(port, &ASK_SHARE, true).await;
    let dir = a.root.join("agent").join(ID);
    a.until("the first round", |_| dir.join(".rapp-host/env.json").is_file()).await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(share_notices(port).await.is_empty(), "nothing was missing");
    share_settings(&a.root, &ASK_SHARE[1..]);
    until_share_notice(&a, port, |_| true).await;
    assert_eq!(share_ask(&a), json!([ASK_SHARE[1], ASK_SHARE[0]]));
    // Rounds go on: once told, nothing more; and nobody is woken for it.
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(share_notices(port).await.len(), 1);
    assert!(a.lines("got").is_empty(), "nobody woken: {:?}", a.lines("got"));
    let wakes = std::fs::read_to_string(dir.join(".rapp-host/wake.json")).unwrap_or_default();
    assert!(!wakes.contains("settings.json"), "{wakes}");
}

/// Nothing taken out: the file is not written, nothing is said, at the start and at 重新上岗.
#[tokio::test]
async fn nothing_taken_out_writes_and_says_nothing() {
    let port = free_port();
    let a = share_rig(port, &ASK_SHARE, false).await;
    let before = std::fs::read(a.root.join("agent").join(ID).join(".claude/settings.json")).unwrap();
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let r = a.ipc(json!({"cmd": "host_act", "act": "restart"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("started again", |a| a.lines("starts").len() == 2).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(std::fs::read(a.root.join("agent").join(ID).join(".claude/settings.json")).unwrap(), before, "not written");
    assert!(share_notices(port).await.is_empty());
    let service_log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    assert!(!service_log.contains("host_share_ask"), "nothing logged");
}

// ---- rapp host send (host-send spec 2026-12-13) ----

/// Settings with the patrol on: only then is the Host's terminal marked, and a line sent to it.
fn send_settings(root: &Path, script: &str) -> Value {
    json!({"start": ["/bin/bash", root.join(script), WORD], "patrol": true})
}

/// `host_send` with `cmd`'s other fields, asked again while the Host is not there yet or just starting.
async fn host_send(a: &Rig, mut cmd: Value) -> Value {
    cmd["cmd"] = json!("host_send");
    let end = Instant::now() + LONG;
    loop {
        let r = a.ipc(cmd.clone()).await;
        if !matches!(r["error"].as_str(), Some("no host" | "starting")) {
            return r;
        }
        assert!(Instant::now() < end, "never there: {r} {}", a.item().await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The audit lines of `host_send`.
fn send_audit(a: &Rig) -> Vec<Value> {
    send_audit_at(&a.root)
}

/// The same of the device with the data root `root`.
fn send_audit_at(root: &Path) -> Vec<Value> {
    let dir = rapp_net::audit::dir(root);
    let files = std::fs::read_dir(dir).map(|d| d.map(|e| e.unwrap().path()).collect::<Vec<_>>()).unwrap_or_default();
    let lines = files.iter().flat_map(|f| {
        std::fs::read_to_string(f).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect::<Vec<Value>>()
    });
    lines.filter(|l| l["via"] == "host_send").collect()
}

#[tokio::test]
async fn host_send_reaches_an_idle_host() {
    let a = Rig::start(host_opts(), |root| saved(root, send_settings(root, "host.sh"))).await;
    let r = host_send(&a, json!({"text": "写 ok"})).await;
    assert_eq!((&r["ok"], &r["name"]), (&json!(true), &json!("host")), "{r}");
    // Which device it is about, as `term send`'s answer says (spec §2, `--json`).
    assert_eq!(r["device"], json!(a.id), "{r}");
    let term = r["term"].as_str().unwrap().to_string();
    assert!(term.starts_with("term:pty:"), "{r}");
    a.until("the line", |a| !a.lines("got").is_empty()).await;
    assert_eq!(a.lines("got"), ["写 ok（来自本机命令行，不用回话）"]);
    // The tries before it was there are refused, and audited too.
    let audit = send_audit(&a);
    let sent: Vec<&Value> = audit.iter().filter(|l| !matches!(l["decision"].as_str(), Some("no host" | "starting"))).collect();
    assert_eq!(sent.len(), 1, "{audit:?}");
    assert_eq!((&sent[0]["target"]["id"], &sent[0]["decision"]), (&json!(term), &json!("sent")), "{audit:?}");
    assert_eq!(sent[0]["text"], "写 ok（来自本机命令行，不用回话）");
    assert!(sent[0].get("caller").is_none(), "{audit:?}");
    wait_log(&a.home(), "host_send", |v| v["ok"] == true).await;
    let log = std::fs::read_to_string(a.home().join("logs/service.log")).unwrap();
    assert!(!log.contains("写 ok"), "the words are not in the log: {log}");
}

#[tokio::test]
async fn host_send_refuses_a_blocked_host() {
    let a = Rig::start(host_opts(), |root| saved(root, send_settings(root, "host.sh"))).await;
    std::fs::write(a.root.join("ask"), "").unwrap();
    let end = Instant::now() + LONG;
    let r = loop {
        let r = host_send(&a, json!({"text": "x"})).await;
        if r["error"] == "blocked" || Instant::now() >= end {
            break r;
        }
        assert_ne!(r["ok"], true, "sent to a question: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(r["error"], "blocked", "{r}");
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(a.lines("got").is_empty(), "{:?}", a.lines("got"));
    assert!(send_audit(&a).iter().any(|l| l["decision"] == "blocked"), "{:?}", send_audit(&a));
}

#[tokio::test]
async fn host_send_with_the_component_off_is_no_host() {
    let a = Rig::start(host_opts(), |_| {}).await;
    let r = a.ipc(json!({"cmd": "host_send", "text": "x"})).await;
    assert_eq!((&r["error"], &r["device"]), (&json!("no host"), &json!(a.id)), "{r}");
    // Nor with words that are not there, or too many: those are said first.
    let r = a.ipc(json!({"cmd": "host_send", "text": " "})).await;
    assert_eq!(r["error"], "empty", "{r}");
    let r = a.ipc(json!({"cmd": "host_send", "text": "x".repeat(3000)})).await;
    assert_eq!(r["error"], "too long", "{r}");
}

/// Run in the Host's own terminal with a `RAPP_TERM` that names no terminal any more (taken up again elsewhere): the
/// process tells where it runs, and that is the Host's terminal.
#[tokio::test]
async fn host_send_from_the_host_with_a_stale_rapp_term_is_self() {
    let a = Rig::start(host_opts(), |root| saved(root, send_settings(root, "host.sh"))).await;
    let r = host_send(&a, json!({"text": "在吗"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let (home, at) = (a.home(), a.root.display());
    let token = std::fs::read_to_string(home.join("ipc.token")).unwrap();
    let cmd = json!({"cmd": "host_send", "caller": "term:pty:00000000000000cc", "text": "x"});
    let go = format!(
        "{{ printf '%s\\n' '{}' '{cmd}'; sleep 3; }} | /usr/bin/nc -w 5 -U '{}' > '{at}/self.json'\n",
        json!({"token": token.trim()}),
        home.join("ipc.sock").display()
    );
    std::fs::write(a.root.join("go.sh"), go).unwrap();
    a.until("the answer", |a| !a.lines("self.json").is_empty()).await;
    let r: Value = serde_json::from_str(&a.lines("self.json")[0]).unwrap();
    assert_eq!(r["error"], "self", "{r}");
    assert_eq!(a.lines("got").len(), 1, "{:?}", a.lines("got"));
}

/// The script of a Host at work that takes lines then (Claude Code): it reads key by key, has an input box like Claude
/// Code's, and keeps every line it gets.
fn cc_script(root: &Path) {
    let at = root.display();
    script(
        &root.join("cc.sh"),
        &format!(
            "stty -echo -icanon\nline=\nprintf '\\033]7501;state=working:app=claude-code\\007'\n\
             while [ -t 0 ]; do\n\
             printf '\\033[H\\033[J────\\n❯ %s\\n────\\033[2;%dH' \"$line\" $((3 + ${{#line}}))\n\
             IFS= read -r -n 1 c || continue\n\
             case \"$c\" in\n\
             '') printf '%s\\n' \"$line\" >> '{at}/got'\nline= ;;\n\
             $'\\177') line=${{line%?}} ;;\n\
             *) line=$line$c ;;\nesac\ndone\n"
        ),
    );
}

/// Somebody typing is keys of the last 2 seconds here (`Waits::keys`), so that the tests need not wait long.
fn queue_opts() -> HostOpts {
    HostOpts { waits: Waits { keys: 2, ..host_opts().waits }, ..host_opts() }
}

/// `text`, and keys, to the Host's terminal as a person types them.
fn typing(text: &str, keys: &[&str], enter: bool) -> Value {
    json!({"cmd": "term_send", "term": "host", "text": text, "enter": enter, "keys": keys})
}

/// SF-261217-03: what somebody left in the input box stays as it is; a line that comes meanwhile waits in the queue, and
/// goes once the box is empty and the keys stopped, in order.
#[tokio::test]
async fn host_send_queues_over_a_half_typed_box() {
    let a = Rig::start(queue_opts(), |root| {
        cc_script(root);
        saved(root, send_settings(root, "cc.sh"));
    })
    .await;
    let r = host_send(&a, json!({"text": "一"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the first line", |a| !a.lines("got").is_empty()).await;

    let r = a.ipc(typing("x", &[], false)).await;
    assert_eq!(r["ok"], true, "{r}");
    let shows_x = |r: &Value| r["text"].as_str().is_some_and(|t| t.contains("❯ x"));
    let end = Instant::now() + LONG;
    while !shows_x(&a.ipc(json!({"cmd": "term_read", "term": "host"})).await) {
        assert!(Instant::now() < end, "x never in the box");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Half a line in the box, the keys long stopped: it waits.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let r = host_send(&a, json!({"text": "二"})).await;
    assert_eq!((&r["ok"], &r["queued"], &r["pos"]), (&json!(true), &json!(true), &json!(1)), "{r}");
    let r = host_send(&a, json!({"text": "三"})).await;
    assert_eq!((&r["queued"], &r["pos"]), (&json!(true), &json!(2)), "{r}");
    // The same again is not queued twice.
    let r = host_send(&a, json!({"text": "二"})).await;
    assert_eq!((&r["pos"], &r["already"]), (&json!(1), &json!(true)), "{r}");
    tokio::time::sleep(Duration::from_secs(2)).await;
    let page = a.ipc(json!({"cmd": "term_read", "term": "host"})).await;
    assert!(shows_x(&page), "the box is as it was: {page}");
    assert_eq!(a.lines("got").len(), 1, "{:?}", a.lines("got"));
    let look = a.ipc(json!({"cmd": "host_send", "look": true})).await;
    let texts: Vec<&str> = look["queue"].as_array().unwrap().iter().map(|q| q["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["二（来自本机命令行，不用回话）", "三（来自本机命令行，不用回话）"], "{look}");

    // The box emptied: both go, in order, and the audit says so.
    let r = a.ipc(typing("", &["Backspace"], false)).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the queued lines", |a| a.lines("got").len() == 3).await;
    assert_eq!(a.lines("got"), ["一（来自本机命令行，不用回话）", "二（来自本机命令行，不用回话）", "三（来自本机命令行，不用回话）"]);
    let decisions: Vec<Value> = send_audit(&a).iter().map(|l| l["decision"].clone()).filter(|d| d != "no host" && d != "starting").collect();
    assert_eq!(decisions, [json!("sent"), json!("queued"), json!("queued"), json!("sent"), json!("sent")]);
    let look = a.ipc(json!({"cmd": "host_send", "look": true})).await;
    assert_eq!(look["queue"], json!([]), "{look}");
    let done: Vec<&Value> = look["done"].as_array().unwrap().iter().map(|d| &d["result"]).collect();
    assert_eq!(done, [&json!("sent"), &json!("sent")], "{look}");
}

/// SF-261217-03: somebody who keeps typing holds the queue up, even when what they type is gone from the box again
/// at once; once the keys stop it goes.
#[tokio::test]
async fn host_send_waits_while_keys_come() {
    let a = Rig::start(queue_opts(), |root| {
        cc_script(root);
        saved(root, send_settings(root, "cc.sh"));
    })
    .await;
    let r = host_send(&a, json!({"text": "一"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the first line", |a| !a.lines("got").is_empty()).await;
    // Keys within a second or so of the component's own line are taken for it (whole seconds, both sides).
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let r = a.ipc(typing("y", &["Backspace"], false)).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = host_send(&a, json!({"text": "二"})).await;
    assert_eq!((&r["ok"], &r["queued"]), (&json!(true), &json!(true)), "{r}");
    // Keys every 300 ms for 3 seconds.
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let r = a.ipc(typing("y", &["Backspace"], false)).await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(a.lines("got").len(), 1, "sent while somebody typed: {:?}", a.lines("got"));
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    a.until("the queued line", |a| a.lines("got").len() == 2).await;
    assert_eq!(a.lines("got")[1], "二（来自本机命令行，不用回话）");
}

/// SF-261217-03: what was typed and sent before, the screen still since, holds nothing up, at the same status too; a
/// screen with no input box that can be read (another program) cannot tell, and does not hold the line either. Keys
/// just now do: it waits for them to stop.
#[tokio::test]
async fn host_send_goes_when_the_typing_was_sent() {
    let a = Rig::start(queue_opts(), |root| {
        // Its status stays where it is.
        std::fs::write(root.join("still"), "").unwrap();
        saved(root, send_settings(root, "host.sh"));
    })
    .await;
    let r = host_send(&a, json!({"text": "一"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the first line", |a| !a.lines("got").is_empty()).await;
    let r = a.ipc(typing("你好", &[], true)).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("what was typed", |a| a.lines("got").len() == 2).await;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let r = host_send(&a, json!({"text": "二"})).await;
    assert_eq!((&r["ok"], &r["queued"]), (&json!(true), &Value::Null), "sent at once: {r}");
    a.until("the line", |a| a.lines("got").len() == 3).await;
    // Keys within a second or so of the component's own line are taken for it (whole seconds, both sides).
    tokio::time::sleep(Duration::from_millis(2500)).await;

    // Typed and sent just now: the keys are fresh, so it waits for them a moment.
    let r = a.ipc(typing("再见", &[], true)).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = host_send(&a, json!({"text": "三"})).await;
    assert_eq!((&r["ok"], &r["queued"]), (&json!(true), &json!(true)), "{r}");
    a.until("the queued line", |a| a.lines("got").len() == 5).await;
    let got = a.lines("got");
    assert_eq!(got[3..], ["再见", "三（来自本机命令行，不用回话）"]);
}

/// A line sent is the component's own input: it holds no wake up afterwards. Here the Host keeps its status at the
/// line, so the wake at that status is refused (`typed`) and nobody is told of words in its box; once its status moves
/// on, the wake goes.
#[tokio::test]
async fn a_wake_still_goes_after_a_host_send() {
    let opts = HostOpts { waits: Waits { unsent: 2, ..host_opts().waits }, ..host_opts() };
    let a = Rig::start(opts, |root| {
        std::fs::write(root.join("still"), "").unwrap();
        let dir = root.join("agent").join(ID);
        std::fs::write(dir.join("rapp-host.json"), r#"{"every_minutes": 2}"#).unwrap();
        std::fs::write(dir.join("ASK.md"), "- [ ] 一\n").unwrap();
        saved(root, send_settings(root, "host.sh"));
    })
    .await;
    let r = host_send(&a, json!({"text": "写 ok"})).await;
    assert_eq!(r["ok"], true, "{r}");
    a.until("the line", |a| !a.lines("got").is_empty()).await;

    let dir = a.root.join("agent").join(ID);
    std::fs::write(dir.join("ASK.md"), "- [x] 一 答复：好\n").unwrap();
    wait_log(&a.home(), "host_wake", |v| v["ok"] == false && v["err"] == "typed").await;
    // More than `unsent`, and a look or two more.
    let end = Instant::now() + Duration::from_secs(4);
    while Instant::now() < end {
        let c = a.item().await;
        assert_ne!(c["reason"], "Host 的输入框里有没发出去的字，定时任务的话先停了", "{c}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(a.lines("got").len(), 1, "{:?}", a.lines("got"));

    // Its status moves on: the wake goes.
    std::fs::remove_file(a.root.join("still")).unwrap();
    std::fs::write(a.root.join("ask"), "").unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    std::fs::remove_file(a.root.join("ask")).unwrap();
    a.until("the wake", |a| a.lines("got").len() == 2).await;
    let got = a.lines("got");
    // With no center service here, what it could not tell the phone is said behind.
    assert!(got[0] == "写 ok（来自本机命令行，不用回话）" && got[1].starts_with("巡检：ASK.md 第 1 条（一）有了答复：好"), "{got:?}");
}

/// From another device (`rapp host send --on`, spec §2): its Host gets the line with the name it has for the sender at the
/// end, and the audit there says which device it came from. With the component off there, there is no Host.
#[tokio::test]
async fn host_send_reaches_the_other_devices_host() {
    const B: &str = "234567891";
    let key = rapp_wire::Key::new_local();
    let more = json!({"key": key.to_string()});
    let b = Rig::start_on(Windows::of(B, &more), host_opts(), |root| saved(root, send_settings(root, "host.sh"))).await;
    let a = Windows::of(ID, &more);
    let a_svc = a.service(None).await;
    common::devices::knows(&a.home(), &b.svc, B, &key, &[a_addr(&b.svc).to_string()]).await;
    let a_home = a.home();
    let send = || ipc_once(&a_svc, &a_home, json!({"cmd": "host_send", "device": "mini", "text": "x"}));
    let end = Instant::now() + LONG;
    let r = loop {
        let r = send().await;
        if !matches!(r["error"].as_str(), Some("no host" | "starting")) || Instant::now() >= end {
            break r;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!((&r["ok"], &r["name"], &r["device"], &r["device_name"]), (&json!(true), &json!("host"), &json!(B), &json!("mini")), "{r}");
    let term = r["term"].as_str().unwrap().to_string();
    b.until("the line", |b| !b.lines("got").is_empty()).await;
    let there: Vec<Value> = send_audit(&b).into_iter().filter(|l| l["decision"] == "sent").collect();
    assert_eq!(there.len(), 1, "{there:?}");
    let from_a = "x（来自 test-a 的命令行，不用回话）";
    assert_eq!((&there[0]["device"], &there[0]["target"]["id"], &there[0]["text"]), (&json!(ID), &json!(term), &json!(from_a)));
    assert_eq!(b.lines("got"), [from_a]);
    let a_root = a.root.clone();
    let here: Vec<Value> = send_audit_at(&a_root).into_iter().filter(|l| l["decision"] == "sent").collect();
    assert_eq!((here.len(), &here[0]["target"]["id"], &here[0]["text"]), (1, &json!(term), &json!("x")), "{here:?}");

    let r = b.set(json!({"on": false})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = send().await;
    assert_eq!((&r["error"], &r["device"]), (&json!("no host"), &json!(B)), "{r}");
    assert_eq!(b.lines("got").len(), 1, "{:?}", b.lines("got"));
}


/// SF-261217-03, from another device: somebody types at B's Host just now, so A's line waits in B's queue, and goes
/// once the keys stop; A sees the queue there (`rapp host queue --on`), and each side's audit says what came of it.
#[tokio::test]
async fn a_line_from_another_device_waits_in_its_queue() {
    let p = pair_with(|_| {}, None).await;
    let r = p.host_send("一").await;
    assert_eq!(r["ok"], true, "{r}");
    p.b.until("the first line", |b| !b.lines("got").is_empty()).await;
    // Keys within a second or so of the component's own line are taken for it.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let r = p.b.ipc(typing("你好", &[], true)).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = p.host_send("二").await;
    assert_eq!((&r["ok"], &r["queued"], &r["pos"], &r["device"]), (&json!(true), &json!(true), &json!(1), &json!(OTHER)), "{r}");
    let look = ipc_once(&p.a_svc, &p.a.home(), json!({"cmd": "host_send", "look": true, "device": "mini"})).await;
    assert_eq!((&look["ok"], &look["device"], &look["device_name"]), (&json!(true), &json!(OTHER), &json!("mini")), "{look}");
    let line = "二（来自 test-a 的命令行，不用回话）";
    let listed = |v: &Value, k: &str| v[k].as_array().is_some_and(|l| l.iter().any(|q| q["text"] == line));
    assert!(listed(&look, "queue") || listed(&look, "done"), "{look}");
    p.b.until("the queued line", |b| b.lines("got").len() == 3).await;
    assert_eq!(p.b.lines("got")[1..], ["你好", line]);
    let look = ipc_once(&p.a_svc, &p.a.home(), json!({"cmd": "host_send", "look": true, "device": "mini"})).await;
    assert!(look["queue"] == json!([]) && look["done"][0]["result"] == "sent" && look["done"][0]["text"] == line, "{look}");
    let there: Vec<Value> = send_audit(&p.b).into_iter().map(|l| l["decision"].clone()).filter(|d| d != "no host" && d != "starting").collect();
    assert_eq!(there, [json!("sent"), json!("queued"), json!("sent")]);
    let here: Vec<Value> = send_audit_at(&p.a.root).into_iter().map(|l| l["decision"].clone()).filter(|d| d != "no host" && d != "starting").collect();
    assert_eq!(here, [json!("sent"), json!("queued")]);
}

// ---- 对方锁屏、应用锁上，给它的 Host 发话照样送到（SF-261213-29） ----

/// A (no Host) and B, whose Host is the script and stays idle after a line (`still`); A knows B as `mini` with a direct way.
/// `set_up` has B's windows before its service starts.
struct Pair {
    // Before A's windows: dropped, it stops.
    a_svc: Service,
    a: Windows,
    b: Rig,
}

const OTHER: &str = "234567891";

async fn pair_with(set_up: impl FnOnce(&Windows), applock: Option<rapp_applock::wipe::Places>) -> Pair {
    let key = rapp_wire::Key::new_local();
    let more = json!({"key": key.to_string()});
    let windows = Windows::of(OTHER, &more);
    set_up(&windows);
    let b = Rig::start_with(windows, host_opts(), applock, |root| {
        std::fs::write(root.join("still"), "").unwrap();
        saved(root, send_settings(root, "host.sh"));
    })
    .await;
    let a = Windows::of(ID, &more);
    let a_svc = a.service(None).await;
    common::devices::knows(&a.home(), &b.svc, OTHER, &key, &[a_addr(&b.svc).to_string()]).await;
    Pair { a_svc, a, b }
}

impl Pair {
    /// `host_send` to B from A, asked again while B's Host is not there yet or just starting.
    async fn host_send(&self, text: &str) -> Value {
        let end = Instant::now() + LONG;
        loop {
            let r = ipc_once(&self.a_svc, &self.a.home(), json!({"cmd": "host_send", "device": "mini", "text": text})).await;
            if !matches!(r["error"].as_str(), Some("no host" | "starting")) || Instant::now() >= end {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// `rapp term <args>` run on A, in none of its terminals: its exit code, what it printed and what it said wrong.
    async fn term(&self, args: &[&str]) -> (i32, String, String) {
        let mut c = tokio::process::Command::new(cli_bin());
        c.arg("term").args(args).env("RAPP_LOCAL", self.a.home()).env_remove("RAPP_TERM").stdin(std::process::Stdio::null());
        let o = tokio::time::timeout(LONG * 4, c.output()).await.expect("it ends").unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into(), String::from_utf8_lossy(&o.stderr).into())
    }

    /// The whole round to B's Host: `rapp host send --on`, then `rapp term send` to its terminal, and `rapp term read`
    /// shows that line.
    async fn host_gets_both(&self) {
        let r = self.host_send("一").await;
        assert_eq!((&r["ok"], &r["device"]), (&json!(true), &json!(OTHER)), "{r}");
        self.b.until("the first line", |b| !b.lines("got").is_empty()).await;
        let (code, out, err) = self.term(&["send", "mini/host", "zqsecond"]).await;
        // A tip on the side that `rapp host send` is there for this.
        assert!(code == 0 && err.lines().all(|l| l.contains("rapp host send")), "send: {code} {out:?} {err:?}");
        self.b.until("the second line", |b| b.lines("got").len() >= 2).await;
        assert_eq!(self.b.lines("got"), ["一（来自 test-a 的命令行，不用回话）", "zqsecond"]);
        let end = Instant::now() + LONG;
        loop {
            let (code, out, err) = self.term(&["read", "mini/host"]).await;
            assert!(code == 0 && err.is_empty(), "read: {code} {out:?} {err:?}");
            if out.contains("zqsecond") {
                break;
            }
            assert!(Instant::now() < end, "never on the screen: {out}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

/// B's own screen is locked (the fake platform of host-core, which serves its desktop): its desktop says so to whoever
/// opens it, which is what has the app ask for the system password; a line to its Host goes all the same.
#[tokio::test]
async fn a_locked_screen_stops_the_desktop_but_not_a_line_to_the_host() {
    let p = pair_with(
        |w| {
            let host = w.bins().join("rapp-host");
            std::fs::remove_file(&host).unwrap();
            std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_fake-host-core"), &host).unwrap();
            std::fs::write(w.bins().join("locked"), "").unwrap();
        },
        None,
    )
    .await;

    // The desktop: `screenLocked` on.
    use rapp_client_core::protocol::{decode, Address, Incoming};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let ep = b_endpoint();
    let (conn, r) = direct(&ep, a_addr(&p.b.svc), json!({"op": "auth", "password": PASSWORD, "name": "test-a"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut s = rapp_net::quic::bi(conn.open_bi().await.unwrap());
    rapp_net::line::write_json(&mut s, &json!({"op": "open", "app": "desktop:"})).await.unwrap();
    let r: Value = rapp_net::line::read_json(&mut s).await.unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let token = r["token"].as_str().unwrap().to_string();
    let address = Address { host: "127.0.0.1".into(), port: 0, app: "desktop:".into(), token, mode: 1, fps: 15 };
    s.write_all(&address.hello(1.0)).await.unwrap();
    let locked = tokio::time::timeout(LONG, async {
        loop {
            let mut head = [0u8; 5];
            s.read_exact(&mut head).await.unwrap();
            let mut payload = vec![0u8; u32::from_le_bytes(head[1..].try_into().unwrap()) as usize];
            s.read_exact(&mut payload).await.unwrap();
            if let Ok(Incoming::ScreenLocked(on)) = decode(head[0], &payload) {
                return on;
            }
        }
    })
    .await
    .expect("the desktop says whether the screen is locked");
    assert!(locked, "the desktop of B is locked");

    p.host_gets_both().await;
    drop(s);
    conn.close(0u32.into(), b"done");
}

/// B's app lock is set and locked: what comes in from A is served as ever, and the lock stays as it was. Only a public
/// computer refuses A, and says so.
#[tokio::test]
async fn a_locked_app_does_not_stop_a_line_to_the_host() {
    let marker = tempfile::tempdir().unwrap();
    let places = rapp_applock::wipe::Places {
        data_root: marker.path().join("root"),
        marker_dir: marker.path().to_path_buf(),
        log_dir: marker.path().join("logs"),
        legacy_dir: marker.path().join("old"),
    };
    let p = pair_with(
        |w| {
            let lock = rapp_applock::Lock::new(&w.home(), OTHER);
            lock.setup(rapp_applock::Owner::Mine, Some("135790")).unwrap();
            assert_eq!(lock.status().state, rapp_applock::State::Locked);
        },
        Some(places),
    )
    .await;
    p.host_gets_both().await;
    assert_eq!(rapp_applock::Lock::new(&p.b.home(), OTHER).status().state, rapp_applock::State::Locked, "still locked there");

    rapp_applock::wipe::set_public(marker.path(), true).unwrap();
    let r = p.host_send("三").await;
    assert_eq!(r["error"], "public device", "{r}");
    let (code, out, err) = p.term(&["send", "mini/host", "zqthird"]).await;
    assert_eq!((code, out.as_str(), err.as_str()), (3, "", "mini：那台是公共电脑，不让别的设备连进来\n"));
    assert_eq!(p.b.lines("got").len(), 2, "{:?}", p.b.lines("got"));
}

// ---- a new version of rApp (update-notify, SF-261214-03) ----

/// An updater whose source has 0.5.0 while 0.4.1 runs: `latest.json` comes, the download fails (nothing installs).
/// An updater that finds `version` (0.4.1 runs), with `host` as the release's line for the Host; its downloads fail.
fn new_version_source(root: &Path, version: &str, host: Option<&str>) -> (Arc<dyn rapp_service::Runner>, rapp_service::UpdateOpts) {
    use rapp_update::fake::{arg_after, FakeRunner};
    use rapp_update::runner::{Out, CODESIGN, PLUTIL};
    let bundle = root.join("Applications/rapp.app");
    std::fs::create_dir_all(bundle.join("Contents")).unwrap();
    let mut manifest = json!({
        "version": version, "notes": "x",
        "assets": {"macos-arm64": {"url": format!("https://example.invalid/releases/download/v{version}/rapp-{version}-macos-arm64.zip"), "sha256": "0".repeat(64), "size": 10}},
    });
    if let Some(h) = host {
        manifest["host"] = json!(h);
    }
    let manifest = manifest.to_string();
    let runner = FakeRunner::new()
        .on(PLUTIL, |_| Out::ok("0.4.1\n"))
        .on(CODESIGN, |a| match a[0].as_str() {
            "--verify" => Out::ok(""),
            _ => Out { code: 0, stdout: String::new(), stderr: "designated => identifier \"com.rapp.rapp\"\n".into() },
        })
        .on(&rapp_update::runner::curl(), move |a| {
            let o = arg_after(a, "-o").unwrap();
            if o.ends_with("latest.json.tmp") {
                std::fs::write(o, &manifest).unwrap();
                return Out::ok("");
            }
            Out::fail(22, "The requested URL returned error: 404")
        });
    let opts = rapp_service::UpdateOpts {
        bundle,
        launchd: true,
        cache_dir: root.join("update-cache"),
        first_check: Duration::from_millis(50),
        tick: Duration::from_secs(2),
        idle_poll: Duration::from_secs(1),
        healthy_after: Duration::from_secs(60),
        gui_wait: Duration::from_millis(300),
        install_level: None,
        quiet: Duration::ZERO,
        auto_backoff: Duration::ZERO,
        switcher: None,
    };
    (Arc::new(runner), opts)
}

fn updating_windows() -> Windows {
    let more = json!({"key": rapp_wire::Key::new_local().to_string(), "update_url": "https://example.invalid/latest.json"});
    Windows::of(ID, &more)
}

/// The updater finds a newer version: this service puts it in itself (reliability step 1 §5.1), and the Host is woken
/// for nothing, patrol or not (it used to be woken to run `rapp update --yes`).
#[tokio::test]
async fn a_new_version_wakes_nobody() {
    let windows = updating_windows();
    let update = new_version_source(&windows.root, "0.5.0", None);
    let a = Rig::start_full(windows, host_opts(), None, Some(update), |root| {
        let dir = root.join("agent").join(ID);
        std::fs::write(dir.join("rapp-host.json"), r#"{"every_minutes": 2}"#).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let end = Instant::now() + LONG;
    while a.ipc(json!({"cmd": "status"})).await["update"]["latest"] != "0.5.0" {
        assert!(Instant::now() < end, "never checked: {}", a.ipc(json!({"cmd": "status"})).await["update"]);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // More rounds and more checks of the updater.
    tokio::time::sleep(Duration::from_secs(6)).await;
    let got = a.lines("got");
    assert!(!got.iter().any(|l| l.contains("新版本") || l.contains("已升级")), "{got:?}");
    assert!(!a.root.join("agent").join(ID).join(".rapp-host/update.json").exists());
}

/// Reliability step 1 §5.2 (§11.1 item 9): the version running here came with a line for the Host (`host` in
/// `latest.json`): the Host is woken once with it, not again at the next rounds and checks.
#[tokio::test]
async fn the_release_line_wakes_the_host_once() {
    const LINE: &str = "巡检：已升级到 0.4.1。要你做：重装巡检技能";
    let windows = updating_windows();
    let update = new_version_source(&windows.root, "0.4.1", Some("重装巡检技能"));
    let a = Rig::start_full(windows, host_opts(), None, Some(update), |root| {
        let dir = root.join("agent").join(ID);
        std::fs::write(dir.join("rapp-host.json"), r#"{"every_minutes": 2}"#).unwrap();
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol": true}));
    })
    .await;
    a.until("the Host is told the release's line", |a| a.lines("got").iter().any(|l| l == LINE)).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let got = a.lines("got");
    assert_eq!(got.iter().filter(|l| l.contains("已升级")).count(), 1, "{got:?}");
    let told: Value =
        serde_json::from_str(&std::fs::read_to_string(a.root.join("agent").join(ID).join(".rapp-host/update.json")).unwrap()).unwrap();
    assert_eq!(told["upgraded"], "0.4.1");
    let n = log_events(&a.home()).into_iter().filter(|e| e["ev"] == "host_upgraded").count();
    assert_eq!(n, 1);
}

/// With the patrol off, a new version wakes nobody.
#[tokio::test]
async fn a_new_version_wakes_nobody_without_the_patrol() {
    let windows = updating_windows();
    let update = new_version_source(&windows.root, "0.5.0", None);
    let a = Rig::start_full(windows, host_opts(), None, Some(update), |root| {
        saved(root, json!({"start": ["/bin/bash", root.join("host.sh"), WORD]}));
    })
    .await;
    a.until("the Host starts", |a| a.lines("starts").len() == 1).await;
    let end = Instant::now() + LONG;
    while a.ipc(json!({"cmd": "status"})).await["update"]["latest"] != "0.5.0" {
        assert!(Instant::now() < end, "never checked: {}", a.ipc(json!({"cmd": "status"})).await["update"]);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!a.lines("got").iter().any(|l| l.contains("新版本")), "{:?}", a.lines("got"));
    assert!(!a.root.join("agent").join(ID).join(".rapp-host/update.json").exists());
}

/// macOS's window is the one these tests were written with: only Linux's has a way of its own (linux-gate-fix).
#[cfg(target_os = "macos")]
#[test]
fn the_mac_window_is_as_it_was() {
    let at = "/tmp/rh1";
    assert_eq!(
        launch_sh(at),
        format!(
            "#!/bin/sh\necho \"${{RAPP_LAUNCH_BACKGROUND:-0}}\" >> '{at}/launches'\n[ -e '{at}/no-window' ] && exit 0\n\
             unset ZDOTDIR RAPP_ZDOTDIR TERM_PROGRAM\nexport HOME='{at}/home'\nset -m\n\
             {{ sleep 600 | script -q /dev/null sh \"$2\"; }} >/dev/null 2>&1 &\necho $! >> '{at}/groups'\n"
        )
    );
}

/// A Linux window is a process group of its own, also when `/bin/sh` has no job control without a tty: ending the group
/// it noted ends the program in its pty.
#[cfg(target_os = "linux")]
#[test]
fn a_linux_window_ends_with_its_group() {
    let dir = tempfile::Builder::new().prefix("rh").tempdir_in("/tmp").unwrap();
    let root = dir.path().canonicalize().unwrap();
    let at = root.display().to_string();
    script(&root.join("launch.sh"), &launch_sh(&at));
    let f = root.join("it's a window.command");
    script(&f, &format!("#!/bin/sh\necho $$ > '{at}/pid'\nexec sleep 600\n"));
    let ok = Command::new(root.join("launch.sh")).arg("Terminal").arg(&f).stdin(std::process::Stdio::null()).status();
    assert!(ok.unwrap().success());
    let lines = |name: &str| std::fs::read_to_string(root.join(name)).unwrap_or_default();
    let end = Instant::now() + LONG;
    while lines("pid").trim().is_empty() || lines("groups").trim().is_empty() {
        assert!(Instant::now() < end, "no window: {:?} {:?}", lines("pid"), lines("groups"));
        std::thread::sleep(Duration::from_millis(50));
    }
    let pid = lines("pid").trim().to_string();
    assert!(kill("-0", &pid));
    let groups: Vec<String> = lines("groups").lines().map(String::from).collect();
    assert_eq!(groups.len(), 1, "{groups:?}");
    assert!(kill("-TERM", &format!("-{}", groups[0])), "{groups:?}");
    while kill("-0", &pid) {
        if Instant::now() > end {
            kill("-KILL", &format!("-{}", groups[0]));
            panic!("the window's program stays");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
