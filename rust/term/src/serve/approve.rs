//! 审批分档 in serve (approve-tier spec §3.6, §3.7, §3.9): a person lets an AI tool's question through for the rest of its
//! session, or in its project, with one of the keys [`ALLOW_SESSION`], [`ALLOW_PROJECT`]; from then on the rules of
//! `approve.json` answer the questions of the same kinds, as a person's 「允许一次」 would. What is always asked is never
//! let through this way ([`crate::gate::tier::kinds`]).

use super::gate::Gate;
use super::{lock, pty_id, Worker};
use crate::gate::tier::{self, Here};
use crate::list::TermRow;
use crate::pty::local::{self, Status};
use rapp_net::approve::{self, scope, Rule};
use rapp_net::audit::{self, Line, Term};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The keys of a person's reply that let a question through, and the same kind from then on: never sent to a terminal.
pub const ALLOW_SESSION: &str = "Rapp-Allow-Session";
pub const ALLOW_PROJECT: &str = "Rapp-Allow-Project";
/// The answer to one of them for a question that may only be let through once (spec §3.2).
pub const ALWAYS_ASK: &str = "always ask";

/// The scope `keys` ask for, when they are one of the two keys.
pub fn tier_key(keys: &[String]) -> Option<&'static str> {
    match keys {
        [k] if k == ALLOW_SESSION => Some(scope::SESSION),
        [k] if k == ALLOW_PROJECT => Some(scope::PROJECT),
        _ => None,
    }
}

pub fn is_tier_key(keys: &[String]) -> bool {
    tier_key(keys).is_some()
}

/// What a row says of a question that may be let through beyond once (spec §3.9).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tier {
    /// The project's name, for 「在 <name> 里都允许」; none where only the session may be (the Host Agent terminal, a
    /// terminal at `/`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// The questions answered by a rule, by terminal and `ps.seq`: each only once.
pub type Answered = Mutex<HashSet<(String, u64)>>;

/// A question that may be let through beyond once, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tierable {
    pub kinds: Vec<String>,
    /// Its project's directory.
    pub project: PathBuf,
    /// The keys that allow it once.
    pub keys: Vec<String>,
    /// The AI tool (`ps.app`).
    pub app: String,
    /// The question's `ps.seq`.
    pub seq: u64,
    /// Its text, for the record: the box read off the screen, or the program's message.
    pub text: Option<String>,
}

/// What `st` asks, when it may be let through beyond once: a permission question of an AI tool whose 「允许一次」 is known,
/// in a directory, that is no part of the floor (spec §3.2). Whether the terminal is marked or has a card of rapp on it is
/// the caller's.
pub(crate) fn tierable(gate: &Gate, st: &Status) -> Option<Tierable> {
    gate.root()?;
    let ps = st.ps.as_ref()?;
    if st.st()?.state != "blocked" || ps.state != "blocked" || matches!(ps.kind.as_deref(), Some("question" | "auth")) {
        return None;
    }
    let app = ps.app.clone().filter(|a| a != "rapp")?;
    let cwd = st.cwd.as_deref().map(Path::new).filter(|c| c.is_absolute())?;
    let verdict = gate.verdict_prompt(ps, cwd);
    let keys = super::commands::allow_keys(ps, &verdict)?;
    let kinds = tier::kinds(&verdict, ps.msg.as_deref(), ps.ask.as_ref())?;
    let text = ps.ask.as_ref().map(|a| a.text.clone()).or(ps.msg.clone());
    Some(Tierable { kinds, project: tier::project_dir(cwd), keys, app, seq: ps.seq, text })
}

/// Puts `tier` on the rows that may be let through beyond once: after the marks and the cards are on them.
pub(crate) fn mark_tiers(rows: &mut [TermRow], statuses: &[Status], gate: &Gate) {
    for r in rows {
        if r.risk || r.external_round || r.card.is_some() {
            continue;
        }
        let Some(st) = statuses.iter().find(|s| pty_id(s) == r.id) else { continue };
        if let Some(t) = tierable(gate, st) {
            let name = t.project.file_name().map(|n| n.to_string_lossy().into_owned());
            r.tier = Some(Tier { project: name.filter(|_| !r.host_agent) });
        }
    }
}

/// Whether the session rule `r` is over (spec §3.3): its terminal is gone (in a whole scan), was opened again, runs
/// another tool or none, or its own shell is back at its prompt.
pub(crate) fn session_over(r: &Rule, live: &[Status], partial: bool) -> bool {
    if !r.is_session() {
        return false;
    }
    match live.iter().find(|s| Some(pty_id(s).as_str()) == r.term.as_deref()) {
        None => !partial,
        Some(s) => Some(s.pid) != r.holder || s.ps.as_ref().and_then(|p| p.app.as_deref()) != r.app.as_deref() || s.prompt() == Some(true),
    }
}

impl Worker {
    /// What `st` asks, when it may be let through beyond once here: not in a terminal marked 外部风险 or in an external
    /// round, nor under a card of rapp, and only with the gates on.
    fn tierable_here(&self, st: &Status) -> Option<Tierable> {
        let id = pty_id(st);
        if !self.opts.gates || self.is_risk(&id) || super::risk::in_round(&self.rounds, &id) || self.gate.waiting(&id).is_some() {
            return None;
        }
        tierable(&self.gate, st)
    }

    /// The rules of `approve.json`; none with the gates off.
    pub(crate) fn approve_rules(&self) -> Vec<Rule> {
        match (self.opts.gates, self.gate.root()) {
            (true, Some(root)) => approve::load(root).0,
            _ => Vec::new(),
        }
    }

    /// Types `keys` into `st` as the answer to its question at `seq`, without a view: refused once it moved on.
    async fn answer_with(&self, st: &Status, seq: u64, keys: &[String]) -> Result<(), String> {
        if st.key.is_none() || !st.reply {
            return Err(super::OLD_RUN_REPLY.into());
        }
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| super::NO_TEXT_TERMINAL)?;
        let token = local::token(&self.opts.pty_dir).map_err(|_| super::TERM_BUSY)?;
        match local::reply(&path, &token, &json!({ "seq": seq, "keys": keys })).await {
            Ok(()) => Ok(()),
            Err(local::Probe::Refused(e)) => Err(e),
            Err(local::Probe::Gone) => Err(super::NO_TEXT_TERMINAL.into()),
            Err(_) => Err(super::TERM_BUSY.into()),
        }
    }

    /// A person's `ALLOW_SESSION` or `ALLOW_PROJECT` to `term`'s question at `seq` (spec §3.6).
    pub(crate) async fn allow_tier(&self, term: &str, seq: Option<u64>, keys: &[String], by: Option<String>) -> Value {
        let Some(scope) = tier_key(keys) else { return json!({ "error": "unknown key" }) };
        let name = crate::id::TermId::parse(term).ok().filter(|id| id.backend == super::PTY && id.host.is_none()).map(|id| id.name);
        let Some(name) = name else { return json!({ "error": super::BAD_ID }) };
        match self.find_pty(&name).await {
            Ok(st) => self.allow_tier_of(&st, seq, scope, by).await,
            Err(e) => json!({ "error": e }),
        }
    }

    /// [`Self::allow_tier`] for `st` as it is now.
    pub(crate) async fn allow_tier_of(&self, st: &Status, seq: Option<u64>, scope: &str, by: Option<String>) -> Value {
        let Some(t) = self.tierable_here(st) else {
            return json!({ "error": if super::commands::answers_permission(st, seq) { ALWAYS_ASK } else { super::commands::code::CHANGED } });
        };
        if seq != Some(t.seq) {
            return json!({ "error": super::commands::code::CHANGED });
        }
        let host = self.is_host(st);
        if scope == scope::PROJECT && host {
            return json!({ "error": ALWAYS_ASK });
        }
        if let Err(e) = self.answer_with(st, t.seq, &t.keys).await {
            return json!({ "error": e });
        }
        let id = pty_id(st);
        let (project, now, device) = (t.project.to_string_lossy().into_owned(), audit::now_ms() / 1000, by.clone().unwrap_or_default());
        let rules: Vec<Rule> = t
            .kinds
            .iter()
            .map(|k| match scope {
                scope::SESSION => Rule::session(&id, &st.name, st.pid, &t.app, &project, k, now, &device, t.text.clone()),
                _ => Rule::project(&project, k, now, &device, t.text.clone()),
            })
            .collect();
        if let Some(root) = self.gate.root() {
            if let Err(e) = approve::add(root, rules) {
                eprintln!("{{\"ev\":\"approve_failed\",\"err\":{}}}", json!(e.to_string()));
            }
        }
        let decision = if scope == scope::SESSION { audit::decision::ALLOWED_SESSION } else { audit::decision::ALLOWED_PROJECT };
        self.gate.audit(&line(st, &t, audit::who::PERSON, decision, by, vec![], host));
        json!({ "ok": true })
    }

    /// One round of the rules (spec §3.7) over the terminals `live` (`partial`: some did not answer): the sessions that
    /// ended lose their rules, and every question the rules cover is answered once.
    pub(crate) async fn approve_round(&self, live: &[Status], partial: bool, mut rules: Vec<Rule>) {
        let Some(root) = self.gate.root().map(Path::to_path_buf) else { return };
        if rules.iter().any(|r| session_over(r, live, partial)) {
            if let Ok(gone) = approve::remove(&root, |r| session_over(r, live, partial)) {
                rules.retain(|r| !gone.iter().any(|g| g.id == r.id));
            }
        }
        {
            // What was answered and is still asked at that number stays answered; the rest is forgotten.
            let mut done = lock(&self.approved);
            done.retain(|(id, seq)| match live.iter().find(|s| pty_id(s) == *id) {
                Some(s) => s.ps.as_ref().is_some_and(|p| p.seq == *seq),
                None => partial,
            });
        }
        if rules.is_empty() {
            return;
        }
        for st in live {
            let Some(t) = self.tierable_here(st) else { continue };
            let id = pty_id(st);
            let host = self.is_host(st);
            let project = t.project.to_string_lossy().into_owned();
            let here = Here { term: &id, holder: st.pid, app: &t.app, project: &project, host };
            let Some(used) = tier::covered(&t.kinds, &rules, &here) else { continue };
            if !lock(&self.approved).insert((id.clone(), t.seq)) {
                continue;
            }
            match self.answer_with(st, t.seq, &t.keys).await {
                Ok(()) => self.gate.audit(&line(st, &t, audit::who::RULE, audit::decision::ALLOWED_BY_RULE, None, used, host)),
                Err(e) => eprintln!("{{\"ev\":\"approve_answer_failed\",\"err\":{}}}", json!(e)),
            }
        }
    }
}

/// The audit line of a question `t` of `st` let through: by a person beyond once, or by the rules `by`.
fn line(st: &Status, t: &Tierable, who: &str, decision: &str, device: Option<String>, by: Vec<String>, host: bool) -> Line {
    Line {
        ts: audit::now_ms(),
        via: audit::via::ANSWER.into(),
        who: who.into(),
        device,
        target: Some(Term { id: pty_id(st), name: st.name.clone(), cwd: st.cwd.clone() }),
        kind: t.kinds.clone(),
        text: t.text.clone(),
        decision: decision.into(),
        by,
        host: Some(host),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::serve::ServeOpts;
    use std::sync::Arc;

    /// A holder of a pid no process has, at `dir`, that takes every `reply` and keeps what it was sent.
    type Got = Arc<Mutex<Vec<crate::pty::reply::Reply>>>;

    async fn fake_holder(dir: &Path, pid: u32) -> Got {
        use tokio::io::{AsyncWriteExt, BufReader};
        local::ensure_dirs(dir).unwrap();
        let token = local::token(dir).unwrap();
        let (l, _) = local::listen(dir, pid).await.unwrap();
        let got: Got = Default::default();
        let kept = got.clone();
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                let (r, mut w) = s.into_split();
                let head = local::read_head(&mut BufReader::new(r), &token).await.unwrap();
                assert_eq!(head.op, "reply");
                kept.lock().unwrap().push(head.reply.unwrap());
                w.write_all(b"{\"ok\":true}\n").await.unwrap();
            }
        });
        got
    }

    struct Rig {
        _dir: tempfile::TempDir,
        root: PathBuf,
        project: PathBuf,
        w: Worker,
    }

    fn rig() -> Rig {
        #[cfg(unix)]
        let dir = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let project = root.join("proj");
        std::fs::create_dir_all(project.join(".git")).unwrap();
        std::fs::create_dir_all(project.join("src")).unwrap();
        std::fs::create_dir_all(root.join("local")).unwrap();
        let w = Worker::new("t".into(), ServeOpts::new(root.join("local/term.json")), tokio::sync::mpsc::unbounded_channel().0);
        Rig { _dir: dir, root, project, w }
    }

    /// A terminal `name` of the holder `pid` in `cwd` whose Claude Code asks `msg` at `seq`.
    fn asking(name: &str, pid: u32, cwd: &Path, msg: &str, seq: u64) -> Status {
        let ps = json!({"state": "blocked", "kind": "permission", "app": "claude-code", "msg": msg, "since": 1, "seq": seq});
        let v = json!({"v": 3, "name": name, "key": name, "command": "claude", "cols": 100, "rows": 30, "activity": 0, "viewers": 0,
            "pid": pid, "reply": true, "say": true, "cwd": cwd.display().to_string(), "ps": ps, "st": {"state": "blocked", "seq": seq}});
        serde_json::from_value(v).unwrap()
    }

    fn sent(got: &Got) -> Vec<(Option<u64>, Vec<String>)> {
        std::mem::take(&mut *got.lock().unwrap()).into_iter().map(|r| (r.seq, r.keys)).collect()
    }

    fn audit_lines(root: &Path) -> Vec<Value> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(root.join("local/audit")).into_iter().flatten().flatten() {
            out.extend(std::fs::read_to_string(e.path()).unwrap().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()));
        }
        out.sort_by_key(|l| l["ts"].as_u64());
        out
    }

    const PID: u32 = 0x7fff_ffa0;

    #[test]
    fn the_two_keys_and_no_other() {
        assert_eq!(tier_key(&[ALLOW_SESSION.into()]), Some(scope::SESSION));
        assert_eq!(tier_key(&[ALLOW_PROJECT.into()]), Some(scope::PROJECT));
        assert_eq!(tier_key(&[ALLOW_PROJECT.into(), "Enter".into()]), None);
        assert_eq!(tier_key(&["1".into()]), None);
        assert!(!is_tier_key(&[super::super::gate::ALLOW.into()]));
    }

    #[tokio::test]
    async fn a_session_tier_answers_once_and_the_rule_answers_the_next_of_its_kind() {
        let r = rig();
        let got = fake_holder(&r.w.opts.pty_dir, PID).await;
        let st = asking("a", PID, &r.project.join("src"), "approve Bash: cargo test -p x", 4);
        // Another number: nothing sent, nothing written.
        assert_eq!(r.w.allow_tier_of(&st, Some(3), scope::SESSION, Some("phone".into())).await, json!({"error": "changed"}));
        assert!(sent(&got).is_empty());
        assert_eq!(r.w.allow_tier_of(&st, Some(4), scope::SESSION, Some("phone".into())).await, json!({"ok": true}));
        assert_eq!(sent(&got), [(Some(4), vec!["1".to_string()])], "Claude Code's 「允许一次」");
        let (rules, _) = approve::load(&r.root);
        assert_eq!(rules.len(), 1);
        let rule = &rules[0];
        let proj = r.project.display().to_string();
        assert_eq!((rule.scope.as_str(), rule.kind.as_str(), rule.term.as_deref(), rule.holder, rule.app.as_deref(), rule.project.as_str(), rule.device.as_str()),
            ("session", "cargo test", Some(pty_id(&st).as_str()), Some(PID), Some("claude-code"), proj.as_str(), "phone"));
        // The next question of the same kind: answered by the rule, once.
        let next = asking("a", PID, &r.project, "approve Bash: cargo test", 6);
        r.w.approve_round(std::slice::from_ref(&next), false, approve::load(&r.root).0).await;
        r.w.approve_round(std::slice::from_ref(&next), false, approve::load(&r.root).0).await;
        assert_eq!(sent(&got), [(Some(6), vec!["1".to_string()])]);
        // Another kind: not.
        let other = asking("a", PID, &r.project, "approve Bash: cargo build", 8);
        r.w.approve_round(std::slice::from_ref(&other), false, approve::load(&r.root).0).await;
        assert!(sent(&got).is_empty());
        let l = audit_lines(&r.root);
        let decided: Vec<(&str, &str)> = l.iter().map(|x| (x["who"].as_str().unwrap(), x["decision"].as_str().unwrap())).collect();
        assert_eq!(decided, [("person", "allowed_session"), ("rule", "allowed_by_rule")]);
        assert_eq!((&l[0]["device"], &l[0]["kind"], &l[0]["text"]), (&json!("phone"), &json!(["cargo test"]), &json!("approve Bash: cargo test -p x")));
        assert_eq!((&l[1]["by"], &l[1]["target"]["id"], &l[1]["host"]), (&json!([rule.id]), &json!(pty_id(&st)), &json!(false)));
    }

    #[tokio::test]
    async fn a_project_tier_reaches_every_terminal_of_the_project_but_the_hosts() {
        let r = rig();
        let (a, b, c, h) = (PID + 1, PID + 2, PID + 3, PID + 4);
        let (ga, gb, gc, gh) = (fake_holder(&r.w.opts.pty_dir, a).await, fake_holder(&r.w.opts.pty_dir, b).await, fake_holder(&r.w.opts.pty_dir, c).await, fake_holder(&r.w.opts.pty_dir, h).await);
        let edit = |name: &str, pid: u32, cwd: &Path, seq: u64| asking(name, pid, cwd, &format!("approve Edit: {}/src/x.rs", r.project.display()), seq);
        let sa = edit("a", a, &r.project, 2);
        assert_eq!(r.w.allow_tier_of(&sa, Some(2), scope::PROJECT, None).await, json!({"ok": true}));
        assert_eq!(sent(&ga).len(), 1);
        assert_eq!(approve::load(&r.root).0[0].kind, "write-in-dir");
        // Another terminal of the project, another tool's run even: answered. One of another directory: not.
        let elsewhere = r.root.join("other");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let sb = edit("b", b, &r.project.join("src"), 5);
        let sc = asking("c", c, &elsewhere, &format!("approve Edit: {}/y.rs", elsewhere.display()), 5);
        let sh = edit("h", h, &r.project, 5);
        r.w.host.lock().unwrap().replace(pty_id(&sh));
        r.w.approve_round(&[sb.clone(), sc, sh.clone()], false, approve::load(&r.root).0).await;
        assert_eq!(sent(&gb).len(), 1);
        assert!(sent(&gc).is_empty(), "another project");
        assert!(sent(&gh).is_empty(), "the Host's own is trust.json's");
        // The Host's terminal takes a session tier, not a project one.
        assert_eq!(r.w.allow_tier_of(&sh, Some(5), scope::PROJECT, None).await, json!({"error": "always ask"}));
        assert_eq!(r.w.allow_tier_of(&sh, Some(5), scope::SESSION, None).await, json!({"ok": true}));
        // A terminal marked 外部风险: nothing.
        r.w.set_risk(&pty_id(&sb), true);
        let sb2 = edit("b", b, &r.project, 9);
        r.w.approve_round(std::slice::from_ref(&sb2), false, approve::load(&r.root).0).await;
        assert!(sent(&gb).is_empty(), "marked 外部风险");
        assert_eq!(r.w.allow_tier_of(&sb2, Some(9), scope::SESSION, None).await, json!({"error": "always ask"}));
    }

    #[tokio::test]
    async fn the_floor_is_never_let_through() {
        let r = rig();
        let got = fake_holder(&r.w.opts.pty_dir, PID).await;
        for (i, msg) in ["approve Bash: git push origin main", "approve Bash: rm -rf /", "approve Bash: echo $(date)", "approve Bash: rm ./a", "trust this folder", "approve Bash: chmod +x a", "approve Bash: chown me a"].iter().enumerate() {
            let st = asking("a", PID, &r.project, msg, 10 + i as u64);
            for s in [scope::SESSION, scope::PROJECT] {
                assert_eq!(r.w.allow_tier_of(&st, Some(st.ps.as_ref().unwrap().seq), s, None).await, json!({"error": "always ask"}), "{msg}");
            }
        }
        assert!(sent(&got).is_empty());
        // A rule written into the file by hand lets none of it through either.
        let proj = r.project.display().to_string();
        approve::add(&r.root, vec![Rule::project(&proj, "git push", 1, "d", None), Rule::project(&proj, "rm", 1, "d", None), Rule::project(&proj, "chmod", 1, "d", None)]).unwrap();
        let push = asking("a", PID, &r.project, "approve Bash: git push origin main", 30);
        let rm = asking("a", PID, &r.project, "approve Bash: rm ./a", 31);
        let chmod = asking("a", PID, &r.project, "approve Bash: chmod +x a", 32);
        r.w.approve_round(&[push], false, approve::load(&r.root).0).await;
        r.w.approve_round(&[rm], false, approve::load(&r.root).0).await;
        r.w.approve_round(&[chmod], false, approve::load(&r.root).0).await;
        assert!(sent(&got).is_empty());
        assert!(audit_lines(&r.root).is_empty());
    }

    #[tokio::test]
    async fn a_session_rule_goes_with_its_session() {
        let r = rig();
        let _got = fake_holder(&r.w.opts.pty_dir, PID).await;
        let st = asking("a", PID, &r.project, "approve Bash: cargo test", 4);
        assert_eq!(r.w.allow_tier_of(&st, Some(4), scope::SESSION, None).await, json!({"ok": true}));
        let proj = r.project.display().to_string();
        approve::add(&r.root, vec![Rule::project(&proj, "ls", 1, "d", None)]).unwrap();
        let count = || approve::load(&r.root).0.iter().filter(|x| x.is_session()).count();
        // A scan that missed it: kept.
        r.w.approve_round(&[], true, approve::load(&r.root).0).await;
        assert_eq!(count(), 1);
        // The tool is still there, working: kept.
        let mut working = st.clone();
        working.ps.as_mut().unwrap().state = "working".into();
        r.w.approve_round(std::slice::from_ref(&working), false, approve::load(&r.root).0).await;
        assert_eq!(count(), 1);
        for (why, ended) in [
            ("opened again", Status { pid: PID + 9, ..st.clone() }),
            ("no tool", Status { ps: None, ..st.clone() }),
            ("its shell is back", { let mut s = st.clone(); s.prompt = Some(true); s }),
        ] {
            assert!(session_over(&approve::load(&r.root).0.into_iter().find(Rule::is_session).unwrap(), std::slice::from_ref(&ended), false), "{why}");
        }
        let mut codex = st.clone();
        codex.ps.as_mut().unwrap().app = Some("codex".into());
        r.w.approve_round(&[codex], false, approve::load(&r.root).0).await;
        assert_eq!(count(), 0, "another tool");
        assert_eq!(approve::load(&r.root).0.len(), 1, "the project's rule stays");
        // Gone in a whole scan: the same.
        assert_eq!(r.w.allow_tier_of(&st, Some(4), scope::SESSION, None).await, json!({"ok": true}));
        r.w.approve_round(&[], false, approve::load(&r.root).0).await;
        assert_eq!(count(), 0);
    }

    #[test]
    fn rows_say_which_tiers() {
        let r = rig();
        let st = asking("a", PID, &r.project, "approve Bash: cargo test", 4);
        let push = asking("b", PID + 1, &r.project, "approve Bash: git push", 4);
        let statuses = [st.clone(), push.clone()];
        let mut rows = super::super::pty_rows(&Mutex::new(crate::unread::Unread::new(0)), &statuses, 1);
        let name = r.project.file_name().unwrap().to_string_lossy().into_owned();
        mark_tiers(&mut rows, &statuses, &r.w.gate);
        assert_eq!(rows[0].tier, Some(Tier { project: Some(name.clone()) }));
        assert_eq!(rows[1].tier, None, "cannot be undone");
        assert_eq!(serde_json::to_value(&rows[0]).unwrap()["tier"], json!({"project": name}));
        assert!(serde_json::to_value(&rows[1]).unwrap().get("tier").is_none());
        // The Host's: the session only. Marked, or under a card: none.
        let mut rows = super::super::pty_rows(&Mutex::new(crate::unread::Unread::new(0)), &statuses, 1);
        rows[0].host_agent = true;
        rows[1].risk = true;
        let push_ok = asking("b", PID + 1, &r.project, "approve Bash: ls", 4);
        mark_tiers(&mut rows, &[st, push_ok], &r.w.gate);
        assert_eq!((rows[0].tier.clone(), rows[1].tier.clone()), (Some(Tier { project: None }), None));
    }
}
