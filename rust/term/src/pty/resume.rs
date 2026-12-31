//! What a restored terminal pre-types: the command it was running, rewritten for programs that can take up where
//! they left off: the conversation it had, when its handle is known (`claude --resume <id>`, `codex resume <tag>`), else
//! the last one there (`claude --continue`, `codex resume --last`). A prompt given on the old command line (a positional
//! word, or the value of an option) is dropped, so it is not sent again. The rules are one table, to add programs to.
//! A command the program itself reported for this (OSC 7577) goes before all that, as it is.
//!
//! The handles come from here too: `pin` starts a program with an id of ours, `split_convo` finds one on a command line.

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
    /// The option that starts it in a conversation with an id of ours (`pin`).
    pin: Option<&'static str>,
    /// The command that names its conversation, typed in it with the name behind.
    rename: Option<&'static str>,
    /// How it takes up one conversation by its handle.
    back: Option<Back>,
    /// The arguments that have it list its conversations, a row each that begins with the id and ends with the name: for a
    /// program that takes up an id only, the id of the one a tag named is looked up there ([`id_named`]).
    list: Option<&'static [&'static str]>,
    /// Its handles are UUIDs only: any other value of its way back names no one conversation (gemini's `--resume 5` is the
    /// fifth of its list, which moves; `latest` the last one).
    uuid: bool,
    /// When its conversation is not known, the last one where it starts is taken up after a boot if it is the only one of its
    /// program in that directory on the list (boot-resume spec §5, [`alone`]).
    alone: bool,
}

/// How a program takes up one conversation by its handle ([`saved::Convo`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Back {
    /// This option with the handle behind, at the end. `name`: a tag will do too, not only an id.
    Opt { opt: &'static str, name: bool },
    /// This subcommand with the handle behind, right after the program. A tag only.
    Sub { word: &'static str },
}

impl Back {
    /// Whether it takes a handle of this kind (`id` or `tag`).
    fn takes(self, how: &str) -> bool {
        match self {
            Back::Opt { name, .. } => how == "id" || (name && how == "tag"),
            Back::Sub { .. } => how == "tag",
        }
    }
}

enum Words {
    /// A prompt; so is the value of one of `prompt`.
    Prompt { prompt: &'static [&'static str] },
    /// The directory to work in, which is kept; a command whose first such word is one of `subs` is another program
    /// and stays as it is. The prompt is the value of one of `prompt`.
    Dir { subs: &'static [&'static str], prompt: &'static [&'static str] },
}

enum How {
    /// Append this option, unless one of these (or `flag=…`) is already there.
    Append(&'static str, &'static [&'static str]),
    /// Insert these words after the program, unless its first argument is the first of them already.
    Sub(&'static [&'static str]),
    /// Nothing takes up the last conversation: the command stays as it is. These options name one.
    Keep(&'static [&'static str]),
}

const TABLE: &[Resume] = &[
    Resume {
        prog: "claude",
        how: How::Append("--continue", &["-c", "--continue", "-r", "--resume", "--session-id"]),
        value_options: &[
            "--model",
            "--effort",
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
        words: Words::Prompt { prompt: &[] },
        pin: Some("--session-id"),
        rename: Some("/rename"),
        back: Some(Back::Opt { opt: "--resume", name: true }),
        list: None,
        uuid: false,
        alone: false,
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
        words: Words::Prompt { prompt: &[] },
        pin: None,
        rename: Some("/rename"),
        back: Some(Back::Sub { word: "resume" }),
        list: None,
        uuid: false,
        alone: false,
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
        pin: Some("-s"),
        rename: None,
        back: Some(Back::Opt { opt: "-s", name: false }),
        list: None,
        uuid: false,
        alone: false,
    },
    // Antigravity: `--continue` is the last conversation in the directory it starts in. It takes a name, but no name will
    // take one up: `--conversation <name>` opens an empty one and says nothing.
    Resume {
        prog: "agy",
        how: How::Append("--continue", &["-c", "--continue", "--conversation", "-r", "--resume"]),
        value_options: &[
            "--add-dir",
            "--agent",
            "--effort",
            "--mode",
            "--model",
            "--project",
            "--settings",
            "--log-file",
            "--input-format",
            "--output-format",
            "--json-schema",
            "--print-timeout",
            "-i",
            "--prompt-interactive",
            "-p",
            "--print",
            "--prompt",
        ],
        // It takes no word of its own; a prompt is the value of an option.
        words: Words::Dir {
            subs: &[
                "acp", "agent", "agents", "changelog", "conversations", "help", "install", "login", "logout", "mcp", "mic-serve",
                "models", "plugin", "plugins", "remote-control", "update", "usage",
            ],
            prompt: &["-i", "--prompt-interactive", "-p", "--print", "--prompt"],
        },
        pin: None,
        rename: Some("/rename"),
        back: Some(Back::Opt { opt: "--conversation", name: false }),
        list: Some(&["conversations", "list", "--limit", "0"]),
        uuid: false,
        alone: true,
    },
    // dsh-tui (0.3.0-rc.3): `--resume session-<uuid>` only, no "the last one", and no id of ours to start with. The id is
    // the one its screen shows at the start (`<model> • session-<uuid>`, [`dsh_session`]).
    Resume {
        prog: "dsh-tui",
        how: How::Keep(&["--resume"]),
        value_options: &["--preset", "--patch"],
        words: Words::Dir { subs: &["plugin"], prompt: &[] },
        pin: None,
        rename: None,
        back: Some(Back::Opt { opt: "--resume", name: false }),
        list: None,
        uuid: false,
        alone: false,
    },
    // Gemini CLI (0.74.1, by its `--help` and its code): `--session-id <id>` starts a new conversation with an id of ours, and
    // `--resume <UUID>` takes one up; a number there is a place in its list, which moves, and `latest` (also `--resume` alone) is
    // the last one in the directory it starts in. Those three, and `--session-file`, do not go together. It has no command that
    // names a conversation: `/chat save <tag>` keeps a checkpoint, which `--resume` does not take. A prompt is a word of its own,
    // or the value of `-i` (and then it stays) or `-p` (and then it answers and ends).
    Resume {
        prog: "gemini",
        how: How::Append("--resume latest", &["-r", "--resume", "--session-id", "--session-file"]),
        value_options: &[
            "-m",
            "--model",
            "-p",
            "--prompt",
            "-i",
            "--prompt-interactive",
            "-w",
            "--worktree",
            "--approval-mode",
            "--policy",
            "--admin-policy",
            "--allowed-mcp-server-names",
            "--allowed-tools",
            "-e",
            "--extensions",
            "--session-file",
            "--delete-session",
            "--include-directories",
            "-o",
            "--output-format",
        ],
        words: Words::Prompt { prompt: &["-p", "--prompt", "-i", "--prompt-interactive"] },
        pin: Some("--session-id"),
        rename: None,
        back: Some(Back::Opt { opt: "--resume", name: false }),
        list: None,
        uuid: true,
        alone: true,
    },
];

/// The conversation dsh-tui shows it is in on `row`, a row of its screen at the start: `deepseek-flash • session-<uuid>`.
pub fn dsh_session(row: &str) -> Option<saved::Convo> {
    let (model, id) = row.trim().split_once(" • ")?;
    let uuid = id.strip_prefix("session-")?;
    (!model.is_empty() && !model.contains(char::is_whitespace) && is_uuid(uuid))
        .then(|| saved::Convo { prog: "dsh-tui".into(), how: "id".into(), value: id.into() })
}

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
    /// Which conversation it takes up: `reported` (the program said), `id` or `tag` (the one it had, by its handle),
    /// `latest` (the last one where it starts, which may be another), `none` (it is no program in the table).
    pub how: &'static str,
}

/// What a terminal restored from `s`, which runs `shell`, gets: the command its program reported, if that can be typed
/// there and its directory `is_dir` still; else the one it had, through the table: with the handle of its conversation
/// when the program takes that, else for the last one; none if that cannot either. `utf8`: whether the shell will read
/// UTF-8, only asked when it matters.
pub fn fill(s: &Snapshot, shell: &str, utf8: &dyn Fn() -> bool, is_dir: impl Fn(&str) -> bool) -> Option<Fill> {
    // Checked again: the file may have been edited.
    let usable = |r: &&saved::Resume| r.ok() && r.cwd.as_deref().is_none_or(is_dir);
    let reported = s.resume.as_ref().filter(usable).and_then(|r| {
        Some(Fill { text: line(&r.argv, shell, utf8)?, cwd: r.cwd.clone(), reported: true, how: "reported" })
    });
    reported.or_else(|| {
        let cmd = s.cmd.as_ref().or(s.prog.as_ref())?;
        let back = s.convo.as_ref().and_then(|c| by_handle(cmd, c, shell)).filter(|(t, _)| arrives(t, shell, utf8));
        if let Some((text, how)) = back {
            return Some(Fill { text, cwd: None, reported: false, how });
        }
        let text = Some(prefill(cmd)).filter(|t| arrives(t, shell, utf8))?;
        // Rewritten by the table, or told to go on there already.
        let how = if text != *cmd || matches!(asked(cmd), Asked::Program(_)) { "latest" } else { "none" };
        Some(Fill { text, cwd: None, reported: false, how })
    })
}

/// `cmd` rewritten to take up the conversation `c` in `shell`, and of which kind the handle is; none when its program is
/// not `c`'s, does not take that kind, or the handle cannot be typed.
fn by_handle(cmd: &str, c: &saved::Convo, shell: &str) -> Option<(String, &'static str)> {
    let words = split(cmd);
    let r = known(words.get(prog_at(&words)?)?)?;
    let back = r.back.filter(|_| c.prog == r.prog)?;
    let how = ["id", "tag"].into_iter().find(|h| *h == c.how)?;
    if !back.takes(how) || !tag_ok(&c.value) || (r.uuid && !is_uuid(&c.value)) {
        return None;
    }
    let value = crate::serve::commands::quote_words(std::slice::from_ref(&c.value), base(shell) == "fish")?;
    Some((rewrite(cmd, Some((back, &value)))?, how))
}

/// The words that start a conversation over in any program of the table, typed as the first word of a message.
const STARTS_OVER: [&str; 5] = ["/clear", "/resume", "/new", "/sessions", "/continue"];

/// Whether `text`, sent to a program, has it go on in another conversation.
pub fn starts_over(text: &str) -> bool {
    text.split_whitespace().next().is_some_and(|w| STARTS_OVER.contains(&w))
}

/// Whether `name` can be a tag to take a conversation up by: 1 to 64 characters that all show, not only blanks, and not
/// one that would be taken for an option.
pub fn tag_ok(name: &str) -> bool {
    (1..=64).contains(&name.chars().count())
        && !name.starts_with('-')
        && !name.trim().is_empty()
        && !name.chars().any(|c| c.is_control() || hidden(c))
}

/// The command that names the conversation of the program `prog` (a name, or a path to it), if it has one.
pub fn rename_of(prog: &str) -> Option<&'static str> {
    entry(prog)?.rename
}

/// The program of the table that `prog` (a name, or a path to it) is, when it is one whose last conversation is taken up after
/// a boot only alone in its directory (boot-resume spec §5): its name, to tell two of them apart from others.
pub fn alone(prog: &str) -> Option<&'static str> {
    entry(prog).filter(|r| r.alone).map(|r| r.prog)
}

/// The arguments that have the program `prog` list its conversations, when a name it was given will not take one up: the id
/// is looked up there ([`id_named`]).
pub fn list_of(prog: &str) -> Option<&'static [&'static str]> {
    entry(prog)?.list
}

/// The id of the one conversation named `name` in `rows`, what [`list_of`] printed: the first word of the only row that has
/// the shape of a UUID there and ends in the name, after a blank. None when no row does, or more than one.
pub fn id_named(rows: &str, name: &str) -> Option<String> {
    let mut found = rows.lines().map(str::trim_end).filter_map(|row| {
        let id = row.split_whitespace().next().filter(|w| is_uuid(w))?;
        row.strip_suffix(name).filter(|r| r.ends_with(char::is_whitespace) && r.len() > id.len()).map(|_| id.to_string())
    });
    let id = found.next()?;
    found.next().is_none().then_some(id)
}

/// The variables a command line sets for its program ([`prefix`]): each name and its value, quotes taken off.
pub fn variables(cmd: &str) -> Vec<(String, String)> {
    let words = split(cmd);
    let at = prefix(&words).unwrap_or(0);
    words[..at].iter().filter(|w| sets_variable(w)).filter_map(|w| w.split_once('=')).map(|(n, v)| (n.to_string(), unquote(v))).collect()
}

/// `argv` with an id of ours for its conversation right after the program, and that id; none when its program takes none,
/// or is told which conversation already, or is not started for one (a subcommand). `hex32` gives 32 random hex digits.
pub fn pin(argv: &[String], hex32: &mut dyn FnMut() -> String) -> Option<(Vec<String>, saved::Convo)> {
    // As the shell gets them: a word that has to be quoted sets no variable.
    let typed = argv.iter().map(|a| crate::serve::commands::quote_words(std::slice::from_ref(a), false)).collect::<Option<Vec<_>>>()?;
    let at = prog_at(&typed)?;
    let (first, args) = argv[at..].split_first()?;
    let r = entry(first)?;
    let opt = r.pin?;
    if args.iter().any(|a| is_flag(a, convo_flags(r))) || asked(&typed.join(" ")) == Asked::Other {
        return None;
    }
    let hex = Some(hex32().to_ascii_lowercase()).filter(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    // What each takes: claude a UUID, opencode its own kind of id.
    let id = if r.prog == "opencode" { format!("ses_rapp{hex}") } else { uuid4(&hex) };
    let mut out = argv[..=at].to_vec();
    out.extend([opt.to_string(), id.clone()]);
    out.extend(args.iter().cloned());
    Some((out, saved::Convo { prog: r.prog.into(), how: "id".into(), value: id }))
}

/// `argv` (a program's words, as `pin` takes them) made to take up the conversation `c` by its handle, where the table's way
/// back puts it: with the Host's start command, the one rApp pinned (Host apply-now spec §4). None when its program is not `c`'s,
/// takes no handle of that kind, is told which conversation already, is not started for one (a subcommand), or is given a
/// prompt, which would be sent again.
pub fn back_argv(argv: &[String], c: &saved::Convo) -> Option<Vec<String>> {
    let typed = argv.iter().map(|a| crate::serve::commands::quote_words(std::slice::from_ref(a), false)).collect::<Option<Vec<_>>>()?;
    let at = prog_at(&typed)?;
    let (first, args) = argv[at..].split_first()?;
    let r = entry(first).filter(|r| r.prog == c.prog)?;
    let back = r.back.filter(|b| b.takes(&c.how))?;
    if !tag_ok(&c.value) || (r.uuid && !is_uuid(&c.value)) || args.iter().any(|a| is_flag(a, convo_flags(r))) || asked(&typed.join(" ")) != Asked::Program(None) {
        return None;
    }
    let mut out = argv[..=at].to_vec();
    match back {
        Back::Opt { opt, .. } => {
            out.extend(args.iter().cloned());
            out.extend([opt.to_string(), c.value.clone()]);
        }
        Back::Sub { word } => {
            out.extend([word.to_string(), c.value.clone()]);
            out.extend(args.iter().cloned());
        }
    }
    Some(out)
}

/// A version 4 UUID of 32 lowercase hex digits: the version and variant digits put in.
fn uuid4(hex: &str) -> String {
    let mut h = hex.as_bytes().to_vec();
    h[12] = b'4';
    h[16] = b"89ab"[(h[16] as char).to_digit(16).unwrap_or(0) as usize % 4];
    let h = String::from_utf8(h).unwrap_or_default();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// Whether `s` has the shape of a UUID.
fn is_uuid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}

/// The options of a program in the table whose value is a prompt.
fn prompt_options(r: &Resume) -> &'static [&'static str] {
    match r.words {
        Words::Prompt { prompt } | Words::Dir { prompt, .. } => prompt,
    }
}

/// The options of a program in the table that say which conversation it is to go on with.
fn convo_flags(r: &Resume) -> &'static [&'static str] {
    match r.how {
        How::Append(_, already) | How::Keep(already) => already,
        How::Sub(_) => &[],
    }
}

/// The command line `line` without the words that name a conversation of its program (one in the table), and that
/// conversation; the rest as it was written. The line as it is, and none, when it names none.
pub fn split_convo(line: &str) -> (String, Option<saved::Convo>) {
    let words = split(line);
    let found = (|| {
        let at = prog_at(&words)?;
        let (first, args) = words[at..].split_first()?;
        let r = known(first)?;
        let back = r.back?;
        let convo = |how: &str, value: String| saved::Convo { prog: r.prog.into(), how: how.into(), value };
        let mut out = words[..=at].to_vec();
        let mut found = None;
        let mut i = 0;
        while let Some(&w) = args.get(i) {
            let bare = unquote(w);
            // What follows is another command, or the prompt.
            if has_operator(w) || (bare == "--" && matches!(r.words, Words::Prompt { .. })) {
                out.extend(&args[i..]);
                break;
            }
            let next = args.get(i + 1).filter(|n| !has_operator(n)).map(|n| unquote(n)).filter(|n| !n.starts_with('-'));
            if let (Back::Sub { word }, 0) = (back, i) {
                if bare == word {
                    if let Some(v) = next {
                        found = Some(convo("tag", v));
                        i += 2;
                        continue;
                    }
                }
            }
            if let Some(f) = convo_flags(r).iter().find(|f| SESSION.contains(f) && is_flag(&bare, &[f])) {
                let value = match bare.split_once('=') {
                    Some((_, v)) => Some(v.to_string()).filter(|v| !v.is_empty()).map(|v| (v, 1)),
                    None => next.map(|v| (v, 2)),
                };
                // A value that names no one conversation is left in the line.
                if let Some((v, used)) = value.filter(|(v, _)| !r.uuid || is_uuid(v)) {
                    let id = r.pin == Some(*f) || !matches!(back, Back::Opt { name: true, .. }) || is_uuid(&v);
                    found = Some(convo(if id { "id" } else { "tag" }, v));
                    i += used;
                    continue;
                }
            }
            out.push(w);
            i += 1;
            if r.value_options.contains(&bare.as_str()) {
                if let Some(v) = args.get(i).filter(|n| !has_operator(n)) {
                    out.push(v);
                    i += 1;
                }
            }
        }
        Some((out.join(" "), found?))
    })();
    match found {
        Some((rest, c)) => (rest, Some(c)),
        None => (line.to_string(), None),
    }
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
    let b = shell.rsplit(['/', '\\']).next().unwrap_or_default();
    crate::id::without_exe(b)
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
    let name = base(shell).to_ascii_lowercase();
    if !matches!(name.as_str(), "zsh" | "bash" | "fish" | "powershell" | "pwsh" | "cmd") {
        return None;
    }
    // With a `=` the first word would set a variable, and the next one be run.
    argv.first().filter(|p| !p.is_empty() && !p.contains('='))?;
    if argv.iter().flat_map(|a| a.chars()).any(|c| c.is_control() || hidden(c)) {
        return None;
    }
    crate::serve::commands::quote_words_for(argv, shell).filter(|l| arrives(l, shell, utf8))
}

/// The subcommands of `prog` as the table knows them: only those of a program whose other words are a directory.
pub(crate) fn subcommands(prog: &str) -> &'static [&'static str] {
    match TABLE.iter().find(|r| r.prog == prog).map(|r| &r.words) {
        Some(Words::Dir { subs, .. }) => subs,
        _ => &[],
    }
}

/// The program in the table that a command with the first word `first` starts.
fn known(first: &str) -> Option<&'static Resume> {
    entry(&unquote(first))
}

/// Where the program is among the words of a command line (as written, quotes kept): behind a leading `env` (by any path) and
/// the `NAME=value` words that set variables for it. None when no program follows, or `env` is given an option.
pub(crate) fn prog_at<S: AsRef<str>>(words: &[S]) -> Option<usize> {
    prefix(words).ok().filter(|&at| at < words.len())
}

/// How many words a command line begins with that set variables for its program: a leading `env` (by any path) and the
/// `NAME=value` words behind it. The error: `env` is given an option (`-i`, `-u NAME`…), which is not followed here. The one
/// place this is told, for the table and for what is kept of a command ([`behind_variables`]).
fn prefix<S: AsRef<str>>(words: &[S]) -> Result<usize, ()> {
    let env = words.first().is_some_and(|w| unquote(w.as_ref()).rsplit('/').next() == Some("env"));
    for (i, w) in words.iter().enumerate().skip(usize::from(env)) {
        let w = w.as_ref();
        if env && w.starts_with('-') {
            return Err(());
        }
        if !sets_variable(w) {
            return Ok(i);
        }
    }
    Ok(words.len())
}

/// The command line `line` taken apart where its program starts ([`prefix`]): the values of the variables set before it, as
/// written, and the line from the program on (empty when none follows). None when it begins with an `env` given an option.
pub(crate) fn behind_variables(line: &str) -> Option<(Vec<&str>, &str)> {
    let words = split(line);
    let at = prefix(&words).ok()?;
    let values = words[..at].iter().filter(|w| sets_variable(w)).filter_map(|w| w.split_once('=').map(|(_, v)| v)).collect();
    // The words are pieces of the line.
    let rest = words.get(at).map_or("", |w| &line[w.as_ptr() as usize - line.as_ptr() as usize..]);
    Some((values, rest))
}

/// Whether the word, as written, sets a variable: a name of letters, digits and `_` that does not begin with a digit, then `=`.
fn sets_variable(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.bytes().next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// The program in the table called `name`, or with a path to it; a Windows one by its path with `\\` too, and with an `.exe`
/// or `.cmd` (npm's shim) after it.
fn entry(name: &str) -> Option<&'static Resume> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let base = [".exe", ".cmd"]
        .iter()
        .find_map(|x| base.len().checked_sub(x.len()).filter(|&at| base.is_char_boundary(at) && base[at..].eq_ignore_ascii_case(x)).map(|at| &base[..at]))
        .unwrap_or(base);
    TABLE.iter().find(|r| base == r.prog)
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
const SESSION: [&str; 6] = ["-r", "--resume", "-s", "--session", "--session-id", "--conversation"];

/// What the command line `cmd` is for.
pub fn asked(cmd: &str) -> Asked {
    let words = split(cmd);
    let Some((first, args)) = prog_at(&words).and_then(|at| words[at..].split_first()) else { return Asked::Other };
    let Some(r) = known(first) else { return Asked::Other };
    let prompt = |p: String| Asked::Program(Some(p).filter(|p| !p.trim().is_empty()));
    // What follows an operator is another command, or a file.
    let mut args = args.iter().copied().take_while(|w| !has_operator(w));
    let mut first_word = true;
    while let Some(w) = args.next() {
        let bare = unquote(w);
        match r.words {
            Words::Prompt { .. } if bare == "--" => return prompt(args.map(unquote).collect::<Vec<_>>().join(" ")),
            _ if is_one_of(w, prompt_options(r)) => {
                let value = bare.split_once('=').map(|(_, v)| v.to_string());
                return prompt(value.or_else(|| args.next().map(unquote)).unwrap_or_default());
            }
            _ if bare.starts_with('-') => {
                // A session's value, of an option that is this program's (gemini's `-s` is `--sandbox`, and takes none).
                let session = SESSION.contains(&bare.as_str()) && convo_flags(r).contains(&bare.as_str());
                if r.value_options.contains(&bare.as_str()) || session {
                    args.next();
                }
            }
            Words::Prompt { .. } if matches!(r.how, How::Sub(sub) if bare == sub[0]) => return Asked::Program(None),
            // A subcommand (`codex exec`, `claude mcp`), or the value of an option that is not in the table.
            Words::Prompt { .. } if w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') => return Asked::Other,
            Words::Prompt { .. } => return prompt(bare),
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
    rewrite(cmd, None).unwrap_or_else(|| cmd.to_string())
}

/// `cmd` of a program in the table, without its prompt, to take up the last conversation where it starts; or, with
/// `back`, the one of that handle (typed as it is), in place of the way it was taken up before. None: `cmd` stays as it is
/// (another program, a subcommand, a longer line; or, without `back`, it says how to go on already).
fn rewrite(cmd: &str, back: Option<(Back, &str)>) -> Option<String> {
    let words = split(cmd);
    let at = prog_at(&words)?;
    let (first, mut args) = words[at..].split_first()?;
    let r = known(first)?;
    match r.how {
        How::Append(_, already) | How::Keep(already) if back.is_none() && args.iter().any(|w| is_one_of(w, already)) => return None,
        How::Sub(sub) if args.first().is_some_and(|w| unquote(w) == sub[0]) => {
            back?;
            // Its own subcommand, with what it went on with: ours takes their place.
            let with = args.get(1).is_some_and(|w| !has_operator(w) && (unquote(w) == sub[1] || !unquote(w).starts_with('-')));
            args = &args[if with { 2 } else { 1 }..];
        }
        _ => {}
    }
    // What sets the program's variables stays as it was written.
    let mut out: Vec<String> = words[..=at].iter().map(|w| w.to_string()).collect();
    match (back, &r.how) {
        (Some((Back::Sub { word }, value)), _) => out.extend([word.to_string(), value.to_string()]),
        (None, How::Sub(sub)) => out.extend(sub.iter().map(|w| w.to_string())),
        _ => {}
    }
    // What follows an operator is another command.
    if matches!(r.words, Words::Dir { .. }) && args.iter().any(|w| has_operator(w)) {
        return None;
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
                Words::Prompt { .. } => break,
                // An option put behind it would be taken for a word.
                Words::Dir { .. } => return None,
            }
        }
        if bare.starts_with('-') {
            if back.is_some() && is_one_of(w, convo_flags(r)) {
                // How it was told to go on before: dropped. A session's value goes with it; where the other words are
                // a prompt, that is dropped anyway.
                let valued = SESSION.contains(&bare.as_str()) && matches!(r.words, Words::Dir { .. });
                value_next = valued.then_some(false);
                continue;
            }
            let keep = !is_one_of(w, prompt_options(r));
            value_next = r.value_options.contains(&bare.as_str()).then_some(keep);
            if keep {
                out.push(w.to_string());
            }
        } else if let Words::Dir { subs, .. } = r.words {
            if first_word && subs.contains(&bare.as_str()) {
                return None;
            }
            first_word = false;
            out.push(w.to_string());
        }
        // Any other word is a prompt: dropped.
    }
    match (back, &r.how) {
        (Some((Back::Opt { opt, .. }, value)), _) => out.extend([opt.to_string(), value.to_string()]),
        (None, How::Append(opt, _)) => out.push(opt.to_string()),
        _ => {}
    }
    Some(out.join(" "))
}

/// Whether the word is one of `flags`, alone or as `flag=value`.
fn is_one_of(word: &str, flags: &[&str]) -> bool {
    is_flag(&unquote(word), flags)
}

/// [`is_one_of`] for a word without quotes.
fn is_flag(bare: &str, flags: &[&str]) -> bool {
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
    fn dsh_tui_takes_up_the_session_its_screen_showed() {
        let id = "session-0425eeb3-68a0-4cd5-bd20-304719318f32";
        let c = dsh_session(&format!(" deepseek-flash • {id}")).unwrap();
        assert_eq!((c.prog.as_str(), c.how.as_str(), c.value.as_str()), ("dsh-tui", "id", id));
        for row in ["deepseek-flash • session-x", &format!("• {id}"), &format!("a b • {id}"), &format!("deepseek-flash · high · {id}"), &format!("deepseek-flash • {id} x")] {
            assert_eq!(dsh_session(row), None, "{row}");
        }
        let snap = |cmd: &str, convo: Option<saved::Convo>| Snapshot { cmd: Some(cmd.into()), prog: Some("dsh-tui".into()), convo, ..Default::default() };
        let filled = |s: Snapshot| fill(&s, "/bin/zsh", UTF8, |_| true).map(|f| f.text);
        assert_eq!(filled(snap("dsh-tui", Some(c.clone()))), Some(format!("dsh-tui --resume {id}")));
        assert_eq!(filled(snap("dsh-tui --preset workspace-write", Some(c.clone()))), Some(format!("dsh-tui --preset workspace-write --resume {id}")));
        // The one it was taken up with before gives way to the one it was in.
        assert_eq!(filled(snap("dsh-tui --resume session-0", Some(c.clone()))), Some(format!("dsh-tui --resume {id}")));
        // Not known: as it was, as there is no "the last one".
        assert_eq!(filled(snap("dsh-tui", None)), Some("dsh-tui".into()));
        assert_eq!(filled(snap("dsh-tui --resume session-0", None)), Some("dsh-tui --resume session-0".into()));
        assert_eq!(split_convo(&format!("dsh-tui --resume {id}")), ("dsh-tui".into(), Some(c)));
    }

    #[test]
    fn each_shell_has_its_quotes() {
        let argv = words(&["claude", "--resume=x", "a b", r"a\b", "it's"]);
        for shell in ["zsh", "/bin/bash", r"C:\Git\bin\bash.exe"] {
            assert_eq!(line(&argv, shell, UNASKED).unwrap(), r"claude --resume=x 'a b' 'a\b' 'it'\''s'", "{shell}");
        }
        assert_eq!(line(&argv, "/opt/bin/fish", UNASKED).unwrap(), r"claude --resume=x 'a b' 'a\\b' 'it\'s'");
        assert_eq!(
            line(&words(&["claude", "--resume", "id-1"]), r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", UTF8),
            Some(format!("& {} '--resume' 'id-1'", crate::pty::win_words::ps_prog("claude")))
        );
        assert_eq!(
            line(&words(&[r"C:\Program Files\claude.exe", "--resume", "a b"]), r"C:\Program Files\PowerShell\7\pwsh.exe", UTF8),
            Some("& 'C:\\Program Files\\claude.exe' '--resume' 'a b'".into())
        );
        assert_eq!(
            line(&words(&["claude", "--resume", "a b"]), r"C:\Windows\System32\cmd.exe", UTF8),
            Some("claude --resume \"a b\"".into())
        );
    }

    #[test]
    fn what_is_not_filled() {
        let line = |argv: &[String], shell: &str| line(argv, shell, UTF8);
        assert_eq!(line(&words(&["claude", "x"]), "/bin/zsh").as_deref(), Some("claude x"));
        for shell in ["/bin/sh", "tcsh", "", "/bin/zsh/", r"C:\Git\bin\tcsh.exe"] {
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
        let guess = |text: &str| Some(Fill { text: text.into(), cwd: None, reported: false, how: "latest" });
        let mut s = Snapshot {
            cmd: Some("claude --model opus".into()),
            prog: Some("claude".into()),
            resume: resume(&["claude", "--model", "a b"], Some("/w")),
            ..Default::default()
        };
        // As it was reported: no `--continue` is added.
        let whole = Fill { text: "claude --model 'a b'".into(), cwd: Some("/w".into()), reported: true, how: "reported" };
        assert_eq!(got(&s), Some(whole));
        s.resume = resume(&["claude"], None);
        assert_eq!(got(&s), Some(Fill { text: "claude".into(), cwd: None, reported: true, how: "reported" }));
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
        assert_eq!(got(&s), Some(Fill { how: "none", ..guess("npm run dev").unwrap() }));
        s.cmd = None;
        assert_eq!(got(&s), guess("claude --continue"));
        s.prog = None;
        assert_eq!(got(&s), None);
        // All there is.
        s.resume = resume(&["claude"], Some("/w"));
        assert_eq!(got(&s).map(|f| f.text).as_deref(), Some("claude"));
    }

    const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";

    fn convo(prog: &str, how: &str, value: &str) -> saved::Convo {
        saved::Convo { prog: prog.into(), how: how.into(), value: value.into() }
    }

    /// `^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`
    fn is_uuid4(s: &str) -> bool {
        let b = s.as_bytes();
        b.len() == 36
            && b.iter().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { *c == b'-' } else { c.is_ascii_digit() || (b'a'..=b'f').contains(c) })
            && b[14] == b'4'
            && b"89ab".contains(&b[19])
    }

    #[test]
    fn table_has_the_three_columns() {
        let cols = |p: &str| known(p).map(|r| (r.pin, r.rename, r.back));
        assert_eq!(cols("claude"), Some((Some("--session-id"), Some("/rename"), Some(Back::Opt { opt: "--resume", name: true }))));
        assert_eq!(cols("codex"), Some((None, Some("/rename"), Some(Back::Sub { word: "resume" }))));
        assert_eq!(cols("opencode"), Some((Some("-s"), None, Some(Back::Opt { opt: "-s", name: false }))));
        assert_eq!(cols("agy"), Some((None, Some("/rename"), Some(Back::Opt { opt: "--conversation", name: false }))));
        assert_eq!([rename_of("claude"), rename_of("/opt/bin/codex"), rename_of("opencode"), rename_of("agy")], [Some("/rename"), Some("/rename"), None, Some("/rename")]);
        assert_eq!([list_of("claude"), list_of("codex"), list_of("opencode")], [None, None, None]);
        assert_eq!(list_of("/Users/x/.local/bin/agy"), Some(&["conversations", "list", "--limit", "0"][..]));
    }

    #[test]
    fn pin_adds_an_id_only_when_none_is_asked_for() {
        let pinned = |argv: &[&str]| pin(&words(argv), &mut || "0123456789abcdef0123456789abcdef".to_string());
        let (argv, c) = pinned(&["claude", "--model", "haiku"]).unwrap();
        let u = argv[2].clone();
        assert!(is_uuid4(&u), "{u}");
        assert_eq!(u, "01234567-89ab-4def-8123-456789abcdef");
        assert_eq!(argv, words(&["claude", "--session-id", &u, "--model", "haiku"]));
        assert_eq!(c, convo("claude", "id", &u));
        let (argv, c) = pinned(&["/usr/local/bin/claude"]).unwrap();
        assert_eq!((argv, c), (words(&["/usr/local/bin/claude", "--session-id", &u]), convo("claude", "id", &u)));
        let ses = "ses_rapp0123456789abcdef0123456789abcdef";
        assert_eq!(pinned(&["opencode", "~/p"]), Some((words(&["opencode", "-s", ses, "~/p"]), convo("opencode", "id", ses))));
        // Any 32 digits make a version 4 id.
        let mut n = 0u32;
        for _ in 0..64 {
            let mut hex = || {
                n += 1;
                format!("{:08x}", n.wrapping_mul(0x9e37_79b9)).repeat(4)
            };
            let (argv, _) = pin(&words(&["claude"]), &mut hex).unwrap();
            assert!(is_uuid4(&argv[2]), "{}", argv[2]);
        }
        for bad in ["", "0123", "0123456789abcdef0123456789abcdeg", "0123456789abcdef0123456789abcdef0"] {
            assert_eq!(pin(&words(&["claude"]), &mut || bad.to_string()), None, "{bad}");
        }
        for argv in [
            &["codex"][..],
            &["agy"],
            &["claude", "-c"],
            &["claude", "--resume", "x"],
            &["claude", "--session-id", "x"],
            &["claude", "--continue"],
            &["claude", "mcp", "list"],
            &["opencode", "-s", "ses_1"],
            &["opencode", "run", "x"],
            &["npm", "test"],
            &[],
        ] {
            assert_eq!(pinned(argv), None, "{argv:?}");
        }
    }

    /// A Windows start command names its program by a full path with `\\` and an `.exe` or `.cmd` (npm's shim): it is pinned
    /// and taken up as `claude` is.
    #[test]
    fn a_windows_path_is_the_program_it_names() {
        let hex = &mut || "0123456789abcdef0123456789abcdef".to_string();
        for start in [r"C:\Users\u\AppData\Roaming\npm\claude.cmd", r"C:\Tools\claude.EXE", "claude.exe", r"D:\bin\opencode.exe"] {
            let (pinned, c) = pin(&words(&[start]), hex).unwrap_or_else(|| panic!("not pinned: {start}"));
            assert_eq!(pinned[0], start);
            let back = back_argv(&words(&[start]), &c).unwrap_or_else(|| panic!("not taken up: {start}"));
            assert_eq!(back[..2], words(&[start, if c.prog == "claude" { "--resume" } else { "-s" }])[..], "{start}");
        }
        assert!(entry("claude.exe.bak").is_none() && entry(r"C:\x\claudex.cmd").is_none());
    }

    #[test]
    fn back_argv_takes_up_a_pinned_conversation() {
        let hex = &mut || "0123456789abcdef0123456789abcdef".to_string();
        for start in [&["claude"][..], &["/opt/bin/claude", "--model", "haiku"], &["opencode", "~/p"]] {
            let (_, c) = pin(&words(start), hex).unwrap();
            let back = back_argv(&words(start), &c).unwrap();
            let mut want = words(start);
            want.extend(words(&[if c.prog == "claude" { "--resume" } else { "-s" }, &c.value]));
            assert_eq!(back, want, "{start:?}");
        }
        let id = convo("claude", "id", "01234567-89ab-4def-8123-456789abcdef");
        assert_eq!(back_argv(&words(&["env", "A=1", "claude"]), &id), Some(words(&["env", "A=1", "claude", "--resume", &id.value])));
        assert_eq!(back_argv(&words(&["codex"]), &convo("codex", "tag", "t")), Some(words(&["codex", "resume", "t"])));
        for (argv, c) in [
            (&["opencode"][..], id.clone()),
            (&["claude", "--continue"], id.clone()),
            (&["claude", "--resume", "x"], id.clone()),
            (&["claude", "mcp", "list"], id.clone()),
            (&["claude", "hello"], id.clone()),
            (&["codex"], convo("codex", "id", "x")),
            (&["claude"], convo("claude", "id", "-x")),
            (&["npm"], id.clone()),
            (&[], id.clone()),
        ] {
            assert_eq!(back_argv(&words(argv), &c), None, "{argv:?} {c:?}");
        }
    }

    #[test]
    fn split_convo_finds_the_handle() {
        let ses = "ses_rapp797c67f9a2454d5687fd126c83b98e43";
        let id = "840e4324-7753-4eab-b579-eace2a6fa6fb";
        for (line, rest, handle) in [
            (format!("claude --model haiku --session-id {U}"), "claude --model haiku", Some(convo("claude", "id", U))),
            ("claude --resume rapp-1796734500T00 --model haiku".into(), "claude --model haiku", Some(convo("claude", "tag", "rapp-1796734500T00"))),
            (format!("claude --resume={id}"), "claude", Some(convo("claude", "id", id))),
            ("claude -r 'my work'".into(), "claude", Some(convo("claude", "tag", "my work"))),
            ("codex resume rapp-x -a on-request".into(), "codex -a on-request", Some(convo("codex", "tag", "rapp-x"))),
            ("codex resume --last".into(), "codex resume --last", None),
            (format!("opencode -s {ses} ~/p"), "opencode ~/p", Some(convo("opencode", "id", ses))),
            ("npm test".into(), "npm test", None),
            ("claude -c".into(), "claude -c", None),
            ("claude".into(), "claude", None),
            // What is not about the conversation stays as it was written.
            (format!("claude  --append-system-prompt 'be  brief'  --session-id {U} \"go\""), "claude --append-system-prompt 'be  brief' \"go\"", Some(convo("claude", "id", U))),
            ("claude --resume".into(), "claude --resume", None),
            ("claude --model --resume x".into(), "claude --model --resume x", None),
            ("claude --resume x && make".into(), "claude && make", Some(convo("claude", "tag", "x"))),
            ("claude -- --resume x".into(), "claude -- --resume x", None),
        ] {
            assert_eq!(split_convo(&line), (rest.to_string(), handle), "{line}");
        }
    }

    #[test]
    fn the_rest_is_kept_by_clean_cmd() {
        let line = format!("claude --model haiku --session-id {U}");
        assert_eq!(saved::clean_cmd(&line).0, None, "an id looks like a secret");
        assert_eq!(saved::clean_cmd(&split_convo(&line).0).0.as_deref(), Some("claude --model haiku"));
    }

    #[test]
    fn a_tag_is_a_name_that_can_be_typed() {
        for good in ["rapp-1796734500T00", "修 bug 的那次", "x", &"名".repeat(64), "it's \"q\""] {
            assert!(tag_ok(good), "{good}");
        }
        for bad in ["", " ", "-x", "--model", "a\nb", "a\tb", "a\u{200b}b", "\u{1b}[A", &"名".repeat(65)] {
            assert!(!tag_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn fill_goes_by_the_handle() {
        let snap = |cmd: &str, convo: Option<saved::Convo>| Snapshot { cmd: Some(cmd.into()), prog: saved::clean_cmd(cmd).1, convo, ..Default::default() };
        let got = |s: &Snapshot| fill(s, "/bin/zsh", UTF8, |_| true).map(|f| (f.text, f.how));
        let want = |text: &str, how: &'static str| Some((text.to_string(), how));
        let tag = "rapp-1796734500T00";
        let ses = "ses_rapp797c67f9a2454d5687fd126c83b98e43";
        let claude = "claude --model haiku 'fix it'";
        assert_eq!(got(&snap(claude, Some(convo("claude", "id", U)))), want(&format!("claude --model haiku --resume {U}"), "id"));
        assert_eq!(got(&snap(claude, Some(convo("claude", "tag", tag)))), want(&format!("claude --model haiku --resume {tag}"), "tag"));
        assert_eq!(got(&snap(claude, Some(convo("claude", "tag", "修 bug 的那次")))), want("claude --model haiku --resume '修 bug 的那次'", "tag"));
        assert_eq!(got(&snap(claude, Some(convo("claude", "tag", "it's")))), want(r"claude --model haiku --resume 'it'\''s'", "tag"));
        let fish = fill(&snap(claude, Some(convo("claude", "tag", r"it's a\b"))), "/opt/bin/fish", UTF8, |_| true).map(|f| f.text);
        assert_eq!(fish.as_deref(), Some(r"claude --model haiku --resume 'it\'s a\\b'"));
        let codex = "codex -a on-request -m gpt-6-luna";
        assert_eq!(got(&snap(codex, Some(convo("codex", "tag", tag)))), want(&format!("codex resume {tag} -a on-request -m gpt-6-luna"), "tag"));
        assert_eq!(got(&snap("opencode ~/p", Some(convo("opencode", "id", ses)))), want(&format!("opencode ~/p -s {ses}"), "id"));
        assert_eq!(got(&snap("opencode ~/p", Some(convo("opencode", "tag", tag)))), want("opencode ~/p --continue", "latest"));
        // How it was taken up the last time gives way to the handle.
        assert_eq!(got(&snap("claude -c --model haiku", Some(convo("claude", "tag", tag)))), want(&format!("claude --model haiku --resume {tag}"), "tag"));
        assert_eq!(got(&snap("codex resume --last -m o3", Some(convo("codex", "tag", tag)))), want(&format!("codex resume {tag} -m o3"), "tag"));
        assert_eq!(got(&snap("opencode --continue ~/p", Some(convo("opencode", "id", ses)))), want(&format!("opencode ~/p -s {ses}"), "id"));
        // No handle.
        assert_eq!(got(&snap(claude, None)), want("claude --model haiku --continue", "latest"));
        assert_eq!(got(&snap(codex, None)), want("codex resume --last -a on-request -m gpt-6-luna", "latest"));
        // One of another program, of a kind the program does not take, or that cannot be typed.
        for c in [convo("codex", "tag", tag), convo("claude", "guess", tag), convo("claude", "tag", "-x"), convo("claude", "tag", "a\nb"), convo("claude", "id", "")] {
            assert_eq!(got(&snap(claude, Some(c.clone()))), want("claude --model haiku --continue", "latest"), "{c:?}");
        }
        assert_eq!(got(&snap(codex, Some(convo("codex", "id", U)))), want("codex resume --last -a on-request -m gpt-6-luna", "latest"));
        // Not in the table.
        assert_eq!(got(&snap("npm run dev", Some(convo("claude", "id", U)))), want("npm run dev", "none"));
        assert_eq!(got(&snap("opencode run x", None)), want("opencode run x", "none"));
        // What the table makes of it all the same.
        assert_eq!(got(&snap("claude mcp list", None)), want("claude --continue", "latest"));
        // What the program reported still goes first.
        let s = Snapshot { resume: Some(saved::Resume { argv: words(&["claude", "--resume", "x"]), cwd: None, at: 1 }), ..snap(claude, Some(convo("claude", "id", U))) };
        assert_eq!(got(&s), want("claude --resume x", "reported"));
        // A line with the handle that would be cut: the next there is.
        let long = format!("claude --model {}", "x".repeat(960));
        assert_eq!(got(&snap(&long, Some(convo("claude", "id", U)))), want(&format!("{long} --continue"), "latest"));
    }

    /// A command behind `env` and variables it sets for the program: the program is the word behind them, its id goes after
    /// it, and they stay as they were written. An option of `env`'s is not followed: such a command is no program of the table.
    #[test]
    fn a_program_behind_env_and_variables() {
        let ses = "ses_rapp797c67f9a2454d5687fd126c83b98e43";
        let hex = "797c67f9a2454d5687fd126c83b98e43";
        let pinned = |argv: &[&str]| pin(&words(argv), &mut || hex.to_string()).map(|(a, c)| (a, c.how, c.value));
        let (argv, how, id) = pinned(&["FOO=1", "claude", "--model", "x"]).expect("an id behind the variable");
        assert_eq!((argv[..3].to_vec(), &argv[4..], how.as_str()), (words(&["FOO=1", "claude", "--session-id"]), &words(&["--model", "x"])[..], "id"));
        assert_eq!(argv[3], id);
        assert_eq!(
            pinned(&["env", "XDG_DATA_HOME=/x/d", "opencode", "--standalone"]),
            Some((words(&["env", "XDG_DATA_HOME=/x/d", "opencode", "-s", ses, "--standalone"]), "id".into(), ses.into()))
        );
        for none in [&["env", "-i", "X=1", "claude"][..], &["env", "-u", "X", "claude"], &["env"], &["FOO=1"], &["env", "X=1"], &["FOO=1", "npm", "test"]] {
            assert_eq!(pinned(none), None, "{none:?}");
        }
        assert_eq!(split_convo(&format!("FOO=1 claude --session-id {U} --model x")), ("FOO=1 claude --model x".to_string(), Some(convo("claude", "id", U))));
        assert_eq!(split_convo(&format!("env X=1 opencode -s {ses} --standalone")), ("env X=1 opencode --standalone".to_string(), Some(convo("opencode", "id", ses))));
        assert_eq!(split_convo("env -i X=1 claude --resume x"), ("env -i X=1 claude --resume x".to_string(), None));
        assert_eq!(asked("FOO=1 claude 'fix it'"), Asked::Program(Some("fix it".into())));
        assert_eq!(asked("env X=1 Y='a b' opencode ~/p"), Asked::Program(None));
        for other in ["env -i claude", "FOO=1 npm test", "env", "FOO=1"] {
            assert_eq!(asked(other), Asked::Other, "{other}");
        }
        assert_eq!(prefill("env X=1 opencode --standalone"), "env X=1 opencode --standalone --continue");
        assert_eq!(prefill("FOO=1 claude --model x 'fix it'"), "FOO=1 claude --model x --continue");
        assert_eq!(prefill("env X=1 codex -m o3 'hi'"), "env X=1 codex resume --last -m o3");
        assert_eq!(prefill("env -i claude"), "env -i claude");
        let snap = |cmd: &str, convo: Option<saved::Convo>| Snapshot { cmd: Some(cmd.into()), prog: saved::clean_cmd(cmd).1, convo, ..Default::default() };
        let got = |s: &Snapshot| fill(s, "/bin/zsh", UTF8, |_| true).map(|f| (f.text, f.how));
        let env = "env XDG_DATA_HOME=/x/d opencode --standalone";
        assert_eq!(got(&snap(env, Some(convo("opencode", "id", ses)))), Some((format!("{env} -s {ses}"), "id")));
        assert_eq!(got(&snap(env, None)), Some((format!("{env} --continue"), "latest")));
        assert_eq!(got(&snap("FOO=1 codex -a on-request", Some(convo("codex", "tag", "rapp-x")))), Some(("FOO=1 codex resume rapp-x -a on-request".into(), "tag")));
    }

    #[test]
    fn what_starts_over() {
        for text in ["/clear", "/resume", "/new", "/sessions", "/continue", "/clear  ", "/new foo"] {
            assert!(starts_over(text), "{text}");
        }
        for text in ["/clearx", "clear", "please /clear", "", "/rename x"] {
            assert!(!starts_over(text), "{text}");
        }
    }

    #[test]
    fn a_command_that_only_starts_a_program_asks_nothing() {
        for c in [
            "claude", "/usr/local/bin/claude --model opus", "claude --model claude-opus-5-5 --effort high", "claude -c", "claude --resume 0b5c1d2e-3f4a", "claude -r 'my session'",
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

    /// Antigravity takes up the last conversation in its directory with `--continue`, and one by its id only; a name is looked
    /// up in its list ([`id_named`]).
    #[test]
    fn agy_goes_on_by_id_or_with_the_last_one() {
        assert_eq!(prefill("agy --effort low"), "agy --effort low --continue");
        assert_eq!(prefill("agy -i 'fix it' --model m"), "agy --model m --continue");
        assert_eq!(prefill("agy --prompt-interactive=hi"), "agy --continue");
        for stays in ["agy -c", "agy --conversation=x", "agy conversations list", "agy usage", "agy -- x"] {
            assert_eq!(prefill(stays), stays);
        }
        assert_eq!(asked("agy mcp list"), Asked::Other);
        assert_eq!(asked("agy -i 'fix it'"), Asked::Program(Some("fix it".into())));
        assert_eq!(split_convo(&format!("agy --conversation={U} --effort low")), ("agy --effort low".into(), Some(convo("agy", "id", U))));
        assert_eq!(split_convo(&format!("agy -r {U}")), ("agy".into(), Some(convo("agy", "id", U))));
        let snap = |cmd: &str, convo: Option<saved::Convo>| Snapshot { cmd: Some(cmd.into()), prog: saved::clean_cmd(cmd).1, convo, ..Default::default() };
        let got = |s: &Snapshot| fill(s, "/bin/zsh", UTF8, |_| true).map(|f| (f.text, f.how));
        let want = |text: &str, how: &'static str| Some((text.to_string(), how));
        assert_eq!(got(&snap("agy --effort low", Some(convo("agy", "id", U)))), want(&format!("agy --effort low --conversation {U}"), "id"));
        assert_eq!(got(&snap(&format!("agy -c --conversation {U}"), Some(convo("agy", "id", U)))), want(&format!("agy --conversation {U}"), "id"));
        // A name will not do.
        assert_eq!(got(&snap("agy --effort low", Some(convo("agy", "tag", "rapp-x")))), want("agy --effort low --continue", "latest"));
        assert_eq!(got(&snap("env HOME=/h agy", None)), want("env HOME=/h agy --continue", "latest"));
    }

    /// Gemini CLI: started with an id of ours (`--session-id`) and taken up by it (`--resume <UUID>`); without one, the last one
    /// where it starts (`--resume latest`). A number or `latest` given to `--resume` names no one conversation.
    #[test]
    fn gemini_is_pinned_and_goes_on_by_its_id_or_with_the_last_one() {
        // The last one, the prompt dropped: a word of its own, or the value of -i or -p.
        assert_eq!(prefill("gemini"), "gemini --resume latest");
        assert_eq!(prefill("gemini -m gemini-3.1-pro 'fix it'"), "gemini -m gemini-3.1-pro --resume latest");
        assert_eq!(prefill("gemini -i 'fix it' --yolo"), "gemini --yolo --resume latest");
        assert_eq!(prefill("gemini --prompt-interactive=hi"), "gemini --resume latest");
        assert_eq!(prefill("gemini -p 'fix it' -m m"), "gemini -m m --resume latest");
        assert_eq!(prefill("gemini -s --approval-mode auto_edit"), "gemini -s --approval-mode auto_edit --resume latest");
        for stays in ["gemini -r", "gemini --resume latest", "gemini -r 5", "gemini --session-id=x", "gemini --session-file s.json"] {
            assert_eq!(prefill(stays), stays);
        }
        assert_eq!(asked("gemini -i 'fix it'"), Asked::Program(Some("fix it".into())));
        assert_eq!(asked("gemini -p='fix it'"), Asked::Program(Some("fix it".into())));
        assert_eq!(asked("gemini -s 'fix it'"), Asked::Program(Some("fix it".into())), "-s is --sandbox, without a value");
        assert_eq!(asked("gemini -m flash -r 5"), Asked::Program(None));
        for other in ["gemini mcp list", "gemini extensions install x", "gemini skills"] {
            assert_eq!(asked(other), Asked::Other, "{other}");
        }
        // Started with a UUID of ours.
        let hex = "797c67f9a2454d5687fd126c83b98e43";
        let pinned = |argv: &[&str]| pin(&words(argv), &mut || hex.to_string()).map(|(a, c)| (a, c.how, c.value));
        let (argv, how, id) = pinned(&["gemini", "-m", "flash"]).expect("an id");
        assert_eq!((argv[..2].to_vec(), &argv[3..], how.as_str()), (words(&["gemini", "--session-id"]), &words(&["-m", "flash"])[..], "id"));
        assert!(is_uuid(&id) && argv[2] == id, "{id}");
        for none in [&["gemini", "-r", "latest"][..], &["gemini", "--session-file", "s.json"], &["gemini", "mcp", "list"], &["gemini", "--session-id", U]] {
            assert_eq!(pinned(none), None, "{none:?}");
        }
        // The id on a command line; not a number, nor the last one.
        assert_eq!(split_convo(&format!("gemini --session-id {U} -m flash")), ("gemini -m flash".into(), Some(convo("gemini", "id", U))));
        assert_eq!(split_convo(&format!("gemini -r={U}")), ("gemini".into(), Some(convo("gemini", "id", U))));
        for not in ["gemini -r 5", "gemini --resume latest", "gemini --resume", "gemini -r=3 -m x"] {
            assert_eq!(split_convo(not), (not.to_string(), None), "{not}");
        }
        let snap = |cmd: &str, convo: Option<saved::Convo>| Snapshot { cmd: Some(cmd.into()), prog: saved::clean_cmd(cmd).1, convo, ..Default::default() };
        let got = |s: &Snapshot| fill(s, "/bin/zsh", UTF8, |_| true).map(|f| (f.text, f.how));
        let want = |text: &str, how: &'static str| Some((text.to_string(), how));
        assert_eq!(got(&snap("gemini -m flash", Some(convo("gemini", "id", U)))), want(&format!("gemini -m flash --resume {U}"), "id"));
        assert_eq!(got(&snap("gemini -m flash 'go on'", Some(convo("gemini", "id", U)))), want(&format!("gemini -m flash --resume {U}"), "id"));
        // No id of its kind: the last one.
        assert_eq!(got(&snap("gemini", Some(convo("gemini", "id", "5")))), want("gemini --resume latest", "latest"));
        assert_eq!(got(&snap("gemini", Some(convo("gemini", "tag", "rapp-x")))), want("gemini --resume latest", "latest"));
        assert_eq!(got(&snap("gemini", None)), want("gemini --resume latest", "latest"));
        // The Host's start command.
        assert_eq!(back_argv(&words(&["gemini", "-m", "flash"]), &convo("gemini", "id", U)), Some(words(&["gemini", "-m", "flash", "--resume", U])));
        assert_eq!(back_argv(&words(&["gemini"]), &convo("gemini", "id", "5")), None);
        // It cannot be named; after a boot, the last one only when it is alone in its directory.
        assert_eq!(rename_of("gemini"), None);
        assert_eq!(alone("/opt/homebrew/bin/gemini"), Some("gemini"));
        assert_eq!(alone("agy"), Some("agy"));
        for p in ["claude", "codex", "opencode", "dsh-tui", "vim"] {
            assert_eq!(alone(p), None, "{p}");
        }
    }

    #[test]
    fn id_named_finds_only_the_one_row() {
        let rows = format!(
            "Saved conversations: 4 (total 1 MB)\n\nID                                    SIZE      MODIFIED          STATUS  TITLE\n\
             {U}  480.0 KB  2026-12-11 03:55  idle    rapp-1796734500T00\n\
             840e4324-7753-4eab-b579-eace2a6fa6fb  12.4 MB   2026-11-26 15:16  idle    Gemini 订阅余额 rapp-x\n\
             b74a25e3-28e2-42f0-8c2c-cf7ce7ca5403  384.0 KB  2026-11-26 15:48  idle    (untitled)\n\
             99566865-95ca-4cee-b538-1c90c641df52  384.0 KB  2026-11-26 15:48  idle    xrapp-y  \n"
        );
        assert_eq!(id_named(&rows, "rapp-1796734500T00").as_deref(), Some(U));
        assert_eq!(id_named(&rows, "rapp-x").as_deref(), Some("840e4324-7753-4eab-b579-eace2a6fa6fb"));
        // Only a whole name, after a blank.
        assert_eq!(id_named(&rows, "rapp-y"), None);
        assert_eq!(id_named(&rows, "rapp-1796734500T0"), None);
        assert_eq!(id_named(&rows, "TITLE"), None);
        // Two of that name: neither.
        let twice = format!("{rows}11111111-2222-4333-8444-555555555555  1 KB  2026-12-11 03:56  idle    rapp-1796734500T00\n");
        assert_eq!(id_named(&twice, "rapp-1796734500T00"), None);
        assert_eq!(id_named("", "rapp-x"), None);
    }

    #[test]
    fn variables_are_the_ones_set_before_the_program() {
        let v = |n: &str, val: &str| (n.to_string(), val.to_string());
        assert_eq!(variables("env HOME=/h XDG_DATA_HOME='/a b' agy -c"), [v("HOME", "/h"), v("XDG_DATA_HOME", "/a b")]);
        assert_eq!(variables("FOO=1 agy X=2"), [v("FOO", "1")]);
        assert_eq!(variables("agy"), []);
        assert_eq!(variables("env -i HOME=/h agy"), []);
    }
}
