//! Phone push on this computer (push spec \`2026-12-27-rapp-push-design.md\`): each phone that turned 「推送通知」 on
//! registers here (\`push_reg\`, kept in \`local/push.json\`); while one is, this device follows its own session lists and,
//! when a need is due (\`rapp_push::Tracker\`), asks the push gateway to tell that phone 「有 n 件事等你」.
//! With no registration nothing runs: no session list is read and the gateway is never reached (§3.1).
//! Never logged: a ticket, a key, a session or what it asks.

use crate::peer::log_request;
use crate::state::{Peer, State};
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_push::{Due, Here, Phone, Quiet, Reg, Regs, Tracker};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, Notify};

const FILE: &str = "push.json";
/// The gateway, unless \`RAPP_PUSH_URL\` says another (tests).
pub const GATEWAY: &str = "https://rapphub.com/api/push";
/// How often what is due is looked at.
const TICK: Duration = Duration::from_secs(5);
/// One gateway call at most this long.
const SEND_WAIT: Duration = Duration::from_secs(20);
const TICKET_MAX: usize = 2048;
const MUTED_MAX: usize = 500;

/// The registrations and which phones watch this device now.
#[derive(Default)]
pub struct Push {
    regs: Mutex<Option<Regs>>,
    watching: Mutex<HashMap<String, usize>>,
    pub(crate) changed: Notify,
}

fn path(state: &State) -> PathBuf {
    state.home.join(FILE)
}

/// The registrations, read from the file the first time.
pub(crate) fn regs(state: &State) -> Regs {
    let mut r = state.push.regs.lock().unwrap_or_else(|e| e.into_inner());
    r.get_or_insert_with(|| Regs::load(&path(state))).clone()
}

fn change(state: &State, f: impl FnOnce(&mut Regs) -> bool) -> std::io::Result<bool> {
    let changed = {
        let mut r = state.push.regs.lock().unwrap_or_else(|e| e.into_inner());
        let regs = r.get_or_insert_with(|| Regs::load(&path(state)));
        let changed = f(regs);
        if changed {
            regs.save(&path(state))?;
        }
        changed
    };
    if changed {
        state.push.changed.notify_waiters();
    }
    Ok(changed)
}

/// While it lives, the phone \`fp\` watches this device's sessions (the app is open on it: no push).
pub(crate) struct Watching<'a> {
    push: &'a Push,
    fp: Option<String>,
}

impl Drop for Watching<'_> {
    fn drop(&mut self) {
        let Some(fp) = &self.fp else { return };
        let mut w = self.push.watching.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = w.get_mut(fp) {
            *n -= 1;
            if *n == 0 {
                w.remove(fp);
            }
        }
    }
}

pub(crate) fn watching<'a>(state: &'a State, peer: &Peer) -> Watching<'a> {
    let fp = peer.fp.map(|f| f.to_string());
    if let Some(fp) = &fp {
        *state.push.watching.lock().unwrap_or_else(|e| e.into_inner()).entry(fp.clone()).or_default() += 1;
    }
    Watching { push: &state.push, fp }
}

fn watched(state: &State, fp: &str) -> bool {
    state.push.watching.lock().unwrap_or_else(|e| e.into_inner()).contains_key(fp)
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The registration \`push_reg\` asks for, checked; Err: why not.
pub(crate) fn reg_of(op: &Op, fp: &str, old: Option<&Reg>, now: u64) -> Result<Option<Reg>, &'static str> {
    let Op::PushReg { on, ticket, key, quiet, tz, muted } = op else { return Err("unknown op") };
    if !on {
        return Ok(None);
    }
    let ticket = ticket.as_deref().filter(|t| t.len() <= TICKET_MAX && plain(t)).ok_or("bad ticket")?;
    let key = key.as_deref().filter(|k| rapp_push::key_of(k).is_some()).ok_or("bad key")?;
    let quiet = match quiet {
        Some((from, to)) if *from < 1440 && *to < 1440 => Some(Quiet { from: *from, to: *to }),
        Some(_) => return Err("bad quiet"),
        None => None,
    };
    let tz = tz.unwrap_or(0);
    if !(-14 * 60..=14 * 60).contains(&tz) {
        return Err("bad tz");
    }
    if muted.len() > MUTED_MAX || muted.iter().any(|m| m.len() > 200) {
        return Err("bad muted");
    }
    let c = old.map(|o| o.c.clone()).unwrap_or_else(rapp_push::new_c);
    Ok(Some(Reg { fp: fp.into(), ticket: ticket.into(), key: key.into(), quiet, tz, muted: muted.clone(), c, at: now }))
}

/// One \`push_reg\` from B: its answer, logged with on/off only.
pub(crate) fn request(state: &State, peer: &Peer, op: &Op) -> Value {
    let on = matches!(op, Op::PushReg { on: true, .. });
    let r = match peer.fp.map(|f| f.to_string()) {
        None => err("no fingerprint"),
        Some(fp) => {
            let old = regs(state).get(&fp).cloned();
            match reg_of(op, &fp, old.as_ref(), now()) {
                Err(e) => err(e),
                Ok(next) => match change(state, |r| match next {
                    Some(reg) => {
                        r.put(reg);
                        true
                    }
                    None => r.remove(&fp),
                }) {
                    Ok(_) => ok(json!({})),
                    Err(_) => err("not saved"),
                },
            }
        }
    };
    log_request(state, peer, json!({"op": "push_reg", "on": on}), &r);
    r
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// What the gateway is asked: only the ticket, the count, the sealed card and the collapse id (spec §6.1).
pub(crate) fn body(reg: &Reg, due: &Due, device: &str) -> Option<Value> {
    let key = rapp_push::key_of(&reg.key)?;
    let r = rapp_push::seal(&key, &rapp_push::Ref { device: device.into(), term: due.first.term.clone(), seq: due.first.seq });
    Some(json!({"ticket": reg.ticket, "n": due.n, "r": r, "c": reg.c}))
}

/// The most the gateway takes for `n`.
const N_MAX: u32 = 99;

/// What the gateway is asked for the security check (security patrol spec §6.2, Q4): the ticket, how many findings
/// need the owner, the kind and the collapse id; no card (`r`), no level, nothing of a finding.
pub(crate) fn sec_body(reg: &Reg, n: u32) -> Value {
    json!({"ticket": reg.ticket, "n": n.min(N_MAX), "k": rapp_push::KIND_SEC, "c": reg.sec_c()})
}

/// Tells every registered phone, out of its quiet hours, that `n` findings need the owner; once, not tried again.
pub(crate) async fn send_sec(state: &State, n: u32) {
    send_sec_with(state, n, &Real).await
}

pub(crate) async fn send_sec_with(state: &State, n: u32, world: &impl World) {
    if n == 0 {
        return;
    }
    for reg in regs(state).phones {
        if reg.quiet_now(world.now()) {
            continue;
        }
        match world.send(sec_body(&reg, n)).await {
            Sent::Ok => state.log.event(Lvl::Info, "push_sent", json!({"k": rapp_push::KIND_SEC, "n": n})),
            Sent::Gone => {
                let fp = reg.fp.clone();
                let _ = change(state, |r| r.remove(&fp));
                state.log.event(Lvl::Info, "push_gone", json!({}));
            }
            Sent::Failed(why) => state.log.event(Lvl::Warn, "push_failed", json!({"k": rapp_push::KIND_SEC, "why": why})),
        }
    }
}

/// What a gateway answer means for the registration.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Ok,
    /// The phone's token or ticket is no good any more: the registration goes.
    Gone,
    /// Not now (no network, busy, not set up, down): tried again after 1, 5 and 15 minutes (\`rapp_push::RETRY\`).
    Failed(String),
}

pub(crate) fn sent_of(status: u16, body: &str) -> Sent {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    match status {
        200 if v["gone"] == true => Sent::Gone,
        200 if v["ok"] == true => Sent::Ok,
        _ => Sent::Failed(v["error"].as_str().filter(|e| plain(e) && e.len() <= 40).map_or_else(|| format!("http {status}"), str::to_string)),
    }
}

fn gateway() -> String {
    match std::env::var("RAPP_PUSH_URL") {
        Ok(u) if u.starts_with("https://") || u.starts_with("http://127.0.0.1:") => u.trim_end_matches('/').to_string(),
        _ => GATEWAY.to_string(),
    }
}

/// Asks the gateway through \`curl\` (the body on stdin, so no ticket is on a command line), with the system's proxy.
async fn post(url: String, body: Value) -> Sent {
    use tokio::io::AsyncWriteExt;
    let proxy = tokio::task::spawn_blocking(|| rapp_update::proxy::system_proxy(&rapp_update::runner::SystemRunner)).await.ok().flatten();
    let mut args = vec!["-sS".to_string(), "-m".into(), SEND_WAIT.as_secs().to_string(), "-X".into(), "POST".into()];
    args.extend(["-H".into(), "content-type: application/json".into(), "--data-binary".into(), "@-".into()]);
    args.extend(["-w".into(), "\n%{http_code}".into()]);
    if let Some(p) = proxy {
        args.extend(["--proxy".into(), p]);
    }
    args.push(url);
    let mut cmd = tokio::process::Command::from(rapp_net::proc::command("curl"));
    cmd.args(&args).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    let Ok(mut child) = cmd.spawn() else { return Sent::Failed("no curl".into()) };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body.to_string().as_bytes()).await;
    }
    let out = match tokio::time::timeout(SEND_WAIT + Duration::from_secs(5), child.wait_with_output()).await {
        Ok(Ok(o)) => o,
        _ => return Sent::Failed("curl".into()),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let (resp, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    match code.trim().parse::<u16>() {
        Ok(c) if c > 0 => sent_of(c, resp),
        _ => Sent::Failed(format!("curl {}", out.status.code().unwrap_or(-1))),
    }
}

/// Someone used this computer's keyboard or mouse within \`AWAY\`; false when it cannot be told.
async fn busy() -> bool {
    let away = Duration::from_secs(rapp_push::AWAY);
    #[cfg(target_os = "macos")]
    {
        let args: Vec<String> = rapp_update::IOREG_ARGS.iter().map(|a| a.to_string()).collect();
        let out = tokio::task::spawn_blocking(move || {
            use rapp_update::Runner;
            rapp_update::runner::SystemRunner.run(rapp_update::runner::IOREG, &args)
        })
        .await;
        matches!(out, Ok(Ok(o)) if o.code == 0 && rapp_update::parse_hid_idle(&o.stdout).is_some_and(|d| d < away))
    }
    #[cfg(windows)]
    {
        crate::update_win::idle().is_some_and(|d| d < away)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = away;
        false
    }
}

/// How the loop reaches the outside: the clock, whether someone is here, and the gateway. Faked in tests.
pub(crate) trait World: Send + Sync {
    fn now(&self) -> u64;
    fn busy(&self) -> impl std::future::Future<Output = bool> + Send;
    fn send(&self, body: Value) -> impl std::future::Future<Output = Sent> + Send;
}

struct Real;

impl World for Real {
    fn now(&self) -> u64 {
        now()
    }
    async fn busy(&self) -> bool {
        busy().await
    }
    async fn send(&self, body: Value) -> Sent {
        post(format!("{}/v1/send", gateway()), body).await
    }
}

/// Feeds the session lists from \`lists\` to a tracker and, every \`TICK\`, sends what is due; returns when \`lists\`
/// closes or no phone is registered any more.
pub(crate) async fn drive(state: &State, mut lists: mpsc::Receiver<Value>, world: &impl World) {
    let mut tracker = Tracker::default();
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            l = lists.recv() => match l {
                Some(l) => tracker.feed(&l, world.now()),
                None => return,
            },
            _ = tick.tick() => {
                let regs = regs(state);
                if regs.phones.is_empty() {
                    return;
                }
                if !tracker.any() {
                    continue;
                }
                let phones: Vec<Phone> = regs.phones.iter().map(|r| Phone {
                    fp: r.fp.clone(), quiet: r.quiet, tz: r.tz, muted: r.muted.clone(), watching: watched(state, &r.fp),
                }).collect();
                let here = Here { busy: world.busy().await };
                let device = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone().unwrap_or_default();
                // Only what the gateway took counts as told; a failed one comes up again here when its retry is due,
                // if it still should go then. At worst one push goes twice (sent, but the answer was lost).
                for due in tracker.pending(&phones, here, world.now()) {
                    let Some(body) = regs.get(&due.fp).and_then(|reg| body(reg, &due, &device)) else {
                        // Cannot be sent at all: not tried again.
                        tracker.sent(&due, world.now());
                        continue;
                    };
                    match world.send(body).await {
                        Sent::Ok => {
                            tracker.sent(&due, world.now());
                            state.log.event(Lvl::Info, "push_sent", json!({"n": due.n}));
                        }
                        Sent::Gone => {
                            let fp = due.fp.clone();
                            let _ = change(state, |r| r.remove(&fp));
                            state.log.event(Lvl::Info, "push_gone", json!({}));
                        }
                        Sent::Failed(why) => {
                            let now = world.now();
                            match tracker.failed(&due, now) {
                                Some(at) => state.log.event(Lvl::Warn, "push_failed", json!({"why": why, "retry_in": at - now})),
                                None => state.log.event(Lvl::Warn, "push_given_up", json!({"why": why})),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The task: nothing at all while no phone is registered; otherwise this device's session lists into \`drive\`.
pub fn spawn(state: Arc<State>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            if regs(&state).phones.is_empty() {
                // A change wakes it; the minute bounds a wake that came between the look and the wait.
                tokio::select! {
                    _ = state.push.changed.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                }
                continue;
            }
            let (tx, rx) = mpsc::channel(16);
            let feed = async {
                loop {
                    if let Ok(mut w) = crate::term::watch_local(&state).await {
                        while let Ok(Some(list)) = w.next().await {
                            if tx.send(list).await.is_err() {
                                return;
                            }
                        }
                    }
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                        _ = state.push.changed.notified() => {}
                    }
                }
            };
            tokio::select! {
                () = drive(&state, rx, &Real) => {}
                () = feed => {}
            }
        }
    })
}

#[cfg(test)]
mod tests;
