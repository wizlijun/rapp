//! `rapp app ls|send|wait|read` at the service (plan 2026-12-13-rapp-app-commands-b-commands, Task 4). On the Mac the app is on
//! each is a run or two of `rapp-host app` ([`local`]): `ls` first tells which app a name means. Another device is asked through
//! `Op::AppCmd` ([`ask`]), and its service does it as if it was typed there ([`serve`]).
//!
//! The Mac keeps the send nobody has read yet, by app, in `local/app-pending.json`: `wait` and `read` go by it, and another send to
//! that app is refused until it is read, or 30 minutes have gone by. The reply read is kept 10 minutes more, for a read whose
//! answer was lost on the way: asked again, it is given again. A send and a read leave one line on each device in
//! `local/app-log/<date>.jsonl`, with the whole text sent and the whole reply; no log, the access record included, has a word of
//! either.

use crate::peer::log_request;
use crate::pipe::PipeErr;
use crate::state::{Peer, State};
use crate::term::finish;
use crate::term_cmd::{append, target, term_id};
use crate::workers::{run_app, NotStarted};
use rapp_conn::dial::reply_wait;
use rapp_conn::Pipe;
use rapp_net::line::{err, MAX_LINE};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::time::{timeout, timeout_at, Instant};

/// How long `rapp-host app` has for each: `ls` only reads the apps; a send and a read may wait 90 s for the app and then take
/// some 35 s; a wait has its own seconds, at most [`WAIT_MAX`] a time, and this much more.
const LS_WAIT: Duration = Duration::from_secs(20);
const SEND_WAIT: Duration = Duration::from_secs(170);
/// A send is not begun with less time than this left: on another device that is what remains of some 176 s once the app was
/// found and its turn came. It has the time left, up to [`SEND_WAIT`].
const SEND_LEAST: Duration = Duration::from_secs(60);
const READ_WAIT: Duration = Duration::from_secs(170);
const WAIT_MORE: Duration = Duration::from_secs(30);
const WAIT_MAX: f64 = 20.0;

/// After this long a send nobody has read no longer holds its app, in milliseconds.
const PENDING_FOR: i64 = 30 * 60 * 1000;
/// How long a reply that was read is kept to be given again, in milliseconds.
const KEPT_FOR: i64 = 10 * 60 * 1000;
/// The days of record kept.
const KEEP_DAYS: i64 = 30;

/// Between two devices, as `term_cmd::far` does it: a send first finds the way, which a connection that is dead and does not
/// know it yet makes take 20 s; the other device answers this long before the asking one gives up, and has this long to take
/// the answer.
const PING_WAIT: Duration = Duration::from_secs(33);
const SPARE: Duration = Duration::from_secs(4);
const TAKE_WAIT: Duration = Duration::from_secs(25);

const PENDING_FILE: &str = "app-pending.json";
const LOG_DIR: &str = "app-log";

/// The exit codes of `rapp-host app`, each the code as it is; and the one of a send that may or may not have gone.
const HOST_CODES: [i64; 11] = [0, 1, 2, 3, 10, 11, 12, 13, 14, 15, 16];
const UNSURE_CODE: i64 = 4;

/// The errors the access record has as they are; any other is `failed`.
const KNOWN: &[&str] = &[
    "not_running", "no_window", "usage", "refused", "permission", "locked", "lock", "no_actions", "human", "busy", "no_app", "step",
    "chat", "switched", "foreign", "timeout", "unsupported", "host", "unsure", "left",
];

/// How the owner said yes to a send (Task 5), as the record has it.
const APPROVALS: [&str; 2] = ["trusted", "approved"];

/// What a failure from another device may say besides `ok`, `error` and `code`: words for a person, never the text or the reply.
const WORDS: [&str; 4] = ["detail", "step", "result", "check"];
const FLAGS: [&str; 5] = ["pressed", "answering", "retryable", "restored", "leftOurText"];
/// What `ls` from another device says of each app.
const ROW: [&str; 9] = ["id", "name", "running", "version", "tested", "confirmEach", "chat", "minimized", "busy"];

/// What a person reads.
const NOT_MAC: &str = "只有 Mac 上的 app 能这样用";
const PRELOGIN: &str = "这台 Mac 停在登录窗口，登录以后再试";
const NO_HOST: &str = "这台 Mac 上找不到 rApp 的组件，重装 rApp 再试";
const HOST_FAILED: &str = "没能问到这个 app，过一会儿再试";
const UNSURE: &str = "不知道发出去没有，先去 app 里看一眼，别直接重发";
const READ_UNSURE: &str = "不知道取到没有，再取一次";
const LEFT: &str = "发命令的程序已经走了，没有做";
const NOT_TAKEN: &str = "上一句还没取走";
const NOT_SENT: &str = "还没发过话";
const NO_APP: &str = "没有这个 app";
const NO_APP_GIVEN: &str = "要说是哪个 app";
const NO_TEXT: &str = "要给出要发的话和对话名";
const TOO_LONG: &str = "要发的话太长了";
const BUSY_NOW: &str = "这个 app 正在办别的事，过一会儿再试";
const LATE: &str = "这个 app 前面的事还没办完，等一会儿再发";
const UNKNOWN_CMD: &str = "不认识的命令";
const OLD: &str = "那台设备要先升级 rApp";
const OFFLINE: &str = "连不上那台设备";
const UNKNOWN_DEVICE: &str = "没有这台设备";
const NOT_LOGGED_IN: &str = "要先在这台设备上登录那台设备";
const REFUSED: &str = "那台设备没做这件事";

/// The four commands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Verb {
    Ls,
    Send,
    Wait,
    Read,
}

impl Verb {
    /// The one the IPC command `cmd` is.
    fn of_ipc(cmd: &str) -> Option<Verb> {
        Some(match cmd {
            "app_ls" => Verb::Ls,
            "app_send" => Verb::Send,
            "app_wait" => Verb::Wait,
            "app_read" => Verb::Read,
            _ => return None,
        })
    }

    /// The one another device asks for, and `rapp-host app` is asked for.
    fn of_word(word: &str) -> Option<Verb> {
        [Verb::Ls, Verb::Send, Verb::Wait, Verb::Read].into_iter().find(|v| v.word() == word)
    }

    fn word(self) -> &'static str {
        match self {
            Verb::Ls => "ls",
            Verb::Send => "send",
            Verb::Wait => "wait",
            Verb::Read => "read",
        }
    }

    /// What it takes, from here or from another device.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Verb::Ls => &[],
            Verb::Send => &["app", "text", "chat"],
            Verb::Wait => &["app", "seconds"],
            Verb::Read => &["app"],
        }
    }

    /// What its success says besides `ok` and `code` (and the apps of `ls`).
    fn told(self) -> &'static [&'static str] {
        match self {
            Verb::Ls => &["trusted"],
            Verb::Send => &["id", "title", "wasMinimized", "version", "tested", "confirmEach", "restored"],
            Verb::Wait => &["state", "restored"],
            Verb::Read => &["state", "reply", "restored", "repeat"],
        }
    }

    /// Whether the success `r` has what it is for.
    fn whole(self, r: &Value) -> bool {
        match self {
            Verb::Ls => r["apps"].is_array(),
            Verb::Send => r["title"].is_string(),
            Verb::Wait => r["state"].is_string(),
            Verb::Read => r["reply"].is_string(),
        }
    }

    /// Whether it leaves a line in the record: one that sends words or takes them.
    fn recorded(self) -> bool {
        matches!(self, Verb::Send | Verb::Read)
    }
}

/// Who asked: the terminal (`term:pty:<key>`) and the device it is on; and how the owner said yes, once that is asked (Task 5).
#[derive(Clone, Debug, Default)]
pub(crate) struct Who {
    caller: Option<String>,
    from: Option<String>,
    approval: Option<String>,
}

/// What the record says of one command besides who and what came of it.
#[derive(Default)]
struct Said {
    app: Option<String>,
    chat: Option<String>,
    text: Option<String>,
    reply: Option<String>,
    /// `repeat`: a reply given once more.
    note: Option<&'static str>,
}

/// When a command is to be done by, and whether it has begun what cannot be called back: `rapp-host app` for anything but `ls`,
/// or the request to another device.
#[derive(Debug, Default)]
pub(crate) struct When {
    deadline: Option<Instant>,
    started: AtomicBool,
}

impl When {
    fn by(deadline: Instant) -> When {
        When { deadline: Some(deadline), ..When::default() }
    }

    /// The time left; none without a deadline.
    fn left(&self) -> Option<Duration> {
        self.deadline.map(|at| at.saturating_duration_since(Instant::now()))
    }

    fn start(&self) {
        self.started.store(true, Ordering::Relaxed);
    }

    fn started(&self) -> bool {
        self.started.load(Ordering::Relaxed)
    }
}

/// The send of an app that nobody has read yet: the text, the conversation by the name the app gave it, whether the window is
/// to be minimized again after the read, who sent it from where, and when (Unix milliseconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Pending {
    text: String,
    chat: String,
    minimize: bool,
    caller: Option<String>,
    origin: Option<String>,
    at: i64,
}

/// A reply that was read, kept to be given again: the reply, the conversation, and when it was read (Unix milliseconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    reply: String,
    chat: String,
    at: i64,
}

/// What this device keeps, by app: the sends not read yet, and the replies read in the last 10 minutes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    sent: HashMap<String, Pending>,
    #[serde(default)]
    read: HashMap<String, Kept>,
}

fn fail(error: &str, code: i64, detail: &str) -> Value {
    json!({"ok": false, "error": error, "code": code, "detail": detail})
}

fn unsure() -> Value {
    fail("unsure", UNSURE_CODE, UNSURE)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// IPC `app_ls`, `app_send`, `app_wait` and `app_read`: on this device, or the one `device` names. Every answer has the id of the
/// device it is about as `device`, and for another one `device_name`, what that is called here. Once `left` completes (its asker
/// is gone), what has not begun is not begun; what has is seen to its end.
pub async fn handle(state: &Arc<State>, cmd: &Value, left: impl Future<Output = ()>) -> Value {
    let at = When::default();
    let mut work = std::pin::pin!(handled(state, cmd, &at));
    tokio::select! {
        biased;
        r = &mut work => return r,
        () = left => {}
    }
    match at.started() {
        true => work.await,
        false => fail("left", 3, LEFT),
    }
}

/// [`handle`], done.
async fn handled(state: &Arc<State>, cmd: &Value, at: &When) -> Value {
    let Some(verb) = cmd["cmd"].as_str().and_then(Verb::of_ipc) else { return fail("usage", 2, UNKNOWN_CMD) };
    let own = state.cfg.lock().unwrap().id.clone();
    let who = Who { caller: term_id(&cmd["caller"]).map(Into::into), from: own.clone(), approval: None };
    let mut v = match target(state, &cmd["device"]) {
        Err(_) => fail("unknown_device", 3, UNKNOWN_DEVICE),
        Ok(None) => local(state, verb, cmd, &who, at).await,
        Ok(Some((id, name))) => {
            let mut v = ask(state, &id, verb, cmd, &who, at).await;
            (v["device"], v["device_name"]) = (json!(id), json!(name));
            return v;
        }
    };
    v["device"] = json!(own);
    v
}

#[cfg(all(test, unix))]
pub(crate) static PLATFORM: Mutex<Vec<(PathBuf, bool)>> = Mutex::new(Vec::new());

/// Whether this is a Mac; a test's service may take itself for one, or not.
fn on_a_mac(state: &State) -> bool {
    #[cfg(all(test, unix))]
    if let Some((_, mac)) = PLATFORM.lock().unwrap().iter().find(|(home, _)| *home == state.home) {
        return *mac;
    }
    let _ = state;
    cfg!(target_os = "macos")
}

/// Why there is no app to work on here: not a Mac, at the login window, or without `rapp-host`.
fn unsupported(mac: bool, prelogin: bool, host: bool) -> Option<&'static str> {
    match (mac, prelogin, host) {
        (false, ..) => Some(NOT_MAC),
        (_, true, _) => Some(PRELOGIN),
        (_, _, false) => Some(NO_HOST),
        _ => None,
    }
}

/// One command for an app of this Mac, with what `args` has of its fields, from `who`; done by the deadline of `at` when there is one.
/// A send and a read leave their line in the record.
pub(crate) async fn local(state: &Arc<State>, verb: Verb, args: &Value, who: &Who, at: &When) -> Value {
    let mut said = Said::default();
    let r = done(state, verb, args, who, at, &mut said).await;
    if verb.recorded() {
        let own = state.cfg.lock().unwrap().id.clone();
        record(state, verb, who, own.as_deref(), &said, &r);
    }
    r
}

/// [`local`], with what the record is to say put in `said`.
async fn done(state: &Arc<State>, verb: Verb, args: &Value, who: &Who, at: &When, said: &mut Said) -> Value {
    let prelogin = state.prelogin || state.prelogin_mode.is_some() || state.prelogin_spawner.is_some();
    if let Some(why) = unsupported(on_a_mac(state), prelogin, crate::workers::host_found(state)) {
        return fail("unsupported", 3, why);
    }
    let ls = || ran(state, Verb::Ls, json!({"verb": "ls"}), LS_WAIT, at);
    if verb == Verb::Ls {
        return ls().await;
    }
    let Some(name) = args["app"].as_str().filter(|a| !a.is_empty()) else { return fail("usage", 2, NO_APP_GIVEN) };
    said.app = Some(name.into());
    let words = match (args["text"].as_str(), args["chat"].as_str()) {
        (Some(text), Some(chat)) => Some((text, chat)),
        _ => None,
    };
    if verb == Verb::Send {
        let Some((text, _)) = words else { return fail("usage", 2, NO_TEXT) };
        said.text = Some(text.into());
    }
    let apps = ls().await;
    if apps["ok"] != true {
        return apps;
    }
    let Some(id) = find(&apps, name) else { return fail("no_app", 12, NO_APP) };
    said.app = Some(id.clone());
    match (verb, words) {
        (Verb::Send, Some((text, chat))) => send(state, &id, (text, chat), who, at, said).await,
        (Verb::Wait, _) => wait(state, &id, &args["seconds"], at).await,
        _ => read(state, &id, at, said).await,
    }
}

/// The send of `text` to `chat` in the app `id`, unless one is still to be read; kept to be waited for and read.
async fn send(state: &State, id: &str, (text, chat): (&str, &str), who: &Who, at: &When, said: &mut Said) -> Value {
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    let now = now_ms();
    if keep(state, |all| all.sent.get(id).is_some_and(|p| now - p.at < PENDING_FOR)) {
        return fail("busy", 11, NOT_TAKEN);
    }
    // Not begun when it could not be seen to its end: the answer would have to be "unsure".
    if at.left().is_some_and(|left| left < SEND_LEAST) {
        return fail("busy", 11, LATE);
    }
    let r = ran(state, Verb::Send, json!({"verb": "send", "app": id, "text": text, "chat": chat}), SEND_WAIT, at).await;
    // The name the app gives the conversation, which the wait and the read compare with.
    let title = r["title"].as_str().filter(|_| r["ok"] == true);
    said.chat = Some(title.unwrap_or(chat).into());
    if let Some(title) = title {
        let p = Pending {
            text: text.into(),
            chat: title.into(),
            minimize: r["wasMinimized"] == true,
            caller: who.caller.clone(),
            origin: who.from.clone(),
            at: now_ms(),
        };
        keep(state, |all| {
            all.sent.insert(id.into(), p);
            all.read.remove(id);
        });
    }
    r
}

/// A wait of `seconds` (at most [`WAIT_MAX`]) for the reply to the send of the app `id`: how it stands, never the reply.
async fn wait(state: &State, id: &str, seconds: &Value, at: &When) -> Value {
    let Some(p) = keep(state, |all| all.sent.get(id).cloned()) else { return fail("chat", 14, NOT_SENT) };
    let seconds = seconds.as_f64().filter(|s| s.is_finite() && *s > 0.0).map_or(WAIT_MAX, |s| s.min(WAIT_MAX));
    let req = json!({"verb": "wait", "app": id, "text": p.text, "chat": p.chat, "seconds": seconds});
    let mut r = ran(state, Verb::Wait, req, Duration::from_secs_f64(seconds) + WAIT_MORE, at).await;
    // It put the window up: it goes down again after the read.
    if r["restored"] == true {
        keep(state, |all| all.sent.get_mut(id).filter(|q| q.at == p.at).map(|q| q.minimize = true));
    }
    if let Some(r) = r.as_object_mut() {
        r.remove("reply");
    }
    r
}

/// The reply to the send of the app `id`; once it is had, the send is no longer kept, and the reply is, for [`KEPT_FOR`]: a read
/// whose answer was lost on the way to another device is asked again, and then has it again (`repeat`).
async fn read(state: &State, id: &str, at: &When, said: &mut Said) -> Value {
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    let (p, kept) = keep(state, |all| (all.sent.get(id).cloned(), all.read.get(id).cloned()));
    let Some(p) = p else {
        let Some(k) = kept else { return fail("chat", 14, NOT_SENT) };
        (said.chat, said.reply, said.note) = (Some(k.chat), Some(k.reply.clone()), Some("repeat"));
        return json!({"ok": true, "reply": k.reply, "repeat": true, "code": 0});
    };
    (said.chat, said.text) = (Some(p.chat.clone()), Some(p.text.clone()));
    let req = json!({"verb": "read", "app": id, "text": p.text, "chat": p.chat, "minimizeAfter": p.minimize});
    let r = ran(state, Verb::Read, req, READ_WAIT, at).await;
    said.reply = r["reply"].as_str().map(Into::into);
    if let Some(reply) = r["reply"].as_str().filter(|_| r["ok"] == true) {
        let kept = Kept { reply: reply.into(), chat: p.chat.clone(), at: now_ms() };
        keep(state, |all| {
            if all.sent.get(id).is_some_and(|q| q.at == p.at) {
                all.sent.remove(id);
                all.read.insert(id.into(), kept);
            }
        });
    }
    r
}

/// The turn of the app `id` on this device for a send or a read, waited for until the deadline of `at` at most; none when that
/// came first.
async fn one_at_a_time(state: &State, id: &str, at: &When) -> Option<tokio::sync::OwnedMutexGuard<()>> {
    type Turns = Mutex<HashMap<(PathBuf, String), Arc<tokio::sync::Mutex<()>>>>;
    static TURNS: OnceLock<Turns> = OnceLock::new();
    let turn = TURNS.get_or_init(Default::default).lock().unwrap().entry((state.home.clone(), id.into())).or_default().clone();
    match at.deadline {
        Some(at) => timeout_at(at, turn.lock_owned()).await.ok(),
        None => Some(turn.lock_owned().await),
    }
}

/// What `change` makes of what is kept on this device, one change at a time; and what it gave back. A reply older than
/// [`KEPT_FOR`] is gone first. A file that cannot be read keeps nothing; one that cannot be written is a warning without the path.
fn keep<T>(state: &State, change: impl FnOnce(&mut Store) -> T) -> T {
    static FILE: Mutex<()> = Mutex::new(());
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = state.home.join(PENDING_FILE);
    let mut all: Store = rapp_net::config::read_json(&path).ok().flatten().unwrap_or_default();
    let before = all.clone();
    let now = now_ms();
    all.read.retain(|_, k| now - k.at < KEPT_FOR);
    let r = change(&mut all);
    if all != before && rapp_net::config::write_json(&path, &all).is_err() {
        state.log.event(Lvl::Warn, "app_pending_failed", json!({}));
    }
    r
}

/// The reply of `rapp-host app` to `request` for `verb`, with its exit code as `code`; given `wait`, and no later than the deadline
/// of `at`. Once it has a send, anything but a proper reply may have come after the button: that one is "unsure". Anything but
/// `ls` cannot be called back once it is begun.
async fn ran(state: &State, verb: Verb, request: Value, wait: Duration, at: &When) -> Value {
    let wait = at.left().map_or(wait, |left| wait.min(left));
    if verb != Verb::Ls {
        at.start();
    }
    let why = match run_app(state, &request, wait).await {
        Ok((v, exit)) => match shaped(verb, v, exit) {
            Some(v) => return v,
            None => "reply",
        },
        Err(e) if e.is::<NotStarted>() => "start",
        Err(_) => "none",
    };
    state.log.event(Lvl::Warn, "app_host_failed", json!({"verb": verb.word(), "why": why}));
    match (verb, why) {
        (Verb::Send, "reply" | "none") => unsure(),
        _ => fail("host", 3, HOST_FAILED),
    }
}

/// The reply `v` of `rapp-host app` with its exit code as `code`, when the two agree, a failure says what it is and a success
/// has what it is for. A send that stopped after the button was pressed is 4: nobody knows whether it went.
fn shaped(verb: Verb, mut v: Value, exit: i32) -> Option<Value> {
    let ok = v.as_object()?.get("ok")?.as_bool()?;
    let code = i64::from(exit);
    if !HOST_CODES.contains(&code) || ok != (code == 0) || (ok && !verb.whole(&v)) || (!ok && !v["error"].is_string()) {
        return None;
    }
    v["code"] = json!(if !ok && v["pressed"] == true { UNSURE_CODE } else { code });
    Some(v)
}

/// The id of the app `query` means among the `apps` of an `ls` reply, as `AppProfile.matches` has it: case, spaces and hyphens
/// aside, its id, its name or the first word of its name.
fn find(ls: &Value, query: &str) -> Option<String> {
    let folded = |s: &str| s.to_lowercase().chars().filter(|c| !matches!(c, ' ' | '-')).collect::<String>();
    let q = folded(query);
    if q.is_empty() {
        return None;
    }
    ls["apps"].as_array()?.iter().find_map(|a| {
        let (id, name) = (a["id"].as_str()?, a["name"].as_str().unwrap_or_default());
        let first = name.split(' ').find(|w| !w.is_empty()).unwrap_or_default();
        [id, name, first].into_iter().any(|s| folded(s) == q).then(|| id.to_string())
    })
}

/// Adds the line of `verb` with `r`, done on the device `to`, to today's record here, and deletes the days older than
/// [`KEEP_DAYS`]. One that cannot be written is a warning without the path.
fn record(state: &State, verb: Verb, who: &Who, to: Option<&str>, said: &Said, r: &Value) {
    let now = chrono::Local::now();
    let mut line = json!({
        "ts": now.timestamp_millis(), "caller": who.caller, "from": who.from, "to": to, "app": said.app, "chat": said.chat,
        "op": verb.word(), "text": said.text, "reply": said.reply, "code": r["code"], "approval": who.approval,
    });
    if let Some(note) = said.note {
        line["note"] = json!(note);
    }
    let dir = state.home.join(LOG_DIR);
    if let Err(e) = append(&dir, &format!("{}.jsonl", now.format("%Y-%m-%d")), &format!("{line}\n")) {
        state.log.event(Lvl::Warn, "app_log_failed", json!({"err": e.kind().to_string()}));
    }
    // Also when it was there before: it has every word.
    #[cfg(unix)]
    let _ = std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700));
    prune(&dir, now.date_naive());
}

/// Deletes the days of record in `dir` older than [`KEEP_DAYS`] before `today`; nothing else.
fn prune(dir: &Path, today: chrono::NaiveDate) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let day = name.to_str().and_then(|n| n.strip_suffix(".jsonl")).and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        if day.is_some_and(|day| (today - day).num_days() > KEEP_DAYS) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The fields of `verb` that `from` has.
fn only(verb: Verb, from: &Value) -> Map<String, Value> {
    verb.fields().iter().filter(|k| !from[**k].is_null()).map(|k| (k.to_string(), from[*k].clone())).collect()
}

/// `cmd` for the device `id`, from `who` here: its answer made anew. A send goes once; one whose answer does not come is
/// "unsure". A send and a read leave their line in the record here too.
async fn ask(state: &Arc<State>, id: &str, verb: Verb, cmd: &Value, who: &Who, at: &When) -> Value {
    let mut args = only(verb, cmd);
    if let Some(caller) = &who.caller {
        args.insert("caller".into(), json!(caller));
    }
    if let Some(approval) = &who.approval {
        args.insert("approval".into(), json!(approval));
    }
    let op = Op::AppCmd { verb: verb.word().into(), args: Value::Object(args) };
    // While it may be there.
    let sent = AtomicBool::new(false);
    let r = if !serde_json::to_string(&op).is_ok_and(|l| l.len() <= MAX_LINE) {
        fail("too_long", 2, TOO_LONG)
    } else {
        match timeout(PING_WAIT + reply_wait(&op) + SPARE, there(state, id, &op, &sent, at)).await {
            Ok(Ok(r)) => anew(verb, &r),
            Ok(Err(r)) => r,
            Err(_) => gave_up(verb, sent.load(Ordering::Relaxed)),
        }
    };
    if verb.recorded() {
        let mut said = Said { app: cmd["app"].as_str().map(Into::into), reply: r["reply"].as_str().map(Into::into), ..Said::default() };
        said.note = (r["repeat"] == true).then_some("repeat");
        if verb == Verb::Send {
            said.text = cmd["text"].as_str().map(Into::into);
            said.chat = r["title"].as_str().or(cmd["chat"].as_str()).map(Into::into);
        }
        record(state, verb, who, Some(id), &said, &r);
    }
    r
}

/// The answer when no reply to `verb` came in time; `sent`: the request may have got there. A send may have gone; a read may
/// have been done there, and then its reply is kept there for a second read.
fn gave_up(verb: Verb, sent: bool) -> Value {
    match (verb, sent) {
        (Verb::Send, true) => unsure(),
        (Verb::Read, true) => fail("unsure", UNSURE_CODE, READ_UNSURE),
        _ => fail("offline", 3, OFFLINE),
    }
}

/// The reply of the device `id` to `op`, `ok` or not; the error is the answer when there is none. Until it is here, `sent` says
/// whether `op` may have got there. From then on it is begun (`at`).
async fn there(state: &State, id: &str, op: &Op, sent: &AtomicBool, at: &When) -> Result<Value, Value> {
    if op.once() {
        // It goes out once only, so the way is found first, for what may go again.
        let pong = timeout(PING_WAIT, crate::pipe::request(state, id, &Op::Ping)).await.map_err(|_| fail("offline", 3, OFFLINE))?;
        let pong = pong.map_err(unasked)?;
        if pong["ok"] != true {
            return Ok(pong);
        }
    }
    at.start();
    sent.store(true, Ordering::Relaxed);
    let r = crate::pipe::request(state, id, op).await;
    sent.store(false, Ordering::Relaxed);
    r.map_err(unasked)
}

/// Why another device could not be asked.
fn unasked(e: PipeErr) -> Value {
    match e {
        PipeErr::Unsure => unsure(),
        PipeErr::Old => fail("old", 3, OLD),
        PipeErr::UnknownName => fail("unknown_device", 3, UNKNOWN_DEVICE),
        e => match crate::res::fetch::unasked(e).as_str() {
            why @ ("password required" | "bad password") => fail(&snake(why), 3, NOT_LOGGED_IN),
            why => fail(&snake(why), 3, OFFLINE),
        },
    }
}

/// `word` as the errors here are written: `password required` is `password_required`.
fn snake(word: &str) -> String {
    word.replace([' ', '-'], "_")
}

/// Whether `s` may go to a person as one of the words of a failure: no control character, no longer than `max` characters.
fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && !s.contains(char::is_control) && s.chars().count() <= max
}

/// The reply `r` of another device to `verb` with nothing but what this one knows of it. A success without what it is for is
/// none: a send may have gone all the same. A refusal without a code of the host's is the service's there, which did nothing.
fn anew(verb: Verb, r: &Value) -> Value {
    if r["ok"] != true {
        if matches!(r["error"].as_str(), Some("unknown op" | "bad request")) {
            return fail("old", 3, OLD);
        }
        let error = r["error"].as_str().filter(|e| plain(e, 64)).map_or("failed".into(), snake);
        let code = r["code"].as_i64().filter(|c| *c != 0 && (HOST_CODES.contains(c) || *c == UNSURE_CODE));
        let Some(code) = code else {
            let detail = if matches!(error.as_str(), "password_required" | "bad_password") { NOT_LOGGED_IN } else { REFUSED };
            return fail(&error, 3, detail);
        };
        let mut v = json!({"ok": false, "error": error, "code": code});
        for k in WORDS {
            if let Some(s) = r[k].as_str().filter(|s| plain(s, 500)) {
                v[k] = json!(s);
            }
        }
        for k in FLAGS {
            if let Some(b) = r[k].as_bool() {
                v[k] = json!(b);
            }
        }
        return v;
    }
    if !verb.whole(r) {
        return if verb == Verb::Send { unsure() } else { fail("bad_reply", 3, HOST_FAILED) };
    }
    let mut v = json!({"ok": true, "code": 0});
    for k in verb.told() {
        if let Some(x) = r.get(*k) {
            v[*k] = x.clone();
        }
    }
    if let Some(apps) = r["apps"].as_array().filter(|_| verb == Verb::Ls) {
        let row = |a: &Value| -> Value { ROW.iter().filter_map(|k| Some((k.to_string(), a.get(*k)?.clone()))).collect() };
        v["apps"] = apps.iter().filter(|a| a.is_object()).map(row).collect();
    }
    v
}

/// What came of it for the access record: `ok`, one of [`KNOWN`], or `failed`.
fn outcome(r: &Value) -> &'static str {
    match r["ok"] == true {
        true => "ok",
        false => KNOWN.iter().copied().find(|k| r["error"] == *k).unwrap_or("failed"),
    }
}

/// `app_cmd` from another device that has logged in here: done as if typed here, for the caller it names there. The access
/// record has the command and what came of it, never the words; and of `ls` and `wait` only what failed.
pub async fn serve(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> anyhow::Result<()> {
    let at = When::by(Instant::now() + reply_wait(&op).saturating_sub(SPARE));
    let Op::AppCmd { verb, args } = op else { return finish(&mut s, &err("unknown op")).await };
    // One of a newer version.
    let Some(verb) = Verb::of_word(&verb) else { return finish(&mut s, &err("unknown op")).await };
    let approval = args["approval"].as_str().filter(|a| APPROVALS.contains(a));
    let who = Who { caller: term_id(&args["caller"]).map(Into::into), from: peer.id.clone(), approval: approval.map(Into::into) };
    let r = local(state, verb, &Value::Object(only(verb, &args)), &who, &at).await;
    if verb.recorded() || r["ok"] != true {
        let result = if r["ok"] == true { json!({}) } else { json!({"error": outcome(&r)}) };
        log_request(state, peer, json!({"op": "app_cmd", "verb": verb.word()}), &result);
    }
    finish(&mut s, &r).await?;
    crate::res::serve::taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::term_cmd::far::tests::{all, fake, knows, log_in, meet};
    use crate::term_cmd::tests::{dev_as, reply, Dev, ID, ME, OTHER, SECRET, SOON};
    use std::os::unix::fs::PermissionsExt;

    /// Takes one request, keeps it in `app-asked`, and says what `app-<verb>.out` has, with the exit code in `app-<verb>.code`;
    /// with `app-<verb>.hang` it says nothing, ever; with `app-<verb>.sleep` it says it after that many seconds.
    const HOST: &str = r#"#!/bin/sh
d="${0%/*}"
[ "$1" = app ] && [ $# -eq 1 ] || exit 9
req=$(cat)
printf '%s\n' "$req" >> "$d/app-asked"
verb=$(printf '%s' "$req" | sed -n 's/^.*"verb":"\([a-z]*\)".*$/\1/p')
[ -f "$d/app-$verb.hang" ] && exec sleep 1000
[ -f "$d/app-$verb.sleep" ] && sleep "$(cat "$d/app-$verb.sleep")"
cat "$d/app-$verb.out"
echo $? > "$d/app-$verb.cat"
exit "$(cat "$d/app-$verb.code")"
"#;

    /// What a reply has; nothing of it goes anywhere but the record.
    const REPLY: &str = "zqreply 第二行\n  缩进";
    const CHAT: &str = "ACC-1 回复测试";
    const TITLE: &str = "acc-1 回复测试";

    fn apps() -> Value {
        json!({"ok": true, "trusted": true, "apps": [
            {"id": "claude-desktop", "name": "Claude", "running": true, "version": "1.0", "tested": "19.9903.1", "confirmEach": false,
             "chat": TITLE, "minimized": true, "busy": false},
            {"id": "antigravity-app", "name": "Antigravity", "running": true, "version": "2.40.0", "tested": "2.40.0", "confirmEach": false,
             "chat": "rapp-probe", "minimized": false, "busy": null},
            {"id": "grok-bot", "name": "Grok Bot", "running": false, "version": null, "tested": "1.11.1", "confirmEach": true},
        ]})
    }

    fn sent() -> Value {
        json!({"ok": true, "id": "claude-desktop", "title": TITLE, "wasMinimized": true, "version": "1.0", "tested": "19.9903.1",
            "confirmEach": false, "restored": true})
    }

    /// A Mac with this id and name, whose `rapp-host` is [`HOST`], saying by default what a working one does.
    async fn mac(id: &str, name: &str) -> Dev {
        let d = dev_as(id, name, |_| Some(json!({"ok": true}))).await;
        let host = d.dir.path().join("rapp-host");
        std::fs::write(&host, HOST).unwrap();
        std::fs::set_permissions(&host, PermissionsExt::from_mode(0o755)).unwrap();
        platform(&d, true);
        says(&d, "ls", &apps(), 0);
        says(&d, "send", &sent(), 0);
        says(&d, "wait", &json!({"ok": true, "state": "done", "restored": false}), 0);
        says(&d, "read", &json!({"ok": true, "state": "done", "reply": REPLY, "restored": false}), 0);
        d
    }

    /// From now on the service of `d` takes itself for a Mac, or not.
    fn platform(d: &Dev, mac: bool) {
        let home = d.svc.state.home.clone();
        let mut all = PLATFORM.lock().unwrap();
        all.retain(|(h, _)| *h != home);
        all.push((home, mac));
    }

    fn says(d: &Dev, verb: &str, out: &Value, code: i32) {
        says_text(d, verb, &format!("{out}\n"), code);
    }

    fn says_text(d: &Dev, verb: &str, out: &str, code: i32) {
        std::fs::write(d.dir.path().join(format!("app-{verb}.out")), out).unwrap();
        std::fs::write(d.dir.path().join(format!("app-{verb}.code")), code.to_string()).unwrap();
    }

    /// Every request `rapp-host app` had since the last time.
    fn asked(d: &Dev) -> Vec<Value> {
        let path = d.dir.path().join("app-asked");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn verbs(asked: &[Value]) -> Vec<String> {
        asked.iter().map(|v| v["verb"].as_str().unwrap().to_string()).collect()
    }

    /// The reply of the IPC command `cmd`.
    async fn app(d: &Dev, cmd: Value) -> Value {
        let mut c = d.client(&[cmd]).await;
        reply(&mut c).await
    }

    fn send(text: &str) -> Value {
        json!({"cmd": "app_send", "caller": ME, "app": "claude", "text": text, "chat": CHAT, "hold": 100})
    }

    fn wait() -> Value {
        json!({"cmd": "app_wait", "caller": ME, "app": "claude", "seconds": 20})
    }

    fn read() -> Value {
        json!({"cmd": "app_read", "caller": ME, "app": "claude"})
    }

    fn pending_path(d: &Dev) -> std::path::PathBuf {
        d.dir.path().join("local/app-pending.json")
    }

    /// What is kept on `d`: the sends not read yet.
    fn pending(d: &Dev) -> Value {
        let all: Value = std::fs::read(pending_path(d)).map_or(json!({}), |b| serde_json::from_slice(&b).unwrap());
        all.get("sent").cloned().unwrap_or(json!({}))
    }

    /// The same of the replies kept after a read.
    fn kept(d: &Dev) -> Value {
        let all: Value = std::fs::read(pending_path(d)).map_or(json!({}), |b| serde_json::from_slice(&b).unwrap());
        all.get("read").cloned().unwrap_or(json!({}))
    }

    fn log_dir(d: &Dev) -> std::path::PathBuf {
        d.dir.path().join("local/app-log")
    }

    /// The lines of the record, oldest first.
    fn records(d: &Dev) -> Vec<Value> {
        let mut files: Vec<_> = std::fs::read_dir(log_dir(d)).into_iter().flatten().map(|e| e.unwrap().path()).collect();
        files.sort();
        let text: String = files.iter().filter(|f| f.extension().is_some_and(|e| e == "jsonl")).map(|f| std::fs::read_to_string(f).unwrap()).collect();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    fn now_ms() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    #[tokio::test]
    async fn ls_is_one_run_of_the_host() {
        let d = mac(ID, "Mac-A").await;
        let mut want = apps();
        (want["code"], want["device"]) = (json!(0), json!(ID));
        assert_eq!(app(&d, json!({"cmd": "app_ls"})).await, want);
        assert_eq!(asked(&d), [json!({"verb": "ls"})]);
        assert!(records(&d).is_empty());
    }

    #[tokio::test]
    async fn send_wait_and_read_go_by_the_send_that_is_kept() {
        let d = mac(ID, "Mac-A").await;
        let mut want = sent();
        (want["code"], want["device"]) = (json!(0), json!(ID));
        assert_eq!(app(&d, send(SECRET)).await, want);
        let got = asked(&d);
        assert_eq!(got[1], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT}));
        assert_eq!(verbs(&got), ["ls", "send"]);
        // What the app calls the chat, to be compared with later; and whether the window is to be minimized again.
        let kept = &pending(&d)["claude-desktop"];
        assert_eq!((&kept["text"], &kept["chat"], &kept["minimize"]), (&json!(SECRET), &json!(TITLE), &json!(true)));
        assert_eq!((&kept["caller"], &kept["origin"]), (&json!(ME), &json!(ID)));
        assert!((now_ms() - kept["at"].as_i64().unwrap()).abs() < 60_000, "{kept}");
        assert_eq!(mode(&pending_path(&d)), 0o600);

        // At most 20 seconds a time; no reply in it, whatever the host says.
        says(&d, "wait", &json!({"ok": true, "state": "done", "restored": false, "reply": REPLY}), 0);
        for seconds in [json!(600), json!(20), Value::Null, json!("x"), json!(-1)] {
            let mut cmd = wait();
            cmd["seconds"] = seconds.clone();
            let r = app(&d, cmd).await;
            assert_eq!(r, json!({"ok": true, "state": "done", "restored": false, "code": 0, "device": ID}), "{seconds}");
            let got = asked(&d);
            assert_eq!(got[1], json!({"verb": "wait", "app": "claude-desktop", "text": SECRET, "chat": TITLE, "seconds": 20.0}), "{seconds}");
        }
        let mut cmd = wait();
        cmd["seconds"] = json!(5);
        app(&d, cmd).await;
        assert_eq!(asked(&d)[1]["seconds"], 5.0);

        let r = app(&d, read()).await;
        assert_eq!(r, json!({"ok": true, "state": "done", "reply": REPLY, "restored": false, "code": 0, "device": ID}));
        let got = asked(&d);
        assert_eq!(got[1], json!({"verb": "read", "app": "claude-desktop", "text": SECRET, "chat": TITLE, "minimizeAfter": true}));
        assert_eq!(pending(&d), json!({}));
        // Taken: asked again, the same reply, and the app is not asked.
        assert_eq!(app(&d, read()).await, json!({"ok": true, "reply": REPLY, "repeat": true, "code": 0, "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
    }

    #[test]
    fn names_are_matched_as_the_app_profiles_do() {
        let apps = apps();
        let found = |q: &str| find(&apps, q);
        for (q, id) in [("claude", "claude-desktop"), ("Claude-Desktop", "claude-desktop"), ("Grok Bot", "grok-bot"), ("grokbot", "grok-bot"),
            ("grok", "grok-bot"), ("GROK-BOT", "grok-bot"), ("antigravity-app", "antigravity-app"), ("anti gravity", "antigravity-app")]
        {
            assert_eq!(found(q).as_deref(), Some(id), "{q}");
        }
        for q in ["gpt", "bot", "", " - ", "claude desktop app"] {
            assert_eq!(found(q), None, "{q:?}");
        }
        assert_eq!(find(&json!({"ok": true}), "claude"), None);
    }

    #[tokio::test]
    async fn an_app_it_does_not_have_is_twelve() {
        let d = mac(ID, "Mac-A").await;
        for mut cmd in [send(SECRET), wait(), read()] {
            cmd["app"] = json!("gpt");
            let r = app(&d, cmd.clone()).await;
            assert_eq!((&r["ok"], &r["error"], &r["code"]), (&json!(false), &json!("no_app"), &json!(12)), "{cmd}");
            assert_eq!(verbs(&asked(&d)), ["ls"]);
        }
        // What `ls` says when it cannot list them, as it is.
        says(&d, "ls", &json!({"ok": false, "error": "no_actions", "detail": "数据文件坏了", "retryable": false}), 3);
        let r = app(&d, send(SECRET)).await;
        assert_eq!(r, json!({"ok": false, "error": "no_actions", "detail": "数据文件坏了", "retryable": false, "code": 3, "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
    }

    #[tokio::test]
    async fn a_send_not_taken_keeps_the_app_busy() {
        let d = mac(ID, "Mac-A").await;
        assert_eq!(app(&d, send("one")).await["ok"], true);
        asked(&d);
        let r = app(&d, send("two")).await;
        assert_eq!(r, json!({"ok": false, "error": "busy", "code": 11, "detail": "上一句还没取走", "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert_eq!(pending(&d)["claude-desktop"]["text"], "one");
        // Another app is not held up by it.
        let mut other = send("three");
        other["app"] = json!("antigravity");
        assert_eq!(app(&d, other).await["ok"], true);
        // Once it is read, the next goes.
        app(&d, read()).await;
        assert_eq!(app(&d, send("two")).await["ok"], true);
    }

    #[tokio::test]
    async fn a_send_kept_for_30_minutes_no_longer_holds_the_app() {
        let d = mac(ID, "Mac-A").await;
        let old = |mins: i64| {
            let at = now_ms() - mins * 60_000;
            let p = json!({"sent": {"claude-desktop": {"text": "old", "chat": "c", "minimize": false, "caller": null, "origin": ID, "at": at}}});
            std::fs::write(pending_path(&d), p.to_string()).unwrap();
        };
        old(29);
        assert_eq!(app(&d, send(SECRET)).await["code"], 11);
        old(31);
        assert_eq!(app(&d, send(SECRET)).await["code"], 0);
        assert_eq!(pending(&d)["claude-desktop"]["text"], SECRET);
    }

    #[tokio::test]
    async fn a_send_that_failed_leaves_nothing_to_read() {
        let d = mac(ID, "Mac-A").await;
        says(&d, "send", &json!({"ok": false, "error": "busy", "detail": "它正在回答"}), 11);
        let r = app(&d, send(SECRET)).await;
        assert_eq!(r, json!({"ok": false, "error": "busy", "detail": "它正在回答", "code": 11, "device": ID}));
        assert_eq!(pending(&d), json!({}));
        // A step that stopped before the button: 13. Once it was pressed nobody knows: 4, and it is not sent again.
        let step = |pressed: bool| {
            json!({"ok": false, "error": "step", "detail": "核对不过", "step": if pressed { "send" } else { "write" }, "result": "无法核实",
                "check": "unverifiable", "pressed": pressed, "restored": false})
        };
        asked(&d);
        for (pressed, code) in [(false, 13), (true, 4)] {
            says(&d, "send", &step(pressed), 13);
            let r = app(&d, send(SECRET)).await;
            let mut want = step(pressed);
            (want["code"], want["device"]) = (json!(code), json!(ID));
            assert_eq!(r, want);
            assert_eq!(verbs(&asked(&d)), ["ls", "send"]);
            assert_eq!(pending(&d), json!({}));
        }
        assert_eq!(app(&d, wait()).await["code"], 14);
    }

    #[tokio::test]
    async fn without_a_send_there_is_nothing_to_wait_for_or_read() {
        let d = mac(ID, "Mac-A").await;
        for cmd in [wait(), read()] {
            let r = app(&d, cmd).await;
            assert_eq!(r, json!({"ok": false, "error": "chat", "code": 14, "detail": "还没发过话", "device": ID}));
            assert_eq!(verbs(&asked(&d)), ["ls"]);
        }
    }

    #[tokio::test]
    async fn a_window_the_wait_restored_is_minimized_after_the_read() {
        let d = mac(ID, "Mac-A").await;
        let mut s = sent();
        s["wasMinimized"] = json!(false);
        says(&d, "send", &s, 0);
        app(&d, send(SECRET)).await;
        assert_eq!(pending(&d)["claude-desktop"]["minimize"], false);
        says(&d, "wait", &json!({"ok": false, "error": "timeout", "detail": "还在答", "answering": true, "restored": true}), 16);
        let r = app(&d, wait()).await;
        assert_eq!((&r["code"], &r["answering"]), (&json!(16), &json!(true)));
        assert_eq!(pending(&d)["claude-desktop"]["minimize"], true);
        asked(&d);
        app(&d, read()).await;
        assert_eq!(asked(&d)[1]["minimizeAfter"], true);
    }

    #[tokio::test]
    async fn a_read_that_failed_keeps_the_send() {
        let d = mac(ID, "Mac-A").await;
        app(&d, send(SECRET)).await;
        let late = json!({"ok": false, "error": "timeout", "detail": "还在答", "answering": true, "restored": true});
        says(&d, "read", &late, 16);
        let mut want = late.clone();
        (want["code"], want["device"]) = (json!(16), json!(ID));
        assert_eq!(app(&d, read()).await, want);
        assert_eq!(pending(&d)["claude-desktop"]["text"], SECRET);
        says(&d, "read", &json!({"ok": true, "state": "received", "reply": REPLY, "restored": false}), 0);
        assert_eq!(app(&d, read()).await["reply"], REPLY);
        assert_eq!(pending(&d), json!({}));
    }

    #[tokio::test]
    async fn the_exit_code_of_the_host_is_the_code() {
        let d = mac(ID, "Mac-A").await;
        for (error, code) in [("not_running", 1), ("no_window", 1), ("usage", 2), ("refused", 2), ("permission", 3), ("locked", 3), ("lock", 3),
            ("human", 10), ("busy", 11), ("no_app", 12), ("step", 13), ("chat", 14), ("switched", 15), ("foreign", 15), ("timeout", 16)]
        {
            says(&d, "ls", &json!({"ok": false, "error": error, "detail": "说明"}), code);
            let r = app(&d, json!({"cmd": "app_ls"})).await;
            assert_eq!(r, json!({"ok": false, "error": error, "detail": "说明", "code": code, "device": ID}), "{error}");
        }
    }

    #[tokio::test]
    async fn what_the_host_does_not_answer_is_host() {
        let d = mac(ID, "Mac-A").await;
        let host = json!({"ok": false, "error": "host", "code": 3, "detail": HOST_FAILED, "device": ID});
        for (out, code) in [("", 0), ("not json\n", 0), ("[1]\n", 0), (r#"{"ok":true,"apps":[]}"#, 4), (r#"{"ok":true,"apps":[]}"#, 1),
            (r#"{"ok":false,"error":"busy"}"#, 0), (r#"{"ok":true}"#, 0), (r#"{"ok":false}"#, 3), (r#"{"error":"busy"}"#, 11)]
        {
            says_text(&d, "ls", out, code);
            assert_eq!(app(&d, json!({"cmd": "app_ls"})).await, host, "{out} {code}");
        }
        // The first line is the reply.
        says_text(&d, "ls", "{\"ok\":true,\"apps\":[]}\n{\"ok\":false}\n", 0);
        assert_eq!(app(&d, json!({"cmd": "app_ls"})).await["ok"], true);
        // One that does not start.
        std::fs::set_permissions(d.dir.path().join("rapp-host"), PermissionsExt::from_mode(0o644)).unwrap();
        assert_eq!(app(&d, json!({"cmd": "app_ls"})).await, host);
        assert_eq!(app(&d, send(SECRET)).await, host);
        let log = d.service_log();
        assert!(log.contains("app_host_failed"), "{log}");
    }

    /// Once `rapp-host` has the text, whatever goes wrong may have come after the button: it is not sent again.
    #[tokio::test]
    async fn a_send_without_a_proper_answer_is_unsure() {
        let d = mac(ID, "Mac-A").await;
        let unsure = json!({"ok": false, "error": "unsure", "code": 4, "detail": UNSURE, "device": ID});
        for (out, code) in [("", 0), ("x\n", 13), (r#"{"ok":true}"#, 0), (r#"{"ok":true,"title":"t"}"#, 13)] {
            says_text(&d, "send", out, code);
            assert_eq!(app(&d, send(SECRET)).await, unsure, "{out}");
            assert_eq!(verbs(&asked(&d)), ["ls", "send"]);
            assert_eq!(pending(&d), json!({}));
        }
    }

    #[tokio::test]
    async fn a_send_that_takes_too_long_is_unsure_and_goes_once() {
        let d = mac(ID, "Mac-A").await;
        std::fs::write(d.dir.path().join("app-send.hang"), "").unwrap();
        let state = d.svc.state.clone();
        let began = tokio::time::Instant::now();
        let asking = tokio::spawn(async move { handle(&state, &send(SECRET), std::future::pending()).await });
        let path = d.dir.path().join("app-asked");
        let sent = async {
            while !std::fs::read_to_string(&path).unwrap_or_default().contains("\"send\"") {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(SOON, sent).await.expect("the host has the send");
        // From here on the clock jumps to the next thing that waits for it.
        tokio::time::pause();
        let r = asking.await.unwrap();
        let took = began.elapsed();
        tokio::time::resume();
        assert_eq!(r, json!({"ok": false, "error": "unsure", "code": 4, "detail": UNSURE, "device": ID}));
        assert!(took >= SEND_WAIT && took < SEND_WAIT + Duration::from_secs(5), "{took:?}");
        assert_eq!(verbs(&asked(&d)), ["ls", "send"]);
        assert_eq!(pending(&d), json!({}));
    }

    #[tokio::test]
    async fn the_reply_can_still_be_read_after_a_restart() {
        let d = mac(ID, "Mac-A").await;
        app(&d, send(SECRET)).await;
        let d = d.restart(|_| Some(json!({"ok": true}))).await;
        asked(&d);
        assert_eq!(app(&d, read()).await["reply"], REPLY);
        assert_eq!(asked(&d)[1]["text"], SECRET);
        assert_eq!(pending(&d), json!({}));
    }

    #[tokio::test]
    async fn the_record_has_the_whole_text_and_no_log_has_any() {
        let d = mac(ID, "Mac-A").await;
        std::fs::create_dir_all(log_dir(&d)).unwrap();
        let day = |ago: i64| format!("{}.jsonl", (chrono::Local::now() - chrono::Duration::days(ago)).format("%Y-%m-%d"));
        for name in [day(31), day(29), "2020-01-01.jsonl".into(), "notes.txt".into()] {
            std::fs::write(log_dir(&d).join(name), "").unwrap();
        }
        let text = format!("{SECRET} 第一行\n  第二行");
        app(&d, json!({"cmd": "app_ls"})).await;
        app(&d, send(&text)).await;
        app(&d, wait()).await;
        app(&d, read()).await;
        let mut lines = records(&d);
        assert_eq!(lines.len(), 2, "{lines:?}");
        for l in &mut lines {
            assert!((now_ms() - l.as_object_mut().unwrap().remove("ts").unwrap().as_i64().unwrap()).abs() < 60_000);
        }
        let line = |op: &str, reply: Value| {
            json!({"caller": ME, "from": ID, "to": ID, "app": "claude-desktop", "chat": TITLE, "op": op, "text": text, "reply": reply,
                "code": 0, "approval": null})
        };
        assert_eq!(lines, [line("send", Value::Null), line("read", json!(REPLY))]);
        assert_eq!(mode(&log_dir(&d)), 0o700);
        assert_eq!(mode(&log_dir(&d).join(day(0))), 0o600);
        // Those of more than 30 days are gone; nothing else is touched.
        let mut left: Vec<String> = std::fs::read_dir(log_dir(&d)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        let mut want = vec![day(29), day(0), "notes.txt".into()];
        want.sort();
        assert_eq!(left, want);
        let log = d.service_log();
        assert!(!log.contains(SECRET) && !log.contains("zqreply"), "{log}");
    }

    #[test]
    fn what_is_no_mac_to_work_on() {
        assert_eq!(unsupported(true, false, true), None);
        assert_eq!(unsupported(false, false, true), Some(NOT_MAC));
        assert_eq!(unsupported(true, true, true), Some(PRELOGIN));
        assert_eq!(unsupported(true, false, false), Some(NO_HOST));
    }

    #[tokio::test]
    async fn on_no_mac_nothing_is_asked() {
        let d = mac(ID, "Mac-A").await;
        platform(&d, false);
        for cmd in [json!({"cmd": "app_ls"}), send(SECRET), wait(), read()] {
            let r = app(&d, cmd).await;
            assert_eq!(r, json!({"ok": false, "error": "unsupported", "code": 3, "detail": NOT_MAC, "device": ID}));
        }
        assert!(asked(&d).is_empty());
    }

    #[tokio::test]
    async fn what_is_missing_is_usage() {
        let d = mac(ID, "Mac-A").await;
        let r = handle(&d.svc.state, &json!({"cmd": "app_nope"}), std::future::pending()).await;
        assert_eq!(r, fail("usage", 2, UNKNOWN_CMD));
        for cmd in [
            json!({"cmd": "app_send", "text": "x", "chat": "c"}),
            json!({"cmd": "app_send", "app": "", "text": "x", "chat": "c"}),
            json!({"cmd": "app_send", "app": "claude", "chat": "c"}),
            json!({"cmd": "app_send", "app": "claude", "text": "x"}),
            json!({"cmd": "app_send", "app": "claude", "text": 1, "chat": "c"}),
            json!({"cmd": "app_wait"}),
            json!({"cmd": "app_read", "app": 7}),
        ] {
            let r = app(&d, cmd.clone()).await;
            assert_eq!((&r["error"], &r["code"]), (&json!("usage"), &json!(2)), "{cmd}");
        }
        assert!(asked(&d).is_empty());
    }

    /// Two Macs: `a` asks, `b` has the app.
    async fn two() -> (Dev, Dev) {
        let a = mac(ID, "Mac-A").await;
        let b = mac(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        (a, b)
    }

    fn there(mut cmd: Value) -> Value {
        cmd["device"] = json!("mac-b");
        cmd
    }

    fn far(mut v: Value) -> Value {
        (v["device"], v["device_name"]) = (json!(OTHER), json!("Mac-B"));
        v
    }

    #[tokio::test]
    async fn another_mac_is_asked_through_its_service() {
        let (a, b) = two().await;
        let mut want = apps();
        want["code"] = json!(0);
        assert_eq!(app(&a, there(json!({"cmd": "app_ls"}))).await, far(want));
        let mut want = sent();
        want["code"] = json!(0);
        assert_eq!(app(&a, there(send(SECRET))).await, far(want));
        let r = app(&a, there(wait())).await;
        assert_eq!(r, far(json!({"ok": true, "state": "done", "restored": false, "code": 0})));
        let r = app(&a, there(read())).await;
        assert_eq!(r, far(json!({"ok": true, "state": "done", "reply": REPLY, "restored": false, "code": 0})));
        assert!(asked(&a).is_empty());
        let got = asked(&b);
        assert_eq!(verbs(&got), ["ls", "ls", "send", "ls", "wait", "ls", "read"]);
        assert_eq!(got[2], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT}));
        // Both have a line for each, with the whole text.
        let strip = |d: &Dev| -> Vec<Value> {
            let mut lines = records(d);
            lines.iter_mut().for_each(|l| assert!(l.as_object_mut().unwrap().remove("ts").is_some()));
            lines
        };
        let line = |op: &str, text: Value, chat: Value, reply: Value| {
            json!({"caller": ME, "from": ID, "to": OTHER, "app": "claude-desktop", "chat": chat, "op": op, "text": text, "reply": reply,
                "code": 0, "approval": null})
        };
        let (title, none) = (json!(TITLE), Value::Null);
        assert_eq!(strip(&b), [line("send", json!(SECRET), title.clone(), none.clone()), line("read", json!(SECRET), title.clone(), json!(REPLY))]);
        // Here the app goes by the name it was given.
        let typed = |mut l: Value| {
            l["app"] = json!("claude");
            l
        };
        let here = [typed(line("send", json!(SECRET), title, none.clone())), typed(line("read", none.clone(), none, json!(REPLY)))];
        assert_eq!(strip(&a), here);
        assert_eq!(pending(&b), json!({}));
        // The access record there: what was done and what came of it, never the words.
        let log = b.service_log();
        let events: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["op"] == "app_cmd").collect();
        let events: Vec<(Value, Value)> = events.iter().map(|l| (l["verb"].clone(), l["result"].clone())).collect();
        assert_eq!(events, [(json!("send"), json!("ok")), (json!("read"), json!("ok"))]);
        for d in [&a, &b] {
            let log = d.service_log();
            assert!(!log.contains(SECRET) && !log.contains("zqreply"), "{log}");
        }
    }

    #[tokio::test]
    async fn the_send_another_mac_keeps_is_the_callers() {
        let (a, b) = two().await;
        app(&a, there(send(SECRET))).await;
        let kept = &pending(&b)["claude-desktop"];
        assert_eq!((&kept["caller"], &kept["origin"]), (&json!(ME), &json!(ID)));
        // A second one from there waits its turn like one from here.
        let r = app(&a, there(send("two"))).await;
        assert_eq!(r, far(json!({"ok": false, "error": "busy", "code": 11, "detail": "上一句还没取走"})));
    }

    #[tokio::test]
    async fn a_device_that_has_not_logged_in_is_refused() {
        let a = mac(ID, "Mac-A").await;
        let b = mac(OTHER, "Mac-B").await;
        meet(&a, &b);
        let r = app(&a, there(send(SECRET))).await;
        assert_eq!((&r["error"], &r["code"]), (&json!("password_required"), &json!(3)));
        assert!(asked(&b).is_empty());
    }

    #[tokio::test]
    async fn an_old_device_is_told_apart() {
        for said in ["unknown op", "bad request"] {
            let mut b = fake(move |_| Some(err(said)));
            let a = mac(ID, "Mac-A").await;
            knows(&a, &b.key, b.port);
            for mut cmd in [json!({"cmd": "app_ls"}), send(SECRET), wait(), read()] {
                cmd["device"] = json!(OTHER);
                let r = app(&a, cmd).await;
                assert_eq!(r, far(json!({"ok": false, "error": "old", "code": 3, "detail": OLD})));
            }
            let asked: Vec<Value> = all(&mut b.asked).into_iter().filter(|v| v != "ping").collect();
            assert_eq!(asked.len(), 4);
            assert_eq!(asked[1], json!({"op": "app_cmd", "verb": "send", "args": {"app": "claude", "text": SECRET, "chat": CHAT, "caller": ME}}));
            assert_eq!(asked[2], json!({"op": "app_cmd", "verb": "wait", "args": {"app": "claude", "seconds": 20, "caller": ME}}));
        }
    }

    #[tokio::test]
    async fn a_device_that_cannot_be_reached_is_offline() {
        let b = fake(|_| Some(json!({"ok": true})));
        let a = mac(ID, "Mac-A").await;
        knows(&a, &b.key, b.port);
        let mut cmd = send(SECRET);
        cmd["device"] = json!("234567891");
        let r = app(&a, cmd).await;
        assert_eq!(r, json!({"ok": false, "error": "offline", "code": 3, "detail": OFFLINE, "device": "234567891", "device_name": "234567891"}));
        let r = app(&a, json!({"cmd": "app_ls", "device": "nobody"})).await;
        assert_eq!((&r["error"], &r["code"]), (&json!("unknown_device"), &json!(3)));
    }

    #[tokio::test]
    async fn a_far_send_that_is_cut_off_is_unsure_and_goes_once() {
        let mut b = fake(|_| Some(Value::Null));
        let a = mac(ID, "Mac-A").await;
        knows(&a, &b.key, b.port);
        let mut cmd = send(SECRET);
        cmd["device"] = json!(OTHER);
        let r = app(&a, cmd).await;
        assert_eq!(r, far(json!({"ok": false, "error": "unsure", "code": 4, "detail": UNSURE})));
        let got = all(&mut b.asked);
        assert_eq!(got.iter().filter(|v| v["op"] == "app_cmd").count(), 1, "{got:?}");
        let lines = records(&a);
        assert_eq!((lines.len(), &lines[0]["code"], &lines[0]["text"]), (1, &json!(4), &json!(SECRET)));
    }

    #[test]
    fn a_far_answer_is_made_anew() {
        let row = json!({"id": "claude-desktop", "name": "Claude", "running": true, "version": "1", "tested": "2", "confirmEach": false,
            "chat": "c", "minimized": false, "busy": true});
        let mut more = row.clone();
        more["path"] = json!("/x");
        let full = json!({"ok": true, "code": 0, "apps": [more, 1, "x"], "trusted": true, "id": "claude-desktop", "title": "t",
            "wasMinimized": true, "version": "1", "tested": "2", "confirmEach": false, "restored": true, "state": "done", "reply": "r",
            "device": ID, "device_name": "me", "extra": 1, "text": SECRET});
        for (verb, want) in [
            (Verb::Ls, json!({"ok": true, "code": 0, "apps": [row], "trusted": true})),
            (Verb::Send, json!({"ok": true, "code": 0, "id": "claude-desktop", "title": "t", "wasMinimized": true, "version": "1", "tested": "2",
                "confirmEach": false, "restored": true})),
            (Verb::Wait, json!({"ok": true, "code": 0, "state": "done", "restored": true})),
            (Verb::Read, json!({"ok": true, "code": 0, "state": "done", "reply": "r", "restored": true})),
        ] {
            assert_eq!(anew(verb, &full), want, "{verb:?}");
        }
        // Without the thing itself it is no success: a send may have gone all the same.
        for (verb, bad) in [(Verb::Ls, json!({"ok": true, "apps": {}})), (Verb::Send, json!({"ok": true, "title": 1})),
            (Verb::Wait, json!({"ok": true})), (Verb::Read, json!({"ok": true, "state": "done"}))]
        {
            let want = if verb == Verb::Send { fail("unsure", 4, UNSURE) } else { fail("bad_reply", 3, HOST_FAILED) };
            assert_eq!(anew(verb, &bad), want, "{verb:?}");
        }
        let failed = json!({"ok": false, "error": "step", "code": 4, "detail": "核对不过", "step": "send", "result": "无法核实", "check": "unverifiable",
            "pressed": true, "restored": false, "answering": 1, "text": SECRET, "leftOurText": false, "retryable": "no"});
        let want = json!({"ok": false, "error": "step", "code": 4, "detail": "核对不过", "step": "send", "result": "无法核实", "check": "unverifiable",
            "pressed": true, "restored": false, "leftOurText": false});
        assert_eq!(anew(Verb::Send, &failed), want);
        // A code that is not one of the host's, or none: what the service there said, which did nothing.
        for code in [json!(5), json!(7), json!("3"), Value::Null, json!(0)] {
            let r = anew(Verb::Read, &json!({"ok": false, "error": "password required", "code": code}));
            assert_eq!((&r["error"], &r["code"]), (&json!("password_required"), &json!(3)), "{code}");
        }
        let r = anew(Verb::Read, &json!({"ok": false, "error": "a\u{1b}[2J", "code": 14}));
        assert_eq!((&r["error"], &r["code"]), (&json!("failed"), &json!(14)));
        assert_eq!(anew(Verb::Read, &json!({"ok": false, "error": "x", "code": 14, "detail": "a\u{7}b"}))["detail"], Value::Null);
    }
    /// Until `rapp-host app` has had a request with `word` in it.
    async fn until(d: &Dev, word: &str) {
        let path = d.dir.path().join("app-asked");
        let had = async {
            while !std::fs::read_to_string(&path).unwrap_or_default().contains(word) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(SOON, had).await.expect("the host was asked");
    }

    #[tokio::test]
    async fn a_reply_read_is_given_again_for_ten_minutes() {
        let d = mac(ID, "Mac-A").await;
        app(&d, send(SECRET)).await;
        assert_eq!(app(&d, read()).await["reply"], REPLY);
        asked(&d);
        let again = app(&d, read()).await;
        assert_eq!(again, json!({"ok": true, "reply": REPLY, "repeat": true, "code": 0, "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        // In the record it is one more read; in no log.
        let last = records(&d).pop().unwrap();
        let got = (&last["op"], &last["note"], &last["reply"], &last["chat"], &last["text"], &last["code"]);
        assert_eq!(got, (&json!("read"), &json!("repeat"), &json!(REPLY), &json!(TITLE), &Value::Null, &json!(0)));
        assert!(!d.service_log().contains("zqreply"));
        // Ten minutes on, there is nothing to read.
        let mut all: Value = serde_json::from_slice(&std::fs::read(pending_path(&d)).unwrap()).unwrap();
        all["read"]["claude-desktop"]["at"] = json!(now_ms() - 11 * 60_000);
        std::fs::write(pending_path(&d), all.to_string()).unwrap();
        assert_eq!(app(&d, read()).await["code"], 14);
        assert_eq!(kept(&d), json!({}));
    }

    #[tokio::test]
    async fn a_new_send_clears_the_reply_kept() {
        let d = mac(ID, "Mac-A").await;
        app(&d, send(SECRET)).await;
        app(&d, read()).await;
        assert_eq!((&kept(&d)["claude-desktop"]["reply"], &kept(&d)["claude-desktop"]["chat"]), (&json!(REPLY), &json!(TITLE)));
        assert_eq!(mode(&pending_path(&d)), 0o600);
        assert_eq!(app(&d, send("two")).await["ok"], true);
        assert_eq!(kept(&d), json!({}));
        assert_eq!(app(&d, wait()).await["ok"], true);
    }

    /// The answer of the first read is lost on its way back; the second has the same reply.
    #[tokio::test]
    async fn a_far_read_whose_answer_was_lost_is_given_again() {
        let (a, b) = two().await;
        app(&a, there(send(SECRET))).await;
        let (near, gone) = tokio::io::duplex(1 << 16);
        drop(gone);
        let peer = Peer { addr: "10.0.0.2:1".into(), name: None, id: Some(ID.into()), path: "lan", fp: None, guest: false };
        let op = Op::AppCmd { verb: "read".into(), args: json!({"app": "claude", "caller": ME}) };
        let _ = serve(&b.svc.state, Box::new(near), &peer, op).await;
        assert_eq!(pending(&b), json!({}));
        let r = app(&a, there(read())).await;
        assert_eq!(r, far(json!({"ok": true, "reply": REPLY, "repeat": true, "code": 0})));
        let last = records(&a).pop().unwrap();
        assert_eq!((&last["note"], &last["reply"]), (&json!("repeat"), &json!(REPLY)));
    }

    #[test]
    fn a_far_read_without_an_answer_may_have_been_done() {
        assert_eq!(gave_up(Verb::Send, true), unsure());
        assert_eq!(gave_up(Verb::Read, true), fail("unsure", 4, READ_UNSURE));
        for (verb, sent) in [(Verb::Read, false), (Verb::Send, false), (Verb::Ls, true), (Verb::Wait, true)] {
            assert_eq!(gave_up(verb, sent), fail("offline", 3, OFFLINE), "{verb:?}");
        }
    }

    #[tokio::test]
    async fn a_send_without_the_time_to_finish_is_not_begun() {
        let d = mac(ID, "Mac-A").await;
        let args = json!({"app": "claude", "text": SECRET, "chat": CHAT});
        let at = When::by(Instant::now() + SEND_LEAST - Duration::from_secs(1));
        let r = local(&d.svc.state, Verb::Send, &args, &Who::default(), &at).await;
        assert_eq!((&r["error"], &r["code"], &r["detail"]), (&json!("busy"), &json!(11), &json!(LATE)));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        // With a little more it goes, given what is left.
        let at = When::by(Instant::now() + SEND_LEAST + Duration::from_secs(5));
        assert_eq!(local(&d.svc.state, Verb::Send, &args, &Who::default(), &at).await["ok"], true);
        assert_eq!(verbs(&asked(&d)), ["ls", "send"]);
    }

    #[tokio::test]
    async fn a_command_whose_asker_left_before_it_began_is_not_begun() {
        let d = mac(ID, "Mac-A").await;
        // Its asker goes while `ls` takes a second.
        std::fs::write(d.dir.path().join("app-ls.sleep"), "1").unwrap();
        let c = d.client(&[send(SECRET)]).await;
        until(&d, "\"ls\"").await;
        drop(c);
        tokio::time::sleep(Duration::from_millis(2500)).await;
        std::fs::remove_file(d.dir.path().join("app-ls.sleep")).unwrap();
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert_eq!(pending(&d), json!({}));
        assert!(records(&d).is_empty());
        // One that has begun is seen to its end.
        std::fs::write(d.dir.path().join("app-send.sleep"), "1").unwrap();
        let c = d.client(&[send(SECRET)]).await;
        until(&d, "\"send\"").await;
        drop(c);
        let sent = async {
            while pending(&d) == json!({}) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(SOON, sent).await.expect("the send went on");
        assert_eq!(records(&d).len(), 1);
    }

    #[tokio::test]
    async fn only_the_first_line_of_the_host_is_read() {
        let d = mac(ID, "Mac-A").await;
        says_text(&d, "ls", &format!("{}\n{}", apps(), "x".repeat(3 << 20)), 0);
        assert_eq!(app(&d, json!({"cmd": "app_ls"})).await["ok"], true);
        // What came after it was taken all the same: the host could write it all.
        assert_eq!(std::fs::read_to_string(d.dir.path().join("app-ls.cat")).unwrap().trim(), "0");
        says_text(&d, "ls", &format!("{{\"ok\":true,\"apps\":[],\"x\":\"{}\"}}\n", "x".repeat(1 << 20)), 0);
        assert_eq!(app(&d, json!({"cmd": "app_ls"})).await["error"], "host");
    }
}
