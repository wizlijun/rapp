//! `rapp voice start|stop|cancel` (rapp-voice spec 2026-12-29): a program on this computer (the round table) borrows the app's
//! hold-to-talk recogniser, with its microphone, its permissions, its engine (自动 / Apple / X-ASR) and its hotwords. The
//! recogniser lives in the app, not here: the app keeps one connection open with `voice_serve` and is sent `op` lines
//! (`start` / `stop` / `cancel`, each with the recording's `id`); it answers with `ev` lines (`started`, `partial`, `final`,
//! `error`, `cancelled`) of the same `id`.
//!
//! One recording at a time. `voice_start` keeps its connection and gets the recording's lines on it, and the recording ends
//! when that program goes away (it is cancelled), after `max_s` seconds (it is stopped), or on a `voice_stop` /
//! `voice_cancel` from any connection. Every step is one `voice` line in service.log by the recording's number (`trace`, as
//! rt-voice-lost's), with the words' length, never the words.

use crate::state::State;
use anyhow::Result;
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::{Log, Lvl};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

/// How long a recording may go on without a stop, when the asker says nothing (`max_s`), and the most it may say.
pub const MAX_DEFAULT_S: u64 = 60;
pub const MAX_LIMIT_S: u64 = 300;
/// How long the app has to say that the microphone is on (it may ask the engine to load first).
const START_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 15 });
/// How long a stop waits for the final words; then what was heard last is the final (the app's own wait is 1-5 s).
const FINAL_WAIT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 12 });
/// A recording stopped by its time (or by the recogniser itself) with nobody waiting: its words are kept this long for the
/// next `voice_stop`, once.
const HELD_FOR: Duration = Duration::from_secs(30);

/// The recordings: the app that records, the one recording now, and the words of the last one nobody took.
#[derive(Default)]
pub struct Hub(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    conns: u64,
    /// The app's `voice_serve` connection (its number) and what is sent down it.
    app: Option<(u64, mpsc::UnboundedSender<Value>)>,
    live: Option<Live>,
    held: Option<Held>,
}

struct Live {
    id: String,
    /// The `voice_start` connection's lines.
    to_start: mpsc::UnboundedSender<Value>,
    started: bool,
    /// What was heard last.
    text: String,
    /// Why it was asked to end: `stop` (a `voice_stop`) or `timeout` (`max_s` went by); none: not yet.
    stop: Option<&'static str>,
    /// The `voice_stop`s waiting for the end.
    stoppers: Vec<oneshot::Sender<Value>>,
}

struct Held {
    id: String,
    text: String,
    why: &'static str,
    at: Instant,
}

/// How a recording ended.
enum End {
    Final(String),
    Error(String),
    Cancelled(&'static str),
}

/// What `voice_stop` gets.
enum Stop {
    Wait(String, oneshot::Receiver<Value>),
    Held(Value),
    Idle,
}

/// A recording's number: `v` and 8 hex digits, as the round table's (rt-voice-lost).
fn new_id() -> String {
    format!("v{}", rapp_net::crypto::random_hex(4))
}

/// The `id` asked for: the recording's number as `new_id` makes them; anything else is none.
fn id_of(cmd: &Value) -> Option<&str> {
    cmd["id"].as_str().filter(|t| t.len() == 9 && t.starts_with('v') && t[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

fn note(log: &Log, id: &str, step: &str, more: Value) {
    let mut v = json!({"trace": id, "step": step});
    if let (Some(m), Value::Object(o)) = (v.as_object_mut(), more) {
        m.extend(o);
    }
    log.event(Lvl::Info, "voice", v);
}

/// What `voice_start` writes last, and every waiting `voice_stop` is answered.
fn last_line(id: &str, end: &End, why: &str, started: bool, heard: &str) -> Value {
    match end {
        End::Final(text) => ok(json!({"id": id, "final": text, "why": why})),
        End::Cancelled(_) => ok(json!({"id": id, "cancelled": true})),
        End::Error(code) => {
            let mut v = err(code);
            v["id"] = json!(id);
            if started {
                v["final"] = json!(heard);
            }
            v
        }
    }
}

impl Hub {
    /// The app's `voice_serve` connection is the one recording from now on (an older one is let go): its number, and what
    /// it is to send down.
    fn open_app(&self, log: &Log) -> (u64, mpsc::UnboundedReceiver<Value>) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.conns += 1;
        let n = g.conns;
        let (tx, rx) = mpsc::unbounded_channel();
        g.app = Some((n, tx));
        // A recording of the older one cannot go on.
        if let Some(id) = g.live.as_ref().map(|l| l.id.clone()) {
            end(&mut g, log, &id, End::Error("app_gone".into()));
        }
        (n, rx)
    }

    fn close_app(&self, log: &Log, conn: u64) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.app.as_ref().is_none_or(|(n, _)| *n != conn) {
            return;
        }
        g.app = None;
        if let Some(id) = g.live.as_ref().map(|l| l.id.clone()) {
            end(&mut g, log, &id, End::Error("app_gone".into()));
        }
    }

    /// A line from the app's connection `conn`.
    fn app_said(&self, log: &Log, conn: u64, ev: &Value) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.app.as_ref().is_none_or(|(n, _)| *n != conn) {
            return;
        }
        let Some(id) = ev["id"].as_str().filter(|id| g.live.as_ref().is_some_and(|l| l.id == *id)).map(String::from) else { return };
        let live = g.live.as_mut().expect("matched");
        match ev["ev"].as_str().unwrap_or("") {
            "started" if !live.started => {
                live.started = true;
                let engine = ev["engine"].as_str().filter(|e| e.len() <= 32).map(String::from);
                let _ = live.to_start.send(ok(json!({"id": id, "started": true, "engine": engine})));
                note(log, &id, "started", json!({"engine": engine}));
            }
            "partial" if live.started => {
                let text = ev["text"].as_str().unwrap_or("").to_string();
                if text != live.text {
                    live.text = text.clone();
                    let _ = live.to_start.send(json!({"id": id, "partial": text}));
                }
            }
            "final" => end(&mut g, log, &id, End::Final(ev["text"].as_str().unwrap_or("").into())),
            "error" => {
                let code = ev["error"].as_str().filter(|c| c.len() <= 32 && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'));
                end(&mut g, log, &id, End::Error(code.unwrap_or("failed").into()))
            }
            "cancelled" => end(&mut g, log, &id, End::Cancelled("app")),
            _ => {}
        }
    }

    /// A new recording of at most `max_s` seconds: its number and the lines for its asker; or why not (`no_app`, `busy`).
    fn begin(&self, log: &Log, max_s: u64) -> Result<(String, mpsc::UnboundedReceiver<Value>), &'static str> {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some((_, app)) = g.app.as_ref() else { return Err("no_app") };
        if g.live.is_some() {
            return Err("busy");
        }
        let id = new_id();
        if app.send(json!({"op": "start", "id": id, "max_ms": max_s * 1000})).is_err() {
            return Err("no_app");
        }
        let (tx, rx) = mpsc::unbounded_channel();
        g.live = Some(Live { id: id.clone(), to_start: tx, started: false, text: String::new(), stop: None, stoppers: Vec::new() });
        g.held = None;
        note(log, &id, "start", json!({"max_s": max_s}));
        Ok((id, rx))
    }

    /// Asks the app to end the recording `id` (any, without one) and keep its words: `why` is `stop` or `timeout`. With
    /// `wait`, the stop waits for them.
    fn stop(&self, log: &Log, id: Option<&str>, why: &'static str, wait: bool) -> Stop {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let app = g.app.as_ref().map(|(_, a)| a.clone());
        match g.live.as_mut() {
            Some(live) if id.is_none_or(|id| id == live.id) => {
                if live.stop.is_none() {
                    live.stop = Some(why);
                    if let Some(app) = app {
                        let _ = app.send(json!({"op": "stop", "id": live.id}));
                    }
                    note(log, &live.id, "stop", json!({"why": why}));
                }
                if !wait {
                    return Stop::Idle;
                }
                let (tx, rx) = oneshot::channel();
                live.stoppers.push(tx);
                Stop::Wait(live.id.clone(), rx)
            }
            _ if !wait => Stop::Idle,
            _ => match g.held.take() {
                Some(h) if h.at.elapsed() <= HELD_FOR && id.is_none_or(|id| id == h.id) => {
                    note(log, &h.id, "taken", json!({"len": h.text.chars().count()}));
                    Stop::Held(ok(json!({"id": h.id, "final": h.text, "why": h.why})))
                }
                _ => Stop::Idle,
            },
        }
    }

    /// Drops the recording `id` (any, without one): the app is told, and nothing of it is kept. Its number, or none when there
    /// was none. `by`: `cancel` (a `voice_cancel`), `gone` (its asker went away), `timeout` (the app never said it started).
    fn cancel(&self, log: &Log, id: Option<&str>, by: &'static str) -> Option<String> {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.held = g.held.take().filter(|h| id.is_some_and(|id| id != h.id));
        let live = g.live.as_ref().filter(|l| id.is_none_or(|id| id == l.id))?;
        let id = live.id.clone();
        if let Some((_, app)) = g.app.as_ref() {
            let _ = app.send(json!({"op": "cancel", "id": id}));
        }
        let e = if by == "timeout" { End::Error("timeout".into()) } else { End::Cancelled(by) };
        end(&mut g, log, &id, e);
        Some(id)
    }

    /// The recording `id` was asked to stop and no final came: what was heard last is its final.
    fn settle(&self, log: &Log, id: &str) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(text) = g.live.as_ref().filter(|l| l.id == id).map(|l| l.text.clone()) else { return };
        note(log, id, "no_final", json!({}));
        if let Some((_, app)) = g.app.as_ref() {
            let _ = app.send(json!({"op": "cancel", "id": id}));
        }
        end(&mut g, log, id, End::Final(text));
    }

    #[cfg(test)]
    fn live_id(&self) -> Option<String> {
        self.0.lock().unwrap().live.as_ref().map(|l| l.id.clone())
    }
}

/// Ends the recording `id` (the live one): its asker and every waiting stop get its last line; words nobody waited for are
/// held for the next stop.
fn end(g: &mut Inner, log: &Log, id: &str, e: End) {
    let Some(live) = g.live.take_if(|l| l.id == id) else { return };
    let why = live.stop.unwrap_or("early");
    let line = last_line(id, &e, why, live.started, &live.text);
    let _ = live.to_start.send(line.clone());
    let waited = !live.stoppers.is_empty();
    for s in live.stoppers {
        let _ = s.send(line.clone());
    }
    let (result, len) = match &e {
        End::Final(text) => ("final", Some(text.chars().count())),
        End::Error(code) => (code.as_str(), live.started.then(|| live.text.chars().count())),
        End::Cancelled(by) => (*by, None),
    };
    note(log, id, "end", json!({"result": result, "why": matches!(e, End::Final(_)).then_some(why), "len": len}));
    if let End::Final(text) = e {
        if !waited {
            g.held = Some(Held { id: id.into(), text, why, at: Instant::now() });
        }
    }
}

/// `voice_serve`: the app's connection, which records from now on. `{"ok":true}` first, then the `op` lines for it; what it
/// sends back is read till it goes.
pub async fn serve<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(state: &Arc<State>, r: R, w: &mut W) -> Result<()> {
    let (conn, mut ops) = state.voice.open_app(&state.log);
    state.log.event(Lvl::Info, "voice_app", json!({"on": true}));
    let mut lines = r.lines();
    let res = async {
        write_json(w, &ok(json!({}))).await?;
        loop {
            tokio::select! {
                op = ops.recv() => match op {
                    Some(op) => write_json(w, &op).await?,
                    // Another connection of the app's took over.
                    None => return Ok(()),
                },
                line = lines.next_line() => match line? {
                    Some(l) => state.voice.app_said(&state.log, conn, &serde_json::from_str(&l).unwrap_or_default()),
                    None => return Ok(()),
                },
            }
        }
    }
    .await;
    state.voice.close_app(&state.log, conn);
    state.log.event(Lvl::Info, "voice_app", json!({"on": false}));
    res
}

/// Whether the program at the other end of `r` has gone (it closed its side); never, while it is there.
async fn gone<R: AsyncBufRead + Unpin>(r: &mut R) {
    if r.fill_buf().await.is_ok_and(|b| !b.is_empty()) {
        std::future::pending::<()>().await;
    }
}

/// The `max_s` asked for, within 1..=[`MAX_LIMIT_S`]; [`MAX_DEFAULT_S`] without one.
fn max_of(cmd: &Value) -> u64 {
    cmd["max_s"].as_u64().unwrap_or(MAX_DEFAULT_S).clamp(1, MAX_LIMIT_S)
}

/// `voice_start` {max_s}: a recording, whose lines go to `w` until its last (see the spec for each). It ends with the
/// program at the other end of `r`.
pub async fn start<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin>(state: &Arc<State>, cmd: &Value, r: &mut R, w: &mut W) -> Result<()> {
    let max = max_of(cmd);
    let (id, mut lines) = match state.voice.begin(&state.log, max) {
        Ok(x) => x,
        Err(code) => {
            state.log.event(Lvl::Info, "voice", json!({"step": "refused", "result": code}));
            return write_json(w, &err(code)).await;
        }
    };
    // Till the microphone is on, then till `max`, then till the final.
    let mut at = tokio::time::Instant::now() + START_WAIT;
    let mut started = false;
    let mut stopping = false;
    loop {
        tokio::select! {
            line = lines.recv() => {
                let Some(line) = line else { return Ok(()) };
                let last = line["ok"] == false || line.get("final").is_some() || line.get("cancelled").is_some();
                if line["started"] == true {
                    started = true;
                    at = tokio::time::Instant::now() + Duration::from_secs(max);
                }
                if let Err(e) = write_json(w, &line).await {
                    // Nobody reads any more: nothing of it goes on.
                    state.voice.cancel(&state.log, Some(&id), "gone");
                    return Err(e);
                }
                if last {
                    return Ok(());
                }
            }
            _ = tokio::time::sleep_until(at) => {
                if !started {
                    state.voice.cancel(&state.log, Some(&id), "timeout");
                } else if !stopping {
                    stopping = true;
                    at = tokio::time::Instant::now() + FINAL_WAIT;
                    state.voice.stop(&state.log, Some(&id), "timeout", false);
                } else {
                    state.voice.settle(&state.log, &id);
                }
            }
            _ = gone(r) => {
                state.voice.cancel(&state.log, Some(&id), "gone");
                return Ok(());
            }
        }
    }
}

/// `voice_stop` {id?}: ends the recording and answers with its words; a recording that ended by its time a moment ago
/// (nobody waiting) gives its words once; else `idle`.
pub async fn stop(state: &Arc<State>, cmd: &Value) -> Value {
    match state.voice.stop(&state.log, id_of(cmd), "stop", true) {
        Stop::Held(v) => v,
        Stop::Idle => err("idle"),
        Stop::Wait(id, rx) => match tokio::time::timeout(FINAL_WAIT, rx).await {
            Ok(Ok(v)) => v,
            _ => {
                let (tx, rx) = oneshot::channel();
                // What was heard last, as the start's asker gets it.
                {
                    let mut g = state.voice.0.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(l) = g.live.as_mut().filter(|l| l.id == id) {
                        l.stoppers.push(tx);
                    }
                }
                state.voice.settle(&state.log, &id);
                rx.await.unwrap_or_else(|_| err("idle"))
            }
        },
    }
}

/// `voice_cancel` {id?}: drops the recording, whatever was heard; `cancelled` is its number, or null when there was none.
pub fn cancel(state: &Arc<State>, cmd: &Value) -> Value {
    ok(json!({"cancelled": state.voice.cancel(&state.log, id_of(cmd), "cancel")}))
}

#[cfg(test)]
mod tests;
