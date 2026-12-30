//! Changing this device's share table: the one code path for the local IPC and (Task 2) a device that may set it.

use crate::forward::{admit, Caller, Deny};
use crate::pipe::paired_name;
use crate::shares::{sensitive, Lease, LetIn, LetOut, Patch, Proto, Share, Shared, TERM_MAX};
use crate::state::{Peer, State};
use anyhow::Result;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::{clean_name, Lvl};
use rapp_net::msg::Op;
use rapp_wire::Fp;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// How long `table` gives each local address of a shared port to accept before saying nothing listens there.
const LISTENING_WAIT: Duration = Duration::from_millis(200);
/// Said with a share of a port that usually exposes a login, a proxy, a database or a container API.
pub const SENSITIVE_WARN: &str = "分享这个端口，等于把这台机器能到的网络也交出去";
/// [`SENSITIVE_WARN`]'s code (sent as `warn_code`, with empty `warn_args`).
pub const SENSITIVE_WARN_CODE: &str = "share_sensitive";

/// `warn` of a share of a sensitive port into `v`, with its code.
pub fn put_warn(v: &mut Value) {
    (v["warn"], v["warn_code"], v["warn_args"]) = (json!(SENSITIVE_WARN), json!(SENSITIVE_WARN_CODE), json!({}));
}

/// Who sets the table; the `share` / `unshare` log lines say so.
pub enum By<'a> {
    Local,
    Remote(&'a Peer),
}

impl By<'_> {
    /// `more` plus `by`: "local", or the first 8 hex digits of the device's fingerprint with the
    /// `peer`, `path` and `name` of its connection.
    pub fn fields(&self, more: Value) -> Value {
        match self {
            By::Local => {
                let mut v = more;
                v["by"] = json!("local");
                v
            }
            By::Remote(peer) => {
                let mut v = peer.fields(more);
                v["by"] = json!(peer.fp.map(|fp| fp.short()).unwrap_or_default());
                v
            }
        }
    }
}

/// How the entries of `allow` name a device.
#[derive(Clone, Copy, PartialEq)]
pub enum Allow {
    /// The local IPC: a full fingerprint, or a name or fingerprint prefix `paired.json` knows.
    Names,
    /// A remote device: full fingerprints only.
    Fps,
}

/// A port from JSON: an integer 1-65535.
pub fn port_of(v: &Value) -> Option<u16> {
    v.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|&p| p != 0)
}

/// Shares every port of `req["ports"]` with the `note`, `allow` (and, from `By::Local`, `raw`)
/// given; one that is left out stays as the port's share has it now, so sharing a port again
/// never widens it in silence. Every port is checked before anything is saved, so either all
/// of them are shared or none. A port whose `allow` changed has its running forwards cut: a
/// device that was left out must not go on, and one that still may connects again.
pub fn share(state: &State, req: &Value, allow: Allow, by: &By) -> Result<Vec<Shared>, String> {
    let ports = req["ports"].as_array().filter(|p| !p.is_empty()).ok_or("bad port")?;
    let ports = ports.iter().map(port_of).collect::<Option<Vec<u16>>>().ok_or("bad port")?;
    let allow = match &req["allow"] {
        Value::Null => None,
        names => Some(allowed(state, names, allow)?),
    };
    let raw = match by {
        By::Local => req["raw"].as_bool(),
        By::Remote(_) => None,
    };
    let proto = match &req["proto"] {
        Value::Null => None,
        v => Some(v.as_str().and_then(Proto::parse).ok_or("bad proto")?),
    };
    let patch = Patch { note: req["note"].as_str().map(str::to_string), allow, raw, proto, lease: None };
    let done = state.shares.share_all(&ports, &patch, &|used| crate::numbers::pick(state, used)).map_err(|e| format!("{e:#}"))?;
    after_share(state, &done, by);
    Ok(done)
}

/// A `share` of `port` into the security event ledger (security patrol spec §7.2.1): by the device, or by this machine.
fn ledger_share(state: &State, by: &By, port: u16) {
    let mut e = match by {
        By::Local => crate::sec::ledger::now_event("share"),
        By::Remote(peer) => crate::sec::ledger::event_of(peer, "share"),
    };
    e.port = Some(port);
    state.sec_ledger.add(e);
}

/// What follows each share `share_all` just made or changed, then `sync_own`.
fn after_share(state: &State, done: &[Shared], by: &By) {
    for d in done {
        let port = d.share.port;
        // Sharing a port again is how the user says they saw that it moved.
        state.numbers.clear_renumbered(port);
        // And it is detected again (`settle`), as what listens there may have changed.
        state.probed.forget(port);
        state.log.event(Lvl::Info, "share", by.fields(share_fields(&d.share)));
        ledger_share(state, by, port);
        if d.allow_changed {
            state.forwards.cut(port);
        }
    }
    sync_own(state);
}

/// The fields of a `share` log line: the port, how many devices it is for, and whether it is
/// a lease (never which terminal: that is not for logs).
fn share_fields(s: &Share) -> Value {
    let mut v = json!({"port": s.port, "allow": s.allow.len()});
    if s.temp() {
        v["lease"] = json!(true);
    }
    v
}

/// One lease request at a time: each reads the table and then changes it, and two devices that
/// lease one new port at once must both end up on it, neither cutting the other.
static LEASING: Mutex<()> = Mutex::new(());

/// Lets `fp` use `port` for a while (spec 2026-12-10 §8.4). A port not shared yet is shared
/// with `fp` alone, speaking `proto`, with `lease`. A temporary share takes `fp` in too and
/// keeps its lease. An ordinary share `fp` may use already is left as it is (its `lease` is
/// None, which says so); one for other devices only is `not allowed`, and left as it is too.
/// The share as it is now.
pub fn lease(state: &State, port: u16, lease: Lease, proto: Option<Proto>, fp: &Fp, by: &By) -> Result<Share, String> {
    let _one = LEASING.lock().unwrap_or_else(|e| e.into_inner());
    let share = match state.shares.get(port) {
        Some(s) if !s.temp() && (s.allow.is_empty() || s.allow.contains(fp)) => return Ok(s),
        Some(s) if !s.temp() => return Err(Deny::NotAllowed.as_str().into()),
        Some(s) => match let_in(state, &[port], fp, by) {
            Ok(mut done) => done.remove(0),
            // A temporary share someone opened to every device: this one has it already.
            Err(LetIn::Open(_)) => s,
            Err(LetIn::Other(e)) => return Err(e),
        },
        None => {
            let patch = Patch { note: None, allow: Some(vec![*fp]), raw: None, proto, lease: Some(lease) };
            let mut done = state.shares.share_all(&[port], &patch, &|used| crate::numbers::pick(state, used)).map_err(|e| format!("{e:#}"))?;
            after_share(state, &done, by);
            done.remove(0).share
        }
    };
    // The idle clock starts now, not from whenever the port last had a forward.
    state.forwards.touch(port);
    Ok(share)
}

/// Takes `fp` off the temporary share of `port` (`let_out`: gone when it was the last).
/// An ordinary share is not a lease to give back: left as it is. Whether `fp` was taken off.
pub fn unlease(state: &State, port: u16, fp: &Fp, by: &By) -> Result<bool, String> {
    let _one = LEASING.lock().unwrap_or_else(|e| e.into_inner());
    if !state.shares.get(port).is_some_and(|s| s.temp()) {
        return Ok(false);
    }
    let done = let_out(state, &[port], fp, by)?;
    Ok(done.iter().any(|(_, what)| matches!(what, LetOut::Gone | LetOut::Less)))
}

/// How long a temporary share may go without a forward before it ends (spec 2026-12-10 §8.2).
pub const LEASE_IDLE: Duration = Duration::from_secs(2 * 60 * 60);

/// The temporary shares of `shares` whose lease is over, and why: "ended" when `live` (the
/// running terminals; None: not known) lacks the share's terminal and `scanned` (the shares as
/// they were before `live` was taken) has that share on that terminal already, else "idle" when
/// `idle` (None: a forward is open) says it went `LEASE_IDLE` or longer without one.
pub fn over(shares: &[Share], scanned: &[Share], live: Option<&[String]>, idle: &dyn Fn(u16) -> Option<Duration>) -> Vec<(u16, &'static str)> {
    let term_of = |s: &Share| s.lease.as_ref().and_then(|l| l.term.clone());
    shares
        .iter()
        .filter_map(|s| {
            let lease = s.lease.as_ref()?;
            let ended = match (live, &lease.term) {
                (Some(live), Some(term)) => {
                    !live.contains(term) && scanned.iter().any(|b| b.port == s.port && term_of(b).as_ref() == Some(term))
                }
                _ => false,
            };
            if ended {
                Some((s.port, "ended"))
            } else if idle(s.port).is_some_and(|d| d >= LEASE_IDLE) {
                Some((s.port, "idle"))
            } else {
                None
            }
        })
        .collect()
}

/// The ids of the local text terminals running now, from their endpoints on disk (never starts
/// the terminal worker). None when that is not sure: no token to ask with (no `term` directory),
/// or an endpoint that gave no status (busy, refusing, out of file descriptors) may be any of them.
async fn live_terms(state: &State) -> Option<Vec<String>> {
    use rapp_term::pty::local;
    let dir = state.home.join("term");
    let token = local::token(&dir).ok()?;
    let scan = local::scan_told(&dir, &token).await;
    if scan.silent > 0 || scan.refused || scan.closed > 0 {
        return None;
    }
    Some(scan.live.iter().map(rapp_term::serve::pty_id).collect())
}

/// Withdraws each temporary share whose lease is over (`over`) and logs `lease_end`. The
/// terminals are scanned only when some lease hangs on one.
pub async fn sweep(state: &State) {
    let shares = state.shares.list();
    if !shares.iter().any(Share::temp) {
        return;
    }
    let live = if shares.iter().any(|s| s.lease.as_ref().is_some_and(|l| l.term.is_some())) { live_terms(state).await } else { None };
    end_over(state, &shares, live.as_deref());
}

/// `sweep`'s withdrawing, decided on the table as it is now. A terminal's lease ends ("ended") only
/// when it was in `scanned`, the list taken before the terminals were: one made during the scan
/// may hang on a terminal started after it began, and is judged on the next sweep. A lease made or
/// joined meanwhile (`LEASING`) has had its idle clock touched, so the idle rule spares it too.
fn end_over(state: &State, scanned: &[Share], live: Option<&[String]>) {
    let _one = LEASING.lock().unwrap_or_else(|e| e.into_inner());
    for (port, why) in over(&state.shares.list(), scanned, live, &|p| state.forwards.idle(p)) {
        match unshare(state, &json!(port), &By::Local) {
            Ok(true) => state.log.event(Lvl::Info, "lease_end", json!({"port": port, "why": why})),
            Ok(false) => {}
            Err(e) => state.log.event(Lvl::Warn, "lease_end_failed", json!({"port": port, "why": why, "error": e})),
        }
    }
}

/// A `share` request's `ports` and `lease` that ask for a lease: exactly one port, and an
/// object whose `term`, when there is one, is a string of at most `TERM_MAX` bytes.
fn lease_request(ports: &Value, lease: &Value) -> Result<(u16, Lease), String> {
    let port = match ports.as_array().map(Vec::as_slice) {
        Some([p]) => port_of(p).ok_or("bad port")?,
        _ => return Err("bad port".into()),
    };
    let Some(lease) = lease.as_object() else { return Err("bad lease".into()) };
    let term = match lease.get("term") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) if t.len() <= TERM_MAX => Some(t.clone()),
        Some(_) => return Err("bad lease".into()),
    };
    Ok((port, Lease { term }))
}

/// Makes this device listen on the numbers of its shares as the table has them now. A number
/// another program has is logged (`share_number_taken`) once per share and number, not on every
/// call: the table asks again each time it is read, to take the number once it is free.
pub fn sync_own(state: &State) {
    for s in state.own.sync(&|| state.shares.list()) {
        let Some(local) = s.local else { continue };
        if state.own.first_taken(s.port, local) {
            state.log.event(Lvl::Warn, "share_number_taken", json!({"port": s.port, "local": local}));
        }
    }
}

/// The devices the `allow` array names (an empty one: none, which means every trusted device).
/// With `Allow::Names` each entry must mean exactly one device `paired.json` knows, unless it is
/// a full fingerprint.
fn allowed(state: &State, allow: &Value, how: Allow) -> Result<Vec<Fp>, String> {
    let Some(names) = allow.as_array() else { return Err("bad allow".into()) };
    let mut fps = Vec::new();
    for name in names {
        let Some(name) = name.as_str() else { return Err("bad allow".into()) };
        let fp = match name.parse::<Fp>() {
            Ok(fp) => fp,
            Err(_) if how == Allow::Fps => return Err("bad allow".into()),
            Err(_) => {
                // A blank entry names no device (and must not match the ones that gave no name).
                let found = if name.trim().is_empty() { Vec::new() } else { state.paired.find(name) };
                match found.as_slice() {
                    [] => return Err(format!("unknown device: {name}")),
                    [(fp, _)] => *fp,
                    _ => return Err(format!("ambiguous device: {name}")),
                }
            }
        };
        if !fps.contains(&fp) {
            fps.push(fp);
        }
    }
    Ok(fps)
}

/// Stops sharing `port` and cuts its forwards that are running. Whether it was shared.
pub fn unshare(state: &State, port: &Value, by: &By) -> Result<bool, String> {
    let port = port_of(port).ok_or("bad port")?;
    let was = state.shares.remove(port).map_err(|e| format!("{e:#}"))?;
    if was {
        state.log.event(Lvl::Info, "unshare", by.fields(json!({"port": port})));
    }
    // A share of it later is detected afresh.
    state.probed.forget(port);
    // Also when it was not shared: a forward may still run from a share removed by hand.
    state.forwards.cut(port);
    sync_own(state);
    Ok(was)
}

/// Lets `fp` use each of `ports` too, all of them or none (`Shares::let_in`). Nothing that runs is cut: nobody is shut out.
pub fn let_in(state: &State, ports: &[u16], fp: &Fp, by: &By) -> Result<Vec<Share>, LetIn> {
    let done = state.shares.let_in(ports, fp, &|used| crate::numbers::pick(state, used))?;
    for s in &done {
        state.log.event(Lvl::Info, "share", by.fields(share_fields(s)));
        ledger_share(state, by, s.port);
    }
    sync_own(state);
    Ok(done)
}

/// Takes `fp` off each of `ports` (`Shares::let_out`) and ends the forwards it has running there; the other devices' go on.
pub fn let_out(state: &State, ports: &[u16], fp: &Fp, by: &By) -> Result<Vec<(u16, LetOut)>, String> {
    let done = state.shares.let_out(ports, fp).map_err(|e| format!("{e:#}"))?;
    for &(port, what) in &done {
        match what {
            LetOut::Gone => {
                state.log.event(Lvl::Info, "unshare", by.fields(json!({"port": port})));
                state.probed.forget(port);
            }
            LetOut::Less => {
                let fields = state.shares.get(port).map_or_else(|| json!({"port": port, "allow": 0}), |s| share_fields(&s));
                state.log.event(Lvl::Info, "share", by.fields(fields));
                ledger_share(state, by, port);
            }
            LetOut::Open => continue,
            LetOut::Not => {}
        }
        state.forwards.cut_one(port, fp);
    }
    sync_own(state);
    Ok(done)
}

/// The whole share table, each share with whether something accepts on its port now: on the
/// addresses a forward would reach (`127.0.0.1`, then `[::1]`). All ports are probed at once.
pub async fn table(state: &Arc<State>) -> Vec<(Share, bool)> {
    // A lease that is over is not shown (nor offered) any more.
    sweep(state).await;
    // Retries a number another program had.
    sync_own(state);
    let list = state.shares.list();
    let probes: Vec<_> = list
        .iter()
        .map(|s| {
            let port = s.port;
            tokio::spawn(async move {
                crate::forward::connect_local(&crate::forward::local_addrs(port), LISTENING_WAIT).await.is_some()
            })
        })
        .collect();
    let mut listening = Vec::new();
    for (s, probe) in list.iter().zip(probes) {
        if probe.await.unwrap_or(false) {
            listening.push(s.port);
        }
    }
    // A port nothing listened on when it was shared is detected now that something does.
    settle(state, &listening).await;
    // Read again: `settle` may have changed what some of them speak.
    state
        .shares
        .list()
        .into_iter()
        .map(|s| {
            let on = listening.contains(&s.port);
            (s, on)
        })
        .collect()
}

/// Detects the protocol of each share of `ports` that is still `proto_auto` and not detected
/// yet in this run (`Probed`), all at once, and records what was found. A port nothing accepts
/// on keeps its guess and is left to a later call. No lock of `state` is held while probing:
/// the table is read first, and `set_proto` checks again that the share is there and still
/// `proto_auto` (the sharer may have chosen a protocol meanwhile).
pub async fn settle(state: &State, ports: &[u16]) {
    let mut todo: Vec<u16> = ports
        .iter()
        .copied()
        .filter(|&p| !state.probed.has(p) && state.shares.get(p).is_some_and(|s| s.proto_auto))
        .collect();
    todo.sort_unstable();
    todo.dedup();
    let mut probes = tokio::task::JoinSet::new();
    for port in todo {
        probes.spawn(async move { (port, crate::probe::detect(port).await) });
    }
    while let Some(done) = probes.join_next().await {
        let Ok((port, Some(proto))) = done else { continue };
        if let Err(e) = state.shares.set_proto(port, proto, true) {
            state.log.event(Lvl::Warn, "share_proto_failed", json!({"port": port, "error": format!("{e:#}")}));
            continue;
        }
        // Not when the share went away or the sharer chose meanwhile: `set_proto` left those.
        if state.shares.get(port).is_some_and(|s| s.proto_auto) {
            state.probed.mark(port);
            state.log.event(Lvl::Info, "share_proto", json!({"port": port, "proto": proto.as_str()}));
        }
    }
}

/// Answers `shares`, `share` or `unshare` from another device with one JSON line, then closes
/// the stream. Only a key-trusted device may (the checkpoint's steps 1-3).
pub async fn serve(state: &Arc<State>, mut s: Pipe, op: Op, peer: Peer) -> Result<()> {
    let reply = answer(state, &op, &peer).await;
    write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

async fn answer(state: &Arc<State>, op: &Op, peer: &Peer) -> Value {
    let name = match op {
        Op::Shares => "shares",
        Op::Share { .. } => "share",
        _ => "unshare",
    };
    let fp = match admit(&Caller { fp: peer.fp.as_ref(), server: false }, true) {
        Ok(fp) => fp,
        Err(d) => {
            state.log.event(Lvl::Warn, "share_refused", By::Remote(peer).fields(json!({"op": name, "reason": d.as_str()})));
            return err(d.as_str());
        }
    };
    let by = By::Remote(peer);
    match op {
        Op::Shares => {
            let shares: Vec<Value> = table(state)
                .await
                .into_iter()
                .map(|(s, listening)| {
                    let allow: Vec<Value> = s.allow.iter().map(|fp| device(fp, &paired_name(state, fp).unwrap_or_default())).collect();
                    let mut v = json!({
                        "port": s.port, "note": s.note, "allow": allow, "listening": listening,
                        "proto": s.protocol().as_str(), "proto_auto": s.proto_auto,
                    });
                    if let Some(local) = s.local {
                        v["local"] = json!(local);
                    }
                    if let Some(kind) = &s.kind {
                        v["kind"] = json!(kind);
                    }
                    if s.temp() {
                        v["lease"] = json!(true);
                    }
                    v
                })
                .collect();
            let known: Vec<Value> = state.paired.list().iter().map(|(fp, n)| device(fp, &paired_name(state, fp).unwrap_or_else(|| n.clone()))).collect();
            ok(json!({"shares": shares, "known": known}))
        }
        Op::Share { ports, proto, lease: Some(l), .. } => {
            let asked = lease_request(ports, l).and_then(|(port, l)| {
                let proto = proto.as_deref().map(|p| Proto::parse(p).ok_or("bad proto")).transpose()?;
                lease(state, port, l, proto, fp, &by)
            });
            match asked {
                Ok(s) => {
                    // An ordinary share used as it is is not settled: nothing of it changes.
                    let s = if s.temp() { settled(state, &[Shared { share: s, allow_changed: false }]).await.remove(0) } else { s };
                    let mut v = shared_item(&s);
                    v["lease"] = s.lease.as_ref().map_or(json!(false), |l| json!(l));
                    ok(json!({"shared": [v]}))
                }
                Err(e) => refused(state, peer, name, e),
            }
        }
        Op::Share { ports, note, allow, proto, .. } => {
            let mut req = json!({"ports": ports, "allow": allow, "proto": proto});
            if let Some(note) = note {
                req["note"] = json!(note);
            }
            match share(state, &req, Allow::Fps, &by) {
                Ok(done) => {
                    let shared: Vec<Value> = settled(state, &done).await.iter().map(shared_item).collect();
                    ok(json!({"shared": shared}))
                }
                Err(e) => refused(state, peer, name, e),
            }
        }
        Op::Unshare { port, lease: true } => match port_of(port).ok_or_else(|| "bad port".to_string()).and_then(|p| unlease(state, p, fp, &by)) {
            Ok(was) => ok(json!({"was": was})),
            Err(e) => refused(state, peer, name, e),
        },
        Op::Unshare { port, .. } => match unshare(state, port, &by) {
            Ok(was) => ok(json!({"was": was})),
            Err(e) => refused(state, peer, name, e),
        },
        _ => err("unknown op"),
    }
}

/// The shares `share` just made, after `settle` detected their protocols: the reply to a
/// share says what was found, so the sharer can show the right address at once. A share gone
/// meanwhile is as `share` left it.
pub async fn settled(state: &State, done: &[Shared]) -> Vec<Share> {
    let ports: Vec<u16> = done.iter().map(|d| d.share.port).collect();
    settle(state, &ports).await;
    done.iter().map(|d| state.shares.get(d.share.port).unwrap_or_else(|| d.share.clone())).collect()
}

/// What the reply to a `share` from another device says about one share.
fn shared_item(s: &Share) -> Value {
    let mut v = json!({"port": s.port, "proto": s.protocol().as_str(), "proto_auto": s.proto_auto});
    if let Some(local) = s.local {
        v["local"] = json!(local);
    }
    if sensitive(s.port) {
        put_warn(&mut v);
    }
    v
}

/// Logs why a request of another device was refused, and the reply that says so.
fn refused(state: &State, peer: &Peer, op: &str, reason: String) -> Value {
    state.log.event(Lvl::Warn, "share_refused", By::Remote(peer).fields(json!({"op": op, "reason": reason})));
    err(&reason)
}

/// `{"fp","name"}`: a device with the name to show for it (`pipe::paired_name`, made safe to show), or "".
fn device(fp: &Fp, name: &str) -> Value {
    json!({"fp": fp.to_string(), "name": clean_name(name)})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// i18n spec §2.3: the warning of a sensitive port says its code too.
    #[test]
    fn a_sensitive_share_warns_with_its_code() {
        let mut v = json!({"port": 22});
        put_warn(&mut v);
        assert_eq!(v, json!({"port": 22, "warn": SENSITIVE_WARN, "warn_code": "share_sensitive", "warn_args": {}}));
    }

    #[test]
    fn by_fields_say_who_set_it() {
        assert_eq!(By::Local.fields(json!({"port": 1})), json!({"port": 1, "by": "local"}));
        let fp: Fp = "ab".repeat(32).parse().unwrap();
        let peer = Peer { addr: "1.2.3.4:5".into(), name: Some("mini".into()), id: None, path: "lan", fp: Some(fp), guest: false };
        assert_eq!(
            By::Remote(&peer).fields(json!({"port": 1})),
            json!({"port": 1, "by": "abababab", "peer": "1.2.3.4:5", "path": "lan", "name": "mini"})
        );
    }

    #[test]
    fn leases_end_with_their_term_or_after_two_idle_hours() {
        let lease = |term: Option<&str>| Some(Lease { term: term.map(String::from) });
        let s = [
            Share { lease: lease(Some("term:pty:a")), ..Share::new(1) },
            Share { lease: lease(None), ..Share::new(2) },
            Share::new(3),
        ];
        let secs = Duration::from_secs;
        let idle = |port: u16| match port {
            1 => Some(secs(1)),
            2 => Some(LEASE_IDLE),
            _ => Some(secs(10 * 60 * 60)),
        };
        assert_eq!(over(&s, &s, Some(&["term:pty:b".into()]), &idle), [(1, "ended"), (2, "idle")]);
        // Terminals not known: only the idle rule.
        assert_eq!(over(&s, &s, None, &idle), [(2, "idle")]);
        let live = ["term:pty:a".to_string()];
        let not_yet = |port: u16| if port == 2 { Some(LEASE_IDLE - secs(1)) } else { idle(port) };
        assert_eq!(over(&s, &s, Some(&live), &not_yet), []);
        // A forward open on it now.
        let open = |port: u16| if port == 2 { None } else { idle(port) };
        assert_eq!(over(&s, &s, Some(&live), &open), []);
    }

    /// A lease made while the terminals were scanned may hang on one that started after the scan
    /// began: it is not "ended" by that scan. Nor is one that moved to another terminal meanwhile.
    #[test]
    fn a_lease_made_during_the_scan_is_judged_next_time() {
        let lease = |term: &str| Some(Lease { term: Some(term.into()) });
        let now = [Share { lease: lease("term:pty:new"), ..Share::new(1) }, Share { lease: lease("term:pty:b"), ..Share::new(2) }];
        let before = [Share { lease: lease("term:pty:a"), ..Share::new(2) }];
        let fresh = |_: u16| Some(Duration::from_secs(1));
        assert_eq!(over(&now, &before, Some(&[]), &fresh), []);
        assert_eq!(over(&now, &now, Some(&[]), &fresh), [(1, "ended"), (2, "ended")], "judged on the next sweep");
    }
}
