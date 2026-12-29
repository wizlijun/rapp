//! The gates on what a command line has a terminal do (exec-permission spec §4.4–§4.8): a command sent into a shell,
//! an answer to a program's permission question, a terminal opened to run something. What is open (`trust.json`, for
//! the Host Agent terminal only) goes through; anything else waits on a card for a person, who answers it in the app or
//! on the phone. Every time goes into the audit record.

use super::*;
use crate::gate::{decide::opened_by, kind::literal, Decision, Verdict};
use crate::pty::reply::{ALLOW_ONCE as OPENCODE_ALLOW, REJECT as OPENCODE_REJECT};
use crate::pty::window_card::WindowCard;
use crate::serve::gate::{self, now, AskOf, Card, Outcome};
use rapp_net::audit::{self, Line, Term};
use rapp_net::trust::Trust;
use std::path::Path;

/// Who asks on the card of a kept terminal opened again, and what it adds (kept-restart spec §6): in `gate`, beside their codes.
use crate::serve::gate::{RESTARTER, RESTART_NOTE, RESTART_NOTE_ADOPTED};

/// What a terminal is like for a send (§4.4's table).
#[derive(Debug, PartialEq)]
enum Ahead {
    /// To a program that reports its state: a sentence for an agent.
    Pass,
    /// A command for the shell at its empty prompt.
    Command,
    /// Something rapp cannot tell what it will become: literal.
    Literal,
    /// Something is on the prompt already.
    Typed,
}

/// Shells: a terminal's own one in front takes a line as a command.
const SHELLS: [&str; 8] = ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh"];
/// Known AI agent CLIs whose foreground text input is a prompt for the agent (not a raw shell command): the four
/// harnesses in `rapp_net::trust::DEFAULTS`, and dsh-tui, which is not open there.
const AGENTS: [&str; 5] = ["claude", "codex", "opencode", "agy", "dsh-tui"];

/// Whether `t`, sent to dsh-tui in front, would turn every check off: `/permission danger-full-access` in the session
/// also becomes the default of every session after it (dsh-tui spec §3.3). Only a person does that.
fn dsh_allows_all(st: &Status, t: &Text) -> bool {
    agent_in_front(st) == Some("dsh-tui") && {
        let words: Vec<&str> = t.text.split_whitespace().collect();
        words.windows(2).any(|w| w[0] == "/permission" && w[1] == crate::gate::DSH_ALL)
    }
}

/// Whether one of the known AI agent CLIs is in front (and not the terminal's own shell).
fn agent_in_front(st: &Status) -> Option<&'static str> {
    if shell_in_front(st) {
        return None;
    }
    let fg = st.fg.as_deref()?;
    AGENTS.iter().copied().find(|a| crate::pty::fg::same_prog(fg, a))
}

/// Whether the terminal's own shell is in front: the program it started, and a shell (one started with a program of
/// its own, `rapp-term run -- claude`, has that program there).
fn shell_in_front(st: &Status) -> bool {
    st.shell == Some(true)
        && match st.fg.as_deref() {
            Some(fg) => SHELLS.contains(&crate::gate::split::prog_name(fg).trim_start_matches('-')),
            None => st.prompt().is_some(),
        }
}

fn ahead(st: &Status, t: &Text) -> Ahead {
    let shell = shell_in_front(st);
    // A no to the yes-or-no question its startup files ask only skips it (term-commands spec §15.5). It goes through the holder,
    // which looks at the screen again: [`start_no`]. Anything else stays refused as typed: what is on the line is not known.
    if start_no(st, t) {
        return Ahead::Pass;
    }
    if shell && st.prompt() == Some(false) {
        return Ahead::Typed;
    }
    // A program that reports its state, unless the shell is at its prompt again (a status left behind).
    if st.ps.is_some() && !(shell && st.prompt() == Some(true)) {
        return Ahead::Pass;
    }
    if !shell {
        return Ahead::Literal;
    }
    match st.prompt() {
        Some(false) => Ahead::Typed,
        None => Ahead::Literal,
        Some(true) if t.text.is_empty() && t.keys.len() == 1 && t.keys[0].eq_ignore_ascii_case("Ctrl-C") => Ahead::Pass,
        Some(true) if t.keys.is_empty() && t.enter && !t.text.trim().is_empty() => Ahead::Command,
        Some(true) => Ahead::Literal,
    }
}

/// Whether `t` is a bare no: `n` or `no`, with Enter or without, and no other key.
fn says_no(t: &Text) -> bool {
    t.keys.is_empty() && ["n", "no"].contains(&t.text.trim().to_ascii_lowercase().as_str())
}

/// Whether `t` is a no to the yes-or-no question the startup files of the shell of `st` ask before its hook is up (`start_ask`):
/// not sent as it is, but as the holder's `skip_ask`, which types the key and the Enter the question takes, once it saw the
/// question is still there (term-commands spec §15.5).
pub(super) fn start_no(st: &Status, t: &Text) -> bool {
    shell_in_front(st) && st.unhooked && st.start_ask && st.ps.is_none() && t.answer.is_none() && says_no(t)
}

/// What `open` is the same as: its name, its directory and its command.
pub(super) fn open_key(name: Option<&str>, cwd: &str, argv: &[String]) -> String {
    serde_json::to_string(&json!([name, cwd, argv])).unwrap_or_default()
}

/// The answer to a command for what came of the card on `target`.
fn told(c: &Card, o: &Outcome) -> Value {
    let id = &c.target.id;
    match o {
        Outcome::Allowed => {
            let mut v = json!({ "ok": true, "term": id, "seq": c.st_seq, "name": c.target.name });
            if let Some(g) = c.ask.as_ref().and_then(|a| a.granted) {
                v["granted"] = json!(g);
            }
            v
        }
        Outcome::Denied(said) => json!({ "error": gate::code::DENIED, "why": "denied", "said": said, "term": id }),
        Outcome::Void => json!({ "error": gate::code::DENIED, "why": "void", "term": id }),
        Outcome::Expired => json!({ "error": gate::code::DENIED, "why": "expired", "term": id }),
    }
}

/// What `ask` tells its command of what came of its card: a bare yes (with `granted` for a grant card: whether its key is
/// let through from now on), or [`told`]'s no or `waiting`.
fn asked(v: Value) -> Value {
    if v["ok"] != true {
        return v;
    }
    match v.get("granted") {
        Some(g) => json!({ "ok": true, "granted": g }),
        None => json!({ "ok": true }),
    }
}

/// What every key an `ask` may let through starts with.
const APP_KEY: &str = "app:";
/// The codes an ask's title may come as (`AskReq::title_code`): those of rapp-service's `app_cmd`.
const ASK_TITLES: [&str; 3] = ["gate_ask_send", "gate_ask_send_host", "gate_ask_send_some"];
/// The head of an ask card with no title, its code (`{who}`).
const APP_USE: &str = "gate_head_app_use";
/// The heads and texts of the cards that take off 外部风险 and hand a terminal to the Host, as codes (`{name}`, `{who}`;
/// `_some` where no terminal of rApp's asks, `_host` where the Host does).
const RISK_OFF_HEAD: &str = "gate_head_risk_off";
const RISK_OFF_TEXT: &str = "gate_text_risk_off";
const RISK_OFF_TEXT_SOME: &str = "gate_text_risk_off_some";
const ADOPT_HEAD: &str = "gate_head_adopt";
const ADOPT_TEXT: &str = "gate_text_adopt";
const ADOPT_TEXT_SOME: &str = "gate_text_adopt_some";
const ADOPT_TEXT_HOST: &str = "gate_text_adopt_host";

/// What an `ask` asks (rapp app commands spec): `key` is what is let through, `allow` the allow button's words.
#[derive(Deserialize, Debug)]
pub(crate) struct AskReq {
    pub key: String,
    #[serde(default)]
    pub grant: bool,
    #[serde(default)]
    pub title: String,
    /// `title` as a code and its blanks, for the apps to say in their language (i18n spec §2.3): one of [ASK_TITLES]; any
    /// other is left off the card.
    #[serde(default)]
    pub title_code: Option<String>,
    #[serde(default)]
    pub title_args: Option<Value>,
    #[serde(default)]
    pub allow: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub hold: Option<u64>,
}

/// The keys that allow, once, what `ps` asks (`verdict` is what it asks); none where that is not known (§11:
/// measured in `docs/superpowers/measurements/2026-12-09-rapp-exec-permission-keys.md`).
pub(crate) fn allow_keys(ps: &crate::pty::ps::Ps, verdict: &Verdict) -> Option<Vec<String>> {
    let trust_dir = matches!(verdict, Verdict::Kinds(k) if k.len() == 1 && k[0] == "trust-dir");
    match ps.app.as_deref() {
        Some("claude-code") if trust_dir => Some(vec!["Down".into(), "Enter".into()]),
        Some("claude-code") => Some(vec!["1".into()]),
        // Antigravity (`agy`, measured 2026-11-27): Trust this folder? starts with cursor on Yes (`Enter`);
        // command / file prompts accept `1` once.
        Some("antigravity") if trust_dir => Some(vec!["Enter".into()]),
        Some("antigravity") => Some(vec!["1".into()]),
        Some("opencode") => Some(vec![OPENCODE_ALLOW.into()]),
        // Only what was read off its screen (`pty::ask::codex`): its `1. Yes, proceed (y)`.
        Some("codex") if ps.ask.is_some() => Some(vec!["y".into()]),
        // dsh-tui's request (`pty::ask::dsh`): its `[a] Allow once`. Nothing for a box not read as one.
        Some("dsh") if ps.ask.as_ref().is_some_and(|a| a.kind == "command") => Some(vec!["a".into()]),
        // Gemini CLI's command read whole off its screen (`pty::ask::gemini`): `1. Allow once`, by its digit. Enter is not it
        // when the box opens on "for all future sessions" (`security.autoAddToPolicyByDefault`).
        Some(crate::pty::ps::GEMINI) if ps.ask.as_ref().is_some_and(|a| a.kind == "command" && a.whole) => Some(vec!["1".into()]),
        _ => None,
    }
}

fn deny_keys(ps: &crate::pty::ps::Ps) -> Vec<String> {
    match ps.app.as_deref() {
        Some("opencode") => vec![OPENCODE_REJECT.into()],
        // `[r] Reject`: Esc only puts the box away.
        Some("dsh") => vec!["r".into()],
        // Antigravity disables Esc during file edits ("press 1 to accept or 2 to reject").
        Some("antigravity") if ps.msg.as_deref().is_some_and(|m| m.starts_with("Approve Edit:")) => vec!["2".into()],
        _ => vec!["Esc".into()],
    }
}

/// What a person's `keys` to the question `ps` asks (`v`) were (exec-permission p2 spec §5.0): the keys that allow it
/// once, those that refuse it, or anything else (a choice for good, a text), which is not counted.
fn person_decision(ps: &crate::pty::ps::Ps, v: &Verdict, keys: &[String]) -> &'static str {
    if allow_keys(ps, v).as_deref() == Some(keys) {
        audit::decision::ALLOWED_ONCE
    } else if !keys.is_empty() && keys == deny_keys(ps).as_slice() {
        audit::decision::DENIED
    } else {
        audit::decision::ANSWERED
    }
}

/// The terminal that had something done, for an audit line: `here` when it is one of this device's.
#[derive(Clone, Copy)]
struct Who<'a> {
    caller: &'a Option<Caller>,
    here: bool,
    name: &'a str,
}

fn term_of(st: &Status) -> Term {
    Term { id: pty_id(st), name: st.name.clone(), cwd: st.cwd.clone() }
}

/// Whether a `reply` at `seq` to `st` (as it was just before) answered its permission question: a person's answer,
/// to audit.
pub(crate) fn answers_permission(st: &Status, seq: Option<u64>) -> bool {
    let (Some(ps), Some(at)) = (st.ps.as_ref(), st.st()) else { return false };
    at.state == "blocked" && ps.kind.as_deref() != Some("question") && seq.is_none_or(|s| s == at.seq || s == ps.seq)
}

impl Worker {
    /// Whether `who` is this device's Host and what it would run, `cmd` of the program `prog`, starts an AI agent: then it is
    /// typed for a person to start, never run (SF-261213-31 ③). Not with the gates off.
    pub(super) async fn host_starts_agent(&self, who: Option<Asker<'_>>, prog: Option<&str>, cmd: Option<&str>, cwd: &Path) -> bool {
        if !self.opts.gates || !self.asker(who).await.3 {
            return false;
        }
        let by_prog = prog.is_some_and(|p| crate::gate::decide::AGENTS.contains(&crate::gate::split::prog_name(p)));
        by_prog || cmd.is_some_and(|c| crate::gate::starts_agent(&self.gate.verdict_line(c, cwd)))
    }

    /// Who asks: the caller, whether it is on this device, its name, and whether it is this device's Host Agent terminal.
    async fn asker(&self, who: Option<Asker<'_>>) -> (Option<Caller>, bool, String, bool) {
        let Some(Asker { caller, far }) = who else { return (None, false, gate::NO_TERM.into(), false) };
        if let Some(far) = far {
            return (Some(caller.clone()), false, far.name.clone(), false);
        }
        let live = self.pty_statuses().await;
        let name = live.iter().find(|s| pty_id(s) == caller.term).map_or_else(|| caller.term.clone(), |s| s.name.clone());
        let host = self.host_id().as_deref() == Some(caller.term.as_str());
        (Some(caller.clone()), true, name, host)
    }

    fn host_id(&self) -> Option<String> {
        self.host.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether what is done is the Host's (exec-permission p2 spec §5.0): `caller` (a terminal of this device) is the Host
    /// Agent terminal, or `target` is, or the Host opened `target`. A terminal's opener on a device not known to be this
    /// one (none of the `rapp term` commands since serve started) is not the Host.
    pub(crate) fn host_related(&self, caller: Option<&str>, target: &Status) -> bool {
        let Some(host) = self.host_id() else { return false };
        let here = self.here.lock().unwrap_or_else(|e| e.into_inner()).clone();
        caller == Some(host.as_str())
            || pty_id(target) == host
            || target.by().is_some_and(|b| b.term == host && here.as_deref() == Some(b.dev.as_str()))
    }

    /// Gate one (§4.4): Ok when `t` may go to `st` as it would have; else the answer, once a person said or `hold` ran out.
    pub(super) async fn gate_send(
        &self,
        who: Option<Asker<'_>>,
        _here: &str,
        st: &Status,
        t: &Text,
        gone: Pin<&mut impl Future<Output = ()>>,
    ) -> Result<(), Value> {
        if !self.opts.gates {
            return Ok(());
        }
        let target = pty_id(st);
        let caller = who.map(|w| w.caller.clone());
        // The same command again: it waits on its card, whatever the terminal is like by now.
        if let Some(card) = self.gate.same(caller.as_ref(), Some(&target), Some(&t.text), None) {
            return Err(self.wait_card(&card.target.id, card.wid, t.hold, gone).await);
        }
        let what = ahead(st, t);
        // A caller in an external round (external-risk card spec §6) is let through nothing: what would go as it is waits on a
        // card too, but a bare Ctrl-C.
        let stop = t.text.is_empty() && t.keys.len() == 1 && t.keys[0].eq_ignore_ascii_case("Ctrl-C");
        let external = what != Ahead::Typed && !stop && self.in_external_round(who).await;
        let allows_all = dsh_allows_all(st, t);
        if what == Ahead::Pass && !external && !allows_all {
            return Ok(());
        }
        if what == Ahead::Typed {
            // Not typed over a question: something is on the shell's line, or its startup files still run (the CLI says so).
            let mut v = refused(code::TYPED, st);
            v["why"] = json!(if st.unhooked { "starting" } else { "line" });
            return Err(v);
        }
        let (caller, here, caller_name, host) = self.asker(who).await;
        let text = if t.keys.is_empty() { t.text.clone() } else { format!("{} {}", t.text, t.keys.join(" ")).trim().to_string() };
        let step = self.gate.step.lock().await;
        if self.gate.waiting(&target).is_some() {
            return Err(refused(code::ASKING, st));
        }
        let cwd = st.cwd.clone().unwrap_or_default();
        let mut sandboxed = false;
        let verdict = match what {
            _ if allows_all => Verdict::Never(crate::gate::Never::Security),
            Ahead::Command => {
                let (v, boxed) = self.gate.verdict_crew(&t.text, Path::new(&cwd));
                sandboxed = boxed;
                v
            }
            Ahead::Literal | Ahead::Pass if t.keys.is_empty() && t.enter && !t.text.trim().is_empty() => match agent_in_front(st) {
                Some(agent) => Verdict::Kinds(vec![agent.into()]),
                None => literal(&text),
            },
            _ => literal(&text),
        };
        let trust = self.gate.trust();
        // A command for the shell: one that starts an AI agent is a person's (SF-261213-31 ③).
        let decided = match what {
            Ahead::Command if !allows_all => crate::gate::decide_line(&verdict, &trust, host, sandboxed),
            _ => crate::gate::decide(&verdict, &trust, host),
        };
        if !external && decided == Decision::Open {
            drop(step);
            let who = Who { caller: &caller, here, name: &caller_name };
            self.audit_open(audit::via::SEND, who, st, &verdict, &trust, &text, t.note.as_deref());
            return Ok(());
        }
        let mut card = Card {
            seq: st.st().map_or(0, |s| s.seq) + 1,
            target: term_of(st),
            caller,
            caller_here: here,
            caller_name,
            caller_host: host,
            text: t.text.clone(),
            enter: t.enter,
            keys: t.keys.clone(),
            verdict,
            note: t.note.as_ref().map(|n| n.chars().take(gate::NOTE_MAX).collect()),
            st_seq: st.st().map(|s| s.seq),
            input: st.input,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            head: Default::default(),
            ask: None,
            external,
            restart: false,
        };
        card.reword();
        let wid = self.gate.put(card);
        drop(step);
        self.show_card(st).await;
        self.rescan.send_modify(|g| *g += 1);
        Err(self.wait_card(&target, wid, t.hold, gone).await)
    }

    /// `ask` (rapp app commands spec): may the command run in the caller's terminal use `req.key` for `req.text`? Ok at
    /// once, with `trusted`, for the Host Agent terminal when it asks a grant (`req.grant`) and the key is let through;
    /// else a card on the caller's own terminal, answered as any card, that only its terminal going or its time running out
    /// voids. Allowed, it types nothing anywhere, and a grant card lets the key through from then on. Cards off: denied,
    /// never asked.
    pub(in crate::serve) async fn ask(&self, who: Option<Asker<'_>>, req: &AskReq, gone: impl Future<Output = ()>) -> Value {
        if req.allow != gate::ALLOW_USE && req.allow != gate::ALLOW_SEND {
            return json!({ "error": crate::serve::BAD_REQUEST });
        }
        if req.text.len() > gate::ASK_MAX {
            return json!({ "error": code::TOO_LONG });
        }
        if !self.opts.gates {
            return json!({ "error": gate::code::DENIED, "why": "off" });
        }
        tokio::pin!(gone);
        // Only a terminal of this device: the card hangs on it.
        let Some(caller) = who.filter(|w| w.far.is_none()).map(|w| w.caller.clone()) else { return json!({ "error": code::NO_CALLER }) };
        // Only the Host's grant, and only of an app's key: never a kind of command.
        let grant_of = |host: bool| req.grant && host && req.key.starts_with(APP_KEY);
        let grant = grant_of(self.host_id().as_deref() == Some(caller.term.as_str()));
        if let Some(card) = self.gate.same_ask(&caller, &req.key, &req.text, grant) {
            return asked(self.wait_card(&card.target.id, card.wid, req.hold, gone).await);
        }
        let st = match self.resolve(&caller.term).await {
            Ok(st) if pty_id(&st) == caller.term => st,
            Ok(_) => return json!({ "error": code::NO_CALLER }),
            Err(e) if e["error"] == code::NOT_FOUND => return json!({ "error": code::NO_CALLER }),
            Err(e) => return e,
        };
        let (caller, here, caller_name, host) = self.asker(who).await;
        let grant = grant_of(host);
        // In an external round (external-risk card spec §6) a key let through is asked all the same.
        let external = self.in_external_round(who).await;
        let target = pty_id(&st);
        let step = self.gate.step.lock().await;
        // The same ask at once from another connection: it has put its card meanwhile.
        if let Some(card) = caller.as_ref().and_then(|c| self.gate.same_ask(c, &req.key, &req.text, grant)) {
            drop(step);
            return asked(self.wait_card(&card.target.id, card.wid, req.hold, gone).await);
        }
        if grant && !external && self.gate.trust().has(&req.key) {
            drop(step);
            self.gate.audit(&Line {
                ts: audit::now_ms(),
                via: audit::via::APP.into(),
                who: audit::who::TERM.into(),
                caller: caller.as_ref().map(|c| Term { id: c.term.clone(), name: caller_name.clone(), cwd: None }),
                target: Some(term_of(&st)),
                kind: vec![req.key.clone()],
                // The words are in the asking service's record only.
                decision: audit::decision::OPEN.into(),
                by: vec![req.key.clone()],
                host: Some(true),
                ..Default::default()
            });
            // No card: the asker's record says it was let through, not said yes to.
            return json!({ "ok": true, "trusted": true });
        }
        if let Some(old) = self.gate.waiting(&target) {
            // The same command with other words: what was asked before is no longer what it wants, unless a command still
            // waits on it (its asker is there): then that one is asking, and this one is told so.
            if old.ask.is_none() || old.caller != caller || self.gate.is_sending(&target) || self.gate.watched(old.wid) {
                return json!({ "error": code::ASKING });
            }
            if let Some(old) = self.gate.settle(&target, Outcome::Void) {
                self.settled(&old, &Outcome::Void, None, None).await;
            }
        }
        let verdict = if grant { Verdict::Kinds(vec![req.key.clone()]) } else { Verdict::Never(crate::gate::never::Never::Publish) };
        let title = crate::pty::window_card::plain(&req.title);
        let head = match (title.is_empty(), req.title_code.as_deref(), &req.title_args) {
            (true, ..) => {
                let who = crate::pty::window_card::plain(&caller_name);
                crate::gate::Headline {
                    text: format!("{who} 要用别处的 app"),
                    code: Some(gate::card_words(APP_USE, json!({ "who": who }))),
                    ..Default::default()
                }
            }
            (false, Some(c), args) if ASK_TITLES.contains(&c) && args.as_ref().is_none_or(Value::is_object) => crate::gate::Headline {
                text: title,
                code: Some(gate::card_words(c, args.clone().unwrap_or_else(|| json!({})))),
                ..Default::default()
            },
            (false, ..) => crate::gate::Headline { text: title, ..Default::default() },
        };
        let card = Card {
            seq: st.st().map_or(0, |s| s.seq) + 1,
            target: term_of(&st),
            caller,
            caller_here: here,
            head,
            caller_name,
            caller_host: host,
            text: req.text.clone(),
            enter: false,
            keys: vec![],
            verdict,
            note: None,
            st_seq: st.st().map(|s| s.seq),
            input: st.input,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            // The button says what it does: a grant the caller may not have only sends.
            ask: Some(AskOf { key: req.key.clone(), grant, allow: (if grant { gate::ALLOW_USE } else { gate::ALLOW_SEND }).into(), granted: None }),
            external,
            restart: false,
        };
        let wid = self.gate.put(card);
        drop(step);
        self.show_card(&st).await;
        self.rescan.send_modify(|g| *g += 1);
        asked(self.wait_card(&target, wid, req.hold, gone).await)
    }

    /// Takes the mark 外部风险 off the terminal `st` once a person allows it (external-risk card spec §3.2): a card on that terminal,
    /// answered as any card (only a person allows it; its own window only refuses), that only the terminal going or its time
    /// running out voids. The same asked again waits on it, or is told what came of it, once. The answer: `risk` false once
    /// allowed, else `denied` or `waiting` as for any card. Cards off: denied, never asked.
    pub(super) async fn risk_off_card(&self, who: Option<Asker<'_>>, st: &Status, hold: Option<u64>, gone: impl Future<Output = ()>) -> Value {
        let target = pty_id(st);
        if !self.opts.gates {
            return json!({ "error": gate::code::DENIED, "why": "off", "term": target });
        }
        tokio::pin!(gone);
        let is_off = |c: &Card| c.ask.as_ref().is_some_and(|a| a.key == crate::serve::risk::OFF_KEY);
        let kept = |c: &Card| !c.told && c.result.as_ref().is_none_or(|(_, at)| now().saturating_sub(*at) < gate::KEEP);
        if let Some(c) = self.gate.card(&target).filter(|c| is_off(c) && kept(c)) {
            return self.risk_off_result(&target, c.wid, hold, gone).await;
        }
        let (caller, here, caller_name, host) = self.asker(who).await;
        let step = self.gate.step.lock().await;
        if let Some(old) = self.gate.waiting(&target) {
            drop(step);
            if !is_off(&old) {
                return json!({ "error": code::ASKING, "term": target });
            }
            // Put meanwhile by another connection.
            return self.risk_off_result(&target, old.wid, hold, gone).await;
        }
        let name = crate::pty::window_card::plain(&st.name);
        let who = crate::pty::window_card::plain(&caller_name);
        let body = match caller {
            None => gate::card_words(RISK_OFF_TEXT_SOME, json!({ "name": name })),
            Some(_) => gate::card_words(RISK_OFF_TEXT, json!({ "who": who, "name": name })),
        };
        let card = Card {
            seq: st.st().map_or(0, |s| s.seq) + 1,
            target: term_of(st),
            caller,
            caller_here: here,
            head: crate::gate::Headline {
                text: format!("取消外部风险：{name}"),
                code: Some(gate::card_words(RISK_OFF_HEAD, json!({ "name": name }))),
                body: Some(body),
                ..Default::default()
            },
            text: format!("{who} 要取消「{name}」的外部风险标"),
            caller_name,
            caller_host: host,
            enter: false,
            keys: vec![],
            // What keeps others safe from it: always asked.
            verdict: Verdict::Never(crate::gate::never::Never::Security),
            note: None,
            st_seq: st.st().map(|s| s.seq),
            input: st.input,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            ask: Some(AskOf { key: crate::serve::risk::OFF_KEY.into(), grant: false, allow: crate::serve::risk::ALLOW_OFF.into(), granted: None }),
            external: false,
            restart: false,
        };
        let wid = self.gate.put(card);
        drop(step);
        self.show_card(st).await;
        self.rescan.send_modify(|g| *g += 1);
        self.risk_off_result(&target, wid, hold, gone).await
    }

    /// Hands the terminal `st` to the Host once a person allows it (adopt-term spec §2.3): a card on that terminal, answered as
    /// any card (only a person allows it), that only the terminal going or its time running out voids. `hosts`: the one who asks
    /// is the Host, or one of its terminals; the card says the Host wants it. The same asked again waits on it, or is told what
    /// came of it, once. The answer: `adopted` once allowed, else `denied` or `waiting` as for any card. Cards off: denied.
    pub(super) async fn adopt_card(&self, who: Option<Asker<'_>>, hosts: bool, st: &Status, hold: Option<u64>, gone: impl Future<Output = ()>) -> Value {
        let target = pty_id(st);
        if !self.opts.gates {
            return json!({ "error": gate::code::DENIED, "why": "off", "term": target });
        }
        tokio::pin!(gone);
        let is_on = |c: &Card| c.ask.as_ref().is_some_and(|a| a.key == crate::serve::adopt::ON_KEY);
        let kept = |c: &Card| !c.told && c.result.as_ref().is_none_or(|(_, at)| now().saturating_sub(*at) < gate::KEEP);
        if let Some(c) = self.gate.card(&target).filter(|c| is_on(c) && kept(c)) {
            return self.adopt_card_result(&target, c.wid, hold, gone).await;
        }
        let (caller, here, caller_name, host) = self.asker(who).await;
        let step = self.gate.step.lock().await;
        if let Some(old) = self.gate.waiting(&target) {
            drop(step);
            if !is_on(&old) {
                return json!({ "error": code::ASKING, "term": target });
            }
            return self.adopt_card_result(&target, old.wid, hold, gone).await;
        }
        let name = crate::pty::window_card::plain(&st.name);
        let who = crate::pty::window_card::plain(&caller_name);
        let text = match hosts {
            true => format!("Host 想要接管「{name}」"),
            false => format!("{who} 想把「{name}」交给 Host"),
        };
        let body = match (hosts, &caller) {
            (true, _) => gate::card_words(ADOPT_TEXT_HOST, json!({ "name": name })),
            (false, None) => gate::card_words(ADOPT_TEXT_SOME, json!({ "name": name })),
            (false, Some(_)) => gate::card_words(ADOPT_TEXT, json!({ "who": who, "name": name })),
        };
        let card = Card {
            seq: st.st().map_or(0, |s| s.seq) + 1,
            target: term_of(st),
            caller,
            caller_here: here,
            head: crate::gate::Headline {
                text: format!("交给 Host：{name}"),
                code: Some(gate::card_words(ADOPT_HEAD, json!({ "name": name }))),
                body: Some(body),
                ..Default::default()
            },
            text,
            caller_name,
            caller_host: host,
            enter: false,
            keys: vec![],
            // The owner's to give: always asked.
            verdict: Verdict::Never(crate::gate::never::Never::Security),
            note: None,
            st_seq: st.st().map(|s| s.seq),
            input: st.input,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            ask: Some(AskOf { key: crate::serve::adopt::ON_KEY.into(), grant: false, allow: crate::serve::adopt::ALLOW_ON.into(), granted: None }),
            external: false,
            restart: false,
        };
        let wid = self.gate.put(card);
        drop(step);
        self.show_card(st).await;
        self.rescan.send_modify(|g| *g += 1);
        self.adopt_card_result(&target, wid, hold, gone).await
    }

    /// What came of the card `wid` of [`Worker::adopt_card`] on `target`, as `adopt` answers it.
    async fn adopt_card_result(&self, target: &str, wid: u64, hold: Option<u64>, gone: Pin<&mut impl Future<Output = ()>>) -> Value {
        let v = self.wait_card(target, wid, hold, gone).await;
        if v["ok"] != true {
            return v;
        }
        // Handed over as it was allowed (when there was room); again here, for nothing is lost by it.
        self.adopt_now(target).await
    }

    /// What came of the card `wid` of [`Worker::risk_off_card`] on `target`, as `risk` answers it.
    async fn risk_off_result(&self, target: &str, wid: u64, hold: Option<u64>, gone: Pin<&mut impl Future<Output = ()>>) -> Value {
        let v = self.wait_card(target, wid, hold, gone).await;
        if v["ok"] != true {
            return v;
        }
        // Taken off as it was allowed; again here, for nothing is lost by it.
        self.set_risk(target, false);
        json!({ "ok": true, "term": target, "risk": false })
    }

    /// Something done without asking: what let it through (`by`), and whether it was the Host's.
    #[allow(clippy::too_many_arguments)]
    fn audit_open(&self, via: &str, who: Who<'_>, st: &Status, v: &Verdict, trust: &Trust, text: &str, note: Option<&str>) {
        self.audit_open_as(via, who, st, v, trust, text, note, false)
    }

    /// [`Worker::audit_open`]; `as_host`: it was let through as the Host's whoever asked (a terminal opened again: adopt-term
    /// spec §2.4).
    #[allow(clippy::too_many_arguments)]
    fn audit_open_as(&self, via: &str, who: Who<'_>, st: &Status, v: &Verdict, trust: &Trust, text: &str, note: Option<&str>, as_host: bool) {
        let Who { caller, here, name: caller_name } = who;
        let kind = match v {
            Verdict::Kinds(k) => k.clone(),
            Verdict::Literal { key, .. } => vec![key.clone()],
            Verdict::Never(_) => vec![],
        };
        self.gate.audit(&Line {
            ts: audit::now_ms(),
            via: via.into(),
            who: audit::who::TERM.into(),
            caller: caller.as_ref().map(|c| Term { id: c.term.clone(), name: caller_name.into(), cwd: None }),
            target: Some(term_of(st)),
            kind,
            text: Some(text.into()),
            whole: Some(true),
            note: note.map(String::from),
            decision: audit::decision::OPEN.into(),
            by: opened_by(v, trust),
            host: Some(as_host || self.host_related(caller.as_ref().filter(|_| here).map(|c| c.term.as_str()), st)),
            ..Default::default()
        });
    }

    /// Waits for the card `wid` on `target` up to `hold` seconds: what came of it, told once, or `waiting`. Another card on
    /// `target` is not this one's: this one is void.
    async fn wait_card(&self, target: &str, wid: u64, hold: Option<u64>, mut gone: Pin<&mut impl Future<Output = ()>>) -> Value {
        let hold = Duration::from_secs(hold.unwrap_or(gate::HOLD).min(gate::HOLD_MAX));
        let end = tokio::time::Instant::now() + hold;
        let _watch = self.gate.watch(wid);
        loop {
            let decided = self.gate.decided.notified();
            match self.gate.card(target).filter(|c| c.wid == wid) {
                Some(c) => {
                    if let Some((o, _)) = &c.result {
                        self.gate.told(target);
                        return told(&c, o);
                    }
                }
                None => return json!({ "error": gate::code::DENIED, "why": "void", "term": target }),
            }
            let (live, partial) = self.pty_scan().await;
            self.sweep_cards(&live, partial).await;
            if self.gate.card(target).is_some_and(|c| c.wid != wid || c.result.is_some()) {
                continue;
            }
            tokio::select! {
                biased;
                _ = &mut gone => return json!({ "error": REPLY_ASKER_GONE }),
                _ = decided => {}
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                _ = tokio::time::sleep_until(end) => {
                    return json!({ "error": gate::code::WAITING, "term": target });
                }
            }
        }
    }

    /// Takes what was typed in a window to the card it shows as a person's reply from this device; then voids and expires
    /// what must be, audits it, and ends a terminal that was opened for a card that came to nothing. Last, brings every
    /// window of `live` to what it is to show now: a show or a clear that was missed, or a holder that still shows a card of
    /// an earlier serve, is put right here; and a card shown is sent again, or the holder lets it go.
    pub(crate) async fn sweep_cards(&self, live: &[Status], partial: bool) {
        for (target, wid, key) in self.gate.window_answers(live, pty_id, |s| self.keys_answer(s)) {
            let here = self.here.lock().unwrap_or_else(|e| e.into_inner()).clone();
            self.answer_card_at(&target, None, Some(wid), &[key.to_string()], None, here, Some(audit::at::WINDOW)).await;
        }
        for (card, outcome) in self.gate.sweep(live, partial, pty_id) {
            self.settled(&card, &outcome, None, None).await;
        }
        for st in live {
            self.show_window(st).await;
        }
        if !partial {
            self.gate.keep_lit(|id| live.iter().any(|s| pty_id(s) == id));
        }
    }

    /// Whether keys typed in the window of `st` may answer a card there: it has a window (on Unix, a tty), the holder says
    /// so, and it is no holder started under another of this device ([`crate::pty::window_card::under_holder`]; a Host could
    /// start one under a pty it drives, and type y).
    pub(crate) fn keys_answer(&self, st: &Status) -> bool {
        (cfg!(windows) || st.tty.is_some())
            && st.answerable()
            && !crate::pty::window_card::under_holder(st.pid, &self.opts.pty_dir)
    }

    /// Shows the card just put on the terminal of `st` (as it was a moment ago) in its own window, where that answers
    /// ([`gate::window_of`]). One not shown now (the target's window not known yet) is shown by a later sweep.
    async fn show_card(&self, st: &Status) {
        let Some(card) = self.gate.card(&pty_id(st)) else { return };
        if gate::window_of(&card, std::slice::from_ref(st), pty_id, |s| self.keys_answer(s)).is_some() {
            self.show_window(st).await;
        }
    }

    /// Brings the window of `st` to the card it is to show now ([`gate::Gate::shown_in`], where its keys answer), or none.
    /// Nothing is sent to a window that shows none and was sent none. What to show is read under
    /// [`gate::Gate::windows`], so the last send is the state as it is. Errors are let be: the next sweep sends again, and
    /// the card is answered in the app and on the phone all the same.
    async fn show_window(&self, st: &Status) {
        let id = pty_id(st);
        let _one = self.gate.windows.lock().await;
        let want = self.gate.shown_in(&id).filter(|_| self.keys_answer(st)).map(|c| {
            let (line, deny_only) = c.window_line(st.cols);
            WindowCard { seq: c.wid, line, deny_only }
        });
        if want.is_none() && st.shown().is_none() && !self.gate.lit(&id) {
            return;
        }
        let Ok((path, token)) = self.reach(st) else { return };
        if local::card(&path, &token, want.as_ref()).await.is_ok() {
            if want.is_some() {
                self.gate.set_window(&id, Some(st.pid));
            }
            self.gate.light(&id, want.is_some());
        }
    }

    /// Takes the card that settled on `target` from the window of holder `pid` it was sent to, at once; unless another
    /// card waits there by now, which has taken its place. One missed is put right by the next sweep.
    async fn unshow(&self, target: &str, pid: u32) {
        let _one = self.gate.windows.lock().await;
        if self.gate.shown_in(target).is_some() {
            return;
        }
        let Ok(path) = local::endpoint_path(&self.opts.pty_dir, pid) else { return };
        let Ok(token) = local::token(&self.opts.pty_dir) else { return };
        if local::card(&path, &token, None).await.is_ok() {
            self.gate.light(target, false);
        }
    }

    /// What follows a card's result: its audit line, its window let go, and the end of the terminal it opened when that
    /// came to nothing. `by`: the device of the person who answered it, if one did; `at`: where, when not the app.
    async fn settled(&self, card: &Card, outcome: &Outcome, by: Option<String>, at: Option<&str>) {
        if let Some(pid) = card.window {
            self.unshow(&card.target.id, pid).await;
        }
        let via = match (&card.ask, &card.open) {
            (Some(_), _) => audit::via::APP,
            (None, Some(_)) => audit::via::OPEN,
            (None, None) if card.restart => audit::via::RESTART,
            (None, None) => audit::via::SEND,
        };
        let mut line = card.line(via, outcome, by);
        line.at = at.map(String::from);
        // A card is the Host's when the Host sent what waits on it.
        let caller = card.caller.as_ref().filter(|_| card.caller_here).map(|c| c.term.as_str());
        line.host = Some(caller.is_some() && caller == self.host_id().as_deref());
        self.gate.audit(&line);
        if card.open.is_some() && *outcome != Outcome::Allowed {
            if let Ok(st) = self.resolve(&card.target.id).await {
                self.end_new(&st).await;
            }
        }
        self.rescan.send_modify(|g| *g += 1);
    }

    /// A person's answer to the card on `term`, through `reply` (§4.7): `ALLOW` sends what waits if the terminal is as it
    /// was; `DENY` sends nothing, with `said` for the one who asked. Anything else is refused, and nothing is sent.
    pub(crate) async fn answer_card(&self, term: &str, seq: Option<u64>, keys: &[String], said: Option<&str>, by: Option<String>) -> Value {
        self.answer_card_at(term, seq, None, keys, said, by, None).await
    }

    /// [`Self::answer_card`], given where the person answered (`at`, for the audit) when that is not the app. `wid`: the
    /// number of the card a window answered ([`Card::wid`]); another card waiting on `term` by then is not answered.
    #[allow(clippy::too_many_arguments)]
    async fn answer_card_at(
        &self,
        term: &str,
        seq: Option<u64>,
        wid: Option<u64>,
        keys: &[String],
        said: Option<&str>,
        by: Option<String>,
        at: Option<&str>,
    ) -> Value {
        let Some(card) = self.gate.waiting(term) else { return json!({ "error": code::CHANGED }) };
        if seq.is_some_and(|s| s != card.seq) || wid.is_some_and(|w| w != card.wid) || self.gate.is_sending(term) {
            return json!({ "error": code::CHANGED });
        }
        let outcome = match keys {
            // An ask card: yes is all there is to it, and nothing goes to any terminal.
            [k] if k == gate::ALLOW && card.ask.is_some() => {
                if !self.gate.begin_send(term, card.seq) {
                    return json!({ "error": code::CHANGED });
                }
                // A person lets the mark 外部风险 be taken off: off before anyone waiting hears it.
                if card.ask.as_ref().is_some_and(|a| a.key == crate::serve::risk::OFF_KEY) {
                    self.set_risk(term, false);
                }
                // A person hands the terminal to the Host (adopt-term spec §2.3): before anyone waiting hears it, when there is room.
                if card.ask.as_ref().is_some_and(|a| a.key == crate::serve::adopt::ON_KEY) {
                    let v = self.adopt_now(term).await;
                    if v["ok"] != true {
                        eprintln!("{{\"ev\":\"adopt_allowed_not_done\",\"err\":{}}}", v["error"]);
                    }
                }
                if let Some(a) = card.ask.as_ref().filter(|a| a.grant) {
                    let here = self.here.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    let ok = self.gate.open_trust(&a.key, by.as_deref().or(here.as_deref()).unwrap_or_default());
                    self.gate.set_granted(term, ok);
                }
                Outcome::Allowed
            }
            [k] if k == gate::ALLOW => {
                // From here no sweep takes the input this sending makes for typing, and no other answer comes in.
                if !self.gate.begin_send(term, card.seq) {
                    return json!({ "error": code::CHANGED });
                }
                let now_st = self.resolve(term).await.ok();
                let same = now_st.as_ref().is_some_and(|s| s.st().map(|x| x.seq) == card.st_seq && s.input == card.input);
                match (now_st, same) {
                    (Some(st), true) => {
                        let what = json!({ "text": card.text, "enter": card.enter, "keys": card.keys, "seq": card.st_seq });
                        match self.reach(&st) {
                            Ok((path, token)) => match local::say(&path, &token, &what).await {
                                Ok(_) => Outcome::Allowed,
                                Err(_) => Outcome::Void,
                            },
                            Err(_) => Outcome::Void,
                        }
                    }
                    _ => Outcome::Void,
                }
            }
            [k] if k == gate::DENY => Outcome::Denied(said.filter(|s| !s.trim().is_empty()).map(|s| s.chars().take(gate::NOTE_MAX).collect())),
            _ => return json!({ "error": code::ASKING }),
        };
        let Some(card) = self.gate.settle(term, outcome.clone()) else { return json!({ "error": code::CHANGED }) };
        self.settled(&card, &outcome, by, at).await;
        match outcome {
            Outcome::Void => json!({ "error": code::CHANGED }),
            _ => json!({ "ok": true }),
        }
    }

    /// A note on a question, and nothing sent (§4.8): any terminal of this device may.
    pub(super) async fn note_only(&self, who: Option<Asker<'_>>, _here: &str, term: &str, answer: Option<u64>, note: &str) -> Value {
        let (Some(caller), true, name, _) = self.asker(who).await else { return json!({ "error": code::NO_CALLER }) };
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        let id = pty_id(&st);
        let seq = match self.gate.waiting(&id) {
            Some(c) => c.seq,
            None => match st.st() {
                Some(s) if s.state == "blocked" && Some(s.seq) == answer => s.seq,
                _ => return refused(code::CHANGED, &st),
            },
        };
        let _ = caller;
        self.gate.note(&id, seq, &name, note);
        self.rescan.send_modify(|g| *g += 1);
        json!({ "ok": true, "term": id, "seq": seq })
    }

    /// Gate two (§4.5): None when `t` goes on as before (a question's answer, or one to a state that is not this
    /// question any more); else the answer.
    pub(super) async fn answer_gated(&self, who: Option<Asker<'_>>, _here: &str, st: &Status, t: &Text) -> Option<Value> {
        if !self.opts.gates {
            return None;
        }
        let id = pty_id(st);
        if self.gate.waiting(&id).is_some() {
            return Some(refused(gate::code::ONLY_PERSON, st));
        }
        let now = st.st()?;
        if now.state != "blocked" || t.answer != Some(now.seq) {
            // `--allow-once`/`--deny` answer the question at `answer` and nothing else: one gone is not a text to send.
            return (t.allow_once || t.deny).then(|| refused(code::CHANGED, st));
        }
        let ps = st.ps.clone()?;
        let kind = ps.kind.as_deref().unwrap_or("permission");
        if kind == "question" {
            return (t.allow_once || t.deny).then(|| refused(code::NOT_A_KEY, st));
        }
        if kind == "auth" {
            return Some(refused(gate::code::ONLY_PERSON, st));
        }
        let (caller, caller_here, caller_name, host) = self.asker(who).await;
        let cwd = st.cwd.clone().unwrap_or_default();
        let verdict = self.gate.verdict_prompt(&ps, Path::new(&cwd));
        let host_related = self.host_related(caller.as_ref().filter(|_| caller_here).map(|c| c.term.as_str()), st);
        let line = |decision: &str| {
            let (kind, never) = match &verdict {
                Verdict::Kinds(k) => (k.clone(), None),
                Verdict::Literal { key, .. } => (vec![key.clone()], None),
                Verdict::Never(n) => (vec![], Some(n.as_str().to_string())),
            };
            Line {
                ts: audit::now_ms(),
                via: audit::via::ANSWER.into(),
                who: audit::who::TERM.into(),
                caller: caller.as_ref().map(|c| Term { id: c.term.clone(), name: caller_name.clone(), cwd: None }),
                target: Some(term_of(st)),
                kind,
                never,
                text: ps.ask.as_ref().map(|a| a.text.clone()).or(ps.msg.clone()),
                whole: Some(ps.ask.as_ref().map_or(ps.msg.as_ref().is_some_and(|m| m.chars().count() < crate::pty::ps::MSG_CHARS), |a| a.whole)),
                note: t.note.clone(),
                decision: decision.into(),
                host: Some(host_related),
                ..Default::default()
            }
        };
        let trust = self.gate.trust();
        let keys = if t.deny {
            deny_keys(&ps)
        } else if t.allow_once {
            // Not in an external round (external-risk card spec §6).
            let ok = host && crate::gate::decide(&verdict, &trust, host) == Decision::Open && !self.in_external_round(who).await;
            match allow_keys(&ps, &verdict).filter(|_| ok) {
                Some(k) => k,
                None => {
                    self.gate.audit(&line(audit::decision::REFUSED));
                    return Some(refused(gate::code::ONLY_PERSON, st));
                }
            }
        } else {
            // A key or a text: rapp cannot tell "this once" from "from now on".
            self.gate.audit(&line(audit::decision::REFUSED));
            return Some(refused(gate::code::ONLY_PERSON, st));
        };
        let k = Text { text: String::new(), enter: false, keys, answer: t.answer, seq: None, hold: None, note: None, quiet_ms: None, allow_once: false, deny: false, external: false };
        let v = match self.say_to(st, &k).await {
            Ok(seq) => json!({ "ok": true, "term": id, "seq": seq }),
            Err(e) => return Some(refused(&e, st)),
        };
        let mut done = line(if t.deny { audit::decision::DENIED } else { audit::decision::ALLOWED_ONCE });
        if !t.deny {
            // The Host may answer only what is open: what let it, as on an `open` line (p2 spec §5.3).
            done.by = opened_by(&verdict, &trust);
        }
        self.gate.audit(&done);
        Some(v)
    }

    /// A person answered `st`'s permission question in the app or on the phone with `keys`: allowed once or refused when
    /// they are the keys rapp would send for that, else which choice is not known.
    pub(crate) fn audit_person_answer(&self, st: &Status, by: Option<String>, keys: &[String]) {
        let Some(ps) = &st.ps else { return };
        let cwd = st.cwd.clone().unwrap_or_default();
        let verdict = self.gate.verdict_prompt(ps, Path::new(&cwd));
        let decision = person_decision(ps, &verdict, keys);
        let (kind, never) = match verdict {
            Verdict::Kinds(k) => (k, None),
            Verdict::Literal { key, .. } => (vec![key], None),
            Verdict::Never(n) => (vec![], Some(n.as_str().to_string())),
        };
        self.gate.audit(&Line {
            ts: audit::now_ms(),
            via: audit::via::ANSWER.into(),
            who: audit::who::PERSON.into(),
            device: by,
            target: Some(term_of(st)),
            kind,
            never,
            text: ps.ask.as_ref().map(|a| a.text.clone()).or(ps.msg.clone()),
            decision: decision.into(),
            host: Some(self.host_related(None, st)),
            ..Default::default()
        });
    }

    /// Gate three (§4.6): the new terminal `st` was opened to run `line`. None when it may run it (the caller goes on to
    /// type it); else the answer, once the card on the new terminal has one or `hold` ran out.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn open_gated(
        &self,
        who: Option<Asker<'_>>,
        st: &Status,
        line: &str,
        cwd: &str,
        key: &str,
        hold: Option<u64>,
        note: Option<&str>,
        mut gone: Pin<&mut impl Future<Output = ()>>,
    ) -> Option<Value> {
        if !self.opts.gates {
            return None;
        }
        let (caller, here, caller_name, host) = self.asker(who).await;
        let (verdict, sandboxed) = self.gate.verdict_crew(line, Path::new(cwd));
        let trust = self.gate.trust();
        // In an external round (external-risk card spec §6) nothing is let through.
        let external = self.in_external_round(who).await;
        if !external && crate::gate::decide_line(&verdict, &trust, host, sandboxed) == Decision::Open {
            let who = Who { caller: &caller, here, name: &caller_name };
            self.audit_open(audit::via::OPEN, who, st, &verdict, &trust, line, None);
            return None;
        }
        // At its first prompt, so that what it is asked to run is all that will be typed there.
        let mut skips = super::Skips::default();
        let at = match self.at_prompt(st, gone.as_mut(), &mut skips).await {
            Ok(at) => at,
            Err(e) => return Some(self.given_up(st, &e, &skips).await),
        };
        let mut card = Card {
            seq: at.st().map_or(0, |s| s.seq) + 1,
            target: Term { id: pty_id(&at), name: at.name.clone(), cwd: at.cwd.clone().or(Some(cwd.into())) },
            caller,
            caller_here: here,
            caller_name,
            caller_host: host,
            text: line.into(),
            enter: true,
            keys: vec![],
            verdict,
            note: note.map(|n| n.chars().take(gate::NOTE_MAX).collect()),
            st_seq: at.st().map(|s| s.seq),
            input: at.input,
            since: now(),
            open: Some(key.into()),
            result: None,
            told: false,
            window: None,
            wid: 0,
            head: Default::default(),
            ask: None,
            external,
            restart: false,
        };
        card.reword();
        let id = card.target.id.clone();
        let wid = self.gate.put(card);
        self.show_card(&at).await;
        self.rescan.send_modify(|g| *g += 1);
        Some(self.open_result(&id, wid, hold, gone).await)
    }

    /// The gate of a kept terminal opened again (kept-restart spec §6): what it ran, `line` in `cwd`, runs again only as `open` would
    /// have let it run: let through by `trust.json` as the Host's (`host`: the Host marked it to stay) or not, true, and audited
    /// `via: restart`; else a card waits on `st` for a person, at its first prompt, and false. That card is answered as any; nothing
    /// ends the terminal when it comes to nothing, as it would one an `open` opened. True with the gates off.
    pub(super) async fn restart_gated(&self, st: &Status, line: &str, cwd: &Path, host: bool) -> Result<bool, String> {
        if !self.opts.gates {
            return Ok(true);
        }
        let (verdict, sandboxed) = self.gate.verdict_crew(line, cwd);
        let trust = self.gate.trust();
        if crate::gate::decide_line(&verdict, &trust, host, sandboxed) == Decision::Open {
            let who = Who { caller: &None, here: false, name: RESTARTER };
            self.audit_open_as(audit::via::RESTART, who, st, &verdict, &trust, line, None, host);
            return Ok(true);
        }
        let gone = std::future::pending::<()>();
        tokio::pin!(gone);
        let at = self.at_prompt(st, gone.as_mut(), &mut super::Skips::default()).await?;
        let mut card = Card {
            seq: at.st().map_or(0, |s| s.seq) + 1,
            target: Term { id: pty_id(&at), name: at.name.clone(), cwd: at.cwd.clone().or_else(|| Some(cwd.to_string_lossy().into_owned())) },
            caller: None,
            caller_here: false,
            caller_name: RESTARTER.into(),
            caller_host: host,
            text: line.into(),
            enter: true,
            keys: vec![],
            verdict,
            note: Some(if self.is_adopted(&pty_id(st)) { RESTART_NOTE_ADOPTED } else { RESTART_NOTE }.into()),
            st_seq: at.st().map(|s| s.seq),
            input: at.input,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            head: Default::default(),
            ask: None,
            external: false,
            restart: true,
        };
        card.reword();
        self.gate.put(card);
        self.show_card(&at).await;
        self.rescan.send_modify(|g| *g += 1);
        Ok(false)
    }

    /// What came of the card `wid` on the terminal an `open` opened, as `open` answers it.
    pub(super) async fn open_result(&self, target: &str, wid: u64, hold: Option<u64>, gone: Pin<&mut impl Future<Output = ()>>) -> Value {
        let mut v = self.wait_card(target, wid, hold, gone).await;
        if v["ok"] == true {
            if let Some(o) = v.as_object_mut() {
                o.remove("seq");
            }
        }
        v
    }

    /// The new terminal `st` once its shell is at its first prompt.
    async fn at_prompt(
        &self,
        st: &Status,
        mut gone: Pin<&mut impl Future<Output = ()>>,
        skips: &mut super::Skips,
    ) -> Result<Status, String> {
        let (path, token) = self.reach(st)?;
        let end = tokio::time::Instant::now() + self.opts.prompt_wait;
        loop {
            let now = tokio::select! {
                biased;
                _ = &mut gone => return Err(ASKER_GONE.into()),
                now = local::status(&path, &token) => now,
            };
            match now {
                Ok(s) if s.prompt() == Some(true) => return Ok(s),
                Err(Probe::Gone) => return Err(code::GONE.into()),
                Ok(s) if s.unhooked => self.skip_ask(st, &path, &token, skips).await,
                _ => {}
            }
            if tokio::time::Instant::now() >= end {
                return Err(code::NO_PROMPT.into());
            }
            tokio::time::sleep(PROMPT_EVERY).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(shell: Option<bool>, prompt: Option<bool>, ps: bool) -> Status {
        let mut v = json!({"v": 3, "name": "t", "command": "zsh", "cols": 80, "rows": 24, "activity": 0, "viewers": 0, "pid": 1});
        if let Some(s) = shell {
            v["shell"] = json!(s);
        }
        v["fg"] = json!(if shell == Some(true) { "zsh" } else { "vim" });
        if ps {
            v["ps"] = json!({"state": "idle", "seq": 1});
        }
        let mut s: Status = serde_json::from_value(v).unwrap();
        s.prompt = prompt;
        s
    }

    #[test]
    fn only_a_person_turns_dsh_tuis_checks_off() {
        let mut dsh = st(Some(false), None, true);
        dsh.fg = Some("/opt/homebrew/Cellar/dsh-tui/0.3.0-rc.3-20261217.1/libexec/dsh-tui".into());
        assert!(dsh_allows_all(&dsh, &text("/permission danger-full-access", true, &[])));
        assert!(dsh_allows_all(&dsh, &text("  /permission   danger-full-access ", false, &["Enter"])));
        assert!(!dsh_allows_all(&dsh, &text("/permission workspace-write", true, &[])));
        assert!(!dsh_allows_all(&dsh, &text("explain danger-full-access", true, &[])));
        // The same words to another program are only words.
        let other = st(Some(false), None, true);
        assert!(!dsh_allows_all(&other, &text("/permission danger-full-access", true, &[])));
    }

    fn text(t: &str, enter: bool, keys: &[&str]) -> Text {
        Text { text: t.into(), enter, keys: keys.iter().map(|k| k.to_string()).collect(), answer: None, seq: None, hold: None, note: None, quiet_ms: None, allow_once: false, deny: false, external: false }
    }

    fn ps(app: &str, ask: bool) -> crate::pty::ps::Ps {
        let mut v = json!({"state": "blocked", "kind": "permission", "app": app, "seq": 3});
        if ask {
            v["ask"] = json!({"kind": "command", "text": "ls", "whole": true});
        }
        serde_json::from_value(v).unwrap()
    }

    fn keys(k: &[&str]) -> Vec<String> {
        k.iter().map(|k| k.to_string()).collect()
    }

    fn kinds(k: &[&str]) -> Verdict {
        Verdict::Kinds(keys(k))
    }

    #[test]
    fn allow_keys_count() {
        let (cc, bash) = (ps("claude-code", false), kinds(&["cargo test"]));
        assert_eq!(person_decision(&cc, &bash, &keys(&["1"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&cc, &bash, &keys(&["Esc"])), audit::decision::DENIED);
        let dir = kinds(&["trust-dir"]);
        assert_eq!(person_decision(&cc, &dir, &keys(&["Down", "Enter"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&cc, &dir, &keys(&["Esc"])), audit::decision::DENIED);
        let oc = ps("opencode", true);
        assert_eq!(person_decision(&oc, &bash, &keys(&[OPENCODE_ALLOW])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&oc, &bash, &keys(&[OPENCODE_REJECT])), audit::decision::DENIED);
        let cx = ps("codex", true);
        assert_eq!(person_decision(&cx, &bash, &keys(&["y"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&cx, &bash, &keys(&["Esc"])), audit::decision::DENIED);
        let ag = ps("antigravity", false);
        assert_eq!(person_decision(&ag, &bash, &keys(&["1"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&ag, &bash, &keys(&["Esc"])), audit::decision::DENIED);
        assert_eq!(person_decision(&ag, &dir, &keys(&["Enter"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&ag, &dir, &keys(&["Esc"])), audit::decision::DENIED);
        let mut ag_edit = ps("antigravity", false);
        ag_edit.msg = Some("Approve Edit: Write: /w/p/a.rs".into());
        assert_eq!(person_decision(&ag_edit, &kinds(&["write-in-dir"]), &keys(&["1"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&ag_edit, &kinds(&["write-in-dir"]), &keys(&["2"])), audit::decision::DENIED);
        // Gemini CLI: `1. Allow once` by its digit (Enter may be on "for all future sessions"); Esc refuses.
        let gm = ps(crate::pty::ps::GEMINI, true);
        assert_eq!(person_decision(&gm, &bash, &keys(&["1"])), audit::decision::ALLOWED_ONCE);
        assert_eq!(person_decision(&gm, &bash, &keys(&["Esc"])), audit::decision::DENIED);
    }

    #[test]
    fn other_keys_stay_answered() {
        let (cc, bash) = (ps("claude-code", false), kinds(&["cargo test"]));
        for k in [&["2"][..], &["Enter"], &[], &["1", "Enter"]] {
            assert_eq!(person_decision(&cc, &bash, &keys(k)), audit::decision::ANSWERED, "{k:?}");
        }
        assert_eq!(person_decision(&cc, &kinds(&["trust-dir"]), &keys(&["1"])), audit::decision::ANSWERED, "not its keys");
        assert_eq!(person_decision(&ps("codex", false), &bash, &keys(&["y"])), audit::decision::ANSWERED, "nothing read");
        assert_eq!(person_decision(&ps("opencode", true), &bash, &keys(&["Esc"])), audit::decision::ANSWERED);
        assert_eq!(person_decision(&ps("agy", false), &bash, &keys(&["1"])), audit::decision::ANSWERED, "no keys known");
        // Gemini CLI's box: only a command read whole is allowed by its digit.
        let gemini = |ask: serde_json::Value| {
            let mut p = ps(crate::pty::ps::GEMINI, false);
            p.ask = serde_json::from_value(ask).unwrap();
            p
        };
        assert_eq!(person_decision(&gemini(json!(null)), &bash, &keys(&["1"])), audit::decision::ANSWERED, "nothing read");
        for ask in [json!({"kind": "edit", "text": "Writing to a.txt", "whole": false}), json!({"kind": "command", "text": "touch a b", "whole": false})] {
            assert_eq!(person_decision(&gemini(ask.clone()), &bash, &keys(&["1"])), audit::decision::ANSWERED, "{ask}");
        }
        for k in [&["2"][..], &["Enter"]] {
            assert_eq!(person_decision(&ps(crate::pty::ps::GEMINI, true), &bash, &keys(k)), audit::decision::ANSWERED, "{k:?}: for longer than once");
        }
    }

    /// Antigravity's CLI, started as `agy`, is in front as `antigravity` on some installs (one-host-terminal spec).
    #[test]
    fn agy_in_front_by_another_name_is_an_agent() {
        for fg in ["antigravity", "/opt/a/antigravity-cli", "AGY"] {
            let mut ag = st(Some(false), None, false);
            ag.fg = Some(fg.into());
            assert_eq!(agent_in_front(&ag), Some("agy"), "{fg}");
        }
        let mut other = st(Some(false), None, false);
        other.fg = Some("strategy".into());
        assert_eq!(agent_in_front(&other), None);
    }

    #[test]
    fn what_is_ahead_row_by_row() {
        let cmd = text("ls", true, &[]);
        assert_eq!(ahead(&st(Some(false), None, true), &cmd), Ahead::Pass, "a program that reports");
        assert_eq!(ahead(&st(Some(false), None, false), &cmd), Ahead::Literal, "a program that does not");
        assert_eq!(ahead(&st(Some(true), Some(true), false), &cmd), Ahead::Command);
        assert_eq!(ahead(&st(Some(true), Some(true), true), &cmd), Ahead::Command, "a status left behind counts for nothing");
        assert_eq!(ahead(&st(Some(true), Some(true), false), &text("", false, &["Ctrl-C"])), Ahead::Pass);
        assert_eq!(ahead(&st(Some(true), Some(true), false), &text("ls", false, &[])), Ahead::Literal, "no Enter");
        assert_eq!(ahead(&st(Some(true), Some(true), false), &text("ls", true, &["Tab"])), Ahead::Literal);
        assert_eq!(ahead(&st(Some(true), Some(false), false), &cmd), Ahead::Typed);
        assert_eq!(ahead(&st(Some(true), None, false), &cmd), Ahead::Literal, "no hook");
        // Its startup files still run (term-commands spec §15.5): what is on its line is not known, and stays refused; a no to
        // their question only skips it, and goes through the holder.
        let mut starting = st(Some(true), Some(false), false);
        starting.unhooked = true;
        assert_eq!(ahead(&starting, &cmd), Ahead::Typed);
        assert_eq!(ahead(&starting, &text("n", true, &[])), Ahead::Typed, "no question on the screen");
        starting.start_ask = true;
        for no in [text("n", true, &[]), text("N", false, &[]), text(" no ", true, &[])] {
            assert_eq!(ahead(&starting, &no), Ahead::Pass, "{no:?}");
            assert!(start_no(&starting, &no), "{no:?}");
        }
        for not in [text("y", true, &[]), text("n", false, &["Enter"]), text("ls", true, &[]), text("nope", true, &[])] {
            assert_eq!(ahead(&starting, &not), Ahead::Typed, "{not:?}");
            assert!(!start_no(&starting, &not), "{not:?}");
        }
        // A program in front, or one that reports: not the shell's question.
        let mut prog = starting.clone();
        prog.fg = Some("python3".into());
        assert!(!start_no(&prog, &text("n", true, &[])));
        let mut reports = st(Some(true), Some(false), true);
        (reports.unhooked, reports.start_ask) = (true, true);
        assert!(!start_no(&reports, &text("n", true, &[])));
        // `rapp-term run -- claude`: the program it started is in front, and is no shell.
        let mut run = st(Some(true), None, true);
        run.fg = Some("claude".into());
        assert_eq!(ahead(&run, &cmd), Ahead::Pass);
        run.ps = None;
        assert_eq!(ahead(&run, &cmd), Ahead::Literal);
        assert_eq!(agent_in_front(&run), Some("claude"));
        let mut ag = st(Some(false), None, false);
        ag.fg = Some("/Users/u/.local/bin/agy".into());
        assert_eq!(agent_in_front(&ag), Some("agy"));
        let mut py = st(Some(false), None, false);
        py.fg = Some("python3".into());
        assert_eq!(agent_in_front(&py), None);
        let mut sh = st(Some(true), Some(true), false);
        sh.fg = Some("zsh".into());
        assert_eq!(agent_in_front(&sh), None);
    }

    fn waiting_card(target: &str) -> Card {
        Card {
            seq: 1,
            target: Term { id: target.into(), name: "t".into(), cwd: None },
            caller: Some(Caller { dev: "1".into(), term: "term:pty:host".into() }),
            caller_here: true,
            caller_name: "host".into(),
            caller_host: true,
            text: "touch x".into(),
            enter: true,
            keys: vec![],
            verdict: kinds(&["touch"]),
            note: None,
            // As the terminal of [`window_st`] is: no `st`.
            st_seq: None,
            input: 0,
            since: now(),
            open: None,
            result: None,
            told: false,
            window: None,
            wid: 0,
            head: Default::default(),
            ask: None,
            external: false,
            restart: false,
        }
    }

    /// [`waiting_card`] from a caller on another device: a whole scan without the caller voids nothing.
    fn far_card(target: &str) -> Card {
        Card { caller_here: false, ..waiting_card(target) }
    }

    /// A window's status with `answer`.
    fn window_st(name: &str, answer: Option<(u64, bool)>) -> Status {
        let mut v = json!({"v": 3, "name": name, "key": name, "command": "zsh", "cols": 200, "rows": 24, "activity": 0, "viewers": 0, "pid": 1, "tty": "/dev/ttys001"});
        if let Some((seq, allow)) = answer {
            v["answer"] = json!({"seq": seq, "allow": allow});
        }
        serde_json::from_value(v).unwrap()
    }

    /// n typed in the target's own window that shows a card is a person's no, with nothing said; an answer by another
    /// number, from another window (the caller's), or from a holder under another one leaves it waiting. (y, which sends to
    /// a live terminal, is in `tests/serve.rs`.)
    #[tokio::test]
    async fn a_window_answer_settles_its_card_as_a_persons_reply() {
        let dir = tempfile::tempdir().unwrap();
        let w = Worker::new("t".into(), crate::serve::ServeOpts::new(dir.path().join("term.json")), tokio::sync::mpsc::unbounded_channel().0);
        let t = "term:pty:a";
        w.gate.put(waiting_card(t));
        let wid = w.gate.card(t).unwrap().wid;
        // Partial: other terminals are not in the scan, and that voids nothing.
        w.sweep_cards(&[window_st("a", Some((wid + 1, false)))], true).await;
        assert!(w.gate.waiting(t).is_some(), "another number");
        w.sweep_cards(&[window_st("host", Some((wid, false)))], true).await;
        assert!(w.gate.waiting(t).is_some(), "the caller's window");
        let mut nested = window_st("a", Some((wid, false)));
        nested.nested = true;
        w.sweep_cards(&[nested], true).await;
        assert!(w.gate.waiting(t).is_some(), "a holder under another one");
        w.sweep_cards(&[window_st("a", Some((wid, false)))], true).await;
        assert_eq!(w.gate.card(t).unwrap().result.map(|r| r.0), Some(Outcome::Denied(None)));
    }

    /// A window's answer is to the card it was shown with: once that card settled and another of the same seq was put on
    /// the same target, the old answer answers nothing.
    #[tokio::test]
    async fn a_window_answer_to_a_settled_card_answers_not_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let w = Worker::new("t".into(), crate::serve::ServeOpts::new(dir.path().join("term.json")), tokio::sync::mpsc::unbounded_channel().0);
        let t = "term:pty:a";
        w.gate.put(waiting_card(t));
        let old = w.gate.card(t).unwrap().wid;
        w.gate.settle(t, Outcome::Void);
        w.gate.put(waiting_card(t));
        let new = w.gate.card(t).unwrap().wid;
        assert_eq!(w.answer_card_at(t, None, Some(old), &[gate::DENY.into()], None, None, Some(audit::at::WINDOW)).await, json!({"error": code::CHANGED}));
        assert!(w.gate.waiting(t).is_some(), "the new card still waits");
        assert_eq!(w.answer_card_at(t, None, Some(new), &[gate::DENY.into()], None, None, Some(audit::at::WINDOW)).await, json!({"ok": true}));
        assert_eq!(w.gate.card(t).unwrap().result.map(|r| r.0), Some(Outcome::Denied(None)));
    }

    /// A command waits on its own card: another one put on the same terminal meanwhile is void to it, whatever comes of it.
    #[tokio::test]
    async fn a_waiter_is_never_told_yes_for_a_card_not_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let w = Worker::new("t".into(), crate::serve::ServeOpts::new(dir.path().join("term.json")), tokio::sync::mpsc::unbounded_channel().0);
        let t = "term:pty:a";
        let mine = w.gate.put(waiting_card(t));
        w.gate.put(waiting_card(t));
        assert!(w.gate.settle(t, Outcome::Allowed).is_some());
        let v = w.wait_card(t, mine, Some(1), std::pin::pin!(std::future::pending::<()>())).await;
        assert_eq!((&v["error"], &v["why"]), (&json!(gate::code::DENIED), &json!("void")), "{v}");
        assert!(!w.gate.card(t).unwrap().told, "the other card's yes is still to be told to its own command");
        // Its own card, allowed: yes.
        let own = w.gate.put(waiting_card(t));
        w.gate.settle(t, Outcome::Allowed);
        assert_eq!(w.wait_card(t, own, Some(1), std::pin::pin!(std::future::pending::<()>())).await["ok"], true);
    }

    /// A holder of a pid no process has, at `dir`, that answers every `card` and keeps what it was sent.
    type Got = std::sync::Arc<std::sync::Mutex<Vec<Option<WindowCard>>>>;

    async fn fake_holder(dir: &std::path::Path, pid: u32) -> Got {
        use tokio::io::{AsyncWriteExt, BufReader};
        crate::pty::local::ensure_dirs(dir).unwrap();
        let token = crate::pty::local::token(dir).unwrap();
        let (l, _) = crate::pty::local::listen(dir, pid).await.unwrap();
        let got: Got = Default::default();
        let kept = got.clone();
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (r, mut w) = s.into_split();
                let head = crate::pty::local::read_head(&mut BufReader::new(r), &token).await.unwrap();
                assert_eq!(head.op, "card");
                kept.lock().unwrap().push(head.card);
                w.write_all(b"{\"ok\":true}\n").await.unwrap();
            }
        });
        got
    }

    /// Every sweep brings each window to what it is to show: a card waiting on its own terminal is sent again and again
    /// (the holder lets go of one not sent), and a window still showing one that is no longer to be shown is sent none,
    /// whether the clear was missed or an earlier serve sent it. A holder under another one is sent nothing.
    #[tokio::test]
    async fn the_sweep_puts_every_window_right() {
        #[cfg(unix)]
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = tempfile::tempdir().unwrap();
        let opts = || crate::serve::ServeOpts::new(dir.path().join("term.json"));
        let w = Worker::new("t".into(), opts(), tokio::sync::mpsc::unbounded_channel().0);
        // No process has it: no holder above it either.
        let pid = 0x7fff_fff0;
        let got = fake_holder(&w.opts.pty_dir, pid).await;
        let mut st = window_st("a", None);
        st.pid = pid;
        let t = pty_id(&st);
        let sent = || std::mem::take(&mut *got.lock().unwrap());
        // Nothing waits, nothing shown: nothing is sent.
        w.sweep_cards(std::slice::from_ref(&st), false).await;
        assert_eq!(sent(), []);
        w.gate.put(far_card(&t));
        let wid = w.gate.card(&t).unwrap().wid;
        w.sweep_cards(std::slice::from_ref(&st), false).await;
        w.sweep_cards(std::slice::from_ref(&st), false).await;
        let shown = sent();
        assert_eq!(shown.len(), 2, "sent at every sweep: {shown:?}");
        assert!(shown.iter().all(|c| c.as_ref().is_some_and(|c| c.seq == wid && c.line.contains("touch x") && !c.deny_only)), "{shown:?}");
        assert_eq!(w.gate.card(&t).unwrap().window, Some(pid));
        // Settled with no word to the window (a clear that was missed): the next sweep sends none, once.
        w.gate.settle(&t, Outcome::Void);
        st.shown = Some(wid);
        w.sweep_cards(std::slice::from_ref(&st), false).await;
        assert_eq!(sent(), [None]);
        st.shown = None;
        w.sweep_cards(std::slice::from_ref(&st), false).await;
        assert_eq!(sent(), []);
        // A serve that never sent it: the holder still shows a card of an earlier one.
        let fresh = Worker::new("t".into(), opts(), tokio::sync::mpsc::unbounded_channel().0);
        st.shown = Some(12);
        fresh.sweep_cards(std::slice::from_ref(&st), true).await;
        assert_eq!(sent(), [None]);
        // A narrow window: the line says to read the command elsewhere, and n alone answers.
        st.shown = None;
        st.cols = 20;
        fresh.gate.put(far_card(&t));
        fresh.sweep_cards(std::slice::from_ref(&st), false).await;
        let narrow = sent();
        assert!(matches!(narrow.as_slice(), [Some(c)] if c.deny_only && !c.line.contains("touch x")), "{narrow:?}");
        // Under another holder: its window is sent nothing but none.
        st.nested = true;
        st.shown = None;
        fresh.sweep_cards(std::slice::from_ref(&st), false).await;
        assert_eq!(sent(), [None]);
        fresh.sweep_cards(std::slice::from_ref(&st), false).await;
        assert_eq!(sent(), []);
    }

    /// The card is shown at once in its target's own window when put, and taken from there at once when it settles.
    #[tokio::test]
    async fn a_card_is_shown_when_put_and_taken_away_when_settled() {
        #[cfg(unix)]
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = tempfile::tempdir().unwrap();
        let w = Worker::new("t".into(), crate::serve::ServeOpts::new(dir.path().join("term.json")), tokio::sync::mpsc::unbounded_channel().0);
        let pid = 0x7fff_fff1;
        let got = fake_holder(&w.opts.pty_dir, pid).await;
        let mut st = window_st("a", None);
        st.pid = pid;
        let t = pty_id(&st);
        w.gate.put(waiting_card(&t));
        w.show_card(&st).await;
        assert_eq!(got.lock().unwrap().iter().map(|c| c.as_ref().map(|c| c.seq)).collect::<Vec<_>>(), [Some(w.gate.card(&t).unwrap().wid)]);
        let card = w.gate.settle(&t, Outcome::Void).unwrap();
        w.settled(&card, &Outcome::Void, None, None).await;
        assert_eq!(got.lock().unwrap().last(), Some(&None));
        assert!(!w.gate.any_lit());
    }
}
