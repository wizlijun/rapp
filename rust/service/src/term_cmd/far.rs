//! The `rapp term` commands between devices (`Op::TermCmd`): [`ask`] has another device do one that was typed here,
//! [`serve`] does one that was typed on another, and [`follow`] passes on the terminal lists of another.
//!
//! Whose a terminal is, its own device decides. What that one cannot look up, the device of the caller tells it: what the
//! caller is called now, and whether the terminal that opened another is gone. Which device that is, only its hello says.

use super::{caller, is_id, outcome, request, risk_named, term_id, trace, Verb, LOOK_WAIT, NO_ID, OFFLINE, OLD_DEVICE, OPEN_WAIT, UNKNOWN_DEVICE, VERBS};
#[cfg(feature = "full")]
use crate::host::plan::NO_HOST;
use crate::peer::log_request;
use crate::pipe::PipeErr;
#[cfg(feature = "full")]
use crate::res::serve::taken;
use crate::state::{Peer, State};
use crate::term::{finish, Within};
use rapp_conn::dial::reply_wait;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, read_json, write_json, MAX_LINE};
use rapp_net::log::Lvl;
use rapp_net::msg::{FarCaller, Op};
use rapp_term::by::{Caller, Far};
use rapp_term::id::TermId;
use rapp_term::serve::commands::code;
use rapp_term::serve::BAD_REQUEST;
use serde_json::{json, Value};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::timeout;

/// How long one command may take in all: the CLI waits 150 s for an open or a resume and 75 s for any other.
const OPEN_ALL: Duration = Duration::from_secs(146);
const ALL: Duration = Duration::from_secs(72);
/// The same for `rapp host send --on`: the way found and the whole reply (60 s), well within the CLI's 110 s.
const HOST_SEND_ALL: Duration = Duration::from_secs(97);
/// How long finding the way to the other device may take: a connection that is dead and does not know it yet costs 20 s.
const PING_WAIT: Duration = Duration::from_secs(33);
/// How long the other device has to take a reply: it waits no longer for one that can be long.
const TAKE_WAIT: Duration = Duration::from_secs(25);
/// How long before the asking device gives up (`reply_wait`) it has an answer, if only that there is none: giving up, it
/// closes the connection with all that goes over it.
const SPARE: Duration = Duration::from_secs(4);

const BAD_REPLY: &str = "bad reply";
const LEFT: &str = "the asker left before this was asked";
/// Serve could not read what it was asked.
const BAD_ARGS: &str = "bad arguments";

/// The longest name of a caller that is taken from another device, in characters.
const NAME_MAX: usize = 255;

/// The `term_cmd` that is a line to the Host of the device (`rapp host send --on`, host-send spec 2026-12-13 §2).
const HOST_SEND: &str = "host_send";
/// What a device that has no name to go by is called in the source of a line to the Host.
const UNNAMED: &str = "另一台设备";

/// What a list says of each terminal.
/// How long a send or an open from another device waits for a person here, at most: a request between two devices has
/// a fixed time.
const FAR_HOLD: u64 = 10;

const ROW: &[&str] = &[
    "id", "name", "st", "fg", "cwd", "by", "ps", "resume", "host_agent", "keep", "adopted", "restarted", "restart_ran", "card", "notes", "ai", "need", "risk",
    "external_round",
    // What the Host handed the owner and the owner has not opened (rt-docs): only with `docs`, on the Host's row.
    "docs",
];

/// The answer of the device `id` to the IPC command `cmd`, made anew. Once `left` completes nothing more is asked of it, and
/// it sees a request it has closed, which keeps it from what it has not begun. `peer_pid`, the process that ran it, goes
/// with the lookup of its caller here ([`called`]).
pub async fn ask(state: &Arc<State>, id: &str, cmd: &Value, peer_pid: Option<u32>, left: impl Future<Output = ()>) -> Value {
    let verb = match Verb::far(cmd) {
        Ok(verb) => verb,
        Err(e) => return err(e),
    };
    let own = state.cfg.lock().unwrap().id.clone();
    let traced = verb.traced(cmd);
    // While the other device may be changing something.
    let sent = AtomicBool::new(false);
    // The terminal of this device it was done for, when that is not the one `RAPP_TERM` names.
    let took = std::sync::Mutex::new(None);
    let silent = |unsent: &str| err(if sent.load(Ordering::Relaxed) { code::UNSURE } else { unsent });
    let v = if own.is_none() && traced.is_some() {
        err(NO_ID)
    } else {
        let all = if verb.wait() == OPEN_WAIT { OPEN_ALL } else { ALL };
        tokio::select! {
            biased;
            () = left => silent(LEFT),
            r = timeout(all, done_there(state, id, verb, cmd, peer_pid, &sent, &took)) => match r {
                Ok(r) => r.unwrap_or_else(|e| err(&e)),
                Err(_) => silent(OFFLINE),
            },
        }
    };
    if let (Some(op), Some(own)) = (traced, &own) {
        let took = took.into_inner().unwrap_or_else(|e| e.into_inner());
        let caller = caller(cmd, own).map(|c| Caller { term: took.unwrap_or(c.term), ..c });
        trace(state, own, op, caller.as_ref(), Some(id), &v);
    }
    v
}

/// [`ask`], however long it takes; the error is why the other device gave no answer, or was not asked. `took` gets the
/// terminal the caller was taken for when that is another than the given one.
async fn done_there(
    state: &Arc<State>,
    id: &str,
    verb: &Verb,
    cmd: &Value,
    peer_pid: Option<u32>,
    sent: &AtomicBool,
    took: &std::sync::Mutex<Option<String>>,
) -> Result<Value, String> {
    let traced = verb.traced(cmd);
    let mut host = false;
    let who = match term_id(&cmd["caller"]).filter(|_| traced.is_some()) {
        Some(given) => called(state, given, peer_pid).await?.map(|(term, name, h)| {
            host = h;
            if term != given {
                state.log.event(Lvl::Info, "term_caller_by_process", json!({"given": given, "term": term}));
                *took.lock().unwrap_or_else(|e| e.into_inner()) = Some(term.clone());
            }
            FarCaller { term, name, gone: None }
        }),
        None => None,
    };
    // The Host names the model of each 小弟 it sends off, on another device too (model tier spec §3): this side knows it
    // is the Host's, the other does not.
    if host && verb.word == "open" && crew_without_model(&cmd["argv"]) {
        return Ok(err(code::NO_MODEL));
    }
    if who.is_none() && matches!(traced, Some("end" | "answer" | "park" | "resume")) {
        return Err(code::NO_CALLER.into());
    }
    let op = |caller: Option<FarCaller>| Op::TermCmd { cmd: verb.word.into(), caller, args: verb.args(cmd) };
    let first = op(who.clone());
    if first.once() {
        // It may go out again, so it finds the way for what may not.
        let pong = timeout(PING_WAIT, crate::pipe::request(state, id, &Op::Ping)).await;
        let pong = pong.map_err(|_| OFFLINE)?.map_err(unasked)?;
        if pong["ok"] != true {
            return Ok(err(refusal(&pong)));
        }
    }
    let r = send(state, id, &first, sent).await?;
    let Some(who) = who.filter(|_| r["error"] == code::PARENT) else { return Ok(anew(verb, &r)) };
    // It is the caller's if the terminal that opened it is gone: to be looked up here, and then asked for once more.
    let refused = |e: &str| anew(verb, &json!({"ok": false, "error": e, "term": r["term"]}));
    let Some(parent) = term_id(&r["parent"]) else { return Ok(refused(code::NOT_OWN)) };
    match called(state, parent, None).await {
        Ok(None) => {
            let again = op(Some(FarCaller { gone: Some(parent.into()), ..who }));
            Ok(anew(verb, &send(state, id, &again, sent).await?))
        }
        Ok(Some(_)) => Ok(refused(code::NOT_OWN)),
        Err(e) => Ok(refused(e)),
    }
}

/// `rapp host send` to the Host of the device `id`. `caller`: the terminal of this device it was run in, by id and name.
/// The answer has what that device says of its Host (`term`, `name`, `seq`), or why it took nothing; one that does not know
/// the command has no Host to take it (`NO_HOST`, spec §4 rule 3). `again`: `--wait` asks once more, which that device
/// records only when it says something new. Once `left` completes (the command line hung up) the request is dropped, and
/// that device begins nothing for it.
/// `risk`: it comes from the card marked 外部风险 of that name (external-risk card spec §6): the words go with the mark at their end,
/// so that an older device shows it too, and the request says so, for that device to put it there if it is not.
/// `queue`: it waits for the turn the Host is at; the answer says how it went (`how`), and `old_device` when that one
/// says not. `owner`: the owner said it in the round-table window here, which this service saw the owner's token for
/// (round-table spec §9 rule 6); with no caller, so that an older device, which does not know it, writes this device's
/// command line, never a Host.
#[allow(clippy::too_many_arguments)]
#[cfg(feature = "full")]
pub async fn host_send(
    state: &Arc<State>,
    id: &str,
    caller: Option<(String, String)>,
    text: &str,
    again: bool,
    risk: Option<&str>,
    queue: bool,
    owner: bool,
    trace: Option<&str>,
    mcp: bool,
    left: impl Future<Output = ()>,
) -> Value {
    let caller = caller.map(|(term, name)| FarCaller { term, name, gone: None });
    let mut args = json!({"text": text});
    // From the Claude app (rapp-mcp spec §5.1): that device writes so. An older one takes it for the command line.
    if mcp && caller.is_none() {
        args["from"] = json!("mcp");
    }
    if queue {
        args["queue"] = json!(true);
    }
    // The line's number (rt-voice-lost): that device notes it with how its Host took the line (`host_send_in`). An older
    // device leaves it be.
    if let Some(t) = trace {
        args["trace"] = json!(t);
    }
    if let Some(card) = risk {
        (args["text"], args["risk"]) = (json!(format!("{text}{}", crate::host::send::risk_tag(card))), json!({"card": card}));
    }
    if again {
        args["again"] = json!(true);
    }
    let caller = if owner {
        args["owner"] = json!(true);
        None
    } else {
        caller
    };
    let op = Op::TermCmd { cmd: HOST_SEND.into(), caller, args };
    let sent = AtomicBool::new(false);
    let silent = |unsent: &'static str| err(if sent.load(Ordering::Relaxed) { code::UNSURE } else { unsent });
    let r = tokio::select! {
        biased;
        () = left => return silent(crate::host::send::LEFT),
        r = timeout(HOST_SEND_ALL, host_sent(state, id, &op, &sent)) => match r {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return err(&e),
            Err(_) => return silent(OFFLINE),
        },
    };
    let (r, skew) = r;
    // That device's clock less this one's (chat-agy-reply): its Host's times are by it.
    let clocked = |mut v: Value| {
        if let Some(s) = skew {
            v["skew_ms"] = json!(s);
        }
        v
    };
    if r["ok"] != true {
        let mut v = err(match refusal(&r) {
            OLD_DEVICE => NO_HOST,
            e => e,
        });
        // Refused for work: how long, and the line the turn began with (reliability step 1 §6.2).
        crate::host::send::keep_work(&mut v, &r);
        return v;
    }
    let Some(term) = term_id(&r["term"]) else { return err(code::UNSURE) };
    let name = r["name"].as_str().filter(|n| !n.contains(char::is_control)).unwrap_or_default();
    // Somebody types there: it waits in that device's queue (SF-261217-03).
    if r["queued"] == true {
        let (id, pos) = (r["id"].as_u64(), r["pos"].as_u64());
        return clocked(json!({"ok": true, "queued": true, "id": id, "pos": pos, "already": r["already"] == true, "term": term, "name": name}));
    }
    let seq = r["seq"].as_u64();
    let mut v = json!({"ok": true, "term": term, "name": name, "seq": seq});
    match r["how"].as_str().filter(|h| ["reply", "say", "queue"].contains(h)) {
        Some(how) => v["how"] = json!(how),
        // An older device says not how; it took no `queue`, so a line sent at work went as one said now.
        None => (v["how"], v["old_device"]) = (json!(if seq.is_some() { "reply" } else { "say" }), json!(true)),
    }
    clocked(v)
}

/// `rapp host queue --on`: what waits in the queue of the Host of the device `id`, and what left it lately. One that does
/// not know it (an older version, which takes it as a line with no words) is `OLD_DEVICE`.
#[cfg(feature = "full")]
pub async fn host_look(state: &Arc<State>, id: &str) -> Value {
    let op = Op::TermCmd { cmd: HOST_SEND.into(), caller: None, args: json!({"look": true}) };
    let sent = AtomicBool::new(false);
    let r = match timeout(HOST_SEND_ALL, host_sent(state, id, &op, &sent)).await {
        Ok(Ok((r, _))) => r,
        Ok(Err(e)) => return err(&e),
        Err(_) => return err(OFFLINE),
    };
    if r["ok"] != true {
        return err(match refusal(&r) {
            crate::host::send::EMPTY => OLD_DEVICE,
            e => e,
        });
    }
    let list = |k: &str| r[k].as_array().cloned().unwrap_or_default();
    if !r["queue"].is_array() {
        return err(OLD_DEVICE);
    }
    json!({"ok": true, "queue": list("queue"), "done": list("done")})
}

/// `rapp chat unsay` for the Host of device `id`: the line `n` of its queue taken back there; `OLD_DEVICE` for one that
/// does not know how.
#[cfg(feature = "full")]
pub async fn host_unqueue(state: &Arc<State>, id: &str, n: u64) -> Value {
    let op = Op::TermCmd { cmd: HOST_SEND.into(), caller: None, args: json!({"unqueue": n}) };
    let sent = AtomicBool::new(false);
    let r = match timeout(HOST_SEND_ALL, host_sent(state, id, &op, &sent)).await {
        Ok(Ok((r, _))) => r,
        Ok(Err(e)) => return err(&e),
        Err(_) => return err(OFFLINE),
    };
    if r["ok"] != true {
        // One that does not know `unqueue` takes it for a line with no words.
        return err(match refusal(&r) {
            crate::host::send::EMPTY => OLD_DEVICE,
            e => e,
        });
    }
    json!({"ok": true, "id": n, "held": r["held"] == true})
}

/// [`host_send`]'s `op`, however long it takes, with that device's clock less this one's as its ping told it ([`skew_of`];
/// an older one tells none); the error is why the other device gave no answer, or was not asked.
#[cfg(feature = "full")]
async fn host_sent(state: &Arc<State>, id: &str, op: &Op, sent: &AtomicBool) -> Result<(Value, Option<i64>), String> {
    // It goes out once, so the way is found first.
    let (asked, took) = (rapp_net::audit::now_ms(), std::time::Instant::now());
    let pong = timeout(PING_WAIT, crate::pipe::request(state, id, &Op::Ping)).await;
    let pong = pong.map_err(|_| OFFLINE)?.map_err(unasked)?;
    if pong["ok"] != true {
        return Ok((err(refusal(&pong)), None));
    }
    let skew = skew_of(&pong, asked, took.elapsed());
    Ok((send(state, id, op, sent).await?, skew))
}

/// Another device's clock less this one's, in ms, from its answer `pong` to a ping (its `now`) asked at `asked` (ms, by
/// this clock) and answered `took` later: as at the middle of the wait. None when it tells no clock.
#[cfg(feature = "full")]
pub(crate) fn skew_of(pong: &Value, asked: u64, took: Duration) -> Option<i64> {
    let there = pong["now"].as_i64()?;
    Some(there - (asked as i64 + took.as_millis() as i64 / 2))
}

/// Whether `argv` (as asked) is an AI CLI that names no model, which the Host may not send off.
fn crew_without_model(argv: &Value) -> bool {
    let words: Option<Vec<String>> = argv.as_array().and_then(|a| a.iter().map(|w| w.as_str().map(String::from)).collect());
    words.is_some_and(|w| rapp_term::ai_start::crew_without_model(&w))
}

/// This device's terminal `term` by its id, what it is called and whether it is the Host's; none when it is gone, `busy`
/// when that cannot be told now. With `pid`, the process that ran a command in it: when `term` (its `RAPP_TERM`) is gone,
/// the terminal that process runs in, which serve finds within the same lookup (host send spec §4.1).
async fn called(state: &Arc<State>, term: &str, pid: Option<u32>) -> Result<Option<(String, String, bool)>, &'static str> {
    let mut req = json!({"op": "find", "term": term});
    if let Some(pid) = pid {
        req["caller_pid"] = json!(pid);
    }
    let r = timeout(LOOK_WAIT, crate::term::local(state, &req, LOOK_WAIT)).await.map_err(|_| code::BUSY)?;
    match r["name"].as_str() {
        // Serve says which one it found; one of before this, only of the given one.
        Some(name) if r["ok"] == true => Ok(Some((term_id(&r["term"]).unwrap_or(term).into(), name.into(), r["host_agent"] == true))),
        _ if r["error"] == code::NOT_FOUND => Ok(None),
        _ => Err(code::BUSY),
    }
}

/// The reply of the device `id` to `op`, `ok` or not. Until it is here, `sent` says whether `op` changes something.
async fn send(state: &State, id: &str, op: &Op, sent: &AtomicBool) -> Result<Value, String> {
    // It would hang up on a longer line.
    if !serde_json::to_string(op).is_ok_and(|l| l.len() <= MAX_LINE) {
        return Err(code::TOO_LONG.into());
    }
    sent.store(op.once(), Ordering::Relaxed);
    let r = crate::pipe::request(state, id, op).await;
    sent.store(false, Ordering::Relaxed);
    r.map_err(unasked)
}

/// Why a device could not be asked, as the answer has it.
fn unasked(e: PipeErr) -> String {
    match e {
        PipeErr::UnknownName => UNKNOWN_DEVICE.into(),
        #[cfg(feature = "full")]
        e => crate::res::fetch::unasked(e),
        // The JetKVM build has no resource pages (rapp-edge design §3.1): the error's own words.
        #[cfg(not(feature = "full"))]
        e => e.as_str().into(),
    }
}

/// The JetKVM build has no resource pages (rapp-edge design §3.1): `res::serve::taken`'s wait, until the other side closes.
#[cfg(not(feature = "full"))]
async fn taken(s: &mut Pipe, wait: Duration) {
    let _ = timeout(wait, tokio::io::copy(s, &mut tokio::io::sink())).await;
}

/// The error of `r`, a reply of another device that is not `ok`.
fn refusal(r: &Value) -> &str {
    match r["error"].as_str() {
        // An older version, which did nothing.
        Some("unknown op" | "bad request") => OLD_DEVICE,
        // Asked a second time, or of a command that does not go by it.
        Some(code::PARENT) => code::NOT_OWN,
        e => e.unwrap_or(BAD_REPLY),
    }
}

/// The reply `r` of another device to `verb` with nothing but what that answers. One that is `ok` without the terminal, the
/// list or the text is none.
fn anew(verb: &Verb, r: &Value) -> Value {
    // A terminal from before the keys has its name there.
    let is_term = |v: &Value| {
        let id = v.as_str().filter(|s| !s.contains(char::is_control)).and_then(|s| TermId::parse(s).ok());
        id.is_some_and(|id| id.backend == "pty" && id.host.is_none())
    };
    let part = |from: &Value, keys: &[&str]| -> Value { keys.iter().filter_map(|k| Some((k.to_string(), from.get(k)?.clone()))).collect() };
    if r["ok"] != true {
        let mut v = err(refusal(r));
        if is_term(&r["term"]) {
            v["term"] = r["term"].clone();
        }
        if let Some(ids) = r["ids"].as_array() {
            v["ids"] = ids.iter().filter(|i| is_term(i)).cloned().collect();
        }
        return v;
    }
    let mut v = ok(part(r, verb.told));
    let whole = match (verb.word, r["terms"].as_array()) {
        ("ls", Some(rows)) => {
            v["terms"] = rows.iter().filter(|t| is_term(&t["id"])).map(|t| part(t, ROW)).collect();
            true
        }
        ("ls", None) => false,
        ("read", _) => is_term(&r["term"]) && r["text"].is_string(),
        _ => is_term(&r["term"]),
    };
    match whole {
        true => v,
        false => err(if verb.acts { code::UNSURE } else { BAD_REPLY }),
    }
}

/// Completes when the other end has closed `s`, or it is lost. What still comes is thrown away.
async fn closed(s: &mut (impl AsyncRead + Unpin)) {
    let _ = tokio::io::copy(s, &mut tokio::io::sink()).await;
}

/// How long this device may take for `op` from another, the start of its rapp-term included.
fn time_here(op: &Op) -> Duration {
    reply_wait(op).saturating_sub(SPARE)
}

/// `term_cmd` from another device, behind the gate of the terminal requests. The access record has the command and what came
/// of it, and nothing of a list, a lookup or a read that went well.
pub async fn serve(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> anyhow::Result<()> {
    let within = Within::All(time_here(&op));
    let Op::TermCmd { cmd, caller, args } = op else { return finish(&mut s, &err("unknown op")).await };
    #[cfg(feature = "full")]
    if cmd == HOST_SEND {
        return host_send_here(state, s, peer, caller, &args).await;
    }
    // One of a newer version, or one that is not for another device (`HERE`).
    let Some(verb) = VERBS.iter().find(|v| v.word == cmd) else { return finish(&mut s, &err("unknown op")).await };
    let here = state.cfg.lock().unwrap().id.clone();
    let who = spoken_for(peer, caller, here.as_deref());
    let (who, far) = (who.as_ref().map(|w| &w.0), who.as_ref().map(|w| &w.1));
    let traced = verb.traced(&args);
    let off = crate::term::allowed(state).err();
    let asked = || {
        if here.is_none() && traced.is_some() {
            return Err(NO_ID);
        }
        let mut args = verb.args(&args);
        if verb.word == "open" {
            args["cwd"] = json!(dir(&args["cwd"], rapp_net::config::user_home())?);
        }
        // Between two devices a request has a fixed time: a person is waited for this long at most there, and the command
        // asks again (exit 7) as it would after any wait (exec-permission spec §4.4).
        if matches!(verb.word, "send" | "open" | "risk") {
            args["hold"] = json!(args["hold"].as_u64().unwrap_or(FAR_HOLD).min(FAR_HOLD));
        }
        request(verb, args, here.as_deref().unwrap_or_default(), who, far)
    };
    let mut gone = false;
    let mut r = match &off {
        Some(e) => err(e),
        None => match asked() {
            Ok(req) => {
                let left = async {
                    closed(&mut s).await;
                    gone = true;
                };
                crate::term::local_watched(state, &req, within, left, verb.silent()).await
            }
            Err(e) => err(e),
        },
    };
    // To the other device that would be an older version's word.
    if r["error"] == BAD_REQUEST {
        r = err(BAD_ARGS);
    }
    // Nothing came of it yet when the other device is asked back: the second try, if there is one, has its own lines.
    if r["error"] != code::PARENT {
        if verb.acts || r["ok"] != true {
            // Any other error may hold words of a system dialog.
            let result = off.as_deref().unwrap_or_else(|| outcome(&r));
            log_request(state, peer, json!({"op": "term_cmd", "cmd": verb.word}), &json!({"error": result}));
        }
        if let (Some(op), Some(here)) = (traced, &here) {
            trace(state, here, op, who, None, &r);
        }
    }
    if gone {
        return Ok(());
    }
    super::to_the_host(state, verb, &mut r);
    risk_named(state, verb, &mut r).await;
    super::with_docs(state, verb, &args, &mut r).await;
    finish(&mut s, &r).await?;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// A line from another device to the Host of this one (host-send spec §3): its source has the name this device has for that
/// one, and the terminal there it was run in, if any. Behind the gate of the terminal requests, and no other: nobody here
/// is asked. The audit record has the device it came from; the access record what came of it, without the words.
#[cfg(feature = "full")]
async fn host_send_here(state: &Arc<State>, mut s: Pipe, peer: &Peer, caller: Option<FarCaller>, args: &Value) -> anyhow::Result<()> {
    use crate::host::send::{here_unless, refuse, From};
    let own = state.cfg.lock().unwrap().id.clone();
    let device = sender_name(state, peer);
    // The owner in the round-table window there: that device saw the owner's token (round-table spec §9 rule 6). A paired
    // device is trusted with the owner's word as the phone is (`chat::request`).
    let from = match spoken_for(peer, caller, own.as_deref()) {
        _ if args["owner"] == true => From::Desk { device },
        // The Host answers to `<device id>/<number>` (§3).
        Some((c, far)) => From::Term { device: Some((device, c.dev)), name: far.name, num: c.term },
        None if args["from"] == "mcp" => From::Mcp { device: Some(device) },
        None => From::Cli { device: Some(device) },
    };
    // `rapp host queue --on`: nothing is sent.
    if args["look"] == true {
        let r = match crate::term::allowed(state) {
            Err(e) => err(&e),
            Ok(_) => crate::host::send::look(state),
        };
        finish(&mut s, &r).await?;
        taken(&mut s, TAKE_WAIT).await;
        return Ok(());
    }
    // `rapp chat unsay --on`: a line of the queue here taken back; nothing is sent.
    if let Some(n) = args["unqueue"].as_u64() {
        let r = match crate::term::allowed(state) {
            Err(e) => err(&e),
            Ok(_) => crate::host::send::cancel(state, n),
        };
        let result = if r["ok"] == true { "ok" } else { r["error"].as_str().unwrap_or(BAD_REPLY) };
        log_request(state, peer, json!({"op": "term_cmd", "cmd": HOST_SEND, "unqueue": true}), &json!({"error": result}));
        finish(&mut s, &r).await?;
        taken(&mut s, TAKE_WAIT).await;
        return Ok(());
    }
    // From a card marked 外部风险 there (external-risk card spec §6): the mark once at the end, whatever that device sent.
    let risk = args["risk"]["card"].as_str().filter(|c| !c.is_empty() && !c.contains(char::is_control) && c.chars().count() <= NAME_MAX);
    let text = args["text"].as_str().unwrap_or_default();
    let text = risk.and_then(|c| text.strip_suffix(&crate::host::send::risk_tag(c))).unwrap_or(text);
    // `--wait` asking once more: recorded only when it says something new.
    let again = args["again"] == true;
    let queue = args["queue"] == true;
    let mut gone = false;
    let (r, noted) = match crate::term::allowed(state) {
        // Refused, and audited all the same (spec §7.12).
        Err(e) => refuse(state, &from, peer.id.as_deref(), text, risk, &e, again),
        // Once the asker is gone nothing is begun for it.
        Ok(_) => {
            let left = async {
                closed(&mut s).await;
                gone = true;
            };
            here_unless(state, from, None, peer.id.clone(), text, again, risk, queue, left).await
        }
    };
    if noted {
        let result = if r["ok"] == true { "ok" } else { r["error"].as_str().unwrap_or(BAD_REPLY) };
        log_request(state, peer, json!({"op": "term_cmd", "cmd": HOST_SEND}), &json!({"error": result}));
    }
    // A line with a number (a hold on another device's round table, rt-voice-lost): how this Host took it, by that number;
    // the length, never the words. Written whether or not the asker is still there to hear.
    if let Some(t) = crate::chat::trace_of(args) {
        note_in(state, t, text, peer.id.as_deref(), &r, gone);
    }
    if gone {
        return Ok(());
    }
    finish(&mut s, &r).await?;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// `host_send_in` in service.log: a numbered line from another device, its length, whose it was and how this Host took it.
fn note_in(state: &State, trace: &str, text: &str, from: Option<&str>, r: &Value, gone: bool) {
    let result = if r["ok"] == true {
        if r["held"] == true || r["queued"] == true { "queued" } else { "sent" }
    } else {
        r["error"].as_str().unwrap_or(BAD_REPLY)
    };
    state.log.event(
        rapp_net::log::Lvl::Info,
        "host_send_in",
        json!({"trace": trace, "len": text.chars().count(), "from": from, "result": result, "asker_gone": gone}),
    );
}

/// What the device of `peer` is called here: by its name in this device's list, else by the name it gave itself, else by
/// its id. Any of them may be anything, so only one that every list would show goes.
fn sender_name(state: &State, peer: &Peer) -> String {
    let fit = |n: &String| !n.is_empty() && !n.contains(char::is_control) && n.chars().count() <= NAME_MAX;
    let listed = peer.id.as_ref().and_then(|id| crate::pipe::known_hosts(&state.home).into_iter().find(|h| &h.id == id));
    let centered = peer.id.as_ref().and_then(|id| rapp_ports::center_names(&state.home).remove(id));
    let named = listed.map(|h| h.name).filter(fit).or_else(|| centered.filter(fit)).or_else(|| peer.name.clone().filter(fit));
    named.or_else(|| peer.id.clone().filter(fit)).unwrap_or_else(|| UNNAMED.into())
}

/// The caller `c` on the device of `peer`, as serve takes it. None without that one's id, or with the id of this device,
/// `here`: such a one is looked up here, for its own service. None either for what is no id or no name of a terminal, since
/// every list would show it.
fn spoken_for(peer: &Peer, c: Option<FarCaller>, here: Option<&str>) -> Option<(Caller, Far)> {
    let dev = peer.id.clone().filter(|id| Some(id.as_str()) != here)?;
    let FarCaller { term, name, gone } = c?;
    // A person may have given it any name.
    let named = !name.is_empty() && !name.contains(char::is_control) && name.chars().count() <= NAME_MAX;
    (named && is_id(&term) && gone.as_deref().is_none_or(is_id)).then_some((Caller { dev, term }, Far { name, gone }))
}

/// The directory of a terminal opened from another device: `cwd`, a relative one counted from this user's `home`; the home
/// itself when none is given.
fn dir(cwd: &Value, home: Option<PathBuf>) -> Result<String, &'static str> {
    let at = match cwd {
        Value::Null => "",
        cwd => cwd.as_str().ok_or(code::NO_DIR)?,
    };
    let dir = match home {
        Some(home) if at.is_empty() => home,
        Some(home) => home.join(at),
        // Serve takes only a whole path.
        None => at.into(),
    };
    dir.into_os_string().into_string().map_err(|_| code::NO_DIR)
}

/// IPC `term_watch` with another device, `id`: each of its lists as a line, as `term::follow_local` does with this one's, until
/// the asker hangs up. When the watch is refused or lost, one error line, then the end.
pub async fn follow<S: AsyncRead + AsyncWrite + Unpin>(state: &State, id: &str, s: &mut S) -> anyhow::Result<()> {
    let (mut near, mut w) = tokio::io::split(s);
    let lists = async {
        let (mut far, mut v) = match crate::pipe::stream(state, id, &Op::WatchTerms).await {
            Ok(r) => r,
            Err(e) => return finish(&mut w, &err(&unasked(e))).await,
        };
        while v["ok"] == true {
            write_json(&mut w, &v).await?;
            v = read_json(&mut far).await.unwrap_or_else(|_| err(OFFLINE));
        }
        finish(&mut w, &err(refusal(&v))).await
    };
    tokio::select! {
        () = closed(&mut near) => Ok(()),
        r = lists => r,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::{NO_KEY, OTHER_DEVICE};
    use super::*;
    use crate::term_cmd::tests::{dev, dev_as, reply, Dev, CHILD, ID, ME, OTHER, SECRET, SOON};
    use rapp_conn::{hello_server, quic_facts, Door, Me, Paired, Role, Tries};
    use rapp_net::quic::bi;
    use rapp_wire::tls::{device_server_config, ALPN_DEVICE};
    use rapp_wire::{Identity, Key};
    use tokio::io::AsyncBufReadExt;
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

    const PARENT: &str = "term:pty:00000000000000cc";

    /// Adopt-term spec §2.1.1: a row for another device says whether it stays and whether it is handed to the Host, and how
    /// it was opened again; nothing it does not name.
    #[test]
    fn a_row_for_another_device_has_its_marks() {
        for k in ["keep", "adopted", "restarted", "restart_ran"] {
            assert!(ROW.contains(&k), "{k}");
        }
        assert!(!ROW.contains(&"cwd_here") && !ROW.contains(&"command"));
    }

    /// `a` has the key `key`, and knows the device `OTHER` as Mac-B, on `port` of this machine.
    pub(crate) fn knows(a: &Dev, key: &str, port: u16) {
        a.svc.state.cfg.lock().unwrap().key = Some(key.into());
        let hosts = json!([{"id": OTHER, "name": "Mac-B", "lan": [format!("127.0.0.1:{port}")]}]);
        std::fs::write(a.dir.path().join("local/hosts.json"), hosts.to_string()).unwrap();
    }

    /// `a` and `b` have the same key, and `a` knows `b`; it has not logged in there.
    pub(crate) fn meet(a: &Dev, b: &Dev) {
        let key = Key::new_local().to_string();
        b.svc.state.cfg.lock().unwrap().key = Some(key.clone());
        knows(a, &key, b.svc.port);
    }

    pub(crate) fn log_in(a: &Dev, b: &Dev) {
        b.svc.state.paired.add(&a.svc.state.identity.fp, "Mac-A").unwrap();
    }

    /// The device `OTHER`, played by this test.
    pub(crate) struct Fake {
        pub(crate) key: String,
        pub(crate) port: u16,
        /// Every `term_cmd` and `app_cmd` it is asked, "ping" for a ping, and "left" when one without an answer is closed.
        pub(crate) asked: UnboundedReceiver<Value>,
    }

    /// `answer` is its reply to a `term_cmd` or an `app_cmd`; none: it gives none; null: it hangs up at once, without one.
    pub(crate) fn fake(answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Fake {
        fake_with(None, answer)
    }

    /// [`fake`] whose answer to a ping tells its clock, `clock` ms off this one; none: it tells none (an older device).
    pub(crate) fn fake_with(clock: Option<i64>, answer: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Fake {
        let (key, id) = (Arc::new(Key::new_local()), Arc::new(Identity::generate().unwrap()));
        let ep = rapp_net::quic::client_endpoint(([127, 0, 0, 1], 0).into()).unwrap();
        ep.set_server_config(Some(device_server_config(&id, &[ALPN_DEVICE]).unwrap()));
        let (port, text) = (ep.local_addr().unwrap().port(), key.to_string());
        let (tx, asked) = unbounded_channel();
        let answer = Arc::new(answer);
        tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                let (key, id, answer, tx) = (key.clone(), id.clone(), answer.clone(), tx.clone());
                tokio::spawn(async move {
                    let conn = incoming.await.unwrap();
                    let home = tempfile::tempdir().unwrap();
                    let mut first: Pipe = Box::new(bi(conn.accept_bi().await.unwrap()));
                    let facts = quic_facts(&conn, &id.fp, Role::Server).unwrap();
                    let (paired, tries) = (Paired::broken(home.path()), Tries::new());
                    let me = Me { id: OTHER, name: "b", key: Some(&*key) };
                    let door = Door { password: "", tries: &tries, wrong_delay: Duration::ZERO, generation: 0 };
                    hello_server(&mut first, &facts, &me, &paired, &door).await.unwrap();
                    // The one that goes with every hello.
                    assert_eq!(read_json(&mut first).await.unwrap()["op"], "ping");
                    write_json(&mut first, &ok(json!({}))).await.unwrap();
                    while let Ok(pair) = conn.accept_bi().await {
                        let (answer, tx) = (answer.clone(), tx.clone());
                        tokio::spawn(async move {
                            let mut s: Pipe = Box::new(bi(pair));
                            let v = read_json(&mut s).await.unwrap();
                            let r = match v["op"].as_str() {
                                Some("ping") => {
                                    let _ = tx.send(json!("ping"));
                                    Some(ok(clock.map_or(json!({}), |c| json!({"now": rapp_net::audit::now_ms() as i64 + c}))))
                                }
                                Some("term_cmd" | "app_cmd") => {
                                    let _ = tx.send(v.clone());
                                    answer(&v)
                                }
                                // What a service asks by itself.
                                _ => Some(err("unknown op")),
                            };
                            match &r {
                                Some(Value::Null) => return,
                                Some(r) => {
                                    let _ = write_json(&mut s, r).await;
                                }
                                None => {}
                            }
                            closed(&mut s).await;
                            if r.is_none() {
                                let _ = tx.send(json!("left"));
                            }
                        });
                    }
                });
            }
        });
        Fake { key: text, port, asked }
    }

    impl Fake {
        pub(crate) async fn next(&mut self) -> Value {
            tokio::time::timeout(SOON, self.asked.recv()).await.expect("the other device was asked").unwrap()
        }
    }

    /// What has come out of `asked` since.
    pub(crate) fn all(asked: &mut UnboundedReceiver<Value>) -> Vec<Value> {
        std::iter::from_fn(|| asked.try_recv().ok()).collect()
    }

    /// Serve of a device with the one terminal `ME`, called boss.
    fn boss(req: &Value) -> Option<Value> {
        Some(match req["term"] == ME {
            true => json!({"ok": true, "term": ME, "name": "boss", "st": null}),
            false => json!({"error": code::NOT_FOUND}),
        })
    }

    /// A command for another device run by a process whose `RAPP_TERM` is no more (host send spec §4.1): the lookup of its
    /// caller here goes with that process, within the time the command has; what serve finds is the caller there and in the
    /// trace.
    #[tokio::test]
    async fn a_stale_caller_is_found_by_its_process() {
        let stale = "term:pty:00000000000000dd";
        let mut b = fake(done);
        let mut a = dev(|req| {
            Some(match req["caller_pid"] == 42 {
                true => json!({"ok": true, "term": CHILD, "name": "kid", "st": null}),
                false => json!({"error": code::NOT_FOUND}),
            })
        })
        .await;
        knows(&a, &b.key, b.port);
        let end = json!({"cmd": "term_end", "device": OTHER, "caller": stale, "term": "w"});
        let r = crate::term_cmd::handle(&a.svc.state, &end, Some(42), std::future::pending()).await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(all(&mut a.asked), [json!({"op": "find", "term": stale, "caller_pid": 42})]);
        let there = json!({"op": "term_cmd", "cmd": "end", "caller": {"term": CHILD, "name": "kid"}, "args": {"term": "w"}});
        assert_eq!(all(&mut b.asked), [json!("ping"), there]);
        assert_eq!(a.lines()[0]["caller"]["term"], CHILD);
        // Without it: no caller, as before.
        assert_eq!(a.ask(end).await["error"], code::NO_CALLER);
        assert_eq!(all(&mut a.asked), [json!({"op": "find", "term": stale})]);
        assert!(all(&mut b.asked).is_empty());
    }

    /// An answer that does for each of the commands.
    fn done(_: &Value) -> Option<Value> {
        Some(json!({"ok": true, "term": CHILD, "name": "w", "seq": 3, "busy": false, "terms": [], "text": "x"}))
    }

    fn open() -> Value {
        json!({"cmd": "term_open_cmd", "device": OTHER, "caller": ME, "cwd": null, "cwd_here": "/here", "argv": []})
    }

    fn end() -> Value {
        json!({"cmd": "term_end", "device": OTHER, "caller": ME, "term": "w"})
    }

    fn answer() -> Value {
        json!({"cmd": "term_send", "device": OTHER, "caller": ME, "term": "w", "text": "1", "answer": 7})
    }

    fn park() -> Value {
        json!({"cmd": "term_park", "device": OTHER, "caller": ME, "term": "w"})
    }

    fn resume() -> Value {
        json!({"cmd": "term_resume", "device": OTHER, "caller": ME, "term": "w"})
    }

    #[tokio::test]
    async fn a_far_command_is_one_request() {
        let mut b = fake(done);
        let mut a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let me = json!({"term": ME, "name": "boss"});
        for (cmd, word, caller, args) in [
            (json!({"cmd": "term_ls", "caller": ME}), "ls", Value::Null, json!({})),
            // What the Host handed the owner (rt-docs): the other device adds it.
            (json!({"cmd": "term_ls", "docs": true}), "ls", Value::Null, json!({"docs": true})),
            (json!({"cmd": "term_find", "term": "w"}), "find", Value::Null, json!({"term": "w"})),
            (
                json!({"cmd": "term_open_cmd", "caller": ME, "name": "w", "cwd": "x", "cwd_here": "/here/x", "argv": ["ls"]}),
                "open",
                me.clone(),
                json!({"name": "w", "cwd": "x", "argv": ["ls"]}),
            ),
            (json!({"cmd": "term_open_cmd", "name": null, "cwd": null, "cwd_here": "/here"}), "open", Value::Null, json!({})),
            // Anybody may send; only an answer takes the caller.
            (
                json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "x", "enter": true, "keys": ["Esc"], "answer": null}),
                "send",
                Value::Null,
                json!({"term": "w", "text": "x", "enter": true, "keys": ["Esc"]}),
            ),
            (
                json!({"cmd": "term_send", "caller": ME, "term": "w", "text": "1", "answer": 0}),
                "send",
                me.clone(),
                json!({"term": "w", "text": "1", "answer": 0}),
            ),
            (json!({"cmd": "term_read", "term": "w", "lines": 3}), "read", Value::Null, json!({"term": "w", "lines": 3})),
            (json!({"cmd": "term_end", "caller": ME, "term": "w"}), "end", me.clone(), json!({"term": "w"})),
            (json!({"cmd": "term_park", "caller": ME, "term": "w", "force": true}), "park", me.clone(), json!({"term": "w", "force": true})),
            (json!({"cmd": "term_resume", "caller": ME, "term": "w", "run": true}), "resume", me.clone(), json!({"term": "w", "run": true})),
        ] {
            let mut want = json!({"op": "term_cmd", "cmd": word, "args": args});
            let looked = !caller.is_null();
            if looked {
                want["caller"] = caller;
            }
            for device in [OTHER, "mac-b"] {
                let mut cmd = cmd.clone();
                cmd["device"] = json!(device);
                let r = a.ask(cmd.clone()).await;
                assert_eq!((&r["ok"], &r["device"], &r["device_name"]), (&json!(true), &json!(OTHER), &json!("Mac-B")), "{cmd}: {r}");
                let want = match word {
                    "open" | "send" | "end" | "park" | "resume" => vec![json!("ping"), want.clone()],
                    _ => vec![want.clone()],
                };
                assert_eq!(all(&mut b.asked), want, "{cmd}");
                let found = looked.then(|| json!({"op": "find", "term": ME}));
                assert_eq!(all(&mut a.asked), Vec::from_iter(found), "{cmd}");
            }
        }
    }

    #[tokio::test]
    async fn the_caller_is_looked_up_here_first() {
        for (found, want) in [(code::NOT_FOUND, code::NO_CALLER), (code::BUSY, code::BUSY), ("whatever", code::BUSY)] {
            let mut b = fake(done);
            let a = dev(move |_| Some(json!({"error": found}))).await;
            knows(&a, &b.key, b.port);
            for cmd in [end(), answer(), park(), resume()] {
                assert_eq!(a.ask(cmd).await["error"], want, "{found}");
            }
            assert!(all(&mut b.asked).is_empty(), "{found}");
            let r = a.ask(open()).await;
            if found == code::NOT_FOUND {
                // Nobody's, as here.
                assert_eq!(r["ok"], true, "{r}");
                assert_eq!(all(&mut b.asked), [json!("ping"), json!({"op": "term_cmd", "cmd": "open", "args": {"argv": []}})]);
            } else {
                assert_eq!((&r["error"], all(&mut b.asked).len()), (&json!(code::BUSY), 0));
            }
        }
        // Typed in no terminal: there is nothing to look up.
        let mut b = fake(done);
        let mut a = dev(boss).await;
        knows(&a, &b.key, b.port);
        for caller in [Value::Null, json!("w"), json!("term:pty:w"), json!(1)] {
            let none = json!(code::NO_CALLER);
            for (mut cmd, want) in [(end(), none.clone()), (answer(), none.clone()), (park(), none.clone()), (resume(), none.clone()), (open(), Value::Null)] {
                cmd["caller"] = caller.clone();
                assert_eq!(a.ask(cmd).await["error"], want, "{caller}");
            }
            assert_eq!(all(&mut b.asked).len(), 2, "the open alone, and its ping");
            assert!(a.asked.try_recv().is_err(), "{caller}");
        }
    }

    /// A person may call a terminal what `open --name` does not take. Serve makes `By` out of `caller` and the name in `far`.
    #[tokio::test]
    async fn the_name_of_the_caller_goes_as_it_is() {
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        for name in ["v0.15", "a: b", "发版"] {
            let a = dev(move |_| Some(json!({"ok": true, "term": ME, "name": name}))).await;
            meet(&a, &b);
            log_in(&a, &b);
            for cmd in [open(), end()] {
                assert_eq!(a.ask(cmd).await["ok"], true, "{name}");
                let req = b.next().await;
                assert_eq!((&req["caller"], &req["far"]["name"]), (&json!({"dev": ID, "term": ME}), &json!(name)));
            }
        }
    }

    /// A text sent to the other device's Host says so, as one sent to this device's does (host-send spec §5).
    #[tokio::test]
    async fn a_send_to_the_other_devices_host_says_so() {
        let b = dev_as(OTHER, "Mac-B", done).await;
        let a = dev(done).await;
        meet(&a, &b);
        log_in(&a, &b);
        let send = json!({"cmd": "term_send", "device": OTHER, "caller": ME, "term": "w", "text": "x"});
        let r = a.ask(send.clone()).await;
        assert_eq!((&r["ok"], r.get("host_agent")), (&json!(true), None), "{r}");
        *b.svc.state.host_now.lock().unwrap() = Some(crate::host::HostNow { dir: "/h".into(), name: "host".into(), program: String::new(), term: Some(CHILD.into()) });
        assert_eq!(a.ask(send).await["host_agent"], true);
    }

    /// The Host names the model of a 小弟 it opens on another device (model tier spec §3): refused here, where it is known to
    /// be the Host's, with the words of one opened here; nothing goes to the other device.
    #[tokio::test]
    async fn the_hosts_crew_elsewhere_names_a_model() {
        let host = |req: &Value| match req["term"] == ME {
            true => Some(json!({"ok": true, "term": ME, "name": "boss", "st": null, "host_agent": true})),
            false => Some(json!({"error": code::NOT_FOUND})),
        };
        let mut b = fake(done);
        let a = dev(host).await;
        knows(&a, &b.key, b.port);
        let with = |argv: Value| {
            let mut c = open();
            c["argv"] = argv;
            c
        };
        for argv in [json!(["claude"]), json!(["codex", "exec", "fix it"]), json!(["/opt/bin/agy"])] {
            let r = a.ask(with(argv.clone())).await;
            assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!(code::NO_MODEL)), "{argv}: {r}");
        }
        assert!(all(&mut b.asked).is_empty());
        for argv in [json!(["claude", "--model", "claude-sonnet-5-5"]), json!(["codex", "exec", "-m", "gpt-6-luna", "x"]), json!(["ls"]), json!([])] {
            assert_eq!(a.ask(with(argv.clone())).await["ok"], true, "{argv}");
        }
        // Another terminal, a person's: not refused.
        let mut b = fake(done);
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        assert_eq!(a.ask(with(json!(["claude"]))).await["ok"], true);
        assert_eq!(all(&mut b.asked).len(), 2, "the ping and the open");
    }

    #[test]
    fn which_names_a_caller_may_have() {
        let taken = |name: &str| {
            let c = FarCaller { term: ME.into(), name: name.into(), gone: None };
            spoken_for(&peer(Some(ID)), Some(c), Some(OTHER)).map(|(_, far)| far.name)
        };
        // Characters, not bytes.
        for name in ["v0.15", "a:b", " ", &"x".repeat(255), &"长".repeat(255)] {
            assert_eq!(taken(name).as_deref(), Some(name));
        }
        for name in ["", "a\nb", "a\u{1b}[2J", "\u{9b}", &"x".repeat(256), &"长".repeat(256)] {
            assert_eq!(taken(name), None, "{name:?}");
        }
    }

    #[tokio::test]
    async fn a_parent_is_asked_about_once() {
        let there = json!({"ok": true, "term": PARENT, "name": "boss"});
        // (what serve here says of the parent, whether the other device takes that, what comes of it, how often that one is asked)
        for (parent, takes_it, want, times) in [
            (json!({"error": code::NOT_FOUND}), true, "ok", 2),
            (json!({"error": code::NOT_FOUND}), false, code::NOT_OWN, 2),
            (there, true, code::NOT_OWN, 1),
            (json!({"error": code::BUSY}), true, code::BUSY, 1),
        ] {
            let mut b = fake(move |v| match takes_it && v["caller"]["gone"] == PARENT {
                true => done(v),
                false => Some(json!({"ok": false, "error": code::PARENT, "term": CHILD, "parent": PARENT})),
            });
            let a = dev(move |req| if req["term"] == PARENT { Some(parent.clone()) } else { boss(req) }).await;
            knows(&a, &b.key, b.port);
            for (n, (cmd, op)) in [(end(), "end"), (answer(), "answer")].into_iter().enumerate() {
                let r = a.ask(cmd).await;
                assert_eq!((r["error"].as_str().unwrap_or("ok"), &r["term"]), (want, &json!(CHILD)), "{r}");
                let asked = all(&mut b.asked);
                assert_eq!((asked.len(), &asked[0]), (1 + times, &json!("ping")), "{asked:?}");
                assert_eq!(asked[1]["caller"], json!({"term": ME, "name": "boss"}));
                if times == 2 {
                    assert_eq!(asked[2]["caller"], json!({"term": ME, "name": "boss", "gone": PARENT}));
                    assert_eq!(asked[2]["args"], asked[1]["args"]);
                }
                // One line for both times.
                assert_eq!(a.results().len(), n + 1);
                assert_eq!(a.results()[n], (op.into(), json!(CHILD), want.into()));
            }
        }
        // What is no terminal of this device is not looked up.
        let b = fake(|_| Some(json!({"ok": false, "error": code::PARENT, "term": CHILD, "parent": "w"})));
        let mut a = dev(boss).await;
        knows(&a, &b.key, b.port);
        assert_eq!(a.ask(end()).await["error"], code::NOT_OWN);
        assert_eq!(all(&mut a.asked).len(), 1);
    }

    fn peer(id: Option<&str>) -> Peer {
        Peer { addr: "10.0.0.2:1".into(), name: None, id: id.map(Into::into), path: "lan", fp: None, guest: false }
    }

    /// The reply of `b` to `op` from a device that said it is `id`.
    async fn told(b: &Dev, id: Option<&str>, op: Value) -> Value {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let (op, peer) = (serde_json::from_value(op).unwrap(), peer(id));
        let reads = async move { read_json(&mut far).await.unwrap() };
        let (served, r) = tokio::join!(serve(&b.svc.state, Box::new(near), &peer, op), reads);
        served.unwrap();
        r
    }

    #[tokio::test]
    async fn who_asks_is_who_said_hello() {
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        let me = json!({"term": ME, "name": "boss"});
        let args = |word: &str| match word {
            "open" => json!({"cwd": "/"}),
            "send" => json!({"term": "w", "text": "1", "answer": 1}),
            _ => json!({"term": "w"}),
        };
        for word in ["open", "send", "end"] {
            let op = json!({"op": "term_cmd", "cmd": word, "caller": me, "args": args(word)});
            assert_eq!(told(&b, Some(ID), op.clone()).await["ok"], true);
            let req = b.next().await;
            assert_eq!(req["here"], OTHER);
            assert_eq!((&req["caller"], &req["far"]), (&json!({"dev": ID, "term": ME}), &json!({"name": "boss", "gone": null})));
            // In its arguments it says nothing of itself.
            let mut stuffed = op.clone();
            stuffed.as_object_mut().unwrap().remove("caller");
            for (k, v) in [
                ("caller", json!({"dev": OTHER, "term": ME})),
                ("here", json!(ID)),
                ("far", json!({"name": "boss"})),
                ("op", json!("end")),
                ("dev", json!(OTHER)),
            ] {
                stuffed["args"][k] = v;
            }
            let with = |k: &str, v: Value| {
                let mut op = op.clone();
                op["caller"][k] = v;
                op
            };
            for (what, id, op) in [
                ("no id", None, op.clone()),
                ("the id of the one asked", Some(OTHER), op.clone()),
                ("only in the arguments", Some(ID), stuffed),
                ("no terminal's id", Some(ID), with("term", json!("term:pty:w"))),
                ("no id of one that is gone", Some(ID), with("gone", json!("w"))),
                ("too long a name", Some(ID), with("name", json!("x".repeat(256)))),
                ("a key in its name", Some(ID), with("name", json!("a\u{1b}[2J"))),
                ("an empty name", Some(ID), with("name", json!(""))),
            ] {
                told(&b, id, op).await;
                let req = b.next().await;
                assert_eq!((&req["here"], &req["caller"], req.get("far")), (&json!(OTHER), &Value::Null, None), "{word}: {what}");
                assert_ne!(req["op"], "end", "{word}: {what}");
            }
        }
        assert!(all(&mut b.asked).is_empty());
    }

    /// What is recorded of a terminal, this device tells and deletes only for a command typed here (session-history spec §7.1).
    #[tokio::test]
    async fn no_other_device_gets_at_the_history() {
        const KEY: &str = "1796734500T0A";
        // Nothing goes out for it, though the way is there.
        let mut b = fake(done);
        let mut a = dev(boss).await;
        knows(&a, &b.key, b.port);
        for cmd in ["term_hist", "term_show"] {
            let r = a.ask(json!({"cmd": cmd, "device": "mac-b", "caller": ME, "term": KEY})).await;
            assert_eq!(r, json!({"ok": false, "error": OTHER_DEVICE, "device": OTHER, "device_name": "Mac-B"}));
        }
        assert!(all(&mut b.asked).is_empty() && all(&mut a.asked).is_empty());

        // One that has logged in and asks all the same, as a command and as a request of its own.
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        let told = async |v: Value| {
            let (near, mut far) = tokio::io::duplex(1 << 16);
            let reads = async move { read_json(&mut far).await.unwrap() };
            let (served, r) = tokio::join!(crate::peer::serve_value(&b.svc.state, Box::new(near), v, peer(Some(ID))), reads);
            served.unwrap();
            r
        };
        let args = json!({"op": "show", "term": KEY, "from": 0, "keys": [KEY]});
        for word in ["hist", "show", "delete", "forget", "saved", "restore", "term_hist", "term_show", "term_delete"] {
            let mut own = args.clone();
            own["op"] = json!(word);
            for v in [json!({"op": "term_cmd", "cmd": word, "caller": {"term": ME, "name": "boss"}, "args": args}), own] {
                assert_eq!(told(v.clone()).await, err("unknown op"), "{v}");
            }
        }
        // In the arguments of one that it may ask for.
        for verb in &VERBS {
            told(json!({"op": "term_cmd", "cmd": verb.word, "args": args})).await;
        }
        // Less the name looked up for a mark that went (`risk_named`).
        let named = |r: &Value| r["op"] == "find" && r["term"].as_str().is_some_and(|t| t.starts_with("term:pty:"));
        let reqs: Vec<Value> = all(&mut b.asked).into_iter().filter(|r| !named(r)).collect();
        assert_eq!(reqs.len(), VERBS.len(), "{reqs:?}");
        for (verb, req) in VERBS.iter().zip(&reqs) {
            assert_eq!((&req["op"], req.get("from")), (&json!(verb.op), None), "{req}");
        }
    }

    /// Those of an older version and those with the time in them, for a caller and for the one that opened the terminal.
    #[test]
    fn a_caller_may_have_a_key_of_either_kind() {
        let taken = |term: &str, gone: Option<&str>| {
            let c = FarCaller { term: term.into(), name: "boss".into(), gone: gone.map(Into::into) };
            spoken_for(&peer(Some(ID)), Some(c), Some(OTHER)).map(|(c, far)| (c.term, far.gone))
        };
        let (old, new) = (ME, "term:pty:1796734500T0A");
        for (term, gone) in [(old, None), (new, None), (old, Some(new)), (new, Some(old))] {
            assert_eq!(taken(term, gone), Some((term.into(), gone.map(Into::into))));
        }
        // A device tells its ids as they are stored.
        assert_eq!(taken("term:pty:1796734500t0a", None), None);
        assert_eq!(taken(new, Some("1796734500T0A")), None);
    }

    #[test]
    fn a_directory_counts_from_the_home_of_the_device_asked() {
        let home = || Some(std::path::absolute("/h/u").unwrap());
        let under = |p: &str| -> Result<String, &'static str> { Ok(home().unwrap().join(p).into_os_string().into_string().unwrap()) };
        assert_eq!(dir(&Value::Null, home()), Ok(home().unwrap().into_os_string().into_string().unwrap()));
        assert_eq!(dir(&json!(""), home()), dir(&Value::Null, home()));
        assert_eq!(dir(&json!("x/y"), home()), under("x/y"));
        assert_eq!(dir(&json!("../x"), home()), under("../x"));
        assert_eq!(dir(&json!("/x"), home()), under("/x"));
        assert_eq!(dir(&json!(1), home()), Err(code::NO_DIR));
        // Nothing to count from: serve refuses what is no whole path.
        assert_eq!(dir(&json!("x"), None), Ok("x".into()));
        assert_eq!(dir(&Value::Null, None), Ok("".into()));
    }

    #[tokio::test]
    async fn an_open_from_another_device_gets_a_directory_of_this_one() {
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        let home = rapp_net::config::user_home().unwrap();
        for (args, at) in [(json!({}), ""), (json!({"cwd": "x"}), "x"), (json!({"cwd": "/x"}), "/x")] {
            let want = if at.is_empty() { home.clone() } else { home.join(at) };
            told(&b, Some(ID), json!({"op": "term_cmd", "cmd": "open", "args": args})).await;
            assert_eq!(b.next().await["cwd"], json!(want));
        }
    }

    #[tokio::test]
    async fn a_far_answer_is_made_anew() {
        let verb = |word: &str| VERBS.iter().find(|v| v.word == word).unwrap();
        let st = json!({"state": "idle", "seq": 1});
        let row = json!({"id": CHILD, "name": "w", "st": st, "fg": "zsh", "cwd": "/", "by": {"dev": ID, "term": ME, "name": "boss"},
            "ps": {"state": "idle"}, "resume": true, "host_agent": true, "ai": {"prog": "claude", "model": "claude-opus-5-5", "effort": "high"},
            "need": "codex 用不了默认模型"});
        let mut more = row.clone();
        more["device"] = json!(ID);
        more["token"] = json!("t");
        let full = json!({"ok": true, "busy": true, "term": CHILD, "name": "w", "st": st, "seq": null, "cols": 80, "rows": 24, "cx": 1, "cy": 2,
            "text": "x", "cut": "", "device": ID, "device_name": "me", "caller": ME, "parent": ME, "error": "no", "ids": [],
            "terms": [more, {"id": "w"}, {"name": "w"}, 1, {"id": "term:pty:a\u{7}"}]});
        for (word, want) in [
            ("ls", json!({"ok": true, "busy": true, "terms": [row]})),
            ("find", json!({"ok": true, "term": CHILD, "name": "w", "st": st})),
            ("open", json!({"ok": true, "term": CHILD, "name": "w"})),
            ("send", json!({"ok": true, "term": CHILD, "seq": null})),
            ("read", json!({"ok": true, "term": CHILD, "st": st, "cols": 80, "rows": 24, "cx": 1, "cy": 2, "text": "x", "cut": ""})),
            ("end", json!({"ok": true, "term": CHILD})),
        ] {
            assert_eq!(anew(verb(word), &full), want, "{word}");
            // Without the thing itself it is no success.
            let e = if matches!(word, "open" | "send" | "end") { code::UNSURE } else { BAD_REPLY };
            for bad in [json!({"ok": true}), json!({"ok": true, "term": "w", "terms": {}, "text": "x"}), json!({"ok": true, "term": 1, "text": "x"})] {
                assert_eq!(anew(verb(word), &bad), err(e), "{word}: {bad}");
            }
        }
        assert_eq!(anew(verb("read"), &json!({"ok": true, "term": CHILD})), err(BAD_REPLY));
        let two = json!({"ok": false, "error": "ambiguous", "ids": [CHILD, "w", 1, ME], "term": "w", "device": ID, "name": "w"});
        assert_eq!(anew(verb("end"), &two), json!({"ok": false, "error": "ambiguous", "ids": [CHILD, ME]}));
        assert_eq!(anew(verb("end"), &json!({"error": "asking", "term": CHILD})), json!({"ok": false, "error": "asking", "term": CHILD}));
        assert_eq!(anew(verb("end"), &json!({"error": code::PARENT, "parent": ME})), err(code::NOT_OWN));
        for none in [json!({}), json!({"error": 1}), json!([])] {
            assert_eq!(anew(verb("end"), &none), err(BAD_REPLY), "{none}");
        }
        // All the way: which device it is, this one says.
        let b = fake(move |_| Some(full.clone()));
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        assert_eq!(a.ask(end()).await, json!({"ok": true, "term": CHILD, "device": OTHER, "device_name": "Mac-B"}));
    }

    #[tokio::test]
    async fn an_old_device_is_told_apart() {
        for said in ["unknown op", "bad request"] {
            let b = fake(move |_| Some(err(said)));
            let a = dev(boss).await;
            knows(&a, &b.key, b.port);
            let others = ["term_ls", "term_find", "term_read"].map(|cmd| json!({"cmd": cmd, "device": OTHER, "term": "w"}));
            // One from before `park` and `resume` says `unknown op` of them too.
            for cmd in others.into_iter().chain([open(), end(), answer(), park(), resume()]) {
                let want = json!({"ok": false, "error": OLD_DEVICE, "device": OTHER, "device_name": "Mac-B"});
                assert_eq!(a.ask(cmd.clone()).await, want, "{said}: {cmd}");
            }
            assert!(a.results().iter().all(|l| l.2 == OLD_DEVICE) && a.results().len() == 5, "{:?}", a.results());
        }
        // One of this version that cannot read the arguments does not pass for one.
        let b = dev_as(OTHER, "Mac-B", |_| Some(json!({"error": BAD_REQUEST}))).await;
        assert_eq!(told(&b, Some(ID), json!({"op": "term_cmd", "cmd": "find", "args": {}})).await, err(BAD_ARGS));
        assert_eq!(told(&b, Some(ID), json!({"op": "term_cmd", "cmd": "new", "args": {}})).await, err("unknown op"));
    }

    #[tokio::test]
    async fn both_sides_leave_a_line_without_words() {
        let a = dev(|req| {
            Some(match req["term"] == PARENT {
                true => json!({"error": code::NOT_FOUND}),
                false => json!({"ok": true, "term": ME, "name": SECRET}),
            })
        })
        .await;
        let b = dev_as(OTHER, "Mac-B", |req| {
            Some(match req["op"].as_str() {
                Some("end_own") if req["far"]["gone"].is_null() => json!({"error": code::PARENT, "term": CHILD, "parent": PARENT}),
                Some("say") if !req["answer"].is_null() => json!({"error": format!("a dialog: {SECRET}"), "term": CHILD}),
                _ => json!({"ok": true, "term": CHILD, "name": SECRET, "seq": 1, "text": SECRET, "terms": [], "st": null}),
            })
        })
        .await;
        meet(&a, &b);
        log_in(&a, &b);
        let to = |mut cmd: Value| {
            (cmd["device"], cmd["caller"]) = (json!(OTHER), json!(ME));
            cmd
        };
        for (cmd, ok) in [
            (json!({"cmd": "term_ls"}), true),
            (json!({"cmd": "term_find", "term": SECRET}), true),
            (json!({"cmd": "term_read", "term": SECRET}), true),
            (json!({"cmd": "term_send", "term": SECRET, "text": SECRET, "keys": [SECRET]}), true),
            (json!({"cmd": "term_open_cmd", "name": SECRET, "cwd": SECRET, "cwd_here": format!("/{SECRET}"), "argv": ["echo", SECRET]}), true),
            (json!({"cmd": "term_send", "term": SECRET, "text": SECRET, "answer": 1}), false),
            (json!({"cmd": "term_end", "term": SECRET}), true),
        ] {
            let r = a.ask(to(cmd.clone())).await;
            assert_eq!(r["ok"], ok, "{cmd}: {r}");
        }
        let without_ts = |d: &Dev| -> Vec<Value> {
            let mut all = d.lines();
            all.iter_mut().for_each(|l| assert!(l.as_object_mut().unwrap().remove("ts").is_some()));
            all
        };
        let line = |op: &str, result: &str| json!({"op": op, "caller": {"dev": ID, "term": ME}, "term": CHILD, "result": result});
        let there = [line("open", "ok"), line("answer", "failed"), line("end", "ok")];
        assert_eq!(without_ts(&b), there);
        let here = there.map(|mut l| {
            l["device"] = json!(OTHER);
            l
        });
        assert_eq!(without_ts(&a), here);
        // The access record: no read, list or lookup, and of the end, which was asked for twice, only what came of it.
        let log = b.service_log();
        let events = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["op"] == "term_cmd");
        let events: Vec<(Value, Value)> = events.map(|l| (l["cmd"].clone(), l["result"].clone())).collect();
        let want = [("send", "ok"), ("open", "ok"), ("send", "failed"), ("end", "ok")];
        assert_eq!(events, want.map(|(cmd, result)| (json!(cmd), json!(result))));
        // One that is not reached.
        let mut cmd = end();
        (cmd["device"], cmd["term"]) = (json!("234567891"), json!(SECRET));
        assert_eq!(a.ask(cmd).await, json!({"ok": false, "error": OFFLINE, "device": "234567891", "device_name": "234567891"}));
        let last = json!({"op": "end", "caller": {"dev": ID, "term": ME}, "term": null, "result": OFFLINE, "device": "234567891"});
        assert_eq!((without_ts(&a).len(), without_ts(&a).pop()), (4, Some(last)));
        for d in [&a, &b] {
            assert!(!d.trace_text().contains(code::PARENT) && !d.service_log().contains(code::PARENT));
            assert!(!d.trace_text().contains(SECRET) && !d.service_log().contains(SECRET));
        }
    }

    #[tokio::test]
    async fn far_is_open_to_key_verified_guests_unless_terminals_are_off() {
        let a = dev(boss).await;
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        meet(&a, &b);
        let ls = || json!({"cmd": "term_ls", "device": OTHER});
        // Phase 0: a key-verified peer in the same relay group reaches terminal and Host commands without prior login.
        assert_eq!(a.ask(ls()).await["ok"], true);
        assert_eq!(all(&mut b.asked).len(), 1);
        // Also resolved by center device name (`local/device-names.json`) even without `hosts.json`.
        std::fs::remove_file(a.dir.path().join("local/hosts.json")).unwrap();
        let cache = json!({"store": "s", "names": {OTHER: {"name": "Studio-Center", "at": 1}}});
        std::fs::write(a.dir.path().join("local/device-names.json"), cache.to_string()).unwrap();
        assert_eq!(crate::ipc::device_of(&a.svc.state, "studio-center"), crate::ipc::Device::Remote(OTHER.into(), "Studio-Center".into()));
        meet(&a, &b);
        std::fs::write(b.dir.path().join("local/term.json"), r#"{"allow":false}"#).unwrap();
        for cmd in [ls(), open(), end()] {
            assert_eq!(a.ask(cmd).await["error"], "terminal sessions are off");
        }
        assert!(all(&mut b.asked).is_empty());
    }

    #[tokio::test]
    async fn without_a_key_or_an_id_nobody_is_asked() {
        let b = fake(done);
        let a = dev(boss).await;
        assert_eq!(a.ask(end()).await["error"], NO_KEY);
        knows(&a, &b.key, b.port);
        a.svc.state.cfg.lock().unwrap().id = None;
        for cmd in [open(), end(), answer()] {
            assert_eq!(a.ask(cmd).await["error"], NO_ID);
        }
        assert_eq!(a.ask(json!({"cmd": "term_ls", "device": OTHER})).await["ok"], true);
    }

    #[tokio::test]
    async fn what_the_other_device_could_not_read_is_too_long() {
        let mut b = fake(done);
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let mut cmd = open();
        cmd["argv"] = json!(["x".repeat(MAX_LINE)]);
        assert_eq!(a.ask(cmd).await["error"], code::TOO_LONG);
        assert_eq!(all(&mut b.asked), ["ping"]);
    }

    #[tokio::test]
    async fn an_asker_that_leaves_takes_its_request_with_it() {
        let mut b = fake(|_| None);
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let c = a.client(&[open()]).await;
        assert_eq!((b.next().await, b.next().await["cmd"].clone()), (json!("ping"), json!("open")));
        drop(c);
        assert_eq!(b.next().await, "left");
        a.until_traced(1).await;
        assert_eq!(a.results(), [("open".into(), Value::Null, code::UNSURE.into())]);
        // While its terminal is still looked up, the other device has heard nothing.
        let mut a = dev(|_| None).await;
        knows(&a, &b.key, b.port);
        let c = a.client(&[end()]).await;
        assert_eq!(a.next().await["op"], "find");
        drop(c);
        a.until_traced(1).await;
        assert_eq!(a.results(), [("end".into(), Value::Null, "failed".into())]);
        assert!(all(&mut b.asked).is_empty());
    }

    /// The same at the other end: serve sees that the asker is gone, and what came of it is written down.
    #[tokio::test]
    async fn a_request_that_is_closed_is_closed_at_serve() {
        let mut b = dev_as(OTHER, "Mac-B", |_| None).await;
        let (near, far) = tokio::io::duplex(1000);
        let (state, op) = (b.svc.state.clone(), serde_json::from_value(json!({"op": "term_cmd", "cmd": "open", "args": {}})).unwrap());
        let served = tokio::spawn(async move { serve(&state, Box::new(near), &peer(Some(ID)), op).await });
        assert_eq!(b.next().await["op"], "open_cmd");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(b.asked.try_recv().is_err(), "closed with its asker there");
        drop(far);
        assert_eq!(b.next().await, "left");
        served.await.unwrap().unwrap();
        assert_eq!(b.results(), [("open".into(), json!(CHILD), "failed".into())]);
    }

    /// `(error, after how many seconds)` of the reply of `b` to `word`, when its serve gives no answer: it is not up, or has the
    /// request.
    async fn unanswered(b: &mut Dev, word: &str, up: bool) -> (Value, u64) {
        let (state, verb) = (b.svc.state.clone(), VERBS.iter().find(|v| v.word == word).unwrap());
        let starting = if up { None } else { Some(crate::workers::hold_starts(&state).await) };
        let (near, mut far) = tokio::io::duplex(1000);
        let op = serde_json::from_value(json!({"op": "term_cmd", "cmd": word, "args": {"term": "w"}})).unwrap();
        let began = tokio::time::Instant::now();
        let served = tokio::spawn({
            let state = state.clone();
            async move { serve(&state, Box::new(near), &peer(Some(ID)), op).await }
        });
        if up {
            while b.next().await["op"] != verb.op {}
        } else {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        // From here on the clock jumps to the next thing that waits for it.
        tokio::time::pause();
        let r = read_json(&mut far).await.unwrap();
        let secs = began.elapsed().as_secs();
        tokio::time::resume();
        drop(far);
        served.await.unwrap().unwrap();
        drop(starting);
        if up {
            while b.next().await != "left" {}
        } else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert!(all(&mut b.asked).iter().all(|v| v["op"] != verb.op), "{word}: serve was asked after all");
        }
        (r["error"].clone(), secs)
    }

    /// The asking device gives up after 100 s and 25 s.
    #[tokio::test]
    async fn the_answer_is_there_before_the_asking_device_gives_up() {
        let mut b = dev_as(OTHER, "Mac-B", |_| None).await;
        for (word, secs, silent) in [("open", 96, code::UNSURE), ("send", 21, code::UNSURE), ("end", 21, code::UNSURE), ("read", 21, code::BUSY)] {
            assert_eq!(unanswered(&mut b, word, false).await, (json!(code::BUSY), secs), "{word}");
            assert_eq!(unanswered(&mut b, word, true).await, (json!(silent), secs), "{word}");
        }
        let line = |op: &str, result: &str| (op.to_string(), Value::Null, result.to_string());
        let both = |op| [line(op, code::BUSY), line(op, code::UNSURE)];
        assert_eq!(b.results(), [both("open"), both("end")].concat());
    }

    /// The first try always has its whole time, and the answer is there before the CLI gives up.
    #[test]
    fn the_times_fit_into_each_other() {
        for (word, all, cli) in [("open", OPEN_ALL, 150), ("send", ALL, 75), ("end", ALL, 75), ("park", ALL, 75), ("resume", OPEN_ALL, 150)] {
            let op = Op::TermCmd { cmd: word.into(), caller: None, args: json!({}) };
            let first = LOOK_WAIT + PING_WAIT + reply_wait(&op);
            assert!(first < all && all < Duration::from_secs(cli), "{word}: {first:?}");
        }
        // On the other device: serve, once it is up, has no less than for a command typed there, and the answer has time to come.
        for verb in &VERBS {
            let op = Op::TermCmd { cmd: verb.word.into(), caller: None, args: json!({}) };
            let there = time_here(&op);
            assert!(verb.wait() < there && there + Duration::from_secs(3) < reply_wait(&op), "{}: {there:?}", verb.word);
        }
        assert!(PING_WAIT > rapp_conn::dial::REPLY_WAIT + Duration::from_secs(10));
    }

    /// `rapp host send --on`: the way found and the whole reply fit into the time of this service, and that, with the
    /// terminal it was run in looked up first (`caller_of`, `LOOK_WAIT` for both its lookups together), into the CLI's
    /// (`HOST_SEND_CALL`, 110 s); the other device answers before this one gives up.
    #[test]
    fn a_host_send_has_time_for_its_reply() {
        let op = Op::TermCmd { cmd: HOST_SEND.into(), caller: None, args: json!({}) };
        assert!(PING_WAIT + reply_wait(&op) < HOST_SEND_ALL, "{HOST_SEND_ALL:?}");
        assert!(LOOK_WAIT + HOST_SEND_ALL < Duration::from_secs(110), "{HOST_SEND_ALL:?}");
        assert!(crate::host::send::MOST + SPARE <= reply_wait(&op));
    }

    #[tokio::test]
    async fn a_long_screen_comes_from_another_device() {
        const LEN: usize = 300_000;
        let a = dev(boss).await;
        let b = dev_as(OTHER, "Mac-B", |_| Some(json!({"ok": true, "term": CHILD, "text": "x".repeat(LEN)}))).await;
        meet(&a, &b);
        log_in(&a, &b);
        let r = a.ask(json!({"cmd": "term_read", "device": OTHER, "term": "w", "lines": 2000})).await;
        assert_eq!((&r["ok"], r["text"].as_str().map(str::len)), (&json!(true), Some(LEN)));
    }

    #[tokio::test]
    async fn the_lists_of_another_device_are_passed_on() {
        let a = dev(|_| Some(json!({"terms": [{"id": ME}], "hosts": []}))).await;
        // Its serve closes the watch after the first.
        let b = dev_as(OTHER, "Mac-B", |_| Some(json!({"terms": [{"id": CHILD}], "hosts": []}))).await;
        meet(&a, &b);
        log_in(&a, &b);
        for (device, want) in [
            (json!("mac-b"), vec![json!({"ok": true, "terms": [{"id": CHILD}], "hosts": []}), err(OFFLINE)]),
            (json!("234567891"), vec![err(OFFLINE)]),
            (json!("nobody"), vec![err(UNKNOWN_DEVICE)]),
            (Value::Null, vec![json!({"ok": true, "terms": [{"id": ME}], "hosts": []}), err("the terminal worker ended the watch")]),
        ] {
            let mut c = a.client(&[json!({"cmd": "term_watch", "device": device})]).await;
            for line in want {
                assert_eq!(reply(&mut c).await, line, "{device}");
            }
            let mut rest = String::new();
            assert_eq!(tokio::time::timeout(SOON, c.read_line(&mut rest)).await.unwrap().unwrap(), 0, "{device}: {rest}");
        }
    }

    // ---- rapp host send to another device (host-send spec 2026-12-13 §2, §4 rule 3) ----

    /// `host_send` at the IPC of `a`.
    async fn host_send(a: &Dev, cmd: Value) -> Value {
        crate::host::send::ipc(&a.svc.state, &cmd, None, None, std::future::pending()).await
    }

    /// The `host_send` lines of the audit record of `d`.
    fn sends(d: &Dev) -> Vec<rapp_net::audit::Line> {
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        all.into_iter().filter(|l| l.via == rapp_net::audit::via::HOST_SEND).collect()
    }

    /// A device of this version with the terminal `ME`, called boss, in its list.
    fn boss_listed(req: &Value) -> Option<Value> {
        Some(match req["op"] == "told" {
            true => json!({"ok": true, "busy": false, "terms": [{"id": ME, "name": "boss"}]}),
            false => json!({"error": code::NOT_FOUND}),
        })
    }

    /// One that does not know the command has no Host to take it: `no host`, not `old device`.
    #[tokio::test]
    async fn an_old_device_is_no_host() {
        for said in ["unknown op", "bad request"] {
            let mut b = fake(move |_| Some(err(said)));
            let a = dev(boss).await;
            knows(&a, &b.key, b.port);
            let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x"})).await;
            assert_eq!(r, json!({"ok": false, "error": NO_HOST, "device": OTHER, "device_name": "Mac-B"}), "{said}");
            let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "x"}});
            assert_eq!(all(&mut b.asked), [json!("ping"), asked], "{said}");
        }
    }

    /// chat-agy-reply 12-30: what that device said comes with its clock less this one's (`skew_ms`), as its ping told it: the
    /// round table finds the line among its Host's turns by when it went, and those times are by that clock. An older device's
    /// ping tells none.
    #[cfg(feature = "full")]
    #[tokio::test]
    async fn the_answer_has_that_devices_clock() {
        let took = |_: &Value| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": 3, "how": "reply"}));
        for clock in [-40_400, 13_468] {
            let b = fake_with(Some(clock), took);
            let a = dev(boss).await;
            knows(&a, &b.key, b.port);
            let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x"})).await;
            assert_eq!(r["ok"], true, "{r}");
            let skew = r["skew_ms"].as_i64().unwrap_or_else(|| panic!("{r}"));
            assert!((clock - 1500..=clock + 1500).contains(&skew), "{clock}: {r}");
        }
        let b = fake(took);
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x"})).await;
        assert_eq!((&r["ok"], &r["skew_ms"]), (&json!(true), &Value::Null), "{r}");
        assert_eq!(skew_of(&json!({"ok": true, "now": 10_000}), 4_000, Duration::from_secs(2)), Some(5_000));
        assert_eq!(skew_of(&json!({"ok": true}), 4_000, Duration::ZERO), None);
    }

    /// rt-voice-lost: a line's number goes along to that device; an older one leaves it be.
    #[tokio::test]
    async fn a_lines_number_goes_along() {
        let mut b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": null})));
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x", "trace": "v00aa11bb"})).await;
        assert_eq!(r["ok"], true, "{r}");
        let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "x", "trace": "v00aa11bb"}});
        assert_eq!(all(&mut b.asked), [json!("ping"), asked]);
    }

    /// rt-voice-lost: the device a numbered line comes to notes how its Host took it, by the number, never the words.
    #[tokio::test]
    async fn the_device_a_numbered_line_comes_to_notes_it() {
        let a = dev(boss).await;
        let b = dev_as(OTHER, "Mac-B", |_| None).await;
        meet(&a, &b);
        log_in(&a, &b);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "zq半句话", "trace": "v00aa11bb"})).await;
        assert_eq!(r["ok"], false, "no Host there: {r}");
        let log = b.service_log();
        assert!(!log.contains("zq半句话"), "{log}");
        let ins: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["ev"] == "host_send_in").collect();
        assert_eq!(ins.len(), 1, "{log}");
        assert_eq!((&ins[0]["trace"], &ins[0]["len"]), (&json!("v00aa11bb"), &json!(5)));
        assert!(ins[0]["result"].is_string() && ins[0]["result"] != "sent", "{}", ins[0]);
    }

    /// rapp-mcp spec §5.1: a line from the Claude app says so to that device, which writes its source so and audits it as
    /// the Claude app's.
    #[tokio::test]
    async fn a_line_from_the_claude_app_goes_along_as_such() {
        let mut b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": null, "how": "say"})));
        let a = dev(|_| None).await;
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x", "from": "mcp"})).await;
        assert_eq!(r["ok"], true, "{r}");
        let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "x", "from": "mcp"}});
        assert_eq!(all(&mut b.asked), [json!("ping"), asked]);
        let audited: Vec<rapp_net::audit::Line> = rapp_net::audit::read(a.dir.path(), 1, chrono::Local::now().date_naive());
        assert!(audited.iter().any(|l| l.via == rapp_net::audit::via::MCP && l.text.as_deref() == Some("x")), "{audited:?}");
        // The device it comes to.
        let a = dev(|_| None).await;
        let b = dev_as(OTHER, "Mac-B", |_| None).await;
        meet(&a, &b);
        log_in(&a, &b);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "zq派活", "from": "mcp"})).await;
        assert_eq!(r["ok"], false, "no Host there: {r}");
        let there = rapp_net::audit::read(b.dir.path(), 1, chrono::Local::now().date_naive());
        let line = there.iter().find(|l| l.via == rapp_net::audit::via::MCP).unwrap_or_else(|| panic!("{there:?}"));
        let text = line.text.as_deref().unwrap_or_default();
        assert!(text.starts_with("zq派活（来自 ") && text.ends_with(" 的 Claude 应用）"), "{text}");
    }

    /// `--queue` goes along; how it went comes back, as that device says it.
    #[tokio::test]
    async fn a_queue_goes_along_and_how_comes_back() {
        let mut b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": null, "how": "queue"})));
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x", "queue": true})).await;
        assert_eq!((&r["ok"], &r["how"], &r["old_device"]), (&json!(true), &json!("queue"), &Value::Null), "{r}");
        let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "x", "queue": true}});
        assert_eq!(all(&mut b.asked), [json!("ping"), asked]);
    }

    /// One from before `how` took no `queue`: a line it took at work went as one said now.
    #[tokio::test]
    async fn old_device_queue_is_reported_as_say() {
        let b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": null})));
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x", "queue": true})).await;
        assert_eq!((&r["how"], &r["old_device"]), (&json!("say"), &json!(true)), "{r}");
    }

    /// The terminal it was run in goes along, as this device has it; of the answer only what it says of the Host.
    #[tokio::test]
    async fn a_host_send_elsewhere_says_who_sends() {
        let mut b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": 3, "text": SECRET, "terms": []})));
        let a = dev(boss_listed).await;
        knows(&a, &b.key, b.port);
        for device in [OTHER, "mac-b"] {
            let r = host_send(&a, json!({"cmd": "host_send", "device": device, "caller": ME, "text": "x"})).await;
            let want = json!({"ok": true, "term": CHILD, "name": "host", "seq": 3, "how": "reply", "old_device": true, "device": OTHER, "device_name": "Mac-B"});
            assert_eq!(r, want, "{device}");
            let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "caller": {"term": ME, "name": "boss"}, "args": {"text": "x"}});
            assert_eq!(all(&mut b.asked), [json!("ping"), asked], "{device}");
        }
        // From no terminal of rApp's: no caller.
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x"})).await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(all(&mut b.asked)[1], json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "x"}}));
        // This side keeps a line too: which terminal, to whose Host, what came of it.
        let lines = sends(&a);
        assert_eq!(lines.len(), 3, "{lines:?}");
        let caller = lines[0].caller.as_ref().unwrap();
        assert_eq!((caller.id.as_str(), caller.name.as_str()), (ME, "boss"));
        let target = lines[0].target.as_ref().unwrap();
        assert_eq!((target.id.as_str(), target.name.as_str(), lines[0].decision.as_str()), (CHILD, "Mac-B/host", "sent"));
        assert_eq!((lines[0].text.as_deref(), lines[0].device.as_deref()), (Some("x"), None));
        assert!(lines[2].caller.is_none(), "{lines:?}");
        // One refused there, and one not reached.
        let b = fake(|_| Some(err("working")));
        knows(&a, &b.key, b.port);
        let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x"})).await;
        assert_eq!(r, json!({"ok": false, "error": "working", "device": OTHER, "device_name": "Mac-B"}));
        let r = host_send(&a, json!({"cmd": "host_send", "device": "234567891", "text": "x"})).await;
        assert_eq!(r, json!({"ok": false, "error": OFFLINE, "device": "234567891", "device_name": "234567891"}));
        let lines = sends(&a);
        let last: Vec<(&str, &str)> = lines[3..].iter().map(|l| (l.target.as_ref().unwrap().id.as_str(), l.decision.as_str())).collect();
        assert_eq!(last, [(OTHER, "working"), ("234567891", OFFLINE)]);
        // A device it does not know is not asked.
        let r = host_send(&a, json!({"cmd": "host_send", "device": "nobody", "text": "x"})).await;
        assert_eq!(r["error"], UNKNOWN_DEVICE, "{r}");
    }

    /// The owner in the round-table window here (round-table spec §9 rule 6): the other device is told so, with no caller
    /// even when the window runs in one of this device's terminals; this side audits it as the round table's.
    #[tokio::test]
    async fn the_owner_at_the_round_table_goes_with_no_caller() {
        let mut b = fake(|_| Some(json!({"ok": true, "term": CHILD, "name": "host", "seq": 3, "terms": []})));
        let a = dev(boss_listed).await;
        knows(&a, &b.key, b.port);
        let cmd = json!({"cmd": "host_send", "device": OTHER, "caller": ME, "text": "发吧"});
        let r = crate::host::send::ipc_from(&a.svc.state, &cmd, None, None, Some(crate::host::send::Owner::Desk), std::future::pending()).await;
        assert_eq!(r["ok"], true, "{r}");
        let asked = json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": "发吧", "owner": true}});
        assert_eq!(all(&mut b.asked), [json!("ping"), asked]);
        let all = rapp_net::audit::read(a.dir.path(), 1, chrono::Local::now().date_naive());
        let l = all.last().unwrap();
        assert_eq!((l.via.as_str(), l.who.as_str(), l.caller.is_none()), (rapp_net::audit::via::ROUNDTABLE, rapp_net::audit::who::OWNER, true), "{l:?}");
    }

    /// Serve here: the owner said it in the round-table window of the other device; its mark names that device as this one
    /// calls it, whatever caller came along. Audited as the round table's, with that device.
    #[tokio::test]
    async fn the_owner_at_another_round_table_is_the_owner() {
        let b = dev_as(OTHER, "Mac-B", done).await;
        std::fs::write(b.dir.path().join("local/hosts.json"), json!([{"id": ID, "name": "Brece M4"}]).to_string()).unwrap();
        let op = json!({"op": "term_cmd", "cmd": HOST_SEND, "caller": {"term": ME, "name": "老布"}, "args": {"text": "发吧", "owner": true}});
        assert_eq!(told(&b, Some(ID), op).await, err(NO_HOST));
        let all = rapp_net::audit::read(b.dir.path(), 1, chrono::Local::now().date_naive());
        let l = all.last().unwrap();
        assert_eq!(l.text.as_deref(), Some("发吧（东家在 Brece M4 的圆桌说）"));
        assert_eq!((l.via.as_str(), l.who.as_str(), l.device.as_deref(), l.caller.is_none()), ("roundtable", "owner", Some(ID), true), "{l:?}");
    }

    /// Serve here: who sent it, by the name this device has for the other one, at the end of the line; the Host of this
    /// device takes it or not, and the audit has which device it came from.
    #[tokio::test]
    async fn a_host_send_from_another_device_says_where_from() {
        let mut b = dev_as(OTHER, "Mac-B", done).await;
        let hosts = json!([{"id": ID, "name": "Mac-A"}]);
        std::fs::write(b.dir.path().join("local/hosts.json"), hosts.to_string()).unwrap();
        let op = |caller: Value| json!({"op": "term_cmd", "cmd": HOST_SEND, "caller": caller, "args": {"text": "x"}});
        let me = json!({"term": ME, "name": "boss"});
        // Its component is off: no Host.
        assert_eq!(told(&b, Some(ID), op(me.clone())).await, err(NO_HOST));
        assert_eq!(told(&b, Some(ID), op(Value::Null)).await, err(NO_HOST));
        // One this device does not know is called by its id.
        assert_eq!(told(&b, Some("234567891"), op(Value::Null)).await, err(NO_HOST));
        // A caller with a name nobody may have goes as none.
        assert_eq!(told(&b, Some(ID), op(json!({"term": ME, "name": "a\u{1b}[2J"}))).await, err(NO_HOST));
        let lines = sends(&b);
        let got: Vec<(Option<&str>, Option<&str>, &str)> =
            lines.iter().map(|l| (l.device.as_deref(), l.text.as_deref(), l.decision.as_str())).collect();
        let from_a = format!("x（来自 Mac-A boss #{ID}/{ME}）");
        assert_eq!(
            got,
            [
                (Some(ID), Some(from_a.as_str()), NO_HOST),
                (Some(ID), Some("x（来自 Mac-A 的命令行，不用回话）"), NO_HOST),
                (Some("234567891"), Some("x（来自 234567891 的命令行，不用回话）"), NO_HOST),
                (Some(ID), Some("x（来自 Mac-A 的命令行，不用回话）"), NO_HOST),
            ]
        );
        let caller = lines[0].caller.as_ref().unwrap();
        assert_eq!((caller.id.as_str(), caller.name.as_str()), (ME, "boss"));
        // Words that are not there, or too many with the source, are said as they are.
        let mut long = op(Value::Null);
        long["args"]["text"] = json!("x".repeat(3000));
        assert_eq!(told(&b, Some(ID), long).await, err(crate::host::send::TOO_LONG));
        // Terminals off here: refused like the other commands.
        std::fs::write(b.dir.path().join("local/term.json"), r#"{"allow":false}"#).unwrap();
        assert_eq!(told(&b, Some(ID), op(Value::Null)).await["error"], "terminal sessions are off");
        // Audited all the same (spec §7.12).
        let lines = sends(&b);
        assert_eq!(lines.len(), 6, "{lines:?}");
        let off = (lines[5].device.as_deref(), lines[5].text.as_deref(), lines[5].decision.as_str());
        assert_eq!(off, (Some(ID), Some("x（来自 Mac-A 的命令行，不用回话）"), "terminal sessions are off"));
        // Nothing of it went to rapp-term; the access record has what came of it.
        assert!(all(&mut b.asked).is_empty());
        let log = b.service_log();
        let events = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["cmd"] == HOST_SEND);
        let mut events: Vec<Value> = events.map(|l| l["result"].clone()).collect();
        // The log has the same line twice in a row only once.
        events.dedup();
        assert_eq!(events, [NO_HOST, crate::host::send::TOO_LONG, "terminal sessions are off"]);
        assert!(!log.contains("来自"), "no words in the log: {log}");
    }

    /// The command line hung up (Ctrl-C) while the other device works on it: the request is dropped, so that one sees its
    /// asker leave; this side says it may have gone, and records so.
    #[tokio::test]
    async fn a_host_send_whose_command_line_left_is_dropped() {
        let mut b = fake(|_| None);
        let a = dev(boss).await;
        knows(&a, &b.key, b.port);
        let (go, gone) = tokio::sync::oneshot::channel::<()>();
        let cmd = json!({"cmd": "host_send", "device": OTHER, "text": "x"});
        let state = a.svc.state.clone();
        let asked = tokio::spawn(async move {
            crate::host::send::ipc(&state, &cmd, None, None, async {
                let _ = gone.await;
            })
            .await
        });
        assert_eq!(b.next().await, json!("ping"));
        assert_eq!(b.next().await["cmd"], HOST_SEND);
        drop(go);
        assert_eq!(asked.await.unwrap()["error"], code::UNSURE);
        assert_eq!(b.next().await, json!("left"));
        let lines = sends(&a);
        assert_eq!(lines.iter().map(|l| l.decision.as_str()).collect::<Vec<_>>(), [code::UNSURE]);
        // Gone before it was asked: nothing went.
        let r = crate::host::send::ipc(&a.svc.state, &json!({"cmd": "host_send", "device": OTHER, "text": "x"}), None, None, async {}).await;
        assert_eq!(r["error"], crate::host::send::LEFT, "{r}");
        assert!(all(&mut b.asked).is_empty());
    }

    /// `--wait` asking again from another device: the same refusal is recorded once, here and in the access record; a try
    /// that is not one again, or another refusal, is recorded. The sending side asks with `again` and records the same way.
    #[tokio::test]
    async fn a_try_again_from_another_device_is_recorded_once() {
        let b = dev_as(OTHER, "Mac-B", done).await;
        let op = |text: &str, again: bool| json!({"op": "term_cmd", "cmd": HOST_SEND, "args": {"text": text, "again": again}});
        for (text, again) in [("x", false), ("x", true), ("x", true), (" ", true), ("x", true)] {
            told(&b, Some(ID), op(text, again)).await;
        }
        let decisions: Vec<String> = sends(&b).into_iter().map(|l| l.decision).collect();
        assert_eq!(decisions, [NO_HOST, crate::host::send::EMPTY, NO_HOST]);
        // Not even as a repeat of the line before.
        let log = b.service_log();
        let lines: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect();
        let events: Vec<&Value> = lines.iter().filter(|l| l["cmd"] == HOST_SEND).map(|l| &l["result"]).collect();
        assert_eq!(events, [NO_HOST, crate::host::send::EMPTY, NO_HOST], "{log}");
        assert!(!lines.iter().any(|l| l["ev"] == "repeat"), "{log}");
        // Not one again: recorded.
        told(&b, Some(ID), op("x", false)).await;
        assert_eq!(sends(&b).len(), 4);
        // The sending side.
        let mut far = fake(|_| Some(err("working")));
        let a = dev(boss).await;
        knows(&a, &far.key, far.port);
        for again in [false, true, true] {
            let r = host_send(&a, json!({"cmd": "host_send", "device": OTHER, "text": "x", "again": again})).await;
            assert_eq!(r["error"], "working", "{r}");
        }
        let asked: Vec<Value> = all(&mut far.asked).into_iter().filter(|v| v["cmd"] == HOST_SEND).map(|v| v["args"].clone()).collect();
        assert_eq!(asked, [json!({"text": "x"}), json!({"text": "x", "again": true}), json!({"text": "x", "again": true})]);
        assert_eq!(sends(&a).len(), 1);
    }
}
