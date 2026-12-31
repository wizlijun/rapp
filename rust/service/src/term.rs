//! Terminal sessions as device requests (spec §6, §8, §9): `list_terms`, `watch_terms`, `open_term` and `rename_term`
//! are asked of the device's one `rapp-term serve` (`workers::TERM`).
//! `open term:…` splices B to a view on that worker (§7, §15: several may watch one, nothing is taken over). The
//! switch in `term.json` is changed only over local IPC (`term` / `set_term`).
//! While terminal sessions are off, or `term.json` cannot be used, every request is refused and no worker starts.

use crate::peer::log_request;
use crate::state::{Peer, State};
use crate::workers::{self, TERM};
use anyhow::{anyhow, Context, Result};
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_net::quic::{splice_metered, Meter};
use rapp_term::config::{TermConfig, INVALID, OFF};
use rapp_term::serve::commands::code;
use serde_json::{json, Value};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{self, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::Notify;

/// How long the worker has to give its (first) answer.
pub(crate) const ASK_WAIT: Duration = Duration::from_secs(30);
/// One restored terminal's share of a `restore` wait. Equal to the hub's `OPEN_TERM_WAIT` (rapp-hub link.rs): the
/// service must never give up before the hub does.
pub(crate) const RESTORE_WAIT_PER_KEY: Duration = Duration::from_secs(45);
/// Empty `keys` means "all restorable", a count the service does not know: waits as for this many (serve offers
/// at most 50), so the wait stays bounded.
const RESTORE_ALL_KEYS: u32 = 50;

/// How long a `restore` of `keys` waits for serve: per key, never less than for one, bounded for "all".
pub(crate) fn restore_wait(keys: &[String]) -> Duration {
    if keys.is_empty() {
        return RESTORE_WAIT_PER_KEY * RESTORE_ALL_KEYS;
    }
    RESTORE_WAIT_PER_KEY * u32::try_from(keys.len()).unwrap_or(RESTORE_ALL_KEYS).min(RESTORE_ALL_KEYS)
}

/// Held around every read-modify-write of `term.json`.
static EDIT: Mutex<()> = Mutex::new(());

/// A connection to the worker, read line by line.
type WorkerConn = Lines<BufReader<TcpStream>>;

pub fn path(state: &State) -> PathBuf {
    state.home.join("term.json")
}

/// `term.json` as it is now; `Err(INVALID)` when it cannot be used (why goes to the log, never what it holds).
pub fn config(state: &State) -> Result<TermConfig, String> {
    rapp_term::config::load(&path(state)).map_err(|e| {
        state.log.msg(Lvl::Warn, e);
        INVALID.to_string()
    })
}

/// `term.json`, when terminal sessions are on.
pub(crate) fn allowed(state: &State) -> Result<TermConfig, String> {
    allowed_quiet(state).map_err(|(text, why)| {
        if let Some(why) = why {
            state.log.msg(Lvl::Warn, why);
        }
        text.to_string()
    })
}

/// Whether terminal sessions can be used now, without a log line: the load reply polls it (a broken `term.json`
/// is logged by the terminal requests themselves).
pub(crate) fn usable(state: &State) -> bool {
    allowed_quiet(state).is_ok()
}

/// `allowed` with nothing logged: `Err((reply text, why it is invalid))`.
fn allowed_quiet(state: &State) -> Result<TermConfig, (&'static str, Option<String>)> {
    let c = rapp_term::config::load(&path(state)).map_err(|e| (INVALID, Some(e)))?;
    if !c.allow {
        return Err((OFF, None));
    }
    Ok(c)
}

/// A request from the local CLI (IPC only: `saved` carries cwd and cmd, which never go to a peer or the log).
/// Like [`answer`] but an error keeps the other fields (`restore`'s `ids` opened so far).
pub(crate) async fn local(state: &Arc<State>, req: &Value, wait: Duration) -> Value {
    if let Err(e) = allowed(state) {
        return err(&e);
    }
    whole_answer(ask_for(state, req, wait).await)
}

/// [`local`] for the app's own opens on this computer (`open`, `restore`, `clean_undo`), with an `app_request` line in the
/// log as a device's `request` has: before, a 新建 or ⌘T here that failed or took long left nothing (fb-term-stuck).
pub(crate) async fn local_logged(state: &Arc<State>, req: &Value, wait: Duration) -> Value {
    let began = Instant::now();
    let r = local(state, req, wait).await;
    let fields = local_fields(req, began.elapsed().as_millis() as u64, &r);
    if !fields.is_null() {
        let lvl = if fields["result"] == "ok" { Lvl::Info } else { Lvl::Warn };
        state.log.event(lvl, "app_request", fields);
    }
    r
}

/// The `app_request` line of [`local_logged`]: the op as a device's `request` names it, what [`log_fields`] keeps of it,
/// [`timed`], and the result. Null for any other request.
fn local_fields(req: &Value, ms: u64, reply: &Value) -> Value {
    let keys = || req["keys"].as_array().map_or(0, Vec::len);
    let what = match req["op"].as_str() {
        Some("open") => {
            let mut v = json!({"op": "open_term", "app": req["app"].as_str().unwrap_or("")});
            // `from` is a term id unless it is serve's "last": only its kind, as in [`log_fields`].
            match req["from"].as_str() {
                Some("last") => v["from"] = json!("last"),
                Some(_) => v["from"] = json!("term"),
                None => {}
            }
            v
        }
        Some("restore") => json!({"op": "restore_terms", "keys": keys()}),
        Some("clean_undo") => json!({"op": "clean_undo", "keys": keys()}),
        _ => return Value::Null,
    };
    let mut v = timed(what, ms, reply);
    v["result"] = json!(reply["error"].as_str().unwrap_or("ok"));
    v
}

/// How long serve has to answer.
#[derive(Clone, Copy)]
pub(crate) enum Within {
    /// Once it is up.
    Up(Duration),
    /// With its start, and the wait for its turn to start.
    All(Duration),
}

/// [`local`] for an asker that may leave. When `left` completes before serve has the request, it never gets it. When it does
/// later, serve sees the request closed, and what that stops is up to serve; its answer is waited for all the same. A
/// request it took and did not answer, for whatever reason, is the error `silent`; one it did not have by the end of
/// `Within::All`, which it never gets, is `busy`.
pub(crate) async fn local_watched(
    state: &Arc<State>,
    req: &Value,
    within: Within,
    left: impl Future<Output = ()>,
    silent: &str,
) -> Value {
    if let Err(e) = allowed(state) {
        return err(&e);
    }
    tokio::pin!(left);
    let began = tokio::time::Instant::now();
    let late = async {
        match within {
            Within::Up(_) => std::future::pending::<()>().await,
            Within::All(wait) => tokio::time::sleep_until(began + wait).await,
        }
    };
    // Given up halfway, serve has no whole request, and takes none that is not.
    let asking = async {
        let (port, token, counted) = start(state).await?;
        let end = match within {
            Within::Up(wait) => tokio::time::Instant::now() + wait,
            Within::All(wait) => began + wait,
        };
        let w = tokio::time::timeout_at(end, connect(port, &token, req)).await.context("the terminal worker did not answer")??;
        Ok((w, end, counted))
    };
    let asked = tokio::select! {
        biased;
        () = &mut left => Err(anyhow!("the asker left before this was asked")),
        () = late => return err(code::BUSY),
        r = asking => r,
    };
    let (mut w, end, _counted) = match asked {
        Ok(a) => a,
        Err(e) => return whole_answer(Err(e)),
    };
    let answer = async {
        tokio::select! {
            biased;
            v = next(&mut w) => return v,
            () = &mut left => {}
        }
        // Only this end: the answer still comes.
        let _ = w.get_mut().get_mut().shutdown().await;
        next(&mut w).await
    };
    match tokio::time::timeout_at(end, answer).await {
        Ok(Ok(Some(v))) => whole_answer(Ok(v)),
        _ => err(silent),
    }
}

/// A worker line as it is, with `ok`.
fn whole_answer(r: Result<Value>) -> Value {
    match r {
        Ok(mut v) if v["error"].is_string() => {
            v["ok"] = json!(false);
            v
        }
        Ok(v) => ok(v),
        Err(e) => err(&format!("{e:#}")),
    }
}

/// When a session's handed-over files change (`Grants::said_changes`); never in the JetKVM build (rapp-edge design §3.1).
#[cfg(feature = "full")]
fn said_changes(state: &State) -> tokio::sync::watch::Receiver<u64> {
    state.res.said_changes()
}

#[cfg(not(feature = "full"))]
fn said_changes(_: &State) -> tokio::sync::watch::Receiver<u64> {
    crate::state::never_changes()
}

/// The JetKVM build has no resource lists (rapp-edge design §3.1): `v` as it is.
#[cfg(not(feature = "full"))]
fn with_files(_state: &State, v: Value) -> Value {
    v
}

/// `list` or watch line `v` with `files` on each session that has handed over some (`Grants::said`), as many as there are.
/// None are told without a data root (pre-login).
#[cfg(feature = "full")]
fn with_files(state: &State, mut v: Value) -> Value {
    let Some(data) = state.own_name.data_root() else { return v };
    let Some(rows) = v["terms"].as_array_mut() else { return v };
    for t in rows {
        let n = t["id"].as_str().map_or(0, |id| state.res.said(id, data));
        if n > 0 {
            t["files"] = json!(n);
        }
    }
    v
}

/// The line for `raw`, the worker's last, when a count of files has changed since `sent`: what a watch writes again.
fn refiled(state: &State, raw: &Value, sent: &Value, line: impl Fn(Value) -> Value) -> Option<Value> {
    Some(line(with_files(state, raw.clone()))).filter(|l| l != sent)
}

/// One terminal-session request from B, logged as one `request` line.
pub async fn request<S: AsyncRead + AsyncWrite + Unpin + Send>(
    state: &Arc<State>,
    s: &mut S,
    peer: &Peer,
    op: Op,
) -> Result<()> {
    let what = log_fields(&op);
    let began = Instant::now();
    let r = match allowed(state) {
        Err(e) => err(&e),
        Ok(_) => match op {
            Op::WatchTerms => return watch(state, s, peer, what).await,
            Op::ListTerms => answer(ask(state, &json!({"op": "list"})).await.map(|v| with_files(state, v))),
            Op::OpenTerm { shell, from, app, label_from } => {
                let r = answer(ask(state, &json!({"op": "open", "shell": shell, "from": from, "app": app})).await);
                carry_label(state, label_from.as_deref(), &r);
                r
            }
            Op::RestoreTerms { keys, app } => {
                let wait = restore_wait(&keys);
                answer(ask_for(state, &json!({"op": "restore", "keys": keys, "app": app}), wait).await)
            }
            Op::ForgetTerms { keys } => answer(ask(state, &json!({"op": "forget", "keys": keys})).await),
            // A person in the app of a paired device, who always says which (term-clean spec §5, §7); a guest cannot.
            Op::CleanTerms { dry, terms, keys } => match crate::peer::still_guest(state, peer) {
                true => json!({"ok": false, "error": "only person"}),
                false => {
                    let by = peer.id.clone().or_else(|| peer.name.clone());
                    let here = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone();
                    answer(ask(state, &person_clean(here, dry, terms, keys, by)).await)
                }
            },
            Op::CleanUndo { keys, app } => match crate::peer::still_guest(state, peer) {
                true => json!({"ok": false, "error": "only person"}),
                false => {
                    let by = peer.id.clone().or_else(|| peer.name.clone());
                    let wait = restore_wait(&keys);
                    answer(ask_for(state, &json!({"op": "clean_undo", "person": true, "by_device": by, "keys": keys, "app": app}), wait).await)
                }
            },
            Op::EndTerm { term } => answer(ask(state, &json!({"op": "end", "term": term})).await),
            // Marked for anyone. Taken off at once for a person in the app of a paired device; for anyone else (a guest cannot
            // show what it is) a card there waits for a person, and the answer now is `waiting` (external-risk card spec §3.2).
            Op::RiskTerm { term, off, via } => {
                let person = off && via.as_deref() == Some("app") && !crate::peer::still_guest(state, peer);
                let mut req = json!({"op": "risk", "term": term, "off": off, "person": person});
                if off && !person {
                    req["hold"] = json!(0);
                }
                answer(ask(state, &req).await)
            }
            // Handed to the Host at once for a person in the app of a paired device; for another (not said to be the app) a card
            // there waits for a person, and the answer now is `waiting`; a guest cannot show what it is (adopt-term spec §2.3).
            Op::AdoptTerm { term, off, via } => match crate::peer::still_guest(state, peer) {
                true => json!({"ok": false, "error": "only person"}),
                false => {
                    let person = via.as_deref() == Some("app");
                    let here = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone();
                    let mut req = json!({"op": "adopt", "term": term, "off": off, "person": person, "here": here});
                    if !person {
                        (req["ask"], req["hold"]) = (json!(true), json!(0));
                    }
                    answer(ask(state, &req).await)
                }
            },
            Op::ParkTerm { term, force } => answer(ask(state, &json!({"op": "park", "term": term, "force": force})).await),
            Op::ResumeTerm { term, app } => {
                let wait = restore_wait(std::slice::from_ref(&term));
                answer(ask_for(state, &json!({"op": "resume", "term": term, "app": app}), wait).await)
            }
            Op::EndedTerms { parked, from } => {
                answer(ask(state, &json!({"op": "ended", "parked": parked, "from": from})).await)
            }
            Op::TermRecord { term, from, tail } => {
                let mut req = json!({"op": "record", "term": term, "from": from});
                if let Some(n) = tail {
                    req["tail"] = json!(n);
                }
                answer(ask(state, &req).await)
            }
            Op::ReplyTerm { term, seq, text, enter, keys } => answer(
                ask(state, &json!({"op": "reply", "term": term, "seq": seq, "text": text, "enter": enter, "keys": keys, "by": peer.id.clone().or_else(|| peer.name.clone())}))
                    .await,
            ),
            Op::SetTermApps { apps } => set_apps(state, &apps),
            Op::RenameTerm { term, name } => answer(ask(state, &json!({"op": "rename", "term": term, "name": name})).await),
            _ => err("unknown op"),
        },
    };
    log_request(state, peer, timed(what, began.elapsed().as_millis() as u64, &r), &r);
    finish(s, &r).await
}

/// `what` of a request that opens windows (`open_term`, `restore_terms`, `resume_term`, `clean_undo`), with how long it
/// took (`ms`) and, for an open, the worker's steps (`took`: numbers only). A slow open that ended well left only `ok` in
/// the log, so «等了很久» could not be found afterwards (fb-term-stuck). Any other request as it is.
fn timed(mut what: Value, ms: u64, reply: &Value) -> Value {
    if !matches!(what["op"].as_str(), Some("open_term" | "restore_terms" | "resume_term" | "clean_undo")) {
        return what;
    }
    what["ms"] = json!(ms);
    let steps: serde_json::Map<String, Value> = reply["took"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| v.is_u64())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !steps.is_empty() {
        what["took"] = Value::Object(steps);
    }
    // Opened in Terminal as macOS refused rApp control of the app asked for (an app name).
    if let Some(app) = reply["instead_of"].as_str() {
        what["instead_of"] = json!(app);
    }
    what
}

/// What serve is asked for a person's `clean_terms`, done at `by` (the device they are at): always with what they picked.
fn person_clean(here: Option<String>, dry: bool, terms: Vec<String>, keys: Vec<String>, by: Option<String>) -> Value {
    json!({"op": "clean", "here": here, "person": true, "by_device": by, "dry": dry, "terms": terms, "keys": keys})
}

/// A terminal opened in place of `from` (one that is gone) takes over its label, in one step; nothing to do when the
/// open failed or there is no `from`.
fn carry_label(state: &State, from: Option<&str>, opened: &Value) {
    let (Some(from), Some(to)) = (from, opened["id"].as_str().filter(|_| opened["ok"] == true)) else { return };
    if rapp_term::id::is_term(from) && state.labels.rename(from, to).is_ok() {
        state.notify();
    }
}

/// The `request` line's fields: never a name, a term id or anything from `term.json`.
fn log_fields(op: &Op) -> Value {
    match op {
        Op::ListTerms => json!({"op": "list_terms"}),
        Op::WatchTerms => json!({"op": "watch_terms"}),
        // `from` is a term id unless it is serve's "last": only its kind is logged.
        Op::OpenTerm { app, from, .. } => match from.as_deref() {
            None => json!({"op": "open_term", "app": app}),
            Some("last") => json!({"op": "open_term", "app": app, "from": "last"}),
            Some(_) => json!({"op": "open_term", "app": app, "from": "term"}),
        },
        // Only how many: a key names a saved terminal.
        Op::RestoreTerms { keys, .. } => json!({"op": "restore_terms", "keys": keys.len()}),
        Op::ForgetTerms { keys } => json!({"op": "forget_terms", "keys": keys.len()}),
        Op::CleanTerms { dry, terms, keys } => json!({"op": "clean_terms", "dry": dry, "terms": terms.len(), "keys": keys.len()}),
        Op::CleanUndo { keys, .. } => json!({"op": "clean_undo", "keys": keys.len()}),
        Op::EndTerm { .. } => json!({"op": "end_term"}),
        Op::RiskTerm { off, via, .. } => json!({"op": "risk_term", "off": off, "app": via.as_deref() == Some("app")}),
        Op::AdoptTerm { off, via, .. } => json!({"op": "adopt_term", "off": off, "app": via.as_deref() == Some("app")}),
        Op::ParkTerm { force, .. } => json!({"op": "park_term", "force": force}),
        Op::ResumeTerm { .. } => json!({"op": "resume_term"}),
        Op::EndedTerms { parked, .. } => json!({"op": "ended_terms", "parked": parked}),
        Op::TermRecord { .. } => json!({"op": "term_record"}),
        // Never the text or the keys: only that there were some.
        Op::ReplyTerm { seq, text, keys, .. } => {
            json!({"op": "reply_term", "seq": seq.is_some(), "text": text.is_some(), "keys": keys.len()})
        }
        Op::RenameTerm { .. } => json!({"op": "rename_term"}),
        Op::SetTermApps { apps } => json!({"op": "set_term_apps", "apps": apps.len()}),
        _ => json!({}),
    }
}

/// `v` as the last line on `s`.
pub(crate) async fn finish<S: AsyncWrite + Unpin>(s: &mut S, v: &Value) -> Result<()> {
    write_json(s, v).await?;
    s.shutdown().await?;
    Ok(())
}

/// A worker line as a reply to B: one carrying `error` is that error (with the `ids` of a restore that stopped part
/// way, so B can show the terminals that did open, and the `latest` of them), anything else is passed on with `ok` added.
fn answer(r: Result<Value>) -> Value {
    match r {
        Ok(v) => match v["error"].as_str() {
            Some(e) => {
                let mut out = err(e);
                // A `park` refused as its program works or asks says which (`state`); the GUI asks before it forces.
                for k in ["ids", "latest", "state"] {
                    if let Some(x) = v.get(k) {
                        out[k] = x.clone();
                    }
                }
                out
            }
            None => ok(v),
        },
        Err(e) => err(&format!("{e:#}")),
    }
}

/// Connects to the worker and sends the request line and the token line.
async fn connect(port: u16, token: &str, req: &Value) -> Result<WorkerConn> {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.context("terminal worker unreachable")?;
    tcp.set_nodelay(true)?;
    tcp.write_all(format!("{req}\n{token}\n").as_bytes()).await?;
    Ok(BufReader::new(tcp).lines())
}

/// The worker's next line; None when it closed.
async fn next(w: &mut WorkerConn) -> Result<Option<Value>> {
    match w.next_line().await? {
        Some(l) => Ok(Some(serde_json::from_str(&l)?)),
        None => Ok(None),
    }
}

/// Connects with `req` and waits for the worker's first line.
async fn first(port: u16, token: &str, req: &Value, wait: Duration) -> Result<(WorkerConn, Value)> {
    let asked = async {
        let mut w = connect(port, token, req).await?;
        let v = next(&mut w).await?.ok_or_else(|| anyhow!("the terminal worker closed"))?;
        Ok((w, v))
    };
    tokio::time::timeout(wait, asked).await.map_err(|_| anyhow!("the terminal worker did not answer"))?
}

/// One session counted on the worker (`workers::start_session` succeeded), ended when this is dropped: however
/// the request ends, even when its future is dropped, the worker is not kept from stopping as idle.
/// Only that worker's count goes down: one started after it (the switch turned off and on) keeps its own.
struct Counted<'a>(&'a Arc<State>, u64);

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        workers::end_counted(self.0, TERM, self.1);
    }
}

/// Port and token of the worker, with its session counted until the `Counted` is dropped.
async fn start(state: &Arc<State>) -> Result<(u16, String, Counted<'_>)> {
    let (port, token, gen) = workers::start_counted(state, TERM).await?;
    Ok((port, token, Counted(state, gen)))
}

/// A one-line request (`list`, `new`) to the worker.
pub(crate) async fn ask(state: &Arc<State>, req: &Value) -> Result<Value> {
    ask_for(state, req, ASK_WAIT).await
}

/// [`ask`] waiting up to `wait` for the answer.
pub(crate) async fn ask_for(state: &Arc<State>, req: &Value, wait: Duration) -> Result<Value> {
    let (port, token, _counted) = start(state).await?;
    first(port, &token, req, wait).await.map(|(_, v)| v)
}

/// The outbox's own watch on the worker (spec §7.3): the worker's session count stays up, and the
/// connection open, until this is dropped.
pub(crate) struct LocalWatch<'a> {
    conn: WorkerConn,
    /// The first list, until `next` gives it.
    first: Option<Value>,
    _counted: Counted<'a>,
}

/// Opens a watch on the worker (started if need be) for this device's own use. Refused, starting
/// nothing, while terminal sessions are off.
pub(crate) async fn watch_local(state: &Arc<State>) -> Result<LocalWatch<'_>> {
    allowed(state).map_err(|e| anyhow!(e))?;
    let (port, token, counted) = start(state).await?;
    let (conn, first) = first(port, &token, &json!({"op": "watch"}), ASK_WAIT).await?;
    Ok(LocalWatch { conn, first: Some(first), _counted: counted })
}

impl LocalWatch<'_> {
    /// The next session list, the first one included; None when the worker closed. A line
    /// carrying `error` (terminal sessions turned off, say) is `Err`.
    pub async fn next(&mut self) -> Result<Option<Value>> {
        let line = match self.first.take() {
            Some(v) => Some(v),
            None => next(&mut self.conn).await?,
        };
        match line {
            Some(v) if v.get("error").is_some() => Err(anyhow!("the terminal worker refused the watch")),
            line => Ok(line),
        }
    }
}

/// This machine's session lists for the local app: every list as a line with `ok`, until the app hangs up; a
/// refused or ended watch is one error line, then the end.
pub(crate) async fn follow_local<S: AsyncRead + AsyncWrite + Unpin>(state: &Arc<State>, s: &mut S) -> Result<()> {
    let mut watch = match watch_local(state).await {
        Ok(w) => w,
        Err(e) => return finish(s, &err(&format!("{e:#}"))).await,
    };
    let mut changes = said_changes(state);
    let (mut raw, mut sent) = (Value::Null, Value::Null);
    let mut buf = [0u8; 256];
    loop {
        tokio::select! {
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                let _ = s.shutdown().await;
                return Ok(());
            },
            _ = changes.changed() => if let Some(line) = refiled(state, &raw, &sent, ok).filter(|_| !raw.is_null()) {
                write_json(s, &line).await?;
                sent = line;
            },
            line = watch.next() => match line {
                Ok(Some(v)) => {
                    sent = ok(with_files(state, v.clone()));
                    raw = v;
                    write_json(s, &sent).await?
                }
                Ok(None) => return finish(s, &err("the terminal worker ended the watch")).await,
                Err(e) => return finish(s, &err(&format!("{e:#}"))).await,
            },
        }
    }
}

/// The worker's watch, passed on to B. The worker's session count stays up until the watch ends, so it is not
/// stopped as idle meanwhile.
async fn watch<S: AsyncRead + AsyncWrite + Unpin + Send>(
    state: &Arc<State>,
    s: &mut S,
    peer: &Peer,
    what: Value,
) -> Result<()> {
    let (port, token, _counted) = match start(state).await {
        Ok(w) => w,
        Err(e) => {
            let r = err(&format!("{e:#}"));
            log_request(state, peer, what, &r);
            return finish(s, &r).await;
        }
    };
    // While it follows, that phone sees for itself: no push to it (push spec §7).
    #[cfg(feature = "full")]
    let _watching = crate::push::watching(state, peer);
    follow(state, s, peer, what, port, &token).await
}

/// The first line answers the request; each one after it follows, until B or the worker closes, or the worker
/// sends an error (passed on as an error).
async fn follow<S: AsyncRead + AsyncWrite + Unpin + Send>(
    state: &State,
    s: &mut S,
    peer: &Peer,
    what: Value,
    port: u16,
    token: &str,
) -> Result<()> {
    let mut changes = said_changes(state);
    let mut raw = Value::Null;
    let (mut w, line) = match first(port, token, &json!({"op": "watch"}), ASK_WAIT).await {
        Ok((w, v)) => {
            let line = answer(Ok(with_files(state, v.clone())));
            raw = v;
            (Some(w), line)
        }
        Err(e) => (None, answer(Err(e))),
    };
    log_request(state, peer, what, &line);
    let Some(w) = w.as_mut().filter(|_| line["ok"] == true) else { return finish(s, &line).await };
    write_json(s, &line).await?;
    let mut sent = line;
    let mut buf = [0u8; 256];
    loop {
        tokio::select! {
            // What B writes is ignored; its close ends the watch.
            n = s.read(&mut buf) => if !matches!(n, Ok(1..)) {
                break;
            },
            // Only the count of files changed: the worker's last list again.
            _ = changes.changed() => {
                let Some(line) = refiled(state, &raw, &sent, |v| answer(Ok(v))) else { continue };
                if write_json(s, &line).await.is_err() {
                    break;
                }
                sent = line;
            }
            v = next(w) => {
                let Ok(Some(v)) = v else { break };
                let line = answer(Ok(with_files(state, v.clone())));
                raw = v;
                if write_json(s, &line).await.is_err() || line["ok"] != true {
                    break;
                }
                sent = line;
            }
        }
    }
    // B may be gone already.
    let _ = s.shutdown().await;
    Ok(())
}

/// `open term:…`: B is spliced to a view on the worker. The service writes the view's request line, with the
/// session's sid; the token line is B's first line, passed through. Logged as an app session is (`request`,
/// `session_start`, `session_end`), and a kick ends it; the worker reports its inputs (`ended`) on its own.
pub async fn open<S: AsyncRead + AsyncWrite + Unpin + Send>(
    state: &Arc<State>,
    s: &mut S,
    app: &str,
    peer: Peer,
) -> Result<()> {
    let what = json!({"op": "open", "app": app});
    let ready = async {
        allowed(state)?;
        // Counts as "in use" for the updater from now until the session ends.
        #[cfg(feature = "full")]
        crate::update::begin_open(state).map_err(str::to_string)?;
        let (port, token, counted) = start(state).await.map_err(|e| format!("{e:#}"))?;
        Ok::<_, String>((port, token, counted))
    };
    let (port, token, _counted) = match ready.await {
        Ok(r) => r,
        Err(e) => return refuse(state, s, &peer, what, &e).await,
    };
    let mut tcp = match TcpStream::connect(("127.0.0.1", port)).await {
        Ok(t) => t,
        Err(e) => return refuse(state, s, &peer, what, &format!("terminal worker unreachable: {e}")).await,
    };
    tcp.set_nodelay(true)?;
    // Registered before B hears `ok`, so the worker's `ended` for this view carries a known sid.
    let (sid, kick, _) = state.add_session(&peer, (app, app), false, false);
    let view = json!({"op": "view", "term": app, "sid": sid});
    if let Err(e) = tcp.write_all(format!("{view}\n").as_bytes()).await {
        state.end_session(sid);
        return refuse(state, s, &peer, what, &format!("terminal worker unreachable: {e}")).await;
    }
    let reply = ok(json!({"token": token}));
    log_request(state, &peer, what, &reply);
    let mut fields = peer.session_fields(app, false, sid);
    state.log.event(Lvl::Info, "session_start", fields.clone());
    state.sec_ledger.add(crate::sec::ledger::event_of(&peer, "session_start"));
    let (meter, began, closed) = (Meter::default(), Instant::now(), Notify::new());
    let reason = match write_json(s, &reply).await {
        Err(e) => format!("{e:#}"),
        Ok(()) => {
            crate::cm::ensure_running(state);
            let mut worker = WorkerSide { tcp: &mut tcp, closed: &closed };
            tokio::select! {
                r = splice_metered(s, &mut worker, &meter) => match r {
                    Ok(()) => "closed".to_string(),
                    Err(e) => format!("{e:#}"),
                },
                _ = kick.notified() => "kicked".to_string(),
                // The worker closing the view ends the session: B's side is not waited for.
                _ = closed.notified() => {
                    let _ = s.shutdown().await; // B may be gone already
                    "closed".to_string()
                }
            }
        }
    };
    if !state.end_session(sid) {
        return Ok(()); // the stopping service already wrote its end line
    }
    // The meter counts on B's stream: read from B = up (B→A), written to B = down.
    let (up, down) = meter.get();
    fields["secs"] = json!(began.elapsed().as_secs());
    (fields["up"], fields["down"], fields["reason"]) = (json!(up), json!(down), json!(reason));
    state.log.event(Lvl::Info, "session_end", fields);
    Ok(())
}

async fn refuse<S: AsyncWrite + Unpin>(state: &State, s: &mut S, peer: &Peer, what: Value, e: &str) -> Result<()> {
    let r = err(e);
    log_request(state, peer, what, &r);
    finish(s, &r).await
}

/// The worker's end of a view; `closed` is woken when a read finds it closed. All the view sent before that has
/// been handed on to B by then (the splice writes out what it read before it reads again).
struct WorkerSide<'a> {
    tcp: &'a mut TcpStream,
    closed: &'a Notify,
}

impl AsyncRead for WorkerSide<'_> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut task::Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        let (room, before) = (buf.remaining() > 0, buf.filled().len());
        let r = Pin::new(&mut *this.tcp).poll_read(cx, buf);
        if room && matches!(r, Poll::Ready(Ok(()))) && buf.filled().len() == before {
            this.closed.notify_one();
        }
        r
    }
}

impl AsyncWrite for WorkerSide<'_> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut task::Context<'_>, b: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut *self.get_mut().tcp).poll_write(cx, b)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut task::Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.get_mut().tcp).poll_flush(cx)
    }
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut task::Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.get_mut().tcp).poll_shutdown(cx)
    }
}

/// The worker's `ended` for a view: `term_inputs {sid, term, inputs}`, those fields only (never what was typed).
pub fn ended(state: &State, v: &Value) {
    let Some(sid) = v["sid"].as_u64() else { return };
    let fields = json!({"sid": sid, "term": v["term"].as_str(), "inputs": v["inputs"].as_u64()});
    state.log.event(Lvl::Info, "term_inputs", fields);
}

/// IPC `term`: `{"ok":true,"allow","history"}`.
pub fn settings(state: &State) -> Value {
    // The app asks at every change: that the file is broken is logged by the terminal requests themselves.
    match rapp_term::config::load(&path(state)) {
        Ok(c) => ok(json!({"allow": c.allow, "history": c.history})),
        Err(_) => err(INVALID),
    }
}

/// IPC `set_term {"allow"?, "history"?}`: what is given is written, and nothing if one of them is wrong. With `allow` turned off the
/// worker is stopped, which ends every terminal session and watch on it (app sessions are another worker's). `history` is for
/// the terminals themselves, which look at the file.
pub fn set(state: &State, cmd: &Value) -> Value {
    let given = |key: &str| match cmd.get(key) {
        None => Ok(None),
        Some(Value::Bool(on)) => Ok(Some(*on)),
        Some(_) => Err(format!("{key} must be true or false")),
    };
    let saved = {
        let _held = lock();
        config(state).and_then(|_| {
            let (allow, history) = (given("allow")?, given("history")?);
            let fields = [("allow", allow), ("history", history)];
            let fields: Vec<_> = fields.into_iter().filter_map(|(key, on)| Some((key, json!(on?)))).collect();
            if !fields.is_empty() {
                save(state, fields)?;
            }
            Ok(allow)
        })
    };
    match saved {
        Ok(allow) => {
            if allow == Some(false) {
                workers::stop(state, TERM);
            }
            #[cfg(feature = "full")]
            state.outbox.poke();
            state.notify();
            ok(json!({}))
        }
        Err(e) => err(&e),
    }
}

/// IPC `set_term_apps {"apps"}`: [`set_apps`] for this machine's own app.
pub fn set_apps_local(state: &State, cmd: &Value) -> Value {
    let apps: Option<Vec<String>> =
        cmd["apps"].as_array().and_then(|a| a.iter().map(|v| v.as_str().map(String::from)).collect());
    let Some(apps) = apps else { return err("apps must be a list of names") };
    match allowed(state) {
        Ok(_) => set_apps(state, &apps),
        Err(e) => err(&e),
    }
}

/// Keeps `apps` in `term.json` as the order of this machine's terminal apps, each once. One this platform does not
/// know refuses them all. The worker reads the file afresh, so its watches show the new order by themselves.
fn set_apps(state: &State, apps: &[String]) -> Value {
    if !apps.iter().all(|a| rapp_term::pty::launch::known(a)) {
        return err(rapp_term::serve::UNKNOWN_APP);
    }
    let mut once: Vec<&String> = Vec::new();
    for a in apps {
        if !once.contains(&a) {
            once.push(a);
        }
    }
    let saved = {
        let _held = lock();
        save(state, vec![("apps", json!(once))])
    };
    match saved {
        Ok(()) => ok(json!({})),
        Err(e) => err(&e),
    }
}

fn lock() -> MutexGuard<'static, ()> {
    EDIT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Writes `fields` into `term.json` (0600), all or none; held under `lock`.
fn save(state: &State, fields: Vec<(&str, Value)>) -> Result<(), String> {
    write_fields(&path(state), fields).map_err(|e| {
        state.log.msg(Lvl::Warn, format!("term.json: {e:#}"));
        "could not save term.json".to_string()
    })
}

/// `fields` set in the file at `path`; every other field in it stays as it is (an older version still reads its own).
/// A file that is missing or is not a JSON object is replaced by one with `fields` alone.
fn write_fields(path: &std::path::Path, fields: Vec<(&str, Value)>) -> Result<()> {
    let mut v = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let obj = match v.as_mut().and_then(Value::as_object_mut) {
        Some(o) => o,
        None => {
            v = Some(json!({}));
            v.as_mut().and_then(Value::as_object_mut).expect("an object")
        }
    };
    obj.extend(fields.into_iter().map(|(key, value)| (key.to_string(), value)));
    rapp_net::config::write_json(path, &v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_allow_keeps_the_other_fields_of_term_json() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("term.json");
        std::fs::write(&p, r#"{"allow":true,"targets":[{"host":"h"}],"tmux":"x"}"#).unwrap();
        write_fields(&p, vec![("allow", json!(false))]).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
        assert_eq!(v, json!({"allow":false,"targets":[{"host":"h"}],"tmux":"x"}));
        // Missing, or not an object: just `allow`.
        let q = d.path().join("new.json");
        write_fields(&q, vec![("allow", json!(true))]).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(&q).unwrap()).unwrap(), json!({"allow":true}));
        std::fs::write(&q, "[1]").unwrap();
        write_fields(&q, vec![("allow", json!(false))]).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(&q).unwrap()).unwrap(), json!({"allow":false}));
    }

    #[tokio::test]
    async fn the_history_switch_changes_nothing_else() {
        let d = crate::term_cmd::tests::dev(|_| Some(json!({"terms": []}))).await;
        let (state, p) = (&d.svc.state, path(&d.svc.state));
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&p).unwrap()).unwrap();
        // A stopped worker is not asked: another one would be started, and there is none.
        let answers = || async { ask_for(state, &json!({"op": "list"}), ASK_WAIT).await.is_ok() };
        assert_eq!(settings(state), json!({"ok": true, "allow": true, "history": true}));
        // Only what was sent is written.
        assert_eq!(set(state, &json!({"history": false})), json!({"ok": true}));
        assert_eq!(read(), json!({"history": false}));
        assert_eq!(settings(state), json!({"ok": true, "allow": true, "history": false}));
        assert!(answers().await);
        assert_eq!(set(state, &json!({})), json!({"ok": true}));
        assert_eq!(read(), json!({"history": false}));
        // One that is wrong: neither is taken.
        for bad in [json!("no"), json!(0), json!(null)] {
            let r = set(state, &json!({"allow": false, "history": bad}));
            assert_eq!(r, json!({"ok": false, "error": "history must be true or false"}));
        }
        assert_eq!(set(state, &json!({"allow": 1, "history": true})), json!({"ok": false, "error": "allow must be true or false"}));
        assert_eq!(read(), json!({"history": false}));
        assert!(answers().await);
        assert_eq!(set(state, &json!({"allow": false, "history": true})), json!({"ok": true}));
        assert_eq!(read(), json!({"allow": false, "history": true}));
        assert!(!answers().await);
        assert_eq!(set(state, &json!({"history": false})), json!({"ok": true}));
        assert_eq!(read(), json!({"allow": false, "history": false}));
    }

    #[tokio::test]
    async fn settings_that_cannot_be_saved_change_nothing() {
        let d = crate::term_cmd::tests::dev(|_| Some(json!({"terms": []}))).await;
        let state = &d.svc.state;
        // In the way of the file that is renamed into place.
        std::fs::create_dir(path(state).with_extension("tmp")).unwrap();
        let r = set(state, &json!({"allow": false, "history": false}));
        assert_eq!(r, json!({"ok": false, "error": "could not save term.json"}));
        assert_eq!(settings(state), json!({"ok": true, "allow": true, "history": true}));
        assert!(ask_for(state, &json!({"op": "list"}), ASK_WAIT).await.is_ok());
    }

    #[test]
    fn restore_wait_scales_with_keys_and_is_bounded() {
        let k = |n: usize| vec!["k".to_string(); n];
        assert_eq!(restore_wait(&k(1)), RESTORE_WAIT_PER_KEY);
        assert_eq!(restore_wait(&k(3)), RESTORE_WAIT_PER_KEY * 3);
        assert!(restore_wait(&k(3)) > ASK_WAIT);
        let all = restore_wait(&[]);
        assert_eq!(all, RESTORE_WAIT_PER_KEY * RESTORE_ALL_KEYS);
        assert_eq!(restore_wait(&k(500)), all);
    }

    #[test]
    fn open_term_logs_only_the_app() {
        let op = Op::OpenTerm { shell: Some("zsh".into()), from: None, app: "iTerm".into(), label_from: None };
        assert_eq!(log_fields(&op), json!({"op":"open_term","app":"iTerm"}));
    }

    #[test]
    fn open_term_logs_from_kind() {
        let op = Op::OpenTerm { shell: None, from: Some("last".into()), app: "iTerm".into(), label_from: None };
        assert_eq!(log_fields(&op), json!({"op":"open_term","app":"iTerm","from":"last"}));
        let op = Op::OpenTerm { shell: None, from: Some("term:pty:secret".into()), app: "iTerm".into(), label_from: None };
        let f = log_fields(&op);
        assert_eq!(f, json!({"op":"open_term","app":"iTerm","from":"term"}));
        assert!(!f.to_string().contains("secret"));
    }

    #[test]
    fn an_open_logs_how_long_it_took_in_numbers_only() {
        let open = json!({"op": "open_term", "app": "Terminal"});
        let reply = json!({"ok": true, "id": "term:pty:secret", "took": {"look": 3, "launch": 9200, "run": 400, "all": 9603, "x": "secret"}});
        let f = timed(open, 9610, &reply);
        assert_eq!(f, json!({"op": "open_term", "app": "Terminal", "ms": 9610, "took": {"look": 3, "launch": 9200, "run": 400, "all": 9603}}));
        assert!(!f.to_string().contains("secret"));
        // A failed one: how long, no steps.
        let f = timed(json!({"op": "open_term", "app": "Ghostty"}), 10_020, &json!({"ok": false, "error": "e"}));
        assert_eq!(f, json!({"op": "open_term", "app": "Ghostty", "ms": 10_020}));
        for op in ["restore_terms", "resume_term", "clean_undo"] {
            assert_eq!(timed(json!({"op": op}), 7, &json!({"ok": true}))["ms"], 7, "{op}");
        }
        // Opened in Terminal instead of Ghostty, which macOS refused.
        let f = timed(json!({"op": "open_term", "app": "Ghostty"}), 900, &json!({"ok": true, "instead_of": "Ghostty"}));
        assert_eq!(f, json!({"op": "open_term", "app": "Ghostty", "ms": 900, "instead_of": "Ghostty"}));
        // Not an open: as it was.
        assert_eq!(timed(json!({"op": "list_terms"}), 7, &json!({"ok": true})), json!({"op": "list_terms"}));
    }

    #[test]
    fn the_apps_own_opens_are_logged_as_a_devices_are() {
        let took = json!({"look": 1, "launch": 30, "run": 9000, "all": 9031});
        let v = local_fields(&json!({"op": "open", "app": "Terminal", "from": "term:pty:secret"}), 9040, &json!({"ok": true, "id": "term:pty:n", "took": took}));
        assert_eq!(v, json!({"op": "open_term", "app": "Terminal", "from": "term", "ms": 9040, "took": took, "result": "ok"}));
        assert!(!v.to_string().contains("secret"));
        let e = "a system dialog is up on that Mac (UserNotificationCenter)";
        let v = local_fields(&json!({"op": "open", "app": "Ghostty", "shell": "/bin/zsh"}), 2100, &json!({"ok": false, "error": e}));
        assert_eq!(v, json!({"op": "open_term", "app": "Ghostty", "ms": 2100, "result": e}));
        let v = local_fields(&json!({"op": "restore", "keys": ["k-secret", "j"]}), 5, &json!({"ok": true, "ids": ["term:pty:a"]}));
        assert_eq!(v, json!({"op": "restore_terms", "keys": 2, "ms": 5, "result": "ok"}));
        let v = local_fields(&json!({"op": "clean_undo", "keys": ["k-secret"], "person": true}), 5, &json!({"ok": true}));
        assert_eq!(v, json!({"op": "clean_undo", "keys": 1, "ms": 5, "result": "ok"}));
        assert!(local_fields(&json!({"op": "front", "term": "term:pty:a"}), 5, &json!({"ok": true})).is_null());
    }

    #[test]
    fn a_partial_restore_keeps_the_ids_that_opened() {
        let v = answer(Ok(json!({"error": "no shell", "ids": ["term:pty:a"]})));
        assert_eq!(v, json!({"ok": false, "error": "no shell", "ids": ["term:pty:a"]}));
        assert_eq!(answer(Ok(json!({"error": "x"}))), json!({"ok": false, "error": "x"}));
    }

    /// A park refused as its program works or asks keeps that state; one refused for another reason has none.
    #[test]
    fn a_busy_park_keeps_its_state() {
        let v = answer(Ok(json!({"error": "busy", "state": "working", "term": "term:pty:k"})));
        assert_eq!(v, json!({"ok": false, "error": "busy", "state": "working"}));
        assert_eq!(answer(Ok(json!({"error": "busy", "term": "term:pty:k"}))), json!({"ok": false, "error": "busy"}));
    }

    #[test]
    fn a_partial_restore_keeps_the_latest_reminder() {
        let v = answer(Ok(json!({"error": "no shell", "ids": ["term:pty:a", "term:pty:b"], "latest": ["term:pty:b"]})));
        assert_eq!(v, json!({"ok": false, "error": "no shell", "ids": ["term:pty:a", "term:pty:b"], "latest": ["term:pty:b"]}));
    }

    #[test]
    fn restore_terms_forwarded_and_logged_without_keys_values() {
        let op = Op::RestoreTerms { keys: vec!["key-secret".into()], app: Some("Terminal".into()) };
        let f = log_fields(&op);
        assert_eq!(f, json!({"op":"restore_terms","keys":1}));
        assert!(!f.to_string().contains("secret"));
        let op = Op::ForgetTerms { keys: vec!["a-secret".into(), "b".into()] };
        let f = log_fields(&op);
        assert_eq!(f, json!({"op":"forget_terms","keys":2}));
        assert!(!f.to_string().contains("secret"));
    }

    #[test]
    fn a_person_cleans_with_picks() {
        let req = person_clean(Some("123456789".into()), false, vec![], vec![], Some("234567891".into()));
        assert_eq!(req, json!({"op": "clean", "here": "123456789", "person": true, "by_device": "234567891", "dry": false, "terms": [], "keys": []}));
        let req = person_clean(None, true, vec!["term:pty:a".into()], vec!["b".into()], None);
        assert_eq!((req["dry"].clone(), req["terms"].clone(), req["keys"].clone()), (json!(true), json!(["term:pty:a"]), json!(["b"])));
        let f = log_fields(&Op::CleanTerms { dry: false, terms: vec!["term:pty:secret".into()], keys: vec!["k-secret".into()] });
        assert_eq!(f, json!({"op": "clean_terms", "dry": false, "terms": 1, "keys": 1}));
        assert_eq!(log_fields(&Op::CleanUndo { keys: vec!["k-secret".into()], app: None }), json!({"op": "clean_undo", "keys": 1}));
    }

    #[test]
    fn end_term_log_has_no_term() {
        let op = Op::EndTerm { term: "term:pty:secret".into() };
        let f = log_fields(&op);
        assert_eq!(f, json!({"op":"end_term"}));
        assert!(!f.to_string().contains("secret"));
        for (op, want) in [
            (Op::ParkTerm { term: "term:pty:k-secret".into(), force: true }, json!({"op":"park_term","force":true})),
            (Op::ResumeTerm { term: "k-secret".into(), app: Some("Terminal".into()) }, json!({"op":"resume_term"})),
            (Op::EndedTerms { parked: true, from: 3 }, json!({"op":"ended_terms","parked":true})),
            (Op::TermRecord { term: "k-secret".into(), from: 5, tail: None }, json!({"op":"term_record"})),
        ] {
            let f = log_fields(&op);
            assert_eq!(f, want, "{op:?}");
            assert!(f.get("term").is_none() && !f.to_string().contains("k-secret"), "{f}");
        }
    }

    #[test]
    fn reply_log_fields_count_only() {
        let op = Op::ReplyTerm {
            term: "term:pty:secret".into(),
            seq: Some(7),
            text: Some("secret-text".into()),
            enter: true,
            keys: vec!["secret-key".into(), "Enter".into()],
        };
        let f = log_fields(&op);
        assert_eq!(f, json!({"op":"reply_term","seq":true,"text":true,"keys":2}));
        assert!(!f.to_string().contains("secret"));
        let op = Op::ReplyTerm { term: "t".into(), seq: None, text: None, enter: false, keys: vec![] };
        assert_eq!(log_fields(&op), json!({"op":"reply_term","seq":false,"text":false,"keys":0}));
    }

    #[test]
    fn rename_term_logs_neither_the_term_nor_the_name() {
        let op = Op::RenameTerm { term: "term:pty:secret".into(), name: "secret-name".into() };
        assert_eq!(log_fields(&op), json!({"op":"rename_term"}));
    }
}
