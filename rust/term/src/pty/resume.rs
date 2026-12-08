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

/// The longest line that is typed, in bytes. It is sent at the prompt's mark, when the shell may not read key by key yet:
/// the terminal driver still collects lines then, and macOS's keeps 1024 bytes of one and drops the rest. A command
/// that was cut must never stand there.
const MAX_LINE: usize = 1000;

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
/// there and its directory `is_dir` still; else the one it had, through the table; none if that cannot either. `utf8`:
/// whether the shell will read UTF-8, only asked when it matters.
pub fn fill(s: &Snapshot, shell: &str, utf8: &dyn Fn() -> bool, is_dir: impl Fn(&str) -> bool) -> Option<Fill> {
    // Checked again: the file may have been edited.
    let usable = |r: &&saved::Resume| r.ok() && r.cwd.as_deref().is_none_or(is_dir);
    let reported = s.resume.as_ref().filter(usable).and_then(|r| {
        Some(Fill { text: line(&r.argv, shell, utf8)?, cwd: r.cwd.clone(), reported: true })
    });
    reported.or_else(|| {
        let cmd = s.cmd.as_ref().or(s.prog.as_ref())?;
        let text = Some(prefill(cmd)).filter(|t| arrives(t, shell, utf8))?;
        Some(Fill { text, cwd: None, reported: false })
    })
}

/// The command that waits for the user in a terminal restored from `s`, which runs `shell`: the one it had, or else the
/// name of the program that reported. That is saved as the terminal's command, which the next restore types as it is, so
/// only a plain word will do. With none, `s.resume` waits alone.
pub fn waiting(s: &Snapshot, shell: &str) -> Option<String> {
    s.cmd.clone().or_else(|| s.prog.clone()).or_else(|| {
        let name = super::fg::prog_name(s.resume.as_ref().filter(|r| r.ok())?.argv.first()?);
        // What is not ASCII gets quotes, whatever the locale.
        let typed = line(std::slice::from_ref(&name), shell, &|| false)?;
        (typed == name).then_some(name)
    })
}

/// The locale of a program with the variables `var`, for the characters it reads; empty when none says.
pub fn locale(var: impl Fn(&str) -> Option<String>) -> String {
    ["LC_ALL", "LC_CTYPE", "LANG"].into_iter().filter_map(var).find(|v| !v.is_empty()).unwrap_or_default()
}

/// Whether a program in `locale` reads UTF-8: the name says so, and the system has it. Without it the program stays in the
/// C locale, as on a server that got the name through ssh.
pub fn is_utf8(locale: &str) -> bool {
    named_utf8(locale) && installed(locale)
}

fn named_utf8(locale: &str) -> bool {
    let locale = locale.to_ascii_lowercase();
    locale.contains("utf-8") || locale.contains("utf8")
}

/// Whether the system can load `locale` for the characters a program reads. Not asked on Windows.
fn installed(locale: &str) -> bool {
    #[cfg(unix)]
    {
        let Ok(name) = std::ffi::CString::new(locale) else { return false };
        // SAFETY: the name is NUL-terminated, no base is given, and what was made is freed once.
        unsafe {
            let l = libc::newlocale(libc::LC_CTYPE_MASK, name.as_ptr(), std::ptr::null_mut());
            if !l.is_null() {
                libc::freelocale(l);
            }
            !l.is_null()
        }
    }
    #[cfg(not(unix))]
    {
        let _ = locale;
        true
    }
}

/// Whether `text` typed in `shell` is in its line as it is. Where it does not read UTF-8, bash (also as macOS's `sh`)
/// takes a byte from 0x80 on for ESC and a key: `不` has ESC Ctrl-M in it, which runs the line in vi mode. zsh does not.
fn arrives(text: &str, shell: &str, utf8: &dyn Fn() -> bool) -> bool {
    text.len() <= MAX_LINE && (text.is_ascii() || !["bash", "sh"].contains(&base(shell)) || utf8())
}

fn base(shell: &str) -> &str {
    shell.rsplit('/').next().unwrap_or_default()
}

/// Whether nothing, or only a blank, shows where `c` is: Unicode's Default_Ignorable_Code_Point, and the two that end a
/// line. More than `ps::invisible`, which leaves in what an emoji in a message needs.
fn hidden(c: char) -> bool {
    matches!(c as u32,
        0xad | 0x34f | 0x61c | 0x115f..=0x1160 | 0x17b4..=0x17b5 | 0x180b..=0x180f | 0x200b..=0x200f | 0x2028..=0x202e
        | 0x2060..=0x206f | 0x3164 | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff0..=0xfff8 | 0x1bca0..=0x1bca3
        | 0x1d173..=0x1d17a | 0xe0000..=0xe0fff)
}

/// `argv` as a line to type in `shell`, which hands the words on as they are. None for a shell whose quotes are not
/// known here, and for what does not show as what it is, would be a key, or is too long.
pub fn line(argv: &[String], shell: &str, utf8: &dyn Fn() -> bool) -> Option<String> {
    let name = Some(base(shell)).filter(|s| ["zsh", "bash", "fish"].contains(s))?;
    // With a `=` the first word would set a variable, and the next one be run.
    argv.first().filter(|p| !p.is_empty() && !p.contains('='))?;
    if argv.iter().flat_map(|a| a.chars()).any(|c| c.is_control() || hidden(c)) {
        return None;
    }
    crate::serve::commands::quote_words(argv, name == "fish").filter(|l| arrives(l, shell, utf8))
}

/// The program in the table that a command with the first word `first` starts.
fn known(first: &str) -> Option<&'static Resume> {
    let name = unquote(first);
    TABLE.iter().find(|r| name.rsplit('/').next() == Some(r.prog))
}

/// What a command is for.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// What it says.
    Other,
    /// To start a program in the table, which is told the rest there; or with this prompt.
    Program(Option<String>),
}

/// The options whose next word is a session, beside the `value_options`: `prefill` leaves a command with one of them alone.
const SESSION: [&str; 5] = ["-r", "--resume", "-s", "--session", "--session-id"];

/// What the command line `cmd` is for.
pub fn asked(cmd: &str) -> Asked {
    let words = split(cmd);
    let Some((first, args)) = words.split_first() else { return Asked::Other };
    let Some(r) = known(first) else { return Asked::Other };
    let prompt = |p: String| Asked::Program(Some(p).filter(|p| !p.trim().is_empty()));
    // What follows an operator is another command, or a file.
    let mut args = args.iter().copied().take_while(|w| !has_operator(w));
    let mut first_word = true;
    while let Some(w) = args.next() {
        let bare = unquote(w);
        match r.words {
            Words::Prompt if bare == "--" => return prompt(args.map(unquote).collect::<Vec<_>>().join(" ")),
            Words::Dir { prompt: options, .. } if is_one_of(w, options) => {
                let value = bare.split_once('=').map(|(_, v)| v.to_string());
                return prompt(value.or_else(|| args.next().map(unquote)).unwrap_or_default());
            }
            _ if bare.starts_with('-') => {
                if r.value_options.contains(&bare.as_str()) || SESSION.contains(&bare.as_str()) {
                    args.next();
                }
            }
            Words::Prompt if matches!(r.how, How::Sub(sub) if bare == sub[0]) => return Asked::Program(None),
            // A subcommand (`codex exec`, `claude mcp`), or the value of an option that is not in the table.
            Words::Prompt if w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') => return Asked::Other,
            Words::Prompt => return prompt(bare),
            Words::Dir { subs, .. } => {
                if std::mem::take(&mut first_word) && subs.contains(&bare.as_str()) {
                    return Asked::Other;
                }
            }
        }
    }
    Asked::Program(None)
}

/// The command as it is to be pre-typed (never with a line end: the user presses Enter).
pub fn prefill(cmd: &str) -> String {
    let words = split(cmd);
    let Some((first, args)) = words.split_first() else { return cmd.to_string() };
    let Some(r) = known(first) else { return cmd.to_string() };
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

    const UTF8: &dyn Fn() -> bool = &|| true;
    const UNASKED: &dyn Fn() -> bool = &|| panic!("the locale does not matter here");

    /// Every shell here hands the words on as they were reported.
    #[cfg(unix)]
    #[test]
    fn odd_words_come_back_in_every_shell_here() {
        let odd = ["", "a b", "it's", "'", "\"q\"", "$x", "$(id)", "`id`", "\\", "a\\b", "\\'", "*", "~", "=ls", "a=b", "!!", "#x", "中文"];
        let mut argv = words(&["printf", "%s\\n"]);
        argv.extend(words(&odd));
        for shell in crate::shells::here().into_iter().filter(|s| ["zsh", "bash", "fish"].contains(&s.name.as_str())) {
            let line = line(&argv, &shell.path, UTF8).unwrap();
            let out = std::process::Command::new(&shell.path).args(["-c", &line]).output().unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap().split_terminator('\n').collect::<Vec<_>>(), odd, "{}", shell.path);
        }
    }

    #[test]
    fn each_shell_has_its_quotes() {
        let argv = words(&["claude", "--resume=x", "a b", r"a\b", "it's"]);
        for shell in ["zsh", "/bin/bash"] {
            assert_eq!(line(&argv, shell, UNASKED).unwrap(), r"claude --resume=x 'a b' 'a\b' 'it'\''s'", "{shell}");
        }
        assert_eq!(line(&argv, "/opt/bin/fish", UNASKED).unwrap(), r"claude --resume=x 'a b' 'a\\b' 'it\'s'");
    }

    #[test]
    fn what_is_not_filled() {
        let line = |argv: &[String], shell: &str| line(argv, shell, UTF8);
        assert_eq!(line(&words(&["claude", "x"]), "/bin/zsh").as_deref(), Some("claude x"));
        for shell in ["/bin/sh", "tcsh", "", "/bin/zsh/", r"C:\Git\bin\bash.exe"] {
            assert_eq!(line(&words(&["claude", "x"]), shell), None, "{shell}");
        }
        for bad in ["a\nb", "a\rb", "\t", "\x1b[A", "\u{9b}", "a\u{202e}b", "a\u{200b}b"] {
            assert_eq!(line(&words(&["claude", bad]), "/bin/zsh"), None, "{bad:?}");
            assert_eq!(line(&words(&[bad, "x"]), "/bin/zsh"), None, "{bad:?}");
        }
        // Nothing shows where these are, or they look like a blank or a new line.
        let hidden = [
            0xad, 0x34f, 0x61c, 0x115f, 0x1160, 0x17b4, 0x17b5, 0x180b, 0x180f, 0x200f, 0x2028, 0x2029, 0x2060, 0x206f, 0x3164, 0xfe00,
            0xfe0f, 0xfeff, 0xffa0, 0xfff0, 0xfff8, 0x1bca0, 0x1bca3, 0x1d173, 0x1d17a, 0xe0000, 0xe0041, 0xe0fff,
        ];
        for c in hidden {
            let bad = format!("a{}b", char::from_u32(c).unwrap());
            assert_eq!(line(&words(&["claude", &bad]), "/bin/zsh"), None, "{c:x}");
        }
        for c in [0xac, 0xae, 0x2010, 0x2030, 0x3000, 0x3163, 0xfffd, 0x1f600, 0xe1000] {
            let good = format!("a{}b", char::from_u32(c).unwrap());
            assert!(line(&words(&["claude", &good]), "/bin/zsh").is_some(), "{c:x}");
        }
        // It would set a variable and run the next word.
        assert_eq!(line(&words(&["a=b", "x"]), "/bin/zsh"), None);
        assert_eq!(line(&words(&["", "x"]), "/bin/zsh"), None);
        assert_eq!(line(&[], "/bin/zsh"), None);
    }

    #[test]
    fn only_a_plain_name_waits_as_a_command() {
        let of = |argv0: &str| Snapshot { resume: Some(saved::Resume { argv: words(&[argv0, "x"]), cwd: None, at: 1 }), ..Default::default() };
        for shell in ["/bin/zsh", "/bin/bash", "/opt/bin/fish"] {
            for (argv0, name) in [("pi", "pi"), ("/opt/my tools/pi-2.0", "pi-2.0")] {
                assert_eq!(waiting(&of(argv0), shell).as_deref(), Some(name), "{shell}");
            }
            for argv0 in ["/x/a;b", "/x/a b", "/x/$(id)", "/x/it's", "/x/a\nb", "/x/a=b", "/x/=b", "/x/~", "/x/中文", "/x/", "/x/-"] {
                assert_eq!(waiting(&of(argv0), shell), None, "{shell} {argv0:?}");
            }
        }
        // Its quotes are not known.
        assert_eq!(waiting(&of("pi"), "/bin/sh"), None);
        // One that may not be stored, and none at all.
        let secret = saved::Resume { argv: words(&["pi", "--token=x"]), cwd: None, at: 1 };
        assert_eq!(waiting(&Snapshot { resume: Some(secret), ..Default::default() }, "/bin/zsh"), None);
        assert_eq!(waiting(&Snapshot::default(), "/bin/zsh"), None);
        // The command it had goes before it, then that one's program.
        let s = Snapshot { prog: Some("claude".into()), ..of("pi") };
        assert_eq!(waiting(&s, "/bin/zsh").as_deref(), Some("claude"));
        assert_eq!(waiting(&Snapshot { cmd: Some("claude -c".into()), ..s }, "/bin/zsh").as_deref(), Some("claude -c"));
    }

    #[test]
    fn a_line_that_would_be_cut_is_not_filled() {
        // Bytes, with the quotes: "a 'b…'", and three for each of these characters.
        for (word, fits) in [("x".repeat(998), true), ("x".repeat(999), false), (format!("{} ", "x".repeat(995)), true), (format!("{} ", "x".repeat(996)), false), ("中".repeat(332), true), ("中".repeat(333), false)] {
            let got = line(&words(&["a", &word]), "/bin/zsh", UTF8);
            assert_eq!(got.is_some(), fits, "{} {:?}", word.len(), got.map(|l| l.len()));
        }
        // Nor the command it had: as it was, and with what the table adds.
        let guess = |cmd: &str| fill(&Snapshot { cmd: Some(cmd.into()), prog: Some("a".into()), ..Default::default() }, "/bin/zsh", UTF8, |_| true).map(|f| f.text.len());
        assert_eq!(guess(&"x".repeat(1000)), Some(1000));
        assert_eq!(guess(&"x".repeat(1001)), None);
        assert_eq!(guess(&"中".repeat(334)), None);
        assert_eq!(guess(&format!("claude --model {}", "x".repeat(974))), Some(1000));
        assert_eq!(guess(&format!("claude --model {}", "x".repeat(975))), None);
    }

    #[test]
    fn a_bash_that_takes_bytes_for_keys_gets_only_ascii() {
        let mut s = Snapshot {
            cmd: Some("echo 中".into()),
            prog: Some("echo".into()),
            resume: Some(saved::Resume { argv: words(&["claude", "不"]), cwd: None, at: 1 }),
            ..Default::default()
        };
        let got = |s: &Snapshot, shell: &str, utf8: &dyn Fn() -> bool| fill(s, shell, utf8, |_| true).map(|f| f.text);
        assert_eq!(got(&s, "/bin/bash", &|| false), None);
        assert_eq!(got(&s, "/bin/sh", &|| false), None);
        assert_eq!(got(&s, "/bin/bash", UTF8).as_deref(), Some("claude '不'"));
        assert_eq!(got(&s, "/bin/sh", UTF8).as_deref(), Some("echo 中"));
        assert_eq!(got(&s, "/bin/zsh", UNASKED).as_deref(), Some("claude '不'"));
        // The next there is may do.
        s.cmd = Some("claude".into());
        assert_eq!(got(&s, "/bin/bash", &|| false).as_deref(), Some("claude --continue"));
        s.resume = Some(saved::Resume { argv: words(&["claude", "it's"]), cwd: None, at: 1 });
        assert_eq!(got(&s, "/bin/bash", UNASKED).as_deref(), Some(r"claude 'it'\''s'"));
    }

    #[test]
    fn a_locale_is_utf8_by_its_name() {
        for name in ["en_US.UTF-8", "zh_CN.utf8", "C.Utf-8", "UTF-8", "de_DE.UTF-8@euro"] {
            assert!(named_utf8(name), "{name}");
        }
        for name in ["", "C", "POSIX", "en_US", "en_US.ISO8859-1", "zh_CN.GBK"] {
            assert!(!named_utf8(name) && !is_utf8(name), "{name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_utf8_locale_counts_only_when_it_is_installed() {
        // Those `locale -a` lists, when it is there.
        let out = std::process::Command::new("locale").arg("-a").output().map(|o| o.stdout).unwrap_or_default();
        let here = String::from_utf8_lossy(&out).into_owned();
        for name in ["C.UTF-8", "en_US.UTF-8", "C.utf8", "en_US.utf8"].into_iter().filter(|n| here.lines().any(|l| l == *n)) {
            assert!(is_utf8(name), "{name}");
        }
        #[cfg(target_os = "macos")]
        assert!(is_utf8("en_US.UTF-8"));
        // musl takes any name, and reads UTF-8 in all of them.
        #[cfg(not(target_env = "musl"))]
        assert!(!is_utf8("xx_XX.UTF-8"));
        assert!(!is_utf8("en_US.UTF-8\0"));
    }

    #[test]
    fn the_locale_is_the_first_that_says_something() {
        let of = |vars: &[(&str, &str)]| locale(|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()));
        assert_eq!(of(&[]), "");
        assert_eq!(of(&[("LANG", "a")]), "a");
        assert_eq!(of(&[("LANG", "a"), ("LC_CTYPE", "b")]), "b");
        assert_eq!(of(&[("LANG", "a"), ("LC_CTYPE", "b"), ("LC_ALL", "C")]), "C");
        assert_eq!(of(&[("LANG", "a"), ("LC_CTYPE", ""), ("LC_ALL", "")]), "a");
    }

    #[test]
    fn fill_takes_the_first_there_is() {
        let resume = |argv: &[&str], cwd: Option<&str>| Some(saved::Resume { argv: words(argv), cwd: cwd.map(Into::into), at: 1 });
        let is_dir = |d: &str| d == "/w";
        let got = |s: &Snapshot| fill(s, "/bin/zsh", UTF8, is_dir);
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
        assert_eq!(fill(&s, "/bin/sh", UTF8, is_dir), guess("claude --model opus --continue"));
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
    fn a_command_that_only_starts_a_program_asks_nothing() {
        for c in [
            "claude", "/usr/local/bin/claude --model opus", "claude -c", "claude --resume 0b5c1d2e-3f4a", "claude -r 'my session'",
            "claude ''", "claude --", "claude 2>log", "claude && make", "codex", "codex -m o3 -C ~/x", "codex resume --last", "codex resume 0b5c",
            "opencode", "opencode ~/proj", "opencode -s ses_1 ~/proj", "opencode --prompt", "opencode . && git rebase",
        ] {
            assert_eq!(asked(c), Asked::Program(None), "{c}");
        }
    }

    #[test]
    fn a_prompt_behind_the_program_is_what_is_asked() {
        for (c, prompt) in [
            ("claude '修崩溃'", "修崩溃"),
            ("claude 修崩溃", "修崩溃"),
            ("claude --model opus \"fix the bug\"", "fix the bug"),
            ("claude -p 'fix it' | tee log", "fix it"),
            ("claude -c 'go on'", "go on"),
            ("claude --verbose -- --not-a-flag is 'a flag'", "--not-a-flag is a flag"),
            ("codex -m o3 'fix it'", "fix it"),
            ("opencode ~/proj -p 'fix it'", "fix it"),
            ("opencode --prompt='a = b' ~/proj", "a = b"),
        ] {
            assert_eq!(asked(c), Asked::Program(Some(prompt.into())), "{c}");
        }
    }

    #[test]
    fn any_other_command_is_what_it_says() {
        for c in ["cargo test", "", "cd x && claude", "codex exec 'fix it'", "claude mcp add x", "claude --output-format json 'x'", "opencode run 'x'", "vim claude"] {
            assert_eq!(asked(c), Asked::Other, "{c}");
        }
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
