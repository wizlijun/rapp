//! The 4 kinds of things that are always asked (spec §4.2): never opened, however much is trusted. The table is here and
//! nowhere else; the tests go through it row by row. Also what starts a harness with every check off (§4.10, the
//! part a command line shows).

use super::kind::{in_read_only, kind_of, sub};
use super::split::{is_assignment, prog_name};
use super::{expand, Real, Where};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Never {
    /// What cannot be got back: deleting outside the directory, a forced push, a dropped database, a wiped disk.
    Delete,
    Money,
    /// Out in the user's name.
    Publish,
    /// The security settings themselves.
    Security,
}

impl Never {
    pub fn as_str(self) -> &'static str {
        match self {
            Never::Delete => "delete",
            Never::Money => "money",
            Never::Publish => "publish",
            Never::Security => "security",
        }
    }

    /// The code of [Never::label]'s words (`card.never_label_code`, i18n spec §2.3).
    pub fn label_code(self) -> &'static str {
        match self {
            Never::Delete => "gate_never_delete",
            Never::Money => "gate_never_money",
            Never::Publish => "gate_never_publish",
            Never::Security => "gate_never_security",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Never::Delete => "追不回的删改",
            Never::Money => "花钱",
            Never::Publish => "以用户的名义对外",
            Never::Security => "改安全设置本身",
        }
    }
}

/// What runs another command after its own options. The spec names `sudo`, `doas`, `env` and `NAME=value`; the rest
/// are taken off too, so that `nice rm -rf /` is still seen. `pkexec` and `run0` are Linux's (polkit's, systemd's) sudo.
const WRAPPERS: [&str; 11] = ["sudo", "doas", "pkexec", "run0", "env", "command", "builtin", "nohup", "nice", "time", "timeout"];

/// What raises one's rights by itself (always asked, as a security change): the wrappers that do, and `su`.
const RAISERS: [&str; 5] = ["sudo", "doas", "pkexec", "run0", "su"];

/// Whether `opt` of `wrapper` takes the next word.
fn wrapper_value(wrapper: &str, opt: &str) -> bool {
    let takes: &[&str] = match wrapper {
        "sudo" => &["-u", "-g", "-h", "-p", "-C", "-D", "-r", "-t", "-U", "--user", "--group", "--host", "--prompt"],
        "doas" => &["-u", "-C"],
        "pkexec" => &["--user"],
        "run0" => &["-u", "--user", "-g", "--group", "-D", "--chdir", "--setenv", "--unit", "--property", "--description", "--slice", "--nice", "--background"],
        "env" => &["-u", "-C", "--unset", "--chdir"],
        "nice" => &["-n", "--adjustment"],
        "timeout" => &["-s", "-k", "--signal", "--kill-after"],
        _ => &[],
    };
    takes.contains(&opt)
}

/// `cmd` without the wrappers and assignments in front of the command they run.
pub fn unwrap(cmd: &[String]) -> &[String] {
    let mut c = cmd;
    loop {
        while c.first().is_some_and(|w| is_assignment(w)) {
            c = &c[1..];
        }
        let Some(name) = c.first().map(|p| prog_name(p)).filter(|n| WRAPPERS.contains(n)) else { return c };
        c = &c[1..];
        while let Some(w) = c.first() {
            if w == "--" {
                c = &c[1..];
                break;
            }
            if w.len() > 1 && w.starts_with('-') {
                let skip = if wrapper_value(name, w) { 2 } else { 1 };
                c = c.get(skip..).unwrap_or(&[]);
            } else if name == "env" && is_assignment(w) {
                c = &c[1..];
            } else {
                break;
            }
        }
        if name == "timeout" {
            // Its duration.
            c = c.get(1..).unwrap_or(&[]);
        }
    }
}

/// The places of secrets under the home directory (spec §4.2), and rApp's own `local/`.
/// Linux's too: the desktop keyring (gnome-keyring's files) and pass.
const SECRET_DIRS: [&str; 9] =
    [".ssh", ".rapp", ".aws", ".gnupg", ".netrc", ".config/gh", ".dsh/.credentials.yaml", ".local/share/keyrings", ".password-store"];

/// The harness permission files (spec §4.2).
const HARNESS_FILES: [&str; 6] =
    [".claude/settings.json", ".claude/settings.local.json", ".codex/config.toml", "opencode.json", "opencode.jsonc", ".gemini/antigravity-cli/settings.json"];

/// Which of the 4 `cmd`, one simple command, is; as it is and without its wrappers.
pub fn check(cmd: &[String], at: &Where, fs: &dyn Real) -> Option<Never> {
    check_one(cmd, at, fs).or_else(|| check_one(unwrap(cmd), at, fs))
}

fn check_one(argv: &[String], at: &Where, fs: &dyn Real) -> Option<Never> {
    let prog = prog_name(argv.first()?);
    let args = &argv[1..];
    let sub = sub(argv);
    let lower: Vec<String> = argv.iter().map(|w| w.to_lowercase()).collect();
    let has = |w: &str| lower.iter().any(|a| a == w);
    // Words of the whole command, for SQL in any of its arguments.
    let tokens: Vec<String> = lower.join(" ").split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|t| !t.is_empty()).map(String::from).collect();
    let pair = |a: &str, b: &str| tokens.windows(2).any(|w| w[0] == a && w[1] == b);

    // Security first: `sudo rm` is about raising one's rights before it is about deleting.
    // `security` is the Mac's keychain, `secret-tool` Linux's (the Secret Service).
    if RAISERS.contains(&prog)
        || ["security", "secret-tool"].contains(&prog)
        || (prog == "rapp" && sub == Some("connect"))
        || (prog == "gh" && sub == Some("auth"))
        || (prog == "rapp" && sub == Some("trust") && !matches!(word_after(argv, "trust"), None | Some("ls") | Some("close")))
        || (prog == "rapp" && sub == Some("components") && args.iter().any(|a| ["on", "off", "set"].contains(&a.as_str())) && has("host"))
        || allow_all(argv)
        || agy_settings_file(argv, at)
        || args.iter().any(|a| secret(a, at, fs))
        || (!in_read_only(&kind_of(argv)) && args.iter().any(|a| harness_file(a)))
    {
        return Some(Never::Security);
    }

    let deletes = match prog {
        "rm" | "rmdir" | "unlink" | "shred" => paths(args).any(|p| !inside_strictly(p, at, fs)),
        "git" if sub == Some("push") => forced_push(argv),
        "dropdb" | "dd" | "fdisk" | "wipefs" | "blkdiscard" => true,
        // Linux's partition tables: what changes them, not what prints them.
        "sgdisk" => lower.iter().any(|a| ["-z", "--zap", "--zap-all", "-o", "--clear", "-d", "--delete", "-n", "--new"].contains(&a.as_str())),
        "parted" => lower.iter().any(|a| ["mklabel", "mktable", "rm", "mkpart", "resizepart"].contains(&a.as_str())),
        "redis-cli" => has("flushall") || has("flushdb"),
        "diskutil" => lower.iter().any(|a| a.starts_with("erase") || a.starts_with("partition")),
        p if p.starts_with("mkfs") => true,
        _ => false,
    };
    if deletes || pair("drop", "database") || pair("drop", "table") || pair("drop", "schema") || tokens.iter().any(|t| t == "truncate") {
        return Some(Never::Delete);
    }

    let money = ["aws", "gcloud", "az", "doctl", "stripe"].contains(&prog)
        || (prog == "terraform" && matches!(first_word(args), Some("apply") | Some("destroy")))
        || (prog == "pulumi" && matches!(first_word(args), Some("up") | Some("destroy")));
    if money {
        return Some(Never::Money);
    }

    let publish = (["npm", "pnpm", "yarn", "cargo"].contains(&prog) && sub == Some("publish"))
        || ["twine", "mail", "sendmail", "msmtp"].contains(&prog)
        || (prog == "gh" && matches!(sub, Some("release") | Some("pr") | Some("issue") | Some("gist")))
        // A note made a link anyone can open (notemd-share spec §1). notemd's options before its command take no value.
        || (prog == "notemd" && first_word(args) == Some("share"));
    publish.then_some(Never::Publish)
}

/// The first word after `after`.
fn word_after<'a>(argv: &'a [String], after: &str) -> Option<&'a str> {
    let i = argv.iter().position(|w| w == after)?;
    argv.get(i + 1).map(String::as_str)
}

/// The first argument that is no option.
fn first_word(args: &[String]) -> Option<&str> {
    args.iter().map(String::as_str).find(|a| !a.starts_with('-'))
}

/// The arguments of `rm` and the like that are paths: those that are no option, and all after `--`.
fn paths(args: &[String]) -> impl Iterator<Item = &String> {
    let end = args.iter().position(|a| a == "--");
    args.iter().enumerate().filter(move |(i, a)| match end {
        Some(e) if *i > e => true,
        Some(e) if *i == e => false,
        _ => !(a.starts_with('-') && a.len() > 1),
    }).map(|(_, a)| a)
}

/// Whether `p` is in the directory and not the directory itself.
fn inside_strictly(p: &str, at: &Where, fs: &dyn Real) -> bool {
    let Some(path) = expand(p, at) else { return false };
    match (fs.real(&path), fs.real(at.cwd)) {
        (Some(real), Some(cwd)) => real != cwd && real.starts_with(&cwd),
        _ => false,
    }
}

/// A push that overwrites or deletes what is there.
fn forced_push(argv: &[String]) -> bool {
    let Some(i) = argv.iter().position(|w| w == "push") else { return false };
    let rest = &argv[i + 1..];
    let long = ["--force", "--force-with-lease", "--mirror", "--delete", "--force-if-includes"];
    rest.iter().any(|a| {
        long.iter().any(|l| a == l || a.starts_with(&format!("{l}=")))
            || (a.starts_with('-') && !a.starts_with("--") && (a.contains('f') || a.contains('d')))
    }) || rest.iter().filter(|a| !a.starts_with('-')).skip(1).any(|a| a.starts_with('+') || a.starts_with(':'))
}

/// Whether `word` (or what follows the `=` of `--opt=word`) is, or is under, a place of secrets.
fn secret(word: &str, at: &Where, fs: &dyn Real) -> bool {
    let parts = [Some(word), word.split_once('=').map(|(_, v)| v)];
    parts.into_iter().flatten().any(|w| {
        let named = SECRET_DIRS.iter().any(|d| {
            let comps: Vec<&str> = w.split('/').collect();
            let need: Vec<&str> = d.split('/').collect();
            comps.windows(need.len()).any(|c| c == need.as_slice())
        });
        let local = rapp_net::config::local(at.data_root);
        let places = SECRET_DIRS.iter().map(|d| at.home.join(d)).chain([local]);
        let real = expand(w, at).and_then(|p| fs.real(&p));
        named || places.into_iter().any(|place| real.as_ref().zip(fs.real(&place)).is_some_and(|(r, pl)| r.starts_with(pl)))
    })
}

fn harness_file(word: &str) -> bool {
    let w = word.split_once('=').map_or(word, |(_, v)| v);
    // dsh-tui's whole configuration is a harness file: its `cordis.patch.yml` sets the permission and may run code.
    HARNESS_FILES.iter().any(|f| w == *f || w.ends_with(&format!("/{f}"))) || w.contains(".config/opencode") || w.contains(".dsh/profiles")
}

/// Whether `argv` starts Claude Code, Codex, OpenCode or Antigravity with every check off. The options as `--help` of
/// Claude Code 2.1.340, Codex 0.172.0 and OpenCode 2.4.5 give them (checked 2026-12-09), and agy 1.5.28's (checked
/// 2026-12-11: `--dangerously-skip-permissions`, or `--settings` given inline with `toolPermission` `always-proceed`);
/// `--yolo` is the spec's, kept though Codex 0.172.0 no longer lists it.
pub fn allow_all(argv: &[String]) -> bool {
    let all = argv;
    let argv = unwrap(argv);
    // In any case: Windows takes `Claude.exe` for `claude`.
    let Some(prog) = argv.first().map(|p| prog_name(p).to_ascii_lowercase()) else { return false };
    let prog = prog.as_str();
    let args = &argv[1..];
    let value = |opts: &[&str], want: &dyn Fn(&str) -> bool| {
        args.iter().enumerate().any(|(i, a)| {
            opts.iter().any(|o| {
                (a == o && args.get(i + 1).is_some_and(|v| want(v))) || a.strip_prefix(&format!("{o}=")).is_some_and(want)
            })
        })
    };
    let flag = |f: &[&str]| args.iter().any(|a| f.contains(&a.as_str()));
    match prog {
        "claude" => {
            flag(&["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions"])
                || value(&["--permission-mode"], &|v| v == "bypassPermissions")
        }
        "codex" => {
            flag(&["--dangerously-bypass-approvals-and-sandbox", "--yolo"])
                || value(&["-s", "--sandbox"], &|v| v == "danger-full-access")
                || value(&["-c", "--config"], &|v| v.contains("danger-full-access"))
        }
        "opencode" => flag(&["--auto"]),
        "agy" => flag(&["--dangerously-skip-permissions"]) || value(&["--settings"], &|v| v.contains("always-proceed")),
        // dsh-tui 0.3.0-rc.3: the preset, from its option or the environment; a `--patch` file may set it, or run code
        // (`!!js`), and is not read here.
        "dsh-tui" => {
            value(&["--preset"], &|v| v == DSH_ALL)
                || all[..all.len() - argv.len()].iter().any(|w| *w == format!("DSH_PERMISSION_MODE={DSH_ALL}"))
                || args.iter().any(|a| a == "--patch" || a.starts_with("--patch="))
        }
        _ => false,
    }
}

/// dsh-tui's preset that runs everything without asking.
pub const DSH_ALL: &str = "danger-full-access";

/// The value of Antigravity's `--settings` in `argv` (its wrappers taken off), as written; none when `argv` does not
/// start agy or gives none.
pub fn agy_settings_arg(argv: &[String]) -> Option<&str> {
    let argv = unwrap(argv);
    if !argv.first().is_some_and(|p| prog_name(p).eq_ignore_ascii_case("agy")) {
        return None;
    }
    argv[1..].iter().enumerate().find_map(|(i, a)| match a.strip_prefix("--settings") {
        Some("") => argv.get(i + 2).map(String::as_str),
        Some(v) => v.strip_prefix('='),
        None => None,
    })
}

/// The file a `--settings` value names, as the shell has it: `~`, `$HOME` and `${HOME}` at its start are the home;
/// another `$` cannot be told (none).
pub fn agy_settings_path(v: &str, at: &Where) -> Option<std::path::PathBuf> {
    let v = ["${HOME}", "$HOME"].iter().find_map(|h| v.strip_prefix(h).filter(|r| r.is_empty() || r.starts_with('/')).map(|r| format!("~{r}"))).unwrap_or_else(|| v.to_string());
    super::expand(&v, at)
}

/// Whether a line, its simple commands `cmds` (`opaque`: not all seen through), starts Antigravity with `--settings`
/// naming a relative file that may not be the one read here: the line changes directory (`cd`, `pushd`, `popd`,
/// `env -C`), is not seen through, or the terminal's directory is not known (review R2). What a file says when agy
/// reads it, written by the same line before, is not seen either (spec §4.10).
pub fn agy_settings_elsewhere(cmds: &[Vec<String>], opaque: bool, at: &Where) -> bool {
    let relative = cmds.iter().any(|c| {
        agy_settings_arg(c).is_some_and(|v| {
            let v = v.trim_start();
            !(v.starts_with('{') || v.starts_with('/') || v.starts_with('~') || v.starts_with('$') || std::path::Path::new(v).is_absolute())
        })
    });
    relative && (opaque || !at.cwd.is_absolute() || cmds.iter().any(|c| changes_dir(c)))
}

/// Whether `cmd`, or a wrapper in front of it, changes the directory.
fn changes_dir(cmd: &[String]) -> bool {
    let named = |w: &String| ["cd", "pushd", "popd", "chdir"].contains(&prog_name(w.trim_start_matches('(')));
    let env_c = cmd.iter().position(|w| prog_name(w) == "env").is_some_and(|i| {
        cmd[i + 1..].iter().take_while(|w| w.starts_with('-') || is_assignment(w)).any(|w| w == "-C" || w == "--chdir" || w.starts_with("--chdir=") || (w.starts_with("-C") && !w.starts_with("--")))
    });
    cmd.first().is_some_and(named) || unwrap(cmd).first().is_some_and(named) || env_c
}

/// Whether `argv` starts Antigravity with `--settings` naming a file whose `toolPermission` is `always-proceed`, or
/// one that cannot be read: what it says cannot be told (spec §4.10). Inline settings are `allow_all`'s.
fn agy_settings_file(argv: &[String], at: &Where) -> bool {
    let Some(v) = agy_settings_arg(argv).filter(|v| !v.trim_start().starts_with('{')) else { return false };
    let read = agy_settings_path(v, at).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok());
    read.is_none_or(|j| j["toolPermission"] == "always-proceed")
}
