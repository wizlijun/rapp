//! The `rapp term` commands at the local IPC: `term_ls`, `term_find`, `term_open_cmd`, `term_send`, `term_read`,
//! `term_end`, `term_park`, `term_resume`, `term_hist` and `term_show`, each one request to this device's `rapp-term serve`,
//! with this device's id put to the caller. One for another device goes to that one's service, which makes the request to its own ([`far`]); but the
//! history is told to nobody but this device ([`HERE`]).
//!
//! An open, an end, an answer, a park and a resume each leave one line in `devices/<id>/term-log/<date>.jsonl` of the data
//! root: who did what to which terminal, and what came of it; between two devices, on both. What was typed, run or shown, now or in the
//! history, is in no line and no log.

pub mod far;

use crate::ipc::{device_or_id, Device};
use crate::state::State;
use crate::term::Within;
use rapp_net::line::err;
use rapp_net::log::Lvl;
use rapp_term::by::{Caller, Far};
use rapp_term::proto::MAX_LINE;
use rapp_term::pty::saved::key_ok;
use rapp_term::serve::commands::code;
use serde_json::{json, Value};
use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const UNKNOWN_DEVICE: &str = "unknown device";
/// The command is for this device only ([`HERE`]), and was for another one, which was not asked.
const OTHER_DEVICE: &str = "other device";
/// The other device does not know these commands, and did nothing.
const OLD_DEVICE: &str = "old device";
/// The other device was not reached, and did nothing.
const OFFLINE: &str = "offline";
/// This device has no key to reach others with.
const NO_KEY: &str = "no key";
/// This device has no id yet, so nobody can be said to have done this.
const NO_ID: &str = "no id yet";

/// How long serve has for an open, and for a resume: its turn, the window (20 s), the first prompt (20 s), and ending it again.
const OPEN_WAIT: Duration = Duration::from_secs(90);
/// The same for the others, which take it about 8 s at most.
const WAIT: Duration = Duration::from_secs(20);
/// What a send or an open waits for a person, by default and at most (`--hold`).
const HOLD: u64 = 100;
const HOLD_MAX: u64 = 600;

/// The errors a trace line has as they are. Any other may hold words of a system dialog: that one is `failed`.
const KNOWN: &[&str] = &[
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
    code::LIVE,
    code::NO_MODEL,
    rapp_term::serve::gate::code::DENIED,
    rapp_term::serve::gate::code::WAITING,
    rapp_term::serve::gate::code::ONLY_PERSON,
    UNKNOWN_DEVICE,
    OLD_DEVICE,
    OFFLINE,
    NO_KEY,
];

/// One of the commands.
struct Verb {
    /// Its name at the IPC, and in a `term_cmd`.
    ipc: &'static str,
    word: &'static str,
    /// What serve is asked for it, and the fields it takes.
    op: &'static str,
    fields: &'static [&'static str],
    /// Whether it changes something; then serve is told the caller.
    acts: bool,
    /// What its answer has.
    told: &'static [&'static str],
}

/// Those that another device may be asked for, and may ask this one for.
static VERBS: [Verb; 8] = [
    Verb { ipc: "term_ls", word: "ls", op: "told", fields: &[], acts: false, told: &["busy", "terms"] },
    Verb { ipc: "term_find", word: "find", op: "find", fields: &["term"], acts: false, told: &["term", "name", "st"] },
    Verb { ipc: "term_open_cmd", word: "open", op: "open_cmd", fields: &["name", "cwd", "argv", "hold", "no_pin", "note"], acts: true, told: &["term", "name"] },
    Verb {
        ipc: "term_send",
        word: "send",
        op: "say",
        fields: &["term", "text", "enter", "keys", "answer", "hold", "note", "allow_once", "deny"],
        acts: true,
        told: &["term", "seq"],
    },
    Verb {
        ipc: "term_read",
        word: "read",
        op: "read",
        fields: &["term", "lines"],
        acts: false,
        told: &["term", "st", "cols", "rows", "cx", "cy", "text", "cut"],
    },
    Verb { ipc: "term_end", word: "end", op: "end_own", fields: &["term"], acts: true, told: &["term"] },
    Verb { ipc: "term_park", word: "park", op: "park_cmd", fields: &["term", "force"], acts: true, told: &["term"] },
    Verb { ipc: "term_resume", word: "resume", op: "resume_cmd", fields: &["term", "run"], acts: true, told: &["term", "convo"] },
];

/// Those for this device only (session-history spec §7.1): no other is asked for its history, and none gets this one's.
static HERE: [Verb; 2] = [
    Verb { ipc: "term_hist", word: "hist", op: "hist", fields: &[], acts: false, told: &[] },
    Verb { ipc: "term_show", word: "show", op: "show", fields: &["term", "from"], acts: false, told: &[] },
];

impl Verb {
    /// The one the IPC command `cmd` is, on this device.
    fn of(cmd: &Value) -> Option<&'static Verb> {
        VERBS.iter().chain(&HERE).find(|v| cmd["cmd"] == v.ipc)
    }

    /// The one `cmd` is for another device.
    fn far(cmd: &Value) -> Result<&'static Verb, &'static str> {
        let here = HERE.iter().any(|v| cmd["cmd"] == v.ipc);
        VERBS.iter().find(|v| cmd["cmd"] == v.ipc).ok_or(if here { OTHER_DEVICE } else { "unknown cmd" })
    }

    /// What the trace calls it with `args`; none when it leaves no line. For those with one it matters who
    /// the caller is.
    fn traced(&self, args: &Value) -> Option<&'static str> {
        match self.word {
            "open" => Some("open"),
            "end" => Some("end"),
            "park" => Some("park"),
            "resume" => Some("resume"),
            "send" if !args["answer"].is_null() => Some("answer"),
            _ => None,
        }
    }

    /// The fields it takes, out of `from`.
    fn args(&self, from: &Value) -> Value {
        let mut args = json!({});
        for k in self.fields {
            if !from[k].is_null() {
                args[k] = from[k].clone();
            }
        }
        args
    }

    /// How long serve has for it: a resume opens a window too.
    fn wait(&self) -> Duration {
        match self.word {
            "open" | "resume" => OPEN_WAIT,
            _ => WAIT,
        }
    }

    /// The same with `args`: a send or an open may wait `hold` more for a person (exec-permission spec §4.4).
    fn wait_for(&self, args: &Value) -> Duration {
        match self.word {
            "send" | "open" => self.wait() + Duration::from_secs(args["hold"].as_u64().unwrap_or(HOLD).min(HOLD_MAX)),
            _ => self.wait(),
        }
    }

    /// The error when serve took it and gave no answer: what changes something may have done so.
    fn silent(&self) -> &'static str {
        if self.acts {
            code::UNSURE
        } else {
            code::BUSY
        }
    }
}

/// Answers one command; every answer has the id of the device it is about as `device` (null for this one while it has none),
/// and for another device `device_name`, what that is called here. Once `left` completes (its asker is gone), nothing more
/// is asked of serve. One that serve has already is closed, which keeps it from an open or a send it has not begun, not
/// from an end; its answer is still waited for, so that the trace has it.
pub async fn handle(state: &Arc<State>, cmd: &Value, left: impl Future<Output = ()>) -> Value {
    let to = target(state, &cmd["device"]);
    if let Ok(Some((device, name))) = &to {
        let mut v = far::ask(state, device, cmd, left).await;
        (v["device"], v["device_name"]) = (json!(device), json!(name));
        return v;
    }
    let id = state.cfg.lock().unwrap().id.clone();
    let caller = id.as_deref().and_then(|dev| caller(cmd, dev));
    let verb = Verb::of(cmd);
    let traced = verb.and_then(|v| v.traced(cmd));
    let asked = to.and_then(|_| {
        let verb = verb.ok_or("unknown cmd")?;
        if id.is_none() && traced.is_some() {
            return Err(NO_ID);
        }
        let mut args = verb.args(cmd);
        // `cwd` is as it was typed, for another device. An older CLI has this one's there.
        if verb.word == "open" && !cmd["cwd_here"].is_null() {
            args["cwd"] = cmd["cwd_here"].clone();
        }
        Ok((verb, request(verb, args, id.as_deref().unwrap_or_default(), caller.as_ref(), None)?))
    });
    let mut v = match asked {
        Ok((verb, req)) => crate::term::local_watched(state, &req, Within::Up(verb.wait_for(&req)), left, verb.silent()).await,
        Err(e) => err(e),
    };
    if let (Some(op), Some(id)) = (traced, &id) {
        trace(state, id, op, caller.as_ref(), None, &v);
    }
    v["device"] = json!(id);
    v
}

/// The terminal the command was run in; none for anything else the asker may have put there.
fn caller(cmd: &Value, dev: &str) -> Option<Caller> {
    term_id(&cmd["caller"]).map(|term| Caller { dev: dev.into(), term: term.into() })
}

/// Whether `s` is a terminal's id, `term:pty:<key>`, and nothing else.
fn is_id(s: &str) -> bool {
    s.strip_prefix("term:pty:").is_some_and(key_ok)
}

/// `v` when it is a terminal's id ([`is_id`]).
pub(crate) fn term_id(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| is_id(s))
}

/// The device `device` (an id or a name) means: none for this one, which no and an empty one mean too, else its id and what
/// it is called here.
pub(crate) fn target(state: &State, device: &Value) -> Result<Option<(String, String)>, &'static str> {
    let name = match device {
        Value::Null => return Ok(None),
        Value::String(s) if s.is_empty() => return Ok(None),
        Value::String(s) => s,
        _ => return Err(UNKNOWN_DEVICE),
    };
    match device_or_id(state, name) {
        Device::Local => Ok(None),
        Device::Remote(id, name) => Ok(Some((id, name))),
        Device::Unknown => Err(UNKNOWN_DEVICE),
    }
}

/// What serve is asked for `verb` with `args` (its [`Verb::args`]) on this device, `here`; `far` goes with a `caller` on another.
fn request(verb: &Verb, args: Value, here: &str, caller: Option<&Caller>, far: Option<&Far>) -> Result<Value, &'static str> {
    let mut req = args;
    req["op"] = json!(verb.op);
    if verb.acts {
        (req["here"], req["caller"]) = (json!(here), json!(caller));
        if let Some(far) = far {
            req["far"] = json!(far);
        }
    }
    // Serve would only say that it cannot read it. Whatever it takes is far shorter.
    if req.to_string().len() >= MAX_LINE {
        return Err(code::TOO_LONG);
    }
    Ok(req)
}

/// What came of it, without a word that is not from here: `ok`, one of [`KNOWN`] or `failed`.
fn outcome(answer: &Value) -> &'static str {
    match answer["ok"] == true {
        true => "ok",
        false => KNOWN.iter().copied().find(|c| answer["error"] == *c).unwrap_or("failed"),
    }
}

/// Adds the line for `answer` to today's trace of this device, `id`; `device` is the other one it was done on. One that
/// cannot be written is a warning without the path.
fn trace(state: &State, id: &str, op: &str, caller: Option<&Caller>, device: Option<&str>, answer: &Value) {
    let Some(root) = state.own_name.data_root() else { return };
    let now = chrono::Local::now();
    // The terminal serve found, never the words it was asked for with.
    let term = term_id(&answer["term"]);
    let mut line = json!({"ts": now.timestamp_millis(), "op": op, "caller": caller, "term": term, "result": outcome(answer)});
    if let Some(device) = device {
        line["device"] = json!(device);
    }
    let dir = rapp_net::config::device(root, id).join("term-log");
    if let Err(e) = append(&dir, &format!("{}.jsonl", now.format("%Y-%m-%d")), &format!("{line}\n")) {
        state.log.event(Lvl::Warn, "term_log_failed", json!({"err": e.kind().to_string()}));
    }
}

/// Adds `line` to `name` in `dir`, in one write; both are this user's only.
pub(crate) fn append(dir: &Path, name: &str, line: &str) -> std::io::Result<()> {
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
    /// The other device that `dev` knows.
    pub(crate) const OTHER: &str = "987654321";
    pub(crate) const ME: &str = "term:pty:00000000000000aa";
    pub(crate) const CHILD: &str = "term:pty:00000000000000bb";
    pub(crate) const SECRET: &str = "zqsecret";
    pub(crate) const SOON: Duration = Duration::from_secs(10);

    /// A service on a directory of its own, whose rapp-term is this test.
    pub(crate) struct Dev {
        pub(crate) svc: Service,
        pub(crate) dir: tempfile::TempDir,
        id: String,
        /// What serve is asked, and "left" when the asker of a request without an answer is gone.
        pub(crate) asked: UnboundedReceiver<Value>,
    }

    /// `answer` is serve's; none: it gives none until its asker is gone.
    pub(crate) async fn dev(answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Dev {
        dev_as(ID, "Mac-A", answer).await
    }

    /// [`dev`] with this id and name.
    pub(crate) async fn dev_as(id: &str, name: &str, answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Dev {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("local");
        std::fs::create_dir(&home).unwrap();
        // Found before any installed one, and does not start.
        std::fs::write(dir.path().join(format!("rapp-host{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
        let cfg = json!({"id": id, "name": name, "password": "p", "port": 0, "ipc_port": 0});
        std::fs::write(home.join("service.json"), cfg.to_string()).unwrap();
        std::fs::write(home.join("hosts.json"), json!([{"id": OTHER, "name": "Mac-B"}]).to_string()).unwrap();
        let svc = Service::start(opts(dir.path())).await.unwrap();
        let asked = serve_as(&svc, answer).await;
        Dev { svc, dir, id: id.into(), asked }
    }

    /// What a service on `dir` (with `local/` in it) is started with.
    pub(crate) fn opts(dir: &Path) -> Opts {
        Opts {
            home: dir.join("local"),
            bin_dir: Some(dir.into()),
            gui: None,
            worker_idle: Duration::from_secs(600),
            lock_grace: Duration::from_secs(600),
            log_dir: dir.join("logs"),
            runner: Arc::new(rapp_update::fake::FakeRunner::new()),
            update: None,
            data_root: Some(dir.into()),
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
            applock: None,
        }
    }

    /// Makes this test, which answers with `answer`, the rapp-term serve of `svc`: what it is asked comes out of the receiver.
    async fn serve_as(svc: &Service, answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> UnboundedReceiver<Value> {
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
        asked
    }

    impl Dev {
        /// The same device, its service stopped and started again on the same directory; its serve now answers with `answer`.
        #[cfg(unix)]
        pub(crate) async fn restart(self, answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Dev {
            let Dev { svc, dir, id, .. } = self;
            drop(svc);
            let svc = Service::start(opts(dir.path())).await.unwrap();
            let asked = serve_as(&svc, answer).await;
            Dev { svc, dir, id, asked }
        }

        pub(crate) async fn ask(&self, cmd: Value) -> Value {
            handle(&self.svc.state, &cmd, std::future::pending()).await
        }

        /// The next thing serve saw.
        pub(crate) async fn next(&mut self) -> Value {
            tokio::time::timeout(SOON, self.asked.recv()).await.expect("serve was asked").unwrap()
        }

        fn log_dir(&self) -> std::path::PathBuf {
            self.dir.path().join("devices").join(&self.id).join("term-log")
        }

        /// The files of the trace, by name.
        fn files(&self) -> Vec<std::path::PathBuf> {
            let mut all: Vec<_> = std::fs::read_dir(self.log_dir()).into_iter().flatten().map(|e| e.unwrap().path()).collect();
            all.sort();
            all
        }

        pub(crate) fn trace_text(&self) -> String {
            self.files().iter().map(|f| std::fs::read_to_string(f).unwrap()).collect()
        }

        pub(crate) fn lines(&self) -> Vec<Value> {
            self.trace_text().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
        }

        /// `(op, term, result)` of every line.
        pub(crate) fn results(&self) -> Vec<(String, Value, String)> {
            let text = |v: &Value| v.as_str().unwrap().to_string();
            self.lines().iter().map(|l| (text(&l["op"]), l["term"].clone(), text(&l["result"]))).collect()
        }

        pub(crate) fn service_log(&self) -> String {
            self.svc.state.log.flush();
            std::fs::read_to_string(self.dir.path().join("logs").join(crate::LOG_FILE)).unwrap()
        }

        /// A client of the local IPC that has sent `cmds`.
        pub(crate) async fn client(&self, cmds: &[Value]) -> BufReader<TcpStream> {
            let token = std::fs::read_to_string(self.dir.path().join("local/ipc.token")).unwrap();
            let mut s = TcpStream::connect(("127.0.0.1", self.svc.ipc_port)).await.unwrap();
            let mut text = format!("{}\n", json!({"token": token}));
            cmds.iter().for_each(|c| text += &format!("{c}\n"));
            s.write_all(text.as_bytes()).await.unwrap();
            BufReader::new(s)
        }

        pub(crate) async fn until_traced(&self, n: usize) {
            let wait = async {
                while self.trace_text().lines().count() < n {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(SOON, wait).await.expect("a trace line");
        }
    }

    pub(crate) async fn reply(c: &mut BufReader<TcpStream>) -> Value {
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
            // What was typed is for another device; here it is where that is from where it was typed.
            (
                json!({"cmd": "term_open_cmd", "cwd": "x", "cwd_here": "/a/x"}),
                json!({"op": "open_cmd", "here": ID, "caller": null, "cwd": "/a/x"}),
            ),
            (json!({"cmd": "term_open_cmd", "cwd": null, "cwd_here": "/a"}), json!({"op": "open_cmd", "here": ID, "caller": null, "cwd": "/a"})),
            // What is missing is serve's to refuse, as for the others.
            (json!({"cmd": "term_open_cmd"}), json!({"op": "open_cmd", "here": ID, "caller": null})),
            (json!({"cmd": "term_find"}), json!({"op": "find"})),
            (
                json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "x", "enter": true, "keys": ["Esc"], "answer": 7}),
                json!({"op": "say", "here": ID, "caller": me, "term": "w", "text": "x", "enter": true, "keys": ["Esc"], "answer": 7}),
            ),
            (json!({"cmd": "term_read", "term": "w", "lines": 3}), json!({"op": "read", "term": "w", "lines": 3})),
            (json!({"cmd": "term_end", "caller": ME, "term": "w"}), json!({"op": "end_own", "here": ID, "caller": me, "term": "w"})),
            (
                json!({"cmd": "term_open_cmd", "caller": ME, "cwd": "/", "no_pin": true}),
                json!({"op": "open_cmd", "here": ID, "caller": me, "cwd": "/", "no_pin": true}),
            ),
            (
                json!({"cmd": "term_park", "caller": ME, "term": "w", "force": true, "run": true}),
                json!({"op": "park_cmd", "here": ID, "caller": me, "term": "w", "force": true}),
            ),
            (json!({"cmd": "term_park", "term": "w"}), json!({"op": "park_cmd", "here": ID, "caller": null, "term": "w"})),
            (
                json!({"cmd": "term_resume", "caller": ME, "term": "w", "run": true, "force": true}),
                json!({"op": "resume_cmd", "here": ID, "caller": me, "term": "w", "run": true}),
            ),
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
        assert_eq!(d.lines().len(), 11, "{:?}", d.lines());
    }

    /// A park and a resume each leave a line, which says which way the conversation was taken up no more than what it was.
    #[tokio::test]
    async fn park_and_resume_leave_a_line_without_the_conversation() {
        let d = dev(|req| {
            Some(match (req["op"].as_str(), req["term"].as_str()) {
                (_, Some("on")) => json!({"error": code::LIVE, "term": CHILD}),
                (Some("park_cmd"), _) => json!({"ok": true, "term": CHILD}),
                _ => json!({"ok": true, "term": CHILD, "convo": "latest"}),
            })
        })
        .await;
        assert_eq!(d.ask(json!({"cmd": "term_park", "caller": ME, "term": "w"})).await, json!({"ok": true, "term": CHILD, "device": ID}));
        let r = d.ask(json!({"cmd": "term_resume", "caller": ME, "term": "w"})).await;
        assert_eq!(r, json!({"ok": true, "term": CHILD, "convo": "latest", "device": ID}));
        let r = d.ask(json!({"cmd": "term_resume", "caller": ME, "term": "on"})).await;
        assert_eq!(r, json!({"ok": false, "error": code::LIVE, "term": CHILD, "device": ID}));
        let ok = |op: &str, result: &str| (op.to_string(), json!(CHILD), result.to_string());
        assert_eq!(d.results(), [ok("park", "ok"), ok("resume", "ok"), ok("resume", code::LIVE)]);
        assert!(d.lines().iter().all(|l| l.as_object().unwrap().len() == 5 && l["caller"] == json!({"dev": ID, "term": ME})));
        assert!(!d.trace_text().contains("latest") && !d.trace_text().contains("convo"), "{}", d.trace_text());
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

    /// Every code of rapp-term is one the trace knows, but for the one that is settled between two devices and leaves no line.
    #[test]
    fn no_code_is_forgotten() {
        let text = include_str!("../../term/src/serve/commands.rs");
        let codes = text.split_once("pub mod code {").unwrap().1.split_once("\n}").unwrap().0;
        let codes: Vec<&str> = codes.lines().filter(|l| l.trim().starts_with("pub const")).map(|l| l.split('"').nth(1).unwrap()).collect();
        assert!(codes.contains(&code::GONE));
        for c in codes {
            assert_eq!(KNOWN.contains(&c), c != code::PARENT, "{c}");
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

    /// SF-261212-18: a device renamed in the center goes by that name here too, and is still found by the
    /// name it was added with.
    #[tokio::test]
    async fn another_device_goes_by_its_center_name() {
        let mut d = dev(done).await;
        let cache = json!({"store": "s", "names": {OTHER: {"name": "书房", "at": 1}}});
        std::fs::write(d.dir.path().join("local/device-names.json"), cache.to_string()).unwrap();
        for device in [json!(OTHER), json!("书房"), json!("mac-b")] {
            let want = json!({"ok": false, "error": NO_KEY, "device": OTHER, "device_name": "书房"});
            assert_eq!(d.ask(json!({"cmd": "term_ls", "device": device})).await, want, "{device}");
        }
        assert!(d.asked.try_recv().is_err(), "serve was asked");
    }

    /// SF-261212-18: a device that paired with this one goes by its center name in the share lists (and `rapp auth`),
    /// matched by the id it gave in its hello; without one, by the name it paired with.
    #[tokio::test]
    async fn a_paired_device_goes_by_its_center_name() {
        let d = dev(done).await;
        let state = &d.svc.state;
        let (b, pad) = (rapp_wire::Fp([7; 32]), rapp_wire::Fp([8; 32]));
        state.paired.add_with_id(&b, "Mac-B", Some(OTHER)).unwrap();
        state.paired.add(&pad, "iPad").unwrap();
        assert_eq!(crate::pipe::paired_name(state, &b).as_deref(), Some("Mac-B"));
        let cache = json!({"store": "s", "names": {OTHER: {"name": "书房", "at": 1}}});
        std::fs::write(d.dir.path().join("local/device-names.json"), cache.to_string()).unwrap();
        assert_eq!(crate::pipe::paired_name(state, &b).as_deref(), Some("书房"));
        assert_eq!(crate::pipe::paired_name(state, &pad).as_deref(), Some("iPad"));
        let r = crate::share_cmds::shares(state, &json!({"cmd": "shares"})).await;
        let known: Vec<&str> = r["known"].as_array().expect("known").iter().filter_map(|k| k["name"].as_str()).collect();
        assert!(known.contains(&"书房") && known.contains(&"iPad") && !known.contains(&"Mac-B"), "{r}");
    }

    #[tokio::test]
    async fn another_device_is_not_asked_here() {
        let mut d = dev(done).await;
        // It has no key, so it reaches none; one that is not on its list is called by its id.
        for (device, want) in [
            (json!(OTHER), json!({"ok": false, "error": NO_KEY, "device": OTHER, "device_name": "Mac-B"})),
            (json!("mac-b"), json!({"ok": false, "error": NO_KEY, "device": OTHER, "device_name": "Mac-B"})),
            (json!("234567891"), json!({"ok": false, "error": NO_KEY, "device": "234567891", "device_name": "234567891"})),
            (json!("nobody"), json!({"ok": false, "error": UNKNOWN_DEVICE, "device": ID})),
            (json!(123456789), json!({"ok": false, "error": UNKNOWN_DEVICE, "device": ID})),
        ] {
            for cmd in ["term_ls", "term_open_cmd", "term_send"] {
                assert_eq!(d.ask(json!({"cmd": cmd, "device": device, "cwd": "/", "term": "w"})).await, want);
            }
        }
        // The history is nothing to ask another device for, with a key or without.
        for cmd in ["term_hist", "term_show"] {
            for device in [OTHER, "mac-b"] {
                let r = d.ask(json!({"cmd": cmd, "device": device, "term": "w"})).await;
                assert_eq!(r, json!({"ok": false, "error": OTHER_DEVICE, "device": OTHER, "device_name": "Mac-B"}));
            }
            assert_eq!(d.ask(json!({"cmd": cmd, "device": "nobody", "term": "w"})).await["error"], UNKNOWN_DEVICE);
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
        // An open or a send may wait for a person too: 100 s more by default (exec-permission spec §4.4).
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_open_cmd", "cwd": "/"})).await, (json!(code::UNSURE), 19));
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_end", "caller": ME, "term": "w"})).await, (json!(code::UNSURE), 2));
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_send", "term": "w", "text": "x"})).await, (json!(code::UNSURE), 12));
        assert_eq!(unanswered(&mut d, json!({"cmd": "term_send", "term": "w", "text": "x", "hold": 1})).await, (json!(code::UNSURE), 2));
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
