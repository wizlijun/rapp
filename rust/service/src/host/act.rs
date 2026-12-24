//! `host_act` (Host apply-now spec 2026-12-11): the app has the Host component act now and hears back once that took
//! effect, or why not after a bounded wait. `apply` after a write (a look now, a round now for the patrol's part, a line to
//! the Host for what it reads itself), `onboard` (立即上岗: its terminal opened now) and `restart` (重新上岗: its terminal
//! ended and opened again, taking up its conversation). The component does the work (`component.rs`); this takes the
//! request to it and waits. `rapp host send` (`send.rs`) gives it its line the same way.

use crate::components::{off_reply, Coded, Why};
use crate::state::State;
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

const ID: &str = "host";

/// How long `apply` and `onboard` wait for what they asked, as 唤醒 does.
pub(crate) const ACT_WAIT: Duration = Duration::from_secs(30);
/// How long `restart` waits: the terminal ended, a new one opened, and a second start when the conversation cannot be
/// taken up. Less than the 60 s another device gives the answer (`rapp_conn`'s `HOST_ACT_WAIT`).
pub(crate) const RESTART_WAIT: Duration = Duration::from_secs(50);
/// Beyond `until`: the component answers by then itself, this is only if it hangs.
const MARGIN: Duration = Duration::from_secs(2);

/// Why it did not take effect, when nothing better is known.
pub(crate) const NO_ANSWER: &str = "Host 组件没有回应";
/// [`NO_ANSWER`]'s code.
const NO_ANSWER_CODE: &str = "hact_no_answer";
/// The run that took a `restart` ended before it was done (new settings, say): it is not done twice.
const RUN_ENDED: &str = "Host 组件刚重新启动，重新上岗没做完，再试一次";
/// [`RUN_ENDED`]'s code.
const RUN_ENDED_CODE: &str = "hact_run_ended";
const UNKNOWN_ACT: &str = "不认识的操作";
/// [`UNKNOWN_ACT`]'s code.
const UNKNOWN_ACT_CODE: &str = "hact_unknown_act";
/// 重新上岗 that could not take up the conversation (spec §4).
pub(crate) const NEW_CONVO: &str = "没能接上原来的对话，开了新的";
/// [`NEW_CONVO`]'s code.
const NEW_CONVO_CODE: &str = "hact_new_convo";

/// What the app asked.
#[derive(Clone, Debug)]
pub(crate) enum Do {
    /// After a write: `parts`, what was changed (`PARTS`, and `patrol`, `cron`).
    Apply(Vec<String>),
    Onboard,
    Restart,
    /// `rapp host send` (`send.rs`): `line` to the Host now, if it can take it (`plan::can_send`); not once `left`
    /// (whoever asked went away). `behind`: lines wait in the queue; only whether it may go behind them. `external`: from a
    /// card marked 外部风险, so that the Host's terminal is in an external round once it is sent (external-risk card spec §6).
    /// `queue`: it waits for the turn the Host is at (round-table plan Task 7).
    Send { line: String, left: Arc<AtomicBool>, behind: bool, external: bool, queue: bool },
}

/// One request to the component's run: answered on `reply` once it took effect, or not by `until`.
pub(crate) struct Order {
    pub what: Do,
    pub until: Instant,
    pub reply: oneshot::Sender<Value>,
}

/// The way in to the run of the Host component that takes orders (`State::host_ctl`).
#[derive(Default)]
pub struct Ctl {
    tx: Mutex<Option<(u64, mpsc::Sender<Order>)>>,
    gen: AtomicU64,
}

impl Ctl {
    /// A run takes the orders from now on: its number, to give them up with, and where they come.
    pub(crate) fn open(&self) -> (u64, mpsc::Receiver<Order>) {
        let (tx, rx) = mpsc::channel(4);
        let gen = self.gen.fetch_add(1, Ordering::SeqCst) + 1;
        *self.tx.lock().unwrap_or_else(|e| e.into_inner()) = Some((gen, tx));
        (gen, rx)
    }

    /// Run `gen` takes no more; a later run's way in stays.
    pub(crate) fn close(&self, gen: u64) {
        let mut tx = self.tx.lock().unwrap_or_else(|e| e.into_inner());
        if tx.as_ref().is_some_and(|(g, _)| *g == gen) {
            *tx = None;
        }
    }

    pub(crate) fn sender(&self) -> Option<mpsc::Sender<Order>> {
        self.tx.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, tx)| tx.clone())
    }
}

/// The parts of a write the Host reads itself, as the app names them: what it is told, and where to read it again. `None`:
/// used from its next start on.
const PARTS: [(&str, &str, Option<Read>); 8] = [
    ("name", "名字", Some(Read::Config)),
    ("call", "它叫你", Some(Read::Config)),
    ("since", "入职日", Some(Read::Config)),
    ("versions", "版本", Some(Read::Config)),
    ("soul", "灵魂", Some(Read::Soul)),
    ("skills", "技能", Some(Read::Skills)),
    ("start", "启动命令", None),
    ("harness", "AI 工具", None),
];

#[derive(Clone, Copy, PartialEq)]
enum Read {
    Config,
    Soul,
    Skills,
}

/// The line the Host is told about `parts` with (none when it reads none of them), and whether some of them wait for
/// 重新上岗. `soul`: the soul file's name; `skills`: where the Host's program reads its skills.
pub(crate) fn line(parts: &[String], soul: &str, skills: &str) -> (Option<String>, bool) {
    let given: Vec<_> = PARTS.iter().filter(|(p, ..)| parts.iter().any(|g| g == p)).collect();
    let mut files: Vec<&str> = Vec::new();
    for (_, _, read) in &given {
        let file = match read {
            Some(Read::Config) => rapp_patrol::config::FILE,
            Some(Read::Soul) => soul,
            Some(Read::Skills) => skills,
            None => continue,
        };
        if !files.contains(&file) {
            files.push(file);
        }
    }
    let later: Vec<&str> = given.iter().filter(|(.., r)| r.is_none()).map(|(_, l, _)| *l).collect();
    if given.is_empty() {
        return (None, false);
    }
    let labels: Vec<&str> = given.iter().map(|(_, l, _)| *l).collect();
    let mut s = format!("你的设置改了：{}。", labels.join("、"));
    if !files.is_empty() {
        s += &format!("去重读 {}。", files.join("、"));
    }
    match later.len() {
        0 => {}
        n if n == given.len() => s += "重新上岗后才用上。",
        _ => s += &format!("{}要重新上岗后才用上。", later.join("、")),
    }
    (Some(s), !later.is_empty())
}

/// `{"ok":false,"act","error"}`: `act` did not take effect, and why.
pub(crate) fn failed(act: &str, why: &str) -> Value {
    json!({"ok": false, "act": act, "error": why})
}

/// [`failed`] with the words' code (i18n spec §2.3): `code` and `args` beside `error`.
pub(crate) fn failed_coded(act: &str, code: &str, why: &str) -> Value {
    failed_why(act, &Why::coded(code, json!({}), why))
}

/// [`failed`] for `why` ([`say_why`]), with its codes when the app can say all of it: `error_codes` (the reason's
/// parts) and `fix_codes` (its way out, said in brackets after it); `code` and `args` too when it is one coded word
/// with no way out.
pub(crate) fn failed_why(act: &str, why: &Why) -> Value {
    let mut v = failed(act, &say_why(why));
    let fix_ok = why.fix.is_none() || !why.fix_codes.is_empty();
    if why.say_codes.is_empty() || !fix_ok {
        return v;
    }
    v["error_codes"] = Coded::list(&why.say_codes);
    if why.fix.is_some() {
        v["fix_codes"] = Coded::list(&why.fix_codes);
    } else if let [one] = &why.say_codes[..] {
        (v["code"], v["args"]) = (json!(one.code), one.args.clone());
    }
    v
}

/// [`failed_why`] for `why`, or [`failed_coded`] for `code` and `or` when there is none.
pub(crate) fn failed_or(act: &str, why: &Option<Why>, code: &str, or: &str) -> Value {
    match why {
        Some(w) => failed_why(act, w),
        None => failed_coded(act, code, or),
    }
}

/// The component as it is listed.
fn item(state: &State) -> Value {
    let list = state.components.list_json();
    list.as_array().into_iter().flatten().find(|c| c["id"] == ID).cloned().unwrap_or(Value::Null)
}

/// Why the component is not at work, as it says it (its reason, with the reason's codes); `NO_ANSWER` when it says
/// nothing.
fn its_why(state: &State) -> Why {
    let it = item(state);
    match it["reason"].as_str().filter(|r| !r.is_empty()) {
        Some(r) => Why { say: r.into(), say_codes: codes_of(&it["reason_codes"]), ..Why::default() },
        None => Why::coded(NO_ANSWER_CODE, json!({}), NO_ANSWER),
    }
}

/// A list of `{"code","args"}` as sent ([`Coded::list`]); empty when one of them is not.
fn codes_of(v: &Value) -> Vec<Coded> {
    let all: Option<Vec<Coded>> = v.as_array().into_iter().flatten().map(|c| Some(Coded::new(c["code"].as_str()?, c["args"].clone()))).collect();
    all.unwrap_or_default()
}

/// The answer to `host_act` for whoever `by` says (log fields): the component's, with `act`.
pub async fn answer(state: &State, op: Op, by: Value) -> Value {
    let Op::HostAct { act, parts } = op else { return rapp_net::line::err("unknown op") };
    let out = act_now(state, &act, parts.unwrap_or_default()).await;
    let mut fields = by;
    (fields["act"], fields["ok"]) = (json!(act), json!(out["ok"] == true));
    if out["ok"] != true {
        fields["error"] = out["error"].clone();
    }
    state.log.event(if out["ok"] == true { Lvl::Info } else { Lvl::Warn }, "host_act", fields);
    out
}

async fn act_now(state: &State, act: &str, parts: Vec<String>) -> Value {
    let what = match act {
        "apply" => Do::Apply(parts),
        "onboard" => Do::Onboard,
        "restart" => Do::Restart,
        _ => return failed_coded(act, UNKNOWN_ACT_CODE, UNKNOWN_ACT),
    };
    let until = Instant::now() + if matches!(what, Do::Restart) { RESTART_WAIT } else { ACT_WAIT };
    loop {
        if !state.components.is_on(ID) {
            return off_reply(ID);
        }
        // Its saved settings are bad: no run takes orders until they are put right.
        if item(state)["reason_codes"] == Coded::list(&[Coded::new(super::component::BAD_CONFIG_CODE, json!({}))]) {
            return failed_coded(act, super::component::BAD_CONFIG_CODE, super::component::BAD_CONFIG);
        }
        if let Some(tx) = state.host_ctl.sender() {
            let (reply, answer) = oneshot::channel();
            let order = Order { what: what.clone(), until, reply };
            if let Ok(Ok(())) = tokio::time::timeout_at(until, tx.send(order)).await {
                match tokio::time::timeout_at(until + MARGIN, answer).await {
                    Ok(Ok(mut v)) => {
                        v["act"] = json!(act);
                        return v;
                    }
                    // Its run ended (switched off, new settings): the next one is asked, but never twice to restart.
                    Ok(Err(_)) if matches!(what, Do::Restart) => return failed_coded(act, RUN_ENDED_CODE, RUN_ENDED),
                    Ok(Err(_)) => {}
                    Err(_) => return failed_why(act, &its_why(state)),
                }
            }
        }
        if Instant::now() >= until {
            return failed_why(act, &its_why(state));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The reply of a `restart` whose Host is back in `term`.
pub(crate) fn back(term: &str, resumed: bool) -> Value {
    let mut v = json!({"ok": true, "term": term, "resumed": resumed});
    if !resumed {
        (v["note"], v["note_code"], v["note_args"]) = (json!(NEW_CONVO), json!(NEW_CONVO_CODE), json!({}));
    }
    v
}

/// What of `why` is said: the reason, with its fix when there is one.
pub(crate) fn say_why(why: &Why) -> String {
    match &why.fix {
        Some(f) => format!("{}（{}）", why.say, f),
        None => why.say.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(p: &[&str]) -> Vec<String> {
        p.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_line_says_what_changed_and_what_to_read() {
        let l = |p: &[&str]| line(&parts(p), "SOUL.md", ".claude/skills");
        assert_eq!(l(&["call"]), (Some("你的设置改了：它叫你。去重读 rapp-host.json。".into()), false));
        assert_eq!(
            l(&["soul", "name", "call", "skills"]),
            (Some("你的设置改了：名字、它叫你、灵魂、技能。去重读 rapp-host.json、SOUL.md、.claude/skills。".into()), false)
        );
        assert_eq!(l(&["harness", "start"]), (Some("你的设置改了：启动命令、AI 工具。重新上岗后才用上。".into()), true));
        assert_eq!(
            l(&["versions", "start"]),
            (Some("你的设置改了：版本、启动命令。去重读 rapp-host.json。启动命令要重新上岗后才用上。".into()), true)
        );
        // The patrol's, the jobs' and the avatar are nothing the Host reads again.
        assert_eq!(l(&["patrol", "cron", "avatar", "zq"]), (None, false));
        assert_eq!(l(&[]), (None, false));
    }

    #[test]
    fn a_later_run_keeps_its_way_in() {
        let c = Ctl::default();
        assert!(c.sender().is_none());
        let (a, _ra) = c.open();
        let (b, _rb) = c.open();
        assert_ne!(a, b);
        c.close(a);
        assert!(c.sender().is_some(), "b's");
        c.close(b);
        assert!(c.sender().is_none());
    }

    #[test]
    fn the_answers() {
        assert_eq!(failed("apply", "x"), json!({"ok": false, "act": "apply", "error": "x"}));
        assert_eq!(back("term:pty:1", true), json!({"ok": true, "term": "term:pty:1", "resumed": true}));
        assert_eq!(back("t", false)["note"], NEW_CONVO);
        assert_eq!((&back("t", false)["note_code"], &back("t", false)["note_args"]), (&json!("hact_new_convo"), &json!({})));
        assert_eq!(say_why(&Why::from("w")), "w");
        assert_eq!(say_why(&Why::with_fix("w", "f")), "w（f）");
    }

    /// A failure says its words' codes beside them (i18n spec §2.3); words the app cannot say all of go without.
    #[test]
    fn the_answers_have_codes() {
        assert_eq!(
            failed_coded("restart", RUN_ENDED_CODE, RUN_ENDED),
            json!({"ok": false, "act": "restart", "error": RUN_ENDED, "code": "hact_run_ended", "args": {}, "error_codes": [{"code": "hact_run_ended", "args": {}}]})
        );
        let w = Why::coded("comp_x", json!({"n": 1}), "w").fixed("comp_fix_x", json!({}), "f");
        assert_eq!(
            failed_why("apply", &w),
            json!({"ok": false, "act": "apply", "error": "w（f）", "error_codes": [{"code": "comp_x", "args": {"n": 1}}], "fix_codes": [{"code": "comp_fix_x", "args": {}}]})
        );
        let half = Why { fix: Some("f".into()), fix_codes: vec![], ..Why::coded("comp_x", json!({}), "w") };
        assert_eq!(failed_why("apply", &half), failed("apply", "w（f）"), "the way out has no code");
        assert_eq!(failed_why("apply", &Why::from("w")), failed("apply", "w"));
        assert_eq!(failed_or("onboard", &None, "hact_no_term", "终端没出来")["code"], "hact_no_term");
        assert_eq!(codes_of(&json!([{"code": "a", "args": {"x": "1"}}])), vec![Coded::new("a", json!({"x": "1"}))]);
        assert_eq!(codes_of(&json!([{"args": {}}])), vec![]);
    }
}
