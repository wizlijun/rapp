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
/// How long serve here has to say whether a terminal is there, its start included; that takes it about 8 s at most. Also
/// what [`caller_of`] takes at most, for both its lookups together.
const LOOK_WAIT: Duration = Duration::from_secs(10);
/// This device has no key to reach others with.
const NO_KEY: &str = "no key";
/// This device has no id yet, so nobody can be said to have done this.
const NO_ID: &str = "no id yet";
/// The Host ended a terminal it opened without saying which lessons it used (lesson-used spec §1); nothing was ended.
pub const NO_USED: &str = "no used";
/// It named a lesson its lessons file has not; nothing was ended.
pub const BAD_USED: &str = "bad used";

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
    code::KEEP_FULL,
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
    code::ONLY_HOST,
    code::FAR_CLEAN,
    code::NOT_CLEANED,
    rapp_term::serve::gate::code::DENIED,
    rapp_term::serve::gate::code::WAITING,
    rapp_term::serve::gate::code::ONLY_PERSON,
    rapp_term::serve::risk::RISK_CARD,
    UNKNOWN_DEVICE,
    OLD_DEVICE,
    OFFLINE,
    NO_KEY,
    NO_USED,
    BAD_USED,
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
static VERBS: [Verb; 12] = [
    // `docs`: the Host's row has what it handed the owner that the owner has not opened (rt-docs, `res::docs`); this
    // service adds it, serve never sees it. An older device leaves it out.
    Verb { ipc: "term_ls", word: "ls", op: "told", fields: &["docs"], acts: false, told: &["busy", "terms"] },
    Verb { ipc: "term_find", word: "find", op: "find", fields: &["term"], acts: false, told: &["term", "name", "st"] },
    Verb { ipc: "term_open_cmd", word: "open", op: "open_cmd", fields: &["name", "cwd", "argv", "hold", "no_pin", "note", "keep"], acts: true, told: &["term", "name"] },
    Verb {
        ipc: "term_send",
        word: "send",
        op: "say",
        fields: &["term", "text", "enter", "keys", "answer", "hold", "note", "allow_once", "deny"],
        acts: true,
        told: &["term", "seq", "host_agent"],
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
    Verb { ipc: "term_keep", word: "keep", op: "keep_cmd", fields: &["term", "off"], acts: true, told: &["term", "keep"] },
    Verb { ipc: "term_resume", word: "resume", op: "resume_cmd", fields: &["term", "run"], acts: true, told: &["term", "convo"] },
    // Marked 外部风险 by anyone; taken off once a person allows it on a card (external-risk card spec §3.2).
    Verb { ipc: "term_risk", word: "risk", op: "risk", fields: &["term", "off", "hold"], acts: true, told: &["term", "risk", "name"] },
    // Another device's only with `dry` (term-clean spec §5): a closing one is refused here and there.
    Verb { ipc: "term_clean", word: "clean", op: "clean", fields: &["dry"], acts: true, told: &["terms", "saved", "closed", "forgot", "skipped"] },
    Verb { ipc: "term_clean_undo", word: "clean_undo", op: "clean_undo", fields: &["keys"], acts: true, told: &["reopened", "restored", "failed"] },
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
            "risk" => Some("risk"),
            "clean" if args["dry"] != true => Some("clean"),
            "clean_undo" => Some("clean_undo"),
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
            // Each one it opens again opens a window.
            "clean_undo" => {
                let keys: Vec<String> = args["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str().map(String::from)).collect();
                crate::term::restore_wait(&keys).max(OPEN_WAIT)
            }
            "send" | "open" | "risk" => self.wait() + Duration::from_secs(args["hold"].as_u64().unwrap_or(HOLD).min(HOLD_MAX)),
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
/// from an end; its answer is still waited for, so that the trace has it. `peer_pid`, the process at the other end of the
/// IPC, goes to serve with the caller: a program keeps the `RAPP_TERM` it was started with when it is taken up again in
/// another terminal (host send spec §4.1), and serve, which looks the caller up anyway, then takes the terminal that process
/// runs in. Its answer says so (`caller`), for the trace only.
pub async fn handle(state: &Arc<State>, cmd: &Value, peer_pid: Option<u32>, left: impl Future<Output = ()>) -> Value {
    tokio::pin!(left);
    let to = target(state, &cmd["device"]);
    if let Ok(Some((device, name))) = &to {
        // Only a person in the app closes another device's terminals (term-clean spec §5).
        if cmd["cmd"] == "term_clean_undo" || (cmd["cmd"] == "term_clean" && cmd["dry"] != true) {
            let mut v = err(code::FAR_CLEAN);
            (v["device"], v["device_name"]) = (json!(device), json!(name));
            return v;
        }
        let mut v = far::ask(state, device, cmd, peer_pid, left).await;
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
        let mut req = request(verb, args, id.as_deref().unwrap_or_default(), caller.as_ref(), None)?;
        // Taking a mark off goes by the process also when it names no terminal (external-risk card spec §4.3).
        if let (true, true, Some(pid)) = (verb.acts, caller.is_some() || matches!(verb.word, "risk" | "clean" | "clean_undo"), peer_pid) {
            req["caller_pid"] = json!(pid);
        }
        Ok((verb, req))
    });
    #[cfg(feature = "full")]
    let lessons = match (&asked, caller.as_ref()) {
        (Ok((verb, req)), Some(caller)) if verb.word == "end" => lessons_asked(state, caller, !req["caller_pid"].is_null()).await,
        _ => None,
    };
    // The JetKVM build has no Host, so no lessons to name (rapp-edge design §3.1).
    #[cfg(not(feature = "full"))]
    let lessons: Option<std::convert::Infallible> = None;
    let mut v = match asked {
        Ok((verb, req)) => match lessons {
            #[cfg(feature = "full")]
            Some(asked) => end_with_lessons(state, verb, &req, &cmd["used"], asked, left).await,
            #[cfg(not(feature = "full"))]
            Some(never) => match never {},
            None => crate::term::local_watched(state, &req, Within::Up(verb.wait_for(&req)), left, verb.silent()).await,
        },
        Err(e) => err(e),
    };
    if let Some(verb) = verb {
        to_the_host(state, verb, &mut v);
        risk_named(state, verb, &mut v).await;
        with_docs(state, verb, cmd, &mut v).await;
    }
    let caller = done_for(state, caller, &mut v);
    if let (Some(op), Some(id)) = (traced, &id) {
        trace(state, id, op, caller.as_ref(), None, &v);
    }
    v["device"] = json!(id);
    v
}

/// The answer `v` to a `term_ls` asked with `docs` (`asked`): the Host's row with them (rt-docs, `res::docs::attach`).
#[cfg(feature = "full")]
async fn with_docs(state: &Arc<State>, verb: &Verb, asked: &Value, v: &mut Value) {
    if verb.word == "ls" && asked["docs"] == true && v["ok"] == true {
        crate::res::docs::attach(state, v).await;
    }
}

/// The JetKVM build has no Host, so nothing it handed over.
#[cfg(not(feature = "full"))]
async fn with_docs(_state: &Arc<State>, _verb: &Verb, _asked: &Value, _v: &mut Value) {}

/// The JetKVM build has no Host (rapp-edge design §3.1): nothing to say.
#[cfg(not(feature = "full"))]
fn to_the_host(_state: &State, _verb: &Verb, _v: &mut Value) {}

/// `v`, the answer to a send that went to this device's Host's terminal, says so (`host_agent`): `rapp term send` then
/// points to `rapp host send` (host-send spec §5).
#[cfg(feature = "full")]
fn to_the_host(state: &State, verb: &Verb, v: &mut Value) {
    if verb.word != "send" || v["ok"] != true {
        return;
    }
    let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner());
    if host.as_ref().and_then(|h| h.term.as_deref()).is_some_and(|term| v["term"] == term) {
        v["host_agent"] = json!(true);
    }
}

/// `v`, the answer to a `risk` that went, with the terminal's name: what the command line says it marked.
async fn risk_named(state: &Arc<State>, verb: &Verb, v: &mut Value) {
    let Some(term) = term_id(&v["term"]).filter(|_| verb.word == "risk" && v["ok"] == true) else { return };
    let r = crate::term::local(state, &json!({"op": "find", "term": term}), LOOK_WAIT).await;
    if let Some(name) = r["name"].as_str().filter(|_| r["ok"] == true) {
        v["name"] = json!(name);
    }
}

/// The caller serve did it for, as the trace has it: the given one, or the terminal the process that ran the command runs
/// in when serve took that one (its answer's `caller`, which is taken out of it).
fn done_for(state: &State, caller: Option<Caller>, v: &mut Value) -> Option<Caller> {
    let took = v.as_object_mut().and_then(|o| o.remove("caller"));
    match (caller, took.as_ref().and_then(term_id)) {
        (Some(given), Some(term)) if given.term != term => {
            state.log.event(Lvl::Info, "term_caller_by_process", json!({"given": given.term, "term": term}));
            Some(Caller { term: term.into(), ..given })
        }
        (caller, _) => caller,
    }
}

/// Lessons the Host must name for an end (lesson-used spec §1): its directory, the numbered entries, and, when the caller
/// was not given as the Host's terminal, that terminal: serve may still take it for the caller ([`handle`]).
#[cfg(feature = "full")]
struct LessonsAsked {
    dir: std::path::PathBuf,
    entries: Vec<rapp_patrol::lessons::Entry>,
    only_for: Option<String>,
}

/// The lessons, when `caller` is this device's Host's terminal and its directory asks for them (lesson-used spec §1:
/// `rapp-host.json`'s `lessons.ask`, a lessons file with numbered entries); with `by_process` (serve is told the
/// process that ran the command) also for another caller, which serve may find to be the Host's terminal by that process.
/// Whether the terminal to end is the caller's is serve's to say.
#[cfg(feature = "full")]
async fn lessons_asked(state: &State, caller: &Caller, by_process: bool) -> Option<LessonsAsked> {
    let (dir, only_for) = {
        let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner());
        let host = host.as_ref()?;
        let term = host.term.as_deref()?;
        match term == caller.term {
            true => (host.dir.clone(), None),
            false if by_process => (host.dir.clone(), Some(term.to_string())),
            false => return None,
        }
    };
    let d = dir.clone();
    let entries = tokio::task::spawn_blocking(move || rapp_patrol::lessons::asked(&d)).await.ok()??;
    Some(LessonsAsked { dir, entries, only_for })
}

/// An end by the Host, which must name which of the entries it used (lesson-used spec §1, §2): serve says first whether
/// the terminal is the Host's to end, and for whom it would end it; then `used` is looked at; ended, one line goes to
/// `used.jsonl`. Nothing is written for an end that was refused or may not have happened. A line that cannot be written
/// leaves the end as it is, with `used_error`. An end that serve would do for another caller than the Host's terminal
/// (`only_for`) is done as any.
#[cfg(feature = "full")]
async fn end_with_lessons(
    state: &Arc<State>,
    verb: &Verb,
    req: &Value,
    used: &Value,
    LessonsAsked { dir, entries, only_for }: LessonsAsked,
    mut left: std::pin::Pin<&mut impl Future<Output = ()>>,
) -> Value {
    let mut check = req.clone();
    check["check"] = json!(true);
    let checked = crate::term::local_watched(state, &check, Within::Up(verb.wait()), left.as_mut(), code::BUSY).await;
    if checked["ok"] != true {
        return checked;
    }
    if only_for.is_some_and(|host| term_id(&checked["caller"]) != Some(host.as_str())) {
        return crate::term::local_watched(state, req, Within::Up(verb.wait_for(req)), left, verb.silent()).await;
    }
    let used: Option<Vec<u32>> = used.as_array().and_then(|a| a.iter().map(|n| n.as_u64().and_then(|n| u32::try_from(n).ok())).collect());
    let Some(used) = used else {
        return json!({"ok": false, "error": NO_USED, "term": checked["term"], "lessons": entries, "caller": checked["caller"]});
    };
    let unknown = rapp_patrol::lessons::unknown(&used, &entries);
    if !unknown.is_empty() {
        return json!({"ok": false, "error": BAD_USED, "term": checked["term"], "unknown": unknown, "lessons": entries, "caller": checked["caller"]});
    }
    let mut v = crate::term::local_watched(state, req, Within::Up(verb.wait_for(req)), left, verb.silent()).await;
    if v["ok"] == true {
        let term = term_id(&v["term"]).or(term_id(&checked["term"])).unwrap_or_default().to_string();
        let record = rapp_patrol::lessons::Record::new(&chrono::Local::now(), &term, checked["name"].as_str().unwrap_or_default(), &used, &entries);
        let wrote = tokio::task::spawn_blocking(move || rapp_patrol::lessons::append(&dir, &record)).await.unwrap_or_else(|e| Err(e.to_string()));
        if let Err(e) = wrote {
            state.log.event(Lvl::Warn, "lessons_used_failed", json!({}));
            v["used_error"] = json!(e);
        }
    }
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

/// The terminal of this device that process `pid` runs in, by its id and name (rapp-term's `whose`); none when it runs in
/// none. `Err`: serve cannot say (the nearest terminal above it did not answer, or serve did not).
pub(crate) async fn whose(state: &Arc<State>, pid: u32) -> Result<Option<(String, String)>, ()> {
    let v = crate::term::ask(state, &json!({"op": "whose", "pid": pid})).await.map_err(|_| ())?;
    if v["ok"] != true {
        return if v["error"] == "not found" { Ok(None) } else { Err(()) };
    }
    Ok(term_id(&v["term"]).map(|term| (term.into(), v["name"].as_str().unwrap_or_default().into())))
}

/// Who runs a command on this device, as `(id, name, number)`: the number is what `rapp term ls` shows first, the id. The
/// live terminal `rapp_term` (the command's `RAPP_TERM`) names; when it names none, the one the process `peer_pid` runs in
/// (host send spec §4.1: `RAPP_TERM` stays as it was when a program is taken up again in another terminal); none: no
/// terminal, the command line. So it is while terminal sessions are off.
/// Both lookups together take `LOOK_WAIT` at most: what is not known by then is the command line. `Err`: the terminal the
/// process runs in did not answer, so it cannot be told from the command line (the asker hears `busy`).
pub(crate) async fn caller_of(state: &Arc<State>, rapp_term: Option<&str>, peer_pid: Option<u32>) -> Result<Option<(String, String, String)>, ()> {
    // Off, no terminal of this device runs anything; nor is a worker started to say so.
    if !crate::term::usable(state) {
        return Ok(None);
    }
    let until = tokio::time::Instant::now() + LOOK_WAIT;
    if let Some(term) = rapp_term.filter(|t| is_id(t)) {
        let told = tokio::time::timeout_at(until, crate::term::ask_for(state, &json!({"op": "told"}), LOOK_WAIT)).await;
        if let Ok(Ok(v)) = told {
            if let Some(row) = v["terms"].as_array().into_iter().flatten().find(|r| r["id"] == term) {
                return Ok(Some((term.into(), row["name"].as_str().unwrap_or_default().into(), term.into())));
            }
        }
    }
    let Some(pid) = peer_pid else { return Ok(None) };
    let Ok(found) = tokio::time::timeout_at(until, whose(state, pid)).await else { return Ok(None) };
    Ok(found?.map(|(term, name)| (term.clone(), name, term)))
}

/// What serve is asked for `verb` with `args` (its [`Verb::args`]) on this device, `here`; `far` goes with a `caller` on another.
fn request(verb: &Verb, args: Value, here: &str, caller: Option<&Caller>, far: Option<&Far>) -> Result<Value, &'static str> {
    let mut req = args;
    // Not serve's: the service answers it (`with_docs`).
    if let Some(o) = req.as_object_mut() {
        o.remove("docs");
    }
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
            handle(&self.svc.state, &cmd, None, std::future::pending()).await
        }

        /// [`Dev::ask`] by the process `pid` at the other end of the IPC.
        pub(crate) async fn ask_from(&self, cmd: Value, pid: Option<u32>) -> Value {
            handle(&self.svc.state, &cmd, pid, std::future::pending()).await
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

    #[tokio::test]
    async fn clean_goes_to_serve_with_the_caller() {
        let mut d = dev(|req| match req["op"].as_str() {
            Some("clean") => Some(json!({"ok": true, "closed": [], "forgot": [], "skipped": []})),
            Some("clean_undo") => Some(json!({"ok": true, "reopened": [], "restored": [], "failed": []})),
            _ => Some(json!({"ok": true})),
        })
        .await;
        assert_eq!(d.ask(json!({"cmd": "term_clean", "caller": ME, "dry": true})).await["ok"], true);
        let asked = loop {
            let v = d.next().await;
            if v["op"] == "clean" {
                break v;
            }
        };
        assert_eq!((asked["here"].clone(), asked["caller"]["term"].clone(), asked["dry"].clone()), (json!(ID), json!(ME), json!(true)));
        // Only a closing one leaves a line.
        assert!(d.files().is_empty());
        assert_eq!(d.ask(json!({"cmd": "term_clean", "caller": ME})).await["closed"], json!([]));
        assert_eq!(d.ask(json!({"cmd": "term_clean_undo", "caller": ME, "keys": ["k"]})).await["failed"], json!([]));
        let ops: Vec<String> = d.results().into_iter().map(|r| r.0).collect();
        assert_eq!(ops, ["clean", "clean_undo"]);
    }

    #[tokio::test]
    async fn clean_on_another_device_only_looks() {
        let mut d = dev(|_| Some(json!({"ok": true}))).await;
        for cmd in [json!({"cmd": "term_clean", "device": OTHER, "caller": ME}), json!({"cmd": "term_clean_undo", "device": OTHER, "keys": ["k"]})] {
            let r = d.ask(cmd.clone()).await;
            assert_eq!(r, json!({"ok": false, "error": code::FAR_CLEAN, "device": OTHER, "device_name": "Mac-B"}), "{cmd}");
        }
        assert!(d.asked.try_recv().is_err(), "nothing was asked");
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
            let r = handle(&state, &cmd, None, std::future::pending()).await;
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

    /// A text sent to the Host's terminal says so, for `rapp term send` to point to `rapp host send` (host-send spec §5).
    #[tokio::test]
    async fn a_send_to_the_host_says_so() {
        let d = dev(|req| Some(json!({"ok": true, "term": req["term"], "seq": 3, "text": "x"}))).await;
        let send = |term: &str| json!({"cmd": "term_send", "term": term, "text": "x"});
        assert!(d.ask(send(CHILD)).await.get("host_agent").is_none(), "no Host");
        *d.svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: "/h".into(), name: "host".into(), program: String::new(), term: Some(CHILD.into()) });
        let r = d.ask(send(CHILD)).await;
        assert_eq!((&r["ok"], &r["host_agent"]), (&json!(true), &json!(true)), "{r}");
        assert!(d.ask(send(ME)).await.get("host_agent").is_none(), "another terminal");
        assert!(d.ask(json!({"cmd": "term_read", "term": CHILD})).await.get("host_agent").is_none(), "only a send");
    }

    // ---- the lessons the Host used (lesson-used spec) ----

    const LESSONS: &str = "# 经验\n## 3 小弟一直在用 Sonnet\n原因\n## 4 测试全过就收了\n";

    /// A device whose Host runs in `ME` with a Host directory of `config` and `lessons`; serve answers a check with
    /// `checked` and an end with `ended`.
    async fn host_dev(config: &str, lessons: &str, checked: Value, ended: Value) -> (Dev, tempfile::TempDir) {
        let host = tempfile::tempdir().unwrap();
        std::fs::write(host.path().join("rapp-host.json"), config).unwrap();
        std::fs::write(host.path().join("LESSONS.md"), lessons).unwrap();
        let d = dev(move |req| Some(if req["check"] == true { checked.clone() } else { ended.clone() })).await;
        *d.svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: host.path().into(), name: "host".into(), program: String::new(), term: Some(ME.into()) });
        (d, host)
    }

    fn checked_ok() -> Value {
        json!({"ok": true, "term": CHILD, "name": "kid", "checked": true})
    }

    fn used_lines(host: &tempfile::TempDir) -> Vec<Value> {
        let text = std::fs::read_to_string(host.path().join(".rapp-host/used.jsonl")).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn end_by(caller: &str, used: Value) -> Value {
        json!({"cmd": "term_end", "caller": caller, "term": "kid", "used": used})
    }

    /// What serve was asked, as far as it is told now.
    async fn all_asked(d: &mut Dev) -> Vec<Value> {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut out = Vec::new();
        while let Ok(v) = d.asked.try_recv() {
            out.push(v);
        }
        out
    }

    #[tokio::test]
    async fn the_host_names_its_lessons_or_ends_nothing() {
        let (mut d, host) = host_dev("{}", LESSONS, checked_ok(), json!({"ok": true, "term": CHILD})).await;
        let listed = json!([{"n": 3, "title": "小弟一直在用 Sonnet"}, {"n": 4, "title": "测试全过就收了"}]);
        // Without: only checked.
        let r = d.ask(end_by(ME, Value::Null)).await;
        assert_eq!(r, json!({"ok": false, "error": NO_USED, "term": CHILD, "lessons": listed, "device": ID}));
        let asked = all_asked(&mut d).await;
        assert_eq!(asked, [json!({"op": "end_own", "here": ID, "caller": {"dev": ID, "term": ME}, "term": "kid", "check": true})]);
        // One it has not: the same.
        let r = d.ask(end_by(ME, json!([3, 99]))).await;
        assert_eq!(r, json!({"ok": false, "error": BAD_USED, "term": CHILD, "unknown": [99], "lessons": listed, "device": ID}));
        assert_eq!(all_asked(&mut d).await.len(), 1);
        assert!(used_lines(&host).is_empty());
        // None, then 3 and 4: ended, a line each.
        assert_eq!(d.ask(end_by(ME, json!([]))).await, json!({"ok": true, "term": CHILD, "device": ID}));
        let asked = all_asked(&mut d).await;
        assert_eq!((asked.len(), asked[1].get("check")), (2, None), "{asked:?}");
        assert_eq!(d.ask(end_by(ME, json!([3, 4]))).await["ok"], true);
        let lines = used_lines(&host);
        assert_eq!(lines.len(), 2);
        assert_eq!((&lines[0]["lessons"], &lines[0]["titles"], &lines[0]["term"], &lines[0]["name"]), (&json!([]), &json!({}), &json!(CHILD), &json!("kid")));
        assert_eq!(lines[1]["lessons"], json!([3, 4]));
        assert_eq!(lines[1]["titles"], json!({"3": "小弟一直在用 Sonnet", "4": "测试全过就收了"}));
        assert_eq!(lines[1]["day"], json!(chrono::Local::now().format("%Y-%m-%d").to_string()));
        // The trace has each end, with what came of it.
        let results: Vec<String> = d.results().into_iter().map(|(_, _, r)| r).collect();
        assert_eq!(results, [NO_USED, BAD_USED, "ok", "ok"]);
    }

    #[tokio::test]
    async fn not_the_hosts_terminal_is_refused_as_before() {
        let not_own = json!({"error": code::NOT_OWN, "term": CHILD});
        let (mut d, host) = host_dev("{}", LESSONS, not_own.clone(), json!({"ok": true, "term": CHILD})).await;
        for used in [Value::Null, json!([3])] {
            let r = d.ask(end_by(ME, used)).await;
            assert_eq!(r, json!({"ok": false, "error": code::NOT_OWN, "term": CHILD, "device": ID}));
        }
        assert!(all_asked(&mut d).await.iter().all(|a| a["check"] == true));
        assert!(used_lines(&host).is_empty());
    }

    #[tokio::test]
    async fn an_end_that_did_not_happen_writes_nothing() {
        for ended in [json!({"error": code::UNSURE, "term": CHILD}), json!({"error": "a\nb"}), json!({"error": code::BUSY, "term": CHILD})] {
            let (d, host) = host_dev("{}", LESSONS, checked_ok(), ended.clone()).await;
            let r = d.ask(end_by(ME, json!([3]))).await;
            assert_eq!(r["ok"], false, "{ended}");
            assert!(used_lines(&host).is_empty(), "{ended}");
        }
    }

    #[tokio::test]
    async fn not_asked_ends_as_before_and_writes_nothing() {
        let ended = json!({"ok": true, "term": CHILD});
        let template = include_str!("../../../integrations/host/docs/LESSONS.md");
        // The default template; `ask` false; another terminal than the Host's; no lessons file named.
        for (config, lessons, caller) in [
            ("{}", template, ME),
            (r#"{"lessons": {"ask": false}}"#, LESSONS, ME),
            ("{}", LESSONS, CHILD),
            (r#"{"files": {"lessons": null}}"#, LESSONS, ME),
            ("{nope", LESSONS, ME),
        ] {
            for used in [Value::Null, json!([3])] {
                let (mut d, host) = host_dev(config, lessons, checked_ok(), ended.clone()).await;
                assert_eq!(d.ask(end_by(caller, used.clone())).await, json!({"ok": true, "term": CHILD, "device": ID}), "{config} {caller} {used}");
                let asked = all_asked(&mut d).await;
                assert_eq!((asked.len(), asked[0].get("check")), (1, None), "{config} {caller}: {asked:?}");
                assert!(used_lines(&host).is_empty(), "{config} {caller} {used}");
            }
        }
        // No Host at all.
        let (mut d, host) = host_dev("{}", LESSONS, checked_ok(), ended.clone()).await;
        *d.svc.state.host_now.lock().unwrap() = None;
        assert_eq!(d.ask(end_by(ME, Value::Null)).await["ok"], true);
        assert_eq!(all_asked(&mut d).await.len(), 1);
        assert!(used_lines(&host).is_empty());
    }

    #[tokio::test]
    async fn a_line_that_cannot_be_written_leaves_the_end() {
        let (d, host) = host_dev("{}", LESSONS, checked_ok(), json!({"ok": true, "term": CHILD})).await;
        // `.rapp-host` is a file.
        std::fs::write(host.path().join(".rapp-host"), "x").unwrap();
        let r = d.ask(end_by(ME, json!([3]))).await;
        assert_eq!(r["ok"], true);
        assert!(r["used_error"].as_str().is_some_and(|e| !e.is_empty()), "{r}");
    }

    /// Serve's answers for [`caller_of`]: `ME` is a live terminal called boss, and process 42 runs in `CHILD`.
    fn callers(req: &Value) -> Option<Value> {
        Some(match req["op"].as_str() {
            Some("told") => json!({"ok": true, "busy": false, "terms": [{"id": ME, "name": "boss"}]}),
            Some("whose") if req["pid"] == 42 => json!({"ok": true, "term": CHILD, "name": "kid"}),
            Some("whose") if req["pid"] == 9 => json!({"error": "text terminal busy"}),
            _ => json!({"error": "not found"}),
        })
    }

    #[tokio::test]
    async fn the_caller_is_its_rapp_term_else_the_terminal_its_process_runs_in() {
        let d = dev(callers).await;
        let s = &d.svc.state;
        let row = |id: &str, name: &str| Some((id.to_string(), name.to_string(), id.to_string()));
        assert_eq!(caller_of(s, Some(ME), Some(42)).await, Ok(row(ME, "boss")));
        assert_eq!(caller_of(s, Some(ME), None).await, Ok(row(ME, "boss")));
        // One that is no more (taken up again in another terminal), not an id, or none: by the process.
        let stale = "term:pty:00000000000000cc";
        assert_eq!(caller_of(s, Some(stale), Some(42)).await, Ok(row(CHILD, "kid")));
        assert_eq!(caller_of(s, Some("boss"), Some(42)).await, Ok(row(CHILD, "kid")));
        assert_eq!(caller_of(s, None, Some(42)).await, Ok(row(CHILD, "kid")));
        assert_eq!(whose(s, 42).await, Ok(Some((CHILD.to_string(), "kid".to_string()))));
        // The terminal it runs in does not answer: not the command line, it cannot be said.
        assert_eq!(whose(s, 9).await, Err(()));
        assert_eq!(caller_of(s, Some(stale), Some(9)).await, Err(()));
        assert_eq!(whose(s, 7).await, Ok(None));
        // In no terminal: the command line.
        assert_eq!(caller_of(s, Some(stale), None).await, Ok(None));
        assert_eq!(caller_of(s, None, Some(7)).await, Ok(None));
        assert_eq!(caller_of(s, None, None).await, Ok(None));
    }

    /// While terminal sessions are off no terminal of this device runs anything: `host send` is from the command line, and
    /// no worker is started to say so (here: serve is asked nothing).
    #[tokio::test]
    async fn with_terminals_off_the_caller_is_the_command_line() {
        let mut d = dev(callers).await;
        std::fs::write(crate::term::path(&d.svc.state), r#"{"allow":false}"#).unwrap();
        assert_eq!(caller_of(&d.svc.state, Some(ME), Some(42)).await, Ok(None));
        assert_eq!(caller_of(&d.svc.state, None, Some(42)).await, Ok(None));
        assert!(d.asked.try_recv().is_err());
    }

    /// A program keeps the `RAPP_TERM` it was started with when it is taken up again in another terminal (host send spec
    /// §4.1). Serve is told the process at the other end (`caller_pid`) with the caller, and looks that up as it does anyway:
    /// nothing is asked first. When it took the terminal that process runs in, its answer says so: the trace has that one,
    /// the answer not. Not told without a caller, without a peer, or for a command whose caller serve is not told.
    #[tokio::test]
    async fn serve_is_told_the_process_that_ran_it() {
        let stale = "term:pty:00000000000000cc";
        let end = |caller: Option<&str>| json!({"cmd": "term_end", "term": "w", "caller": caller});
        // `RAPP_TERM`, the peer, what serve is told of the caller and its process, the one it took, and the one in the trace.
        type Case<'a> = (Option<&'a str>, Option<u32>, (Option<&'a str>, Option<u64>), Option<&'static str>, Option<&'a str>);
        let cases: [Case; 6] = [
            (Some(ME), Some(42), (Some(ME), Some(42)), None, Some(ME)),
            (Some(stale), Some(42), (Some(stale), Some(42)), Some(CHILD), Some(CHILD)),
            (Some(stale), Some(7), (Some(stale), Some(7)), None, Some(stale)),
            (Some(stale), None, (Some(stale), None), None, Some(stale)),
            (None, Some(42), (None, None), None, None),
            (Some("boss"), Some(42), (None, None), None, None),
        ];
        for (caller, pid, told, took, traced) in cases {
            let mut d = dev(move |_| Some(json!({"ok": true, "term": CHILD, "caller": took}))).await;
            let r = d.ask_from(end(caller), pid).await;
            assert_eq!((&r["ok"], r.get("caller")), (&json!(true), None), "{caller:?} {pid:?}");
            let req = d.next().await;
            assert_eq!(req["op"], "end_own", "{caller:?} {pid:?}");
            assert_eq!((req["caller"]["term"].as_str(), req["caller_pid"].as_u64()), told, "{caller:?} {pid:?}");
            assert!(d.asked.try_recv().is_err(), "one request: {caller:?} {pid:?}");
            assert_eq!(d.lines()[0]["caller"]["term"].as_str(), traced, "{caller:?} {pid:?}");
        }
        // A command that changes nothing is not told who asks.
        let mut d = dev(|_| Some(json!({"ok": true, "term": CHILD}))).await;
        d.ask_from(json!({"cmd": "term_read", "term": "w", "caller": stale}), Some(42)).await;
        let req = d.next().await;
        assert_eq!((req["op"].as_str(), req.get("caller"), req.get("caller_pid")), (Some("read"), None, None));
    }

    /// The Host taken up again in another terminal keeps its old `RAPP_TERM`: serve takes the terminal it runs in, the Host's
    /// (its check says so), and the Host names its lessons all the same. Another caller's end is done as any once checked; one
    /// without its process is not checked first.
    #[tokio::test]
    async fn the_host_by_its_process_names_its_lessons_too() {
        let stale = "term:pty:00000000000000cc";
        let mut for_host = checked_ok();
        for_host["caller"] = json!(ME);
        let (mut d, host) = host_dev("{}", LESSONS, for_host, json!({"ok": true, "term": CHILD, "caller": ME})).await;
        let r = d.ask_from(end_by(stale, Value::Null), Some(42)).await;
        assert_eq!((&r["error"], r.get("caller")), (&json!(NO_USED), None), "{r}");
        let asked = all_asked(&mut d).await;
        assert_eq!((asked.len(), &asked[0]["check"], &asked[0]["caller_pid"]), (1, &json!(true), &json!(42)));
        assert_eq!(d.ask_from(end_by(stale, json!([3])), Some(42)).await["ok"], true);
        assert_eq!(used_lines(&host)[0]["lessons"], json!([3]));
        assert!(d.lines().iter().all(|l| l["caller"]["term"] == ME));
        // Another's.
        let (mut d, host) = host_dev("{}", LESSONS, checked_ok(), json!({"ok": true, "term": CHILD})).await;
        assert_eq!(d.ask_from(end_by(stale, Value::Null), Some(42)).await, json!({"ok": true, "term": CHILD, "device": ID}));
        let asked = all_asked(&mut d).await;
        assert_eq!((asked.len(), &asked[0]["check"], asked[1].get("check")), (2, &json!(true), None), "{asked:?}");
        assert_eq!(d.ask(end_by(stale, Value::Null)).await["ok"], true);
        assert_eq!(all_asked(&mut d).await.len(), 1);
        assert!(used_lines(&host).is_empty());
    }

    /// Serve that does not answer: both lookups give up together after `LOOK_WAIT`, so the far send still has its whole
    /// time within the CLI's (far.rs `a_host_send_has_time_for_its_reply`).
    #[tokio::test]
    async fn the_caller_is_looked_up_within_look_wait() {
        let d = dev(|_| None).await;
        tokio::time::pause();
        let began = tokio::time::Instant::now();
        assert_eq!(caller_of(&d.svc.state, Some(ME), Some(42)).await, Ok(None));
        let took = began.elapsed();
        tokio::time::resume();
        assert!(took <= LOOK_WAIT + Duration::from_millis(100), "{took:?}");
    }
}
