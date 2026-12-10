//! Whether what is open lets a verdict through (spec §4.3): only for the Host Agent terminal, only when every kind of
//! it is open, never for what is always asked, whatever the file says.

use super::kind::{in_read_only, Verdict, READ_ONLY};
use super::never::Never;
use rapp_net::trust::Trust;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decision {
    /// Open: done without asking.
    Open,
    /// A person is asked.
    Ask,
    /// Always asked, and never opened.
    Never(Never),
}

/// `host`: the terminal that asks is this device's Host Agent terminal.
pub fn decide(v: &Verdict, trust: &Trust, host: bool) -> Decision {
    let open = |k: &str| trust.has(k) || (in_read_only(k) && trust.has(READ_ONLY));
    match v {
        Verdict::Never(n) => Decision::Never(*n),
        _ if !host => Decision::Ask,
        Verdict::Kinds(ks) if !ks.is_empty() && ks.iter().all(|k| open(k)) => Decision::Open,
        // A question that says nothing of itself is every such question: never opened (Codex reports none).
        Verdict::Literal { key, text } if !text.trim().is_empty() && trust.has(key) => Decision::Open,
        _ => Decision::Ask,
    }
}

/// The items of `trust` that let `v` through, each once, in order: a kind open itself, else its group (`read-only`); a
/// literal open, its key. None for what is not open, and for what is always asked.
pub fn opened_by(v: &Verdict, trust: &Trust) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    match v {
        Verdict::Kinds(ks) => {
            for k in ks {
                let item = if trust.has(k) {
                    k.as_str()
                } else if in_read_only(k) && trust.has(READ_ONLY) {
                    READ_ONLY
                } else {
                    continue;
                };
                if !out.iter().any(|o| o == item) {
                    out.push(item.into());
                }
            }
        }
        Verdict::Literal { key, .. } if trust.has(key) => out.push(key.clone()),
        _ => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::kind::{classify_line, literal};
    use super::super::test_fs::{at, none};
    use super::*;
    use rapp_net::trust::Open;

    fn trust(kinds: &[&str]) -> Trust {
        Trust { open: kinds.iter().map(|k| Open { kind: k.to_string(), since: 1, device: "d".into(), text: None }).collect() }
    }

    fn d(line: &str, t: &Trust, host: bool) -> Decision {
        decide(&classify_line(line, &at(), &none()), t, host)
    }

    #[test]
    fn what_is_open_by_default_starts_a_task_without_asking() {
        let t = trust(&rapp_net::trust::DEFAULTS);
        assert_eq!(d("cd /tmp/x && claude", &t, true), Decision::Open);
        assert_eq!(d("codex", &t, true), Decision::Open);
        assert_eq!(d("echo hi; sleep 1", &t, true), Decision::Open);
        assert_eq!(d("git status | head", &t, true), Decision::Open, "read-only");
        assert!(matches!(d("claude --dangerously-skip-permissions", &t, true), Decision::Never(_)));
        assert_eq!(d("echo hi > ~/.zshrc", &t, true), Decision::Ask, "a write through a redirection is not seen through");
        assert_eq!(d("cargo test", &t, true), Decision::Ask);
        assert_eq!(d("claude", &t, false), Decision::Ask, "only the Host");
    }

    #[test]
    fn never_beats_trust() {
        let t = trust(&["delete", "rm", "sudo", "security", "read-only"]);
        assert_eq!(d("rm -rf /", &t, true), Decision::Never(Never::Delete));
        assert_eq!(d("sudo ls", &t, true), Decision::Never(Never::Security));
        assert_eq!(d("rm ./a", &t, true), Decision::Open, "an rm inside is an ordinary kind");
    }

    #[test]
    fn only_the_host_gets_what_is_open() {
        let t = trust(&["read-only"]);
        assert_eq!(d("ls", &t, true), Decision::Open);
        assert_eq!(d("git log --oneline", &t, true), Decision::Open);
        assert_eq!(d("ls", &t, false), Decision::Ask);
        assert_eq!(d("ls && cargo test", &t, true), Decision::Ask);
        assert_eq!(d("ls && cargo test", &trust(&["read-only", "cargo test"]), true), Decision::Open);
        let lit = literal("echo $(date)");
        let Verdict::Literal { key, .. } = &lit else { panic!() };
        assert_eq!(decide(&lit, &t, true), Decision::Ask);
        assert_eq!(decide(&lit, &trust(&[key]), true), Decision::Open);
        assert_eq!(decide(&Verdict::Kinds(vec!["read-file".into()]), &t, true), Decision::Ask);
        assert_eq!(decide(&Verdict::Kinds(vec!["read-file".into()]), &trust(&["read-file"]), true), Decision::Open);
    }

    #[test]
    fn nothing_open_without_a_file() {
        for line in ["ls", "cargo test", "echo $(date)", ""] {
            assert_eq!(d(line, &Trust::default(), true), Decision::Ask, "{line}");
        }
    }

    #[test]
    fn opened_by_lists_each_item() {
        let at = at();
        let v = |line: &str| classify_line(line, &at, &none());
        assert_eq!(opened_by(&v("ls; touch y"), &trust(&["read-only", "touch"])), ["read-only", "touch"]);
        assert_eq!(opened_by(&v("ls && cat x"), &trust(&["read-only"])), ["read-only"], "one item, once");
        assert_eq!(opened_by(&v("ls"), &trust(&["ls", "read-only"])), ["ls"], "the kind itself before its group");
        let lit = literal("echo $(date)");
        let Verdict::Literal { key, .. } = &lit else { panic!() };
        assert_eq!(opened_by(&lit, &trust(&[key])), vec![key.to_string()]);
        assert!(opened_by(&lit, &trust(&["read-only"])).is_empty());
        assert!(opened_by(&v("touch y"), &trust(&["read-only"])).is_empty());
        assert!(opened_by(&v("rm -rf /"), &trust(&["delete"])).is_empty(), "never: nothing");
    }

    #[test]
    fn a_literal_of_nothing_is_never_open() {
        let empty = literal("");
        let Verdict::Literal { key, .. } = &empty else { panic!() };
        assert_eq!(decide(&empty, &trust(&[key]), true), Decision::Ask);
        let blank = literal(" ");
        let Verdict::Literal { key, .. } = &blank else { panic!() };
        assert_eq!(decide(&blank, &trust(&[key]), true), Decision::Ask);
    }
}
