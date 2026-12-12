//! What a question a program asks is (spec §4.1, 「确认框怎么判定」): a command to run, a file to read, a file to write.
//! What cannot be read whole is a literal kind of its own, which no terminal may answer.
//!
//! Claude Code says `approve <Tool>: <what>` in its status (`msg`, at most `MSG_CHARS`); OpenCode's box and Codex's
//! request to run a command are read off the screen (`ps.ask`). Codex reports no `msg` (0.172.0): what is not read is
//! the literal kind of nothing, which is never opened.
//! Claude Code reports 「信任这个目录吗」 as `trust this folder` (measured with 2.1.340): that is `trust-dir`.

use super::kind::{classify_line, literal, Verdict, READ_FILE, TRUST_DIR, WRITE_IN_DIR};
use super::never::Never;
use super::{expand, Real, Where};
use crate::pty::ask::Ask;
use crate::pty::ps::MSG_CHARS;

/// What Claude Code says while it asks whether to trust the directory it was started in.
pub const TRUST_FOLDER: &str = "trust this folder";
/// What Antigravity (`agy`) says while it asks whether to trust the directory it was started in.
pub const AGY_TRUST_FOLDER: &str = "Trust this folder?";

const RUNS: [&str; 1] = ["Bash"];
const READS: [&str; 2] = ["Read", "ReadFile"];
const WRITES: [&str; 4] = ["Write", "Edit", "MultiEdit", "NotebookEdit"];

/// What the question is: OpenCode's box when there is one, else the program's message.
pub fn classify_prompt(msg: Option<&str>, ask: Option<&Ask>, at: &Where, fs: &dyn Real) -> Verdict {
    if let Some(ask) = ask {
        if !ask.whole {
            return literal(&ask.text);
        }
        return match ask.kind.as_str() {
            "command" => classify_line(&ask.text, at, fs),
            "edit" => write_file(ask.text.trim(), at, fs),
            _ => literal(&ask.text),
        };
    }
    let Some(msg) = msg else { return literal("") };
    // Claude Code's / Antigravity's 「信任这个目录吗」 at start: about the terminal's own directory.
    if msg == TRUST_FOLDER || msg == AGY_TRUST_FOLDER {
        return Verdict::Kinds(vec![TRUST_DIR.into()]);
    }
    // Cut, or as long as it can be: maybe not all of it.
    if msg.chars().count() >= MSG_CHARS || msg.ends_with('…') {
        return literal(msg);
    }
    let Some((tool, what)) = msg
        .strip_prefix("approve ")
        .or_else(|| msg.strip_prefix("Approve "))
        .and_then(|m| m.split_once(": "))
    else {
        return literal(msg);
    };
    if RUNS.contains(&tool) {
        classify_line(what, at, fs)
    } else if READS.contains(&tool) {
        let path = what.strip_prefix("Read: ").unwrap_or(what).trim();
        if path.starts_with('…') {
            return literal(msg);
        }
        read_file(path, at, fs)
    } else if WRITES.contains(&tool) {
        // Antigravity reports file creations and edits as `Approve Edit: Write: <path>` or `Approve Edit: Edit: <path>`.
        let path = what.strip_prefix("Write: ").or_else(|| what.strip_prefix("Edit: ")).unwrap_or(what).trim();
        if path.starts_with('…') {
            return literal(msg);
        }
        write_file(path, at, fs)
    } else {
        literal(msg)
    }
}

/// Reading a file: `read-file`, unless it is a place of secrets.
fn read_file(path: &str, at: &Where, fs: &dyn Real) -> Verdict {
    match classify_line(&format!("cat {}", quote(path)), at, fs) {
        Verdict::Never(n) => Verdict::Never(n),
        _ => Verdict::Kinds(vec![READ_FILE.into()]),
    }
}

/// Writing a file: `write-in-dir` when it is under the terminal's directory; a harness's permission file or a place
/// of secrets is always asked; anything else is literal.
fn write_file(path: &str, at: &Where, fs: &dyn Real) -> Verdict {
    // As an editor would touch it: the same checks as `vim <path>`.
    if let Verdict::Never(n) = classify_line(&format!("vim {}", quote(path)), at, fs) {
        return Verdict::Never(n);
    }
    if path.split('/').any(|c| c == ".claude") && path.ends_with(".json") {
        return Verdict::Never(Never::Security);
    }
    let inside = expand(path, at).and_then(|p| super::under(&p, at.cwd, fs)).unwrap_or(false);
    if inside {
        Verdict::Kinds(vec![WRITE_IN_DIR.into()])
    } else {
        literal(&format!("write {path}"))
    }
}

/// `s` in single quotes, for a line of its own.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::super::test_fs::{at, none};
    use super::*;

    fn p(msg: &str) -> Verdict {
        classify_prompt(Some(msg), None, &at(), &none())
    }

    fn kinds(k: &[&str]) -> Verdict {
        Verdict::Kinds(k.iter().map(|s| s.to_string()).collect())
    }

    fn ask(kind: &str, text: &str, whole: bool) -> Ask {
        Ask { kind: kind.into(), text: text.into(), options: vec![], whole, buttons: vec![], of: None }
    }

    #[test]
    fn claude_code_prompts() {
        assert_eq!(p("approve Bash: ls -la"), kinds(&["ls"]));
        assert_eq!(p("approve Bash: rm -rf /"), Verdict::Never(Never::Delete));
        assert_eq!(p("approve Read: /w/p/a.txt"), kinds(&["read-file"]));
        assert_eq!(p("approve Read: /tmp/elsewhere.txt"), kinds(&["read-file"]));
        assert_eq!(p("approve Read: /u/.ssh/id_rsa"), Verdict::Never(Never::Security));
        assert_eq!(p("approve Write: /w/p/b.txt"), kinds(&["write-in-dir"]));
        assert_eq!(p("approve Edit: /w/p/src/a.rs"), kinds(&["write-in-dir"]));
        assert!(matches!(p("approve Write: /tmp/b.txt"), Verdict::Literal { .. }));
        assert_eq!(p("approve Edit: /w/p/.claude/settings.json"), Verdict::Never(Never::Security));
        assert_eq!(p("approve Write: /u/.claude/settings.json"), Verdict::Never(Never::Security));
        assert_eq!(p("approve Write: /u/rapp/local/trust.json"), Verdict::Never(Never::Security));
        assert_eq!(p("trust this folder"), kinds(&["trust-dir"]));
        for odd in ["allow this?", "approve Bash", "approve WebFetch: https://x", "", "trust this folder?"] {
            assert!(matches!(p(odd), Verdict::Literal { .. }), "{odd}");
        }
    }

    #[test]
    fn antigravity_prompts() {
        assert_eq!(p("Approve Bash: ls -la"), kinds(&["ls"]));
        assert_eq!(p("Approve Bash: rm -rf /"), Verdict::Never(Never::Delete));
        assert_eq!(p("Approve ReadFile: Read: /tmp/elsewhere.txt"), kinds(&["read-file"]));
        assert_eq!(p("Approve ReadFile: Read: /u/.ssh/id_rsa"), Verdict::Never(Never::Security));
        assert_eq!(p("Approve Edit: Write: /w/p/b.txt"), kinds(&["write-in-dir"]));
        assert_eq!(p("Approve Edit: Edit: /w/p/src/a.rs"), kinds(&["write-in-dir"]));
        assert!(matches!(p("Approve Edit: Write: /tmp/b.txt"), Verdict::Literal { .. }));
        assert!(matches!(p("Approve Edit: Write: …/ws/ag2/calc.py"), Verdict::Literal { .. }));
        assert_eq!(p("Approve Edit: Write: /u/.gemini/antigravity-cli/settings.json"), Verdict::Never(Never::Security));
        assert_eq!(p("Trust this folder?"), kinds(&["trust-dir"]));
        assert!(matches!(p("Approve plan"), Verdict::Literal { .. }));
    }

    #[test]
    fn opencode_prompts() {
        let at = at();
        let c = |a: &Ask| classify_prompt(Some("Permission needs input"), Some(a), &at, &none());
        assert_eq!(c(&ask("command", "cargo test", true)), kinds(&["cargo test"]));
        assert_eq!(c(&ask("edit", "/w/p/a.rs", true)), kinds(&["write-in-dir"]));
        assert!(matches!(c(&ask("command", "cargo test", false)), Verdict::Literal { .. }));
        assert!(matches!(c(&ask("scope", "cargo *", true)), Verdict::Literal { .. }));
    }

    #[test]
    fn a_full_length_msg_is_literal() {
        let fits = format!("approve Bash: ls {}", "a".repeat(MSG_CHARS - 18));
        assert_eq!(fits.chars().count(), MSG_CHARS - 1);
        assert_eq!(p(&fits), kinds(&["ls"]));
        let full = format!("{fits}a");
        assert!(matches!(p(&full), Verdict::Literal { .. }));
        assert!(matches!(p("approve Bash: ls …"), Verdict::Literal { .. }));
    }
}
