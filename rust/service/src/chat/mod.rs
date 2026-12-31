//! `rapp chat` (round-table spec 2026-12-22, plan docs/superpowers/plans/2026-12-24-rapp-host-chat-roundtable.md): each
//! device's Host as a chat, made of what rApp has already: its terminal's history, its program's status, `rapp host send`.
//! The IPC `chat_ls`, `chat_log`, `chat_seen`, `chat_seat` (S1); the command line and the app use the same.

pub mod deliver;
pub mod asks;
pub mod everyone;
pub mod fetch;
pub mod fresh;
pub mod notes;
pub mod owner;
pub mod rt_export;
pub mod seats;
pub mod status;
pub mod turns;
pub mod tv;
pub mod tv_ipc;
pub mod tv_now;

use crate::state::State;
use fetch::Dev;
use rapp_net::line::{err, ok};
use seats::Seats;
use serde_json::{json, Value};
use status::{Ps, Status};
use fresh::{Each, Fresh};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;
use turns::{Row, Who};

/// The most turns `chat_log` gives, and how many without `limit`.
pub const LOG_MAX: usize = 200;
pub const LOG_DEFAULT: usize = 20;

fn now() -> u64 {
    crate::state::unix_now()
}

pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    match cmd["cmd"].as_str() {
        Some("chat_ls") => ls(state).await,
        Some("chat_log") if cmd["all"] == true => everyone::log(state, cmd).await,
        Some("chat_log") => log(state, cmd).await,
        Some("chat_seen") => seen(state, cmd).await,
        Some("chat_seat") => seat(state, cmd).await,
        Some("chat_unsay") => unsay(state, cmd).await,
        _ => err("unknown cmd"),
    }
}

/// Where the seats were read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Center,
    Local,
}

impl Where {
    fn as_str(self) -> &'static str {
        match self {
            Where::Center => "center",
            Where::Local => "local",
        }
    }
}

fn seats_file(state: &State) -> std::path::PathBuf {
    state.home.join(format!("{}.json", seats::DOC))
}

fn local_seats(state: &State) -> Seats {
    std::fs::read(seats_file(state)).ok().and_then(|b| serde_json::from_slice(&b).ok()).map(|v: Value| Seats::from_json(&v)).unwrap_or_default()
}

fn save_local(state: &State, s: &Seats) {
    let path = seats_file(state);
    let tmp = path.with_extension("tmp");
    if fetch::write_private(&tmp, s.to_json().to_string().as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// The seats: the center service's document when there is one (and a copy here), else this device's file. The center
/// service there but not answering: the copy, which is not written to.
pub async fn load(state: &Arc<State>) -> (Seats, Where) {
    match crate::center_doc::get_doc(state, seats::DOC).await {
        Ok((_, data)) => {
            let s = Seats::from_json(&data);
            save_local(state, &s);
            (s, Where::Center)
        }
        Err("no_center") => (local_seats(state), Where::Local),
        Err(_) => (local_seats(state), Where::Center),
    }
}

/// The seats changed by `change`, written where they are kept; what `change` refused, or why they could not be written.
pub async fn edit(state: &Arc<State>, change: impl Fn(Seats) -> Result<Seats, &'static str> + Sync) -> Result<(Seats, Where), String> {
    let (s, at) = load(state).await;
    let new = change(s).map_err(String::from)?;
    match at {
        Where::Local => {
            save_local(state, &new);
            Ok((new, Where::Local))
        }
        Where::Center => {
            let apply = |v: Value| change(Seats::from_json(&v)).map(|s| s.to_json()).unwrap_or(v);
            crate::center_doc::edit_doc(state, seats::DOC, now() * 1000, &apply).await.map_err(String::from)?;
            save_local(state, &new);
            state.chat_board.seats.put((new.clone(), Where::Center));
            Ok((new, Where::Center))
        }
    }
}

/// One device as `chat_ls` found it.
#[derive(Clone)]
struct Found {
    dev: Dev,
    /// The Host's terminal row; none: no Host. The error: the device could not be asked.
    row: Result<Option<Value>, String>,
    rows: Vec<Row>,
    old: bool,
}

async fn find(state: &Arc<State>, dev: Dev) -> Found {
    let row = fetch::host_with_docs(state, &dev).await;
    let (mut rows, mut old) = (vec![], false);
    if let Ok(Some(r)) = &row {
        if let Some(id) = r["id"].as_str() {
            match fetch::tail(state, &dev, id, fetch::TAIL).await {
                Ok(t) => {
                    old = t.old;
                    rows = turns::rows(id.trim_start_matches("term:pty:"), &t.lines);
                }
                Err(e) => state.log.event(rapp_net::log::Lvl::Info, "chat_record_failed", json!({"device": dev.id, "error": e})),
            }
        }
    }
    Found { dev, row, rows, old }
}

/// The latest line another rApp terminal (another Host, mostly) sent this one: the round table draws it as a faint line
/// between the two seats, and nothing else (东家 12-25). One whose address was masked names its device in its label
/// (`<device name> <terminal name>`): the device is found by that name among `devs`; not found, it is left empty.
fn from_host(rows: &[Row], devs: &[Dev]) -> Value {
    rows.iter()
        .rev()
        .find_map(|r| match r {
            Row::Turn(t) => match &t.who {
                Who::Term { device, label, num } => {
                    let device = match device.as_deref() {
                        Some("") => {
                            let by_name = devs.iter().filter(|d| !d.local && label.starts_with(&format!("{} ", d.name))).max_by_key(|d| d.name.len());
                            Some(by_name.map_or_else(String::new, |d| d.id.clone()))
                        }
                        d => d.map(String::from),
                    };
                    Some(json!({"device": device, "label": label, "num": num, "at": t.at}))
                }
                _ => None,
            },
            Row::New { .. } => None,
        })
        .unwrap_or(Value::Null)
}

/// What the seat says: the Host's latest answer to the owner (东家 12-25: not a line between Hosts, nor its answer to
/// one); none yet, nothing.
fn last_to_owner(rows: &[Row]) -> Value {
    rows.iter()
        .rev()
        .find_map(|r| match r {
            Row::Turn(t) if t.who.is_me() => t.answer.as_ref(),
            _ => None,
        })
        .map_or(Value::Null, |a| json!({"at": a.at, "who": "host", "text": a.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("")}))
}

/// One Host's line of `chat_ls`. `events`: the center service's latest, for what it waits for the owner to decide
/// (`asks`, [`asks::open_asks`]); none: nothing is.
fn entry(f: &Found, seat: Option<usize>, s: &Seats, roles: &Value, events: &[Value], devs: &[Dev]) -> Value {
    let seen = s.seen.get(&f.dev.id).copied();
    let mut v = json!({"device": f.dev.id, "device_name": f.dev.name, "local": f.dev.local, "seat": seat,
        "honor": s.honor() == Some(f.dev.id.as_str()), "lead": s.lead() == Some(f.dev.id.as_str()),
        "roles": roles.get(&f.dev.id).cloned().unwrap_or(json!([])), "seen_at": seen, "old_device": f.old,
        "joined": s.joined.get(&f.dev.id)});
    match &f.row {
        Ok(Some(row)) => {
            let ps = Ps::of(row);
            let unseen = status::unseen(&f.rows, seen);
            let asks = row["id"].as_str().map_or(0, |term| asks::open_asks(events, &f.dev.id, term).len());
            let st = status::status(true, ps.as_ref(), asks);
            v["name"] = row["name"].clone();
            v["term"] = row["id"].clone();
            v["status"] = json!(st.as_str());
            v["since"] = json!(ps.as_ref().and_then(|p| p.since));
            v["app"] = json!(ps.as_ref().and_then(|p| p.app.clone()));
            v["unseen"] = json!(unseen);
            v["asks"] = json!(asks);
            v["ask"] = match ps.as_ref().filter(|_| st == Status::NeedsYou) {
                Some(p) => json!({"msg": p.msg, "kind": p.kind, "seq": p.seq}),
                None => Value::Null,
            };
            v["last"] = last_to_owner(&f.rows);
            v["from_host"] = from_host(&f.rows, devs);
            v["stale_at"] = Value::Null;
            // What it handed the owner that the owner has not opened (rt-docs): none, no key.
            if row["docs"].is_object() {
                v["docs"] = row["docs"].clone();
            }
        }
        Ok(None) => {
            v["status"] = json!(Status::Offline.as_str());
            v["error"] = json!("no host");
        }
        Err(e) => {
            v["status"] = json!(Status::Offline.as_str());
            v["error"] = json!(e);
        }
    }
    v
}

/// The projects each device's Host is the project manager of, and whether it is the gardener, from the center service's
/// `context` document: `{device: ["项目经理（…）", "畅想家"]}`. Empty without it.
fn roles_of(context: Option<&Value>, devs: &[Dev]) -> Value {
    let Some(context) = context else { return json!({}) };
    let names = Default::default();
    let mut out = json!({});
    for d in devs {
        let r = crate::host::maze::run::roles_from(context, &names, &d.id);
        let mut list: Vec<Value> = r.pm.iter().map(|p| json!({"role": "pm", "project": p})).collect();
        if r.gardener {
            list.push(json!({"role": "gardener"}));
        }
        out[&d.id] = json!(list);
    }
    out
}

/// A seat whose device this one does not know (rt-ring 12-25): another device seated it. Offline, with the names the
/// seats keep for it (else the device's id), `error` `unknown device`: nothing can be said to it from here.
fn unknown_entry(state: &State, id: &str, seat: usize, s: &Seats) -> Value {
    let (name, dname) = s.names.get(id).cloned().unwrap_or_default();
    let cached = fetch::cached(&state.home, id);
    let name = if !name.is_empty() { name } else { cached.as_ref().map_or_else(|| id.to_string(), |c| c.name.clone()) };
    let dname = if dname.is_empty() { Value::Null } else { json!(dname) };
    json!({"device": id, "device_name": dname, "local": false, "seat": seat, "name": name,
        "honor": s.honor() == Some(id), "lead": s.lead() == Some(id), "roles": [], "seen_at": s.seen.get(id),
        "old_device": false, "joined": s.joined.get(id), "status": Status::Offline.as_str(), "error": "unknown device",
        "stale_at": cached.as_ref().map(|c| c.at), "last": Value::Null})
}

/// How often a device's Host's profile is read again for when it started (it hardly changes).
const SINCE_EVERY: u64 = 6 * 3600;
/// How soon after a read that failed it is tried again.
const SINCE_RETRY: u64 = 10 * 60;

/// When each device's Host's profile was last asked for, in this run.
fn since_asked() -> &'static std::sync::Mutex<std::collections::HashMap<String, u64>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u64>>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// The devices of `on_duty` whose Host's start is to be read now: not known yet and not asked for within
/// [`SINCE_RETRY`], or known and not read within [`SINCE_EVERY`]. Marked as asked.
fn to_ask(on_duty: &[String], s: &Seats, t: u64) -> Vec<String> {
    let mut asked = since_asked().lock().unwrap_or_else(|e| e.into_inner());
    on_duty
        .iter()
        .filter(|d| {
            let wait = if s.joined.contains_key(*d) { SINCE_EVERY } else { SINCE_RETRY };
            let due = asked.get(*d).is_none_or(|at| t.saturating_sub(*at) >= wait);
            if due {
                asked.insert((*d).clone(), t);
            }
            due
        })
        .cloned()
        .collect()
}

/// Reads when each of `devs`' Hosts started from its profile (`host_profile`), off the request, and writes what is new
/// into the seats: the next `chat_ls` has it.
fn learn_since(state: &Arc<State>, devs: Vec<String>) {
    if devs.is_empty() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let mut known = Vec::new();
        for d in devs {
            let r = crate::ipc::host_profile_at(&state, &json!({"device": d})).await;
            if let Some(day) = r["since"].as_str().filter(|s| seats::is_day(s)) {
                known.push((d, String::new(), String::new(), Some(day.to_string())));
            }
        }
        if known.is_empty() {
            return;
        }
        let (s, _) = load(&state).await;
        if s.with_known(&known).1 {
            let _ = edit(&state, |s| Ok(s.with_known(&known).0)).await;
        }
    });
}

/// A piece got within this is not asked again: two windows, each asking every 2–3 s, share one ask.
const AGAIN: Duration = Duration::from_secs(1);
/// How long a call waits for a piece asked again when it has one from within [`LIVE`]; past it, that one is shown.
const WAIT_NEW: Duration = Duration::from_millis(150);
/// How long it waits when it has none: the first call, or the first in a while.
const WAIT_FIRST: Duration = Duration::from_millis(500);
/// How old what a device said may be and still be shown as it was. Older, and asked again with no answer yet, it is
/// `SLOW` (取不到) until it answers: never shown as on duty on what it said long ago.
const LIVE: Duration = Duration::from_secs(15);
/// The context document (who is project manager of what) hardly changes.
const CONTEXT_AGAIN: Duration = Duration::from_secs(10);
/// The error of a device whose Host was not seen within [`LIVE`] and is being asked.
pub const SLOW: &str = "slow";
/// An ask of one device that took this long is logged (`chat_device_slow`), and a `chat_ls` (`chat_ls_slow`).
const SLOW_LOG: Duration = Duration::from_secs(1);

/// What one ask of a device found, and how long it took.
#[derive(Clone)]
struct Asked {
    found: Found,
    ms: u64,
}

/// What `chat_ls` keeps between calls (chat-ls-fast): each piece of it, read again in the background ([`fresh`]).
#[derive(Default)]
pub struct Board {
    devices: Each<Asked>,
    seats: Arc<Fresh<(Seats, Where)>>,
    context: Arc<Fresh<Option<Value>>>,
    events: Arc<Fresh<Option<Arc<Vec<Value>>>>>,
    face: Arc<Fresh<Option<(u64, Value)>>>,
    /// The TV's document (rapp-tv spec §7.1); what a change here wrote is put in at once.
    tv: Arc<Fresh<Option<Value>>>,
    /// When what was kept of each device's Host (`fetch::keep`) was got: it is written once.
    kept: Mutex<std::collections::HashMap<String, Instant>>,
}

/// Each of `devs` as last found, and when (with how long that ask took); asked again in the background. One not seen
/// within [`LIVE`] and not answering in time is [`SLOW`].
async fn found_all(state: &Arc<State>, devs: &[Dev]) -> Vec<(Found, Option<(Instant, u64)>)> {
    let asks: Vec<_> = devs
        .iter()
        .cloned()
        .map(|d| {
            let state = state.clone();
            tokio::spawn(async move {
                let ask = {
                    let (state, d) = (state.clone(), d.clone());
                    move || async move {
                        let t = Instant::now();
                        let found = find(&state, d).await;
                        let took = t.elapsed();
                        if took >= SLOW_LOG {
                            state.log.event(rapp_net::log::Lvl::Info, "chat_device_slow", json!({"device": found.dev.id, "ms": took.as_millis() as u64, "ok": found.row.is_ok()}));
                        }
                        Asked { found, ms: took.as_millis() as u64 }
                    }
                };
                let cell = state.chat_board.devices.of(&d.id);
                let wait = wait_for(cell.last().map(|g| g.1).as_ref());
                let got = cell.get(|_| AGAIN, LIVE, (wait, WAIT_FIRST), ask).await;
                shown(d, got)
            })
        })
        .collect();
    let mut found = Vec::new();
    for a in asks {
        if let Ok(f) = a.await {
            found.push(f);
        }
    }
    found
}

/// How long a call waits for a device asked again, after `last`: none when it was offline or slower than [`WAIT_NEW`] (it
/// would not make it), so that an offline or slow device never holds a call up.
fn wait_for(last: Option<&Asked>) -> Duration {
    match last {
        Some(a) if a.found.row.is_err() || a.ms >= WAIT_NEW.as_millis() as u64 => Duration::ZERO,
        _ => WAIT_NEW,
    }
}

/// `dev` as `got` it: what it said within [`LIVE`], or why it could not be asked (offline stays offline however old);
/// else [`SLOW`].
fn shown(dev: Dev, got: Option<(Instant, Asked)>) -> (Found, Option<(Instant, u64)>) {
    match got {
        Some((at, a)) if at.elapsed() < LIVE || a.found.row.is_err() => (Found { dev, ..a.found }, Some((at, a.ms))),
        _ => (Found { dev, row: Err(SLOW.into()), rows: vec![], old: false }, None),
    }
}

/// The seats as last read, read again in the background; what [`edit`] wrote at once.
async fn seats_now(state: &Arc<State>) -> (Seats, Where) {
    if !crate::center_doc::has_center(state) {
        return (local_seats(state), Where::Local);
    }
    let ask = {
        let state = state.clone();
        move || async move { load(&state).await }
    };
    match state.chat_board.seats.get(|_| AGAIN, LIVE, (WAIT_NEW, WAIT_FIRST), ask).await {
        Some((at, v)) if at.elapsed() < LIVE => v,
        // As `load` when the center service does not answer.
        _ => (local_seats(state), Where::Center),
    }
}

/// The center service's `context` document as last read; none without one.
async fn context_now(state: &Arc<State>) -> Option<Value> {
    let cell = state.chat_board.context.clone();
    let had = cell.last().and_then(|g| g.1);
    let ask = {
        let state = state.clone();
        move || async move {
            match crate::center_doc::get_doc(&state, "context").await {
                Ok((_, c)) => Some(c),
                Err("no_center") => None,
                // Not reached: what was read before.
                Err(_) => had,
            }
        }
    };
    cell.get(|_| CONTEXT_AGAIN, Duration::MAX, (Duration::ZERO, WAIT_FIRST), ask).await.and_then(|g| g.1)
}

/// What the Hosts wait for the owner to decide ([`asks::events`]), as last read.
async fn events_now(state: &Arc<State>) -> Arc<Vec<Value>> {
    let ask = {
        let state = state.clone();
        move || async move { asks::events(&state, now()).await }
    };
    state.chat_board.events.get(|_| AGAIN, LIVE, (WAIT_NEW, WAIT_FIRST), ask).await.and_then(|g| g.1).unwrap_or_default()
}

/// The owner's picture ([`owner::face`]): this device's copy read now, the center service's as last read.
async fn face_now(state: &Arc<State>) -> Option<Value> {
    let ask = {
        let state = state.clone();
        move || async move { owner::center_face(&state, now()).await }
    };
    let center = state.chat_board.face.get(|_| AGAIN, LIVE, (WAIT_NEW, WAIT_FIRST), ask).await.and_then(|g| g.1);
    owner::face_with(state, center)
}

/// The TV's document as last read (none without a center service, or before it was ever read).
async fn tv_now_doc(state: &Arc<State>) -> Option<Value> {
    if !crate::center_doc::has_center(state) {
        return None;
    }
    let cell = state.chat_board.tv.clone();
    let had = cell.last().and_then(|g| g.1);
    let ask = {
        let state = state.clone();
        move || async move {
            match crate::center_doc::get_doc(&state, tv::DOC).await {
                Ok((_, v)) => Some(tv::doc_of(v)),
                Err("no_center") => None,
                Err(_) => had,
            }
        }
    };
    cell.get(|_| AGAIN, LIVE, (WAIT_NEW, WAIT_FIRST), ask).await.and_then(|g| g.1)
}

/// The seats with the Hosts on duty seated and the names of each kept; whether that changed anything.
fn with_duty(s: Seats, on_duty: &[String], named: &[(String, String, String, Option<String>)]) -> (Seats, bool) {
    let (s, a) = s.with_hosts(on_duty);
    let (s, b) = s.with_known(named);
    (s, a || b)
}

async fn ls(state: &Arc<State>) -> Value {
    let started = Instant::now();
    let mut devs = fetch::devices(state);
    // Every piece at once, none waited for long (chat-ls-fast). A seat whose device is not in the list but can be asked
    // (chat-unknown) is asked once the seats are read.
    let seated = async {
        let (s, at) = seats_now(state).await;
        let more = fetch::seated(state, &devs, &s.seats, |id| s.names.get(id).map(|n| n.1.clone()));
        let found = found_all(state, &more).await;
        ((s, at), more, found)
    };
    let (mut found, ((s, at), more, more_found), context, events, face, cards, tasks, tv_doc) = tokio::join!(
        found_all(state, &devs),
        seated,
        context_now(state),
        events_now(state),
        face_now(state),
        crate::host::face::cards_now(state, now()),
        crate::host::onboard::tasks_now(state, now()),
        tv_now_doc(state)
    );
    devs.extend(more);
    found.extend(more_found);
    let on_duty: Vec<String> = found.iter().filter(|f| matches!(f.0.row, Ok(Some(_)))).map(|f| f.0.dev.id.clone()).collect();
    // What the seats keep of each Host on duty here, for the devices that do not know it: its name and its device's.
    let named: Vec<(String, String, String, Option<String>)> = found
        .iter()
        .filter_map(|(f, _)| match &f.row {
            Ok(Some(row)) => Some((f.dev.id.clone(), row["name"].as_str().unwrap_or(&f.dev.name).to_string(), f.dev.name.clone(), None)),
            _ => None,
        })
        .collect();
    let (s, at) = match with_duty(s.clone(), &on_duty, &named) {
        (_, false) => (s, at),
        (new, true) if at == Where::Center => {
            // Written to the center service beside the answer, which shows the seats as they are to be.
            let state = state.clone();
            tokio::spawn(async move {
                let _ = edit(&state, |s| Ok(with_duty(s, &on_duty, &named).0)).await;
            });
            (new, at)
        }
        (new, true) => match edit(state, |s| Ok(with_duty(s, &on_duty, &named).0)).await {
            Ok(x) => x,
            Err(_) => (new, at),
        },
    };
    let on_duty: Vec<String> = found.iter().filter(|f| matches!(f.0.row, Ok(Some(_)))).map(|f| f.0.dev.id.clone()).collect();
    learn_since(state, to_ask(&on_duty, &s, now()));
    // The order as it is to be, even when the document was last written by an older version.
    let (s, _) = s.ordered();
    let roles = roles_of(context.as_ref(), &devs);
    let t = now();
    let asked = |v: &mut Value, a: &Option<(Instant, u64)>| {
        v["fetched_at"] = json!(a.map(|(at, _)| fresh::unix_at(at)));
        v["ask_ms"] = json!(a.map(|(_, ms)| ms));
    };
    let mut hosts = Vec::new();
    // Seated, nearest first; then a Host with no seat (taken away by hand).
    for (n, id) in s.seats.iter().enumerate() {
        let Some((f, a)) = found.iter().find(|f| &f.0.dev.id == id) else {
            hosts.push(unknown_entry(state, id, n, &s));
            continue;
        };
        let mut v = entry(f, Some(n), &s, &roles, &events, &devs);
        asked(&mut v, a);
        if matches!(f.row, Ok(Some(_))) {
            let got = a.map(|(at, _)| at);
            let new = got.is_some_and(|at| state.chat_board.kept.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), at) != Some(at));
            if new {
                fetch::keep(&state.home, id, v["name"].as_str().unwrap_or(&f.dev.name), &f.rows.iter().map(Row::to_json).collect::<Vec<_>>(), t);
            }
        } else if let Some(c) = fetch::cached(&state.home, id) {
            v["name"] = json!(c.name);
            v["stale_at"] = json!(c.at);
            // As [`last_to_owner`]: its latest answer to the owner.
            let to_owner = |r: &&Value| r["kind"] == "turn" && matches!(r["who"]["kind"].as_str(), Some("me" | "keys")) && r["answer"]["text"].is_string();
            v["last"] = c.rows.iter().rev().find(to_owner).map(|r| json!({"at": r["answer"]["at"], "text": r["answer"]["text"]})).unwrap_or(Value::Null);
        }
        if v["name"].is_null() {
            v["name"] = json!(s.names.get(id).map_or(f.dev.name.as_str(), |n| n.0.as_str()));
        }
        hosts.push(v);
    }
    for (f, a) in found.iter().filter(|f| matches!(f.0.row, Ok(Some(_))) && !s.seats.contains(&f.0.dev.id)) {
        let mut v = entry(f, None, &s, &roles, &events, &devs);
        asked(&mut v, a);
        hosts.push(v);
    }
    // Each Host's identity card (host-face spec §8.1): its number, step, colour and whether the sheets are there; never the
    // pictures, only how to get them; its voice and its onboarding (onboard spec §7).
    with_faces(&mut hosts, &cards, &tasks);
    let mut r = json!({"hosts": hosts, "honor": s.honor(), "lead": s.lead(), "first": s.first(), "where": at.as_str()});
    // The owner's seat (owner-face spec): what it says and the picture in it; neither when there is none.
    if let Some(c) = owner::call(state, &s.seats, s.honor(), t).await {
        r["call"] = json!(c);
    }
    if let Some(f) = face {
        r["owner_avatar"] = f;
    }
    // The TV (rapp-tv spec §7.1): none without a center service, and the round table is as before.
    if let Some(doc) = tv_doc {
        let names = |d: &str| s.names.get(d).map(|n| n.0.clone()).filter(|n| !n.is_empty()).or_else(|| devs.iter().find(|x| x.id == d).map(|x| x.name.clone()));
        r["tv"] = tv::view(&doc, rapp_net::audit::now_ms(), &names);
    }
    let took = started.elapsed();
    if took >= SLOW_LOG {
        state.log.event(rapp_net::log::Lvl::Info, "chat_ls_slow", json!({"ms": took.as_millis() as u64}));
    }
    ok(r)
}

/// Puts each Host's `face` (`rapp_patrol::face::ls_face`) in its entry, with how far its voice is (`voice`) and, once
/// it was started, its onboarding (`onboard`, onboard spec R7.1). One with no card (so no voice either) has only those
/// two, when its onboarding was started; else none.
fn with_faces(hosts: &mut [Value], cards: &Value, tasks: &Value) {
    use rapp_patrol::face::{self, voice};
    for v in hosts {
        let Some(d) = v["device"].as_str().map(String::from) else { continue };
        let (card, sound) = (face::card_of(cards, &d), voice::voice_of(cards, &d));
        let rec = tasks["tasks"].get(&d).filter(|r| r.is_object());
        let mut f = match &card {
            Some(c) => face::ls_face(c),
            None if rec.is_some() => json!({}),
            None => continue,
        };
        f["voice"] = json!(voice::status(sound.as_ref()));
        if let Some(r) = rec {
            f["onboard"] = json!(rapp_patrol::onboard::state_of(Some(r), card.as_ref(), sound.as_ref()));
        }
        v["face"] = f;
    }
}

fn limit_of(cmd: &Value) -> usize {
    cmd["limit"].as_u64().map_or(LOG_DEFAULT, |n| (n as usize).clamp(1, LOG_MAX))
}

/// The last `limit` of `rows` that are turns, with the conversation rows among them; whether there were more.
pub fn last_turns(rows: Vec<Row>, limit: usize) -> (Vec<Row>, bool) {
    let mut n = 0;
    let mut start = rows.len();
    for (i, r) in rows.iter().enumerate().rev() {
        if matches!(r, Row::Turn(_)) {
            if n == limit {
                break;
            }
            n += 1;
        }
        start = i;
    }
    let more = rows[..start].iter().any(|r| matches!(r, Row::Turn(_)));
    let mut out: Vec<Row> = rows.into_iter().skip(start).collect();
    while matches!(out.first(), Some(Row::New { .. })) {
        out.remove(0);
    }
    (out, more)
}

/// Joins the turns of the Host's earlier terminals (oldest first) and its terminal now, a conversation row between each.
pub fn joined(parts: Vec<(u64, Vec<Row>)>) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for (began, rows) in parts {
        if rows.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(Row::New { at: rows.first().map_or(began, Row::at), why: turns::NewWhy::Terminal });
        }
        out.extend(rows);
    }
    out
}

async fn log(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(word) = cmd["device"].as_str() else { return err("usage") };
    let Some(dev) = fetch::device(state, word) else { return err("unknown device") };
    let limit = limit_of(cmd);
    let row = match fetch::host_of(state, &dev).await {
        Ok(Some(row)) => row,
        Ok(None) => return err("no host"),
        Err(e) => {
            let Some(c) = fetch::cached(&state.home, &dev.id) else { return err(&e) };
            return ok(json!({"device": dev.id, "device_name": dev.name, "name": c.name, "rows": c.rows, "more": false, "stale_at": c.at, "old_device": false, "error": e}));
        }
    };
    let (Some(id), name) = (row["id"].as_str(), row["name"].as_str().unwrap_or_default()) else { return err("no host") };
    let t = match fetch::tail(state, &dev, id, fetch::TAIL).await {
        Ok(t) => t,
        Err(e) => return err(&e),
    };
    let key = id.trim_start_matches("term:pty:");
    let now_rows = turns::rows(key, &t.lines);
    let mut parts = vec![];
    if !t.old && now_rows.iter().filter(|r| matches!(r, Row::Turn(_))).count() < limit {
        for k in fetch::ended_hosts(state, &dev, name).await.into_iter().rev() {
            if let Ok(t) = fetch::tail(state, &dev, &k, fetch::TAIL).await {
                parts.push((0, turns::rows(&k, &t.lines)));
            }
        }
    }
    parts.push((0, now_rows));
    let (rows, more) = last_turns(joined(parts), limit);
    let mut rows: Vec<Value> = rows.iter().map(Row::to_json).collect();
    mark_read(&mut rows, &cmd["sent"]);
    let held = held_of(state, &dev).await;
    ok(json!({"device": dev.id, "device_name": dev.name, "name": name, "term": id, "rows": rows, "more": more, "stale_at": null,
        "old_device": t.old, "no_history": rows.is_empty(), "held": held}))
}

/// How long a held line that went nowhere stays in the chat.
const HELD_SHOWN_MS: u64 = 24 * 60 * 60 * 1000;

/// The lines held for the end of the Host's turn on `dev` (`rapp chat say --queue` for a program with no way for it):
/// `[{"id", "text", "at", "state": "waiting" | "sent" | "void", "why"?, "ended"?}]`, times in seconds, those waiting
/// first. One that went nowhere (`why`: restarted, host changed, expired, cancelled…) is there for a day. None when the
/// device does not tell (an older one, offline).
pub async fn held_of(state: &Arc<State>, dev: &Dev) -> Value {
    let look = match dev.local {
        true => crate::host::send::look(state),
        false => crate::term_cmd::far::host_look(state, &dev.id).await,
    };
    json!(held_rows(&look, rapp_net::audit::now_ms()))
}

/// [`held_of`] from `rapp host queue`'s answer `look`, at `now` (ms). Pure.
pub fn held_rows(look: &Value, now: u64) -> Vec<Value> {
    let secs = |v: &Value| v.as_u64().map(|ms| ms / 1000);
    let held = |k: &str| look[k].as_array().cloned().unwrap_or_default().into_iter().filter(|v| v["held"] == true);
    let mut out: Vec<Value> = held("queue").map(|q| json!({"id": q["id"], "text": q["text"], "at": secs(&q["at"]), "state": "waiting"})).collect();
    for d in held("done").filter(|d| d["ended"].as_u64().is_some_and(|e| e + HELD_SHOWN_MS > now)) {
        let why = d["result"].as_str().unwrap_or_default();
        let st = if why == crate::host::send::SENT { "sent" } else { "void" };
        out.push(json!({"id": d["id"], "text": d["text"], "at": secs(&d["at"]), "ended": secs(&d["ended"]), "state": st, "why": why}));
    }
    out
}

/// `chat_unsay` (round-table spec §9): `{"device", "held_id"}` (`chat_say`'s; not `id`, which the hub takes for the device), a line held for the end of the turn there taken back unsent.
/// `not queued` when it went already, or was given up.
async fn unsay(state: &Arc<State>, cmd: &Value) -> Value {
    let (Some(word), Some(n)) = (cmd["device"].as_str(), cmd["held_id"].as_u64()) else { return err("usage") };
    let Some(dev) = fetch::device(state, word) else { return err("unknown device") };
    let mut send = json!({"cmd": "host_send", "unqueue": n});
    if !dev.local {
        send["device"] = json!(dev.id);
    }
    let r = crate::host::send::ipc_from(state, &send, None, None, None, std::future::pending::<()>()).await;
    named(r, &dev)
}

/// Marks the turns that lines the asker sent (`[{text, sent_at}]`) went in as: it read them.
fn mark_read(rows: &mut [Value], sent: &Value) {
    deliver::mark(rows, sent);
}

/// The device a line or a stop is for: the one named, else (`lead`) whoever takes up what is said to everyone.
async fn target(state: &Arc<State>, word: Option<&str>, lead: bool) -> Result<Dev, Value> {
    match word {
        Some(w) => fetch::device(state, w).ok_or_else(|| err("unknown device")),
        None if lead => {
            let (s, _) = load(state).await;
            let id = s.lead().ok_or_else(|| err("no lead"))?.to_string();
            fetch::device(state, &id).ok_or_else(|| err("unknown device"))
        }
        None => Err(err("usage")),
    }
}

/// The Host's terminal row on `dev`, or the answer why there is none.
async fn host_row(state: &Arc<State>, dev: &Dev) -> Result<Value, Value> {
    match fetch::host_of(state, dev).await {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(err("no host")),
        Err(e) => Err(err(&e)),
    }
}

/// `chat_say` (round-table spec §9, §11): `{"device"?, "text", "queue"?, "caller"?}`, by `rapp host send`. A Host that waits
/// for the owner takes nothing (`blocked`), and the answer has what it asks (`ask`), for the answer to go the way answers go.
/// `queue` while it is at work needs a way of its program to put a line behind the turn (`plan::TOOLS`); none: `working`,
/// nothing sent. Sent: `{"result": "sent", "when", "sent_at", "sent_here", …}` ([`stamp`]: `sent_at` by the clock of the
/// Host's device); `unsure`: it may have gone.
/// `owner`: it is the owner's (`host::send::Owner`): from that paired device (`chat::request`), with no source; or in the
/// round-table window here (the IPC's `chat_say_owner`, the owner's token checked), with its mark. Neither `caller` nor the
/// process is looked at then.
///
/// `all` (say-all, 峻哥（owner）12-31): with no `device`, to every seat ([`say_all`]); with one, a line of those, with the
/// line for everyone ([`all_hint`]) after the words: a phone says it so to each Host's own device.
pub async fn say(
    state: &Arc<State>,
    cmd: &Value,
    peer_pid: Option<u32>,
    card: Option<&(String, String)>,
    owner: Option<crate::host::send::Owner<'_>>,
    left: impl std::future::Future<Output = ()>,
) -> Value {
    match cmd["all"] == true && cmd["device"].is_null() {
        true => say_all(state, cmd, peer_pid, card, owner, left).await,
        false => say_one(state, cmd, peer_pid, card, owner, left).await,
    }
}

/// [`say`] to one device.
async fn say_one(
    state: &Arc<State>,
    cmd: &Value,
    peer_pid: Option<u32>,
    card: Option<&(String, String)>,
    owner: Option<crate::host::send::Owner<'_>>,
    left: impl std::future::Future<Output = ()>,
) -> Value {
    let mut r = say_to(state, cmd, peer_pid, card, owner, left).await;
    note_say(state, cmd, &r);
    // Told back, so that the command line knows this service took `spoken` and `all` (an older one leaves them be).
    if cmd["spoken"] == true {
        r["spoken"] = json!(true);
    }
    if cmd["all"] == true {
        r["all"] = json!(true);
    }
    r
}

/// say-all (峻哥（owner）12-31: what is said to everyone should reach everyone, as in a group chat): `chat_say {"all":
/// true}` with no device goes to every seat (`seats`; one taken away is not among them), nearest first, each as a line to
/// that one goes ([`say_one`], all at once): offline, waiting on the owner, at work, each answers as it would, and one
/// that did not go stops none of the others. The Host that says it is not told its own words (`host::send::SELF`).
/// `{"ok", "result": "sent" | "failed", "all": true, "to": [each one's answer]}`: sent when any went (or may have);
/// `not sent` when none; `no seats` when nobody sits.
async fn say_all(
    state: &Arc<State>,
    cmd: &Value,
    peer_pid: Option<u32>,
    card: Option<&(String, String)>,
    owner: Option<crate::host::send::Owner<'_>>,
    left: impl std::future::Future<Output = ()>,
) -> Value {
    let (s, _) = load(state).await;
    if s.seats.is_empty() {
        let mut v = err("no seats");
        v["all"] = json!(true);
        return v;
    }
    // Whoever asked went away: none of the sends not begun yet begins.
    let (tx, rx) = tokio::sync::watch::channel(false);
    let watch = async move {
        left.await;
        let _ = tx.send(true);
        std::future::pending::<()>().await
    };
    let each = s.seats.iter().map(|id| {
        let mut one = cmd.clone();
        one["device"] = json!(id);
        let mut rx = rx.clone();
        let gone = async move {
            if rx.wait_for(|g| *g).await.is_err() {
                std::future::pending::<()>().await
            }
        };
        let names = s.names.get(id).cloned();
        async move {
            let mut r = say_one(state, &one, peer_pid, card, owner, gone).await;
            // A seat this device knows nothing of (`unknown device`): by the names it was last seen with.
            if r["device"].is_null() {
                (r["device"], r["device_name"]) = (one["device"].clone(), json!(names.map(|n| n.1)));
            }
            r
        }
    });
    let to: Vec<Value> = tokio::select! {
        to = join_all(each.collect()) => to,
        () = watch => unreachable!(),
    };
    all_answer(to, cmd["spoken"] == true)
}

/// [`say_all`]'s answer from each one's (`to`, in the order they sit). Pure.
fn all_answer(to: Vec<Value>, spoken: bool) -> Value {
    let to: Vec<Value> = to.into_iter().filter(|r| r["error"] != crate::host::send::SELF).collect();
    let went = to.iter().any(|r| matches!(r["result"].as_str(), Some("sent" | "held" | "unsure")));
    let mut v = match went {
        true => ok(json!({"result": "sent"})),
        false => {
            let mut e = err("not sent");
            e["result"] = json!("failed");
            e
        }
    };
    (v["all"], v["to"]) = (json!(true), json!(to));
    if spoken {
        v["spoken"] = json!(true);
    }
    v
}

/// Each of `fs`, all at once, their outputs in their order.
async fn join_all<F: std::future::Future>(fs: Vec<F>) -> Vec<F::Output> {
    let mut fs: Vec<std::pin::Pin<Box<F>>> = fs.into_iter().map(Box::pin).collect();
    let mut out: Vec<Option<F::Output>> = fs.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut waiting = false;
        for (f, o) in fs.iter_mut().zip(out.iter_mut()).filter(|(_, o)| o.is_none()) {
            match f.as_mut().poll(cx) {
                std::task::Poll::Ready(v) => *o = Some(v),
                std::task::Poll::Pending => waiting = true,
            }
        }
        if waiting { std::task::Poll::Pending } else { std::task::Poll::Ready(()) }
    })
    .await;
    out.into_iter().flatten().collect()
}

async fn say_to(
    state: &Arc<State>,
    cmd: &Value,
    peer_pid: Option<u32>,
    card: Option<&(String, String)>,
    owner: Option<crate::host::send::Owner<'_>>,
    left: impl std::future::Future<Output = ()>,
) -> Value {
    let dev = match target(state, cmd["device"].as_str(), true).await {
        Ok(d) => d,
        Err(e) => return e,
    };
    let row = match host_row(state, &dev).await {
        Ok(r) => r,
        Err(e) => return named(e, &dev),
    };
    let ps = Ps::of(&row);
    if let Some(p) = ps.as_ref().filter(|p| p.state == "blocked") {
        let mut v = err("blocked");
        v["ask"] = json!({"msg": p.msg, "kind": p.kind, "seq": p.seq});
        return named(v, &dev);
    }
    let queue = cmd["queue"] == true;
    // A program with no way to wait for the turn is told here; one whose keys follow its own setting (agy) is the
    // Host's device's to tell. An older device takes no `queue`: nothing it would send as said now goes to it.
    if queue && ps.as_ref().is_some_and(|p| p.state == "working") && !may_queue(ps.as_ref().and_then(|p| p.app.as_deref())) {
        return named(no_queue(), &dev);
    }
    // spoken-say, say-all: the lines go with the words, so that another device, however old, gives its Host the same.
    // The owner's (from a phone, the round-table window, or a command line no terminal runs) names them by the call.
    let (spoken, all) = (cmd["spoken"] == true, cmd["all"] == true);
    let owners = owner.is_some() || cmd["caller"].is_null();
    let call = match spoken || (all && owners) {
        true => owner::call_now(state, &dev.id).await,
        false => None,
    };
    let mut hints = vec![];
    if all {
        hints.push(all_hint(call.as_deref(), owners));
    }
    if spoken {
        hints.push(spoken_hint(call.as_deref()));
    }
    let mut send = json!({"cmd": "host_send", "text": hinted(&cmd["text"], &hints), "caller": cmd["caller"]});
    if queue {
        send["queue"] = json!(true);
    }
    if !dev.local {
        send["device"] = json!(dev.id);
    }
    // The line's number (a hold on the round table, rt-voice-lost): noted here and by the Host's device, never the words.
    let trace = trace_of(cmd);
    if let Some(t) = trace {
        send["trace"] = json!(t);
    }
    let sent_at = now();
    let mut r = crate::host::send::ipc_from(state, &send, peer_pid, card, owner, left).await;
    if r["ok"] == true && r["held"] == true {
        // rApp keeps it for the end of the turn (its program has no way for that): 排着，这一轮完了送; `rapp chat unsay` takes it back.
        r["result"] = json!("held");
        r["when"] = json!(deliver::when(&r));
        r["held_id"] = r["id"].clone();
    } else if r["ok"] == true {
        r["result"] = json!("sent");
        r["when"] = json!(deliver::when(&r));
    } else if queue && r["error"] == "working" {
        r = no_queue();
    } else if r["error"] == crate::host::send::UNSURE {
        r["result"] = json!("unsure");
    } else {
        r["result"] = json!("failed");
    }
    stamp(&mut r, sent_at);
    named(r, &dev)
}

/// spoken-say (峻哥（owner）12-31): the owner listens at the round table with the speaker on, and a long answer read out
/// is slow. With `spoken` the Host is asked, on a line of its own at the end of what it is told, for a short spoken
/// answer first and the rest in a paragraph of its own that is only read. `call`: what the Host calls the owner
/// (`profile.call`); none: owner. The same for every program (agy, Claude Code, Codex…).
pub(crate) fn spoken_hint(call: Option<&str>) -> String {
    let who = match call.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => format!("{c}（owner）"),
        None => "owner ".to_string(),
    };
    format!("（{who}开着喇叭在听：先用一两句口语短句回答结论，30 字以内，能直接念出来，不要路径、代码、表格；细节另起一段写，那段只看不念。）")
}

/// The words `chat_say` sends on: as they were given; with `spoken`, [`spoken_hint`] as a line of its own after them.
/// No words (or none but spaces) are left as they are, for the refusal that has.
#[cfg(test)]
fn spoken_words(text: &Value, spoken: bool, call: Option<&str>) -> Value {
    hinted(text, &spoken.then(|| spoken_hint(call)).into_iter().collect::<Vec<_>>())
}

/// What every line for everyone says (say-all), and what finds it among a chat's words.
const ALL_MARK: &str = "对大家说的，在座的 Host 都收到了。";

/// say-all (峻哥（owner）12-31): a line said to everyone goes to every seat; each Host is told so, on a line of its own after
/// the words, and to answer only when it is about it and it can, briefly, and to leave it to another who is better for it.
/// `owner`: the owner said it, called `call` (`profile.call`; none: owner); else a Host did, which its source says.
pub(crate) fn all_hint(call: Option<&str>, owner: bool) -> String {
    let who = match (owner, call.map(str::trim).filter(|c| !c.is_empty())) {
        (false, _) => String::new(),
        (true, Some(c)) => format!("{c}（owner）"),
        (true, None) => " owner ".to_string(),
    };
    format!("（这句是{who}{ALL_MARK}和你有关、你能答才回，一两句就行；别人更合适就不回。）")
}

/// `text` with each of `hints` as a line of its own after it; no words (or none but spaces), as they are.
fn hinted(text: &Value, hints: &[String]) -> Value {
    match text.as_str() {
        Some(t) if !hints.is_empty() && !t.trim().is_empty() => json!(std::iter::once(t).chain(hints.iter().map(String::as_str)).collect::<Vec<_>>().join("\n")),
        _ => text.clone(),
    }
}

/// The words of a turn (`turns::split_source`'s) without the lines rApp put after them ([`all_hint`], [`spoken_hint`]),
/// and whether it was said to everyone.
pub(crate) fn bare_words(text: &str) -> (&str, bool) {
    let (mut words, mut all) = (text, false);
    while let Some((before, last)) = words.rsplit_once('\n') {
        let spoken = last.starts_with('（') && last.contains("开着喇叭在听：") && last.ends_with("那段只看不念。）");
        let to_all = last.starts_with("（这句是") && last.contains(ALL_MARK) && last.ends_with('）');
        if !spoken && !to_all {
            break;
        }
        all |= to_all;
        words = before;
    }
    (words, all)
}

/// When a line went, `sent_at` (Unix seconds by this clock), as the answer `r` of `chat_say` has it: `sent_at` by the clock
/// of the Host's device, whose chat's times are by that clock, and `sent_here` by this one. Whoever finds the line among
/// the turns by when it went compares those two (chat-agy-reply 12-30: a Host on a device whose clock is behind seemed to
/// answer before it was asked, and the round table waited for ever). Another device's clock is what its ping told
/// (`skew_ms`, `term_cmd::far::host_send`); not told, this one's.
fn stamp(r: &mut Value, sent_at: u64) {
    let skew = r["skew_ms"].as_i64().unwrap_or(0);
    r["sent_at"] = json!(sent_at.saturating_add_signed((skew as f64 / 1000.0).round() as i64));
    r["sent_here"] = json!(sent_at);
}

/// A line's number as the asker gave it (`trace`): letters, digits and `-`, at most 32; anything else, none.
pub(crate) fn trace_of(cmd: &Value) -> Option<&str> {
    cmd["trace"].as_str().filter(|t| !t.is_empty() && t.len() <= 32 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

/// `chat_say` in service.log, for every line however it ended: its number (`trace`, when it has one), its length, whose
/// Host, and how it went (round-table spec §5.6.1). Never the words.
fn note_say(state: &State, cmd: &Value, r: &Value) {
    let result = r["result"].as_str().unwrap_or(if r["ok"] == true { "sent" } else { "failed" });
    state.log.event(
        rapp_net::log::Lvl::Info,
        "chat_say",
        json!({"trace": trace_of(cmd), "len": cmd["text"].as_str().map_or(0, |t| t.chars().count()), "device": r["device"], "result": result, "error": r["error"]}),
    );
}

/// `chat_stop` (spec §9 rule 1): `{"device", "caller"?}`. Only while the Host is at work, with the keys its program stops
/// at (`plan::TOOLS`), as `rapp term send` sends keys: a question up by then is refused there (`asking`), never answered.
pub async fn stop(state: &Arc<State>, cmd: &Value, peer_pid: Option<u32>, left: impl std::future::Future<Output = ()>) -> Value {
    let dev = match target(state, cmd["device"].as_str(), false).await {
        Ok(d) => d,
        Err(e) => return e,
    };
    let row = match host_row(state, &dev).await {
        Ok(r) => r,
        Err(e) => return named(e, &dev),
    };
    let ps = Ps::of(&row);
    if !ps.as_ref().is_some_and(|p| p.state == "working") {
        return named(err("not working"), &dev);
    }
    let Some(keys) = crate::host::plan::tool(ps.as_ref().and_then(|p| p.app.as_deref())).and_then(|t| t.stop) else {
        return named(err("no stop"), &dev);
    };
    let mut send = json!({"cmd": "term_send", "term": row["id"], "text": "", "enter": keys.enter(), "keys": keys.keys(), "caller": cmd["caller"]});
    if !dev.local {
        send["device"] = json!(dev.id);
    }
    let r = crate::term_cmd::handle(state, &send, peer_pid, left).await;
    let r = if r["ok"] == true { json!({"ok": true, "term": row["id"], "name": row["name"]}) } else { r };
    named(r, &dev)
}

/// Whether a line may be asked to wait for the turn of the program `app` at work: one of the table (`plan::TOOLS`). Its
/// keys do it, or its way follows its own setting, which the Host's device reads (`plan::tool_for`); with none (Claude
/// Code) that device keeps the line for the end of the turn itself. An older device refuses it (`working`).
fn may_queue(app: Option<&str>) -> bool {
    crate::host::plan::tool(app).is_some()
}

/// `working` for a line asked to wait for the turn of a program with no way for it.
fn no_queue() -> Value {
    let mut v = err("working");
    v["no_queue"] = json!(true);
    v
}

/// `chat` from another device (a phone or tablet, by the hub): the IPC's commands, a paired key-trusted device only. What it
/// says is the owner's, so it goes to this device's Host only (`elsewhere` otherwise): the phone asks that device itself.
/// Every answer names its `act`.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &crate::state::Peer, op: rapp_net::msg::Op) -> anyhow::Result<()> {
    use tokio::io::AsyncWriteExt;
    let rapp_net::msg::Op::Chat { act, args } = op else { return Ok(()) };
    let mut r = match crate::diag::admitted(peer) {
        Ok(()) => answer(state, &act, &args, peer.name.as_deref().unwrap_or("?")).await,
        Err(d) => {
            state.log.event(rapp_net::log::Lvl::Warn, "chat_refused", crate::sharing::By::Remote(peer).fields(json!({"act": act, "reason": d})));
            err(d)
        }
    };
    r["act"] = json!(act);
    rapp_net::line::write_json(&mut s, &r).await?;
    s.shutdown().await?;
    Ok(())
}

/// The answer to another device's `chat` `act` with `args`; `by`: that device's name.
async fn answer(state: &Arc<State>, act: &str, args: &Value, by: &str) -> Value {
    let mut cmd = match args {
        Value::Object(_) => args.clone(),
        Value::Null => json!({}),
        _ => return err("usage"),
    };
    cmd["cmd"] = json!(format!("chat_{act}"));
    // Never a terminal's name: only the IPC's caller has one.
    if let Some(o) = cmd.as_object_mut() {
        o.remove("caller");
    }
    match act {
        "ls" | "log" | "seen" | "seat" => ipc(state, &cmd).await,
        // The metrics over the avatars (spec §10), as `rapp metric ls` lists them here: every Host's and the owner's.
        "metric_ls" => {
            cmd["cmd"] = json!("metric_ls");
            crate::metric::ipc(state, &cmd).await
        }
        // The round table's export for a phone (round-table iOS spec §8.2): read-only, from the home of this service's uid.
        "rt_index" | "rt_file" => {
            let Some(home) = state.rt_home.lock().unwrap().clone() else { return err("none") };
            let at = |k: &str, or: u64| if cmd[k].is_null() { Some(or) } else { cmd[k].as_u64() };
            if act == "rt_index" {
                return tokio::task::spawn_blocking(move || rt_export::index(&home)).await.unwrap_or_else(|_| err("none"));
            }
            let (Some(name), Some(from), Some(len)) = (cmd["name"].as_str().map(str::to_owned), at("from", 0), at("len", rt_export::CHUNK_MAX)) else {
                return err("usage");
            };
            tokio::task::spawn_blocking(move || rt_export::file(&home, &name, from, len)).await.unwrap_or_else(|_| err("none"))
        }
        // A line held for the end of the turn, taken back: for this device's Host only, as a line is said.
        "unsay" => match cmd["device"].as_str().map(|w| fetch::device(state, w)) {
            Some(Some(d)) if d.local => unsay(state, &cmd).await,
            Some(Some(_)) => err("elsewhere"),
            Some(None) => err("unknown device"),
            None => err("usage"),
        },
        "say" | "stop" => {
            let here = match cmd["device"].as_str() {
                None => None,
                Some(w) => fetch::device(state, w),
            };
            match here {
                Some(d) if d.local => {}
                Some(_) => return err("elsewhere"),
                None => return err(if cmd["device"].is_null() { "usage" } else { "unknown device" }),
            }
            let stay = std::future::pending::<()>();
            if act == "say" {
                say(state, &cmd, None, None, Some(crate::host::send::Owner::Paired(by)), stay).await
            } else {
                stop(state, &cmd, None, stay).await
            }
        }
        // Host onboarding from the owner's phone or tablet (rt-ios-onboard): what the round-table window runs as `rapp host
        // onboard show|start|again` and `rapp host face pick`, for a Host on any device. A paired device is the owner's, as
        // for `say`; through the IPC these still want the owner's token (`ipc::OWNER_ONLY`), which no Host has.
        // Boxed: its future is large (it gathers from other devices), and `answer` is awaited deep in a request's.
        "onboard_show" | "onboard_start" | "onboard_again" | "onboard_pick" => Box::pin(crate::host::onboard::paired(state, act, args, by)).await,
        _ => err("unknown cmd"),
    }
}

/// `v` with the device it is about.
fn named(mut v: Value, dev: &Dev) -> Value {
    (v["device"], v["device_name"]) = (json!(dev.id), json!(dev.name));
    v
}

async fn seen(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(word) = cmd["device"].as_str() else { return err("usage") };
    let Some(dev) = fetch::device(state, word) else { return err("unknown device") };
    let at = now();
    match edit(state, |s| Ok(s.see(&dev.id, at))).await {
        Ok(_) => ok(json!({"device": dev.id, "at": at})),
        Err(e) => err(&e),
    }
}

async fn seat(state: &Arc<State>, cmd: &Value) -> Value {
    let dev_of = |w: &Value| w.as_str().map(|w| fetch::device(state, w).map_or_else(|| w.to_string(), |d| d.id));
    let r = match cmd["op"].as_str().unwrap_or("ls") {
        "ls" => Ok(load(state).await),
        "set" => {
            let order: Vec<String> = cmd["order"].as_array().into_iter().flatten().filter_map(&dev_of).collect();
            if order.is_empty() {
                return err("usage");
            }
            edit(state, |s| s.set(&order)).await
        }
        "first" => {
            let Some(n) = cmd["first"].as_u64() else { return err("usage") };
            edit(state, |s| s.set_first(n as usize)).await
        }
        op @ ("rm" | "honor" | "lead") => {
            let Some(d) = dev_of(&cmd["device"]) else { return err("usage") };
            edit(state, |s| match op {
                "rm" => s.remove(&d),
                "honor" => s.set_honor(&d),
                _ => s.set_lead(&d),
            })
            .await
        }
        _ => return err("usage"),
    };
    match r {
        Ok((s, at)) => {
            let (s, _) = s.ordered();
            let names: Vec<Value> = s.seats.iter().map(|id| json!({"device": id, "name": fetch::devices(state).into_iter().find(|d| &d.id == id).map(|d| d.name).or_else(|| s.names.get(id).map(|n| n.1.clone()).filter(|n| !n.is_empty())), "joined": s.joined.get(id)})).collect();
            ok(json!({"seats": names, "honor": s.honor(), "lead": s.lead(), "gone": s.gone, "first": s.first(), "where": at.as_str()}))
        }
        Err(e) => err(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::turns::{NewWhy, Turn};
    use super::*;

    fn t(at: u64) -> Row {
        Row::Turn(Box::new(Turn { at, who: Who::Me, text: Some(format!("{at}")), answer: None, asked: vec![], key: "k".into() }))
    }

    #[test]
    fn only_a_tool_that_can_wait_for_the_turn_is_asked_to() {
        assert!(may_queue(Some("codex")));
        assert!(may_queue(Some(crate::host::plan::AGY)), "its device reads its setting");
        assert!(may_queue(Some("claude-code")), "its device keeps the line for the end of the turn");
        assert!(!may_queue(Some("opencode")));
        assert!(!may_queue(None));
        assert_eq!((no_queue()["error"].clone(), no_queue()["no_queue"].clone()), (json!("working"), json!(true)));
    }

    fn said(at: u64, who: Who, answer: &str) -> Row {
        let answer = Some(turns::Answer { at: at + 1, state: "done".into(), text: answer.into(), cut: false, seq: 1 });
        Row::Turn(Box::new(Turn { at, who, text: Some("x".into()), answer, asked: vec![], key: "k".into() }))
    }

    fn found(rows: Vec<Row>) -> Found {
        let row = json!({"id": "term:pty:h", "name": "森·太一", "ps": {"state": "idle", "seq": 1}});
        Found { dev: Dev { id: "d1".into(), name: "Taichi".into(), local: true }, row: Ok(Some(row)), rows, old: false }
    }

    #[test]
    fn an_offline_or_slow_device_is_not_waited_for() {
        let asked = |row: Result<Option<Value>, String>, ms| Asked { found: Found { row, ..found(vec![]) }, ms };
        assert_eq!(wait_for(None), WAIT_NEW, "never asked: the first wait is the longer one");
        assert_eq!(wait_for(Some(&asked(Ok(Some(json!({}))), 20))), WAIT_NEW);
        assert_eq!(wait_for(Some(&asked(Ok(None), 20))), WAIT_NEW, "no Host there is an answer");
        assert_eq!(wait_for(Some(&asked(Ok(Some(json!({}))), 900))), Duration::ZERO, "too slow to make it");
        assert_eq!(wait_for(Some(&asked(Err("offline".into()), 5))), Duration::ZERO);
    }

    #[test]
    fn what_was_said_long_ago_is_not_shown_as_on_duty() {
        let dev = Dev { id: "d1".into(), name: "Taichi".into(), local: false };
        let on = Asked { found: found(vec![]), ms: 30 };
        let (f, at) = shown(dev.clone(), Some((Instant::now(), on.clone())));
        assert!(matches!(f.row, Ok(Some(_))) && at.is_some_and(|a| a.1 == 30));
        let (f, at) = shown(dev.clone(), Some((Instant::now() - LIVE, on)));
        assert_eq!((f.row, at), (Err(SLOW.to_string()), None));
        let off = Asked { found: Found { row: Err("offline".into()), ..found(vec![]) }, ms: 5 };
        let (f, at) = shown(dev.clone(), Some((Instant::now() - LIVE * 4, off)));
        assert_eq!(f.row, Err("offline".to_string()), "offline stays offline however old");
        assert!(at.is_some());
        assert_eq!(shown(dev, None).0.row, Err(SLOW.to_string()));
    }

    #[test]
    fn only_what_waits_for_the_owner_is_news() {
        // 东家 12-25: an answer is no news; another Host's line is a faint line only, its answer not the seat's line.
        let xiaobu = Who::Term { device: Some(String::new()), label: "Xiaobu 小布".into(), num: String::new() };
        let f = found(vec![said(10, Who::Me, "收到，在改。"), said(20, xiaobu, "文件在 Mac 上。")]);
        let devs = vec![Dev { id: "d1".into(), name: "Taichi".into(), local: true }, Dev { id: "183996212".into(), name: "Xiaobu".into(), local: false }];
        let s = Seats { seats: vec!["d1".into()], ..Default::default() };
        let v = entry(&f, Some(0), &s, &json!({}), &[], &devs);
        assert_eq!((v["status"].clone(), v["unseen"].clone(), v["asks"].clone()), (json!("idle"), json!(1), json!(0)), "{v}");
        assert_eq!(v["last"]["text"], "收到，在改。");
        assert_eq!((v["from_host"]["device"].clone(), v["from_host"]["label"].clone()), (json!("183996212"), json!("Xiaobu 小布")));
        // What it waits for the owner to decide lights it.
        let ask = json!({"t": "emit", "id": "d1", "session": "term:pty:h", "level": "ask", "key": "pr", "text": "合吗？"});
        let v = entry(&f, Some(0), &s, &json!({}), std::slice::from_ref(&ask), &devs);
        assert_eq!((v["status"].clone(), v["asks"].clone()), (json!("news"), json!(1)));
        // Taken back: not.
        let clear = json!({"t": "emit", "id": "d1", "session": "term:pty:h", "level": "clear", "key": "pr"});
        assert_eq!(entry(&f, Some(0), &s, &json!({}), &[clear, ask], &devs)["status"], "idle");
        // Only Hosts' lines: no seat line; a device not known by that name: no device for the faint line.
        let f = found(vec![said(30, Who::Term { device: Some(String::new()), label: "Elsewhere 阿远".into(), num: String::new() }, "好")]);
        let v = entry(&f, Some(0), &s, &json!({}), &[], &devs);
        assert_eq!((v["last"].clone(), v["from_host"]["device"].clone(), v["unseen"].clone()), (Value::Null, json!(""), json!(0)));
    }

    /// rt-docs: what the Host handed the owner and the owner has not opened, as its device's row has it; none, no key.
    #[test]
    fn the_hosts_papers_come_as_its_device_has_them() {
        let devs = vec![Dev { id: "d1".into(), name: "Taichi".into(), local: true }];
        let s = Seats { seats: vec!["d1".into()], ..Default::default() };
        let docs = json!({"unseen": 1, "items": [{"addr": "rapp://d1/term:pty:h/w/a.md", "path": "/w/a.md", "name": "a.md", "at": 1}]});
        let mut f = found(vec![]);
        if let Ok(Some(row)) = &mut f.row {
            row["docs"] = docs.clone();
        }
        assert_eq!(entry(&f, Some(0), &s, &json!({}), &[], &devs)["docs"], docs);
        assert!(entry(&found(vec![]), Some(0), &s, &json!({}), &[], &devs).get("docs").is_none());
        let off = Found { row: Err("offline".into()), ..found(vec![]) };
        assert!(entry(&off, Some(0), &s, &json!({}), &[], &devs).get("docs").is_none());
    }

    /// chat-agy-reply 12-30: a line said to a Host whose device's clock is behind this one's. When it went, by that clock,
    /// finds it among the Host's turns and has its answer after it; by this clock it was never there, and the round table
    /// waited for its answer for ever.
    #[test]
    fn when_a_line_went_is_by_the_clock_of_the_hosts_device() {
        // Sent at 1000 here; that device is 40.4 s behind: it took the line at 961 by its clock, and answered at 975.
        let rows = vec![json!({"kind": "turn", "at": 961, "who": {"kind": "me"}, "text": "翻译一下", "answer": {"at": 975, "text": "好"}})];
        let mut r = json!({"ok": true, "skew_ms": -40_400});
        stamp(&mut r, 1000);
        assert_eq!((&r["sent_at"], &r["sent_here"]), (&json!(960), &json!(1000)));
        let at = r["sent_at"].as_u64().unwrap();
        assert_eq!(deliver::read_at(&rows, "翻译一下", at), Some(961));
        assert!(rows[0]["answer"]["at"].as_u64().unwrap() >= at);
        assert_eq!(deliver::read_at(&rows, "翻译一下", 1000), None, "by this clock it never went in");
        // Ahead of this one: later.
        let mut r = json!({"ok": true, "skew_ms": 13_468});
        stamp(&mut r, 1000);
        assert_eq!(r["sent_at"], 1013);
        // This device's Host, or a device that told no clock: this one's.
        let mut r = json!({"ok": true});
        stamp(&mut r, 1000);
        assert_eq!((&r["sent_at"], &r["sent_here"]), (&json!(1000), &json!(1000)));
    }

    /// host-face spec §8.1: each Host with a card has `face`, never the pictures themselves.
    #[test]
    fn each_host_with_a_card_has_its_face() {
        let card = json!({"v": 1, "id": "hf-abcdefgh", "device": "591813612", "status": "sealed", "version": 1, "color": "#7B4FB0",
            "sheets": {"face": {"sha256": "ab"}}, "names": [{"name": "托尼 A"}]});
        let cards = json!({"v": 1, "cards": {"hf-abcdefgh": card}});
        let mut hosts = vec![json!({"device": "591813612"}), json!({"device": "183996212"})];
        with_faces(&mut hosts, &cards, &Value::Null);
        assert_eq!(hosts[0]["face"], json!({"id": "hf-abcdefgh", "status": "sealed", "version": 1, "color": "#7B4FB0", "face_sha256": "ab", "ready": true,
            "get": "rapp host face get 591813612", "voice": "none"}));
        assert!(hosts[1].get("face").is_none(), "no card, no face");
        with_faces(&mut hosts, &Value::Null, &Value::Null);
    }

    /// onboard spec §7 (T11): each face says how far its voice (on its card) is, and its onboarding only once it was
    /// started; with no card, only the two once started, and none otherwise.
    #[test]
    fn chat_ls_voice_and_onboard() {
        let card = |id: &str, device: &str, status: &str| json!({"v": 1, "id": id, "device": device, "status": status, "version": 1, "color": "#7B4FB0", "names": [{"name": "x"}]});
        let cards = json!({"v": 1,
            "cards": {"hf-aaaaaaaa": card("hf-aaaaaaaa", "111111111", "candidates"), "hf-bbbbbbbb": card("hf-bbbbbbbb", "222222222", "sealed"), "hf-cccccccc": card("hf-cccccccc", "333333333", "draft")}});
        let mut cards = cards;
        cards["cards"]["hf-bbbbbbbb"]["voice"] = json!({"sha256": "s", "mime": "audio/wav", "size": 9, "at": "2026-12-31T10:00:00+09:00", "by": "owner"});
        cards["cards"]["hf-bbbbbbbb"]["voice_round"] = json!({"version": 1, "candidates": [{"n": 1, "sha256": "s"}], "picked": {"n": 1, "sha256": "s", "at": "2026-12-31T10:00:00+09:00"}});
        cards["cards"]["hf-cccccccc"]["voice_round"] = json!({"version": 1, "candidates": [{"n": 1, "sha256": "t"}], "picked": null});
        let tasks = json!({"v": 1, "tasks": {
            "111111111": {"state": "sent", "want": ["face", "voice"]},
            "222222222": {"state": "sent", "want": ["voice"]},
            "444444444": {"state": "queued", "want": ["face", "voice"]}}});
        let mut hosts: Vec<Value> = ["111111111", "222222222", "333333333", "444444444", "555555555"].iter().map(|d| json!({"device": d})).collect();
        with_faces(&mut hosts, &cards, &tasks);
        assert_eq!((hosts[0]["face"]["voice"].clone(), hosts[0]["face"]["onboard"].clone()), (json!("none"), json!("waiting_owner")), "{}", hosts[0]);
        assert_eq!((hosts[1]["face"]["voice"].clone(), hosts[1]["face"]["onboard"].clone(), hosts[1]["face"]["status"].clone()), (json!("picked"), json!("done"), json!("sealed")));
        assert_eq!((hosts[2]["face"]["voice"].clone(), hosts[2]["face"].get("onboard")), (json!("candidates"), None), "a voice, never started");
        assert_eq!(hosts[3]["face"], json!({"voice": "none", "onboard": "queued"}), "started, nothing come yet");
        assert!(hosts[4].get("face").is_none(), "neither");
        let mut hosts = vec![json!({"device": "111111111"})];
        with_faces(&mut hosts, &cards, &Value::Null);
        assert!(hosts[0]["face"].get("onboard").is_none(), "never started: no onboard");
    }

    #[test]
    fn log_joins_ended_host_records() {
        let rows = joined(vec![(0, vec![t(1), t(2)]), (0, vec![]), (0, vec![t(5)])]);
        assert_eq!(rows, vec![t(1), t(2), Row::New { at: 5, why: NewWhy::Terminal }, t(5)]);
        let (last, more) = last_turns(rows.clone(), 1);
        assert_eq!((last, more), (vec![t(5)], true));
        let (last, more) = last_turns(rows.clone(), 2);
        assert_eq!((last, more), (vec![t(2), Row::New { at: 5, why: NewWhy::Terminal }, t(5)], true));
        assert!(!last_turns(rows, 9).1);
    }
    /// The chat shows the lines held for the end of the turn (round-table spec §9): those that wait, and for a day those that
    /// went nowhere; never one of the typing queue.
    #[test]
    fn held_rows_are_the_held_lines_of_the_queue() {
        let now = 100 * 60 * 60 * 1000;
        let look = json!({"ok": true,
            "queue": [{"id": 3, "text": "排着的", "at": 5000, "held": true}, {"id": 4, "text": "打字时来的", "at": 6000, "held": false}],
            "done": [
                {"id": 2, "text": "重启了", "at": 1000, "ended": now - 1000, "result": "restarted", "held": true},
                {"id": 1, "text": "送了", "at": 900, "ended": now - 2000, "result": "sent", "held": true},
                {"id": 0, "text": "昨天的", "at": 1, "ended": now - HELD_SHOWN_MS, "result": "expired", "held": true},
                {"id": 9, "text": "没排", "at": 1, "ended": now, "result": "sent"}]});
        let rows = held_rows(&look, now);
        assert_eq!(rows, [
            json!({"id": 3, "text": "排着的", "at": 5, "state": "waiting"}),
            json!({"id": 2, "text": "重启了", "at": 1, "ended": (now - 1000) / 1000, "state": "void", "why": "restarted"}),
            json!({"id": 1, "text": "送了", "at": 0, "ended": (now - 2000) / 1000, "state": "sent", "why": "sent"}),
        ]);
        assert!(held_rows(&json!({"ok": false, "error": "old version"}), now).is_empty(), "an older device tells none");
    }


    /// rt-voice-lost: every line said is noted by its number with its length and how it went, never its words; however it
    /// ended (here: no Host on the device).
    #[tokio::test]
    async fn a_line_said_is_noted_by_its_number_never_its_words() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = d.svc.state.clone();
        let id = crate::term_cmd::tests::ID;
        let r = say(&state, &json!({"device": id, "text": "zq秘密的话", "trace": "v00aa11bb"}), None, None, None, std::future::pending::<()>()).await;
        assert_eq!(r["ok"], false, "{r}");
        let log = d.service_log();
        assert!(!log.contains("zq秘密的话"), "{log}");
        let said: Vec<Value> = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|l| l["ev"] == "chat_say").collect();
        assert_eq!(said.len(), 1, "{log}");
        assert_eq!((&said[0]["trace"], &said[0]["len"], &said[0]["result"], &said[0]["device"]), (&json!("v00aa11bb"), &json!(6), &json!("failed"), &json!(id)));
        // A number that is not one is left out; the line is still noted.
        say(&state, &json!({"device": id, "text": "x", "trace": "v 1\n"}), None, None, None, std::future::pending::<()>()).await;
        let log = d.service_log();
        let last = log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).rfind(|l| l["ev"] == "chat_say").unwrap();
        assert_eq!(last["trace"], Value::Null);
    }

    /// spoken-say: with `spoken` the words end with the hint, on a line of its own, before the source; without, they are
    /// as they were given, to the letter.
    #[test]
    fn spoken_words_end_with_the_hint_on_a_line_of_their_own() {
        let hint = spoken_hint(Some("峻哥"));
        assert!(hint.starts_with("（峻哥（owner）开着喇叭在听：") && hint.ends_with("那段只看不念。）"), "{hint}");
        assert!(!hint.contains("东家"), "{hint}");
        assert!(spoken_hint(None).starts_with("（owner 开着喇叭在听："));
        assert_eq!(spoken_hint(Some("  ")), spoken_hint(None));
        assert_eq!(spoken_words(&json!("今天几号"), true, Some("峻哥")), json!(format!("今天几号\n{hint}")));
        assert_eq!(spoken_words(&json!("今天几号"), false, Some("峻哥")), json!("今天几号"));
        for none in [json!(""), json!("  "), Value::Null] {
            assert_eq!(spoken_words(&none, true, None), none);
        }
        // The source still goes at the very end, where the chat finds it.
        let line = crate::host::send::line(spoken_words(&json!("今天几号"), true, None).as_str().unwrap(), &crate::host::send::From::Desk { device: "Brece M4".into() }, None).unwrap();
        assert_eq!(turns::split_source(&line), (format!("今天几号\n{}", spoken_hint(None)).as_str(), Some(Who::Me)));
    }

    /// spoken-say: what the Host's terminal is given, through `chat_say` as the round table says it, for a Host in agy,
    /// Claude Code or Codex alike: the hint at the end with `spoken`, the words to the letter without; the answer says so.
    #[tokio::test]
    async fn the_host_gets_the_hint_whatever_its_program() {
        const HOST: &str = "term:pty:00000000000000bb";
        for app in ["agy", "claude", "codex"] {
            let d = crate::term_cmd::tests::dev(move |_| {
                Some(json!({"ok": true, "busy": false, "terms": [{"id": HOST, "name": "老布", "host_agent": true, "ps": {"state": "idle", "app": app, "seq": 1}}]}))
            })
            .await;
            let state = d.svc.state.clone();
            state.own_name.name.set("Brece M4");
            let id = crate::term_cmd::tests::ID;
            let owner = Some(crate::host::send::Owner::Desk);
            let mut got = vec![];
            for spoken in [true, false] {
                let r = say(&state, &json!({"device": id, "text": "今天几号", "spoken": spoken}), None, None, owner, std::future::pending::<()>()).await;
                assert_eq!(r.get("spoken"), spoken.then_some(&json!(true)), "{app}: {r}");
                let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
                got.push(all.last().and_then(|l| l.text.clone()).unwrap_or_default());
            }
            let hint = spoken_hint(None);
            assert_eq!(got, [format!("今天几号\n{hint}（东家在 Brece M4 的圆桌说）"), "今天几号（东家在 Brece M4 的圆桌说）".to_string()], "{app}");
        }
    }

    /// spoken-say from the phone's round table (the rt bridge's `say`, by the hub as `chat say`): the same line, made in
    /// the same place, at the end of the owner's words, which have no source.
    #[tokio::test]
    async fn a_phone_says_spoken_and_the_host_gets_the_same_hint() {
        const HOST: &str = "term:pty:00000000000000bb";
        let d = crate::term_cmd::tests::dev(|_| {
            Some(json!({"ok": true, "busy": false, "terms": [{"id": HOST, "name": "老布", "host_agent": true, "ps": {"state": "idle", "app": "claude", "seq": 1}}]}))
        })
        .await;
        let state = d.svc.state.clone();
        let id = crate::term_cmd::tests::ID;
        let r = answer(&state, "say", &json!({"device": id, "text": "几点了", "spoken": true}), "iPhone").await;
        assert_eq!(r["spoken"], true, "{r}");
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        assert_eq!(all.last().and_then(|l| l.text.clone()), Some(format!("几点了\n{}", spoken_hint(None))));
        let r = answer(&state, "say", &json!({"device": id, "text": "几点了"}), "iPhone").await;
        assert!(r.get("spoken").is_none(), "{r}");
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        assert_eq!(all.last().and_then(|l| l.text.as_deref()), Some("几点了"));
    }

    /// say-all: the line for everyone goes on a line of its own after the words, before the spoken one; the owner by their
    /// call (never 东家), a Host saying it to everyone by nobody; [`bare_words`] gives the words back, and says it was.
    #[test]
    fn the_line_for_everyone_goes_after_the_words_and_before_the_spoken_one() {
        let all = all_hint(Some("峻哥"), true);
        assert!(all.starts_with("（这句是峻哥（owner）对大家说的，在座的 Host 都收到了。") && all.ends_with("别人更合适就不回。）"), "{all}");
        assert!(!all.contains("东家"), "{all}");
        assert!(all_hint(None, true).starts_with("（这句是 owner 对大家说的，"));
        assert_eq!(all_hint(Some("峻哥"), false), "（这句是对大家说的，在座的 Host 都收到了。和你有关、你能答才回，一两句就行；别人更合适就不回。）");
        let spoken = spoken_hint(Some("峻哥"));
        assert_eq!(hinted(&json!("大家好"), std::slice::from_ref(&all)), json!(format!("大家好\n{all}")));
        assert_eq!(hinted(&json!("大家好"), &[all.clone(), spoken.clone()]), json!(format!("大家好\n{all}\n{spoken}")));
        assert_eq!(hinted(&json!("大家好"), &[]), json!("大家好"));
        assert_eq!(hinted(&json!(" "), std::slice::from_ref(&all)), json!(" "));
        assert_eq!(bare_words(&format!("大家好\n{all}\n{spoken}")), ("大家好", true));
        assert_eq!(bare_words(&format!("大家好\n{all}")), ("大家好", true));
        assert_eq!(bare_words(&format!("几点了\n{spoken}")), ("几点了", false));
        assert_eq!(bare_words("第一行\n第二行"), ("第一行\n第二行", false));
    }

    /// The seats of the test device `d`, as the round table set them (no center service: this device's file).
    fn seat(d: &crate::term_cmd::tests::Dev, seats: &[&str]) {
        std::fs::write(seats_file(&d.svc.state), json!({"v": 1, "seats": seats}).to_string()).unwrap();
    }

    /// say-all (峻哥（owner）12-31): `chat_say {all}` goes to every seat, each as a line to one goes, with the line for
    /// everyone; a seat whose device is offline says so and does not stop the rest; the answer has each one's.
    #[tokio::test]
    async fn all_goes_to_every_seat_and_one_offline_does_not_stop_the_rest() {
        use crate::term_cmd::tests::{ID, OTHER};
        const HOST: &str = "term:pty:00000000000000bb";
        let d = crate::term_cmd::tests::dev(|_| {
            Some(json!({"ok": true, "busy": false, "terms": [{"id": HOST, "name": "老布", "host_agent": true, "ps": {"state": "idle", "app": "claude", "seq": 1}}]}))
        })
        .await;
        let state = d.svc.state.clone();
        state.own_name.name.set("Brece M4");
        seat(&d, &[OTHER, ID]);
        let owner = Some(crate::host::send::Owner::Desk);
        let r = say(&state, &json!({"all": true, "text": "大家好", "spoken": true}), None, None, owner, std::future::pending::<()>()).await;
        assert_eq!((r["all"].clone(), r["spoken"].clone()), (json!(true), json!(true)), "{r}");
        let to = r["to"].as_array().unwrap();
        assert_eq!(to.iter().map(|t| t["device"].as_str().unwrap()).collect::<Vec<_>>(), [OTHER, ID], "in the order they sit: {r}");
        // Mac-B cannot be reached; this device's Host was still given it (the test has no Host component: refused there,
        // after the words are in the audit, as a line to one is).
        assert!(to[0]["ok"] == false && to[0]["error"].is_string(), "{r}");
        assert_eq!(to[0]["device_name"], "Mac-B", "{r}");
        assert_eq!((to[1]["device_name"].clone(), to[1]["all"].clone(), to[1]["spoken"].clone()), (json!("Mac-A"), json!(true), json!(true)), "{r}");
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        let said = all.last().and_then(|l| l.text.clone()).unwrap_or_default();
        assert_eq!(said, format!("大家好\n{}\n{}（东家在 Brece M4 的圆桌说）", all_hint(None, true), spoken_hint(None)));
        // Nobody seated there: nothing went, and why.
        seat(&d, &[OTHER]);
        let r = say(&state, &json!({"all": true, "text": "大家好"}), None, None, owner, std::future::pending::<()>()).await;
        assert_eq!((r["ok"].clone(), r["result"].clone(), r["all"].clone(), r["error"].clone()), (json!(false), json!("failed"), json!(true), json!("not sent")), "{r}");
        assert_eq!(r["to"].as_array().map(Vec::len), Some(1), "{r}");
        seat(&d, &[]);
        let r = say(&state, &json!({"all": true, "text": "大家好"}), None, None, owner, std::future::pending::<()>()).await;
        assert_eq!((r["error"].clone(), r["all"].clone()), (json!("no seats"), json!(true)), "{r}");
    }

    /// say-all: sent when any went (or may have: `unsure`), each one's answer as it came, in its order; the Host that said
    /// it, refused its own words, is not among them; none went: `not sent`.
    #[test]
    fn all_is_sent_when_any_went() {
        let one = |d: &str, result: &str, error: Option<&str>| json!({"ok": result != "failed", "device": d, "result": result, "error": error});
        let v = all_answer(vec![one("a", "failed", Some("offline")), one("b", "sent", None), one("c", "held", None)], false);
        assert_eq!((v["ok"].clone(), v["result"].clone(), v["all"].clone()), (json!(true), json!("sent"), json!(true)));
        assert_eq!(v["to"].as_array().unwrap().iter().map(|t| t["device"].clone()).collect::<Vec<_>>(), [json!("a"), json!("b"), json!("c")]);
        assert!(v.get("spoken").is_none());
        assert_eq!(all_answer(vec![one("a", "unsure", Some("unsure"))], true)["spoken"], true);
        assert_eq!(all_answer(vec![one("a", "unsure", Some("unsure"))], false)["ok"], true);
        let none = all_answer(vec![one("a", "failed", Some("offline")), one("b", "failed", Some(crate::host::send::SELF))], false);
        assert_eq!((none["ok"].clone(), none["error"].clone(), none["result"].clone()), (json!(false), json!("not sent"), json!("failed")));
        assert_eq!(none["to"].as_array().map(Vec::len), Some(1), "its own words are not among them: {none}");
    }

    /// say-all: without `all` a line with no device goes to whoever takes up what is said to everyone, to the letter, as
    /// before; the answer has no `all`.
    #[tokio::test]
    async fn without_all_a_line_goes_to_the_lead_as_before() {
        use crate::term_cmd::tests::{ID, OTHER};
        const HOST: &str = "term:pty:00000000000000bb";
        let d = crate::term_cmd::tests::dev(|_| {
            Some(json!({"ok": true, "busy": false, "terms": [{"id": HOST, "name": "老布", "host_agent": true, "ps": {"state": "idle", "app": "claude", "seq": 1}}]}))
        })
        .await;
        let state = d.svc.state.clone();
        state.own_name.name.set("Brece M4");
        seat(&d, &[ID, OTHER]);
        let r = say(&state, &json!({"text": "大家好"}), None, None, Some(crate::host::send::Owner::Desk), std::future::pending::<()>()).await;
        assert_eq!(r["device"], ID, "{r}");
        assert!(r.get("all").is_none() && r.get("to").is_none(), "{r}");
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        assert_eq!(all.last().and_then(|l| l.text.as_deref()), Some("大家好（东家在 Brece M4 的圆桌说）"));
    }

    /// say-all from the phone's round table: it says the line to each Host's own device by the hub, with `all`; that device
    /// adds the same line, in the same place, and tells it back.
    #[tokio::test]
    async fn a_phone_says_to_everyone_and_each_device_adds_the_same_line() {
        const HOST: &str = "term:pty:00000000000000bb";
        let d = crate::term_cmd::tests::dev(|_| {
            Some(json!({"ok": true, "busy": false, "terms": [{"id": HOST, "name": "老布", "host_agent": true, "ps": {"state": "idle", "app": "claude", "seq": 1}}]}))
        })
        .await;
        let state = d.svc.state.clone();
        let id = crate::term_cmd::tests::ID;
        let r = answer(&state, "say", &json!({"device": id, "text": "大家好", "all": true}), "iPhone").await;
        assert_eq!((r["device"].clone(), r["all"].clone()), (json!(id), json!(true)), "{r}");
        let all = rapp_net::audit::read(d.dir.path(), 1, chrono::Local::now().date_naive());
        assert_eq!(all.last().and_then(|l| l.text.clone()), Some(format!("大家好\n{}", all_hint(None, true))));
        // No device: the phone asks each device itself.
        assert_eq!(answer(&state, "say", &json!({"device": null, "text": "大家好", "all": true}), "iPhone").await["error"], "usage");
    }

    /// From a phone by the hub (spec §7, §10): the metrics as `rapp metric ls` has them here, and a held line taken back
    /// on this device only.
    #[tokio::test]
    async fn a_phone_asks_for_the_metrics_and_takes_a_line_back() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = d.svc.state.clone();
        let r = answer(&state, "metric_ls", &Value::Null, "iPhone").await;
        assert_eq!(r["ok"], true, "{r}");
        assert!(r["metrics"].is_array() && r["pick"].is_object(), "{r}");
        let id = crate::term_cmd::tests::ID;
        let r = answer(&state, "unsay", &json!({"device": id, "held_id": 9}), "iPhone").await;
        assert_eq!((&r["error"], &r["device"]), (&json!("not queued"), &json!(id)), "{r}");
        assert_eq!(answer(&state, "unsay", &json!({"held_id": 9}), "iPhone").await, err("usage"));
        assert_eq!(answer(&state, "unsay", &json!({"device": "nope", "held_id": 9}), "iPhone").await, err("unknown device"));
    }

    /// The round table's export for a phone (round-table iOS spec §8.2): read from the home the state names, never the
    /// real one.
    #[tokio::test]
    async fn a_phone_asks_for_the_round_tables_export() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = d.svc.state.clone();
        assert_eq!(answer(&state, "rt_index", &Value::Null, "iPhone").await, err("none"), "no home set in tests");
        let home = tempfile::tempdir().unwrap();
        *state.rt_home.lock().unwrap() = Some(home.path().into());
        assert_eq!(answer(&state, "rt_index", &Value::Null, "iPhone").await, err("none"));
        let files = home.path().join(".rapp-roundtable/export/files");
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(home.path().join(".rapp-roundtable/export/index.json"), r#"{"v":1}"#).unwrap();
        assert_eq!(answer(&state, "rt_index", &Value::Null, "iPhone").await, json!({"ok": true, "index": {"v": 1}}));
        let name = format!("{}.png", "a".repeat(64));
        std::fs::write(files.join(&name), "abcdef").unwrap();
        let r = answer(&state, "rt_file", &json!({"name": name, "from": 2, "len": 3}), "iPhone").await;
        assert_eq!(r, json!({"ok": true, "data": data_encoding::BASE64.encode(b"cde"), "size": 6}));
        // From the start, all of it, when neither is given.
        let r = answer(&state, "rt_file", &json!({"name": name}), "iPhone").await;
        assert_eq!(r["data"], data_encoding::BASE64.encode(b"abcdef"));
        assert_eq!(answer(&state, "rt_file", &Value::Null, "iPhone").await, err("usage"));
        assert_eq!(answer(&state, "rt_file", &json!({"name": name, "from": -1}), "iPhone").await, err("usage"));
    }

}
