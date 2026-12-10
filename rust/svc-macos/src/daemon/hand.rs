//! The hands and the `spawn-host` / `spawn-screen-host` relay (design §5.4).
//!
//! One hand per session, keyed by its uid (0 = the login window). `spawn-host` (prelogin) always
//! goes to the login window's hand; `spawn-screen-host` (the owner's service) to the hand of the
//! session on the screen, and only while it is there.
//!
//! Daemon → hand: `{"spawn":id,"args":[…],"env"?:{…}}`, `{"kill":id}`.
//! Hand → daemon: `{"spawned":id,"pid":N}` + 3 fds (stdin, stdout, stderr) or
//! `{"spawned":id,"error":"…"}`; `{"exited":id,"code":N|null}`.
//! Daemon → prelogin: `{"ok":true,"id":id,"pid":N}` + the 3 fds, later `{"exited":id,"code":…}`.

use super::{until_closed, write_line, Shared};
use crate::fdpass::{recv_fds, send_fds};
use crate::paths::SPAWN_HOST_CONCURRENCY;
use crate::proto::{encode_line, Response};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncWriteExt, Interest};
use tokio::net::UnixStream;
use tokio::sync::{mpsc, oneshot};

/// How long the hand gets to answer a `spawn` (production `DaemonOpts::spawn_reply_timeout`).
pub const SPAWN_REPLY_TIMEOUT: Duration = Duration::from_secs(10);
/// The login window has no usable hand (`spawn-host`, or `spawn-screen-host` for uid 0).
/// rapp-service's prelogin tests match this text.
pub const NOT_READY: &str = "login window not ready";
/// A person's session on the screen has no usable hand (`spawn-screen-host` for uid > 0).
pub const SESSION_NOT_READY: &str = "screen session not ready";
pub const NOT_ON_SCREEN: &str = "not on the screen";
/// The login window's hand slot.
pub const LOGIN_WINDOW: u32 = 0;
const MAX_HAND_LINE: usize = 64 * 1024;

pub enum HandCmd {
    Spawn {
        id: u64,
        args: Vec<String>,
        env: BTreeMap<String, String>,
    },
    Kill {
        id: u64,
    },
}

impl HandCmd {
    fn line(&self) -> String {
        match self {
            HandCmd::Spawn { id, args, env } if env.is_empty() => {
                encode_line(&json!({"spawn": id, "args": args}))
            }
            HandCmd::Spawn { id, args, env } => {
                encode_line(&json!({"spawn": id, "args": args, "env": env}))
            }
            HandCmd::Kill { id } => encode_line(&json!({"kill": id})),
        }
    }
}

pub struct HandSlot {
    pub gen: u64,
    pub tx: mpsc::UnboundedSender<HandCmd>,
}

type SpawnResult = Result<(i32, Vec<OwnedFd>), String>;

/// One in-flight `spawn-host`, from request until its prelogin connection ends.
pub struct SpawnEntry {
    gen: u64,
    /// `spawn-screen-host`: the session it was started for; the host is killed once another
    /// session is on the screen (`killed`: the kill went out).
    screen: Option<u32>,
    killed: bool,
    reply: Option<oneshot::Sender<SpawnResult>>,
    exit: Option<oneshot::Sender<Option<i64>>>,
}

/// Descriptors from one `recvmsg`, with the stream byte range `[from, to)` they arrived with.
/// The hand sends each `spawned` line and its 3 fds in one `sendmsg`, so a batch belongs to the
/// `spawned`+pid line that overlaps its range; a batch no such line claims is closed.
struct FdBatch {
    from: u64,
    to: u64,
    fds: Vec<OwnedFd>,
}

/// The batch for the line spanning `[start, end)`, if one arrived with it.
fn take_fds(q: &mut VecDeque<FdBatch>, start: u64, end: u64) -> Option<Vec<OwnedFd>> {
    let i = q.iter().position(|b| b.from < end && b.to > start)?;
    q.remove(i).map(|b| b.fds)
}

fn to_hand(sh: &Shared, gen: u64, cmd: HandCmd) {
    if let Some(h) = sh.st().hands.values().find(|h| h.gen == gen) {
        let _ = h.tx.send(cmd);
    }
}

// ---------------------------------------------------------------------------------------------
// The hand's connection
// ---------------------------------------------------------------------------------------------

/// `key`: the session the hand runs in (0 = the login window); a new hand there replaces the old.
pub async fn serve_hand(sh: Arc<Shared>, mut s: UnixStream, mut buf: Vec<u8>, key: u32) {
    if write_line(&mut s, &Response::ok()).await.is_err() {
        return;
    }
    let (tx, mut rx) = mpsc::unbounded_channel();
    let gen = {
        let mut st = sh.st();
        st.next_hand_gen += 1;
        let gen = st.next_hand_gen;
        // Dropping the old slot's sender makes the old hand's task wind down.
        if st.hands.insert(key, HandSlot { gen, tx }).is_some() {
            sh.log
                .line(&format!("hand of uid {key} replaced by a new registration"));
        }
        gen
    };
    sh.log.line(&format!("hand {gen} registered (uid {key})"));
    let (rd, mut wr) = s.into_split();
    let mut fdq: VecDeque<FdBatch> = VecDeque::new();
    // Stream offsets: of `buf[0]`, and of the end of everything received so far.
    let mut consumed: u64 = 0;
    let mut received: u64 = buf.len() as u64;
    let mut chunk = vec![0u8; 4096];
    let why = 'conn: loop {
        // Bytes that came with the register-hand line, then everything read since.
        while let Some(nl) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=nl).collect();
            let (start, end) = (consumed, consumed + line.len() as u64);
            consumed = end;
            let cmd = hand_line(&sh, gen, &line, || take_fds(&mut fdq, start, end));
            // Batches that ended within this line and were not claimed: close them.
            while fdq.front().is_some_and(|b| b.to <= end) {
                drop(fdq.pop_front());
                sh.log.line(&format!(
                    "hand {gen}: closed descriptors sent without a spawn"
                ));
            }
            if let Some(cmd) = cmd {
                if wr.write_all(cmd.line().as_bytes()).await.is_err() {
                    break 'conn "write failed".to_string();
                }
            }
        }
        if buf.len() > MAX_HAND_LINE {
            break "line too long".into();
        }
        tokio::select! {
            cmd = rx.recv() => match cmd {
                None => break "replaced".into(),
                Some(c) => if wr.write_all(c.line().as_bytes()).await.is_err() {
                    break "write failed".into();
                },
            },
            r = rd.as_ref().readable() => {
                if let Err(e) = r {
                    break format!("readable: {e}");
                }
                let sock: &UnixStream = rd.as_ref();
                let fd = sock.as_raw_fd();
                // The hand already passed `allowed` (root, or a person's session other than the
                // owner's), so recv_fds is safe to use here: at most 3 per message, and any batch
                // no `spawned` line claims is closed.
                match sock.try_io(Interest::READABLE, || recv_fds(fd, &mut chunk, 3)) {
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(e) => break format!("recv: {e}"),
                    Ok((0, _)) => break "closed".into(),
                    Ok((n, fds)) => {
                        let from = received;
                        received += n as u64;
                        if !fds.is_empty() {
                            if fds.len() != 3 {
                                break format!("sent {} fds, expected 3", fds.len());
                            }
                            fdq.push_back(FdBatch { from, to: received, fds });
                        }
                        buf.extend_from_slice(&chunk[..n]);
                    }
                }
            }
        }
    };
    // Every spawn that went through this hand ends now: pending ones fail, running ones exit.
    {
        let mut st = sh.st();
        if st.hands.get(&key).is_some_and(|h| h.gen == gen) {
            st.hands.remove(&key);
        }
        for e in st.spawns.values_mut().filter(|e| e.gen == gen) {
            e.reply.take();
            if let Some(x) = e.exit.take() {
                let _ = x.send(None);
            }
        }
    }
    sh.log.line(&format!("hand {gen} gone: {why}"));
}

/// Handle one line from the hand; may return a command to send back. `fds` hands out the
/// descriptors that came with this line (only a `spawned` + pid line asks for them).
fn hand_line(
    sh: &Shared,
    gen: u64,
    line: &[u8],
    fds: impl FnOnce() -> Option<Vec<OwnedFd>>,
) -> Option<HandCmd> {
    let Ok(v) = serde_json::from_slice::<Value>(line) else {
        sh.log.line(&format!("hand {gen}: unreadable line"));
        return None;
    };
    if let Some(id) = v.get("spawned").and_then(Value::as_u64) {
        // `kill`: the hand says it started a host we cannot hand over, so end it.
        let (result, kill): (SpawnResult, bool) =
            match (v.get("pid").and_then(Value::as_i64), v.get("error")) {
                (Some(pid), _) => match (i32::try_from(pid), fds()) {
                    (Ok(pid), Some(fds)) if pid > 0 => (Ok((pid, fds)), false),
                    (Ok(_), None) => (Err("hand sent no descriptors".into()), true),
                    _ => (Err("hand sent a bad pid".into()), true),
                },
                (None, Some(e)) => (Err(e.as_str().unwrap_or("spawn failed").to_string()), false),
                (None, None) => (Err("bad hand reply".into()), false),
            };
        let started = result.is_ok();
        let reply = sh
            .st()
            .spawns
            .get_mut(&id)
            .filter(|e| e.gen == gen)
            .and_then(|e| e.reply.take());
        // Not delivered (unknown or timed-out id, or the requester just gave up): the fds
        // close here and whatever the hand started must end.
        let delivered = reply.is_some_and(|r| r.send(result).is_ok());
        return (kill || (started && !delivered)).then_some(HandCmd::Kill { id });
    }
    if let Some(id) = v.get("exited").and_then(Value::as_u64) {
        let code = v.get("code").and_then(Value::as_i64);
        let exit = sh
            .st()
            .spawns
            .get_mut(&id)
            .filter(|e| e.gen == gen)
            .and_then(|e| e.exit.take());
        if let Some(x) = exit {
            let _ = x.send(code);
        }
        return None;
    }
    sh.log.line(&format!("hand {gen}: unknown message"));
    None
}

// ---------------------------------------------------------------------------------------------
// The requester's side: spawn-host (prelogin) and spawn-screen-host (the owner's service)
// ---------------------------------------------------------------------------------------------

/// Removes the spawn entry however its connection ends.
struct EntryGuard<'a>(&'a Shared, u64);

impl Drop for EntryGuard<'_> {
    fn drop(&mut self) {
        self.0.st().spawns.remove(&self.1);
    }
}

/// `spawn-screen-host`: only while session `uid` is on the screen (by `IOConsoleUsers`), its hand
/// starts the host; the reply is the same as `spawn-host`'s.
pub async fn serve_screen_spawn(
    sh: Arc<Shared>,
    mut s: UnixStream,
    uid: u32,
    args: Vec<String>,
    env: BTreeMap<String, String>,
) {
    let sys = sh.opts.sys.clone();
    let screen = tokio::task::spawn_blocking(move || sys.screen_uid())
        .await
        .ok()
        .flatten();
    if screen != Some(uid) {
        sh.log.line(&format!(
            "spawn-screen-host for uid {uid} refused: on the screen is {screen:?}"
        ));
        let _ = write_line(&mut s, &Response::err(NOT_ON_SCREEN)).await;
        return;
    }
    serve_spawn(sh, s, args, env, uid, Some(uid)).await
}

/// Screen hosts whose session is no longer on the screen (another one is): kill them, once each.
/// `None` (nobody known on the screen, e.g. mid-switch) kills nothing.
pub fn kill_off_screen(sh: &Shared, screen: Option<u32>) {
    let Some(now) = screen else { return };
    let gone: Vec<(u64, u64, u32)> = {
        let mut st = sh.st();
        st.spawns
            .iter_mut()
            // A spawn still waiting for the hand's answer is left to the next look.
            .filter(|(_, e)| {
                !e.killed && e.reply.is_none() && e.screen.is_some_and(|u| u != now)
            })
            .map(|(id, e)| {
                e.killed = true;
                (*id, e.gen, e.screen.unwrap_or_default())
            })
            .collect()
    };
    for (id, gen, uid) in gone {
        sh.log.line(&format!(
            "spawn {id}: uid {uid} left the screen (now {now}), killing its host"
        ));
        to_hand(sh, gen, HandCmd::Kill { id });
    }
}

fn not_ready(key: u32) -> &'static str {
    if key == LOGIN_WINDOW {
        NOT_READY
    } else {
        SESSION_NOT_READY
    }
}

/// Relay one spawn to the hand of session `key` and hand its stdio back on `s`. `screen`: a
/// `spawn-screen-host` for that session (its host ends when the session leaves the screen).
pub async fn serve_spawn(
    sh: Arc<Shared>,
    mut s: UnixStream,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    key: u32,
    screen: Option<u32>,
) {
    let (reply_tx, reply_rx) = oneshot::channel();
    let (exit_tx, mut exit_rx) = oneshot::channel();
    let registered = {
        let mut st = sh.st();
        let in_flight = st.spawns.len();
        match st.hands.get(&key).map(|h| (h.gen, h.tx.clone())) {
            None => Err(not_ready(key)),
            Some(_) if in_flight >= SPAWN_HOST_CONCURRENCY => Err("too many"),
            Some((gen, tx)) => {
                let id = st.next_spawn;
                st.next_spawn += 1;
                st.spawns.insert(
                    id,
                    SpawnEntry {
                        gen,
                        screen,
                        killed: false,
                        reply: Some(reply_tx),
                        exit: Some(exit_tx),
                    },
                );
                if tx.send(HandCmd::Spawn { id, args, env }).is_err() {
                    st.spawns.remove(&id);
                    Err(not_ready(key))
                } else {
                    Ok((id, gen))
                }
            }
        }
    };
    let (id, gen) = match registered {
        Ok(x) => x,
        Err(e) => {
            sh.log.line(&format!("spawn-host refused: {e}"));
            let _ = write_line(&mut s, &Response::err(e)).await;
            return;
        }
    };
    let _entry = EntryGuard(&sh, id);
    sh.log.line(&format!("spawn {id} sent to hand {gen}"));

    let (pid, fds) = match tokio::time::timeout(sh.opts.spawn_reply_timeout, reply_rx).await {
        Ok(Ok(Ok(x))) => x,
        Ok(Ok(Err(e))) => {
            sh.log.line(&format!("spawn {id} failed in the hand: {e}"));
            let _ = write_line(&mut s, &Response::err(e)).await;
            return;
        }
        Ok(Err(_)) => {
            sh.log.line(&format!("spawn {id}: hand went away"));
            let _ = write_line(&mut s, &Response::err(not_ready(key))).await;
            return;
        }
        Err(_) => {
            sh.log.line(&format!("spawn {id}: hand did not answer"));
            to_hand(&sh, gen, HandCmd::Kill { id });
            let _ = write_line(&mut s, &Response::err(not_ready(key))).await;
            return;
        }
    };
    let line = encode_line(
        &Response::ok()
            .with("id", Value::from(id))
            .with("pid", Value::from(pid)),
    );
    let raw: Vec<i32> = fds.iter().map(AsRawFd::as_raw_fd).collect();
    let sent = async {
        loop {
            s.writable().await?;
            match s.try_io(Interest::WRITABLE, || {
                send_fds(s.as_raw_fd(), line.as_bytes(), &raw)
            }) {
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
                r => return r,
            }
        }
    }
    .await;
    drop(fds); // the prelogin process holds its own copies now
    if let Err(e) = sent {
        sh.log.line(&format!("spawn {id}: reply failed: {e}"));
        to_hand(&sh, gen, HandCmd::Kill { id });
        return;
    }
    sh.log
        .line(&format!("spawn {id}: host pid {pid} handed over"));

    tokio::select! {
        code = &mut exit_rx => {
            let code = code.unwrap_or(None);
            sh.log.line(&format!("spawn {id}: host exited ({code:?})"));
            let _ = s
                .write_all(encode_line(&json!({"exited": id, "code": code})).as_bytes())
                .await;
        }
        () = until_closed(&mut s) => {
            sh.log.line(&format!("spawn {id}: requester closed, killing host"));
            to_hand(&sh, gen, HandCmd::Kill { id });
        }
    }
}
