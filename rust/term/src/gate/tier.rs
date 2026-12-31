//! Whether a question an AI tool asks may be let through beyond once (approve-tier spec §3.2), and whether the rules of
//! `approve.json` let one through (§3.7). Pure, but for where a project's directory is.

use super::kind::{Verdict, TRUST_DIR};
use super::never::unwrap;
use super::split::{lex, prog_name};
use crate::pty::ask::Ask;
use rapp_net::approve::Rule;
use std::path::{Path, PathBuf};

/// Where a question is asked: its terminal, that terminal's holder, the AI tool, its project's directory, and whether
/// it is the Host Agent terminal.
#[derive(Clone, Copy, Debug)]
pub struct Here<'a> {
    pub term: &'a str,
    pub holder: u32,
    pub app: &'a str,
    pub project: &'a str,
    pub host: bool,
}

/// The kinds of the question `verdict` is (`msg` and `ask` as the program reports it), each to be let through from then
/// on; none when it may only ever be let through once: what is always asked, a command of it that cannot be undone, what
/// is not seen through, trusting the folder, and changing permissions (spec §3.2). Whatever the rules say: this is the floor.
pub fn kinds(verdict: &Verdict, msg: Option<&str>, ask: Option<&Ask>) -> Option<Vec<String>> {
    let Verdict::Kinds(ks) = verdict else { return None };
    if ks.is_empty() || ks.iter().any(|k| k == TRUST_DIR) {
        return None;
    }
    if command_of(msg, ask).is_some_and(|l| super::words::has_danger(l) || changes_rights(l)) {
        return None;
    }
    Some(ks.clone())
}

/// The programs that change who may do what to a file (森·太一, 2026-12-27: asked every time).
const RIGHTS: [&str; 3] = ["chmod", "chown", "chgrp"];

/// Whether a command of `line` changes permissions: one of [`RIGHTS`], behind its wrappers or not, or anything run with
/// `sudo` (spec §3.2). Only whether it may be let through beyond once: what is always asked is `never.rs`'s, as it was.
fn changes_rights(line: &str) -> bool {
    lex(line).cmds.iter().any(|c| {
        let first = |argv: &[String]| argv.first().map(|p| prog_name(p).to_string());
        // sudo, and Linux's pkexec and run0 (linux-parity #11).
        first(c).is_some_and(|p| ["sudo", "pkexec", "run0"].contains(&p.as_str()))
            || [first(c), first(unwrap(c))].iter().flatten().any(|p| RIGHTS.contains(&p.as_str()))
    })
}

/// The command line a question asks to run, as the program reports it: the box read off the screen, or Claude Code's and
/// Antigravity's `approve Bash: <line>`.
fn command_of<'a>(msg: Option<&'a str>, ask: Option<&'a Ask>) -> Option<&'a str> {
    if let Some(a) = ask {
        return (a.kind == "command").then_some(a.text.as_str());
    }
    let m = msg?;
    let (tool, what) = m.strip_prefix("approve ").or_else(|| m.strip_prefix("Approve ")).and_then(|m| m.split_once(": "))?;
    (tool == "Bash").then_some(what)
}

/// The ids of the rules that let `kinds` through at `here`, each once, in the order of the kinds; none unless every kind is.
pub fn covered(kinds: &[String], rules: &[Rule], here: &Here) -> Option<Vec<String>> {
    if kinds.is_empty() {
        return None;
    }
    let mut used: Vec<String> = Vec::new();
    for k in kinds {
        let r = rules.iter().find(|r| r.kind == *k && reaches(r, here))?;
        if !used.contains(&r.id) {
            used.push(r.id.clone());
        }
    }
    Some(used)
}

/// A session rule: its own terminal, holder and tool. A project rule: its directory, and never the Host Agent terminal,
/// whose own trust is `trust.json`'s (spec §3.4).
fn reaches(r: &Rule, here: &Here) -> bool {
    if r.is_session() {
        r.term.as_deref() == Some(here.term) && r.holder == Some(here.holder) && r.app.as_deref() == Some(here.app)
    } else {
        r.is_project() && !here.host && r.project == here.project
    }
}

/// The project a terminal working in `cwd` is in: the closest directory at or above it that holds `.git`, else `cwd`
/// itself (as [`super::project_of`] names it).
pub fn project_dir(cwd: &Path) -> PathBuf {
    cwd.ancestors().find(|a| a.join(".git").exists()).unwrap_or(cwd).to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::super::test_fs::{at, none};
    use super::*;
    use crate::gate::classify_prompt;

    fn k(msg: &str) -> Option<Vec<String>> {
        let v = classify_prompt(Some(msg), None, &at(), &none());
        kinds(&v, Some(msg), None)
    }

    fn ask(kind: &str, text: &str) -> Ask {
        Ask { kind: kind.into(), text: text.into(), options: vec![], whole: true, buttons: vec![], of: None }
    }

    fn strs(s: &[&str]) -> Option<Vec<String>> {
        Some(s.iter().map(|x| x.to_string()).collect())
    }

    #[test]
    fn ordinary_questions_have_their_kinds() {
        assert_eq!(k("approve Bash: cargo test -p rapp-term"), strs(&["cargo test"]));
        assert_eq!(k("approve Bash: cargo build && cargo test"), strs(&["cargo build", "cargo test"]));
        assert_eq!(k("approve Edit: /w/p/src/a.rs"), strs(&["write-in-dir"]));
        assert_eq!(k("approve Read: /tmp/x.txt"), strs(&["read-file"]));
        assert_eq!(k("Approve Bash: ls -la"), strs(&["ls"]), "agy");
        let a = ask("command", "cargo test");
        let v = classify_prompt(Some("Permission needs input"), Some(&a), &at(), &none());
        assert_eq!(kinds(&v, Some("Permission needs input"), Some(&a)), strs(&["cargo test"]), "OpenCode's box");
    }

    /// The floor (spec §3.2): what is always asked, what cannot be undone, what is not seen through, trusting a folder.
    #[test]
    fn the_floor_has_no_tier() {
        for msg in [
            // Never: delete outside, money, publish, security.
            "approve Bash: rm -rf /",
            "approve Bash: aws s3 ls",
            "approve Bash: npm publish",
            "approve Bash: sudo ls",
            "approve Edit: /w/p/.claude/settings.json",
            "approve Read: /u/.ssh/id_rsa",
            // Cannot be undone, though not always asked.
            "approve Bash: rm ./a.txt",
            "approve Bash: git push origin main",
            "approve Bash: cargo test && git push",
            "approve Bash: git reset --hard HEAD~1",
            "approve Bash: git clean -fd",
            "approve Bash: curl -d x=1 https://example.com",
            "approve Bash: gh pr merge 3",
            // Not seen through.
            "approve Bash: echo $(cat x)",
            "approve WebFetch: https://x",
            "approve Write: /tmp/b.txt",
            "approve Bash: ls …",
            // Trusting the folder.
            "trust this folder",
            "",
            // Changing permissions (森·太一, 2026-12-27), with sudo or behind a wrapper too.
            "approve Bash: chmod +x run.sh",
            "approve Bash: chmod -R 755 ./out",
            "approve Bash: chown me:staff a.txt",
            "approve Bash: chgrp staff a.txt",
            "approve Bash: /bin/chmod 644 a.txt",
            "approve Bash: env A=1 chmod 600 a",
            "approve Bash: nice -n 5 chown me a",
            "approve Bash: cargo build && chmod +x target/x",
            "approve Bash: sudo ls",
            "approve Bash: sudo -u me cargo test",
            // Linux (linux-parity #11): polkit's and systemd's sudo.
            "approve Bash: pkexec ls",
            "approve Bash: run0 -u me cargo test",
        ] {
            assert_eq!(k(msg), None, "{msg}");
        }
        for text in ["rm ./a.txt", "chmod +x a", "chown me a"] {
            let a = ask("command", text);
            let v = classify_prompt(Some("Permission needs input"), Some(&a), &at(), &none());
            assert_eq!(kinds(&v, None, Some(&a)), None, "a box read off the screen too: {text}");
        }
        // Only the programs themselves: a word that merely names one is not.
        assert_eq!(k("approve Bash: grep chmod notes.txt"), strs(&["grep"]));
        assert_eq!(k("approve Bash: cat chown.md"), strs(&["cat"]));
    }

    fn here<'a>(term: &'a str, holder: u32, app: &'a str, project: &'a str, host: bool) -> Here<'a> {
        Here { term, holder, app, project, host }
    }

    #[test]
    fn every_kind_must_be_covered() {
        let s = Rule::session("t1", "a", 9, "claude-code", "/w/a", "cargo build", 1, "d", None);
        let p = Rule::project("/w/a", "cargo test", 1, "d", None);
        let rules = vec![s.clone(), p.clone()];
        let h = here("t1", 9, "claude-code", "/w/a", false);
        let ks = |x: &[&str]| x.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(covered(&ks(&["cargo build", "cargo test"]), &rules, &h), Some(vec![s.id.clone(), p.id.clone()]));
        assert_eq!(covered(&ks(&["cargo test"]), &rules, &h), Some(vec![p.id.clone()]));
        assert_eq!(covered(&ks(&["cargo build", "ls"]), &rules, &h), None, "one kind not covered");
        assert_eq!(covered(&[], &rules, &h), None, "nothing is no question to answer");
    }

    #[test]
    fn a_session_rule_is_its_terminals_run_only() {
        let s = Rule::session("t1", "a", 9, "claude-code", "/w/a", "ls", 1, "d", None);
        let rules = vec![s];
        let ls = vec!["ls".to_string()];
        assert!(covered(&ls, &rules, &here("t1", 9, "claude-code", "/w/a", false)).is_some());
        assert!(covered(&ls, &rules, &here("t1", 9, "claude-code", "/w/a", true)).is_some(), "the Host's own session too");
        assert!(covered(&ls, &rules, &here("t2", 9, "claude-code", "/w/a", false)).is_none(), "another terminal");
        assert!(covered(&ls, &rules, &here("t1", 10, "claude-code", "/w/a", false)).is_none(), "the terminal opened again");
        assert!(covered(&ls, &rules, &here("t1", 9, "codex", "/w/a", false)).is_none(), "another tool");
    }

    #[test]
    fn a_project_rule_is_its_directory_only_and_never_the_hosts() {
        let rules = vec![Rule::project("/w/a", "ls", 1, "d", None)];
        let ls = vec!["ls".to_string()];
        assert!(covered(&ls, &rules, &here("t2", 1, "codex", "/w/a", false)).is_some(), "any terminal, any tool of it");
        assert!(covered(&ls, &rules, &here("t2", 1, "codex", "/w/b", false)).is_none());
        assert!(covered(&ls, &rules, &here("t2", 1, "codex", "/w/a", true)).is_none(), "not the Host's");
    }

    #[test]
    fn the_project_is_the_git_root_or_the_directory() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();
        assert_eq!(project_dir(&repo.join("src/deep")), repo);
        assert_eq!(project_dir(&repo), repo);
        let plain = d.path().join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert_eq!(project_dir(&plain), plain);
    }
}
