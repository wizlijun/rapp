//! `rapp app ls|send|wait|read` at the service (plan 2026-12-13-rapp-app-commands-b-commands, Task 4). On the Mac the app is on
//! each is a run or two of `rapp-host app` ([`local`]): `ls` first tells which app a name means. Another device is asked through
//! `Op::AppCmd` ([`ask`]), and its service does it as if it was typed there ([`serve`]).
//!
//! The Mac keeps the send nobody has read yet, by app, in `local/app-pending.json`: `wait` and `read` go by it, and another send to
//! that app is refused until it is read, or 30 minutes have gone by. The reply read is kept 10 minutes more, for a read whose
//! answer was lost on the way: asked again, it is given again. A send and a read leave one line on each device in
//! `local/app-log/<date>.jsonl`, with the whole text sent and the whole reply; no log, the access record included, has a word of
//! either.
//!
//! When a send, a clear or a key stops with the Host's own words still in the box, the Mac keeps them ([`crate::app_left`]),
//! and gives them to `rapp-host app` with the next send, clear or key of that app (`left`, `leftTitle`): only those words, in
//! that conversation, are the Host's to clear. What the box held goes no further than the record.
//!
//! A key presses delete, enter and esc in the box (at most [`KEYS_MAX`]); one with an enter is a send of what the box holds:
//! the keys before it go first, the box is read (`peek`), the owner is asked with those words, and the enter goes only on
//! exactly them ([`enter_steps`]). The record on the Mac the app is on has what the box held before and after the keys.
//!
//! A send is not made until the owner said yes on the terminal it was typed in, on the device it was typed on ([`nod`]): a card
//! with the whole text, or for the Host an app it had let through. Only the words they said yes to go; without a yes nothing
//! goes, to this device or another.

use crate::forward::{admit, Caller as Asker};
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
use rapp_term::by::Caller;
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
    "chat", "switched", "foreign", "timeout", "unsupported", "host", "unsure", "left", "pending_unreadable", "not_mine", "changed",
];

/// How the owner said yes to a send (Task 5), as the record has it.
const APPROVALS: [&str; 2] = ["trusted", "approved"];

/// What a failure from another device may say besides `ok`, `error` and `code`: words for a person, never the text or the reply.
const WORDS: [&str; 4] = ["detail", "step", "result", "check"];
const FLAGS: [&str; 5] = ["pressed", "answering", "retryable", "restored", "leftOurText"];
/// And the counts it may give: how many keys were pressed before it stopped.
const COUNTS: [&str; 1] = ["keysPressed"];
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
const NO_CHAT: &str = "要给出对话名";
const TOO_LONG: &str = "要发的话太长了";
const BUSY_NOW: &str = "这个 app 正在办别的事，过一会儿再试";
const LATE: &str = "这个 app 前面的事还没办完，等一会儿再发";
const UNKNOWN_CMD: &str = "不认识的命令";
const OLD: &str = "那台设备要先升级 rApp";
const OFFLINE: &str = "连不上那台设备";
const UNKNOWN_DEVICE: &str = "没有这台设备";
const NOT_LOGGED_IN: &str = "还没在 rApp 里登录过那台设备；点开它，输一次它的设备密码（不是开机密码）";
const REFUSED: &str = "那台设备没做这件事";
const NO_CALLER: &str = "要在 rApp 的终端里运行这个命令";
const NOT_RUNNING: &str = "这个 app 没有打开，先打开它再发";
const DENIED: &str = "东家没同意，这句话没发";
const CARDS_OFF: &str = "确认卡片关着，没法请东家点头，这句话没发";
const WAITING: &str = "还在等东家点头，用同样的参数再运行一次接着等";
const OLD_TERM: &str = "这台设备的 rApp 要先升级，才能请东家点头";
const ASKING: &str = "这个终端上还有一张卡在等东家回答";
const BAD_HOLD: &str = "--hold 要在 1 到 600 秒之间";
const NOT_ASKED: &str = "没能请东家点头，这句话没发";
const EXPIRED: &str = "卡片过期了，用同样的参数再运行一次会重新请东家点头";
const VOIDED: &str = "卡片被别的请求替掉了，这句话没发";
const NOT_KEYED: &str = "那台设备只接受你自己配好钥匙的设备发来的话";
const PENDING_UNREADABLE: &str = "待取记录读不出来，先不发";
const INVISIBLE: &str = "这句话里有看不见的控制字符，去掉再发";
/// What `key` says when its keys will not do; and when an enter from another device comes without the words the owner saw.
const BAD_KEYS: &str = "只能按 delete、enter、esc";
const TOO_MANY_KEYS: &str = "一次最多按 20 个键";
const ENTER_LAST: &str = "enter 只能放在最后，只能有一个";
const NO_KEYS: &str = "要写要按的键";
const NO_EXPECT: &str = "按回车要带上东家看过的字";
/// An enter not pressed yet after keys that were: run again as it was, they would be pressed again.
const KEYS_WAITING: &str = "前面的键按过了，回车还在等东家点头。接着等只写 enter 再运行一次";
const KEYS_EXPIRED: &str = "卡片过期了。前面的键按过了，只写 enter 再运行一次会重新请东家点头";
/// What any other failure after them adds.
const KEYS_PRESSED: &str = "前面的键按过了，只写 enter 再运行";

/// What a device not key-trusted is told of a send it asked for: nothing was done.
const NOT_KEY_TRUSTED: &str = "not key-trusted";

/// The most keys one `key` presses, and the ones it may: delete (one character back), enter, esc.
const KEYS_MAX: usize = 20;
const KEY_NAMES: [&str; 3] = ["delete", "enter", "esc"];

/// The commands: the four of the first part; `clear` and `key`; and `peek`, which reads the box for the owner to be asked,
/// between services and of `rapp-host app` only.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Verb {
    Ls,
    Send,
    Wait,
    Read,
    Clear,
    Key,
    Peek,
}

impl Verb {
    /// The one the IPC command `cmd` is.
    fn of_ipc(cmd: &str) -> Option<Verb> {
        Some(match cmd {
            "app_ls" => Verb::Ls,
            "app_send" => Verb::Send,
            "app_wait" => Verb::Wait,
            "app_read" => Verb::Read,
            "app_clear" => Verb::Clear,
            "app_key" => Verb::Key,
            _ => return None,
        })
    }

    /// The one another device asks for, and `rapp-host app` is asked for.
    fn of_word(word: &str) -> Option<Verb> {
        [Verb::Ls, Verb::Send, Verb::Wait, Verb::Read, Verb::Clear, Verb::Key, Verb::Peek].into_iter().find(|v| v.word() == word)
    }

    fn word(self) -> &'static str {
        match self {
            Verb::Ls => "ls",
            Verb::Send => "send",
            Verb::Wait => "wait",
            Verb::Read => "read",
            Verb::Clear => "clear",
            Verb::Key => "key",
            Verb::Peek => "peek",
        }
    }

    /// What it takes, from here or from another device.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Verb::Ls => &[],
            Verb::Send => &["app", "text", "chat"],
            Verb::Wait => &["app", "seconds"],
            Verb::Read => &["app"],
            Verb::Clear => &["app", "chat"],
            Verb::Key => &["app", "chat", "keys", "expect", "thenEnter"],
            Verb::Peek => &["app", "chat"],
        }
    }

    /// What its success says besides `ok` and `code` (and the apps of `ls`).
    fn told(self) -> &'static [&'static str] {
        match self {
            Verb::Ls => &["trusted"],
            Verb::Send => &["id", "title", "wasMinimized", "version", "tested", "confirmEach", "restored"],
            Verb::Wait => &["state", "restored"],
            Verb::Read => &["state", "reply", "restored", "repeat"],
            Verb::Clear => &["title", "already", "chars", "cleared", "restored"],
            Verb::Key => &["title", "keysPressed", "boxChars", "boxMine", "boxChanged", "sent", "wasMinimized", "restored"],
            Verb::Peek => &["title", "box", "boxMine", "restored"],
        }
    }

    /// Whether the success `r` has what it is for.
    fn whole(self, r: &Value) -> bool {
        match self {
            Verb::Ls => r["apps"].is_array(),
            Verb::Send => r["title"].is_string(),
            Verb::Wait => r["state"].is_string(),
            Verb::Read => r["reply"].is_string(),
            Verb::Clear => r["title"].is_string(),
            Verb::Key => r["keysPressed"].is_number(),
            Verb::Peek => r["box"].is_string(),
        }
    }

    /// Whether it leaves a line in the record: one that sends words, takes them or changes the box.
    fn recorded(self) -> bool {
        matches!(self, Verb::Send | Verb::Read | Verb::Clear | Verb::Key)
    }
}

/// The keys `keys` of a `key`: 1 to [`KEYS_MAX`] of [`KEY_NAMES`], an enter last and only once; or the usage failure that says
/// what is wrong with them.
fn keys_of(keys: &Value) -> Result<Vec<String>, Value> {
    let Some(all) = keys.as_array().filter(|k| !k.is_empty()) else { return Err(fail("usage", 2, NO_KEYS)) };
    if all.len() > KEYS_MAX {
        return Err(fail("usage", 2, TOO_MANY_KEYS));
    }
    let named = |k: &Value| k.as_str().filter(|k| KEY_NAMES.contains(k)).map(String::from);
    let Some(keys) = all.iter().map(named).collect::<Option<Vec<String>>>() else { return Err(fail("usage", 2, BAD_KEYS)) };
    if keys[..keys.len() - 1].iter().any(|k| k == "enter") {
        return Err(fail("usage", 2, ENTER_LAST));
    }
    Ok(keys)
}

/// Whether `verb` with `keys` may send words to the app: a send, or a key with `enter` among its keys. Without a proper
/// answer to one, nobody knows whether they went.
fn may_send(verb: Verb, keys: &Value) -> bool {
    match verb {
        Verb::Send => true,
        Verb::Key => keys.as_array().is_some_and(|k| k.iter().any(|k| k == "enter")),
        _ => false,
    }
}

/// Who asked: the terminal (`term:pty:<key>`) and the device it is on; and how the owner said yes, as the device it was typed on
/// says. `asks`: this is that device, where the owner is asked before a send ([`nod`]).
#[derive(Clone, Debug, Default)]
pub(crate) struct Who {
    caller: Option<String>,
    from: Option<String>,
    approval: Option<String>,
    asks: bool,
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
    /// How the owner said yes here ([`nod`]).
    approval: Option<&'static str>,
    /// The keys of a `key`; and what the box held before and after them, on the Mac the app is on.
    keys: Option<Vec<String>>,
    before: Option<String>,
    after: Option<String>,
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

/// IPC `app_ls`, `app_send`, `app_wait`, `app_read`, `app_clear` and `app_key`: on this device, or the one `device` names.
/// Every answer has the id of the device it is about as `device`, and for another one `device_name`, what that is called here.
/// Once `left` completes (its asker is gone), what has not begun is not begun; what has is seen to its end.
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
    let who = Who { caller: term_id(&cmd["caller"]).map(Into::into), from: own.clone(), approval: None, asks: true };
    // A send (and a key's enter) is asked of the owner on the terminal it was typed in, for as long as it says; a clear and a
    // key are the Host's, and come from a terminal too.
    let refused = match verb {
        Verb::Send | Verb::Clear | Verb::Key if who.caller.is_none() => Some(fail("no_caller", 5, NO_CALLER)),
        Verb::Send | Verb::Key if !hold_ok(&cmd["hold"]) => Some(fail("usage", 2, BAD_HOLD)),
        // Keys that will not do are refused before anything is asked, here or there.
        Verb::Key => keys_of(&cmd["keys"]).err(),
        _ => None,
    };
    let mut v = match (target(state, &cmd["device"]), refused) {
        (Err(_), _) => fail("unknown_device", 3, UNKNOWN_DEVICE),
        (Ok(None), Some(r)) => r,
        (Ok(None), None) => local(state, verb, cmd, &who, at).await,
        (Ok(Some((id, name))), refused) => {
            let mut v = match refused {
                Some(r) => r,
                None => ask(state, (&id, &name), verb, cmd, &who, at).await,
            };
            (v["device"], v["device_name"]) = (json!(id), json!(name));
            return bare(v);
        }
    };
    v["device"] = json!(own);
    bare(v)
}

/// The answer `v` without the words a clear cleared: they are for the records, here and on the device that cleared them.
fn bare(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("cleared");
    }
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
/// A send, a read, a clear and a key leave their line in the record. What the box held at the end has been kept by then
/// ([`crate::app_left`]), and goes no further.
pub(crate) async fn local(state: &Arc<State>, verb: Verb, args: &Value, who: &Who, at: &When) -> Value {
    let mut said = Said::default();
    let mut r = done(state, verb, args, who, at, &mut said).await;
    if verb.recorded() {
        let own = state.cfg.lock().unwrap().id.clone();
        record(state, verb, who, own.as_deref(), &said, &r);
    }
    if let Some(o) = r.as_object_mut() {
        o.remove("boxEnd");
        o.remove("boxLeft");
        // What the box held before and after the keys is the record's; a peek's box is for the card of the device that asked.
        if verb == Verb::Key {
            o.remove("box");
            o.remove("boxBefore");
        }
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
    let chat = args["chat"].as_str();
    if matches!(verb, Verb::Clear | Verb::Key | Verb::Peek) && chat.is_none() {
        return fail("usage", 2, NO_CHAT);
    }
    let keys = match verb {
        Verb::Key => match keys_of(&args["keys"]) {
            Ok(keys) => keys,
            Err(r) => return r,
        },
        _ => Vec::new(),
    };
    let enter = keys.last().is_some_and(|k| k == "enter");
    // From another device an enter comes with the words the owner was asked about there, or it is not pressed.
    if enter && !who.asks && !args["expect"].is_string() {
        return fail("usage", 2, NO_EXPECT);
    }
    if verb == Verb::Key {
        said.keys = Some(keys.clone());
    }
    let apps = ls().await;
    if apps["ok"] != true {
        return apps;
    }
    let Some(id) = find(&apps, name) else { return fail("no_app", 12, NO_APP) };
    said.app = Some(id.clone());
    if verb == Verb::Send && who.asks {
        // A reply still to be taken: the send would not go, so nobody is asked for it. send() checks again after the card.
        if let Some(r) = not_taken(state, &id) {
            return r;
        }
        let here = (who.from.clone().unwrap_or_default(), state.cfg.lock().unwrap().name.clone());
        match nod(state, (&here.0, &here.1), row(&apps, &id), args, who).await {
            Ok(approval) => said.approval = Some(approval),
            Err(r) => return r,
        }
    }
    match (verb, words, chat) {
        (Verb::Send, Some((text, chat)), _) => send(state, &id, (text, chat), who, at, said).await,
        (Verb::Wait, ..) => wait(state, &id, &args["seconds"], at).await,
        (Verb::Clear, _, Some(chat)) => clear(state, &id, chat, who, at, said).await,
        // Typed here with an enter: the owner is asked here with what the box holds before it is pressed.
        (Verb::Key, _, Some(chat)) if enter && who.asks => enter_here(state, (&id, chat), row(&apps, &id), args, who, at, said).await,
        (Verb::Key, _, Some(chat)) => {
            let step = match who.asks {
                true => json!({"chat": chat, "keys": keys}),
                false => json!({"chat": chat, "keys": keys, "expect": args["expect"], "thenEnter": args["thenEnter"]}),
            };
            key(state, &id, &step, who, at, said).await
        }
        (Verb::Peek, _, Some(chat)) => peek(state, &id, chat, at).await,
        _ => read(state, &id, at, said).await,
    }
}

/// The send of `text` to `chat` in the app `id`, unless one is still to be read; kept to be waited for and read.
async fn send(state: &State, id: &str, (text, chat): (&str, &str), who: &Who, at: &When, said: &mut Said) -> Value {
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    if let Some(r) = not_taken(state, id) {
        return r;
    }
    // Not begun when it could not be seen to its end: the answer would have to be "unsure".
    if at.left().is_some_and(|left| left < SEND_LEAST) {
        return fail("busy", 11, LATE);
    }
    // The reply read before is to another send: once this one may have gone, it is not given again, whatever comes of it.
    keep(state, |all| {
        all.read.remove(id);
    });
    let req = with_left(state, id, json!({"verb": "send", "app": id, "text": text, "chat": chat}));
    let r = ran(state, Verb::Send, req, SEND_WAIT, at).await;
    settle_left(state, id, &r, who.caller.as_deref());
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
        });
    }
    r
}

/// The clear of what the Host left in the box of the app `id`, in `chat`: `rapp-host app` clears only those words, as kept
/// here; what the box holds after is kept in their place. The record has the words cleared.
async fn clear(state: &State, id: &str, chat: &str, who: &Who, at: &When, said: &mut Said) -> Value {
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    if at.left().is_some_and(|left| left < SEND_LEAST) {
        return fail("busy", 11, LATE);
    }
    let req = with_left(state, id, json!({"verb": "clear", "app": id, "chat": chat}));
    let r = ran(state, Verb::Clear, req, SEND_WAIT, at).await;
    settle_left(state, id, &r, who.caller.as_deref());
    said.chat = Some(r["title"].as_str().unwrap_or(chat).into());
    said.text = r["cleared"].as_str().filter(|_| r["ok"] == true).map(Into::into);
    r
}

/// Why nothing may be sent to the app `id` now: a send nobody has read yet, or a record of them that cannot be read, which
/// may hold one.
fn not_taken(state: &State, id: &str) -> Option<Value> {
    let now = now_ms();
    match keep_strict(state, |all| all.sent.get(id).is_some_and(|p| now - p.at < PENDING_FOR)) {
        None => Some(fail("pending_unreadable", 3, PENDING_UNREADABLE)),
        Some(true) => Some(fail("busy", 11, NOT_TAKEN)),
        Some(false) => None,
    }
}

/// One run of the keys of `args` (`keys`, `chat`; `expect` with an enter; `thenEnter`: an enter is to follow) in the app
/// `id`. With an enter, or one to follow, not while a send is still to be read. What the box holds after is kept in place of
/// what the Host left; the record has the keys and the box before and after them. An enter that sent the words is a send:
/// kept to be waited for and read.
async fn key(state: &State, id: &str, args: &Value, who: &Who, at: &When, said: &mut Said) -> Value {
    let chat = args["chat"].as_str().unwrap_or_default();
    let keys = &args["keys"];
    let enter = may_send(Verb::Key, keys);
    let expect = args["expect"].as_str().filter(|_| enter);
    let then = !enter && args["thenEnter"] == true;
    (said.keys, said.chat) = (serde_json::from_value(keys.clone()).ok(), Some(chat.into()));
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    if enter || then {
        if let Some(r) = not_taken(state, id) {
            return r;
        }
    }
    if at.left().is_some_and(|left| left < SEND_LEAST) {
        return fail("busy", 11, LATE);
    }
    if enter {
        // As for a send: once the words may have gone, the reply read before is not given again.
        keep(state, |all| {
            all.read.remove(id);
        });
    }
    let mut req = json!({"verb": "key", "app": id, "chat": chat, "keys": keys});
    if let Some(expect) = expect {
        req["expect"] = json!(expect);
    }
    if then {
        req["thenEnter"] = json!(true);
    }
    let r = ran(state, Verb::Key, with_left(state, id, req), SEND_WAIT, at).await;
    settle_left(state, id, &r, who.caller.as_deref());
    let title = r["title"].as_str();
    said.chat = Some(title.unwrap_or(chat).into());
    (said.before, said.after) = (r["boxBefore"].as_str().map(Into::into), r["box"].as_str().map(Into::into));
    if let (Some(text), Some(title)) = (expect, title.filter(|_| r["ok"] == true && r["sent"] == true)) {
        said.text = Some(text.into());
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
        });
    }
    r
}

/// The box of the app `id` in `chat` read, for the owner to be asked before an enter: only the Host's words are given; none
/// while a send is still to be read. Nothing is pressed, and nothing is begun.
async fn peek(state: &State, id: &str, chat: &str, at: &When) -> Value {
    let Some(_one) = one_at_a_time(state, id, at).await else { return fail("busy", 11, BUSY_NOW) };
    if let Some(r) = not_taken(state, id) {
        return r;
    }
    let kept = crate::app_left::get(&state.home, id, now_ms());
    let mut req = json!({"verb": "peek", "app": id, "chat": chat});
    if let Some(l) = &kept {
        (req["left"], req["leftTitle"]) = (json!(l.text), json!(l.title));
    }
    let r = ran(state, Verb::Peek, req, SEND_WAIT, at).await;
    // What it read is the Host's still, as the terminal that left it.
    settle_left(state, id, &r, kept.as_ref().and_then(|l| l.caller.as_deref()));
    r
}

/// A key with an enter, of the device `device` (its id, and what it is called here), for the app `app` (its row of `ls`):
/// the keys before the enter (`thenEnter`), then the box read (`peek`), then the owner asked here with what it holds ([`nod`]),
/// then the enter on exactly those words (`expect`). `step` does one of them, here or there; the enter's has how the owner
/// said yes (`approval`). The answer of the step that stopped, or of the enter; how the owner said yes; the words, once sent.
async fn enter_steps<S, F>(state: &Arc<State>, (device, called): (&str, &str), app: &Value, cmd: &Value, who: &Who,
                           mut step: S) -> (Value, Option<&'static str>, Option<String>)
where
    S: FnMut(Verb, Value) -> F,
    F: Future<Output = Value>,
{
    if app["running"] == false {
        return (fail("not_running", 1, NOT_RUNNING), None, None);
    }
    let keys = keys_of(&cmd["keys"]).unwrap_or_default();
    let before = keys.split_last().map_or(&[][..], |(_, before)| before);
    // How many keys were pressed before the enter; none, when there were none to press.
    let mut pressed = None;
    if !before.is_empty() {
        let r = step(Verb::Key, json!({"keys": before, "thenEnter": true})).await;
        if r["ok"] != true {
            return (r, None, None);
        }
        pressed = Some(r["keysPressed"].as_u64().unwrap_or(before.len() as u64));
    }
    let r = step(Verb::Peek, json!({})).await;
    if r["ok"] != true {
        return (after_keys(r, pressed), None, None);
    }
    let Some(words) = r["box"].as_str().filter(|b| !b.is_empty()).map(String::from) else {
        return (after_keys(fail("bad_reply", 3, HOST_FAILED), pressed), None, None);
    };
    let approval = match nod(state, (device, called), app, &json!({"text": words, "chat": cmd["chat"], "hold": cmd["hold"]}), who).await {
        Ok(approval) => approval,
        Err(mut r) => {
            // Run again as it was, the keys before would be pressed again.
            match r["error"].as_str() {
                Some("waiting") if pressed.is_some() => r["detail"] = json!(KEYS_WAITING),
                Some("expired") if pressed.is_some() => r["detail"] = json!(KEYS_EXPIRED),
                _ => {}
            }
            return (after_keys(r, pressed), None, None);
        }
    };
    let r = step(Verb::Key, json!({"keys": ["enter"], "expect": words, "approval": approval})).await;
    let sent = (r["ok"] == true && r["sent"] == true).then_some(words);
    let r = if r["ok"] == true { r } else { after_keys(r, pressed) };
    (r, Some(approval), sent)
}

/// The failure `r` after `pressed` keys before an enter (none: there were none): it counts them too, and says that the enter
/// alone is what runs again, unless it says so already or the enter may have gone (4: nothing is to run again).
fn after_keys(mut r: Value, pressed: Option<u64>) -> Value {
    let Some(pressed) = pressed else { return r };
    r["keysPressed"] = json!(pressed + r["keysPressed"].as_u64().unwrap_or_default());
    let detail = r["detail"].as_str().unwrap_or_default();
    if r["code"] != UNSURE_CODE && r["pressed"] != true && !detail.contains("前面的键按过了") {
        r["detail"] = json!(if detail.is_empty() { KEYS_PRESSED.into() } else { format!("{detail}。{KEYS_PRESSED}") });
    }
    r
}

/// [`enter_steps`] for the app `id` of this Mac in `chat`, typed here; each step done here, none in the record of its own. The
/// line of the command has what the box held before the first key and after the last.
async fn enter_here(state: &Arc<State>, (id, chat): (&str, &str), app: &Value, args: &Value, who: &Who, at: &When,
                    said: &mut Said) -> Value {
    let here = (who.from.clone().unwrap_or_default(), state.cfg.lock().unwrap().name.clone());
    let seen: Mutex<(Option<String>, Option<String>)> = Mutex::new((None, None));
    let step = |verb: Verb, mut a: Value| {
        let seen = &seen;
        async move {
            if verb == Verb::Peek {
                return peek(state, id, chat, at).await;
            }
            a["chat"] = json!(chat);
            let mut s = Said::default();
            let r = key(state, id, &a, who, at, &mut s).await;
            let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
            if seen.0.is_none() {
                seen.0 = s.before;
            }
            if s.after.is_some() {
                seen.1 = s.after;
            }
            r
        }
    };
    let (r, approval, sent) = enter_steps(state, (&here.0, &here.1), app, args, who, step).await;
    (said.before, said.after) = seen.into_inner().unwrap_or_else(|e| e.into_inner());
    (said.approval, said.text) = (approval, sent);
    said.chat = Some(r["title"].as_str().unwrap_or(chat).into());
    r
}

/// `request` for `rapp-host app` with what the Host left in the box of the app `id`, when that is kept here.
fn with_left(state: &State, id: &str, mut request: Value) -> Value {
    if let Some(l) = crate::app_left::get(&state.home, id, now_ms()) {
        (request["left"], request["leftTitle"]) = (json!(l.text), json!(l.title));
    }
    request
}

/// What is kept of the box of the app `id` made to agree with the reply `r` of `rapp-host app` to `caller`'s command; one
/// that cannot be written is a warning without the path.
fn settle_left(state: &State, id: &str, r: &Value, caller: Option<&str>) {
    if crate::app_left::settle(&state.home, id, r, caller, now_ms()).is_err() {
        state.log.event(Lvl::Warn, "app_left_failed", json!({}));
    }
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

/// The turn of the app `id` on this device for a send, a read or a clear, waited for until the deadline of `at` at most; none
/// when that came first.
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
    kept_with(state, false, change).unwrap_or_else(|change| change(&mut Store::default()))
}

/// [`keep`], but a file there that cannot be read is none of it: nothing is changed, and none is given back.
fn keep_strict<T>(state: &State, change: impl FnOnce(&mut Store) -> T) -> Option<T> {
    kept_with(state, true, change).ok()
}

/// [`keep`]; `strict`: a file there that cannot be read gives `change` back, not run.
fn kept_with<T, F: FnOnce(&mut Store) -> T>(state: &State, strict: bool, change: F) -> Result<T, F> {
    static FILE: Mutex<()> = Mutex::new(());
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = state.home.join(PENDING_FILE);
    let mut all: Store = match rapp_net::config::read_json(&path) {
        Ok(read) => read.unwrap_or_default(),
        Err(_) if strict => return Err(change),
        Err(_) => Store::default(),
    };
    let before = all.clone();
    let now = now_ms();
    all.read.retain(|_, k| now - k.at < KEPT_FOR);
    let r = change(&mut all);
    if all != before && rapp_net::config::write_json(&path, &all).is_err() {
        state.log.event(Lvl::Warn, "app_pending_failed", json!({}));
    }
    Ok(r)
}

/// The reply of `rapp-host app` to `request` for `verb`, with its exit code as `code`; given `wait`, and no later than the deadline
/// of `at`. Once it has a send (or an enter, [`may_send`]), anything but a proper reply may have come after the button: that
/// one is "unsure". Anything but `ls` and `peek` cannot be called back once it is begun.
async fn ran(state: &State, verb: Verb, request: Value, wait: Duration, at: &When) -> Value {
    let wait = at.left().map_or(wait, |left| wait.min(left));
    // A list and a peek change nothing: an asker that goes takes the rest with it.
    if !matches!(verb, Verb::Ls | Verb::Peek) {
        at.start();
    }
    let sends = may_send(verb, &request["keys"]);
    let why = match run_app(state, &request, wait).await {
        Ok((v, exit)) => match shaped(verb, v, exit) {
            Some(v) => return v,
            None => "reply",
        },
        Err(e) if e.is::<NotStarted>() => "start",
        Err(_) => "none",
    };
    state.log.event(Lvl::Warn, "app_host_failed", json!({"verb": verb.word(), "why": why}));
    match (sends, why) {
        (true, "reply" | "none") => unsure(),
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

/// What serve has for an ask besides the time a person has (`hold`): finding the terminal and putting the card up.
const ASK_MORE: Duration = Duration::from_secs(20);
/// What `--hold` is when not given, and the seconds it may be: as for `rapp term send`.
const HOLD: u64 = 100;
const HOLDS: std::ops::RangeInclusive<u64> = 1..=600;
/// How long serve has to say what the caller's terminal is called.
const LOOK_WAIT: Duration = Duration::from_secs(20);
/// What the card calls a caller whose name could not be had.
const SOME_TERM: &str = "一个终端";
/// The card's title (`{who} 要往 {device} 的 {app}（对话「{chat}」）发一句话`) as a code, for the apps to say in their
/// language (i18n spec §2.3): by name, by the Host, by [SOME_TERM].
const TITLE_CODE: &str = "gate_ask_send";
const TITLE_CODE_HOST: &str = "gate_ask_send_host";
const TITLE_CODE_SOME: &str = "gate_ask_send_some";

/// Whether `hold` is none, or whole seconds in [`HOLDS`]: one that is not is refused, not made to fit.
fn hold_ok(hold: &Value) -> bool {
    hold.is_null() || hold.as_u64().is_some_and(|h| HOLDS.contains(&h))
}

/// The row of the app `id` in the reply `ls` of `rapp-host app`; null when it has none.
fn row<'a>(ls: &'a Value, id: &str) -> &'a Value {
    ls["apps"].as_array().and_then(|a| a.iter().find(|r| r["id"] == id)).unwrap_or(&Value::Null)
}

/// Whether the owner lets the send `args` (`text` to `chat`, `hold`) go to the app `app` (its row of `ls`) of the device
/// `device` (its id, and what it is called here), asked on the caller's terminal here: how they said yes (`trusted`: serve says
/// the Host had it let through, and no card was put up; `approved`), or why it is not to go. An app not running is not asked about. A
/// grant card unless the app wants each send confirmed. Nothing here is begun: an asker that goes takes the card with it.
async fn nod(state: &Arc<State>, (device, called): (&str, &str), app: &Value, args: &Value, who: &Who) -> Result<&'static str, Value> {
    if app["running"] == false {
        return Err(fail("not_running", 1, NOT_RUNNING));
    }
    // What no card takes, as serve has it; not one byte cut off.
    if args["text"].as_str().is_some_and(|t| t.len() > rapp_term::serve::gate::ASK_MAX) {
        return Err(fail("too_long", 2, TOO_LONG));
    }
    // What the owner would not see on the card is not to be sent.
    if args["text"].as_str().is_some_and(unseen) {
        return Err(fail("refused", 2, INVISIBLE));
    }
    let (Some(term), Some(here)) = (who.caller.as_deref(), who.from.as_deref()) else { return Err(fail("no_caller", 5, NO_CALLER)) };
    let id = app["id"].as_str().unwrap_or_default();
    let grant = app["confirmEach"] == false;
    let (name, host) = called_here(state, term).await;
    let (app_name, chat) = (app["name"].as_str().unwrap_or(id), args["chat"].as_str().unwrap_or_default());
    let title = format!("{} 要往 {called} 的 {app_name}（对话「{chat}」）发一句话", if host { "Host" } else { name.as_deref().unwrap_or(SOME_TERM) });
    let (title_code, title_args) = match (host, &name) {
        (true, _) => (TITLE_CODE_HOST, json!({"device": called, "app": app_name, "chat": chat})),
        (false, Some(n)) => (TITLE_CODE, json!({"who": n, "device": called, "app": app_name, "chat": chat})),
        (false, None) => (TITLE_CODE_SOME, json!({"device": called, "app": app_name, "chat": chat})),
    };
    let hold = args["hold"].as_u64().unwrap_or(HOLD);
    let req = json!({
        "op": "ask", "here": here, "caller": Caller { dev: here.into(), term: term.into() }, "key": format!("app:{device}/{id}"),
        "grant": grant, "title": title, "title_code": title_code, "title_args": title_args, "allow": if grant { "允许使用" } else { "允许发送" }, "text": args["text"], "hold": hold,
    });
    // Serve's own answer: nothing but its yes is one.
    let r = match crate::term::allowed(state) {
        Ok(_) => crate::term::ask_for(state, &req, Duration::from_secs(hold) + ASK_MORE).await.unwrap_or_else(|_| json!({"error": "unasked"})),
        Err(_) => json!({"error": "off"}),
    };
    if r.as_object().and_then(|o| o.get("ok")) == Some(&json!(true)) {
        // Serve says so when no card was put up: the Host had the app let through.
        return Ok(if r["trusted"] == true { "trusted" } else { "approved" });
    }
    Err(match r["error"].as_str() {
        Some("denied") if r["why"] == "off" => fail("denied", 6, CARDS_OFF),
        // Nobody said no: its time ran out (run again, a new card), or another ask took its place.
        Some("denied") if r["why"] == "expired" => fail("expired", 7, EXPIRED),
        Some("denied") if r["why"] == "void" => fail("void", 3, VOIDED),
        Some("denied") => match r["said"].as_str().map(|s| s.trim()).filter(|s| plain(s, 500)) {
            Some(said) => fail("denied", 6, &format!("{DENIED}：{said}")),
            None => fail("denied", 6, DENIED),
        },
        Some("waiting") => fail("waiting", 7, WAITING),
        Some("too long") => fail("too_long", 2, TOO_LONG),
        Some("bad request" | "unknown op") => fail("not_asked", 3, OLD_TERM),
        // A card already waits on this terminal: busy, as with any one at a time.
        Some("asking") => fail("asking", 11, ASKING),
        _ => fail("not_asked", 3, NOT_ASKED),
    })
}

/// What the terminal `term` of this device is called, and whether it is the Host's, for the card's title only; none ([`SOME_TERM`]), not
/// the Host, when that cannot be told.
async fn called_here(state: &Arc<State>, term: &str) -> (Option<String>, bool) {
    let r = timeout(LOOK_WAIT, crate::term::local(state, &json!({"op": "told"}), LOOK_WAIT)).await.unwrap_or_default();
    let found = r["terms"].as_array().and_then(|all| all.iter().find(|t| t["id"] == term));
    let name = found.and_then(|t| t["name"].as_str()).filter(|n| plain(n, 200)).map(String::from);
    (name, found.is_some_and(|t| t["host_agent"] == true))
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
        "op": verb.word(), "text": said.text, "reply": said.reply, "code": r["code"],
        "approval": said.approval.or(who.approval.as_deref()),
    });
    if let Some(note) = said.note {
        line["note"] = json!(note);
    }
    if let Some(keys) = &said.keys {
        line["keys"] = json!(keys);
    }
    for (k, v) in [("before", &said.before), ("after", &said.after)] {
        if let Some(v) = v {
            line[k] = json!(v);
        }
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

/// `cmd` for the device `id` (called `name` here), from `who` here: its answer made anew. A send goes there once the owner
/// said yes here ([`nod`]), and only once; one whose answer does not come is "unsure". A send and a read leave their line in
/// the record here too.
async fn ask(state: &Arc<State>, (id, name): (&str, &str), verb: Verb, cmd: &Value, who: &Who, at: &When) -> Value {
    let mut said = Said { app: cmd["app"].as_str().map(Into::into), ..Said::default() };
    let mut who = who.clone();
    let r = match verb {
        Verb::Send => match nod_there(state, (id, name), cmd, &who, at).await {
            Ok(approval) => {
                (said.approval, who.approval) = (Some(approval), Some(approval.into()));
                once(state, id, verb, cmd, &who, at).await
            }
            Err(r) => r,
        },
        Verb::Key if may_send(verb, &cmd["keys"]) => {
            let (r, approval, sent) = enter_there(state, (id, name), cmd, &who, at).await;
            (said.approval, who.approval, said.text) = (approval, approval.map(Into::into), sent);
            r
        }
        _ => once(state, id, verb, cmd, &who, at).await,
    };
    if verb.recorded() {
        said.reply = r["reply"].as_str().map(Into::into);
        said.note = (r["repeat"] == true).then_some("repeat");
        match verb {
            Verb::Send => said.text = cmd["text"].as_str().map(Into::into),
            // What was cleared there, which comes here for this record only.
            Verb::Clear => said.text = r["cleared"].as_str().filter(|_| r["ok"] == true).map(Into::into),
            _ => {}
        }
        if verb == Verb::Key {
            said.keys = keys_of(&cmd["keys"]).ok();
        }
        if matches!(verb, Verb::Send | Verb::Clear | Verb::Key) {
            said.chat = r["title"].as_str().or(cmd["chat"].as_str()).map(Into::into);
        }
        record(state, verb, &who, Some(id), &said, &r);
    }
    r
}

/// The list of the device `id` (called `name` here), then the owner asked here ([`nod`]) for the send `cmd` to the app it
/// names there: how they said yes, or why it is not to go. A list whose answer was lost did nothing.
async fn nod_there(state: &Arc<State>, (id, name): (&str, &str), cmd: &Value, who: &Who, at: &When) -> Result<&'static str, Value> {
    if !cmd["app"].as_str().is_some_and(|a| !a.is_empty()) {
        return Err(fail("usage", 2, NO_APP_GIVEN));
    }
    if !cmd["text"].is_string() || !cmd["chat"].is_string() {
        return Err(fail("usage", 2, NO_TEXT));
    }
    let (apps, app) = found_there(state, id, cmd, who, at).await?;
    nod(state, (id, name), row(&apps, &app), cmd, who).await
}

/// The list of the device `id`, and the id of the app `cmd` names in it; or why there is none. A list whose answer was lost
/// did nothing.
async fn found_there(state: &Arc<State>, id: &str, cmd: &Value, who: &Who, at: &When) -> Result<(Value, String), Value> {
    let Some(query) = cmd["app"].as_str().filter(|a| !a.is_empty()) else { return Err(fail("usage", 2, NO_APP_GIVEN)) };
    let apps = once(state, id, Verb::Ls, &json!({}), who, at).await;
    if apps["ok"] != true {
        return Err(if apps["code"] == UNSURE_CODE { fail("offline", 3, OFFLINE) } else { apps });
    }
    let Some(app) = find(&apps, query) else { return Err(fail("no_app", 12, NO_APP)) };
    Ok((apps, app))
}

/// [`enter_steps`] for the key `cmd` with an enter, to the device `id` (called `name` here): the app found in its list, each
/// step a command there, the enter with how the owner said yes here.
async fn enter_there(state: &Arc<State>, (id, name): (&str, &str), cmd: &Value, who: &Who, at: &When)
                     -> (Value, Option<&'static str>, Option<String>) {
    if !cmd["app"].as_str().is_some_and(|a| !a.is_empty()) {
        return (fail("usage", 2, NO_APP_GIVEN), None, None);
    }
    if !cmd["chat"].is_string() {
        return (fail("usage", 2, NO_CHAT), None, None);
    }
    let (apps, app) = match found_there(state, id, cmd, who, at).await {
        Ok(found) => found,
        Err(r) => return (r, None, None),
    };
    let step = |verb: Verb, a: Value| {
        let mut c = json!({"app": cmd["app"], "chat": cmd["chat"]});
        for (k, v) in a.as_object().into_iter().flatten() {
            c[k] = v.clone();
        }
        let mut who = who.clone();
        if let Some(approval) = a["approval"].as_str() {
            who.approval = Some(approval.into());
        }
        async move { once(state, id, verb, &c, &who, at).await }
    };
    enter_steps(state, (id, name), row(&apps, &app), cmd, who, step).await
}

/// `cmd` for the device `id`, from `who` here, once: its answer made anew.
async fn once(state: &Arc<State>, id: &str, verb: Verb, cmd: &Value, who: &Who, at: &When) -> Value {
    let sends = may_send(verb, &cmd["keys"]);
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
    if !serde_json::to_string(&op).is_ok_and(|l| l.len() <= MAX_LINE) {
        return fail("too_long", 2, TOO_LONG);
    }
    match timeout(PING_WAIT + reply_wait(&op) + SPARE, there(state, id, &op, &sent, at)).await {
        Ok(Ok(r)) => anew(verb, &cmd["keys"], &r),
        Ok(Err(r)) => r,
        Err(_) => gave_up(verb, sends, sent.load(Ordering::Relaxed)),
    }
}

/// The answer when no reply to `verb` came in time; `sends`: it may send words ([`may_send`]); `sent`: the request may have
/// got there. A send (or an enter) may have gone; a read may have been done there, and then its reply is kept there for a
/// second read.
fn gave_up(verb: Verb, sends: bool, sent: bool) -> Value {
    match (verb, sends, sent) {
        (_, true, true) => unsure(),
        (Verb::Read, _, true) => fail("unsure", UNSURE_CODE, READ_UNSURE),
        _ => fail("offline", 3, OFFLINE),
    }
}

/// The reply of the device `id` to `op`, `ok` or not; the error is the answer when there is none. Until it is here, `sent` says
/// whether `op` may have got there. From then on it is begun (`at`), unless it is a list, which changes nothing: the send it
/// may come before is not begun until the owner said yes. Nor is a peek, which only reads the box for the owner to be asked.
async fn there(state: &State, id: &str, op: &Op, sent: &AtomicBool, at: &When) -> Result<Value, Value> {
    if op.once() {
        // It goes out once only, so the way is found first, for what may go again.
        let pong = timeout(PING_WAIT, crate::pipe::request(state, id, &Op::Ping)).await.map_err(|_| fail("offline", 3, OFFLINE))?;
        let pong = pong.map_err(unasked)?;
        if pong["ok"] != true {
            return Ok(pong);
        }
    }
    if !matches!(op, Op::AppCmd { verb, .. } if verb == Verb::Ls.word() || verb == Verb::Peek.word()) {
        at.start();
    }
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

/// Whether `text` has what nobody sees on a card: a control character but a new line (`\n`, `\r\n`) or a tab, or a format
/// character (Unicode Cf: bidi controls, zero-width ones and the like) but the soft hyphen.
fn unseen(text: &str) -> bool {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let bad = match c {
            '\n' | '\t' | '\u{AD}' => false,
            '\r' => chars.peek() != Some(&'\n'),
            c => c.is_control() || format_char(c),
        };
        if bad {
            return true;
        }
    }
    false
}

/// Whether `c` is a format character (Unicode 16, general category Cf).
fn format_char(c: char) -> bool {
    matches!(u32::from(c),
        0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890..=0x891 | 0x8E2 | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Whether `s` may go to a person as one of the words of a failure: no control character, no longer than `max` characters.
fn plain(s: &str, max: usize) -> bool {
    !s.is_empty() && !s.contains(char::is_control) && s.chars().count() <= max
}

/// The reply `r` of another device to `verb` with `keys` with nothing but what this one knows of it. A success without what it
/// is for is none: a send (or an enter, [`may_send`]) may have gone all the same. A refusal without a code of the host's is the
/// service's there, which did nothing.
fn anew(verb: Verb, keys: &Value, r: &Value) -> Value {
    let sends = may_send(verb, keys);
    if r["ok"] != true {
        if matches!(r["error"].as_str(), Some("unknown op" | "bad request")) {
            return fail("old", 3, OLD);
        }
        if r["error"] == NOT_KEY_TRUSTED {
            return fail("not_key_trusted", 3, NOT_KEYED);
        }
        let error = r["error"].as_str().filter(|e| plain(e, 64)).map_or("failed".into(), snake);
        let code = r["code"].as_i64().filter(|c| *c != 0 && (HOST_CODES.contains(c) || *c == UNSURE_CODE));
        // A code this does not know is the host's all the same: a send may have gone.
        if code.is_none() && sends && !r["code"].is_null() {
            return unsure();
        }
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
        for k in COUNTS {
            if let Some(n) = r[k].as_i64() {
                v[k] = json!(n);
            }
        }
        return v;
    }
    if !verb.whole(r) {
        return if sends { unsure() } else { fail("bad_reply", 3, HOST_FAILED) };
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
    // Words go to an app, and keys are pressed in it, only from a device with a key of the owner's, as the trust record and
    // the Host's settings; the box is read for one only.
    if matches!(verb, Verb::Send | Verb::Clear | Verb::Key | Verb::Peek) && admit(&Asker { fp: peer.fp.as_ref(), server: false }, true).is_err() {
        let r = err(NOT_KEY_TRUSTED);
        log_request(state, peer, json!({"op": "app_cmd", "verb": verb.word()}), &r);
        return finish(&mut s, &r).await;
    }
    let approval = args["approval"].as_str().filter(|a| APPROVALS.contains(a));
    let who = Who { caller: term_id(&args["caller"]).map(Into::into), from: peer.id.clone(), approval: approval.map(Into::into), asks: false };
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
    use crate::term_cmd::tests::{dev_as, reply, Dev, CHILD, ID, ME, OTHER, SECRET, SOON};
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
        as_mac(&d);
        d
    }

    /// Makes `d` a Mac whose `rapp-host` is [`HOST`], saying by default what a working one does.
    fn as_mac(d: &Dev) {
        let host = d.dir.path().join("rapp-host");
        std::fs::write(&host, HOST).unwrap();
        std::fs::set_permissions(&host, PermissionsExt::from_mode(0o755)).unwrap();
        platform(d, true);
        says(d, "ls", &apps(), 0);
        says(d, "send", &sent(), 0);
        says(d, "wait", &json!({"ok": true, "state": "done", "restored": false}), 0);
        says(d, "read", &json!({"ok": true, "state": "done", "reply": REPLY, "restored": false}), 0);
        says(d, "clear", &json!({"ok": true, "title": TITLE, "already": true, "chars": 0, "cleared": "", "restored": false, "boxEnd": "empty"}), 0);
    }

    fn says_ls(d: &Dev, ls: &Value) {
        says(d, "ls", ls, 0);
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

    /// [`super::anew`] of a command without keys.
    fn anew(verb: Verb, r: &Value) -> Value {
        super::anew(verb, &Value::Null, r)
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
        let line = |op: &str, reply: Value, approval: Value| {
            json!({"caller": ME, "from": ID, "to": ID, "app": "claude-desktop", "chat": TITLE, "op": op, "text": text, "reply": reply,
                "code": 0, "approval": approval})
        };
        assert_eq!(lines, [line("send", Value::Null, json!("approved")), line("read", json!(REPLY), Value::Null)]);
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
            json!({"cmd": "app_send", "caller": ME, "text": "x", "chat": "c"}),
            json!({"cmd": "app_send", "caller": ME, "app": "", "text": "x", "chat": "c"}),
            json!({"cmd": "app_send", "caller": ME, "app": "claude", "chat": "c"}),
            json!({"cmd": "app_send", "caller": ME, "app": "claude", "text": "x"}),
            json!({"cmd": "app_send", "caller": ME, "app": "claude", "text": 1, "chat": "c"}),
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
        // The send has the list asked first, for the owner to be asked here.
        assert_eq!(verbs(&got), ["ls", "ls", "ls", "send", "ls", "wait", "ls", "read"]);
        assert_eq!(got[3], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT}));
        // Both have a line for each, with the whole text.
        let strip = |d: &Dev| -> Vec<Value> {
            let mut lines = records(d);
            lines.iter_mut().for_each(|l| assert!(l.as_object_mut().unwrap().remove("ts").is_some()));
            lines
        };
        let line = |op: &str, text: Value, chat: Value, reply: Value| {
            let approval = if op == "send" { json!("approved") } else { Value::Null };
            json!({"caller": ME, "from": ID, "to": OTHER, "app": "claude-desktop", "chat": chat, "op": op, "text": text, "reply": reply,
                "code": 0, "approval": approval})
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
    async fn a_key_verified_device_reaches_app_cmd_without_prior_login() {
        let a = mac(ID, "Mac-A").await;
        let b = mac(OTHER, "Mac-B").await;
        meet(&a, &b);
        let r = app(&a, there(send(SECRET))).await;
        assert_eq!((&r["ok"], &r["code"]), (&json!(true), &json!(0)), "{r}");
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
            // A send has the list asked first, and goes no further.
            assert_eq!(asked[1], json!({"op": "app_cmd", "verb": "ls", "args": {"caller": ME}}));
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
        let mut b = fake(|v| Some(if v["verb"] == "ls" { apps() } else { Value::Null }));
        let a = mac(ID, "Mac-A").await;
        knows(&a, &b.key, b.port);
        let mut cmd = send(SECRET);
        cmd["device"] = json!(OTHER);
        let r = app(&a, cmd).await;
        assert_eq!(r, far(json!({"ok": false, "error": "unsure", "code": 4, "detail": UNSURE})));
        let got = all(&mut b.asked);
        assert_eq!(got.iter().filter(|v| v["op"] == "app_cmd" && v["verb"] == "send").count(), 1, "{got:?}");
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
        assert_eq!(gave_up(Verb::Send, true, true), unsure());
        // An enter may have sent words as a send may.
        assert_eq!(gave_up(Verb::Key, true, true), unsure());
        assert_eq!(gave_up(Verb::Read, false, true), fail("unsure", 4, READ_UNSURE));
        for (verb, sends, sent) in [(Verb::Read, false, false), (Verb::Send, true, false), (Verb::Ls, false, true), (Verb::Wait, false, true),
            (Verb::Clear, false, true), (Verb::Key, false, true)]
        {
            assert_eq!(gave_up(verb, sends, sent), fail("offline", 3, OFFLINE), "{verb:?}");
        }
        assert!(may_send(Verb::Send, &Value::Null));
        assert!(may_send(Verb::Key, &json!(["delete", "enter"])));
        for (verb, keys) in [(Verb::Key, json!(["delete", "esc"])), (Verb::Key, Value::Null), (Verb::Key, json!("enter")), (Verb::Clear, json!(["enter"]))] {
            assert!(!may_send(verb, &keys), "{verb:?} {keys}");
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

    // ---- Task 5: the owner says yes on the caller's terminal before a send.

    /// What serve of a device of [`mac_with`] says: whether the caller (ME, called boss) is the Host, and its answer to an ask
    /// (null: none, until its asker is gone).
    struct Owner {
        host: bool,
        ask: Value,
    }

    type Says = Arc<Mutex<Owner>>;

    /// [`mac`], whose serve says what `Says` has to `told` and `ask`, and ok to anything else.
    async fn mac_with(id: &str, name: &str) -> (Dev, Says) {
        let says: Says = Arc::new(Mutex::new(Owner { host: false, ask: json!({"ok": true}) }));
        let s = says.clone();
        let d = dev_as(id, name, move |req| {
            let o = s.lock().unwrap();
            Some(match req["op"].as_str() {
                Some("told") => {
                    let mut me = json!({"id": ME, "name": "boss", "st": {"state": "idle", "seq": 1}});
                    if o.host {
                        me["host_agent"] = json!(true);
                    }
                    json!({"ok": true, "busy": false, "terms": [{"id": CHILD, "name": "other"}, me]})
                }
                // None until its asker is gone.
                Some("ask") if o.ask.is_null() => return None,
                Some("ask") => o.ask.clone(),
                _ => json!({"ok": true}),
            })
        })
        .await;
        as_mac(&d);
        (d, says)
    }

    /// The asks serve had since the last time.
    fn asks(d: &mut Dev) -> Vec<Value> {
        all(&mut d.asked).into_iter().filter(|v| v["op"] == "ask").collect()
    }

    /// The ask of `title`, with its code and blanks read back out of its Chinese.
    fn ask_of(key: &str, grant: bool, title: &str, text: &str, hold: u64) -> Value {
        let (who, rest) = title.split_once(" 要往 ").unwrap();
        let (device, rest) = rest.split_once(" 的 ").unwrap();
        let (app, rest) = rest.split_once("（对话「").unwrap();
        let chat = rest.strip_suffix("」）发一句话").unwrap();
        let (code, mut args) = match who {
            "Host" => (TITLE_CODE_HOST, json!({})),
            SOME_TERM => (TITLE_CODE_SOME, json!({})),
            _ => (TITLE_CODE, json!({"who": who})),
        };
        (args["device"], args["app"], args["chat"]) = (json!(device), json!(app), json!(chat));
        json!({"op": "ask", "here": ID, "caller": {"dev": ID, "term": ME}, "key": key, "grant": grant, "title": title,
            "title_code": code, "title_args": args, "allow": if grant { "允许使用" } else { "允许发送" }, "text": text, "hold": hold})
    }

    #[tokio::test]
    async fn a_send_from_outside_a_terminal_is_five_and_asks_nobody() {
        let (mut a, _) = mac_with(ID, "Mac-A").await;
        let (b, _) = mac_with(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        for caller in [Value::Null, json!("boss"), json!(7)] {
            let mut cmd = send(SECRET);
            cmd["caller"] = caller.clone();
            let r = app(&a, cmd.clone()).await;
            assert_eq!(r, json!({"ok": false, "error": "no_caller", "code": 5, "detail": NO_CALLER, "device": ID}), "{caller}");
            let r = app(&a, there(cmd)).await;
            assert_eq!(r, far(json!({"ok": false, "error": "no_caller", "code": 5, "detail": NO_CALLER})), "{caller}");
        }
        assert!(asked(&a).is_empty() && asked(&b).is_empty());
        assert!(asks(&mut a).is_empty());
        assert!(records(&a).is_empty());
    }

    #[tokio::test]
    async fn the_owner_is_asked_on_the_callers_terminal_before_the_send() {
        let (mut d, says) = mac_with(ID, "Mac-A").await;
        let key = format!("app:{ID}/claude-desktop");
        let title = format!("boss 要往 Mac-A 的 Claude（对话「{CHAT}」）发一句话");
        let r = app(&d, send(SECRET)).await;
        assert_eq!((&r["ok"], &r["code"]), (&json!(true), &json!(0)), "{r}");
        assert_eq!(asks(&mut d), [ask_of(&key, true, &title, SECRET, 100)]);
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "send"]);
        assert_eq!(got[1]["text"], SECRET);
        assert_eq!(records(&d).pop().unwrap()["approval"], "approved");
        app(&d, read()).await;
        asks(&mut d);

        // The Host, let through: no card, and serve says so; the record has it.
        says.lock().unwrap().host = true;
        says.lock().unwrap().ask = json!({"ok": true, "trusted": true});
        let mut cmd = send("二");
        cmd["hold"] = json!(30);
        assert_eq!(app(&d, cmd).await["code"], 0);
        let host = format!("Host 要往 Mac-A 的 Claude（对话「{CHAT}」）发一句话");
        assert_eq!(asks(&mut d), [ask_of(&key, true, &host, "二", 30)]);
        assert_eq!(records(&d).pop().unwrap()["approval"], "trusted");
        app(&d, read()).await;

        // The Host's card, allowed: approved.
        says.lock().unwrap().ask = json!({"ok": true, "granted": true});
        let mut cmd = send("三");
        cmd["hold"] = Value::Null;
        assert_eq!(app(&d, cmd).await["code"], 0);
        assert_eq!(asks(&mut d)[0]["hold"], 100);
        assert_eq!(records(&d).pop().unwrap()["approval"], "approved");
        app(&d, read()).await;

        // A yes without `trusted` was a card, whoever asked: the service does not guess.
        says.lock().unwrap().ask = json!({"ok": true});
        assert_eq!(app(&d, send("四")).await["code"], 0);
        assert_eq!(records(&d).pop().unwrap()["approval"], "approved");
        app(&d, read()).await;
        says.lock().unwrap().host = false;
        says.lock().unwrap().ask = json!({"ok": true, "trusted": true});
        assert_eq!(app(&d, send("五")).await["code"], 0);
        assert_eq!(records(&d).pop().unwrap()["approval"], "trusted");
    }

    #[tokio::test]
    async fn what_the_owner_said_is_the_code_and_nothing_goes_without_a_yes() {
        let (mut d, says) = mac_with(ID, "Mac-A").await;
        for (answer, error, code, detail) in [
            (json!({"error": "denied", "why": "denied", "said": null, "term": ME}), "denied", 6, DENIED.to_string()),
            (json!({"error": "denied", "why": "denied", "said": "先别发", "term": ME}), "denied", 6, format!("{DENIED}：先别发")),
            // Nobody said no: the card went (another ask took its place), or its time ran out.
            (json!({"error": "denied", "why": "void", "term": ME}), "void", 3, "卡片被别的请求替掉了，这句话没发".to_string()),
            (json!({"error": "denied", "why": "expired", "term": ME}), "expired", 7, "卡片过期了，用同样的参数再运行一次会重新请东家点头".to_string()),
            (json!({"error": "denied", "why": "other", "term": ME}), "denied", 6, DENIED.to_string()),
            (json!({"error": "denied", "term": ME}), "denied", 6, DENIED.to_string()),
            (json!({"error": "denied", "why": "off"}), "denied", 6, CARDS_OFF.to_string()),
            (json!({"error": "waiting", "term": ME}), "waiting", 7, WAITING.to_string()),
            (json!({"error": "too long"}), "too_long", 2, TOO_LONG.to_string()),
            (json!({"error": "bad request"}), "not_asked", 3, OLD_TERM.to_string()),
            (json!({"error": "unknown op"}), "not_asked", 3, OLD_TERM.to_string()),
            (json!({"error": "asking"}), "asking", 11, ASKING.to_string()),
            (json!({"error": "no caller"}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!({"error": "busy"}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!({"error": "ambiguous"}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!({"error": "the asker left"}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!({"error": "terminal sessions are off"}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!({"ok": false}), "not_asked", 3, NOT_ASKED.to_string()),
            (json!([1]), "not_asked", 3, NOT_ASKED.to_string()),
        ] {
            says.lock().unwrap().ask = answer.clone();
            let r = app(&d, send(SECRET)).await;
            assert_eq!(r, json!({"ok": false, "error": error, "code": code, "detail": detail, "device": ID}), "{answer}");
            assert_eq!(asks(&mut d).len(), 1, "{answer}");
            assert_eq!(verbs(&asked(&d)), ["ls"], "{answer}");
            assert_eq!(pending(&d), json!({}));
            let last = records(&d).pop().unwrap();
            assert_eq!((&last["op"], &last["code"], &last["approval"], &last["text"]), (&json!("send"), &json!(code), &Value::Null, &json!(SECRET)));
        }
    }

    #[tokio::test]
    async fn an_app_that_is_not_running_is_one_and_nobody_is_asked() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        let mut cmd = send(SECRET);
        cmd["app"] = json!("grok");
        let r = app(&d, cmd).await;
        assert_eq!(r, json!({"ok": false, "error": "not_running", "code": 1, "detail": NOT_RUNNING, "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert!(asks(&mut d).is_empty());
        // Nor for one it does not have.
        let mut cmd = send(SECRET);
        cmd["app"] = json!("gpt");
        assert_eq!(app(&d, cmd).await["code"], 12);
        assert!(asks(&mut d).is_empty());
    }

    #[tokio::test]
    async fn a_send_while_a_reply_is_untaken_is_eleven_and_asks_nobody() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        assert_eq!(app(&d, send("one")).await["code"], 0);
        asks(&mut d);
        asked(&d);
        let r = app(&d, send("two")).await;
        assert_eq!(r, json!({"ok": false, "error": "busy", "code": 11, "detail": NOT_TAKEN, "device": ID}));
        assert!(asks(&mut d).is_empty());
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert_eq!(pending(&d)["claude-desktop"]["text"], "one");
    }

    #[tokio::test]
    async fn an_app_that_wants_each_send_confirmed_has_a_card_even_for_the_host() {
        let (mut d, says) = mac_with(ID, "Mac-A").await;
        says.lock().unwrap().host = true;
        let mut ls = apps();
        ls["apps"][2]["running"] = json!(true);
        says_ls(&d, &ls);
        let mut cmd = send(SECRET);
        cmd["app"] = json!("grok");
        assert_eq!(app(&d, cmd).await["code"], 0);
        let title = format!("Host 要往 Mac-A 的 Grok Bot（对话「{CHAT}」）发一句话");
        assert_eq!(asks(&mut d), [ask_of(&format!("app:{ID}/grok-bot"), false, &title, SECRET, 100)]);
        // What the app does not say it lets through is asked of each time.
        ls["apps"][0]["confirmEach"] = Value::Null;
        says_ls(&d, &ls);
        app(&d, send(SECRET)).await;
        assert_eq!(asks(&mut d)[0]["grant"], false);
        // Asked, not let through: approved.
        assert_eq!(records(&d).pop().unwrap()["approval"], "approved");
    }

    #[tokio::test]
    async fn words_changed_after_a_yes_are_asked_of_again() {
        let (mut d, says) = mac_with(ID, "Mac-A").await;
        assert_eq!(app(&d, send(SECRET)).await["code"], 0);
        app(&d, read()).await;
        asked(&d);
        asks(&mut d);
        says.lock().unwrap().ask = json!({"error": "waiting", "term": ME});
        let r = app(&d, send("改过的字")).await;
        assert_eq!(r["code"], 7);
        let got = asks(&mut d);
        assert_eq!((got.len(), &got[0]["text"]), (1, &json!("改过的字")));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
    }

    #[tokio::test]
    async fn ls_wait_and_read_ask_nobody() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        app(&d, json!({"cmd": "app_ls"})).await;
        app(&d, send(SECRET)).await;
        app(&d, wait()).await;
        app(&d, read()).await;
        assert_eq!(asks(&mut d).len(), 1);
        assert_eq!(records(&d)[1]["approval"], Value::Null);
    }

    #[tokio::test]
    async fn a_send_to_another_mac_is_asked_of_here_and_goes_there_only_after_a_yes() {
        let (mut a, says) = mac_with(ID, "Mac-A").await;
        let (mut b, _) = mac_with(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        says.lock().unwrap().ask = json!({"error": "denied", "why": "denied", "term": ME});
        let r = app(&a, there(send(SECRET))).await;
        assert_eq!(r, far(json!({"ok": false, "error": "denied", "code": 6, "detail": DENIED})));
        let title = format!("boss 要往 Mac-B 的 Claude（对话「{CHAT}」）发一句话");
        let key = format!("app:{OTHER}/claude-desktop");
        assert_eq!(asks(&mut a), [ask_of(&key, true, &title, SECRET, 100)]);
        // There, only the list.
        assert_eq!(verbs(&asked(&b)), ["ls"]);
        assert!(records(&b).is_empty());
        let last = records(&a).pop().unwrap();
        assert_eq!((&last["code"], &last["approval"], &last["to"]), (&json!(6), &Value::Null, &json!(OTHER)));

        says.lock().unwrap().ask = json!({"ok": true});
        assert_eq!(app(&a, there(send(SECRET))).await["code"], 0);
        let got = asked(&b);
        assert_eq!(verbs(&got), ["ls", "ls", "send"]);
        assert_eq!(got[2]["text"], SECRET);
        assert_eq!(asks(&mut a).len(), 1);
        assert!(asks(&mut b).is_empty());
        assert_eq!(records(&a).pop().unwrap()["approval"], "approved");
        assert_eq!(records(&b).pop().unwrap()["approval"], "approved");

        // One not running there, or not there: nobody is asked.
        let mut cmd = there(send(SECRET));
        cmd["app"] = json!("grok");
        assert_eq!(app(&a, cmd.clone()).await, far(json!({"ok": false, "error": "not_running", "code": 1, "detail": NOT_RUNNING})));
        cmd["app"] = json!("gpt");
        assert_eq!(app(&a, cmd).await, far(json!({"ok": false, "error": "no_app", "code": 12, "detail": NO_APP})));
        assert!(asks(&mut a).is_empty());
        assert_eq!(verbs(&asked(&b)), ["ls", "ls"]);
    }

    #[tokio::test]
    async fn an_asker_that_goes_while_the_card_waits_sends_nothing() {
        let (mut d, says) = mac_with(ID, "Mac-A").await;
        says.lock().unwrap().ask = Value::Null;
        let c = d.client(&[send(SECRET)]).await;
        while d.next().await["op"] != "ask" {}
        drop(c);
        assert_eq!(d.next().await, "left");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert_eq!(pending(&d), json!({}));
    }

    #[tokio::test]
    async fn a_send_to_another_mac_without_its_words_asks_nobody() {
        let (mut a, b) = two().await;
        for (k, detail) in [("app", NO_APP_GIVEN), ("text", NO_TEXT), ("chat", NO_TEXT)] {
            let mut cmd = there(send(SECRET));
            cmd[k] = Value::Null;
            assert_eq!(app(&a, cmd).await, far(json!({"ok": false, "error": "usage", "code": 2, "detail": detail})), "{k}");
        }
        assert!(asked(&b).is_empty());
        assert!(asks(&mut a).is_empty());
    }

    #[tokio::test]
    async fn words_longer_than_a_card_takes_are_two_and_nobody_is_asked() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        let most = "字".repeat(rapp_term::serve::gate::ASK_MAX / 3) + "ab";
        assert_eq!(most.len(), rapp_term::serve::gate::ASK_MAX);
        assert_eq!(app(&d, send(&most)).await["code"], 0);
        assert_eq!(asks(&mut d).len(), 1);
        app(&d, read()).await;
        for text in [format!("{most}c"), "x".repeat(70_000)] {
            let r = app(&d, send(&text)).await;
            assert_eq!(r, json!({"ok": false, "error": "too_long", "code": 2, "detail": TOO_LONG, "device": ID}));
            assert!(asks(&mut d).is_empty());
        }
    }

    #[tokio::test]
    async fn a_hold_out_of_its_range_is_usage_and_nobody_is_asked() {
        let (mut a, b) = two().await;
        for hold in [json!(0), json!(601), json!(-1), json!(1.5), json!("100"), json!(true)] {
            for local in [true, false] {
                let mut cmd = send(SECRET);
                cmd["hold"] = hold.clone();
                let (cmd, want) = match local {
                    true => (cmd, json!({"ok": false, "error": "usage", "code": 2, "detail": BAD_HOLD, "device": ID})),
                    false => (there(cmd), far(json!({"ok": false, "error": "usage", "code": 2, "detail": BAD_HOLD}))),
                };
                assert_eq!(app(&a, cmd).await, want, "{hold} {local}");
            }
        }
        assert!(asked(&a).is_empty() && asked(&b).is_empty());
        assert!(asks(&mut a).is_empty());
        // Its ends are fine, as given.
        for hold in [1, 600] {
            let mut cmd = send(SECRET);
            cmd["hold"] = json!(hold);
            assert_eq!(app(&a, cmd).await["code"], 0);
            assert_eq!(asks(&mut a)[0]["hold"], hold);
            app(&a, read()).await;
        }
    }

    // ---- Final review fixes.

    /// `op` served on `d` as from a device with the certificate `fp` (none: not key-trusted): its answer.
    async fn served(d: &Dev, fp: Option<rapp_wire::Fp>, op: Op) -> Value {
        use tokio::io::AsyncBufReadExt;
        let (near, far) = tokio::io::duplex(1 << 16);
        let peer = Peer { addr: "10.0.0.2:1".into(), name: None, id: Some(ID.into()), path: "lan", fp, guest: false };
        let state = d.svc.state.clone();
        let task = tokio::spawn(async move {
            let _ = serve(&state, Box::new(near), &peer, op).await;
        });
        let mut line = String::new();
        tokio::io::BufReader::new(far).read_line(&mut line).await.unwrap();
        task.await.unwrap();
        serde_json::from_str(&line).unwrap()
    }

    fn app_op(verb: &str, args: Value) -> Op {
        Op::AppCmd { verb: verb.into(), args }
    }

    /// A send is taken only from a device with a key of the owner's; a list, a wait and a read from any that logged in.
    #[tokio::test]
    async fn a_send_from_a_device_not_key_trusted_is_refused_there() {
        let b = mac(OTHER, "Mac-B").await;
        let send_op = || app_op("send", json!({"app": "claude", "text": SECRET, "chat": CHAT, "caller": ME, "approval": "approved"}));
        assert_eq!(served(&b, None, send_op()).await, json!({"ok": false, "error": "not key-trusted"}));
        assert!(asked(&b).is_empty());
        assert_eq!(pending(&b), json!({}));
        assert!(records(&b).is_empty());
        assert_eq!(served(&b, None, app_op("ls", json!({}))).await["ok"], true);
        assert_eq!(served(&b, None, app_op("wait", json!({"app": "claude", "seconds": 1}))).await["code"], 14);
        assert_eq!(served(&b, None, app_op("read", json!({"app": "claude"}))).await["code"], 14);
        assert_eq!(verbs(&asked(&b)), ["ls", "ls", "ls"]);
        // One with a key: it goes.
        let fp = b.svc.state.identity.fp;
        assert_eq!(served(&b, Some(fp), send_op()).await["ok"], true);
        assert_eq!(verbs(&asked(&b)), ["ls", "send"]);
        // The access record says it was refused, and why.
        let log = b.service_log();
        let sends: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["op"] == "app_cmd" && l["verb"] == "send").collect();
        assert_eq!(sends.iter().map(|l| l["result"].clone()).collect::<Vec<_>>(), [json!("not key-trusted"), json!("ok")], "{log}");
    }

    /// Here, that refusal is one nothing was done for, in words a person reads.
    #[test]
    fn a_refusal_for_a_device_not_key_trusted_is_three() {
        let r = anew(Verb::Send, &json!({"error": "not key-trusted"}));
        assert_eq!(r, json!({"ok": false, "error": "not_key_trusted", "code": 3, "detail": "那台设备只接受你自己配好钥匙的设备发来的话"}));
    }

    /// A send refused there with a code this does not know may have gone all the same; anything else is three.
    #[test]
    fn a_send_refused_with_a_code_this_does_not_know_may_have_gone() {
        for code in [json!(99), json!(0), json!(-1), json!(5), json!("11"), json!(1.5)] {
            assert_eq!(anew(Verb::Send, &json!({"ok": false, "error": "new_thing", "code": code})), unsure(), "{code}");
            let r = anew(Verb::Read, &json!({"ok": false, "error": "new_thing", "code": code}));
            assert_eq!((&r["code"], &r["detail"]), (&json!(3), &json!(REFUSED)), "{code}");
        }
        // Without a code it is the service's there, which did nothing; a code it knows is that code.
        assert_eq!(anew(Verb::Send, &json!({"error": "busy"}))["code"], 3);
        assert_eq!(anew(Verb::Send, &json!({"ok": false, "error": "busy", "code": 11}))["code"], 11);
    }

    /// Once the host is started for a send, the reply read before is not given again, whatever comes of the send.
    #[tokio::test]
    async fn a_send_that_starts_the_host_drops_the_reply_kept_whatever_comes_of_it() {
        let d = mac(ID, "Mac-A").await;
        app(&d, send(SECRET)).await;
        app(&d, read()).await;
        assert_eq!(kept(&d)["claude-desktop"]["reply"], REPLY);
        says(&d, "send", &json!({"ok": false, "error": "step", "detail": "x", "step": "paste"}), 13);
        assert_eq!(app(&d, send("two")).await["code"], 13);
        assert_eq!(kept(&d), json!({}));
        assert_eq!(app(&d, read()).await["code"], 14);
        // Nor when the host did not answer.
        says(&d, "send", &sent(), 0);
        app(&d, send(SECRET)).await;
        app(&d, read()).await;
        says_text(&d, "send", "not json\n", 0);
        assert_eq!(app(&d, send("three")).await["code"], 4);
        assert_eq!(kept(&d), json!({}));
    }

    /// A record of sends that cannot be read is no reason to send: one may be waiting to be read.
    #[tokio::test]
    async fn a_send_with_a_pending_record_that_cannot_be_read_is_not_made() {
        let d = mac(ID, "Mac-A").await;
        std::fs::create_dir_all(pending_path(&d).parent().unwrap()).unwrap();
        std::fs::write(pending_path(&d), "{not json").unwrap();
        let r = app(&d, send(SECRET)).await;
        assert_eq!(r, json!({"ok": false, "error": "pending_unreadable", "code": 3, "detail": "待取记录读不出来，先不发", "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls"]);
        assert_eq!(std::fs::read_to_string(pending_path(&d)).unwrap(), "{not json");
    }

    /// Words with what nobody sees on a card (bidi controls, zero-width characters, other format and control characters) are
    /// refused before any card, here or for another device; new lines and tabs are words.
    #[tokio::test]
    async fn words_with_characters_nobody_sees_are_refused_before_any_card() {
        const SAYS: &str = "这句话里有看不见的控制字符，去掉再发";
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        for text in [
            "a\u{202A}b", "a\u{202E}b", "a\u{2066}b", "a\u{2069}b", "a\u{200E}b", "a\u{200F}b", "a\u{061C}b", "a\u{200B}b", "a\u{200C}b",
            "a\u{200D}b", "a\u{2060}b", "\u{FEFF}a", "a\u{2063}b", "a\u{0600}b", "a\u{E0041}b", "a\u{1b}[2Jb", "a\rb", "a\u{7}b", "a\u{85}b",
        ] {
            let r = app(&d, send(text)).await;
            assert_eq!(r, json!({"ok": false, "error": "refused", "code": 2, "detail": SAYS, "device": ID}), "{text:?}");
            assert!(asks(&mut d).is_empty(), "{text:?}");
            assert_eq!(verbs(&asked(&d)), ["ls"], "{text:?}");
        }
        for text in ["第一行\n第二行\t缩进", "第一行\r\n第二行", "soft\u{00AD}hyphen"] {
            assert_eq!(app(&d, send(text)).await["code"], 0, "{text:?}");
            assert_eq!(asks(&mut d).len(), 1, "{text:?}");
            app(&d, read()).await;
        }
        let (a, b) = two().await;
        let r = app(&a, there(send("a\u{202E}b"))).await;
        assert_eq!(r, far(json!({"ok": false, "error": "refused", "code": 2, "detail": SAYS})));
        assert_eq!(verbs(&asked(&b)), ["ls"]);
    }

    // ---- rapp app clear, and the Host's words left in the box (plan 2026-12-13-rapp-app-keys, Task 5).

    fn left_path(d: &Dev) -> std::path::PathBuf {
        d.dir.path().join("local/app-left.json")
    }

    /// What `d` keeps of the words the Host left, by app.
    fn left(d: &Dev) -> Value {
        std::fs::read(left_path(d)).map_or(json!({}), |b| serde_json::from_slice(&b).unwrap())
    }

    /// Words the Host left in the box of Claude, as kept `ago` milliseconds ago.
    fn leave(d: &Dev, text: &str, ago: i64) {
        let l = json!({"claude-desktop": {"title": TITLE, "text": text, "caller": ME, "at": now_ms() - ago}});
        std::fs::create_dir_all(left_path(d).parent().unwrap()).unwrap();
        std::fs::write(left_path(d), l.to_string()).unwrap();
    }

    fn clear() -> Value {
        json!({"cmd": "app_clear", "caller": ME, "app": "claude", "chat": CHAT})
    }

    fn left_our_words() -> Value {
        json!({"ok": false, "error": "human", "detail": "有人", "leftOurText": true, "boxEnd": "mine", "boxLeft": "zq-半句", "title": TITLE})
    }

    fn cleared() -> Value {
        json!({"ok": true, "title": TITLE, "already": false, "chars": 4, "cleared": "zq-半句", "restored": false, "boxEnd": "empty"})
    }

    #[tokio::test]
    async fn a_send_that_left_our_words_is_remembered() {
        let d = mac(ID, "Mac-A").await;
        says(&d, "send", &left_our_words(), 10);
        let r = app(&d, send(SECRET)).await;
        let want = json!({"ok": false, "error": "human", "detail": "有人", "leftOurText": true, "title": TITLE, "code": 10, "device": ID});
        assert_eq!(r, want);
        let l = &left(&d)["claude-desktop"];
        assert_eq!((&l["title"], &l["text"], &l["caller"]), (&json!(TITLE), &json!("zq-半句"), &json!(ME)), "{l}");
        assert!((now_ms() - l["at"].as_i64().unwrap()).abs() < 60_000, "{l}");
        assert_eq!(mode(&left_path(&d)), 0o600);
        // No log has the words.
        assert!(!d.service_log().contains("zq-半句"));
    }

    #[tokio::test]
    async fn the_next_send_gives_the_host_what_was_left() {
        let d = mac(ID, "Mac-A").await;
        says(&d, "send", &left_our_words(), 10);
        app(&d, send(SECRET)).await;
        asked(&d);
        says(&d, "send", &sent(), 0);
        assert_eq!(app(&d, send(SECRET)).await["code"], 0);
        let got = asked(&d);
        assert_eq!(got[1], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT, "left": "zq-半句", "leftTitle": TITLE}));
    }

    #[tokio::test]
    async fn what_was_left_a_day_ago_is_not_given() {
        let d = mac(ID, "Mac-A").await;
        leave(&d, "zq-半句", crate::app_left::LEFT_FOR + 1000);
        assert_eq!(app(&d, send(SECRET)).await["code"], 0);
        assert_eq!(asked(&d)[1], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT}));
        assert_eq!(left(&d), json!({}));
        // Nor is it to clear.
        app(&d, read()).await;
        asked(&d);
        leave(&d, "zq-半句", crate::app_left::LEFT_FOR + 1000);
        app(&d, clear()).await;
        assert_eq!(asked(&d)[1], json!({"verb": "clear", "app": "claude-desktop", "chat": CHAT}));
    }

    #[tokio::test]
    async fn a_send_that_went_forgets_what_was_left() {
        let d = mac(ID, "Mac-A").await;
        leave(&d, "zq-半句", 0);
        let mut went = sent();
        went["boxEnd"] = json!("empty");
        says(&d, "send", &went, 0);
        let r = app(&d, send(SECRET)).await;
        let mut want = sent();
        (want["code"], want["device"]) = (json!(0), json!(ID));
        assert_eq!(r, want);
        assert_eq!(asked(&d)[1]["left"], "zq-半句");
        assert_eq!(left(&d), json!({}));
    }

    #[tokio::test]
    async fn clear_gives_the_host_what_was_left_and_forgets_it_when_done() {
        let d = mac(ID, "Mac-A").await;
        leave(&d, "zq-半句", 0);
        says(&d, "clear", &cleared(), 0);
        let r = app(&d, clear()).await;
        assert_eq!(r, json!({"ok": true, "code": 0, "title": TITLE, "already": false, "chars": 4, "restored": false, "device": ID}));
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "clear"]);
        assert_eq!(got[1], json!({"verb": "clear", "app": "claude-desktop", "chat": CHAT, "left": "zq-半句", "leftTitle": TITLE}));
        assert_eq!(left(&d), json!({}));
        let line = records(&d).pop().unwrap();
        assert_eq!((&line["op"], &line["text"], &line["chat"], &line["code"]), (&json!("clear"), &json!("zq-半句"), &json!(TITLE), &json!(0)));
        assert_eq!((&line["caller"], &line["from"], &line["to"], &line["app"]), (&json!(ME), &json!(ID), &json!(ID), &json!("claude-desktop")));
        assert!(!d.service_log().contains("zq-半句"));
    }

    #[tokio::test]
    async fn a_clear_that_left_words_remembers_them() {
        let d = mac(ID, "Mac-A").await;
        leave(&d, "zq-半句", 0);
        let partial = json!({"ok": false, "error": "step", "detail": "清了，但框里还有你留下的字", "step": "clear", "result": "partial",
            "check": "partial", "restored": false, "boxEnd": "mine", "boxLeft": "zq-半", "title": TITLE});
        says(&d, "clear", &partial, 13);
        let r = app(&d, clear()).await;
        assert_eq!((&r["code"], &r["step"]), (&json!(13), &json!("clear")), "{r}");
        assert!(r.get("boxEnd").is_none() && r.get("boxLeft").is_none(), "{r}");
        assert_eq!(left(&d)["claude-desktop"]["text"], "zq-半");
        // Nothing was cleared: the record has no words.
        let line = records(&d).pop().unwrap();
        assert_eq!((&line["op"], &line["text"], &line["code"]), (&json!("clear"), &Value::Null, &json!(13)));
    }

    #[tokio::test]
    async fn a_clear_of_someone_elses_words_is_two_and_forgets_the_record() {
        let d = mac(ID, "Mac-A").await;
        leave(&d, "zq-半句", 0);
        let not_mine = json!({"ok": false, "error": "not_mine", "detail": "框里的字不是你留下的，没动", "restored": false, "boxEnd": "other",
            "title": TITLE});
        says(&d, "clear", &not_mine, 2);
        let r = app(&d, clear()).await;
        assert_eq!(r, json!({"ok": false, "error": "not_mine", "detail": "框里的字不是你留下的，没动", "restored": false, "title": TITLE,
            "code": 2, "device": ID}));
        assert_eq!(left(&d), json!({}));
    }

    #[tokio::test]
    async fn a_clear_from_outside_a_terminal_is_five_and_asks_nobody() {
        let (mut a, _) = mac_with(ID, "Mac-A").await;
        let (b, _) = mac_with(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        for caller in [Value::Null, json!("boss"), json!(7)] {
            let mut cmd = clear();
            cmd["caller"] = caller.clone();
            let r = app(&a, cmd.clone()).await;
            assert_eq!(r, json!({"ok": false, "error": "no_caller", "code": 5, "detail": NO_CALLER, "device": ID}), "{caller}");
            let r = app(&a, there(cmd)).await;
            assert_eq!(r, far(json!({"ok": false, "error": "no_caller", "code": 5, "detail": NO_CALLER})), "{caller}");
        }
        assert!(asked(&a).is_empty() && asked(&b).is_empty());
        assert!(asks(&mut a).is_empty());
        assert!(records(&a).is_empty());
    }

    #[tokio::test]
    async fn a_clear_asks_the_owner_nothing() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-半句", 0);
        says(&d, "clear", &cleared(), 0);
        assert_eq!(app(&d, clear()).await["code"], 0);
        assert!(asks(&mut d).is_empty());
        assert_eq!(verbs(&asked(&d)), ["ls", "clear"]);
    }

    #[tokio::test]
    async fn a_clear_without_a_chat_is_two() {
        let d = mac(ID, "Mac-A").await;
        for chat in [Value::Null, json!(7)] {
            let mut cmd = clear();
            cmd["chat"] = chat.clone();
            let r = app(&d, cmd).await;
            assert_eq!(r, json!({"ok": false, "error": "usage", "code": 2, "detail": "要给出对话名", "device": ID}), "{chat}");
        }
        assert!(asked(&d).is_empty());
    }

    #[tokio::test]
    async fn a_clear_on_another_mac_is_recorded_on_both_with_the_text() {
        let (a, b) = two().await;
        leave(&b, "zq-半句", 0);
        says(&b, "clear", &cleared(), 0);
        let r = app(&a, there(clear())).await;
        assert_eq!(r, far(json!({"ok": true, "code": 0, "title": TITLE, "already": false, "chars": 4, "restored": false})));
        let got = asked(&b);
        assert_eq!(verbs(&got), ["ls", "clear"]);
        assert_eq!(got[1], json!({"verb": "clear", "app": "claude-desktop", "chat": CHAT, "left": "zq-半句", "leftTitle": TITLE}));
        assert!(asked(&a).is_empty());
        assert_eq!(left(&b), json!({}));
        for (d, app) in [(&a, "claude"), (&b, "claude-desktop")] {
            let lines = records(d);
            assert_eq!(lines.len(), 1, "{lines:?}");
            let l = &lines[0];
            assert_eq!((&l["op"], &l["text"], &l["chat"], &l["app"]), (&json!("clear"), &json!("zq-半句"), &json!(TITLE), &json!(app)), "{l}");
            assert_eq!((&l["caller"], &l["from"], &l["to"]), (&json!(ME), &json!(ID), &json!(OTHER)), "{l}");
            assert!(!d.service_log().contains("zq-半句"));
        }
    }

    /// A clear, a key and a peek are taken only from a device with a key of the owner's, as a send is.
    #[tokio::test]
    async fn clear_key_and_peek_from_a_device_not_key_trusted_are_refused_there() {
        let b = mac(OTHER, "Mac-B").await;
        leave(&b, "zq-半句", 0);
        let ops = || {
            [
                app_op("clear", json!({"app": "claude", "chat": CHAT, "caller": ME})),
                app_op("key", json!({"app": "claude", "chat": CHAT, "keys": ["delete"], "caller": ME})),
                app_op("peek", json!({"app": "claude", "chat": CHAT, "caller": ME})),
            ]
        };
        for op in ops() {
            assert_eq!(served(&b, None, op.clone()).await, json!({"ok": false, "error": "not key-trusted"}), "{op:?}");
        }
        assert!(asked(&b).is_empty());
        assert!(records(&b).is_empty());
        assert_eq!(left(&b)["claude-desktop"]["text"], "zq-半句");
        // One with a key: the clear is made.
        says(&b, "clear", &cleared(), 0);
        let fp = b.svc.state.identity.fp;
        let [clear, ..] = ops();
        assert_eq!(served(&b, Some(fp), clear).await["code"], 0);
        assert_eq!(verbs(&asked(&b)), ["ls", "clear"]);
        let log = b.service_log();
        let results: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["op"] == "app_cmd").map(|l| l["result"].clone()).collect();
        assert_eq!(results, [json!("not key-trusted"), json!("not key-trusted"), json!("not key-trusted"), json!("ok")], "{log}");
    }

    // ---- rapp app key: the keys, and the box read for the owner before an enter (plan 2026-12-13-rapp-app-keys, Task 6).

    fn key(keys: &[&str]) -> Value {
        json!({"cmd": "app_key", "caller": ME, "app": "claude", "chat": CHAT, "keys": keys})
    }

    /// What `rapp-host app` says of two deletes on the Host's words.
    fn deleted() -> Value {
        json!({"ok": true, "title": TITLE, "keysPressed": 2, "box": "zq-留", "boxBefore": "zq-留下", "boxChars": 4, "boxMine": true,
            "boxChanged": false, "restored": false, "boxEnd": "mine", "boxLeft": "zq-留"})
    }

    fn peeked() -> Value {
        json!({"ok": true, "title": TITLE, "box": "zq-留下", "boxMine": true, "restored": false})
    }

    fn entered() -> Value {
        json!({"ok": true, "title": TITLE, "keysPressed": 1, "box": "", "boxBefore": "zq-留下", "boxChars": 0, "boxMine": false,
            "boxChanged": false, "sent": true, "wasMinimized": false, "restored": false, "boxEnd": "empty"})
    }

    #[tokio::test]
    async fn keys_are_checked_before_anything() {
        let (a, b) = two().await;
        let many = vec!["delete"; 21];
        for (keys, detail) in [
            (json!([]), NO_KEYS),
            (json!(["tab"]), BAD_KEYS),
            (json!(["delete", 7]), BAD_KEYS),
            (json!(["Enter"]), BAD_KEYS),
            (json!(many), TOO_MANY_KEYS),
            (json!(["enter", "delete"]), ENTER_LAST),
            (json!(["enter", "enter"]), ENTER_LAST),
            (json!("delete"), NO_KEYS),
            (Value::Null, NO_KEYS),
        ] {
            let mut cmd = key(&[]);
            cmd["keys"] = keys.clone();
            let r = app(&a, cmd.clone()).await;
            assert_eq!(r, json!({"ok": false, "error": "usage", "code": 2, "detail": detail, "device": ID}), "{keys}");
            let r = app(&a, there(cmd)).await;
            assert_eq!(r, far(json!({"ok": false, "error": "usage", "code": 2, "detail": detail})), "{keys}");
        }
        assert!(asked(&a).is_empty() && asked(&b).is_empty());
        assert!(records(&a).is_empty());
        assert_eq!(keys_of(&json!(vec!["delete"; 20])).unwrap().len(), 20);
        assert_eq!(keys_of(&json!(["esc", "delete", "enter"])).unwrap(), ["esc", "delete", "enter"]);
    }

    #[tokio::test]
    async fn a_key_without_enter_is_one_run_and_asks_nobody() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "key", &deleted(), 0);
        let r = app(&d, key(&["delete", "delete"])).await;
        let want = json!({"ok": true, "code": 0, "title": TITLE, "keysPressed": 2, "boxChars": 4, "boxMine": true, "boxChanged": false,
            "restored": false, "device": ID});
        assert_eq!(r, want);
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "key"]);
        let req = json!({"verb": "key", "app": "claude-desktop", "chat": CHAT, "keys": ["delete", "delete"], "left": "zq-留下", "leftTitle": TITLE});
        assert_eq!(got[1], req);
        assert_eq!(left(&d)["claude-desktop"]["text"], "zq-留");
        let lines = records(&d);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let l = &lines[0];
        assert_eq!((&l["op"], &l["keys"], &l["before"], &l["after"]), (&json!("key"), &json!(["delete", "delete"]), &json!("zq-留下"), &json!("zq-留")));
        assert_eq!((&l["code"], &l["text"], &l["approval"], &l["chat"], &l["app"]), (&json!(0), &Value::Null, &Value::Null, &json!(TITLE), &json!("claude-desktop")));
        assert!(asks(&mut d).is_empty());
        assert_eq!(pending(&d), json!({}));
        assert!(!d.service_log().contains("zq-留"));
    }

    #[tokio::test]
    async fn enter_reads_the_box_asks_the_owner_with_it_then_presses() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        says(&d, "key", &entered(), 0);
        let r = app(&d, key(&["enter"])).await;
        let want = json!({"ok": true, "code": 0, "title": TITLE, "keysPressed": 1, "boxChars": 0, "boxMine": false, "boxChanged": false,
            "sent": true, "wasMinimized": false, "restored": false, "device": ID});
        assert_eq!(r, want);
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "peek", "key"]);
        assert_eq!(got[1], json!({"verb": "peek", "app": "claude-desktop", "chat": CHAT, "left": "zq-留下", "leftTitle": TITLE}));
        let req = json!({"verb": "key", "app": "claude-desktop", "chat": CHAT, "keys": ["enter"], "expect": "zq-留下", "left": "zq-留下",
            "leftTitle": TITLE});
        assert_eq!(got[2], req);
        let title = format!("boss 要往 Mac-A 的 Claude（对话「{CHAT}」）发一句话");
        assert_eq!(asks(&mut d), [ask_of(&format!("app:{ID}/claude-desktop"), true, &title, "zq-留下", 100)]);
        let p = &pending(&d)["claude-desktop"];
        assert_eq!((&p["text"], &p["chat"], &p["minimize"], &p["caller"], &p["origin"]), (&json!("zq-留下"), &json!(TITLE), &json!(false), &json!(ME), &json!(ID)));
        assert_eq!(left(&d), json!({}));
        // One line, of the command: how the owner said yes and what went; what the box held before and after.
        let lines = records(&d);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let l = &lines[0];
        assert_eq!((&l["op"], &l["keys"], &l["approval"], &l["text"], &l["code"]), (&json!("key"), &json!(["enter"]), &json!("approved"), &json!("zq-留下"), &json!(0)));
        assert_eq!((&l["before"], &l["after"], &l["chat"]), (&json!("zq-留下"), &json!(""), &json!(TITLE)));
        assert!(!d.service_log().contains("zq-留下"));
        // It is a send like any: its reply is read.
        let r = app(&d, read()).await;
        assert_eq!((&r["code"], &r["reply"]), (&json!(0), &json!(REPLY)));
        assert_eq!(asked(&d)[1], json!({"verb": "read", "app": "claude-desktop", "text": "zq-留下", "chat": TITLE, "minimizeAfter": false}));
    }

    #[tokio::test]
    async fn keys_before_enter_run_first_and_say_an_enter_follows() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下x", 0);
        says(&d, "peek", &peeked(), 0);
        // The host says the same of both: a first step that says "sent" is no send all the same.
        says(&d, "key", &entered(), 0);
        assert_eq!(app(&d, key(&["delete", "enter"])).await["code"], 0);
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "key", "peek", "key"]);
        assert_eq!((&got[1]["keys"], &got[1]["thenEnter"], &got[1]["expect"]), (&json!(["delete"]), &json!(true), &Value::Null));
        assert_eq!((&got[3]["keys"], &got[3]["thenEnter"], &got[3]["expect"]), (&json!(["enter"]), &Value::Null, &json!("zq-留下")));
        assert_eq!(asks(&mut d).len(), 1);
        assert_eq!(pending(&d)["claude-desktop"]["text"], "zq-留下");
        let lines = records(&d);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!((&lines[0]["keys"], &lines[0]["text"]), (&json!(["delete", "enter"]), &json!("zq-留下")));
    }

    #[tokio::test]
    async fn enter_when_the_owner_says_no_presses_nothing() {
        let (mut d, says_) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        says(&d, "key", &entered(), 0);
        says_.lock().unwrap().ask = json!({"error": "denied", "why": "denied", "term": ME});
        let r = app(&d, key(&["enter"])).await;
        assert_eq!(r, json!({"ok": false, "error": "denied", "code": 6, "detail": DENIED, "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls", "peek"]);
        assert_eq!(asks(&mut d).len(), 1);
        assert_eq!(pending(&d), json!({}));
        assert_eq!(left(&d)["claude-desktop"]["text"], "zq-留下");
        let l = records(&d).pop().unwrap();
        assert_eq!((&l["op"], &l["code"], &l["approval"], &l["text"]), (&json!("key"), &json!(6), &Value::Null, &Value::Null));
    }

    /// Review Focus 1: run again with the same keys, an enter that still waits would delete once more.
    #[tokio::test]
    async fn enter_that_still_waits_after_keys_says_to_run_enter_alone() {
        let (d, says_) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        says(&d, "key", &deleted(), 0);
        for (answer, error, after_keys, alone) in [
            (json!({"error": "waiting", "term": ME}), "waiting", KEYS_WAITING, WAITING),
            (json!({"error": "denied", "why": "expired", "term": ME}), "expired", KEYS_EXPIRED, EXPIRED),
        ] {
            says_.lock().unwrap().ask = answer;
            let r = app(&d, key(&["delete", "enter"])).await;
            assert_eq!(r, json!({"ok": false, "error": error, "code": 7, "detail": after_keys, "keysPressed": 2, "device": ID}));
            let r = app(&d, key(&["enter"])).await;
            assert_eq!(r, json!({"ok": false, "error": error, "code": 7, "detail": alone, "device": ID}));
        }
        assert_eq!(KEYS_WAITING, "前面的键按过了，回车还在等东家点头。接着等只写 enter 再运行一次");
        assert_eq!(KEYS_EXPIRED, "卡片过期了。前面的键按过了，只写 enter 再运行一次会重新请东家点头");
    }

    /// Final review I1: once the keys before an enter were pressed, every failure after them says how many, and that the
    /// enter alone is what runs again.
    #[tokio::test]
    async fn any_failure_after_keys_says_they_were_pressed_and_to_run_enter_alone() {
        let (d, says_) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "key", &deleted(), 0);
        says(&d, "peek", &peeked(), 0);
        let then = |detail: &str| format!("{detail}。{KEYS_PRESSED}");
        for (answer, error, code, detail) in [
            (json!({"error": "denied", "why": "denied", "term": ME}), "denied", 6, then(DENIED)),
            (json!({"error": "asking", "term": ME}), "asking", 11, then(ASKING)),
            (json!({"error": "denied", "why": "void", "term": ME}), "void", 3, then(VOIDED)),
            (json!({"error": "unknown op"}), "not_asked", 3, then(OLD_TERM)),
            (json!({"error": "what"}), "not_asked", 3, then(NOT_ASKED)),
        ] {
            says_.lock().unwrap().ask = answer.clone();
            let r = app(&d, key(&["delete", "delete", "enter"])).await;
            assert_eq!(r, json!({"ok": false, "error": error, "code": code, "detail": detail, "keysPressed": 2, "device": ID}), "{answer}");
            // The enter alone says nothing of keys.
            let r = app(&d, key(&["enter"])).await;
            assert!(r.get("keysPressed").is_none() && !r["detail"].as_str().unwrap().contains(KEYS_PRESSED), "{r}");
        }
        // A box that could not be read for the card: the same.
        let human = json!({"ok": false, "error": "human", "detail": "有人在用这台电脑，没动", "restored": false});
        says(&d, "peek", &human, 10);
        let r = app(&d, key(&["delete", "delete", "enter"])).await;
        assert_eq!((&r["code"], &r["keysPressed"]), (&json!(10), &json!(2)), "{r}");
        assert_eq!(r["detail"], json!(then("有人在用这台电脑，没动")), "{r}");
        // A box read empty after the keys.
        says(&d, "peek", &json!({"ok": true, "title": TITLE, "box": "", "boxMine": false, "restored": false}), 0);
        let r = app(&d, key(&["delete", "delete", "enter"])).await;
        assert_eq!(r, json!({"ok": false, "error": "bad_reply", "code": 3, "detail": then(HOST_FAILED), "keysPressed": 2, "device": ID}));
        assert_eq!(KEYS_PRESSED, "前面的键按过了，只写 enter 再运行");
    }

    #[tokio::test]
    async fn enter_while_a_send_is_pending_is_eleven_and_asks_nobody() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        assert_eq!(app(&d, send(SECRET)).await["code"], 0);
        asked(&d);
        asks(&mut d);
        says(&d, "peek", &peeked(), 0);
        says(&d, "key", &deleted(), 0);
        for keys in [&["enter"][..], &["delete", "enter"]] {
            let r = app(&d, key(keys)).await;
            assert_eq!(r, json!({"ok": false, "error": "busy", "code": 11, "detail": NOT_TAKEN, "device": ID}), "{keys:?}");
            assert_eq!(verbs(&asked(&d)), ["ls"], "{keys:?}");
            assert!(asks(&mut d).is_empty(), "{keys:?}");
        }
        assert_eq!(pending(&d)["claude-desktop"]["text"], SECRET);
        // Keys without an enter are not held by it.
        assert_eq!(app(&d, key(&["delete"])).await["code"], 0);
    }

    #[tokio::test]
    async fn enter_on_words_that_are_not_the_hosts_is_two_and_asks_nobody() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        let not_mine = json!({"ok": false, "error": "not_mine", "detail": "框里不是你留下的字，没动", "restored": false, "boxEnd": "other",
            "title": TITLE});
        says(&d, "peek", &not_mine, 2);
        says(&d, "key", &entered(), 0);
        let r = app(&d, key(&["enter"])).await;
        assert_eq!(r, json!({"ok": false, "error": "not_mine", "detail": "框里不是你留下的字，没动", "restored": false, "title": TITLE, "code": 2,
            "device": ID}));
        assert_eq!(verbs(&asked(&d)), ["ls", "peek"]);
        assert!(asks(&mut d).is_empty());
        assert_eq!(left(&d), json!({}));
        assert_eq!(pending(&d), json!({}));
    }

    /// Review Focus 5: an enter that does not show is pressed once, and nobody knows whether it went.
    #[tokio::test]
    async fn enter_unconfirmed_is_four_and_goes_once() {
        let (d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        let unconfirmed = json!({"ok": false, "error": "step", "detail": "按了一次回车，字还在输入框里，没有再按", "step": "send", "result": "疑似没生效",
            "check": "noEffect", "pressed": true, "keysPressed": 1, "restored": false, "boxEnd": "mine", "boxLeft": "zq-留下", "title": TITLE});
        says(&d, "key", &unconfirmed, 13);
        let r = app(&d, key(&["enter"])).await;
        // As a send that stopped after its button: the error as the host said it, the code 4.
        assert_eq!((&r["code"], &r["error"], &r["pressed"], &r["keysPressed"]), (&json!(4), &json!("step"), &json!(true), &json!(1)), "{r}");
        assert!(r.get("boxLeft").is_none() && r.get("boxEnd").is_none(), "{r}");
        let got = asked(&d);
        assert_eq!(verbs(&got), ["ls", "peek", "key"]);
        assert_eq!(got.iter().filter(|g| g["keys"] == json!(["enter"])).count(), 1);
        assert_eq!(pending(&d), json!({}));
        // The words are the Host's still.
        assert_eq!(left(&d)["claude-desktop"]["text"], "zq-留下");
        assert_eq!(records(&d).pop().unwrap()["code"], 4);
    }

    #[tokio::test]
    async fn an_enter_without_a_proper_answer_is_unsure() {
        let (d, _) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        says_text(&d, "key", "not json\n", 0);
        assert_eq!(app(&d, key(&["enter"])).await, json!({"ok": false, "error": "unsure", "code": 4, "detail": UNSURE, "device": ID}));
        assert_eq!(pending(&d), json!({}));
        // Without an enter it is the host's failure: nothing may have gone.
        assert_eq!(app(&d, key(&["delete"])).await["code"], 3);
        // A success without its count is none.
        says(&d, "key", &json!({"ok": true, "title": TITLE}), 0);
        assert_eq!(app(&d, key(&["enter"])).await["code"], 4);
    }

    #[tokio::test]
    async fn esc_alone_needs_no_card() {
        let (mut d, _) = mac_with(ID, "Mac-A").await;
        let esc = json!({"ok": true, "title": TITLE, "keysPressed": 1, "box": "东家的字", "boxBefore": "东家的字", "boxChars": 4, "boxMine": false,
            "boxChanged": false, "restored": false, "boxEnd": "other"});
        says(&d, "key", &esc, 0);
        assert_eq!(app(&d, key(&["esc"])).await["code"], 0);
        assert_eq!(verbs(&asked(&d)), ["ls", "key"]);
        assert!(asks(&mut d).is_empty());
        let l = records(&d).pop().unwrap();
        assert_eq!((&l["keys"], &l["before"], &l["after"]), (&json!(["esc"]), &json!("东家的字"), &json!("东家的字")));
    }

    #[tokio::test]
    async fn enter_on_another_mac_asks_here_and_presses_there() {
        let (mut a, _) = mac_with(ID, "Mac-A").await;
        let (mut b, _) = mac_with(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        leave(&b, "zq-留下", 0);
        says(&b, "peek", &peeked(), 0);
        says(&b, "key", &entered(), 0);
        let r = app(&a, there(key(&["enter"]))).await;
        let want = json!({"ok": true, "code": 0, "title": TITLE, "keysPressed": 1, "boxChars": 0, "boxMine": false, "boxChanged": false,
            "sent": true, "wasMinimized": false, "restored": false});
        assert_eq!(r, far(want));
        assert!(asked(&a).is_empty());
        // Each command there finds the app by its list first.
        let got = asked(&b);
        assert_eq!(verbs(&got), ["ls", "ls", "peek", "ls", "key"]);
        let req = json!({"verb": "key", "app": "claude-desktop", "chat": CHAT, "keys": ["enter"], "expect": "zq-留下", "left": "zq-留下",
            "leftTitle": TITLE});
        assert_eq!(got[4], req);
        let title = format!("boss 要往 Mac-B 的 Claude（对话「{CHAT}」）发一句话");
        assert_eq!(asks(&mut a), [ask_of(&format!("app:{OTHER}/claude-desktop"), true, &title, "zq-留下", 100)]);
        assert!(asks(&mut b).is_empty());
        let p = &pending(&b)["claude-desktop"];
        assert_eq!((&p["text"], &p["caller"], &p["origin"]), (&json!("zq-留下"), &json!(ME), &json!(ID)));
        assert_eq!(left(&b), json!({}));
        let (here, there_) = (records(&a), records(&b));
        assert_eq!((here.len(), there_.len()), (1, 1), "{here:?} {there_:?}");
        let (h, t) = (&here[0], &there_[0]);
        assert_eq!((&h["op"], &h["keys"], &h["approval"], &h["text"], &h["to"], &h["app"]), (&json!("key"), &json!(["enter"]), &json!("approved"), &json!("zq-留下"), &json!(OTHER), &json!("claude")));
        assert!(h.get("before").is_none() && h.get("after").is_none(), "{h}");
        assert_eq!((&t["op"], &t["keys"], &t["approval"], &t["text"], &t["from"]), (&json!("key"), &json!(["enter"]), &json!("approved"), &json!("zq-留下"), &json!(ID)));
        assert_eq!((&t["before"], &t["after"]), (&json!("zq-留下"), &json!("")));
        for d in [&a, &b] {
            assert!(!d.service_log().contains("zq-留下"));
        }
        let r = app(&a, there(read())).await;
        assert_eq!((&r["code"], &r["reply"]), (&json!(0), &json!(REPLY)));
    }

    #[tokio::test]
    async fn keys_before_an_enter_on_another_mac_go_first_and_a_wait_says_to_run_enter_alone() {
        let (mut a, says_) = mac_with(ID, "Mac-A").await;
        let (b, _) = mac_with(OTHER, "Mac-B").await;
        meet(&a, &b);
        log_in(&a, &b);
        leave(&b, "zq-留下", 0);
        says(&b, "peek", &peeked(), 0);
        says(&b, "key", &deleted(), 0);
        says_.lock().unwrap().ask = json!({"error": "waiting", "term": ME});
        let r = app(&a, there(key(&["delete", "enter"]))).await;
        assert_eq!(r, far(json!({"ok": false, "error": "waiting", "code": 7, "detail": KEYS_WAITING, "keysPressed": 2})));
        let got = asked(&b);
        assert_eq!(verbs(&got), ["ls", "ls", "key", "ls", "peek"]);
        assert_eq!((&got[2]["keys"], &got[2]["thenEnter"]), (&json!(["delete"]), &json!(true)));
        assert_eq!(asks(&mut a).len(), 1);
        // There, the line of the delete; here, the line of the command.
        assert_eq!(records(&b).pop().unwrap()["keys"], json!(["delete"]));
        assert_eq!(records(&a).pop().unwrap()["keys"], json!(["delete", "enter"]));
        // An app not running there: nothing is pressed, nobody is asked.
        let mut cmd = there(key(&["delete", "enter"]));
        cmd["app"] = json!("grok");
        assert_eq!(app(&a, cmd.clone()).await, far(json!({"ok": false, "error": "not_running", "code": 1, "detail": NOT_RUNNING})));
        cmd["app"] = json!("gpt");
        assert_eq!(app(&a, cmd).await, far(json!({"ok": false, "error": "no_app", "code": 12, "detail": NO_APP})));
        assert_eq!(verbs(&asked(&b)), ["ls", "ls"]);
        assert!(asks(&mut a).is_empty());
    }

    #[tokio::test]
    async fn an_asker_that_goes_while_the_card_for_an_enter_waits_presses_nothing() {
        let (mut d, says_) = mac_with(ID, "Mac-A").await;
        leave(&d, "zq-留下", 0);
        says(&d, "peek", &peeked(), 0);
        says(&d, "key", &entered(), 0);
        says_.lock().unwrap().ask = Value::Null;
        let c = d.client(&[key(&["enter"])]).await;
        while d.next().await["op"] != "ask" {}
        drop(c);
        assert_eq!(d.next().await, "left");
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(verbs(&asked(&d)), ["ls", "peek"]);
        assert_eq!(pending(&d), json!({}));
    }

    /// From another device, an enter comes with the words the owner saw, or is not pressed.
    #[tokio::test]
    async fn an_enter_from_another_device_without_its_words_is_two() {
        let b = mac(OTHER, "Mac-B").await;
        let fp = b.svc.state.identity.fp;
        let op = app_op("key", json!({"app": "claude", "chat": CHAT, "keys": ["enter"], "caller": ME, "approval": "approved"}));
        assert_eq!(served(&b, Some(fp), op).await, json!({"ok": false, "error": "usage", "code": 2, "detail": NO_EXPECT}));
        let op = app_op("key", json!({"app": "claude", "chat": CHAT, "keys": ["tab"], "caller": ME}));
        assert_eq!(served(&b, Some(fp), op).await["detail"], BAD_KEYS);
        assert!(asked(&b).is_empty());
    }

    #[test]
    fn a_far_key_answer_carries_no_box_text() {
        let r = anew(Verb::Key, &json!({"ok": true, "code": 0, "keysPressed": 1, "box": "秘密", "boxBefore": "秘密x", "boxChars": 2}));
        assert_eq!(r, json!({"ok": true, "code": 0, "keysPressed": 1, "boxChars": 2}));
        assert_eq!(anew(Verb::Peek, &json!({"ok": true, "box": "zq"}))["box"], "zq");
        let r = anew(Verb::Key, &json!({"ok": false, "error": "human", "code": 10, "keysPressed": 2, "box": "秘密", "boxLeft": "秘密"}));
        assert_eq!(r, json!({"ok": false, "error": "human", "code": 10, "keysPressed": 2}));
        // One with an enter whose answer is not a proper one may have sent the words, as a send may.
        let enter = json!(["enter"]);
        assert_eq!(super::anew(Verb::Key, &enter, &json!({"ok": true, "title": "t"})), unsure());
        assert_eq!(super::anew(Verb::Key, &enter, &json!({"ok": false, "error": "new_thing", "code": 99})), unsure());
        let delete = json!(["delete"]);
        assert_eq!(super::anew(Verb::Key, &delete, &json!({"ok": true, "title": "t"}))["code"], 3);
        assert_eq!(super::anew(Verb::Key, &delete, &json!({"ok": false, "error": "new_thing", "code": 99}))["code"], 3);
    }
}
