//! `rapp auth` (auth spec): hands another device a pack with which its programs go through the key vault on this computer,
//! and shares the vault's ports with that device alone. The vault itself is another program; nothing of it is read here.
//!
//! The text of a pack holds the pass. It goes into the pack's own files and into the reply to the device it is for, and into
//! no log line and no error.

mod log;
mod recv;
mod store;

pub use recv::get;

use crate::forward::{admit, connect_local, local_addrs, Caller};
use crate::shares::LetIn;
use crate::sharing::{let_in, let_out, By};
use crate::state::{Peer, State};
use rapp_conn::Pipe;
use rapp_net::auth_pack;
use rapp_net::line::{err, ok, write_json, MAX_LINE};
use rapp_net::log::{clean_name, Lvl};
use rapp_wire::Fp;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use store::{Files, Pack};
use tokio::io::AsyncWriteExt;

/// How often packs that ran out are looked for.
const SWEEP: Duration = Duration::from_secs(15);
/// How long a vault port has to accept.
const PORT_WAIT: Duration = Duration::from_secs(1);
/// How long a pack may be good for, in seconds.
const TIMES: std::ops::RangeInclusive<u64> = 60..=90 * 86_400;
/// The lines `auth_log` gives.
const LOG_LINES: usize = 50;
/// What a device without a pack is told, whatever the reason.
const NO_PASS: &str = "no pass";

/// One change of `local/auth` at a time.
#[derive(Default)]
pub struct Auth(Mutex<()>);

impl Auth {
    fn lock(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn root(state: &State) -> PathBuf {
    state.home.join("auth")
}

/// This device's ID and name.
fn own(state: &State) -> (String, String) {
    let cfg = state.cfg.lock().unwrap();
    (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
}

fn note(state: &State, what: &str, name: &str, fp: Option<&Fp>) {
    if let Err(e) = log::add(&root(state), now(), what, name, fp) {
        state.log.event(Lvl::Warn, "auth_log_failed", json!({"err": format!("{e:#}")}));
    }
}

/// How a device is written down: the name it gave, or the start of its fingerprint.
fn shown(name: &str, fp: &Fp) -> String {
    let name = clean_name(name);
    if name.is_empty() { fp.short() } else { name }
}

fn failed(e: anyhow::Error) -> String {
    format!("{e:#}")
}

// ---- give ----

/// IPC `auth_give` `{"to","env","ca"?,"keys"?,"secs"}`. Everything is checked before anything is shared or written.
pub async fn give(state: &Arc<State>, cmd: &Value) -> Value {
    give_to(state, cmd).await.map_or_else(
        |e| {
            let mut v = err(&e);
            if e.starts_with("unknown device: ") {
                let names: Vec<String> = state.paired.list().iter().map(|(fp, name)| shown(&crate::pipe::paired_name(state, fp).unwrap_or_else(|| name.clone()), fp)).collect();
                v["known"] = json!(names);
            }
            v
        },
        ok,
    )
}

async fn give_to(state: &Arc<State>, cmd: &Value) -> Result<Value, String> {
    let text = |k: &str| cmd[k].as_str().map(str::to_string);
    let files = Files { env: text("env").ok_or("bad env: 0: 没有内容")?, ca: text("ca"), keys: text("keys") };
    let secs = cmd["secs"].as_u64().filter(|s| TIMES.contains(s)).ok_or("bad time")?;
    let ports = checked(&files)?;
    let who = find(state, cmd["to"].as_str().unwrap_or(""))?;
    for &port in &ports {
        if connect_local(&local_addrs(port), PORT_WAIT).await.is_none() {
            return Err(format!("not listening: {port}"));
        }
        // The way to the vault is plain text, so it must not leave this computer.
        if any_accepts(rapp_net::addr::outside_addrs(port)).await {
            return Err(format!("exposed: {port}"));
        }
    }

    let auth = root(state);
    let _one = state.auth.lock();
    let packs = store::list(&auth);
    let (own_id, own_name) = own(state);
    let old = packs.iter().find(|p| p.fp == who.as_ref().map(|w| w.0));
    let mut pack = Pack { dir: String::new(), fp: None, name: own_name, given: now(), until: now() + secs, ports, fetched: None, expired: false };
    let mut numbers = Vec::new();
    match &who {
        None => pack.dir = old.map_or(own_id, |p| p.dir.clone()),
        Some((fp, name)) => {
            pack.dir = old.map_or_else(|| store::dir_for(&packs, &own_id, fp, state.paired.id_of(fp).as_deref()), |p| p.dir.clone());
            (pack.fp, pack.name) = (Some(*fp), shown(name, fp));
            numbers = let_in(state, &pack.ports, fp, &By::Local).map_err(|e| match e {
                LetIn::Open(port) => format!("open share: {port}"),
                LetIn::Other(why) => why,
            })?;
        }
    }
    let mut closed: Vec<u16> = old.filter(|p| !p.expired).map_or(Vec::new(), |p| p.ports.clone());
    let put = store::put(&auth, &pack, &files);
    match &put {
        Ok(()) => closed.retain(|p| !pack.ports.contains(p)),
        // Half of it is written: then the device has none, the old one neither.
        Err(_) => {
            closed.extend(&pack.ports);
            let _ = store::remove(&store::path(&auth, &pack));
        }
    }
    if let Some(fp) = &pack.fp {
        let_out(state, &closed, fp, &By::Local)?;
    }
    put.map_err(failed)?;
    note(state, "give", &pack.name, pack.fp.as_ref());
    let ports: Vec<Value> = pack.ports.iter().map(|&p| numbered(p, numbers.iter().find(|s| s.port == p).and_then(|s| s.local))).collect();
    Ok(json!({"id": pack.dir, "name": pack.name, "self": who.is_none(), "until": pack.until, "ports": ports}))
}

/// All at once: a firewall may leave each of them without an answer.
async fn any_accepts(addrs: Vec<SocketAddr>) -> bool {
    let mut tries: tokio::task::JoinSet<bool> = addrs.into_iter().map(|a| async move { connect_local(&[a], PORT_WAIT).await.is_some() }).collect();
    while let Some(accepted) = tries.join_next().await {
        if accepted.unwrap_or(false) {
            return true;
        }
    }
    false
}

/// Whether `port` is shared with every device, which no pack's end changes.
fn is_open(state: &State, port: u16) -> bool {
    state.shares.get(port).is_some_and(|s| s.allow.is_empty())
}

fn numbered(port: u16, local: Option<u16>) -> Value {
    let mut v = json!({"port": port});
    if let Some(local) = local {
        v["local"] = json!(local);
    }
    v
}

/// The vault's ports `files` needs, once they are fit to be handed over.
fn checked(files: &Files) -> Result<Vec<u16>, String> {
    let texts = || files.named().into_iter().filter_map(|(_, t)| t);
    // As it goes over it is one JSON line, with every quote and line end escaped.
    let line = texts().map(|t| json!(t).to_string().len()).sum::<usize>();
    if texts().map(str::len).sum::<usize>() > auth_pack::MAX || line > MAX_LINE - 4096 {
        return Err("too big".into());
    }
    let env = auth_pack::parse(&files.env).map_err(|b| format!("bad env: {}: {}", b.line, b.why))?;
    match &files.ca {
        None if env.uses_dir() => return Err("no ca".into()),
        // Only the public half is for others.
        Some(ca) if !ca.contains("-----BEGIN CERTIFICATE-----") || ca.contains("PRIVATE KEY") => return Err("bad ca".into()),
        _ => {}
    }
    Ok(env.ports())
}

/// The device `to` means: one that logged in here with the password (by name, or the start of its fingerprint), or None for
/// this device itself (by ID or name).
fn find(state: &State, to: &str) -> Result<Option<(Fp, String)>, String> {
    let mut found = state.paired.find(to);
    match (is_own(state, to), found.len()) {
        (true, 0) => Ok(None),
        (false, 1) => Ok(found.pop()),
        (false, 0) => Err(format!("unknown device: {to}")),
        _ => Err(format!("ambiguous device: {to}")),
    }
}

fn is_own(state: &State, to: &str) -> bool {
    let (id, name) = own(state);
    !to.is_empty() && (to == id || to.to_lowercase() == name.to_lowercase())
}

// ---- take ----

/// IPC `auth_take` `{"to"}`: by what was written down when it was given, as the device may be forgotten since.
pub fn take(state: &State, cmd: &Value) -> Value {
    take_from(state, cmd["to"].as_str().unwrap_or("")).map_or_else(|e| err(&e), ok)
}

fn take_from(state: &State, to: &str) -> Result<Value, String> {
    let auth = root(state);
    let _one = state.auth.lock();
    let (packs, broken) = (store::list(&auth), store::broken(&auth));
    let left = (packs.len() + broken.len()).saturating_sub(1);
    let start = (to.len() >= 8 && to.bytes().all(|b| b.is_ascii_hexdigit())).then(|| to.to_ascii_lowercase());
    let named = |p: &&Pack| match &p.fp {
        None => p.dir == to || is_own(state, to),
        Some(fp) => {
            !to.is_empty()
                && (p.name == to || p.dir == to || state.paired.name_of(fp).as_deref() == Some(to) || crate::pipe::paired_name(state, fp).as_deref() == Some(to) || start.as_ref().is_some_and(|s| fp.to_string().starts_with(s)))
        }
    };
    let found: Vec<&Pack> = packs.iter().filter(named).collect();
    let pack = match found.as_slice() {
        // Nothing says which device to close the ports for.
        [] if broken.iter().any(|b| b == to) => {
            store::remove(&auth.join("out").join(to)).map_err(failed)?;
            note(state, "take", to, None);
            return Ok(json!({"id": to, "name": to, "left": left, "open": [], "broken": true}));
        }
        [] => return Err(format!("not given: {to}")),
        [one] => *one,
        _ => return Err(format!("ambiguous device: {to}")),
    };
    let mut open = Vec::new();
    if let Some(fp) = &pack.fp {
        // First the ports: if that cannot be written down, the pack is still there to be taken back again.
        let ports: &[u16] = if pack.expired { &[] } else { &pack.ports };
        let_out(state, ports, fp, &By::Local)?;
        open = pack.ports.iter().copied().filter(|&p| is_open(state, p)).collect();
    }
    store::remove(&store::path(&auth, pack)).map_err(failed)?;
    note(state, "take", &pack.name, pack.fp.as_ref());
    Ok(json!({"id": pack.dir, "name": pack.name, "left": left, "open": open}))
}

// ---- running out ----

pub fn spawn(state: Arc<State>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            {
                let _one = state.auth.lock();
                expire(&state);
            }
            // Short sleeps by the wall clock: the computer may have slept meanwhile.
            tokio::time::sleep(SWEEP).await;
        }
    })
}

/// Clears away the packs that ran out and closes their ports; one that cannot be is tried again at the next call. The packs
/// that are still good. The caller holds the lock.
fn expire(state: &State) -> Vec<Pack> {
    let auth = root(state);
    let (over, good): (Vec<Pack>, Vec<Pack>) = store::list(&auth).into_iter().partition(|p| p.expired || p.until <= now());
    for mut p in over.into_iter().filter(|p| !p.expired) {
        let closed = p.fp.map_or(Ok(()), |fp| let_out(state, &p.ports, &fp, &By::Local).map(|_| ()).map_err(anyhow::Error::msg));
        p.expired = true;
        match closed.and_then(|_| store::strip(&auth, &p)).and_then(|_| store::save(&auth, &p)) {
            Ok(()) => note(state, "expire", &p.name, p.fp.as_ref()),
            Err(e) => state.log.event(Lvl::Warn, "auth_expire_failed", json!({"err": format!("{e:#}")})),
        }
    }
    good
}

// ---- auth_get, asked by another device ----

pub async fn serve(state: &Arc<State>, mut s: Pipe, peer: Peer) -> anyhow::Result<()> {
    let reply = match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(fp) => answer(state, fp, peer.name.as_deref().unwrap_or("")).map_or_else(|e| err(&e), ok),
        Err(d) => err(d.as_str()),
    };
    write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

/// The pack given to `fp`; `name` is what the device calls itself, for the log alone.
fn answer(state: &State, fp: &Fp, name: &str) -> Result<Value, String> {
    let _one = state.auth.lock();
    let refuse = |why: String| {
        note(state, "refuse", &shown(&crate::pipe::paired_name(state, fp).unwrap_or_else(|| name.to_string()), fp), Some(fp));
        Err(why)
    };
    let Some(mut pack) = expire(state).into_iter().find(|p| p.fp.as_ref() == Some(fp)) else { return refuse(NO_PASS.into()) };
    let mut ports = Vec::new();
    for &port in &pack.ports {
        match state.shares.get(port).filter(|s| s.allow.is_empty() || s.allow.contains(fp)) {
            Some(s) => ports.push(numbered(port, s.local)),
            None => return refuse(format!("not shared: {port}")),
        }
    }
    let files = store::files(&root(state), &pack).map_err(failed)?;
    fetched(state, &mut pack);
    let mut v = json!({"env": files.env, "until": pack.until, "ports": ports});
    for (k, text) in [("ca", files.ca), ("keys", files.keys)] {
        if let Some(t) = text {
            v[k] = json!(t);
        }
    }
    Ok(v)
}

fn fetched(state: &State, pack: &mut Pack) {
    pack.fetched = Some(now());
    if let Err(e) = store::save(&root(state), pack) {
        state.log.event(Lvl::Warn, "auth_save_failed", json!({"err": format!("{e:#}")}));
    }
    note(state, "fetch", &pack.name, pack.fp.as_ref());
}

// ---- ls ----

/// IPC `auth_ls`: what was given to whom, and the pack this device fetched. Nothing of what is in them.
pub fn list(state: &State) -> Value {
    let auth = root(state);
    let _one = state.auth.lock();
    expire(state);
    let given: Vec<Value> = store::list(&auth)
        .into_iter()
        .map(|p| {
            let port = |&n: &u16| {
                let mut v = numbered(n, state.shares.get(n).and_then(|s| s.local).filter(|_| p.fp.is_some()));
                if p.fp.is_some() && is_open(state, n) {
                    v["open"] = json!(true);
                }
                v
            };
            let ports: Vec<Value> = p.ports.iter().map(port).collect();
            let mut v = json!({"id": p.dir, "name": p.name, "self": p.fp.is_none(), "given": p.given, "until": p.until, "expired": p.expired, "ports": ports});
            if let Some(t) = p.fetched {
                v["fetched"] = json!(t);
            }
            v
        })
        .collect();
    ok(json!({"given": given, "broken": store::broken(&auth), "have": recv::have(&auth)}))
}

/// IPC `auth_log`: the last lines of the log.
pub fn log_lines(state: &State) -> Value {
    ok(json!({"log": log::last(&root(state), LOG_LINES)}))
}
