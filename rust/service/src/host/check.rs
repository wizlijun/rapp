//! Before the Host Agent terminal is opened or its program started (exec-permission spec §4.10): is its harness set to
//! do everything without asking? Then it is not started. What is read of a harness's own files is only the one setting
//! the table names; nothing else of them goes anywhere.

use rapp_term::gate::split::prog_name;
use std::path::Path;

/// What the start command and the files say.
#[derive(Debug, PartialEq)]
pub enum Check {
    Fine,
    /// Every check off: why, for the user, in words that name the place and not what else is there.
    AllowAll(String),
    /// Started, but one thing is worth saying (Claude Code without `Bash(osascript *)` in its deny list).
    Warn(String),
    /// A program not in the table: started, but nothing was checked.
    Unknown(String),
}

/// `start`: the Host's command; `dir`: its directory; `home`: the user's.
pub fn check(start: &[String], dir: &Path, home: &Path) -> Check {
    // In any case: Windows takes `Claude.exe` for `claude`.
    let Some(prog) = start.first().map(|p| prog_name(p).to_ascii_lowercase()) else { return Check::Fine };
    if rapp_term::gate::allow_all(start) {
        let flag = start[1..].iter().find(|a| a.starts_with('-')).cloned().unwrap_or_default();
        return Check::AllowAll(format!("启动命令里有让 {prog} 不再请示的选项（{flag}），去掉后再开"));
    }
    match prog.as_str() {
        "claude" => {
            for f in [dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json"), home.join(".claude/settings.json")] {
                if claude_bypass(&f) {
                    return Check::AllowAll(format!("{} 里 permissions.defaultMode 是 bypassPermissions，改掉后再开", shown(&f, home)));
                }
            }
            // osascript is a Mac's: nothing to say elsewhere.
            if !cfg!(target_os = "macos") || claude_denies_osascript(dir, home) {
                Check::Fine
            } else {
                Check::Warn(OSASCRIPT_WARN.into())
            }
        }
        "codex" => {
            let f = home.join(".codex/config.toml");
            match codex_full_access(&f) {
                true => Check::AllowAll(format!("{} 里 sandbox_mode 是 danger-full-access，改掉后再开", shown(&f, home))),
                false => Check::Fine,
            }
        }
        // OpenCode's own rules are an ordered list over several files where the last match wins: only its option is
        // checked (spec §4.10).
        "opencode" => Check::Fine,
        "agy" => agy(start, dir, home),
        _ => Check::Unknown(prog),
    }
}

/// Antigravity's settings of the user.
const AGY_SETTINGS: &str = ".gemini/antigravity-cli/settings.json";

/// Antigravity: the settings for the session (`--settings`, inline or a file as the shell finds it from the Host
/// directory) when they name a `toolPermission`, else the user's. `always-proceed` approves every tool without asking.
/// A session file that cannot be read cannot be told: not started, as the command gate asks.
fn agy(start: &[String], dir: &Path, home: &Path) -> Check {
    let read = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let at = rapp_term::gate::Where { cwd: dir, home, data_root: dir };
    let session = match rapp_term::gate::agy_settings_arg(start) {
        None => None,
        Some(v) if v.trim_start().starts_with('{') => Some((None, serde_json::from_str::<serde_json::Value>(v).ok())),
        Some(v) => match rapp_term::gate::agy_settings_path(v, &at) {
            Some(f) if read(&f).is_some() => Some((Some(f.clone()), read(&f))),
            _ => return Check::AllowAll(format!("读不了启动命令里 --settings 指的文件（{v}），看不出它放不放行，改好后再开")),
        },
    };
    let user = home.join(AGY_SETTINGS);
    let (file, mode) = match session {
        Some((f, Some(v))) if v["toolPermission"].is_string() => (f, v["toolPermission"].clone()),
        _ => (Some(user.clone()), read(&user).map_or(serde_json::Value::Null, |v| v["toolPermission"].clone())),
    };
    match (mode == "always-proceed", file) {
        (true, Some(f)) => Check::AllowAll(format!("{} 里 toolPermission 是 always-proceed，改掉后再开", shown(&f, home))),
        (true, None) => Check::AllowAll("启动命令的 --settings 里 toolPermission 是 always-proceed，去掉后再开".into()),
        _ => Check::Fine,
    }
}

pub const OSASCRIPT_WARN: &str = "建议在 Host 的拒绝名单里加 Bash(osascript *)：它能用 osascript 往终端里模拟按键，冒充你按允许";

/// Whether one of Claude Code's settings files denies all of `osascript` in `permissions.deny`: the Host directory's two,
/// or the user's `~/.claude/settings.json` (the only file of the user's scope).
fn claude_denies_osascript(dir: &Path, home: &Path) -> bool {
    let files = [dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json"), home.join(".claude/settings.json")];
    files.iter().any(|f| {
        let Ok(text) = std::fs::read_to_string(f) else { return false };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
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
            assert_eq!(c(&["claude"]), Check::Warn(OSASCRIPT_WARN.into()), "no deny list: a warning, not a stop");
        } else {
            assert_eq!(c(&["claude"]), Check::Fine, "osascript is a Mac's");
        }
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["claude"]), Check::Fine);
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["codex"]), Check::Fine, "other harnesses: no warning");
        assert_eq!(c(&["opencode"]), Check::Fine);
        assert!(matches!(c(&["claude", "--dangerously-skip-permissions"]), Check::AllowAll(w) if w.contains("--dangerously-skip-permissions")));
        assert!(matches!(c(&["claude", "--permission-mode", "bypassPermissions"]), Check::AllowAll(_)));
        assert_eq!(c(&["claude", "--permission-mode", "plan"]), Check::Fine);
        assert!(matches!(c(&["codex", "--dangerously-bypass-approvals-and-sandbox"]), Check::AllowAll(_)));
        assert!(matches!(c(&["codex", "-s", "danger-full-access"]), Check::AllowAll(_)));
        assert_eq!(c(&["codex", "-s", "workspace-write"]), Check::Fine);
        assert!(matches!(c(&["opencode", "--auto"]), Check::AllowAll(_)));
        assert_eq!(c(&["opencode"]), Check::Fine);
        assert_eq!(c(&["aider"]), Check::Unknown("aider".into()));
        assert!(matches!(c(&["agy", "--dangerously-skip-permissions"]), Check::AllowAll(w) if w.contains("--dangerously-skip-permissions")));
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
        assert!(why.contains("settings.local.json") && !why.contains("zqsecret"), "{why}");
        std::fs::write(&local, "{not json").unwrap();
        assert_eq!(c(&["claude"]), Check::Fine, "one that cannot be read does not stop it");
        std::fs::write(home.join(".claude/settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#).unwrap();
        assert!(matches!(c(&["claude"]), Check::AllowAll(w) if w.contains("~/.claude/settings.json")));
        let toml = home.join(".codex/config.toml");
        std::fs::write(&toml, "model = \"o3\"\nsandbox_mode = \"danger-full-access\" # yes\n").unwrap();
        assert!(matches!(c(&["codex"]), Check::AllowAll(w) if w.contains("~/.codex/config.toml")));
        std::fs::write(&toml, "[profiles.x]\nsandbox_mode = \"danger-full-access\"\n").unwrap();
        assert_eq!(c(&["codex"]), Check::Fine, "only at its top");
        std::fs::write(&toml, "sandbox_mode = \"workspace-write\"\n").unwrap();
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
        assert!(why.contains("~/.gemini/antigravity-cli/settings.json") && why.contains("always-proceed") && !why.contains("zqsecret"), "{why}");
        std::fs::write(&user, "{not json").unwrap();
        assert_eq!(c(&["agy"]), Check::Fine, "one that cannot be read does not stop it");
        // A settings file for the one session, by its path (from the Host directory) or inline.
        std::fs::write(dir.join("s.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert!(matches!(c(&["agy", "--settings", "s.json"]), Check::AllowAll(w) if w.contains("s.json")));
        assert!(matches!(c(&["agy", &format!("--settings={}", dir.join("s.json").display())]), Check::AllowAll(_)));
        std::fs::write(dir.join("s.json"), r#"{"toolPermission":"strict"}"#).unwrap();
        assert_eq!(c(&["agy", "--settings", "s.json"]), Check::Fine);
        // The session's own setting goes before the user's.
        std::fs::write(&user, r#"{"toolPermission":"always-proceed"}"#).unwrap();
        assert_eq!(c(&["agy", "--settings", "s.json"]), Check::Fine);
        assert_eq!(c(&["agy", "--settings", r#"{"toolPermission":"strict"}"#]), Check::Fine);
        assert!(matches!(c(&["agy", "--settings", r#"{"model":"x"}"#]), Check::AllowAll(_)), "none named: the user's");
        assert_eq!(c(&["gemini", "--yolo"]), Check::Unknown("gemini".into()), "one the user named: not checked");
        // The path as the shell has it; one that cannot be read cannot be told.
        std::fs::write(&user, r#"{"toolPermission":"strict"}"#).unwrap();
        std::fs::write(home.join("agy.json"), r#"{"toolPermission":"always-proceed"}"#).unwrap();
        for p in ["~/agy.json", "$HOME/agy.json", "${HOME}/agy.json"] {
            assert!(matches!(c(&["agy", "--settings", p]), Check::AllowAll(w) if w.contains("agy.json")), "{p}");
        }
        assert!(matches!(c(&["agy", "--settings", "gone.json"]), Check::AllowAll(w) if w.contains("读不了")));
        assert!(matches!(c(&["agy", "--settings", "$X/a.json"]), Check::AllowAll(_)));
        // Windows writes the program as it likes.
        assert!(matches!(c(&["Claude", "--dangerously-skip-permissions"]), Check::AllowAll(_)));
        assert!(matches!(c(&["AGY", "--settings", "~/agy.json"]), Check::AllowAll(_)));
    }
}
