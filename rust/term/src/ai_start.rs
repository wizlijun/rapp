//! New AI CLI sessions start on the table's default model and effort, not on what the CLI kept from its last session
//! (model tier spec §3). Claude Code keeps `/model` and `/effort` in its settings, codex and agy keep theirs in their
//! config files; a session started with no model of its own takes that up unnoticed. The default goes in as command-line
//! arguments: a change made in the session still wins over them.
//!
//! Three places use this: the shell hook's functions of the same name as each CLI (the holder gives them what they need
//! in [`env`]), the Host's start command (`with_default`), and `rapp term open` from the Host, which must name a model.

use crate::model_tiers;
use std::path::{Path, PathBuf};

/// The CLIs that get a default; opencode serves many makers and gets none.
pub const CLIS: [&str; 3] = ["claude", "codex", "agy"];

/// Arguments anywhere that ask for no session.
const NO_SESSION: [&str; 5] = ["-h", "--help", "-v", "-V", "--version"];

/// The words that, right after the program, start no session: flags of a session would break them. agy's are the ones the
/// resume table knows.
fn subcommands(prog: &str) -> &'static [&'static str] {
    match prog {
        "claude" => &[
            "accept-program", "agents", "attach", "auth", "auto-mode", "config", "doctor", "gateway", "help", "import", "install",
            "kill", "logs", "mcp", "migrate-installer", "plugin", "plugins", "purge", "respawn", "rm", "setup-token", "stop",
            "ultrareview", "update", "upgrade",
        ],
        // `resume` and `fork` are sessions: they take the default like a new one. `exec` and `review` take a model of
        // their own after the word, not before it.
        "codex" => &[
            "a", "agents", "app", "app-server", "apply", "archive", "cloud", "completion", "debug", "delete", "doctor", "e", "exec",
            "exec-server", "features", "help", "login", "logout", "mcp", "mcp-server", "migrate-nfs-db", "migrate-rollouts",
            "plugin", "queue", "remote-control", "review", "sandbox", "unarchive", "update",
        ],
        "agy" => crate::pty::resume::subcommands("agy"),
        _ => &[],
    }
}

/// The flags with which a person picks the model: the table's, and a codex profile, which may name one.
fn picks(prog: &str) -> Vec<&'static str> {
    let mut p: Vec<&'static str> = model_tiers::model_flags(prog).map_or(Vec::new(), |f| f.iter().map(String::as_str).collect());
    if prog == "codex" {
        // `--oss` picks a local provider.
        p.extend(["-p", "--profile", "--oss"]);
    }
    p
}

/// The keys of `-c key=value` (codex) that pick the model or its provider.
fn sets(prog: &str) -> &'static [&'static str] {
    match prog {
        "codex" => &["model", "profile", "model_provider"],
        _ => &[],
    }
}

/// codex's subcommands that run one task with no session and take a model after the word (`codex exec -m …`).
const CODEX_TASKS: [&str; 3] = ["exec", "e", "review"];

/// The environment variables with which a person picks the provider or the model of `prog` for every session: those that
/// count with any value, and those that count with a true one ([`truthy`]).
fn own_env(prog: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match prog {
        // A model of their own, a gateway, or Bedrock, Vertex or Foundry, where the table's ids may mean nothing.
        "claude" => (&["ANTHROPIC_MODEL", "ANTHROPIC_BASE_URL"], &["CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY"]),
        _ => (&[], &[]),
    }
}

/// A true value, as Claude Code reads one: `1`, `true`, `yes` or `on`, in any case.
pub fn truthy(v: &str) -> bool {
    matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on")
}

/// Whether codex in `codex_dir` is set to a provider other than OpenAI's (the top-level `model_provider` of its
/// `config.toml`): the table's model may mean nothing there.
pub fn codex_own_provider(codex_dir: &Path) -> bool {
    codex_top(&codex_dir.join("config.toml"), "model_provider").is_some_and(|p| !p.is_empty() && p != "openai")
}

/// The value of the top-level `key` of the TOML file `f`, as a plain string; none before any table.
pub fn codex_top(f: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(f).ok()?;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            return None;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().trim_matches(|c| c == '"' || c == '\'') == key {
            return Some(v.split('#').next().unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'').to_string());
        }
    }
    None
}

/// Whether the person picked the provider or model of `prog` outside its arguments: in the environment (`get` gives a
/// variable's value) or, for codex, in its config (`codex_dir`). Then nothing is added.
pub fn own_setup(prog: &str, get: impl Fn(&str) -> Option<String>, codex_dir: Option<&Path>) -> bool {
    let (any, on) = own_env(prog);
    any.iter().any(|n| get(n).is_some_and(|v| !v.is_empty())) || on.iter().any(|n| get(n).is_some_and(|v| truthy(&v)))
        || (prog == "codex" && codex_dir.is_some_and(codex_own_provider))
}

/// This user's home, from the environment.
fn home() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// [`own_setup`] for this process: its environment and the user's codex config.
pub fn own_setup_here(prog: &str) -> bool {
    own_setup(prog, |n| std::env::var(n).ok(), codex_dir(home().as_deref()).as_deref())
}

/// Whether `args` (those after the program `prog`) are the person's own choice, to be run as they are: a subcommand,
/// help or the version, or a model named. Words after `--` are a prompt.
pub fn own_choice(prog: &str, args: &[String]) -> bool {
    args.first().is_some_and(|a| subcommands(prog).contains(&a.as_str())) || names_model(prog, args)
}

/// Whether `args` name a model (or a profile or provider, which may), or ask for help or the version; up to `--`.
fn names_model(prog: &str, args: &[String]) -> bool {
    let (picks, sets) = (picks(prog), sets(prog));
    let mut prev = "";
    for a in args.iter().map(String::as_str) {
        if a == "--" {
            return false;
        }
        let flag = a.split_once('=').map_or(a, |(f, _)| f);
        // `-mVALUE` for a flag of one letter.
        let joined = |p: &&str| p.len() == 2 && a.len() > 2 && a.starts_with(*p) && !a.starts_with("--");
        if NO_SESSION.contains(&a) || picks.contains(&a) || picks.contains(&flag) || picks.iter().any(joined) {
            return true;
        }
        let value = match a {
            _ if matches!(prev, "-c" | "--config") => Some(a),
            _ if a.starts_with("--config=") => Some(&a["--config=".len()..]),
            _ if a.starts_with("-c") && a.len() > 2 && !a.starts_with("--") => Some(&a[2..]),
            _ => None,
        };
        let key = value.map(|v| v.replace(' ', "")).and_then(|v| v.split_once('=').map(|(k, _)| k.to_string()));
        if key.is_some_and(|k| sets.contains(&k.as_str())) {
            return true;
        }
        prev = a;
    }
    false
}

/// Whether `prog` with `args` is to talk to its model, so that it must be signed in: a session or one of codex's tasks,
/// with or without a model named; not help, the version or another subcommand.
pub fn asks_model(prog: &str, args: &[String]) -> bool {
    let first = args.first().map(String::as_str).unwrap_or_default();
    if subcommands(prog).contains(&first) && !(prog == "codex" && CODEX_TASKS.contains(&first)) {
        return false;
    }
    !args.iter().take_while(|a| *a != "--").any(|a| NO_SESSION.contains(&a.as_str()))
}

/// Where the program is in `argv`, behind a leading `env` and `NAME=value` words, and which of [`CLIS`] it is.
fn cli_at(argv: &[String]) -> Option<(usize, &'static str)> {
    let at = crate::pty::resume::prog_at(argv)?;
    let base = argv[at].rsplit(['/', '\\']).next()?;
    let base = base.strip_suffix(".exe").or_else(|| base.strip_suffix(".cmd")).unwrap_or(base);
    CLIS.iter().find(|c| c.eq_ignore_ascii_case(base)).map(|c| (at, *c))
}

/// The CLI that `argv` starts a session of with no model of its own; none for any other command.
pub fn wants_default(argv: &[String]) -> Option<&'static str> {
    let (at, prog) = cli_at(argv)?;
    (!own_choice(prog, &argv[at + 1..])).then_some(prog)
}

/// Whether the Host, opening `argv` for a 小弟, names no model: a session that would get the default, or a codex task
/// (`exec`, `review`) with no `-m`, `--model` or `-c model=…` anywhere (a profile may name one, and counts).
pub fn crew_without_model(argv: &[String]) -> bool {
    let Some((at, prog)) = cli_at(argv) else { return false };
    let args = &argv[at + 1..];
    if prog == "codex" && args.first().is_some_and(|a| CODEX_TASKS.contains(&a.as_str())) {
        return !names_model(prog, &args[1..]);
    }
    !own_choice(prog, args)
}

/// `argv` with the default model and effort right after the program, when it [`wants_default`]; else none.
pub fn with_default(argv: &[String]) -> Option<Vec<String>> {
    let (at, prog) = cli_at(argv)?;
    if own_choice(prog, &argv[at + 1..]) {
        return None;
    }
    let mut out = argv[..=at].to_vec();
    out.extend(model_tiers::default_args(prog)?);
    out.extend(argv[at + 1..].iter().cloned());
    Some(out)
}

/// [`with_default`], unless this process's environment or the user's codex config picks the provider or model
/// ([`own_setup`]): for a command started from here, like the Host's.
pub fn with_default_here(argv: &[String]) -> Option<Vec<String>> {
    let (_, prog) = cli_at(argv)?;
    (!own_setup_here(prog)).then(|| with_default(argv)).flatten()
}

/// The variable that holds the default arguments of `prog` for the hook, like `RAPP_AI_CLAUDE`; beside it `_SAY` (what the
/// person reads), `_PICK` (the flags that pick a model), `_SUBS` (subcommands), `_SETS` (keys of `-c` that pick a model),
/// `_ENV` and `_ON` (the variables that pick one with any value and with a true one: read when the CLI is called, as
/// the person may set them after the shell started) and `_STOP` (why it is not started).
fn var(prog: &str) -> String {
    format!("RAPP_AI_{}", prog.to_ascii_uppercase())
}

/// The program the hook asks whether a CLI is signed in (`$RAPP_AI_CHECK ai-login <cli> [args…]`, `ai_login`).
pub const CHECK: &str = "RAPP_AI_CHECK";
/// Set when another terminal opened this one (a 小弟's): nobody sits at it, so a CLI that is not signed in is not started.
pub const CREW: &str = "RAPP_AI_CREW";

/// [`CHECK`], this program (by the path that outlives updates of the headless Linux package: a shell in tmux lives
/// longer than the version that started it), and [`CREW`].
pub fn check_env(crew: bool) -> Vec<(String, String)> {
    let me = std::env::current_exe().ok().map(|p| rapp_net::bins::stable(&p)).and_then(|p| p.into_os_string().into_string().ok());
    let mut out: Vec<_> = me.map(|p| (CHECK.to_string(), p)).into_iter().collect();
    if crew {
        out.push((CREW.into(), "1".into()));
    }
    out
}

/// Every variable [`env`] and [`check_env`] may set: those it does not set this time are taken away, so a stray one is never taken for ours.
pub fn vars() -> Vec<String> {
    CLIS.iter()
        .flat_map(|c| ["", "_SAY", "_PICK", "_SUBS", "_SETS", "_ENV", "_ON", "_STOP", "_HINT", "_HINT_SUBS"].map(|s| format!("{}{s}", var(c))))
        .chain([CHECK.into(), CREW.into(), HINT.into(), HINT_TOOLS.into()])
        .collect()
}

/// What the hook's functions are given, for a shell started now: each CLI's default (its words split at spaces, none with a
/// space inside), and codex's `_STOP` when this computer's codex cannot use its default (`codex_dir`: its home). None
/// for codex when its config picks another provider: that is read here, once.
pub fn env(codex_dir: Option<&Path>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for prog in CLIS {
        let (Some(args), Some(say)) = (model_tiers::default_args(prog), model_tiers::default_text(prog)) else { continue };
        if args.iter().any(|a| a.is_empty() || a.contains(char::is_whitespace)) {
            continue;
        }
        if prog == "codex" && codex_dir.is_some_and(codex_own_provider) {
            continue;
        }
        let v = var(prog);
        out.push((v.clone(), args.join(" ")));
        out.push((format!("{v}_SAY"), say));
        out.push((format!("{v}_PICK"), picks(prog).join(" ")));
        out.push((format!("{v}_SUBS"), subcommands(prog).join(" ")));
        if !sets(prog).is_empty() {
            out.push((format!("{v}_SETS"), sets(prog).join(" ")));
        }
        let (any, on) = own_env(prog);
        if !any.is_empty() {
            out.push((format!("{v}_ENV"), any.join(" ")));
        }
        if !on.is_empty() {
            out.push((format!("{v}_ON"), on.join(" ")));
        }
        if prog == "codex" {
            if let Some(stop) = codex_dir.and_then(codex_unusable).map(|e| stop_words(&e)) {
                out.push((format!("{v}_STOP"), stop));
            }
        }
    }
    out
}

/// codex's home: `CODEX_HOME`, else `.codex` in the user's `home`.
pub fn codex_dir(home: Option<&Path>) -> Option<PathBuf> {
    match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(h) => Some(PathBuf::from(h)),
        None => home.map(|h| h.join(".codex")),
    }
}

/// How long codex's list of the account's models is taken as it is: an older one may miss a model added since.
const CACHE_FRESH: u64 = 7 * 24 * 3600;

/// When codex in `codex_dir` cannot use its default model: the model to name instead in an example (the first the account
/// lists, or `<模型>`). Known only from codex's own cache of the account's models (`models_cache.json`), fetched in the
/// last [`CACHE_FRESH`]; without one, with an older or an empty one, nothing is known and the default is tried (codex then
/// says what is wrong itself).
pub fn codex_unusable(codex_dir: &Path) -> Option<String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    codex_unusable_at(codex_dir, now)
}

/// [`codex_unusable`] at `now` (Unix seconds).
pub fn codex_unusable_at(codex_dir: &Path, now: u64) -> Option<String> {
    let text = std::fs::read_to_string(codex_dir.join("models_cache.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let fetched = v["fetched_at"].as_str().and_then(unix_of)?;
    // A day ahead is a clock set wrong; further, the file is.
    if fetched > now + 24 * 3600 || now.saturating_sub(fetched) > CACHE_FRESH {
        return None;
    }
    let models = v["models"].as_array().filter(|m| !m.is_empty())?;
    let slugs: Vec<&str> = models.iter().filter_map(|m| m["slug"].as_str()).collect();
    let (_, model, _) = model_tiers::table()?.default_of("codex")?;
    if slugs.is_empty() || slugs.contains(&model.id.as_str()) {
        return None;
    }
    // One the account lists for people, else any.
    let shown = models.iter().find(|m| m["visibility"] == "list").and_then(|m| m["slug"].as_str());
    let example = shown.or(slugs.first().copied()).filter(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:/".contains(&b)));
    Some(example.unwrap_or("<模型>").to_string())
}

/// Unix seconds of an RFC 3339 time like `2026-12-12T16:52:11.213132Z` or `…+09:00`.
fn unix_of(s: &str) -> Option<u64> {
    let num = |a: usize, b: usize| s.get(a..b).filter(|t| t.bytes().all(|c| c.is_ascii_digit())).and_then(|t| t.parse::<i64>().ok());
    let (y, mo, d) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (h, mi, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if s.get(4..5) != Some("-") || s.get(7..8) != Some("-") || !matches!(s.get(10..11), Some("T" | "t" | " ")) || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let rest = s[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let off = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && rest.is_ascii() && &rest[3..4] == ":" => {
            let (oh, om) = (rest[1..3].parse::<u8>().ok()? as i64, rest[4..6].parse::<u8>().ok()? as i64);
            match &rest[..1] {
                "+" => oh * 3600 + om * 60,
                "-" => -(oh * 3600 + om * 60),
                _ => return None,
            }
        }
        _ => return None,
    };
    // Days from 1970-01-01 of the civil date (Howard Hinnant's days_from_civil).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + mi * 60 + sec - off).ok()
}

/// The name of codex's default, like `GPT-6.2 Sol`.
fn codex_default_name() -> String {
    codex_default_model().unwrap_or_else(|| "默认模型".into())
}

/// The name of codex's default as the model table has it (`GPT-6.2 Sol`); none without one.
pub fn codex_default_model() -> Option<String> {
    model_tiers::table().and_then(|t| t.default_of("codex")).map(|(_, m, _)| m.name.clone())
}

/// What a terminal says when codex is not started for its default (`example`: a model to name instead).
pub fn stop_words(example: &str) -> String {
    format!("这台电脑的 codex 用不了默认模型 {}（套餐或版本不支持）。写明模型再开，比如：codex -m {example}", codex_default_name())
}

/// Why the Host is not started, when it is codex that cannot use its default: what is wrong, and what to do.
pub fn host_stop_words(example: &str) -> (String, String) {
    (
        format!("Host 用的 codex 用不了默认模型 {}", codex_default_name()),
        format!("到 Host 设置的启动命令里写明模型，比如：codex -m {example}"),
    )
}

/// What the Host is told when it sends a 小弟 off with no model named: each CLI's default as the example.
pub fn crew_words() -> String {
    let ex: Vec<String> = CLIS.iter().filter_map(|c| Some(format!("{c} {}", model_tiers::default_args(c)?.join(" ")))).collect();
    format!("派小弟要写明模型和深度，比如：{}", ex.join("；"))
}

// ---------- The line about this device's Host (reliability step 1 §10, §10.7) ----------

/// How a tool takes a line at its start (§10.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A start argument, the line after it.
    Arg,
    /// One of its settings, set for this start the tool's way: `-c <key>=<line>`.
    Config,
    /// No official way: it is given nothing.
    None,
}

/// One row of the table: the tool, how, and the argument or setting.
#[derive(Clone, Debug, PartialEq)]
pub struct HintRow {
    pub tool: String,
    pub how: How,
    pub name: String,
}

/// The rows rApp ships, each looked up in the tool's own `--help` on 2026-12-26 (versions and sources in the spec's §10.7).
pub const HINTS: [(&str, How, &str); 5] = [
    ("claude", How::Arg, "--append-system-prompt"),
    ("codex", How::Config, "developer_instructions"),
    ("agy", How::None, ""),
    ("opencode", How::None, ""),
    ("dsh-tui", How::None, ""),
];

/// The line, for the model to read (§10.2).
pub const HOST_HINT: &str = "This terminal runs inside rApp, and this device has a Host agent that coordinates work across the owner's devices. To ask the Host for help or to reach another device, run `rapp host send '<one sentence>'`. To see which device can do what, run `rapp who ls`. If you are told to ask the Host, use these commands instead of waiting.";

/// The variable with the line, for the hook.
pub const HINT: &str = "RAPP_AI_HINT";
/// The tools of the person's own rows with a way, `<tool>:<variable>`, for the hook to give a function each.
pub const HINT_TOOLS: &str = "RAPP_AI_HINT_TOOLS";
/// Where the Host component says which terminal is the Host's while it runs one, in rApp's `local/`.
pub const HOST_NOW: &str = "host-now.json";

/// A tool's name as the table has it: letters, digits, `_` and `-`, in lower case; none for anything else.
fn tool_name(s: &str) -> Option<String> {
    let ok = !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') && !s.starts_with('-');
    ok.then(|| s.to_ascii_lowercase())
}

/// One row of `hostHintTools` in term.json (`{"tool","how","name"}`); none when it is not one.
pub fn hint_row(v: &serde_json::Value) -> Option<HintRow> {
    let tool = tool_name(v["tool"].as_str()?)?;
    let name = v["name"].as_str().unwrap_or("").trim().to_string();
    let how = match v["how"].as_str()? {
        "none" => return Some(HintRow { tool, how: How::None, name: String::new() }),
        "arg" if name.starts_with('-') => How::Arg,
        "config" if !name.starts_with('-') => How::Config,
        _ => return None,
    };
    let word = !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
    word.then_some(HintRow { tool, how, name })
}

/// rApp's rows with `own` over them: a row of the same tool takes the place of rApp's, others are added.
pub fn hint_rows(own: &[serde_json::Value]) -> Vec<HintRow> {
    let mut rows: Vec<HintRow> = HINTS.iter().map(|(t, how, name)| HintRow { tool: t.to_string(), how: *how, name: name.to_string() }).collect();
    for r in own.iter().filter_map(hint_row) {
        match rows.iter_mut().find(|x| x.tool == r.tool) {
            Some(x) => *x = r,
            None => rows.push(r),
        }
    }
    rows
}

/// The variable with how `tool` takes the line: `RAPP_AI_<TOOL>_HINT`, `-` as `_`.
fn hint_var(tool: &str) -> String {
    format!("RAPP_AI_{}_HINT", tool.to_ascii_uppercase().replace('-', "_"))
}

/// What the hook is given for `rows` and `text`: [`HINT`]; each tool's way (`arg <flag>` or `config <key>`), for those of
/// [`CLIS`] with their subcommands beside it (`_SUBS`); and [`HINT_TOOLS`] for the others. Control characters of the line
/// are spaces. Nothing without a tool to give it to.
pub fn hint_env(rows: &[HintRow], text: &str) -> Vec<(String, String)> {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string();
    let mut out = Vec::new();
    let mut tools = Vec::new();
    for r in rows.iter().filter(|r| r.how != How::None) {
        let v = hint_var(&r.tool);
        out.push((v.clone(), format!("{} {}", if r.how == How::Arg { "arg" } else { "config" }, r.name)));
        match CLIS.iter().find(|c| **c == r.tool) {
            Some(c) => out.push((format!("{v}_SUBS"), subcommands(c).join(" "))),
            None => tools.push(format!("{}:{v}", r.tool)),
        }
    }
    if out.is_empty() || text.is_empty() {
        return Vec::new();
    }
    out.push((HINT.into(), text));
    if !tools.is_empty() {
        out.push((HINT_TOOLS.into(), tools.join(" ")));
    }
    out
}

/// The variables of the line for a terminal started now, `me` its name (§10.2): none when term.json switches it off
/// (`hostHint`), when no Host runs here (`host`: the Host's terminal as [`HOST_NOW`] has it), or when this is the Host's own
/// terminal, which has its skills.
pub fn host_hint_env(cfg: &crate::config::TermConfig, host: Option<&str>, me: Option<&str>) -> Vec<(String, String)> {
    let Some(host) = host.filter(|_| cfg.host_hint) else { return Vec::new() };
    if me == Some(host) {
        return Vec::new();
    }
    let text = cfg.host_hint_text.as_deref().filter(|t| !t.trim().is_empty()).unwrap_or(HOST_HINT);
    hint_env(&hint_rows(&cfg.host_hint_tools), text)
}

/// The name of the Host's terminal in `<local>/host-now.json`; none when no Host runs here.
pub fn host_now(local: &Path) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(local.join(HOST_NOW)).ok()?).ok()?;
    v["name"].as_str().filter(|n| !n.is_empty()).map(String::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tc(text: &str) -> crate::config::TermConfig {
        serde_json::from_str(text).unwrap()
    }

    /// Items 35–38 without a shell: the rows with a way, the five conditions that are rApp-term's, the person's own rows.
    #[test]
    fn the_host_line_goes_to_tools_with_a_way() {
        let e: std::collections::BTreeMap<String, String> = host_hint_env(&tc("{}"), Some("host"), Some("work")).into_iter().collect();
        assert_eq!(e["RAPP_AI_HINT"], HOST_HINT);
        assert_eq!(e["RAPP_AI_CLAUDE_HINT"], "arg --append-system-prompt");
        assert_eq!(e["RAPP_AI_CODEX_HINT"], "config developer_instructions");
        assert!(e["RAPP_AI_CLAUDE_HINT_SUBS"].split(' ').any(|s| s == "mcp"));
        assert!(e["RAPP_AI_CODEX_HINT_SUBS"].split(' ').any(|s| s == "exec"));
        // `none` rows, and tools not in the table, get nothing.
        for k in ["RAPP_AI_AGY_HINT", "RAPP_AI_OPENCODE_HINT", "RAPP_AI_DSH_TUI_HINT", "RAPP_AI_HINT_TOOLS"] {
            assert!(!e.contains_key(k), "{k}");
        }
        // No Host here, the Host's own terminal, switched off: nothing.
        assert!(host_hint_env(&tc("{}"), None, Some("work")).is_empty());
        assert!(host_hint_env(&tc("{}"), Some("host"), Some("host")).is_empty());
        assert!(host_hint_env(&tc(r#"{"hostHint":false}"#), Some("host"), Some("work")).is_empty());
        // The person's own rows and line: a tool of their own, one of rApp's changed, the line their own.
        let cfg = tc(r#"{"hostHintText":"Ask the Host.\nNow.","hostHintTools":[
            {"tool":"mytool","how":"arg","name":"--system"},
            {"tool":"agy","how":"config","name":"rules"},
            {"tool":"claude","how":"none"},
            {"tool":"bad name","how":"arg","name":"--x"},
            {"tool":"x","how":"arg","name":"no-dash"},
            {"tool":"y","how":"sometimes","name":"--y"},
            7]}"#);
        let e: std::collections::BTreeMap<String, String> = host_hint_env(&cfg, Some("host"), None).into_iter().collect();
        assert_eq!(e["RAPP_AI_HINT"], "Ask the Host. Now.");
        assert_eq!(e["RAPP_AI_MYTOOL_HINT"], "arg --system");
        assert_eq!(e["RAPP_AI_AGY_HINT"], "config rules");
        assert!(!e.contains_key("RAPP_AI_CLAUDE_HINT"), "taken off by the person");
        assert_eq!(e["RAPP_AI_HINT_TOOLS"], "mytool:RAPP_AI_MYTOOL_HINT");
        assert!(!e.contains_key("RAPP_AI_X_HINT") && !e.contains_key("RAPP_AI_Y_HINT"));
        // Every variable of rApp's own tools is one the holder takes away when it does not set it.
        let all = vars();
        for k in ["RAPP_AI_HINT", "RAPP_AI_HINT_TOOLS", "RAPP_AI_CLAUDE_HINT", "RAPP_AI_CLAUDE_HINT_SUBS", "RAPP_AI_CODEX_HINT"] {
            assert!(all.iter().any(|v| v == k), "{k}");
        }
    }

    #[test]
    fn the_host_now_file() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(host_now(d.path()), None);
        std::fs::write(d.path().join(HOST_NOW), r#"{"name":"host"}"#).unwrap();
        assert_eq!(host_now(d.path()).as_deref(), Some("host"));
        std::fs::write(d.path().join(HOST_NOW), "nope").unwrap();
        assert_eq!(host_now(d.path()), None);
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_session_with_no_model_gets_the_default() {
        for (argv, want) in [
            (&["claude"][..], Some(&["claude", "--model", "claude-opus-5-5", "--effort", "high"][..])),
            (&["claude", "-c"], Some(&["claude", "--model", "claude-opus-5-5", "--effort", "high", "-c"])),
            (&["claude", "fix the bug"], Some(&["claude", "--model", "claude-opus-5-5", "--effort", "high", "fix the bug"])),
            (&["/usr/local/bin/claude", "-p", "hi"], Some(&["/usr/local/bin/claude", "--model", "claude-opus-5-5", "--effort", "high", "-p", "hi"])),
            (&["env", "A=1", "codex"], Some(&["env", "A=1", "codex", "-m", "gpt-6.2-sol", "-c", "model_reasoning_effort=high"])),
            (&["codex", "resume", "--last"], Some(&["codex", "-m", "gpt-6.2-sol", "-c", "model_reasoning_effort=high", "resume", "--last"])),
            (&["agy", "-i", "hi"], Some(&["agy", "--model", "gemini-4-neon-high", "-i", "hi"])),
            // The words after `--` are a prompt.
            (&["claude", "--", "--model"], Some(&["claude", "--model", "claude-opus-5-5", "--effort", "high", "--", "--model"])),
        ] {
            assert_eq!(with_default(&v(argv)), want.map(v), "{argv:?}");
            assert_eq!(wants_default(&v(argv)).is_some(), want.is_some(), "{argv:?}");
        }
    }

    #[test]
    fn a_choice_of_the_persons_own_is_left_alone() {
        for argv in [
            &["claude", "--model", "sonnet"][..],
            &["claude", "--model=sonnet", "-c"],
            &["claude", "mcp", "list"],
            &["claude", "update"],
            &["claude", "--version"],
            &["claude", "-v"],
            &["claude", "-h"],
            &["codex", "-m", "gpt-6-luna"],
            &["codex", "-mgpt-6-luna"],
            &["codex", "--model=gpt-6-luna"],
            &["codex", "-c", "model=gpt-6-luna"],
            &["codex", "-c", "model = \"gpt-6-luna\""],
            &["codex", "--config", "model=x"],
            &["codex", "--config=model=x"],
            &["codex", "-cmodel=x"],
            &["codex", "-p", "work"],
            &["codex", "--profile=work"],
            &["codex", "login"],
            &["codex", "exec", "hi"],
            &["codex", "-V"],
            &["agy", "models"],
            &["agy", "--model", "gemini-4-neon-low"],
            &["agy", "conversations", "list"],
        ] {
            assert_eq!(with_default(&v(argv)), None, "{argv:?}");
            assert_eq!(wants_default(&v(argv)), None, "{argv:?}");
        }
        // Another setting by `-c` is no model.
        assert!(with_default(&v(&["codex", "-c", "model_reasoning_effort=low"])).is_some());
        // claude's `-c` is --continue, `-p` --print: neither picks a model there.
        assert!(with_default(&v(&["claude", "-c", "model=x"])).is_some());
        assert!(with_default(&v(&["claude", "-p", "x"])).is_some());
        // Other programs, and opencode, which serves many makers.
        for argv in [&["opencode"][..], &["vim"], &["claudex"], &[]] {
            assert_eq!((with_default(&v(argv)), wants_default(&v(argv))), (None, None), "{argv:?}");
        }
    }

    fn got(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |n| pairs.iter().find(|(k, _)| *k == n).map(|(_, v)| v.to_string())
    }

    #[test]
    fn a_provider_or_model_set_outside_the_arguments_is_left_alone() {
        assert!(!own_setup("claude", got(&[]), None));
        for e in [
            &[("ANTHROPIC_MODEL", "sonnet")][..],
            &[("ANTHROPIC_BASE_URL", "http://gw")],
            &[("CLAUDE_CODE_USE_BEDROCK", "1")],
            &[("CLAUDE_CODE_USE_VERTEX", "true")],
            &[("CLAUDE_CODE_USE_FOUNDRY", " Yes ")],
            &[("CLAUDE_CODE_USE_BEDROCK", "ON")],
        ] {
            assert!(own_setup("claude", got(e), None), "{e:?}");
        }
        for e in [
            &[("ANTHROPIC_MODEL", "")][..],
            &[("CLAUDE_CODE_USE_BEDROCK", "0")],
            &[("CLAUDE_CODE_USE_VERTEX", "false")],
            &[("CLAUDE_CODE_USE_FOUNDRY", "")],
            &[("OPENAI_BASE_URL", "http://gw")],
        ] {
            assert!(!own_setup("claude", got(e), None), "{e:?}");
        }
        assert!(!own_setup("codex", got(&[("ANTHROPIC_MODEL", "x")]), None), "claude's are claude's");
        // codex's config: a provider other than OpenAI's, at the top.
        let d = tempfile::tempdir().unwrap();
        let cfg = |t: &str| std::fs::write(d.path().join("config.toml"), t).unwrap();
        assert!(!own_setup("codex", got(&[]), Some(d.path())), "no config");
        for (text, own) in [
            ("model = \"x\"\nmodel_provider = \"openai\"\n", false),
            ("model_provider = \"azure\" # work\n", true),
            ("model_provider = 'ollama'\n", true),
            ("[profiles.w]\nmodel_provider = \"azure\"\n", false),
        ] {
            cfg(text);
            assert_eq!(own_setup("codex", got(&[]), Some(d.path())), own, "{text}");
            // The holder gives codex no default then, and the others theirs.
            let e: std::collections::BTreeMap<String, String> = env(Some(d.path())).into_iter().collect();
            assert_eq!(!e.contains_key("RAPP_AI_CODEX"), own, "{text}");
            assert!(e.contains_key("RAPP_AI_CLAUDE"));
        }
        assert!(!own_setup("claude", got(&[]), Some(d.path())));
        // On the command line.
        for argv in [&["codex", "-c", "model_provider=azure"][..], &["codex", "--oss"]] {
            assert_eq!(with_default(&v(argv)), None, "{argv:?}");
        }
    }

    #[test]
    fn the_crew_names_a_model_also_for_a_codex_task() {
        for argv in [
            &["claude"][..],
            &["claude", "-p", "fix it"],
            &["codex", "fix it"],
            &["codex", "exec", "fix it"],
            &["codex", "e", "fix it"],
            &["codex", "review"],
            &["codex", "exec", "--full-auto", "fix it"],
            &["codex", "exec", "fix it", "--", "-m", "x"],
            &["codex", "exec", "-c", "model_reasoning_effort=high", "x"],
            &["agy"],
        ] {
            assert!(crew_without_model(&v(argv)), "{argv:?}");
        }
        for argv in [
            &["claude", "--model", "claude-opus-5-5", "-p", "x"][..],
            &["codex", "-m", "gpt-6-luna", "exec", "x"],
            &["codex", "exec", "-m", "gpt-6-luna", "x"],
            &["codex", "exec", "x", "--model=gpt-6-luna"],
            &["codex", "e", "-c", "model=gpt-6-luna", "x"],
            &["codex", "review", "-c", "model = \"gpt-6-luna\""],
            &["codex", "exec", "-p", "work", "x"],
            &["codex", "exec", "--help"],
            // Not a session, nor a task of a model.
            &["codex", "login"],
            &["claude", "mcp", "list"],
            &["ls", "-l"],
            &["opencode"],
        ] {
            assert!(!crew_without_model(&v(argv)), "{argv:?}");
        }
    }

    #[test]
    fn windows_writes_the_program_as_it_likes() {
        assert_eq!(wants_default(&v(&[r"C:\Users\u\AppData\Roaming\npm\codex.cmd"])), Some("codex"));
        assert_eq!(wants_default(&v(&["Claude.exe"])), Some("claude"));
    }

    #[test]
    fn env_carries_each_default_and_its_words() {
        let e: std::collections::BTreeMap<String, String> = env(None).into_iter().collect();
        assert_eq!(e["RAPP_AI_CLAUDE"], "--model claude-opus-5-5 --effort high");
        assert_eq!(e["RAPP_AI_CLAUDE_SAY"], "Opus 5.5 · H");
        assert_eq!(e["RAPP_AI_CLAUDE_PICK"], "--model");
        assert!(e["RAPP_AI_CLAUDE_SUBS"].split(' ').any(|s| s == "mcp"));
        assert_eq!(e["RAPP_AI_CODEX"], "-m gpt-6.2-sol -c model_reasoning_effort=high");
        assert_eq!(e["RAPP_AI_CODEX_PICK"], "-m --model -p --profile --oss");
        assert_eq!(e["RAPP_AI_CODEX_SETS"], "model profile model_provider");
        assert_eq!(e["RAPP_AI_CLAUDE_ENV"], "ANTHROPIC_MODEL ANTHROPIC_BASE_URL");
        assert_eq!(e["RAPP_AI_CLAUDE_ON"], "CLAUDE_CODE_USE_BEDROCK CLAUDE_CODE_USE_VERTEX CLAUDE_CODE_USE_FOUNDRY");
        assert!(!e.contains_key("RAPP_AI_CODEX_ENV") && !e.contains_key("RAPP_AI_AGY_ON"));
        assert_eq!(e["RAPP_AI_AGY"], "--model gemini-4-neon-high");
        assert_eq!(e["RAPP_AI_AGY_SAY"], "Gemini 4 Neon · H");
        assert!(e["RAPP_AI_AGY_SUBS"].split(' ').any(|s| s == "models"));
        assert!(!e.contains_key("RAPP_AI_CODEX_STOP"));
        assert!(!e.keys().any(|k| k.contains("OPENCODE")));
        // Every one it sets is one the holder takes away when unset.
        assert!(e.keys().all(|k| vars().contains(k)), "{e:?}");
        assert!(vars().contains(&"RAPP_AI_CODEX_STOP".to_string()));
    }

    /// 2026-12-12T16:52:11Z.
    const NOW: u64 = 1_797_094_331;

    /// `secs` as codex writes a time (Howard Hinnant's civil_from_days).
    fn stamp(secs: u64) -> String {
        let (days, rest) = ((secs / 86_400) as i64 + 719_468, secs % 86_400);
        let era = days.div_euclid(146_097);
        let doe = days - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.25Z", rest / 3600, rest / 60 % 60, rest % 60)
    }

    fn cache_at(fetched: &str, models: serde_json::Value) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("models_cache.json"), serde_json::json!({"fetched_at": fetched, "models": models}).to_string()).unwrap();
        d
    }

    fn cache(models: serde_json::Value) -> tempfile::TempDir {
        cache_at("2026-12-12T10:00:00.5Z", models)
    }

    fn codex_unusable(d: &Path) -> Option<String> {
        codex_unusable_at(d, NOW)
    }

    #[test]
    fn times_as_codex_writes_them() {
        assert_eq!(unix_of("2026-12-12T16:52:11.213132Z"), Some(NOW));
        assert_eq!(unix_of("2026-12-12T16:52:11Z"), Some(NOW));
        assert_eq!(unix_of("2026-12-13T01:52:11+09:00"), Some(NOW));
        assert_eq!(unix_of("2026-12-12T15:52:11-01:00"), Some(NOW));
        assert_eq!(unix_of("1970-01-01T00:00:00Z"), Some(0));
        for s in [0, NOW, 951_868_800, 4_102_444_800] {
            assert_eq!(unix_of(&stamp(s)), Some(s), "{}", stamp(s));
        }
        assert_eq!(unix_of("2000-03-01T00:00:00Z"), Some(951_868_800));
        for bad in ["x", "", "2026-12-12", "2026-12-12T16:52:11", "2026-13-12T16:52:11Z", "2026-12-12T16:52:11+9", "2026-12-12T16:52:11ZZ", "２０２６-12-12T16:52:11Z"] {
            assert_eq!(unix_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_old_cache_is_not_believed() {
        let lacks = serde_json::json!([{"slug": "gpt-6-luna", "visibility": "list"}]);
        assert_eq!(codex_unusable(cache_at("2026-12-06T00:00:00Z", lacks.clone()).path()).as_deref(), Some("gpt-6-luna"), "6 days old");
        assert_eq!(codex_unusable(cache_at("2026-12-05T10:00:00Z", lacks.clone()).path()), None, "more than 7 days old");
        assert_eq!(codex_unusable(cache_at("2026-12-14T00:00:00Z", lacks.clone()).path()), None, "from the future");
        assert_eq!(codex_unusable(cache_at("x", lacks.clone()).path()), None, "no time to tell");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("models_cache.json"), serde_json::json!({"models": lacks}).to_string()).unwrap();
        assert_eq!(codex_unusable(d.path()), None, "none at all");
    }

    #[test]
    fn codex_is_stopped_only_when_its_cache_lists_models_without_the_default() {
        let none = tempfile::tempdir().unwrap();
        assert_eq!(codex_unusable(none.path()), None, "no cache: tried");
        assert_eq!(codex_unusable(cache(serde_json::json!([])).path()), None, "an empty one: tried");
        let has = cache(serde_json::json!([{"slug": "gpt-6-luna"}, {"slug": "gpt-6.2-sol", "visibility": "hide"}]));
        assert_eq!(codex_unusable(has.path()), None);
        let lacks = cache(serde_json::json!([
            {"slug": "gpt-reserve", "visibility": "hide"}, {"slug": "gpt-6-luna", "visibility": "list"}, {"slug": "gpt-5.6-luna", "visibility": "list"}
        ]));
        assert_eq!(codex_unusable(lacks.path()).as_deref(), Some("gpt-6-luna"));
        assert_eq!(codex_unusable(cache(serde_json::json!([{"slug": "gpt-reserve"}])).path()).as_deref(), Some("gpt-reserve"));
        assert_eq!(codex_unusable(cache(serde_json::json!([{"slug": "a b"}])).path()).as_deref(), Some("<模型>"));
        // What the holder gives a shell: at this time.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let lacks = cache_at(&stamp(now - 60), serde_json::json!([{"slug": "gpt-6-luna", "visibility": "list"}]));
        let e: std::collections::BTreeMap<String, String> = env(Some(lacks.path())).into_iter().collect();
        assert_eq!(
            e["RAPP_AI_CODEX_STOP"],
            "这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna"
        );
        let (say, fix) = host_stop_words("gpt-6-luna");
        assert_eq!(say, "Host 用的 codex 用不了默认模型 GPT-6.2 Sol");
        assert_eq!(fix, "到 Host 设置的启动命令里写明模型，比如：codex -m gpt-6-luna");
    }

    #[test]
    fn the_crew_words_give_each_default() {
        assert_eq!(
            crew_words(),
            "派小弟要写明模型和深度，比如：claude --model claude-opus-5-5 --effort high；codex -m gpt-6.2-sol -c model_reasoning_effort=high；agy --model gemini-4-neon-high"
        );
        // The CLI, which does not build on this crate, tells the Host the same words.
        assert!(include_str!("../../cli/src/term.rs").contains(&format!("没有开终端；{}\"", crew_words())));
    }
}
