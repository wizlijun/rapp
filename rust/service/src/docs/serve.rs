//! `doc_watch` (live documents spec §5.2): another device hears how a document is, and again whenever it changes. The same
//! check as when a person there taps the file, and never a word of the text: that one gets it with `res_get`. The other
//! `doc_*` are one question and one answer (step 2 spec §13.1), and this computer's own programs ask them too.

use super::watch::{DocState, Now, Watching, MAX_BYTES};
use super::{At, Who, ID};
use crate::peer::log_request;
use crate::res::local::{alive, asked_path, open};
use crate::res::serve::taken;
use crate::state::{Peer, State};
use anyhow::Result;
use rapp_conn::Pipe;
use rapp_docs::log::How;
use rapp_net::line::{err, ok, write_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{watch, Mutex};
use tokio::time::{sleep, sleep_until, timeout, Instant};

/// How long there is for the first line: the other device gives up after 20 s.
const FIRST_WAIT: Duration = Duration::from_secs(15);
/// A document last seen gone, or too big, was opened just now: what it is found to be after this is so.
const SETTLED: Duration = Duration::from_secs(3);
/// A line that says that all is well goes out when none did for so long.
const BEAT: Duration = Duration::from_secs(20);
/// How often the session is asked after.
const ALIVE_EVERY: Duration = Duration::from_secs(5);
/// How long the other device has to take the last line.
const TAKE_WAIT: Duration = Duration::from_secs(5);
/// The same behind a whole document, which may be long on its way through a slow relay, and how long each part of it has.
const TAKE_TEXT_WAIT: Duration = Duration::from_secs(300);
const PART_WAIT: Duration = Duration::from_secs(30);
/// The component is on, but does not run right now (it failed, and is started again), or did not get to it.
pub const NOT_READY: &str = "not ready";

/// Which sessions were running when they were last asked after, and when that was: watches of one session ask once.
#[derive(Default)]
pub(super) struct Sessions(Mutex<HashMap<String, (Instant, bool)>>);

impl Sessions {
    /// Whether `term` has ended. Only a plain answer says so: a terminal worker that does not answer is only busy.
    async fn ended(&self, state: &Arc<State>, term: &str) -> bool {
        let mut known = self.0.lock().await;
        if let Some((_, ended)) = known.get(term).filter(|(at, _)| at.elapsed() < ALIVE_EVERY / 2) {
            return *ended;
        }
        let ended = alive(state, term).await.is_err_and(|r| r["error"] == "no session");
        known.retain(|_, (at, _)| at.elapsed() < ALIVE_EVERY);
        known.insert(term.into(), (Instant::now(), ended));
        ended
    }
}

/// A document that is watched, as it was first, and whether the component runs.
type Begun = (Watching, Now, watch::Receiver<bool>);

pub async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> Result<()> {
    let Op::DocWatch { term, path, v: knows, .. } = op else { return answer(state, s, peer, op).await };
    let begun = timeout(FIRST_WAIT, begin(state, peer, &term, &path, knows)).await.unwrap_or_else(|_| Err(err(NOT_READY)));
    let mut more = None;
    let first = match &begun {
        Ok((w, now, _)) => {
            let mut v = line(now);
            (v["doc"], v["epoch"], v["can"]) = (json!(now.doc), json!(now.epoch), json!(["watch"]));
            if knows >= 2 {
                v["more"] = state.docs.more(w.path(), knows).await;
                more = Some(v["more"].clone());
            }
            v
        }
        Err(r) => r.clone(),
    };
    // Never which document.
    log_request(state, peer, json!({"op": "doc_watch"}), &first);
    write_json(&mut s, &first).await?;
    if let Ok(begun) = begun {
        follow(state, &mut s, &term, begun, more, knows).await;
    }
    let _ = timeout(TAKE_WAIT, s.shutdown()).await;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// `Err` is the refusal as a reply.
async fn begin(state: &Arc<State>, peer: &Peer, term: &str, path: &str, knows: u64) -> Result<Begun, Value> {
    if !state.components.is_on(ID) {
        return Err(crate::components::off_reply(ID));
    }
    let real = if knows >= 2 {
        locate(state, peer, term, path).await?.real
    } else {
        of_session(state, peer, term, path).await?
    };
    let running = state.docs.running();
    let mut w = state.docs.watch(real).map_err(err)?;
    let settled = Instant::now() + SETTLED;
    loop {
        let late = Instant::now() >= settled;
        let now = w.now.borrow_and_update().clone();
        match now.map(|n| (n.state, n)) {
            Some((DocState::Ok | DocState::Readonly, now)) => return Ok((w, now, running)),
            Some((DocState::Off, _)) => return Err(crate::components::off_reply(ID)),
            Some((DocState::Gone, _)) if late => return Err(err("gone")),
            Some((DocState::TooBig, _)) if late => return Err(err("too big")),
            _ => {}
        }
        tokio::select! {
            r = w.now.changed() => if r.is_err() {
                return Err(crate::components::off_reply(ID));
            },
            _ = sleep_until(settled), if !late => {}
        }
    }
}

/// What a line says of a document.
fn line(now: &Now) -> Value {
    let mut v = ok(json!({"state": now.state.as_str()}));
    if matches!(now.state, DocState::Ok | DocState::Readonly) {
        (v["n"], v["rev"], v["size"], v["at"]) = (json!(now.n), json!(now.rev), json!(now.size), json!(now.at));
    }
    v
}

/// Tells what changes until the other device closes the stream, the component stops or the session ends. `more`: what the
/// first line said besides, if the other device knows that.
async fn follow(state: &Arc<State>, s: &mut Pipe, term: &str, (mut w, first, mut running): Begun, mut more: Option<Value>, version: u64) {
    let mut epoch = first.epoch;
    let mut tick = state.docs.more_told();
    let (knows, path) = (more.is_some(), w.path().to_path_buf());
    let over = async {
        loop {
            sleep(ALIVE_EVERY).await;
            // One that is kept open goes on, if the other device knows that there are such.
            if state.docs.sessions.ended(state, term).await && !(knows && state.docs.shared.is_open(&path)) {
                return;
            }
        }
    };
    let mut over = std::pin::pin!(over);
    let mut buf = [0u8; 256];
    let mut beat = Instant::now() + BEAT;
    loop {
        let (line, last) = tokio::select! {
            biased;
            // What it writes is ignored; its close ends the watch.
            n = s.read(&mut buf) => match n {
                Ok(1..) => continue,
                _ => return,
            },
            r = w.now.changed() => {
                let Some(now) = w.now.borrow_and_update().clone().filter(|_| r.is_ok()) else { return };
                let mut v = line(&now);
                // The versions are counted anew.
                if v.get("n").is_some() && now.epoch != epoch {
                    v["epoch"] = json!(now.epoch);
                    epoch = now.epoch;
                }
                (Some(v), now.state == DocState::Off)
            }
            // It failed: nothing would be told until it runs again.
            _ = running.wait_for(|r| !*r) => return,
            _ = &mut over => (Some(ok(json!({"state": "ended"}))), true),
            _ = sleep_until(beat) => (Some(ok(json!({"beat": true}))), false),
            _ = tick.changed(), if more.is_some() => (None, false),
        };
        if let Some(line) = line {
            if write_json(s, &line).await.is_err() || last {
                return;
            }
            beat = Instant::now() + BEAT;
        }
        // After whatever happened: a new version may change it as well.
        if let Some(told) = &mut more {
            let now = state.docs.more(w.path(), version).await;
            if *told != now {
                *told = now;
                if write_json(s, &ok(json!({"more": told}))).await.is_err() {
                    return;
                }
            }
        }
    }
}

/// One question of another device, and its answer.
async fn answer(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> Result<()> {
    let name = serde_json::to_value(&op).map_or(Value::Null, |v| v["op"].clone());
    if let Op::DocGet { term, path, rev } = &op {
        return give(state, s, peer, (term, path, rev)).await;
    }
    let r = timeout(FIRST_WAIT, asked(state, peer, op)).await.unwrap_or_else(|_| err(NOT_READY));
    // Never which document, nor a word of it.
    log_request(state, peer, json!({"op": name}), &r);
    write_json(&mut s, &r).await?;
    let _ = timeout(TAKE_WAIT, s.shutdown()).await;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// `doc_get`: `{"ok":true,"size","rev"}` and the bytes of that version, or the refusal alone.
async fn give(state: &Arc<State>, mut s: Pipe, peer: &Peer, (term, path, rev): (&str, &str, &str)) -> Result<()> {
    let found = async {
        let op = Op::DocGet { term: term.into(), path: path.into(), rev: rev.into() };
        if let Some(no) = state.docs.refuses(state, &op).await {
            return Err(no);
        }
        let at = locate(state, peer, term, path).await?;
        state.docs.get(&at, rev).await
    };
    let found = timeout(FIRST_WAIT, found).await.unwrap_or_else(|_| Err(err(NOT_READY)));
    let r = match &found {
        Ok((rev, bytes)) => ok(json!({"size": bytes.len(), "rev": rev})),
        Err(r) => r.clone(),
    };
    log_request(state, peer, json!({"op": "doc_get"}), &r);
    write_json(&mut s, &r).await?;
    for part in found.iter().flat_map(|(_, b)| b.chunks(64 * 1024)) {
        // No update restarts the service meanwhile.
        state.activity.touch();
        if !matches!(timeout(PART_WAIT, s.write_all(part)).await, Ok(Ok(()))) {
            return Ok(());
        }
    }
    let _ = timeout(TAKE_WAIT, s.shutdown()).await;
    taken(&mut s, if found.is_ok() { TAKE_TEXT_WAIT } else { TAKE_WAIT }).await;
    Ok(())
}

async fn asked(state: &Arc<State>, peer: &Peer, op: Op) -> Value {
    if let Some(no) = state.docs.refuses(state, &op).await {
        return no;
    }
    let at = match (place_of(&op), &op) {
        // Not by what a terminal handed over: by the path (step 3 spec §12.1); what may be done there, they say.
        (Some((term, path)), Op::DocTake { .. } | Op::DocMoved { .. }) => crate::term::allowed(state).map_err(|e| err(&e)).map(|_| {
            let asked = asked_path(path);
            At { real: std::fs::canonicalize(&asked).unwrap_or(asked), term: term.into(), open: false }
        }),
        (Some((term, path)), _) => locate(state, peer, term, path).await,
        (None, _) => crate::term::allowed(state).map(|_| nowhere()).map_err(|e| err(&e)),
    };
    let who = Who { name: peer.name.clone().or_else(|| peer.id.clone()), how: How::App, cli: false, term: None, from: None };
    match at {
        Ok(at) => state.docs.ask(state, &at, op, &who).await,
        Err(no) => no,
    }
}

/// The session and the path `op` is about; None: about no document.
fn place_of(op: &Op) -> Option<(&str, &str)> {
    match op {
        Op::DocNotes { term, path }
        | Op::DocLog { term, path }
        | Op::DocGet { term, path, .. }
        | Op::DocAsks { term, path }
        | Op::DocPut { term, path, .. }
        | Op::DocNote { term, path, .. }
        | Op::DocPick { term, path, .. }
        | Op::DocRestore { term, path, .. }
        | Op::DocSkip { term, path, .. }
        | Op::DocUp { term, path, .. }
        | Op::DocHold { term, path, .. }
        | Op::DocTake { term, path, .. }
        | Op::DocMoved { term, path, .. } => Some((term, path)),
        _ => None,
    }
}

/// For a question about no document.
fn nowhere() -> At {
    At { real: PathBuf::new(), term: String::new(), open: false }
}

/// The document `path` of session `term`, for another device: the check `doc_watch` does, but one that is kept open needs
/// no session. `Err` is the refusal as a reply.
async fn locate(state: &Arc<State>, peer: &Peer, term: &str, path: &str) -> Result<At, Value> {
    crate::term::allowed(state).map_err(|e| err(&e))?;
    let (docs, asked) = (state.docs.clone(), asked_path(path));
    let kept = move || docs.shared.open_at(&asked).map(|p| (std::fs::metadata(&p).map_or(0, |m| m.len()), p));
    if let Some((size, real)) = tokio::task::spawn_blocking(kept).await.ok().flatten() {
        if size > MAX_BYTES {
            return Err(err("too big"));
        }
        return Ok(At { real, term: term.into(), open: true });
    }
    Ok(At { real: of_session(state, peer, term, path).await?, term: term.into(), open: false })
}

/// The same of one that session `term` has to be running for.
async fn of_session(state: &Arc<State>, peer: &Peer, term: &str, path: &str) -> Result<PathBuf, Value> {
    crate::term::allowed(state).map_err(|e| err(&e))?;
    let file = open(state, term, path, true, ("out", peer.id.clone())).await?;
    if file.size > MAX_BYTES {
        return Err(err("too big"));
    }
    Ok(file.path)
}

/// The same questions from a program on this computer: `{"cmd":"doc_…","path",…}`. It could change the file itself, so no
/// session need have handed it over. `by`: who it says it is.
/// `doc_open`, `doc_close` (§5.3) and `doc_diff` (§10) are only for them.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    if matches!(cmd["cmd"].as_str(), Some("doc_open" | "doc_close" | "doc_diff")) {
        return only_here(state, cmd).await;
    }
    let mut v = cmd.clone();
    v["op"] = cmd["cmd"].clone();
    if !v["term"].is_string() {
        v["term"] = json!("");
    }
    let Some(op) = serde_json::from_value::<Op>(v).ok().filter(Op::is_doc) else { return err("bad_args") };
    if let Some(no) = state.docs.refuses(state, &op).await {
        return no;
    }
    let at = match place_of(&op) {
        Some((term, path)) => {
            let (term, path) = (term.to_string(), asked_path(path));
            let found = tokio::task::spawn_blocking(move || std::fs::canonicalize(path).ok().filter(|p| p.is_file())).await;
            match found.ok().flatten() {
                Some(real) => At { real, term, open: false },
                None => return err("gone"),
            }
        }
        None => nowhere(),
    };
    let name = match cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()) {
        // That is how note.md knows a person.
        Some(b) if b.to_lowercase().starts_with("human:") || b.chars().any(char::is_control) => return err("bad_args"),
        Some(b) => b.to_string(),
        None if super::writes(&op) => tool_in(state, &at.term).await.to_string(),
        None => String::new(),
    };
    // The terminal by the name it has now (step 3 spec §8.1).
    let term = row_of(state, &at.term).await["name"].as_str().filter(|n| !n.is_empty()).map(String::from);
    state.docs.ask(state, &at, op, &Who { name: Some(name), how: How::Cli, cli: true, term, from: None }).await
}

/// `{"cmd":"doc_open","path","term"}`, `{"cmd":"doc_close","path"}`, `{"cmd":"doc_diff","path","term"}`.
async fn only_here(state: &Arc<State>, cmd: &Value) -> Value {
    if !state.components.is_on(ID) {
        return crate::components::off_reply(ID);
    }
    let Some(path) = cmd["path"].as_str().map(asked_path).filter(|p| p.is_absolute()) else { return err("bad_args") };
    let docs = state.docs.clone();
    let term = cmd["term"].as_str().unwrap_or_default().to_string();
    let work: Box<dyn FnOnce() -> Value + Send> = match cmd["cmd"].as_str() {
        Some("doc_open") => {
            let title = row_of(state, &term).await["name"].as_str().unwrap_or_default().to_string();
            Box::new(move || docs.open_doc(&path, &term, &title))
        }
        Some("doc_close") => Box::new(move || docs.close_doc(&path)),
        _ => Box::new(move || match std::fs::canonicalize(path) {
            Ok(real) => docs.diff(&At { real, term, open: false }),
            Err(_) => err("gone"),
        }),
    };
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| err("failed"))
}

/// The AI tools a change can be told to be of, by the program in front.
const TOOLS: [&str; 5] = ["claude", "codex", "opencode", "agy", "dsh-tui"];

/// Session `term` as the terminal worker lists it; null if there is none.
async fn row_of(state: &Arc<State>, term: &str) -> Value {
    if term.is_empty() {
        return Value::Null;
    }
    let mut r = crate::term::local(state, &json!({"op": "list"}), TAKE_WAIT).await;
    let it = r["terms"].as_array_mut().into_iter().flatten().find(|t| t["id"] == term);
    it.map(Value::take).unwrap_or_default()
}

/// Who a program that did not say it is for: the AI tool in its terminal.
async fn tool_in(state: &Arc<State>, term: &str) -> &'static str {
    let row = row_of(state, term).await;
    let fg = row["fg"].as_str().unwrap_or_default();
    TOOLS.into_iter().find(|t| rapp_term::pty::fg::same_prog(fg, t)).unwrap_or("agent")
}
