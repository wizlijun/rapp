//! A line cut into simple commands at `;`, `&&`, `||`, `|` and line ends outside quotes (spec §4.1 rules 1 and 3),
//! with quotes and backslashes taken out of the words. What cannot be seen through makes the line opaque; its commands
//! are still given, as well as they could be read, so that what is always asked is still found in it.

/// How a line was read.
#[derive(Debug, PartialEq, Default)]
pub struct Lexed {
    pub cmds: Vec<Vec<String>>,
    /// Something in it cannot be seen through (rule 3).
    pub opaque: bool,
}

/// The simple commands of `line`, or `Opaque`.
#[derive(Debug, PartialEq)]
pub enum Split {
    Cmds(Vec<Vec<String>>),
    Opaque,
}

pub fn split(line: &str) -> Split {
    let l = lex(line);
    if l.opaque {
        Split::Opaque
    } else {
        Split::Cmds(l.cmds)
    }
}

/// Shells: `-c` gives them a line of their own to run.
const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "fish", "dash", "ksh", "tcsh"];
/// What runs other commands from words rapp cannot see.
const RUNNERS: [&str; 5] = ["eval", "exec", "source", ".", "xargs"];
/// What makes `find` delete or run something.
const FIND_ACTS: [&str; 5] = ["-delete", "-exec", "-execdir", "-ok", "-okdir"];

// `end_word!` leaves `in_word` right for the next word, also after the last.
#[allow(unused_assignments)]
pub fn lex(line: &str) -> Lexed {
    let mut out = Lexed::default();
    let mut cmd: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    // A redirection whose target comes next: whether writing to it is harmless only if it is /dev/null.
    let mut redirect = false;
    macro_rules! end_word {
        () => {
            if in_word {
                let w = std::mem::take(&mut word);
                if std::mem::take(&mut redirect) {
                    if w != "/dev/null" {
                        out.opaque = true;
                    }
                } else {
                    cmd.push(w);
                }
                in_word = false;
            }
        };
    }
    macro_rules! end_cmd {
        () => {
            end_word!();
            if !cmd.is_empty() {
                out.cmds.push(std::mem::take(&mut cmd));
            }
        };
    }
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            ' ' | '\t' => end_word!(),
            '\\' => {
                match next {
                    Some('\n') => {}
                    Some('\r') if chars.get(i + 2) == Some(&'\n') => i += 1,
                    Some(n) => {
                        word.push(n);
                        in_word = true;
                    }
                    None => {
                        word.push('\\');
                        in_word = true;
                    }
                }
                i += 1;
            }
            '\'' => {
                in_word = true;
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    word.push(chars[i]);
                    i += 1;
                }
                if i == chars.len() {
                    out.opaque = true;
                }
            }
            '"' => {
                in_word = true;
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    match (chars[i], chars.get(i + 1)) {
                        ('\\', Some('\n')) => i += 1,
                        ('\\', Some(&n)) if matches!(n, '"' | '\\' | '$' | '`') => {
                            word.push(n);
                            i += 1;
                        }
                        ('$', Some('(')) | ('`', _) => {
                            out.opaque = true;
                            word.push(chars[i]);
                        }
                        (ch, _) => word.push(ch),
                    }
                    i += 1;
                }
                if i == chars.len() {
                    out.opaque = true;
                }
            }
            ';' | '\n' | '\r' => {
                end_cmd!();
            }
            '&' if next == Some('&') => {
                end_cmd!();
                i += 1;
            }
            '&' if next == Some('>') => {
                // `&>`, `&>>`: both outputs to a file.
                end_word!();
                redirect = true;
                i += if chars.get(i + 2) == Some(&'>') { 2 } else { 1 };
            }
            '&' => {
                // In the background: what it does next is not seen.
                out.opaque = true;
                end_cmd!();
            }
            '|' => {
                end_cmd!();
                if matches!(next, Some('|') | Some('&')) {
                    i += 1;
                }
            }
            '$' if next == Some('(') => {
                out.opaque = true;
                word.push(c);
                in_word = true;
            }
            '`' | '(' | ')' => {
                // Command substitution, a subshell.
                out.opaque = true;
                word.push(c);
                in_word = true;
            }
            '<' if matches!(next, Some('(') | Some('<')) => {
                out.opaque = true;
                word.push(c);
                in_word = true;
            }
            '<' => {
                // Reading from a file: the file is no word of the command.
                end_word!();
                i += 1;
                while i < chars.len() && chars[i] == ' ' {
                    i += 1;
                }
                while i < chars.len() && !matches!(chars[i], ' ' | '\t' | ';' | '|' | '&' | '\n') {
                    i += 1;
                }
                continue;
            }
            '>' => {
                if word.chars().all(|d| d.is_ascii_digit()) && in_word {
                    // `2>`: the digits name the output.
                    word.clear();
                    in_word = false;
                } else {
                    end_word!();
                }
                let mut j = i + 1;
                if matches!(chars.get(j), Some('>') | Some('|')) {
                    j += 1;
                }
                if chars.get(j) == Some(&'&') {
                    // `>&2`, `2>&1`, `>&-`: to another output.
                    j += 1;
                    let start = j;
                    while chars.get(j).is_some_and(|d| d.is_ascii_digit() || *d == '-') {
                        j += 1;
                    }
                    if j == start {
                        redirect = true;
                    }
                } else {
                    redirect = true;
                }
                i = j;
                continue;
            }
            _ => {
                word.push(c);
                in_word = true;
            }
        }
        i += 1;
    }
    end_cmd!();
    if redirect {
        // A redirection with nothing after it.
        out.opaque = true;
    }
    if out.cmds.iter().any(|c| opaque_cmd(c)) {
        out.opaque = true;
    }
    out
}

/// Rule 3, of one simple command: a leading `NAME=value`, a runner, a shell given `-c`, `find` that deletes or runs.
fn opaque_cmd(cmd: &[String]) -> bool {
    if cmd.first().is_some_and(|w| is_assignment(w)) {
        return true;
    }
    let cmds = [cmd, super::never::unwrap(cmd)];
    cmds.iter().any(|c| {
        let prog = c.first().map(|p| prog_name(p)).unwrap_or_default();
        RUNNERS.contains(&prog)
            || c.iter().any(|w| prog_name(w) == "xargs")
            || (SHELLS.contains(&prog) && c[1..].iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains('c')))
            || (prog == "find" && c[1..].iter().any(|w| FIND_ACTS.contains(&w.as_str())))
            // `env -S 'a b'` cuts a word of its own into a command.
            || (prog == "env" && c[1..].iter().any(|w| w == "-S" || w.starts_with("--split-string") || (w.starts_with('-') && !w.starts_with("--") && w.contains('S'))))
    })
}

/// `NAME=value`.
pub fn is_assignment(w: &str) -> bool {
    w.split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !n.starts_with(|c: char| c.is_ascii_digit()))
}

/// The file name of a program word.
pub fn prog_name(w: &str) -> &str {
    let base = w.rsplit(['/', '\\']).next().unwrap_or(w);
    #[cfg(windows)]
    if base.len() > 4 && base.as_bytes()[base.len() - 4..].eq_ignore_ascii_case(b".exe") {
        return &base[..base.len() - 4];
    }
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmds(line: &str) -> Vec<Vec<String>> {
        match split(line) {
            Split::Cmds(c) => c,
            Split::Opaque => panic!("opaque: {line:?}"),
        }
    }

    fn words(s: &[&str]) -> Vec<String> {
        s.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn splits_on_operators_outside_quotes() {
        assert_eq!(cmds("a; b && c || d | e").len(), 5);
        assert_eq!(cmds(r#"echo 'a;b' "c|d""#), [words(&["echo", "a;b", "c|d"])]);
        assert_eq!(cmds(r"echo a\ b"), [words(&["echo", "a b"])]);
        assert_eq!(cmds("ls < in.txt | wc -l"), [words(&["ls"]), words(&["wc", "-l"])]);
        assert_eq!(cmds("echo ''"), [words(&["echo", ""])]);
    }

    #[test]
    fn opaque_constructs() {
        for line in [
            "echo $(date)",
            "echo \"$(date)\"",
            "echo `date`",
            "diff <(ls a) b",
            "tee >(cat)",
            "cat <<EOF",
            "cat <<<x",
            "eval ls",
            "exec ls",
            "source x.sh",
            ". x.sh",
            "sh -c 'ls'",
            "bash -lc ls",
            "zsh -c ls",
            "fish -c ls",
            "ls | xargs rm",
            "A=1 ls",
            "sleep 1 &",
            "sleep 1 & ls",
            "echo 'a",
            "echo \"a",
            "ls > f",
            "ls >> f",
            "ls &> f",
            "ls 2> f",
            "ls >",
            "(cd x && ls)",
            "find . -delete",
            "find . -exec rm {} \\;",
            "nice sh -c ls",
        ] {
            assert_eq!(split(line), Split::Opaque, "{line}");
        }
    }

    #[test]
    fn harmless_redirections() {
        for line in ["ls > /dev/null", "ls 2>&1", "ls 2>/dev/null", "ls >&2", "ls &>/dev/null", "ls | cat"] {
            assert!(matches!(split(line), Split::Cmds(_)), "{line}");
        }
        assert_eq!(cmds("ls 2>&1 | wc"), [words(&["ls"]), words(&["wc"])]);
        assert_eq!(cmds("env A=1 ls"), [words(&["env", "A=1", "ls"])], "only a leading one is opaque");
    }

    #[test]
    fn lines_and_continuations() {
        // As a shell reads it: a backslash at a line end joins, with nothing between.
        assert_eq!(cmds("ls\\\nrm x"), [words(&["lsrm", "x"])]);
        let joined = cmds("ls \\\nrm x");
        assert_eq!(joined, [words(&["ls", "rm", "x"])]);
        assert_eq!(cmds("ls\nrm x").len(), 2);
        assert_eq!(cmds("ls\r\nrm x").len(), 2);
        assert_eq!(cmds("ls   \t "), [words(&["ls"])]);
        assert_eq!(cmds("ls\u{3000}-la"), [words(&["ls\u{3000}-la"])], "a full-width space is no gap");
    }

    #[test]
    fn an_opaque_line_still_has_its_commands() {
        let l = lex("sudo $(x) && rm -rf /");
        assert!(l.opaque);
        assert_eq!(l.cmds, [words(&["sudo", "$(x)"]), words(&["rm", "-rf", "/"])]);
    }
}
