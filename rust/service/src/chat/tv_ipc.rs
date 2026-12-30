//! The IPC `tv_ls`, `tv_show`, `tv_meeting`, `tv_add`, `tv_rm` (rapp-tv spec §3, §5, §6): the document `tv` of the center
//! service read and changed with `center_doc` (as the seats), each change in the audit record, and `chat ls` told at once.
//! `tv_now` is [`super::tv_now`]. Who switched is the process at the other end (`origin`), never what the request says;
//! a card marked 外部风险 never gets here (`origin::gate`).

use super::tv::{self, DOC};
use crate::shares::{Proto, Share};
use crate::state::State;
use rapp_net::audit::{self, Line, Term};
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// Who asks: the rApp terminal the process runs in (id, name), and whether it said the owner's token.
#[derive(Clone, Debug, Default)]
pub struct Caller {
    pub term: Option<(String, String)>,
    pub owner: bool,
}

fn now_ms() -> u64 {
    audit::now_ms()
}

pub async fn ipc(state: &Arc<State>, cmd: &Value, caller: Caller) -> Value {
    if cmd["as_owner"] == true && !caller.owner {
        return err(crate::ipc::OWNER_REFUSED);
    }
    match cmd["cmd"].as_str() {
        Some("tv_ls") => ls(state).await,
        Some("tv_now") => super::tv_now::now(state, cmd).await,
        Some("tv_show") => show(state, cmd, &caller).await,
        Some("tv_meeting") => meeting(state, cmd, &caller).await,
        Some("tv_add") => add(state, cmd, &caller).await,
        Some("tv_rm") => rm(state, cmd, &caller).await,
        _ => err("unknown cmd"),
    }
}

/// The center service's word, as the reply has it.
fn center_err(e: &str) -> Value {
    match e {
        "no_center" => err("no_center"),
        _ => json!({"ok": false, "error": "center", "why": e}),
    }
}

/// The document as it is now; `chat ls` keeps it.
pub(crate) async fn read(state: &Arc<State>) -> Result<Value, Value> {
    let (_, v) = crate::center_doc::get_doc(state, DOC).await.map_err(center_err)?;
    let doc = tv::doc_of(v);
    state.chat_board.tv.put(Some(doc.clone()));
    Ok(doc)
}

/// The names of the Hosts by device, as the seats keep them (else the device's name).
pub(crate) async fn names(state: &Arc<State>) -> impl Fn(&str) -> Option<String> + Send + Sync {
    let (s, _) = super::seats_now(state).await;
    let devs = super::fetch::devices(state);
    move |d: &str| s.names.get(d).map(|n| n.0.clone()).filter(|n| !n.is_empty()).or_else(|| devs.iter().find(|x| x.id == d).map(|x| x.name.clone()))
}

/// Reads the document, changes it with `f` and writes it. What `f` refuses on the copy read first is the answer, and
/// nothing is written; nor when `same` says the change changed nothing. On a newer copy (`edit_doc` reads again after a
/// conflict) `f` runs again, and the last answer counts.
async fn change<T: Send>(
    state: &Arc<State>,
    f: &(dyn Fn(Value) -> Result<(Value, T), Value> + Sync),
    same: impl Fn(&T) -> bool,
) -> Result<(Value, T), Value> {
    let first = f(read(state).await?)?;
    if same(&first.1) {
        return Ok(first);
    }
    let out: Mutex<Option<Result<(Value, T), Value>>> = Mutex::new(None);
    let write = |v: Value| {
        let d = tv::doc_of(v);
        let r = f(d.clone());
        let next = r.as_ref().map_or(d, |(n, _)| n.clone());
        *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
        next
    };
    crate::center_doc::edit_doc(state, DOC, now_ms(), &write).await.map_err(center_err)?;
    let r = out.into_inner().unwrap_or_else(|e| e.into_inner()).unwrap_or(Ok(first));
    if let Ok((d, _)) = &r {
        state.chat_board.tv.put(Some(d.clone()));
    }
    r
}

/// The source as it is stored. A web address of this device (`local`, from the command line) becomes this device's port, and
/// only when that port is shared already, as a web page (A3: rapp never shares it); `share` is its share here.
pub fn stored_src(src: &Value, own: &str, share: Option<&Share>) -> Result<Value, Value> {
    match src["kind"].as_str() {
        Some("image" | "video") if src["addr"].is_string() => Ok(src.clone()),
        Some("web") if src["local"] == true => {
            let port = src["port"].as_u64().and_then(|p| u16::try_from(p).ok()).ok_or_else(|| err("bad src"))?;
            let Some(share) = share else { return Err(json!({"ok": false, "error": "not shared", "port": port})) };
            let proto = share.protocol();
            if !matches!(proto, Proto::Http | Proto::Https) {
                return Err(json!({"ok": false, "error": "not web", "port": port, "proto": proto.as_str()}));
            }
            Ok(json!({"kind": "web", "as": src["as"], "device": own, "port": port, "proto": src["proto"], "path": src["path"]}))
        }
        Some("web") if src["url"].as_str().is_some_and(|u| u.starts_with("https://")) => Ok(json!({"kind": "web", "as": src["as"], "url": src["url"]})),
        _ => Err(err("bad src")),
    }
}

/// `by` of a change made here (R6.4).
pub fn by_of(own: &str, caller: &Caller, as_owner: bool) -> Value {
    json!({"device": own, "term": caller.term.as_ref().map(|t| t.0.clone()), "owner": as_owner && caller.owner})
}

/// A title as it may be kept: no control characters, at most 20 characters.
pub fn title_of(t: &str) -> String {
    t.chars().filter(|c| !c.is_control()).take(tv::NAME_MAX).collect()
}

/// The audit line of a change (R6.5): who, which command, the title or name, the kind; never an address (A4).
pub fn audit_line(ts: u64, what: &str, caller: &Caller, as_owner: bool, text: &str, kind: Option<&str>) -> Line {
    let who = if as_owner && caller.owner {
        audit::who::OWNER
    } else if caller.term.is_some() {
        audit::who::TERM
    } else {
        audit::who::PERSON
    };
    Line {
        ts,
        via: audit::via::TV.into(),
        who: who.into(),
        caller: caller.term.as_ref().map(|(id, name)| Term { id: id.clone(), name: name.clone(), cwd: None }),
        kind: kind.map(|k| vec![k.to_string()]).unwrap_or_default(),
        text: (!text.is_empty()).then(|| text.to_string()),
        decision: what.into(),
        ..Default::default()
    }
}

fn audit(state: &State, line: &Line) {
    let Some(root) = state.own_name.data_root() else { return };
    if let Err(e) = audit::append(root, line) {
        state.log.event(Lvl::Warn, "audit_failed", json!({"err": e.kind().to_string()}));
    }
}

fn own(state: &State) -> Result<String, Value> {
    crate::sink::own_id(state).ok_or_else(|| err("no id yet"))
}

async fn answer(state: &Arc<State>, doc: &Value, mut extra: Value) -> Value {
    let names = names(state).await;
    extra["tv"] = tv::listing(doc, now_ms(), &names);
    // Which device "this one" is, for the words of the command line.
    extra["me"] = json!(crate::sink::own_id(state));
    ok(extra)
}

async fn ls(state: &Arc<State>) -> Value {
    match read(state).await {
        Ok(doc) => answer(state, &doc, json!({})).await,
        Err(e) => e,
    }
}

fn kind_word(src: &Value) -> Option<String> {
    src["kind"].as_str().map(|k| match tv::as_of(src).as_str() {
        Some(a) if k == "web" => format!("web:{a}"),
        _ => k.to_string(),
    })
}

async fn show(state: &Arc<State>, cmd: &Value, caller: &Caller) -> Value {
    let own = match own(state) {
        Ok(o) => o,
        Err(e) => return e,
    };
    let as_owner = cmd["as_owner"] == true;
    let src = match cmd["src"].is_object() {
        true => match stored_src(&cmd["src"], &own, cmd["src"]["port"].as_u64().and_then(|p| u16::try_from(p).ok()).and_then(|p| state.shares.get(p)).as_ref()) {
            Ok(s) => Some(s),
            Err(e) => return e,
        },
        false => None,
    };
    let channel = cmd["channel"].as_str().map(String::from);
    if src.is_none() && channel.is_none() {
        return err("bad src");
    }
    let (for_s, stay) = (cmd["for"].as_u64(), cmd["stay"] == true);
    let by = by_of(&own, caller, as_owner);
    let at = now_ms();
    let title = cmd["title"].as_str().map(title_of).filter(|t| !t.is_empty());
    let f = |d: Value| -> Result<(Value, Value), Value> {
        let (src, ch) = match (&src, &channel) {
            (Some(s), _) => (s.clone(), Value::Null),
            (None, Some(name)) => match d["channels"].as_array().into_iter().flatten().find(|c| c["name"] == name.as_str()) {
                Some(c) => (c["src"].clone(), json!(name)),
                None => return Err(json!({"ok": false, "error": "no channel", "name": name})),
            },
            (None, None) => unreachable!(),
        };
        let title = title.clone().or_else(|| ch.as_str().map(title_of)).unwrap_or_default();
        let until = tv::until_of(&src, for_s, stay, at);
        let entry = json!({"channel": ch, "title": title, "src": src, "by": by, "at": at, "until": until});
        let d = tv::show(d, entry);
        let on = d["now"].clone();
        Ok((d, on))
    };
    match change(state, &f, |_| false).await {
        Ok((doc, on)) => {
            audit(state, &audit_line(at, "show", caller, as_owner, on["title"].as_str().unwrap_or(""), kind_word(&on["src"]).as_deref()));
            answer(state, &doc, json!({"changed": true, "seq": on["seq"]})).await
        }
        Err(e) => e,
    }
}

async fn meeting(state: &Arc<State>, cmd: &Value, caller: &Caller) -> Value {
    let as_owner = cmd["as_owner"] == true;
    let if_seq = cmd["if_seq"].as_u64();
    let at = now_ms();
    let f = |d: Value| -> Result<(Value, bool), Value> { Ok(tv::meeting(d, if_seq, at)) };
    match change(state, &f, |changed| !changed).await {
        Ok((doc, changed)) => {
            if changed {
                audit(state, &audit_line(at, "meeting", caller, as_owner, "", None));
            }
            answer(state, &doc, json!({"changed": changed})).await
        }
        Err(e) => e,
    }
}

async fn add(state: &Arc<State>, cmd: &Value, caller: &Caller) -> Value {
    let own = match own(state) {
        Ok(o) => o,
        Err(e) => return e,
    };
    let Some(name) = cmd["name"].as_str().map(String::from) else { return err("bad name") };
    let share = cmd["src"]["port"].as_u64().and_then(|p| u16::try_from(p).ok()).and_then(|p| state.shares.get(p));
    let src = match stored_src(&cmd["src"], &own, share.as_ref()) {
        Ok(s) => s,
        Err(e) => return e,
    };
    let at = now_ms();
    let by = by_of(&own, caller, false);
    let f = |d: Value| -> Result<(Value, bool), Value> {
        match tv::name_ok(&name, &d, true) {
            Ok(()) => {}
            Err(tv::TOO_MANY) => return Err(err(tv::TOO_MANY)),
            Err(why) => return Err(json!({"ok": false, "error": "bad name", "why": why})),
        }
        Ok(tv::add(d, json!({"name": name, "src": src, "by": by, "at": at})))
    };
    match change(state, &f, |_| false).await {
        Ok((doc, new)) => {
            audit(state, &audit_line(at, "add", caller, false, &name, kind_word(&src).as_deref()));
            answer(state, &doc, json!({"changed": true, "new": new})).await
        }
        Err(e) => e,
    }
}

async fn rm(state: &Arc<State>, cmd: &Value, caller: &Caller) -> Value {
    let Some(name) = cmd["name"].as_str().map(String::from) else { return err("bad name") };
    let at = now_ms();
    let f = |d: Value| -> Result<(Value, bool), Value> { tv::rm(d, &name, at).ok_or_else(|| json!({"ok": false, "error": "no channel", "name": name})) };
    match change(state, &f, |_| false).await {
        Ok((doc, was_on)) => {
            audit(state, &audit_line(at, "rm", caller, false, &name, None));
            answer(state, &doc, json!({"changed": true, "was_on": was_on})).await
        }
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caller(term: Option<&str>, owner: bool) -> Caller {
        Caller { term: term.map(|t| (t.to_string(), "zsh".to_string())), owner }
    }

    #[test]
    fn by_records_the_terminal_and_the_owner() {
        assert_eq!(by_of("1", &caller(None, false), false), json!({"device": "1", "term": null, "owner": false}));
        assert_eq!(by_of("1", &caller(Some("term:pty:a"), false), false), json!({"device": "1", "term": "term:pty:a", "owner": false}));
        assert_eq!(by_of("1", &caller(None, true), true)["owner"], true);
        // The app's connection says the owner's token for all it asks: only --owner makes it the owner's switch.
        assert_eq!(by_of("1", &caller(None, true), false)["owner"], false);
        assert_eq!(by_of("1", &caller(None, false), true)["owner"], false);
    }

    fn share(port: u16, proto: Option<Proto>) -> Share {
        let mut s = Share::new(port);
        s.proto = proto;
        s
    }

    #[test]
    fn a_local_port_not_shared_is_refused() {
        let src = json!({"kind": "web", "as": "page", "local": true, "port": 8080, "proto": "http", "path": "/cam?k=1"});
        assert_eq!(stored_src(&src, "1", None), Err(json!({"ok": false, "error": "not shared", "port": 8080})));
        let shared = stored_src(&src, "1", Some(&share(8080, Some(Proto::Http)))).unwrap();
        assert_eq!(shared, json!({"kind": "web", "as": "page", "device": "1", "port": 8080, "proto": "http", "path": "/cam?k=1"}));
    }

    #[test]
    fn a_port_shared_as_tcp_is_not_web() {
        let src = json!({"kind": "web", "as": "page", "local": true, "port": 5432, "proto": "http", "path": "/"});
        for p in [Proto::Tcp, Proto::Ssh, Proto::Kvm] {
            let r = stored_src(&src, "1", Some(&share(5432, Some(p)))).unwrap_err();
            assert_eq!((&r["error"], &r["proto"]), (&json!("not web"), &json!(p.as_str())));
        }
        assert!(stored_src(&src, "1", Some(&share(5432, Some(Proto::Https)))).is_ok());
    }

    #[test]
    fn only_https_elsewhere_and_files_with_an_address() {
        assert!(stored_src(&json!({"kind": "web", "as": "page", "url": "http://a.b/"}), "1", None).is_err());
        assert!(stored_src(&json!({"kind": "web", "as": "page", "url": "https://a.b/"}), "1", None).is_ok());
        assert!(stored_src(&json!({"kind": "image", "addr": "rapp://1/t/a.png", "name": "a.png", "size": 3}), "1", None).is_ok());
        assert!(stored_src(&json!({"kind": "image"}), "1", None).is_err());
        assert!(stored_src(&json!({"kind": "window"}), "1", None).is_err());
    }

    #[test]
    fn a_title_is_kept_plain_and_short() {
        assert_eq!(title_of("鱼\u{1b}缸\n"), "鱼缸");
        assert_eq!(title_of(&"字".repeat(30)).chars().count(), 20);
    }

    #[test]
    fn the_audit_line_has_no_address() {
        let l = audit_line(5, "show", &caller(Some("term:pty:a"), false), false, "鱼缸", Some("web:page"));
        assert_eq!((l.via.as_str(), l.who.as_str(), l.decision.as_str()), ("tv", "term", "show"));
        assert_eq!(l.caller.as_ref().unwrap().id, "term:pty:a");
        assert_eq!((l.text.as_deref(), l.kind.as_slice()), (Some("鱼缸"), &["web:page".to_string()][..]));
        let l = audit_line(5, "meeting", &caller(None, true), true, "", None);
        assert_eq!((l.who.as_str(), l.text.as_deref()), ("owner", None));
        assert_eq!(audit_line(5, "rm", &caller(None, false), false, "a", None).who, "person");
    }
}
