//! Terminal sessions (spec §6): `terms`, `open_term` and `rename_term` are asked of the
//! device; each online device has one `watch_terms` stream, every line of it a `terms` event without `req`.
//! Opening one goes the embedded `open` path unchanged.

use crate::hosts::Host;
use crate::link::QUIET;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::line::{check, read_json};
use rapp_net::msg::Op;
use rapp_term::config::OFF;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// How long a device that said terminal sessions are off is left alone before it is asked again.
const OFF_RECHECK: Duration = Duration::from_secs(10 * 60);
/// The wait after a first failed watch; it doubles with each failure in a row, up to `RETRY_MAX`.
const RETRY_FIRST: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(10 * 60);

/// host id → its watch.
#[derive(Default)]
pub(crate) struct Watches(Mutex<HashMap<String, Watch>>);

/// A host offline or removed has no entry (`stop_watch`, `stop_gone`). `Off` and `Failed` hold back the next watch
/// until it is due (`due`), so a device is not sent a request it refuses every round; a GUI `terms` starts one at
/// once (`restart`).
pub(crate) enum Watch {
    /// A watch is open, or being opened.
    Running(JoinHandle<()>),
    /// Terminal sessions are off on the device: asked again after `OFF_RECHECK`.
    Off { since: Instant },
    /// The watch failed: started again from `until`.
    Failed { until: Instant, delay: Duration },
    /// The device predates `watch_terms`.
    Unsupported,
}

/// What follows a watch that ended with `error`.
#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    /// Started again once its wait is over.
    Retry,
    /// Terminal sessions are off on the device.
    Off,
    Unsupported,
}

pub(crate) fn after_end(error: &str) -> Next {
    match error {
        OFF => Next::Off,
        "unknown op" => Next::Unsupported,
        _ => Next::Retry,
    }
}

/// The state a watch leaves when it ends at `now`; `delay` is the last failure's wait, `None` if there was none
/// since a list.
pub(crate) fn ended(next: Next, delay: Option<Duration>, now: Instant) -> Watch {
    match next {
        Next::Off => Watch::Off { since: now },
        Next::Retry => {
            let delay = delay.map_or(RETRY_FIRST, |d| (d * 2).min(RETRY_MAX));
            Watch::Failed { until: now + delay, delay }
        }
        Next::Unsupported => Watch::Unsupported,
    }
}

/// Whether a watch that ended with `next` is opened again at once. One that brought a list (`listed`) and then
/// broke lost its link (the phone slept, the network changed) while the device is most likely still there: waiting
/// `RETRY_FIRST` and the next presence round leaves the GUI without the list, so it cannot tell which tool a
/// terminal runs. At most once per `RETRY_FIRST` (`last`: the last time it was), so a device that cuts every
/// watch after its first list is not asked in a loop.
pub(crate) fn again_now(next: &Next, listed: bool, last: Option<Instant>, now: Instant) -> bool {
    *next == Next::Retry && listed && last.is_none_or(|t| now.duration_since(t) >= RETRY_FIRST)
}

/// Whether a presence round at `now` starts a watch: `Some` with the last failure's wait to carry, or `None`.
pub(crate) fn due(w: Option<&Watch>, now: Instant) -> Option<Option<Duration>> {
    match w {
        None => Some(None),
        Some(Watch::Running(task)) => task.is_finished().then_some(None),
        Some(Watch::Off { since }) => (now.duration_since(*since) >= OFF_RECHECK).then_some(None),
        Some(Watch::Failed { until, delay }) => (now >= *until).then_some(Some(*delay)),
        Some(Watch::Unsupported) => None,
    }
}

/// The terminal commands; `cmd` is one of `terms`, `open_term`, `rename_term`, `end_term`, `reply_term`, `restore_terms`,
/// `forget_terms`, `set_term_apps`, `park_term`, `resume_term`, `ended_terms`, `term_record`, `risk_term`, `adopt_term`,
/// `clean_terms`, `clean_undo`,
/// whose fields (other than `cmd`, `id`, `req`) are the device request's. A `risk_term` and an `adopt_term` are a person's in
/// the app (`via` `app`).
pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    if cmd == "terms" {
        restart(hub, &host);
        return match hub.request(&host, &Op::ListTerms).await {
            Ok((_, r, path)) => Ok(json!({"event":"terms","id":id,"path":path,"terms":r["terms"],"hosts":r["hosts"]})),
            Err(e) if e.to_string() == OFF => Ok(json!({"event":"terms","id":id,"off":true})),
            Err(e) => Err(e),
        };
    }
    // The command names are the requests' own.
    let mut op = v.clone();
    op["op"] = json!(cmd);
    if cmd == "risk_term" || cmd == "adopt_term" {
        op["via"] = json!("app");
    }
    let op: Op = serde_json::from_value(op).with_context(|| format!("bad {cmd}"))?;
    match hub.request(&host, &op).await {
        Ok((_, r, _)) => Ok(event(&op, id, &r)),
        Err(e) => stopped(&op, id, &e).or_else(|| busy(&op, &e)).or_else(|| why_not(&op, &e)).ok_or(e),
    }
}

/// An `adopt_term` refused with words for a person (`msg`: why that terminal may not go to the Host, adopt-term spec §2.2.3):
/// those words as the error, so the GUI says them; and their code (`code`: the device's `msg_code`, else `adopt_<why>` from
/// an older one), for the GUI to say them in its language (i18n spec §2.3).
fn why_not(op: &Op, e: &anyhow::Error) -> Option<Value> {
    let Op::AdoptTerm { .. } = op else { return None };
    let r = e.downcast_ref::<crate::link::Refused>()?;
    let msg = r.reply.get("msg").and_then(Value::as_str).filter(|m| !m.is_empty())?;
    let word = |s: &&str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    let code = match r.reply.get("msg_code").and_then(Value::as_str).filter(word) {
        Some(c) => Some(c.to_string()),
        None => r.reply.get("why").and_then(Value::as_str).filter(word).map(|w| format!("adopt_{w}")),
    };
    let mut v = json!({"event":"error","error":msg});
    if let Some(c) = code {
        v["code"] = json!(c);
    }
    Some(v)
}

/// A park refused as the terminal's program works or asks: the error with that state, so the GUI asks whether to force it.
/// A `busy` with no state (its holder did not answer) is a plain error.
fn busy(op: &Op, e: &anyhow::Error) -> Option<Value> {
    let Op::ParkTerm { .. } = op else { return None };
    let r = e.downcast_ref::<crate::link::Refused>()?;
    let state = r.reply.get("state").filter(|s| s.is_string())?;
    Some(json!({"event":"error","error":r.error,"state":state}))
}

/// A restore that stopped part way: the terminals it opened, with why it stopped, so the GUI can show them.
fn stopped(op: &Op, id: &str, e: &anyhow::Error) -> Option<Value> {
    let Op::RestoreTerms { .. } = op else { return None };
    let r = e.downcast_ref::<crate::link::Refused>()?;
    let ids = r.reply["ids"].as_array().filter(|a| !a.is_empty())?;
    let mut e = json!({"event":"terms_restored","id":id,"terms":ids,"error":r.error});
    with_latest(&mut e, &r.reply);
    Some(e)
}

/// Adds the reply's `latest` (the terminals resumed from the directory's latest conversation) to the event, when it has one.
fn with_latest(e: &mut Value, reply: &Value) {
    if let Some(l) = reply.get("latest").filter(|l| l.is_array()) {
        e["latest"] = l.clone();
    }
}

/// `e` with the reply's `next` (where the next page begins), when it has one.
fn with_next(mut e: Value, reply: &Value) -> Value {
    if let Some(n) = reply.get("next").filter(|n| !n.is_null()) {
        e["next"] = n.clone();
    }
    e
}

/// The event that tells the GUI how its terminal command `op` went on device `id`, `r` being the reply.
fn event(op: &Op, id: &str, r: &Value) -> Value {
    match op {
        Op::RenameTerm { term, .. } => json!({"event":"term_renamed","id":id,"term":term}),
        Op::EndTerm { term } => json!({"event":"term_ended","id":id,"term":term}),
        // As it is now there: the answer says.
        Op::RiskTerm { term, off, .. } => {
            let term = r["term"].as_str().unwrap_or(term);
            json!({"event":"term_risk","id":id,"term":term,"risk":r["risk"].as_bool().unwrap_or(!off)})
        }
        Op::AdoptTerm { term, off, .. } => {
            let term = r["term"].as_str().unwrap_or(term);
            json!({"event":"term_adopt","id":id,"term":term,"adopted":r["adopted"].as_bool().unwrap_or(!off)})
        }
        Op::ReplyTerm { term, .. } => json!({"event":"term_replied","id":id,"term":term}),
        Op::RestoreTerms { .. } => {
            let mut e = json!({"event":"terms_restored","id":id,"terms":r["ids"]});
            with_latest(&mut e, r);
            e
        }
        Op::ForgetTerms { .. } => json!({"event":"terms_forgotten","id":id}),
        // What was found, or what was done: the reply says (term-clean spec §7.2).
        Op::CleanTerms { dry, .. } => json!({"event":"terms_clean","id":id,"dry":dry,"terms":r["terms"],"saved":r["saved"],
            "closed":r["closed"],"forgot":r["forgot"],"skipped":r["skipped"]}),
        Op::CleanUndo { .. } => json!({"event":"terms_unclean","id":id,"reopened":r["reopened"],"restored":r["restored"],"failed":r["failed"]}),
        Op::SetTermApps { .. } => json!({"event":"term_apps_set","id":id}),
        Op::ParkTerm { term, .. } => json!({"event":"term_parked","id":id,"term":term}),
        Op::ResumeTerm { .. } => json!({"event":"term_resumed","id":id,"term":r["term"],"convo":r["convo"]}),
        Op::EndedTerms { .. } => with_next(json!({"event":"ended_terms","id":id,"rows":r["rows"]}), r),
        Op::TermRecord { .. } => with_next(
            json!({"event":"term_record","id":id,"term":r["term"],"live":r["live"],"row":r["row"],"lines":r["lines"]}),
            r,
        ),
        _ => {
            let mut e = json!({"event":"term_created","id":id,"term":r["id"]});
            // It is in Terminal, as macOS there refuses rApp control of the app asked for.
            if r["instead_of"].is_string() {
                e["instead_of"] = r["instead_of"].clone();
            }
            // How long each step took there (SF-261213-33), for measuring.
            if r["took"].is_object() {
                e["took"] = r["took"].clone();
            }
            e
        }
    }
}

impl Watches {
    /// Starts `id`'s watch with `spawn` (given the last failure's wait) if one is due (`due`).
    pub(crate) fn ensure(&self, id: &str, spawn: impl FnOnce(Option<Duration>) -> JoinHandle<()>) {
        let mut watches = self.0.lock().unwrap();
        if let Some(delay) = due(watches.get(id), Instant::now()) {
            watches.insert(id.to_string(), Watch::Running(spawn(delay)));
        }
    }

    /// Forgets `id`'s watch, whatever its state: the next round that finds the host online asks again at once.
    pub(crate) fn stop(&self, id: &str) {
        if let Some(Watch::Running(task)) = self.0.lock().unwrap().remove(id) {
            task.abort();
        }
    }

    /// Stops the watches of hosts no longer in `hosts`.
    pub(crate) fn retain(&self, hosts: &[Host]) {
        self.0.lock().unwrap().retain(|id, w| {
            let kept = hosts.iter().any(|h| h.id == *id);
            if let (false, Watch::Running(task)) = (kept, w) {
                task.abort();
            }
            kept
        });
    }

    /// Records how `id`'s watch ended (`after_end`, `ended`); `delay` is the last failure's wait, `None` once the
    /// watch brought something.
    pub(crate) fn ended(&self, id: &str, next: Next, delay: Option<Duration>) {
        if let Some(w) = self.0.lock().unwrap().get_mut(id) {
            *w = ended(next, delay, Instant::now());
        }
    }
}

/// Starts `host`'s watch if one is due (`due`).
pub(crate) fn ensure_watch(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    hub.terms.ensure(&host.id, |delay| tokio::spawn(watch(hub.clone(), host.clone(), delay)));
}

/// The GUI asked for `host`'s list: a watch left `Off` or `Failed` starts again now, not when due.
fn restart(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    let mut watches = hub.terms.0.lock().unwrap();
    let delay = match watches.get(&host.id) {
        Some(Watch::Off { .. }) => None,
        Some(Watch::Failed { delay, .. }) => Some(*delay),
        _ => return,
    };
    let task = tokio::spawn(watch(hub.clone(), host.clone(), delay));
    watches.insert(host.id.clone(), Watch::Running(task));
}

/// Forgets `id`'s watch, whatever its state: the next round that finds the host online asks again at once.
pub(crate) fn stop_watch(hub: &Hub, id: &str) {
    hub.terms.stop(id);
}

/// Stops the watches of hosts no longer in `hosts`.
pub(crate) fn stop_gone(hub: &Hub, hosts: &[Host]) {
    hub.terms.retain(hosts);
}

/// One watch: each list it brings is a `terms` event; how it ended decides what follows (`again_now`, `after_end`,
/// `ended`). `delay` is the last failure's wait. Quiet as the presence probe that starts it: no `route` or
/// `reconnecting` lines in hub.log.
async fn watch(hub: Arc<Hub>, host: Host, delay: Option<Duration>) {
    let id = host.id.as_str();
    let mut again: Option<Instant> = None;
    let (listed, error, next) = loop {
        let (mut listed, mut path) = (false, "");
        let Err(e) = QUIET.scope(true, follow(&hub, &host, &mut listed, &mut path)).await;
        if hub.hosts.get(id).is_none() {
            return; // removed meanwhile: nothing more about it
        }
        if !path.is_empty() {
            // The stream was up: A may have cut it for a password change.
            hub.stream_ended(id, path, &e);
        }
        let error = format!("{e:#}");
        let next = after_end(&error);
        let now = Instant::now();
        // Opened again at once, the GUI keeps the list it has: no error event in between.
        if again_now(&next, listed, again, now) {
            again = Some(now);
            continue;
        }
        break (listed || again.is_some(), error, next);
    };
    let event = match next {
        Next::Off => Some(json!({"event":"terms","id":id,"off":true})),
        Next::Retry => Some(json!({"event":"terms","id":id,"error":error})),
        Next::Unsupported => None,
    };
    hub.terms.ended(id, next, delay.filter(|_| !listed));
    if let Some(event) = event {
        hub.emit(event, &None).await;
    }
}

/// Emits every list on the watch until it ends, setting `listed` at the first; only ever returns how it ended.
async fn follow(hub: &Hub, host: &Host, listed: &mut bool, path: &mut &'static str) -> Result<std::convert::Infallible> {
    let (mut s, mut r, went) = hub.request(host, &Op::WatchTerms).await?;
    *path = went;
    loop {
        *listed = true;
        hub.alerts.feed(&host.id, &r, std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
        hub.emit(json!({"event":"terms","id":host.id,"terms":r["terms"],"hosts":r["hosts"]}), &None).await;
        r = check(read_json(&mut s).await?)?;
    }
}

#[cfg(test)]
mod tests {
    use super::{after_end, again_now, busy, due, ended, event, stopped, why_not, Next, Watch, OFF_RECHECK, RETRY_FIRST};
    use rapp_net::msg::Op;
    use serde_json::{json, Value};
    use std::time::{Duration, Instant};

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn open_term_is_answered_with_term_created() {
        let op = Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None };
        let e = event(&op, "d1", &json!({"id": "term:pty:c"}));
        assert_eq!(e, json!({"event":"term_created","id":"d1","term":"term:pty:c"}));
        let e = event(&op, "d1", &json!({"id": "term:pty:c", "instead_of": "Ghostty"}));
        assert_eq!(e, json!({"event":"term_created","id":"d1","term":"term:pty:c","instead_of":"Ghostty"}));
        // How long each step took there goes on (SF-261213-33).
        let took = json!({"look": 1, "launch": 2, "run": 3, "all": 6});
        let e = event(&op, "d1", &json!({"id": "term:pty:c", "took": took}));
        assert_eq!(e, json!({"event":"term_created","id":"d1","term":"term:pty:c","took":took}));
    }

    #[test]
    fn rename_term_is_answered_with_term_renamed() {
        let op = Op::RenameTerm { term: "term:pty:k".into(), name: "n".into() };
        let e = event(&op, "d1", &json!({"ok": true}));
        assert_eq!(e, json!({"event":"term_renamed","id":"d1","term":"term:pty:k"}));
    }

    #[test]
    fn clean_terms_are_answered_with_their_events() {
        let r = json!({"ok": true, "terms": [{"key": "k"}], "saved": []});
        let e = event(&Op::CleanTerms { dry: true, terms: vec![], keys: vec![] }, "1", &r);
        assert_eq!((e["event"].clone(), e["dry"].clone(), e["terms"].clone(), e["saved"].clone()), (json!("terms_clean"), json!(true), json!([{"key": "k"}]), json!([])));
        let r = json!({"ok": true, "closed": [{"key": "k"}], "forgot": [], "skipped": []});
        let e = event(&Op::CleanTerms { dry: false, terms: vec!["term:pty:k".into()], keys: vec![] }, "1", &r);
        assert_eq!((e["closed"].clone(), e["dry"].clone()), (json!([{"key": "k"}]), json!(false)));
        let r = json!({"ok": true, "reopened": [{"key": "k", "id": "term:pty:k"}], "restored": [], "failed": []});
        let e = event(&Op::CleanUndo { keys: vec!["k".into()], app: None }, "1", &r);
        assert_eq!((e["event"].clone(), e["reopened"][0]["id"].clone()), (json!("terms_unclean"), json!("term:pty:k")));
    }

    #[test]
    fn end_term_is_answered_with_term_ended() {
        let op = Op::EndTerm { term: "term:pty:k".into() };
        let e = event(&op, "d1", &json!({"ok": true}));
        assert_eq!(e, json!({"event":"term_ended","id":"d1","term":"term:pty:k"}));
    }

    #[test]
    fn risk_term_is_answered_with_term_risk() {
        let op = Op::RiskTerm { term: "bot".into(), off: false, via: Some("app".into()) };
        let e = event(&op, "d1", &json!({"ok": true, "term": "term:pty:k", "risk": true}));
        assert_eq!(e, json!({"event":"term_risk","id":"d1","term":"term:pty:k","risk":true}));
        let off = Op::RiskTerm { term: "term:pty:k".into(), off: true, via: Some("app".into()) };
        assert_eq!(event(&off, "d1", &json!({"ok": true, "term": "term:pty:k", "risk": false}))["risk"], false);
    }

    #[test]
    fn adopt_term_is_answered_with_term_adopt() {
        let op = Op::AdoptTerm { term: "term:pty:k".into(), off: false, via: Some("app".into()) };
        let e = event(&op, "d1", &json!({"ok": true, "term": "term:pty:k", "adopted": true, "changed": true}));
        assert_eq!(e, json!({"event":"term_adopt","id":"d1","term":"term:pty:k","adopted":true}));
        let off = Op::AdoptTerm { term: "term:pty:k".into(), off: true, via: Some("app".into()) };
        assert_eq!(event(&off, "d1", &json!({"ok": true, "term": "term:pty:k", "adopted": false}))["adopted"], false);
        // An answer without `adopted` is taken as asked.
        assert_eq!(event(&off, "d1", &json!({"ok": true}))["adopted"], false);
    }

    #[test]
    fn reply_term_is_answered_with_term_replied() {
        let op = Op::ReplyTerm { term: "term:pty:k".into(), seq: Some(1), text: None, enter: false, keys: vec!["Enter".into()] };
        let e = event(&op, "d1", &json!({"ok": true}));
        assert_eq!(e, json!({"event":"term_replied","id":"d1","term":"term:pty:k"}));
    }

    #[test]
    fn restore_and_forget_terms_are_answered_with_their_events() {
        let op = Op::RestoreTerms { keys: vec![], app: None };
        let e = event(&op, "d1", &json!({"ok": true, "ids": ["term:pty:a", "term:pty:b"]}));
        assert_eq!(e, json!({"event":"terms_restored","id":"d1","terms":["term:pty:a","term:pty:b"]}));
        let e = event(&op, "d1", &json!({"ok": true, "ids": ["term:pty:a", "term:pty:b"], "latest": ["term:pty:b"]}));
        assert_eq!(e, json!({"event":"terms_restored","id":"d1","terms":["term:pty:a","term:pty:b"],"latest":["term:pty:b"]}));
        let op = Op::ForgetTerms { keys: vec!["k".into()] };
        assert_eq!(event(&op, "d1", &json!({"ok": true, "forgot": 1})), json!({"event":"terms_forgotten","id":"d1"}));
    }

    #[test]
    fn inventory_commands_have_their_events() {
        let op = Op::ParkTerm { term: "term:pty:k".into(), force: false };
        assert_eq!(event(&op, "d1", &json!({"ok": true})), json!({"event":"term_parked","id":"d1","term":"term:pty:k"}));
        let op = Op::ResumeTerm { term: "k".into(), app: None };
        let r = json!({"ok": true, "term": "term:pty:k", "convo": "latest"});
        assert_eq!(event(&op, "d1", &r), json!({"event":"term_resumed","id":"d1","term":"term:pty:k","convo":"latest"}));
        let op = Op::EndedTerms { parked: false, from: 0 };
        let rows = json!([{"key": "k", "name": "n", "how": "parked", "at": 1}]);
        let e = event(&op, "d1", &json!({"ok": true, "rows": rows}));
        assert_eq!(e, json!({"event":"ended_terms","id":"d1","rows":rows}));
        assert!(e.get("next").is_none(), "{e}");
        let e = event(&op, "d1", &json!({"ok": true, "rows": rows, "next": 1}));
        assert_eq!(e, json!({"event":"ended_terms","id":"d1","rows":rows,"next":1}));
        let op = Op::TermRecord { term: "k".into(), from: 0, tail: None };
        let (row, lines) = (json!({"key": "k", "name": "n"}), json!([{"t": "open", "at": 1}]));
        let r = json!({"ok": true, "term": "term:pty:k", "live": false, "row": row, "lines": lines});
        let want = json!({"event":"term_record","id":"d1","term":"term:pty:k","live":false,"row":row,"lines":lines});
        assert_eq!(event(&op, "d1", &r), want);
        let mut r = r;
        r["next"] = json!(9);
        let mut want = want;
        want["next"] = json!(9);
        assert_eq!(event(&op, "d1", &r), want);
    }

    #[test]
    fn a_restore_stopped_part_way_still_names_what_opened() {
        let op = Op::RestoreTerms { keys: vec![], app: None };
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let e = refused(json!({"ok": false, "error": "no shell", "ids": ["term:pty:a"]}));
        assert_eq!(e.to_string(), "no shell");
        assert_eq!(
            stopped(&op, "d1", &e),
            Some(json!({"event":"terms_restored","id":"d1","terms":["term:pty:a"],"error":"no shell"}))
        );
        let e = refused(json!({"ok": false, "error": "no shell", "ids": ["term:pty:a"], "latest": ["term:pty:a"]}));
        assert_eq!(
            stopped(&op, "d1", &e),
            Some(json!({"event":"terms_restored","id":"d1","terms":["term:pty:a"],"error":"no shell","latest":["term:pty:a"]}))
        );
        // Nothing opened, another command, or no reply at all: the error as it was.
        assert_eq!(stopped(&op, "d1", &refused(json!({"ok": false, "error": "no shell", "ids": []}))), None);
        assert_eq!(stopped(&op, "d1", &refused(json!({"ok": false, "error": "no shell"}))), None);
        let forget = Op::ForgetTerms { keys: vec![] };
        assert_eq!(stopped(&forget, "d1", &e), None);
        assert_eq!(stopped(&op, "d1", &anyhow::anyhow!("timed out")), None);
    }

    /// A park refused as its program works or asks keeps that state for the GUI; a busy with none, another refusal, another
    /// command or no reply at all is the error as it was.
    #[test]
    fn a_busy_park_says_its_state() {
        let park = Op::ParkTerm { term: "term:pty:k".into(), force: false };
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let e = refused(json!({"ok": false, "error": "busy", "state": "blocked"}));
        assert_eq!(busy(&park, &e), Some(json!({"event":"error","error":"busy","state":"blocked"})));
        assert_eq!(busy(&park, &refused(json!({"ok": false, "error": "busy"}))), None);
        assert_eq!(busy(&park, &refused(json!({"ok": false, "error": "gone"}))), None);
        assert_eq!(busy(&Op::EndTerm { term: "term:pty:k".into() }, &e), None);
        assert_eq!(busy(&park, &anyhow::anyhow!("timed out")), None);
    }

    /// An adopt refused with words for a person says those words; one without (`no host`, `adopt full`), another command or
    /// no reply at all is the error as it was.
    #[test]
    fn a_refused_adopt_says_why() {
        let op = Op::AdoptTerm { term: "term:pty:k".into(), off: false, via: Some("app".into()) };
        let refused = |r: Value| crate::link::accepted(r).unwrap_err();
        let e = refused(json!({"ok": false, "error": "cannot adopt", "why": "risk", "msg": "外部风险卡片不能交给 Host", "msg_code": "adopt_risk"}));
        assert_eq!(why_not(&op, &e), Some(json!({"event":"error","error":"外部风险卡片不能交给 Host","code":"adopt_risk"})));
        // An older device sends no msg_code: its why is the code.
        let old = refused(json!({"ok": false, "error": "cannot adopt", "why": "far", "msg": "是别的电脑开的"}));
        assert_eq!(why_not(&op, &old), Some(json!({"event":"error","error":"是别的电脑开的","code":"adopt_far"})));
        let odd = refused(json!({"ok": false, "error": "cannot adopt", "why": "Not A Word", "msg": "x"}));
        assert_eq!(why_not(&op, &odd), Some(json!({"event":"error","error":"x"})));
        assert_eq!(why_not(&op, &refused(json!({"ok": false, "error": "no host"}))), None);
        assert_eq!(why_not(&Op::EndTerm { term: "term:pty:k".into() }, &e), None);
        assert_eq!(why_not(&op, &anyhow::anyhow!("timed out")), None);
    }

    #[test]
    fn what_a_watch_does_after_it_ends() {
        assert_eq!(after_end("terminal sessions are off"), Next::Off);
        assert_eq!(after_end("unknown op"), Next::Unsupported);
        assert_eq!(after_end("timed out"), Next::Retry);

        let t0 = Instant::now();
        assert!(matches!(ended(Next::Off, Some(60 * S), t0), Watch::Off { since } if since == t0));
        assert!(matches!(ended(Next::Unsupported, None, t0), Watch::Unsupported));
        // Each failure in a row waits twice the one before, from 30 s up to 10 min; a list resets it (`None`).
        let mut delay = None;
        let mut waits = Vec::new();
        for _ in 0..7 {
            let Watch::Failed { until, delay: d } = ended(Next::Retry, delay, t0) else { panic!("not Failed") };
            assert_eq!(until, t0 + d);
            waits.push(d.as_secs());
            delay = Some(d);
        }
        assert_eq!(waits, [30, 60, 120, 240, 480, 600, 600]);
    }

    #[test]
    fn a_watch_that_broke_after_a_list_is_opened_again_at_once_but_not_in_a_loop() {
        let t0 = Instant::now();
        assert!(again_now(&Next::Retry, true, None, t0));
        // It never got going, or the device said why: the usual waits.
        assert!(!again_now(&Next::Retry, false, None, t0));
        assert!(!again_now(&Next::Off, true, None, t0));
        assert!(!again_now(&Next::Unsupported, true, None, t0));
        // Once per RETRY_FIRST.
        assert!(!again_now(&Next::Retry, true, Some(t0), t0 + RETRY_FIRST - S));
        assert!(again_now(&Next::Retry, true, Some(t0), t0 + RETRY_FIRST));
    }

    #[test]
    fn when_a_presence_round_starts_a_watch() {
        let t0 = Instant::now();
        assert_eq!(due(None, t0), Some(None));
        assert_eq!(due(Some(&Watch::Unsupported), t0 + OFF_RECHECK * 10), None);

        let off = Watch::Off { since: t0 };
        assert_eq!(due(Some(&off), t0 + 30 * S), None);
        assert_eq!(due(Some(&off), t0 + OFF_RECHECK - S), None);
        assert_eq!(due(Some(&off), t0 + OFF_RECHECK), Some(None));

        let failed = Watch::Failed { until: t0 + 60 * S, delay: 60 * S };
        assert_eq!(due(Some(&failed), t0 + 30 * S), None);
        assert_eq!(due(Some(&failed), t0 + 60 * S), Some(Some(60 * S)));
    }

    #[tokio::test]
    async fn a_running_watch_is_due_again_only_once_it_ended() {
        let t0 = Instant::now();
        let running = Watch::Running(tokio::spawn(std::future::pending()));
        assert_eq!(due(Some(&running), t0), None);

        let done = tokio::spawn(async {});
        let deadline = Instant::now() + 5 * S;
        while !done.is_finished() {
            assert!(Instant::now() < deadline, "the task did not finish");
            tokio::task::yield_now().await;
        }
        assert_eq!(due(Some(&Watch::Running(done)), t0), Some(None));
    }
}
