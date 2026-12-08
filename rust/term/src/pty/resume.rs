//! What a restored terminal pre-types: the command it was running, rewritten for programs that can take up where
//! they left off (`claude --continue`, `codex resume --last`). A prompt given on the old command line (a positional
//! word, or the value of an option) is dropped, so it is not sent again. The rules are one table, to add programs to.
//! A command the program itself reported for this (OSC 7577) goes before all that, as it is.

use super::saved::{self, Snapshot};

/// How one program takes up where it left off.
struct Resume {
    /// The program's name (the basename of the first word).
    prog: &'static str,
    /// How it resumes.
    how: How,
    /// The options that take the next word as their value (when written without `=`).
    value_options: &'static [&'static str],
    /// What its other words are.
    words: Words,
}

enum Words {
    /// A prompt.
    Prompt,
    /// The directory to work in, which is kept; a command whose first such word is one of `subs` is another program
    /// and stays as it is. The prompt is the value of one of `prompt`.
    Dir { subs: &'static [&'static str], prompt: &'static [&'static str] },
}

enum How {
    /// Append this option, unless one of these (or `flag=…`) is already there.
    Append(&'static str, &'static [&'static str]),
    /// Insert these words after the program, unless its first argument is the first of them already.
    Sub(&'static [&'static str]),
}

const TABLE: &[Resume] = &[
    Resume {
        prog: "claude",
        how: How::Append("--continue", &["-c", "--continue", "-r", "--resume"]),
        value_options: &[
            "--model",
            "--permission-mode",
            "--add-dir",
            "--settings",
            "--mcp-config",
            "--append-system-prompt",
            "--allowedTools",
            "--disallowedTools",
            "--agent",
            "--fallback-model",
        ],
        words: Words::Prompt,
    },
    Resume {
        prog: "codex",
        how: How::Sub(&["resume", "--last"]),
        value_options: &[
            "-m",
            "--model",
            "-c",
            "--config",
            "-p",
            "--profile",
            "-s",
            "--sandbox",
            "-a",
            "--ask-for-approval",
            "-C",
            "--cd",
            "-i",
            "--image",
        ],
        words: Words::Prompt,
    },
    Resume {
        prog: "opencode",
        how: How::Append("--continue", &["-c", "--continue", "-s", "--session"]),
        value_options: &["--server", "--log-level", "-p", "--prompt"],
        words: Words::Dir {
            subs: &[
                "upgrade", "update", "uninstall", "acp", "api", "debug", "auth", "mcp", "plugin", "models", "stats", "mini",
                "run", "session", "service", "reload", "machine", "pair", "serve",
            ],
            prompt: &["-p", "--prompt"],
        },
    },
];

/// What to pre-type in a restored terminal.
#[derive(Debug, PartialEq)]
pub struct Fill {
    pub text: String,
    /// Where a reported command is to run; none: where the terminal would start without it.
    pub cwd: Option<String>,
    /// The program reported it: not a guess from the command line it had.
    pub reported: bool,
}

/// What a terminal restored from `s`, which runs `shell`, gets: the command its program reported, if that can be typed
/// there and its directory `is_dir` still; else the one it had, through the table.
pub fn fill(s: &Snapshot, shell: &str, is_dir: impl Fn(&str) -> bool) -> Option<Fill> {
    // Checked again: the file may have been edited.
    let usable = |r: &&saved::Resume| saved::resume_ok(&r.argv) && r.cwd.as_deref().is_none_or(is_dir);
    let reported = s.resume.as_ref().filter(usable).and_then(|r| {
        Some(Fill { text: line(&r.argv, shell)?, cwd: r.cwd.clone(), reported: true })
    });
    reported.or_else(|| {
        let cmd = s.cmd.as_ref().or(s.prog.as_ref())?;
        Some(Fill { text: prefill(cmd), cwd: None, reported: false })
    })
}

/// `argv` as a line to type in `shell`, which hands the words on as they are. None for a shell whose quotes are not
/// known here, and for what does not show as what it is, or would be a key.
pub fn line(argv: &[String], shell: &str) -> Option<String> {
    let shell = shell.rsplit('/').next().filter(|s| ["zsh", "bash", "fish"].contains(s))?;
    // With a `=` the first word would set a variable, and the next one be run.
    argv.first().filter(|p| !p.is_empty() && !p.contains('='))?;
    if argv.iter().flat_map(|a| a.chars()).any(|c| c.is_control() || super::ps::invisible(c)) {
        return None;
    }
    crate::serve::commands::quote_words(argv, shell == "fish")
}

/// The command as it is to be pre-typed (never with a line end: the user presses Enter).
pub fn prefill(cmd: &str) -> String {
    let words = split(cmd);
    let Some((first, args)) = words.split_first() else { return cmd.to_string() };
    let base = unquote(first);
    let base = base.rsplit('/').next().unwrap_or_default();
    let Some(r) = TABLE.iter().find(|r| r.prog == base) else { return cmd.to_string() };
    match r.how {
        How::Append(_, already) if args.iter().any(|w| is_one_of(w, already)) => return cmd.to_string(),
        How::Sub(sub) if args.first().is_some_and(|w| unquote(w) == sub[0]) => return cmd.to_string(),
        _ => {}
    }
    let mut out = vec![first.to_string()];
    if let How::Sub(sub) = r.how {
        out.extend(sub.iter().map(|w| w.to_string()));
    }
    // What follows an operator is another command.
    if matches!(r.words, Words::Dir { .. }) && args.iter().any(|w| has_operator(w)) {
        return cmd.to_string();
    }
    // Whether the next word is an option's value, and whether the two stay.
    let mut value_next = None;
    let mut first_word = true;
    for w in args {
        if let Some(keep) = value_next.take() {
            if keep {
                out.push(w.to_string());
            }
            continue;
        }
        let bare = unquote(w);
        if bare == "--" {
            match r.words {
                // The rest is the prompt.
                Words::Prompt => break,
                // An option put behind it would be taken for a word.
                Words::Dir { .. } => return cmd.to_string(),
            }
        }
        if bare.starts_with('-') {
            let keep = !matches!(r.words, Words::Dir { prompt, .. } if is_one_of(w, prompt));
            value_next = r.value_options.contains(&bare.as_str()).then_some(keep);
            if keep {
                out.push(w.to_string());
            }
        } else if let Words::Dir { subs, .. } = r.words {
            if first_word && subs.contains(&bare.as_str()) {
                return cmd.to_string();
            }
            first_word = false;
            out.push(w.to_string());
        }
        // Any other word is a prompt: dropped.
    }
    if let How::Append(opt, _) = r.how {
        out.push(opt.to_string());
    }
    out.join(" ")
}

/// Whether the word is one of `flags`, alone or as `flag=value`.
fn is_one_of(word: &str, flags: &[&str]) -> bool {
    let bare = unquote(word);
    flags.iter().any(|f| bare == *f || bare.strip_prefix(f).is_some_and(|r| r.starts_with('=')))
}

/// The line's words as written (quotes kept), split on unquoted whitespace.
fn split(line: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let (mut start, mut quote, mut escaped) = (None, None, false);
    for (i, c) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (Some('\''), '\'') => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => {
                escaped = true;
                start.get_or_insert(i);
            }
            (Some('"'), '"') => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => {
                quote = Some(c);
                start.get_or_insert(i);
            }
            (None, c) if c.is_whitespace() => {
                if let Some(s) = start.take() {
                    words.push(&line[s..i]);
                }
            }
            (None, _) => {
                start.get_or_insert(i);
            }
        }
    }
    if let Some(s) = start {
        words.push(&line[s..]);
    }
    words
}

/// Whether the word has a shell operator outside its quotes.
fn has_operator(word: &str) -> bool {
    let (mut quote, mut escaped) = (None, false);
    word.chars().any(|c| {
        if std::mem::take(&mut escaped) {
            return false;
        }
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => escaped = true,
            (None, '\'' | '"') => quote = Some(c),
            (None, _) => return ";|&<>".contains(c),
            _ => {}
        }
        false
    })
}

/// A word with its quotes and backslashes taken out, to compare with a name.
fn unquote(word: &str) -> String {
    let mut out = String::new();
    let (mut quote, mut escaped) = (None, false);
    for c in word.chars() {
        if escaped {
            out.push(c);
            escaped = false;
            continue;
        }
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => out.push(c),
            (_, '\\') => escaped = true,
            (Some(_), _) => out.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (None, _) => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|w| w.to_string()).collect()
    }

    /// Every shell here hands the words on as they were reported.
    #[cfg(unix)]
    #[test]
    fn odd_words_come_back_in_every_shell_here() {
        let odd = ["", "a b", "it's", "'", "\"q\"", "$x", "$(id)", "`id`", "\\", "a\\b", "\\'", "*", "~", "=ls", "a=b", "!!", "#x", "中文"];
        let mut argv = words(&["printf", "%s\\n"]);
        argv.extend(words(&odd));
        for shell in crate::shells::here().into_iter().filter(|s| ["zsh", "bash", "fish"].contains(&s.name.as_str())) {
            let line = line(&argv, &shell.path).unwrap();
            let out = std::process::Command::new(&shell.path).args(["-c", &line]).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap().split_terminator('\n').collect::<Vec<_>>(), odd, "{}", shell.path);
        }
    }

    #[test]
    fn each_shell_has_its_quotes() {
        let argv = words(&["claude", "--resume=x", "a b", r"a\b", "it's"]);
        for shell in ["zsh", "/bin/bash"] {
            assert_eq!(line(&argv, shell).unwrap(), r"claude --resume=x 'a b' 'a\b' 'it'\''s'", "{shell}");
        }
        assert_eq!(line(&argv, "/opt/bin/fish").unwrap(), r"claude --resume=x 'a b' 'a\\b' 'it\'s'");
    }

    #[test]
    fn what_is_not_filled() {
        assert_eq!(line(&words(&["claude", "x"]), "/bin/zsh").as_deref(), Some("claude x"));
        for shell in ["/bin/sh", "tcsh", "", "/bin/zsh/", r"C:\Git\bin\bash.exe"] {
            assert_eq!(line(&words(&["claude", "x"]), shell), None, "{shell}");
        }
        for bad in ["a\nb", "a\rb", "\t", "\x1b[A", "\u{9b}", "a\u{202e}b", "a\u{200b}b"] {
            assert_eq!(line(&words(&["claude", bad]), "/bin/zsh"), None, "{bad:?}");
            assert_eq!(line(&words(&[bad, "x"]), "/bin/zsh"), None, "{bad:?}");
        }
        // It would set a variable and run the next word.
        assert_eq!(line(&words(&["a=b", "x"]), "/bin/zsh"), None);
        assert_eq!(line(&words(&["", "x"]), "/bin/zsh"), None);
        assert_eq!(line(&[], "/bin/zsh"), None);
    }

    #[test]
    fn fill_takes_the_first_there_is() {
        let resume = |argv: &[&str], cwd: Option<&str>| Some(saved::Resume { argv: words(argv), cwd: cwd.map(Into::into), at: 1 });
        let is_dir = |d: &str| d == "/w";
        let got = |s: &Snapshot| fill(s, "/bin/zsh", is_dir);
        let guess = |text: &str| Some(Fill { text: text.into(), cwd: None, reported: false });
        let mut s = Snapshot {
            cmd: Some("claude --model opus".into()),
            prog: Some("claude".into()),
            resume: resume(&["claude", "--model", "a b"], Some("/w")),
            ..Default::default()
        };
        // As it was reported: no `--continue` is added.
        let whole = Fill { text: "claude --model 'a b'".into(), cwd: Some("/w".into()), reported: true };
        assert_eq!(got(&s), Some(whole));
        s.resume = resume(&["claude"], None);
        assert_eq!(got(&s), Some(Fill { text: "claude".into(), cwd: None, reported: true }));
        // Its directory is gone, it cannot be typed, or is not one we would have stored.
        let long = "x".repeat(1001);
        for bad in [
            resume(&["claude"], Some("/gone")),
            resume(&["claude"], Some("")),
            resume(&["claude", "a\nb"], Some("/w")),
            resume(&["claude", "--api-key", "x"], Some("/w")),
            resume(&["claude", &long], Some("/w")),
            resume(&[], None),
            None,
        ] {
            s.resume = bad;
            assert_eq!(got(&s), guess("claude --model opus --continue"), "{:?}", s.resume);
        }
        s.resume = resume(&["claude"], Some("/w"));
        assert_eq!(fill(&s, "/bin/sh", is_dir), guess("claude --model opus --continue"));
        s.resume = None;
        s.cmd = Some("npm run dev".into());
        assert_eq!(got(&s), guess("npm run dev"));
        s.cmd = None;
        assert_eq!(got(&s), guess("claude --continue"));
        s.prog = None;
        assert_eq!(got(&s), None);
        // All there is.
        s.resume = resume(&["claude"], Some("/w"));
        assert_eq!(got(&s).map(|f| f.text).as_deref(), Some("claude"));
    }

    #[test]
    fn claude_gets_continue() {
        assert_eq!(prefill("claude --dangerously-skip-permissions"), "claude --dangerously-skip-permissions --continue");
        assert_eq!(prefill("claude"), "claude --continue");
    }

    #[test]
    fn claude_with_resume_untouched() {
        for c in ["claude -r", "claude --continue", "claude -c", "claude --resume abc 'x'", "claude --resume=abc"] {
            assert_eq!(prefill(c), c);
        }
    }

    #[test]
    fn claude_prompt_dropped() {
        assert_eq!(prefill("claude 'fix the bug'"), "claude --continue");
        assert_eq!(prefill("claude --model opus 'x'"), "claude --model opus --continue");
        assert_eq!(prefill("claude --model=opus \"fix it\" now"), "claude --model=opus --continue");
        assert_eq!(prefill("/usr/local/bin/claude -p hi"), "/usr/local/bin/claude -p --continue");
        // After `--` everything is the prompt.
        assert_eq!(prefill("claude --verbose -- --not-a-flag"), "claude --verbose --continue");
    }

    #[test]
    fn codex_resumes_last() {
        assert_eq!(prefill("codex -m o3 'hi'"), "codex resume --last -m o3");
        assert_eq!(prefill("codex"), "codex resume --last");
        assert_eq!(prefill("codex --sandbox workspace-write -a never fix"), "codex resume --last --sandbox workspace-write -a never");
        for c in ["codex resume --last", "codex resume abc"] {
            assert_eq!(prefill(c), c);
        }
    }

    #[test]
    fn quoted_words_stay_whole() {
        assert_eq!(prefill("claude --append-system-prompt 'be brief' 'go'"), "claude --append-system-prompt 'be brief' --continue");
        assert_eq!(prefill("claude a\\ b --verbose"), "claude --verbose --continue");
        assert_eq!(split("a 'b c' \"d e\"f g\\ h"), vec!["a", "'b c'", "\"d e\"f", "g\\ h"]);
    }

    #[test]
    fn opencode_continues_in_its_directory() {
        assert_eq!(prefill("opencode"), "opencode --continue");
        assert_eq!(prefill("opencode ~/proj --auto"), "opencode ~/proj --auto --continue");
        assert_eq!(prefill("opencode --server http://h:1 'a b'"), "opencode --server http://h:1 'a b' --continue");
        // A directory called like a subcommand, behind an option's value, is still a directory.
        assert_eq!(prefill("opencode --log-level debug ./run"), "opencode --log-level debug ./run --continue");
    }

    #[test]
    fn opencode_in_a_longer_line_untouched() {
        for c in ["opencode && git rebase", "opencode . | tee log", "opencode; ls", "opencode . > log", "opencode . 2>/dev/null", "opencode &"] {
            assert_eq!(prefill(c), c);
        }
        assert_eq!(prefill("opencode 'a & b' c\\;d \"e|f\""), "opencode 'a & b' c\\;d \"e|f\" --continue");
    }

    #[test]
    fn opencode_prompt_dropped() {
        for c in ["opencode ~/proj -p 'fix it'", "opencode ~/proj --prompt 'fix it'", "opencode --prompt='fix it' ~/proj", "opencode -p x ~/proj"] {
            assert_eq!(prefill(c), "opencode ~/proj --continue", "{c}");
        }
    }

    #[test]
    fn opencode_sessions_and_subcommands_untouched() {
        for c in [
            "opencode -c",
            "opencode ~/proj --continue",
            "opencode -s ses_1",
            "opencode --session=ses_1 ~/proj",
            "opencode run 'x'",
            "opencode mini",
            "opencode auth login",
            "opencode --print-logs serve",
        ] {
            assert_eq!(prefill(c), c);
        }
    }

    #[test]
    fn others_unchanged() {
        for c in ["npm run dev", "python train.py --epochs 3", "", "vim 'a b'"] {
            assert_eq!(prefill(c), c);
        }
    }
}
