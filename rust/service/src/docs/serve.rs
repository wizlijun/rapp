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
    let begun = timeout(FIRST_WAIT, begin(state, peer, &term, &path)).await.unwrap_or_else(|_| Err(err(NOT_READY)));
    let mut more = None;
    let first = match &begun {
        Ok((w, now, _)) => {
            let mut v = line(now);
            (v["doc"], v["epoch"], v["can"]) = (json!(now.doc), json!(now.epoch), json!(["watch"]));
            if knows >= 2 {
                v["more"] = state.docs.more(w.path()).await;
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
        follow(state, &mut s, &term, begun, more).await;
    }
    let _ = timeout(TAKE_WAIT, s.shutdown()).await;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// `Err` is the refusal as a reply.
async fn begin(state: &Arc<State>, peer: &Peer, term: &str, path: &str) -> Result<Begun, Value> {
    if !state.components.is_on(ID) {
        return Err(crate::components::off_reply(ID));
    }
    crate::term::allowed(state).map_err(|e| err(&e))?;
    let file = open(state, term, path, true, ("out", peer.id.clone())).await?;
    if file.size > MAX_BYTES {
        return Err(err("too big"));
    }
    let running = state.docs.running();
    let mut w = state.docs.watch(file.path).map_err(err)?;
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
async fn follow(state: &Arc<State>, s: &mut Pipe, term: &str, (mut w, first, mut running): Begun, mut more: Option<Value>) {
    let mut epoch = first.epoch;
    let mut tick = state.docs.more_told();
    let over = async {
        loop {
            sleep(ALIVE_EVERY).await;
            if state.docs.sessions.ended(state, term).await {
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
            let now = state.docs.more(w.path()).await;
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
    let r = timeout(FIRST_WAIT, asked(state, peer, op)).await.unwrap_or_else(|_| err(NOT_READY));
    // Never which document, nor a word of it.
    log_request(state, peer, json!({"op": name}), &r);
    write_json(&mut s, &r).await?;
    let _ = timeout(TAKE_WAIT, s.shutdown()).await;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

async fn asked(state: &Arc<State>, peer: &Peer, op: Op) -> Value {
    if let Some(no) = state.docs.refuses(state, &op).await {
        return no;
    }
    let at = match place_of(&op) {
        Some((term, path)) => locate(state, peer, term, path).await,
        None => Ok(nowhere()),
    };
    let who = Who { name: peer.name.clone().or_else(|| peer.id.clone()), how: How::App, cli: false };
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
        | Op::DocSkip { term, path, .. } => Some((term, path)),
        _ => None,
    }
}

/// For a question about no document.
fn nowhere() -> At {
    At { real: PathBuf::new(), term: String::new(), open: false }
}

/// The document `path` of session `term`, for another device: the check `doc_watch` does. `Err` is the refusal as a reply.
async fn locate(state: &Arc<State>, peer: &Peer, term: &str, path: &str) -> Result<At, Value> {
    crate::term::allowed(state).map_err(|e| err(&e))?;
    let file = open(state, term, path, true, ("out", peer.id.clone())).await?;
    if file.size > MAX_BYTES {
        return Err(err("too big"));
    }
    Ok(At { real: file.path, term: term.into(), open: false })
}

/// The same questions from a program on this computer: `{"cmd":"doc_…","path",…}`. It could change the file itself, so no
/// session need have handed it over. `by`: who it says it is.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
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
    let name = cmd["by"].as_str().map(str::trim).filter(|b| !b.is_empty()).unwrap_or("agent");
    state.docs.ask(state, &at, op, &Who { name: Some(name.into()), how: How::Cli, cli: true }).await
}
