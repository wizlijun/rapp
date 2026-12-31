//! Onboarding a Host (onboard spec 2026-12-31 §5, §7, §8.4): the owner starts it in the round table, rApp writes the task
//! sheet into the center service and tells that Host; a Host that is away is told by its own device's component once it
//! is back ([`claim`], [`delivered`], [`unclaim`]), which also says so itself when an hour went by with no word from it.
//!
//! - `host-onboard`: `{"v": 1, "tasks": {"<device>": rec}}`, rec `{"state": "queued|sent", "want", "note", "task"` (the
//!   sheet, Markdown), `"at", "by"` (the device that started it), `"name", "pending"` (the lines not delivered yet, as they
//!   are to go: `{"line", "claimed_at_ms"?}`, a plain string read as one not claimed), `"sent_at", "sent_at_ms", "reminded",
//!   "again": {"face"|"voice": at}, "words": [{"which", "words", "at"}]}`. Starting again replaces the record.
//! - A line is claimed before it is sent and taken off after: whoever sends it (`start`, `again`, the Host's device) writes
//!   first. A claim older than [`CLAIM_STALE_MS`] may have gone: it is dropped, never sent again. `waiting_owner` and `done` are never kept: they are read from the card and the
//!   voice (`rapp_patrol::onboard::state_of`).
//! - Starting and asking for three more are the owner's (`ipc::OWNER_ONLY`). With no center service reached nothing is
//!   written and nothing sent (T13).
//! - What the onboarding page shows of the Host (`show`, R4.1) is what rApp keeps, each piece asked for at most
//!   [`PEER_WAIT`], all at once: a piece not there has no key. rApp keeps no introduction and no list of MCP servers (V1).

use super::face::{fail, read_cards, writer, Place, DOC as FACE_DOC};
use crate::center_doc::{get_with, open, try_edit_with};
use crate::outbox::Dial;
use crate::state::State;
use rapp_net::log::Lvl;
use rapp_patrol::face::{self, voice};
use rapp_patrol::onboard as ob;
use serde_json::{json, Map, Value};
use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub const DOC: &str = "host-onboard";
/// The most each piece of what another device keeps of its Host is waited for (`show` is asked every few seconds).
pub(crate) const PEER_WAIT: Duration = Duration::from_secs(4);
/// How long `chat ls` uses the records it read last.
const TASKS_EVERY: u64 = 30;
/// How long a line claimed for sending is left to whoever claimed it; older, it is taken for sent.
pub(crate) const CLAIM_STALE_MS: u64 = 10 * 60 * 1000;
/// The center service's latest events, as `chat::asks` reads them.
const PAGE: &str = "/v1/queue?limit=200";
const PAGE_MAX: usize = 8 << 20;

/// What came of a line to a Host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Delivered {
    Sent,
    /// It may have gone: never sent again.
    Maybe,
    Not,
}

impl Delivered {
    fn went(self) -> bool {
        self != Delivered::Not
    }
}

/// What onboarding asks of the rest of the service; the tests give their own.
pub(crate) trait Ways: Sync {
    /// `text` to the Host on `device` now, as the owner's from the round-table window here.
    fn send(&self, device: &str, text: &str) -> impl Future<Output = Delivered> + Send;
    /// `text` as [`Ways::send`] has it reach the Host, for its device to send later.
    fn line(&self, text: &str) -> String;
    /// `host_profile` of the Host on `device`; none when there is no answer.
    fn profile(&self, device: &str) -> impl Future<Output = Option<Value>> + Send;
    /// `host_get` of the Host on `device`.
    fn settings(&self, device: &str) -> impl Future<Output = Option<Value>> + Send;
    /// The center service's latest events, newest first.
    fn events(&self) -> impl Future<Output = Option<Arc<Vec<Value>>>> + Send;
    /// What `device` is called here.
    fn device_name(&self, device: &str) -> Option<String>;
}

fn usage(m: &str) -> Value {
    json!({"ok": false, "error": "usage", "message": m})
}

/// The time `ms` here, as the records keep it.
fn at_text(ms: u64) -> String {
    let t = i64::try_from(ms).ok().and_then(chrono::DateTime::from_timestamp_millis).unwrap_or_default();
    t.with_timezone(&chrono::Local).format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn rec_of(doc: &Value, device: &str) -> Option<Value> {
    doc["tasks"].get(device).filter(|r| r.is_object()).cloned()
}

fn put_rec(doc: &Value, device: &str, rec: Value) -> Value {
    let mut tasks = doc["tasks"].as_object().cloned().unwrap_or_default();
    tasks.insert(device.into(), rec);
    json!({"v": 1, "tasks": tasks})
}

fn text_of(v: &Value) -> Option<Value> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| json!(s))
}

/// What rApp keeps of the Host on `device` (spec R4.1, V1): `since` and `call` from its profile, `soul` (the levels set)
/// and `harness` from its settings, `duties`, `scope` and `services` from the directory, `bearing` from its card. A piece
/// not there has no key.
fn params_of(device: &str, profile: Option<&Value>, settings: Option<&Value>, who: Option<&Value>, card: Option<&Value>) -> Value {
    let mut p = Map::new();
    if let Some(pr) = profile.filter(|v| v["ok"] == true) {
        for k in ["since", "call"] {
            if let Some(t) = text_of(&pr[k]) {
                p.insert(k.into(), t);
            }
        }
    }
    if let Some(s) = settings.filter(|v| v["ok"] == true) {
        let soul: Map<String, Value> = s["soul"]["levels"].as_object().map(|l| l.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
        if !soul.is_empty() {
            p.insert("soul".into(), Value::Object(soul));
        }
        if let Some(h) = text_of(&s["program"]) {
            p.insert("harness".into(), h);
        }
    }
    if let Some(entries) = who.and_then(|w| w["entries"].as_object()) {
        let host = entries.get(&rapp_who::host_id(device)).map_or(&Value::Null, |e| &e["rec"]);
        let duties: Vec<Value> = host["duties"].as_array().map(|a| a.iter().filter_map(|d| Some(json!({"id": d["id"].as_str()?, "does": d["text"]}))).collect()).unwrap_or_default();
        if !duties.is_empty() {
            p.insert("duties".into(), json!(duties));
        }
        if let Some(s) = text_of(&host["scope"]) {
            p.insert("scope".into(), s);
        }
        let mine = format!("svc:{device}:");
        let mut services: Vec<(&String, Value)> = entries
            .iter()
            .filter(|(id, e)| id.starts_with(&mine) && e["rec"].is_object())
            .map(|(id, e)| (id, json!({"name": e["rec"]["name"], "title": e["rec"]["title"], "does": e["rec"]["does"]})))
            .collect();
        services.sort_by(|a, b| a.0.cmp(b.0));
        if !services.is_empty() {
            p.insert("services".into(), json!(services.into_iter().map(|s| s.1).collect::<Vec<_>>()));
        }
    }
    if let Some(b) = card.and_then(|c| text_of(&c["bearing"])) {
        p.insert("bearing".into(), b);
    }
    Value::Object(p)
}

/// The Host's name: its card's, else the directory's, else its device's, else the device's number.
fn name_of<W: Ways>(w: &W, device: &str, card: Option<&Value>, who: Option<&Value>) -> String {
    let card = card.map(face::name_of).filter(|n| !n.trim().is_empty());
    let dir = || who.and_then(|w| w["entries"][rapp_who::host_id(device)]["rec"]["name"].as_str()).map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    card.or_else(dir).or_else(|| w.device_name(device).filter(|n| !n.trim().is_empty())).unwrap_or_else(|| device.to_string())
}

/// `f`, or none after [`PEER_WAIT`].
async fn within<T>(f: impl Future<Output = Option<T>>) -> Option<T> {
    tokio::time::timeout(PEER_WAIT, f).await.ok().flatten()
}

/// The Host's profile, its settings and the directory, asked for at once, each for at most [`PEER_WAIT`].
async fn gathered<W: Ways>(w: &W, device: &str, who: impl Future<Output = Option<Value>>) -> (Option<Value>, Option<Value>, Option<Value>) {
    tokio::join!(within(w.profile(device)), within(w.settings(device)), within(who))
}

/// The newest `emit` of the Host on `device` with its onboarding's key among `events` (newest first).
fn newest_word<'a>(events: &'a [Value], device: &str) -> Option<&'a Value> {
    let key = ob::key(device);
    events.iter().find(|e| e["t"] == "emit" && e["id"].as_str() == Some(device) && e["key"].as_str() == Some(key.as_str()))
}

/// `chat ls`'s records, as last read or written.
fn held() -> &'static Mutex<Option<(u64, Value)>> {
    static HELD: OnceLock<Mutex<Option<(u64, Value)>>> = OnceLock::new();
    HELD.get_or_init(Default::default)
}

fn hold(doc: &Value) {
    *held().lock().unwrap_or_else(|e| e.into_inner()) = Some((crate::state::unix_now(), doc.clone()));
}

/// The owner starts the onboarding of the Host on `device` (spec R5.1): `note`, their words (at most `NOTE_MAX`), and
/// `only` one half. The cards and the records are read first: no center service, nothing more. Then the sheet and the
/// record with its line claimed, then the line to the Host (not delivered: let go for its device to send, `queued`).
pub(crate) async fn start<D: Dial, W: Ways>(d: Option<&D>, w: &W, at: &Place, cmd: &Value, now_ms: u64) -> Value {
    let device = cmd["device"].as_str().unwrap_or(&at.me).to_string();
    let note = cmd["note"].as_str().map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.chars().count() > ob::NOTE_MAX) {
        return usage(&format!("补充的话最多 {} 字", ob::NOTE_MAX));
    }
    let only = match &cmd["only"] {
        Value::Null => None,
        v => match v.as_str() {
            Some(o @ ("face" | "voice")) => Some(o),
            _ => return usage("--only 只能是 face 或 voice"),
        },
    };
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let faces = match get_with(&mut c, FACE_DOC).await {
        Ok((_, doc)) => doc,
        Err(e) => return fail(e),
    };
    if let Err(e) = get_with(&mut c, DOC).await {
        return fail(e);
    }
    let card = face::card_of(&faces, &device);
    let want = ob::want_of(card.as_ref(), only);
    let (profile, settings, who) = gathered(w, &device, async { crate::who::get_all(&mut c).await.ok() }).await;
    let params = params_of(&device, profile.as_ref(), settings.as_ref(), who.as_ref(), card.as_ref());
    let name = name_of(w, &device, card.as_ref(), who.as_ref());
    let now = at_text(now_ms);
    let task = ob::task_md(&name, &device, &now, &params, note, &want);
    let line = w.line(ob::START_LINE);
    let rec = json!({"state": "queued", "want": want, "note": note, "task": task, "at": now, "by": at.me, "name": name,
        "pending": [{"line": line, "claimed_at_ms": now_ms}], "reminded": false, "again": {}, "words": []});
    match try_edit_with(&mut c, DOC, now_ms, &|doc| Ok::<_, ()>(put_rec(&doc, &device, rec.clone()))).await {
        Err(e) => return fail(e),
        Ok(Err(())) => return fail("state"),
        Ok(Ok(doc)) => hold(&doc),
    }
    let went = w.send(&device, ob::START_LINE).await.went();
    let state = settle_after(&mut c, &device, &line, now_ms, went).await;
    json!({"ok": true, "device": device, "name": name, "task": {"state": state, "at": now, "note": note, "want": want}})
}

/// After `start` or `again` sent `line` it had claimed: taken off and the sheet sent from now when it `went`, else let
/// go for the Host's device. The state then; a write that fails leaves the claim to age (never sent twice).
async fn settle_after(c: &mut crate::outbox::send::Conn, device: &str, line: &str, now_ms: u64, went: bool) -> &'static str {
    let now = at_text(now_ms);
    let r = try_edit_with(c, DOC, now_ms, &|doc| {
        let mut rec = rec_of(&doc, device).ok_or(())?;
        let mut left = pending_of(&rec);
        let Some(i) = left.iter().position(|e| e["line"] == line && e["claimed_at_ms"] == now_ms) else { return Err(()) };
        if went {
            left.remove(i);
            (rec["state"], rec["sent_at"], rec["sent_at_ms"], rec["reminded"]) = (json!("sent"), json!(now), json!(now_ms), json!(false));
        } else {
            left[i] = json!({"line": line});
            rec["state"] = json!("queued");
        }
        rec["pending"] = json!(left);
        Ok(put_rec(&doc, device, rec))
    })
    .await;
    if let Ok(Ok(doc)) = &r {
        hold(doc);
    }
    if went {
        "sent"
    } else {
        "queued"
    }
}

/// The lines waiting in `rec`, each `{"line", "claimed_at_ms"?}`.
fn pending_of(rec: &Value) -> Vec<Value> {
    let a = rec["pending"].as_array().cloned().unwrap_or_default();
    a.into_iter()
        .filter_map(|e| match e {
            Value::String(s) => Some(json!({"line": s})),
            Value::Object(_) if e["line"].is_string() => Some(e),
            _ => None,
        })
        .collect()
}

/// `rec` as a tick of the Host's device at `now_ms` leaves it, and the line it is to send: claims older than
/// [`CLAIM_STALE_MS`] dropped (they may have gone: sent from the claim, spec R5.2), then the first line claimed unless it is
/// claimed already (being sent). None when there is nothing to write.
fn claim_in(mut rec: Value, now_ms: u64) -> Option<(Value, Option<String>)> {
    let had = pending_of(&rec);
    let stale = |e: &Value| e["claimed_at_ms"].as_u64().is_some_and(|t| now_ms.saturating_sub(t) >= CLAIM_STALE_MS);
    let gone = had.iter().filter_map(|e| e["claimed_at_ms"].as_u64().filter(|_| stale(e))).min();
    let mut left: Vec<Value> = had.iter().filter(|e| !stale(e)).cloned().collect();
    let line = match left.first_mut() {
        Some(e) if e["claimed_at_ms"].is_null() => {
            e["claimed_at_ms"] = json!(now_ms);
            e["line"].as_str().map(String::from)
        }
        _ => None,
    };
    if gone.is_none() && line.is_none() {
        return None;
    }
    if let Some(t) = gone.filter(|_| rec["state"] != "sent") {
        (rec["state"], rec["sent_at"], rec["sent_at_ms"]) = (json!("sent"), json!(at_text(t)), json!(t));
    }
    rec["pending"] = json!(left);
    Some((rec, line))
}

/// The owner wants three more of `which` (`face` or `voice`) for the Host on `device`, with their `words` (spec R5.4):
/// kept with the record, and the line to the Host now. While lines wait for its device to send, it waits behind them.
pub(crate) async fn again<D: Dial, W: Ways>(d: Option<&D>, w: &W, at: &Place, cmd: &Value, now_ms: u64) -> Value {
    let device = cmd["device"].as_str().unwrap_or(&at.me).to_string();
    let Some(which) = cmd["which"].as_str().filter(|w| ["face", "voice"].contains(w)) else { return usage("要说再来哪一项：face 或 voice") };
    let words = cmd["words"].as_str().map(str::trim).unwrap_or("");
    if words.chars().count() > ob::NOTE_MAX {
        return usage(&format!("东家的话最多 {} 字", ob::NOTE_MAX));
    }
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let rec = match get_with(&mut c, DOC).await {
        Ok((_, doc)) => rec_of(&doc, &device),
        Err(e) => return fail(e),
    };
    let Some(rec) = rec else { return fail("no_task") };
    if !rec["want"].as_array().is_some_and(|a| a.iter().any(|x| x == which)) {
        return fail("not_wanted");
    }
    if which == "face" {
        let faces = match get_with(&mut c, FACE_DOC).await {
            Ok((_, doc)) => doc,
            Err(e) => return fail(e),
        };
        if face::card_of(&faces, &device).is_some_and(|c| matches!(c["status"].as_str(), Some("picked" | "sheets" | "sealed"))) {
            return fail("face_picked");
        }
    }
    let line = ob::again_line(which, words);
    let now = at_text(now_ms);
    let tagged = w.line(&line);
    // Claimed when no line waits before it: then it is sent now; else it waits behind them.
    let first = std::sync::atomic::AtomicBool::new(false);
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc| {
        let mut rec = rec_of(&doc, &device).ok_or("no_task")?;
        let mut said = rec["words"].as_array().cloned().unwrap_or_default();
        said.push(json!({"which": which, "words": words, "at": now}));
        rec["words"] = json!(said);
        rec["again"][which] = json!(now);
        let mut pending = pending_of(&rec);
        let alone = pending.is_empty();
        first.store(alone, std::sync::atomic::Ordering::Relaxed);
        if alone {
            pending.push(json!({"line": tagged, "claimed_at_ms": now_ms}));
        } else {
            pending.push(json!({"line": tagged}));
            rec["state"] = json!("queued");
        }
        rec["pending"] = json!(pending);
        Ok(put_rec(&doc, &device, rec))
    })
    .await;
    let rec = match r {
        Err(e) | Ok(Err(e)) => return fail(e),
        Ok(Ok(doc)) => {
            hold(&doc);
            rec_of(&doc, &device).unwrap_or_default()
        }
    };
    let state = if first.load(std::sync::atomic::Ordering::Relaxed) {
        let went = w.send(&device, &line).await.went();
        settle_after(&mut c, &device, &tagged, now_ms, went).await
    } else {
        "queued"
    };
    json!({"ok": true, "device": device, "name": rec["name"], "task": {"state": state, "at": rec["at"], "note": rec["note"], "want": rec["want"]}})
}

/// The records as the center service has them; null when it is not reached.
async fn read_tasks<D: Dial>(d: Option<&D>) -> Value {
    let Some(d) = d else { return Value::Null };
    match open(d).await {
        Ok(mut c) => get_with(&mut c, DOC).await.map(|x| x.1).unwrap_or(Value::Null),
        Err(_) => Value::Null,
    }
}

/// The directory as the center service has it.
async fn read_who<D: Dial>(d: Option<&D>) -> Option<Value> {
    let mut c = open(d?).await.ok()?;
    crate::who::get_all(&mut c).await.ok()
}

/// What the onboarding page shows of the Host on `device` (spec R4.1): what rApp keeps of it, its card's face and its
/// voice, and how far its onboarding is with its last word. Everything asked for at once; what another device keeps, at
/// most [`PEER_WAIT`] each.
pub(crate) async fn show<D: Dial, W: Ways>(d: Option<&D>, w: &W, at: &Place, device: &str) -> Value {
    let ((faces, _), tasks, (profile, settings, who), events) =
        tokio::join!(read_cards(d, at), read_tasks(d), gathered(w, device, read_who(d)), within(w.events()));
    let card = face::card_of(&faces, device);
    let v = voice::voice_of(&faces, device);
    let rec = rec_of(&tasks, device);
    let ns = |a: &Value| a.as_array().map(|a| a.iter().map(|c| c["n"].clone()).collect::<Vec<_>>()).unwrap_or_default();
    let face_part = json!({
        "status": card.as_ref().and_then(|c| c["status"].as_str()).unwrap_or("none"),
        "candidates": card.as_ref().map(|c| ns(&c["candidates"])).unwrap_or_default(),
        "picked": card.as_ref().map_or(Value::Null, |c| c["picked"]["n"].clone()),
    });
    let cands: Vec<Value> = v.as_ref().and_then(|v| v["candidates"].as_array()).map(|a| {
        a.iter().map(|c| json!({"n": c["n"], "seconds": c["seconds"], "too_close": c["too_close"], "by": c["by"], "closest": c["closest"]})).collect()
    }).unwrap_or_default();
    let voice_part = json!({"status": voice::status(v.as_ref()), "candidates": cands, "picked": v.as_ref().map_or(Value::Null, |v| v["picked"]["n"].clone())});
    let mut task = json!({"state": ob::state_of(rec.as_ref(), card.as_ref(), v.as_ref())});
    if let Some(r) = &rec {
        (task["at"], task["note"]) = (r["at"].clone(), r["note"].clone());
        if let Some(t) = events.as_deref().and_then(|e| newest_word(e, device)).and_then(|e| e["text"].as_str()) {
            task["last_word"] = json!(t);
        }
    }
    json!({
        "ok": true, "device": device, "name": name_of(w, device, card.as_ref(), who.as_ref()),
        "params": params_of(device, profile.as_ref(), settings.as_ref(), who.as_ref(), card.as_ref()),
        "face": face_part, "voice": voice_part, "task": task,
    })
}

/// The sheet sent to this device's Host (`rapp host onboard task`).
pub(crate) async fn task<D: Dial>(d: Option<&D>, at: &Place) -> Value {
    let mut c = match writer(d).await {
        Ok(c) => c,
        Err(e) => return e,
    };
    let (faces, tasks) = match (get_with(&mut c, FACE_DOC).await, get_with(&mut c, DOC).await) {
        (Ok((_, f)), Ok((_, t))) => (f, t),
        (Err(e), _) | (_, Err(e)) => return fail(e),
    };
    let Some(rec) = rec_of(&tasks, &at.me) else { return fail("no_task") };
    let (card, v) = (face::card_of(&faces, &at.me), voice::voice_of(&faces, &at.me));
    json!({"ok": true, "task": rec["task"], "state": ob::state_of(Some(&rec), card.as_ref(), v.as_ref()), "at": rec["at"], "want": rec["want"]})
}

/// The next line to send to this device's Host (`me`), claimed for its component (spec R5.2): none when there is none, the
/// first is being sent, or the center service does not answer. Claims gone stale are dropped on the way ([`claim_in`]).
pub(crate) async fn claim<D: Dial>(d: &D, me: &str, now_ms: u64) -> Option<String> {
    let mut c = open(d).await.ok()?;
    let got = Mutex::new(None);
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc| {
        let (rec, line) = claim_in(rec_of(&doc, me).ok_or(())?, now_ms).ok_or(())?;
        *got.lock().unwrap_or_else(|e| e.into_inner()) = line;
        Ok::<_, ()>(put_rec(&doc, me, rec))
    })
    .await;
    match r {
        Ok(Ok(_)) => got.into_inner().unwrap_or_else(|e| e.into_inner()),
        _ => None,
    }
}

/// The first entry of `left` for `line`, claimed ones first.
fn entry_for(left: &[Value], line: &str) -> Option<usize> {
    let is = |e: &Value| e["line"] == line;
    left.iter().position(|e| is(e) && !e["claimed_at_ms"].is_null()).or_else(|| left.iter().position(is))
}

/// `line` went to this device's Host, or may have: taken off the record (that one line, once), the sheet sent from then
/// if it was not yet. False when that could not be written: the component sends nothing more this time, and the claim
/// ages out (never twice).
pub(crate) async fn delivered<D: Dial>(d: &D, me: &str, line: &str, now_ms: u64) -> bool {
    let Ok(mut c) = open(d).await else { return false };
    let now = at_text(now_ms);
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc| {
        let mut rec = rec_of(&doc, me).ok_or(())?;
        let mut left = pending_of(&rec);
        if let Some(i) = entry_for(&left, line) {
            left.remove(i);
        }
        rec["pending"] = json!(left);
        if rec["state"] != "sent" {
            (rec["state"], rec["sent_at"], rec["sent_at_ms"]) = (json!("sent"), json!(now), json!(now_ms));
        }
        Ok::<_, ()>(put_rec(&doc, me, rec))
    })
    .await;
    matches!(r, Ok(Ok(_)))
}

/// `line` did not go: let go, to be claimed again next time.
pub(crate) async fn unclaim<D: Dial>(d: &D, me: &str, line: &str) {
    let Ok(mut c) = open(d).await else { return };
    let _ = try_edit_with(&mut c, DOC, rapp_net::audit::now_ms(), &|doc| {
        let mut rec = rec_of(&doc, me).ok_or(())?;
        let mut left = pending_of(&rec);
        let i = left.iter().position(|e| e["line"] == line && !e["claimed_at_ms"].is_null()).ok_or(())?;
        left[i] = json!({"line": line});
        rec["pending"] = json!(left);
        Ok::<_, ()>(put_rec(&doc, me, rec))
    })
    .await;
}

/// The nudge to say now for this device's Host (spec R5.6), once: the sheet sent an hour ago with some half wanted not
/// come and no word from the Host since under the onboarding's key. The record says it was nudged before it is given
/// back (`level` `ask`; the component says it under that key, in the Host's terminal). No events told: no nudge.
pub(crate) async fn nudge<D: Dial, W: Ways>(d: &D, w: &W, me: &str, now_ms: u64) -> Option<Value> {
    let mut c = open(d).await.ok()?;
    let (_, doc) = get_with(&mut c, DOC).await.ok()?;
    let rec = rec_of(&doc, me)?;
    let (_, faces) = get_with(&mut c, FACE_DOC).await.ok()?;
    let (card, v) = (face::card_of(&faces, me), voice::voice_of(&faces, me));
    // The events' times are in seconds.
    let since = rec["sent_at_ms"].as_u64().unwrap_or(u64::MAX) / 1000;
    let key = ob::key(me);
    let events = w.events().await?;
    let spoke = events.iter().any(|e| e["t"] == "emit" && e["id"].as_str() == Some(me) && e["key"].as_str() == Some(key.as_str()) && e["at"].as_u64().is_some_and(|t| t >= since));
    if !ob::needs_nudge(&rec, card.as_ref(), v.as_ref(), now_ms, spoke) {
        return None;
    }
    let r = try_edit_with(&mut c, DOC, now_ms, &|doc| nudged(&doc, me, &rec, card.as_ref(), v.as_ref(), now_ms, spoke).ok_or(())).await;
    let name = rec["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(me);
    matches!(r, Ok(Ok(_))).then(|| json!({"level": "ask", "text": ob::nudge_line(name)}))
}

/// `doc` with the record of `me` marked nudged, when it is still the one the nudge was `decided` on (sent at the same time)
/// and still wants it; none otherwise.
fn nudged(doc: &Value, me: &str, decided: &Value, card: Option<&Value>, v: Option<&Value>, now_ms: u64, spoke: bool) -> Option<Value> {
    let mut rec = rec_of(doc, me).filter(|r| r["sent_at_ms"] == decided["sent_at_ms"] && ob::needs_nudge(r, card, v, now_ms, spoke))?;
    rec["reminded"] = json!(true);
    Some(put_rec(doc, me, rec))
}

/// After the owner picked, the onboarding of the Host on `device` is done (spec R8.4): its newest word under the
/// onboarding's key is marked handled. The eid marked; none when it is not done, or there is no such word.
pub(crate) async fn mark_done<D: Dial>(d: &D, device: &str) -> Result<Option<String>, &'static str> {
    let mut c = open(d).await?;
    let (_, faces) = get_with(&mut c, FACE_DOC).await?;
    let (_, tasks) = get_with(&mut c, DOC).await?;
    let (card, v) = (face::card_of(&faces, device), voice::voice_of(&faces, device));
    if ob::state_of(rec_of(&tasks, device).as_ref(), card.as_ref(), v.as_ref()) != "done" {
        return Ok(None);
    }
    let (status, body) = c.get(PAGE, PAGE_MAX).await?;
    if status != 200 {
        return Err("status");
    }
    let page: Value = serde_json::from_slice(&body).map_err(|_| "reply")?;
    let events = page["events"].as_array().cloned().unwrap_or_default();
    let Some(eid) = newest_word(&events, device).and_then(|e| e["eid"].as_str()).map(String::from) else { return Ok(None) };
    match c.put_json("/v1/seen", &json!({"eid": eid, "handled": true})).await? {
        200..=299 => Ok(Some(eid)),
        _ => Err("status"),
    }
}

/// After the owner picked a face or a voice for the Host on `device` (spec R8.4), beside the answer to the pick.
pub(crate) async fn after_pick(state: &Arc<State>, device: &str) {
    let Some(d) = crate::center_doc::dest(state) else { return };
    let (state, device) = (state.clone(), device.to_string());
    tokio::spawn(async move {
        if let Ok(Some(eid)) = mark_done(&d, &device).await {
            state.log.event(Lvl::Info, "host_onboard_done", json!({"device": device, "eid": eid}));
        }
    });
}

/// The records for `chat ls`, read again at most every [`TASKS_EVERY`] seconds; the last ones read while the center
/// service does not answer.
pub(crate) async fn tasks_now(state: &Arc<State>, now: u64) -> Value {
    let had = held().lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some((t, v)) = &had {
        if now.saturating_sub(*t) < TASKS_EVERY {
            return v.clone();
        }
    }
    let v = match crate::center_doc::get_doc(state, DOC).await {
        Ok((_, v)) => v,
        Err("no_center") => Value::Null,
        Err(_) => had.map(|h| h.1).unwrap_or_default(),
    };
    *held().lock().unwrap_or_else(|e| e.into_inner()) = Some((now, v.clone()));
    v
}

/// The service's own ways.
pub(crate) struct Live<'a> {
    pub state: &'a Arc<State>,
    pub me: String,
}

impl Ways for Live<'_> {
    async fn send(&self, device: &str, text: &str) -> Delivered {
        let mut cmd = json!({"cmd": "host_send", "text": text});
        if device != self.me {
            cmd["device"] = json!(device);
        }
        let r = crate::host::send::ipc_from(self.state, &cmd, None, None, Some(crate::host::send::Owner::Desk), std::future::pending()).await;
        match (r["ok"] == true, r["error"].as_str()) {
            (true, _) => Delivered::Sent,
            (false, Some(crate::host::send::UNSURE)) => Delivered::Maybe,
            _ => Delivered::Not,
        }
    }

    fn line(&self, text: &str) -> String {
        let from = crate::host::send::From::Desk { device: crate::host::send::own_name(self.state) };
        crate::host::send::line(text, &from, None).unwrap_or_else(|_| text.to_string())
    }

    async fn profile(&self, device: &str) -> Option<Value> {
        Some(crate::ipc::host_profile_at(self.state, &json!({"cmd": "host_profile", "device": device})).await)
    }

    async fn settings(&self, device: &str) -> Option<Value> {
        Some(crate::ipc::host_settings_at(self.state, &json!({"cmd": "host_get", "device": device})).await)
    }

    async fn events(&self) -> Option<Arc<Vec<Value>>> {
        crate::chat::asks::events(self.state, crate::state::unix_now()).await
    }

    fn device_name(&self, device: &str) -> Option<String> {
        crate::chat::fetch::device(self.state, device).map(|d| d.name)
    }
}

/// `host_onboard` (`op` `show`, `task`), `host_onboard_start`, `host_onboard_again` from the IPC: a device named by its
/// name is its id.
pub(crate) async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(me) = crate::sink::own_id(state) else { return fail("no id") };
    let at = Place { home: state.home.clone(), me: me.clone(), host_dir: crate::host::settings::host_dir(state) };
    let mut cmd = cmd.clone();
    if let Some(word) = cmd["device"].as_str() {
        if let Some(dev) = crate::chat::fetch::device(state, word) {
            cmd["device"] = json!(dev.id);
        }
    }
    let device = cmd["device"].as_str().unwrap_or(&me).to_string();
    let w = Live { state, me };
    let d = crate::center_doc::dest(state);
    let now_ms = rapp_net::audit::now_ms();
    let (r, what) = match (cmd["cmd"].as_str(), cmd["op"].as_str()) {
        (Some("host_onboard_start"), _) => (start(d.as_ref(), &w, &at, &cmd, now_ms).await, Some("host_onboard_start")),
        (Some("host_onboard_again"), _) => (again(d.as_ref(), &w, &at, &cmd, now_ms).await, Some("host_onboard_again")),
        (_, Some("show")) => (show(d.as_ref(), &w, &at, &device).await, None),
        (_, Some("task")) => (task(d.as_ref(), &at).await, None),
        _ => (fail("usage"), None),
    };
    if let Some(what) = what {
        state.log.event(Lvl::Info, what, json!({"device": device, "ok": r["ok"], "error": r["error"], "state": r["task"]["state"]}));
    }
    r
}

/// The IPC command a `chat` act of the owner's paired phone or tablet is (rt-ios-onboard: the round table's `onboard` op
/// there): `onboard_show {device}`, `onboard_start {device, note?, only?}`, `onboard_again {device, which, words?}`,
/// `onboard_pick {device, n, voice?}`, as `rapp host onboard show|start|again` and `rapp host face pick` ask. Only the
/// fields each takes go along (no `owner`, no `caller`); `Err`: the refusal, `usage`.
pub(crate) fn paired_cmd(act: &str, args: &Value) -> Result<Value, Value> {
    let Some(device) = args["device"].as_str().filter(|d| !d.trim().is_empty()) else { return Err(usage("要写设备")) };
    let text = |k: &str| match &args[k] {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(usage(&format!("{k} 要是一句话"))),
    };
    let mut cmd = match act {
        "onboard_show" => return Ok(json!({"cmd": "host_onboard", "op": "show", "device": device})),
        "onboard_start" => json!({"cmd": "host_onboard_start", "device": device, "note": text("note")?, "only": text("only")?}),
        "onboard_again" => {
            let Some(which) = text("which")? else { return Err(usage("要说再来哪一项：face 或 voice")) };
            json!({"cmd": "host_onboard_again", "device": device, "which": which, "words": text("words")?})
        }
        "onboard_pick" => {
            let Some(n) = args["n"].as_u64().filter(|n| (1..=9).contains(n)) else { return Err(usage("要写挑第几个：1 到 9")) };
            json!({"cmd": "host_face_pick", "device": device, "n": n, "voice": args["voice"] == true})
        }
        _ => return Err(usage("不认识的入职命令")),
    };
    // A field not given is not there, as the command line leaves it out.
    if let Some(o) = cmd.as_object_mut() {
        o.retain(|_, v| !v.is_null() && *v != Value::Bool(false));
    }
    Ok(cmd)
}

/// [`paired_cmd`]'s command run here for the owner's paired phone or tablet called `by` (`chat::request`): onboarding's
/// own, or `host_face_pick`. A paired device is the owner's, as its `say` is; the IPC still takes these only with the
/// owner's token (`ipc::OWNER_ONLY`), which no Host has. What it changes is logged with the device it came from.
pub(crate) async fn paired(state: &Arc<State>, act: &str, args: &Value, by: &str) -> Value {
    let cmd = match paired_cmd(act, args) {
        Ok(c) => c,
        Err(e) => return e,
    };
    let r = if cmd["cmd"] == "host_face_pick" { crate::host::face::ipc(state, &cmd).await } else { ipc(state, &cmd).await };
    if act != "onboard_show" {
        state.log.event(Lvl::Info, "onboard_paired", json!({"act": act, "device": cmd["device"], "by": by, "ok": r["ok"], "error": r["error"]}));
    }
    r
}

#[cfg(test)]
#[path = "onboard_tests.rs"]
mod tests;
