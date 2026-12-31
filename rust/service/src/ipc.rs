//! Local IPC (spec §3): TCP on 127.0.0.1 and, on Unix, the socket `<home>/ipc.sock` (mode 0600, for
//! programs that a sandbox lets reach a path but not a port). Both speak the same protocol: first line
//! `{"token":…}` (from `ipc.token`), then JSON-line commands. No reply to a good token line; a bad one
//! gets an error and EOF.
//!
//! [`OWNER_ONLY`] (the device password, the shared key, the relay) also want the owner's token, from `owner.token`, on the
//! first line (`{"token":…,"owner":…}`, for the whole connection) or in the command (`"owner"`) (SF-261213-31 ①); without
//! it `status` leaves out the password:
//! the Host's sandbox opens `ipc.token` and the socket, so that `rapp` works there, but not that file. The app and the
//! person's own terminal read it; the Host, and what it starts in its sandbox, do not.

use crate::state::State;
#[cfg(feature = "full")]
use crate::update;
use anyhow::Result;
use rapp_conn::Pipe;
use rapp_net::crypto::ct_eq;
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::{read_recent, Lvl};
use serde_json::{json, Value};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, BufReader};
use tokio::net::TcpListener;

/// How long `hosts` waits for each device's list of shares: the LAN addresses in `hosts.json`
/// and the ones the relay knows cost one `DIRECT_WAIT` each list, and the relayed request follows.
pub(crate) const HOSTS_WAIT: Duration = Duration::from_secs(6);
/// How long another device has to answer `host_act`: it waits up to 50 s for its Host, and the request up to 60 s for its
/// reply once it is on its way (`rapp_conn::dial::reply_wait`); the time to reach the device comes on top.
const HOST_ACT_WAIT: Duration = Duration::from_secs(75);

/// Numbers the IPC connections, so that each GUI's `gui_windows` count is its own.
static CONN_IDS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Forgets a connection's `gui_windows` count when it ends, however it ends.
struct Windows<'a>(&'a State, u64);

impl Drop for Windows<'_> {
    fn drop(&mut self) {
        self.0.activity.drop_conn(self.1);
    }
}

/// The program that sent a command, for work that is to end when that program does.
pub(crate) struct Asker(tokio::sync::watch::Receiver<bool>);

impl Asker {
    /// For work nobody waits on: never gone.
    pub fn never() -> Asker {
        Asker(tokio::sync::watch::channel(false).1)
    }

    /// Once it has closed its connection; never, while it is there.
    pub async fn gone(&self) {
        if self.0.clone().wait_for(|gone| *gone).await.is_err() {
            std::future::pending().await
        }
    }
}

/// `work` to its end, which it finds itself: it is told when the program at the other end of `near` goes away, not cut
/// off. What that program sends meanwhile stays unread, and from then on it is not looked whether it is still there.
pub(crate) async fn attended<T, F: Future<Output = T>>(near: &mut (impl AsyncBufRead + Unpin), work: impl FnOnce(Asker) -> F) -> T {
    let (tell, asker) = tokio::sync::watch::channel(false);
    let mut work = std::pin::pin!(work(Asker(asker)));
    tokio::select! {
        r = &mut work => return r,
        more = near.fill_buf() => {
            let _ = tell.send(!more.is_ok_and(|b| !b.is_empty()));
        }
    }
    work.await
}

/// What only the app and the person's own terminal may ask: what gives away or changes the device password, the shared
/// key or the relay. With it, anything that reaches the IPC could pair a device of its own (SF-261213-08 review, item 1).
/// Also which device keeps the full tier of the center's backups, and restoring one: the owner says where the private data
/// goes, and a restore replaces the whole center (reliability spec §9.8). And a line said as the owner in their own
/// round-table window (`chat_say_owner`, round-table spec §9 rule 6): with it a Host could put words in the owner's mouth.
/// The microphone too (rapp-voice spec §4): a recording, and its words, are the owner's to start and take, and only the app may be
/// the one that records; the Host and what it starts would otherwise hear the room. Picking a Host's face or voice, and
/// starting its onboarding or asking for three more (onboard spec R4.2): the owner's choice, never a Host's.
/// And any Host's wardrobe but one's own (round-table data spec 2026-12-31 §3.2); and which theme and recruit every device
/// shows (`rt_set_own`, §2): a Host only puts candidates in.
pub const OWNER_ONLY: [&str; 25] = [
    "connect", "show_key", "set_password", "set_relay", "center_backup_set", "center_restore", "host_look_set", "chat_say_owner",
    "voice_serve", "voice_start", "voice_stop", "host_face_pick", "host_face_seal", "host_face_voice", "host_wear_any", "rt_set_own", "sec_on", "sec_off", "sec_ok", "sec_quiet",
    "sec_mine", "sec_act", "sec_revoke", "host_onboard_start", "host_onboard_again",
];
/// The answer to one of [`OWNER_ONLY`] without the owner's token.
pub const OWNER_REFUSED: &str = "owner only";

/// The two tokens of the IPC: `ipc.token`'s, for every command, and `owner.token`'s, for [`OWNER_ONLY`] too.
#[derive(Clone)]
pub struct Tokens {
    pub ipc: String,
    pub owner: String,
}

/// Whether `cmd` comes from the owner: its connection said the owner's token on its first line (`by_owner`), or it
/// does itself.
fn from_owner(cmd: &Value, owner: &str, by_owner: bool) -> bool {
    by_owner || cmd["owner"].as_str().is_some_and(|t| ct_eq(t, owner))
}

pub async fn serve(state: Arc<State>, listener: TcpListener, token: Tokens) {
    while let Ok((tcp, _)) = listener.accept().await {
        let peer = match (tcp.peer_addr(), tcp.local_addr()) {
            (Ok(p), Ok(l)) => crate::origin::Peer::Tcp { peer: p.port(), ipc: l.port() },
            _ => crate::origin::Peer::Sock(None),
        };
        spawn_conn(&state, tcp, &token, peer);
    }
}

/// `peer`: how the program at the other end is reached, to tell which process it is (external-risk card spec §4.1).
fn spawn_conn(state: &Arc<State>, stream: impl AsyncRead + AsyncWrite + Send + Unpin + 'static, token: &Tokens, peer: crate::origin::Peer) {
    let (state, token) = (state.clone(), token.clone());
    tokio::spawn(async move {
        if let Err(e) = conn(&state, stream, &token, peer).await {
            state.log.msg(Lvl::Warn, format!("ipc: {e:#}"));
        }
    });
}

/// The socket entrance: the same connections as the TCP one. A failed accept (out of file
/// descriptors, say) is logged and tried again after a pause, never a busy loop and never the end of the entrance.
#[cfg(unix)]
pub async fn serve_sock(state: Arc<State>, listener: tokio::net::UnixListener, token: Tokens) {
    loop {
        match listener.accept().await {
            Ok((sock, _)) => {
                let pid = peer_pid(&sock);
                spawn_conn(&state, sock, &token, crate::origin::Peer::Sock(pid))
            }
            Err(e) => {
                state.log.event(Lvl::Warn, "ipc_sock_accept_failed", json!({"err": e.to_string()}));
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    }
}

/// The pid of the process at the other end of `sock`, which tells the terminal a command was run in when its `RAPP_TERM`
/// is not there or no more (host send spec §4.1); none when the system does not say.
#[cfg(unix)]
fn peer_pid(sock: &tokio::net::UnixStream) -> Option<u32> {
    sock.peer_cred().ok()?.pid().and_then(|p| u32::try_from(p).ok())
}

/// Binds the socket at `path`, mode 0600. An old socket there (a service that was killed) is
/// replaced; anything else there is an error, and is left alone.
#[cfg(unix)]
pub fn bind_sock(path: &std::path::Path) -> Result<tokio::net::UnixListener> {
    use anyhow::Context;
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() => std::fs::remove_file(path).with_context(|| format!("remove old {}", path.display()))?,
        Ok(_) => anyhow::bail!("{} exists and is not a socket", path.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("look at {}", path.display())),
    }
    let listener = tokio::net::UnixListener::bind(path).with_context(|| format!("bind {}", path.display()))?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).with_context(|| format!("chmod {}", path.display()))?;
    Ok(listener)
}

async fn conn<S: AsyncRead + AsyncWrite + Send + Unpin + 'static>(
    state: &Arc<State>,
    stream: S,
    tokens: &Tokens,
    peer: crate::origin::Peer,
) -> Result<()> {
    let token = tokens.ipc.as_str();
    // As before: the process the socket tells, none for TCP. Where a request comes from, `origin` says (looked up only when
    // there is a card marked 外部风险).
    let peer_pid = match peer {
        crate::origin::Peer::Sock(p) => p,
        crate::origin::Peer::Tcp { .. } => None,
    };
    let mut origin = crate::origin::Origin::new(peer);
    let (r, mut w) = tokio::io::split(stream);
    // `Lines::next_line` is cancel-safe, so it can sit in `select!` with the change feed.
    let mut lines = BufReader::new(r).lines();
    let first: Value = serde_json::from_str(&lines.next_line().await?.unwrap_or_default()).unwrap_or_default();
    if !first["token"].as_str().is_some_and(|t| ct_eq(t, token)) {
        return write_json(&mut w, &err("bad token")).await;
    }
    // The app says the owner's token once, for all it asks on this connection.
    let by_owner = first["owner"].as_str().is_some_and(|t| ct_eq(t, &tokens.owner));
    let mut feed: Option<tokio::sync::watch::Receiver<u64>> = None;
    let windows = Windows(state, CONN_IDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    // Dropped when this function returns: every `update_apply`/`update_rollback` on this
    // connection gets its own receiver and sees the connection close (K21).
    let (_closed, closed) = tokio::sync::watch::channel(());
    // Set by a `pipe` that opened: from then on the connection carries that port's bytes.
    let mut piped: Option<Pipe> = None;
    // Set by `watch_load`: from then on the connection carries the load stream.
    let mut watching = false;
    // Set by `term_watch` to its `device`: from then on the connection carries that one's terminal lists.
    let mut watching_terms: Option<Value> = None;
    // Set by `watch_components`: from then on the connection carries the component list.
    let mut watching_components = false;
    // Set by `watch_ai_usage`: from then on the connection carries the AI usage snapshots.
    let mut watching_ai = false;
    // Set by `subscribe` with `views` from the owner (rApp's window): from then on the connection carries `rapp view`'s
    // targets too (rapp-view spec §3).
    let mut views: Option<tokio::sync::broadcast::Receiver<Value>> = None;
    // Set by `voice_serve` (the app, which records from then on) and `voice_start` (a recording's lines) (rapp-voice spec).
    let mut voice_app = false;
    let mut voice_start: Option<Value> = None;
    while piped.is_none() && !watching && watching_terms.is_none() && !watching_components && !watching_ai && !voice_app && voice_start.is_none() {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let cmd: Value = serde_json::from_str(&line).unwrap_or_default();
                // From a card marked 外部风险 next to nothing goes (external-risk card spec §5).
                let card = match crate::origin::gate(state, &mut origin, &cmd).await {
                    Ok(card) => card,
                    Err(no) => {
                        write_json(&mut w, &no).await?;
                        continue;
                    }
                };
                let owner = from_owner(&cmd, &tokens.owner, by_owner);
                if !owner && OWNER_ONLY.contains(&cmd["cmd"].as_str().unwrap_or("")) {
                    state.log.event(Lvl::Warn, "owner_only_refused", json!({"cmd": cmd["cmd"]}));
                    write_json(&mut w, &err(OWNER_REFUSED)).await?;
                    continue;
                }
                if cmd["cmd"] == "subscribe" {
                    let mut rx = state.changed.subscribe();
                    rx.mark_unchanged();
                    feed = Some(rx);
                    #[cfg(feature = "full")]
                    if cmd["views"] == true && owner {
                        views = Some(state.views.listen());
                    }
                }
                #[cfg(feature = "full")]
                let mut wipe_asked = false;
                let reply = match cmd["cmd"].as_str().unwrap_or("") {
                    "permissions" => {
                        let perms = crate::workers::refresh_permissions(state, cmd["prompt"] == true).await;
                        ok(json!({"permissions": perms}))
                    }
                    "permissions_reset" => {
                        let mut r = crate::workers::reset_permissions(state).await;
                        r["ok"] = json!(true);
                        r
                    }
                    #[cfg(feature = "full")]
                    "update_check" if update::by_installer(state) => update::not_owner(),
                    // `wait`: reply once the check is done (`rapp update check`), not right away.
                    #[cfg(feature = "full")]
                    "update_check" if cmd["wait"] == true => match parse_update_proxy(&cmd) {
                        Ok(proxy) => {
                            update::check_now(state, proxy).await;
                            ok(json!({}))
                        }
                        Err(e) => err(&e),
                    },
                    #[cfg(feature = "full")]
                    "update_check" => match parse_update_proxy(&cmd) {
                        Ok(proxy) => {
                            let state = state.clone();
                            tokio::spawn(async move { update::check_now(&state, proxy).await });
                            ok(json!({}))
                        }
                        Err(e) => err(&e),
                    },
                    #[cfg(feature = "full")]
                    "update_apply" => {
                        update::apply(state, cmd["confirm_signature_change"] == true, by(&cmd), closed.clone()).await
                    }
                    #[cfg(feature = "full")]
                    "update_rollback" => update::rollback(state, by(&cmd), closed.clone()).await,
                    // The GUI's remote windows other than text terminals: they keep the auto-update out.
                    "gui_windows" => match cmd["count"].as_u64() {
                        Some(n) => {
                            state.activity.set_windows(windows.1, n as usize);
                            ok(json!({}))
                        }
                        None => err("count"),
                    },
                    // `rapp view` (rapp-view spec): the window's answer only from the window, which says the owner's token.
                    // What a Host said on another device (rt-doc-open) is the owner's to open: a Host or its crew could
                    // otherwise read another Host's files through it.
                    #[cfg(feature = "full")]
                    "view" if !cmd["from"].is_null() && !owner => {
                        state.log.event(Lvl::Warn, "owner_only_refused", json!({"cmd": "view"}));
                        json!({"ok": false, "code": "denied", "error": crate::view::OWNER_VIEW})
                    }
                    #[cfg(feature = "full")]
                    "view" => attended(lines.get_mut(), |asker| crate::view::ipc(state, &cmd, asker)).await,
                    #[cfg(feature = "full")]
                    "view_done" if owner => crate::view::done(state, &cmd),
                    #[cfg(feature = "full")]
                    "view_done" => err(OWNER_REFUSED),
                    "shares" => crate::share_cmds::shares(state, &cmd).await,
                    "share" => crate::share_cmds::share(state, &cmd).await,
                    "unshare" => crate::share_cmds::unshare(state, &cmd).await,
                    "lease" => crate::share_cmds::lease(state, &cmd).await,
                    "unlease" => crate::share_cmds::unlease(state, &cmd).await,
                    "hosts" => hosts(state, &cmd).await,
                    "hosts_ping" => hosts_ping(state).await,
                    "relay_check" => crate::relay_out::check(state).await,
                    #[cfg(feature = "full")]
                    "state" => crate::companion::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "center_backup" => crate::center_backup::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "center_backup_set" => crate::center_backup::set_ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "center_restore" => crate::center_backup::restore_ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "emit" => emit_reply(&state.outbox, &cmd),
                    #[cfg(feature = "full")]
                    "gather_add" => crate::gather::add_ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "gather_ls" => crate::gather::ls_ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "who_check" => crate::who::check_ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "who_scan" => crate::who::scan_ipc(state, &cmd).await,
                    // The security check (spec 2026-12-28, plan 2026-12-30): asked of the computer that sums up when `device`
                    // names another.
                    // The security crew (plan 2026-12-30 phase 3): who asks is told by the process and the terminal it runs in, never by
                    // what the request says; putting one on duty is the owner's (their token) or the Host's.
                    #[cfg(feature = "full")]
                    "sec_crew" | "sec_note" => {
                        let by = crate::sec::crew::asker(state, origin.pid().await).await;
                        match cmd["cmd"].as_str() {
                            Some("sec_crew") => crate::sec::crew::crew_ipc(state, &cmd, owner, by).await,
                            _ => crate::sec::crew::note_ipc(state, &cmd, by).await,
                        }
                    }
                    // Revoking a device of the family through the relay (P4 plan design 3): this computer's own, never `device`.
                    "sec_revoke" => crate::sec::revoke::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "sec_ls" | "sec_scan" | "sec_act" if cmd["device"].is_string() => sec_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "sec_status" | "sec_ls" | "sec_show" | "sec_scan" | "sec_on" | "sec_off" | "sec_ok" | "sec_quiet" | "sec_mine" | "sec_act" => {
                        crate::sec::ipc(state, &cmd).await
                    }
                    // Phase 1: the relay's digest of this tenant, through the rules.
                    #[cfg(not(feature = "full"))]
                    "sec_scan" => crate::sec::scan_ipc(state, &cmd).await,
                    // The canvas file channel (canvas spec §9, D30), for this device's repos.
                    #[cfg(feature = "full")]
                    "canvas_list" | "canvas_files" | "project_file" | "canvas_place" => crate::canvas::ipc(state, &cmd).await,
                    // Live documents (step 2 spec §10): the same as another device asks.
                    #[cfg(feature = "full")]
                    c if c.starts_with("doc_") => crate::docs::serve::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "auth_give" => crate::auth::give(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "auth_take" => crate::auth::take(state, &cmd),
                    #[cfg(feature = "full")]
                    "auth_get" => crate::auth::get(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "auth_ls" => crate::auth::list(state),
                    #[cfg(feature = "full")]
                    "auth_log" => crate::auth::log_lines(state),
                    #[cfg(feature = "full")]
                    "load" => crate::load::serve::reply(state, cmd["history"] == true, cmd["top"] == true),
                    #[cfg(feature = "full")]
                    "load_all" => load_all(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "chat_ls" | "chat_log" | "chat_seen" | "chat_seat" | "chat_unsay" => crate::chat::ipc(state, &cmd).await,
                    "trust_ls" => crate::trust_cmd::list(state),
                    "trust_close" => crate::trust_cmd::close(state, &cmd),
                    #[cfg(feature = "full")]
                    "components" if cmd["device"].is_string() => components_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "components" => crate::components::serve::list(state),
                    #[cfg(feature = "full")]
                    "ai_usage_daily" | "ai_usage_tasks" if cmd["device"].is_string() => ai_usage_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "ai_usage" | "ai_usage_daily" | "ai_usage_budget" | "ai_usage_tasks" | "ai_usage_refresh" | "ai_usage_link" | "ai_usage_clear" => {
                        crate::ai_usage::serve::ipc(state, &cmd).await
                    }
                    #[cfg(feature = "full")]
                    "tokens_all" => tokens_all(state, &cmd).await,
                    // `rapp metric` (roundtable spec §10).
                    #[cfg(feature = "full")]
                    c if c.starts_with("metric_") => crate::metric::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "host_health" => crate::host::health::reply(state).await,
                    // `rapp host tally`, `rapp host look` (self-appearance spec §10.1): to look at only, no permission reads them.
                    #[cfg(feature = "full")]
                    "host_tally" => crate::host::tally_serve::reply(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "host_look" | "host_look_set" => crate::host::look::ipc(state, &cmd).await,
                    // `rapp host face` (host-face spec §8.1): picking and sealing are the owner's (`OWNER_ONLY`).
                    #[cfg(feature = "full")]
                    "host_face" | "host_face_pick" | "host_face_seal" | "host_face_voice" => crate::host::face::ipc(state, &cmd).await,
                    // `rapp host onboard` (onboard spec §4): starting and asking for three more are the owner's (`OWNER_ONLY`).
                    #[cfg(feature = "full")]
                    "host_onboard" | "host_onboard_start" | "host_onboard_again" => crate::host::onboard::ipc(state, &cmd).await,
                    // `rapp host wear` (round-table data spec §3.2): another Host's wardrobe is the owner's to change.
                    #[cfg(feature = "full")]
                    "host_wear" | "host_wear_any" => crate::host::wear::ipc(state, &cmd).await,
        // `rapp rt …`: the round table's themes and recruits, in the center service.
        #[cfg(feature = "full")]
        "rt_set" | "rt_set_own" => crate::host::rtset::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "host_profile" if cmd["device"].is_string() => host_profile_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "host_profile" => crate::host::serve::reply(state, cmd["avatar"].as_str()).await,
                    #[cfg(feature = "full")]
                    "host_get" | "host_set" | "host_init" | "host_cron" | "host_act" if cmd["device"].is_string() => host_settings_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "host_get" | "host_set" | "host_init" | "host_cron" | "host_act" => crate::host::settings::ipc(state, &cmd).await,
                    // `rapp host send`: the process at the other end tells which terminal it runs in. Once the command line
                    // hangs up (Ctrl-C) no send of it is begun, and another device is no longer asked.
                    #[cfg(feature = "full")]
                    "host_send" => {
                        let mut gone = false;
                        let left = async {
                            left(lines.get_mut()).await;
                            gone = true;
                        };
                        let reply = crate::host::send::ipc(state, &cmd, peer_pid, card.as_ref(), left).await;
                        if gone {
                            // Closed altogether, most likely.
                            let _ = write_json(&mut w, &reply).await;
                            return Ok(());
                        }
                        reply
                    }
                    // `rapp chat say` / `stop`: as `host_send` and `term_send` (they go by them); `note` by who calls, as they.
                    // `rapp chat say --owner` (`chat_say_owner`): the owner's token was checked above ([`OWNER_ONLY`]), and a
                    // card marked 外部风险 never gets here (`origin::gate`); it is the owner's, whatever process sent it.
                    #[cfg(feature = "full")]
                    "chat_say" | "chat_stop" | "chat_note" | "chat_say_owner" => {
                        let (cmd, peer_pid) = crate::origin::by_process(state, &mut origin, &cmd, peer_pid).await;
                        let mut gone = false;
                        let left = async {
                            left(lines.get_mut()).await;
                            gone = true;
                        };
                        let reply = match cmd["cmd"].as_str() {
                            Some("chat_note") => {
                                drop(left);
                                // By the process, never by the terminal it names; none: the system does not say.
                                let by = match origin.pid().await {
                                    Some(_) => Some(origin.term(state).await.map(|(term, _)| term)),
                                    None => None,
                                };
                                crate::chat::notes::ipc(state, &cmd, by, card.as_ref()).await
                            }
                            Some("chat_say") => crate::chat::say(state, &cmd, peer_pid, card.as_ref(), None, left).await,
                            // Never from a card, however it got here: refused as `origin::gate` refuses it.
                            Some("chat_say_owner") if card.is_some() => {
                                drop(left);
                                crate::origin::refused()
                            }
                            Some("chat_say_owner") => crate::chat::say(state, &cmd, None, None, Some(crate::host::send::Owner::Desk), left).await,
                            _ => crate::chat::stop(state, &cmd, peer_pid, left).await,
                        };
                        if gone {
                            let _ = write_json(&mut w, &reply).await;
                            return Ok(());
                        }
                        reply
                    }
                    // `rapp host adopt` / `release` (adopt-term spec §2.3): by the process at the other end, never by what it says.
                    #[cfg(feature = "full")]
                    "host_adopt" => {
                        let pid = origin.pid().await.or(peer_pid);
                        let mut gone = false;
                        let left = async {
                            left(lines.get_mut()).await;
                            gone = true;
                        };
                        let reply = crate::host::adopt::ipc(state, &cmd, pid, left).await;
                        if gone {
                            let _ = write_json(&mut w, &reply).await;
                            return Ok(());
                        }
                        reply
                    }
                    // 主机资源诊断 (resource-diag spec §8).
                    #[cfg(feature = "full")]
                    "diag" if cmd["device"].is_string() => diag_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "diag" => crate::diag::ipc(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "watch_ai_usage" => {
                        watching_ai = true;
                        continue;
                    }
                    // `rapp voice` (rapp-voice spec): the app's connection that records, and a recording's.
                    #[cfg(feature = "full")]
                    "voice_serve" => {
                        voice_app = true;
                        continue;
                    }
                    #[cfg(feature = "full")]
                    "voice_start" => {
                        voice_start = Some(cmd);
                        continue;
                    }
                    #[cfg(feature = "full")]
                    "voice_stop" => crate::voice::stop(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "voice_cancel" => crate::voice::cancel(state, &cmd),
                    // `components::serve::follow` writes every line itself.
                    #[cfg(feature = "full")]
                    "watch_components" => {
                        watching_components = true;
                        continue;
                    }
                    #[cfg(feature = "full")]
                    "set_component" if cmd["device"].is_string() => components_at(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "set_component" => crate::components::serve::ipc_set(state, &cmd).await,
                    // `serve::follow` writes the first line itself.
                    #[cfg(feature = "full")]
                    "watch_load" => {
                        watching = true;
                        continue;
                    }
                    // `term::follow_local` (`term_cmd::far::follow` for another device) writes every line itself.
                    "term_watch" => {
                        watching_terms = Some(cmd["device"].clone());
                        continue;
                    }
                    // The `rapp term` commands; `term_open` is the app's. The process at the other end tells the terminal one was
                    // run in when its `RAPP_TERM` is no more.
                    "term_ls" | "term_find" | "term_open_cmd" | "term_send" | "term_read" | "term_end" | "term_park" | "term_resume"
                    | "term_keep" | "term_hist" | "term_show" | "term_risk" | "term_clean" | "term_clean_undo" => {
                        // Answers and taking a mark off go by the process, never by what it says (spec §4.3).
                        let (cmd, peer_pid) = crate::origin::by_process(state, &mut origin, &cmd, peer_pid).await;
                        let mut gone = false;
                        let left = async {
                            left(lines.get_mut()).await;
                            gone = true;
                        };
                        let reply = crate::term_cmd::handle(state, &cmd, peer_pid, left).await;
                        if gone {
                            // Closed altogether, most likely.
                            let _ = write_json(&mut w, &reply).await;
                            return Ok(());
                        }
                        reply
                    }
                    // `rapp app`, for this device or another.
                    #[cfg(feature = "full")]
                    "app_ls" | "app_send" | "app_wait" | "app_read" | "app_clear" | "app_key" => {
                        let mut gone = false;
                        let left = async {
                            left(lines.get_mut()).await;
                            gone = true;
                        };
                        let reply = crate::app_cmd::handle(state, &cmd, left).await;
                        if gone {
                            // Closed altogether, most likely.
                            let _ = write_json(&mut w, &reply).await;
                            return Ok(());
                        }
                        reply
                    }
                    "term_open" => {
                        let mut req = json!({"op": "open", "app": cmd["app"].as_str().unwrap_or("")});
                        for k in ["shell", "from"] {
                            if let Some(v) = cmd[k].as_str() {
                                req[k] = json!(v);
                            }
                        }
                        crate::term::local_logged(state, &req, Duration::from_secs(30)).await
                    }
                    // The app's 「清理」 of this computer's terminals (term-clean spec §7): a person here. Never a command run in a
                    // terminal of rApp's, which would be a crew passing for the app (§5).
                    "term_clean_app" | "term_clean_undo_app" => match origin.term(state).await {
                        Some(_) => err("only person"),
                        None => {
                            let here = state.cfg.lock().unwrap_or_else(|e| e.into_inner()).id.clone();
                            let req = app_clean(&cmd, here);
                            let wait = match req["op"] == "clean_undo" {
                                true => crate::term::restore_wait(&strings(&cmd["keys"])).max(Duration::from_secs(45)),
                                false => Duration::from_secs(30),
                            };
                            crate::term::local_logged(state, &req, wait).await
                        }
                    },
                    // A new terminal that came after its 新建 was given up in the app (SF-261213-33): ended, as `end_term` ends one.
                    "term_close" => {
                        let req = json!({"op": "end", "term": cmd["term"].as_str().unwrap_or("")});
                        crate::term::local(state, &req, Duration::from_secs(15)).await
                    }
                    "term_front" => {
                        let req = json!({"op": "front", "term": cmd["term"].as_str().unwrap_or("")});
                        crate::term::local(state, &req, Duration::from_secs(15)).await
                    }
                    // 复位窗口 of one of this machine's terminals (SF-261211-03).
                    "term_reset" => {
                        let req = json!({"op": "reset", "term": cmd["term"].as_str().unwrap_or("")});
                        crate::term::local(state, &req, Duration::from_secs(15)).await
                    }
                    "term_saved" => crate::term::local(state, &json!({"op": "saved"}), Duration::from_secs(30)).await,
                    "term_restore" => {
                        let keys: Vec<String> = cmd["keys"]
                            .as_array()
                            .map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect())
                            .unwrap_or_default();
                        let wait = crate::term::restore_wait(&keys);
                        crate::term::local_logged(state, &json!({"op": "restore", "keys": keys}), wait).await
                    }
                    "term_forget" => crate::term::local(state, &json!({"op": "forget", "keys": []}), Duration::from_secs(30)).await,
                    // Only here: no other device can have a record deleted. Never without keys: a mistake must not become all of them.
                    "term_delete" => match serde_json::from_value::<Vec<String>>(cmd["keys"].clone()) {
                        Ok(keys) if !keys.is_empty() => {
                            crate::term::local(state, &json!({"op": "delete", "keys": keys}), Duration::from_secs(30)).await
                        }
                        _ => err("keys"),
                    },
                    // `main` is told only once the reply has been written (below): it stops, wipes and exits.
                    #[cfg(feature = "full")]
                    "wipe" if state.applock.is_some() => {
                        wipe_asked = true;
                        ok(json!({}))
                    }
                    "wipe" => err("wipe not available"),
                    #[cfg(feature = "full")]
                    "res_add" => crate::res::local::add(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "res_ls" => res_ls(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "res_get" => {
                        let (far, at) = tokio::sync::watch::channel((0, 0));
                        let work = attended(lines.get_mut(), |asker| crate::res::fetch::get(state, &cmd, far, asker));
                        telling(work, at, &mut w, "got", cmd["progress"] == true).await
                    }
                    #[cfg(feature = "full")]
                    "res_open" => crate::res::there::ask(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "res_dir" => crate::res::dir::ask(state, &cmd).await,
                    // The app's tap on what a session said (rt-doc-open): the owner's only, as `view` with `from` is.
                    #[cfg(feature = "full")]
                    "res_find" if owner => crate::res::find::ask(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "res_find" => err(OWNER_REFUSED),
                    #[cfg(feature = "full")]
                    "res_link" => crate::res::link::ask(state, &cmd).await,
                    #[cfg(feature = "full")]
                    "res_put" => {
                        let (far, at) = tokio::sync::watch::channel((0, 0));
                        let work = attended(lines.get_mut(), |asker| res_put(state, &cmd, far, asker));
                        telling(work, at, &mut w, "sent", cmd["progress"] == true).await
                    }
                    // `rapp tv` (rapp-tv spec): who switched is the terminal the process runs in, never what it says.
                    #[cfg(feature = "full")]
                    c if c.starts_with("tv_") => {
                        let term = if matches!(c, "tv_ls" | "tv_now") { None } else { origin.term(state).await };
                        crate::chat::tv_ipc::ipc(state, &cmd, crate::chat::tv_ipc::Caller { term, owner }).await
                    }
                    "pipe" => match pipe(state, &cmd).await {
                        Ok((p, path)) => {
                            piped = Some(p);
                            ok(json!({"path": path}))
                        }
                        Err(e) => err(&e),
                    },
                    // The device password is the owner's to see, as `connect`'s string is.
                    "status" if !owner => {
                        let mut st = state.status();
                        if let Some(m) = st.as_object_mut() {
                            m.remove("password");
                        }
                        st
                    }
                    _ => handle(state, &cmd),
                };
                // Asked for even when the client hung up before reading the reply.
                let written = write_json(&mut w, &reply).await;
                #[cfg(feature = "full")]
                if wipe_asked {
                    state.wipe.send_replace(true);
                }
                written?;
            }
            changed = async { feed.as_mut().expect("guarded").changed().await }, if feed.is_some() => {
                if changed.is_err() { return Ok(()) }
                write_json(&mut w, &json!({"event":"changed"})).await?;
            }
            view = async { views.as_mut().expect("guarded").recv().await }, if views.is_some() => match view {
                Ok(mut v) => {
                    v["event"] = json!("view");
                    write_json(&mut w, &v).await?;
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(_) => views = None,
            },
        }
    }
    if let Some(device) = watching_terms {
        let mut near = tokio::io::join(lines.into_inner(), w);
        return match crate::term_cmd::target(state, &device) {
            Ok(None) => crate::term::follow_local(state, &mut near).await,
            Ok(Some((id, _))) => crate::term_cmd::far::follow(state, &id, &mut near).await,
            Err(e) => crate::term::finish(&mut near, &err(e)).await,
        };
    }
    #[cfg(feature = "full")]
    if voice_app {
        return crate::voice::serve(state, lines.into_inner(), &mut w).await;
    }
    #[cfg(feature = "full")]
    if let Some(cmd) = voice_start {
        return crate::voice::start(state, &cmd, &mut lines.into_inner(), &mut w).await;
    }
    #[cfg(feature = "full")]
    if watching_ai {
        let mut near = tokio::io::join(lines.into_inner(), w);
        return crate::ai_usage::serve::follow(state, &mut near).await;
    }
    #[cfg(feature = "full")]
    if watching_components {
        let mut near = tokio::io::join(lines.into_inner(), w);
        return crate::components::serve::follow(state, &mut near).await;
    }
    #[cfg(feature = "full")]
    if watching {
        let mut near = tokio::io::join(lines.into_inner(), w);
        return crate::load::serve::follow(state, &mut near).await;
    }
    let Some(mut far) = piped else { return Ok(()) };
    // The reader's buffer may already hold bytes the client sent right behind the command line,
    // so the stream is read through it, never through the socket underneath.
    let mut near = tokio::io::join(lines.into_inner(), w);
    // However the stream ends (closed, reset), that is the port's business, not an IPC failure.
    let meter = rapp_net::quic::Meter::default();
    let tick = rapp_net::quic::TRAFFIC_TICK;
    let _ = rapp_net::quic::splice_watched(&mut near, &mut far, &meter, tick, || state.activity.touch()).await;
    Ok(())
}

/// `work` to its end, which is a transfer that leaves `(moved, size)` in `far`. With `progress`, lines `{<what>: moved, "size"}`
/// go to `w` meanwhile (`send::telling`); when one fails, so does the reply.
async fn telling<T, W: AsyncWrite + Unpin>(work: impl Future<Output = T>, far: tokio::sync::watch::Receiver<(u64, u64)>, w: &mut W, what: &str, progress: bool) -> T {
    if !progress {
        return work.await;
    }
    let near = &tokio::sync::Mutex::new(w);
    let tell = |moved, size| async move {
        let _ = write_json(&mut **near.lock().await, &json!({what: moved, "size": size})).await;
    };
    rapp_conn::res::send::telling(work, far, tell).await
}

/// Completes when the client closes its end. Never once it has sent something more, which stays in the buffer.
async fn left<R: AsyncRead + Unpin>(r: &mut BufReader<R>) {
    if r.fill_buf().await.is_ok_and(|b| !b.is_empty()) {
        std::future::pending::<()>().await;
    }
}

fn handle(state: &State, cmd: &Value) -> Value {
    match cmd["cmd"].as_str().unwrap_or("") {
        "status" => state.status(),
        "subscribe" => ok(json!({})),
        // Nothing but whether the asker may ask anything (the gate before this answers a card marked 外部风险).
        "risk_check" => ok(json!({})),
        "set_name" => crate::own_name::set(state, cmd),
        "set_password" => match cmd["password"].as_str().filter(|p| !p.is_empty()) {
            Some(p) => set_password(state, p),
            None => err("password required"),
        },
        "set_relay" => set_relay(state, cmd),
        #[cfg(feature = "full")]
        "set_update_proxy" => set_update_proxy(state, cmd),
        "connect" => connect(state),
        "show_key" => ok(json!({"key": state.cfg.lock().unwrap().key})),
        "kick" => match cmd["sid"].as_u64() {
            Some(sid) if state.kick(sid) => ok(json!({})),
            _ => err("unknown sid"),
        },
        #[cfg(feature = "full")]
        "update_status" => ok(update::status_json(state)),
        #[cfg(feature = "full")]
        "update_dismiss" => update::dismiss(state, cmd["version"].as_str().unwrap_or("")),
        #[cfg(feature = "full")]
        "set_update" => update::set(state, cmd["auto_update"].as_bool(), cmd["check_updates"].as_bool()),
        "term" => crate::term::settings(state),
        "set_term" => crate::term::set(state, cmd),
        "set_term_apps" => crate::term::set_apps_local(state, cmd),
        "labels" | "set_label" | "reset_label" => crate::labels::ipc(state, cmd),
        "history" => {
            let limit = cmd["limit"].as_u64().unwrap_or(HISTORY_DEFAULT).min(HISTORY_MAX) as usize;
            ok(json!({"events": read_recent(&state.log_dir, crate::LOG_FILE, in_history, limit)}))
        }
        "set_auto_lock" => match cmd["on"].as_bool() {
            Some(on) => update(state, |c| c.auto_lock = Some(on)),
            None => err("on required"),
        },
        // 有活在跑时不睡 (awake spec §2.3): this device's own settings only.
        #[cfg(feature = "full")]
        "set_awake" => match cmd["on"].as_bool() {
            Some(on) => {
                let r = update(state, |c| c.awake = Some(on));
                if r["ok"] == true {
                    state.log.event(Lvl::Info, "awake_set", json!({"by": "local", "on": on}));
                }
                r
            }
            None => err("on required"),
        },
        "set_no_lock" => match cmd["on"].as_bool() {
            Some(on) => match crate::no_lock::set(state, on, json!({"by": "local"})) {
                Ok(()) => ok(json!({})),
                Err(e) => err(&e),
            },
            None => err("on required"),
        },
        _ => err("unknown cmd"),
    }
}

const HISTORY_DEFAULT: u64 = 50;
const HISTORY_MAX: u64 = 500;

/// 访问记录 (spec §6): sessions, terminal inputs, failed auths, refused requests and blocked input; never side
/// connections, nor the hub's background `watch_terms`, `watch_labels`, `doc_*`, `load` or `watch_load` (polled like `ping`, not a user action).
/// Who sent an `update_apply`/`update_rollback`: `rapp update` says `"by": "cli"`.
#[cfg(feature = "full")]
fn by(cmd: &Value) -> update::By {
    if cmd["by"] == "cli" {
        update::By::Cli
    } else {
        update::By::Gui
    }
}

#[cfg(feature = "full")]
fn parse_update_proxy(cmd: &Value) -> Result<Option<String>, String> {
    match cmd.get("proxy") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => rapp_update::validate_proxy(raw).map(Some),
        Some(_) => Err("代理地址不对".into()),
    }
}

fn in_history(v: &Value) -> bool {
    let shown = match v["ev"].as_str() {
        Some("session_start" | "session_end" | "term_inputs" | "auth_fail" | "rejected" | "input_blocked" | "unlock" | "auto_lock" | "auto_lock_failed"
            | "no_lock_set" | "no_lock_refused" | "no_lock_hold_failed" | "component_set" | "component_refused" | "ai_usage_link" | "ai_usage_link_failed" | "ai_usage_clear" | "ai_usage_refused" | "host_profile_refused"
            | "host_set" | "host_init" | "host_get_refused" | "host_set_refused" | "host_init_refused" | "host_cron"
            | "host_cron_refused" | "diag" | "diag_refused" | "owner_only_refused") => true,
        Some("request") => v["result"] != "ok" && !v["op"].as_str().is_some_and(|op| op.starts_with("doc_")) && !matches!(v["op"].as_str(), Some("watch_terms" | "watch_labels" | "load" | "watch_load" | "components" | "watch_components" | "ai_usage" | "watch_ai_usage" | "ai_usage_daily" | "ai_usage_refresh")),
        _ => false,
    };
    shown && v["side"] != true
}

fn update(state: &State, f: impl FnOnce(&mut crate::config::Config)) -> Value {
    let mut cfg = state.cfg.lock().unwrap();
    f(&mut cfg);
    if let Err(e) = cfg.save(&state.home) {
        return err(&format!("save config: {e:#}"));
    }
    drop(cfg);
    state.notify();
    ok(json!({}))
}

/// This device's connect string (connect-string spec §7): as good as the password, so never logged.
fn connect(state: &State) -> Value {
    let cfg = state.cfg.lock().unwrap().clone();
    let Some(id) = cfg.id else { return err("no id yet") };
    // Far past any password typed by hand; keeps the string one that can be pasted.
    if cfg.password.len() > 256 {
        return err("password too long");
    }
    let addrs = rapp_net::addr::local_ipv4s().into_iter().map(|ip| (ip, state.port).into()).collect();
    let text = rapp_wire::Connect { name: cfg.name, id, addrs, password: cfg.password }.encode();
    ok(json!({"text": text}))
}

/// A new device password (device-password spec §5.3): the devices that logged in with the old
/// one are forgotten and every device connection ends. The same password again changes nothing.
fn set_password(state: &State, password: &str) -> Value {
    // The list is cleared under the config lock that `greet` reads the password under, so a hello
    // checked against the old password finds the list's generation moved on and adds nothing.
    let (cleared, unwritten) = {
        let mut cfg = state.cfg.lock().unwrap();
        if cfg.password == password {
            return ok(json!({}));
        }
        let old = std::mem::replace(&mut cfg.password, password.to_string());
        if let Err(e) = cfg.save(&state.home) {
            cfg.password = old;
            return err(&format!("save config: {e:#}"));
        }
        let cleared = state.paired.list().len();
        // Forgotten in memory either way; only the file may keep the old list.
        (cleared, state.paired.clear().err())
    };
    if let Some(e) = &unwritten {
        state.log.event(Lvl::Warn, "paired_error", json!({"err": format!("{e:#}")}));
    }
    let closed = state.conns.close_all();
    state.log.event(Lvl::Info, "password_changed", json!({"closed": closed, "cleared": cleared}));
    state.sec_ledger.add(crate::sec::ledger::now_event("password_changed"));
    state.notify();
    match unwritten {
        None => ok(json!({})),
        Some(_) => err("password saved, but the list of logged-in devices could not be cleared on disk"),
    }
}

/// `host:port` with a numeric port 1-65535; no resolution here.
fn valid_relay(addr: &str) -> bool {
    addr.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok_and(|p| p != 0))
}

/// Empty `relay` / `key` clear them. Saves, then wakes the relay connection so it starts over.
fn set_relay(state: &State, cmd: &Value) -> Value {
    let text = |k: &str| cmd[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let (relay, key) = (text("relay"), text("key"));
    if key.as_deref().is_some_and(|k| k.parse::<rapp_wire::Key>().is_err()) {
        return err("bad key");
    }
    if relay.as_deref().is_some_and(|a| !valid_relay(a)) {
        return err("bad address");
    }
    let r = update(state, |c| (c.relay, c.key) = (relay, key));
    if r["ok"] == true {
        state.relay_settings.send_modify(|n| *n += 1);
    }
    r
}

/// `set_update_proxy {proxy}` (headless design §5): the proxy of scheduled update checks; null or empty clears it.
#[cfg(feature = "full")]
fn set_update_proxy(state: &State, cmd: &Value) -> Value {
    let proxy = match cmd["proxy"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(p) => match rapp_update::validate_proxy(p) {
            Ok(p) => Some(p),
            Err(_) => return err("bad proxy"),
        },
    };
    update(state, |c| c.update_proxy = proxy)
}

/// What each device in `hosts.json` offers this one, all at the same time: what was asked within
/// `hosts_probe::FRESH_FOR`, else asked now (`fresh`: asked now in any case); one ask per device at a time, and what
/// `pipe_guard` does to every request (hosts-probe spec §3, §4). A device whose last answer from
/// the relay was `unknown id` is said so (`error` `unknown id`), with `held_min` while the relay is not asked about
/// it (`pipe::said_unknown`).
async fn hosts(state: &Arc<State>, cmd: &Value) -> Value {
    let fresh = cmd["fresh"] == true;
    if let Some(known) = crate::pipe::known_ids(&state.home) {
        state.maps.keep_devices(&known);
        state.hosts_probe.keep(&known);
    }
    let asks: Vec<_> = crate::pipe::known_hosts(&state.home)
        .into_iter()
        .map(|h| {
            let state = state.clone();
            tokio::spawn(async move {
                let ask = || async {
                    let listed = state.maps.listed();
                    let got = tokio::time::timeout(HOSTS_WAIT, crate::pipe::shares_of(&state, &h.id)).await;
                    match got {
                        Ok(Ok(shares)) => json!({"shares": reached(&state, &h.id, &h.name, shares, listed).await}),
                        Ok(Err(e)) => json!({"error": e.as_str()}),
                        // Out of time while the way out to the relay fails is that, not the device being away.
                        Err(_) => json!({"error": crate::relay_out::unreached(&state)}),
                    }
                };
                let (row, _) = state.hosts_probe.row(&h.id, fresh, std::time::Instant::now, ask).await;
                let mut v = json!({"id": h.id, "name": h.name});
                for k in ["shares", "error"] {
                    if !row[k].is_null() {
                        v[k] = row[k].clone();
                    }
                }
                if v["error"].is_string() {
                    if let Some(held) = crate::pipe::said_unknown(&state, &h.id) {
                        v["error"] = json!("unknown id");
                        if let Some(left) = held {
                            v["held_min"] = json!(left.as_secs().div_ceil(60));
                        }
                    }
                }
                v
            })
        })
        .collect();
    let mut hosts = Vec::new();
    for ask in asks {
        if let Ok(v) = ask.await {
            hosts.push(v);
        }
    }
    ok(json!({"hosts": hosts}))
}

/// How long `hosts_ping` waits for each device (reliability step 1 §7.4).
const PING_WAIT: Duration = Duration::from_secs(5);

/// `hosts_ping` (`rapp doctor --net`, reliability step 1 §7.4, §7.7): a `Ping` to each device of `hosts.json`, all at once,
/// each for at most `PING_WAIT`. A row: `id`, `name`, `ok`; with `path`, `ms`, and the other's `v` and `skew_ms` (its
/// clock less this one's, at the middle of the wait) when it said them; else `error`.
async fn hosts_ping(state: &Arc<State>) -> Value {
    let asks: Vec<_> = crate::pipe::known_hosts(&state.home)
        .into_iter()
        .map(|h| {
            let state = state.clone();
            tokio::spawn(async move {
                let start = std::time::Instant::now();
                let got = tokio::time::timeout(PING_WAIT, crate::pipe::ping(&state, &h.id)).await;
                let mut v = json!({"id": h.id, "name": h.name});
                match got {
                    Ok(Ok((r, _))) if r["ok"] != true => (v["ok"], v["error"]) = (json!(false), json!(r["error"].as_str().unwrap_or("bad reply"))),
                    Ok(Ok((r, path))) => {
                        let ms = start.elapsed().as_millis() as i64;
                        (v["ok"], v["path"], v["ms"], v["v"]) = (json!(true), json!(path), json!(ms), r["v"].clone());
                        if let Some(there) = r["now"].as_i64() {
                            v["skew_ms"] = json!(there - (now_ms() - ms / 2));
                        }
                    }
                    Ok(Err(e)) => (v["ok"], v["error"]) = (json!(false), json!(e.as_str())),
                    Err(_) => (v["ok"], v["error"]) = (json!(false), json!(crate::relay_out::unreached(&state))),
                }
                v
            })
        })
        .collect();
    let mut hosts = Vec::new();
    for ask in asks {
        if let Ok(v) = ask.await {
            hosts.push(v);
        }
    }
    ok(json!({"hosts": hosts}))
}

/// This computer's clock, Unix milliseconds.
fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `load_all`: this device first, then each one in `hosts.json`, all asked at the same time. `devices` keeps
/// only those whose id or name is one of them, in any case. A row has `load` (the reply without `ok`) or `error`.
/// Which device `name` means (its ID or name, any case): this one, another known one (`(id, name)`), or none.
#[derive(Debug, PartialEq)]
pub(crate) enum Device {
    Local,
    Remote(String, String),
    Unknown,
}

pub(crate) fn device_of(state: &State, name: &str) -> Device {
    let name = name.to_lowercase();
    let own_id = {
        let cfg = state.cfg.lock().unwrap();
        if cfg.id.as_deref().is_some_and(|id| id.to_lowercase() == name) || cfg.name.to_lowercase() == name {
            return Device::Local;
        }
        cfg.id.clone()
    };
    // By the name shown (the center's, when it keeps one), else by the name it was added with.
    let hosts = crate::pipe::known_hosts(&state.home);
    let by = |f: &dyn Fn(&crate::pipe::KnownHost) -> bool| hosts.iter().find(|h| f(h)).cloned();
    let found = by(&|h| h.id.to_lowercase() == name || h.name.to_lowercase() == name)
        .or_else(|| by(&|h| h.saved_name.as_ref().is_some_and(|s| s.to_lowercase() == name)));
    if let Some(h) = found {
        return Device::Remote(h.id, h.name);
    }
    // A device known to the center service (`local/device-names.json`) even before it is added to `hosts.json`.
    let names = rapp_ports::center_names(&state.home);
    if let Some((id, cname)) = names.iter().find(|(id, _)| Some(id.as_str()) != own_id.as_deref() && id.to_lowercase() == name) {
        return Device::Remote(id.clone(), cname.clone());
    }
    let mut matches = names.into_iter().filter(|(id, cname)| Some(id.as_str()) != own_id.as_deref() && cname.to_lowercase() == name);
    match (matches.next(), matches.next()) {
        (Some((id, cname)), None) => Device::Remote(id, cname),
        _ => Device::Unknown,
    }
}

/// `device_of`, where a device need not be in the list when `name` is its id, which then stands for its name.
pub(crate) fn device_or_id(state: &State, name: &str) -> Device {
    match device_of(state, name) {
        Device::Unknown if rapp_net::crypto::is_valid_id(name) => Device::Remote(name.into(), name.into()),
        d => d,
    }
}

/// `res_ls` `{"term","device"?,"dirs"?}`: what a session has handed over; without `device`, a session of this device. With
/// it, this device's own answer or the other one's, with its `device` and `name`. `dirs`: folders too.
#[cfg(feature = "full")]
async fn res_ls(state: &Arc<State>, cmd: &Value) -> Value {
    let term = &rapp_term::key::stored_id(cmd["term"].as_str().unwrap_or(""));
    let dirs = cmd["dirs"] == true;
    let Some(name) = cmd["device"].as_str() else { return crate::res::local::list(state, term, dirs).await };
    let (mut r, id, dname) = match device_or_id(state, name) {
        Device::Local => {
            let (id, dname) = {
                let cfg = state.cfg.lock().unwrap();
                (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
            };
            (crate::res::local::list(state, term, dirs).await, id, dname)
        }
        Device::Unknown => return err("unknown name"),
        Device::Remote(id, dname) => (crate::res::serve::list_of(state, &id, term, dirs).await, id, dname),
    };
    r["device"] = json!(id);
    r["name"] = json!(dname);
    r
}

/// `res_put` `{"to":"<device>/<session>","file","ui"?,"again"?,"progress"?}`: sends a file of this device into a session of
/// another, named as for `res_ls`. `ui`: a person did. `again`: not the first one of it, and none before
/// succeeded, however it ended: it may be there. With `progress`, lines `{"sent","size"}` come before the reply.
#[cfg(feature = "full")]
async fn res_put(state: &Arc<State>, cmd: &Value, far: tokio::sync::watch::Sender<(u64, u64)>, asker: Asker) -> Value {
    let to = cmd["to"].as_str().and_then(|t| t.split_once('/')).filter(|(d, t)| !d.is_empty() && !t.is_empty());
    let Some((name, term)) = to else { return err("bad target") };
    let term = &rapp_term::key::stored_id(term);
    let Some(file) = cmd["file"].as_str() else { return err("file required") };
    let id = match device_or_id(state, name) {
        Device::Local => return err("this device"),
        Device::Remote(id, _) => id,
        Device::Unknown => return err("unknown name"),
    };
    crate::res::send::put(state, (&id, term), file, (cmd["ui"] == true, cmd["again"] == true), far, asker).await
}

/// `components` / `set_component` with `device` (`rapp components … <设备>`): this device's own answer, or the
/// other device's reply passed on (`old version`, `offline`, `unknown name` when it cannot be asked), with its
/// `device` and `name`.
#[cfg(feature = "full")]
async fn components_at(state: &Arc<State>, cmd: &Value) -> Value {
    let set = cmd["cmd"] == "set_component";
    let name = cmd["device"].as_str().unwrap_or("");
    let (mut r, id, dname) = match device_of(state, name) {
        Device::Local => {
            let (id, dname) = {
                let cfg = state.cfg.lock().unwrap();
                (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
            };
            let r = if set { crate::components::serve::ipc_set(state, cmd).await } else { crate::components::serve::list(state) };
            (r, id, dname)
        }
        Device::Unknown => return err("unknown name"),
        Device::Remote(id, dname) => {
            let op = if set {
                let Some(cid) = cmd["id"].as_str() else { return err("id required") };
                let config = cmd.get("config").filter(|v| !v.is_null()).cloned();
                if cmd["on"].as_bool().is_none() && config.is_none() {
                    return err("on or config required");
                }
                rapp_net::msg::Op::SetComponent { id: cid.to_string(), on: cmd["on"].as_bool(), config, rev: cmd["rev"].as_u64() }
            } else {
                rapp_net::msg::Op::Components
            };
            let r = match tokio::time::timeout(HOSTS_WAIT, crate::pipe::request(state, &id, &op)).await {
                Ok(Ok(r)) if r["error"] == "unknown op" => err("old version"),
                Ok(Ok(r)) => r,
                Ok(Err(e)) => err(e.as_str()),
                Err(_) => err("offline"),
            };
            (r, id, dname)
        }
    };
    r["device"] = json!(id);
    r["name"] = json!(dname);
    r
}

/// `ai_usage_tasks` / `ai_usage_daily` with `device` (`rapp tokens tasks|daily <设备>`): this device's answer or the
/// other device's, with its `device` and `name`.
#[cfg(feature = "full")]
async fn ai_usage_at(state: &Arc<State>, cmd: &Value) -> Value {
    let op = if cmd["cmd"] == "ai_usage_tasks" {
        rapp_net::msg::Op::AiUsageTasks { since: cmd["since"].as_i64().unwrap_or(0), until: cmd["until"].as_i64() }
    } else {
        rapp_net::msg::Op::AiUsageDaily { days: cmd["days"].as_u64().unwrap_or(30) }
    };
    let Some((mut r, id, dname)) = at_device(state, cmd, crate::ai_usage::serve::ipc(state, cmd), op).await else {
        return err("unknown name");
    };
    r["device"] = json!(id);
    r["name"] = json!(dname);
    r
}

/// `host_profile` with `device`: the Host's profile on this device or on the other one, with the device's `device` and
/// `device_name` (`name` is the Host's).
#[cfg(feature = "full")]
pub(crate) async fn host_profile_at(state: &Arc<State>, cmd: &Value) -> Value {
    let have = cmd["avatar"].as_str();
    let op = rapp_net::msg::Op::HostProfile { avatar: have.map(String::from) };
    let Some((mut r, id, dname)) = at_device(state, cmd, crate::host::serve::reply(state, have), op).await else {
        return err("unknown name");
    };
    r["device"] = json!(id);
    r["device_name"] = json!(dname);
    r
}

/// `host_get` / `host_set` / `host_init` with `device`: done on this device or on the other one, with the device's
/// `device` and `device_name`.
#[cfg(feature = "full")]
pub(crate) async fn host_settings_at(state: &Arc<State>, cmd: &Value) -> Value {
    let op = match crate::host::settings::op_of(cmd) {
        Ok(op) => op,
        Err(e) => return err(&e),
    };
    // Not passed on either: another device would take it as a person's yes from a key-trusted device.
    if crate::host::cron::refused(&op, true) {
        return err(crate::host::cron::APPROVE_IN_APP);
    }
    let here = crate::host::settings::answer(state, op.clone(), crate::sharing::By::Local.fields(json!({})));
    // `host_act` waits for the Host there (apply-now spec): up to 50 s, answered within the 60 s the request is given.
    let wait = if matches!(op, rapp_net::msg::Op::HostAct { .. }) { HOST_ACT_WAIT } else { HOSTS_WAIT };
    let Some((mut r, id, dname)) = at_device_for(state, cmd, here, op, wait).await else {
        return err("unknown name");
    };
    r["device"] = json!(id);
    r["device_name"] = json!(dname);
    r
}

/// `sec_ls`, `sec_scan` and `sec_act` with `device`: done here or on that device (the computer that sums up), with its
/// `device` and `device_name`. `level` is applied to what another device's `sec_ls` gives.
#[cfg(feature = "full")]
async fn sec_at(state: &Arc<State>, cmd: &Value) -> Value {
    use rapp_net::msg::Op;
    let days = match cmd.get("days") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => Some(n),
            None => return err("days: a number"),
        },
    };
    let op = match cmd["cmd"].as_str().unwrap_or("") {
        "sec_ls" => Op::SecLs { days },
        "sec_scan" => Op::SecScan,
        _ => Op::SecAct { id: cmd["id"].as_str().unwrap_or("").into(), act: cmd["act"].as_str().unwrap_or("").into(), days },
    };
    let wait = if matches!(op, Op::SecScan) { HOST_ACT_WAIT } else { HOSTS_WAIT * 3 };
    let Some((mut r, id, dname)) = at_device_for(state, cmd, crate::sec::ipc(state, cmd), op, wait).await else {
        return err("unknown name");
    };
    if let (Some(level), Some(list)) = (cmd["level"].as_str(), r["findings"].as_array_mut()) {
        list.retain(|f| f["level"] == level);
    }
    r["device"] = json!(id);
    r["device_name"] = json!(dname);
    r
}

/// `diag` for the device `cmd["device"]` names: this one's own answer, or another's, given longer for a `start`.
#[cfg(feature = "full")]
async fn diag_at(state: &Arc<State>, cmd: &Value) -> Value {
    let op = match crate::diag::op_of(cmd) {
        Ok(op) => op,
        Err(e) => return err(&e),
    };
    let wait = crate::diag::wait_for(&op);
    let Some((mut r, id, dname)) = at_device_for(state, cmd, crate::diag::ipc(state, cmd), op, wait).await else {
        return err("unknown name");
    };
    r["device"] = json!(id);
    r["device_name"] = json!(dname);
    r
}

/// The answer of the device `cmd["device"]` names, with its id and name: `local` for this one, `op` sent to another (an
/// older one that does not know it is `old version`). None: no device has that name.
async fn at_device(
    state: &Arc<State>,
    cmd: &Value,
    local: impl std::future::Future<Output = Value>,
    op: rapp_net::msg::Op,
) -> Option<(Value, String, String)> {
    at_device_for(state, cmd, local, op, HOSTS_WAIT).await
}

/// `at_device`, another device given `wait` to answer.
async fn at_device_for(
    state: &Arc<State>,
    cmd: &Value,
    local: impl std::future::Future<Output = Value>,
    op: rapp_net::msg::Op,
    wait: Duration,
) -> Option<(Value, String, String)> {
    let name = cmd["device"].as_str().unwrap_or("");
    Some(match device_of(state, name) {
        Device::Local => {
            let (id, dname) = {
                let cfg = state.cfg.lock().unwrap();
                (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
            };
            (local.await, id, dname)
        }
        Device::Unknown => return None,
        Device::Remote(id, dname) => {
            let r = match tokio::time::timeout(wait, crate::pipe::request(state, &id, &op)).await {
                Ok(Ok(r)) if r["error"] == "unknown op" => err("old version"),
                Ok(Ok(r)) => r,
                Ok(Err(e)) => err(e.as_str()),
                Err(_) => err("offline"),
            };
            (r, id, dname)
        }
    })
}

/// `rapp tokens`: every device's AI usage snapshot (or why there is none), this one first. `devices` narrows it.
#[cfg(feature = "full")]
pub(crate) async fn tokens_all(state: &Arc<State>, cmd: &Value) -> Value {
    let wanted: Option<Vec<String>> = cmd["devices"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(str::to_lowercase).collect());
    let keep = |id: &str, name: &str| wanted.as_ref().is_none_or(|w| w.iter().any(|x| *x == id.to_lowercase() || *x == name.to_lowercase()));
    let refresh = cmd["refresh"] == true;
    let row = |id: &str, name: &str, r: Value| {
        let mut v = json!({"id": id, "name": name});
        if r["ok"] == true {
            let mut r = r;
            if let Some(o) = r.as_object_mut() {
                o.remove("ok");
            }
            v["ai_usage"] = r;
        } else {
            v["error"] = r["error"].clone();
        }
        v
    };
    let (id, name) = {
        let cfg = state.cfg.lock().unwrap();
        (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
    };
    let mut devices = Vec::new();
    if keep(&id, &name) {
        let r = if refresh { crate::ai_usage::serve::refresh(state).await } else { crate::ai_usage::serve::reply(state) };
        let mut v = row(&id, &name, r);
        v["local"] = json!(true);
        devices.push(v);
    }
    let op = if refresh { rapp_net::msg::Op::AiUsageRefresh } else { rapp_net::msg::Op::AiUsage };
    let asks: Vec<_> = crate::pipe::known_hosts(&state.home)
        .into_iter()
        .filter(|h| keep(&h.id, &h.name))
        .map(|h| {
            let (state, op) = (state.clone(), op.clone());
            tokio::spawn(async move {
                let r = match tokio::time::timeout(HOSTS_WAIT, crate::pipe::request(&state, &h.id, &op)).await {
                    Ok(Ok(r)) if r["error"] == "unknown op" => err("old version"),
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => err(e.as_str()),
                    Err(_) => err("offline"),
                };
                (h.id, h.name, r)
            })
        })
        .collect();
    for a in asks {
        if let Ok((id, name, r)) = a.await {
            devices.push(row(&id, &name, r));
        }
    }
    ok(json!({"devices": devices}))
}

#[cfg(feature = "full")]
pub(crate) async fn load_all(state: &Arc<State>, cmd: &Value) -> Value {
    let wanted: Option<Vec<String>> = cmd["devices"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_lowercase).collect());
    let keep = |id: &str, name: &str| {
        wanted.as_ref().is_none_or(|w| w.iter().any(|x| *x == id.to_lowercase() || *x == name.to_lowercase()))
    };
    let top = cmd["top"] == true;
    let row = |id: &str, name: &str, got: Result<Value, String>| {
        let mut v = json!({"id": id, "name": name});
        match got {
            Ok(mut load) => {
                if let Some(o) = load.as_object_mut() {
                    o.remove("ok");
                }
                v["load"] = load;
            }
            Err(e) => v["error"] = json!(e),
        }
        v
    };
    let mut devices = Vec::new();
    let (id, name) = {
        let cfg = state.cfg.lock().unwrap();
        (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
    };
    if keep(&id, &name) {
        let r = crate::load::serve::reply(state, false, top);
        let got = if r["ok"] == true { Ok(r) } else { Err(r["error"].as_str().unwrap_or("bad reply").to_string()) };
        let mut v = row(&id, &name, got);
        v["local"] = json!(true);
        devices.push(v);
    }
    let asks: Vec<_> = crate::pipe::known_hosts(&state.home)
        .into_iter()
        .filter(|h| keep(&h.id, &h.name))
        .map(|h| {
            let state = state.clone();
            tokio::spawn(async move {
                let got = match tokio::time::timeout(HOSTS_WAIT, crate::pipe::load_of(&state, &h.id, top)).await {
                    Ok(Ok(load)) => Ok(load),
                    Ok(Err(e)) => Err(e.as_str().to_string()),
                    Err(_) => Err(crate::pipe::PipeErr::Offline.as_str().to_string()),
                };
                (h, got)
            })
        })
        .collect();
    for ask in asks {
        if let Ok((h, got)) = ask.await {
            devices.push(row(&h.id, &h.name, got));
        }
    }
    ok(json!({"devices": devices}))
}

/// The shares the device `id` (known here as `name`) offers this one, each with the local port
/// it is reached on here (`local`, on its share number when it can), what to type or open
/// (`addr`), and what it speaks; neither `local` nor `addr` when no local port could be had.
/// The local ports of shares it no longer offers are given back, but not a lease map placed after
/// `listed` (`Maps::listed`, noted before the list was fetched). A lease takes the sharer's own
/// port number when it can, and says no `wanted`.
async fn reached(state: &Arc<State>, id: &str, name: &str, mut shares: Value, listed: u64) -> Value {
    use crate::share_cmds::{addr, numbers, protocol, told, wanted};
    let list = shares.as_array_mut().map(std::mem::take).unwrap_or_default();
    #[cfg(feature = "full")]
    crate::sink::saw(state, id, &list);
    crate::numbers::saw(state, id, name, &numbers(&list));
    let wants = rapp_ports::wants(&list);
    state.maps.refresh(id, &wants.iter().map(|(port, _)| *port).collect::<Vec<u16>>(), &rapp_ports::leased(&list), listed);
    let locals = crate::maps::ensure_all(state, id, &wants).await;
    let list = list
        .into_iter()
        .map(|mut s| {
            let Some(port) = crate::sharing::port_of(&s["port"]) else { return s };
            let local = wants.iter().zip(&locals).find(|((p, _), _)| *p == port).and_then(|(_, l)| *l);
            let proto = protocol(&s, port);
            let item = s.clone();
            told(&mut s, &item, proto, local, wanted(state, &item));
            match local {
                Some(local) => (s["local"], s["addr"]) = (json!(local), json!(addr(proto, local))),
                // The share number the sharer sent is not a port of this device.
                None => {
                    s.as_object_mut().map(|o| o.remove("local"));
                }
            }
            s
        })
        .collect();
    Value::Array(list)
}

/// Opens a forward to `port` of the device `to` names.
async fn pipe(state: &State, cmd: &Value) -> Result<(Pipe, &'static str), String> {
    let port = crate::sharing::port_of(&cmd["port"]).ok_or("bad port")?;
    crate::pipe::open(state, cmd["to"].as_str().unwrap_or(""), port).await.map_err(|e| e.as_str().to_string())
}

/// IPC `emit`: queue one event for the central service. The text goes nowhere else (no log).
#[cfg(feature = "full")]
fn emit_reply(outbox: &crate::outbox::Outbox, cmd: &Value) -> Value {
    let level = cmd["level"].as_str().unwrap_or("");
    if !matches!(level, "done" | "ask" | "info" | "clear") {
        return err("bad level");
    }
    let Some(text) = cmd["text"].as_str() else { return err("text") };
    let mut body = json!({"t": "emit", "src": "emit", "level": level, "text": text});
    for k in ["key", "session"] {
        if let Some(v) = cmd[k].as_str().filter(|v| !v.is_empty()) {
            body[k] = json!(v);
        }
    }
    ok(json!({"sink": outbox.emit(body)}))
}

/// The strings of the array `v`; none for anything else.
fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// What serve is asked for the app's `term_clean_app` (`dry`, `terms`, `keys`) or `term_clean_undo_app` (`keys`): a person's,
/// who always says which.
fn app_clean(cmd: &Value, here: Option<String>) -> Value {
    match cmd["cmd"] == "term_clean_undo_app" {
        true => json!({"op": "clean_undo", "here": here, "person": true, "keys": strings(&cmd["keys"])}),
        false => json!({"op": "clean", "here": here, "person": true, "dry": cmd["dry"] == true, "terms": strings(&cmd["terms"]),
            "keys": strings(&cmd["keys"])}),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_apps_clean_is_a_persons_with_its_picks() {
        let here = Some("123456789".to_string());
        let c = super::app_clean(&serde_json::json!({"cmd": "term_clean_app", "dry": true}), here.clone());
        assert_eq!(c, serde_json::json!({"op": "clean", "here": "123456789", "person": true, "dry": true, "terms": [], "keys": []}));
        let c = super::app_clean(&serde_json::json!({"cmd": "term_clean_app", "terms": ["term:pty:a", 3], "keys": "x"}), None);
        assert_eq!((c["dry"].clone(), c["terms"].clone(), c["keys"].clone()), (serde_json::json!(false), serde_json::json!(["term:pty:a"]), serde_json::json!([])));
        let u = super::app_clean(&serde_json::json!({"cmd": "term_clean_undo_app", "keys": ["k"]}), here);
        assert_eq!(u, serde_json::json!({"op": "clean_undo", "here": "123456789", "person": true, "keys": ["k"]}));
    }

    use super::*;
    use crate::outbox::Outbox;

    /// The IPC gives the other device longer than the request itself waits for its reply (after the connection is made),
    /// so the device's own reason, not `offline`, is what the app shows.
    #[test]
    fn host_act_at_a_device_outwaits_the_request() {
        let op = rapp_net::msg::Op::HostAct { act: "restart".into(), parts: None };
        assert!(HOST_ACT_WAIT >= rapp_conn::dial::reply_wait(&op) + Duration::from_secs(10));
    }

    /// The process at the other end of the socket is known by its pid: here, this test.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_socket_tells_the_pid_at_its_other_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s");
        let l = bind_sock(&path).unwrap();
        let _c = tokio::net::UnixStream::connect(&path).await.unwrap();
        let (s, _) = l.accept().await.unwrap();
        assert_eq!(peer_pid(&s), Some(std::process::id()));
    }

    /// A path longer than `sun_path` (104 bytes on macOS, 108 on Linux) is an error: no panic, nothing made.
    #[cfg(unix)]
    #[tokio::test]
    async fn bind_sock_refuses_a_path_that_is_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let long = dir.path().join("d".repeat(120));
        std::fs::create_dir(&long).unwrap();
        let path = long.join("ipc.sock");
        assert!(path.as_os_str().len() > 108);
        assert!(bind_sock(&path).is_err());
        assert_eq!(std::fs::read_dir(&long).unwrap().count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn work_is_told_when_the_program_that_asked_is_gone() {
        use tokio::io::AsyncWriteExt;
        let hour = Duration::from_secs(3600);
        // Whether it was told, and that more than once; it still ends by itself.
        let work = |asker: Asker| async move {
            let told = tokio::time::timeout(hour, asker.gone()).await.is_ok();
            (told, tokio::time::timeout(hour, asker.gone()).await.is_ok())
        };
        let (program, conn) = tokio::io::duplex(100);
        let mut near = BufReader::new(conn);
        assert_eq!(attended(&mut near, work).await, (false, false), "it waits for the reply");
        let (there, ()) = tokio::join!(attended(&mut near, work), async {
            tokio::time::sleep(hour / 2).await;
            drop(program);
        });
        assert_eq!(there, (true, true));
        // The next command, sent ahead, is not lost.
        let (mut program, conn) = tokio::io::duplex(100);
        let mut near = BufReader::new(conn);
        program.write_all(b"next\n").await.unwrap();
        assert_eq!(attended(&mut near, work).await, (false, false));
        assert_eq!(near.lines().next_line().await.unwrap().unwrap(), "next");
    }

    #[test]
    fn owner_only_lists_the_sec_commands() {
        for c in ["sec_on", "sec_off", "sec_ok", "sec_quiet", "sec_mine", "sec_act", "sec_revoke"] {
            assert!(OWNER_ONLY.contains(&c), "{c}");
        }
        for c in ["sec_status", "sec_ls", "sec_show", "sec_scan"] {
            assert!(!OWNER_ONLY.contains(&c), "{c} changes nothing");
        }
    }

    #[test]
    fn emit_rejects_bad_level() {
        let o = Outbox::new();
        let r = emit_reply(&o, &json!({"cmd":"emit","level":"loud","text":"x"}));
        assert_eq!(r, json!({"ok":false,"error":"bad level"}));
        let r = emit_reply(&o, &json!({"cmd":"emit","level":"info","text":"x"}));
        assert_eq!(r, json!({"ok":true,"sink":false}));
        let r = emit_reply(&o, &json!({"cmd":"emit","level":"info"}));
        assert_eq!(r, json!({"ok":false,"error":"text"}));
    }
}
