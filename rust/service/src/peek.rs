//! 看一眼 (peek spec): what an app on this device is doing, for a device whose card of it is not open (B's session
//! list). Someone has it open: who. Nobody: a short quiet session to the app's worker, which reads the asker's state
//! rules off the app and reports once; then it closes.
//!
//! The look never disturbs A or another device: the worker is told first (stdin `probe`) and says when that landed
//! (`probing`), and only then does the hello go, so the worker opens the app quietly (not launched, not raised, no
//! window reopened) and refuses (`busy`) instead of taking over a session that started meanwhile. Anyone who really
//! opens the app takes it from the look. It is no viewing session: not in 访问记录, not counted for auto-lock.

use crate::state::State;
use crate::workers;
use anyhow::{anyhow, bail, Context, Result};
use rapp_client_core::protocol::{self as wire, Address, Incoming};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::oneshot;

/// How long a look waits for the worker to mark it.
const MARK_WAIT: Duration = Duration::from_secs(3);
/// How long a look waits for the first state report once it said hello.
pub const REPORT_WAIT: Duration = Duration::from_secs(6);
/// Larger messages end the look (a picture of a big window in grey is far smaller).
const MAX_MESSAGE: usize = 64 << 20;

/// Whether this device's worker can open an app quietly (`WindowCapture.find(quiet:)` on macOS,
/// `WindowsPlatform::open_quiet` on Windows).
const QUIET_HOST: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// Looks waiting for their worker's `probing`: app, local port, who to tell.
static MARKS: Mutex<Vec<(String, u16, oneshot::Sender<()>)>> = Mutex::new(Vec::new());
/// Apps being looked at now: a second look at the same app says nothing instead of meeting the first one's `busy`.
static LOOKING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The worker for `app` said `probing` for `port` (its stdout).
pub fn marked(app: &str, port: Option<u64>) {
    let Some(port) = port.and_then(|p| u16::try_from(p).ok()) else { return };
    let mut marks = MARKS.lock().unwrap();
    if let Some(i) = marks.iter().position(|(a, p, _)| a == app && *p == port) {
        let (_, _, tx) = marks.swap_remove(i);
        let _ = tx.send(());
    }
}

fn expect_mark(app: &str, port: u16) -> oneshot::Receiver<()> {
    let (tx, rx) = oneshot::channel();
    let mut marks = MARKS.lock().unwrap();
    marks.retain(|(_, _, t)| !t.is_closed());
    marks.push((app.to_string(), port, tx));
    rx
}

/// Who has `app` open now: the newest viewing session's device, as it named itself.
fn in_use(state: &State, app: &str) -> Option<Value> {
    let (_, p) = state.live_session(app)?;
    Some(json!({"name": p.name.unwrap_or_default(), "id": p.id}))
}

/// The reply of a `peek`: `{"in_use": {name, id}}`, `{"state": <the host's report, JSON text>}`, or `{}` when
/// nothing could be learned (no rules, an app the host cannot open quietly, no report in time, another look).
pub async fn look(state: &Arc<State>, app: &str, rules: &str) -> Result<Value> {
    if let Some(who) = in_use(state, app) {
        return Ok(json!({"in_use": who}));
    }
    if !QUIET_HOST || rules.is_empty() || rapp_term::id::is_term(app) || app.starts_with("desktop:") {
        return Ok(json!({}));
    }
    if !LOOKING.lock().unwrap().get_or_insert_with(HashSet::new).insert(app.to_string()) {
        return Ok(json!({}));
    }
    let r = look_now(state, app, rules).await;
    if let Some(set) = LOOKING.lock().unwrap().as_mut() {
        set.remove(app);
    }
    r
}

async fn look_now(state: &Arc<State>, app: &str, rules: &str) -> Result<Value> {
    crate::update::begin_open(state).map_err(|e| anyhow!(e))?;
    let (port, token, gen) = workers::start_counted(state, app).await?;
    let r = probe(state, app, port, &token, rules).await;
    workers::end_counted(state, app, gen);
    match r? {
        // Refused or taken over: whoever has it now (a look that loses to another look says nothing).
        Outcome::Busy => Ok(in_use(state, app).map_or_else(|| json!({}), |who| json!({"in_use": who}))),
        Outcome::Report(json) => Ok(json!({"state": json})),
        Outcome::Nothing => Ok(json!({})),
    }
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Report(String),
    Busy,
    Nothing,
}

async fn probe(state: &Arc<State>, app: &str, port: u16, token: &str, rules: &str) -> Result<Outcome> {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.context("worker unreachable")?;
    tcp.set_nodelay(true)?;
    let local = tcp.local_addr()?.port();
    let mark = expect_mark(app, local);
    if !workers::tell(state, app, json!({"cmd": "probe", "port": local}).to_string()) {
        bail!("worker gone");
    }
    // A worker that never says `probing` (an older one) gets no hello: the connection just closes.
    if tokio::time::timeout(MARK_WAIT, mark).await.is_err() {
        return Ok(Outcome::Nothing);
    }
    let address = Address { host: "127.0.0.1".into(), port, app: app.into(), token: token.into(), mode: 0, fps: 1 };
    let r = tokio::time::timeout(REPORT_WAIT, converse(&mut tcp, &address, rules)).await;
    let _ = tcp.shutdown().await;
    match r {
        Ok(r) => r,
        Err(_) => Ok(Outcome::Nothing),
    }
}

/// Hello and the rules, then reads until the first state report; frames are acknowledged so the host keeps going.
async fn converse<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, address: &Address, rules: &str) -> Result<Outcome> {
    s.write_all(&address.hello(1.0)).await?;
    s.write_all(&wire::state_rules(rules)).await?;
    loop {
        let (kind, payload) = match read_packet(s).await {
            Ok(x) => x,
            Err(e) if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == std::io::ErrorKind::UnexpectedEof) => {
                return Ok(Outcome::Nothing);
            }
            Err(e) => return Err(e),
        };
        match wire::decode(kind, &payload) {
            Ok(Incoming::AppState(json)) => return Ok(Outcome::Report(json)),
            Ok(Incoming::Error(e)) if e == "busy" || e.starts_with("taken over") => return Ok(Outcome::Busy),
            Ok(Incoming::Error(e)) => bail!("{e}"),
            Ok(Incoming::Frame { .. }) => s.write_all(&wire::frame_ack(0)).await?,
            _ => {}
        }
    }
}

/// One message: kind, u32 LE length, payload.
async fn read_packet<R: AsyncRead + Unpin>(r: &mut R) -> Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 5];
    r.read_exact(&mut head).await?;
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
    if len > MAX_MESSAGE {
        bail!("message too large");
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload).await?;
    Ok((head[0], payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address() -> Address {
        Address { host: "127.0.0.1".into(), port: 1, app: "com.x".into(), token: "t".into(), mode: 0, fps: 1 }
    }

    /// A host side that reads what the look sends and answers with `answer` (each a whole message).
    async fn host_says(answer: Vec<Vec<u8>>) -> (Result<Outcome>, Vec<u8>) {
        let (mut look_end, mut host_end) = tokio::io::duplex(1 << 16);
        let host = tokio::spawn(async move {
            for m in answer {
                host_end.write_all(&m).await.unwrap();
            }
            drop(host_end.shutdown().await);
            let mut got = Vec::new();
            let _ = host_end.read_to_end(&mut got).await;
            got
        });
        let r = converse(&mut look_end, &address(), "{}").await;
        drop(look_end);
        (r, host.await.unwrap())
    }

    fn message(kind: u8, payload: &[u8]) -> Vec<u8> {
        wire::packet(kind, payload.to_vec())
    }

    /// A host error: its text as a u16-prefixed string.
    fn error(text: &str) -> Vec<u8> {
        let mut p = Vec::new();
        wire::string(&mut p, text);
        wire::packet(3, p)
    }

    #[tokio::test]
    async fn the_first_report_ends_the_look() {
        let (r, sent) = host_says(vec![message(44, br#"{"state":"working"}"#), message(44, br#"{"state":"idle"}"#)]).await;
        assert_eq!(r.unwrap(), Outcome::Report(r#"{"state":"working"}"#.into()));
        let mut want = address().hello(1.0);
        want.extend(wire::state_rules("{}"));
        assert!(sent.starts_with(&want), "hello, then the rules");
    }

    #[tokio::test]
    async fn busy_and_taken_over_mean_someone_has_it() {
        let (r, _) = host_says(vec![error("busy")]).await;
        assert_eq!(r.unwrap(), Outcome::Busy);
        let (r, _) = host_says(vec![error("taken over by iPad")]).await;
        assert_eq!(r.unwrap(), Outcome::Busy);
    }

    #[tokio::test]
    async fn another_refusal_is_an_error_and_a_close_says_nothing() {
        let (r, _) = host_says(vec![error("com.x is not running")]).await;
        assert_eq!(r.unwrap_err().to_string(), "com.x is not running");
        let (r, _) = host_says(vec![]).await;
        assert_eq!(r.unwrap(), Outcome::Nothing);
    }

    #[test]
    fn a_mark_reaches_its_look_only() {
        let mut rx = expect_mark("com.x", 5000);
        marked("com.y", Some(5000));
        marked("com.x", Some(5001));
        assert!(rx.try_recv().is_err());
        marked("com.x", Some(5000));
        assert!(rx.try_recv().is_ok());
    }
}
