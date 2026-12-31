//! A command typed into a Windows shell (Windows PowerShell 5.1, PowerShell 7, cmd), written so that the program reads
//! back each of its words exactly: its command line split as the C runtime and `CommandLineToArgvW` split it.
//!
//! PowerShell does not hand a program its words as they are. It writes each one on the command line as text: in `"…"`
//! when it holds a blank that is not between `"`, and a `"` inside it is never escaped (Windows PowerShell 5.1 always;
//! PowerShell 7 in its `Legacy` passing, which 7.3+ also uses for `.cmd` and `.bat` files). So agy got
//! `{agentMode:accept-edits,…}` for its `--settings` JSON on Windows PowerShell 5.1 (win-host-launch, 2026-12-31).
//!
//! Here a word that is not plain is given to PowerShell as it is to be on the command line (`"` written `\"`, and
//! blanks between `"`), and PowerShell 7 is asked for its Legacy passing for this one command, in a script block of
//! its own, so that it writes the word as it is. Windows PowerShell 5.1 counts every `"` when it looks for a blank
//! outside them (PowerShell 7 leaves out one after a backslash): a blank after an odd number of `"` in a word
//! (`x="1 2"`) cannot get through it at all. Such a command goes after `--%`, where 5.1 writes the rest of the
//! line as it is: the words, written as the program reads them, are put in `$env:RAPP_ARGS` first and the line ends in
//! `--% %RAPP_ARGS%`, which 5.1 expands once, after it looked for a `|`.
//!
//! A program named bare (`claude`, no directory, no extension) is the `.exe` or `.cmd` that `Get-Command
//! -CommandType Application` finds for it, never a script: npm puts `claude.ps1` next to `claude.cmd`, PowerShell
//! finds the script first, and where the execution policy is Restricted (Windows' own, on WinMan) it refuses to run
//! it; a script would also get `--%` as a word. The name itself only when there is no such program (a function, a
//! script alone).

use super::launch_win::quote_arg;

/// The Windows shells a line is typed into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinShell {
    /// `powershell.exe`, 5.1.
    WindowsPowerShell,
    /// `pwsh.exe`, 7.
    Pwsh,
    Cmd,
}

impl WinShell {
    /// By the shell's path or its program name, with `.exe` or without, in any case.
    pub fn of(shell: &str) -> Option<WinShell> {
        let base = shell.rsplit(['/', '\\']).next().unwrap_or(shell).to_ascii_lowercase();
        match base.strip_suffix(".exe").unwrap_or(&base) {
            "powershell" => Some(WinShell::WindowsPowerShell),
            "pwsh" => Some(WinShell::Pwsh),
            "cmd" => Some(WinShell::Cmd),
            _ => None,
        }
    }
}

/// `s` between PowerShell's single quotes: each of the characters it takes for one (`'` and the typographic ones)
/// doubled.
pub fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// Whether every way PowerShell passes words gets `w` to the program as it is, between single quotes: not empty
/// (PowerShell drops an empty word), no `"`, and no trailing backslash after a blank (5.1 puts such a word in `"…"`
/// without doubling it, and the backslash takes the closing `"`).
pub fn as_is(w: &str) -> bool {
    !w.is_empty() && !w.contains('"') && !(w.ends_with('\\') && w.chars().any(char::is_whitespace))
}

/// `w` as it is to be on the command line (the C runtime's rules), in a form PowerShell's Legacy passing writes there
/// as it is: no blank at all, or every blank between `"` that PowerShell 7 counts. A trailing backslash goes after the
/// closing `"`, where it is one by itself and PowerShell 7 does not double it.
fn native(w: &str) -> String {
    if w.is_empty() {
        return "\"\"".into();
    }
    let blank = w.chars().any(char::is_whitespace);
    let core = if blank { w.trim_end_matches('\\') } else { w };
    let mut out = String::with_capacity(w.len() + 8);
    if blank {
        out.push('"');
    }
    let mut backslashes = 0usize;
    for c in core.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(c);
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes));
    if blank {
        out.push('"');
        out.push_str(&w[core.len()..]);
    }
    out
}

/// Whether Windows PowerShell 5.1 writes [`native`] of `w` as it is: each blank after an even number of `"` in `w`.
fn fits_51(w: &str) -> bool {
    let mut quotes = 0usize;
    for c in w.chars() {
        match c {
            '"' => quotes += 1,
            c if c.is_whitespace() && quotes % 2 == 1 => return false,
            _ => {}
        }
    }
    true
}

/// How a PowerShell line names `prog`: a bare name (no directory, no extension, no wildcard) as the `.exe` or `.cmd`
/// `Get-Command -CommandType Application` finds first, or the name itself when there is none (the module's notes); a
/// path, or a name with its extension, as it is.
pub fn ps_prog(prog: &str) -> String {
    let q = ps_quote(prog);
    let bare = !prog.is_empty()
        && !prog.contains(['\\', '/', ':', '*', '?', '[', ']'])
        && std::path::Path::new(prog).extension().is_none();
    match bare {
        true => format!("$((@(Get-Command -Name {q} -CommandType Application -TotalCount 1 -ErrorAction Ignore) + {q})[0])"),
        false => q,
    }
}

/// A PowerShell statement that runs a program. `tail`: it ends with `--%` and what follows it, which runs to the end of
/// the line: nothing may come after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PsCall {
    pub text: String,
    pub tail: bool,
}

/// The variable that holds the words after `--%` (the module's notes).
pub const ARGS_VAR: &str = "RAPP_ARGS";

/// `argv` (the program first) as one PowerShell statement that runs it in `shell`, either PowerShell when it is none,
/// with each word as it is. None for an empty `argv`, and for a line break in a word that needs `--%` (it would end
/// the line). A `.cmd` program has cmd read its words once more: `&` and the like that are not between `"` for cmd
/// (it turns them on and off at every `"`, `\"` too) still do something there.
pub fn ps_call(argv: &[String], shell: Option<WinShell>) -> Option<PsCall> {
    let (prog, args) = argv.split_first()?;
    let call = |words: Vec<String>| format!("& {} {}", ps_prog(prog), words.join(" "));
    if args.iter().all(|a| as_is(a)) {
        let words = args.iter().map(|a| ps_quote(a)).collect();
        return Some(PsCall { text: call(words).trim_end().to_string(), tail: false });
    }
    if shell == Some(WinShell::WindowsPowerShell) && !args.iter().all(|a| fits_51(a)) {
        if args.iter().any(|a| a.contains(['\r', '\n'])) {
            return None;
        }
        let rest = args.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ");
        let text = format!(
            "$env:{ARGS_VAR} = {}; & {} --% %{ARGS_VAR}%",
            ps_quote(&rest),
            ps_prog(prog)
        );
        return Some(PsCall { text, tail: true });
    }
    let words: Vec<String> = args.iter().map(|a| ps_quote(&native(a))).collect();
    let text = match shell {
        // 5.1 has only the Legacy passing.
        Some(WinShell::WindowsPowerShell) => call(words),
        _ => format!("& {{ $PSNativeCommandArgumentPassing = 'Legacy'; {} }}", call(words)),
    };
    Some(PsCall { text, tail: false })
}

/// cmd's own characters outside its quotes: each goes behind a `^`.
const CMD_SPECIAL: &str = "&|<>^()%";

/// `text`, a command line, for cmd: its own characters outside its quotes (cmd turns them on and off at every `"`)
/// behind a `^`. None when a `%` falls between them and `strict`: cmd expands `%NAME%` there, and nothing escapes it.
fn cmd_escape(text: &str, strict: bool) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 8);
    let mut inside = false;
    for c in text.chars() {
        match c {
            '"' => inside = !inside,
            '%' if inside && strict => return None,
            '%' if inside => {}
            c if !inside && CMD_SPECIAL.contains(c) => out.push('^'),
            _ => {}
        }
        out.push(c);
    }
    Some(out)
}

/// `argv` as a line for cmd.exe, each word as the C runtime reads it back. None as [`cmd_escape`] says, and for an
/// empty `argv`. A `.cmd` or `.bat` program has cmd read its words once more (`%*`): `&` and the like outside `"`
/// in them still do something there.
pub fn cmd_line(argv: &[String]) -> Option<String> {
    if argv.is_empty() {
        return None;
    }
    cmd_escape(&argv.iter().map(|w| quote_arg(w)).collect::<Vec<_>>().join(" "), true)
}

/// The line that goes to the directory `dir`, and there runs `argv` if it got there, for the shell called `shell`
/// (its program name or path; either PowerShell when it is none or not known here).
pub fn cd_and_run(dir: &str, argv: &[String], shell: Option<&str>) -> String {
    let name = shell.map(|s| s.rsplit(['/', '\\']).next().unwrap_or(s).to_ascii_lowercase());
    let name = name.as_deref().map(|n| n.strip_suffix(".exe").unwrap_or(n));
    if matches!(name, Some("bash" | "sh")) {
        let words: Vec<String> = argv.iter().map(|w| super::launch::quote(w)).collect();
        return format!("cd {} && {}", super::launch::quote(dir), words.join(" "));
    }
    let shell = shell.and_then(WinShell::of);
    if shell == Some(WinShell::Cmd) {
        // cmd has no hook: the Host is not typed into it. A `%` between quotes goes as it is, expanded if it names a
        // variable.
        let lossy = |t: &str| cmd_escape(t, false).unwrap_or_default();
        let run = argv.iter().map(|w| quote_arg(w)).collect::<Vec<_>>().join(" ");
        return format!("cd /d {} && {}", lossy(&quote_arg(dir)), lossy(&run));
    }
    let dir = ps_quote(dir);
    match ps_call(argv, shell) {
        Some(PsCall { text, tail: true }) => format!("Set-Location -LiteralPath {dir} -ErrorAction Stop; {text}"),
        Some(PsCall { text, tail: false }) => format!("Set-Location -LiteralPath {dir}; if ($?) {{ {text} }}"),
        // A line break in a word: the settings refuse that already. As PowerShell 7 would have it.
        None => match ps_call(argv, Some(WinShell::Pwsh)) {
            Some(c) => format!("Set-Location -LiteralPath {dir}; if ($?) {{ {} }}", c.text),
            None => format!("Set-Location -LiteralPath {dir}"),
        },
    }
}

/// How each shell turns a line into the program's words, for the tests here and elsewhere: what PowerShell's sources
/// (`NativeCommandParameterBinder`, 5.1 as in v6.0.0-alpha.7, 7 as in master) and cmd do, then the C runtime's split.
#[cfg(test)]
pub(crate) mod sim {
    /// How PowerShell writes words on a command line.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum Passing {
        /// Windows PowerShell 5.1: every `"` counted, a trailing backslash not doubled.
        Ps51,
        /// PowerShell 7's Legacy: a `"` after a backslash not counted, trailing backslashes doubled.
        Legacy7,
        /// PowerShell 7.3+'s own: every word exactly (it escapes), for a `.exe`.
        Standard,
    }

    /// The C runtime's split of a command line (the program left out), as the Universal CRT does it.
    pub fn split(line: &str) -> Vec<String> {
        let c: Vec<char> = line.chars().collect();
        let (mut i, mut out) = (0usize, Vec::new());
        loop {
            while i < c.len() && (c[i] == ' ' || c[i] == '\t') {
                i += 1;
            }
            if i >= c.len() {
                return out;
            }
            let (mut arg, mut inside) = (String::new(), false);
            while i < c.len() {
                let mut n = 0;
                while i < c.len() && c[i] == '\\' {
                    n += 1;
                    i += 1;
                }
                if i < c.len() && c[i] == '"' {
                    arg.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        arg.push('"');
                        i += 1;
                    } else if inside && c.get(i + 1) == Some(&'"') {
                        arg.push('"');
                        i += 2;
                    } else {
                        inside = !inside;
                        i += 1;
                    }
                    continue;
                }
                arg.extend(std::iter::repeat_n('\\', n));
                if i >= c.len() || (!inside && (c[i] == ' ' || c[i] == '\t')) {
                    break;
                }
                arg.push(c[i]);
                i += 1;
            }
            out.push(arg);
        }
    }

    fn needs_quotes(arg: &str, backslash_aware: bool) -> bool {
        let (mut quotes, mut after_backslash) = (0, false);
        for c in arg.chars() {
            if c == '"' && !(backslash_aware && after_backslash) {
                quotes += 1;
            } else if c.is_whitespace() && quotes % 2 == 0 {
                return true;
            }
            after_backslash = c == '\\';
        }
        false
    }

    /// What PowerShell writes after the program for the words `args` (their values).
    pub fn ps_command_line(args: &[String], passing: Passing) -> String {
        let mut out = String::new();
        for a in args {
            if a.is_empty() && passing != Passing::Standard {
                continue;
            }
            out.push(' ');
            match passing {
                Passing::Standard => out.push_str(&super::quote_arg(a)),
                Passing::Ps51 if needs_quotes(a, false) => out.push_str(&format!("\"{a}\"")),
                Passing::Legacy7 if needs_quotes(a, true) => {
                    let trailing = a.len() - a.trim_end_matches('\\').len();
                    out.push_str(&format!("\"{a}{}\"", "\\".repeat(trailing)));
                }
                _ => out.push_str(a),
            }
        }
        out
    }

    /// The program and words of the last `& '…'` call in a PowerShell line as written by [`super`]: single-quoted
    /// words, or the text after `--%`. `(program, words, verbatim)`; `legacy`: whether the call asks for the Legacy
    /// passing.
    pub struct Call {
        pub prog: String,
        pub words: Vec<String>,
        pub verbatim: Option<String>,
        pub legacy: bool,
        /// The program is the `.exe` or `.cmd` `Get-Command -CommandType Application` finds by its name.
        pub found: bool,
    }

    /// `line` with the program written as [`super::ps_prog`] writes a bare name put back as that name, and whether it was.
    fn unfind(line: &str) -> (String, bool) {
        const AT: &str = "$((@(Get-Command -Name ";
        let Some(at) = line.find(AT) else { return (line.to_string(), false) };
        let rest = &line[at + AT.len()..];
        let c: Vec<char> = rest.chars().collect();
        assert_eq!(c[0], '\'', "{line}");
        let mut end = 1;
        loop {
            if c[end] == '\'' {
                if c.get(end + 1) == Some(&'\'') {
                    end += 2;
                    continue;
                }
                break;
            }
            end += 1;
        }
        let q: String = c[..=end].iter().collect();
        let tail = format!("{q} -CommandType Application -TotalCount 1 -ErrorAction Ignore) + {q})[0])");
        assert!(rest.starts_with(&tail), "{line}");
        (format!("{}{q}{}", &line[..at], &rest[tail.len()..]), true)
    }

    pub fn ps_parse(line: &str) -> Call {
        let (line, found) = unfind(line);
        let line = line.as_str();
        let c: Vec<char> = line.chars().collect();
        let single = |ch: char| matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}');
        let mut toks: Vec<(bool, String)> = Vec::new();
        let mut i = 0;
        while i < c.len() {
            if c[i] == ' ' {
                i += 1;
            } else if single(c[i]) {
                let mut s = String::new();
                i += 1;
                loop {
                    assert!(i < c.len(), "unterminated: {line}");
                    if single(c[i]) {
                        if c.get(i + 1).is_some_and(|n| single(*n)) {
                            s.push(c[i + 1]);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    s.push(c[i]);
                    i += 1;
                }
                toks.push((true, s));
            } else if line[c[..i].iter().map(|ch| ch.len_utf8()).sum::<usize>()..].starts_with("--% ") {
                let at: usize = c[..i + 4].iter().map(|ch| ch.len_utf8()).sum();
                toks.push((false, "--%".into()));
                toks.push((false, line[at..].to_string()));
                break;
            } else {
                let mut s = String::new();
                while i < c.len() && c[i] != ' ' && !single(c[i]) {
                    s.push(c[i]);
                    i += 1;
                }
                toks.push((false, s));
            }
        }
        // `& '…'`, else a program written bare as the first word.
        let at = (0..toks.len()).rev().find(|&k| toks[k] == (false, "&".into()) && toks.get(k + 1).is_some_and(|t| t.0));
        let (prog, mut k) = match at {
            Some(at) => (toks[at + 1].1.clone(), at + 2),
            None => (toks[0].1.clone(), 1),
        };
        let mut words = Vec::new();
        let mut verbatim = None;
        while k < toks.len() {
            match &toks[k] {
                (true, w) => words.push(w.clone()),
                (false, t) if t == "--%" => {
                    verbatim = Some(toks[k + 1].1.clone());
                    break;
                }
                (false, t) if t == "}" || t.ends_with(';') => break,
                // A plain word written bare.
                (false, t) => words.push(t.clone()),
            }
            k += 1;
        }
        // `$env:RAPP_ARGS = '…'; & (Get-Command -Name '<prog>' …) --% %RAPP_ARGS%`.
        let var = format!("$env:{}", super::ARGS_VAR);
        if let Some(k) = toks.iter().position(|t| *t == (false, var.clone())) {
            assert_eq!(toks[k + 1], (false, "=".into()), "{line}");
            let after = toks.iter().position(|t| *t == (false, "--%".into())).map(|at| toks[at + 1].1.as_str());
            assert_eq!(after, Some(format!("%{}%", super::ARGS_VAR).as_str()), "{line}");
            verbatim = Some(toks[k + 2].1.clone());
            return Call { prog, words, verbatim, legacy: false, found };
        }
        Call { prog, words, verbatim, legacy: line.contains("& { $PSNativeCommandArgumentPassing = 'Legacy'; & "), found }
    }

    /// The words the program reads, for a line typed into PowerShell (`pwsh`: 7.3+, else 5.1); `cmd_file`: the
    /// program is a `.cmd`, which 7.3+ passes in Legacy.
    pub fn ps_argv(line: &str, pwsh: bool, cmd_file: bool) -> (String, Vec<String>) {
        let call = ps_parse(line);
        if let Some(v) = call.verbatim {
            // What 5.1 writes after `--%` (the variable expanded once).
            return (call.prog, split(&v));
        }
        let passing = match (pwsh, call.legacy || cmd_file) {
            (false, _) => Passing::Ps51,
            (true, true) => Passing::Legacy7,
            (true, false) => Passing::Standard,
        };
        (call.prog, split(&ps_command_line(&call.words, passing)))
    }

    /// The words the program reads, for a line typed at cmd's prompt: its carets taken out (a `%` that is not behind one
    /// would be expanded, `&` and the like would do something), the program's word left out.
    pub fn cmd_argv(line: &str) -> Vec<String> {
        let mut out = String::new();
        let (mut inside, mut caret) = (false, false);
        for c in line.chars() {
            if caret {
                out.push(c);
                caret = false;
                continue;
            }
            match c {
                '"' => inside = !inside,
                '^' if !inside => {
                    caret = true;
                    continue;
                }
                '%' => panic!("% not escaped in {line}"),
                c if !inside && "&|<>()".contains(c) => panic!("{c} not escaped in {line}"),
                _ => {}
            }
            out.push(c);
        }
        let mut words = split(&out);
        words.remove(0);
        words
    }
}

#[cfg(test)]
mod tests {
    use super::sim::*;
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// agy's settings as the Host settings page writes them (gui host_settings_model.dart `agyDefaultSettings`).
    const AGY: &str = r#"{"agentMode":"accept-edits","enableTerminalSandbox":false,"toolPermission":"request-review","permissions":{"allow":["command(rapp)"]}}"#;

    /// Words that are hard to hand on, each alone after a program.
    const HARD: [&str; 25] = [
        AGY,
        r#"{"a": "b c"}"#,
        r#"instructions="be brief""#,
        r#"x="1 2" y"#,
        r#"p="a | 50%""#,
        "a b",
        r"C:\a b\",
        r"C:\a b\\",
        r"C:\a\",
        "",
        "\"",
        r#"\""#,
        r#"a\\"b"#,
        r#"a\\" b"#,
        "it's",
        "it\u{2019}s",
        "50%",
        "%PATH%",
        "a&b",
        "a|b",
        "(x)",
        "^",
        "中 文",
        "tab\there",
        "\u{3000}",
    ];

    #[test]
    fn the_shell_by_its_path_or_name() {
        assert_eq!(WinShell::of(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"), Some(WinShell::WindowsPowerShell));
        assert_eq!(WinShell::of("PowerShell"), Some(WinShell::WindowsPowerShell));
        assert_eq!(WinShell::of(r"C:\Program Files\PowerShell\7\pwsh.exe"), Some(WinShell::Pwsh));
        assert_eq!(WinShell::of("CMD.EXE"), Some(WinShell::Cmd));
        assert_eq!(WinShell::of("bash"), None);
    }

    #[test]
    fn single_quotes_of_every_kind_are_doubled() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(ps_quote("it\u{2019}s \u{2018}x\u{201b}"), "'it\u{2019}\u{2019}s \u{2018}\u{2018}x\u{201b}\u{201b}'");
        assert_eq!(ps_parse(&format!("& {}", ps_quote("a\u{2019}'b"))).prog, "a\u{2019}'b");
    }

    /// What was typed on 2026-12-31 on WinMan: 5.1 took out every `"`.
    #[test]
    fn the_old_line_lost_agys_quotes_on_windows_powershell() {
        let old = format!("& 'agy' '--settings' {}", ps_quote(AGY));
        let (_, got) = ps_argv(&old, false, false);
        assert_eq!(got[1], r#"{agentMode:accept-edits,enableTerminalSandbox:false,toolPermission:request-review,permissions:{allow:[command(rapp)]}}"#);
    }

    #[test]
    fn every_powershell_hands_on_every_word() {
        for w in HARD {
            let argv = v(&["agy", "--settings", w]);
            for (shell, pwsh) in [(Some(WinShell::WindowsPowerShell), false), (Some(WinShell::Pwsh), true), (None, false), (None, true)] {
                let call = ps_call(&argv, shell).unwrap();
                // The shell not known: either PowerShell gets it, but for what only `--%` takes through 5.1.
                if shell.is_none() && !pwsh && !fits_51(w) {
                    continue;
                }
                for cmd_file in [false, true] {
                    let (prog, got) = ps_argv(&call.text, pwsh, cmd_file);
                    assert_eq!((prog.as_str(), &got[..]), ("agy", &argv[1..]), "{w:?} in {shell:?} (pwsh {pwsh}, .cmd {cmd_file}): {}", call.text);
                }
            }
        }
    }

    #[test]
    fn plain_words_stay_as_they_were() {
        let argv = v(&["claude", "--model", "claude-opus-5-6", "it's", "--resume", "u-1"]);
        let want = format!("& {} '--model' 'claude-opus-5-6' 'it''s' '--resume' 'u-1'", ps_prog("claude"));
        for shell in [None, Some(WinShell::WindowsPowerShell), Some(WinShell::Pwsh)] {
            assert_eq!(ps_call(&argv, shell), Some(PsCall { text: want.clone(), tail: false }));
        }
        assert_eq!(ps_call(&v(&[r"D:\tools\agy.exe"]), None).unwrap().text, r"& 'D:\tools\agy.exe'");
        // A blank alone: every PowerShell puts the word in `"…"` itself.
        assert_eq!(ps_call(&v(&["claude.cmd", "a b", r"C:\x\"]), Some(WinShell::Pwsh)).unwrap().text, r"& 'claude.cmd' 'a b' 'C:\x\'");
    }

    #[test]
    fn what_each_powershell_is_given_for_agys_settings() {
        let argv = v(&["agy", "--settings", AGY]);
        let esc = AGY.replace('"', r#"\""#);
        let agy = ps_prog("agy");
        assert_eq!(ps_call(&argv, Some(WinShell::WindowsPowerShell)).unwrap().text, format!("& {agy} '--settings' '{esc}'"));
        assert_eq!(
            ps_call(&argv, Some(WinShell::Pwsh)).unwrap().text,
            format!("& {{ $PSNativeCommandArgumentPassing = 'Legacy'; & {agy} '--settings' '{esc}' }}")
        );
        // A blank after an odd number of `"`: 5.1 only through `--%`.
        let c = ps_call(&v(&["codex", "-c", r#"instructions="be brief""#]), Some(WinShell::WindowsPowerShell)).unwrap();
        assert_eq!(
            c,
            PsCall {
                text: r#"$env:RAPP_ARGS = '-c "instructions=\"be brief\""'; & $((@(Get-Command -Name 'codex' -CommandType Application -TotalCount 1 -ErrorAction Ignore) + 'codex')[0]) --% %RAPP_ARGS%"#.into(),
                tail: true
            }
        );
        // A `%` and a `|` stay as they are: the variable is expanded once, after the `|` was looked for.
        let c = ps_call(&v(&["codex", "-c", r#"x="50% | b""#]), Some(WinShell::WindowsPowerShell)).unwrap();
        assert_eq!(ps_argv(&c.text, false, false), ("codex".into(), v(&["-c", r#"x="50% | b""#])));
        assert_eq!(ps_call(&v(&["codex", "x=\"a\nb c\""]), Some(WinShell::WindowsPowerShell)), None, "a line break would end the line");
    }

    #[test]
    fn cmd_hands_on_every_word_it_can() {
        for w in HARD {
            let argv = v(&["claude", w]);
            match cmd_line(&argv) {
                Some(line) => assert_eq!(cmd_argv(&line), &argv[1..], "{w:?}: {line}"),
                None => assert!(quote_arg(w).contains('"') && w.contains('%'), "{w:?}"),
            }
        }
        assert_eq!(cmd_line(&v(&["echo", "hello world"])).unwrap(), r#"echo "hello world""#);
        assert_eq!(cmd_line(&v(&["echo", "a&b", "50%"])).unwrap(), "echo a^&b 50^%");
    }

    #[test]
    fn the_start_line_in_each_shell() {
        let argv = v(&["agy", "--settings", AGY]);
        let dir = r"C:\Users\newuser\rapp\agent\462920235";
        let esc = AGY.replace('"', r#"\""#);
        assert_eq!(
            cd_and_run(dir, &argv, Some("powershell")),
            format!(r"Set-Location -LiteralPath 'C:\Users\newuser\rapp\agent\462920235'; if ($?) {{ & {} '--settings' '{esc}' }}", ps_prog("agy"))
        );
        let pwsh = cd_and_run(dir, &argv, Some("pwsh"));
        assert!(pwsh.starts_with(r"Set-Location -LiteralPath 'C:\Users\newuser\rapp\agent\462920235'; if ($?) { & { $PSNativeCommandArgumentPassing = 'Legacy'; & $((@(Get-Command -Name 'agy' "), "{pwsh}");
        assert_eq!(cd_and_run(dir, &argv, None), pwsh);
        assert_eq!(ps_argv(&pwsh, true, false).1, &argv[1..]);
        assert_eq!(ps_argv(&pwsh, false, false).1, &argv[1..]);
        let cmd = cd_and_run(r"C:\R&D", &argv, Some("cmd"));
        assert!(cmd.starts_with(r"cd /d C:\R^&D && agy --settings "), "{cmd}");
        assert_eq!(cmd_argv(cmd.split_once(" && ").unwrap().1), &argv[1..]);
        assert_eq!(cd_and_run("C:/h", &v(&["agy", "a b"]), Some("bash")), "cd 'C:/h' && 'agy' 'a b'");
        assert_eq!(
            cd_and_run(r"C:\h", &v(&["codex", "-c", r#"instructions="be brief""#]), Some("powershell")),
            r#"Set-Location -LiteralPath 'C:\h' -ErrorAction Stop; $env:RAPP_ARGS = '-c "instructions=\"be brief\""'; & $((@(Get-Command -Name 'codex' -CommandType Application -TotalCount 1 -ErrorAction Ignore) + 'codex')[0]) --% %RAPP_ARGS%"#
        );
        // cmd: a `%` between quotes stays cmd's, never a PowerShell line.
        assert_eq!(cd_and_run(r"C:\a b\100%", &v(&["agy"]), Some("cmd")), r#"cd /d "C:\a b\100%" && agy"#);
    }

    /// WinMan 2026-12-31: `Get-Command claude` finds npm's `claude.ps1` first, and the execution policy is Restricted,
    /// so `& 'claude'` is refused. Every PowerShell line names a bare program by the `.exe` or `.cmd` it finds.
    #[test]
    fn a_bare_name_is_run_as_its_exe_or_cmd_never_its_ps1() {
        for words in [&["--resume", "u-1"][..], &[], &["--settings", AGY], &["-c", r#"instructions="be brief""#]] {
            let mut argv = v(&["claude"]);
            argv.extend(v(words));
            for shell in [None, Some(WinShell::WindowsPowerShell), Some(WinShell::Pwsh)] {
                let text = ps_call(&argv, shell).unwrap().text;
                let call = ps_parse(&text);
                assert_eq!((call.prog.as_str(), call.found), ("claude", true), "{shell:?}: {text}");
                let name = shell.map(|s| if s == WinShell::WindowsPowerShell { "powershell" } else { "pwsh" });
                let line = cd_and_run(r"C:\h", &argv, name);
                assert!(ps_parse(&line).found, "{line}");
            }
        }
        // A path or a name with its extension is the file itself.
        for prog in [r"D:\git\tools\agy\agy.exe", "claude.cmd", "./agy"] {
            let call = ps_parse(&ps_call(&v(&[prog, "--settings", AGY]), Some(WinShell::WindowsPowerShell)).unwrap().text);
            assert_eq!((call.prog.as_str(), call.found), (prog, false));
        }
        assert_eq!(
            ps_call(&v(&["claude"]), None).unwrap().text,
            "& $((@(Get-Command -Name 'claude' -CommandType Application -TotalCount 1 -ErrorAction Ignore) + 'claude')[0])"
        );
    }

    #[test]
    fn the_c_runtime_split() {
        assert_eq!(split(r#"a "b c" d\"e f\\"g h" """#), v(&["a", "b c", r#"d"e"#, r#"f\g h"#, ""]));
        assert_eq!(split(r#""a""b""#), v(&[r#"a"b"#]));
    }
}
