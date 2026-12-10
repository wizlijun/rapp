//! Getting a file that a session of another device handed over (spec §4.2, get), for a program of this one.

use super::local::{here, now_ms, open, own_lack};
use super::{store, BROKEN};
use crate::ipc::Asker;
use crate::pipe::PipeErr;
use crate::state::State;
use rapp_conn::res::fetch::{self, Giver, Want};
use rapp_conn::Pipe;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::watch;

/// Another device, for as long as `asker` is there. `far`: where how much of a file is here goes, `(got, size)`.
struct Other<'a> {
    state: &'a State,
    device: &'a str,
    asker: Asker,
    far: watch::Sender<(u64, u64)>,
}

impl Giver for Other<'_> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        ask(self.state, self.device, op, &self.asker).await
    }

    /// No update restarts the service while bytes move.
    fn moves(&self) {
        self.state.activity.touch();
    }

    fn progress(&self, got: u64, size: u64) {
        self.far.send_replace((got, size));
    }

    async fn unwanted(&self) {
        self.asker.gone().await
    }
}

/// IPC `res_get` `{"addr","ui","ask_over"?,"refs"?}`: the file of that address as a path on this device, with one line in the trace.
/// An address of this very device gives the file itself. When `asker` goes away the transfer is broken off. When more than
/// `ask_over` bytes must come, none does and there is no line: the error is `big`, with the `size` of the file.
/// `refs`, only with `ui`: what a document of another device refers to comes too, as far as it does (`fetch_refs`), before the
/// reply, which is about the document alone; so is `far`, where how much of the file is here goes, `(got, size)`.
pub async fn get(state: &Arc<State>, cmd: &Value, far: watch::Sender<(u64, u64)>, asker: Asker) -> Value {
    let (data, own) = match here(state) {
        Ok(h) => h,
        Err(r) => return own_lack(r),
    };
    let Some((device, term, path)) = addressed(cmd) else { return err("bad address") };
    let (ts, mine, ui) = (now_ms(), device == own, cmd["ui"] == true);
    let (ask_over, mut moved) = (cmd["ask_over"].as_u64(), 0);
    let other = Other { state, device: &device, asker, far };
    let mut copy = None;
    let r = if mine {
        match open(state, &term, &path, ui, ("local", None)).await {
            Ok(f) => ok(json!({"path": f.path.to_string_lossy(), "bytes": f.size, "fresh": false})),
            Err(r) => own_lack(r),
        }
    } else {
        match store::local_path(&data, &device, &path) {
            Ok(dest) => {
                let r = fetch::fetch(&data, &dest, &other, &Want { term: &term, path: &path, ui, ask_over, preview: false }, &mut moved).await;
                copy = (r["ok"] == true && r["stale"] != true).then_some(dest);
                r
            }
            Err("bad address") => return err("bad address"),
            Err(e) => err(e),
        }
    };
    if r["error"] == fetch::BIG {
        return r;
    }
    let line = rapp_conn::res::log::got(ts, (!mine).then_some(device.as_str()), (&term, &path), ui, moved, &r);
    super::log::noted(state, data.clone(), own.clone(), line).await;
    if let Some(copy) = copy.filter(|_| ui && cmd["refs"] == true) {
        for line in fetch::fetch_refs(&data, &device, &other, &term, &path, &copy).await {
            super::log::noted(state, data.clone(), own.clone(), line).await;
        }
    }
    r
}

/// Device, session (as it is stored, `key::stored_id`) and path of the `addr` in `cmd`; None when that is none of a device.
pub(super) fn addressed(cmd: &Value) -> Option<(String, String, String)> {
    let (device, term, path) = cmd["addr"].as_str().and_then(rapp_net::res_addr::parse)?;
    rapp_net::crypto::is_valid_id(&device).then(|| (device, rapp_term::key::stored_id(&term), path))
}

/// Why a device could not be asked, as the reply has it.
pub(crate) fn unasked(e: PipeErr) -> String {
    match e {
        PipeErr::Other(why) => fetch::unasked(&why).into(),
        e => e.as_str().into(),
    }
}

/// `op` to `device`: the stream behind its reply, and the reply, which is `ok`. Any other is the error.
pub(super) async fn ask(state: &State, device: &str, op: &Op, asker: &Asker) -> Result<(Pipe, Value), String> {
    let (s, head) = tokio::select! {
        r = crate::pipe::stream(state, device, op) => r.map_err(unasked)?,
        _ = asker.gone() => return Err(BROKEN.into()),
    };
    if head["ok"] != true {
        return Err(fetch::refusal(&head));
    }
    Ok((s, head))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::attended;
    use crate::term_cmd::tests::dev;

    #[test]
    fn what_was_no_answer_is_offline() {
        assert_eq!(unasked(PipeErr::Other("relay unreachable: invalid remote address: 10.0.0.2:0".into())), "offline");
        assert_eq!(unasked(PipeErr::Offline), "offline");
        assert_eq!(unasked(PipeErr::Other("bad key".into())), "bad key");
        assert_eq!(unasked(PipeErr::NoKey), "no key");
        assert_eq!(unasked(PipeErr::Unsure), "unsure");
        assert_eq!(unasked(PipeErr::Refused("denied".into())), "denied");
    }

    /// For getting a file and for opening one on its device.
    #[test]
    fn an_address_is_taken_with_a_key_in_either_case() {
        let of = |addr: &str| addressed(&json!({"addr": addr}));
        let want = Some(("123456789".to_string(), "term:pty:1796734500T0A".to_string(), "/a/B.md".to_string()));
        for term in ["term:pty:1796734500T0A", "term:pty:1796734500t0a"] {
            assert_eq!(of(&rapp_net::res_addr::format("123456789", term, "/a/B.md")), want, "{term}");
        }
        assert_eq!(of(&rapp_net::res_addr::format("mini", "term:pty:1796734500T0A", "/a/B.md")), None);
    }

    #[tokio::test]
    async fn an_update_waits_while_a_file_comes() {
        let d = dev(|_| None).await;
        let (state, long) = (&d.svc.state, std::time::Duration::from_secs(600));
        assert!(state.activity.quiet_for(long));
        let (_program, conn) = tokio::io::duplex(1);
        let (far, at) = tokio::sync::watch::channel((0, 0));
        attended(&mut tokio::io::BufReader::new(conn), |asker| async move {
            let other = Other { state, device: "123456789", asker, far };
            other.moves();
            other.progress(1, 5);
        })
        .await;
        assert!(!state.activity.quiet_for(long));
        assert_eq!(*at.borrow(), (1, 5));
    }
}
