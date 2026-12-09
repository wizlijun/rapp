//! `trust_ls` and `trust_close` on the local IPC (exec-permission spec §4.3), for `rapp trust`. Opening a kind is not
//! here: only a person does that, on the app's 「放行」 page. Closing one leaves a line in the audit record.

use crate::forward::{admit, Caller};
use crate::sharing::By;
use crate::state::{Peer, State};
use rapp_net::msg::Op;
use tokio::io::AsyncWriteExt;
use rapp_net::audit::{self, decision, via, who, Line, Term};
use rapp_net::log::Lvl;
use rapp_net::trust::{self, Trust};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// One change of `trust.json` at a time.
static FILE: Mutex<()> = Mutex::new(());

const NO_ROOT: &str = "no data root";

/// `{"ok":true,"open":[..]}`, with `why` when the file cannot be used.
pub fn list(state: &State) -> Value {
    let Some(root) = state.own_name.data_root() else { return rapp_net::line::err(NO_ROOT) };
    let (t, why) = Trust::load(root);
    let mut v = json!({"ok": true, "open": t.open});
    if let Some(why) = why {
        v["why"] = json!(why);
    }
    v
}

/// Closes `cmd.kind`: `{"ok":true,"closed":bool}`. `cmd.caller`: the terminal the command was run in, if any.
pub fn close(state: &State, cmd: &Value) -> Value {
    let Some(root) = state.own_name.data_root() else { return rapp_net::line::err(NO_ROOT) };
    let Some(kind) = cmd["kind"].as_str().filter(|k| !k.trim().is_empty()) else { return rapp_net::line::err("kind") };
    let closed = {
        let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
        match trust::close(root, kind) {
            Ok(c) => c,
            Err(_) => return rapp_net::line::err("cannot write"),
        }
    };
    if closed {
        let caller = cmd["caller"].as_str().filter(|c| !c.is_empty()).map(|id| Term { id: id.into(), ..Default::default() });
        let line = Line {
            ts: audit::now_ms(),
            via: via::TRUST.into(),
            who: who::TERM.into(),
            caller,
            kind: vec![kind.into()],
            decision: decision::CLOSED.into(),
            ..Default::default()
        };
        if let Err(e) = audit::append(root, &line) {
            state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
        }
    }
    json!({"ok": true, "closed": closed})
}

/// The classes opened as one, with what the page calls them.
pub const BUILTIN: [(&str, &str); 4] =
    [("read-only", "只看不改的命令"), ("read-file", "读文件"), ("write-in-dir", "在任务目录里写"), ("trust-dir", "信任任务目录")];
/// How far back the page lists, and how far back a kind may have been seen to be opened, in days; and how many lines.
const RECENT_DAYS: u32 = 7;
const SEEN_DAYS: u32 = 30;
const RECENT_MAX: usize = 200;

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// The page: what is open, the classes, and the last lines, newest first.
fn page(root: &std::path::Path) -> Value {
    let (t, why) = Trust::load(root);
    let mut recent = audit::read(root, RECENT_DAYS, today());
    recent.reverse();
    recent.truncate(RECENT_MAX);
    let builtin: Vec<Value> = BUILTIN.iter().map(|(k, l)| json!({"kind": k, "label": l})).collect();
    let mut v = json!({"ok": true, "open": t.open, "builtin": builtin, "recent": recent});
    if let Some(why) = why {
        v["why"] = json!(why);
    }
    v
}

/// Whether `kind` may be opened (§4.3): a class, or a kind seen in the record lately and not always asked; a literal one
/// with its own line.
fn may_open(root: &std::path::Path, kind: &str, text: Option<&str>) -> bool {
    if BUILTIN.iter().any(|(k, _)| *k == kind) {
        return true;
    }
    audit::read(root, SEEN_DAYS, today()).iter().any(|l| {
        l.never.is_none()
            && l.kind.iter().any(|k| k == kind)
            && (!kind.starts_with("lit:") || (text.is_some() && l.text.as_deref() == text))
    })
}

/// `trust` and `set_trust` from another device: a key-trusted one only, as a person's.
pub async fn request(state: &Arc<State>, mut s: rapp_conn::Pipe, peer: &Peer, op: Op) -> anyhow::Result<()> {
    let reply = match (state.own_name.data_root(), admit(&Caller { fp: peer.fp.as_ref(), server: false }, true)) {
        (_, Err(d)) => {
            state.log.event(Lvl::Warn, "trust_refused", By::Remote(peer).fields(json!({"reason": d.as_str()})));
            rapp_net::line::err(d.as_str())
        }
        (None, _) => rapp_net::line::err(NO_ROOT),
        (Some(root), Ok(_)) => match op {
            Op::Trust => page(root),
            Op::SetTrust { kind, open, text, .. } => set(state, root, peer, &kind, open, text),
            _ => rapp_net::line::err("unknown op"),
        },
    };
    rapp_net::line::write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

fn set(state: &State, root: &std::path::Path, peer: &Peer, kind: &str, open: bool, text: Option<String>) -> Value {
    if kind.trim().is_empty() {
        return rapp_net::line::err("kind");
    }
    if open && !may_open(root, kind, text.as_deref()) {
        return rapp_net::line::err("not seen");
    }
    let device = peer.id.clone().unwrap_or_default();
    let done = {
        let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
        match open {
            true => trust::open(root, trust::Open { kind: kind.into(), since: audit::now_ms() / 1000, device: device.clone(), text: text.clone() }),
            false => trust::close(root, kind),
        }
    };
    let changed = match done {
        Ok(c) => c,
        Err(_) => return rapp_net::line::err("cannot write"),
    };
    if changed {
        let line = Line {
            ts: audit::now_ms(),
            via: via::TRUST.into(),
            who: who::PERSON.into(),
            device: Some(device),
            kind: vec![kind.into()],
            text,
            decision: if open { decision::OPENED } else { decision::CLOSED }.into(),
            ..Default::default()
        };
        if let Err(e) = audit::append(root, &line) {
            state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
        }
        state.log.event(Lvl::Info, "trust_set", By::Remote(peer).fields(json!({"open": open})));
    }
    let mut v = page(root);
    v["changed"] = json!(changed);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: &[&str], never: Option<&str>, text: &str) -> Line {
        Line {
            ts: audit::now_ms(),
            via: via::SEND.into(),
            who: who::TERM.into(),
            kind: kind.iter().map(|k| k.to_string()).collect(),
            never: never.map(String::from),
            text: Some(text.into()),
            decision: decision::DENIED.into(),
            ..Default::default()
        }
    }

    #[test]
    fn what_may_be_opened() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        for (k, _) in BUILTIN {
            assert!(may_open(root, k, None), "{k}");
        }
        assert!(!may_open(root, "cargo test", None), "never seen");
        audit::append(root, &line(&["cargo test"], None, "cargo test")).unwrap();
        audit::append(root, &line(&[], Some("delete"), "rm -rf /")).unwrap();
        audit::append(root, &line(&["lit:0123456789abcdef"], None, "echo $(date)")).unwrap();
        assert!(may_open(root, "cargo test", None));
        assert!(!may_open(root, "rm", None) && !may_open(root, "delete", None), "always asked");
        assert!(may_open(root, "lit:0123456789abcdef", Some("echo $(date)")));
        assert!(!may_open(root, "lit:0123456789abcdef", None) && !may_open(root, "lit:0123456789abcdef", Some("echo x")));
    }

    #[test]
    fn the_page_has_the_newest_first() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        audit::append(root, &line(&["ls"], None, "first")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        audit::append(root, &line(&["ls"], None, "second")).unwrap();
        trust::open(root, trust::Open { kind: "read-only".into(), since: 1, device: "d".into(), text: None }).unwrap();
        let p = page(root);
        assert_eq!((&p["recent"][0]["text"], &p["recent"][1]["text"]), (&json!("second"), &json!("first")));
        assert_eq!(p["open"][0]["kind"], "read-only");
        assert_eq!(p["builtin"].as_array().unwrap().len(), 4);
    }
}
