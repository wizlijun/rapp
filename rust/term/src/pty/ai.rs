//! Which model and effort the AI CLI in front runs on (model-tier spec §4, plan segment 2), for the card's mark.
//!
//! Best first: what the CLI's status line last wrote for this terminal (`rapp statusline`, Claude Code and agy only, it
//! follows `/model` and `/effort`); then what the program was started with: its arguments, for Claude Code two environment
//! variables, and the CLI's own settings file. Model and effort may come from different places. What was started with is
//! read once, when the program comes to the front; the status line's record is looked at again only when its file changed.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The programs whose model is told.
pub const PROGS: [&str; 5] = ["claude", "codex", "agy", "opencode", "dsh-tui"];

/// How much older than the program's start a status-line record may be and still be its own (seconds): the holder sees a new
/// program in front up to a second late, and records count whole seconds.
pub const SLACK: u64 = 3;

/// What a row says of the AI CLI in front: none of model and effort when nothing told them (the card then shows `?`).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Ai {
    pub prog: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
}

/// Whether `prog` is one of [`PROGS`].
pub fn is_ai(prog: &str) -> bool {
    PROGS.contains(&prog)
}

/// A model and an effort, as one place tells them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// A value without quotes around it; none when empty.
fn unquoted(v: &str) -> Option<String> {
    let v = v.trim();
    let v = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).or_else(|| v.strip_prefix('\'')?.strip_suffix('\'')).unwrap_or(v);
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// What `prog`'s arguments say (`argv[0]` first). The last of a flag given twice counts; nothing after `--`.
pub fn from_argv(prog: &str, argv: &[String]) -> Said {
    let (model_flags, effort_flags, config_flags): (&[&str], &[&str], &[&str]) = match prog {
        "claude" | "agy" => (&["--model"], &["--effort"], &[]),
        "codex" => (&["-m", "--model"], &[], &["-c", "--config"]),
        "opencode" => (&["-m", "--model"], &[], &[]),
        _ => return Said::default(),
    };
    let mut said = Said::default();
    let mut i = 1;
    while i < argv.len() {
        let a = argv[i].as_str();
        if a == "--" {
            break;
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (a, None),
        };
        let known = model_flags.contains(&name) || effort_flags.contains(&name) || config_flags.contains(&name);
        if !known {
            i += 1;
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => {
                i += 1;
                match argv.get(i) {
                    Some(v) => v.as_str(),
                    None => break,
                }
            }
        };
        i += 1;
        if model_flags.contains(&name) {
            said.model = unquoted(value).or(said.model);
        } else if effort_flags.contains(&name) {
            said.effort = unquoted(value).or(said.effort);
        } else if let Some((k, v)) = value.split_once('=') {
            match k.trim() {
                "model" => said.model = unquoted(v).or(said.model),
                "model_reasoning_effort" => said.effort = unquoted(v).or(said.effort),
                _ => {}
            }
        }
    }
    said
}

/// What Claude Code's environment says: `ANTHROPIC_MODEL` and `CLAUDE_CODE_EFFORT_LEVEL`.
pub fn from_env(prog: &str, env: &dyn Fn(&str) -> Option<String>) -> Said {
    if prog != "claude" {
        return Said::default();
    }
    let get = |k: &str| env(k).and_then(|v| unquoted(&v));
    Said { model: get("ANTHROPIC_MODEL"), effort: get("CLAUDE_CODE_EFFORT_LEVEL") }
}

/// Of Claude Code's `settings.json`: its `model`, and the effort of `model` (or else of its own) in `modelSettings`, or
/// else the one for all models.
pub fn claude_settings(text: &str, model: Option<&str>) -> Said {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Said::default() };
    let s = |x: &serde_json::Value| x.as_str().and_then(unquoted);
    let own = s(&v["model"]);
    let effort = model
        .or(own.as_deref())
        .and_then(|m| s(&v["modelSettings"][m]["effortLevel"]))
        .or_else(|| s(&v["effortLevel"]));
    Said { model: own, effort }
}

/// Of codex's `config.toml`: the top-level `model` and `model_reasoning_effort` (before any `[section]`).
pub fn codex_config(text: &str) -> Said {
    let mut said = Said::default();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            break;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        // A quoted value ends at its closing quote; a bare one at a comment.
        let v = match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
            _ => v.split('#').next().unwrap_or(""),
        };
        match k.trim() {
            "model" => said.model = unquoted(v),
            "model_reasoning_effort" => said.effort = unquoted(v),
            _ => {}
        }
    }
    said
}

/// JSON with comments and trailing commas (`.jsonc`) as plain JSON.
pub fn plain_json(text: &str) -> String {
    let b = text.as_bytes();
    // First the comments, then the commas left before a `}` or `]`: a comment may stand between the two.
    let mut out = Vec::with_capacity(b.len());
    each_outside_strings(b, &mut out, |b, i, out| match (b[i], b.get(i + 1)) {
        (b'/', Some(b'/')) => b[i..].iter().position(|&c| c == b'\n').map_or(b.len(), |n| i + n),
        (b'/', Some(b'*')) => b[i + 2..].windows(2).position(|w| w == b"*/").map_or(b.len(), |n| i + 2 + n + 2),
        (c, _) => {
            out.push(c);
            i + 1
        }
    });
    let b = out;
    let mut out = Vec::with_capacity(b.len());
    each_outside_strings(&b, &mut out, |b, i, out| {
        let next = b[i + 1..].iter().find(|x| !x.is_ascii_whitespace());
        if b[i] != b',' || !matches!(next, Some(b'}' | b']')) {
            out.push(b[i]);
        }
        i + 1
    });
    String::from_utf8_lossy(&out).into_owned()
}

/// Copies `b` to `out`: strings as they are, and between them what `f` does from a byte on (it gives the next one to look at).
fn each_outside_strings(b: &[u8], out: &mut Vec<u8>, mut f: impl FnMut(&[u8], usize, &mut Vec<u8>) -> usize) {
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str || c == b'"' {
            out.push(c);
            if in_str && c == b'\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 1;
            } else if c == b'"' {
                in_str = !in_str;
            }
            i += 1;
            continue;
        }
        i = f(b, i, out);
    }
}

/// The top-level `model` of a JSON (or JSONC) settings file.
fn json_model(text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&plain_json(text)).ok()?;
    v["model"].as_str().and_then(unquoted)
}

/// What `prog`'s own settings file under `home` says; `model` is the model found so far, whose effort Claude Code keeps apart.
/// `env` is the program's environment, which may move the file (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`).
pub fn from_config(prog: &str, home: &Path, env: &dyn Fn(&str) -> Option<String>, model: Option<&str>) -> Said {
    let read = |p: PathBuf| std::fs::read_to_string(p).ok();
    let dir = |var: &str, own: &str| env(var).filter(|d| !d.is_empty()).map_or_else(|| home.join(own), PathBuf::from);
    match prog {
        "claude" => read(dir("CLAUDE_CONFIG_DIR", ".claude").join("settings.json")).map_or_else(Said::default, |t| claude_settings(&t, model)),
        "codex" => read(dir("CODEX_HOME", ".codex").join("config.toml")).map_or_else(Said::default, |t| codex_config(&t)),
        "agy" => Said { model: read(home.join(".gemini").join("antigravity-cli").join("settings.json")).and_then(|t| json_model(&t)), effort: None },
        "opencode" => {
            let d = home.join(".config").join("opencode");
            let model = ["opencode.json", "opencode.jsonc"].iter().find_map(|f| read(d.join(f)).and_then(|t| json_model(&t)));
            Said { model, effort: None }
        }
        _ => Said::default(),
    }
}

/// Whether what `prog` was started with includes its environment.
pub fn reads_env(prog: &str) -> bool {
    matches!(prog, "claude" | "codex")
}

/// What `prog` was started with: its arguments, its environment, then its settings file under `home`. Claude Code's effort
/// variable comes before its `--effort`, as it does for Claude Code itself.
pub fn at_start(prog: &str, argv: &[String], env: &dyn Fn(&str) -> Option<String>, home: Option<&Path>) -> Said {
    let a = from_argv(prog, argv);
    let e = from_env(prog, env);
    let model = a.model.or(e.model);
    let effort = e.effort.or(a.effort);
    let c = home.map(|h| from_config(prog, h, env, model.as_deref())).unwrap_or_default();
    Said { model: model.or(c.model), effort: effort.or(c.effort) }
}

/// What dsh-tui's footer, the last row of its screen, says: `deepseek-flash · high · reasoning standard · … · idle`. It
/// follows `/model` and `/effort`, and is the one place that tells them: dsh-tui takes neither as an option.
pub fn dsh_footer(row: &str) -> Option<Said> {
    let mut parts = row.trim().split(" · ");
    let (model, effort) = (parts.next()?, parts.next()?);
    let word = |w: &str, more: &str| !w.is_empty() && w.len() <= 64 && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || more.contains(c));
    (word(model, "-._/") && model.starts_with("deepseek") && word(effort, "") && effort.len() <= 10)
        .then(|| Said { model: Some(model.into()), effort: Some(effort.into()) })
}

/// What `rapp statusline` wrote for one terminal.
#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The Unix second it was written.
    pub at: u64,
    pub prog: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// The CLI's session (Claude Code's `session_id`, agy's `conversation_id`): which of its sessions runs in this terminal
    /// (SF-261213-07). A record of an older relay has none.
    #[serde(default)]
    pub session: Option<String>,
    /// agy says an approval waits (its `tool_confirmation_pending`), a subagent's too. False in a record of an older relay.
    #[serde(default)]
    pub asks: bool,
}

/// Where `rapp statusline` writes the record of the terminal `key`.
pub fn record_path(home: &Path, key: &str) -> PathBuf {
    home.join(".config").join("rapp").join("statusline").join("term").join(format!("{key}.json"))
}

/// Whether `r` is of the program `prog` in front since the Unix second `since`.
pub fn fresh(r: &Record, prog: &str, since: u64) -> bool {
    r.prog == prog && r.at + SLACK >= since
}

/// The AI CLI in front, as the holder saw it come.
#[derive(Clone, Debug)]
struct Run {
    pgrp: i32,
    prog: String,
    /// The Unix second the holder first saw it in front.
    since: u64,
    start: Said,
}

/// What the holder keeps to tell [`Ai`].
#[derive(Default, Debug)]
pub struct Watch {
    /// The status line's record of this terminal; none where it has none.
    record: Option<PathBuf>,
    /// The last AI CLI seen in front. Kept while another program is: one stopped (`^Z`) and brought back is the same.
    run: Option<Run>,
    /// The record file's time when last read, and what it held.
    read: Option<(SystemTime, Option<Record>)>,
}

impl Watch {
    pub fn new(record: Option<PathBuf>) -> Watch {
        Watch { record, ..Watch::default() }
    }

    /// The program `prog` of the group `pgrp` is in front now, at the Unix second `now`. An AI CLI not seen before is read
    /// with `read` (its group's leader and name); true when it was.
    pub fn follow(&mut self, prog: Option<&str>, pgrp: Option<i32>, now: u64, read: impl FnOnce(i32, &str) -> Said) -> bool {
        let (Some(prog), Some(pgrp)) = (prog, pgrp) else { return false };
        if !is_ai(prog) || self.run.as_ref().is_some_and(|r| r.pgrp == pgrp && r.prog == prog) {
            return false;
        }
        let start = read(pgrp, prog);
        self.run = Some(Run { pgrp, prog: prog.into(), since: now, start });
        true
    }

    /// The screen of the program `prog` in front says `said` (dsh-tui's footer): that from now on. Whether it is news.
    pub fn saw(&mut self, prog: &str, said: Said) -> bool {
        match self.run.as_mut().filter(|r| r.prog == prog) {
            Some(r) if r.start != said => {
                r.start = said;
                true
            }
            _ => false,
        }
    }

    /// What to tell of the program `prog` of the group `pgrp` in front; none unless it is an AI CLI [`Watch::follow`] saw.
    pub fn now(&mut self, prog: Option<&str>, pgrp: Option<i32>) -> Option<Ai> {
        let (prog, pgrp) = (prog?, pgrp?);
        let run = self.run.clone().filter(|r| r.pgrp == pgrp && r.prog == prog)?;
        let rec = self.record().filter(|r| fresh(r, prog, run.since));
        let (model, effort) = match rec {
            Some(r) => (r.model.or(run.start.model), r.effort.or(run.start.effort)),
            None => (run.start.model, run.start.effort),
        };
        Some(Ai { prog: prog.into(), model, effort })
    }

    /// The Unix second of the status line's record of the program `prog` of the group `pgrp` in front, when it is of this run
    /// and says that an approval waits; none otherwise. Only agy's say it.
    pub fn asks(&mut self, prog: Option<&str>, pgrp: Option<i32>) -> Option<u64> {
        let (prog, pgrp) = (prog?, pgrp?);
        let run = self.run.clone().filter(|r| r.pgrp == pgrp && r.prog == prog)?;
        self.record().filter(|r| r.asks && fresh(r, prog, run.since)).map(|r| r.at)
    }

    /// The record, read again only when its file changed; none when there is none or it does not parse.
    fn record(&mut self) -> Option<Record> {
        let path = self.record.as_ref()?;
        let Ok(at) = std::fs::metadata(path).and_then(|m| m.modified()) else {
            self.read = None;
            return None;
        };
        if let Some((seen, r)) = &self.read {
            if *seen == at {
                return r.clone();
            }
        }
        let r = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Record>(&b).ok());
        self.read = Some((at, r.clone()));
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn said(m: Option<&str>, e: Option<&str>) -> Said {
        Said { model: m.map(Into::into), effort: e.map(Into::into) }
    }
    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn claude_and_agy_arguments() {
        assert_eq!(from_argv("claude", &argv(&["claude", "--model", "sonnet", "--effort", "high"])), said(Some("sonnet"), Some("high")));
        assert_eq!(from_argv("claude", &argv(&["claude", "--model=claude-opus-5-5", "--effort=max", "fix it"])), said(Some("claude-opus-5-5"), Some("max")));
        assert_eq!(from_argv("agy", &argv(&["agy", "--model", "gemini-4-neon-high"])), said(Some("gemini-4-neon-high"), None));
        // The last one counts; nothing after `--`; a flag with no value at the end says nothing.
        assert_eq!(from_argv("claude", &argv(&["claude", "--model", "a", "--model", "b", "--", "--model", "c"])), said(Some("b"), None));
        assert_eq!(from_argv("claude", &argv(&["claude", "-p", "hi", "--model"])), said(None, None));
        // Another CLI's flags are not these.
        assert_eq!(from_argv("claude", &argv(&["claude", "-m", "x"])), said(None, None));
        assert_eq!(from_argv("vim", &argv(&["vim", "--model", "x"])), said(None, None));
    }

    #[test]
    fn dsh_tui_says_its_model_in_its_footer() {
        let row = " deepseek-flash · high · reasoning standard · cards collapsed · ↑504 ↓43 · ctx 0% · workspace-write · running";
        assert_eq!(dsh_footer(row), Some(said(Some("deepseek-flash"), Some("high"))));
        assert_eq!(dsh_footer("deepseek-v4-pro · max · 推理 标准 · 空闲"), Some(said(Some("deepseek-v4-pro"), Some("max"))));
        for row in ["session ASKQ now · /Users/me/ws", "› deepseek-flash · high", "deepseek-flash", "Deepseek-Flash · high · x", "gpt-5 · high · x"] {
            assert_eq!(dsh_footer(row), None, "{row}");
        }
        // Over what it was started with, for its own run only.
        let mut w = Watch::new(None);
        assert!(w.follow(Some("dsh-tui"), Some(7), 100, |_, _| Said::default()));
        assert!(w.saw("dsh-tui", said(Some("deepseek-v4-pro"), Some("max"))));
        assert!(!w.saw("dsh-tui", said(Some("deepseek-v4-pro"), Some("max"))));
        assert!(!w.saw("claude", said(Some("x"), None)));
        let ai = w.now(Some("dsh-tui"), Some(7)).unwrap();
        assert_eq!((ai.model.as_deref(), ai.effort.as_deref()), (Some("deepseek-v4-pro"), Some("max")));
    }

    #[test]
    fn codex_arguments() {
        assert_eq!(from_argv("codex", &argv(&["codex", "-m", "gpt-6.2-sol", "-c", "model_reasoning_effort=high"])), said(Some("gpt-6.2-sol"), Some("high")));
        assert_eq!(from_argv("codex", &argv(&["codex", "--model", "gpt-luna"])), said(Some("gpt-luna"), None));
        assert_eq!(from_argv("codex", &argv(&["codex", "--model=gpt-luna"])), said(Some("gpt-luna"), None));
        assert_eq!(
            from_argv("codex", &argv(&["codex", "--config", "model=\"gpt-6.2-astra\"", "--config=model_reasoning_effort='xhigh'", "-c", "sandbox=x"])),
            said(Some("gpt-6.2-astra"), Some("xhigh"))
        );
        assert_eq!(from_argv("codex", &argv(&["codex", "resume", "-c", "model = gpt-6.2-sol"])), said(Some("gpt-6.2-sol"), None));
    }

    #[test]
    fn opencode_keeps_the_model_whole() {
        assert_eq!(from_argv("opencode", &argv(&["opencode", "-m", "deepseek/deepseek-v4-pro#max"])), said(Some("deepseek/deepseek-v4-pro#max"), None));
        assert_eq!(from_argv("opencode", &argv(&["opencode", "--model", "anthropic/claude-opus-5-5"])), said(Some("anthropic/claude-opus-5-5"), None));
    }

    #[test]
    fn claude_environment() {
        let env = |k: &str| match k {
            "ANTHROPIC_MODEL" => Some("claude-sonnet-5-5".to_string()),
            "CLAUDE_CODE_EFFORT_LEVEL" => Some("low".to_string()),
            _ => None,
        };
        assert_eq!(from_env("claude", &env), said(Some("claude-sonnet-5-5"), Some("low")));
        assert_eq!(from_env("codex", &env), said(None, None));
        // The model on the command line wins over the variable, the effort variable over `--effort`.
        assert_eq!(at_start("claude", &argv(&["claude", "--model", "opus", "--effort", "high"]), &env, None), said(Some("opus"), Some("low")));
    }

    #[test]
    fn claude_settings_effort_of_the_model() {
        let t = r#"{"model": "claude-opus-5-5", "effortLevel": "low",
            "modelSettings": {"claude-opus-5-5": {"effortLevel": "high"}, "claude-sonnet-5-5": {"effortLevel": "medium"}}}"#;
        assert_eq!(claude_settings(t, None), said(Some("claude-opus-5-5"), Some("high")));
        // The model found elsewhere is the one whose effort counts.
        assert_eq!(claude_settings(t, Some("claude-sonnet-5-5")), said(Some("claude-opus-5-5"), Some("medium")));
        assert_eq!(claude_settings(t, Some("claude-haiku-5-5")), said(Some("claude-opus-5-5"), Some("low")));
        assert_eq!(claude_settings(r#"{"model": null, "effortLevel": null}"#, None), said(None, None));
        assert_eq!(claude_settings("not json", None), said(None, None));
    }

    #[test]
    fn codex_config_top_level_only() {
        let t = "# mine\nmodel = \"gpt-6-luna\"  # cheap\nmodel_reasoning_effort = 'high'\n\n[profiles.deep]\nmodel = \"gpt-6.2-astra\"\n";
        assert_eq!(codex_config(t), said(Some("gpt-6-luna"), Some("high")));
        assert_eq!(codex_config("model_reasoning_effort = medium # bare\n"), said(None, Some("medium")));
        assert_eq!(codex_config("[x]\nmodel = \"a\"\n"), said(None, None));
    }

    #[test]
    fn jsonc_comments_and_trailing_commas() {
        let t = "{\n // the model\n \"model\": \"deepseek/deepseek-v4-pro\", /* why */\n \"url\": \"http://x//y\",\n}\n";
        assert_eq!(json_model(t).as_deref(), Some("deepseek/deepseek-v4-pro"));
        assert_eq!(plain_json(r#"{"a": "x\"//", "b": [1,2,],}"#), r#"{"a": "x\"//", "b": [1,2]}"#);
    }

    #[test]
    fn settings_files_under_home() {
        let d = tempfile::tempdir().unwrap();
        let h = d.path();
        let put = |p: &str, t: &str| {
            let p = h.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        put(".claude/settings.json", r#"{"modelSettings": {"claude-opus-5-5": {"effortLevel": "xhigh"}}}"#);
        put(".codex/config.toml", "model = \"gpt-6.2-sol\"\nmodel_reasoning_effort = \"medium\"\n");
        put(".gemini/antigravity-cli/settings.json", r#"{"model": "Claude Sonnet 5.5 (Medium)"}"#);
        put(".config/opencode/opencode.jsonc", "{\"model\": \"deepseek/deepseek-v4-pro\", // x\n}");
        // Model from the arguments, effort from the settings of that model.
        assert_eq!(at_start("claude", &argv(&["claude", "--model", "claude-opus-5-5"]), &no_env, Some(h)), said(Some("claude-opus-5-5"), Some("xhigh")));
        assert_eq!(at_start("claude", &argv(&["claude"]), &no_env, Some(h)), said(None, None));
        assert_eq!(at_start("codex", &argv(&["codex", "-c", "model_reasoning_effort=low"]), &no_env, Some(h)), said(Some("gpt-6.2-sol"), Some("low")));
        assert_eq!(at_start("agy", &argv(&["agy"]), &no_env, Some(h)), said(Some("Claude Sonnet 5.5 (Medium)"), None));
        assert_eq!(at_start("opencode", &argv(&["opencode"]), &no_env, Some(h)), said(Some("deepseek/deepseek-v4-pro"), None));
        // The program's own environment moves codex's directory.
        put("other/config.toml", "model = \"gpt-luna\"\n");
        let moved = h.join("other").to_string_lossy().into_owned();
        let env = move |k: &str| (k == "CODEX_HOME").then(|| moved.clone());
        assert_eq!(at_start("codex", &argv(&["codex"]), &env, Some(h)), said(Some("gpt-luna"), None));
        // Nothing there: nothing said.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(at_start("codex", &argv(&["codex"]), &no_env, Some(empty.path())), said(None, None));
    }

    #[test]
    fn a_record_counts_only_for_its_own_program_run() {
        let r = Record { at: 100, prog: "claude".into(), model: Some("m".into()), effort: None, session: None, asks: false };
        assert!(fresh(&r, "claude", 100));
        assert!(fresh(&r, "claude", 100 + SLACK));
        assert!(!fresh(&r, "claude", 101 + SLACK));
        assert!(!fresh(&r, "agy", 90));
    }

    /// Writes the record and moves its file time on, as a later write would.
    fn put_record(path: &Path, text: &str, step: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let at = SystemTime::now() + std::time::Duration::from_secs(step);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn the_watch_reads_once_and_prefers_a_fresh_record() {
        let d = tempfile::tempdir().unwrap();
        let path = record_path(d.path(), "1796734500T0A");
        let mut w = Watch::new(Some(path.clone()));
        let start = said(Some("claude-sonnet-5-5"), Some("medium"));
        let reads = std::cell::Cell::new(0);
        let follow = |w: &mut Watch, prog: &str, pgrp: i32, now: u64| {
            w.follow(Some(prog), Some(pgrp), now, |_, _| {
                reads.set(reads.get() + 1);
                start.clone()
            })
        };
        assert!(follow(&mut w, "claude", 42, 1000));
        assert!(!follow(&mut w, "claude", 42, 1001));
        let ai = |m: &str, e: Option<&str>| Some(Ai { prog: "claude".into(), model: Some(m.into()), effort: e.map(Into::into) });
        assert_eq!(w.now(Some("claude"), Some(42)), ai("claude-sonnet-5-5", Some("medium")));
        // Not what is in front now: nothing.
        assert_eq!(w.now(Some("zsh"), Some(5)), None);
        assert_eq!(w.now(Some("claude"), Some(43)), None);
        // A record from before this run is another run's.
        put_record(&path, r#"{"at": 900, "prog": "claude", "model": "claude-haiku-5-5", "effort": "low"}"#, 0);
        assert_eq!(w.now(Some("claude"), Some(42)), ai("claude-sonnet-5-5", Some("medium")));
        // One of this run wins; an effort it lacks comes from the start.
        put_record(&path, r#"{"at": 1005, "prog": "claude", "model": "claude-opus-5-5"}"#, 5);
        assert_eq!(w.now(Some("claude"), Some(42)), ai("claude-opus-5-5", Some("medium")));
        // Of another program: not counted.
        put_record(&path, r#"{"at": 1005, "prog": "agy", "model": "x"}"#, 10);
        assert_eq!(w.now(Some("claude"), Some(42)), ai("claude-sonnet-5-5", Some("medium")));
        // Gone: what it was started with.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(w.now(Some("claude"), Some(42)), ai("claude-sonnet-5-5", Some("medium")));
        // Back to the shell and to the same program (`^Z`, `fg`): not read again. Another program is.
        assert!(!follow(&mut w, "zsh", 5, 1010));
        assert!(!follow(&mut w, "claude", 42, 1011));
        assert!(!follow(&mut w, "vim", 50, 1012));
        assert!(follow(&mut w, "codex", 51, 1013));
        assert_eq!(reads.get(), 2);
        assert_eq!(w.now(Some("claude"), Some(42)), None);
        assert_eq!(w.now(Some("codex"), Some(51)).unwrap().prog, "codex");
    }

    #[test]
    fn the_watch_tells_when_agy_s_record_says_it_waits() {
        let d = tempfile::tempdir().unwrap();
        let path = record_path(d.path(), "1796734500T0A");
        let mut w = Watch::new(Some(path.clone()));
        assert!(w.follow(Some("agy"), Some(42), 1000, |_, _| Said::default()));
        assert_eq!(w.asks(Some("agy"), Some(42)), None);
        put_record(&path, r#"{"at": 1005, "prog": "agy", "model": "m", "asks": true}"#, 0);
        assert_eq!(w.asks(Some("agy"), Some(42)), Some(1005));
        // Not any more; of another run; of another program; not what is in front.
        put_record(&path, r#"{"at": 1006, "prog": "agy", "model": "m"}"#, 5);
        assert_eq!(w.asks(Some("agy"), Some(42)), None);
        put_record(&path, r#"{"at": 900, "prog": "agy", "model": "m", "asks": true}"#, 10);
        assert_eq!(w.asks(Some("agy"), Some(42)), None);
        put_record(&path, r#"{"at": 1007, "prog": "claude", "model": "m", "asks": true}"#, 15);
        assert_eq!(w.asks(Some("agy"), Some(42)), None);
        put_record(&path, r#"{"at": 1008, "prog": "agy", "model": "m", "asks": true}"#, 20);
        assert_eq!(w.asks(Some("zsh"), Some(5)), None);
        assert_eq!(w.asks(Some("agy"), Some(42)), Some(1008));
    }

    #[test]
    fn nothing_found_tells_the_program_alone() {
        let mut w = Watch::new(None);
        w.follow(Some("opencode"), Some(7), 1, |_, _| Said::default());
        let ai = w.now(Some("opencode"), Some(7)).unwrap();
        assert_eq!(serde_json::to_value(&ai).unwrap(), serde_json::json!({"prog": "opencode"}));
    }
}
