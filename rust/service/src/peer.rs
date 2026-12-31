//! Device-to-device side of A (spec §2.3): direct QUIC connections (auth first) and
//! the request handler.

use crate::state::{Peer, State};
use crate::workers;
use anyhow::Result;
use quinn::{Connection, Endpoint};
use rapp_net::addr::is_private;
use rapp_net::crypto::ct_eq;
use rapp_net::line::{err, ok, read_json, read_line_max, write_json, LineTooLong, MAX_LINE, PROFILE_LINE};
use rapp_net::log::{clean_name, Lvl};
use rapp_net::msg::Op;
use rapp_conn::{hello_server, quic_facts, Door, Facts, LockStarted, Me, Pipe, Role};
use rapp_net::quic::{bi, splice_metered, Meter};
use rapp_wire::tls::{alpn, ALPN_DEVICE};
use rapp_wire::Key;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

const AUTH_WAIT: Duration = Duration::from_secs(10);
/// How long a wrong device password stalls the hello before `bad password` (spec §5.2).
const WRONG_DELAY: Duration = Duration::from_secs(1);
/// How long a session that ended while a newer one runs on its app waits for the worker to say
/// it was taken over (the worker drops the connection first, then reports).
const TAKEOVER_WAIT: Duration = Duration::from_secs(1);

pub async fn accept_loop(state: Arc<State>, endpoint: Endpoint) {
    while let Some(incoming) = endpoint.accept().await {
        let state = state.clone();
        tokio::spawn(async move {
            if let Ok(conn) = incoming.await {
                serve_conn(state, conn).await;
            }
        });
    }
}

async fn serve_conn(state: Arc<State>, conn: Connection) {
    let remote = conn.remote_address();
    let private = is_private(remote.ip());
    let mut peer = Peer { addr: remote.to_string(), name: None, id: None, path: if private { "lan" } else { "direct" }, fp: None, guest: false };
    // A public computer lets nobody in, whatever the protocol: before the ALPN branch.
    if state.is_public() {
        state.log.event(Lvl::Warn, "rejected", peer.fields(json!({"reason": "public"})));
        conn.close(crate::public_watch::CLOSE_PUBLIC.into(), crate::public_watch::PUBLIC_DEVICE.as_bytes());
        return;
    }
    // Registered before any check, so a password change while B is still saying hello closes it.
    state.conns.add_quic(&conn);
    if alpn(&conn).as_deref() == Some(ALPN_DEVICE) {
        return serve_device(state, conn, peer).await;
    }
    let reason = match tokio::time::timeout(AUTH_WAIT, auth(&state, &conn, private, &mut peer)).await {
        Ok(Ok(None)) => None,
        Ok(Ok(Some(reason))) => Some(reason),
        Err(_) => Some("timeout".to_string()),
        // Gone before saying anything (a dropped probe): nothing worth recording.
        Ok(Err(_)) => {
            conn.close(1u32.into(), b"auth failed");
            return;
        }
    };
    if let Some(reason) = reason {
        state.log.event(Lvl::Warn, "auth_fail", peer.fields(json!({"reason": reason})));
        // Give the error line a moment to arrive before closing.
        let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
        conn.close(1u32.into(), b"auth failed");
        return;
    }
    while let Ok(pair) = conn.accept_bi().await {
        let (state, peer) = (state.clone(), peer.clone());
        tokio::spawn(async move {
            if let Err(e) = serve_request(&state, Box::new(bi(pair)), peer).await {
                state.log.msg(Lvl::Warn, format!("{remote}: {e:#}"));
            }
        });
    }
}

/// A `rapp/2` connection: B must show a certificate, and its first stream starts with a hello that
/// the key or `paired.json` vouches for. The request that follows the hello is served on that stream.
async fn serve_device(state: Arc<State>, conn: Connection, mut peer: Peer) {
    let remote = conn.remote_address();
    let refuse = |peer: &Peer, reason: &str| {
        state.log.event(Lvl::Warn, "trust", peer.with_fp8(peer.fields(json!({"result": "refused", "reason": reason}))));
        state.sec_ledger.add(crate::sec::ledger::refused(peer, reason));
    };
    let facts = match quic_facts(&conn, &state.identity.fp, Role::Server) {
        Ok(f) => f,
        Err(e) => {
            refuse(&peer, &format!("{e:#}"));
            conn.close(1u32.into(), b"auth failed");
            return;
        }
    };
    peer.fp = Some(facts.peer);
    let hello = async {
        let mut pipe: Pipe = Box::new(bi(conn.accept_bi().await?));
        greet(&state, &mut pipe, &facts, &mut peer).await?;
        anyhow::Ok(pipe)
    };
    let pipe = match tokio::time::timeout(AUTH_WAIT, hello).await {
        Ok(Ok(p)) => p,
        failed => {
            let reason = match failed {
                Ok(Err(e)) => format!("{e:#}"),
                _ => "timeout".to_string(),
            };
            refuse(&peer, &reason);
            // Give the `not trusted` line a moment to arrive before closing.
            let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
            conn.close(1u32.into(), b"auth failed");
            return;
        }
    };
    let serve = |pipe: Pipe, state: Arc<State>, peer: Peer, conn: Connection| {
        tokio::spawn(async move {
            // A stream cut off by the connection closing is not worth a line.
            if let Err(e) = serve_request(&state, pipe, peer).await {
                if conn.close_reason().is_none() {
                    state.log.msg(Lvl::Warn, format!("{remote}: {e:#}"));
                }
            }
        });
    };
    // A device that reaches this one on the LAN is there: when this one reaches it through the relay, its LAN is
    // tried again at once (`Outbound::lan_seen`; the id is checked by that device's welcome before anything goes there).
    if let (true, Some(id)) = (peer.path == "lan", peer.id.as_deref()) {
        state.outbound.lan_seen(id, remote.ip());
    }
    serve(pipe, state.clone(), peer.clone(), conn.clone());
    while let Ok(pair) = conn.accept_bi().await {
        serve(Box::new(bi(pair)), state.clone(), peer.clone(), conn.clone());
    }
}

/// A's side of the hello on a `rapp/2` stream or a relayed one: B must be in `paired.json`, or
/// prove the key and give the device password (spec §5.1). Sets `peer.name` and logs the `trust`
/// line; on failure `hello_server` has already replied why.
pub(crate) async fn greet(state: &State, pipe: &mut Pipe, facts: &Facts, peer: &mut Peer) -> Result<()> {
    // The generation is read under the same lock as the password: `set_password` clears the list
    // under it too, so a login checked against a password since changed is not added.
    let (id, name, key, password, generation) = {
        let cfg = state.cfg.lock().unwrap();
        let key = cfg.key.as_deref().and_then(|k| k.parse::<Key>().ok());
        (cfg.id.clone().unwrap_or_default(), cfg.name.clone(), key, cfg.password.clone(), state.paired.generation())
    };
    let me = Me { id: &id, name: &name, key: key.as_ref() };
    let door = Door { password: &password, tries: &state.tries, wrong_delay: WRONG_DELAY, generation };
    let greeted = match hello_server(pipe, facts, &me, &state.paired, &door).await {
        Ok(g) => g,
        Err(e) => {
            if e.is::<LockStarted>() {
                let lock = rapp_conn::TRY_LOCK.as_secs();
                state.log.event(Lvl::Warn, "password_locked", peer.fields(json!({"fp": facts.peer.to_string(), "misses": rapp_conn::TRY_MAX, "lock_secs": lock})));
                let mut e = crate::sec::ledger::event_of(peer, "password_locked");
                e.fp8 = Some(facts.peer.short());
                state.sec_ledger.add(e);
            }
            return Err(e);
        }
    };
    peer.name = Some(clean_name(&greeted.name)).filter(|n| !n.is_empty());
    peer.guest = greeted.guest;
    peer.id = greeted.id.clone();
    let result = if greeted.logged_in {
        "logged_in"
    } else if greeted.guest {
        "guest"
    } else {
        "known"
    };
    state.log.event(Lvl::Info, "trust", peer.fields(json!({"fp": greeted.fp.to_string(), "result": result})));
    let mut e = crate::sec::ledger::event_of(peer, "trust");
    (e.fp8, e.result) = (Some(greeted.fp.short()), Some(result.into()));
    state.sec_ledger.add(e);
    Ok(())
}

/// The first stream must be `{"op":"auth",...}`. None when it passed, else the reason;
/// `peer.name` picks up the name B declared, cleaned.
/// Err only when B never opened a stream (a dropped probe).
async fn auth(state: &State, conn: &Connection, private: bool, peer: &mut Peer) -> Result<Option<String>> {
    let mut s: Pipe = Box::new(bi(conn.accept_bi().await?));
    let declared = |n: Option<String>| n.map(|n| clean_name(&n)).filter(|n| !n.is_empty());
    let reply = match read_json(&mut s).await.map(serde_json::from_value) {
        Err(_) => err("bad request"),
        Ok(Ok(Op::Auth { password, name })) => {
            peer.name = declared(name);
            match password {
                Some(p) if private => {
                    let cfg = state.cfg.lock().unwrap().clone();
                    if ct_eq(&p, &cfg.password) {
                        // Named so B can check the ID behind an `id@ip` it was given (§2.3).
                        ok(json!({"id": cfg.id, "name": cfg.name}))
                    } else {
                        err("bad password")
                    }
                }
                Some(_) => err("password auth only from private networks"),
                None => err("auth required"),
            }
        }
        _ => err("auth required"),
    };
    // The attempt is recorded even when B is already gone.
    let _ = reply_and_finish(&mut s, reply.clone()).await;
    Ok(reply["error"].as_str().map(str::to_string))
}

async fn reply_and_finish<W: AsyncWrite + Unpin>(s: &mut W, v: Value) -> Result<()> {
    write_json(s, &v).await?;
    s.shutdown().await?;
    Ok(())
}

/// A request that reached a public computer (relayed streams and channels come here, not through `serve_conn`).
pub(crate) async fn refuse_public(state: &State, mut s: Pipe, peer: &Peer) -> Result<()> {
    state.log.event(Lvl::Warn, "rejected", peer.fields(json!({"reason": "public"})));
    reply_and_finish(&mut s, err("public device")).await
}

/// One request on an authenticated stream (a direct QUIC stream, or a relayed one).
pub async fn serve_request(state: &Arc<State>, mut s: Pipe, peer: Peer) -> Result<()> {
    if state.is_public() {
        return refuse_public(state, s, &peer).await;
    }
    let v = read_request(&mut s).await?;
    serve_value(state, s, v, peer).await
}

/// The line of a request: `MAX_LINE` long at most, but for `host_set` and `host_init`, which may carry an avatar
/// (`PROFILE_LINE`, as the `host_profile` reply).
pub(crate) async fn read_request<R: tokio::io::AsyncRead + Unpin>(s: &mut R) -> Result<Value> {
    let line = read_line_max(s, PROFILE_LINE).await?.ok_or_else(|| anyhow::anyhow!("stream closed"))?;
    let v: Value = serde_json::from_str(&line)?;
    if line.len() > MAX_LINE && !matches!(v["op"].as_str(), Some("host_set" | "host_init")) {
        return Err(anyhow::Error::new(LineTooLong(MAX_LINE)));
    }
    Ok(v)
}

/// The `list_apps` reply: the apps, A's missing permissions (newer macOS hosts only), what this
/// device can serve, what system it is and its rApp version (both shown on its column in B's overview).
fn list_apps_reply(
    apps: Value,
    perms: Option<Value>,
    caps: Value,
    resident: Option<crate::supervise::Resident>,
    prelogin: bool,
) -> Value {
    let mut r = json!({"apps": apps, "capabilities": caps, "os": workers::os_name(), "version": env!("CARGO_PKG_VERSION")});
    if let Some(perms) = perms {
        r["permissions"] = perms;
    }
    if let Some(resident) = resident {
        r["resident"] = json!(resident.as_str());
    }
    if prelogin {
        r["prelogin"] = json!(true);
    }
    ok(r)
}

/// The answer to `Ping`: `v`, this version, and `now`, this device's clock (Unix milliseconds).
pub(crate) fn ping_reply() -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    ok(json!({"v": env!("CARGO_PKG_VERSION"), "now": now}))
}

/// A guest that has not logged in since (a login on another connection puts its fingerprint in `paired.json`, and
/// then this connection is as good as any).
pub(crate) fn still_guest(state: &State, peer: &Peer) -> bool {
    peer.guest && !peer.fp.is_some_and(|fp| state.paired.contains(&fp))
}

/// What a guest may ask: during Phase 0 cross-device Host communication verification
/// (`docs/superpowers/specs/2026-12-16-rapp-host-comm-security-design.md`), a key-verified guest (`peer.fp.is_some()`)
/// on a non-public computer may use the service-to-service Host communication, terminal, resource, share and status
/// channels without a prior device-password login. Vault secrets (`AuthGet`), exec-permission policy (`Trust`,
/// `SetTrust`), Host cron `approve`, and GUI desktop/app screen sessions (`Open`, `ListApps`, `ListInstalled`,
/// `WatchScreen`, `HandOver`) still require a paired device. Not `mux`: `relay_link` serves that before `serve_value`,
/// and each request inside it comes back here.
pub(crate) fn guest_may(_state: &State, v: &Value) -> bool {
    match serde_json::from_value::<Op>(v.clone()) {
        Ok(
            Op::Ping
            | Op::StateSink { .. }
            | Op::ListShares
            | Op::Forward { .. }
            | Op::KvmUdp { .. }
            | Op::Shares
            | Op::Share { .. }
            | Op::Unshare { .. }
            | Op::TermCmd { .. }
            | Op::RiskTerm { .. }
            | Op::AdoptTerm { .. }
            | Op::ListTerms
            | Op::WatchTerms
            | Op::PushReg { .. }
            | Op::AppCmd { .. }
            | Op::ResList { .. }
            | Op::ResDir { .. }
            | Op::ResFind { .. }
            | Op::ResGet { .. }
            | Op::ResPreview { .. }
            | Op::ResPut { .. }
            | Op::ResOpen { .. }
            | Op::ResLink { .. }
            | Op::Load { .. }
            | Op::WatchLoad
            | Op::Components
            | Op::WatchComponents
            | Op::SetComponent { .. }
            | Op::AiUsage
            | Op::WatchAiUsage
            | Op::AiUsageTasks { .. }
            | Op::AiUsageDaily { .. }
            | Op::AiUsageRefresh
            | Op::HostProfile { .. }
            | Op::HostGet
            | Op::HostSet { .. }
            | Op::HostInit { .. }
            | Op::HostAct { .. }
            | Op::Diag { .. }
            | Op::CanvasList { .. }
            | Op::CanvasFiles { .. }
            | Op::ProjectFile { .. }
            | Op::CanvasPlace { .. },
        ) => true,
        Ok(Op::HostCron { ref act, .. }) => act != "approve",
        _ => false,
    }
}

/// The request `v`, already read from `s`. `mux` is not served here (it is only meaningful as the
/// first request of a relayed stream, `channel::serve`): on a direct connection, or inside a
/// channel, it is an unknown op.
/// The requests whose bytes through the relay share the pacer's bucket on this side: files. Port forwards and channels
/// do not (峻哥 2026-12-31: 转发免限速).
#[cfg(feature = "full")]
pub(crate) fn paced(op: &Op) -> bool {
    matches!(op, Op::ResGet { .. } | Op::ResPreview { .. } | Op::ResPut { .. })
}

pub async fn serve_value(state: &Arc<State>, mut s: Pipe, v: Value, peer: Peer) -> Result<()> {
    if state.is_public() {
        return refuse_public(state, s, &peer).await;
    }
    if still_guest(state, &peer) && !guest_may(state, &v) {
        // What it asked is named (never its arguments): the 访问记录 says what a guest tried.
        state.log.event(Lvl::Info, "guest_refused", peer.fields(json!({"op": v["op"]})));
        return reply_and_finish(&mut s, err("password required")).await;
    }
    match serde_json::from_value(v) {
        Ok(Op::ListApps) => {
            let r = match workers::list_apps(state).await {
                Ok((apps, perms)) => list_apps_reply(apps, perms, workers::capabilities(state), state.resident, state.prelogin),
                Err(e) => err(&e.to_string()),
            };
            log_request(state, &peer, json!({"op": "list_apps"}), &r);
            reply_and_finish(&mut s, r).await
        }
        // Read-only, asked when a menu opens: a success writes nothing (like `logs`); failures stay visible.
        Ok(Op::ListInstalled) => {
            let r = match workers::list_installed(state).await {
                Ok(apps) => ok(json!({"apps": apps})),
                Err(e) => err(&e.to_string()),
            };
            if r["ok"] != true {
                log_request(state, &peer, json!({"op": "list_installed"}), &r);
            }
            reply_and_finish(&mut s, r).await
        }
        Ok(Op::Logs(q)) => {
            let dir = state.log_dir.clone();
            let r = match tokio::task::spawn_blocking(move || rapp_net::logq::query(&dir, &q, std::time::SystemTime::now())).await {
                Ok(v) => ok(v),
                Err(e) => err(&e.to_string()),
            };
            // Read-only and polled: a success writes nothing (like ping); failures stay visible. The security event ledger
            // keeps a success too, once per device per `LOGS_EVERY` (security patrol spec §7.2.1).
            if r["ok"] != true {
                log_request(state, &peer, json!({"op": "logs"}), &r);
            } else if let Some(e) = crate::sec::ledger::request(&peer, &json!({"op": "logs"}), "ok") {
                state.sec_ledger.add(e);
            }
            reply_and_finish(&mut s, r).await
        }
        // Presence probe: no access-log line (A's 访问记录 must not fill with probes). With this version and this clock, for
        // `rapp doctor --net` (reliability step 1 §7.4); an older device answers without them.
        Ok(Op::Ping) => reply_and_finish(&mut s, ping_reply()).await,
        // Device load (device-load spec §10): whoever may `list_apps` may ask. Polled like `ping`: a success writes
        // nothing. Without sampling (pre-login) it is an unknown op, as on an older device; with the 系统资源 component
        // switched off, `component_off`.
        #[cfg(feature = "full")]
        Ok(Op::Load { history, top }) if state.load.is_some() => {
            let r = crate::load::serve::reply(state, history, top);
            if r["ok"] != true {
                log_request(state, &peer, json!({"op": "load"}), &r);
            }
            reply_and_finish(&mut s, r).await
        }
        #[cfg(feature = "full")]
        Ok(Op::WatchLoad) if state.load.is_some() => crate::load::serve::follow(state, &mut s).await,
        Ok(Op::Open { app, side, .. }) if state.prelogin_mode.is_some() => {
            let pre = state.prelogin_mode.unwrap();
            if let Err(why) = pre.allows_app(&app) {
                let r = err(why);
                log_request(state, &peer, open_fields(&app, side, false), &r);
                return reply_and_finish(&mut s, r).await;
            }
            open(state, s, &app, side, false, peer).await
        }
        Ok(_) if state.prelogin_mode.is_some() => {
            let why = if state.prelogin_mode.unwrap().occupied {
                crate::prelogin::REASON_OCCUPIED
            } else {
                "not available before login"
            };
            reply_and_finish(&mut s, err(why)).await
        }
        Ok(
            op @ (Op::ListTerms
            | Op::WatchTerms
            | Op::OpenTerm { .. }
            | Op::RenameTerm { .. }
            | Op::SetTermApps { .. }
            | Op::RestoreTerms { .. }
            | Op::ForgetTerms { .. }
            | Op::CleanTerms { .. }
            | Op::CleanUndo { .. }
            | Op::EndTerm { .. }
            | Op::RiskTerm { .. }
            | Op::AdoptTerm { .. }
            | Op::ParkTerm { .. }
            | Op::ResumeTerm { .. }
            | Op::EndedTerms { .. }
            | Op::TermRecord { .. }
            | Op::ReplyTerm { .. }),
        ) => crate::term::request(state, &mut s, &peer, op).await,
        Ok(op @ Op::TermCmd { .. }) => crate::term_cmd::far::serve(state, s, &peer, op).await,
        // A phone's push registration (push spec §3.1): for whoever may watch the sessions.
        #[cfg(feature = "full")]
        Ok(op @ Op::PushReg { .. }) => {
            let r = crate::push::request(state, &peer, &op);
            reply_and_finish(&mut s, r).await
        }
        // `rapp app` from another device, which has logged in here.
        #[cfg(feature = "full")]
        Ok(op @ Op::AppCmd { .. }) => crate::app_cmd::serve(state, s, &peer, op).await,
        #[cfg(feature = "full")]
        Ok(op @ (Op::ResList { .. } | Op::ResDir { .. } | Op::ResFind { .. } | Op::ResGet { .. } | Op::ResPreview { .. } | Op::ResPut { .. } | Op::ResOpen { .. } | Op::ResLink { .. })) => {
            // A file through the relay, on its own stream or a channel's, gives way to the sessions here (pace-fair).
            let s = if peer.path == "relay" && paced(&op) { state.pacer.wrap(s) } else { s };
            crate::res::serve::request(state, s, &peer, op).await
        }
        // Told again and again that an open document changed (live documents spec §5.2): not for a guest.
        #[cfg(feature = "full")]
        Ok(op @ Op::DocWatch { .. }) => crate::docs::serve::request(state, s, &peer, op).await,
        // Its notes, versions and changes (step 2 spec §13.1): not for a guest either.
        #[cfg(feature = "full")]
        Ok(op) if op.is_doc() => crate::docs::serve::request(state, s, &peer, op).await,
        Ok(op @ (Op::WatchLabels | Op::SetLabel { .. } | Op::ResetLabel { .. })) => {
            crate::labels::request(state, &mut s, &peer, op).await
        }
        Ok(Op::Open { app, .. }) if rapp_term::id::is_term(&app) => crate::term::open(state, &mut s, &app, peer).await,
        // 看一眼 (peek spec): polled from B's session list, so a success writes nothing; failures stay visible.
        #[cfg(feature = "full")]
        Ok(Op::Peek { app, rules }) => {
            let r = match crate::peek::look(state, &app, &rules).await {
                Ok(v) => ok(v),
                Err(e) => err(&format!("{e:#}")),
            };
            if r["ok"] != true {
                log_request(state, &peer, json!({"op": "peek", "app": app}), &r);
            }
            reply_and_finish(&mut s, r).await
        }
        Ok(Op::Open { app, side, follow }) => open(state, s, &app, side, follow, peer).await,
        // Follow the screen (macOS, the owner only): who is on it, and giving it to the login window.
        Ok(op @ (Op::WatchScreen | Op::HandOver)) => crate::screen::serve(state, s, op, &peer).await,
        Ok(Op::ListShares) => crate::forward::serve_list(state, s, peer).await,
        Ok(op @ (Op::Shares | Op::Share { .. } | Op::Unshare { .. })) => crate::sharing::serve(state, s, op, peer).await,
        Ok(Op::Forward { port }) => crate::forward::serve_forward(state, s, port, peer).await,
        Ok(Op::KvmUdp { port }) => crate::forward::serve_kvm_udp(state, s, port, peer).await,
        #[cfg(feature = "full")]
        Ok(op @ Op::StateSink { .. }) => crate::sink::serve(state, s, op, peer).await,
        #[cfg(feature = "full")]
        Ok(op @ Op::SetService { .. }) => crate::companion::serve(state, s, op, peer).await,
        Ok(op @ Op::NoLock { .. }) => crate::no_lock::serve(state, s, op, peer).await,
        #[cfg(feature = "full")]
        Ok(Op::AuthGet) => crate::auth::serve(state, s, peer).await,
        // The trust record and its page (exec-permission spec §4.3), and the rules of approve-tier (spec §3.8): a key-trusted
        // device only.
        Ok(op @ (Op::Trust | Op::SetTrust { .. } | Op::SetApprove { .. })) => crate::trust_cmd::request(state, s, &peer, op).await,
        // Components (components spec §8.1): reading and watching like `load`, never logged on success.
        #[cfg(feature = "full")]
        Ok(op @ (Op::Components | Op::WatchComponents | Op::SetComponent { .. })) => {
            crate::components::serve::request(state, s, &peer, op).await
        }
        #[cfg(feature = "full")]
        Ok(
            op @ (Op::AiUsage
            | Op::WatchAiUsage
            | Op::AiUsageTasks { .. }
            | Op::AiUsageDaily { .. }
            | Op::AiUsageRefresh
            | Op::AiUsageLink { .. }
            | Op::AiUsageClear),
        ) => crate::ai_usage::serve::request(state, s, &peer, op).await,
        // The Host's profile (Host profile spec §4.7): a key-trusted device only.
        #[cfg(feature = "full")]
        Ok(Op::HostProfile { avatar }) => crate::host::serve::request(state, s, &peer, avatar.as_deref()).await,
        // The Host's settings and putting a Host to work (Host settings spec §6): a key-trusted device only.
        #[cfg(feature = "full")]
        Ok(op @ (Op::HostGet | Op::HostSet { .. } | Op::HostInit { .. } | Op::HostCron { .. } | Op::HostAct { .. })) => {
            crate::host::settings::request(state, s, &peer, op).await
        }
        // The canvas file channel (canvas spec §9, D30, D31): a key-trusted device only.
        #[cfg(feature = "full")]
        Ok(op @ (Op::CanvasList { .. } | Op::CanvasFiles { .. } | Op::ProjectFile { .. } | Op::CanvasPlace { .. })) => {
            crate::canvas::request(state, s, &peer, op).await
        }
        // 主机资源诊断 (resource-diag spec §8): a key-trusted device only.
        #[cfg(feature = "full")]
        Ok(op @ Op::Diag { .. }) => crate::diag::request(state, s, &peer, op).await,
        // `rapp chat` from a phone or tablet (round-table spec §7): a paired key-trusted device only.
        #[cfg(feature = "full")]
        Ok(op @ Op::Chat { .. }) => crate::chat::request(state, s, &peer, op).await,
        // The security check (security patrol spec §7.2): a paired key-trusted device only, never a guest.
        Ok(op @ (Op::SecFindings { .. } | Op::SecScan | Op::SecLs { .. } | Op::SecAct { .. })) => {
            let r = crate::sec::ops::request(state, &peer, op).await;
            reply_and_finish(&mut s, r).await
        }
        _ => reply_and_finish(&mut s, err("unknown op")).await,
    }
}

/// `request {peer, name?, id?, path, op, app?, side?, fp8?, result}`; result is "ok" or the error text. Into the security
/// event ledger too, unless it only lists (security patrol spec §7.2.1).
pub(crate) fn log_request(state: &State, peer: &Peer, what: Value, reply: &Value) {
    let result = reply["error"].as_str().unwrap_or("ok");
    let lvl = if result == "ok" { Lvl::Info } else { Lvl::Warn };
    let kept = crate::sec::ledger::request(peer, &what, result);
    let mut fields = peer.with_fp8(peer.fields(what));
    fields["result"] = json!(result);
    state.log.event(lvl, "request", fields);
    if let Some(e) = kept {
        state.sec_ledger.add(e);
    }
}

/// `{"app","side"?,"follow"?}` for the open's log lines.
fn open_fields(app: &str, side: bool, follow: bool) -> Value {
    let mut v = json!({"op": "open", "app": app});
    if side {
        v["side"] = json!(true);
    }
    if follow {
        v["follow"] = json!(true);
    }
    v
}

async fn open(state: &Arc<State>, mut s: Pipe, app: &str, side: bool, follow: bool, peer: Peer) -> Result<()> {
    // Refused while an install goes in; counts as remote use for the auto-update.
    #[cfg(feature = "full")]
    if let Err(e) = crate::update::begin_open(state) {
        let r = err(e);
        log_request(state, &peer, open_fields(app, side, follow), &r);
        return reply_and_finish(&mut s, r).await;
    }
    let opened = match workers::start_session(state, app, follow).await {
        Ok(w) => w,
        Err(e) => {
            let e = format!("{e:#}");
            if e.contains("missing permission") {
                workers::refresh_permissions(state, false).await;
            }
            let r = err(&e);
            log_request(state, &peer, open_fields(app, side, follow), &r);
            return reply_and_finish(&mut s, r).await;
        }
    };
    let result = splice_session(state, &mut s, app, side, follow, &opened, &peer).await;
    workers::end_counted(state, &opened.key, opened.gen);
    result
}

async fn splice_session(
    state: &Arc<State>,
    s: &mut Pipe,
    app: &str,
    side: bool,
    follow: bool,
    opened: &workers::Opened,
    peer: &Peer,
) -> Result<()> {
    let mut tcp = match TcpStream::connect(("127.0.0.1", opened.port)).await {
        Ok(t) => t,
        Err(e) => {
            let r = err(&format!("worker unreachable: {e}"));
            log_request(state, peer, open_fields(app, side, follow), &r);
            return reply_and_finish(s, r).await;
        }
    };
    tcp.set_nodelay(true)?;
    // The worker learns who this is (by our end's port) before B can say hello (R2).
    if let (false, Some(name)) = (side, &peer.name) {
        let port = tcp.local_addr()?.port();
        workers::tell(state, &opened.key, json!({"cmd": "peer", "port": port, "name": name, "id": peer.id}).to_string());
    }
    let reply = ok(json!({"token": opened.token}));
    log_request(state, peer, open_fields(app, side, follow), &reply);
    // Registered before B hears `ok`, so worker events B triggers find their sid.
    let (sid, kick, taken) = state.add_session(peer, (app, &opened.key), side, opened.follows.is_some());
    // The screen may have changed since the route was chosen; then this one moves too.
    if let Some(routed_on) = &opened.follows {
        crate::screen::recheck(state, sid, routed_on);
    }
    let mut fields = peer.session_fields(app, side, sid);
    state.log.event(Lvl::Info, "session_start", fields.clone());
    state.sec_ledger.add(crate::sec::ledger::event_of(peer, "session_start"));
    let (meter, began) = (Meter::default(), Instant::now());
    let reason = match write_json(s, &reply).await {
        Err(e) => format!("{e:#}"),
        Ok(()) => {
            crate::cm::ensure_running(state);
            tokio::select! {
                r = splice_metered(s, &mut tcp, &meter) => match r {
                    Ok(()) => "closed".to_string(),
                    Err(e) => format!("{e:#}"),
                },
                _ = kick.notified() => state.kick_reason(sid).unwrap_or("kicked").to_string(),
            }
        }
    };
    let (reason, by) = match taken_over(state, &opened.key, sid, side, &reason, &taken).await {
        Some(by) => ("taken over".to_string(), by),
        None => (reason, None),
    };
    if !state.end_session(sid) {
        return Ok(()); // the stopping service already wrote its end line
    }
    // The meter counts on B's stream: read from B = up (B→A), written to B = down.
    let (up, down) = meter.get();
    fields["secs"] = json!(began.elapsed().as_secs());
    (fields["up"], fields["down"], fields["reason"]) = (json!(up), json!(down), json!(reason));
    if let Some(by) = by {
        fields["by"] = json!(by);
    }
    state.log.event(Lvl::Info, "session_end", fields);
    Ok(())
}

/// Whether a viewing session that just ended was taken over, and by whom. The worker's own
/// `taken over` report decides, however the splice ended; a kick wins. Fallback (R10): it closed
/// cleanly while a newer session runs on the same worker → taken over by that one.
async fn taken_over(
    state: &State,
    worker: &str,
    sid: u64,
    side: bool,
    reason: &str,
    taken: &tokio::sync::Notify,
) -> Option<Option<String>> {
    if side || reason == "kicked" || reason == crate::screen::SCREEN_CHANGED {
        return None;
    }
    if let Some(by) = state.taken_over(sid) {
        return Some(by);
    }
    let newer = state.newer_session(worker, sid)?;
    let _ = tokio::time::timeout(TAKEOVER_WAIT, taken.notified()).await;
    state.taken_over(sid).or_else(|| (reason == "closed").then_some(newer.name))
}

#[cfg(all(test, feature = "full"))]
mod paced_tests {
    use super::paced;
    use rapp_net::msg::Op;
    use serde_json::json;

    /// Through the relay, files share the pacer's bucket; port forwards do not (pace-fair).
    #[test]
    fn files_are_paced_forwards_are_not() {
        let op = |v| serde_json::from_value::<Op>(v).unwrap();
        assert!(paced(&op(json!({"op":"res_get","term":"t","path":"/p"}))));
        assert!(!paced(&op(json!({"op":"forward","port":8101}))));
        assert!(!paced(&op(json!({"op":"kvm_udp","port":5353}))));
        assert!(!paced(&op(json!({"op":"res_list","term":"t","path":"/p"}))));
    }
}

#[cfg(test)]
mod list_apps_tests {
    use super::list_apps_reply;
    use serde_json::json;

    #[test]
    fn list_apps_reply_carries_version() {
        let r = list_apps_reply(json!([]), None, json!({"graphical": true}), None, false);
        assert_eq!(r["version"], env!("CARGO_PKG_VERSION"));
        assert!(r.get("permissions").is_none());
        assert!(r.get("resident").is_none());
        assert!(r.get("prelogin").is_none());
        assert_eq!(r["capabilities"]["graphical"], true);
        assert_eq!(r["os"], crate::workers::os_name());
        let r = list_apps_reply(json!([]), Some(json!({"accessibility": true})), json!({}), None, false);
        assert_eq!(r["permissions"]["accessibility"], true);
        assert_eq!(r["version"], env!("CARGO_PKG_VERSION"));
        let r = list_apps_reply(json!([]), None, json!({}), Some(crate::supervise::Resident::User), true);
        assert_eq!(r["resident"], "user");
        assert_eq!(r["prelogin"], true);
    }
}

#[cfg(test)]
mod read_request_tests {
    use super::read_request;
    use rapp_net::line::{LineTooLong, MAX_LINE};
    use serde_json::json;

    fn line(op: &str) -> Vec<u8> {
        let mut b = serde_json::to_vec(&json!({"op": op, "avatar": "A".repeat(MAX_LINE)})).unwrap();
        b.push(b'\n');
        b
    }

    /// An avatar makes `host_set` and `host_init` longer than any other request, which stays held to `MAX_LINE`.
    #[tokio::test]
    async fn only_the_host_settings_carry_an_avatar() {
        for op in ["host_set", "host_init"] {
            assert_eq!(read_request(&mut line(op).as_slice()).await.unwrap()["op"], op);
        }
        let e = read_request(&mut line("host_profile").as_slice()).await.unwrap_err();
        assert_eq!(e.downcast_ref::<LineTooLong>().map(|t| t.0), Some(MAX_LINE));
        assert_eq!(read_request(&mut &b"{\"op\":\"ping\"}\n"[..]).await.unwrap(), json!({"op": "ping"}));
        // The answer says this version and this clock (reliability step 1 §7.4).
        let p = crate::peer::ping_reply();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert_eq!((&p["ok"], &p["v"]), (&json!(true), &json!(env!("CARGO_PKG_VERSION"))));
        assert!(p["now"].as_u64().is_some_and(|t| t.abs_diff(now) < 60_000), "{p}");
    }

    /// An avatar-sized (about 700 KB, base64) `host_set` line is taken whole and is still a `host_set`.
    #[tokio::test]
    async fn an_avatar_sized_host_set_is_accepted() {
        let png = [b"\x89PNG\r\n\x1a\n".to_vec(), vec![7u8; 520 * 1024]].concat();
        let avatar = data_encoding::BASE64.encode(&png);
        assert!(avatar.len() > 690 * 1024 && avatar.len() < rapp_net::line::PROFILE_LINE);
        let mut b = serde_json::to_vec(&json!({"op": "host_set", "rev": "r", "avatar": avatar})).unwrap();
        b.push(b'\n');
        let v = read_request(&mut b.as_slice()).await.unwrap();
        match serde_json::from_value::<rapp_net::msg::Op>(v).unwrap() {
            rapp_net::msg::Op::HostSet { avatar: Some(a), .. } => assert!(a.len() > 690 * 1024),
            op => panic!("{op:?}"),
        }
    }
}
