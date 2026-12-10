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
    let Some(prog) = start.first().map(|p| prog_name(p).to_string()) else { return Check::Fine };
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
        "opencode" => Check::Fine,
        _ => Check::Unknown(prog),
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
}
