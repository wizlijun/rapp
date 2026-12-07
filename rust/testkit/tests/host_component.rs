#![cfg(target_os = "macos")]
//! The Host component (spec 2026-12-07) in a running service, with the real `rapp-term`. No Terminal.app: a launcher of
//! the test's own runs each window's file in a pty. The Host is a small script that says its status, keeps every line
//! it gets, and stops at a question while the test wants it to.

mod common;

use common::*;
use rapp_service::{HostOpts, Service, Waits};
use rapp_update::fake::FakeRunner;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const ID: &str = "123456789";
/// In the start command, so that the log can be searched for it.
const WORD: &str = "zqword";
/// Shells start slowly on a busy machine.
const LONG: Duration = Duration::from_secs(30);

/// A service with the component, its data root a short directory (for the terminals' sockets). Dropped, it ends every
/// window, terminal and program it started.
struct Rig {
    root: PathBuf,
    svc: Service,
    _dirs: [TempDir; 2],
}

/// Every second counts as a minute of the settings.
fn host_opts() -> HostOpts {
    HostOpts {
        tick: Duration::from_millis(200),
        minute: 1,
        waits: Waits { open_failed: [1; 3], typed: 1, ran: 1, first_push: 1, others: 0, ..Waits::default() },
        desktop: || true,
    }
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
}

impl Rig {
    async fn start(opts: HostOpts, prepare: impl FnOnce(&Path)) -> Rig {
        let dir = tempfile::Builder::new().prefix("rh").tempdir_in("/tmp").unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (home, bins, at) = (root.join("l"), bins(), root.display());
        for d in [&home, &root.join("home"), &root.join("agent").join(ID)] {
            std::fs::create_dir_all(d).unwrap();
        }
        let key = rapp_wire::Key::new_local().to_string();
        let cfg = json!({"id": ID, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0, "key": key});
        rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
        std::fs::write(home.join("term.json"), r#"{"allow":true}"#).unwrap();
        for f in [".zshrc", ".bash_profile"] {
            std::fs::write(root.join("home").join(f), "PS1='$ '\n").unwrap();
        }
        // `script` gives up its window when its input ends, so the input is held open. The whole window is one process
        // group, noted to be ended.
        script(
            &root.join("launch.sh"),
            &format!(
                "#!/bin/sh\necho x >> '{at}/launches'\n[ -e '{at}/no-window' ] && exit 0\n\
                 unset ZDOTDIR RAPP_ZDOTDIR\nexport HOME='{at}/home'\nset -m\n\
                 {{ sleep 600 | script -q /dev/null sh \"$2\"; }} >/dev/null 2>&1 &\necho $! >> '{at}/groups'\n"
            ),
        );
        let term = bins.path().join("rapp-term");
        std::fs::remove_file(&term).unwrap();
        script(
            &term,
            &format!(
                "#!/bin/sh\n[ \"$1\" = serve ] && [ -e '{at}/serve.sh' ] && exec '{at}/serve.sh'\n\
                 [ \"$1\" = serve ] && exec '{bin}' \"$@\" --launch-with '{at}/launch.sh'\nexec '{bin}' \"$@\"\n",
                bin = term_bin().display()
            ),
        );
        script(
            &root.join("host.sh"),
            &format!(
                "echo $$ >> '{at}/pids'\npwd >> '{at}/starts'\nsaid=\n\
                 while [ -t 0 ]; do\n\
                 want=idle\n[ -e '{at}/ask' ] && want=blocked:kind=permission\n\
                 [ \"$want\" = \"$said\" ] || printf '\\033]7501;state=%s\\007' \"$want\"\nsaid=$want\n\
                 if IFS= read -r -t 1 line; then\n\
                 printf '%s\\n' \"$line\" >> '{at}/got'\nprintf '\\033]7501;state=working\\007'\nsaid=\nfi\ndone\n"
            ),
        );
        prepare(&root);
        let svc = Service::start(rapp_service::Opts {
            home: home.clone(),
            bin_dir: Some(bins.path().to_path_buf()),
            gui: None,
            lock_grace: Duration::from_secs(1),
            worker_idle: Duration::from_secs(60),
            log_dir: home.join("logs"),
            runner: Arc::new(FakeRunner::new()),
            update: None,
            data_root: Some(root.clone()),
            advertise_lan: None,
            forward_sum_every: Duration::from_secs(600),
            forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
            channels: true,
            pacing: true,
            map_ports: TEST_PORTS,
            own_ports: true,
            load: None,
            ai_usage: None,
            host: Some(opts),
            resident: None,
            prelogin: false,
        })
        .await
        .unwrap();
        Rig { root, svc, _dirs: [dir, bins] }
    }

    fn home(&self) -> PathBuf {
        self.root.join("l")
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home(), cmd).await
    }

    /// The lines of `<root>/<file>`: `starts` (the directory of each start of the Host), `got` (what it was sent),
    /// `pids` (its own), `launches` (one a window).
    fn lines(&self, file: &str) -> Vec<String> {
        lines(&self.root.join(file))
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
        let end = Instant::now() + LONG;
        loop {
            let c = self.item().await;
            if c["status"] == status && c["reason"].as_str() == reason {
                return;
            }
            assert!(Instant::now() < end, "never {status} {reason:?}: {c}");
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

impl Drop for Rig {
    fn drop(&mut self) {
        self.svc.stop();
        // SIGTERM first, so that a terminal ends its program.
        for (signal, rounds) in [("-TERM", 30), ("-KILL", 30)] {
            for _ in 0..rounds {
                let mut all = self.lines("pids");
                all.extend(self.lines("groups").iter().map(|g| format!("-{g}")));
                let sockets = std::fs::read_dir(self.home().join("term/pty")).into_iter().flatten().flatten();
                all.extend(sockets.filter_map(|e| Some(e.file_name().to_str()?.strip_suffix(".sock")?.to_string())));
                // Every one of them, also once one was still there.
                if all.iter().filter(|p| kill(signal, p)).count() == 0 {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        eprintln!("some of the test's programs did not end: {}", self.root.display());
    }
}

/// Whether there was such a process (or, `-<pid>`, group).
fn kill(signal: &str, pid: &str) -> bool {
    let mut c = Command::new("/bin/kill");
    c.args([signal, "--", pid]).stdout(Stdio::null()).stderr(Stdio::null());
    c.status().is_ok_and(|s| s.success())
}

fn lines(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path).unwrap_or_default().lines().map(String::from).collect()
}

/// The script as the Host: a patrol every 2 seconds, a reminder after 1.
fn settings(root: &Path) -> Value {
    json!({"start": ["/bin/bash", root.join("host.sh"), WORD], "patrol_minutes": 2, "blocked_minutes": 1})
}

fn saved(root: &Path, config: Value) {
    let v = json!({"version": 1, "components": {"host": {"on": true, "rev": 1, "config": config}}});
    std::fs::write(root.join("l/components.json"), v.to_string()).unwrap();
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
    assert_eq!((a.lines("launches").len(), a.terminals().await), (1, vec!["host".to_string()]));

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

#[tokio::test]
async fn a_question_is_told_once_and_never_answered() {
    let port = free_port();
    let a = Rig::start(host_opts(), |root| {
        let v = json!({"state": {"on": true, "port": port, "store": "memory"}});
        std::fs::write(root.join("l/services.json"), v.to_string()).unwrap();
        saved(root, settings(root));
    })
    .await;
    let ask = a.root.join("ask");
    a.until("a patrol", |a| !a.lines("got").is_empty()).await;
    // A run before this one may have left a reminder.
    wait_emits(&a, port, &["clear"]).await;

    std::fs::write(&ask, "").unwrap();
    let got = wait_emits(&a, port, &["clear", "ask"]).await;
    let e = &got[1];
    assert_eq!((&e["key"], &e["text"]), (&json!("host-blocked"), &json!("host 停在确认框，等你答复")), "{e}");
    assert!(e["session"].as_str().is_some_and(|s| s.starts_with("term:pty:")) && e["src"] == "emit", "{e}");
    let n = a.lines("got").len();
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(a.lines("got").len(), n, "nothing is sent to a question");
    assert_eq!(emits(port).await.len(), 2, "told once");

    std::fs::remove_file(&ask).unwrap();
    let got = wait_emits(&a, port, &["clear", "ask", "clear"]).await;
    assert_eq!(got[2]["key"], "host-blocked");
    a.until("patrols again", |a| a.lines("got").len() > n).await;

    // Other settings at a question: the reminder is taken back and, as the question still stands, sent again. The app
    // hides one that is not from a later second than the `clear`.
    std::fs::write(&ask, "").unwrap();
    wait_emits(&a, port, &["clear", "ask", "clear", "ask"]).await;
    let mut new = a.settings();
    new["patrol_minutes"] = json!(3);
    let r = a.set(json!({"config": new, "rev": 1})).await;
    assert_eq!(r["ok"], true, "{r}");
    let got = wait_emits(&a, port, &["clear", "ask", "clear", "ask", "clear", "ask"]).await;
    let at: Vec<u64> = got.iter().map(|e| e["at"].as_u64().unwrap()).collect();
    assert!(at[1] > at[0] && at[3] > at[2] && at[5] > at[4], "{at:?}");

    // Switched off at a question: the reminder goes with it.
    a.set(json!({"on": false})).await;
    wait_emits(&a, port, &["clear", "ask", "clear", "ask", "clear", "ask", "clear"]).await;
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
    a.wait_item("degraded", Some("配置有误")).await;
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
        "id": "host", "name": "Host", "desc": "开机后让这台电脑的 Host 回到岗位，按时巡检，卡住时提醒你",
        "on": false, "default": false, "status": "off", "supported": true, "config_version": 1, "rev": 0,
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
        json!({"patrol_minutes": -1}),
        json!({"blocked_minutes": 1.5}),
    ] {
        let r = a.set(json!({"on": true, "config": bad, "rev": 0})).await;
        let e = r["error"].as_str().unwrap_or_default();
        assert!(e.starts_with("bad config: ") && !e.contains(WORD), "{bad}: {r}");
    }
    assert_eq!(a.item().await, want, "nothing was switched or saved");
    assert_eq!(a.lines("launches").len(), 0);
}
