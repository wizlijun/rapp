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
        p.extend(["-p", "--profile"]);
    }
    p
}

/// The keys of `-c key=value` (codex) that pick the model.
fn sets(prog: &str) -> &'static [&'static str] {
    match prog {
        "codex" => &["model", "profile"],
        _ => &[],
    }
}

/// Whether `args` (those after the program `prog`) are the person's own choice, to be run as they are: a subcommand,
/// help or the version, or a model named. Words after `--` are a prompt.
pub fn own_choice(prog: &str, args: &[String]) -> bool {
    if args.first().is_some_and(|a| subcommands(prog).contains(&a.as_str())) {
        return true;
    }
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

/// The variable that holds the default arguments of `prog` for the hook, like `RAPP_AI_CLAUDE`; beside it `_SAY` (what the
/// person reads), `_PICK` (the flags that pick a model), `_SUBS` (subcommands), `_SETS` (keys of `-c` that pick a model)
/// and `_STOP` (why it is not started).
fn var(prog: &str) -> String {
    format!("RAPP_AI_{}", prog.to_ascii_uppercase())
}

/// Every variable [`env`] may set: those it does not set this time are taken away, so a stray one is never taken for ours.
pub fn vars() -> Vec<String> {
    CLIS.iter().flat_map(|c| ["", "_SAY", "_PICK", "_SUBS", "_SETS", "_STOP"].map(|s| format!("{}{s}", var(c)))).collect()
}

/// What the hook's functions are given, for a shell started now: each CLI's default (its words split at spaces, none with a
/// space inside), and codex's `_STOP` when this computer's codex cannot use its default (`codex_dir`: its home).
pub fn env(codex_dir: Option<&Path>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for prog in CLIS {
        let (Some(args), Some(say)) = (model_tiers::default_args(prog), model_tiers::default_text(prog)) else { continue };
        if args.iter().any(|a| a.is_empty() || a.contains(char::is_whitespace)) {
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

/// When codex in `codex_dir` cannot use its default model: the model to name instead in an example (the first the account
/// lists, or `<模型>`). Known only from codex's own cache of the account's models (`models_cache.json`); without one, or
/// with an empty one, nothing is known and the default is tried (codex then says what is wrong itself).
pub fn codex_unusable(codex_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(codex_dir.join("models_cache.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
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

/// The name of codex's default, like `GPT-6.2 Sol`.
fn codex_default_name() -> String {
    model_tiers::table().and_then(|t| t.default_of("codex")).map_or_else(|| "默认模型".into(), |(_, m, _)| m.name.clone())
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

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(e["RAPP_AI_CODEX_PICK"], "-m --model -p --profile");
        assert_eq!(e["RAPP_AI_CODEX_SETS"], "model profile");
        assert_eq!(e["RAPP_AI_AGY"], "--model gemini-4-neon-high");
        assert_eq!(e["RAPP_AI_AGY_SAY"], "Gemini 4 Neon · H");
        assert!(e["RAPP_AI_AGY_SUBS"].split(' ').any(|s| s == "models"));
        assert!(!e.contains_key("RAPP_AI_CODEX_STOP"));
        assert!(!e.keys().any(|k| k.contains("OPENCODE")));
        // Every one it sets is one the holder takes away when unset.
        assert!(e.keys().all(|k| vars().contains(k)), "{e:?}");
        assert!(vars().contains(&"RAPP_AI_CODEX_STOP".to_string()));
    }

    fn cache(models: serde_json::Value) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("models_cache.json"), serde_json::json!({"fetched_at": "x", "models": models}).to_string()).unwrap();
        d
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
