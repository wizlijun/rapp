//! The `rapp term` commands at the local IPC: `term_ls`, `term_find`, `term_open_cmd`, `term_send`, `term_read`, `term_end`,
//! `term_hist` and `term_show`, each one request to this device's `rapp-term serve`, with this device's id put to the caller. No other
//! device is asked yet, and none can ask for these.
//!
//! An open, an end and an answer each leave one line in `devices/<id>/term-log/<date>.jsonl` of the data root: who did
//! what to which terminal, and what came of it. What was typed, run or shown, now or in the history, is in no line and no log.

use crate::ipc::{device_of, Device};
use crate::state::State;
use rapp_net::line::err;
use rapp_net::log::Lvl;
use rapp_term::by::Caller;
use rapp_term::proto::MAX_LINE;
use rapp_term::pty::saved::key_ok;
use rapp_term::serve::commands::code;
use serde_json::{json, Value};
use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// The terminal is on another device this one knows.
const OTHER_DEVICE: &str = "other device";
const UNKNOWN_DEVICE: &str = "unknown device";
/// This device has no id yet, so nobody can be said to have done this.
const NO_ID: &str = "no id yet";

/// How long serve has for an open: its turn, the window (20 s), the first prompt (20 s), and ending it again.
const OPEN_WAIT: Duration = Duration::from_secs(90);
/// The same for the others, which take it about 8 s at most.
const WAIT: Duration = Duration::from_secs(20);

/// The errors a trace line has as they are. Any other may hold words of a system dialog: that one is `failed`.
const KNOWN: [&str; 25] = [
    code::NOT_FOUND,
    code::AMBIGUOUS,
    code::BUSY,
    code::OLD_WINDOW,
    code::ASKING,
    code::CHANGED,
    code::TYPED,
    code::TOO_LONG,
    code::UNKNOWN_KEY,
    code::NOT_A_KEY,
    code::EMPTY,
    code::NO_CALLER,
    code::NOT_OWN,
    code::TOO_MANY,
    code::INVALID_NAME,
    code::NO_DIR,
    code::NO_PROMPT,
    code::LEFT_OPEN,
    code::INVALID_COMMAND,
    code::UNSUPPORTED,
    code::UNSURE,
    code::GONE,
    code::UNREADABLE,
    OTHER_DEVICE,
    UNKNOWN_DEVICE,
];

/// Answers one command; every answer has this device's id as `device` (null while it has none). Once `left` completes
/// (its asker is gone), nothing more is asked of serve. One that serve has already is closed, which keeps it from an open
/// or a send it has not begun, not from an end; its answer is still waited for, so that the trace has it.
pub async fn handle(state: &Arc<State>, cmd: &Value, left: impl Future<Output = ()>) -> Value {
    let id = state.cfg.lock().unwrap().id.clone();
    let caller = id.as_deref().and_then(|dev| caller(cmd, dev));
    let traced = match cmd["cmd"].as_str() {
        Some("term_open_cmd") => Some("open"),
        Some("term_end") => Some("end"),
        Some("term_send") if !cmd["answer"].is_null() => Some("answer"),
        _ => None,
    };
    let asked = here(state, cmd).and_then(|()| match &id {
        None if traced.is_some() => Err(NO_ID),
        _ => request(cmd, id.as_deref().unwrap_or_default(), caller.as_ref()),
    });
    let mut v = match asked {
        Ok(req) => {
            let wait = if traced == Some("open") { OPEN_WAIT } else { WAIT };
            // With no answer, what changes something may have done so.
            let silent = if traced.is_some() || cmd["cmd"] == "term_send" { code::UNSURE } else { code::BUSY };
            crate::term::local_watched(state, &req, wait, left, silent).await
        }
        Err(e) => err(e),
    };
    if let (Some(op), Some(id)) = (traced, &id) {
        trace(state, id, op, caller.as_ref(), &v);
    }
    v["device"] = json!(id);
    v
}

/// The terminal the command was run in; none for anything else the asker may have put there.
fn caller(cmd: &Value, dev: &str) -> Option<Caller> {
    term_id(&cmd["caller"]).map(|term| Caller { dev: dev.into(), term: term.into() })
}

/// `v` when it is a terminal's id, `term:pty:<key>`, and nothing else.
fn term_id(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| s.strip_prefix("term:pty:").is_some_and(key_ok))
}

/// Whether `device` (its id or name; none or empty for this one) is this device.
fn here(state: &State, cmd: &Value) -> Result<(), &'static str> {
    let name = match &cmd["device"] {
        Value::Null => return Ok(()),
        Value::String(s) if s.is_empty() => return Ok(()),
        Value::String(s) => s,
        _ => return Err(UNKNOWN_DEVICE),
    };
    match device_of(state, name) {
        Device::Local => Ok(()),
        Device::Remote(..) => Err(OTHER_DEVICE),
        Device::Unknown => Err(UNKNOWN_DEVICE),
    }
}

/// What serve is asked for `cmd`.
fn request(cmd: &Value, here: &str, caller: Option<&Caller>) -> Result<Value, &'static str> {
    let (op, owned, fields): (_, _, &[&str]) = match cmd["cmd"].as_str() {
        Some("term_ls") => ("told", false, &[]),
        Some("term_find") => ("find", false, &["term"]),
        Some("term_open_cmd") => ("open_cmd", true, &["name", "cwd", "argv"]),
        Some("term_send") => ("say", true, &["term", "text", "enter", "keys", "answer"]),
        Some("term_read") => ("read", false, &["term", "lines"]),
        Some("term_end") => ("end_own", true, &["term"]),
        Some("term_hist") => ("hist", false, &[]),
        Some("term_show") => ("show", false, &["term", "from"]),
        _ => return Err("unknown cmd"),
    };
    let mut req = json!({"op": op});
    if owned {
        (req["here"], req["caller"]) = (json!(here), json!(caller));
    }
    for k in fields {
        if !cmd[k].is_null() {
            req[k] = cmd[k].clone();
        }
    }
    // Serve would only say that it cannot read it. Whatever it takes is far shorter.
    if req.to_string().len() >= MAX_LINE {
        return Err(code::TOO_LONG);
    }
    Ok(req)
}

/// Adds the line for `answer` to today's trace. One that cannot be written is a warning without the path.
fn trace(state: &State, id: &str, op: &str, caller: Option<&Caller>, answer: &Value) {
    let Some(root) = state.own_name.data_root() else { return };
    let result = match answer["ok"] == true {
        true => "ok",
        false => KNOWN.into_iter().find(|c| answer["error"] == *c).unwrap_or("failed"),
    };
    let now = chrono::Local::now();
    // The terminal serve found, never the words it was asked for with.
    let term = term_id(&answer["term"]);
    let line = json!({"ts": now.timestamp_millis(), "op": op, "caller": caller, "term": term, "result": result});
    let dir = rapp_net::config::device(root, id).join("term-log");
    if let Err(e) = append(&dir, &format!("{}.jsonl", now.format("%Y-%m-%d")), &format!("{line}\n")) {
        state.log.event(Lvl::Warn, "term_log_failed", json!({"err": e.kind().to_string()}));
    }
}

/// Adds `line` to `name` in `dir`, in one write; both are this user's only.
fn append(dir: &Path, name: &str, line: &str) -> std::io::Result<()> {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    let mut open = std::fs::OpenOptions::new();
    open.append(true).create(true);
    #[cfg(unix)]
    {
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    }
    make.create(dir)?;
    open.open(dir.join(name))?.write_all(line.as_bytes())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{Opts, Service};
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

    pub(crate) const ID: &str = "123456789";
    const ME: &str = "term:pty:00000000000000aa";
    const CHILD: &str = "term:pty:00000000000000bb";
    const SECRET: &str = "zqsecret";
    const SOON: Duration = Duration::from_secs(10);

    /// A service on a directory of its own, whose rapp-term is this test.
    pub(crate) struct Dev {
        pub(crate) svc: Service,
        pub(crate) dir: tempfile::TempDir,
        /// What serve is asked, and "left" when the asker of a request without an answer is gone.
        asked: UnboundedReceiver<Value>,
    }

    /// `answer` is serve's; none: it gives none until its asker is gone.
    pub(crate) async fn dev(answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Dev {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("local");
        std::fs::create_dir(&home).unwrap();
        // Found before any installed one, and does not start.
        std::fs::write(dir.path().join(format!("rapp-host{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
        let cfg = json!({"id": ID, "name": "Mac-A", "password": "p", "port": 0, "ipc_port": 0});
        std::fs::write(home.join("service.json"), cfg.to_string()).unwrap();
        std::fs::write(home.join("hosts.json"), json!([{"id": "987654321", "name": "Mac-B"}]).to_string()).unwrap();
        let svc = Service::start(Opts {
            home,
            bin_dir: Some(dir.path().into()),
            gui: None,
            worker_idle: Duration::from_secs(600),
            lock_grace: Duration::from_secs(600),
            log_dir: dir.path().join("logs"),
            runner: Arc::new(rapp_update::fake::FakeRunner::new()),
            update: None,
            data_root: Some(dir.path().into()),
            advertise_lan: Some(Vec::new()),
            forward_sum_every: Duration::from_secs(600),
            forward_priority: 0,
            channels: true,
            pacing: true,
            map_ports: (0, 0),
            own_ports: false,
            load: None,
            ai_usage: None,
            host: None,
            resident: None,
            prelogin: false,
        })
        .await
        .unwrap();
        let (tx, asked) = unbounded_channel();
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        crate::workers::stand_in(&svc.state, crate::workers::TERM, l.local_addr().unwrap().port(), "t");
        let answer = Arc::new(answer);
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (tx, answer) = (tx.clone(), answer.clone());
                tokio::spawn(async move {
                    let (r, mut w) = s.into_split();
                    let mut r = BufReader::new(r);
                    let (mut req, mut token) = (String::new(), String::new());
                    r.read_line(&mut req).await.unwrap();
                    r.read_line(&mut token).await.unwrap();
                    assert_eq!(token, "t\n");
                    let req: Value = serde_json::from_str(&req).unwrap();
                    let _ = tx.send(req.clone());
                    let v = match answer(&req) {
                        Some(v) => v,
                        None => {
                            let _ = r.read_to_end(&mut Vec::new()).await;
                            let _ = tx.send(json!("left"));
                            json!({"error": "the asker left", "term": CHILD})
                        }
                    };
                    let _ = w.write_all(format!("{v}\n").as_bytes()).await;
                });
            }
        });
        Dev { svc, dir, asked }
    }

    impl Dev {
        async fn ask(&self, cmd: Value) -> Value {
            handle(&self.svc.state, &cmd, std::future::pending()).await
        }

        /// The next thing serve saw.
        async fn next(&mut self) -> Value {
            tokio::time::timeout(SOON, self.asked.recv()).await.expect("serve was asked").unwrap()
        }

        fn log_dir(&self) -> std::path::PathBuf {
            self.dir.path().join("devices").join(ID).join("term-log")
        }

        /// The files of the trace, by name.
        fn files(&self) -> Vec<std::path::PathBuf> {
            let mut all: Vec<_> = std::fs::read_dir(self.log_dir()).into_iter().flatten().map(|e| e.unwrap().path()).collect();
            all.sort();
            all
        }

        fn trace_text(&self) -> String {
            self.files().iter().map(|f| std::fs::read_to_string(f).unwrap()).collect()
        }

        fn lines(&self) -> Vec<Value> {
            self.trace_text().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
        }

        /// `(op, term, result)` of every line.
        fn results(&self) -> Vec<(String, Value, String)> {
            let text = |v: &Value| v.as_str().unwrap().to_string();
            self.lines().iter().map(|l| (text(&l["op"]), l["term"].clone(), text(&l["result"]))).collect()
        }

        fn service_log(&self) -> String {
            self.svc.state.log.flush();
            std::fs::read_to_string(self.dir.path().join("logs").join(crate::LOG_FILE)).unwrap()
        }

        /// A client of the local IPC that has sent `cmds`.
        async fn client(&self, cmds: &[Value]) -> BufReader<TcpStream> {
            let token = std::fs::read_to_string(self.dir.path().join("local/ipc.token")).unwrap();
            let mut s = TcpStream::connect(("127.0.0.1", self.svc.ipc_port)).await.unwrap();
            let mut text = format!("{}\n", json!({"token": token}));
            cmds.iter().for_each(|c| text += &format!("{c}\n"));
            s.write_all(text.as_bytes()).await.unwrap();
            BufReader::new(s)
        }

        async fn until_traced(&self, n: usize) {
            let wait = async {
                while self.trace_text().lines().count() < n {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(SOON, wait).await.expect("a trace line");
        }
    }

    async fn reply(c: &mut BufReader<TcpStream>) -> Value {
        let mut line = String::new();
        tokio::time::timeout(SOON, c.read_line(&mut line)).await.expect("a reply").unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn done(_: &Value) -> Option<Value> {
        Some(json!({"ok": true, "term": CHILD}))
    }

    #[tokio::test]
    async fn each_command_is_one_request_to_serve() {
        let mut d = dev(|req| Some(json!({"ok": true, "op": req["op"]}))).await;
        let me = json!({"dev": ID, "term": ME});
        for (cmd, want) in [
            (json!({"cmd": "term_ls"}), json!({"op": "told"})),
            (json!({"cmd": "term_find", "term": "w"}), json!({"op": "find", "term": "w"})),
            (
                json!({"cmd": "term_open_cmd", "caller": ME, "name": "w", "cwd": "/", "argv": ["ls"]}),
                json!({"op": "open_cmd", "here": ID, "caller": me, "name": "w", "cwd": "/", "argv": ["ls"]}),
            ),
            (json!({"cmd": "term_open_cmd", "cwd": "/", "name": null}), json!({"op": "open_cmd", "here": ID, "caller": null, "cwd": "/"})),
            // What is missing is serve's to refuse, as for the others.
            (json!({"cmd": "term_open_cmd"}), json!({"op": "open_cmd", "here": ID, "caller": null})),
            (json!({"cmd": "term_find"}), json!({"op": "find"})),
            (
                json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "x", "enter": true, "keys": ["Esc"], "answer": 7}),
                json!({"op": "say", "here": ID, "caller": me, "term": "w", "text": "x", "enter": true, "keys": ["Esc"], "answer": 7}),
            ),
            (json!({"cmd": "term_read", "term": "w", "lines": 3}), json!({"op": "read", "term": "w", "lines": 3})),
            (json!({"cmd": "term_end", "caller": ME, "term": "w"}), json!({"op": "end_own", "here": ID, "caller": me, "term": "w"})),
            (json!({"cmd": "term_hist"}), json!({"op": "hist"})),
            (json!({"cmd": "term_show", "term": "w"}), json!({"op": "show", "term": "w"})),
            (json!({"cmd": "term_show", "term": "w", "from": 9}), json!({"op": "show", "term": "w", "from": 9})),
        ] {
            let mut c = d.client(std::slice::from_ref(&cmd)).await;
            assert_eq!(reply(&mut c).await, json!({"ok": true, "op": want["op"], "device": ID}), "{cmd}");
            assert_eq!(d.next().await, want, "{cmd}");
        }
        // The app's own `term_open`, as ever.
        let mut c = d.client(&[json!({"cmd": "term_open", "app": "Terminal", "from": "last", "cwd": "/"})]).await;
        assert_eq!(reply(&mut c).await, json!({"ok": true, "op": "open"}));
        assert_eq!(d.next().await, json!({"op": "open", "app": "Terminal", "from": "last"}));
        assert_eq!(d.lines().len(), 5, "{:?}", d.lines());
    }

    #[tokio::test]
    async fn a_line_has_no_words() {
        let mut d = dev(|_| Some(json!({"error": format!("a dialog: {SECRET}"), "term": format!("term:pty:{SECRET}")}))).await;
        for cmd in [
            json!({"cmd": "term_open_cmd", "caller": ME, "name": SECRET, "cwd": format!("/{SECRET}"), "argv": ["echo", SECRET]}),
            json!({"cmd": "term_send", "caller": ME, "term": SECRET, "text": SECRET, "keys": [SECRET], "answer": 1}),
            json!({"cmd": "term_send", "caller": ME, "term": SECRET, "text": SECRET}),
            json!({"cmd": "term_end", "caller": format!("term:pty:{SECRET}"), "term": SECRET}),
            json!({"cmd": "term_end", "device": SECRET, "caller": ME, "term": SECRET}),
        ] {
            let mut c = d.client(std::slice::from_ref(&cmd)).await;
            assert_eq!(reply(&mut c).await["ok"], false, "{cmd}");
        }
        assert!(d.next().await.to_string().contains(SECRET));
        let all = d.lines();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0]["caller"], json!({"dev": ID, "term": ME}));
        assert_eq!(all[2]["caller"], Value::Null, "not a terminal's id");
        assert!(all.iter().all(|l| l["term"].is_null()), "a name in place of the key: {all:?}");
        assert!(all.iter().all(|l| l.as_object().unwrap().len() == 5 && l["ts"].as_i64() > Some(1_700_000_000_000)), "{all:?}");
        assert!(!d.trace_text().contains(SECRET));
        assert!(!d.service_log().contains(SECRET));
    }

    #[tokio::test]
    async fn only_three_actions_leave_a_line() {
        let d = dev(done).await;
        for cmd in [
            json!({"cmd": "term_ls"}),
            json!({"cmd": "term_find", "term": "w"}),
            json!({"cmd": "term_read", "term": "w"}),
            json!({"cmd": "term_send", "term": "w", "text": "x"}),
            json!({"cmd": "term_send", "term": "w", "text": "x", "answer": null}),
            json!({"cmd": "term_hist"}),
            json!({"cmd": "term_show", "term": "w"}),
        ] {
            assert_eq!(d.ask(cmd).await["ok"], true);
        }
        assert!(d.files().is_empty());
        d.ask(json!({"cmd": "term_open_cmd", "cwd": "/"})).await;
        d.ask(json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "x", "answer": 0})).await;
        d.ask(json!({"cmd": "term_end", "caller": ME, "term": "w"})).await;
        let ok = |op: &str| (op.to_string(), json!(CHILD), "ok".to_string());
        assert_eq!(d.results(), [ok("open"), ok("answer"), ok("end")]);
    }

    #[tokio::test]
    async fn history_is_in_no_log() {
        let d = dev(|req| match req["term"] == "gone" {
            true => Some(json!({"error": format!("a word: {SECRET}")})),
            false => Some(json!({"ok": true, "hist": [{"first": SECRET}], "snap": {"first": SECRET}, "lines": [{"text": SECRET}]})),
        })
        .await;
        for (cmd, ok) in [
            (json!({"cmd": "term_hist"}), true),
            (json!({"cmd": "term_show", "term": SECRET}), true),
            (json!({"cmd": "term_show", "term": "gone"}), false),
            (json!({"cmd": "term_show", "device": SECRET, "term": SECRET}), false),
            (json!({"cmd": "term_delete", "keys": [SECRET]}), true),
        ] {
            let mut c = d.client(std::slice::from_ref(&cmd)).await;
            assert_eq!(reply(&mut c).await["ok"], ok, "{cmd}");
        }
        assert!(d.files().is_empty());
        assert!(!d.service_log().contains(SECRET));
    }

    /// For a `forget` no keys are all of them.
    #[tokio::test]
    async fn only_named_records_are_deleted() {
        let mut d = dev(|_| Some(json!({"ok": true, "deleted": 1, "left": []}))).await;
        for keys in [Value::Null, json!([]), json!("1796734500T00"), json!(["1796734500T00", 5]), json!({})] {
            let mut c = d.client(&[json!({"cmd": "term_delete", "keys": keys})]).await;
            assert_eq!(reply(&mut c).await, json!({"ok": false, "error": "keys"}), "{keys}");
        }
        assert!(d.asked.try_recv().is_err(), "serve was asked");
        let mut c = d.client(&[json!({"cmd": "term_delete", "keys": ["1796734500t00", "x"]})]).await;
        assert_eq!(reply(&mut c).await, json!({"ok": true, "deleted": 1, "left": []}));
        assert_eq!(d.next().await, json!({"op": "delete", "keys": ["1796734500t00", "x"]}));
        let mut c = d.client(&[json!({"cmd": "term_forget", "keys": ["1796734500T00"]})]).await;
        assert_eq!(reply(&mut c).await["ok"], true);
        assert_eq!(d.next().await, json!({"op": "forget", "keys": []}));
    }

    #[tokio::test]
    async fn an_unknown_error_is_failed() {
        let d = dev(|req| Some(json!({"error": req["term"], "term": CHILD}))).await;
        for (error, want) in [("not own", "not own"), ("left open", "left open"), ("ok", "failed"), ("Terminal wants to control", "failed")] {
            let r = d.ask(json!({"cmd": "term_end", "caller": ME, "term": error})).await;
            assert_eq!(r, json!({"ok": false, "error": error, "term": CHILD, "device": ID}));
            assert_eq!(d.results().last().unwrap(), &("end".into(), json!(CHILD), want.into()));
        }
    }

    /// Every code of rapp-term is one the trace knows.
    #[test]
    fn no_code_is_forgotten() {
        let text = include_str!("../../term/src/serve/commands.rs");
        let codes = text.split_once("pub mod code {").unwrap().1.split_once("\n}").unwrap().0;
        let codes: Vec<&str> = codes.lines().filter(|l| l.trim().starts_with("pub const")).map(|l| l.split('"').nth(1).unwrap()).collect();
        assert!(codes.contains(&code::GONE));
        for c in codes {
            assert!(KNOWN.contains(&c), "{c}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn files_are_this_users_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = dev(done).await;
        let before = chrono::Local::now();
        d.ask(json!({"cmd": "term_open_cmd", "cwd": "/"})).await;
        d.ask(json!({"cmd": "term_open_cmd", "cwd": "/"})).await;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&d.log_dir()), 0o700);
        for f in d.files() {
            assert_eq!(mode(&f), 0o600);
        }
        assert_eq!(d.files()[0].file_name().unwrap().to_str().unwrap(), format!("{}.jsonl", before.format("%Y-%m-%d")));
        assert_eq!(d.lines().len(), 2);
    }

    #[tokio::test]
    async fn a_line_that_cannot_be_written_changes_nothing() {
        let d = dev(done).await;
        std::fs::create_dir_all(d.log_dir().parent().unwrap()).unwrap();
        std::fs::write(d.log_dir(), "in the way").unwrap();
        assert_eq!(d.ask(json!({"cmd": "term_open_cmd", "cwd": "/"})).await, json!({"ok": true, "term": CHILD, "device": ID}));
        let log = d.service_log();
        let line = log.lines().find(|l| l.contains("term_log_failed")).expect("a warning");
        assert!(!line.contains("term-log") && !line.contains(ID), "{line}");
    }

    #[tokio::test]
    async fn another_device_is_refused() {
        let mut d = dev(done).await;
        for (device, want) in [
            (json!("987654321"), OTHER_DEVICE),
            (json!("mac-b"), OTHER_DEVICE),
            (json!("nobody"), UNKNOWN_DEVICE),
            (json!(123456789), UNKNOWN_DEVICE),
        ] {
            for cmd in ["term_ls", "term_open_cmd", "term_end", "term_hist", "term_show"] {
                let r = d.ask(json!({"cmd": cmd, "device": device, "cwd": "/", "term": "w"})).await;
                assert_eq!(r, json!({"ok": false, "error": want, "device": ID}));
            }
        }
        assert!(d.asked.try_recv().is_err(), "serve was asked");
        for device in [json!(ID), json!("Mac-A"), json!("mac-a"), json!(""), Value::Null] {
            assert_eq!(d.ask(json!({"cmd": "term_ls", "device": device})).await["ok"], true, "{device}");
        }
    }

    #[tokio::test]
    async fn without_an_id_nothing_is_opened_ended_or_answered() {
        let mut d = dev(done).await;
        d.svc.state.cfg.lock().unwrap().id = None;
        for cmd in [
            json!({"cmd": "term_open_cmd", "cwd": "/"}),
            json!({"cmd": "term_end", "caller": ME, "term": "w"}),
            json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "x", "answer": 1}),
        ] {
            assert_eq!(d.ask(cmd).await, json!({"ok": false, "error": NO_ID, "device": null}));
        }
        assert!(d.asked.try_recv().is_err(), "serve was asked");
        for cmd in ["term_ls", "term_find", "term_read", "term_send", "term_hist", "term_show"] {
            assert_eq!(d.ask(json!({"cmd": cmd, "term": "w", "text": "x"})).await["ok"], true, "{cmd}");
        }
    }

    #[tokio::test]
    async fn a_request_serve_could_not_read_is_too_long() {
        let mut d = dev(done).await;
        let r = d.ask(json!({"cmd": "term_open_cmd", "cwd": "/", "argv": ["x".repeat(MAX_LINE)]})).await;
        assert_eq!(r["error"], code::TOO_LONG);
        assert!(d.asked.try_recv().is_err(), "serve was asked");
        assert_eq!(d.results(), [("open".into(), Value::Null, code::TOO_LONG.into())]);
    }

    /// Serve opens nothing for a request whose connection is closed.
    #[tokio::test]
    async fn an_asker_that_leaves_takes_its_open_with_it() {
        let mut d = dev(|_| None).await;
        let c = d.client(&[json!({"cmd": "term_open_cmd", "caller": ME, "cwd": "/"})]).await;
        assert_eq!(d.next().await["op"], "open_cmd");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(d.asked.try_recv().is_err(), "closed with its asker there");
        drop(c);
        assert_eq!(d.next().await, "left");
        // What came of it is still written down.
        d.until_traced(1).await;
        assert_eq!(d.results(), [("open".into(), json!(CHILD), "failed".into())]);
        assert!(!d.service_log().contains("ipc:"), "{}", d.service_log());
    }

    /// Whatever it was: serve would still carry out an end.
    #[tokio::test]
    async fn an_asker_that_leaves_before_serve_is_up_has_asked_nothing() {
        let mut d = dev(done).await;
        let starting = crate::workers::hold_starts(&d.svc.state).await;
        for (n, op) in [(1, "open_cmd"), (2, "end")] {
            let c = d.client(&[json!({"cmd": format!("term_{op}"), "caller": ME, "cwd": "/", "term": "w"})]).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(d.lines().len(), n - 1, "given up with its asker there");
            drop(c);
            d.until_traced(n).await;
        }
        drop(starting);
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(d.asked.try_recv().is_err(), "serve was asked");
        let failed = |op: &str| (op.to_string(), Value::Null, "failed".to_string());
        assert_eq!(d.results(), [failed("open"), failed("end")]);
    }

    #[tokio::test]
    async fn a_command_sent_ahead_waits_its_turn() {
        let d = dev(|req| Some(json!({"ok": true, "op": req["op"]}))).await;
        let mut c = d.client(&[json!({"cmd": "term_open_cmd", "cwd": "/"}), json!({"cmd": "term_ls"})]).await;
        assert_eq!(reply(&mut c).await["op"], "open_cmd");
        assert_eq!(reply(&mut c).await["op"], "told");
    }

    /// `(error, how long it took, in tens of seconds)` of `cmd` when serve takes it and never answers.
    async fn unanswered(d: &mut Dev, cmd: Value) -> (Value, u64) {
        let state = d.svc.state.clone();
        let asked = tokio::spawn(async move {
            let began = tokio::time::Instant::now();
            let r = handle(&state, &cmd, std::future::pending()).await;
            (r["error"].clone(), began.elapsed().as_secs() / 10)
        });
        d.next().await;
        // From here on the clock jumps to the next thing that waits for it.
        tokio::time::pause();
        let r = asked.await.unwrap();
        tokio::time::resume();
        while d.next().await != "left" {}
        r
    }

    #[tokio::test]
    async fn with_no_answer_the_outcome_is_unknown() {
        let mut d = dev(|_| None).await;
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_open_cmd", "cwd": "/"})).await, (json!(code::UNSURE), 9));
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_end", "caller": ME, "term": "w"})).await, (json!(code::UNSURE), 2));
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_send", "term": "w", "text": "x"})).await, (json!(code::UNSURE), 2));
        // Nothing can have come of this one.
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_read", "term": "w"})).await, (json!(code::BUSY), 2));
        let unsure = |op: &str| (op.to_string(), Value::Null, code::UNSURE.to_string());
        assert_eq!(d.results(), [unsure("open"), unsure("end")]);
    }

    #[tokio::test]
    async fn a_long_screen_comes_through() {
        const LEN: usize = 9 << 20;
        let d = dev(|_| Some(json!({"ok": true, "term": CHILD, "text": "\n".repeat(LEN)}))).await;
        let mut c = d.client(&[json!({"cmd": "term_read", "term": "w", "lines": 2000})]).await;
        let r = reply(&mut c).await;
        assert_eq!((r["ok"].clone(), r["text"].as_str().map(str::len)), (json!(true), Some(LEN)));
    }
}
