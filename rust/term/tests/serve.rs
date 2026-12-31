#![cfg(unix)]
#[path = "common/fake.rs"]
mod fake;
#[path = "common/pty.rs"]
mod pty;

use pty::{short_dir, Window};
use rapp_term::by::By;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::timeout;

const BIN: &str = env!("CARGO_BIN_EXE_rapp-term");
const TOKEN: &str = "test-token-1";
const WAIT: Duration = Duration::from_secs(5);

/// A running `rapp-term serve` with a `term.json` and a short directory of its own.
struct Worker {
    child: Child,
    stdin: Option<ChildStdin>,
    out: mpsc::UnboundedReceiver<String>,
    err: JoinHandle<String>,
    port: u16,
    dir: tempfile::TempDir,
}

fn command(config: &Path) -> Command {
    let mut c = Command::new(BIN);
    c.args(["serve", "--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN", "--config"])
        .arg(config)
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    c
}

/// One open connection to the worker.
struct Conn {
    lines: Lines<BufReader<OwnedReadHalf>>,
    w: OwnedWriteHalf,
}

impl Conn {
    /// The next line, or `None` when the worker closed.
    async fn line(&mut self, wait: Duration) -> Option<Value> {
        let l = timeout(wait, self.lines.next_line()).await.expect("no line from the worker in time").unwrap()?;
        Some(serde_json::from_str(&l).unwrap())
    }

    async fn next(&mut self) -> Value {
        self.line(WAIT).await.expect("the worker closed the connection")
    }

    async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    /// Lines until one of type `t`, which is returned.
    async fn until(&mut self, t: &str) -> Value {
        loop {
            let m = self.next().await;
            if m["t"] == t {
                return m;
            }
        }
    }

    /// Lines until one that `f` holds for, which is returned; all within `wait`.
    async fn until_list(&mut self, wait: Duration, f: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + wait;
        loop {
            let m = self.line(end.saturating_duration_since(Instant::now())).await.expect("the watch ended");
            if f(&m) {
                return m;
            }
        }
    }
}

/// A host row without its `launchers` and `shells`, which depend on the machine the test runs on.
fn plain(host: &Value) -> Value {
    let mut h = host.clone();
    h.as_object_mut().unwrap().remove("launchers");
    h.as_object_mut().unwrap().remove("shells");
    h
}

/// The row of session `id` in a session list.
fn row<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    list["terms"].as_array()?.iter().find(|r| r["id"] == id)
}

impl Worker {
    async fn start(config: Option<&str>) -> Worker {
        Worker::start_in(short_dir(), config, None).await
    }

    /// Started in `dir` (short, so `term/pty/<pid>.sock` fits a unix socket address), with `PATH` set to `bin_path`.
    async fn start_in(dir: tempfile::TempDir, config: Option<&str>, bin_path: Option<&Path>) -> Worker {
        Worker::start_with(dir, config, bin_path, None).await
    }

    /// Started with `--launch-with launcher`: the program `open` runs instead of macOS's `open -a`.
    async fn start_with(
        dir: tempfile::TempDir,
        config: Option<&str>,
        bin_path: Option<&Path>,
        launch_with: Option<&Path>,
    ) -> Worker {
        Worker::start_opts(dir, config, bin_path, launch_with, None).await
    }

    /// With the gates on (exec-permission spec §4.4–§4.6), and `data_root` for their trust and audit records. Every other
    /// worker of these tests has them off: they are about other things.
    async fn start_gated(data_root: &Path) -> Worker {
        Worker::start_opts(short_dir(), None, None, None, Some(data_root)).await
    }

    async fn start_opts(
        dir: tempfile::TempDir,
        config: Option<&str>,
        bin_path: Option<&Path>,
        launch_with: Option<&Path>,
        gated: Option<&Path>,
    ) -> Worker {
        Worker::start_env(dir, config, bin_path, launch_with, gated, &[]).await
    }

    /// [`Worker::start_opts`] with `env` set for serve.
    async fn start_env(
        dir: tempfile::TempDir,
        config: Option<&str>,
        bin_path: Option<&Path>,
        launch_with: Option<&Path>,
        gated: Option<&Path>,
        env: &[(&str, &str)],
    ) -> Worker {
        let path = dir.path().join("term.json");
        // `{"allow":true}` unless a test says otherwise.
        std::fs::write(&path, config.unwrap_or(r#"{"allow":true}"#)).unwrap();
        let mut c = command(&path);
        c.env("RAPP_TOKEN", TOKEN);
        c.envs(env.iter().copied());
        match gated {
            Some(root) => c.arg("--data-root").arg(root),
            None => c.arg("--no-gates"),
        };
        if let Some(l) = launch_with {
            c.arg("--launch-with").arg(l);
        }
        if let Some(p) = bin_path {
            c.env("PATH", p);
        }
        // One at a time: on macOS a pipe is made first and kept from other children after, so a worker started in
        // between would hold this one's output open.
        static SPAWN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let mut child = {
            let _one = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
            c.spawn().unwrap()
        };
        let stdin = child.stdin.take();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (tx, out) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok(Some(l)) = lines.next_line().await {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let mut stderr = child.stderr.take().unwrap();
        let err = tokio::spawn(async move {
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s).await;
            s
        });
        let mut w = Worker { child, stdin, out, err, port: 0, dir };
        let first = w.event().await;
        assert_eq!(first["event"], "listening", "{first}");
        w.port = first["port"].as_u64().unwrap() as u16;
        assert!(w.port > 0);
        w
    }

    /// Where `rapp-term run --dir` puts its sockets for this worker.
    fn pty_dir(&self) -> std::path::PathBuf {
        let d = self.dir.path().join("term");
        rapp_term::pty::local::ensure_dirs(&d).unwrap();
        d
    }

    /// Started with a launcher that runs the `.command` file in a pty of its own, as a window would. `script`
    /// gives up its window when its input ends, so the input is held open for 20 s, longer than any test here.
    async fn start_launching() -> Worker {
        let dir = short_dir();
        let script = dir.path().join("launch.sh");
        let launch = if cfg!(target_os = "linux") {
            "#!/bin/sh\nexport RAPP_TEST_COMMAND_FILE=\"$2\"\nsleep 20 | script -q -c 'exec sh \"$RAPP_TEST_COMMAND_FILE\"' /dev/null >/dev/null 2>&1 &\n"
        } else {
            "#!/bin/sh\nsleep 20 | script -q /dev/null sh \"$2\" >/dev/null 2>&1 &\n"
        };
        std::fs::write(&script, launch).unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        Worker::start_with(dir, None, None, Some(&script)).await
    }

    fn config(&self) -> std::path::PathBuf {
        self.dir.path().join("term.json")
    }

    async fn event(&mut self) -> Value {
        let l = timeout(WAIT, self.out.recv()).await.expect("no event within 5 seconds").expect("stdout ended");
        serde_json::from_str(&l).unwrap()
    }

    /// Close stdin: the rest of stdout, all of stderr and the exit code.
    async fn stop(self) -> (Vec<String>, String, Option<i32>) {
        let (rest, err, code, _) = self.stop_keeping().await;
        (rest, err, code)
    }

    /// `stop`, handing back the directory too.
    async fn stop_keeping(mut self) -> (Vec<String>, String, Option<i32>, tempfile::TempDir) {
        drop(self.stdin.take());
        let mut rest = Vec::new();
        while let Some(l) = timeout(WAIT, self.out.recv()).await.expect("stdout did not end within 5 seconds") {
            rest.push(l);
        }
        let status = timeout(WAIT, self.child.wait()).await.expect("the worker did not exit").unwrap();
        let err = timeout(WAIT, self.err).await.expect("stderr did not end").unwrap();
        (rest, err, status.code(), self.dir)
    }

    async fn connect(&self, req: &Value, token: &str) -> Conn {
        let s = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let (r, mut w) = s.into_split();
        w.write_all(format!("{req}\n{token}\n").as_bytes()).await.unwrap();
        Conn { lines: BufReader::new(r).lines(), w }
    }

    /// One request with the right token: every line of the reply until the worker closes.
    async fn ask(&self, req: Value) -> Vec<Value> {
        self.ask_with(req, TOKEN, Duration::from_secs(15)).await
    }

    async fn ask_with(&self, req: Value, token: &str, wait: Duration) -> Vec<Value> {
        let mut c = self.connect(&req, token).await;
        let mut v = Vec::new();
        while let Some(m) = c.line(wait).await {
            v.push(m);
        }
        v
    }
}

#[tokio::test]
async fn serve_says_listening_and_exits_on_stdin_eof() {
    let w = Worker::start(None).await;
    let (rest, _, code) = w.stop().await;
    let last: Value = serde_json::from_str(rest.last().expect("no exit event")).unwrap();
    assert_eq!((last["event"].as_str(), last["code"].as_i64()), (Some("exit"), Some(0)), "{last}");
    assert_eq!(code, Some(0));
}

#[tokio::test]
async fn serve_without_its_token_is_an_argument_error() {
    let d = tempfile::tempdir().unwrap();
    for token in [None, Some("")] {
        let mut c = command(&d.path().join("term.json"));
        match token {
            None => c.env_remove("RAPP_TOKEN"),
            Some(t) => c.env("RAPP_TOKEN", t),
        };
        let out = timeout(WAIT, c.output()).await.expect("serve did not exit").unwrap();
        assert_eq!(out.status.code(), Some(2), "{token:?}");
    }
}

#[tokio::test]
async fn a_bad_token_gets_one_error_line() {
    let w = Worker::start(None).await;
    let v = w.ask_with(json!({"op": "list"}), "nope", WAIT).await;
    assert_eq!(v, [json!({"error": "bad token"})]);
    // A token that only starts like the right one is just as wrong.
    let v = w.ask_with(json!({"op": "list"}), &TOKEN[..TOKEN.len() - 1], WAIT).await;
    assert_eq!(v, [json!({"error": "bad token"})]);
    w.stop().await;
}

#[tokio::test]
async fn an_unknown_request_is_a_bad_request() {
    let w = Worker::start(None).await;
    let new = json!({"op": "new", "host": null, "name": "n1", "command": ["sh"], "cols": 100, "rows": 30});
    for req in [new, json!({"op": "nope"}), json!({"op": "new"}), json!("list")] {
        assert_eq!(w.ask(req.clone()).await, [json!({"error": "bad request"})], "{req}");
    }
    w.stop().await;
}

#[tokio::test]
async fn view_of_a_bad_or_removed_id_is_an_error() {
    let w = Worker::start(None).await;
    for term in ["term:x", "term:tmux:w", "term:tmux@nope:x"] {
        let v = w.ask(json!({"op": "view", "term": term, "sid": 1})).await;
        assert_eq!(v, [json!({"t": "error", "error": "invalid term id"})], "{term}");
    }
    let (rest, _, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("ended")), "{rest:?}");
}

#[tokio::test]
async fn terminals_off_in_the_config_refuse_everything() {
    let w = Worker::start(Some(r#"{"allow":false}"#)).await;
    let off = json!({"error": "terminal sessions are off"});
    assert_eq!(w.ask(json!({"op": "list"})).await, std::slice::from_ref(&off));
    assert_eq!(w.ask(json!({"op": "watch"})).await, std::slice::from_ref(&off));
    let v = w.ask(json!({"op": "view", "term": "term:pty:w", "sid": 1})).await;
    assert_eq!(v, [json!({"t": "error", "error": "terminal sessions are off"})]);
    w.stop().await;
}

#[tokio::test]
async fn an_unreadable_config_is_refused() {
    let w = Worker::start(Some("{not json")).await;
    assert_eq!(w.ask(json!({"op": "list"})).await, [json!({"error": "term.json is invalid"})]);
    assert_eq!(w.ask(json!({"op": "watch"})).await, [json!({"error": "term.json is invalid"})]);
    let v = w.ask(json!({"op": "view", "term": "term:pty:w"})).await;
    assert_eq!(v, [json!({"t": "error", "error": "term.json is invalid"})]);
    w.stop().await;
}

#[tokio::test]
async fn watch_sends_a_list_now_then_only_changes() {
    let dir = short_dir();
    let term_dir = dir.path().join("term");
    rapp_term::pty::local::ensure_dirs(&term_dir).unwrap();
    let _win = Window::start(&term_dir, &["--name", "w2", "--", "/bin/cat"]);
    pty::wait_status(&term_dir, "w2").await;
    // Output before serve starts is already read. A new session started after
    // serve legitimately changes to unread after 3 s, even without new output.
    let w = Worker::start_in(dir, None, None).await;
    let mut c = w.connect(&json!({"op": "watch"}), TOKEN).await;
    let first = c.next().await;
    assert!(row_named(&first, "w2"), "{first}");
    assert_eq!(plain(&first["hosts"][0]), json!({"adopt": true, "clean": true, "host": null, "ordered": false, "records": {"ended": 0, "parked": 0}}), "{first}");
    // Nothing changes from here, so nothing is sent.
    let more = timeout(Duration::from_secs(3), c.lines.next_line()).await;
    assert!(more.is_err(), "a line with no change: {more:?}");
    w.stop().await;
}

#[tokio::test]
async fn turning_terminals_off_ends_the_watch() {
    let w = Worker::start(None).await;
    let mut c = w.connect(&json!({"op": "watch"}), TOKEN).await;
    c.next().await;
    std::fs::write(w.config(), r#"{"allow":false}"#).unwrap();
    let off = json!({"error": "terminal sessions are off"});
    c.until_list(WAIT, |l| *l == off).await;
    assert!(c.line(WAIT).await.is_none());
    w.stop().await;
}

#[tokio::test]
async fn the_watch_ends_when_the_worker_stops() {
    let mut w = Worker::start(None).await;
    let mut c = w.connect(&json!({"op": "watch"}), TOKEN).await;
    c.next().await;
    drop(w.stdin.take());
    // Within 2 seconds the connection ends (a line in between would be a change, which can still come).
    let end = Instant::now() + Duration::from_secs(2);
    while c.line(end.saturating_duration_since(Instant::now())).await.is_some() {}
    w.stop().await;
}

/// The id of the session called `name`, which is made from its key.
async fn id_of(dir: &Path, name: &str) -> String {
    format!("term:pty:{}", pty::wait_status(dir, name).await.key.expect("a new run has a key"))
}

fn terms_of(v: &[Value]) -> Vec<String> {
    v[0]["terms"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn a_pty_session_is_listed() {
    let w = Worker::start(None).await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    let v = w.ask(json!({"op": "list"})).await;
    assert_eq!(terms_of(&v), [id.as_str()], "{v:?}");
    assert_eq!(v[0]["hosts"].as_array().unwrap().len(), 1);
    assert_eq!(plain(&v[0]["hosts"][0]), json!({"adopt": true, "clean": true, "host": null, "ordered": false, "records": {"ended": 0, "parked": 0}}));
    let t = row(&v[0], &id).unwrap();
    assert_eq!((t["panes"].as_u64(), t["attached"].as_u64(), t["dead"].as_bool()), (Some(1), Some(0), Some(false)));
    assert_eq!((&t["host"], &t["name"], &t["command"]), (&json!(null), &json!("t"), &json!("/bin/cat")));
    assert_eq!(t["unread"], false);
    w.stop().await;
}

#[tokio::test]
async fn a_watch_sees_a_pty_session_come_and_go() {
    let w = Worker::start(None).await;
    let mut c = w.connect(&json!({"op": "watch"}), TOKEN).await;
    assert_eq!(c.next().await["terms"], json!([]));
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    c.until_list(WAIT, |l| row_named(l, "t")).await;
    let id = id_of(&w.pty_dir(), "t").await;
    let mut v = w.connect(&json!({"op": "view", "term": id}), TOKEN).await;
    assert_eq!(v.next().await["t"], "hello");
    v.until("panes").await;
    v.send(json!({"t": "keys", "pane": "%0", "keys": ["Ctrl-D"]})).await;
    c.until_list(WAIT, |l| !row_named(l, "t")).await;
    w.stop().await;
}

#[tokio::test]
async fn viewing_a_pty_session_goes_through_serve() {
    let mut w = Worker::start(None).await;
    let win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    let mut c = w.connect(&json!({"op": "view", "term": id, "sid": 5}), TOKEN).await;
    let hello = c.next().await;
    assert_eq!((hello["t"].as_str(), hello["backend"].as_str()), (Some("hello"), Some("pty")), "{hello}");
    c.until("panes").await;
    c.send(json!({"t": "view", "pane": "%0", "cols": 80, "rows": 24})).await;
    let screen = c.until("screen").await;
    c.send(json!({"t": "ack", "rev": screen["rev"]})).await;
    c.send(json!({"t": "type", "pane": "%0", "text": "secret-word-2\r"})).await;
    win.wait_output("secret-word-2");
    drop(c);
    // The input told the service someone uses this device (cli-update §5.1), then the view ended.
    assert_eq!(w.event().await, json!({"event": "activity"}));
    let ended = w.event().await;
    assert_eq!(ended, json!({"event": "ended", "sid": 5, "term": id, "inputs": 1}));
    let (rest, err, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("secret-word-2")) && !err.contains("secret-word-2"), "{rest:?} {err}");
}

#[tokio::test]
async fn the_old_tmux_and_targets_fields_are_ignored() {
    let cfg = r#"{"allow":true,"tmux":"/x","targets":[{"name":"g","target":"me@g"}]}"#;
    let w = Worker::start_in(short_dir(), Some(cfg), Some(tempfile::tempdir().unwrap().path())).await;
    let v = w.ask(json!({"op": "list"})).await;
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0]["terms"], json!([]));
    assert_eq!(v[0]["hosts"].as_array().unwrap().len(), 1, "{v:?}");
    w.stop().await;
}

#[tokio::test]
async fn an_unknown_text_terminal_is_an_error() {
    let w = Worker::start(None).await;
    let v = w.ask(json!({"op": "view", "term": "term:pty:nope"})).await;
    assert_eq!(v, [json!({"t": "error", "error": "no such text terminal"})]);
    let v = w.ask(json!({"op": "view", "term": "term:pty@h:nope"})).await;
    assert_eq!(v, [json!({"t": "error", "error": "invalid term id"})]);
    w.stop().await;
}

#[tokio::test]
async fn restarting_serve_finds_the_session_again() {
    let first = Worker::start(None).await;
    let mut win = Window::start(&first.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&first.pty_dir(), "t").await;
    let (_, _, code, dir) = first.stop_keeping().await;
    assert_eq!(code, Some(0));
    assert!(win.alive());
    let second = Worker::start_in(dir, None, None).await;
    let v = second.ask(json!({"op": "list"})).await;
    assert_eq!(terms_of(&v), [id.as_str()], "{v:?}");
    assert!(win.alive());
    second.stop().await;
}

/// The path of the default shell on this machine, from a list.
async fn default_shell(w: &Worker) -> String {
    let list = &w.ask(json!({"op": "list"})).await[0];
    let d = list["hosts"][0]["shells"].as_array().unwrap().iter().find(|s| s["default"] == true).unwrap().clone();
    d["path"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn the_local_row_lists_shells() {
    let w = Worker::start(None).await;
    let list = &w.ask(json!({"op": "list"})).await[0];
    let shells = list["hosts"][0]["shells"].as_array().unwrap();
    assert!(!shells.is_empty(), "{list}");
    assert_eq!(shells.iter().filter(|s| s["default"] == true).count(), 1, "{list}");
    w.stop().await;
}

#[tokio::test]
async fn open_runs_the_shell_as_a_login_shell() {
    let w = Worker::start_launching().await;
    let path = default_shell(&w).await;
    let file_name = path.rsplit('/').next().unwrap().to_string();
    let mut r = w.ask(json!({"op":"open","shell":path,"app":"Terminal"})).await;
    let st = pty::wait_status(&w.pty_dir(), &file_name).await;
    let id = format!("term:pty:{}", st.key.clone().unwrap());
    // How long each step took (SF-261213-33): looking at the screen, the launcher, the run showing itself.
    let took = r[0].as_object_mut().unwrap().remove("took").expect("took");
    for k in ["look", "launch", "run", "all"] {
        assert!(took[k].is_u64(), "{took}");
    }
    assert!(took["all"].as_u64() >= took["run"].as_u64(), "{took}");
    assert_eq!(r, [json!({"id": id})]);
    let list = &w.ask(json!({"op": "list"})).await[0];
    let t = row(list, &id).unwrap();
    assert_eq!((&t["command"], &t["name"]), (&json!(format!("{path} -l")), &json!(file_name)), "{t}");
    unsafe { libc::kill(st.pid as i32, libc::SIGTERM) };
    w.stop().await;
}

#[tokio::test]
async fn open_refuses_a_shell_not_found_now() {
    let w = Worker::start_launching().await;
    let r = w.ask(json!({"op":"open","shell":"/no/such/sh","app":"Terminal"})).await;
    assert_eq!(r, [json!({"error": "this shell is not found any more"})]);
    let launch = w.pty_dir().join("launch");
    assert!(!launch.exists() || std::fs::read_dir(launch).unwrap().next().is_none(), "no window was started");
    w.stop().await;
}

#[tokio::test]
async fn open_without_shell_uses_the_default() {
    let w = Worker::start_launching().await;
    let path = default_shell(&w).await;
    let file_name = path.rsplit('/').next().unwrap().to_string();
    let mut r = w.ask(json!({"op":"open","cwd":"/tmp","name":"x","command":"claude","app":"Terminal"})).await;
    r[0].as_object_mut().unwrap().remove("took");
    let st = pty::wait_status(&w.pty_dir(), &file_name).await;
    assert_eq!(r, [json!({"id": format!("term:pty:{}", st.key.clone().unwrap())})]);
    assert_ne!(st.name, "x");
    unsafe { libc::kill(st.pid as i32, libc::SIGTERM) };
    w.stop().await;
}

#[tokio::test]
async fn open_refuses_an_unknown_app() {
    let w = Worker::start_launching().await;
    let r = w.ask(json!({"op":"open","app":"Warp"})).await;
    assert_eq!(r, [json!({"error": "unknown terminal app"})]);
    w.stop().await;
}

/// A Ghostty window is opened through the test launcher as `<launcher> Ghostty <file>`, as any other app.
#[tokio::test]
async fn open_in_ghostty_goes_through_the_launcher() {
    open_ghostty("ghostty", None).await;
}

/// Its window is in Terminal (macOS refuses rApp control of Ghostty): the answer says so.
#[tokio::test]
async fn open_in_ghostty_that_came_up_in_terminal_says_so() {
    open_ghostty("Apple_Terminal", Some("Ghostty")).await;
}

/// Opens a terminal in Ghostty whose window has `program` as its `TERM_PROGRAM`.
async fn open_ghostty(program: &str, instead_of: Option<&str>) {
    let dir = short_dir();
    let script = dir.path().join("launch.sh");
    let args = dir.path().join("args.txt");
    let run = if cfg!(target_os = "linux") {
        "export RAPP_TEST_COMMAND_FILE=\"$2\"\nsleep 20 | script -q -c 'exec sh \"$RAPP_TEST_COMMAND_FILE\"' /dev/null >/dev/null 2>&1 &\n"
    } else {
        "sleep 20 | script -q /dev/null sh \"$2\" >/dev/null 2>&1 &\n"
    };
    let head = format!("#!/bin/sh\nexport TERM_PROGRAM={program}\n");
    std::fs::write(&script, format!("{head}printf '%s\\n' \"$#\" \"$@\" > '{}'\n{run}", args.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let path = default_shell(&w).await;
    let file_name = path.rsplit('/').next().unwrap().to_string();
    let mut r = w.ask(json!({"op":"open","shell":path,"app":"Ghostty"})).await;
    r[0].as_object_mut().unwrap().remove("took");
    let st = pty::wait_status(&w.pty_dir(), &file_name).await;
    let mut want = json!({"id": format!("term:pty:{}", st.key.clone().unwrap())});
    if let Some(app) = instead_of {
        want["instead_of"] = json!(app);
    }
    assert_eq!(r, [want]);
    let got = std::fs::read_to_string(&args).unwrap();
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!((got[0], got[1]), ("2", "Ghostty"), "{got:?}");
    assert!(got[2].ends_with(".command"), "{got:?}");
    unsafe { libc::kill(st.pid as i32, libc::SIGTERM) };
    w.stop().await;
}

#[tokio::test]
async fn open_gives_up_after_ten_seconds() {
    let w = Worker::start_with(short_dir(), None, None, Some(Path::new("/usr/bin/true"))).await;
    let r = w.ask(json!({"op":"open","app":"Terminal"})).await;
    assert_eq!(r, [json!({"error": "the terminal window did not start in 10 s"})]);
    // A window that is slow to start may still read it; a later open sweeps it once it is old.
    let launch = w.pty_dir().join("launch");
    assert_eq!(std::fs::read_dir(launch).unwrap().count(), 1, "the .command file is kept");
    w.stop().await;
}

/// Opens wait their turn; one whose asker closed meanwhile (it gave up waiting) starts no window when its turn
/// comes. A launcher that only logs keeps the first open busy for its whole 10 s wait.
#[tokio::test]
async fn an_open_whose_asker_left_while_queued_starts_no_window() {
    let dir = short_dir();
    let log = dir.path().join("launches.log");
    let script = dir.path().join("launch.sh");
    std::fs::write(&script, format!("#!/bin/sh\necho \"$2\" >> '{}'\n", log.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let open = json!({"op":"open","app":"Terminal"});
    let mut first = w.connect(&open, TOKEN).await;
    let launched = |n: usize| std::fs::read_to_string(&log).unwrap_or_default().lines().count() == n;
    let t = Instant::now();
    while !launched(1) {
        assert!(t.elapsed() < WAIT, "the first open did not launch");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let queued = w.connect(&open, TOKEN).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(queued);
    assert_eq!(first.line(Duration::from_secs(15)).await, Some(json!({"error": "the terminal window did not start in 10 s"})));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(launched(1), "the queued open launched after its asker left: {:?}", std::fs::read_to_string(&log));
    w.stop().await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn this_machine_lists_its_launchers() {
    let w = Worker::start(None).await;
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert!(list["hosts"][0]["launchers"].as_array().unwrap().contains(&json!("Terminal")), "{list}");
    w.stop().await;
}

/// Linux with no desktop (the headless package, a Pi): the real tmux is the one launcher. `PATH` holds tmux alone, so
/// that no `systemctl --user` brings a desktop's `DISPLAY` back. Without tmux there is nothing to look at: it says so
/// on stderr (not captured) and passes.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_linux_without_a_desktop_lists_tmux_alone() {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(tmux) = std::env::split_paths(&path).map(|d| d.join("tmux")).find(|p| p.is_file()) else {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "SKIPPED a_linux_without_a_desktop_lists_tmux_alone: no tmux on PATH");
        return;
    };
    let dir = short_dir();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(&tmux, bin.join("tmux")).unwrap();
    let w = Worker::start_env(dir, None, Some(&bin), None, None, &[("DISPLAY", ""), ("WAYLAND_DISPLAY", "")]).await;
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(list["hosts"][0]["launchers"], json!(["tmux"]), "{list}");
    w.stop().await;
}

fn rename_req(id: &str, name: &str) -> Value {
    json!({"op": "rename", "term": id, "name": name})
}

/// The id of the one session in the list `w` gives.
async fn only_id(w: &Worker) -> String {
    let v = w.ask(json!({"op": "list"})).await;
    let terms = v[0]["terms"].as_array().unwrap();
    assert_eq!(terms.len(), 1, "{v:?}");
    terms[0]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_pty_row_is_keyed_not_named() {
    let w = Worker::start(None).await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "t").await;
    let v = w.ask(json!({"op": "list"})).await;
    let t = &v[0]["terms"][0];
    let id = t["id"].as_str().unwrap();
    assert!(id.strip_prefix("term:pty:").is_some_and(rapp_term::key::ok), "{id}");
    assert_eq!(t["name"], "t");
    let mut c = w.connect(&json!({"op": "view", "term": id}), TOKEN).await;
    assert_eq!(c.next().await["t"], "hello");
    w.stop().await;
}

#[tokio::test]
async fn rename_changes_the_name_not_the_id() {
    let w = Worker::start(None).await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "t").await;
    let id = only_id(&w).await;
    assert_eq!(w.ask(rename_req(&id, "  后端 ")).await, [json!({"ok": true})]);
    let v = w.ask(json!({"op": "list"})).await;
    let t = row(&v[0], &id).expect("the same id");
    assert_eq!(t["name"], "后端");
    // The new name shows in a view's pane too.
    let mut c = w.connect(&json!({"op": "view", "term": id}), TOKEN).await;
    c.next().await;
    assert_eq!(c.until("panes").await["panes"][0]["title"], "后端");
    w.stop().await;
}

#[tokio::test]
async fn rename_refuses_bad_names() {
    let w = Worker::start(None).await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "t").await;
    let id = only_id(&w).await;
    for bad in ["".to_string(), "\u{7} \u{2028}".into(), "x".repeat(65)] {
        assert_eq!(w.ask(rename_req(&id, &bad)).await, [json!({"error": "invalid name"})], "{bad:?}");
    }
    // name-line: a line break or a control character is a space, not a refusal.
    assert_eq!(w.ask(rename_req(&id, "小三\u{2028}xi\u{7}")).await, [json!({"ok": true})]);
    assert_eq!(w.ask(rename_req(&id, &"x".repeat(64))).await, [json!({"ok": true})]);
    w.stop().await;
}

#[tokio::test]
async fn rename_of_an_unknown_term_says_so() {
    let w = Worker::start(None).await;
    let r = w.ask(rename_req("term:pty:0123456789abcdef", "x")).await;
    assert_eq!(r, [json!({"error": "no such text terminal"})]);
    w.stop().await;
}

#[tokio::test]
async fn a_rename_reaches_a_watch_at_once() {
    let dir = short_dir();
    let config = dir.path().join("term.json");
    std::fs::write(&config, r#"{"allow":true}"#).unwrap();
    let mut opts = rapp_term::serve::ServeOpts::new(config);
    opts.poll = Duration::from_secs(30);
    let pty_dir = opts.pty_dir.clone();
    rapp_term::pty::local::ensure_dirs(&pty_dir).unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, _events) = mpsc::unbounded_channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(rapp_term::serve::serve(listener, TOKEN.into(), opts, tx, async {
        let _ = stopped.await;
    }));
    let _win = Window::start(&pty_dir, &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&pty_dir, "t").await;
    let open = |req: Value| async move {
        let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (r, mut w) = s.into_split();
        w.write_all(format!("{req}\n{TOKEN}\n").as_bytes()).await.unwrap();
        Conn { lines: BufReader::new(r).lines(), w }
    };
    let mut watch = open(json!({"op": "watch"})).await;
    // The first scan may come before or after the window is known; wait for the row.
    let first = watch.until_list(WAIT, |l| row_named(l, "t")).await;
    let id = first["terms"][0]["id"].as_str().unwrap().to_string();
    let mut ask = open(rename_req(&id, "new")).await;
    assert_eq!(ask.next().await, json!({"ok": true}));
    let seen = watch.until_list(Duration::from_secs(1), |l| row_named(l, "new")).await;
    assert_eq!(seen["terms"][0]["id"], id.as_str());
    // A second watch hears a second rename just as soon.
    let mut watch2 = open(json!({"op": "watch"})).await;
    watch2.until_list(WAIT, |l| row_named(l, "new")).await;
    let mut ask = open(rename_req(&id, "newer")).await;
    assert_eq!(ask.next().await, json!({"ok": true}));
    watch.until_list(Duration::from_secs(1), |l| row_named(l, "newer")).await;
    watch2.until_list(Duration::from_secs(1), |l| row_named(l, "newer")).await;
    let _ = stop.send(());
    let _ = server.await;
}

#[tokio::test]
async fn a_watch_sees_the_installed_shells_change() {
    use rapp_term::shells::Shell;
    use std::sync::{Arc, Mutex};
    let dir = short_dir();
    let config = dir.path().join("term.json");
    std::fs::write(&config, r#"{"allow":true}"#).unwrap();
    let mut opts = rapp_term::serve::ServeOpts::new(config);
    opts.poll = Duration::from_millis(100);
    let sh = |name: &str, default| Shell { name: name.into(), path: format!("/bin/{name}"), default };
    let installed = Arc::new(Mutex::new(vec![sh("sh", true), sh("fish", false)]));
    let now = installed.clone();
    opts.shells_with = Some(Arc::new(move || now.lock().unwrap().clone()));
    rapp_term::pty::local::ensure_dirs(&opts.pty_dir).unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, _events) = mpsc::unbounded_channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(rapp_term::serve::serve(listener, TOKEN.into(), opts, tx, async {
        let _ = stopped.await;
    }));
    let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let (r, mut w) = s.into_split();
    w.write_all(format!("{}\n{TOKEN}\n", json!({"op": "watch"})).as_bytes()).await.unwrap();
    let mut watch = Conn { lines: BufReader::new(r).lines(), w };
    let names = |l: &Value| -> Vec<String> {
        l["hosts"][0]["shells"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect()
    };
    let first = watch.until_list(WAIT, |_| true).await;
    assert_eq!(names(&first), ["sh", "fish"]);
    // fish is uninstalled while the watch runs: the next push drops its button.
    *installed.lock().unwrap() = vec![sh("sh", true)];
    let seen = watch.until_list(Duration::from_secs(2), |l| names(l) == ["sh"]).await;
    assert_eq!(names(&seen), ["sh"]);
    let _ = stop.send(());
    let _ = server.await;
}

fn row_named(list: &Value, name: &str) -> bool {
    list["terms"].as_array().is_some_and(|t| t.iter().any(|r| r["name"] == name))
}

#[tokio::test]
async fn an_old_run_is_listed_by_name_and_refuses_rename() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    let listener = tokio::net::UnixListener::bind(dir.join("pty/4242.sock")).unwrap();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let token = token.clone();
            tokio::spawn(async move {
                let (r, mut w) = s.split();
                let head = rapp_term::pty::local::read_head(&mut BufReader::new(r), &token).await.unwrap();
                let reply = match head.op.as_str() {
                    "status" => json!({"v": 1, "name": "old", "command": "sh", "cols": 80, "rows": 24,
                        "activity": 5, "viewers": 0, "pid": 4242}),
                    _ => json!({"error": "unsupported", "v": 1}),
                };
                w.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
            });
        }
    });
    let v = w.ask(json!({"op": "list"})).await;
    assert_eq!(terms_of(&v), ["term:pty:old"], "{v:?}");
    let old = "this window was opened by an older version and cannot be renamed";
    assert_eq!(w.ask(rename_req("term:pty:old", "new")).await, [json!({"error": old})]);
    w.stop().await;
}

#[tokio::test]
async fn a_holder_that_does_not_answer_is_busy_not_gone() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    // A holder of this test's own pid (alive), which answers its status until `hang` is set and then never again.
    let pid = std::process::id();
    let sock = dir.join(format!("pty/{pid}.sock"));
    let l = tokio::net::UnixListener::bind(&sock).unwrap();
    let hang = Arc::new(AtomicBool::new(false));
    let h = hang.clone();
    let holder = tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            if h.load(Ordering::SeqCst) {
                held.push(s);
                continue;
            }
            let token = token.clone();
            tokio::spawn(async move {
                let (r, mut w) = s.split();
                let _ = rapp_term::pty::local::read_head(&mut BufReader::new(r), &token).await;
                let reply = json!({"v": 2, "name": "slow", "command": "sh", "cols": 80, "rows": 24, "activity": 5,
                    "viewers": 0, "pid": pid, "key": "0123456789abcdef"});
                let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
            });
        }
    });
    let id = "term:pty:0123456789abcdef";
    let v = w.ask(json!({"op": "list"})).await;
    assert_eq!(terms_of(&v), [id], "{v:?}");
    hang.store(true, Ordering::SeqCst);
    let busy = json!({"t": "error", "error": "text terminal busy"});
    assert_eq!(w.ask(json!({"op": "view", "term": id})).await, std::slice::from_ref(&busy));
    assert_eq!(w.ask(json!({"op": "end", "term": id})).await, [json!({"error": "text terminal busy"})]);
    // One this worker never saw may be the one that did not answer.
    assert_eq!(w.ask(json!({"op": "view", "term": "term:pty:fedcba9876543210"})).await, [busy]);
    // Its socket gone: the holder is, and so is the session.
    holder.abort();
    let _ = holder.await;
    std::fs::remove_file(&sock).unwrap();
    let gone = json!({"t": "error", "error": "no such text terminal"});
    assert_eq!(w.ask(json!({"op": "view", "term": id})).await, [gone]);
    w.stop().await;
}

#[tokio::test]
async fn end_unknown_term_is_no_such() {
    let w = Worker::start(None).await;
    let r = w.ask(json!({"op": "end", "term": "term:pty:0123456789abcdef"})).await;
    assert_eq!(r, [json!({"error": "no such text terminal"})]);
    let r = w.ask(json!({"op": "end", "term": "nonsense"})).await;
    assert_eq!(r, [json!({"error": "invalid term id"})]);
    w.stop().await;
}

/// The pids of the processes `pid` started.
fn children_of(pid: i32) -> Vec<i32> {
    let out = std::process::Command::new("pgrep").args(["-P", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).split_whitespace().filter_map(|p| p.parse().ok()).collect()
}

#[tokio::test]
async fn whose_finds_the_terminal_of_a_child() {
    let w = Worker::start(None).await;
    let win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/sh", "-c", "sleep 30; true"]);
    let id = id_of(&w.pty_dir(), "t").await;
    // The sleep the shell in the terminal started: two levels below its holder.
    let end = Instant::now() + WAIT;
    let sleep = loop {
        if let Some(p) = win.children().into_iter().flat_map(children_of).next() {
            break p;
        }
        assert!(Instant::now() < end, "no sleep under {}", win.pid());
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(w.ask(json!({"op": "whose", "pid": sleep})).await, [json!({"ok": true, "term": id, "name": "t", "risk": false})]);
    // This test runs in no terminal of the worker.
    assert_eq!(w.ask(json!({"op": "whose", "pid": std::process::id()})).await, [json!({"error": "not found"})]);
    assert_eq!(w.ask(json!({"op": "whose", "pid": 0})).await, [json!({"error": "not found"})]);
    w.stop().await;
}

/// The first process `pid` started, once there is one.
async fn first_child(pid: i32) -> i32 {
    let end = Instant::now() + WAIT;
    loop {
        if let Some(p) = children_of(pid).into_iter().next() {
            return p;
        }
        assert!(Instant::now() < end, "nothing under {pid}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A program keeps the `RAPP_TERM` it was started with when it is taken up again in another terminal (host send spec §4.1).
/// Told the process that ran it (`caller_pid`), a command whose caller is no more is the terminal that process runs in: the
/// nearest holder above it. One started inside that terminal which does not answer makes it `busy`, never the terminal further
/// out. A live caller stays the caller, wherever the process runs; one in no terminal stays as it was.
/// SF-261217-03: a say with `quiet_ms` goes only when nothing was typed into the terminal for that long; the run looks.
#[tokio::test]
async fn a_quiet_say_waits_for_the_keys_to_stop() {
    let w = Worker::start(None).await;
    let (_win, id) = window(&w, "quiet", CAT).await;
    let quiet = |text: &str| {
        let mut v = say(None, &id, text, None);
        v["quiet_ms"] = json!(60_000);
        v
    };
    let v = one(&w, say(None, &id, "a", None)).await;
    assert_eq!(v["ok"], true, "{v}");
    let v = one(&w, quiet("b")).await;
    assert_eq!(v["error"], "typed", "{v}");
    let v = one(&w, say(None, &id, "c", None)).await;
    assert_eq!(v["ok"], true, "{v}");
    let page = one(&w, json!({"op": "read", "term": id})).await;
    let text = page["text"].as_str().unwrap_or_default();
    assert!(text.contains('a') && text.contains('c') && !text.contains('b'), "{page}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn a_stale_caller_is_the_terminal_its_process_runs_in() {
    let w = Worker::start(None).await;
    let (first, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (mut kid_win, kid) = child(&w, "kid", CAT, &boss, "boss").await;
    drop(first);
    wait_gone(&w, &boss).await;
    // Opened again under its name, with a shell that runs a sleep: two levels below its holder.
    let again_win = Window::start(&w.pty_dir(), &["--name", "boss", "--", "/bin/sh", "-c", "sleep 30; true"]);
    let again = id_of(&w.pty_dir(), "boss").await;
    let shell = first_child(again_win.pid() as i32).await;
    let sleep = first_child(shell).await;
    let from = |mut req: Value, pid: i32| {
        req["caller_pid"] = json!(pid);
        req
    };
    let find = |pid: Option<i32>| json!({"op": "find", "term": boss, "caller_pid": pid});
    // A holder its shell started that does not answer: the sleep runs in that one.
    let sock = w.pty_dir().join(format!("pty/{shell}.sock"));
    let silent = tokio::net::UnixListener::bind(&sock).unwrap();
    let busy = json!({"error": "busy"});
    assert_eq!(one(&w, json!({"op": "whose", "pid": sleep})).await, busy);
    assert_eq!(one(&w, from(end_own(Some(&boss), &kid), sleep)).await, busy);
    assert_eq!(one(&w, find(Some(sleep))).await, busy);
    drop(silent);
    // Its file left behind is no holder.
    assert_eq!(one(&w, json!({"op": "whose", "pid": sleep})).await, json!({"ok": true, "term": again, "name": "boss", "risk": false}));
    std::fs::remove_file(&sock).unwrap();
    // Without the process, or one in no terminal: as before.
    let no_caller = json!({"error": "no caller", "term": kid});
    assert_eq!(one(&w, end_own(Some(&boss), &kid)).await, no_caller);
    assert_eq!(one(&w, from(end_own(Some(&boss), &kid), std::process::id() as i32)).await, no_caller);
    assert_eq!(one(&w, find(None)).await, json!({"error": "not found"}));
    // A live caller stays the caller.
    assert_eq!(one(&w, from(end_own(Some(&other), &kid), sleep)).await, json!({"error": "not own", "term": kid}));
    // For another device's command, the terminal it runs in.
    let found = one(&w, find(Some(sleep))).await;
    assert_eq!((&found["ok"], &found["term"], &found["name"]), (&json!(true), &json!(again), &json!("boss")));
    // The one opened again under the name of the one that opened it: its own; the answer says whose it was.
    assert_eq!(one(&w, from(end_own(Some(&boss), &kid), sleep)).await, json!({"ok": true, "term": kid, "caller": again}));
    kid_win.wait_exit();
    drop(again_win);
    w.stop().await;
}

#[tokio::test]
async fn end_reaches_holder() {
    let w = Worker::start(None).await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "t").await;
    let id = only_id(&w).await;
    assert_eq!(w.ask(json!({"op": "end", "term": id})).await, [json!({"ok": true})]);
    let end = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let v = w.ask(json!({"op": "list"})).await;
        if v[0]["terms"].as_array().unwrap().is_empty() {
            break;
        }
        assert!(std::time::Instant::now() < end, "the session stayed: {v:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    w.stop().await;
}

/// A launcher that keeps a copy of the `.command` file it was given and starts nothing.
async fn recording_worker() -> (Worker, std::path::PathBuf) {
    let dir = short_dir();
    let script = dir.path().join("rec.sh");
    let copy = dir.path().join("body.txt");
    std::fs::write(&script, format!("#!/bin/sh\ncp \"$2\" '{}'\n", copy.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    (Worker::start_with(dir, None, None, Some(&script)).await, copy)
}

/// Opens beside the session `t` started with `cwd`; the `.command` body the launcher got.
async fn body_of_open_from(cwd: &Path, remove_after_start: bool) -> String {
    let (w, copy) = recording_worker().await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--cwd", &cwd.to_string_lossy(), "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "t").await;
    let id = only_id(&w).await;
    // The foreground program's directory shows a moment after the start.
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while pty::wait_status(&w.pty_dir(), "t").await.cwd.is_none() && std::time::Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    if remove_after_start {
        std::fs::remove_dir_all(cwd).unwrap();
    }
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": id})).await;
    // The recording launcher starts nothing, so the open ends unstarted: that is not what is tested here.
    assert!(r[0].get("error").is_some(), "{r:?}");
    let body = std::fs::read_to_string(&copy).unwrap();
    w.stop().await;
    body
}

#[tokio::test]
async fn open_passes_cwd_from_source() {
    let d = short_dir();
    let real = d.path().canonicalize().unwrap();
    let body = body_of_open_from(&real, false).await;
    assert!(body.contains(&format!("--cwd '{}'", real.display())), "{body}");
}

#[tokio::test]
async fn open_from_missing_cwd_still_opens_without_cwd() {
    let d = short_dir();
    let real = d.path().canonicalize().unwrap();
    let body = body_of_open_from(&real, true).await;
    assert!(!body.contains("--cwd"), "{body}");
    assert!(body.contains(" run --dir "), "{body}");
}

#[tokio::test]
async fn open_from_an_unknown_session_opens_normally() {
    let (w, copy) = recording_worker().await;
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "term:pty:0123456789abcdef"})).await;
    assert!(r[0].get("error").is_some());
    let body = std::fs::read_to_string(&copy).unwrap();
    assert!(!body.contains("--cwd"), "{body}");
    w.stop().await;
}

// ---- Restoring saved terminals, and 新建 from the last one ----

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// Writes the snapshot of terminal `key` called `name`, as its holder would have.
fn write_snap(dir: &Path, key: &str, name: &str, shell: &str, cwd: Option<&Path>, started: u64, saved: u64) {
    let s = rapp_term::pty::saved::Snapshot {
        v: 1,
        key: key.into(),
        name: name.into(),
        shell: shell.into(),
        cwd: cwd.map(|c| c.to_string_lossy().into_owned()),
        started,
        saved,
        ..Default::default()
    };
    rapp_term::pty::saved::write(dir, &s).unwrap();
}

/// A launcher that keeps the `n`th `.command` file it is given as `body-<n>.txt` and the tty it is asked to open
/// beside as `tty-<n>.txt`; then, with `run`, runs the file in a pty of its own as a window would. Call `fail` fails.
async fn logging_worker(run: bool, fail: Option<u32>) -> (Worker, std::path::PathBuf) {
    let dir = short_dir();
    let log = dir.path().join("log");
    std::fs::create_dir(&log).unwrap();
    let script = dir.path().join("launch.sh");
    let start = if !run {
        ""
    } else if cfg!(target_os = "linux") {
        "export RAPP_TEST_COMMAND_FILE=\"$2\"\nsleep 20 | script -q -c 'exec sh \"$RAPP_TEST_COMMAND_FILE\"' /dev/null >/dev/null 2>&1 &\n"
    } else {
        "sleep 20 | script -q /dev/null sh \"$2\" >/dev/null 2>&1 &\n"
    };
    let fail = fail.map_or(String::new(), |n| format!("[ \"$n\" = {n} ] && exit 1\n"));
    let body = format!(
        "#!/bin/sh\nd='{}'\nn=$(( $(cat \"$d/n\" 2>/dev/null || echo 0) + 1 ))\necho $n > \"$d/n\"\n\
         cp \"$2\" \"$d/body-$n.txt\"\nprintf '%s' \"$3\" > \"$d/tty-$n.txt\"\n{fail}{start}",
        log.display()
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    (Worker::start_with(dir, None, None, Some(&script)).await, log)
}

/// How many times the logging launcher ran, and the `.command` file and tty of its `n`th run.
fn launches(log: &Path) -> u32 {
    std::fs::read_to_string(log.join("n")).map_or(0, |s| s.trim().parse().unwrap())
}
fn body(log: &Path, n: u32) -> String {
    std::fs::read_to_string(log.join(format!("body-{n}.txt"))).unwrap()
}
fn tty(log: &Path, n: u32) -> String {
    std::fs::read_to_string(log.join(format!("tty-{n}.txt"))).unwrap()
}

/// Hangs up every holder in `dir`.
async fn end_all(dir: &Path) {
    let token = rapp_term::pty::local::token(dir).unwrap();
    for s in rapp_term::pty::local::scan(dir, &token).await {
        unsafe { libc::kill(s.pid as i32, libc::SIGTERM) };
    }
}

/// A directory that exists, by its real path.
fn real_dir() -> (tempfile::TempDir, String) {
    let d = short_dir();
    let p = d.path().canonicalize().unwrap().to_string_lossy().into_owned();
    (d, p)
}

/// Waits until the holder called `name` reports a directory.
async fn wait_cwd(dir: &Path, name: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while pty::wait_status(dir, name).await.cwd.is_none() {
        assert!(Instant::now() < end, "{name} never reported a directory");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

const K1: &str = "00000000000000a1";
const K2: &str = "00000000000000a2";
const K3: &str = "00000000000000a3";

#[tokio::test]
async fn restore_opens_in_started_order_as_tabs() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_a, a) = real_dir();
    let (_b, b) = real_dir();
    let now = now_secs();
    // Written newest first: the order is the start order, not the files'.
    write_snap(&dir, K2, "r2", &shell, Some(Path::new(&b)), now - 100, now - 5);
    write_snap(&dir, K1, "r1", &shell, Some(Path::new(&a)), now - 200, now - 50);
    let list = &w.ask(json!({"op": "list"})).await[0];
    let keys: Vec<_> = list["hosts"][0]["saved"].as_array().unwrap().iter().map(|s| s["key"].clone()).collect();
    assert_eq!(keys, [json!(K1), json!(K2)], "{list}");
    assert!(!list.to_string().contains(&a), "{list}");
    let r = w.ask(json!({"op": "restore"})).await;
    assert_eq!(r, [json!({"ok": true, "ids": [format!("term:pty:{K1}"), format!("term:pty:{K2}")]})]);
    assert_eq!(launches(&log), 2);
    assert!(body(&log, 1).contains(&format!("--restore '{K1}' --cwd '{a}' -- '{shell}' -l")), "{}", body(&log, 1));
    assert!(body(&log, 2).contains(&format!("--restore '{K2}' --cwd '{b}' -- '{shell}' -l")), "{}", body(&log, 2));
    // The first opens a window; the second goes in a tab beside it.
    let first = pty::wait_status(&dir, "r1").await;
    assert_eq!(tty(&log, 1), "");
    assert_eq!(Some(tty(&log, 2)), first.tty, "the second opens beside the first");
    // Both are alive now: nothing is left to restore.
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert!(list["hosts"][0].get("saved").is_none(), "{list}");
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn restore_with_missing_cwd_and_shell() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let now = now_secs();
    write_snap(&dir, K1, "r1", "/no/such/sh", Some(Path::new("/no/such/dir")), now - 100, now - 5);
    let r = w.ask(json!({"op": "restore", "keys": [K1], "app": "Warp"})).await;
    assert_eq!(r, [json!({"ok": true, "ids": [format!("term:pty:{K1}")]})]);
    let body = body(&log, 1);
    assert!(!body.contains("--cwd") && body.contains(&format!("--restore '{K1}' -- '{shell}' -l")), "{body}");
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn restore_stops_at_first_failure() {
    let (w, log) = logging_worker(true, Some(2)).await;
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let now = now_secs();
    for (i, k) in [K1, K2, K3].iter().enumerate() {
        write_snap(&dir, k, &format!("r{i}"), &shell, None, now - 100 + i as u64, now - 5);
    }
    let r = w.ask(json!({"op": "restore"})).await;
    assert_eq!(r.len(), 1, "{r:?}");
    assert!(r[0]["error"].is_string() && r[0].get("ok").is_none(), "{r:?}");
    assert_eq!(r[0]["ids"], json!([format!("term:pty:{K1}")]));
    assert_eq!(launches(&log), 2, "the third is not tried");
    assert!(rapp_term::pty::saved::read(&dir, K2).is_some() && rapp_term::pty::saved::read(&dir, K3).is_some());
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn restore_skips_keys_that_came_alive() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let now = now_secs();
    write_snap(&dir, K1, "r1", &shell, None, now - 100, now - 5);
    write_snap(&dir, K2, "r2", &shell, None, now - 90, now - 5);
    // K2 is alive again, started by hand.
    let _win = Window::start(&dir, &["--restore", K2, "--", "/bin/cat"]);
    assert_eq!(pty::wait_status(&dir, "r2").await.key.as_deref(), Some(K2));
    let r = w.ask(json!({"op": "restore", "keys": [K2, "../../etc/x"]})).await;
    assert_eq!(r, [json!({"ok": true, "ids": []})]);
    assert_eq!(launches(&log), 0);
    // Two restores of K1 at once (a double tap): it opens once.
    let req = json!({"op": "restore", "keys": [K1]});
    let (mut a, mut b) = (w.connect(&req, TOKEN).await, w.connect(&req, TOKEN).await);
    let (ra, rb) = (a.line(Duration::from_secs(15)).await.unwrap(), b.line(Duration::from_secs(15)).await.unwrap());
    let mut ids = [ra["ids"].as_array().unwrap().len(), rb["ids"].as_array().unwrap().len()];
    ids.sort();
    assert_eq!(ids, [0, 1], "{ra} {rb}");
    assert_eq!(launches(&log), 1);
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn forget_clears_only_restorable() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let now = now_secs();
    write_snap(&dir, K1, "r1", "/bin/sh", None, now - 100, now - 5);
    write_snap(&dir, K2, "r2", "/bin/sh", None, now - 90, now - 5);
    let _win = Window::start(&dir, &["--restore", K2, "--", "/bin/cat"]);
    pty::wait_status(&dir, "r2").await;
    let saved = &w.ask(json!({"op": "saved"})).await[0];
    assert_eq!(saved["ok"], true);
    assert_eq!(saved["saved"].as_array().unwrap().iter().map(|s| s["key"].clone()).collect::<Vec<_>>(), [json!(K1)]);
    assert_eq!(w.ask(json!({"op": "forget", "keys": [K2, "../x"]})).await, [json!({"ok": true, "forgot": 0})]);
    assert_eq!(w.ask(json!({"op": "forget"})).await, [json!({"ok": true, "forgot": 1})]);
    assert!(rapp_term::pty::saved::read(&dir, K1).unwrap().cleared, "it stays, and is not offered");
    assert!(!rapp_term::pty::saved::read(&dir, K2).unwrap().cleared);
    assert_eq!(w.ask(json!({"op": "saved"})).await, [json!({"ok": true, "saved": []})]);
    w.stop().await;
}

/// What the user ended is history: no list offers it, and no `forget` touches it.
#[tokio::test]
async fn an_ended_terminal_is_not_offered_and_stays() {
    use rapp_term::pty::{hist, saved};
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_snap(&dir, K1, "r1", "/bin/sh", None, now_secs() - 100, now_secs() - 5);
    let (mut win, id) = window(&w, "t", CAT).await;
    let key = id.strip_prefix("term:pty:").unwrap();
    win.type_in(b"\x04");
    win.wait_exit();
    wait_gone(&w, &id).await;
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(list["hosts"][0]["saved"].as_array().unwrap().iter().map(|s| s["key"].clone()).collect::<Vec<_>>(), [json!(K1)]);
    assert_eq!(w.ask(json!({"op": "restore", "keys": [key]})).await[0]["ids"], json!([]));
    assert_eq!(w.ask(json!({"op": "forget"})).await, [json!({"ok": true, "forgot": 1})]);
    assert!(saved::read(&dir, K1).unwrap().cleared);
    assert_eq!(w.ask(json!({"op": "forget", "keys": [key]})).await, [json!({"ok": true, "forgot": 0})]);
    assert!(!saved::read(&dir, key).unwrap().cleared && hist::path(&dir, key).exists());
    w.stop().await;
}

/// 「全部清掉」 sends the keys its dialog was opened with. One of them has been restored since, and ended by the user.
#[tokio::test]
async fn forgetting_a_stale_key_leaves_what_became_of_it() {
    use rapp_term::pty::{hist, saved};
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    for (k, name) in [(K1, "r1"), (K2, "r2")] {
        write_snap(&dir, k, name, "/bin/sh", None, now_secs() - 100, now_secs() - 5);
    }
    let list = &w.ask(json!({"op": "list"})).await[0];
    let keys: Vec<Value> = list["hosts"][0]["saved"].as_array().unwrap().iter().map(|s| s["key"].clone()).collect();
    assert_eq!(keys, [K1, K2]);
    let mut win = Window::start(&dir, &["--restore", K1, "--", "/bin/cat"]);
    pty::wait_status(&dir, "r1").await;
    win.type_in(b"\x04");
    win.wait_exit();
    let timeline = || std::fs::read_to_string(hist::path(&dir, K1)).unwrap();
    let (before, told) = (saved::read(&dir, K1), timeline());
    assert!(told.contains("exited"), "{told}");
    assert_eq!(before.as_ref().unwrap().end.as_ref().unwrap().how, "exited");
    assert_eq!(w.ask(json!({"op": "forget", "keys": keys})).await, [json!({"ok": true, "forgot": 1})]);
    assert_eq!(saved::read(&dir, K1), before);
    assert_eq!(timeline(), told);
    assert!(saved::read(&dir, K2).unwrap().cleared);
    w.stop().await;
}

/// One restored by hand has the name lock until its socket answers, and writes its snapshot only then. `forget` waits for it
/// and looks afterwards; nothing else waits.
#[tokio::test]
async fn forget_waits_for_a_terminal_that_is_starting() {
    use rapp_term::pty::{local, saved};
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    for (k, name) in [(K1, "r1"), (K2, "r2")] {
        write_snap(&dir, k, name, "/bin/sh", None, now_secs() - 100, now_secs() - 5);
    }
    let lock = local::name_lock(&dir).unwrap();
    let mut c = w.connect(&json!({"op": "forget"}), TOKEN).await;
    assert!(timeout(Duration::from_millis(500), c.lines.next_line()).await.is_err(), "it did not wait");
    let t = Instant::now();
    assert_eq!(w.ask(json!({"op": "list"})).await[0]["hosts"][0]["saved"].as_array().unwrap().len(), 2);
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    let (_task, _asked) = fake_holder(&w, json!({"key": K1}), |_| None);
    drop(lock);
    assert_eq!(c.line(WAIT).await, Some(json!({"ok": true, "forgot": 1})));
    assert!(!saved::read(&dir, K1).unwrap().cleared && saved::read(&dir, K2).unwrap().cleared);
    w.stop().await;
}

/// Whoever has the lock is stuck.
#[tokio::test]
async fn forget_gives_up_on_a_stuck_lock() {
    use rapp_term::pty::{local, saved};
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_snap(&dir, K1, "r1", "/bin/sh", None, now_secs() - 100, now_secs() - 5);
    let _lock = local::name_lock(&dir).unwrap();
    assert_eq!(one(&w, json!({"op": "forget"})).await, json!({"error": "text terminal busy"}));
    assert!(!saved::read(&dir, K1).unwrap().cleared);
    w.stop().await;
}

/// Its window is on the way: until its holder answers, only the worker knows.
#[tokio::test]
async fn forget_leaves_one_that_is_being_restored() {
    use rapp_term::pty::{hist, saved};
    let d = short_dir();
    let at = d.path().display().to_string();
    let script = launcher(d.path(), &format!(": > '{at}/held'\nwhile [ ! -e '{at}/go' ]; do sleep 0.05; done\n"));
    let w = Worker::start_with(d, None, None, Some(&script)).await;
    let dir = w.pty_dir();
    for (k, name) in [(K1, "r1"), (K2, "r2")] {
        write_snap(&dir, k, name, "/bin/sh", None, now_secs() - 100, now_secs() - 5);
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        std::fs::write(hist::path(&dir, k), "{}\n").unwrap();
    }
    let before = saved::read(&dir, K1);
    let mut c = w.connect(&json!({"op": "restore", "keys": [K1]}), TOKEN).await;
    let end = Instant::now() + WAIT;
    while !Path::new(&at).join("held").exists() {
        assert!(Instant::now() < end, "the launcher never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(w.ask(json!({"op": "forget", "keys": [K1]})).await, [json!({"ok": true, "forgot": 0})]);
    assert_eq!(w.ask(json!({"op": "forget"})).await, [json!({"ok": true, "forgot": 1})]);
    assert_eq!(saved::read(&dir, K1), before);
    assert!(hist::path(&dir, K1).exists() && saved::read(&dir, K2).unwrap().cleared);
    std::fs::write(Path::new(&at).join("go"), "").unwrap();
    assert_eq!(c.line(Duration::from_secs(15)).await.unwrap(), json!({"ok": true, "ids": [format!("term:pty:{K1}")]}));
    assert_eq!(pty::wait_status(&dir, "r1").await.key.as_deref(), Some(K1));
    // Once it has ended by a signal it is like any other.
    end_all(&dir).await;
    wait_gone(&w, &format!("term:pty:{K1}")).await;
    assert_eq!(w.ask(json!({"op": "forget", "keys": [K1]})).await, [json!({"ok": true, "forgot": 1})]);
    assert!(saved::read(&dir, K1).unwrap().cleared);
    w.stop().await;
}

/// Those to restore go in the one line first.
#[tokio::test]
async fn many_to_restore_leave_room_for_the_live_ones() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    let mut live = Vec::new();
    for n in 1..=20u32 {
        let (pid, key) = (4_000_000 + n, format!("{:016x}", 0xb00 + n));
        let l = tokio::net::UnixListener::bind(dir.join(format!("pty/{pid}.sock"))).unwrap();
        let st = json!({"v": 2, "name": format!("live{n}"), "command": "zsh -l", "cols": 80, "rows": 24, "activity": 5, "viewers": 0,
            "pid": pid, "key": key, "reply": true});
        let token = token.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let _ = rapp_term::pty::local::read_head(&mut BufReader::new(&mut s), &token).await;
                let _ = s.write_all(format!("{st}\n").as_bytes()).await;
            }
        });
        live.push(format!("term:pty:{key}"));
    }
    // All of them would be more than a line holds.
    let now = now_secs();
    for n in 0..300u64 {
        let s = json!({"v": 1, "key": format!("{:016x}", 0x1000 + n), "name": "n".repeat(200), "started": n, "saved": now - n});
        std::fs::write(dir.join(format!("saved/{:016x}.json", 0x1000 + n)), s.to_string()).unwrap();
    }
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(list["hosts"][0]["saved"].as_array().unwrap().len(), 50);
    let missing: Vec<_> = live.iter().filter(|id| row(list, id).is_none()).collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(std::fs::read_dir(dir.join("saved")).unwrap().count(), 300);
    w.stop().await;
}

#[tokio::test]
async fn restore_forget_and_saved_are_off_with_terminals() {
    let w = Worker::start(Some(r#"{"allow":false}"#)).await;
    let off = json!({"error": "terminal sessions are off"});
    for op in ["restore", "forget", "saved"] {
        assert_eq!(w.ask(json!({"op": op})).await, std::slice::from_ref(&off), "{op}");
    }
    w.stop().await;
}

#[tokio::test]
async fn open_from_last_picks_most_recent_input() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let (_a, a) = real_dir();
    let (_b, b) = real_dir();
    let mut win_a = Window::start(&dir, &["--name", "a", "--cwd", &a, "--", "/bin/cat"]);
    wait_cwd(&dir, "a").await;
    win_a.type_in(b"x");
    let end = Instant::now() + WAIT;
    while pty::wait_status(&dir, "a").await.input == 0 {
        assert!(Instant::now() < end, "the input never showed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // b moves later, but nobody typed in it.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let _win_b = Window::start(&dir, &["--name", "b", "--cwd", &b, "--", "/bin/cat"]);
    wait_cwd(&dir, "b").await;
    let st_a = pty::wait_status(&dir, "a").await;
    assert!(pty::wait_status(&dir, "b").await.activity > st_a.activity);
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "last"})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    let body = body(&log, 1);
    assert!(body.contains(&format!("--cwd '{a}'")) && !body.contains("--restore"), "{body}");
    assert_eq!(Some(tty(&log, 1)), st_a.tty);
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn open_from_last_falls_back_to_newest_snapshot_cwd() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_a, a) = real_dir();
    let (_b, b) = real_dir();
    let (_c, c) = real_dir();
    let now = now_secs();
    // Saved last: b, though a started later.
    write_snap(&dir, K1, "r1", "/no/such/sh", Some(Path::new(&a)), now - 200, now - 100);
    write_snap(&dir, K2, "r2", "/no/such/sh", Some(Path::new(&b)), now - 3000, now - 50);
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "last"})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    let body1 = body(&log, 1);
    assert!(body1.contains(&format!("--cwd '{b}' -- '{shell}' -l")) && !body1.contains("--restore"), "{body1}");
    assert_eq!(tty(&log, 1), "");
    // Both snapshots stay restorable.
    assert!(rapp_term::pty::saved::read(&dir, K1).is_some() && rapp_term::pty::saved::read(&dir, K2).is_some());
    end_all(&dir).await;
    w.stop().await;
    // The newest snapshot's directory is gone: home, not the older one's.
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    write_snap(&dir, K2, "r2", "/no/such/sh", Some(Path::new(&b)), now - 3000, now - 50);
    write_snap(&dir, K3, "r3", "/no/such/sh", Some(Path::new(&c)), now - 10, now - 1);
    drop(_c);
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "last"})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    assert!(!body(&log, 1).contains("--cwd"), "{}", body(&log, 1));
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn open_from_last_with_nothing_opens_home() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "last"})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    let body = body(&log, 1);
    assert!(!body.contains("--cwd") && !body.contains("--restore"), "{body}");
    assert_eq!(tty(&log, 1), "");
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn open_with_shell_and_from_uses_request_shell_and_source_cwd() {
    let (w, log) = logging_worker(true, None).await;
    let dir = w.pty_dir();
    let list = &w.ask(json!({"op": "list"})).await[0];
    let shells = list["hosts"][0]["shells"].as_array().unwrap().clone();
    let default = shells.iter().find(|s| s["default"] == true).unwrap()["path"].as_str().unwrap().to_string();
    let Some(other) = shells.iter().find(|s| s["default"] != true).map(|s| s["path"].as_str().unwrap().to_string())
    else {
        eprintln!("only one shell installed: nothing to tell apart");
        w.stop().await;
        return;
    };
    let (_a, a) = real_dir();
    let _win = Window::start(&dir, &["--name", "s", "--cwd", &a, "--", &default]);
    wait_cwd(&dir, "s").await;
    let r = w.ask(json!({"op": "open", "app": "Terminal", "from": "last", "shell": other})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    let body = body(&log, 1);
    assert!(body.contains(&format!("--cwd '{a}' -- '{other}' -l")), "{body}");
    end_all(&dir).await;
    w.stop().await;
}

/// A worker whose launcher, asked `--front <tty>`, writes the tty to `front.txt` (and its argument count to
/// `argc.txt`) and fails while `front-fail` is there.
async fn front_worker() -> (Worker, std::path::PathBuf) {
    let dir = short_dir();
    let log = dir.path().join("log");
    std::fs::create_dir(&log).unwrap();
    let script = dir.path().join("launch.sh");
    let body = format!(
        "#!/bin/sh\nd='{}'\n[ \"$1\" = --front ] || exit 1\nprintf '%s' \"$2\" > \"$d/front.txt\"\nprintf '%s' \"$#\" > \"$d/argc.txt\"\n\
         [ -e \"$d/front-fail\" ] && exit 1\nexit 0\n",
        log.display()
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    (Worker::start_with(dir, None, None, Some(&script)).await, log)
}

/// The reset asked for on the host itself: no console views the terminal.
#[tokio::test]
async fn reset_sends_the_window_home() {
    let w = Worker::start(None).await;
    let (win, id) = window(&w, "t", &["/bin/cat"]).await;
    assert_eq!(one(&w, json!({"op": "reset", "term": id})).await, json!({"ok": true}));
    win.wait_output("\x1b[3;0;0t\x1b[8;24;80t");
    assert_eq!(one(&w, json!({"op": "reset", "term": "term:pty:nobody"})).await, json!({"error": "not-found"}));
    w.stop().await;
}

#[tokio::test]
async fn front_raises_the_holders_tty() {
    let (w, log) = front_worker().await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    assert_eq!(w.ask(json!({"op": "front", "term": id})).await, [json!({"ok": true})]);
    let tty = pty::wait_status(&w.pty_dir(), "t").await.tty.expect("a window has a tty");
    assert_eq!(std::fs::read_to_string(log.join("front.txt")).unwrap(), tty);
    w.stop().await;
}

#[tokio::test]
async fn front_of_a_ghostty_tab_still_asks_the_test_launcher_for_its_tty() {
    let (w, log) = front_worker().await;
    let _win = Window::start_env(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"], &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let id = id_of(&w.pty_dir(), "t").await;
    let st = pty::wait_status(&w.pty_dir(), "t").await;
    assert_eq!(st.term_program.as_deref(), Some("ghostty"));
    assert_eq!(w.ask(json!({"op": "front", "term": id})).await, [json!({"ok": true})]);
    assert_eq!(std::fs::read_to_string(log.join("front.txt")).unwrap(), st.tty.expect("a window has a tty"));
    assert_eq!(std::fs::read_to_string(log.join("argc.txt")).unwrap(), "2", "exactly `--front <tty>`");
    w.stop().await;
}

#[tokio::test]
async fn front_of_an_unknown_term_is_not_found() {
    let (w, log) = front_worker().await;
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    let key = id.trim_start_matches("term:pty:").to_string();
    for term in ["term:pty:nope".to_string(), format!("term:tmux:{key}"), format!("term:pty@srv:{key}"), "x".into()] {
        assert_eq!(w.ask(json!({"op": "front", "term": term})).await, [json!({"error": "not-found"})], "{term}");
    }
    assert!(!log.join("front.txt").exists(), "no launcher ran");
    w.stop().await;
}

#[tokio::test]
async fn front_that_finds_no_tab_is_not_found() {
    let (w, log) = front_worker().await;
    std::fs::write(log.join("front-fail"), "").unwrap();
    let _win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    assert_eq!(w.ask(json!({"op": "front", "term": id})).await, [json!({"error": "not-found"})]);
    assert!(log.join("front.txt").exists(), "the launcher was asked");
    w.stop().await;
}

#[tokio::test]
async fn front_with_terminals_off_is_refused() {
    let w = Worker::start(Some(r#"{"allow":false}"#)).await;
    let v = w.ask(json!({"op": "front", "term": "term:pty:x"})).await;
    assert!(v[0]["error"].is_string() && v[0]["error"] != "not-found", "{v:?}");
    w.stop().await;
}

/// A reply goes through serve to the run with no view; the session row says it takes one.
#[tokio::test]
async fn reply_reaches_the_program_with_no_view() {
    let w = Worker::start(None).await;
    let win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    let l = w.ask(json!({"op": "list"})).await;
    assert_eq!(l[0]["terms"][0]["reply"], true, "{l:?}");
    let r = w.ask(json!({"op": "reply", "term": id, "text": "secret-word-3", "enter": true})).await;
    assert_eq!(r, [json!({"ok": true})]);
    win.wait_output("secret-word-3\r\n");
    // No status yet, so any seq is stale.
    let r = w.ask(json!({"op": "reply", "term": id, "seq": 1, "keys": ["Enter"]})).await;
    assert_eq!(r, [json!({"error": "changed"})]);
    let r = w.ask(json!({"op": "reply", "term": "term:pty:0123456789abcdef", "keys": ["Enter"]})).await;
    assert_eq!(r, [json!({"error": "no such text terminal"})]);
    assert!(!win.output().contains("\x1b[8;"));
    let (rest, err, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("secret-word-3")) && !err.contains("secret-word-3"), "{rest:?} {err}");
}

/// A service that gave up on a reply closes the connection; with the run still being looked for, nothing is sent.
#[tokio::test]
async fn a_reply_whose_asker_left_is_not_sent() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    // A holder that takes 300 ms to say its status, and notes what it is asked.
    let pid = std::process::id();
    let l = tokio::net::UnixListener::bind(dir.join(format!("pty/{pid}.sock"))).unwrap();
    let (asked, mut ops) = tokio::sync::mpsc::unbounded_channel();
    let holder = tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let (token, asked) = (token.clone(), asked.clone());
            tokio::spawn(async move {
                let (r, mut w) = s.split();
                let Ok(head) = rapp_term::pty::local::read_head(&mut BufReader::new(r), &token).await else { return };
                asked.send(head.op.clone()).unwrap();
                let answer = match head.op.as_str() {
                    "status" => {
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        json!({"v": 2, "name": "slow", "command": "sh", "cols": 80, "rows": 24, "activity": 5,
                            "viewers": 0, "pid": pid, "key": "0123456789abcdef", "reply": true})
                    }
                    _ => json!({"ok": true}),
                };
                let _ = w.write_all(format!("{answer}\n").as_bytes()).await;
            });
        }
    });
    let req = json!({"op": "reply", "term": "term:pty:0123456789abcdef", "text": "x", "enter": true});
    // Who waits is served.
    assert_eq!(w.ask(req.clone()).await, [json!({"ok": true})]);
    assert_eq!((ops.recv().await.as_deref(), ops.recv().await.as_deref()), (Some("status"), Some("reply")));
    let asker = w.connect(&req, TOKEN).await;
    assert_eq!(timeout(WAIT, ops.recv()).await.unwrap().as_deref(), Some("status"));
    drop(asker);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(ops.try_recv().is_err(), "sent after the asker left");
    holder.abort();
    w.stop().await;
}

/// Neither the words nor the session id reach any log line.
#[tokio::test]
async fn reply_text_not_logged() {
    let w = Worker::start(None).await;
    let win = Window::start(&w.pty_dir(), &["--name", "t", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "t").await;
    let key = id.strip_prefix("term:pty:").unwrap().to_string();
    for req in [
        json!({"op": "reply", "term": id, "text": "hush-phrase-91", "enter": true}),
        json!({"op": "reply", "term": id, "seq": 9, "text": "hush-phrase-92"}),
        json!({"op": "reply", "term": id, "keys": ["Nope-Nope"], "text": "hush-phrase-93"}),
    ] {
        w.ask(req).await;
    }
    win.wait_output("hush-phrase-91");
    let (rest, err, _) = w.stop().await;
    // The only stdout lines are serve's own status lines (none carry the text or the id).
    for bad in ["hush-phrase", key.as_str()] {
        assert!(!err.contains(bad), "{err}");
        assert!(!rest.iter().any(|l| l.contains(bad)), "{rest:?}");
    }
}

// ---- The service's own terminal: opened by name, found by name, typed into only at an empty prompt ----

/// A launcher in `dir` whose windows have a home of their own (`dir/home`), so the shell in them reads known startup files;
/// `first` is done before the window opens. A window's input is held open for 40 s, or until it ends. `launched/` keeps the
/// last `.command` file, and the app, the tty to open beside and whether the app stays where it is. A shell that ends
/// after its test writes nothing: no history, and none of what macOS saves for a shell in Terminal.
fn launcher(dir: &Path, first: &str) -> std::path::PathBuf {
    let home = dir.join("home");
    std::fs::create_dir(&home).unwrap();
    for f in [".zshrc", ".bash_profile"] {
        std::fs::write(home.join(f), "PS1='$ '\nHISTFILE=\n").unwrap();
    }
    let log = dir.join("launched");
    std::fs::create_dir(&log).unwrap();
    let script = dir.join("launch.sh");
    let window = if cfg!(target_os = "linux") {
        "RAPP_TEST_COMMAND_FILE=\"$2\" script -q -c 'exec sh \"$RAPP_TEST_COMMAND_FILE\"' /dev/null"
    } else {
        "script -q /dev/null sh \"$2\""
    };
    let body = format!(
        "#!/bin/sh\nunset ZDOTDIR RAPP_ZDOTDIR TERM_PROGRAM\nexport HOME='{}'\nl='{}'\n{first}cp \"$2\" \"$l/body.txt\"\n\
         printf '%s|%s|%s' \"$1\" \"$3\" \"$RAPP_LAUNCH_BACKGROUND\" > \"$l/args.txt\"\n: > \"$l/$$\"\n\
         {{ sleep 40 & echo $! > \"$l/$$\"; wait; }} 2>/dev/null |\n\
         {{ {window} 3<&-; kill $(cat <&3); }} 3< \"$l/$$\" >/dev/null 2>&1 &\n",
        home.display(),
        log.display()
    );
    std::fs::write(&script, body).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    script
}

/// A worker that opens its windows with [`launcher`].
async fn homed_worker() -> Worker {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    Worker::start_with(dir, None, None, Some(&script)).await
}

/// Asks `named` until its first terminal's `prompt` is `want`; that row.
async fn wait_named(w: &Worker, name: &str, want: bool) -> Value {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let v = w.ask(json!({"op": "named", "name": name})).await;
        if v[0]["terms"][0]["prompt"] == want {
            return v[0]["terms"][0].clone();
        }
        assert!(Instant::now() < end, "prompt never {want}: {v:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn open_named_opens_one_terminal_and_a_prompt_reply_runs_in_it() {
    let w = homed_worker().await;
    let shell = default_shell(&w).await;
    let (_d, cwd) = real_dir();
    let open = json!({"op": "open_named", "name": "it's host", "cwd": cwd});
    let r = w.ask(open.clone()).await;
    let st = pty::wait_status(&w.pty_dir(), "it's host").await;
    let id = format!("term:pty:{}", st.key.clone().unwrap());
    assert_eq!(r, [json!({"id": id})]);
    assert_eq!(st.command, format!("{shell} -l"));
    wait_cwd(&w.pty_dir(), "it's host").await;
    assert_eq!(pty::wait_status(&w.pty_dir(), "it's host").await.cwd.as_deref(), Some(cwd.as_str()));
    // The same name again: nothing is opened.
    assert_eq!(w.ask(open).await, [json!({"error": "name taken"})]);
    assert_eq!(w.ask(json!({"op": "list"})).await[0]["terms"].as_array().unwrap().len(), 1);
    if !["zsh", "bash", "fish"].contains(&shell.rsplit('/').next().unwrap()) {
        eprintln!("note: the default shell here has no hook; the rest of this test is skipped");
        end_all(&w.pty_dir()).await;
        return;
    }
    let row = wait_named(&w, "it's host", true).await;
    assert_eq!((&row["id"], &row["name"], &row["shell"]), (&json!(id), &json!("it's host"), &json!(true)), "{row}");
    assert!(row.get("ps").is_none(), "{row}");
    // Half a line: refused, and not a byte of it goes in.
    let mark = Path::new(&cwd).join("ran");
    let run = json!({"op": "reply", "term": id, "text": "pwd >> ran", "enter": true, "when": "prompt"});
    assert_eq!(w.ask(json!({"op": "reply", "term": id, "text": "ech"})).await, [json!({"ok": true})]);
    assert_eq!(w.ask(run.clone()).await, [json!({"error": "not at an empty prompt"})]);
    assert_eq!(w.ask(json!({"op": "reply", "term": id, "text": "o half > half", "enter": true})).await, [json!({"ok": true})]);
    wait_named(&w, "it's host", true).await;
    assert_eq!(std::fs::read_to_string(Path::new(&cwd).join("half")).unwrap(), "half\n");
    assert!(!mark.exists());
    // An empty line: it runs.
    assert_eq!(w.ask(run).await, [json!({"ok": true})]);
    wait_named(&w, "it's host", true).await;
    assert_eq!(std::fs::read_to_string(&mark).unwrap(), format!("{cwd}\n"));
    end_all(&w.pty_dir()).await;
    let (rest, err, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("ran") || l.contains(&cwd)) && !err.contains(&cwd), "{rest:?} {err}");
}

#[tokio::test]
async fn open_named_refuses_a_bad_name_or_directory() {
    let (w, log) = logging_worker(false, None).await;
    let (_d, cwd) = real_dir();
    // One `run --name` would change is refused too: the terminal would not be found by it.
    for name in ["", "a\nb", "a:b", "a.b"] {
        let r = w.ask(json!({"op": "open_named", "name": name, "cwd": cwd})).await;
        assert_eq!(r, [json!({"error": "invalid name"})], "{name:?}");
    }
    for dir in ["", "tmp", "/no/such/dir", "/bin/sh"] {
        let r = w.ask(json!({"op": "open_named", "name": "host", "cwd": dir})).await;
        assert_eq!(r, [json!({"error": "no such directory"})], "{dir:?}");
    }
    assert_eq!(launches(&log), 0);
    w.stop().await;
}

#[tokio::test]
async fn open_named_and_named_are_off_with_terminals() {
    let w = Worker::start(Some(r#"{"allow":false}"#)).await;
    for req in [json!({"op": "named", "name": "x"}), json!({"op": "open_named", "name": "x", "cwd": "/tmp"})] {
        assert_eq!(w.ask(req).await, [json!({"error": "terminal sessions are off"})]);
    }
    w.stop().await;
}

#[tokio::test]
async fn named_finds_only_the_exact_name() {
    let w = Worker::start(None).await;
    let none = json!({"ok": true, "busy": false, "terms": []});
    assert_eq!(w.ask(json!({"op": "named", "name": "x"})).await, std::slice::from_ref(&none));
    let mut x = Window::start(&w.pty_dir(), &["--name", "x", "--", "/bin/cat"]);
    let id = id_of(&w.pty_dir(), "x").await;
    let _x2 = Window::start(&w.pty_dir(), &["--name", "x", "--", "/bin/cat"]);
    pty::wait_status(&w.pty_dir(), "x-2").await;
    let v = w.ask(json!({"op": "named", "name": "x"})).await;
    let t = v[0]["terms"].as_array().unwrap();
    assert_eq!((t.len(), &t[0]["id"], &t[0]["name"], &t[0]["prompt"]), (1, &json!(id), &json!("x"), &json!(false)), "{v:?}");
    assert_eq!(v[0]["busy"], false);
    // When it was last typed in; not there before.
    assert!(t[0].get("input").is_none(), "{v:?}");
    let before = now_secs();
    x.type_in(b"a");
    let end = Instant::now() + WAIT;
    let input = loop {
        let v = w.ask(json!({"op": "named", "name": "x"})).await;
        if let Some(n) = v[0]["terms"][0].get("input") {
            break n.as_u64().unwrap();
        }
        assert!(Instant::now() < end, "{v:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!((before..=now_secs()).contains(&input), "{input}");
    assert_eq!(w.ask(json!({"op": "named", "name": "X"})).await, [none]);
    w.stop().await;
}

/// With a holder that does not answer, whether the name is taken cannot be told: nothing is opened.
#[tokio::test]
async fn open_named_opens_nothing_while_a_holder_is_silent() {
    let (w, log) = logging_worker(false, None).await;
    let _silent = tokio::net::UnixListener::bind(w.pty_dir().join(format!("pty/{}.sock", std::process::id()))).unwrap();
    let v = w.ask(json!({"op": "named", "name": "host"})).await;
    assert_eq!(v, [json!({"ok": true, "busy": true, "terms": []})]);
    let r = w.ask(json!({"op": "open_named", "name": "host", "cwd": "/tmp"})).await;
    assert_eq!(r, [json!({"error": "text terminal busy"})]);
    assert_eq!(launches(&log), 0);
    w.stop().await;
}

/// A holder that answers, but not with a status (it has another token, or is of a version not understood here), may
/// have the name too. A socket nobody listens on has not.
#[tokio::test]
async fn open_named_opens_nothing_while_a_holder_gives_no_status() {
    let (w, log) = logging_worker(true, None).await;
    let sock = w.pty_dir().join(format!("pty/{}.sock", std::process::id()));
    for answer in ["{\"error\":\"bad token\"}\n", "{\"v\":99}\n", "what?\n", ""] {
        let l = tokio::net::UnixListener::bind(&sock).unwrap();
        let holder = tokio::spawn(async move {
            loop {
                let (s, _) = l.accept().await.unwrap();
                let mut s = BufReader::new(s);
                let mut line = String::new();
                for _ in 0..2 {
                    let _ = s.read_line(&mut line).await;
                }
                let _ = s.write_all(answer.as_bytes()).await;
            }
        });
        let v = w.ask(json!({"op": "named", "name": "host"})).await;
        assert_eq!(v, [json!({"ok": true, "busy": true, "terms": []})], "{answer:?}");
        let r = w.ask(json!({"op": "open_named", "name": "host", "cwd": "/tmp"})).await;
        assert_eq!(r, [json!({"error": "text terminal busy"})], "{answer:?}");
        assert_eq!(launches(&log), 0);
        // For everyone else it is still no terminal, not one that is busy.
        let v = w.ask(json!({"op": "view", "term": "term:pty:fedcba9876543210"})).await;
        assert_eq!(v, [json!({"t": "error", "error": "no such text terminal"})], "{answer:?}");
        holder.abort();
        let _ = holder.await;
        std::fs::remove_file(&sock).unwrap();
    }
    drop(std::os::unix::net::UnixListener::bind(&sock).unwrap());
    assert!(sock.exists());
    let r = w.ask(json!({"op": "open_named", "name": "host", "cwd": "/tmp"})).await;
    assert!(r[0]["id"].is_string(), "{r:?}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn two_open_named_at_once_open_one_terminal() {
    let (w, log) = logging_worker(true, None).await;
    let req = json!({"op": "open_named", "name": "host", "cwd": "/tmp"});
    let (mut a, mut b) = (w.connect(&req, TOKEN).await, w.connect(&req, TOKEN).await);
    let wait = Duration::from_secs(15);
    let (ra, rb) = tokio::join!(a.line(wait), b.line(wait));
    let (ra, rb) = (ra.unwrap(), rb.unwrap());
    let (opened, refused) = if ra.get("id").is_some() { (ra, rb) } else { (rb, ra) };
    assert!(opened["id"].is_string(), "{opened} {refused}");
    assert_eq!(refused, json!({"error": "name taken"}));
    assert_eq!(launches(&log), 1);
    // Nor was a second one opened and found to be called `host-2`.
    let v = w.ask(json!({"op": "list"})).await;
    assert_eq!(terms_of(&v), [opened["id"].as_str().unwrap()], "{v:?}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// A holder from before `when` would send whatever the prompt: it never gets such a reply.
#[tokio::test]
async fn a_prompt_reply_never_reaches_an_old_holder() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    let listener = tokio::net::UnixListener::bind(dir.join("pty/4242.sock")).unwrap();
    let (tx, mut replies) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            let (token, tx) = (token.clone(), tx.clone());
            tokio::spawn(async move {
                let (r, mut w) = s.split();
                let head = rapp_term::pty::local::read_head(&mut BufReader::new(r), &token).await.unwrap();
                let answer = match head.op.as_str() {
                    "status" => json!({"v": 2, "name": "old", "command": "zsh -l", "cols": 80, "rows": 24, "activity": 5,
                        "viewers": 0, "pid": 4242, "key": "0123456789abcdef", "shell": true, "fg": "zsh", "reply": true}),
                    _ => {
                        tx.send(head.op).unwrap();
                        json!({"ok": true})
                    }
                };
                w.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
            });
        }
    });
    let id = "term:pty:0123456789abcdef";
    let v = w.ask(json!({"op": "named", "name": "old"})).await;
    assert_eq!(v[0]["terms"], json!([{"id": id, "name": "old", "fg": "zsh", "shell": true, "prompt": null}]), "{v:?}");
    let r = w.ask(json!({"op": "reply", "term": id, "text": "x", "enter": true, "when": "prompt"})).await;
    assert_eq!(r, [json!({"error": "this window was opened by an older version and cannot take a reply"})]);
    assert!(replies.try_recv().is_err(), "nothing was sent to it");
    // Without the condition it takes one as before; one this build does not know is no request.
    assert_eq!(w.ask(json!({"op": "reply", "term": id, "text": "x"})).await, [json!({"ok": true})]);
    assert_eq!(replies.recv().await.as_deref(), Some("reply"));
    let r = w.ask(json!({"op": "reply", "term": id, "text": "x", "when": "later"})).await;
    assert_eq!(r, [json!({"error": "bad request"})]);
    w.stop().await;
}

// ---- The `rapp term` commands: one place finds a terminal, checks who opened it, opens, says, reads and ends ----

const DEV: &str = "dev1";

/// The one answer to `req`.
async fn one(w: &Worker, req: Value) -> Value {
    let mut v = w.ask_with(req.clone(), TOKEN, Duration::from_secs(40)).await;
    assert_eq!(v.len(), 1, "{req}: {v:?}");
    v.remove(0)
}

/// A command run in the terminal `id`.
fn caller(id: &str) -> Value {
    json!({"dev": DEV, "term": id})
}

fn open_cmd(who: Option<&str>, name: Option<&str>, cwd: &str, argv: &[&str]) -> Value {
    json!({"op": "open_cmd", "here": DEV, "caller": who.map(caller), "name": name, "cwd": cwd, "argv": argv})
}

fn end_own(who: Option<&str>, term: &str) -> Value {
    json!({"op": "end_own", "here": DEV, "caller": who.map(caller), "term": term})
}

fn say(who: Option<&str>, term: &str, text: &str, answer: Option<u64>) -> Value {
    json!({"op": "say", "here": DEV, "caller": who.map(caller), "term": term, "text": text, "enter": true, "keys": [],
        "answer": answer})
}

async fn find(w: &Worker, term: &str) -> Value {
    one(w, json!({"op": "find", "term": term})).await
}

/// A window called `name` running `command`, its id.
async fn window(w: &Worker, name: &str, command: &[&str]) -> (Window, String) {
    let win = Window::start(&w.pty_dir(), &[&["--name", name, "--"], command].concat());
    let id = id_of(&w.pty_dir(), name).await;
    (win, id)
}

/// [`window`] as a command run in the terminal `by`, then called `by_name`, opens it.
async fn child(w: &Worker, name: &str, command: &[&str], by: &str, by_name: &str) -> (Window, String) {
    child_of(w, name, command, DEV, by, by_name).await
}

/// [`child`] of the terminal `by` on the device `dev`.
async fn child_of(w: &Worker, name: &str, command: &[&str], dev: &str, by: &str, by_name: &str) -> (Window, String) {
    let by = json!({"dev": dev, "term": by, "name": by_name}).to_string();
    let args = [&["--name", name, "--"], command].concat();
    let win = Window::start_env(&w.pty_dir(), &args, &[(rapp_term::by::ENV, by)], &[]);
    let id = id_of(&w.pty_dir(), name).await;
    (win, id)
}

/// `req` for a command run in the terminal `term` on the device `dev`, which says that it is called `name` and that the
/// terminal `gone` is.
fn far(mut req: Value, dev: &str, term: &str, name: &str, gone: Option<&str>) -> Value {
    req["caller"] = json!({"dev": dev, "term": term});
    req["far"] = json!({"name": name, "gone": gone});
    req
}

const CAT: &[&str] = &["/bin/cat"];
/// Asks for a permission, then shows what it is sent.
const ASKS: &[&str] = &["/bin/sh", "-c", "printf '\\033]7501;state=blocked:kind=permission\\007'; exec cat"];

/// Waits until `term`'s state is `state`; its number.
async fn wait_st(w: &Worker, term: &str, state: &str) -> u64 {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let v = find(w, term).await;
        if v["st"]["state"] == state {
            return v["st"]["seq"].as_u64().unwrap();
        }
        assert!(Instant::now() < end, "never {state}: {v}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits until `term` is found no more.
async fn wait_gone(w: &Worker, term: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while find(w, term).await != json!({"error": "not found"}) {
        assert!(Instant::now() < end, "{term} stayed");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Whether the default shell here has rApp's hook, without which no command can be typed at its prompt.
async fn hooked(w: &Worker) -> bool {
    let shell = default_shell(w).await;
    let yes = ["zsh", "bash", "fish"].contains(&shell.rsplit('/').next().unwrap());
    if !yes {
        eprintln!("note: the default shell here has no hook; this test is skipped");
    }
    yes
}

#[tokio::test]
async fn open_cmd_tells_the_new_terminals_own_id() {
    let w = homed_worker().await;
    let (_old, old) = window(&w, "w", CAT).await;
    let v = one(&w, open_cmd(None, Some("w"), "/tmp", &[])).await;
    let new = format!("term:pty:{}", pty::wait_status(&w.pty_dir(), "w-2").await.key.unwrap());
    assert_eq!(v, json!({"ok": true, "term": new, "name": "w-2"}));
    assert_ne!(new, old);
    // The name is both's now; their ids are not.
    assert_eq!(find(&w, "w").await, json!({"error": "ambiguous", "ids": [old, new]}));
    for (term, id, name) in [(&old, &old, "w"), (&new, &new, "w-2"), (&"w-2".to_string(), &new, "w-2")] {
        let v = find(&w, term).await;
        assert_eq!((&v["ok"], &v["term"], &v["name"]), (&json!(true), &json!(id), &json!(name)), "{v}");
    }
    for none in ["w-3", "W", "term:pty:0123456789abcdef", "term:x", ""] {
        assert_eq!(find(&w, none).await, json!({"error": "not found"}), "{none}");
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// The command runs in the new terminal's shell, its words as they were given, and is written down nowhere.
#[tokio::test]
async fn open_cmd_runs_its_command() {
    let w = homed_worker().await;
    if !hooked(&w).await {
        return;
    }
    let args = ["--name", "boss", "--", "/bin/cat"];
    let _boss = Window::start_env(&w.pty_dir(), &args, &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let boss = id_of(&w.pty_dir(), "boss").await;
    let (_d, cwd) = real_dir();
    let long = "long ".repeat(400);
    let script = "printf '%s|' \"$@\" > 'out file'";
    let words = ["it's hush-cmd-7", "$HOME", "two\nlines", "\\", &long];
    let argv = [&["/bin/sh", "-c", script, "x"], &words[..]].concat();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &argv)).await;
    assert_eq!((&v["ok"], &v["name"]), (&json!(true), &json!("kid")), "{v}");
    let id = v["term"].as_str().unwrap();
    wait_st(&w, id, "done").await;
    let got = std::fs::read_to_string(Path::new(&cwd).join("out file")).unwrap();
    assert_eq!(got, words.map(|w| format!("{w}|")).concat());
    // Opened beside its opener, in its app, which stays where it is; and it knows its opener.
    let log = w.dir.path().join("launched");
    let opener = pty::wait_status(&w.pty_dir(), "boss").await;
    let told = std::fs::read_to_string(log.join("args.txt")).unwrap();
    assert_eq!(told, format!("Ghostty|{}|1", opener.tty.unwrap()));
    let t = one(&w, json!({"op": "told"})).await;
    assert_eq!((&t["ok"], &t["busy"]), (&json!(true), &json!(false)), "{t}");
    let row = t["terms"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(row["by"], json!({"dev": DEV, "term": boss, "name": "boss"}), "{t}");
    assert_eq!((&row["name"], &row["cwd"], &row["st"]["state"]), (&json!("kid"), &json!(cwd), &json!("done")), "{t}");
    let row = t["terms"].as_array().unwrap().iter().find(|r| r["id"] == boss).unwrap();
    assert!(row.get("by").is_none() && row.get("st").is_none(), "{t}");
    let file = std::fs::read_to_string(log.join("body.txt")).unwrap();
    assert!(file.contains("RAPP_TERM_BY") && !file.contains("hush-cmd") && !file.contains("out file"), "{file}");
    assert_eq!(std::fs::read_dir(w.pty_dir().join("launch")).unwrap().count(), 0);
    end_all(&w.pty_dir()).await;
    let (rest, err, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("hush-cmd")) && !err.contains("hush-cmd"), "{rest:?} {err}");
}

/// `rapp term ls` says what the program says of itself (as `named` does) and whether the terminal can be taken up again.
#[cfg(unix)]
#[tokio::test]
async fn told_has_the_ps_and_whether_it_can_resume() {
    let w = Worker::start(None).await;
    let ps = json!({"state": "idle", "since": 1, "stopped": 1, "seq": 4, "children": [{"id": "c1", "state": "working"}]});
    let (task, _asked) = fake_holder(&w, json!({"ps": ps, "resume": true}), |_| None);
    let t = one(&w, json!({"op": "told"})).await;
    let row = t["terms"].as_array().unwrap().iter().find(|r| r["id"] == FAKE).unwrap();
    assert_eq!((&row["resume"], &row["ps"]["children"][0]["id"]), (&json!(true), &json!("c1")), "{t}");
    assert_eq!(row["ps"], one(&w, json!({"op": "named", "name": "fake"})).await["terms"][0]["ps"], "{t}");
    task.abort();
    let _ = task.await;
    let (task, _asked) = fake_holder(&w, json!({}), |_| None);
    let t = one(&w, json!({"op": "told"})).await;
    let row = t["terms"].as_array().unwrap().iter().find(|r| r["id"] == FAKE).unwrap();
    assert!(row.get("resume").is_none() && row.get("ps").is_none(), "{t}");
    task.abort();
    let _ = task.await;
    w.stop().await;
}

/// `rapp term ls` and the list say which model the AI CLI in front runs on, as the holder tells it; a row without it has none.
#[cfg(unix)]
#[tokio::test]
async fn told_and_the_list_carry_the_model() {
    let w = Worker::start(None).await;
    let ai = json!({"prog": "codex", "model": "gpt-6.2-sol", "effort": "high"});
    let (task, _asked) = fake_holder(&w, json!({"fg": "codex", "ai": ai}), |_| None);
    let row = |v: &Value| v["terms"].as_array().unwrap().iter().find(|r| r["id"] == FAKE).cloned().unwrap();
    assert_eq!(row(&one(&w, json!({"op": "told"})).await)["ai"], ai);
    assert_eq!(row(&one(&w, json!({"op": "list"})).await)["ai"], ai);
    task.abort();
    let _ = task.await;
    let (task, _asked) = fake_holder(&w, json!({"fg": "vim"}), |_| None);
    assert!(row(&one(&w, json!({"op": "told"})).await).get("ai").is_none());
    assert!(row(&one(&w, json!({"op": "list"})).await).get("ai").is_none());
    task.abort();
    let _ = task.await;
    w.stop().await;
}

/// `rapp term ls` and the list say why a terminal's shell waits for the person, as the holder tells it (model tier spec §3).
#[cfg(unix)]
#[tokio::test]
async fn told_and_the_list_carry_a_need() {
    let w = Worker::start(None).await;
    let why = "这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna";
    let (task, _asked) = fake_holder(&w, json!({"fg": "zsh", "need": why}), |_| None);
    let row = |v: &Value| v["terms"].as_array().unwrap().iter().find(|r| r["id"] == FAKE).cloned().unwrap();
    assert_eq!(row(&one(&w, json!({"op": "told"})).await)["need"], why);
    assert_eq!(row(&one(&w, json!({"op": "list"})).await)["need"], why);
    task.abort();
    let _ = task.await;
    let (task, _asked) = fake_holder(&w, json!({"fg": "zsh"}), |_| None);
    assert!(row(&one(&w, json!({"op": "told"})).await).get("need").is_none());
    assert!(row(&one(&w, json!({"op": "list"})).await).get("need").is_none());
    task.abort();
    let _ = task.await;
    w.stop().await;
}

/// What is sent right after an open has a state to count from: whoever waits for what comes after it can.
#[tokio::test]
async fn a_shell_just_opened_has_a_state() {
    let w = homed_worker().await;
    if !hooked(&w).await {
        return;
    }
    // As with many a start-up file, the prompt comes some time after the window.
    for f in [".zshrc", ".bash_profile"] {
        std::fs::write(w.dir.path().join("home").join(f), "PS1='$ '\nHISTFILE=\nsleep 1\n").unwrap();
    }
    let shell = default_shell(&w).await;
    for argv in [&[shell.as_str()][..], &[]] {
        let v = one(&w, open_cmd(None, None, "/tmp", argv)).await;
        assert_eq!(v["ok"], true, "{v}");
        let id = v["term"].as_str().unwrap();
        let v = one(&w, say(None, id, "echo hi", None)).await;
        assert_eq!(v["ok"], true, "{v}");
        let seq = v["seq"].as_u64().unwrap_or_else(|| panic!("no state: {v}"));
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let v = find(&w, id).await;
            if v["st"]["state"] == "done" && v["st"]["seq"].as_u64().unwrap() > seq {
                break;
            }
            assert!(Instant::now() < end, "nothing after {seq}: {v}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// Startup files that ask before the first prompt, as oh-my-zsh does when it is time to update (term-commands spec §15.3): each
/// question is said no to, the one that reads a key with the key alone and the one that reads a line with Enter behind it, and
/// the command runs. The switches of §2 are in the shell's environment.
#[tokio::test]
async fn open_cmd_says_no_to_the_questions_of_startup_files() {
    let w = homed_worker().await;
    if !hooked(&w).await {
        return;
    }
    let home = w.dir.path().join("home");
    let zsh = "PS1='$ '\nHISTFILE=\nprint -r -- \"$DISABLE_AUTO_UPDATE $POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD\" > \"$HOME/quiet\"\n\
               printf '[oh-my-zsh] Would you like to update? [Y/n] '\nread -r -k 1 key\nprint\n\
               print -r -- \"key=$key\" >> \"$HOME/answered\"\n\
               printf 'Start the thing? [y/N] '\nread -r line\nprint -r -- \"line=$line\" >> \"$HOME/answered\"\n";
    let bash = "PS1='$ '\nHISTFILE=\necho \"$DISABLE_AUTO_UPDATE $POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD\" > \"$HOME/quiet\"\n\
                printf '[oh-my-zsh] Would you like to update? [Y/n] '\nread -r -n 1 key\necho\n\
                echo \"key=$key\" >> \"$HOME/answered\"\n\
                read -r -p 'Start the thing? [y/N] ' line\necho \"line=$line\" >> \"$HOME/answered\"\n";
    std::fs::write(home.join(".zshrc"), zsh).unwrap();
    std::fs::write(home.join(".bash_profile"), bash).unwrap();
    let (_d, cwd) = real_dir();
    let v = one(&w, open_cmd(None, Some("asked"), &cwd, &["/bin/sh", "-c", "echo ran > ran"])).await;
    assert_eq!(v["ok"], true, "{v}");
    let ran = Path::new(&cwd).join("ran");
    let end = Instant::now() + Duration::from_secs(15);
    while !ran.exists() {
        assert!(Instant::now() < end, "the command never ran");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(std::fs::read_to_string(home.join("answered")).unwrap(), "key=n\nline=n\n");
    // Unless the environment of this test has its own.
    let own = |k: &str| std::env::var(k).unwrap_or_else(|_| "true".into());
    let quiet = format!("{} {}\n", own("DISABLE_AUTO_UPDATE"), own("POWERLEVEL9K_DISABLE_CONFIGURATION_WIZARD"));
    assert_eq!(std::fs::read_to_string(home.join("quiet")).unwrap(), quiet);
    // Nothing of the question in serve's own lines, only that one was said no to.
    end_all(&w.pty_dir()).await;
    let (_, err, _) = w.stop().await;
    assert_eq!(err.matches("\"ev\":\"start_ask_skipped\"").count(), 2, "{err}");
    assert!(!err.contains("Would you like") && !err.contains("Start the thing"), "{err}");
}

/// A question that never goes away: said no to as often as it is asked, up to five times, then the open is given up, and its
/// answer has the end of the screen for whoever opened it.
#[tokio::test]
async fn an_open_that_stays_asked_says_what_is_on_the_screen() {
    use rapp_term::shells::Shell;
    if !Path::new("/bin/zsh").exists() {
        eprintln!("note: no zsh here; skipped");
        return;
    }
    let dir = short_dir();
    let home = dir.path().join("home");
    // `launcher` writes them first; then they ask without end. The gates are on, and nobody is let through: the open waits for
    // the prompt before its card, as most do.
    let (port, stop, server) = serve_here(dir.path(), |o| {
        o.prompt_wait = Duration::from_secs(6);
        o.shells_with = Some(std::sync::Arc::new(|| vec![Shell { name: "zsh".into(), path: "/bin/zsh".into(), default: true }]));
    })
    .await;
    std::fs::write(home.join(".zshrc"), "PS1='$ '\nHISTFILE=\nwhile true; do printf 'Again? [Y/n] '; read -r -k 1 k; print \"got $k\"; done\n").unwrap();
    let (v, _) = one_at(port, open_cmd(None, Some("again"), "/tmp", &["echo", "hi"])).await;
    assert_eq!(v["error"], "no prompt", "{v}");
    assert_eq!(v["skipped"], 5, "{v}");
    let screen: Vec<&str> = v["screen"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(!screen.is_empty() && screen.len() <= 6, "{v}");
    assert!(screen.iter().any(|r| r.contains("got n")), "{v}");
    let _ = stop.send(());
    let _ = server.await;
}

/// A terminal held up by such a question takes a no sent to it, gates on: it is no line typed over (term-commands spec §15.5).
#[tokio::test]
async fn a_no_goes_to_a_shell_held_up_by_its_startup_files() {
    if !Path::new("/bin/zsh").exists() {
        eprintln!("note: no zsh here; skipped");
        return;
    }
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let home = w.dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(
        home.join(".zshrc"),
        "PS1='$ '\nHISTFILE=\nprintf '[oh-my-zsh] Would you like to update? [Y/n] '\nread -r -k 1 key\nprint -r -- \"key=$key\" > \"$HOME/answered\"\n",
    )
    .unwrap();
    let env = [("HOME", home.display().to_string())];
    let _win = Window::start_env(&w.pty_dir(), &["--name", "held", "--", "/bin/zsh"], &env, &["ZDOTDIR", "RAPP_ZDOTDIR"]);
    let id = id_of(&w.pty_dir(), "held").await;
    let term_dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&term_dir).unwrap();
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let all = rapp_term::pty::local::scan(&term_dir, &token).await;
        if all.iter().any(|s| s.name == "held" && s.unhooked && s.start_ask && s.shell == Some(true)) {
            break;
        }
        assert!(Instant::now() < end, "never held up: {all:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Anything else is not known to be safe there: refused, and told that the shell is not up yet.
    let v = one(&w, send(None, &id, "y", 1)).await;
    assert_eq!((&v["error"], &v["why"]), (&json!("typed"), &json!("starting")), "{v}");
    assert!(!home.join("answered").exists());
    let v = one(&w, send(None, &id, "n", 5)).await;
    assert_eq!(v["ok"], true, "{v}");
    let end = Instant::now() + Duration::from_secs(15);
    while std::fs::read_to_string(home.join("answered")).ok().as_deref() != Some("key=n\n") {
        assert!(Instant::now() < end, "no answer: {:?}", std::fs::read_to_string(home.join("answered")));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn open_cmd_with_a_shells_name_starts_that_shell() {
    let w = homed_worker().await;
    let list = &w.ask(json!({"op": "list"})).await[0];
    let sh = list["hosts"][0]["shells"].as_array().unwrap().iter().find(|s| s["name"] == "sh").unwrap().clone();
    let path = sh["path"].as_str().unwrap();
    // It has no hook, so its state is never known: waited for a while, then opened all the same.
    let t = Instant::now();
    let opens = ["sh", path].map(|word| open_cmd(None, None, "/tmp", &[word]));
    let (a, b) = tokio::join!(one(&w, opens[0].clone()), one(&w, opens[1].clone()));
    assert!(t.elapsed() >= Duration::from_secs(5), "{:?}", t.elapsed());
    for v in [a, b] {
        assert_eq!(v["ok"], true, "{v}");
        let st = pty::wait_status(&w.pty_dir(), v["name"].as_str().unwrap()).await;
        assert_eq!((st.command.as_str(), st.st()), (format!("{path} -l").as_str(), None));
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn open_cmd_checks_all_it_can_before_a_window_opens() {
    let (w, log) = logging_worker(false, None).await;
    for (req, error) in [
        (open_cmd(None, Some("a:b"), "/tmp", &[]), "invalid name"),
        (open_cmd(None, Some(""), "/tmp", &[]), "invalid name"),
        (open_cmd(None, None, "tmp", &[]), "no such directory"),
        (open_cmd(None, None, "/no/such/dir", &[]), "no such directory"),
        (open_cmd(None, None, "/tmp", &["echo", "a\x1b[201~"]), "invalid command"),
        (open_cmd(None, None, "/tmp", &["echo", &"x".repeat(2996)]), "too long"),
    ] {
        assert_eq!(one(&w, req).await, json!({"error": error}));
    }
    assert_eq!(launches(&log), 0);
    w.stop().await;
}

/// `serve` in this process with `opts` changed by `with`: windows then run the real program, not this test's.
async fn serve_here(
    dir: &Path,
    with: impl FnOnce(&mut rapp_term::serve::ServeOpts),
) -> (u16, tokio::sync::oneshot::Sender<()>, JoinHandle<()>) {
    let config = dir.join("term.json");
    std::fs::write(&config, r#"{"allow":true}"#).unwrap();
    let script = launcher(dir, &format!("sed -i.bak \"s|'[^']*' run --dir|'{BIN}' run --dir|\" \"$2\"\n"));
    let mut opts = rapp_term::serve::ServeOpts::new(config);
    opts.launch_with = Some(script);
    with(&mut opts);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (tx, _events) = mpsc::unbounded_channel();
    let server = tokio::spawn(rapp_term::serve::serve(listener, TOKEN.into(), opts, tx, async {
        let _ = stopped.await;
    }));
    (port, stop, server)
}

/// The answer of [`serve_here`]'s `port` to `req`, and how long it took.
async fn one_at(port: u16, req: Value) -> (Value, Duration) {
    let began = Instant::now();
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(format!("{req}\n{TOKEN}\n").as_bytes()).await.unwrap();
    let mut line = String::new();
    timeout(Duration::from_secs(40), BufReader::new(&mut s).read_line(&mut line)).await.unwrap().unwrap();
    (serde_json::from_str(&line).unwrap(), began.elapsed())
}

/// The system dialogs a test has on the screen.
type Shown = std::sync::Arc<std::sync::Mutex<Vec<rapp_term::pty::sysdialog::Dialog>>>;

fn dialog(id: u32, text: &str) -> rapp_term::pty::sysdialog::Dialog {
    rapp_term::pty::sysdialog::Dialog { id, owner: "UserNotificationCenter".into(), text: text.into() }
}

/// Some program's firewall question nobody has answered.
#[tokio::test]
async fn a_dialog_that_was_there_before_stops_no_open() {
    let dir = short_dir();
    let (port, stop, server) =
        serve_here(dir.path(), |o| o.dialogs_with = Some(std::sync::Arc::new(|| vec![dialog(1, "firewall")]))).await;
    for _ in 0..2 {
        let (v, _) = one_at(port, json!({"op": "open", "app": "Terminal"})).await;
        assert!(v["id"].as_str().is_some_and(|t| t.starts_with("term:pty:")), "{v}");
    }
    end_all(&dir.path().join("term")).await;
    let _ = stop.send(());
    let _ = server.await;
}

#[tokio::test]
async fn a_dialog_that_holds_up_an_open_stops_the_next_until_it_is_answered() {
    let dir = short_dir();
    let shown = Shown::default();
    *shown.lock().unwrap() = vec![dialog(1, "firewall")];
    let runs = dir.path().join("runs");
    // Starts nothing.
    let script = dir.path().join("none.sh");
    std::fs::write(&script, format!("#!/bin/sh\necho x >> '{}'\n", runs.display())).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let (port, stop, server) = serve_here(dir.path(), |o| {
        o.launch_with = Some(script);
        let shown = shown.clone();
        o.dialogs_with = Some(std::sync::Arc::new(move || shown.lock().unwrap().clone()));
    })
    .await;
    let launched = || std::fs::read_to_string(&runs).map_or(0, |s| s.lines().count());
    let open = || one_at(port, json!({"op": "open", "app": "Terminal"}));
    let says = |text: &str| json!({"error": format!("a system dialog is up on that Mac (UserNotificationCenter): {text}")});

    // It comes up once the window was asked for.
    let (later, ran) = (shown.clone(), runs.clone());
    tokio::spawn(async move {
        while !ran.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        later.lock().unwrap().push(dialog(2, "consent"));
    });
    let (v, took) = open().await;
    assert_eq!((v, launched()), (says("consent"), 1));
    assert!(took < Duration::from_secs(8), "it did not wait for the window: {took:?}");
    assert_eq!((open().await.0, launched()), (says("consent"), 1), "no second window to come with the first");

    // Answered. The other one is named only once no window came, and then stops the next.
    shown.lock().unwrap().pop();
    let (v, took) = open().await;
    assert_eq!((v, launched()), (says("firewall"), 2));
    assert!(took >= Duration::from_secs(9), "{took:?}");
    assert_eq!((open().await.0, launched()), (says("firewall"), 2));
    shown.lock().unwrap().clear();
    assert_eq!((open().await.0, launched()), (json!({"error": "the terminal window did not start in 10 s"}), 3));
    let _ = stop.send(());
    let _ = server.await;
}

/// A shell without the hook never says it is at its prompt: the terminal opened for the command goes again.
#[tokio::test]
async fn a_shell_that_never_prompts_is_ended_again() {
    use rapp_term::shells::Shell;
    let dir = short_dir();
    let (port, stop, server) = serve_here(dir.path(), |o| {
        o.prompt_wait = Duration::from_secs(1);
        o.shells_with = Some(std::sync::Arc::new(|| vec![Shell { name: "sh".into(), path: "/bin/sh".into(), default: true }]));
    })
    .await;
    let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    s.write_all(format!("{}\n{TOKEN}\n", open_cmd(None, Some("n"), "/tmp", &["echo", "hi"])).as_bytes()).await.unwrap();
    let mut line = String::new();
    timeout(Duration::from_secs(20), BufReader::new(&mut s).read_line(&mut line)).await.unwrap().unwrap();
    let v: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["error"], "no prompt", "{v}");
    assert!(v["term"].as_str().is_some_and(|t| t.starts_with("term:pty:")), "{v}");
    let term_dir = dir.path().join("term");
    let token = rapp_term::pty::local::token(&term_dir).unwrap();
    let end = Instant::now() + WAIT;
    while !rapp_term::pty::local::endpoints(&term_dir).is_empty() {
        assert!(Instant::now() < end, "it stayed: {:?}", rapp_term::pty::local::scan(&term_dir, &token).await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let _ = stop.send(());
    let _ = server.await;
}

#[tokio::test]
async fn the_ninth_child_is_refused() {
    let w = homed_worker().await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let mut kids = Vec::new();
    for n in 1..=8 {
        kids.push(child(&w, &format!("kid{n}"), CAT, &boss, "boss").await);
    }
    let before = one(&w, json!({"op": "told"})).await["terms"].as_array().unwrap().len();
    assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", &[])).await, json!({"error": "too many"}));
    assert_eq!(one(&w, json!({"op": "told"})).await["terms"].as_array().unwrap().len(), before);
    // Somebody else's do not count.
    assert_eq!(one(&w, open_cmd(Some(&other), None, "/tmp", &[])).await["ok"], true);
    let (mut kid, id) = kids.pop().unwrap();
    assert_eq!(one(&w, end_own(Some(&boss), &id)).await, json!({"ok": true, "term": id}));
    kid.wait_exit();
    assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", &[])).await["ok"], true);
    assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", &[])).await, json!({"error": "too many"}));
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// How the record of the terminal `id` says it ended, and by whose command.
fn end_of(w: &Worker, id: &str) -> Option<(String, Option<By>)> {
    let s = rapp_term::pty::saved::read(&w.pty_dir(), id.strip_prefix("term:pty:").unwrap()).unwrap();
    s.end.map(|e| (e.how, e.by))
}

/// The end of one that a command run in `term` on `dev`, called `name`, ended.
fn ended_by(dev: &str, term: &str, name: &str) -> Option<(String, Option<By>)> {
    Some(("ended".into(), Some(By { dev: dev.into(), term: term.into(), name: name.into() })))
}

#[tokio::test]
async fn only_the_opener_ends_it() {
    let w = Worker::start(None).await;
    let (mut a, boss) = window(&w, "boss", CAT).await;
    let (mut b, other) = window(&w, "other", CAT).await;
    let (mut c, kid) = child(&w, "kid", CAT, &boss, "boss").await;
    let refused = |error: &str, term: &str| json!({"error": error, "term": term});
    assert_eq!(one(&w, end_own(Some(&other), &kid)).await, refused("not own", &kid));
    assert_eq!(one(&w, end_own(None, &kid)).await, refused("no caller", &kid));
    // The same terminal id on another device is another terminal.
    let mut away = end_own(Some(&boss), &kid);
    away["caller"]["dev"] = json!("dev2");
    assert_eq!(one(&w, away).await, refused("no caller", &kid));
    // What a person opened is nobody's, not even its own.
    for who in [&boss, &other, &kid] {
        assert_eq!(one(&w, end_own(Some(who), &other)).await, refused("not own", &other));
    }
    // Whether it is there comes first.
    assert_eq!(one(&w, end_own(None, "nobody")).await, json!({"error": "not found"}));
    // Only checked (lesson-used spec §1): the same answers, and the opener's ends nothing.
    let check = |who: Option<&str>, term: &str| {
        let mut r = end_own(who, term);
        r["check"] = json!(true);
        r
    };
    assert_eq!(one(&w, check(Some(&other), &kid)).await, refused("not own", &kid));
    assert_eq!(one(&w, check(None, &kid)).await, refused("no caller", &kid));
    assert_eq!(one(&w, check(None, "nobody")).await, json!({"error": "not found"}));
    assert_eq!(one(&w, check(Some(&boss), &kid)).await, json!({"ok": true, "term": kid, "name": "kid", "checked": true}));
    assert!(a.alive() && b.alive() && c.alive());
    assert_eq!(end_of(&w, &kid), None, "not ended");
    // By its name too.
    assert_eq!(one(&w, end_own(Some(&boss), "kid")).await, json!({"ok": true, "term": kid}));
    c.wait_exit();
    assert!(a.alive() && b.alive());
    // Its record says whose command it was; not so for one that a person ended.
    assert_eq!(end_of(&w, &kid), ended_by(DEV, &boss, "boss"));
    assert_eq!(one(&w, json!({"op": "end", "term": other})).await, json!({"ok": true}));
    b.wait_exit();
    assert_eq!(end_of(&w, &other), Some(("ended".into(), None)));
    w.stop().await;
}

#[tokio::test]
async fn a_reopened_opener_takes_over() {
    let w = Worker::start(None).await;
    let (first, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (mut kid_win, kid) = child(&w, "kid", CAT, &boss, "boss").await;
    let not_own = json!({"error": "not own", "term": kid});
    // Its name is not enough while the opener is there.
    assert_eq!(one(&w, json!({"op": "rename", "term": other, "name": "boss"})).await, json!({"ok": true}));
    assert_eq!(one(&w, end_own(Some(&other), &kid)).await, not_own);
    assert_eq!(one(&w, json!({"op": "rename", "term": other, "name": "other"})).await, json!({"ok": true}));
    drop(first);
    wait_gone(&w, &boss).await;
    assert_eq!(one(&w, end_own(Some(&other), &kid)).await, not_own);
    assert_eq!(one(&w, end_own(Some(&boss), &kid)).await, json!({"error": "no caller", "term": kid}));
    let (_again, again) = window(&w, "boss", CAT).await;
    assert_eq!(one(&w, end_own(Some(&again), &kid)).await, json!({"ok": true, "term": kid}));
    kid_win.wait_exit();
    w.stop().await;
}

/// A process that is stopped, as a stuck one is; it goes on when this is dropped.
struct Frozen(i32);

impl Frozen {
    fn new(win: &Window) -> Frozen {
        let pid = win.pid() as i32;
        assert_eq!(unsafe { libc::kill(pid, libc::SIGSTOP) }, 0);
        Frozen(pid)
    }

    /// Its socket has so many callers waiting that on macOS it refuses the next, as one nobody listens on does. Linux lets
    /// that one wait.
    fn fill(&self, w: &Worker) -> std::path::PathBuf {
        let sock = rapp_term::pty::local::socket_path(&w.pty_dir(), self.0 as u32).unwrap();
        if cfg!(target_os = "macos") {
            let refused = (0..5000).find_map(|_| std::os::unix::net::UnixStream::connect(&sock).err()).expect("never full");
            assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused);
        }
        sock
    }
}

impl Drop for Frozen {
    fn drop(&mut self) {
        unsafe { libc::kill(self.0, libc::SIGCONT) };
    }
}

#[tokio::test]
async fn a_busy_parent_is_not_gone() {
    let w = Worker::start(None).await;
    let (boss_win, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (_third, third) = window(&w, "third", CAT).await;
    let (mut kid_win, kid) = child(&w, "kid", ASKS, &boss, "boss").await;
    let seq = wait_st(&w, &kid, "blocked").await;
    assert_eq!(one(&w, json!({"op": "rename", "term": other, "name": "boss"})).await, json!({"ok": true}));
    let frozen = Frozen::new(&boss_win);
    let busy = json!({"error": "busy", "term": kid});
    // However long it has been: first it does not answer, in the end it cannot even be called.
    for full in [false, true] {
        let sock = if full { frozen.fill(&w) } else { rapp_term::pty::local::socket_path(&w.pty_dir(), boss_win.pid()).unwrap() };
        assert_eq!(one(&w, end_own(Some(&other), &kid)).await, busy, "{full}");
        assert_eq!(one(&w, say(Some(&other), &kid, "hush-c1", Some(seq))).await, busy, "{full}");
        // The caller itself may be the one that does not answer.
        assert_eq!(one(&w, end_own(Some(&boss), &kid)).await, busy, "{full}");
        // Gone or not, it is not this one's.
        assert_eq!(one(&w, end_own(Some(&third), &kid)).await, json!({"error": "not own", "term": kid}), "{full}");
        // Nor is the silent one itself gone.
        assert_eq!(find(&w, &boss).await, json!({"error": "busy"}), "{full}");
        assert!(sock.exists(), "{full}");
    }
    drop(frozen);
    assert!(kid_win.alive() && !kid_win.output().contains("hush"));
    let end = Instant::now() + Duration::from_secs(10);
    while find(&w, &boss).await["ok"] != true {
        assert!(Instant::now() < end, "it never came back");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    w.stop().await;
}

/// Which terminal has a name can be told only when all of them have said theirs.
#[tokio::test]
async fn a_name_is_not_looked_up_past_a_silent_terminal() {
    let w = Worker::start(None).await;
    let (first, w1) = window(&w, "w", CAT).await;
    let (mut second, id) = window(&w, "w-2", CAT).await;
    let frozen = Frozen::new(&first);
    let busy = json!({"error": "busy"});
    let read = |term: &str| json!({"op": "read", "term": term, "lines": 0});
    for req in [say(None, "w", "hush-d1", None), json!({"op": "find", "term": "w"}), read("w"), end_own(None, "w")] {
        assert_eq!(one(&w, req.clone()).await, busy, "{req}");
    }
    // Not even a name nobody who answers has; and one that has it may not be the only one.
    for name in ["nobody", "w-2"] {
        assert_eq!(find(&w, name).await, busy, "{name}");
    }
    // An id is one terminal's, whoever else is silent.
    assert_eq!(one(&w, say(None, &id, "yes-d2", None)).await, json!({"ok": true, "term": id, "seq": null}));
    second.wait_output("yes-d2\r\nyes-d2");
    assert!(second.alive() && !second.output().contains("hush"), "{:?}", second.output());
    assert_eq!(one(&w, read(&id)).await["ok"], true);
    drop(frozen);
    assert_eq!(find(&w, "w").await["term"], json!(w1));
    w.stop().await;
}

/// A name is the terminal's that has it. One that got a number behind it because another had the name makes the name
/// ambiguous, but never has it alone; one that was given such a name by hand is no copy.
#[tokio::test]
async fn a_name_is_never_another_terminals() {
    let w = Worker::start(None).await;
    let not_found = json!({"error": "not found"});
    let both = |a: &str, b: &str| json!({"error": "ambiguous", "ids": [a, b]});
    let rename = |term: &str, name: &str| json!({"op": "rename", "term": term, "name": name});
    let (fix, fix_id) = window(&w, "fix", CAT).await;
    let (fix88, fix88_id) = window(&w, "fix-88", CAT).await;
    assert_eq!(find(&w, "fix").await["term"], json!(fix_id));
    drop(fix);
    wait_gone(&w, &fix_id).await;
    assert_eq!(one(&w, say(None, "fix", "hush-f1", None)).await, not_found);
    assert_eq!(one(&w, say(None, "fix-88", "yes-f2", None)).await["term"], json!(fix88_id));
    fix88.wait_output("yes-f2\r\nyes-f2");
    assert!(!fix88.output().contains("hush"), "{:?}", fix88.output());

    let (first, w1) = window(&w, "w", CAT).await;
    let copy = Window::start(&w.pty_dir(), &["--name", "w", "--", "/bin/cat"]);
    let w2 = id_of(&w.pty_dir(), "w-2").await;
    assert_eq!(find(&w, "w").await, both(&w1, &w2));
    assert_eq!(find(&w, "w-2").await["term"], json!(w2));
    // Restored, it still is a copy. (Its window closed, so that its snapshot stays.)
    drop(copy);
    wait_gone(&w, &w2).await;
    assert_eq!(find(&w, "w").await["term"], json!(w1));
    let key = w2.strip_prefix("term:pty:").unwrap();
    let copy = Window::start(&w.pty_dir(), &["--restore", key, "--", "/bin/cat"]);
    assert_eq!(id_of(&w.pty_dir(), "w-2").await, w2);
    assert_eq!(find(&w, "w").await, both(&w1, &w2));
    // Without the first, nobody is `w`.
    drop(first);
    wait_gone(&w, &w1).await;
    assert_eq!(one(&w, say(None, "w", "hush-f3", None)).await, not_found);
    assert!(!copy.output().contains("hush"), "{:?}", copy.output());
    // Nor is a copy one any more once somebody has named it, even the same.
    let (_again, again) = window(&w, "w", CAT).await;
    assert_eq!(find(&w, "w").await["error"], "ambiguous");
    assert_eq!(one(&w, rename(&w2, "w-2")).await, json!({"ok": true}));
    assert_eq!(find(&w, "w").await["term"], json!(again));
    // Two that were both given it by hand.
    assert_eq!(one(&w, rename(&w2, "w")).await, json!({"ok": true}));
    assert_eq!(find(&w, "w").await["error"], "ambiguous");
    w.stop().await;
}

/// A name nobody asked for, the program's own, makes no copy: the second `cat` is `cat-2`, and `cat` is the first alone.
#[tokio::test]
async fn a_default_name_makes_no_copy() {
    let w = Worker::start(None).await;
    let _first = Window::start(&w.pty_dir(), &["--", "/bin/cat"]);
    let first = id_of(&w.pty_dir(), "cat").await;
    let _second = Window::start(&w.pty_dir(), &["--", "/bin/cat"]);
    let second = id_of(&w.pty_dir(), "cat-2").await;
    assert_eq!(find(&w, "cat").await["term"], json!(first));
    assert_eq!(find(&w, "cat-2").await["term"], json!(second));
    w.stop().await;
}

/// After a restart of the service nobody knows which holder has which id. Its snapshot says: a terminal whose holder is
/// there but gives no status is not gone.
#[tokio::test]
async fn an_id_whose_holder_gives_no_status_is_busy() {
    use rapp_term::pty::saved::{self, Snapshot};
    let w = Worker::start(None).await;
    let sock = w.pty_dir().join(format!("pty/{}.sock", std::process::id()));
    let (busy, not_found) = (json!({"error": "busy"}), json!({"error": "not found"}));
    let snap = |key: &str, pid: u32| {
        let s = Snapshot { v: 1, key: key.into(), name: "t".into(), pid: Some(pid), started: 1, saved: now_secs(), ..Default::default() };
        saved::write(&w.pty_dir(), &s).unwrap();
    };
    let mut dead = std::process::Command::new("/usr/bin/true").spawn().unwrap();
    dead.wait().unwrap();
    snap(FAKE.strip_prefix("term:pty:").unwrap(), std::process::id());
    snap(K1, dead.id());
    for (answer, unknown) in [("{\"error\":\"bad token\"}\n", &not_found), ("", &busy)] {
        let _ = std::fs::remove_file(&sock);
        let l = tokio::net::UnixListener::bind(&sock).unwrap();
        let holder = tokio::spawn(async move {
            loop {
                let (s, _) = l.accept().await.unwrap();
                let mut s = BufReader::new(s);
                let mut line = String::new();
                for _ in 0..2 {
                    let _ = s.read_line(&mut line).await;
                }
                let _ = s.write_all(answer.as_bytes()).await;
            }
        });
        assert_eq!(find(&w, FAKE).await, busy, "{answer:?}");
        assert_eq!(one(&w, say(None, FAKE, "x", None)).await, busy, "{answer:?}");
        // Another's, which is gone.
        assert_eq!(find(&w, &format!("term:pty:{K1}")).await, not_found, "{answer:?}");
        // One without a snapshot may be the one that hung up, but one that refuses for good is not everybody.
        assert_eq!(&find(&w, &format!("term:pty:{K2}")).await, unknown, "{answer:?}");
        // The others ask as they did.
        let v = w.ask(json!({"op": "view", "term": FAKE})).await;
        assert_eq!(v, [json!({"t": "error", "error": "no such text terminal"})], "{answer:?}");
        holder.abort();
        let _ = holder.await;
    }
    w.stop().await;
}

/// A holder out of file descriptors takes a call and drops it: that is no answer. An error is one.
#[tokio::test]
async fn a_dropped_call_is_no_answer_to_a_name() {
    let w = Worker::start(None).await;
    let (win, id) = window(&w, "w", CAT).await;
    let sock = w.pty_dir().join(format!("pty/{}.sock", std::process::id()));
    // What the holder says to its first callers, nothing for a closed connection; then to all others.
    let holder = |mut first: usize, then: &'static str| {
        let _ = std::fs::remove_file(&sock);
        let l = tokio::net::UnixListener::bind(&sock).unwrap();
        tokio::spawn(async move {
            loop {
                let (s, _) = l.accept().await.unwrap();
                let mut s = BufReader::new(s);
                let mut line = String::new();
                for _ in 0..2 {
                    let _ = s.read_line(&mut line).await;
                }
                let _ = s.write_all(if first > 0 { "" } else { then }.as_bytes()).await;
                first = first.saturating_sub(1);
            }
        })
    };
    let drops = holder(usize::MAX, "");
    assert_eq!(one(&w, say(None, "w", "hush-e1", None)).await, json!({"error": "busy"}));
    assert_eq!(find(&w, "nobody").await, json!({"error": "busy"}));
    assert_eq!(one(&w, say(None, &id, "yes-e2", None)).await["ok"], true);
    win.wait_output("yes-e2\r\nyes-e2");
    assert!(!win.output().contains("hush"), "{:?}", win.output());
    drops.abort();
    let _ = drops.await;
    // It has one again after a moment; and it is not a terminal of ours.
    let answers = holder(2, "{\"error\":\"bad token\"}\n");
    assert_eq!(find(&w, "w").await["term"], json!(id));
    answers.abort();
    w.stop().await;
}

/// A silent terminal may be one of the caller's: it counts as one, and stops nothing else.
#[tokio::test]
async fn one_silent_terminal_does_not_stop_every_open() {
    let w = homed_worker().await;
    let (boss_win, boss) = window(&w, "boss", CAT).await;
    let mut kids = Vec::new();
    for n in 1..=8 {
        kids.push(child(&w, &format!("kid{n}"), CAT, &boss, "boss").await);
    }
    let open = |name| open_cmd(Some(&boss), Some(name), "/tmp", &[]);
    let (last, _) = kids.pop().unwrap();
    let frozen = Frozen::new(&last);
    // Seven, and perhaps an eighth.
    assert_eq!(one(&w, open("new1")).await, json!({"error": "busy"}));
    let (mut kid, id) = kids.pop().unwrap();
    assert_eq!(one(&w, end_own(Some(&boss), &id)).await, json!({"ok": true, "term": id}));
    kid.wait_exit();
    assert_eq!(one(&w, open("new2")).await["ok"], true);
    assert_eq!(one(&w, open("new3")).await, json!({"error": "busy"}));
    drop(frozen);
    assert_eq!(one(&w, open("new4")).await, json!({"error": "too many"}));
    let (mut kid, id) = kids.pop().unwrap();
    assert_eq!(one(&w, end_own(Some(&boss), &id)).await, json!({"ok": true, "term": id}));
    kid.wait_exit();

    // The silent one is the caller: it lives, so what it opens is its own.
    let frozen = Frozen::new(&boss_win);
    // One nobody knows may be the silent one, or gone.
    assert_eq!(one(&w, open_cmd(Some(FAKE), Some("new5"), "/tmp", &[])).await, json!({"error": "busy"}));
    drop(kids.pop());
    let v = one(&w, open("new6")).await;
    assert_eq!(v["ok"], true, "{v}");
    let by = pty::wait_status(&w.pty_dir(), "new6").await.by.unwrap();
    assert_eq!((by.dev.as_str(), by.term.as_str(), by.name.as_str()), (DEV, boss.as_str(), "boss"));
    drop(frozen);
    let told = one(&w, json!({"op": "told"})).await;
    for n in [1, 3, 4, 5] {
        assert!(!told["terms"].as_array().unwrap().iter().any(|t| t["name"] == format!("new{n}")), "{told}");
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// The command has failed: a window that comes after all must not become a terminal nobody knows of.
#[tokio::test]
async fn a_window_too_late_for_open_cmd_finds_nothing_to_run() {
    let w = Worker::start_with(short_dir(), None, None, Some(Path::new("/usr/bin/true"))).await;
    let v = one(&w, open_cmd(None, None, "/tmp", &["echo", "x"])).await;
    assert_eq!(v, json!({"error": "the terminal window did not start in 10 s"}));
    assert_eq!(std::fs::read_dir(w.pty_dir().join("launch")).unwrap().count(), 0);
    w.stop().await;
}

#[tokio::test]
async fn a_caller_that_is_gone() {
    let w = homed_worker().await;
    let (_win, kid) = child(&w, "kid", CAT, "term:pty:0123456789abcdef", "boss").await;
    let gone = Some("term:pty:0123456789abcdef");
    assert_eq!(one(&w, end_own(gone, &kid)).await, json!({"error": "no caller", "term": kid}));
    let v = one(&w, open_cmd(gone, Some("new"), "/tmp", &[])).await;
    assert_eq!((&v["ok"], &v["name"]), (&json!(true), &json!("new")), "{v}");
    assert_eq!(pty::wait_status(&w.pty_dir(), "new").await.by, None);
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn a_caller_on_another_device_owns_what_it_opened() {
    let w = homed_worker().await;
    // One here has the caller's id: it is another terminal, and nothing is opened beside it.
    let args = ["--name", "local", "--", "/bin/cat"];
    let mut local = Window::start_env(&w.pty_dir(), &args, &[("TERM_PROGRAM", "ghostty".into())], &[]);
    let id = id_of(&w.pty_dir(), "local").await;
    let v = one(&w, far(open_cmd(None, Some("kid"), "/tmp", &[]), "dev2", &id, "boss", None)).await;
    assert_eq!((&v["ok"], &v["name"]), (&json!(true), &json!("kid")), "{v}");
    let kid = v["term"].as_str().unwrap();
    let by = pty::wait_status(&w.pty_dir(), "kid").await.by.unwrap();
    assert_eq!((by.dev.as_str(), by.term.as_str(), by.name.as_str()), ("dev2", id.as_str(), "boss"));
    let list = &w.ask(json!({"op": "list"})).await[0];
    let app = list["hosts"][0]["launchers"][0].as_str().unwrap_or("Terminal");
    let told = std::fs::read_to_string(w.dir.path().join("launched/args.txt")).unwrap();
    assert_eq!(told, format!("{app}||1"));

    let not_own = json!({"error": "not own", "term": kid});
    assert_eq!(one(&w, end_own(Some(&id), kid)).await, not_own);
    assert_eq!(one(&w, far(end_own(None, kid), "dev3", &id, "boss", None)).await, not_own);
    // What a person opened is not a far one's either.
    assert_eq!(one(&w, far(end_own(None, &id), "dev2", &id, "boss", None)).await, json!({"error": "not own", "term": id}));
    assert_eq!(find(&w, kid).await["ok"], true);
    // Whatever it is called by now, and with the key in either case.
    let typed = kid.strip_prefix("term:pty:").unwrap().to_lowercase();
    assert_eq!(one(&w, far(end_own(None, &typed), "dev2", &id, "renamed", None)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, kid).await;
    // Its record has the one on the other device, not the one here with the same id.
    let end = Instant::now() + Duration::from_secs(15);
    while end_of(&w, kid).is_none() {
        assert!(Instant::now() < end, "it never says how it ended");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(end_of(&w, kid), ended_by("dev2", &id, "renamed"));
    assert!(local.alive());
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// Whether a parent on another device is gone, only that device can tell.
#[tokio::test]
async fn a_far_parent_is_asked_about() {
    let w = Worker::start(None).await;
    let (old, new) = ("term:pty:00000000000000f1", "term:pty:00000000000000f2");
    let (mut win, kid) = child_of(&w, "kid", ASKS, "dev2", old, "boss").await;
    let seq = wait_st(&w, &kid, "blocked").await;
    let parent = json!({"error": "parent?", "term": kid, "parent": old});
    let not_own = json!({"error": "not own", "term": kid});
    for (dev, name, gone, want) in [
        ("dev2", "boss", None, &parent),
        // Another one is gone.
        ("dev2", "boss", Some(new), &parent),
        ("dev2", "boss-2", None, &not_own),
        ("dev2", "boss-2", Some(old), &not_own),
        ("dev3", "boss", None, &not_own),
        ("dev3", "boss", Some(old), &not_own),
    ] {
        for req in [end_own(None, &kid), say(None, &kid, "hush-g1", Some(seq))] {
            let req = far(req, dev, new, name, gone);
            assert_eq!(one(&w, req.clone()).await, *want, "{req}");
        }
    }
    assert!(win.alive() && !win.output().contains("hush"), "{:?}", win.output());
    let taken_over = |req| far(req, "dev2", new, "boss", Some(old));
    // Not in what ASKS prints.
    assert!(!win.output().contains('|'), "{:?}", win.output());
    let v = one(&w, taken_over(say(None, &kid, "|", Some(seq)))).await;
    assert_eq!(v, json!({"ok": true, "term": kid, "seq": seq}));
    win.wait_output("|");
    assert_eq!(one(&w, taken_over(end_own(None, &kid))).await, json!({"ok": true, "term": kid}));
    win.wait_exit();
    // The one that ended it, not the one that opened it.
    assert_eq!(end_of(&w, &kid), ended_by("dev2", new, "boss"));
    w.stop().await;
}

/// This device looks up its own terminals itself, and cannot look up another's: anything else is no caller.
#[tokio::test]
async fn far_and_here_do_not_mix() {
    let w = Worker::start(None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    for (name, dev, says) in [("near", DEV, json!({"name": "boss"})), ("away", "dev2", Value::Null)] {
        let (mut win, kid) = child_of(&w, name, CAT, dev, &boss, "boss").await;
        for mut req in [end_own(Some(&boss), &kid), say(Some(&boss), &kid, "hush-h1", Some(1))] {
            req["caller"]["dev"] = json!(dev);
            req["far"] = says.clone();
            assert_eq!(one(&w, req.clone()).await, json!({"error": "no caller", "term": kid}), "{req}");
        }
        assert!(win.alive() && !win.output().contains("hush"), "{:?}", win.output());
    }
    w.stop().await;
}

#[tokio::test]
async fn the_ninth_far_child_is_refused() {
    let w = homed_worker().await;
    let boss = "term:pty:00000000000000f1";
    let mut kids = Vec::new();
    for n in 1..=8 {
        kids.push(child_of(&w, &format!("kid{n}"), CAT, "dev2", boss, "boss").await);
    }
    let open = |dev| far(open_cmd(None, None, "/tmp", &[]), dev, boss, "boss", None);
    assert_eq!(one(&w, open("dev2")).await, json!({"error": "too many"}));
    assert_eq!(one(&w, json!({"op": "told"})).await["terms"].as_array().unwrap().len(), 8);
    // The same id on another device is another terminal.
    assert_eq!(one(&w, open("dev3")).await["ok"], true);
    let (mut kid, id) = kids.pop().unwrap();
    assert_eq!(one(&w, far(end_own(None, &id), "dev2", boss, "boss", None)).await, json!({"ok": true, "term": id}));
    kid.wait_exit();
    assert_eq!(one(&w, open("dev2")).await["ok"], true);
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn say_stops_at_a_question() {
    let w = Worker::start(None).await;
    let (win, id) = window(&w, "t", CAT).await;
    // Anybody may talk to any terminal; this one's program says nothing of itself.
    assert_eq!(one(&w, say(None, "t", "hush-a1", None)).await, json!({"ok": true, "term": id, "seq": null}));
    win.wait_output("hush-a1\r\nhush-a1");
    let (ask, asks) = window(&w, "asks", ASKS).await;
    let seq = wait_st(&w, &asks, "blocked").await;
    assert_eq!(one(&w, say(None, &asks, "hush-a2", None)).await, json!({"error": "asking", "term": asks}));
    assert_eq!(wait_st(&w, &asks, "blocked").await, seq);
    // Too long: nothing is sent, nor cut short.
    let long = "x".repeat(3001);
    assert_eq!(one(&w, say(None, &id, &long, None)).await, json!({"error": "too long"}));
    let mut keys = say(None, &id, "", None);
    keys["keys"] = json!(vec!["Down"; 101]);
    assert_eq!(one(&w, keys.clone()).await, json!({"error": "too long"}));
    keys["keys"] = json!(["Nope-Nope"]);
    assert_eq!(one(&w, keys.clone()).await, json!({"error": "unknown key", "term": id}));
    keys["keys"] = json!([]);
    keys["enter"] = json!(false);
    assert_eq!(one(&w, keys).await, json!({"error": "empty", "term": id}));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!ask.output().contains("hush") && !win.output().contains("xxx"), "{:?}", ask.output());
    let (rest, err, _) = w.stop().await;
    assert!(!rest.iter().any(|l| l.contains("hush")) && !err.contains("hush"), "{rest:?} {err}");
}

/// With a `seq` it is for that state alone, also when it is no answer.
#[tokio::test]
async fn say_for_a_state_goes_only_to_that_one() {
    let w = Worker::start(None).await;
    let (win, id) = window(&w, "t", &["/bin/sh", "-c", "printf '\\033]7501;state=idle\\007'; exec cat"]).await;
    let seq = wait_st(&w, &id, "idle").await;
    let with = |text: &str, seq: u64| {
        let mut v = say(None, &id, text, None);
        v["seq"] = json!(seq);
        v
    };
    assert_eq!(one(&w, with("hush-c1", seq + 1)).await, json!({"error": "changed", "term": id}));
    // Typing at that state does not refuse it.
    for text in ["said-c2", "said-c3"] {
        assert_eq!(one(&w, with(text, seq)).await, json!({"ok": true, "term": id, "seq": seq}));
        win.wait_output(text);
    }
    assert!(!win.output().contains("hush"), "{:?}", win.output());
    w.stop().await;
}

#[tokio::test]
async fn an_answer_needs_the_opener_and_the_seq() {
    let w = Worker::start(None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (win, kid) = child(&w, "kid", ASKS, &boss, "boss").await;
    let seq = wait_st(&w, &kid, "blocked").await;
    for (who, n, error) in [
        // Whose it is comes before the number.
        (None, seq, "no caller"),
        (None, seq + 1, "no caller"),
        (Some(other.as_str()), seq + 1, "not own"),
        (Some(&other), seq, "not own"),
        (Some(&boss), seq + 1, "changed"),
    ] {
        assert_eq!(one(&w, say(who, &kid, "hush-b1", Some(n))).await, json!({"error": error, "term": kid}), "{who:?} {n}");
    }
    assert_eq!(one(&w, say(None, "nobody", "x", Some(1))).await, json!({"error": "not found"}));
    assert!(!win.output().contains("hush"), "{:?}", win.output());
    // More than a key is nothing typed: the answer still goes.
    assert_eq!(one(&w, say(Some(&boss), &kid, "hush-b2", Some(seq))).await, json!({"error": "not a key", "term": kid}));
    assert_eq!(one(&w, say(Some(&boss), &kid, "7", Some(seq))).await, json!({"ok": true, "term": kid, "seq": seq}));
    win.wait_output("7");
    assert_eq!(one(&w, say(Some(&boss), &kid, "8", Some(seq))).await, json!({"error": "typed", "term": kid}));
    assert!(!win.output().contains("hush"), "{:?}", win.output());
    w.stop().await;
}

/// Claude Code's box for a permission takes a pasted text for its next message, and Enter after a typed "no" for a yes.
/// Its box for a question takes a pasted text as the answer.
#[tokio::test]
async fn a_permission_takes_one_key_and_a_question_text() {
    let w = Worker::start(None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let status = |state: &str, kind: Value| {
        json!({"say": true, "by": {"dev": DEV, "term": boss, "name": "boss"}, "st": {"state": state, "seq": 9},
            "ps": {"state": state, "kind": kind, "since": 1, "stopped": 0, "seq": 4}})
    };
    let (asks, question) = (status("blocked", json!("permission")), status("blocked", json!("question")));
    // What is sent for a text with Enter and the key Tab; none: refused.
    type Sent = Option<(&'static str, bool, &'static [&'static str])>;
    let cases: [(&Value, &str, u64, Sent); 10] = [
        (&asks, "1", 9, Some(("", false, &["1", "Tab"]))),
        (&asks, "好", 9, Some(("", false, &["好", "Tab"]))),
        (&asks, "", 9, Some(("", true, &["Tab"]))),
        (&asks, "no", 9, None),
        (&asks, "1 ", 9, None),
        // A program that does not say what it asks.
        (&status("blocked", Value::Null), "no", 9, None),
        (&question, "Green", 9, Some(("Green", true, &["Tab"]))),
        (&question, "2", 9, Some(("2", true, &["Tab"]))),
        // A code to log in with.
        (&status("blocked", json!("auth")), "ab-12", 9, Some(("ab-12", true, &["Tab"]))),
        // For another state: the run refuses it, and says so.
        (&asks, "no", 8, Some(("no", true, &["Tab"]))),
    ];
    for (status, text, n, want) in cases {
        let (task, mut asked) = fake_holder(&w, status.clone(), |_| Some("{\"ok\":true,\"seq\":9}\n".into()));
        let mut req = say(Some(&boss), FAKE, text, Some(n));
        req["keys"] = json!(["Tab"]);
        let r = one(&w, req).await;
        let sent = asked.try_recv().ok().map(|h| h.say.unwrap());
        let sent = sent.map(|s| (s.text.unwrap_or_default(), s.enter, s.keys));
        assert_eq!(sent, want.map(|(t, e, k)| (t.into(), e, k.iter().map(|k| k.to_string()).collect())), "{text:?} {n} {status}");
        assert_eq!(r["error"], if want.is_none() { json!("not a key") } else { Value::Null }, "{text:?} {n} {status}");
        task.abort();
        let _ = task.await;
    }
    w.stop().await;
}

#[tokio::test]
async fn read_gives_the_screen() {
    let w = Worker::start(None).await;
    let (win, id) = window(&w, "t", &["/bin/sh", "-c", "printf 'one\\ntwo'; exec cat"]).await;
    win.wait_output("two");
    let v = one(&w, json!({"op": "read", "term": "t", "lines": 5})).await;
    assert_eq!((&v["ok"], &v["term"], &v["text"], &v["st"]), (&json!(true), &json!(id), &json!("one\ntwo"), &json!(null)), "{v}");
    assert_eq!((&v["cols"], &v["rows"], &v["cx"], &v["cy"], &v["cut"]), (&json!(100), &json!(30), &json!(3), &json!(1), &json!("")), "{v}");
    assert_eq!(one(&w, json!({"op": "read", "term": "nobody", "lines": 0})).await, json!({"error": "not found"}));
    w.stop().await;
}

#[tokio::test]
async fn paths_of_a_running_terminal() {
    let w = Worker::start(None).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let script = format!("cd '{}' && echo ./x.md; exec cat", dir.display());
    let (win, id) = window(&w, "t", &["/bin/sh", "-c", &script]).await;
    win.wait_output("./x.md");
    let end = Instant::now() + WAIT;
    let v = loop {
        let v = one(&w, json!({"op": "paths", "term": "t"})).await;
        let cwd = v["cwd"].as_str().and_then(|c| Path::new(c).canonicalize().ok());
        if cwd.as_deref() == Some(dir.as_path()) || Instant::now() > end {
            break v;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(id)), "{v}");
    assert_eq!(Path::new(v["cwd"].as_str().unwrap()).canonicalize().unwrap(), dir, "{v}");
    assert!(v["paths"].as_array().unwrap().contains(&json!("./x.md")), "{v}");
    assert_eq!(one(&w, json!({"op": "paths", "term": "nobody"})).await, json!({"error": "not found"}));
    w.stop().await;
}

/// SF-261213-35: a path pushed up into the history is given with `lines` of history, and with `name` only the paths of
/// that name. Before, `paths` read the screen alone.
#[tokio::test]
async fn paths_with_the_history() {
    let w = Worker::start(None).await;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    // Two screens of other output after it: the screen is 30 rows.
    let script = format!("cd '{}' && echo ./x.md; echo ./y.md; seq 1 60; echo end; exec cat", dir.display());
    let (win, _) = window(&w, "t", &["/bin/sh", "-c", &script]).await;
    win.wait_output("end");
    let paths = |v: &Value| v["paths"].as_array().unwrap_or_else(|| panic!("{v}")).clone();
    let v = one(&w, json!({"op": "paths", "term": "t"})).await;
    assert!(!paths(&v).contains(&json!("./x.md")), "not on the screen: {v}");
    let v = one(&w, json!({"op": "paths", "term": "t", "lines": 2000})).await;
    assert!(paths(&v).contains(&json!("./x.md")) && paths(&v).contains(&json!("./y.md")), "{v}");
    let v = one(&w, json!({"op": "paths", "term": "t", "lines": 2000, "name": "x.md"})).await;
    assert_eq!(paths(&v), [json!("./x.md")], "{v}");
    w.stop().await;
}

/// SF-261213-30: besides the program's directory, the one the terminal opened in, after it and once.
#[tokio::test]
async fn paths_say_where_the_terminal_opened() {
    let w = Worker::start(None).await;
    let tmp = tempfile::tempdir().unwrap();
    let (opened, dir) = (tmp.path().canonicalize().unwrap(), tmp.path().canonicalize().unwrap().join("sub"));
    std::fs::create_dir(&dir).unwrap();
    let script = format!("cd '{}' && echo ./x.md; exec cat", dir.display());
    let args = ["--name", "t", "--cwd", opened.to_str().unwrap(), "--", "/bin/sh", "-c", &script];
    let win = Window::start(&w.pty_dir(), &args);
    id_of(&w.pty_dir(), "t").await;
    win.wait_output("./x.md");
    let canon = |v: &Value| v.as_str().and_then(|c| Path::new(c).canonicalize().ok());
    let end = Instant::now() + WAIT;
    let v = loop {
        let v = one(&w, json!({"op": "paths", "term": "t"})).await;
        if canon(&v["cwd"]).as_deref() == Some(dir.as_path()) || Instant::now() > end {
            break v;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let cwds: Vec<_> = v["cwds"].as_array().unwrap_or_else(|| panic!("{v}")).iter().map(canon).collect();
    assert_eq!(cwds, [Some(dir.clone()), Some(opened.clone())], "{v}");
    // A screen read keeps them to itself.
    let r = one(&w, json!({"op": "read", "term": "t", "lines": 0})).await;
    assert_eq!((&r["ok"], r.get("dirs")), (&json!(true), None), "{r}");
    w.stop().await;
}

/// An open waits its turn; nothing is opened for one who left meanwhile.
#[tokio::test]
async fn an_asker_that_left_opens_nothing() {
    let (w, log) = logging_worker(false, None).await;
    let mut first = w.connect(&json!({"op": "open", "app": "Terminal"}), TOKEN).await;
    let end = Instant::now() + Duration::from_secs(10);
    // The last thing the launcher writes.
    while !log.join("tty-1.txt").exists() {
        assert!(Instant::now() < end, "the first open did not launch");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let queued = w.connect(&open_cmd(None, None, "/tmp", &["echo", "x"]), TOKEN).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(queued);
    // Its turn comes after that one's.
    let _stays = w.connect(&open_cmd(None, Some("stays"), "/tmp", &[]), TOKEN).await;
    assert!(first.line(Duration::from_secs(15)).await.unwrap()["error"].is_string());
    let end = Instant::now() + Duration::from_secs(25);
    while !log.join("tty-2.txt").exists() {
        assert!(Instant::now() < end, "the last open did not launch");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(body(&log, 2).contains("--name 'stays'"), "{}", body(&log, 2));
    w.stop().await;
}

/// A holder of this process with `status` on top of the least there is. `answer` is what it says to every other op: a
/// line, nothing at all (none), or that it closes (empty). Those requests come out of the channel.
fn fake_holder(
    w: &Worker,
    status: Value,
    answer: impl Fn(&str) -> Option<String> + Send + 'static,
) -> (JoinHandle<()>, mpsc::UnboundedReceiver<rapp_term::pty::local::Head>) {
    fake_holder_with(w, move || status.clone(), answer)
}

/// [`fake_holder`] whose status is what `status` gives each time it is asked, on top of the least there is.
fn fake_holder_with(
    w: &Worker,
    status: impl Fn() -> Value + Send + 'static,
    answer: impl Fn(&str) -> Option<String> + Send + 'static,
) -> (JoinHandle<()>, mpsc::UnboundedReceiver<rapp_term::pty::local::Head>) {
    let dir = w.pty_dir();
    let token = rapp_term::pty::local::token(&dir).unwrap();
    let pid = std::process::id();
    let sock = dir.join(format!("pty/{pid}.sock"));
    let _ = std::fs::remove_file(&sock);
    let l = tokio::net::UnixListener::bind(sock).unwrap();
    let least = json!({"v": 2, "name": "fake", "command": "zsh -l", "cols": 80, "rows": 24, "activity": 5, "viewers": 0,
        "pid": pid, "key": "0123456789abcdef", "reply": true});
    let (tx, asked) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        let mut held = Vec::new();
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let Ok(head) = rapp_term::pty::local::read_head(&mut BufReader::new(&mut s), &token).await else { continue };
            let line = match head.op == "status" {
                true => {
                    let mut st = least.clone();
                    st.as_object_mut().unwrap().extend(status().as_object().unwrap().clone());
                    Some(format!("{st}\n"))
                }
                false => answer(&head.op),
            };
            if head.op != "status" {
                let _ = tx.send(head);
            }
            match line {
                Some(l) => drop(s.write_all(l.as_bytes()).await),
                None => held.push(s),
            }
        }
    });
    (task, asked)
}

const FAKE: &str = "term:pty:0123456789abcdef";

/// A send to a shell whose startup files still run, gates on (term-commands spec §15.5): a no to the question they ask goes in,
/// through the holder's `skip_ask`; anything else is refused, and says the shell is not up yet. A holder that does not say so
/// is as before.
#[cfg(unix)]
#[tokio::test]
async fn a_no_to_a_startup_question_goes_in_and_nothing_is_typed_over() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let said = |op: &str| match op {
        "say" => Some("{\"ok\":true,\"seq\":null}\n".to_string()),
        "skip_ask" => Some("{\"ok\":true,\"asks\":true,\"sent\":true,\"rev\":3}\n".to_string()),
        _ => None,
    };
    let zsh = json!({"fg": "zsh", "shell": true, "prompt": false, "say": true});
    let with = |more: Value| {
        let mut st = zsh.clone();
        st.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        st
    };
    // An older holder: its line is not empty, as far as is known.
    let (task, mut asked) = fake_holder(&w, zsh.clone(), said);
    let v = one(&w, send(None, FAKE, "n", 1)).await;
    assert_eq!((&v["error"], &v["why"]), (&json!("typed"), &json!("line")), "{v}");
    assert!(asked.try_recv().is_err());
    task.abort();
    let _ = task.await;
    // Held up by the question: the no goes, with no card, as the holder's own: it looks again and types what the question takes.
    let (task, mut asked) = fake_holder(&w, with(json!({"unhooked": true, "start_ask": true})), said);
    for no in ["n", "N", "no"] {
        let v = one(&w, send(None, FAKE, no, 1)).await;
        assert_eq!(v, json!({"ok": true, "term": FAKE, "seq": null}));
        let head = asked.recv().await.unwrap();
        assert_eq!((head.op.as_str(), head.go, head.quiet_ms, head.say), ("skip_ask", true, Some(3000), None));
    }
    // A yes would update: refused, and the line says what to do.
    for not in ["y", "echo hi"] {
        let v = one(&w, send(None, FAKE, not, 1)).await;
        assert_eq!((&v["error"], &v["why"]), (&json!("typed"), &json!("starting")), "{v}");
    }
    assert!(asked.try_recv().is_err());
    task.abort();
    let _ = task.await;
    // The question went meanwhile: nothing was typed.
    let gone = |op: &str| (op == "skip_ask").then(|| "{\"ok\":true,\"asks\":false,\"rev\":4}\n".to_string());
    let (task, _asked) = fake_holder(&w, with(json!({"unhooked": true, "start_ask": true})), gone);
    assert_eq!(one(&w, send(None, FAKE, "n", 1)).await, json!({"error": "changed", "term": FAKE}));
    task.abort();
    let _ = task.await;
    // Still starting, no question on the screen: refused as before.
    let (task, mut asked) = fake_holder(&w, with(json!({"unhooked": true})), said);
    let v = one(&w, send(None, FAKE, "n", 1)).await;
    assert_eq!((&v["error"], &v["why"]), (&json!("typed"), &json!("starting")), "{v}");
    assert!(asked.try_recv().is_err());
    task.abort();
    let _ = task.await;
    w.stop().await;
}

/// A holder from before `say`: with a status of its program it takes a reply for that status, which it checks itself.
#[tokio::test]
async fn an_old_window_is_told_apart() {
    let w = Worker::start(None).await;
    let old = |op: &str| Some(if op == "reply" { "{\"ok\":true}\n" } else { "{\"error\":\"unsupported\",\"v\":2}\n" }.to_string());
    let old_window = json!({"error": "old window", "term": FAKE});
    let (task, mut asked) = fake_holder(&w, json!({}), old);
    assert_eq!(one(&w, say(None, FAKE, "x", None)).await, old_window);
    assert!(asked.try_recv().is_err(), "without a state there is nothing it could check");
    assert_eq!(one(&w, json!({"op": "read", "term": FAKE, "lines": 0})).await, old_window);
    task.abort();
    let _ = task.await;
    let ps = |state: &str| json!({"ps": {"state": state, "since": 1, "stopped": 1, "seq": 4}});
    let (task, mut asked) = fake_holder(&w, ps("done"), old);
    assert_eq!(one(&w, say(None, "fake", "x", None)).await, json!({"ok": true, "term": FAKE, "seq": 4}));
    let sent = asked.try_recv().unwrap().reply.unwrap();
    assert_eq!((sent.seq, sent.text.as_deref(), sent.enter, sent.when), (Some(4), Some("x"), true, None));
    // Nobody opened it with a command: no answer, whoever asks.
    let (_boss, boss) = window(&w, "boss", CAT).await;
    assert_eq!(one(&w, say(Some(&boss), FAKE, "x", Some(4))).await, json!({"error": "not own", "term": FAKE}));
    task.abort();
    let _ = task.await;
    // It would send to a question too.
    let (_task, mut asked) = fake_holder(&w, ps("blocked"), old);
    assert_eq!(one(&w, say(None, FAKE, "x", None)).await, json!({"error": "asking", "term": FAKE}));
    assert!(asked.try_recv().is_err());
    w.stop().await;
}

/// Told apart: it was never reached, it has ended, and it may have the text.
#[tokio::test]
async fn a_say_without_an_answer_is_unsure() {
    let w = Worker::start(None).await;
    let new = json!({"say": true, "st": {"state": "idle", "seq": 3}});
    for (answer, error) in [(None, "unsure"), (Some(""), "unsure"), (Some("{\"error\":\"ended\"}\n"), "gone")] {
        let (task, mut asked) = fake_holder(&w, new.clone(), move |_| answer.map(str::to_string));
        // As long as it may be, however JSON writes it.
        let text = "\"".repeat(3000);
        assert_eq!(one(&w, say(None, FAKE, &text, None)).await, json!({"error": error, "term": FAKE}), "{answer:?}");
        let sent = asked.try_recv().unwrap().say.unwrap();
        assert!((sent.seq, sent.answer, sent.enter) == (Some(3), false, true) && sent.text.unwrap() == text);
        assert!(asked.try_recv().is_err(), "never twice");
        task.abort();
        let _ = task.await;
    }
    let sock = w.pty_dir().join(format!("pty/{}.sock", std::process::id()));
    std::fs::remove_file(&sock).unwrap();
    let _silent = tokio::net::UnixListener::bind(&sock).unwrap();
    assert_eq!(one(&w, say(None, FAKE, "x", None)).await, json!({"error": "busy"}));
    w.stop().await;
}

/// It was asked to end: it may do so yet.
#[tokio::test]
async fn an_end_without_an_answer_is_unsure() {
    let w = Worker::start(None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let kid = json!({"say": true, "by": {"dev": DEV, "term": boss, "name": "boss"}});
    for (answer, error) in [
        (None, "unsure"),
        (Some(""), "unsure"),
        (Some("{\"error\":\"ended\"}\n"), "gone"),
        (Some("{\"error\":\"unsupported\"}\n"), "old window"),
    ] {
        let (task, mut asked) = fake_holder(&w, kid.clone(), move |_| answer.map(str::to_string));
        assert_eq!(one(&w, end_own(Some(&boss), FAKE)).await, json!({"error": error, "term": FAKE}), "{answer:?}");
        assert_eq!(asked.try_recv().unwrap().op, "end");
        task.abort();
        let _ = task.await;
    }
    let sock = w.pty_dir().join(format!("pty/{}.sock", std::process::id()));
    std::fs::remove_file(&sock).unwrap();
    let _silent = tokio::net::UnixListener::bind(&sock).unwrap();
    assert_eq!(one(&w, end_own(Some(&boss), FAKE)).await, json!({"error": "busy"}));
    w.stop().await;
}

#[tokio::test]
async fn a_say_whose_asker_left_is_not_sent() {
    let w = Worker::start(None).await;
    let (_task, mut asked) = fake_holder(&w, json!({"say": true}), |_| Some("{\"ok\":true,\"seq\":null}\n".into()));
    // The other holder says nothing: the look at all of them takes half a second.
    let _silent = tokio::net::UnixListener::bind(w.pty_dir().join("pty/1.sock")).unwrap();
    let asker = w.connect(&say(None, FAKE, "x", None), TOKEN).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(asker);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(asked.try_recv().is_err(), "sent after the asker left");
    // Who waits is served.
    assert_eq!(one(&w, say(None, FAKE, "x", None)).await["ok"], true);
    assert_eq!(asked.try_recv().unwrap().op, "say");
    w.stop().await;
}

#[tokio::test]
async fn the_commands_are_off_with_terminals() {
    let w = Worker::start(Some(r#"{"allow":false}"#)).await;
    for req in [
        json!({"op": "told"}),
        json!({"op": "find", "term": "x"}),
        json!({"op": "read", "term": "x", "lines": 0}),
        open_cmd(None, None, "/tmp", &[]),
        say(None, "x", "x", None),
        end_own(None, "x"),
        json!({"op": "hist"}),
        show("x"),
        json!({"op": "delete", "keys": ["x"]}),
    ] {
        assert_eq!(one(&w, req).await, json!({"error": "terminal sessions are off"}));
    }
    w.stop().await;
}

/// The record of a terminal that is gone, and its timeline.
fn write_record(dir: &Path, snap: Value, timeline: &str) {
    let key = snap["key"].as_str().unwrap().to_string();
    let mut s = json!({"v": 1, "name": "t", "shell": "/bin/sh", "started": 10, "saved": 20});
    s.as_object_mut().unwrap().extend(snap.as_object().unwrap().clone());
    rapp_term::pty::saved::write(dir, &serde_json::from_value(s).unwrap()).unwrap();
    std::fs::create_dir_all(dir.join("hist")).unwrap();
    std::fs::write(rapp_term::pty::hist::path(dir, &key), timeline).unwrap();
}

const N1: &str = "1796734500T00";
const N2: &str = "1796734500T0A";

fn show(term: &str) -> Value {
    json!({"op": "show", "term": term})
}

/// Whether the snapshot and the timeline of `key` are there.
fn there(dir: &Path, key: &str) -> (bool, bool) {
    (rapp_term::pty::saved::path(dir, key).exists(), rapp_term::pty::hist::path(dir, key).exists())
}

#[tokio::test]
async fn hist_has_all_that_ended_newest_first() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    assert_eq!(one(&w, json!({"op": "hist"})).await, json!({"ok": true, "hist": []}));
    let by = json!({"dev": DEV, "term": FAKE, "name": "boss"});
    let end = |how: &str, at: u64| json!({"how": how, "at": at, "state": "done", "by": by});
    // What no timeline is read for: these are none.
    write_record(&dir, json!({"key": K1, "saved": 300}), "x");
    write_record(&dir, json!({"key": K2, "end": {"how": "signal", "at": 200}}), "x");
    write_record(&dir, json!({"key": N1, "end": end("ended", 400), "prog": "claude", "first": "修\u{202e}崩溃", "by": by, "cwd": "/secret", "cmd": "claude"}), "x");
    write_record(&dir, json!({"key": N2, "end": {"how": "exited", "at": 100}, "cleared": true}), "x");
    write_record(&dir, json!({"key": K3, "saved": 999}), "x");
    let (_task, _asked) = fake_holder(&w, json!({"key": K3}), |_| None);
    let row = |key: &str, saved: u64| json!({"key": key, "name": "t", "started": 10, "saved": saved});
    let with = |mut v: Value, more: Value| {
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        v
    };
    let want = [
        with(row(N1, 20), json!({"prog": "claude", "first": "修崩溃", "by": by, "end": end("ended", 400)})),
        row(K1, 300),
        with(row(K2, 20), json!({"end": {"how": "signal", "at": 200}})),
        with(row(N2, 20), json!({"end": {"how": "exited", "at": 100}})),
    ];
    assert_eq!(one(&w, json!({"op": "hist"})).await, json!({"ok": true, "hist": want}));
    // The user is asked about none of them any more, and all are history still.
    assert_eq!(one(&w, json!({"op": "forget"})).await["ok"], true);
    assert_eq!(one(&w, json!({"op": "hist"})).await["hist"], json!(want));
    w.stop().await;
}

#[tokio::test]
async fn show_takes_an_id_a_key_or_a_name() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let line = json!({"t": "open", "at": 1});
    let timeline = format!("{line}\n{{\"t\":\"half");
    write_record(&dir, json!({"key": N1, "name": "a", "cwd": "/x", "first": "why", "end": {"how": "exited", "at": 5}}), &timeline);
    write_record(&dir, json!({"key": K1, "name": "b"}), &timeline);
    write_record(&dir, json!({"key": K2, "name": "twice", "saved": 30}), &timeline);
    write_record(&dir, json!({"key": N2, "name": "twice", "saved": 40}), &timeline);
    // Named like the first one's key.
    write_record(&dir, json!({"key": K3, "name": "1796734599t00"}), &timeline);
    let id = |key: &str| format!("term:pty:{key}");
    for (term, key) in [
        (N1, N1),
        ("1796734500t00", N1),
        ("term:pty:1796734500t00", N1),
        ("a", N1),
        (K1, K1),
        ("term:pty:00000000000000a1", K1),
        ("b", K1),
        ("1796734599t00", K3),
    ] {
        let v = one(&w, show(term)).await;
        let got = (&v["ok"], &v["term"], &v["live"], &v["snap"]["key"], &v["lines"], &v["next"]);
        assert_eq!(got, (&json!(true), &json!(id(key)), &json!(false), &json!(key), &json!([line]), &Value::Null), "{term}");
    }
    let snap = &one(&w, show("a")).await["snap"];
    assert_eq!((&snap["name"], &snap["cwd"], &snap["first"], &snap["end"]["how"]), (&json!("a"), &json!("/x"), &json!("why"), &json!("exited")));
    assert_eq!(one(&w, show("twice")).await, json!({"error": "ambiguous", "ids": [id(N2), id(K2)]}));
    for none in ["nobody", "1796734500T99", "term:pty:1796734500T99", "term:pty:b", "term:pty:../x", "../x", ""] {
        assert_eq!(one(&w, show(none)).await, json!({"error": "not found"}), "{none}");
    }
    // A name is first that of one that is alive.
    let (win, live) = window(&w, "a", CAT).await;
    let key = live.strip_prefix("term:pty:").unwrap();
    for term in ["a", &live, key, &key.to_lowercase()] {
        let v = one(&w, show(term)).await;
        assert_eq!((&v["term"], &v["live"], &v["snap"]["name"], &v["lines"][0]["t"]), (&json!(live), &json!(true), &json!("a"), &json!("open")), "{term}");
    }
    assert_eq!(one(&w, show(N1)).await["term"], json!(id(N1)));
    // One whose holder is silent is alive still, and an id is one terminal's, whoever else is silent.
    let frozen = Frozen::new(&win);
    assert_eq!(one(&w, show(&live)).await["live"], true);
    assert_eq!(one(&w, show(N1)).await["live"], false);
    assert_eq!(one(&w, show("b")).await, json!({"error": "busy"}));
    drop(frozen);
    w.stop().await;
}

/// Some have only one of the two files.
#[tokio::test]
async fn show_makes_do_with_what_is_left() {
    use rapp_term::pty::{hist, saved};
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_record(&dir, json!({"key": N1}), "");
    std::fs::remove_file(hist::path(&dir, N1)).unwrap();
    let v = one(&w, show(N1)).await;
    assert_eq!((&v["ok"], &v["snap"]["name"], &v["lines"], &v["next"]), (&json!(true), &json!("t"), &json!([]), &Value::Null));
    // Gone since the page before.
    assert_eq!(one(&w, json!({"op": "show", "term": N1, "from": 9})).await["error"], "not found");
    write_record(&dir, json!({"key": N2}), "{\"t\":\"open\",\"at\":1}\n");
    saved::remove(&dir, N2);
    let v = one(&w, show(N2)).await;
    assert_eq!((&v["ok"], &v["snap"]["key"], &v["lines"][0]["t"]), (&json!(true), &json!(N2), &json!("open")));
    // One that has just started has neither.
    let (_task, _asked) = fake_holder(&w, json!({}), |_| None);
    let v = one(&w, show(FAKE)).await;
    assert_eq!((&v["ok"], &v["live"], &v["snap"]["name"], &v["lines"]), (&json!(true), &json!(true), &json!("fake"), &json!([])));
    // A file that cannot be read is not one that is not there.
    std::fs::remove_file(hist::path(&dir, N2)).unwrap();
    std::fs::create_dir(hist::path(&dir, N2)).unwrap();
    assert_eq!(one(&w, show(N2)).await, json!({"error": "unreadable", "term": format!("term:pty:{N2}")}));
    w.stop().await;
}

#[tokio::test]
async fn show_gives_a_long_timeline_in_pages() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    // Much to escape: a page must not become longer on the way than it is in the file.
    let text = "\u{1b}\"\\\n中".repeat(1000);
    let lines: Vec<Value> = (0..600).map(|n| json!({"t": "stop", "at": n, "state": "done", "seq": n, "text": text})).collect();
    let file: String = lines.iter().map(|l| format!("{l}\n")).collect();
    assert!(file.len() > 5 << 20, "{}", file.len());
    write_record(&dir, json!({"key": N1}), &file);
    let (mut got, mut from, mut pages) = (Vec::new(), json!(0), 0);
    while !from.is_null() {
        let v = one(&w, json!({"op": "show", "term": N1, "from": from})).await;
        assert!(v.to_string().len() < (2 << 20) + 1000, "{}", v.to_string().len());
        got.extend(v["lines"].as_array().unwrap().clone());
        from = v["next"].clone();
        pages += 1;
    }
    assert!(got == lines && pages > 2, "{} lines in {pages} pages", got.len());
    w.stop().await;
}

#[tokio::test]
async fn delete_takes_only_what_is_named() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    for key in [N1, N2, K1, K2] {
        write_record(&dir, json!({"key": key, "end": {"how": "exited", "at": 5}}), "{}\n");
    }
    assert_eq!(one(&w, json!({"op": "delete", "keys": []})).await, json!({"ok": true, "deleted": 0, "left": []}));
    assert_eq!(one(&w, json!({"op": "delete"})).await, json!({"error": "bad request"}));
    let (_win, live) = window(&w, "t", CAT).await;
    let key = live.strip_prefix("term:pty:").unwrap();
    // "t" is the name of them all.
    let keys = json!(["1796734500t00", format!("term:pty:{K1}"), live, "t", "../x"]);
    let left = json!([{"key": "../x", "why": "not found"}, {"key": key, "why": "alive"}, {"key": "t", "why": "not found"}]);
    assert_eq!(one(&w, json!({"op": "delete", "keys": keys})).await, json!({"ok": true, "deleted": 2, "left": left}));
    let files = [N1, K1, N2, K2, key].map(|k| there(&dir, k));
    assert_eq!(files, [(false, false), (false, false), (true, true), (true, true), (true, true)]);
    let hist = one(&w, json!({"op": "hist"})).await;
    assert_eq!(hist["hist"].as_array().unwrap().iter().map(|r| &r["key"]).collect::<Vec<_>>(), [N2, K2]);
    w.stop().await;
}

/// The one that gives no answer may be the terminal the record is of, restored by hand, with no snapshot of its own yet.
#[tokio::test]
async fn delete_does_nothing_past_a_silent_terminal() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_record(&dir, json!({"key": N1}), "{}\n");
    let sock = dir.join(format!("pty/{}.sock", std::process::id()));
    let delete = json!({"op": "delete", "keys": [N1]});
    for closes in [false, true] {
        let _ = std::fs::remove_file(&sock);
        let (l, token) = (tokio::net::UnixListener::bind(&sock).unwrap(), rapp_term::pty::local::token(&dir).unwrap());
        let task = tokio::spawn(async move {
            let mut held = Vec::new();
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let _ = rapp_term::pty::local::read_head(&mut BufReader::new(&mut s), &token).await;
                if !closes {
                    held.push(s);
                }
            }
        });
        assert_eq!(one(&w, delete.clone()).await, json!({"error": "text terminal busy"}), "{closes}");
        assert_eq!(there(&dir, N1), (true, true), "{closes}");
        task.abort();
    }
    std::fs::remove_file(&sock).unwrap();
    assert_eq!(one(&w, delete).await, json!({"ok": true, "deleted": 1, "left": []}));
    w.stop().await;
}

#[tokio::test]
async fn delete_says_that_a_window_may_still_come() {
    let (w, log) = logging_worker(false, None).await;
    let dir = w.pty_dir();
    write_snap(&dir, K1, "r1", "/bin/sh", None, now_secs() - 100, now_secs() - 5);
    let mut c = w.connect(&json!({"op": "restore", "keys": [K1]}), TOKEN).await;
    let end = Instant::now() + WAIT;
    while launches(&log) == 0 {
        assert!(Instant::now() < end, "the launcher never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let delete = json!({"op": "delete", "keys": [K1]});
    let left = |why: &str| json!({"ok": true, "deleted": 0, "left": [{"key": K1, "why": why}]});
    assert_eq!(one(&w, delete.clone()).await, left("restoring"));
    assert!(c.line(Duration::from_secs(20)).await.unwrap()["error"].is_string());
    assert_eq!(one(&w, delete).await, left("may come"));
    assert!(there(&dir, K1).0);
    w.stop().await;
}

#[tokio::test]
async fn history_is_in_no_event() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_record(&dir, json!({"key": N1, "name": "hush-n", "first": "hush-f"}), "{\"t\":\"stop\",\"at\":1,\"text\":\"hush-s\"}\n");
    assert!(one(&w, json!({"op": "hist"})).await.to_string().contains("hush-f"));
    assert!(one(&w, show("hush-n")).await.to_string().contains("hush-s"));
    assert_eq!(one(&w, show("hush-none")).await["error"], "not found");
    // A list, which goes to other devices, has only what can be restored, and not what it was for.
    assert!(!one(&w, json!({"op": "list"})).await.to_string().contains("hush-f"));
    assert_eq!(one(&w, json!({"op": "delete", "keys": [N1]})).await["deleted"], 1);
    let (events, err, _) = w.stop().await;
    assert!(!format!("{events:?}{err}").contains("hush"), "{events:?} {err}");
}

#[tokio::test]
async fn show_takes_a_name_as_hist_has_it() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_record(&dir, json!({"key": N1, "name": "a\u{202e}b\u{200b}"}), "{}\n");
    let name = one(&w, json!({"op": "hist"})).await["hist"][0]["name"].clone();
    assert_eq!(name, "ab");
    for name in ["ab", "a\u{202e}b\u{200b}"] {
        assert_eq!(one(&w, show(name)).await["snap"]["key"], N1, "{name:?}");
    }
    // Nobody could tell these two apart.
    write_record(&dir, json!({"key": N2, "name": "ab"}), "{}\n");
    assert_eq!(one(&w, show("ab")).await["error"], "ambiguous");
    w.stop().await;
}

/// One with another token, or of a version not understood here, never will say its name.
#[tokio::test]
async fn a_holder_that_refuses_for_good_hides_no_record() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    write_record(&dir, json!({"key": N1, "name": "a"}), "{}\n");
    let l = tokio::net::UnixListener::bind(dir.join(format!("pty/{}.sock", std::process::id()))).unwrap();
    let task = tokio::spawn(async move {
        loop {
            let (mut s, _) = l.accept().await.unwrap();
            let mut r = BufReader::new(&mut s).lines();
            let _ = (r.next_line().await, r.next_line().await);
            let _ = s.write_all(b"{\"error\":\"bad token\"}\n").await;
        }
    });
    assert_eq!(one(&w, show("a")).await["term"], json!(format!("term:pty:{N1}")));
    // It may be called so, and for the others that is as good as before.
    assert_eq!(one(&w, show("b")).await, json!({"error": "busy"}));
    assert_eq!(find(&w, "a").await, json!({"error": "busy"}));
    task.abort();
    w.stop().await;
}

// ---- the Host Agent terminal ----

/// Whether the row of `id` in `terms` has `host_agent`; the others never do.
fn marked(terms: &Value, id: &str) -> Vec<bool> {
    let rows = terms.as_array().unwrap();
    rows.iter().filter(|r| r["id"] != id).for_each(|r| assert!(r.get("host_agent").is_none(), "{r}"));
    rows.iter().filter(|r| r["id"] == id).map(|r| r["host_agent"] == true).collect()
}

#[tokio::test]
async fn mark_host_puts_host_agent_on_that_row_only() {
    let w = Worker::start(None).await;
    let (_a, a) = window(&w, "a", CAT).await;
    let (_b, _) = window(&w, "b", CAT).await;
    let (list, told, named) = host_rows(&w).await;
    assert_eq!((marked(&list, &a), marked(&told, &a), marked(&named, &a)), (vec![false], vec![false], vec![false]));
    assert_eq!(one(&w, json!({"op": "mark_host", "term": a})).await, json!({"ok": true}));
    let (list, told, named) = host_rows(&w).await;
    assert_eq!((marked(&list, &a), marked(&told, &a), marked(&named, &a)), (vec![true], vec![true], vec![true]));
    // None, or one that is not there: no row has it.
    for term in [Value::Null, json!("term:pty:00000000000000ff")] {
        assert_eq!(one(&w, json!({"op": "mark_host", "term": term})).await, json!({"ok": true}));
        let (list, told, named) = host_rows(&w).await;
        assert_eq!((marked(&list, &a), marked(&told, &a), marked(&named, &a)), (vec![false], vec![false], vec![false]));
    }
    w.stop().await;
}

#[tokio::test]
async fn a_mark_reaches_a_watch_at_once() {
    let dir = short_dir();
    let config = dir.path().join("term.json");
    std::fs::write(&config, r#"{"allow":true}"#).unwrap();
    let mut opts = rapp_term::serve::ServeOpts::new(config);
    opts.poll = Duration::from_secs(30);
    let pty_dir = opts.pty_dir.clone();
    rapp_term::pty::local::ensure_dirs(&pty_dir).unwrap();
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, _events) = mpsc::unbounded_channel();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(rapp_term::serve::serve(listener, TOKEN.into(), opts, tx, async {
        let _ = stopped.await;
    }));
    let _win = Window::start(&pty_dir, &["--name", "t", "--", "/bin/cat"]);
    pty::wait_status(&pty_dir, "t").await;
    let open = |req: Value| async move {
        let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (r, mut w) = s.into_split();
        w.write_all(format!("{req}\n{TOKEN}\n").as_bytes()).await.unwrap();
        Conn { lines: BufReader::new(r).lines(), w }
    };
    let mut watch = open(json!({"op": "watch"})).await;
    let first = watch.until_list(WAIT, |l| row_named(l, "t")).await;
    let id = first["terms"][0]["id"].as_str().unwrap().to_string();
    assert!(first["terms"][0].get("host_agent").is_none(), "{first}");
    let mut ask = open(json!({"op": "mark_host", "term": id})).await;
    assert_eq!(ask.next().await, json!({"ok": true}));
    watch.until_list(Duration::from_secs(1), |l| l["terms"][0]["host_agent"] == true).await;
    let mut ask = open(json!({"op": "mark_host", "term": null})).await;
    assert_eq!(ask.next().await, json!({"ok": true}));
    watch.until_list(Duration::from_secs(1), |l| l["terms"][0].get("host_agent").is_none()).await;
    let _ = stop.send(());
    let _ = server.await;
}

/// The rows of `list`, `told` and `named` (of the terminal `a`).
async fn host_rows(w: &Worker) -> (Value, Value, Value) {
    let list = one(w, json!({"op": "list"})).await["terms"].clone();
    let told = one(w, json!({"op": "told"})).await["terms"].clone();
    let named = one(w, json!({"op": "named", "name": "a"})).await["terms"].clone();
    (list, told, named)
}

// ---- the gates (exec-permission spec §4.4–§4.8) ----

/// A data root for a gated worker, with `kinds` open in its `local/trust.json`.
fn gate_root(kinds: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let open: Vec<Value> = kinds.iter().map(|k| json!({"kind": k, "since": 1, "device": "d"})).collect();
    let local = root.path().join("local");
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("trust.json"), json!({"version": 1, "open": open}).to_string()).unwrap();
    root
}

/// The audit lines written under `root` so far.
fn audit_lines(root: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root.join("local/audit")).into_iter().flatten().flatten() {
        out.extend(std::fs::read_to_string(e.path()).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()));
    }
    out.sort_by_key(|l| l["ts"].as_u64());
    out
}

/// A hooked shell in `cwd`, at its empty prompt; None when this machine's zsh has no hook here.
async fn prompt_window(w: &Worker, name: &str, cwd: &Path) -> Option<(Window, String)> {
    let win = Window::start(&w.pty_dir(), &["--name", name, "--cwd", cwd.to_str().unwrap(), "--", "/bin/zsh"]);
    let id = id_of(&w.pty_dir(), name).await;
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let v = w.ask(json!({"op": "named", "name": name})).await;
        if v[0]["terms"][0]["prompt"] == true {
            return Some((win, id));
        }
        if Instant::now() > end {
            eprintln!("note: zsh has no hook here; skipped");
            return None;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn send(who: Option<&str>, term: &str, text: &str, hold: u64) -> Value {
    json!({"op": "say", "here": DEV, "caller": who.map(caller), "term": term, "text": text, "enter": true, "keys": [], "hold": hold})
}

/// The row of `id` in the list.
async fn row_of(w: &Worker, id: &str) -> Value {
    let l = one(w, json!({"op": "list"})).await;
    l["terms"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned().unwrap_or(Value::Null)
}

fn person(term: &str, seq: &Value, key: &str, text: Option<&str>) -> Value {
    json!({"op": "reply", "term": term, "seq": seq, "keys": [key], "text": text})
}

#[tokio::test]
async fn a_command_waits_for_a_person_and_runs_once_allowed() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_d, cwd) = real_dir();
    let cwd = Path::new(&cwd);
    let Some((_win, id)) = prompt_window(&w, "sh1", cwd).await else { return };
    assert_eq!(one(&w, send(None, &id, "touch made", 1)).await, json!({"error": "waiting", "term": id}));
    let row = row_of(&w, &id).await;
    assert_eq!((&row["ps"]["app"], &row["ps"]["state"], &row["ps"]["ask"]["text"]), (&json!("rapp"), &json!("blocked"), &json!("touch made")), "{row}");
    assert_eq!((&row["card"]["kinds"], &row["card"]["by"]), (&json!(["touch"]), &json!("一个不在 rapp 终端里的程序")), "{row}");
    // The service's words as codes beside them (i18n spec §2.3).
    assert_eq!((&row["card"]["by_code"], &row["card"]["head"]["code"]), (&json!("gate_by_no_term"), &json!("gate_head")), "{row}");
    assert_eq!(row["card"]["head"]["act"], json!({"code": "gate_act_change", "args": {"a": "made", "n": 1}}), "{row}");
    // Run again: the same card, no second one.
    assert_eq!(one(&w, send(None, &id, "touch made", 1)).await, json!({"error": "waiting", "term": id}));
    // Another send meanwhile: this terminal asks already.
    assert_eq!(one(&w, send(None, &id, "touch other", 1)).await["error"], "asking");
    // A terminal cannot answer it.
    let seq = row["ps"]["seq"].clone();
    assert_eq!(one(&w, json!({"op": "say", "here": DEV, "term": id, "text": "1", "enter": false, "keys": [], "answer": seq})).await["error"], "only person");
    // Anything but the two keys is refused, and nothing goes in.
    assert_eq!(w.ask(person(&id, &seq, "Enter", None)).await, [json!({"error": "asking"})]);
    assert_eq!(w.ask(person(&id, &json!(seq.as_u64().unwrap() + 7), "Rapp-Allow-Once", None)).await, [json!({"error": "changed"})]);
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    let made = cwd.join("made");
    let end = Instant::now() + Duration::from_secs(10);
    while !made.exists() {
        assert!(Instant::now() < end, "never ran");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Told once, then it is a new send.
    let r = one(&w, send(None, &id, "touch made", 1)).await;
    assert_eq!((&r["ok"], &r["term"]), (&json!(true), &json!(id)), "{r}");
    wait_named_prompt(&w, "sh1").await;
    assert_eq!(one(&w, send(None, &id, "touch made", 1)).await["error"], "waiting");
    let seq = row_of(&w, &id).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Deny", Some("别动"))).await, [json!({"ok": true})]);
    let r = one(&w, send(None, &id, "touch made", 1)).await;
    assert_eq!((&r["error"], &r["why"], &r["said"]), (&json!("denied"), &json!("denied"), &json!("别动")), "{r}");
    assert!(row_of(&w, &id).await["ps"].is_null(), "the card is gone");
    let lines = audit_lines(root.path());
    let decided: Vec<&str> = lines.iter().map(|l| l["decision"].as_str().unwrap()).collect();
    assert_eq!(decided, ["allowed_once", "denied"], "{lines:?}");
    assert_eq!((&lines[0]["text"], &lines[0]["who"], &lines[0]["via"]), (&json!("touch made"), &json!("person"), &json!("send")));
    assert_eq!(lines[1]["said"], "别动");
    w.stop().await;
}

/// A card is shown in its target's window, and y or n typed there (half a second after the line came) is a person's
/// answer from this device, audited `at: window`.
#[tokio::test]
async fn a_card_reaches_the_targets_window() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_d, cwd) = real_dir();
    let cwd = Path::new(&cwd);
    // The only test of y and n typed in a real window (y allows nothing, n refuses): where zsh is, it runs, and a zsh
    // with no hook is a failure.
    let Some((mut win, id)) = prompt_window(&w, "acc", cwd).await else {
        assert!(!Path::new("/bin/zsh").exists(), "zsh is here but never came to a hooked prompt: the window's y/n went untested");
        eprintln!("note: no zsh here; the window's y/n is not tested");
        return;
    };
    assert_eq!(one(&w, send(None, &id, "touch made", 1)).await["error"], "waiting");
    win.wait_output("rApp：一个不在 rapp 终端里的程序 要在 ");
    win.wait_output("里改 made · touch made —— 按 n");
    tokio::time::sleep(Duration::from_millis(700)).await;
    // A y there allows nothing (SF-261213-08): a program can type into the window. It is typing, which voids the card.
    win.type_in(b"y");
    let r = one(&w, send(None, &id, "touch made", 3)).await;
    assert_eq!((&r["error"], &r["why"]), (&json!("denied"), &json!("void")), "{r}");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!cwd.join("made").exists(), "a y in the window ran it");
    let l = audit_lines(root.path()).pop().unwrap();
    assert_eq!(l["decision"], "void", "{l}");
    assert!(audit_lines(root.path()).iter().all(|l| l["decision"] != "allowed_once"));
    // The y is on zsh's line: a fresh prompt for what follows.
    win.type_in(b"\x03");
    // n: refused, and nothing runs.
    wait_named_prompt(&w, "acc").await;
    let before = win.output().matches("里改 nope · touch nope").count();
    assert_eq!(one(&w, send(None, &id, "touch nope", 1)).await["error"], "waiting");
    let end = Instant::now() + Duration::from_secs(10);
    while win.output().matches("里改 nope · touch nope").count() == before {
        assert!(Instant::now() < end, "the line never came");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    win.type_in(b"n");
    let r = one(&w, send(None, &id, "touch nope", 5)).await;
    assert_eq!((&r["error"], &r["why"], &r["said"]), (&json!("denied"), &json!("denied"), &Value::Null), "{r}");
    assert!(!cwd.join("nope").exists());
    let l = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&l["decision"], &l["at"]), (&json!("denied"), &json!("window")), "{l}");
    assert!(row_of(&w, &id).await["card"].is_null(), "the card is gone");
    w.stop().await;
}

/// Waits until the shell `name` is at its empty prompt again.
async fn wait_named_prompt(w: &Worker, name: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let v = w.ask(json!({"op": "named", "name": name})).await;
        if v[0]["terms"][0]["prompt"] == true {
            return;
        }
        assert!(Instant::now() < end, "never at the prompt: {v:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn typing_voids_the_card() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_d, cwd) = real_dir();
    let Some((mut win, id)) = prompt_window(&w, "sh2", Path::new(&cwd)).await else { return };
    assert_eq!(one(&w, send(None, &id, "touch nope", 1)).await["error"], "waiting");
    let seq = row_of(&w, &id).await["ps"]["seq"].clone();
    win.type_in(b"x");
    let r = one(&w, send(None, &id, "touch nope", 3)).await;
    assert_eq!((&r["error"], &r["why"]), (&json!("denied"), &json!("void")), "{r}");
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Allow-Once", None)).await, [json!({"error": "changed"})]);
    assert!(!Path::new(&cwd).join("nope").exists());
    assert_eq!(audit_lines(root.path()).last().unwrap()["decision"], "void");
    w.stop().await;
}

#[tokio::test]
async fn only_the_host_gets_what_is_open_and_never_is_never_open() {
    let root = gate_root(&["read-only", "rm", "delete"]);
    let w = Worker::start_gated(root.path()).await;
    let (_d, cwd) = real_dir();
    let Some((_win, id)) = prompt_window(&w, "sh3", Path::new(&cwd)).await else { return };
    let (_h, host) = window(&w, "host", CAT).await;
    let (_o, other) = window(&w, "other", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": host})).await, json!({"ok": true}));
    let r = one(&w, send(Some(&host), &id, "ls", 1)).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_named_prompt(&w, "sh3").await;
    let lines = audit_lines(root.path());
    assert_eq!((&lines[0]["decision"], &lines[0]["kind"], &lines[0]["caller"]["name"]), (&json!("open"), &json!(["ls"]), &json!("host")));
    assert_eq!((&lines[0]["by"], &lines[0]["host"]), (&json!(["read-only"]), &json!(true)), "what let it through");
    // Not the Host: asked.
    assert_eq!(one(&w, send(Some(&other), &id, "ls", 1)).await["error"], "waiting");
    let seq = row_of(&w, &id).await["ps"]["seq"].clone();
    assert_eq!(row_of(&w, &id).await["card"]["by"], "other");
    w.ask(person(&id, &seq, "Rapp-Deny", None)).await;
    let last = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&last["decision"], &last["host"]), (&json!("denied"), &json!(false)), "{last}");
    // Always asked, though `rm` and `delete` are in the file.
    assert_eq!(one(&w, send(Some(&host), &id, "rm -rf /", 1)).await["error"], "waiting");
    let row = row_of(&w, &id).await;
    assert_eq!((&row["card"]["never"], &row["card"]["never_label"]), (&json!("delete"), &json!("追不回的删改")), "{row}");
    assert_eq!(row["card"]["never_label_code"], "gate_never_delete", "{row}");
    w.ask(person(&id, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    let last = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&last["decision"], &last["host"]), (&json!("denied"), &json!(true)), "the Host's card: {last}");
    // Part of it open is not enough.
    assert_eq!(one(&w, send(Some(&host), &id, "ls; touch y", 1)).await["error"], "waiting");
    w.ask(person(&id, &row_of(&w, &id).await["ps"]["seq"], "Rapp-Deny", None)).await;
    // A program that reports its state is told a sentence: no card.
    let (_a, agent) = window(&w, "agent", &["/bin/sh", "-c", "printf '\\033]7501;state=idle\\007'; exec cat"]).await;
    let seq = wait_st(&w, &agent, "idle").await;
    // Its status comes before `exec cat`: while `sh` is still in front, that is a shell with a line typed.
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &agent).await["fg"] != "cat" {
        assert!(Instant::now() < end, "cat never in front: {}", row_of(&w, &agent).await);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut to_agent = send(Some(&other), &agent, "do the thing", 1);
    to_agent["seq"] = json!(seq);
    let r = one(&w, to_agent).await;
    assert_eq!(r["ok"], true, "{r}");
    // A program that does not: literal, asked.
    let (_c, cat) = window(&w, "plain", CAT).await;
    let r = one(&w, send(Some(&host), &cat, "anything", 1)).await;
    assert_eq!(r["error"], "waiting", "{r}");
    assert!(row_of(&w, &cat).await["card"]["kinds"][0].as_str().unwrap().starts_with("lit:"));
    w.stop().await;
}

/// Codex 0.172.0 asking to run `rows` (its `$ ` rows), as it draws it, then taking keys as `cat` does. `title`: the
/// question above them.
fn codex_asks(title: &str, rows: &[&str]) -> Vec<String> {
    let cmd: String = rows.iter().map(|r| format!("  {r}\n")).collect();
    let screen = format!(
        "  {title}\n\n  Environment: local\n\n{cmd}\n› 1. Yes, proceed (y)\n  2. Yes, and don't ask again (p)\n  3. No, and tell Codex what to do differently (esc)\n\n  Press enter to confirm or esc to cancel\n"
    );
    let script = "printf '%s' \"$1\"; printf '\\033]7501;state=blocked:kind=permission:app=codex\\007'; exec cat";
    vec!["/bin/sh".into(), "-c".into(), script.into(), "sh".into(), screen]
}

/// Until `kid`'s `ps.ask` has been read.
async fn wait_ask(w: &Worker, kid: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let row = row_of(w, kid).await;
        if !row["ps"]["ask"].is_null() {
            return row;
        }
        assert!(Instant::now() < end, "never read: {row}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn codex_questions_are_read_off_its_screen() {
    // `lit:e3b0c44298fc1c14` is the literal kind of nothing: opened, it opens nothing.
    let root = gate_root(&["read-only", "lit:e3b0c44298fc1c14"]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, boss) = window(&w, "boss", CAT).await;
    one(&w, json!({"op": "mark_host", "term": boss})).await;
    let answer = |kid: &str, seq: u64, flag: &str| {
        json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": "", "enter": false, "keys": [], "answer": seq, flag: true})
    };
    const RUN: &str = "Would you like to run the following command?";
    let start = |argv: Vec<String>, name: &'static str| {
        let w = &w;
        let boss = boss.clone();
        async move {
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            child(w, name, &argv, &boss, "boss").await
        }
    };
    // Read: open, so the Host's `--allow-once` presses `y`.
    let (win, kid) = start(codex_asks(RUN, &["$ ls -la"]), "cx1").await;
    let row = wait_ask(&w, &kid).await;
    assert_eq!((&row["ps"]["ask"]["text"], &row["ps"]["ask"]["whole"]), (&json!("ls -la"), &json!(true)), "{row}");
    let seq = row["st"]["seq"].as_u64().unwrap();
    // One that is not the question now: said so, not sent as nothing.
    assert_eq!(one(&w, answer(&kid, seq + 5, "allow_once")).await["error"], "changed");
    assert_eq!(one(&w, answer(&kid, seq + 5, "deny")).await["error"], "changed");
    let r = one(&w, answer(&kid, seq, "allow_once")).await;
    assert_eq!(r["ok"], true, "{r}");
    win.wait_output("y");
    // Read, not open: a person's.
    let (win2, kid2) = start(codex_asks(RUN, &["$ touch a.txt"]), "cx2").await;
    let seq2 = wait_ask(&w, &kid2).await["st"]["seq"].as_u64().unwrap();
    assert_eq!(one(&w, answer(&kid2, seq2, "allow_once")).await["error"], "only person");
    assert_eq!(one(&w, answer(&kid2, seq2, "deny")).await["ok"], true);
    win2.wait_output("\u{1b}");
    // Not read (edits): the literal kind of nothing, open in the file and never open.
    let (_w3, kid3) = start(codex_asks("Would you like to make the following edits?", &["$ ls"]), "cx3").await;
    let seq3 = wait_st(&w, &kid3, "blocked").await;
    assert!(row_of(&w, &kid3).await["ps"]["ask"].is_null());
    assert_eq!(one(&w, answer(&kid3, seq3, "allow_once")).await["error"], "only person");
    w.stop().await;
}

/// dsh-tui (0.3.0-rc.3) with `panel` as its box, drawn the way it does (`gui/test/term/dsh_samples`), and the report it
/// sends for every box; then it takes keys as `cat` does. No panel: only the report.
fn dsh_asks(panel: &[&str]) -> Vec<String> {
    let rule = "─".repeat(40);
    let mut rows: Vec<&str> = vec![];
    if !panel.is_empty() {
        rows.extend(["› RUNX now", "○ Tool / bash · ls -la", "  $ ls -la", "  Probe the box", "dsh> Complete or press Esc in the panel below.", &rule]);
        rows.extend(panel);
        rows.extend(["session RUNX now · /tmp", " deepseek-flash · high · running"]);
    }
    let screen = rows.join("\r\n");
    let script = "printf '%s' \"$1\"; printf '\\033]7501;state=blocked:app=dsh:kind=question:msg=V2FpdGluZyBmb3IgeW91ciBpbnB1dOKApg==\\007'; exec cat";
    vec!["/bin/sh".into(), "-c".into(), script.into(), "sh".into(), screen]
}

const DSH_REQUEST: &[&str] = &["Approval required", " Tool / bash", " Allow this operation with danger-full-access permissions: Probe", "", " [a] Allow once   [r] Reject"];
const DSH_QUESTION: &[&str] =
    &["Question · Color", "Which color do you want?", "", " ❯ Red", "   Blue", "   Other answer…", "", " ↑/↓ move · Enter select · Esc cancel"];

#[tokio::test]
async fn a_dsh_request_is_only_a_persons_and_its_question_anyones() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, boss) = window(&w, "boss", CAT).await;
    one(&w, json!({"op": "mark_host", "term": boss})).await;
    let start = |panel: &'static [&'static str], name: &'static str| {
        let (w, boss) = (&w, boss.clone());
        async move {
            let argv = dsh_asks(panel);
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            child(w, name, &argv, &boss, "boss").await
        }
    };
    let keys = |kid: &str, seq: u64, text: &str, keys: &[&str], enter: bool| {
        json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": text, "enter": enter, "keys": keys, "answer": seq})
    };
    // A request to run something: dsh reports a question, rapp takes it for a permission.
    let (win, kid) = start(DSH_REQUEST, "dsh1").await;
    let row = wait_ask(&w, &kid).await;
    assert_eq!((&row["ps"]["kind"], &row["ps"]["ask"]["kind"], &row["ps"]["ask"]["text"]), (&json!("permission"), &json!("command"), &json!("ls -la")), "{row}");
    let seq = row["st"]["seq"].as_u64().unwrap();
    // The one who opened it cannot press "Allow once": not `a`, not Enter, not `y`, not `--allow-once`.
    for (text, k, enter) in [("a", &[][..], false), ("", &["Enter"][..], false), ("y", &[][..], true), ("a", &["Enter"][..], false)] {
        let r = one(&w, keys(&kid, seq, text, k, enter)).await;
        assert_eq!(r["error"], "only person", "{text:?} {k:?}: {r}");
    }
    let r = one(&w, json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": "", "enter": false, "keys": [], "answer": seq, "allow_once": true})).await;
    assert_eq!(r["error"], "only person", "{r}");
    // A person may.
    let r = w.ask(json!({"op": "reply", "term": kid, "seq": seq, "text": "a"})).await;
    assert_eq!(r, [json!({"ok": true})]);
    win.wait_output("a");
    // Before its screen was read: a permission too.
    let (_w2, kid2) = start(&[], "dsh2").await;
    let seq2 = wait_st(&w, &kid2, "blocked").await;
    let row2 = row_of(&w, &kid2).await;
    assert_eq!((&row2["ps"]["kind"], &row2["ps"]["ask"]), (&json!("permission"), &Value::Null), "{row2}");
    assert_eq!(one(&w, keys(&kid2, seq2, "a", &[], false)).await["error"], "only person");
    // A question it shows is a question: the text is the answer.
    let (win3, kid3) = start(DSH_QUESTION, "dsh3").await;
    let row3 = wait_ask(&w, &kid3).await;
    assert_eq!((&row3["ps"]["kind"], &row3["ps"]["ask"]["options"]), (&json!("question"), &json!(["Red", "Blue"])), "{row3}");
    let r = one(&w, keys(&kid3, row3["st"]["seq"].as_u64().unwrap(), "Blue", &[], true)).await;
    assert_eq!(r["ok"], true, "{r}");
    win3.wait_output("Blue");
    let decided: Vec<String> = audit_lines(root.path()).iter().map(|l| l["decision"].as_str().unwrap().to_string()).collect();
    // The person's answer is counted as one (a text, not the keys rapp would send for "Allow once").
    assert_eq!(decided, ["refused", "refused", "refused", "refused", "refused", "answered", "refused"], "{decided:?}");
    w.stop().await;
}

#[tokio::test]
async fn a_dsh_request_is_allowed_with_a_and_refused_with_r() {
    let root = gate_root(&["read-only"]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, boss) = window(&w, "boss", CAT).await;
    one(&w, json!({"op": "mark_host", "term": boss})).await;
    let start = |name: &'static str| {
        let (w, boss) = (&w, boss.clone());
        async move {
            let argv = dsh_asks(DSH_REQUEST);
            let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
            child(w, name, &argv, &boss, "boss").await
        }
    };
    let answer = |kid: &str, seq: u64, flag: &str| {
        json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": "", "enter": false, "keys": [], "answer": seq, flag: true})
    };
    // What is open (`ls -la` only reads): the Host's `--allow-once` presses `a`, as with any permission.
    let (win, kid) = start("dsh-a").await;
    let seq = wait_ask(&w, &kid).await["st"]["seq"].as_u64().unwrap();
    let r = one(&w, answer(&kid, seq, "allow_once")).await;
    assert_eq!(r["ok"], true, "{r}");
    win.wait_output("a");
    // Its `--deny` presses `r`.
    let (win2, kid2) = start("dsh-r").await;
    let seq2 = wait_ask(&w, &kid2).await["st"]["seq"].as_u64().unwrap();
    assert_eq!(one(&w, answer(&kid2, seq2, "deny")).await["ok"], true);
    win2.wait_output("r");
    // A person's `a` and `r` from the phone count as allowed once and refused.
    let (win3, kid3) = start("dsh-p").await;
    let seq3 = wait_ask(&w, &kid3).await["st"]["seq"].clone();
    assert_eq!(w.ask(person(&kid3, &seq3, "a", None)).await, [json!({"ok": true})]);
    win3.wait_output("a");
    let (win4, kid4) = start("dsh-q").await;
    let seq4 = wait_ask(&w, &kid4).await["st"]["seq"].clone();
    assert_eq!(w.ask(person(&kid4, &seq4, "r", None)).await, [json!({"ok": true})]);
    win4.wait_output("r");
    let decided: Vec<(String, String)> =
        audit_lines(root.path()).iter().map(|l| (l["who"].as_str().unwrap().into(), l["decision"].as_str().unwrap().into())).collect();
    let want = [("term", "allowed_once"), ("term", "denied"), ("person", "allowed_once"), ("person", "denied")];
    assert_eq!(decided, want.map(|(a, b)| (a.to_string(), b.to_string())), "{decided:?}");
    w.stop().await;
}

/// A program that asks `msg` (a permission of Claude Code's), then takes keys as `cat` does.
fn asks(msg: &str, kind: &str) -> Vec<String> {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(msg);
    let osc = format!("printf '\\033]7501;state=blocked:kind={kind}:app=claude-code:msg={b64}\\007'; exec cat");
    vec!["/bin/sh".into(), "-c".into(), osc]
}

#[tokio::test]
async fn permission_questions_take_only_allow_once_or_deny() {
    let root = gate_root(&["read-only"]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, boss) = window(&w, "boss", CAT).await;
    one(&w, json!({"op": "mark_host", "term": boss})).await;
    let answer = |kid: &str, seq: u64, flag: &str| {
        let mut v = json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": "", "enter": false, "keys": [], "answer": seq});
        if !flag.is_empty() {
            v[flag] = json!(true);
        }
        v
    };
    let ls = asks("approve Bash: ls", "permission");
    let ls: Vec<&str> = ls.iter().map(String::as_str).collect();
    let (win, kid) = child(&w, "kid", &ls, &boss, "boss").await;
    let seq = wait_st(&w, &kid, "blocked").await;
    // A choice's character is no answer any more.
    assert_eq!(one(&w, say(Some(&boss), &kid, "1", Some(seq))).await, json!({"error": "only person", "term": kid}));
    // A note: on the row, and nothing sent.
    let note = json!({"op": "say", "here": DEV, "caller": caller(&boss), "term": kid, "text": "", "enter": false, "keys": [], "answer": seq, "note": "看过了，可以"});
    assert_eq!(one(&w, note).await["ok"], true);
    assert_eq!(row_of(&w, &kid).await["notes"], json!([{"by": "boss", "text": "看过了，可以"}]));
    let r = one(&w, answer(&kid, seq, "allow_once")).await;
    assert_eq!(r["ok"], true, "{r}");
    win.wait_output("1");
    let touch = asks("approve Bash: touch a.txt", "permission");
    let touch: Vec<&str> = touch.iter().map(String::as_str).collect();
    let (win2, kid2) = child(&w, "kid2", &touch, &boss, "boss").await;
    let seq2 = wait_st(&w, &kid2, "blocked").await;
    assert_eq!(one(&w, answer(&kid2, seq2, "allow_once")).await["error"], "only person", "touch is not open");
    assert_eq!(one(&w, answer(&kid2, seq2, "deny")).await["ok"], true);
    win2.wait_output("\u{1b}");
    // Not the Host: nothing it is let do once.
    let (_k3, kid3) = child(&w, "kid3", &ls, &boss, "boss").await;
    let seq3 = wait_st(&w, &kid3, "blocked").await;
    one(&w, json!({"op": "mark_host", "term": null})).await;
    assert_eq!(one(&w, answer(&kid3, seq3, "allow_once")).await["error"], "only person");
    // A login: only a person.
    let auth = asks("sign in", "auth");
    let auth: Vec<&str> = auth.iter().map(String::as_str).collect();
    let (_k4, kid4) = child(&w, "kid4", &auth, &boss, "boss").await;
    let seq4 = wait_st(&w, &kid4, "blocked").await;
    assert_eq!(one(&w, answer(&kid4, seq4, "deny")).await["error"], "only person");
    let decided: Vec<String> = audit_lines(root.path()).iter().map(|l| l["decision"].as_str().unwrap().to_string()).collect();
    assert_eq!(decided, ["refused", "allowed_once", "refused", "denied", "refused"], "{decided:?}");
    // The Host's answer: what was open that let it, as on an `open` line.
    let once = audit_lines(root.path()).into_iter().find(|l| l["decision"] == "allowed_once").unwrap();
    assert_eq!((&once["who"], &once["by"], &once["host"]), (&json!("term"), &json!(["read-only"]), &json!(true)), "{once}");
    let denied = audit_lines(root.path()).into_iter().find(|l| l["decision"] == "denied").unwrap();
    assert!(denied.get("by").is_none(), "{denied}");
    w.stop().await;
}

/// A person's keys to `term`'s question at `seq`; the audit line it wrote.
async fn person_keys(w: &Worker, root: &Path, term: &str, seq: u64, keys: &[&str]) -> Value {
    let r = one(w, json!({"op": "reply", "term": term, "seq": seq, "keys": keys})).await;
    assert_eq!(r, json!({"ok": true}), "{term} {keys:?}");
    let last = audit_lines(root).pop().unwrap();
    assert_eq!((&last["who"], &last["via"], &last["target"]["id"]), (&json!("person"), &json!("answer"), &json!(term)), "{last}");
    last
}

#[tokio::test]
async fn a_permission_answer_is_audited_as_allowed() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, boss) = window(&w, "boss", CAT).await;
    one(&w, json!({"op": "mark_host", "term": boss})).await;
    let cargo = asks("approve Bash: cargo test", "permission");
    let cargo: Vec<&str> = cargo.iter().map(String::as_str).collect();
    // A person's own terminal: allowed once, then refused, and neither the Host's.
    let (_m, mine) = window(&w, "mine", &cargo).await;
    let seq = wait_st(&w, &mine, "blocked").await;
    let l = person_keys(&w, root.path(), &mine, seq, &["1"]).await;
    assert_eq!((&l["decision"], &l["kind"], &l["host"]), (&json!("allowed_once"), &json!(["cargo test"]), &json!(false)), "{l}");
    let (_m2, mine2) = window(&w, "mine2", &cargo).await;
    let seq = wait_st(&w, &mine2, "blocked").await;
    let l = person_keys(&w, root.path(), &mine2, seq, &["Esc"]).await;
    assert_eq!((&l["decision"], &l["host"]), (&json!("denied"), &json!(false)), "{l}");
    // A choice for good: not counted.
    let (_m3, mine3) = window(&w, "mine3", &cargo).await;
    let seq = wait_st(&w, &mine3, "blocked").await;
    assert_eq!(person_keys(&w, root.path(), &mine3, seq, &["2"]).await["decision"], "answered");
    // Opened by the Host, while serve does not know yet which device it is on: not the Host's.
    let (_k0, kid0) = child(&w, "kid0", &cargo, &boss, "boss").await;
    let seq = wait_st(&w, &kid0, "blocked").await;
    assert_eq!(person_keys(&w, root.path(), &kid0, seq, &["1"]).await["host"], false);
    // Any `rapp term` command says it.
    let (_k1, kid1) = child(&w, "kid1", &cargo, &boss, "boss").await;
    let seq = wait_st(&w, &kid1, "blocked").await;
    assert_eq!(one(&w, say(Some(&boss), &kid1, "1", Some(seq))).await["error"], "only person");
    let l = person_keys(&w, root.path(), &kid1, seq, &["1"]).await;
    assert_eq!((&l["decision"], &l["host"]), (&json!("allowed_once"), &json!(true)), "{l}");
    // Opened by a terminal of that id on another device: not the Host's.
    let (_k2, kid2) = child_of(&w, "kid2", &cargo, "dev2", &boss, "boss").await;
    let seq = wait_st(&w, &kid2, "blocked").await;
    assert_eq!(person_keys(&w, root.path(), &kid2, seq, &["Esc"]).await["host"], false);
    // The Host's own question.
    let (_h, host) = window(&w, "host", &cargo).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    let seq = wait_st(&w, &host, "blocked").await;
    let l = person_keys(&w, root.path(), &host, seq, &["Esc"]).await;
    assert_eq!((&l["decision"], &l["host"]), (&json!("denied"), &json!(true)), "{l}");
    w.stop().await;
}

/// What `rapp_net::trust::DEFAULTS` opens for the Host.
const DEFAULT_OPEN: [&str; 14] =
    ["read-only", "read-file", "write-in-dir", "trust-dir", "claude", "codex", "opencode", "agy", "echo", "printf", "sleep", "true", "cd", "clear"];

/// SF-261213-31 ③: an AI agent the Host starts in a terminal of `rapp term` is outside the Host's sandbox and could read
/// rApp's `local/`. Opened with one, or sent one at a shell's prompt, it waits for a person, though its program is open by
/// default; what else is open still goes.
#[tokio::test]
async fn a_new_agent_the_host_starts_waits_for_a_person() {
    let root = gate_root(&DEFAULT_OPEN);
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let w = Worker::start_opts(dir, None, None, Some(&script), Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_b, boss) = window(&w, "boss", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": boss})).await, json!({"ok": true}));
    let (_d, cwd) = real_dir();
    for argv in [&["claude", "--model", "claude-sonnet-5-5"][..], &["codex", "-m", "gpt-6-luna"], &["env", "A=1", "opencode"]] {
        let mut open = open_cmd(Some(&boss), None, &cwd, argv);
        open["hold"] = json!(1);
        let v = one(&w, open).await;
        assert_eq!(v["error"], "waiting", "{argv:?}: {v}");
        let row = row_of(&w, v["term"].as_str().unwrap()).await;
        // As it will run (rApp names the conversation of claude and opencode).
        let text = row["ps"]["ask"]["text"].as_str().unwrap_or("");
        assert!(text.starts_with(&argv.join(" ")) || text.starts_with(argv[0]) && text.ends_with(&argv[1..].join(" ")), "{row}");
        assert_eq!(row["card"]["host"], true, "{row}");
        w.ask(person(v["term"].as_str().unwrap(), &row["ps"]["seq"], "Rapp-Deny", None)).await;
    }
    // What else is open goes as before.
    let v = one(&w, open_cmd(Some(&boss), Some("e"), &cwd, &["echo", "hi"])).await;
    assert_eq!(v["ok"], true, "{v}");
    // At a shell's prompt: the same.
    let Some((_win, sh)) = prompt_window(&w, "sh", Path::new(&cwd)).await else { return };
    assert_eq!(one(&w, send(Some(&boss), &sh, "cd /tmp && codex -m gpt-6-luna", 1)).await["error"], "waiting");
    let row = row_of(&w, &sh).await;
    w.ask(person(&sh, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    wait_named_prompt(&w, "sh").await;
    assert_eq!(one(&w, send(Some(&boss), &sh, "echo ok", 1)).await["ok"], true);
    let lines = audit_lines(root.path());
    assert!(lines.iter().any(|l| l["decision"] == "open" && l["kind"] == json!(["echo"])), "{lines:?}");
    assert!(!lines.iter().any(|l| l["decision"] == "open" && l["kind"].as_array().is_some_and(|k| k.iter().any(|k| ["claude", "codex", "opencode"].contains(&k.as_str().unwrap_or(""))))), "{lines:?}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// SF-261213-31 ③, second round: Claude Code the Host starts in the crew's sandbox (the settings rApp writes in `local/`)
/// starts as before, with no card, and is audited as open; the same program with a sandbox that does not keep it off
/// `local/` waits for a person.
#[tokio::test]
async fn a_crew_the_host_starts_in_its_sandbox_needs_no_card() {
    use rapp_term::gate::crew;
    let root = gate_root(&DEFAULT_OPEN);
    let local = root.path().join("local");
    let home = rapp_net::config::user_home().unwrap();
    let f = local.join(crew::FILE);
    std::fs::write(&f, crew::text(&crew::settings(std::slice::from_ref(&local), root.path(), &home))).unwrap();
    // A stand-in for Claude Code, first on the shells' PATH: it only writes down what it was given.
    let bin = tempfile::tempdir().unwrap();
    let claude = bin.path().join("claude");
    std::fs::write(&claude, "#!/bin/sh\nprintf '%s\\n' \"$@\" > ran.txt\n").unwrap();
    std::fs::set_permissions(&claude, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let dir = short_dir();
    let script = launcher(dir.path(), &format!("export PATH='{}':\"$PATH\"\n", bin.path().display()));
    let w = Worker::start_opts(dir, None, None, Some(&script), Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_b, boss) = window(&w, "boss", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": boss})).await, json!({"ok": true}));
    let (_d, cwd) = real_dir();
    let (cl, fs) = ("claude", f.display().to_string());
    let mut open = open_cmd(Some(&boss), Some("crew"), &cwd, &[cl, "--model", "claude-opus-5-5", "--settings", &fs]);
    // The stand-in names no conversation: none is waited for.
    open["no_pin"] = json!(true);
    let v = one(&w, open).await;
    assert_eq!(v["ok"], true, "{v}");
    let ran = Path::new(&cwd).join("ran.txt");
    let end = Instant::now() + Duration::from_secs(20);
    while !std::fs::read_to_string(&ran).is_ok_and(|t| t.contains(&fs)) {
        assert!(Instant::now() < end, "never ran");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let lines = audit_lines(root.path());
    assert!(lines.iter().any(|l| l["decision"] == "open" && l["kind"] == json!(["claude"])), "{lines:?}");
    // Its sandbox on, but local/ not kept out: a card.
    for s in [r#"{"sandbox":{"enabled":true}}"#.to_string(), fs.replace(crew::FILE, "trust.json")] {
        let mut open = open_cmd(Some(&boss), None, &cwd, &[cl, "--model", "claude-opus-5-5", "--settings", &s]);
        open["hold"] = json!(1);
        let v = one(&w, open).await;
        assert_eq!(v["error"], "waiting", "{s}: {v}");
        let row = row_of(&w, v["term"].as_str().unwrap()).await;
        w.ask(person(v["term"].as_str().unwrap(), &row["ps"]["seq"], "Rapp-Deny", None)).await;
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

#[tokio::test]
async fn open_with_a_command_asks_first_and_a_no_ends_the_terminal() {
    let root = gate_root(&[]);
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let w = Worker::start_opts(dir, None, None, Some(&script), Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_b, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let mut open = open_cmd(Some(&boss), Some("kid"), &cwd, &["touch", "opened"]);
    open["hold"] = json!(1);
    // The note reaches the card, cut at NOTE_MAX.
    open["note"] = json!("字".repeat(250));
    let v = one(&w, open.clone()).await;
    assert_eq!(v["error"], "waiting", "{v}");
    let id = v["term"].as_str().unwrap().to_string();
    let row = row_of(&w, &id).await;
    assert_eq!(row["card"]["note"].as_str().map(|n| n.chars().count()), Some(200), "{row}");
    assert_eq!((&row["ps"]["app"], &row["ps"]["ask"]["text"], &row["card"]["by"]), (&json!("rapp"), &json!("touch opened"), &json!("boss")), "{row}");
    // The same open again: no second terminal.
    assert_eq!(one(&w, open.clone()).await["error"], "waiting");
    let terms = one(&w, json!({"op": "list"})).await["terms"].as_array().unwrap().len();
    assert_eq!(terms, 2, "boss and the one terminal opened");
    assert_eq!(w.ask(person(&id, &row["ps"]["seq"], "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    let made = Path::new(&cwd).join("opened");
    let end = Instant::now() + Duration::from_secs(10);
    while !made.exists() {
        assert!(Instant::now() < end, "never ran");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let v = one(&w, open).await;
    assert_eq!((&v["ok"], &v["term"], &v["name"]), (&json!(true), &json!(id), &json!("kid")), "{v}");
    // A no: the terminal is ended.
    let mut no = open_cmd(Some(&boss), Some("kid2"), &cwd, &["touch", "never"]);
    no["hold"] = json!(1);
    let v = one(&w, no.clone()).await;
    let id2 = v["term"].as_str().unwrap().to_string();
    let seq = row_of(&w, &id2).await["ps"]["seq"].clone();
    w.ask(person(&id2, &seq, "Rapp-Deny", Some("不用开"))).await;
    let v = one(&w, no).await;
    assert_eq!((&v["error"], &v["said"]), (&json!("denied"), &json!("不用开")), "{v}");
    wait_gone(&w, &id2).await;
    assert!(!Path::new(&cwd).join("never").exists());
    // Always asked: a harness with every check off.
    let mut skip = open_cmd(Some(&boss), Some("kid3"), &cwd, &["claude", "--dangerously-skip-permissions"]);
    skip["hold"] = json!(1);
    let v = one(&w, skip).await;
    let row = row_of(&w, v["term"].as_str().unwrap()).await;
    assert_eq!(row["card"]["never"], "security", "{row}");
    let lines = audit_lines(root.path());
    assert!(lines.iter().all(|l| l["via"] == "open"), "{lines:?}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}


// ---- Putting a terminal away (`park_cmd`), and taking one that is not alive up again (`resume_cmd`) ----

fn park_cmd(who: Option<&str>, term: &str, force: bool) -> Value {
    json!({"op": "park_cmd", "here": DEV, "caller": who.map(caller), "term": term, "force": force})
}

fn resume_cmd(who: Option<&str>, term: &str, run: bool) -> Value {
    json!({"op": "resume_cmd", "here": DEV, "caller": who.map(caller), "term": term, "run": run})
}

/// A worker that opens real windows ([`launcher`]), whose shells find a fake `claude` ([`fake::fake_claude`]) and `codex`
/// ([`fake::fake_bin`]) first;
/// and the logs those two write.
async fn parking_worker() -> (Worker, std::path::PathBuf, std::path::PathBuf) {
    parking_worker_in(None).await
}

/// [`parking_worker`], gated with the data root `root` when there is one.
async fn parking_worker_in(root: Option<&Path>) -> (Worker, std::path::PathBuf, std::path::PathBuf) {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let (bin, home) = (dir.path().join("bin"), dir.path().join("home"));
    std::fs::create_dir(&bin).unwrap();
    let (claude, codex) = (dir.path().join("claude.log"), dir.path().join("codex.log"));
    fake::fake_claude(&bin, &claude);
    fake::fake_bin(&bin, "codex", &codex);
    for f in [".zshrc", ".bash_profile"] {
        let rc = std::fs::read_to_string(home.join(f)).unwrap();
        // Without the default model's arguments (model tier spec §3, tested in shell_hook.rs): the logs show what was typed.
        std::fs::write(home.join(f), format!("{rc}PATH='{}':$PATH\nunset RAPP_AI_CLAUDE RAPP_AI_CODEX RAPP_AI_AGY\n", bin.display())).unwrap();
    }
    (Worker::start_opts(dir, None, None, Some(&script), root).await, claude, codex)
}

/// The key in the id `id`.
fn key_in(id: &str) -> &str {
    id.strip_prefix("term:pty:").unwrap()
}

/// Waits until the record of `id` is one that `ok` takes.
async fn wait_snap(w: &Worker, id: &str, ok: impl Fn(&rapp_term::pty::saved::Snapshot) -> bool) -> rapp_term::pty::saved::Snapshot {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let s = rapp_term::pty::saved::read(&w.pty_dir(), key_in(id));
        if let Some(s) = s.as_ref().filter(|s| ok(s)) {
            return s.clone();
        }
        assert!(Instant::now() < end, "the record of {id} never came to be: {s:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The timeline of `id`: only its starts and ends, each in a word.
fn starts_and_ends(w: &Worker, id: &str) -> Vec<String> {
    let lines = rapp_term::pty::hist::page(&w.pty_dir(), key_in(id), 0).map(|(l, _)| l).unwrap_or_default();
    let word = |l: &Value| match l["t"].as_str()? {
        "end" => Some(format!("end {}", l["how"].as_str()?)),
        t @ ("open" | "resume") => Some(t.to_string()),
        _ => None,
    };
    lines.iter().filter_map(word).collect()
}

/// The lines of `log`; none while there is no such file.
fn log_lines(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log).map(|s| s.lines().map(String::from).collect()).unwrap_or_default()
}

/// Waits until the lines of `log` are ones that `ok` takes.
async fn wait_log(log: &Path, ok: impl Fn(&[String]) -> bool) -> Vec<String> {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let lines = log_lines(log);
        if ok(&lines) {
            return lines;
        }
        assert!(Instant::now() < end, "the log is still {lines:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits until the screen of `term` has `text`.
async fn wait_screen(w: &Worker, term: &str, text: &str) {
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        let v = one(w, json!({"op": "read", "term": term, "lines": 0})).await;
        if v["text"].as_str().is_some_and(|s| s.contains(text)) {
            return;
        }
        assert!(Instant::now() < end, "never {text:?}: {v}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Fails unless the process `pid` is gone within `most`.
fn gone_within(pid: u32, most: Duration) {
    let at = Instant::now();
    while rapp_term::pty::saved::pid_alive(pid) {
        assert!(at.elapsed() < most, "still there after {most:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A timeline as one that ended has it.
const OPENED: &str = "{\"t\":\"open\",\"at\":10}\n";
/// The id of a conversation of claude.
const U: &str = "3f2b8c1e-4a5d-4e6f-8a7b-9c0d1e2f3a4b";

/// §11 第 2 段第 1 条: taken up again, it is the same terminal, in the directory and with the environment it had.
#[tokio::test]
async fn park_then_resume_keeps_key_dir_and_env() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let (sub, venv) = (format!("{cwd}/sub"), format!("{cwd}/venv"));
    std::fs::create_dir(&sub).unwrap();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await;
    let kid = v["term"].as_str().unwrap().to_string();
    let v = one(&w, say(None, &kid, &format!("cd {sub} && export VIRTUAL_ENV={venv}"), None)).await;
    assert_eq!(v["ok"], true, "{v}");
    let had = wait_snap(&w, &kid, |s| s.cwd.as_deref() == Some(&sub) && s.venv.as_deref() == Some(&venv)).await;
    let pid = pty::wait_status(&dir, "kid").await.pid;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    gone_within(pid, Duration::from_secs(2));
    assert_eq!(wait_snap(&w, &kid, |s| s.end.is_some()).await.end.unwrap().how, "parked");
    let v = one(&w, resume_cmd(Some(&boss), &kid, false)).await;
    assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(kid)), "{v}");
    let end = Instant::now() + Duration::from_secs(10);
    while pty::wait_status(&dir, "kid").await.cwd.as_deref() != Some(&sub) {
        assert!(Instant::now() < end, "not back in its directory");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let now = wait_snap(&w, &kid, |s| s.end.is_none()).await;
    assert_eq!((now.venv, now.cwd), (had.venv, had.cwd));
    let t = starts_and_ends(&w, &kid);
    assert_eq!(t[t.len() - 2..], ["end parked", "resume"], "{t:?}");
    end_all(&dir).await;
    w.stop().await;
}

/// term-archive spec §2.4: one in the archive is taken out of it, and up again as if it had never been in it.
#[tokio::test]
async fn one_in_the_archive_can_be_resumed() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await;
    let kid = v["term"].as_str().unwrap().to_string();
    let pid = pty::wait_status(&dir, "kid").await.pid;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    gone_within(pid, Duration::from_secs(2));
    let parked = wait_snap(&w, &kid, |s| s.end.is_some()).await;
    let had = starts_and_ends(&w, &kid);
    rapp_term::pty::archive::put(&dir, &parked).unwrap();
    rapp_term::pty::hist::remove(&dir, key_in(&kid)).unwrap();
    std::fs::remove_file(rapp_term::pty::saved::path(&dir, key_in(&kid))).unwrap();
    let v = one(&w, resume_cmd(Some(&boss), "kid", false)).await;
    assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(kid)), "{v}");
    wait_snap(&w, &kid, |s| s.end.is_none()).await;
    assert!(!rapp_term::pty::archive::has(&dir, key_in(&kid)));
    let t = starts_and_ends(&w, &kid);
    assert_eq!(t[..had.len()], had[..], "{t:?}");
    assert_eq!(t[had.len()..], ["resume"], "{t:?}");
    end_all(&dir).await;
    w.stop().await;
}

/// §11 第 2 段第 4 条: whichever way it ended.
#[tokio::test]
async fn an_ended_one_can_be_resumed() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let mut ids = Vec::new();
    for name in ["a", "b", "c"] {
        let v = one(&w, open_cmd(Some(&boss), Some(name), &cwd, &[])).await;
        ids.push(v["term"].as_str().unwrap().to_string());
    }
    assert_eq!(one(&w, end_own(Some(&boss), &ids[0])).await["ok"], true);
    assert_eq!(one(&w, say(None, &ids[1], "exit", None)).await["ok"], true);
    let pid = pty::wait_status(&dir, "c").await.pid;
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGHUP) }, 0);
    for (id, how) in ids.iter().zip(["ended", "exited", "signal"]) {
        wait_gone(&w, id).await;
        assert_eq!(wait_snap(&w, id, |s| s.end.is_some()).await.end.unwrap().how, how);
        let v = one(&w, resume_cmd(Some(&boss), id, false)).await;
        assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(id)), "{how}: {v}");
    }
    end_all(&dir).await;
    w.stop().await;
}

/// term-clean spec §4, §6: an empty shell whose opener is gone is closed, kept in the history, and opened again with its key by
/// an undo; the one that opened it, while it lived, was never cleaned, nor one with a program in front.
#[tokio::test]
async fn clean_closes_an_empty_shell_and_undo_opens_it_again() {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let w = Worker::start_env(dir, None, None, Some(&script), None, &[("RAPP_TERM_CLEAN_QUIET", "0")]).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kid = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await["term"].as_str().unwrap().to_string();
    let busy = one(&w, open_cmd(Some(&boss), Some("busy"), &cwd, CAT)).await["term"].as_str().unwrap().to_string();
    wait_st(&w, &kid, "idle").await;
    // Its opener lives: left to it.
    let v = one(&w, json!({"op": "clean", "here": DEV, "dry": true})).await;
    assert!(!v["terms"].as_array().unwrap().iter().any(|t| t["id"] == kid), "{v}");
    assert_eq!(one(&w, json!({"op": "end", "term": boss})).await["ok"], true);
    wait_gone(&w, &boss).await;
    let v = one(&w, json!({"op": "clean", "here": DEV})).await;
    let closed: Vec<&str> = v["closed"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(closed, [kid.as_str()], "{v}");
    wait_gone(&w, &kid).await;
    assert_eq!(wait_snap(&w, &kid, |s| s.end.is_some()).await.end.unwrap().how, "ended");
    assert!(find(&w, &busy).await["ok"] == true, "a program in front stays");
    let v = one(&w, json!({"op": "clean_undo", "here": DEV, "keys": [key_in(&kid)]})).await;
    assert_eq!(v["reopened"][0]["id"], kid.as_str(), "{v}");
    wait_st(&w, &kid, "idle").await;
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// §11 第 2 段第 5 条.
#[tokio::test]
async fn park_while_working_is_busy_and_the_terminal_stays() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let works = ["/bin/sh", "-c", "printf '\\033]7501;state=working\\007'; sleep 60"];
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &works)).await;
    let kid = v["term"].as_str().unwrap().to_string();
    wait_st(&w, &kid, "working").await;
    let v = one(&w, park_cmd(Some(&boss), &kid, false)).await;
    assert_eq!((&v["error"], &v["term"]), (&json!("busy"), &json!(kid)), "{v}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let told = one(&w, json!({"op": "told"})).await;
    assert!(told["terms"].as_array().unwrap().iter().any(|t| t["id"] == kid), "{told}");
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, true)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// The command pre-typed, and which way it takes its conversation up: by its id, as the last one there, or not at all.
#[tokio::test]
async fn resume_says_which_way() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let by = json!({"dev": DEV, "term": boss, "name": "boss"});
    let id_convo = json!({"prog": "claude", "how": "id", "value": U});
    for (key, cmd, convo, how, typed) in [
        (K1, "claude", Some(id_convo), "id", format!("claude --resume {U}")),
        (K2, "claude", None, "latest", "claude --continue".to_string()),
        (K3, "npm run dev", None, "none", "npm run dev".to_string()),
    ] {
        let prog = cmd.split(' ').next().unwrap();
        let mut snap = json!({"key": key, "name": format!("r{}", &key[15..]), "shell": shell, "cwd": cwd, "cmd": cmd, "prog": prog,
            "by": by, "end": {"how": "exited", "at": 20}});
        if let Some(c) = convo {
            snap["convo"] = c;
        }
        write_record(&dir, snap, OPENED);
        let id = format!("term:pty:{key}");
        assert_eq!(one(&w, resume_cmd(Some(&boss), &id, false)).await, json!({"ok": true, "term": id, "convo": how}));
        wait_screen(&w, &id, &typed).await;
    }
    end_all(&dir).await;
    w.stop().await;
}

/// SF-261213-31 ③: the Host taking up again a terminal whose program is an AI agent gets it typed, not run: a person's Enter
/// in its window starts it (an agent it starts runs outside its sandbox).
#[tokio::test]
async fn the_host_resuming_an_agent_does_not_run_it() {
    let root = gate_root(&DEFAULT_OPEN);
    let (w, claude, _) = parking_worker_in(Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": boss})).await, json!({"ok": true}));
    let (_d, cwd) = real_dir();
    let snap = json!({"key": K1, "name": "r1", "shell": shell, "cwd": cwd, "cmd": "claude", "prog": "claude",
        "by": {"dev": DEV, "term": boss, "name": "boss"}, "convo": {"prog": "claude", "how": "id", "value": U},
        "end": {"how": "parked", "at": 20}});
    write_record(&dir, snap, OPENED);
    let id = format!("term:pty:{K1}");
    let v = one(&w, resume_cmd(Some(&boss), &id, true)).await;
    assert_eq!((&v["ok"], &v["held"]), (&json!(true), &json!("agent")), "{v}");
    wait_screen(&w, &id, &format!("claude --resume {U}")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!claude.exists(), "it ran: {:?}", log_lines(&claude));
    end_all(&dir).await;
    w.stop().await;
}

/// With `run` the command is run at once; without, it waits for Enter.
#[tokio::test]
async fn resume_run_presses_enter() {
    let (w, claude, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    for key in [K1, K2] {
        let snap = json!({"key": key, "name": format!("r{}", &key[15..]), "shell": shell, "cwd": cwd, "cmd": "claude", "prog": "claude",
            "by": {"dev": DEV, "term": boss, "name": "boss"}, "convo": {"prog": "claude", "how": "id", "value": U},
            "end": {"how": "parked", "at": 20}});
        write_record(&dir, snap, OPENED);
    }
    let (run, wait) = (format!("term:pty:{K1}"), format!("term:pty:{K2}"));
    assert_eq!(one(&w, resume_cmd(Some(&boss), &run, true)).await, json!({"ok": true, "term": run, "convo": "id"}));
    let at = Instant::now();
    let lines = wait_log(&claude, |l| !l.is_empty()).await;
    assert!(at.elapsed() < WAIT, "it ran only after {:?}", at.elapsed());
    assert_eq!(lines[0], format!("--resume {U}"));
    std::fs::remove_file(&claude).unwrap();
    assert_eq!(one(&w, resume_cmd(Some(&boss), &wait, false)).await, json!({"ok": true, "term": wait, "convo": "id"}));
    wait_screen(&w, &wait, &format!("claude --resume {U}")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!claude.exists(), "it ran: {:?}", log_lines(&claude));
    end_all(&dir).await;
    w.stop().await;
}

#[tokio::test]
async fn resume_refuses() {
    let w = Worker::start(None).await;
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (_kid, kid) = child(&w, "kid", CAT, &boss, "boss").await;
    for term in [kid.as_str(), "kid"] {
        assert_eq!(one(&w, resume_cmd(Some(&boss), term, false)).await, json!({"error": "live", "term": kid}), "{term}");
    }
    for none in ["term:pty:00000000000000ff", "00000000000000ff", "nobody"] {
        assert_eq!(one(&w, resume_cmd(Some(&boss), none, false)).await, json!({"error": "not found"}), "{none}");
    }
    let by = |term: &str, name: &str| json!({"dev": DEV, "term": term, "name": name});
    write_record(&dir, json!({"key": K1, "name": "theirs", "by": by(&other, "other")}), OPENED);
    write_record(&dir, json!({"key": K2, "name": "nobodys"}), OPENED);
    let (theirs, nobodys) = (format!("term:pty:{K1}"), format!("term:pty:{K2}"));
    assert_eq!(one(&w, resume_cmd(Some(&boss), &theirs, false)).await, json!({"error": "not own", "term": theirs}));
    assert_eq!(one(&w, resume_cmd(Some(&boss), "nobodys", false)).await, json!({"error": "not own", "term": nobodys}));
    assert_eq!(one(&w, resume_cmd(None, &nobodys, false)).await, json!({"error": "no caller", "term": nobodys}));
    write_record(&dir, json!({"key": K3, "name": "twin", "by": by(&boss, "boss"), "saved": 30}), OPENED);
    write_record(&dir, json!({"key": N1, "name": "twin", "by": by(&boss, "boss")}), OPENED);
    let v = one(&w, resume_cmd(Some(&boss), "twin", false)).await;
    let mut ids: Vec<&str> = v["ids"].as_array().unwrap().iter().map(|i| i.as_str().unwrap()).collect();
    ids.sort();
    assert_eq!((&v["error"], ids), (&json!("ambiguous"), vec![format!("term:pty:{K3}").as_str(), &format!("term:pty:{N1}")]), "{v}");
    w.stop().await;
}

/// A restore whose window was too slow may still bring it: a resume of the same one meanwhile is `busy`, and opens no second window.
#[tokio::test]
async fn resume_is_busy_while_a_restored_window_may_come() {
    let (w, log) = logging_worker(false, None).await;
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let by = json!({"dev": DEV, "term": boss, "name": "boss"});
    write_record(&dir, json!({"key": K1, "name": "r1", "by": by, "started": now_secs() - 100, "saved": now_secs() - 5}), OPENED);
    let mut c = w.connect(&json!({"op": "restore", "keys": [K1]}), TOKEN).await;
    assert!(c.line(Duration::from_secs(20)).await.unwrap()["error"].is_string());
    assert_eq!(launches(&log), 1);
    let id = format!("term:pty:{K1}");
    assert_eq!(one(&w, resume_cmd(Some(&boss), &id, false)).await, json!({"error": "busy", "term": id}));
    assert_eq!(launches(&log), 1, "no second window");
    w.stop().await;
}

/// A codex tagged when it is put away is taken up by its tag, and is not tagged again.
#[tokio::test]
async fn park_resume_park_again() {
    let (w, _, codex) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &["codex", "-a", "on-request"])).await;
    let kid = v["term"].as_str().unwrap().to_string();
    let key = key_in(&kid).to_string();
    wait_log(&codex, |l| !l.is_empty()).await;
    wait_st(&w, &kid, "idle").await;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    assert!(log_lines(&codex).contains(&format!("/rename rapp-{key}")), "{:?}", log_lines(&codex));
    assert_eq!(one(&w, resume_cmd(Some(&boss), &kid, true)).await, json!({"ok": true, "term": kid, "convo": "tag"}));
    let again = format!("resume rapp-{key} -a on-request");
    wait_log(&codex, |l| l.first() == Some(&again)).await;
    wait_st(&w, &kid, "idle").await;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    assert_eq!(log_lines(&codex), [again], "no second tag");
    let tag = wait_snap(&w, &kid, |s| s.end.is_some()).await.convo.map(|c| (c.how, c.value));
    assert_eq!(tag, Some(("tag".into(), format!("rapp-{key}"))));
    assert_eq!(starts_and_ends(&w, &kid), ["open", "end parked", "resume", "end parked"]);
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// A command behind `env` and variables (验收第 2、3、5 条): its program gets an id of ours all the same, right behind its name;
/// taken up again, the command has them still; and the timeline says what was pre-typed, without the id.
#[tokio::test]
async fn a_command_behind_env_keeps_it() {
    let (w, claude, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    // `env` by its path too: the program behind it is the same for the id it gets and for the handle the end keeps.
    for (name, env) in [("kid", "env"), ("kid2", "/usr/bin/env")] {
        let _ = std::fs::remove_file(&claude);
        let v = one(&w, open_cmd(Some(&boss), Some(name), &cwd, &[env, "RAPP_X=/tmp/rapp-x", "claude", "--model", "haiku"])).await;
        let kid = v["term"].as_str().unwrap_or_else(|| panic!("{v}")).to_string();
        let first = wait_log(&claude, |l| !l.is_empty()).await[0].clone();
        let id = first.strip_prefix("--session-id ").and_then(|r| r.strip_suffix(" --model haiku")).unwrap_or_else(|| panic!("no id: {first}"));
        wait_st(&w, &kid, "idle").await;
        assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
        wait_gone(&w, &kid).await;
        let s = wait_snap(&w, &kid, |s| s.end.is_some()).await;
        let held = s.convo.map(|c| (c.how, c.value));
        let cmd = format!("{env} RAPP_X=/tmp/rapp-x claude --model haiku");
        assert_eq!((s.cmd.as_deref(), held), (Some(cmd.as_str()), Some(("id".into(), id.to_string()))), "{env}");
        assert_eq!(one(&w, resume_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid, "convo": "id"}));
        // The line is longer than the window is wide.
        let typed = format!("{cmd} --resume {id}");
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let v = one(&w, json!({"op": "read", "term": kid, "lines": 0})).await;
            if v["text"].as_str().is_some_and(|s| s.replace('\n', "").contains(&typed)) {
                break;
            }
            assert!(Instant::now() < end, "never {typed:?}: {v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let lines = rapp_term::pty::hist::page(&w.pty_dir(), key_in(&kid), 0).map(|(l, _)| l).unwrap_or_default();
        let resumed = lines.iter().rev().find(|l| l["t"] == "resume").cloned().unwrap_or_default();
        assert_eq!((&resumed["convo"], &resumed["cmd"]), (&json!("id"), &json!(cmd)), "{resumed}");
    }
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// Put away, it is gone by the time that is answered: taken up again at once, it is not `live` (验收第 4 条).
#[tokio::test]
async fn resume_right_after_park() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    // It takes its time to go: a program that a hang-up does not end.
    let slow = ["/bin/sh", "-c", "trap '' HUP; printf '\\033]7501;state=idle\\007'; while :; do sleep 1; done"];
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &slow)).await;
    let kid = v["term"].as_str().unwrap().to_string();
    wait_st(&w, &kid, "idle").await;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    let v = one(&w, resume_cmd(Some(&boss), &kid, false)).await;
    assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(kid)), "{v}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// A restore says which of the terminals it opened take up the last conversation there, which may be another one.
#[tokio::test]
async fn restore_tells_which_took_the_latest() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_d, cwd) = real_dir();
    let now = now_secs();
    for (key, convo) in [(K1, json!({"prog": "claude", "how": "id", "value": U})), (K2, json!(null))] {
        let started = if key == K1 { now - 200 } else { now - 100 };
        let snap = json!({"key": key, "name": format!("r{}", &key[15..]), "shell": shell, "cwd": cwd, "cmd": "claude", "prog": "claude",
            "convo": convo, "started": started, "saved": now - 50});
        write_record(&dir, snap, OPENED);
    }
    let (with_id, latest) = (format!("term:pty:{K1}"), format!("term:pty:{K2}"));
    let r = w.ask(json!({"op": "restore"})).await;
    assert_eq!(r, [json!({"ok": true, "ids": [with_id, latest], "latest": [latest]})]);
    end_all(&dir).await;
    w.stop().await;
}

/// A holder from before `park` cannot be put away.
#[tokio::test]
async fn an_old_holder_cannot_park() {
    let w = Worker::start(None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let by = json!({"say": true, "by": {"dev": DEV, "term": boss, "name": "boss"}});
    let (_task, mut asked) = fake_holder(&w, by, |_| Some("{\"error\":\"unsupported\",\"v\":2}\n".into()));
    assert_eq!(one(&w, park_cmd(Some(&boss), FAKE, false)).await, json!({"error": "old window", "term": FAKE}));
    assert_eq!(asked.try_recv().unwrap().op, "park");
    w.stop().await;
}

/// `open_cmd` with `no_pin`.
fn open_unpinned(who: &str, name: &str, cwd: &str, argv: &[&str]) -> Value {
    let mut req = open_cmd(Some(who), Some(name), cwd, argv);
    req["no_pin"] = json!(true);
    req
}

/// Whether `s` is a version 4 UUID.
fn uuid4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts.iter().all(|p| p.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        && parts[2].starts_with('4')
        && parts[3].starts_with(['8', '9', 'a', 'b'])
}

/// §11 第 2 段第 2 条: two of one program in one directory each take their own conversation up again: claude by the id it was
/// opened with, codex by the tag it got when it was put away. One opened with `no_pin` has no id, and is tagged.
#[tokio::test]
async fn two_in_one_dir_each_get_their_own() {
    let (w, claude, codex) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let mut ids: Vec<(String, String)> = Vec::new();
    for name in ["c1", "c2"] {
        let v = one(&w, open_cmd(Some(&boss), Some(name), &cwd, &["claude"])).await;
        let kid = v["term"].as_str().unwrap_or_else(|| panic!("{v}")).to_string();
        let before = ids.last().map(|(_, id)| format!("--session-id {id}"));
        let first = wait_log(&claude, |l| l.first().is_some_and(|f| Some(f) != before.as_ref())).await.remove(0);
        let id = first.strip_prefix("--session-id ").unwrap_or_else(|| panic!("{first}")).to_string();
        assert!(uuid4(&id), "{id}");
        wait_st(&w, &kid, "idle").await;
        ids.push((kid, id));
    }
    assert_ne!(ids[0].1, ids[1].1);
    for (kid, _) in &ids {
        assert_eq!(one(&w, park_cmd(Some(&boss), kid, false)).await, json!({"ok": true, "term": kid}));
        wait_gone(&w, kid).await;
    }
    for (kid, id) in &ids {
        assert_eq!(one(&w, resume_cmd(Some(&boss), kid, false)).await, json!({"ok": true, "term": kid, "convo": "id"}));
        wait_screen(&w, kid, &format!("claude --resume {id}")).await;
    }
    let mut tagged = Vec::new();
    for name in ["x1", "x2"] {
        let v = one(&w, open_cmd(Some(&boss), Some(name), &cwd, &["codex", "-a", "on-request"])).await;
        let kid = v["term"].as_str().unwrap_or_else(|| panic!("{v}")).to_string();
        // Codex takes no id of ours.
        assert_eq!(wait_log(&codex, |l| !l.is_empty()).await[0], "-a on-request");
        std::fs::remove_file(&codex).unwrap();
        wait_st(&w, &kid, "idle").await;
        tagged.push(kid);
    }
    for kid in &tagged {
        assert_eq!(one(&w, park_cmd(Some(&boss), kid, false)).await, json!({"ok": true, "term": kid}));
        wait_gone(&w, kid).await;
    }
    for kid in &tagged {
        assert_eq!(one(&w, resume_cmd(Some(&boss), kid, false)).await, json!({"ok": true, "term": kid, "convo": "tag"}));
        wait_screen(&w, kid, &format!("codex resume rapp-{} -a on-request", key_in(kid))).await;
    }
    let v = one(&w, open_unpinned(&boss, "n", &cwd, &["claude"])).await;
    let kid = v["term"].as_str().unwrap_or_else(|| panic!("{v}")).to_string();
    wait_log(&claude, |l| l.first().is_some_and(String::is_empty)).await;
    wait_st(&w, &kid, "idle").await;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    let tag = format!("rapp-{}", key_in(&kid));
    assert!(log_lines(&claude).contains(&format!("/rename {tag}")), "{:?}", log_lines(&claude));
    let convo = wait_snap(&w, &kid, |s| s.end.is_some()).await.convo.map(|c| (c.how, c.value));
    assert_eq!(convo, Some(("tag".into(), tag)));
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// The key came alive while its window opened: the window is another terminal, which is ended again, and the answer is that
/// the one asked for is live.
#[tokio::test]
async fn a_resume_whose_key_came_alive_meanwhile_is_live() {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    // The launcher copies the window's script here just before it opens the window.
    let launched = dir.path().join("launched").join("body.txt");
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let pty = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let by = json!({"dev": DEV, "term": boss, "name": "boss"});
    write_record(&pty, json!({"key": K1, "name": "kid", "shell": shell, "cwd": cwd, "by": by, "end": {"how": "parked", "at": 20}}), OPENED);
    let id = format!("term:pty:{K1}");
    let (task, _asked) = fake_holder_with(&w, move || if launched.exists() { json!({"key": K1}) } else { json!({}) }, |_| None);
    assert_eq!(one(&w, resume_cmd(Some(&boss), &id, false)).await, json!({"error": "live", "term": id}));
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let told = one(&w, json!({"op": "told"})).await;
        let ids: Vec<&str> = told["terms"].as_array().unwrap().iter().filter_map(|t| t["id"].as_str()).collect();
        if ids.iter().all(|t| *t == boss || *t == id) {
            break;
        }
        assert!(Instant::now() < end, "the other one stayed: {told}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    task.abort();
    w.stop().await;
}

fn park(term: &str, force: bool) -> Value {
    json!({"op": "park", "term": term, "force": force})
}

fn resume(term: &str) -> Value {
    json!({"op": "resume", "term": term, "app": "Terminal"})
}

/// A person puts away any terminal: one a person opened, one a command did; `end.by` says no one.
#[tokio::test]
async fn a_person_parks_any_terminal() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let opened = w.ask(json!({"op": "open", "shell": shell, "app": "Terminal"})).await;
    let mine = opened[0]["id"].as_str().unwrap_or_else(|| panic!("{opened:?}")).to_string();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await;
    let kid = v["term"].as_str().unwrap().to_string();
    for id in [&mine, &kid] {
        let pid = wait_snap(&w, id, |s| s.pid.is_some()).await.pid.unwrap();
        assert_eq!(one(&w, park(id, false)).await, json!({"ok": true, "term": id}));
        gone_within(pid, Duration::from_secs(2));
        let end = wait_snap(&w, id, |s| s.end.is_some()).await.end.unwrap();
        assert_eq!((end.how.as_str(), end.by), ("parked", None), "{id}");
    }
    end_all(&dir).await;
    w.stop().await;
}

/// One whose program works is `busy` and stays, until the person says to all the same.
#[tokio::test]
async fn a_person_is_told_a_busy_one() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let works = ["/bin/sh", "-c", "printf '\\033]7501;state=working\\007'; sleep 60"];
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &works)).await;
    let kid = v["term"].as_str().unwrap().to_string();
    wait_st(&w, &kid, "working").await;
    let v = one(&w, json!({"op": "park", "term": kid})).await;
    assert_eq!(v["error"], "busy", "{v}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let told = one(&w, json!({"op": "told"})).await;
    assert!(told["terms"].as_array().unwrap().iter().any(|t| t["id"] == kid), "{told}");
    assert_eq!(one(&w, park(&kid, true)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

/// A person takes up what a command opened and put away: the same terminal, still the command's; the timeline names no one.
#[tokio::test]
async fn a_person_resumes_what_a_command_opened() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let v = one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await;
    let kid = v["term"].as_str().unwrap().to_string();
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    wait_gone(&w, &kid).await;
    assert_eq!(one(&w, resume(&kid)).await, json!({"ok": true, "term": kid, "convo": "none"}));
    let st = pty::wait_status(&dir, "kid").await;
    assert_eq!(st.key.as_deref(), Some(key_in(&kid)));
    let by = st.by().cloned().expect("still the command's");
    assert_eq!((by.dev.as_str(), by.term.as_str(), by.name.as_str()), (DEV, boss.as_str(), "boss"));
    let t = starts_and_ends(&w, &kid);
    assert_eq!(t[t.len() - 2..], ["end parked", "resume"], "{t:?}");
    let lines = rapp_term::pty::hist::page(&dir, key_in(&kid), 0).map(|(l, _)| l).unwrap_or_default();
    let resumed = lines.iter().rev().find(|l| l["t"] == "resume").cloned().unwrap_or_default();
    assert!(resumed.get("by").is_none(), "{resumed}");
    end_all(&dir).await;
    w.stop().await;
}

/// A person's resume takes only a key or an id, of one that is not alive; twice at once it opens one window.
#[tokio::test]
async fn a_person_resume_refuses() {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let launched = dir.path().join("launched");
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let pty = w.pty_dir();
    let shell = default_shell(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let v = one(&w, resume(&boss)).await;
    assert_eq!(v["error"], "live", "{v}");
    for none in ["term:pty:00000000000000ff", "00000000000000ff", "nobody"] {
        assert_eq!(one(&w, resume(none)).await, json!({"error": "not found"}), "{none}");
    }
    let (_d, cwd) = real_dir();
    let by = json!({"dev": DEV, "term": boss, "name": "boss"});
    write_record(&pty, json!({"key": K1, "name": "kid", "shell": shell, "cwd": cwd, "by": by, "end": {"how": "parked", "at": 20}}), OPENED);
    // Its name is no id.
    assert_eq!(one(&w, resume("kid")).await, json!({"error": "not found"}));
    let id = format!("term:pty:{K1}");
    let (a, b) = tokio::join!(one(&w, resume(&id)), one(&w, resume(&id)));
    let (ok, other) = if a["ok"] == true { (a, b) } else { (b, a) };
    assert_eq!(ok, json!({"ok": true, "term": id, "convo": "none"}), "{other}");
    assert!(other["error"] == "live" || other["error"] == "busy", "{other}");
    // The launcher leaves a file named by its pid for each window, beside `body.txt` and `args.txt`.
    let windows = std::fs::read_dir(&launched).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().parse::<u32>().is_ok());
    assert_eq!(windows.count(), 1, "one window");
    end_all(&pty).await;
    w.stop().await;
}

// ---- ask: a card on the caller's own terminal, for what a person is to let a command do elsewhere (rapp app send).

const APP_KEY: &str = "app:dev2/claude-desktop";

fn ask_req(who: Option<&str>, grant: bool, text: &str, hold: u64) -> Value {
    json!({"op": "ask", "here": DEV, "caller": who.map(caller), "key": APP_KEY, "grant": grant,
        "title": "Host 要往 Mac 的 Claude（对话「周报」）发一句话", "allow": if grant { "允许使用" } else { "允许发送" },
        "title_code": "gate_ask_send_host", "title_args": {"device": "Mac", "app": "Claude", "chat": "周报"},
        "text": text, "hold": hold})
}

/// A program that takes whatever reaches its terminal into `file`, byte by byte: nothing else may come in.
fn sink(file: &Path) -> Vec<String> {
    vec!["/bin/sh".into(), "-c".into(), "stty raw -echo; exec cat > \"$0\"".into(), file.to_str().unwrap().into()]
}

/// The trust file's kinds under `root`.
fn trusted(root: &Path) -> Vec<String> {
    let v: Value = std::fs::read(root.join("local/trust.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["open"].as_array().map(|a| a.iter().map(|o| o["kind"].as_str().unwrap().to_string()).collect()).unwrap_or_default()
}

/// The card waits on the caller's own terminal, whatever that terminal does meanwhile: its program's state and what is
/// typed there void nothing.
#[tokio::test]
async fn an_ask_card_outlives_its_callers_state_and_input() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let flip = ["/bin/sh", "-c", "while :; do printf '\\033]7501;state=working\\007'; sleep 0.2; printf '\\033]7501;state=idle\\007'; sleep 0.2; done"];
    let (mut win, me) = window(&w, "flip", &flip).await;
    wait_st(&w, &me, "idle").await;
    assert_eq!(one(&w, ask_req(Some(&me), false, "周报写好了吗", 1)).await["error"], "waiting");
    let row = row_of(&w, &me).await;
    assert_eq!((&row["ps"]["app"], &row["ps"]["ask"]["text"]), (&json!("rapp"), &json!("周报写好了吗")), "{row}");
    let seq = row["ps"]["seq"].clone();
    win.type_in(b"x");
    tokio::time::sleep(Duration::from_millis(1000)).await;
    // Run again: the same card, still waiting through a few sweeps.
    assert_eq!(one(&w, ask_req(Some(&me), false, "周报写好了吗", 2)).await["error"], "waiting");
    assert_eq!(row_of(&w, &me).await["ps"]["seq"], seq, "the same card");
    assert!(audit_lines(root.path()).is_empty(), "nothing voided: {:?}", audit_lines(root.path()));
    w.stop().await;
}

/// Allowed, the command is told yes, and nothing is typed into any terminal: not the caller's, not another.
#[tokio::test]
async fn an_allowed_ask_types_into_no_terminal() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let files = tempfile::tempdir().unwrap();
    let (mine, other) = (files.path().join("mine"), files.path().join("other"));
    let argv = sink(&mine);
    let (_a, me) = window(&w, "me", &argv.iter().map(String::as_str).collect::<Vec<_>>()).await;
    let argv = sink(&other);
    let (_b, _other) = window(&w, "other", &argv.iter().map(String::as_str).collect::<Vec<_>>()).await;
    assert_eq!(one(&w, ask_req(Some(&me), false, "hello-from-ask", 1)).await["error"], "waiting");
    let seq = row_of(&w, &me).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&me, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert_eq!(one(&w, ask_req(Some(&me), false, "hello-from-ask", 1)).await, json!({"ok": true}));
    tokio::time::sleep(Duration::from_millis(500)).await;
    for f in [&mine, &other] {
        assert_eq!(std::fs::read(f).unwrap_or_default(), b"", "{f:?}");
    }
    let l = audit_lines(root.path()).pop().unwrap();
    // The words are the service's record's only: the audit has what was decided, never the text.
    assert_eq!((&l["decision"], &l["via"], &l["text"], &l["who"]), (&json!("allowed_once"), &json!("app"), &Value::Null, &json!("person")), "{l}");
    assert!(!std::fs::read_dir(root.path().join("local/audit")).unwrap().any(|e| std::fs::read_to_string(e.unwrap().path()).unwrap().contains("hello-from-ask")));
    w.stop().await;
}

/// Another text from the same caller is another card: what a person allowed is that text only.
#[tokio::test]
async fn a_changed_text_is_a_new_card() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_a, me) = window(&w, "me", CAT).await;
    assert_eq!(one(&w, ask_req(Some(&me), false, "first words", 1)).await["error"], "waiting");
    assert_eq!(one(&w, ask_req(Some(&me), false, "second words", 1)).await["error"], "waiting");
    let row = row_of(&w, &me).await;
    assert_eq!(row["ps"]["ask"]["text"], "second words", "{row}");
    let void = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&void["decision"], &void["text"]), (&json!("void"), &Value::Null), "the first card went, its words not written: {void}");
    assert_eq!(w.ask(person(&me, &row["ps"]["seq"], "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert_eq!(one(&w, ask_req(Some(&me), false, "second words", 1)).await, json!({"ok": true}));
    // The first text was never allowed: a new card again.
    assert_eq!(one(&w, ask_req(Some(&me), false, "first words", 1)).await["error"], "waiting");
    assert_eq!(row_of(&w, &me).await["ps"]["ask"]["text"], "first words");
    w.stop().await;
}

/// The Host with the key let through: yes at once, no card, and the audit says what let it.
#[tokio::test]
async fn the_host_with_the_key_open_gets_no_card() {
    let root = gate_root(&[APP_KEY]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    // It says that it went without a card: the service's record has it as let through.
    assert_eq!(one(&w, ask_req(Some(&host), true, "hi", 1)).await, json!({"ok": true, "trusted": true}));
    assert!(row_of(&w, &host).await["card"].is_null());
    let l = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&l["decision"], &l["via"], &l["kind"], &l["by"], &l["host"]), (&json!("open"), &json!("app"), &json!([APP_KEY]), &json!([APP_KEY]), &json!(true)), "{l}");
    assert_eq!((&l["text"], &l["whole"]), (&Value::Null, &Value::Null), "no words: {l}");
    // Asked not to use what is open (the app wants each one confirmed): a card all the same.
    assert_eq!(one(&w, ask_req(Some(&host), false, "hi", 1)).await["error"], "waiting");
    w.stop().await;
}

/// What is let through is the Host's only: another terminal with the same key open is asked.
#[tokio::test]
async fn not_the_host_is_asked_though_the_key_is_open() {
    let root = gate_root(&[APP_KEY]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    let (_o, other) = window(&w, "other", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    assert_eq!(one(&w, ask_req(Some(&other), true, "hi", 1)).await["error"], "waiting");
    let card = row_of(&w, &other).await["card"].clone();
    // As if no grant was asked: its button says 「允许发送」, and it is always asked.
    assert_eq!((&card["by"], &card["allow"], &card["never"]), (&json!("other"), &json!("允许发送"), &json!("publish")), "{card}");
    assert_eq!((&card["allow_code"], &card["never_label_code"], &card.get("by_code")), (&json!("gate_allow_send"), &json!("gate_never_publish"), &None), "{card}");
    w.stop().await;
}

/// The Host's grant card, allowed, lets the key through from then on; its button says so.
#[tokio::test]
async fn an_allowed_grant_card_opens_the_key() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    assert_eq!(one(&w, ask_req(Some(&host), true, "hi", 1)).await["error"], "waiting");
    let row = row_of(&w, &host).await;
    assert_eq!((&row["card"]["allow"], &row["ps"]["ask"]["buttons"]), (&json!("允许使用"), &json!(["允许使用", "拒绝"])), "{row}");
    assert_eq!(row["ps"]["msg"], "Host 要往 Mac 的 Claude（对话「周报」）发一句话", "{row}");
    let head = json!({"code": "gate_ask_send_host", "args": {"device": "Mac", "app": "Claude", "chat": "周报"}});
    assert_eq!((&row["card"]["head"], &row["card"]["allow_code"]), (&head, &json!("gate_allow_use")), "{row}");
    assert!(trusted(root.path()).is_empty());
    let r = w.ask(json!({"op": "reply", "term": host, "seq": row["ps"]["seq"], "keys": ["Rapp-Allow-Once"], "by": "dev9"})).await;
    assert_eq!(r, [json!({"ok": true})]);
    assert_eq!(trusted(root.path()), [APP_KEY]);
    assert_eq!(one(&w, ask_req(Some(&host), true, "hi", 1)).await, json!({"ok": true, "granted": true}));
    // Another text: open now, no card.
    assert_eq!(one(&w, ask_req(Some(&host), true, "something else", 1)).await, json!({"ok": true, "trusted": true}));
    let lines = audit_lines(root.path());
    let decided: Vec<&str> = lines.iter().map(|l| l["decision"].as_str().unwrap()).collect();
    assert!(decided.contains(&"allowed_once") && decided.contains(&"opened") && decided.last() == Some(&"open"), "{lines:?}");
    let once = lines.iter().find(|l| l["decision"] == "allowed_once").unwrap();
    assert_eq!((&once["kind"], &once["never"], &once["device"]), (&json!([APP_KEY]), &Value::Null, &json!("dev9")), "{once}");
    w.stop().await;
}

/// More than 8192 bytes is refused, not cut.
#[tokio::test]
async fn an_ask_too_long_is_refused() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_a, me) = window(&w, "me", CAT).await;
    assert_eq!(one(&w, ask_req(Some(&me), false, &"字".repeat(2731), 1)).await, json!({"error": "too long"}));
    assert!(row_of(&w, &me).await["card"].is_null());
    assert_eq!(one(&w, ask_req(Some(&me), false, &"a".repeat(8192), 1)).await["error"], "waiting");
    w.stop().await;
}

/// With the cards off, a command is never let through: denied, not asked.
#[tokio::test]
async fn an_ask_with_the_cards_off_is_denied() {
    let w = Worker::start(None).await;
    let (_a, me) = window(&w, "me", CAT).await;
    assert_eq!(one(&w, ask_req(Some(&me), false, "hi", 1)).await["error"], "denied");
    assert!(row_of(&w, &me).await["card"].is_null());
    w.stop().await;
}

/// A card that is no grant, allowed, is never counted toward proposing to open its key, and opens nothing.
#[tokio::test]
async fn an_allowed_ask_without_grant_is_no_proposal() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    assert_eq!(one(&w, ask_req(Some(&host), false, "hi", 1)).await["error"], "waiting");
    let seq = row_of(&w, &host).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&host, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    let l = audit_lines(root.path()).pop().unwrap();
    assert_eq!((&l["decision"], &l["never"], &l["kind"], &l["host"]), (&json!("allowed_once"), &json!("publish"), &json!([APP_KEY]), &json!(true)), "{l}");
    assert!(trusted(root.path()).is_empty());
    w.stop().await;
}

/// The caller's terminal gone, its card goes, and the command waiting on it is told no.
#[tokio::test]
async fn an_ask_card_goes_with_its_terminal() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (mut win, me) = window(&w, "me", CAT).await;
    let req = ask_req(Some(&me), false, "hi", 20);
    let waiting = {
        let s = TcpStream::connect(("127.0.0.1", w.port)).await.unwrap();
        let (r, mut wr) = s.into_split();
        wr.write_all(format!("{req}\n{TOKEN}\n").as_bytes()).await.unwrap();
        tokio::spawn(async move {
            let mut lines = BufReader::new(r).lines();
            let l = timeout(Duration::from_secs(20), lines.next_line()).await.unwrap().unwrap().unwrap();
            drop(wr);
            serde_json::from_str::<Value>(&l).unwrap()
        })
    };
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &me).await["card"].is_null() {
        assert!(Instant::now() < end, "no card");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    win.close();
    let r = waiting.await.unwrap();
    assert_eq!((&r["error"], &r["why"]), (&json!("denied"), &json!("void")), "{r}");
    // Its audit line is written once the waiting command has been told: it may come a moment later.
    let end = Instant::now() + Duration::from_secs(10);
    while audit_lines(root.path()).last().map(|l| l["decision"].clone()) != Some(json!("void")) {
        assert!(Instant::now() < end, "no void line: {:?}", audit_lines(root.path()));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    w.stop().await;
}

/// Only the two buttons the commands use are taken; a grant the caller may not have, or of a key that is no app's, is a
/// card that only sends, and says so.
#[tokio::test]
async fn an_ask_takes_only_its_two_buttons_and_a_demoted_grant_sends_only() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    for allow in [json!("允许这一次"), json!(""), Value::Null] {
        let mut req = ask_req(Some(&host), true, "hi", 1);
        req["allow"] = allow.clone();
        assert_eq!(one(&w, req).await, json!({"error": "bad request"}), "{allow}");
    }
    assert!(row_of(&w, &host).await["card"].is_null());
    let mut req = ask_req(Some(&host), true, "hi", 1);
    req["key"] = json!("rm");
    assert_eq!(one(&w, req).await["error"], "waiting");
    let card = row_of(&w, &host).await["card"].clone();
    assert_eq!((&card["allow"], &card["never"]), (&json!("允许发送"), &json!("publish")), "{card}");
    w.stop().await;
}

/// Allowed, a grant card whose key cannot be written still lets this one through, and says it was not let through for
/// good.
#[tokio::test]
async fn a_grant_that_cannot_be_written_is_allowed_once() {
    use std::os::unix::fs::PermissionsExt;
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_h, host) = window(&w, "host", CAT).await;
    one(&w, json!({"op": "mark_host", "term": host})).await;
    assert_eq!(one(&w, ask_req(Some(&host), true, "hi", 1)).await["error"], "waiting");
    let seq = row_of(&w, &host).await["ps"]["seq"].clone();
    let local = root.path().join("local");
    std::fs::set_permissions(&local, std::fs::Permissions::from_mode(0o500)).unwrap();
    let r = w.ask(person(&host, &seq, "Rapp-Allow-Once", None)).await;
    std::fs::set_permissions(&local, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(r, [json!({"ok": true})]);
    assert_eq!(one(&w, ask_req(Some(&host), true, "hi", 1)).await, json!({"ok": true, "granted": false}));
    assert!(trusted(root.path()).is_empty());
    w.stop().await;
}

/// The same ask twice at once is one card, both told what came of it.
#[tokio::test]
async fn the_same_ask_twice_at_once_is_one_card() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_a, me) = window(&w, "me", CAT).await;
    let (a, b) = tokio::join!(one(&w, ask_req(Some(&me), false, "hi", 2)), one(&w, ask_req(Some(&me), false, "hi", 2)));
    assert_eq!((&a["error"], &b["error"]), (&json!("waiting"), &json!("waiting")), "{a} {b}");
    assert!(audit_lines(root.path()).is_empty(), "nothing voided: {:?}", audit_lines(root.path()));
    w.stop().await;
}

/// `req` asked on a connection of its own, kept open until its answer: the answer.
fn held(w: &Worker, req: Value) -> JoinHandle<Value> {
    let port = w.port;
    tokio::spawn(async move {
        let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let (r, mut wr) = s.into_split();
        wr.write_all(format!("{req}\n{TOKEN}\n").as_bytes()).await.unwrap();
        let mut lines = BufReader::new(r).lines();
        let l = timeout(Duration::from_secs(30), lines.next_line()).await.unwrap().unwrap().unwrap();
        drop(wr);
        serde_json::from_str::<Value>(&l).unwrap()
    })
}

/// Another ask of the same terminal while the first still waits with its asker there: told a card waits, and the first card
/// stays as it was. Allowed, it is the first that is told yes, and nothing else is: the other words have a card of their own.
#[tokio::test]
async fn another_ask_while_the_first_is_waited_on_is_asking() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_a, me) = window(&w, "me", CAT).await;
    let first = held(&w, ask_req(Some(&me), false, "first words", 20));
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &me).await["card"].is_null() {
        assert!(Instant::now() < end, "no card");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(one(&w, ask_req(Some(&me), false, "second words", 1)).await, json!({"error": "asking"}));
    let row = row_of(&w, &me).await;
    assert_eq!(row["ps"]["ask"]["text"], "first words", "{row}");
    assert!(audit_lines(root.path()).is_empty(), "nothing voided: {:?}", audit_lines(root.path()));
    assert_eq!(w.ask(person(&me, &row["ps"]["seq"], "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert_eq!(first.await.unwrap(), json!({"ok": true}));
    // The other words, run again: a card of their own, waiting.
    assert_eq!(one(&w, ask_req(Some(&me), false, "second words", 1)).await["error"], "waiting");
    assert_eq!(row_of(&w, &me).await["ps"]["ask"]["text"], "second words");
    w.stop().await;
}

/// The Host names the model of each 小弟 it sends off on an AI CLI (model tier spec §3); a person, another terminal, a model
/// named or a command that starts no session are not refused. Refused before anything else: a directory that is not there
/// tells the others apart without opening a window.
#[tokio::test]
async fn the_host_names_the_model_of_its_crew() {
    let (w, log) = logging_worker(false, None).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": boss})).await, json!({"ok": true}));
    for argv in [
        &["claude"][..],
        &["codex", "-c", "model_reasoning_effort=low"],
        &["/opt/bin/agy", "-i", "x"],
        &["env", "A=1", "claude", "-p", "x"],
        // A codex task names its model after the word, or has none.
        &["codex", "exec", "fix it"],
        &["codex", "review"],
    ] {
        assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", argv)).await, json!({"error": "no model"}), "{argv:?}");
    }
    assert_eq!(launches(&log), 0);
    for (who, argv) in [
        (Some(boss.as_str()), &["claude", "--model", "claude-sonnet-5-5", "--effort", "high"][..]),
        (Some(&boss), &["codex", "-m", "gpt-6-luna"]),
        (Some(&boss), &["codex", "exec", "-m", "gpt-6-luna", "fix it"]),
        (Some(&boss), &["claude", "mcp", "list"]),
        (Some(&boss), &["opencode"]),
        (Some(&boss), &["ls"]),
        (Some(&other), &["claude"]),
        (None, &["claude"]),
    ] {
        assert_eq!(one(&w, open_cmd(who, None, "/no/such/dir", argv)).await, json!({"error": "no such directory"}), "{who:?} {argv:?}");
    }
    // `find` says which is the Host's, for an open on another device to be refused there the same way.
    assert_eq!(find(&w, &boss).await["host_agent"], true);
    assert!(find(&w, &other).await.get("host_agent").is_none());
    w.stop().await;
}


fn open_kept(who: &str, name: &str) -> Value {
    json!({"op": "open_cmd", "here": DEV, "caller": caller(who), "name": name, "cwd": "/tmp", "argv": [], "keep": true})
}

fn keep_cmd(who: &str, term: &str, off: bool) -> Value {
    json!({"op": "keep_cmd", "here": DEV, "caller": caller(who), "term": term, "off": off})
}

/// Whether the row of `id` in `rapp term ls` (`told`) has `keep`.
async fn told_keep(w: &Worker, id: &str) -> bool {
    let told = one(w, json!({"op": "told"})).await;
    let row = told["terms"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned();
    let row = row.unwrap_or_else(|| panic!("no {id} in {told}"));
    assert!(row["keep"] == true || row.get("keep").is_none(), "{row}");
    row["keep"] == true
}

/// The id of the terminal an open answered with.
fn opened(v: &Value) -> String {
    assert_eq!(v["ok"], true, "{v}");
    v["term"].as_str().unwrap().to_string()
}

/// SF-261213-28: those opened to stay do not count among the 8; as many of them as the caller likes (slots-unlimited).
#[tokio::test]
async fn kept_terminals_do_not_count_among_the_eight() {
    let w = homed_worker().await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let mut kids = Vec::new();
    for n in 1..=8 {
        kids.push(child(&w, &format!("kid{n}"), CAT, &boss, "boss").await);
    }
    assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", &[])).await, json!({"error": "too many"}));
    let mut kept = Vec::new();
    // The 5th and 6th as well: no cap on those opened to stay.
    for n in 1..=6 {
        let id = opened(&one(&w, open_kept(&boss, &format!("stay{n}"))).await);
        assert!(told_keep(&w, &id).await, "{id}");
        kept.push(id);
    }
    // Still none for work.
    assert_eq!(one(&w, open_cmd(Some(&boss), None, "/tmp", &[])).await, json!({"error": "too many"}));
    // The work ones are not marked.
    for (_, id) in &kids {
        assert!(!told_keep(&w, id).await, "{id}");
    }
    let list = &w.ask(json!({"op": "list"})).await[0];
    let rows = list["terms"].as_array().unwrap();
    for r in rows {
        assert_eq!(r["keep"] == true, kept.iter().any(|k| r["id"] == *k), "{r}");
    }
    stop_all(w).await;
}

/// SF-261213-28: `keep` frees a place among the 8, `keep --off` takes one and ends nothing; ending a kept one gives its place back.
#[tokio::test]
async fn keep_and_keep_off_change_the_count() {
    let w = homed_worker().await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let mut kids = Vec::new();
    for n in 1..=8 {
        kids.push(child(&w, &format!("kid{n}"), CAT, &boss, "boss").await);
    }
    let work = || open_cmd(Some(&boss), None, "/tmp", &[]);
    assert_eq!(one(&w, work()).await, json!({"error": "too many"}));
    // Kept afterwards: a place for work comes free.
    let kid8 = kids[7].1.clone();
    assert_eq!(one(&w, keep_cmd(&boss, &kid8, false)).await, json!({"ok": true, "term": kid8, "keep": true}));
    assert!(told_keep(&w, &kid8).await);
    assert_eq!(one(&w, keep_cmd(&boss, &kid8, false)).await["ok"], true, "kept twice is no error");
    opened(&one(&w, work()).await);
    assert_eq!(one(&w, work()).await, json!({"error": "too many"}));
    // Kept no more: 9 for work, none ended, and the next open waits until two have.
    assert_eq!(one(&w, keep_cmd(&boss, &kid8, true)).await, json!({"ok": true, "term": kid8, "keep": false}));
    assert!(!told_keep(&w, &kid8).await, "still there, not kept");
    assert_eq!(one(&w, work()).await, json!({"error": "too many"}));
    for _ in 0..2 {
        let (mut kid, id) = kids.remove(0);
        assert_eq!(one(&w, end_own(Some(&boss), &id)).await, json!({"ok": true, "term": id}));
        kid.wait_exit();
    }
    opened(&one(&w, work()).await);
    assert_eq!(one(&w, work()).await, json!({"error": "too many"}));
    // No cap on the kept ones (slots-unlimited): a 5th opened to stay, and one more marked afterwards, are no error.
    for n in 1..=5 {
        opened(&one(&w, open_kept(&boss, &format!("stay{n}"))).await);
    }
    let kid3 = kids[0].1.clone();
    assert_eq!(one(&w, keep_cmd(&boss, &kid3, false)).await, json!({"ok": true, "term": kid3, "keep": true}));
    // Marked afterwards, it gives its place among the 8 back.
    opened(&one(&w, work()).await);
    assert_eq!(one(&w, work()).await, json!({"error": "too many"}));
    stop_all(w).await;
}

/// SF-261213-28: only the one that opened a terminal marks it; the marks outlive a serve started again.
#[tokio::test]
async fn keep_is_the_openers_and_outlives_a_restart() {
    let w = homed_worker().await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_other, other) = window(&w, "other", CAT).await;
    let (_kid, kid) = child(&w, "kid", CAT, &boss, "boss").await;
    let stay = opened(&one(&w, open_kept(&boss, "stay")).await);
    assert_eq!(one(&w, keep_cmd(&other, &kid, false)).await, json!({"error": "not own", "term": kid}));
    assert_eq!(one(&w, keep_cmd(&other, &stay, true)).await, json!({"error": "not own", "term": stay}));
    // Nor a person's own terminal.
    assert_eq!(one(&w, keep_cmd(&boss, &other, false)).await, json!({"error": "not own", "term": other}));
    assert!(!told_keep(&w, &kid).await);
    assert!(told_keep(&w, &stay).await);
    assert_eq!(one(&w, keep_cmd(&boss, &kid, false)).await["ok"], true);

    let (_, _, code, dir) = w.stop_keeping().await;
    assert_eq!(code, Some(0));
    let script = dir.path().join("launch.sh");
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    assert!(told_keep(&w, &stay).await);
    assert!(told_keep(&w, &kid).await);
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(row(list, &stay).unwrap()["keep"], true, "{list}");
    assert!(row(list, &boss).unwrap().get("keep").is_none(), "{list}");
    stop_all(w).await;
}


// ---- 外部风险 (external-risk card spec §3, §6) ----

fn risk_req(term: &str, off: bool, person: bool, who: Option<&str>) -> Value {
    json!({"op": "risk", "here": DEV, "term": term, "off": off, "person": person, "caller": who.map(caller)})
}

/// The row of `id` in `rapp term ls` (`told`).
async fn told_row(w: &Worker, id: &str) -> Value {
    let told = one(w, json!({"op": "told"})).await;
    told["terms"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned().unwrap_or_else(|| panic!("no {id} in {told}"))
}

/// The ids in the worker's `risk.json`.
fn risk_file(w: &Worker) -> Vec<String> {
    let b = std::fs::read(w.pty_dir().join("risk.json")).unwrap_or_default();
    serde_json::from_slice(&b).unwrap_or_default()
}

const RISK_CARD: &str = "外部风险卡片不能做这件事";

/// Marked by anyone at once; on every row of it, in `risk.json` and in `whose`; still there for a serve started again. Never
/// taken off for the marked terminal itself, by the caller it names or by the process that runs in it; at once for a person.
#[tokio::test]
async fn risk_is_marked_by_anyone_and_taken_off_at_once_only_for_a_person() {
    let w = Worker::start(None).await;
    let (bot_win, bot) = window(&w, "bot", CAT).await;
    let (_o, other) = window(&w, "other", CAT).await;
    assert!(row(&w.ask(json!({"op": "list"})).await[0], &bot).unwrap().get("risk").is_none());
    assert_eq!(one(&w, json!({"op": "risks"})).await, json!({"ok": true, "terms": []}));
    // By name, by a command in no terminal.
    assert_eq!(one(&w, risk_req("bot", false, false, None)).await, json!({"ok": true, "term": bot, "risk": true}));
    assert_eq!(one(&w, risk_req(&bot, false, false, Some(&other))).await, json!({"ok": true, "term": bot, "risk": true}), "twice is no error");
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(row(list, &bot).unwrap()["risk"], true, "{list}");
    assert!(row(list, &other).unwrap().get("risk").is_none(), "{list}");
    assert_eq!(told_row(&w, &bot).await["risk"], true);
    assert_eq!(risk_file(&w), std::slice::from_ref(&bot));
    assert_eq!(one(&w, json!({"op": "risks"})).await, json!({"ok": true, "terms": [bot]}));
    let cat = first_child(bot_win.pid() as i32).await;
    assert_eq!(one(&w, json!({"op": "whose", "pid": cat})).await, json!({"ok": true, "term": bot, "name": "bot", "risk": true}));

    let (_, _, code, dir) = w.stop_keeping().await;
    assert_eq!(code, Some(0));
    let w = Worker::start_in(dir, None, None).await;
    assert_eq!(row(&w.ask(json!({"op": "list"})).await[0], &bot).unwrap()["risk"], true, "a serve started again knows it");

    let refused = json!({"error": "risk card", "msg": RISK_CARD, "term": bot});
    // The marked terminal itself, even as a person.
    assert_eq!(one(&w, risk_req(&bot, true, false, Some(&bot))).await, refused);
    assert_eq!(one(&w, risk_req(&bot, true, true, Some(&bot))).await, refused);
    // A process in it, whatever caller it names.
    let mut by_pid = risk_req(&bot, true, true, Some(&other));
    by_pid["caller_pid"] = json!(cat);
    assert_eq!(one(&w, by_pid).await, refused);
    // Another marked one may not either.
    assert_eq!(one(&w, risk_req(&other, false, false, None)).await["risk"], true);
    assert_eq!(one(&w, risk_req(&bot, true, true, Some(&other))).await, refused);
    assert_eq!(one(&w, risk_req(&other, true, true, None)).await, json!({"ok": true, "term": other, "risk": false}));
    assert_eq!(row(&w.ask(json!({"op": "list"})).await[0], &bot).unwrap()["risk"], true, "still marked");
    // A person: at once.
    assert_eq!(one(&w, risk_req(&bot, true, true, Some(&other))).await, json!({"ok": true, "term": bot, "risk": false}));
    assert!(row(&w.ask(json!({"op": "list"})).await[0], &bot).unwrap().get("risk").is_none());
    assert!(risk_file(&w).is_empty());
    assert_eq!(one(&w, json!({"op": "whose", "pid": cat})).await["risk"], false);
    // Off when not marked: nothing to do.
    assert_eq!(one(&w, risk_req(&bot, true, false, None)).await, json!({"ok": true, "term": bot, "risk": false}));
    assert_eq!(one(&w, risk_req("nope", false, false, None)).await, json!({"error": "not found"}));
    w.stop().await;
}

/// Not a person: a card on the marked terminal, 「允许取消」; the mark goes only once a person allows it. A no, or no answer
/// in time, leaves it.
#[tokio::test]
async fn risk_off_waits_for_a_person_on_a_card() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, bot) = window(&w, "bot", CAT).await;
    let (_h, host) = window(&w, "host", CAT).await;
    assert_eq!(one(&w, risk_req(&bot, false, false, Some(&host))).await["risk"], true);
    let mut off = risk_req(&bot, true, false, Some(&host));
    off["hold"] = json!(1);
    assert_eq!(one(&w, off.clone()).await, json!({"error": "waiting", "term": bot}));
    let row = row_of(&w, &bot).await;
    assert_eq!(row["risk"], true, "{row}");
    assert_eq!((&row["ps"]["app"], &row["ps"]["state"], &row["ps"]["msg"]), (&json!("rapp"), &json!("blocked"), &json!("取消外部风险：bot")), "{row}");
    assert_eq!((&row["card"]["allow"], &row["card"]["by"], &row["card"]["never"]), (&json!("允许取消"), &json!("host"), &json!("security")), "{row}");
    assert_eq!((&row["card"]["head"], &row["card"]["allow_code"]), (&json!({"code": "gate_head_risk_off", "args": {"name": "bot"}}), &json!("gate_allow_off")), "{row}");
    assert_eq!((&row["card"]["text_code"], &row["card"]["text_args"]), (&json!("gate_text_risk_off"), &json!({"who": "host", "name": "bot"})), "{row}");
    assert_eq!(row["ps"]["ask"]["buttons"], json!(["允许取消", "拒绝"]), "{row}");
    // Asked again: the same card.
    assert_eq!(one(&w, off.clone()).await, json!({"error": "waiting", "term": bot}));
    // A no: still marked, and told once.
    let seq = row["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&bot, &seq, "Rapp-Deny", None)).await, [json!({"ok": true})]);
    let v = one(&w, off.clone()).await;
    assert_eq!((&v["error"], &v["why"]), (&json!("denied"), &json!("denied")), "{v}");
    assert_eq!(row_of(&w, &bot).await["risk"], true);
    assert_eq!(risk_file(&w), std::slice::from_ref(&bot));
    // Again: a new card; a yes takes it off, and the one waiting hears so.
    let mut waits = off.clone();
    waits["hold"] = json!(20);
    let asker = {
        let port = w.port;
        tokio::spawn(async move {
            let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
            let (r, mut wr) = s.into_split();
            wr.write_all(format!("{waits}\n{TOKEN}\n").as_bytes()).await.unwrap();
            let mut lines = BufReader::new(r).lines();
            let l = timeout(Duration::from_secs(30), lines.next_line()).await.unwrap().unwrap().unwrap();
            drop(wr);
            serde_json::from_str::<Value>(&l).unwrap()
        })
    };
    let end = Instant::now() + Duration::from_secs(10);
    let seq = loop {
        let row = row_of(&w, &bot).await;
        if row["card"]["allow"] == "允许取消" {
            break row["ps"]["seq"].clone();
        }
        assert!(Instant::now() < end, "no card: {row}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(w.ask(person(&bot, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert_eq!(asker.await.unwrap(), json!({"ok": true, "term": bot, "risk": false}));
    let row = row_of(&w, &bot).await;
    assert!(row.get("risk").is_none() && row["card"].is_null(), "{row}");
    assert!(risk_file(&w).is_empty());
    let lines = audit_lines(root.path());
    let decided: Vec<(&str, &str)> = lines.iter().map(|l| (l["decision"].as_str().unwrap(), l["kind"][0].as_str().unwrap())).collect();
    assert_eq!(decided, [("denied", "risk:off"), ("allowed_once", "risk:off")], "{lines:?}");
    w.stop().await;
}

/// A yes to taking the mark off is no yes for a mark put on again later: that one is asked anew.
#[tokio::test]
async fn an_old_yes_does_not_take_a_new_mark_off() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_b, bot) = window(&w, "bot", CAT).await;
    assert_eq!(one(&w, risk_req(&bot, false, false, None)).await["risk"], true);
    let mut off = risk_req(&bot, true, false, None);
    off["hold"] = json!(1);
    assert_eq!(one(&w, off.clone()).await, json!({"error": "waiting", "term": bot}));
    let seq = row_of(&w, &bot).await["ps"]["seq"].clone();
    // Allowed while nobody waits for it: off.
    assert_eq!(w.ask(person(&bot, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert!(row_of(&w, &bot).await.get("risk").is_none());
    // Marked again: the yes of before is not this one's.
    assert_eq!(one(&w, risk_req(&bot, false, false, None)).await["risk"], true);
    assert_eq!(one(&w, off).await, json!({"error": "waiting", "term": bot}));
    assert_eq!(row_of(&w, &bot).await["risk"], true);
    w.stop().await;
}

/// A terminal keeps its id when it is put away and taken up again: the mark stays with it, on the rows of the records
/// another device is shown as well.
#[tokio::test]
async fn risk_stays_through_park_and_resume() {
    let (w, _, _) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let dir = w.pty_dir();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kid = opened(&one(&w, open_cmd(Some(&boss), Some("kid"), &cwd, &[])).await);
    assert_eq!(one(&w, risk_req(&kid, false, false, Some(&boss))).await["risk"], true);
    let pid = pty::wait_status(&dir, "kid").await.pid;
    assert_eq!(one(&w, park_cmd(Some(&boss), &kid, false)).await, json!({"ok": true, "term": kid}));
    gone_within(pid, Duration::from_secs(2));
    assert_eq!(risk_file(&w), std::slice::from_ref(&kid), "put away, not gone");
    let parked = one(&w, json!({"op": "ended", "parked": true})).await;
    let r = parked["rows"].as_array().unwrap().iter().find(|r| format!("term:pty:{}", r["key"].as_str().unwrap()) == kid).cloned();
    assert_eq!(r.unwrap_or_default()["risk"], true, "{parked}");
    let rec = one(&w, json!({"op": "record", "term": kid})).await;
    assert_eq!(rec["row"]["risk"], true, "{rec}");
    let v = one(&w, resume_cmd(Some(&boss), &kid, false)).await;
    assert_eq!((&v["ok"], &v["term"]), (&json!(true), &json!(kid)), "{v}");
    assert_eq!(told_row(&w, &kid).await["risk"], true);
    assert_eq!(row_of(&w, &kid).await["risk"], true);
    end_all(&dir).await;
    w.stop().await;
}

/// A terminal that reports the state it is sent a line of (`idle` first), with no shell in front once `awk` is.
const STATES: &[&str] = &["/bin/sh", "-c", "printf '\\033]7501;state=idle\\007'; exec awk '{ printf \"\\033]7501;state=%s\\007\", $0; fflush() }'"];

/// Sends `state` to the terminal of [`STATES`], and waits until it is in it.
async fn set_state(w: &Worker, term: &str, state: &str) {
    let r = one(w, say(None, term, state, None)).await;
    assert_eq!(r["ok"], true, "{r}");
    wait_st(w, term, state).await;
}

/// §6: from the words of a terminal marked 外部风险 until the Host rests again, what `trust.json` lets the Host do is asked all
/// the same, sending to an agent too; the cards say so, and so do the Host's rows. After, all is as before.
#[tokio::test]
async fn an_external_round_lets_nothing_through_until_the_host_rests() {
    let root = gate_root(&["read-only"]);
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let w = Worker::start_opts(dir, None, None, Some(&script), Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_d, cwd) = real_dir();
    let Some((_win, sh)) = prompt_window(&w, "sh1", Path::new(&cwd)).await else { return };
    let (_h, host) = window(&w, "host", STATES).await;
    wait_st(&w, &host, "idle").await;
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &host).await["fg"] != "awk" {
        assert!(Instant::now() < end, "awk never in front");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    one(&w, json!({"op": "mark_host", "term": host})).await;
    let (_a, agent) = window(&w, "agent", &["/bin/sh", "-c", "printf '\\033]7501;state=idle\\007'; exec cat"]).await;
    let seq = wait_st(&w, &agent, "idle").await;
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &agent).await["fg"] != "cat" {
        assert!(Instant::now() < end, "cat never in front");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut to_agent = send(Some(&host), &agent, "do the thing", 1);
    to_agent["seq"] = json!(seq);
    // Before: let through.
    assert_eq!(one(&w, send(Some(&host), &sh, "ls", 1)).await["ok"], true);
    wait_named_prompt(&w, "sh1").await;

    assert_eq!(one(&w, json!({"op": "external_round", "term": host})).await, json!({"ok": true, "term": host}));
    assert_eq!(row_of(&w, &host).await["external_round"], true);
    assert_eq!(told_row(&w, &host).await["external_round"], true);
    assert!(row_of(&w, &sh).await.get("external_round").is_none());
    // Gate one: asked, though open.
    assert_eq!(one(&w, send(Some(&host), &sh, "ls", 1)).await["error"], "waiting");
    let row = row_of(&w, &sh).await;
    assert_eq!((&row["card"]["external"], &row["card"]["host"], &row["card"]["kinds"]), (&json!(true), &json!(true), &json!(["ls"])), "{row}");
    w.ask(person(&sh, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    // To an agent: asked too.
    assert_eq!(one(&w, to_agent.clone()).await["error"], "waiting");
    let row = row_of(&w, &agent).await;
    assert_eq!(row["card"]["external"], true, "{row}");
    w.ask(person(&agent, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    // Gate three: the new terminal waits on a card.
    let mut open = open_cmd(Some(&host), Some("kid"), &cwd, &["ls"]);
    open["hold"] = json!(1);
    let v = one(&w, open).await;
    assert_eq!(v["error"], "waiting", "{v}");
    let kid = v["term"].as_str().unwrap().to_string();
    let row = row_of(&w, &kid).await;
    assert_eq!(row["card"]["external"], true, "{row}");
    w.ask(person(&kid, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    wait_gone(&w, &kid).await;
    // Working on it, and the round goes on; at rest again, it is over.
    set_state(&w, &host, "working").await;
    assert_eq!(row_of(&w, &host).await["external_round"], true);
    set_state(&w, &host, "idle").await;
    assert!(row_of(&w, &host).await.get("external_round").is_none());
    // (Not the words refused just now: run again, a command is told what came of its card first.)
    assert_eq!(one(&w, send(Some(&host), &sh, "ls -a", 1)).await["ok"], true, "let through again");
    wait_named_prompt(&w, "sh1").await;
    let mut to_agent = send(Some(&host), &agent, "do the next thing", 1);
    to_agent["seq"] = json!(wait_st(&w, &agent, "idle").await);
    assert_eq!(one(&w, to_agent).await["ok"], true);

    // A say with `external` begins one as well, before its words go in.
    let mut ext = say(None, &host, "working", None);
    ext["external"] = json!(true);
    assert_eq!(one(&w, ext).await["ok"], true);
    wait_st(&w, &host, "working").await;
    assert_eq!(row_of(&w, &host).await["external_round"], true);
    assert_eq!(one(&w, send(Some(&host), &sh, "ls -l", 1)).await["error"], "waiting");
    let row = row_of(&w, &sh).await;
    w.ask(person(&sh, &row["ps"]["seq"], "Rapp-Deny", None)).await;
    set_state(&w, &host, "idle").await;
    assert!(row_of(&w, &host).await.get("external_round").is_none());
    let lines = audit_lines(root.path());
    let opened: Vec<&Value> = lines.iter().filter(|l| l["decision"] == "open").collect();
    assert_eq!(opened.len(), 2, "only outside the rounds: {lines:?}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}


// ---- 常驻终端开机、服务重启后自动重开 (kept-restart spec) ----

/// A worker that opens real windows ([`launcher`]) and, with `root`, has the gates on; its shells find the stand-in services
/// `names` first ([`fake::fake_bin`]: each writes its arguments to `<name>.log` and stays). The directory the logs are in.
async fn restart_worker(names: &[&str], root: Option<&Path>) -> (Worker, std::path::PathBuf) {
    restart_worker_env(names, root, &[]).await
}

/// [`restart_worker`] with `env` set for serve.
async fn restart_worker_env(names: &[&str], root: Option<&Path>, env: &[(&str, &str)]) -> (Worker, std::path::PathBuf) {
    let dir = short_dir();
    let script = launcher(dir.path(), "");
    let (bin, home) = (dir.path().join("bin"), dir.path().join("home"));
    std::fs::create_dir(&bin).unwrap();
    for n in names {
        fake::fake_bin(&bin, n, &dir.path().join(format!("{n}.log")));
    }
    for f in [".zshrc", ".bash_profile"] {
        let rc = std::fs::read_to_string(home.join(f)).unwrap();
        std::fs::write(home.join(f), format!("{rc}PATH='{}':$PATH\n", bin.display())).unwrap();
    }
    let logs = dir.path().to_path_buf();
    (Worker::start_env(dir, None, None, Some(&script), root, env).await, logs)
}

/// An `open_cmd` of `who`, kept or not, of the terminal `name` in `cwd` running `argv`.
fn open_keep(who: &str, name: &str, cwd: &str, argv: &[&str], keep: bool) -> Value {
    json!({"op": "open_cmd", "here": DEV, "caller": caller(who), "name": name, "cwd": cwd, "argv": argv, "keep": keep, "hold": 1})
}

/// The holder pid of the live terminal `id`; none when it is not alive.
async fn pid_of(w: &Worker, id: &str) -> Option<u32> {
    let token = rapp_term::pty::local::token(&w.pty_dir()).ok()?;
    let live = rapp_term::pty::local::scan(&w.pty_dir(), &token).await;
    live.into_iter().find(|s| s.key.as_deref() == Some(key_in(id))).map(|s| s.pid)
}

/// Sends SIGTERM to the holder of `id`, as a shutdown does, and waits until it is gone.
async fn take_away(w: &Worker, id: &str) {
    take_away_within(w, id, Duration::from_secs(5)).await;
}

/// [`take_away`], the holder gone within `most`; its pid.
async fn take_away_within(w: &Worker, id: &str, most: Duration) -> u32 {
    let pid = pid_of(w, id).await.unwrap_or_else(|| panic!("{id} is not alive"));
    unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    gone_within(pid, most);
    pid
}

/// Waits until `id` is alive with a holder other than `not`; its pid.
async fn back(w: &Worker, id: &str, not: Option<u32>, most: Duration) -> u32 {
    let end = Instant::now() + most;
    loop {
        if let Some(p) = pid_of(w, id).await.filter(|p| Some(*p) != not) {
            return p;
        }
        assert!(Instant::now() < end, "{id} never came back");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Fails if `id` comes alive within `most`.
async fn stays_away(w: &Worker, id: &str, most: Duration) {
    let end = Instant::now() + most;
    while Instant::now() < end {
        assert_eq!(pid_of(w, id).await, None, "{id} came back");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The row of `id` in `rapp term ls` (`told`).
async fn told_of(w: &Worker, id: &str) -> Value {
    let told = one(w, json!({"op": "told"})).await;
    told["terms"].as_array().unwrap().iter().find(|t| t["id"] == id).cloned().unwrap_or(Value::Null)
}

/// Stops the worker first, so that it opens nothing again, then the terminals that are left.
async fn stop_all(w: Worker) {
    let dir = w.pty_dir();
    let (_, _, _, d) = w.stop_keeping().await;
    end_all(&dir).await;
    drop(d);
}

/// Spec §2, §9: started again, serve opens again the kept terminal taken away while it was not running: same id, name,
/// directory, its command running; one that is not kept stays away.
#[tokio::test]
async fn a_kept_terminal_comes_back_after_serve_starts_again() {
    let (w, logs) = restart_worker(&["llmd", "workd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kept = opened(&one(&w, open_keep(&boss, "llm", &cwd, &["llmd", "serve", "--port", "8101"], true)).await);
    let work = opened(&one(&w, open_keep(&boss, "work", &cwd, &["workd", "x"], false)).await);
    let (llm_log, work_log) = (logs.join("llmd.log"), logs.join("workd.log"));
    wait_log(&llm_log, |l| l.first().is_some_and(|f| f == "serve --port 8101")).await;
    wait_log(&work_log, |l| !l.is_empty()).await;
    wait_snap(&w, &kept, |s| s.cmd.as_deref() == Some("llmd serve --port 8101")).await;
    wait_snap(&w, &work, |s| s.cmd.is_some()).await;
    // serve goes; the machine takes both terminals away meanwhile; serve comes again.
    let script = logs.join("launch.sh");
    let pids = [pid_of(&w, &kept).await.unwrap(), pid_of(&w, &work).await.unwrap()];
    let (_, _, code, dir) = w.stop_keeping().await;
    assert_eq!(code, Some(0));
    std::fs::remove_file(&llm_log).unwrap();
    std::fs::remove_file(&work_log).unwrap();
    for p in pids {
        unsafe { libc::kill(p as i32, libc::SIGTERM) };
        gone_within(p, Duration::from_secs(5));
    }
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let pid = back(&w, &kept, None, Duration::from_secs(20)).await;
    let lines = wait_log(&llm_log, |l| !l.is_empty()).await;
    eprintln!("kept-restart: back as {kept} (holder {pid}), its command wrote {lines:?}");
    assert_eq!(lines[0], "serve --port 8101", "the same command runs");
    let st = pty::wait_status(&w.pty_dir(), "llm").await;
    assert_eq!((st.key.as_deref(), st.name.as_str()), (Some(key_in(&kept)), "llm"), "the same id and name");
    wait_cwd(&w.pty_dir(), "llm").await;
    assert_eq!(pty::wait_status(&w.pty_dir(), "llm").await.cwd.as_deref(), Some(cwd.as_str()), "the same directory");
    let ls = told_of(&w, &kept).await;
    eprintln!("kept-restart: rapp term ls row {ls}");
    assert_eq!((&ls["keep"], ls["restarted"].as_u64().is_some_and(|t| t > 0)), (&json!(true), true), "{ls}");
    let list = one(&w, json!({"op": "list"})).await;
    assert!(row(&list, &kept).unwrap()["restarted"].as_u64().is_some_and(|t| t > 0), "{list}");
    let t = starts_and_ends(&w, &kept);
    assert_eq!(t[t.len() - 2..], ["end signal", "resume"], "{t:?}");
    // Not kept: not opened again.
    stays_away(&w, &work, Duration::from_secs(6)).await;
    assert!(!work_log.exists(), "its command ran again");
    stop_all(w).await;
}

/// Spec §2: taken away while serve runs, it comes back too; and its card says it was opened again only while it is that one.
#[tokio::test]
async fn a_kept_terminal_taken_away_while_serve_runs_comes_back() {
    let (w, logs) = restart_worker(&["llmd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kept = opened(&one(&w, open_keep(&boss, "llm", &cwd, &["llmd", "serve"], true)).await);
    let log = logs.join("llmd.log");
    wait_log(&log, |l| !l.is_empty()).await;
    wait_snap(&w, &kept, |s| s.cmd.as_deref() == Some("llmd serve")).await;
    assert!(told_of(&w, &kept).await.get("restarted").is_none(), "opened, not opened again");
    let first = pid_of(&w, &kept).await;
    std::fs::remove_file(&log).unwrap();
    take_away(&w, &kept).await;
    let pid = back(&w, &kept, first, Duration::from_secs(20)).await;
    let lines = wait_log(&log, |l| !l.is_empty()).await;
    eprintln!("kept-restart: {kept} back (holder {pid}), its command wrote {lines:?}");
    assert_eq!(lines[0], "serve");
    assert_eq!(pty::wait_status(&w.pty_dir(), "llm").await.name, "llm");
    assert!(told_of(&w, &kept).await["restarted"].as_u64().is_some(), "opened again");
    stop_all(w).await;
}

/// Spec §3: not kept, ended (`term end`), quit on its card (`end`), put away (`park`), kept no more (`keep --off`): none comes back.
#[tokio::test]
async fn what_a_person_ended_or_did_not_keep_stays_away() {
    let names = ["plaind", "endd", "quitd", "parkd", "offd"];
    let (w, logs) = restart_worker(&names, None).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let mut ids = Vec::new();
    for n in names {
        let keep = n != "plaind";
        let id = opened(&one(&w, open_keep(&boss, n, &cwd, &[n, "run"], keep)).await);
        wait_log(&logs.join(format!("{n}.log")), |l| !l.is_empty()).await;
        wait_snap(&w, &id, |s| s.cmd.is_some()).await;
        ids.push(id);
    }
    let [plain, ended, quit, parked, off] = <[String; 5]>::try_from(ids.clone()).unwrap();
    for n in names {
        std::fs::remove_file(logs.join(format!("{n}.log"))).unwrap();
    }
    take_away(&w, &plain).await;
    assert_eq!(one(&w, end_own(Some(&boss), &ended)).await, json!({"ok": true, "term": ended}));
    assert_eq!(one(&w, json!({"op": "end", "term": quit})).await, json!({"ok": true}));
    assert_eq!(one(&w, park_cmd(Some(&boss), &parked, true)).await, json!({"ok": true, "term": parked}));
    assert_eq!(one(&w, keep_cmd(&boss, &off, true)).await, json!({"ok": true, "term": off, "keep": false}));
    take_away(&w, &off).await;
    for (id, how) in [(&ended, "ended"), (&quit, "ended"), (&parked, "parked"), (&off, "signal"), (&plain, "signal")] {
        assert_eq!(wait_snap(&w, id, |s| s.end.is_some()).await.end.unwrap().how, how, "{id}");
    }
    stays_away(&w, &plain, Duration::from_secs(4)).await;
    for id in &ids {
        stays_away(&w, id, Duration::from_millis(400)).await;
    }
    for n in names {
        assert!(!logs.join(format!("{n}.log")).exists(), "{n} ran again");
    }
    eprintln!("kept-restart: none of not kept / term end / 退出 / park / keep --off came back: {ids:?}");
    stop_all(w).await;
}

/// Spec §5: within ten minutes, opened again three times; taken away the fourth time it stays away, and the list's own row
/// says so for 「需要你」. A person taking it up again starts it over.
#[tokio::test]
async fn the_fourth_time_within_ten_minutes_it_stops() {
    let (w, logs) = restart_worker(&["llmd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kept = opened(&one(&w, open_keep(&boss, "llm", &cwd, &["llmd", "serve"], true)).await);
    let log = logs.join("llmd.log");
    wait_log(&log, |l| !l.is_empty()).await;
    wait_snap(&w, &kept, |s| s.cmd.is_some()).await;
    for n in 1..=3 {
        let was = pid_of(&w, &kept).await;
        std::fs::remove_file(&log).unwrap();
        take_away(&w, &kept).await;
        let pid = back(&w, &kept, was, Duration::from_secs(20)).await;
        wait_log(&log, |l| !l.is_empty()).await;
        eprintln!("kept-restart: taken away {n}, back as holder {pid}");
    }
    std::fs::remove_file(&log).unwrap();
    take_away(&w, &kept).await;
    stays_away(&w, &kept, Duration::from_secs(8)).await;
    assert!(!log.exists(), "it ran again");
    let list = one(&w, json!({"op": "list"})).await;
    let stopped = list["hosts"][0]["stopped"].clone();
    eprintln!("kept-restart: taken away 4, not back; the list's stopped: {stopped}");
    assert_eq!((&stopped[0]["id"], &stopped[0]["name"], &stopped[0]["n"]), (&json!(kept), &json!("llm"), &json!(3)), "{list}");
    // A person takes it up again: it starts over.
    let v = one(&w, json!({"op": "resume", "term": kept})).await;
    assert_eq!(v["ok"], true, "{v}");
    back(&w, &kept, None, Duration::from_secs(10)).await;
    let end = Instant::now() + Duration::from_secs(10);
    while one(&w, json!({"op": "list"})).await["hosts"][0].get("stopped").is_some() {
        assert!(Instant::now() < end, "still stopped");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    stop_all(w).await;
}

/// Spec §6: what a person had to allow at the open is asked again when it is opened again: a card on it, and nothing runs
/// until a person allows it; then it runs, audited `via: restart`.
#[tokio::test]
async fn a_command_that_needed_a_person_waits_for_one_again() {
    let root = gate_root(&[]);
    let (w, logs) = restart_worker(&["llmd"], Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let v = one(&w, open_keep(&boss, "llm", &cwd, &["llmd", "serve"], true)).await;
    assert_eq!(v["error"], "waiting", "the open asks first: {v}");
    let kept = v["term"].as_str().unwrap().to_string();
    let seq = row_of(&w, &kept).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&kept, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    let log = logs.join("llmd.log");
    wait_log(&log, |l| !l.is_empty()).await;
    wait_snap(&w, &kept, |s| s.cmd.is_some()).await;
    let was = pid_of(&w, &kept).await;
    std::fs::remove_file(&log).unwrap();
    take_away(&w, &kept).await;
    back(&w, &kept, was, Duration::from_secs(20)).await;
    let end = Instant::now() + Duration::from_secs(20);
    let row = loop {
        let row = row_of(&w, &kept).await;
        if row["card"].is_object() {
            break row;
        }
        assert!(Instant::now() < end, "no card: {row}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    eprintln!("kept-restart: card on the terminal opened again: ps {} card {}", row["ps"], row["card"]);
    assert_eq!((&row["ps"]["app"], &row["ps"]["ask"]["text"], &row["card"]["by"]), (&json!("rapp"), &json!("llmd serve"), &json!("自动重开")), "{row}");
    assert_eq!(row["card"]["by_code"], "gate_by_restart", "{row}");
    assert!(row["card"]["note_code"].as_str().is_some_and(|c| c.starts_with("gate_note_restart")), "{row}");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!log.exists(), "it ran without a person");
    assert_eq!(w.ask(person(&kept, &row["ps"]["seq"], "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    let lines = wait_log(&log, |l| !l.is_empty()).await;
    eprintln!("kept-restart: allowed, it ran: {lines:?}");
    let audit = audit_lines(root.path());
    let last = audit.last().unwrap();
    assert_eq!((&last["via"], &last["decision"], &last["text"]), (&json!("restart"), &json!("allowed_once"), &json!("llmd serve")), "{audit:?}");
    stop_all(w).await;
}

/// Spec §6: what `trust.json` let through as the Host's at the open runs again at once, audited `via: restart`.
#[tokio::test]
async fn what_trust_let_through_for_the_host_runs_again_at_once() {
    let root = gate_root(&["read-only"]);
    let (w, _) = restart_worker(&[], Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, host) = window(&w, "host", CAT).await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": host})).await, json!({"ok": true}));
    let (_d, cwd) = real_dir();
    // `tail -f` of a file: read-only, and it stays.
    std::fs::write(Path::new(&cwd).join("f"), "hello\n").unwrap();
    let kept = opened(&one(&w, open_keep(&host, "tail", &cwd, &["tail", "-f", "f"], true)).await);
    wait_snap(&w, &kept, |s| s.cmd.as_deref() == Some("tail -f f")).await;
    let was = pid_of(&w, &kept).await;
    take_away(&w, &kept).await;
    back(&w, &kept, was, Duration::from_secs(20)).await;
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let audit = audit_lines(root.path());
        if let Some(l) = audit.iter().find(|l| l["via"] == "restart") {
            eprintln!("kept-restart: let through again for the Host: {l}");
            assert_eq!((&l["decision"], &l["text"], &l["host"]), (&json!("open"), &json!("tail -f f"), &json!(true)), "{l}");
            break;
        }
        assert!(Instant::now() < end, "never let through: {audit:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_screen(&w, &kept, "hello").await;
    assert!(row_of(&w, &kept).await["card"].is_null(), "no card");
    stop_all(w).await;
}

/// Spec §2: the mark 外部风险 and the project it is in hold for the terminal opened again, which is the same id.
#[tokio::test]
async fn risk_and_project_stay_with_a_kept_terminal_opened_again() {
    let root = gate_root(&[]);
    let (_d, cwd) = real_dir();
    let mut table = std::collections::BTreeMap::new();
    table.insert("p1".to_string(), rapp_ctx::local::Here { dir: cwd.clone(), repo: "git@h:a/b.git".into() });
    rapp_ctx::local::save_local(root.path(), &table).unwrap();
    let (w, _) = restart_worker(&[], Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_boss, boss) = window(&w, "boss", CAT).await;
    // Only its shell: nothing for the gates.
    let kept = opened(&one(&w, open_keep(&boss, "bot", &cwd, &[], true)).await);
    assert_eq!(one(&w, risk_req(&kept, false, true, None)).await, json!({"ok": true, "term": kept, "risk": true}));
    wait_cwd(&w.pty_dir(), "bot").await;
    let end = Instant::now() + Duration::from_secs(10);
    while row_of(&w, &kept).await["projects"] != json!(["p1"]) {
        assert!(Instant::now() < end, "never in p1: {}", row_of(&w, &kept).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    wait_snap(&w, &kept, |s| s.cwd.as_deref() == Some(cwd.as_str())).await;
    let was = pid_of(&w, &kept).await;
    take_away(&w, &kept).await;
    back(&w, &kept, was, Duration::from_secs(20)).await;
    wait_cwd(&w.pty_dir(), "bot").await;
    let end = Instant::now() + Duration::from_secs(10);
    let row = loop {
        let row = row_of(&w, &kept).await;
        if row["projects"] == json!(["p1"]) {
            break row;
        }
        assert!(Instant::now() < end, "not in p1 after: {row}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    eprintln!("kept-restart: opened again, row risk={} projects={} keep={}", row["risk"], row["projects"], row["keep"]);
    assert_eq!((&row["risk"], &row["keep"]), (&json!(true), &json!(true)), "{row}");
    stop_all(w).await;
}


// ---- 接管 (adopt-term spec §2.1–§2.3, part 1) ----

/// An `adopt` of `term`: `off` takes it back; `person`: the service made sure a person asks; `pid`: the process that ran it.
fn adopt_req(term: &str, off: bool, person: bool, pid: Option<i32>) -> Value {
    json!({"op": "adopt", "here": DEV, "term": term, "off": off, "person": person, "caller_pid": pid, "hold": 1})
}

/// The ids in the worker's `adopt.json`.
fn adopt_file(w: &Worker) -> Vec<String> {
    let b = std::fs::read(w.pty_dir().join("adopt.json")).unwrap_or_default();
    serde_json::from_slice::<serde_json::Map<String, Value>>(&b).unwrap_or_default().keys().cloned().collect()
}

/// The process the terminal of `win` runs (its `cat`): a command run there comes from it.
async fn in_term(win: &Window) -> i32 {
    first_child(win.pid() as i32).await
}

/// The terminals handed to the Host, as `adopted` lists them.
async fn adopted_ids(w: &Worker) -> Vec<String> {
    let v = one(w, json!({"op": "adopted"})).await;
    v["adopted"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect()
}

/// A Host marked on the window `host`; its id.
async fn host_on(w: &Worker) -> (Window, String) {
    let (win, host) = window(w, "host", CAT).await;
    assert_eq!(one(w, json!({"op": "mark_host", "term": host})).await, json!({"ok": true}));
    (win, host)
}

/// Spec §2.1, §2.3: from no terminal, a person's terminal is handed over at once: its row says so, who opened it does not
/// change; again is no error; it is still so for a serve started again. Without a Host: `no host`. Taken back at once.
#[tokio::test]
async fn a_process_in_no_terminal_hands_over_at_once_and_it_outlives_a_restart() {
    let w = Worker::start(None).await;
    let (_mine, mine) = window(&w, "mine", CAT).await;
    assert_eq!(one(&w, adopt_req("mine", false, false, None)).await, json!({"error": "no host", "term": mine}));
    let (_h, _host) = host_on(&w).await;
    let me = std::process::id() as i32;
    let v = one(&w, adopt_req("mine", false, false, Some(me))).await;
    eprintln!("adopt: from no terminal: {v}");
    assert_eq!(v, json!({"ok": true, "term": mine, "adopted": true, "changed": true}));
    assert_eq!(one(&w, adopt_req(&mine, false, false, None)).await["changed"], false, "twice is no error");
    let told = told_row(&w, &mine).await;
    eprintln!("adopt: told row {told}");
    assert_eq!(told["adopted"], true, "{told}");
    assert!(told.get("by").is_none(), "who opened it stays: {told}");
    let list = &w.ask(json!({"op": "list"})).await[0];
    assert_eq!(row(list, &mine).unwrap()["adopted"], true, "{list}");
    assert_eq!(list["hosts"][0]["adopt"], true, "this serve takes adopt: {list}");
    assert_eq!(adopt_file(&w), std::slice::from_ref(&mine));
    let (_, _, _, dir) = w.stop_keeping().await;
    let w = Worker::start_in(dir, None, None).await;
    assert_eq!(row(&w.ask(json!({"op": "list"})).await[0], &mine).unwrap()["adopted"], true, "a serve started again knows it");
    // Taken back: no Host needed.
    let v = one(&w, adopt_req(&mine, true, false, None)).await;
    assert_eq!(v, json!({"ok": true, "term": mine, "adopted": false, "changed": true}));
    assert!(told_row(&w, &mine).await.get("adopted").is_none());
    assert!(adopt_file(&w).is_empty());
    w.stop().await;
}

/// Spec §2.2.3: not the Host itself, nor one of its own (its crew, one handed over), nor a card marked 外部风险, nor one another
/// device opened, nor an old window, nor one that ended; each with its reason.
#[tokio::test]
async fn what_may_not_be_handed_over() {
    let w = Worker::start(None).await;
    let (_h, host) = host_on(&w).await;
    let (_k, kid) = child(&w, "kid", CAT, &host, "host").await;
    let (_g, grand) = child(&w, "grand", CAT, &kid, "kid").await;
    let (_b, bot) = window(&w, "bot", CAT).await;
    let (_f, farkid) = child_of(&w, "farkid", CAT, "dev2", "term:pty:0000000000000077", "boss").await;
    let (_o, other) = window(&w, "other", CAT).await;
    let (_ok, okid) = child(&w, "okid", CAT, &other, "other").await;
    one(&w, risk_req("bot", false, false, None)).await;
    let why = |v: &Value| (v["error"].as_str().unwrap_or_default().to_string(), v["why"].as_str().unwrap_or_default().to_string());
    for (term, want, msg) in [
        (&host, "host", "这是 Host 自己"),
        (&kid, "crew", "本来就归 Host 管"),
        (&grand, "crew", "本来就归 Host 管"),
        (&bot, "risk", "外部风险卡片不能交给 Host"),
        (&farkid, "far", "是别的电脑开的"),
    ] {
        let v = one(&w, adopt_req(term, false, true, None)).await;
        eprintln!("adopt: refused {term}: {v}");
        assert_eq!(why(&v), ("cannot adopt".to_string(), want.to_string()), "{v}");
        assert_eq!(v["msg"], msg);
        assert_eq!(v["msg_code"], format!("adopt_{want}"), "{v}");
    }
    // One a terminal of this device opened may: it is the owner's still.
    assert_eq!(one(&w, adopt_req(&okid, false, true, None)).await["adopted"], true);
    // What one handed over opens is the Host's too.
    let (_ak, akid) = child(&w, "akid", CAT, &okid, "okid").await;
    assert_eq!(why(&one(&w, adopt_req(&akid, false, true, None)).await).1, "crew");
    // An old window (no key).
    let ps = json!({"key": null, "ps": {"state": "idle", "since": 1, "stopped": 1, "seq": 4}});
    let (task, _asked) = fake_holder(&w, ps, |_| Some("{\"error\":\"unsupported\",\"v\":2}\n".to_string()));
    // With no key its id is of its name.
    let v = one(&w, adopt_req("fake", false, true, None)).await;
    eprintln!("adopt: refused an old window: {v}");
    assert_eq!(why(&v).1, "old", "{v}");
    assert_eq!(v["msg"], "这个终端太老，重启后回不来");
    task.abort();
    // Ended: not found.
    assert_eq!(one(&w, json!({"op": "end", "term": other})).await["ok"], true);
    wait_gone(&w, &other).await;
    let v = one(&w, adopt_req(&other, false, true, None)).await;
    eprintln!("adopt: refused one that ended: {v}");
    assert_eq!(v["error"], "not found", "{v}");
    w.stop().await;
}

/// Spec §2.3 (M4): from a terminal of rApp's, a person's or the Host's, a card waits for a person; meanwhile it is not on the
/// list; a person's yes hands it over, a no does not; the Host answering the card is `only person`.
#[tokio::test]
async fn from_a_terminal_a_person_says_on_a_card() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (hwin, host) = host_on(&w).await;
    let (bwin, _boss) = window(&w, "boss", CAT).await;
    let (_m, mine) = window(&w, "mine", CAT).await;
    let from_boss = in_term(&bwin).await;
    let v = one(&w, adopt_req(&mine, false, false, Some(from_boss))).await;
    eprintln!("adopt: from the owner's own terminal: {v}");
    assert_eq!(v["error"], "waiting", "{v}");
    assert!(adopted_ids(&w).await.is_empty(), "not handed over while it waits");
    let row = row_of(&w, &mine).await;
    eprintln!("adopt: the card {}", row["card"]);
    assert_eq!((&row["card"]["allow"], &row["ps"]["ask"]["text"]), (&json!("允许交"), &json!("boss 想把「mine」交给 Host")), "{row}");
    assert_eq!((&row["card"]["head"], &row["card"]["allow_code"]), (&json!({"code": "gate_head_adopt", "args": {"name": "mine"}}), &json!("gate_allow_on")), "{row}");
    assert_eq!((&row["card"]["text_code"], &row["card"]["text_args"]), (&json!("gate_text_adopt"), &json!({"who": "boss", "name": "mine"})), "{row}");
    // The Host answering it: only a person.
    let seq = row["ps"]["seq"].as_u64().unwrap();
    let by_host = one(&w, say(Some(&host), &mine, "1", Some(seq))).await;
    eprintln!("adopt: the Host answers the card: {by_host}");
    assert_eq!(by_host["error"], "only person");
    // No.
    assert_eq!(w.ask(person(&mine, &row["ps"]["seq"], "Rapp-Deny", None)).await, [json!({"ok": true})]);
    let denied = one(&w, adopt_req(&mine, false, false, Some(from_boss))).await;
    eprintln!("adopt: after a no: {denied}");
    assert_eq!(denied["error"], "denied", "{denied}");
    assert!(adopted_ids(&w).await.is_empty());
    // Asked again: yes.
    assert_eq!(one(&w, adopt_req(&mine, false, false, Some(from_boss))).await["error"], "waiting");
    let row = row_of(&w, &mine).await;
    assert_eq!(w.ask(person(&mine, &row["ps"]["seq"], "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    assert_eq!(adopted_ids(&w).await, std::slice::from_ref(&mine), "handed over once allowed");
    let done = one(&w, adopt_req(&mine, false, false, Some(from_boss))).await;
    eprintln!("adopt: after a yes: {done}");
    assert_eq!(done["adopted"], true, "{done}");
    // The Host asks: the card says so.
    let (_t, theirs) = window(&w, "theirs", CAT).await;
    let from_host = in_term(&hwin).await;
    assert_eq!(one(&w, adopt_req(&theirs, false, false, Some(from_host))).await["error"], "waiting");
    let row = row_of(&w, &theirs).await;
    eprintln!("adopt: the Host's card {}", row["ps"]["ask"]["text"]);
    assert_eq!(row["ps"]["ask"]["text"], "Host 想要接管「theirs」", "{row}");
    assert_eq!((&row["card"]["text_code"], &row["card"]["text_args"]), (&json!("gate_text_adopt_host"), &json!({"name": "theirs"})), "{row}");
    assert!(!adopted_ids(&w).await.contains(&theirs));
    w.stop().await;
}

/// Spec §2.3: taken back at once by the Host and by a terminal that is not the Host's; one handed over, or the Host's crew,
/// may not take back (`crew`). Spec §2.1.4: the Host may not end, put away, keep or answer for one handed over (`not own`).
#[tokio::test]
async fn who_takes_back_and_what_the_host_may_not_do() {
    let w = Worker::start(None).await;
    let (hwin, host) = host_on(&w).await;
    let (kwin, _kid) = child(&w, "kid", CAT, &host, "host").await;
    let (mwin, mine) = window(&w, "mine", ASKS).await;
    let (_o, other) = window(&w, "other", CAT).await;
    one(&w, adopt_req(&mine, false, true, None)).await;
    one(&w, adopt_req(&other, false, true, None)).await;
    // From the one handed over itself, from the Host's crew: refused.
    let from_mine = in_term(&mwin).await;
    let v = one(&w, adopt_req(&mine, true, false, Some(from_mine))).await;
    eprintln!("adopt: the one handed over takes itself back: {v}");
    assert_eq!(v, json!({"error": "crew", "term": mine}));
    let from_kid = in_term(&kwin).await;
    let v = one(&w, adopt_req(&other, true, false, Some(from_kid))).await;
    eprintln!("adopt: the Host's crew takes one back: {v}");
    assert_eq!(v, json!({"error": "crew", "term": other}));
    // The Host may not do what only its opener may.
    let seq = wait_st(&w, &mine, "blocked").await;
    for (what, req) in [
        ("end", end_own(Some(&host), &mine)),
        ("park", park_cmd(Some(&host), &mine, true)),
        ("keep", keep_cmd(&host, &mine, false)),
        ("answer", say(Some(&host), &mine, "1", Some(seq))),
    ] {
        let v = one(&w, req).await;
        eprintln!("adopt: the Host {what}s one handed over: {v}");
        assert_eq!(v["error"], "not own", "{what}: {v}");
    }
    // The Host gives it back.
    let from_host = in_term(&hwin).await;
    let v = one(&w, adopt_req(&mine, true, false, Some(from_host))).await;
    eprintln!("adopt: the Host gives it back: {v}");
    assert_eq!(v["adopted"], false, "{v}");
    assert_eq!(adopted_ids(&w).await, std::slice::from_ref(&other));
    w.stop().await;
}

/// Spec §2.1.2, §2.1.1 (M3), slots-unlimited: no cap on how many are handed over (a 9th, a 10th…); one ended goes from the
/// list; one put away stays on it; two at once both go.
#[tokio::test]
async fn as_many_as_wanted_and_what_stays() {
    let w = Worker::start(None).await;
    let (_h, _host) = host_on(&w).await;
    let mut wins = Vec::new();
    let mut ids = Vec::new();
    for n in 0..11 {
        let (win, id) = window(&w, &format!("t{n}"), CAT).await;
        wins.push(win);
        ids.push(id);
    }
    for id in &ids[..8] {
        assert_eq!(one(&w, adopt_req(id, false, true, None)).await["adopted"], true);
    }
    let ninth = one(&w, adopt_req(&ids[8], false, true, None)).await;
    eprintln!("adopt: the ninth: {ninth}");
    assert_eq!(ninth["adopted"], true, "{ninth}");
    // Ended: off the list.
    assert_eq!(one(&w, json!({"op": "end", "term": ids[0]})).await["ok"], true);
    wait_gone(&w, &ids[0]).await;
    assert!(!adopted_ids(&w).await.contains(&ids[0]), "the one ended is gone from the list");
    // Put away: on the list, not counted.
    assert_eq!(one(&w, park(&ids[1], true)).await["ok"], true);
    wait_gone(&w, &ids[1]).await;
    let list = one(&w, json!({"op": "adopted"})).await;
    let parked = list["adopted"].as_array().unwrap().iter().find(|a| a["id"] == ids[1].as_str()).cloned().unwrap_or_default();
    eprintln!("adopt: put away, still on the list: {parked}");
    assert_eq!((&parked["alive"], &parked["parked"]), (&json!(false), &json!(true)), "{list}");
    // 8 alive and one put away: two more at once, both go.
    let a = held(&w, adopt_req(&ids[9], false, true, None));
    let b = held(&w, adopt_req(&ids[10], false, true, None));
    let (a, b) = (a.await.unwrap(), b.await.unwrap());
    eprintln!("adopt: two at once past 8: {a} {b}");
    assert_eq!((a["adopted"].clone(), b["adopted"].clone()), (json!(true), json!(true)), "{a} {b}");
    assert_eq!(adopted_ids(&w).await.len(), 10, "9 alive and the one put away; the one ended gone");
    w.stop().await;
}

/// Spec §2.6: one handed over that is marked 外部风险 is given back at once.
#[tokio::test]
async fn a_risk_mark_gives_it_back() {
    let w = Worker::start(None).await;
    let (_h, _host) = host_on(&w).await;
    let (_b, bot) = window(&w, "bot", CAT).await;
    one(&w, adopt_req(&bot, false, true, None)).await;
    assert_eq!(adopt_file(&w), std::slice::from_ref(&bot));
    one(&w, risk_req(&bot, false, false, None)).await;
    let row = told_row(&w, &bot).await;
    eprintln!("adopt: marked 外部风险: {row}");
    assert!(row.get("adopted").is_none() && row["risk"] == true, "{row}");
    assert!(adopt_file(&w).is_empty());
    w.stop().await;
}

/// Spec §2.1.1 (C1): a list that cannot be read is put aside as `adopt.json.bad`, said in the log and in `told`.
#[tokio::test]
async fn a_bad_list_is_put_aside() {
    let dir = short_dir();
    let term = dir.path().join("term");
    rapp_term::pty::local::ensure_dirs(&term).unwrap();
    std::fs::write(term.join("adopt.json"), "{not json").unwrap();
    let w = Worker::start_in(dir, None, None).await;
    let told = one(&w, json!({"op": "told"})).await;
    assert!(told["adopt_bad"].as_u64().is_some(), "{told}");
    assert_eq!(std::fs::read_to_string(w.pty_dir().join("adopt.json.bad")).unwrap(), "{not json");
    assert!(!w.pty_dir().join("adopt.json").exists());
    let (_, err, _) = w.stop().await;
    let line = err.lines().find(|l| l.contains("adopt_bad")).unwrap_or_default().to_string();
    eprintln!("adopt: the log says {line}");
    assert!(line.contains("adopt.json.bad"), "{err}");
}


// ---- 接管的终端重启后回来 (adopt-term spec §2.4, part 2) ----

/// An `open_cmd` of no terminal (a person's, as nobody opened it) of `name` in `cwd` running `argv`.
fn open_person(name: &str, cwd: &str, argv: &[&str]) -> Value {
    json!({"op": "open_cmd", "here": DEV, "name": name, "cwd": cwd, "argv": argv, "hold": 1})
}

/// The times `id` was opened again, as `restart.json` has them.
fn restarts(w: &Worker, id: &str) -> usize {
    let b = std::fs::read(w.pty_dir().join("restart.json")).unwrap_or_default();
    let v: Value = serde_json::from_slice(&b).unwrap_or_default();
    v[id]["at"].as_array().map_or(0, Vec::len)
}

/// Waits until the row of `id` in `told` has `restart_ran` `want`; that row.
async fn ran_is(w: &Worker, id: &str, want: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let row = told_of(w, id).await;
        if row["restart_ran"] == want {
            return row;
        }
        assert!(Instant::now() < end, "never {want}: {row}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Spec §2.4: a person's terminal handed to the Host, taken away while serve was not running, is opened again: same id,
/// name, directory, still handed over; one only a person opened, not handed over, stays away.
#[tokio::test]
async fn a_terminal_handed_over_comes_back_after_serve_starts_again() {
    let (w, logs) = restart_worker(&["llmd", "workd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, _host) = host_on(&w).await;
    let (_d, cwd) = real_dir();
    let llm = opened(&one(&w, open_person("llm", &cwd, &["llmd", "serve", "--port", "8101"])).await);
    let work = opened(&one(&w, open_person("work", &cwd, &["workd", "x"])).await);
    assert_eq!(one(&w, adopt_req(&llm, false, true, None)).await["adopted"], true);
    let (llm_log, work_log) = (logs.join("llmd.log"), logs.join("workd.log"));
    wait_log(&llm_log, |l| !l.is_empty()).await;
    wait_log(&work_log, |l| !l.is_empty()).await;
    wait_snap(&w, &llm, |s| s.cmd.as_deref() == Some("llmd serve --port 8101")).await;
    wait_snap(&w, &work, |s| s.cmd.is_some()).await;
    let script = logs.join("launch.sh");
    let pids = [pid_of(&w, &llm).await.unwrap(), pid_of(&w, &work).await.unwrap()];
    let (_, _, code, dir) = w.stop_keeping().await;
    assert_eq!(code, Some(0));
    std::fs::remove_file(&llm_log).unwrap();
    std::fs::remove_file(&work_log).unwrap();
    for p in pids {
        unsafe { libc::kill(p as i32, libc::SIGTERM) };
        gone_within(p, Duration::from_secs(5));
    }
    let w = Worker::start_with(dir, None, None, Some(&script)).await;
    let pid = back(&w, &llm, None, Duration::from_secs(20)).await;
    let lines = wait_log(&llm_log, |l| !l.is_empty()).await;
    eprintln!("adopt-restart: back as {llm} (holder {pid}), its command wrote {lines:?}");
    assert_eq!(lines[0], "serve --port 8101");
    let st = pty::wait_status(&w.pty_dir(), "llm").await;
    assert_eq!((st.key.as_deref(), st.name.as_str()), (Some(key_in(&llm)), "llm"), "the same id and name");
    wait_cwd(&w.pty_dir(), "llm").await;
    assert_eq!(pty::wait_status(&w.pty_dir(), "llm").await.cwd.as_deref(), Some(cwd.as_str()), "the same directory");
    let row = told_of(&w, &llm).await;
    eprintln!("adopt-restart: rapp term ls row {row}");
    assert_eq!((&row["adopted"], row["restarted"].as_u64().is_some_and(|t| t > 0), &row["by"]), (&json!(true), true, &Value::Null), "{row}");
    assert!(row.get("keep").is_none(), "handed over is not kept: {row}");
    stays_away(&w, &work, Duration::from_secs(6)).await;
    assert!(!work_log.exists(), "one not handed over ran again");
    stop_all(w).await;
}

/// Spec §2.4 (M2): a keep mark changed on another terminal does not take away the count of one handed over; the fourth time
/// within ten minutes it stops, and the list's own row (and `told`) says so, as handed over.
#[tokio::test]
async fn another_keep_mark_leaves_the_count_and_the_fourth_time_it_stops() {
    let (w, logs) = restart_worker(&["llmd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, _host) = host_on(&w).await;
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let llm = opened(&one(&w, open_person("llm", &cwd, &["llmd", "serve"])).await);
    one(&w, adopt_req(&llm, false, true, None)).await;
    let other = opened(&one(&w, open_keep(&boss, "other", &cwd, &[], true)).await);
    let log = logs.join("llmd.log");
    wait_log(&log, |l| !l.is_empty()).await;
    wait_snap(&w, &llm, |s| s.cmd.is_some()).await;
    for n in 1..=2 {
        let was = pid_of(&w, &llm).await;
        std::fs::remove_file(&log).unwrap();
        take_away(&w, &llm).await;
        back(&w, &llm, was, Duration::from_secs(20)).await;
        wait_log(&log, |l| !l.is_empty()).await;
        eprintln!("adopt-restart: taken away {n}, back");
    }
    assert_eq!(restarts(&w, &llm), 2);
    // Another terminal's keep mark, off and on again.
    assert_eq!(one(&w, keep_cmd(&boss, &other, true)).await["keep"], false);
    assert_eq!(one(&w, keep_cmd(&boss, &other, false)).await["keep"], true);
    eprintln!("adopt-restart: after another keep mark changed, opened again {} times", restarts(&w, &llm));
    assert_eq!(restarts(&w, &llm), 2, "the count stays");
    let was = pid_of(&w, &llm).await;
    std::fs::remove_file(&log).unwrap();
    take_away(&w, &llm).await;
    back(&w, &llm, was, Duration::from_secs(20)).await;
    wait_log(&log, |l| !l.is_empty()).await;
    std::fs::remove_file(&log).unwrap();
    take_away(&w, &llm).await;
    stays_away(&w, &llm, Duration::from_secs(8)).await;
    assert!(!log.exists(), "it ran again");
    let list = one(&w, json!({"op": "list"})).await;
    let stopped = list["hosts"][0]["stopped"].clone();
    eprintln!("adopt-restart: taken away 4, not back; the list's stopped: {stopped}");
    assert_eq!((&stopped[0]["id"], &stopped[0]["n"], &stopped[0]["adopted"]), (&json!(llm), &json!(3), &json!(true)), "{list}");
    let told = one(&w, json!({"op": "told"})).await;
    assert_eq!(told["stopped"][0]["id"], llm, "{told}");
    // Still handed over: a person may restore it.
    assert!(adopted_ids(&w).await.contains(&llm));
    stop_all(w).await;
}

/// Spec §2.4: ended by a person, given back: they stay away, and off the list; one put away stays away, is still handed over,
/// and taken up again it is so still.
#[tokio::test]
async fn what_was_ended_or_given_back_stays_away_and_one_put_away_stays_handed_over() {
    let names = ["endd", "parkd", "offd"];
    let (w, logs) = restart_worker(&names, None).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, _host) = host_on(&w).await;
    let (_d, cwd) = real_dir();
    let mut ids = Vec::new();
    for n in names {
        let id = opened(&one(&w, open_person(n, &cwd, &[n, "run"])).await);
        one(&w, adopt_req(&id, false, true, None)).await;
        wait_log(&logs.join(format!("{n}.log")), |l| !l.is_empty()).await;
        wait_snap(&w, &id, |s| s.cmd.is_some()).await;
        ids.push(id);
    }
    let [ended, parked, off] = <[String; 3]>::try_from(ids.clone()).unwrap();
    for n in names {
        std::fs::remove_file(logs.join(format!("{n}.log"))).unwrap();
    }
    assert_eq!(one(&w, json!({"op": "end", "term": ended})).await, json!({"ok": true}));
    assert_eq!(one(&w, park(&parked, true)).await["ok"], true);
    assert_eq!(one(&w, adopt_req(&off, true, true, None)).await["adopted"], false);
    take_away(&w, &off).await;
    for (id, how) in [(&ended, "ended"), (&parked, "parked"), (&off, "signal")] {
        assert_eq!(wait_snap(&w, id, |s| s.end.is_some()).await.end.unwrap().how, how, "{id}");
    }
    stays_away(&w, &off, Duration::from_secs(4)).await;
    for id in &ids {
        stays_away(&w, id, Duration::from_millis(400)).await;
    }
    for n in names {
        assert!(!logs.join(format!("{n}.log")).exists(), "{n} ran again");
    }
    let listed = adopted_ids(&w).await;
    eprintln!("adopt-restart: none came back; on the list now: {listed:?}");
    assert_eq!(listed, std::slice::from_ref(&parked), "the one ended and the one given back are off it");
    // Taken up again: still handed over.
    assert_eq!(one(&w, resume(&parked)).await["ok"], true);
    back(&w, &parked, None, Duration::from_secs(10)).await;
    assert_eq!(told_of(&w, &parked).await["adopted"], true);
    stop_all(w).await;
}

/// Spec §2.4 (S1): with the Host at work, what `trust.json` lets the Host do runs again at once (`via: restart`, the Host's);
/// with no Host, it waits a while for one: marked meanwhile, as the Host's; not, a card for a person and nothing runs.
#[tokio::test]
async fn opened_again_as_the_hosts_only_while_the_host_is_at_work() {
    let root = gate_root(&["read-only"]);
    let (w, _) = restart_worker_env(&[], Some(root.path()), &[("RAPP_TERM_HOST_WAIT_MS", "4000")]).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, host) = host_on(&w).await;
    let (_d, cwd) = real_dir();
    std::fs::write(Path::new(&cwd).join("f"), "hello\n").unwrap();
    // A person's: what it runs a person allows at the open.
    let v = one(&w, open_person("tail", &cwd, &["tail", "-f", "f"])).await;
    assert_eq!(v["error"], "waiting", "{v}");
    let id = v["term"].as_str().unwrap().to_string();
    let seq = row_of(&w, &id).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    wait_snap(&w, &id, |s| s.cmd.as_deref() == Some("tail -f f")).await;
    one(&w, adopt_req(&id, false, true, None)).await;
    // What was let through on opening again (a person's no is a line too).
    let restarts_of = |root: &Path| audit_lines(root).into_iter().filter(|l| l["via"] == "restart" && l["decision"] == "open").collect::<Vec<_>>();

    // 1. The Host at work: let through as the Host's.
    let was = pid_of(&w, &id).await;
    take_away(&w, &id).await;
    back(&w, &id, was, Duration::from_secs(20)).await;
    let row = ran_is(&w, &id, "convo").await;
    let l = restarts_of(root.path());
    eprintln!("adopt-restart: Host at work: {} row restart_ran={}", l.last().unwrap(), row["restart_ran"]);
    assert_eq!((&l[0]["decision"], &l[0]["text"], &l[0]["host"]), (&json!("open"), &json!("tail -f f"), &json!(true)), "{l:?}");
    wait_screen(&w, &id, "hello").await;

    // 2. No Host, none comes: a card, nothing runs.
    assert_eq!(one(&w, json!({"op": "mark_host"})).await, json!({"ok": true}));
    let was = pid_of(&w, &id).await;
    take_away(&w, &id).await;
    back(&w, &id, was, Duration::from_secs(20)).await;
    let waiting = ran_is(&w, &id, "host").await;
    eprintln!("adopt-restart: no Host: waits for one: restart_ran={}", waiting["restart_ran"]);
    let row = ran_is(&w, &id, "waiting").await;
    eprintln!("adopt-restart: no Host came: card {} restart_ran={}", row["card"], row["restart_ran"]);
    assert!(row["card"].is_object(), "{row}");
    assert_eq!(restarts_of(root.path()).len(), 1, "nothing more let through");
    let seq = row["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Deny", None)).await, [json!({"ok": true})]);

    // 3. No Host at first, marked within the wait: as the Host's.
    let was = pid_of(&w, &id).await;
    take_away(&w, &id).await;
    back(&w, &id, was, Duration::from_secs(20)).await;
    ran_is(&w, &id, "host").await;
    assert_eq!(one(&w, json!({"op": "mark_host", "term": host})).await, json!({"ok": true}));
    ran_is(&w, &id, "convo").await;
    let l = restarts_of(root.path());
    eprintln!("adopt-restart: Host marked within the wait: {}", l.last().unwrap());
    assert_eq!((l.len(), &l[1]["host"]), (2, &json!(true)), "{l:?}");
    stop_all(w).await;
}

/// Spec §2.4: what ran is not known for sure (here, nothing but its shell): only the shell, and the row says so.
#[tokio::test]
async fn not_known_for_sure_only_the_shell() {
    let (w, _) = restart_worker(&[], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_h, _host) = host_on(&w).await;
    let (_d, cwd) = real_dir();
    let id = opened(&one(&w, open_person("sh", &cwd, &[])).await);
    one(&w, adopt_req(&id, false, true, None)).await;
    wait_snap(&w, &id, |s| s.cwd.is_some()).await;
    let was = pid_of(&w, &id).await;
    take_away(&w, &id).await;
    back(&w, &id, was, Duration::from_secs(20)).await;
    let row = ran_is(&w, &id, "shell").await;
    eprintln!("adopt-restart: only the shell: {row}");
    stop_all(w).await;
}

// ---- 开机接回 (boot-resume spec) ----

/// The list of this start of the machine, once it is done (spec §7.1).
async fn boot_done(w: &Worker) -> Value {
    let end = Instant::now() + Duration::from_secs(40);
    loop {
        let v = one(w, json!({"op": "boot"})).await;
        if v["done"] == true {
            return v;
        }
        assert!(Instant::now() < end, "the list is never done: {v}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The ids on a `boot` answer, in order.
fn boot_ids(v: &Value) -> Vec<String> {
    let mut ids: Vec<String> = v["rows"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect();
    ids.sort();
    ids
}

/// The row of `id` on a `boot` answer.
fn boot_row<'a>(v: &'a Value, id: &str) -> &'a Value {
    v["rows"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("{id} not on {v}"))
}

/// The machine goes down and starts again: serve stops, every terminal of `ids` is taken away, and so are the `windows` this
/// test runs itself (its children: dropped, so that they are waited for, not left as zombies that look alive); and serve starts
/// again as after a start of the machine just now (`RAPP_TERM_BOOT_AT`), gated with `root` when there is one.
async fn reboot(w: Worker, logs: &Path, ids: &[&str], windows: Vec<Window>, root: Option<&Path>) -> Worker {
    let mut pids = Vec::new();
    for id in ids {
        pids.push(pid_of(&w, id).await.unwrap_or_else(|| panic!("{id} is not alive")));
    }
    let (_, _, code, dir) = w.stop_keeping().await;
    assert_eq!(code, Some(0));
    for p in pids {
        unsafe { libc::kill(p as i32, libc::SIGTERM) };
        gone_within(p, Duration::from_secs(5));
    }
    // `Window`'s drop: SIGTERM, then waited for.
    drop(windows);
    let boot = (now_secs() + 1).to_string();
    Worker::start_env(dir, None, None, Some(&logs.join("launch.sh")), root, &[("RAPP_TERM_BOOT_AT", boot.as_str())]).await
}

/// Spec §3, §7: after the machine starts again, the Host's crew and the owner's terminal that ran something come back with the
/// same ids, their commands running again; the owner's empty shell and the Host's own terminal do not. The list says so, and
/// the Host's new number; opened once, one taken away again stays away.
#[tokio::test]
async fn after_a_boot_crew_and_a_busy_owner_terminal_come_back() {
    let (w, logs) = restart_worker(&["workd", "llmd"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (h, host) = host_on(&w).await;
    let (_d, cwd) = real_dir();
    let kid = opened(&one(&w, open_keep(&host, "kid", &cwd, &["workd", "x"], false)).await);
    let llm = opened(&one(&w, open_person("llm", &cwd, &["llmd", "serve"])).await);
    let sh = opened(&one(&w, open_person("sh", &cwd, &[])).await);
    let (work_log, llm_log) = (logs.join("workd.log"), logs.join("llmd.log"));
    wait_log(&work_log, |l| !l.is_empty()).await;
    wait_log(&llm_log, |l| !l.is_empty()).await;
    wait_snap(&w, &kid, |s| s.cmd.as_deref() == Some("workd x")).await;
    wait_snap(&w, &llm, |s| s.cmd.as_deref() == Some("llmd serve")).await;
    wait_snap(&w, &sh, |s| s.cwd.is_some()).await;
    std::fs::remove_file(&work_log).unwrap();
    std::fs::remove_file(&llm_log).unwrap();
    let w = reboot(w, &logs, &[&kid, &llm, &sh], vec![h], None).await;
    back(&w, &kid, None, Duration::from_secs(20)).await;
    back(&w, &llm, None, Duration::from_secs(20)).await;
    assert_eq!(wait_log(&work_log, |l| !l.is_empty()).await[0], "x");
    assert_eq!(wait_log(&llm_log, |l| !l.is_empty()).await[0], "serve");
    stays_away(&w, &sh, Duration::from_secs(4)).await;
    stays_away(&w, &host, Duration::from_millis(400)).await;
    let v = boot_done(&w).await;
    eprintln!("boot-resume: the list {v}");
    assert_eq!(boot_ids(&v), { let mut i = vec![kid.clone(), llm.clone()]; i.sort(); i });
    assert_eq!((&boot_row(&v, &kid)["kind"], &boot_row(&v, &llm)["kind"]), (&json!("crew"), &json!("owner")));
    for id in [&kid, &llm] {
        assert_eq!((&boot_row(&v, id)["state"], &boot_row(&v, id)["ran"]), (&json!("open"), &json!("convo")), "{v}");
    }
    assert_eq!((&v["host"]["old"], &v["told"]), (&json!(host), &json!(false)));
    // The Host component opens the Host's terminal again: its new number.
    let (_h2, host2) = host_on(&w).await;
    let v = one(&w, json!({"op": "boot"})).await;
    assert_eq!((&v["host"]["old"], &v["host"]["new"]), (&json!(host), &json!(host2)));
    assert_eq!(one(&w, json!({"op": "boot_told", "boot": v["boot"]})).await, json!({"ok": true}));
    assert_eq!(one(&w, json!({"op": "boot"})).await["told"], true);
    // Not kept: once only.
    std::fs::remove_file(&llm_log).unwrap();
    take_away(&w, &llm).await;
    stays_away(&w, &llm, Duration::from_secs(6)).await;
    assert!(!llm_log.exists(), "it ran again");
    stop_all(w).await;
}

/// Spec §3.2: what a person ended or put away before the machine went down stays away; the list is empty.
#[tokio::test]
async fn what_was_ended_before_the_boot_stays_away() {
    let (w, logs) = restart_worker(&["endd", "parkd", "liv"], None).await;
    if !hooked(&w).await {
        return;
    }
    let (_d, cwd) = real_dir();
    let mut ids = Vec::new();
    for n in ["endd", "parkd", "liv"] {
        let id = opened(&one(&w, open_person(n, &cwd, &[n, "run"])).await);
        wait_log(&logs.join(format!("{n}.log")), |l| !l.is_empty()).await;
        wait_snap(&w, &id, |s| s.cmd.is_some()).await;
        ids.push(id);
    }
    assert_eq!(one(&w, json!({"op": "end", "term": ids[0]})).await, json!({"ok": true}));
    assert_eq!(one(&w, park(&ids[1], true)).await["ok"], true);
    for id in &ids[..2] {
        wait_snap(&w, id, |s| s.end.is_some()).await;
    }
    let w = reboot(w, &logs, &[&ids[2]], Vec::new(), None).await;
    back(&w, &ids[2], None, Duration::from_secs(20)).await;
    let v = boot_done(&w).await;
    assert_eq!(boot_ids(&v), [ids[2].clone()], "{v}");
    for id in &ids[..2] {
        stays_away(&w, id, Duration::from_secs(2)).await;
    }
    stop_all(w).await;
}

/// Spec §6: what the owner had to allow at the open waits for the owner again after the machine starts: a card, nothing runs.
#[tokio::test]
async fn a_command_that_needs_a_person_waits_after_the_boot() {
    let root = gate_root(&["read-only"]);
    let (w, logs) = restart_worker(&[], Some(root.path())).await;
    if !hooked(&w).await {
        return;
    }
    let (_d, cwd) = real_dir();
    std::fs::write(Path::new(&cwd).join("f"), "hello\n").unwrap();
    let v = one(&w, open_person("tail", &cwd, &["tail", "-f", "f"])).await;
    assert_eq!(v["error"], "waiting", "{v}");
    let id = v["term"].as_str().unwrap().to_string();
    let seq = row_of(&w, &id).await["ps"]["seq"].clone();
    assert_eq!(w.ask(person(&id, &seq, "Rapp-Allow-Once", None)).await, [json!({"ok": true})]);
    wait_snap(&w, &id, |s| s.cmd.as_deref() == Some("tail -f f")).await;
    let w = reboot(w, &logs, &[&id], Vec::new(), Some(root.path())).await;
    back(&w, &id, None, Duration::from_secs(20)).await;
    let row = ran_is(&w, &id, "waiting").await;
    assert!(row["card"].is_object(), "{row}");
    let v = boot_done(&w).await;
    assert_eq!((&boot_row(&v, &id)["kind"], &boot_row(&v, &id)["ran"]), (&json!("owner"), &json!("waiting")), "{v}");
    let screen = one(&w, json!({"op": "read", "term": id, "lines": 0})).await;
    assert!(!screen["text"].as_str().unwrap_or_default().contains("hello"), "it ran: {screen}");
    stop_all(w).await;
}

/// Spec §5: agy, whose conversation is not known: alone in its directory, `agy --continue`; two in one directory, only the shell.
#[tokio::test]
async fn agy_two_in_one_directory_only_the_shell() {
    let (w, logs) = restart_worker(&["agy"], None).await;
    if !hooked(&w).await {
        return;
    }
    let ((_a, a_dir), (_b, b_dir)) = (real_dir(), real_dir());
    let agy_log = logs.join("agy.log");
    let mut ids = Vec::new();
    for (n, cwd) in [("a1", &a_dir), ("a2", &a_dir), ("b1", &b_dir)] {
        let id = opened(&one(&w, open_person(n, cwd, &["agy"])).await);
        wait_snap(&w, &id, |s| s.prog.as_deref() == Some("agy")).await;
        ids.push(id);
    }
    // Each one writes its arguments over the last one's.
    wait_log(&agy_log, |l| !l.is_empty()).await;
    std::fs::remove_file(&agy_log).unwrap();
    let w = reboot(w, &logs, &ids.iter().map(String::as_str).collect::<Vec<_>>(), Vec::new(), None).await;
    for id in &ids {
        back(&w, id, None, Duration::from_secs(30)).await;
    }
    let v = boot_done(&w).await;
    eprintln!("boot-resume: agy {v}");
    for id in &ids[..2] {
        assert_eq!((&boot_row(&v, id)["ran"], &boot_row(&v, id)["why"]), (&json!("shell"), &json!("many")), "{v}");
    }
    assert_eq!((&boot_row(&v, &ids[2])["ran"], &boot_row(&v, &ids[2])["how"]), (&json!("convo"), &json!("latest")), "{v}");
    let lines = wait_log(&agy_log, |l| !l.is_empty()).await;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].split_whitespace().any(|w| w == "--continue"), "{lines:?}");
    stop_all(w).await;
}

/// Spec §4, §5: a gemini rApp opened has an id of ours (`--session-id`) and is taken up by it after the machine starts again,
/// whoever else is in its directory. One opened without an id is told as agy is: alone in its directory, `gemini --resume
/// latest`; with others of it there, only the shell.
#[tokio::test]
async fn gemini_by_its_id_or_alone_by_the_last_one_after_a_boot() {
    let (w, logs) = restart_worker(&["gemini"], None).await;
    if !hooked(&w).await {
        return;
    }
    let ((_a, a_dir), (_b, b_dir)) = (real_dir(), real_dir());
    let gemini_log = logs.join("gemini.log");
    let pinned = opened(&one(&w, open_person("g0", &a_dir, &["gemini"])).await);
    let first = wait_log(&gemini_log, |l| !l.is_empty()).await.remove(0);
    let id = first.strip_prefix("--session-id ").unwrap_or_else(|| panic!("{first}")).to_string();
    assert!(uuid4(&id), "{id}");
    let s = wait_snap(&w, &pinned, |s| s.convo.is_some()).await;
    assert_eq!(s.convo.map(|c| (c.prog, c.how, c.value)), Some(("gemini".into(), "id".into(), id.clone())));
    let mut ids = vec![pinned.clone()];
    for (n, cwd) in [("g1", &a_dir), ("g2", &a_dir), ("g3", &b_dir)] {
        let mut req = open_person(n, cwd, &["gemini"]);
        req["no_pin"] = json!(true);
        let t = opened(&one(&w, req).await);
        wait_snap(&w, &t, |s| s.prog.as_deref() == Some("gemini")).await;
        ids.push(t);
    }
    let w = reboot(w, &logs, &ids.iter().map(String::as_str).collect::<Vec<_>>(), Vec::new(), None).await;
    for t in &ids {
        back(&w, t, None, Duration::from_secs(30)).await;
    }
    let v = boot_done(&w).await;
    eprintln!("boot-resume: gemini {v}");
    assert_eq!((&boot_row(&v, &pinned)["ran"], &boot_row(&v, &pinned)["how"]), (&json!("convo"), &json!("id")), "{v}");
    wait_screen(&w, &pinned, &format!("gemini --resume {id}")).await;
    for t in &ids[1..3] {
        assert_eq!((&boot_row(&v, t)["ran"], &boot_row(&v, t)["why"]), (&json!("shell"), &json!("many")), "{v}");
    }
    assert_eq!((&boot_row(&v, &ids[3])["ran"], &boot_row(&v, &ids[3])["how"]), (&json!("convo"), &json!("latest")), "{v}");
    wait_screen(&w, &ids[3], "gemini --resume latest").await;
    stop_all(w).await;
}

/// Spec §4.1: a codex the owner started, that rested after its first turn, is given the tag `rapp-<key>` by itself; after the
/// machine starts again it is taken up by that tag.
#[tokio::test]
async fn a_codex_is_tagged_after_its_first_turn_and_taken_up_by_it_after_a_boot() {
    let (w, _, codex) = parking_worker().await;
    if !hooked(&w).await {
        return;
    }
    let (_d, cwd) = real_dir();
    let id = opened(&one(&w, open_person("cx", &cwd, &["codex"])).await);
    let key = key_in(&id).to_string();
    wait_log(&codex, |l| !l.is_empty()).await;
    wait_st(&w, &id, "idle").await;
    assert_eq!(one(&w, json!({"op": "reply", "term": id, "text": "hi", "enter": true})).await, json!({"ok": true}));
    let tag = format!("/rename rapp-{key}");
    let lines = wait_log(&codex, |l| l.contains(&tag)).await;
    eprintln!("boot-resume: codex was sent {lines:?}");
    assert_eq!(lines.iter().filter(|l| **l == tag).count(), 1, "once");
    let s = wait_snap(&w, &id, |s| s.convo.is_some()).await;
    assert_eq!(s.convo.map(|c| (c.how, c.value)), Some(("tag".into(), format!("rapp-{key}"))));
    let logs = codex.parent().unwrap().to_path_buf();
    // What it writes when it starts again, not what it wrote before.
    std::fs::remove_file(&codex).unwrap();
    let w = reboot(w, &logs, &[&id], Vec::new(), None).await;
    back(&w, &id, None, Duration::from_secs(20)).await;
    let again = wait_log(&codex, |l| !l.is_empty()).await;
    assert_eq!(again[0], format!("resume rapp-{key}"), "{again:?}");
    let v = boot_done(&w).await;
    assert_eq!((&boot_row(&v, &id)["how"], &boot_row(&v, &id)["ran"]), (&json!("tag"), &json!("convo")), "{v}");
    end_all(&w.pty_dir()).await;
    w.stop().await;
}

// ---- 审批分档 (approve-tier spec §3.6–§3.9) ----

/// A program in `cwd` that asks Claude Code's `msgs` one after another, each once a key came (`stty -icanon`: one key is
/// enough), saying `got-<n>` as each is answered; then takes keys as `cat` does.
fn asks_in_turn(msgs: &[&str]) -> Vec<String> {
    use base64::Engine as _;
    let mut s = String::from("stty -icanon; ");
    for (i, m) in msgs.iter().enumerate() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(m);
        s.push_str(&format!("printf '\\033]7501;state=blocked:kind=permission:app=claude-code:msg={b64}\\007'; head -c 1 >/dev/null; printf 'got-{}'; printf '\\033]7501;state=working:app=claude-code\\007'; ", i + 1));
    }
    s.push_str("exec cat");
    vec!["/bin/sh".into(), "-c".into(), s]
}

/// A project: a directory with `.git` in it.
fn project() -> (tempfile::TempDir, String) {
    let (d, p) = real_dir();
    std::fs::create_dir_all(Path::new(&p).join(".git")).unwrap();
    (d, p)
}

/// A window called `name` in `cwd` running `argv`, once it reported its directory and blocked; its id and question's seq.
async fn tier_window(w: &Worker, name: &str, cwd: &str, argv: &[String]) -> (Window, String, u64) {
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let win = Window::start(&w.pty_dir(), &[&["--name", name, "--cwd", cwd, "--"], argv.as_slice()].concat());
    let id = id_of(&w.pty_dir(), name).await;
    wait_cwd(&w.pty_dir(), name).await;
    let seq = row_seq(w, &id).await;
    (win, id, seq)
}

/// The `ps.seq` of `id`'s row once it is blocked.
async fn row_seq(w: &Worker, id: &str) -> u64 {
    wait_st(w, id, "blocked").await;
    row_of(w, id).await["ps"]["seq"].as_u64().unwrap()
}

fn approve_rules(root: &Path) -> Vec<Value> {
    let f = root.join("local/approve.json");
    std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v["rules"].as_array().cloned()).unwrap_or_default()
}

/// Waits until `f` holds of the rules, or 10 s.
async fn wait_rules(root: &Path, f: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let r = approve_rules(root);
        if f(&r) {
            return r;
        }
        assert!(Instant::now() < end, "never: {r:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_person_lets_a_kind_through_for_the_session_and_it_is_answered_after() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_p, dir) = project();
    let name = Path::new(&dir).file_name().unwrap().to_string_lossy().into_owned();
    let argv = asks_in_turn(&["approve Bash: cargo test -p a", "approve Bash: cargo test -p b", "approve Bash: cargo build"]);
    let (win, id, seq) = tier_window(&w, "mine", &dir, &argv).await;
    // The row says it may be let through beyond once, and in which project.
    assert_eq!(row_of(&w, &id).await["tier"], json!({"project": name}));
    // A question of another seq: changed, and nothing sent.
    assert_eq!(one(&w, person(&id, &json!(seq + 7), "Rapp-Allow-Session", None)).await, json!({"error": "changed"}));
    assert_eq!(one(&w, person(&id, &json!(seq), "Rapp-Allow-Session", None)).await, json!({"ok": true}));
    win.wait_output("got-1");
    let rules = approve_rules(root.path());
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!((&rules[0]["scope"], &rules[0]["kind"], &rules[0]["term"], &rules[0]["app"]), (&json!("session"), &json!("cargo test"), &json!(id), &json!("claude-code")));
    // The next of the same kind: answered by the rule, without anybody.
    win.wait_output("got-2");
    // Another kind: asked.
    let seq3 = row_seq(&w, &id).await;
    assert_eq!(row_of(&w, &id).await["ps"]["msg"], "approve Bash: cargo build");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(row_seq(&w, &id).await, seq3, "still asking");
    let lines = audit_lines(root.path());
    let decided: Vec<(String, String)> = lines.iter().map(|l| (l["who"].as_str().unwrap().into(), l["decision"].as_str().unwrap().into())).collect();
    assert_eq!(decided, [("person".to_string(), "allowed_session".to_string()), ("rule".into(), "allowed_by_rule".into())], "{lines:?}");
    assert_eq!((&lines[1]["kind"], &lines[1]["by"], &lines[1]["target"]["id"]), (&json!(["cargo test"]), &json!([rules[0]["id"]]), &json!(id)));
    // Once the terminal is gone, so is its session's rule.
    assert_eq!(one(&w, json!({"op": "end", "term": id})).await, json!({"ok": true}));
    wait_rules(root.path(), |r| r.is_empty()).await;
    w.stop().await;
}

#[tokio::test]
async fn a_project_rule_answers_another_terminal_of_the_project_only() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_p, dir) = project();
    let (_o, other) = project();
    std::fs::create_dir_all(Path::new(&dir).join("src")).unwrap();
    let argv = asks_in_turn(&[format!("approve Edit: {dir}/src/a.rs").as_str()]);
    let (win, id, seq) = tier_window(&w, "a", &dir, &argv).await;
    assert_eq!(one(&w, person(&id, &json!(seq), "Rapp-Allow-Project", None)).await, json!({"ok": true}));
    win.wait_output("got-1");
    let rules = approve_rules(root.path());
    assert_eq!((&rules[0]["scope"], &rules[0]["kind"], &rules[0]["project"]), (&json!("project"), &json!("write-in-dir"), &json!(dir)), "{rules:?}");
    // Another terminal, of the same project, in a directory under it: answered.
    let sub = format!("{dir}/src");
    let argv = asks_in_turn(&[format!("approve Edit: {sub}/b.rs").as_str()]);
    let win2 = Window::start(&w.pty_dir(), &[&["--name", "b", "--cwd", sub.as_str(), "--"], argv.iter().map(String::as_str).collect::<Vec<_>>().as_slice()].concat());
    win2.wait_output("got-1");
    // Of another project: asked.
    let argv = asks_in_turn(&[format!("approve Edit: {other}/c.rs").as_str()]);
    let (_win3, id3, seq3) = tier_window(&w, "c", &other, &argv).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(row_seq(&w, &id3).await, seq3, "still asking");
    let by_rule = audit_lines(root.path()).into_iter().filter(|l| l["decision"] == "allowed_by_rule").count();
    assert_eq!(by_rule, 1);
    w.stop().await;
}

/// Spec §3.2: what cannot be undone, what is always asked and what is not seen through take no tier, whatever is asked.
#[tokio::test]
async fn the_floor_takes_no_tier() {
    let root = gate_root(&[]);
    let w = Worker::start_gated(root.path()).await;
    let (_p, dir) = project();
    for (i, msg) in ["approve Bash: git push origin main", "approve Bash: rm -rf /", "approve Bash: echo $(date)", "approve Bash: rm ./x"].iter().enumerate() {
        let (_win, id, seq) = tier_window(&w, &format!("f{i}"), &dir, &asks_in_turn(&[msg])).await;
        assert!(row_of(&w, &id).await.get("tier").is_none(), "{msg}");
        for key in ["Rapp-Allow-Session", "Rapp-Allow-Project"] {
            assert_eq!(one(&w, person(&id, &json!(seq), key, None)).await, json!({"error": "always ask"}), "{msg}");
        }
        assert_eq!(row_seq(&w, &id).await, seq, "nothing sent: {msg}");
    }
    assert!(approve_rules(root.path()).is_empty());
    // A rule in the file that would cover it lets nothing of the floor through either.
    let argv = asks_in_turn(&["approve Bash: git push origin main"]);
    let (_win, id, seq) = tier_window(&w, "push", &dir, &argv).await;
    let rule = json!({"id": "p:x", "scope": "project", "kind": "git push", "project": dir, "since": 1, "device": "d"});
    std::fs::write(root.path().join("local/approve.json"), json!({"version": 1, "rules": [rule]}).to_string()).unwrap();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(row_seq(&w, &id).await, seq, "still asking");
    // A command a terminal runs that sends the keys: not a person's, and nothing comes of it.
    let (_c, cat) = window(&w, "cat", CAT).await;
    let argv = asks_in_turn(&["approve Bash: cargo test"]);
    let (_win, id, seq) = tier_window(&w, "t", &dir, &argv).await;
    let mut send = say(Some(&cat), &id, "", Some(seq));
    send["enter"] = json!(false);
    send["keys"] = json!(["Rapp-Allow-Project"]);
    assert!(one(&w, send).await.get("ok").is_none());
    assert_eq!(approve_rules(root.path()).len(), 1, "only the rule written by hand");
    w.stop().await;
}


// ---- fb-ports（东家 12-31 问题 2「抢端口」）：常驻终端重开时，上一个跑的服务还占着端口 ----

/// A stand-in server `portd <port> <slow>` in `bin`: it listens on 127.0.0.1:<port> (with SO_REUSEADDR, as node does) and
/// writes `bound` to `log`, or `in use` and exits 1 when it cannot; on a hangup or SIGTERM it writes `hup` and takes
/// `<slow>` seconds to stop, as a server that closes its connections first. It never writes to the terminal.
fn port_server(bin: &Path, log: &Path) {
    let py = format!(
        "#!/usr/bin/env python3\n\
         import signal, socket, sys, time\n\
         log = open({log:?}, 'a', buffering=1)\n\
         port, slow = int(sys.argv[1]), float(sys.argv[2])\n\
         s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)\n\
         try:\n\
         \x20   s.bind(('127.0.0.1', port)); s.listen(8)\n\
         except OSError:\n\
         \x20   log.write('in use\\n'); sys.exit(1)\n\
         log.write('bound\\n')\n\
         going = []\n\
         def stop(*_):\n\
         \x20   if going: return\n\
         \x20   going.append(1); log.write('hup\\n'); time.sleep(slow); sys.exit(0)\n\
         signal.signal(signal.SIGHUP, stop); signal.signal(signal.SIGTERM, stop)\n\
         while True: time.sleep(1)\n",
        log = log.display().to_string()
    );
    let path = bin.join("portd");
    std::fs::write(&path, py).unwrap();
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
}

/// A TCP port nothing listens on now.
fn spare_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// fb-ports: a kept terminal taken away (a shutdown's SIGTERM to its holder) comes back and runs its command again (kept-
/// restart spec §2). A server it ran that takes a few seconds to stop on the hangup must be gone by then, or the command
/// run again finds its port taken (「端口已被占用」), and the kept server is down although its terminal came back.
#[tokio::test]
async fn a_kept_server_slow_to_stop_has_its_port_back_when_it_comes_again() {
    let (w, logs) = restart_worker(&[], None).await;
    if !hooked(&w).await {
        return;
    }
    let log = logs.join("portd.log");
    port_server(&logs.join("bin"), &log);
    let port = spare_port().to_string();
    let (_boss, boss) = window(&w, "boss", CAT).await;
    let (_d, cwd) = real_dir();
    let kept = opened(&one(&w, open_keep(&boss, "srv", &cwd, &["portd", &port, "6"], true)).await);
    wait_log(&log, |l| l.iter().any(|x| x == "bound")).await;
    wait_snap(&w, &kept, |s| s.cmd.as_deref().is_some_and(|c| c.starts_with("portd"))).await;
    let first = pid_of(&w, &kept).await;
    // The holder waits for the server in front to stop (up to 8 s, fb-ports): this one takes 6.
    let taken = Instant::now();
    take_away_within(&w, &kept, Duration::from_secs(15)).await;
    let took = taken.elapsed();
    assert!(took >= Duration::from_secs(5), "the holder did not wait for the server in front: gone after {took:?}");
    let pid = back(&w, &kept, first, Duration::from_secs(30)).await;
    // The command runs again: it binds, or it finds the port taken.
    let end = Instant::now() + Duration::from_secs(25);
    let lines = loop {
        let l = log_lines(&log);
        if l.iter().filter(|x| *x == "bound").count() >= 2 || l.iter().any(|x| x == "in use") {
            break l;
        }
        assert!(Instant::now() < end, "the command did not run again: {l:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    eprintln!("fb-ports: {kept} back (holder {pid}) after {took:?}, the server wrote {lines:?}");
    assert!(!lines.iter().any(|x| x == "in use"), "the command run again found its port taken by the one before: {lines:?}");
    stop_all(w).await;
}
