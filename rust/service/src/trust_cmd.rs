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
const SEEN_MAX: usize = 2000;
/// What the record of a person's answers to a command holds: the page counts these to propose a kind.
const SEEN: [&str; 5] = [decision::ALLOWED_ONCE, decision::DENIED, decision::CLOSED, decision::REGRETTED, decision::DECLINED];

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// The JetKVM build has no Host component (rapp-edge design §3.1).
#[cfg(not(feature = "full"))]
fn host_name(_state: &State) -> Option<String> {
    None
}

/// The Host component's terminal name, or None when this service has no Host component.
#[cfg(feature = "full")]
fn host_name(state: &State) -> Option<String> {
    if !state.components.has("host") {
        return None;
    }
    let item = state.components.list_json().as_array()?.iter().find(|c| c["id"] == "host")?.clone();
    Some(item["config"]["name"].as_str().unwrap_or("host").to_string())
}

/// The page: what is open, the classes, the last lines newest first, and `seen`: the answers of the last 30 days.
fn page(root: &std::path::Path, host_name: Option<String>) -> Value {
    let (t, why) = Trust::load(root);
    let mut recent = audit::read(root, RECENT_DAYS, today());
    recent.reverse();
    recent.truncate(RECENT_MAX);
    let mut seen: Vec<Line> = audit::read(root, SEEN_DAYS, today()).into_iter().filter(|l| SEEN.contains(&l.decision.as_str())).collect();
    seen.reverse();
    seen.truncate(SEEN_MAX);
    let builtin: Vec<Value> = BUILTIN.iter().map(|(k, l)| json!({"kind": k, "label": l})).collect();
    let mut v = json!({"ok": true, "open": t.open, "builtin": builtin, "recent": recent, "seen": seen});
    if let Some(n) = host_name {
        v["host_name"] = json!(n);
    }
    if let Some(why) = why {
        v["why"] = json!(why);
    }
    // What a person let AI tools' questions through for beyond once (approve-tier spec §3.8).
    let (rules, why) = rapp_net::approve::load(root);
    v["approve"] = json!(rules);
    if let Some(why) = why {
        v["approve_why"] = json!(why);
    }
    v
}

/// A person takes away the rule `id` of `approve.json` (approve-tier spec §3.8): the page, with `changed`.
fn revoke(state: &State, root: &std::path::Path, peer: &Peer, id: &str) -> Value {
    let page_now = |changed: bool| {
        let mut v = page(root, host_name(state));
        v["changed"] = json!(changed);
        v
    };
    match revoke_rule(root, peer.id.clone(), id) {
        Ok((gone, audit_err)) => {
            if let Some(e) = audit_err {
                state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
            }
            if gone {
                state.log.event(Lvl::Info, "approve_revoked", By::Remote(peer).fields(json!({})));
            }
            page_now(gone)
        }
        Err(e) => rapp_net::line::err(e),
    }
}

/// Takes the rule `id` away, with a line in the audit record for it: whether there was one, and the line's write error.
fn revoke_rule(root: &std::path::Path, device: Option<String>, id: &str) -> Result<(bool, Option<std::io::Error>), &'static str> {
    if id.trim().is_empty() {
        return Err("id");
    }
    let gone = rapp_net::approve::remove(root, |r| r.id == id).map_err(|_| "cannot write")?;
    let Some(r) = gone.into_iter().next() else { return Ok((false, None)) };
    let line = Line {
        ts: audit::now_ms(),
        via: via::APPROVE.into(),
        who: who::PERSON.into(),
        device,
        target: r.term.clone().map(|id| Term { id, name: r.term_name.clone().unwrap_or_default(), cwd: Some(r.project.clone()) }),
        kind: vec![r.kind.clone()],
        text: r.text.clone(),
        decision: decision::CLOSED.into(),
        by: vec![r.id.clone()],
        ..Default::default()
    };
    Ok((true, audit::append(root, &line).err()))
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
            Op::Trust => page(root, host_name(state)),
            Op::SetTrust { kind, open, text, mark, of } => set(state, root, peer, &kind, open, text, mark, of),
            Op::SetApprove { id } => revoke(state, root, peer, &id),
            _ => rapp_net::line::err("unknown op"),
        },
    };
    rapp_net::line::write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn set(state: &State, root: &std::path::Path, peer: &Peer, kind: &str, open: bool, text: Option<String>, mark: Option<String>, of: Option<u64>) -> Value {
    let device = peer.id.clone().unwrap_or_default();
    let done = match apply(root, &device, kind, open, text, mark.as_deref(), of) {
        Ok(d) => d,
        Err(e) => return rapp_net::line::err(e),
    };
    for e in &done.audit_errs {
        state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
    }
    if done.changed && mark.is_none() {
        state.log.event(Lvl::Info, "trust_set", By::Remote(peer).fields(json!({"open": open})));
    }
    let mut v = page(root, host_name(state));
    v["changed"] = json!(done.changed);
    v
}

struct Done {
    changed: bool,
    audit_errs: Vec<std::io::Error>,
}

/// A person's change on the page. `mark` (then `open` is ignored, nothing is opened or closed): `decline` records that
/// the person does not want a kind proposed; `regret` that it should not have been allowed (`of`: the line). What let
/// the line through is closed by a plain close first (spec §5.3).
fn apply(root: &std::path::Path, device: &str, kind: &str, open: bool, text: Option<String>, mark: Option<&str>, of: Option<u64>) -> Result<Done, &'static str> {
    use rapp_net::msg::mark as m;
    if kind.trim().is_empty() {
        return Err("kind");
    }
    if mark.is_some_and(|k| k != m::DECLINE && k != m::REGRET) {
        return Err("mark");
    }
    if mark.is_none() && open && !may_open(root, kind, text.as_deref()) {
        return Err("not seen");
    }
    let mut done = Done { changed: false, audit_errs: vec![] };
    let mut note = |decision: &str, of: Option<u64>, text: Option<String>| {
        let line = Line {
            ts: audit::now_ms(),
            via: via::TRUST.into(),
            who: who::PERSON.into(),
            device: Some(device.to_string()),
            kind: vec![kind.into()],
            text,
            decision: decision.into(),
            of,
            ..Default::default()
        };
        if let Err(e) = audit::append(root, &line) {
            done.audit_errs.push(e);
        }
    };
    if let Some(k) = mark {
        note(if k == m::DECLINE { decision::DECLINED } else { decision::REGRETTED }, of.filter(|_| k == m::REGRET), text);
        return Ok(done);
    }
    let changed = {
        let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
        match open {
            true => trust::open(root, trust::Open { kind: kind.into(), since: audit::now_ms() / 1000, device: device.to_string(), text: text.clone() }),
            false => trust::close(root, kind),
        }
    }
    .map_err(|_| "cannot write")?;
    if changed {
        note(if open { decision::OPENED } else { decision::CLOSED }, None, text);
    }
    done.changed = changed;
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::approve::{self, Rule};

    /// Approve-tier spec §3.8: the page lists the rules; taking one away leaves a line, and the others.
    #[test]
    fn the_page_lists_the_rules_and_one_is_taken_away() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        assert_eq!(page(root, None)["approve"], json!([]), "none yet");
        let p = Rule::project("/w/a", "cargo test", 7, "phone", Some("approve Bash: cargo test".into()));
        let s = Rule::session("term:pty:k", "工作", 9, "claude-code", "/w/a", "write-in-dir", 8, "phone", None);
        approve::add(root, vec![p.clone(), s.clone()]).unwrap();
        let v = page(root, None);
        assert_eq!(v["approve"], json!([p, s]));
        assert!(v.get("approve_why").is_none());
        assert!(!revoke_rule(root, Some("mac".into()), "nope").unwrap().0, "not there: nothing");
        assert!(audit::read(root, 1, today()).is_empty());
        let (gone, err) = revoke_rule(root, Some("mac".into()), &s.id).unwrap();
        assert!(gone && err.is_none());
        assert_eq!(approve::load(root).0, vec![p]);
        let l = audit::read(root, 1, today());
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].via.as_str(), l[0].who.as_str(), l[0].decision.as_str(), l[0].device.as_deref()), ("approve", "person", "closed", Some("mac")));
        assert_eq!((l[0].kind.clone(), l[0].by.clone()), (vec!["write-in-dir".to_string()], vec![s.id.clone()]));
        assert_eq!(l[0].target.as_ref().map(|t| (t.id.as_str(), t.name.as_str())), Some(("term:pty:k", "工作")));
        assert_eq!(revoke_rule(root, None, " ").err(), Some("id"));
        std::fs::write(approve::path(root), "[]").unwrap();
        assert!(page(root, None)["approve_why"].is_string(), "a file that cannot be used says so");
    }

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
        let p = page(root, None);
        assert_eq!((&p["recent"][0]["text"], &p["recent"][1]["text"]), (&json!("second"), &json!("first")));
        assert_eq!(p["open"][0]["kind"], "read-only");
        assert_eq!(p["builtin"].as_array().unwrap().len(), 4);
    }

    fn at(kind: &str, decision: &str, ts: u64) -> Line {
        Line { ts, via: via::SEND.into(), who: who::TERM.into(), kind: vec![kind.into()], decision: decision.into(), ..Default::default() }
    }

    fn decisions(root: &std::path::Path) -> Vec<String> {
        audit::read(root, 1, today()).into_iter().map(|l| l.decision).collect()
    }

    #[test]
    fn page_gives_seen() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let now = audit::now_ms();
        audit::append(root, &at("old", decision::DENIED, now - 31 * 86_400_000)).unwrap();
        for (i, dec) in ["allowed_once", "denied", "closed", "regretted", "declined", "opened", "void", "open"].iter().enumerate() {
            audit::append(root, &at("k", dec, now + i as u64)).unwrap();
        }
        let p = page(root, Some("host".into()));
        let got: Vec<&str> = p["seen"].as_array().unwrap().iter().map(|l| l["decision"].as_str().unwrap()).collect();
        assert_eq!(got, ["declined", "regretted", "closed", "denied", "allowed_once"]);
        assert_eq!(p["host_name"], "host");
        assert!(page(root, None).get("host_name").is_none());
    }

    #[test]
    fn decline_writes_a_line_only() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let done = apply(root, "dev", "touch", true, Some("touch x".into()), Some("decline"), None).unwrap();
        assert!(!done.changed);
        assert!(Trust::load(root).0.open.is_empty());
        let l = audit::read(root, 1, today());
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].decision.as_str(), l[0].who.as_str(), l[0].device.as_deref()), ("declined", "person", Some("dev")));
        assert_eq!(l[0].kind, ["touch"]);
    }

    #[test]
    fn regret_only_writes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        audit::append(root, &line(&["touch"], None, "touch x")).unwrap();
        apply(root, "dev", "touch", true, None, None, None).unwrap();
        let done = apply(root, "dev", "touch", true, None, Some("regret"), Some(42)).unwrap();
        assert!(!done.changed);
        assert_eq!(Trust::load(root).0.open.len(), 1, "a mark closes nothing");
        assert_eq!(decisions(root), ["denied", "opened", "regretted"]);
        assert_eq!(audit::read(root, 1, today()).last().unwrap().of, Some(42));
    }

    #[test]
    fn regret_of_what_is_not_open() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let done = apply(root, "dev", "touch", false, None, Some("regret"), Some(1)).unwrap();
        assert!(!done.changed);
        assert_eq!(decisions(root), ["regretted"]);
    }

    #[test]
    fn unknown_mark() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(apply(d.path(), "dev", "touch", false, None, Some("nope"), None).err(), Some("mark"));
        assert!(audit::read(d.path(), 1, today()).is_empty());
    }
}
