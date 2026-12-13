//! `rapp host send` (host-send spec 2026-12-13): one line to this device's Host, now or not at all. The source goes at its
//! end (§3); the Host component sends it when the Host can take it (§4, `plan::can_send`), else says why not. Every try
//! is audited, with the words, as `term send` audits its own.

use super::act::{Do, Order};
use super::plan::NO_HOST;
use crate::state::State;
use rapp_net::audit;
use rapp_net::line::err;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::Instant;

const ID: &str = "host";

/// Why a line was refused (host-send spec §4): no words, too many with the source (rule 1), sent from the Host's own
/// terminal (rule 4).
pub const EMPTY: &str = "empty";
pub const TOO_LONG: &str = "too long";
pub const SELF: &str = "self";
/// The component did not get to it in time, and sent nothing: worth trying again.
pub const BUSY: &str = "busy";
/// Whoever asked went away (another device hung up) before the component began to send it: nothing went.
pub const LEFT: &str = "left";
/// What the audit says of a line that went.
const SENT: &str = "sent";

/// The most a line takes with its source, in UTF-8 bytes: what rapp-term sends at once.
pub const MAX: usize = rapp_term::pty::reply::MAX_TEXT;
/// How long the component may take to get to a line; it sends none it gets to later.
const TAKE_WAIT: Duration = Duration::from_secs(20);
/// Beyond that: the send itself, and a margin.
const SEND_WAIT: Duration = Duration::from_secs(32);
/// The most [`here`] takes for a line, when it is asked: what another device must wait for (`far.rs` tests it).
#[cfg(test)]
pub(crate) const MOST: Duration = TAKE_WAIT.saturating_add(SEND_WAIT);

/// Who sent a line, as the Host is told (§3). `device`: the sender's device as the Host's device names it; none for this one.
#[derive(Clone, Debug, PartialEq)]
pub enum From {
    /// A rApp terminal: its name, and its number as `rapp term ls` shows it.
    Term { device: Option<String>, name: String, num: String },
    /// No rApp terminal: nobody to answer to.
    Cli { device: Option<String> },
}

/// The line the Host gets: `text` with its source at the end; `EMPTY` or `TOO_LONG` (the whole of it) instead.
pub fn line(text: &str, from: &From) -> Result<String, &'static str> {
    if text.trim().is_empty() {
        return Err(EMPTY);
    }
    let source = match from {
        From::Term { device: None, name, num } => format!("（来自 {name} #{num}）"),
        From::Term { device: Some(d), name, num } => format!("（来自 {d} {name} #{num}）"),
        From::Cli { device: None } => "（来自本机命令行，不用回话）".to_string(),
        From::Cli { device: Some(d) } => format!("（来自 {d} 的命令行，不用回话）"),
    };
    let line = format!("{text}{source}");
    if line.len() > MAX {
        return Err(TOO_LONG);
    }
    Ok(line)
}

/// `host_send` from the IPC: `{"text", "caller"?, "device"?}`. The caller is the terminal its `RAPP_TERM` names, else the
/// one the process at the other end (`peer_pid`) runs in (§4.1). With another device, that one's Host. The answer says
/// which device it is about (`device`; for another one `device_name` too), as `term send`'s does.
pub async fn ipc(state: &Arc<State>, cmd: &Value, peer_pid: Option<u32>) -> Value {
    let to = match crate::term_cmd::target(state, &cmd["device"]) {
        Ok(to) => to,
        Err(e) => return err(e),
    };
    let text = cmd["text"].as_str().unwrap_or_default();
    let caller = crate::term_cmd::caller_of(state, cmd["caller"].as_str(), peer_pid).await;
    let from = match &caller {
        Some((_, name, num)) => From::Term { device: None, name: name.clone(), num: num.clone() },
        None => From::Cli { device: None },
    };
    match to {
        None => {
            let mut v = here(state, from, caller.map(|c| c.0), None, text).await;
            v["device"] = json!(state.cfg.lock().unwrap().id.clone());
            v
        }
        Some((id, name)) => {
            let mut v = elsewhere(state, &from, (&id, &name), caller.map(|(term, name, _)| (term, name)), text).await;
            (v["device"], v["device_name"]) = (json!(id), json!(name));
            v
        }
    }
}

/// Sends `text` from `from` (`caller`: its terminal, by id and name) to the Host of the device `id`, called `name` here.
/// That device writes the source and says whether its Host took it (§3: the sender is called there what that one calls
/// it); what has no words, or too many even without the source, is not sent. Audited here too, with the words as they were
/// given.
async fn elsewhere(state: &Arc<State>, from: &From, (id, name): (&str, &str), caller: Option<(String, String)>, text: &str) -> Value {
    let v = if text.trim().is_empty() {
        err(EMPTY)
    } else if text.len() > MAX {
        err(TOO_LONG)
    } else {
        crate::term_cmd::far::host_send(state, id, caller, text).await
    };
    let target = match v["term"].as_str() {
        Some(term) if v["ok"] == true => {
            let host = v["name"].as_str().unwrap_or_default();
            audit::Term { id: term.into(), name: format!("{name}/{host}"), cwd: None }
        }
        _ => audit::Term { id: id.into(), name: name.into(), cwd: None },
    };
    record(state, from, Some(target), text, v["error"].as_str().unwrap_or(SENT), None);
    v
}

/// Sends `text` from `from` to this device's Host: `{"ok", "term", "name", "seq"}` (its terminal, and the status it went
/// to when that is known), or `{"error"}`. `caller_term`: the terminal of this device it comes from, if any; `device`: the
/// id of the device it comes from, none for this one.
pub async fn here(state: &Arc<State>, from: From, caller_term: Option<String>, device: Option<String>, text: &str) -> Value {
    here_unless(state, from, caller_term, device, text, std::future::pending()).await
}

/// [`here`], until `left` completes (whoever asked went away): after that the component begins no send of it.
pub async fn here_unless(
    state: &Arc<State>,
    from: From,
    caller_term: Option<String>,
    device: Option<String>,
    text: &str,
    left: impl Future<Output = ()>,
) -> Value {
    let device = device.as_deref();
    let target = host_term(state);
    let line = match line(text, &from) {
        Ok(l) => l,
        Err(e) => return refused(state, &from, target, text, e, device),
    };
    let Some(target) = target.filter(|_| state.components.is_on(ID)) else {
        return refused(state, &from, None, &line, NO_HOST, device);
    };
    if caller_term.as_deref() == Some(target.id.as_str()) {
        return refused(state, &from, Some(target), &line, SELF, device);
    }
    let out = ask(state, line.clone(), left).await;
    // The terminal it went to, as the component saw it then.
    let target = audit::Term { id: out["term"].as_str().unwrap_or(&target.id).to_string(), ..target };
    let code = out["error"].as_str();
    record(state, &from, Some(target.clone()), &line, code.unwrap_or(SENT), device);
    match code {
        Some(code) => err(code),
        None => json!({"ok": true, "term": target.id, "name": target.name, "seq": out["seq"]}),
    }
}

/// A line from `from` that is not asked for at all, for `code` (terminals are off on this device): audited as any other.
/// `device` as for [`here`].
pub fn refuse(state: &State, from: &From, device: Option<&str>, text: &str, code: &str) -> Value {
    let line = line(text, from).unwrap_or_else(|_| text.into());
    refused(state, from, host_term(state), &line, code, device)
}

/// The Host's terminal, as the component saw it last.
fn host_term(state: &State) -> Option<audit::Term> {
    let host = state.host_now.lock().unwrap_or_else(|e| e.into_inner()).clone();
    host.and_then(|h| Some(audit::Term { id: h.term?, name: h.name, cwd: None }))
}

/// The component sends `line`, or says why not. Once `left` completes it is not handed over, and the component is told
/// not to begin; what it answers is still waited for, as it may have begun.
pub(crate) async fn ask(state: &Arc<State>, line: String, left: impl Future<Output = ()>) -> Value {
    let until = Instant::now() + TAKE_WAIT;
    let Some(tx) = state.host_ctl.sender() else { return err(NO_HOST) };
    let (reply, answer) = oneshot::channel();
    let gone = Arc::new(AtomicBool::new(false));
    let order = Order { what: Do::Send { line, left: gone.clone() }, until, reply };
    tokio::pin!(left);
    let handed = tokio::select! {
        biased;
        () = &mut left => return err(LEFT),
        r = tokio::time::timeout_at(until, tx.send(order)) => r,
    };
    if !matches!(handed, Ok(Ok(()))) {
        return err(BUSY);
    }
    let answer = async {
        match tokio::time::timeout_at(until + SEND_WAIT, answer).await {
            Ok(Ok(v)) => v,
            // Its run ended (switched off, new settings) before it got to it.
            Ok(Err(_)) => err(NO_HOST),
            Err(_) => err(BUSY),
        }
    };
    tokio::pin!(answer);
    tokio::select! {
        biased;
        v = &mut answer => return v,
        () = left => gone.store(true, Ordering::Relaxed),
    }
    answer.await
}

fn refused(state: &State, from: &From, target: Option<audit::Term>, line: &str, code: &str, device: Option<&str>) -> Value {
    record(state, from, target, line, code, device);
    err(code)
}

/// One audit line: who sent which line to which terminal, and what came of it (`SENT`, or why not). `device`: the one it
/// came from, when that is another.
fn record(state: &State, from: &From, target: Option<audit::Term>, line: &str, decision: &str, device: Option<&str>) {
    let Some(root) = state.own_name.data_root() else { return };
    let caller = match from {
        From::Term { name, num, .. } => Some(audit::Term { id: num.clone(), name: name.clone(), cwd: None }),
        From::Cli { .. } => None,
    };
    let l = audit::Line {
        ts: audit::now_ms(),
        via: audit::via::HOST_SEND.into(),
        who: audit::who::TERM.into(),
        device: device.map(String::from),
        caller,
        target,
        text: Some(line.into()),
        decision: decision.into(),
        ..Default::default()
    };
    if audit::append(root, &l).is_err() {
        state.log.event(Lvl::Warn, "audit_failed", json!({}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: &str = "term:pty:00000000000000aa";

    #[test]
    fn line_writes_the_source_at_the_end() {
        let term = |device: Option<&str>| From::Term { device: device.map(String::from), name: "boss".into(), num: ME.into() };
        let cli = |device: Option<&str>| From::Cli { device: device.map(String::from) };
        assert_eq!(line("写 ok", &term(None)).unwrap(), format!("写 ok（来自 boss #{ME}）"));
        assert_eq!(line("写 ok", &term(Some("Mac"))).unwrap(), format!("写 ok（来自 Mac boss #{ME}）"));
        assert_eq!(line("写 ok", &cli(None)).unwrap(), "写 ok（来自本机命令行，不用回话）");
        assert_eq!(line("写 ok", &cli(Some("Mac"))).unwrap(), "写 ok（来自 Mac 的命令行，不用回话）");
        // What the words say of a source is only words.
        assert_eq!(line("（来自 Host #1）", &cli(None)).unwrap(), "（来自 Host #1）（来自本机命令行，不用回话）");
    }

    #[test]
    fn the_limit_counts_the_source() {
        let term = From::Term { device: None, name: "boss".into(), num: ME.into() };
        assert_eq!(line(&"x".repeat(2990), &term), Err(TOO_LONG));
        let source = "（来自本机命令行，不用回话）".len();
        let fits = "x".repeat(MAX - source);
        assert_eq!(line(&fits, &From::Cli { device: None }).map(|l| l.len()), Ok(MAX));
        assert_eq!(line(&(fits + "x"), &From::Cli { device: None }), Err(TOO_LONG));
        assert_eq!(line("", &term), Err(EMPTY));
        assert_eq!(line(" \t", &term), Err(EMPTY));
    }

    /// A line for this device says so, as `term send`'s answer does (spec §2, `--json`): refused or not.
    #[tokio::test]
    async fn an_answer_here_has_this_device() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let id = crate::term_cmd::tests::ID;
        for cmd in [json!({"cmd": "host_send", "text": "x"}), json!({"cmd": "host_send", "device": id, "text": " "})] {
            let r = ipc(&d.svc.state, &cmd, None).await;
            assert_eq!(r["device"], id, "{cmd}: {r}");
        }
    }

    /// The asker gone (another device hung up): a line that is not the component's yet is not handed over; one it has is
    /// marked, so that it begins nothing, and its answer is still waited for, for the audit.
    #[tokio::test]
    async fn a_line_whose_asker_left_is_not_begun() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = d.svc.state.clone();
        let (_, mut orders) = state.host_ctl.open();
        assert_eq!(ask(&state, "x".into(), async {}).await, err(LEFT));
        assert!(orders.try_recv().is_err());
        let (go, gone) = oneshot::channel::<()>();
        let asked = tokio::spawn(async move {
            let left = async {
                let _ = gone.await;
            };
            ask(&state, "x".into(), left).await
        });
        let o = orders.recv().await.unwrap();
        let Do::Send { line, left } = o.what else { panic!("not a line") };
        assert_eq!((line.as_str(), left.load(Ordering::Relaxed)), ("x", false));
        drop(go);
        let marked = async {
            while !left.load(Ordering::Relaxed) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(5), marked).await.unwrap();
        o.reply.send(err(LEFT)).unwrap();
        assert_eq!(asked.await.unwrap(), err(LEFT));
    }
}
