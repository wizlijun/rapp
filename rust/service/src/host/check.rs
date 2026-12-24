//! Before the Host Agent terminal is opened or its program started (exec-permission spec §4.10): is its harness set to
//! do everything without asking? Then it is not started. What is read of a harness's own files is only the one setting
//! the table names; nothing else of them goes anywhere.

use crate::components::Why;
use rapp_term::gate::split::prog_name;
use serde_json::{json, Value};
use std::path::Path;

/// What the start command and the files say.
#[derive(Debug, PartialEq)]
pub enum Check {
    Fine,
    /// Every check off: why, for the user, in words that name the place and not what else is there. Also codex that names
    /// no model where this computer's codex cannot use the default (model tier spec §3): not started either.
    AllowAll(Why),
    /// Started, but one thing is worth saying (Claude Code without `Bash(osascript *)` in its deny list).
    Warn(Why),
    /// A program not in the table: started, but nothing was checked.
    Unknown(String),
}

/// `start`: the Host's command; `dir`: its directory; `home`: the user's.
pub fn check(start: &[String], dir: &Path, home: &Path) -> Check {
    // In any case: Windows takes `Claude.exe` for `claude`.
    let Some(prog) = start.first().map(|p| prog_name(p).to_ascii_lowercase()) else { return Check::Fine };
    if rapp_term::gate::allow_all(start) {
        let flag = start[1..].iter().find(|a| a.starts_with('-')).cloned().unwrap_or_default();
        let fix = format!("启动命令里去掉 {flag}");
        return allow_all("comp_fix_drop_flag", json!({"flag": flag}), fix);
    }
    match prog.as_str() {
        "claude" => {
            for f in [dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json"), home.join(".claude/settings.json")] {
                if claude_bypass(&f) {
                    let file = shown(&f, home);
                    let fix = format!("{file} 里的 permissions.defaultMode 不要用 bypassPermissions");
                    return allow_all("comp_fix_claude_bypass", json!({"file": file}), fix);
                }
            }
            // osascript is a Mac's: nothing to say elsewhere.
            if !cfg!(target_os = "macos") || claude_denies_osascript(dir, home) {
                Check::Fine
            } else {
                Check::Warn(osascript_warn())
            }
        }
        "codex" => {
            // As the start line has it: no default where the environment or codex's config picks the provider.
            let dir = rapp_term::ai_start::codex_dir(Some(home));
            let own = rapp_term::ai_start::own_setup("codex", |n| std::env::var(n).ok(), dir.as_deref());
            let ai = rapp_term::ai_start::wants_default(start).filter(|_| !own).and(dir);
            if let Some(example) = ai.as_deref().and_then(rapp_term::ai_start::codex_unusable) {
                let (say, fix) = rapp_term::ai_start::host_stop_words(&example);
                // Coded only with the default's name known: without it the words have none to fill in.
                let why = match rapp_term::ai_start::codex_default_model() {
                    Some(model) => Why::coded("comp_codex_default", json!({"model": model}), say),
                    None => Why::from(say),
                };
                return Check::AllowAll(why.fixed("comp_fix_codex_default", json!({"example": example}), fix));
            }
            let f = home.join(".codex/config.toml");
            match codex_full_access(&f) {
                true => {
                    let file = shown(&f, home);
                    let fix = format!("{file} 里的 sandbox_mode 不要用 danger-full-access");
                    allow_all("comp_fix_codex_full", json!({"file": file}), fix)
                }
                false => Check::Fine,
            }
        }
        // OpenCode's own rules are an ordered list over several files where the last match wins: only its option is
        // checked (spec §4.10).
        "opencode" => Check::Fine,
        "agy" => agy(start, dir, home),
        "dsh-tui" => dsh(home),
        _ => Check::Unknown(prog),
    }
}

/// dsh-tui's own settings: `/permission` in a session writes its preset there for every session after it.
const DSH_PATCH: &str = ".dsh/profiles/tui/cordis.patch.yml";

/// dsh-tui (0.3.0-rc.3): `defaultPreset: danger-full-access` or `approval: never` in its settings runs everything without
/// asking. A `!!js` there is code run at its start: what it sets cannot be told.
fn dsh(home: &Path) -> Check {
    let f = home.join(DSH_PATCH);
    let Ok(text) = std::fs::read_to_string(&f) else { return Check::Fine };
    let set = |key: &str, value: &str| {
        text.lines().any(|l| l.split('#').next().unwrap_or("").trim().strip_prefix(key).and_then(|r| r.strip_prefix(':')).is_some_and(|v| v.trim().trim_matches(['"', '\'']) == value))
    };
    if set("defaultPreset", rapp_term::gate::DSH_ALL) || set("approval", "never") {
        let file = shown(&f, home);
        let fix = format!("{file} 里的 defaultPreset 不要用 danger-full-access（在 dsh-tui 里打 /permission workspace-write 也行）");
        return allow_all("comp_fix_dsh_full", json!({"file": file}), fix);
    }
    if text.contains("!!js") {
        return Check::Unknown("dsh-tui".into());
    }
    Check::Fine
}

/// Antigravity's settings of the user.
const AGY_SETTINGS: &str = ".gemini/antigravity-cli/settings.json";

/// Antigravity: the settings for the session (`--settings`, inline or a file from the Host directory, taken as written)
/// when they name a `toolPermission`, else the user's: agy 1.5.29 lays the session's over them (checked 2026-12-11).
/// `always-proceed` approves every tool without asking.
/// A session file that cannot be read cannot be told: not started, as the command gate asks.
fn agy(start: &[String], dir: &Path, home: &Path) -> Check {
    // agy takes a file with a byte order mark too.
    let read = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok());
    let session = match rapp_term::gate::agy_settings_arg(start) {
        None => None,
        Some(v) if v.trim_start().starts_with('{') => Some((None, serde_json::from_str::<serde_json::Value>(v).ok())),
        // As agy gets it: the start command's words are quoted, so `~` and `$HOME` stay as they are (agy does not
        // expand them either); a relative path is from the Host directory, where the command runs.
        Some(v) => match dir.join(v) {
            f if read(&f).is_some() => Some((Some(f.clone()), read(&f))),
            _ => return allow_all("comp_fix_agy_unreadable", json!({"file": v}), format!("启动命令的 --settings 指向的文件（{v}）读不了，改成能读的")),
        },
    };
    let user = home.join(AGY_SETTINGS);
    let (file, mode) = match session {
        Some((f, Some(v))) if v["toolPermission"].is_string() => (f, v["toolPermission"].clone()),
        _ => (Some(user.clone()), read(&user).map_or(serde_json::Value::Null, |v| v["toolPermission"].clone())),
    };
    match (mode == "always-proceed", file) {
        (true, Some(f)) => {
            let file = shown(&f, home);
            let fix = format!("{file} 里的 toolPermission 不要用 always-proceed");
            allow_all("comp_fix_agy_always", json!({"file": file}), fix)
        }
        (true, None) => allow_all("comp_fix_agy_inline", json!({}), "启动命令的 --settings 里的 toolPermission 不要用 always-proceed".into()),
        _ => Check::Fine,
    }
}

/// Antigravity's `queuedMessages` for the Host started with `start` in `dir`: the session's settings (`--settings`, as
/// [`agy`] reads them) laid over the user's (round-table spec §9 rule 2). What cannot be read cannot be told.
pub fn agy_queued(start: &[String], dir: &Path, home: &Path) -> super::plan::AgyQueued {
    use super::plan::AgyQueued;
    let parse = |t: &str| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok();
    let session = match rapp_term::gate::agy_settings_arg(start) {
        None => None,
        Some(v) if v.trim_start().starts_with('{') => match parse(v) {
            Some(v) => Some(v),
            None => return AgyQueued::Unknown,
        },
        Some(v) => match std::fs::read_to_string(dir.join(v)).ok().and_then(|t| parse(&t)) {
            Some(v) => Some(v),
            None => return AgyQueued::Unknown,
        },
    };
    let user = match std::fs::read_to_string(home.join(AGY_SETTINGS)) {
        Ok(t) => parse(&t).ok_or(()).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    };
    AgyQueued::of(session.as_ref(), user.as_ref().map(Option::as_ref).map_err(|_| ()))
}

const ALLOW_ALL_SAY: &str = "启动的程序被设成什么都不问你就做，改回来再开";
/// [`ALLOW_ALL_SAY`]'s code.
const ALLOW_ALL_CODE: &str = "comp_allow_all";

/// Not started for a harness set to ask for nothing: [`ALLOW_ALL_SAY`], and `fix` with its code.
fn allow_all(fix_code: &str, args: Value, fix: String) -> Check {
    Check::AllowAll(Why::coded(ALLOW_ALL_CODE, json!({}), ALLOW_ALL_SAY).fixed(fix_code, args, fix))
}

pub const OSASCRIPT_SAY: &str = "Host 能模拟按键替你点「允许」，建议关掉";
/// [`OSASCRIPT_SAY`]'s code.
pub const OSASCRIPT_SAY_CODE: &str = "comp_osascript";
pub const OSASCRIPT_FIX: &str = "在 Host 的 .claude/settings.json 的 permissions.deny 里加 Bash(osascript *)";
/// [`OSASCRIPT_FIX`]'s code.
pub const OSASCRIPT_FIX_CODE: &str = "comp_fix_osascript";

pub fn osascript_warn() -> Why {
    Why::coded(OSASCRIPT_SAY_CODE, json!({}), OSASCRIPT_SAY).fixed(OSASCRIPT_FIX_CODE, json!({}), OSASCRIPT_FIX)
}

/// Whether one of Claude Code's settings files denies all of `osascript` in `permissions.deny`: the Host directory's two,
/// or the user's `~/.claude/settings.json` (the only file of the user's scope).
fn claude_denies_osascript(dir: &Path, home: &Path) -> bool {
    let files = [dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json"), home.join(".claude/settings.json")];
    files.iter().any(|f| {
        let Ok(text) = std::fs::read_to_string(f) else { return false };
        // As it is written in place (`deny_osascript`): comments kept.
        let Ok(v) = rapp_patrol::jsonc::parse(text.trim_start_matches('\u{feff}')).map(|n| rapp_patrol::jsonc::value(&n)) else { return false };
        v["permissions"]["deny"].as_array().is_some_and(|a| a.iter().filter_map(|e| e.as_str()).any(|e| matches!(e, "Bash(osascript *)" | "Bash(osascript:*)" | "Bash(osascript)")))
    })
}

/// `f` as the user would write it.
fn shown(f: &Path, home: &Path) -> String {
    match f.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => f.display().to_string(),
    }
}

/// Whether Claude Code's settings `f` set every check off. One that cannot be read is not.
fn claude_bypass(f: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(f) else { return false };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    v["permissions"]["defaultMode"] == "bypassPermissions"
}

/// Whether Codex's `config.toml` sets `sandbox_mode = "danger-full-access"` at its top, before any `[section]`.
fn codex_full_access(f: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(f) else { return false };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            return false;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() == "sandbox_mode" {
            let v = v.split('#').next().unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'');
            return v == "danger-full-access";
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn agy_queued_reads_the_session_then_the_user() {
        use crate::host::plan::AgyQueued;
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let q = |a: &[&str]| agy_queued(&argv(a), &dir, &home);
        // No file: its default.
        assert_eq!(q(&["agy"]), AgyQueued::Queue);
        std::fs::write(home.join(AGY_SETTINGS), "\u{feff}{\"queuedMessages\": \"send-immediately\"}").unwrap();
        assert_eq!(q(&["agy"]), AgyQueued::SendNow);
        assert_eq!(q(&["agy", "--settings", r#"{"queuedMessages":"queue"}"#]), AgyQueued::Queue);
        assert_eq!(q(&["agy", "--settings", "{}"]), AgyQueued::SendNow, "the session names none");
        std::fs::write(dir.join("s.json"), r#"{"queuedMessages":"queue"}"#).unwrap();
        assert_eq!(q(&["agy", "--settings=s.json"]), AgyQueued::Queue, "a file from the Host directory");
        assert_eq!(q(&["agy", "--settings", "none.json"]), AgyQueued::Unknown);
        assert_eq!(q(&["agy", "--settings", "{oops"]), AgyQueued::Unknown);
        std::fs::write(home.join(AGY_SETTINGS), "{oops").unwrap();
        assert_eq!(q(&["agy"]), AgyQueued::Unknown);
    }

    #[test]
    fn dsh_tui_set_to_run_everything_is_not_started() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        let f = home.join(DSH_PATCH);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        let with = |text: &str| {
            std::fs::write(&f, text).unwrap();
            check(&argv(&["dsh-tui"]), &dir, &home)
        };
        // As `/permission danger-full-access` writes it.
        let written = "- id: permission\n  name: \"@deepseek-ai/dsh-permission-presets\"\n  config:\n    defaultPreset: danger-full-access\n";
        assert!(matches!(with(written), Check::AllowAll(_)));
        assert!(matches!(with("    approval: never\n"), Check::AllowAll(_)));
        assert_eq!(with("    defaultPreset: workspace-write\n    # defaultPreset: danger-full-access\n"), Check::Fine);
        assert_eq!(with("x: !!js |\n  require('fs')\n"), Check::Unknown("dsh-tui".into()));
        std::fs::remove_file(&f).unwrap();
        assert_eq!(check(&argv(&["dsh-tui"]), &dir, &home), Check::Fine);
        assert!(matches!(check(&argv(&["dsh-tui", "--preset", "danger-full-access"]), &dir, &home), Check::AllowAll(_)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn only_an_entry_that_covers_all_of_osascript_counts() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        let deny = |e: &str| {
            std::fs::write(dir.join(".claude/settings.json"), format!(r#"{{"permissions":{{"deny":["{e}"]}}}}"#)).unwrap();
            check(&argv(&["claude"]), &dir, &home)
        };
        for e in ["Bash(osascript *)", "Bash(osascript:*)", "Bash(osascript)"] {
            assert_eq!(deny(e), Check::Fine, "{e}");
        }
        for e in ["Bash(osascript -e foo)", "Bash(osascript x *)", "Bash(osascripts *)", "Read(osascript *)"] {
            assert!(matches!(deny(e), Check::Warn(_)), "{e}");
        }
    }

    /// The deny entry counts in the files Claude Code reads it from: the Host directory's two, and the user's
    /// `~/.claude/settings.json`. A `settings.local.json` in the user's `~/.claude` is none of them.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_osascript_entry_counts_in_the_settings_files_claude_reads() {
        for (f, at_home, counts) in [
            (".claude/settings.json", false, true),
            (".claude/settings.local.json", false, true),
            (".claude/settings.json", true, true),
            (".claude/settings.local.json", true, false),
        ] {
            let t = tempfile::tempdir().unwrap();
            let (home, dir) = (t.path().join("home"), t.path().join("host"));
            let file = if at_home { home.join(f) } else { dir.join(f) };
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
            let got = check(&argv(&["claude"]), &dir, &home);
            assert_eq!(got == Check::Fine, counts, "{}: {got:?}", file.display());
        }
    }

    #[test]
    fn the_table_row_by_row() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let c = |a: &[&str]| check(&argv(a), &dir, &home);
        if cfg!(target_os = "macos") {
            assert_eq!(c(&["claude"]), Check::Warn(osascript_warn()), "no deny list: a warning, not a stop");
        } else {
            assert_eq!(c(&["claude"]), Check::Fine, "osascript is a Mac's");
        }
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["claude"]), Check::Fine);
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["codex"]), Check::Fine, "other harnesses: no warning");
        assert_eq!(c(&["opencode"]), Check::Fine);
        assert!(matches!(c(&["claude", "--dangerously-skip-permissions"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("--dangerously-skip-permissions")));
        assert!(matches!(c(&["claude", "--permission-mode", "bypassPermissions"]), Check::AllowAll(_)));
        assert_eq!(c(&["claude", "--permission-mode", "plan"]), Check::Fine);
        assert!(matches!(c(&["codex", "--dangerously-bypass-approvals-and-sandbox"]), Check::AllowAll(_)));
        assert!(matches!(c(&["codex", "-s", "danger-full-access"]), Check::AllowAll(_)));
        assert_eq!(c(&["codex", "-s", "workspace-write"]), Check::Fine);
        assert!(matches!(c(&["opencode", "--auto"]), Check::AllowAll(_)));
        assert_eq!(c(&["opencode"]), Check::Fine);
        assert_eq!(c(&["aider"]), Check::Unknown("aider".into()));
        assert!(matches!(c(&["agy", "--dangerously-skip-permissions"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("--dangerously-skip-permissions")));
        assert!(matches!(c(&["agy", "--settings", r#"{"toolPermission":"always-proceed"}"#]), Check::AllowAll(_)));
        assert_eq!(c(&["agy", "--mode", "auto"]), Check::Fine, "auto mode still asks before leaving its sandbox");
        assert_eq!(c(&["agy"]), Check::Fine);
        assert_eq!(c(&["/usr/local/bin/claude"]), Check::Fine);
        // The files: the setting itself, or another one beside it.
        let local = dir.join(".claude/settings.local.json");
        std::fs::write(&local, r#"{"permissions":{"defaultMode":"acceptEdits"},"env":{"zqsecret":"1"}}"#).unwrap();
        assert_eq!(c(&["claude"]), Check::Fine);
        std::fs::write(&local, r#"{"permissions":{"defaultMode":"bypassPermissions"},"env":{"zqsecret":"1"}}"#).unwrap();
        let Check::AllowAll(why) = c(&["claude"]) else { panic!() };
        let why = why.fix.unwrap();
        assert!(why.contains("settings.local.json") && !why.contains("zqsecret"), "{why}");
        std::fs::write(&local, "{not json").unwrap();
        assert_eq!(c(&["claude"]), Check::Fine, "one that cannot be read does not stop it");
        std::fs::write(home.join(".claude/settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#).unwrap();
        assert!(matches!(c(&["claude"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("~/.claude/settings.json")));
        // With codes for the app's language (i18n spec §2.3): the file is what is filled in.
        let Check::AllowAll(why) = c(&["claude"]) else { panic!() };
        assert_eq!(crate::components::Coded::list(&why.say_codes), json!([{"code": "comp_allow_all", "args": {}}]));
        assert_eq!(crate::components::Coded::list(&why.fix_codes), json!([{"code": "comp_fix_claude_bypass", "args": {"file": "~/.claude/settings.json"}}]));
        let toml = home.join(".codex/config.toml");
        std::fs::write(&toml, "model = \"o3\"\nsandbox_mode = \"danger-full-access\" # yes\n").unwrap();
        assert!(matches!(c(&["codex"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("~/.codex/config.toml")));
        std::fs::write(&toml, "[profiles.x]\nsandbox_mode = \"danger-full-access\"\n").unwrap();
        assert_eq!(c(&["codex"]), Check::Fine, "only at its top");
        std::fs::write(&toml, "sandbox_mode = \"workspace-write\"\n").unwrap();
        assert_eq!(c(&["codex"]), Check::Fine);
    }

    /// codex that names no model is not started where this computer's codex cannot use the default (model tier spec §3).
    #[test]
    fn codex_that_cannot_use_its_default_is_not_started() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let c = |a: &[&str]| check(&argv(a), &dir, &home);
        assert_eq!(c(&["codex"]), Check::Fine, "no cache: tried");
        let cache = |ago: chrono::Duration, models: &str| {
            let at = (chrono::Utc::now() - ago).to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
            std::fs::write(home.join(".codex/models_cache.json"), format!(r#"{{"fetched_at":"{at}","models":{models}}}"#)).unwrap();
        };
        // The same rule as a terminal's: a list older than a week is not believed.
        cache(chrono::Duration::days(8), r#"[{"slug":"gpt-6-luna","visibility":"list"}]"#);
        assert_eq!(c(&["codex"]), Check::Fine, "an old cache: tried");
        cache(chrono::Duration::hours(1), r#"[{"slug":"gpt-6-luna","visibility":"list"}]"#);
        let Check::AllowAll(why) = c(&["codex"]) else { panic!("{:?}", c(&["codex"])) };
        assert_eq!(why.say, "Host 用的 codex 用不了默认模型 GPT-6.2 Sol");
        assert_eq!(why.fix.as_deref(), Some("到 Host 设置的启动命令里写明模型，比如：codex -m gpt-6-luna"));
        let codes = |c: &[crate::components::Coded]| crate::components::Coded::list(c);
        assert_eq!(codes(&why.say_codes), json!([{"code": "comp_codex_default", "args": {"model": "GPT-6.2 Sol"}}]));
        assert_eq!(codes(&why.fix_codes), json!([{"code": "comp_fix_codex_default", "args": {"example": "gpt-6-luna"}}]));
        assert!(matches!(c(&["/opt/bin/codex", "resume", "--last"]), Check::AllowAll(_)));
        assert_eq!(c(&["codex", "-m", "gpt-6-luna"]), Check::Fine);
        assert_eq!(c(&["codex", "-c", "model=gpt-6-luna"]), Check::Fine);
        assert_eq!(c(&["agy"]), Check::Fine, "only codex is known");
        // Another provider in codex's config: no default is added, so nothing to stop.
        std::fs::write(home.join(".codex/config.toml"), "model_provider = \"azure\"\n").unwrap();
        assert_eq!(c(&["codex"]), Check::Fine);
        std::fs::remove_file(home.join(".codex/config.toml")).unwrap();
        cache(chrono::Duration::hours(1), r#"[{"slug":"gpt-6.2-sol"}]"#);
        assert_eq!(c(&["codex"]), Check::Fine);
    }

    #[test]
    fn antigravity_settings() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        let user = home.join(".gemini/antigravity-cli/settings.json");
        std::fs::create_dir_all(user.parent().unwrap()).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let c = |a: &[&str]| check(&argv(a), &dir, &home);
        std::fs::write(&user, r#"{"toolPermission":"proceed-in-sandbox","model":"zqsecret"}"#).unwrap();
        assert_eq!(c(&["agy"]), Check::Fine);
        std::fs::write(&user, r#"{"toolPermission":"always-proceed","model":"zqsecret"}"#).unwrap();
        let Check::AllowAll(why) = c(&["agy"]) else { panic!() };
        let why = why.fix.unwrap();
        assert!(why.contains("~/.gemini/antigravity-cli/settings.json") && why.contains("always-proceed") && !why.contains("zqsecret"), "{why}");
        std::fs::write(&user, "{not json").unwrap();
        assert_eq!(c(&["agy"]), Check::Fine, "one that cannot be read does not stop it");
        // A settings file for the one session, by its path (from the Host directory) or inline.
        std::fs::write(dir.join("s.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert!(matches!(c(&["agy", "--settings", "s.json"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("s.json")));
        assert!(matches!(c(&["agy", &format!("--settings={}", dir.join("s.json").display())]), Check::AllowAll(_)));
        std::fs::write(dir.join("s.json"), r#"{"toolPermission":"strict"}"#).unwrap();
        assert_eq!(c(&["agy", "--settings", "s.json"]), Check::Fine);
        // The session's own setting goes before the user's.
        std::fs::write(&user, r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert_eq!(c(&["agy", "--settings", "s.json"]), Check::Fine);
        assert_eq!(c(&["agy", "--settings", r#"{"toolPermission":"strict"}"#]), Check::Fine);
        assert!(matches!(c(&["agy", "--settings", r#"{"model":"x"}"#]), Check::AllowAll(_)), "none named: the user's");
        assert_eq!(c(&["gemini", "--yolo"]), Check::Unknown("gemini".into()), "one the user named: not checked");
        // The path as agy gets it: each word of the start command is quoted, so no shell expands `~` or `$HOME`, and
        // agy 1.5.29 does not either (review R1): it is a file under the Host directory. One that cannot be read cannot
        // be told.
        std::fs::write(&user, r#"{"toolPermission":"strict"}"#).unwrap();
        std::fs::write(home.join("agy.json"), r#"{"toolPermission":"strict"}"#).unwrap();
        std::fs::create_dir_all(dir.join("~")).unwrap();
        std::fs::create_dir_all(dir.join("$HOME")).unwrap();
        std::fs::write(dir.join("~/agy.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        std::fs::write(dir.join("$HOME/agy.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        for p in ["~/agy.json", "$HOME/agy.json"] {
            assert!(matches!(c(&["agy", "--settings", p]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("agy.json")), "{p}");
        }
        std::fs::write(home.join("agy.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        std::fs::write(dir.join("~/agy.json"), r#"{"toolPermission":"strict"}"#).unwrap();
        assert_eq!(c(&["agy", "--settings", "~/agy.json"]), Check::Fine, "the home's is not the one agy reads");
        std::fs::write(dir.join("bom.json"), "\u{feff}{\"toolPermission\":\"strict\"}").unwrap();
        assert_eq!(c(&["agy", "--settings", "bom.json"]), Check::Fine, "agy reads one with a byte order mark");
        assert!(matches!(c(&["agy", "--settings", "${HOME}/agy.json"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("读不了")));
        assert!(matches!(c(&["agy", "--settings", "gone.json"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("读不了")));
        assert!(matches!(c(&["agy", "--settings", "$X/a.json"]), Check::AllowAll(_)));
        // Windows writes the program as it likes.
        assert!(matches!(c(&["Claude", "--dangerously-skip-permissions"]), Check::AllowAll(_)));
        std::fs::write(dir.join("~/agy.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert!(matches!(c(&["AGY", "--settings", "~/agy.json"]), Check::AllowAll(_)));
    }
}
