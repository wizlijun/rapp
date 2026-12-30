//! Before the Host Agent terminal is opened or its program started (exec-permission spec §4.10): is its harness set to
//! do everything without asking? Then it is not started. What is read of a harness's own files is only the one setting
//! the table names; nothing else of them goes anywhere.

use crate::components::Why;
use rapp_term::gate::split::prog_name;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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
            if let Some(stop) = claude_sandbox(start, dir, home) {
                return stop;
            }
            // On Linux the sandbox the settings turn on needs two programs: without them Claude Code starts with none.
            if cfg!(target_os = "linux") {
                if let Some(stop) = linux_sandbox_tools(installed, &std::fs::read_to_string("/etc/os-release").unwrap_or_default()) {
                    return stop;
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

/// None when Claude Code runs the Host in its sandbox, else why it is not started (SF-261213-31 ②). What counts is the
/// first that says `sandbox.enabled`, as Claude Code takes them: the system's managed settings, the start command's
/// `--settings` (inline, or a file from the Host directory), the Host directory's `settings.local.json`, its
/// `settings.json`, the user's `~/.claude/settings.json`. One that cannot be read says nothing. Nothing else of them is
/// read.
fn claude_sandbox(start: &[String], dir: &Path, home: &Path) -> Option<Check> {
    let read = |f: &Path| std::fs::read_to_string(f).ok().and_then(|t| parse_jsonc(&t));
    let says = |v: &Value| v["sandbox"]["enabled"].as_bool();
    let mut places: Vec<(Option<PathBuf>, Option<Value>)> = MANAGED.iter().map(|f| (Some(PathBuf::from(f)), read(Path::new(f)))).collect();
    if let Some(arg) = settings_arg(start) {
        places.push(match arg.trim_start().starts_with('{') {
            true => (None, parse_jsonc(&arg)),
            false => (Some(dir.join(&arg)), read(&dir.join(&arg))),
        });
    }
    for f in [dir.join(".claude/settings.local.json"), dir.join(".claude/settings.json"), home.join(".claude/settings.json")] {
        let v = read(&f);
        places.push((Some(f), v));
    }
    let decided = places.iter().find_map(|(f, v)| v.as_ref().and_then(says).map(|on| (on, f.clone())));
    let (fix_code, args, fix) = match decided {
        Some((true, _)) => return None,
        Some((false, Some(f))) => {
            let file = shown(&f, home);
            ("comp_fix_claude_sandbox_off", json!({"file": file}), format!("{file} 里的 sandbox.enabled 改成 true"))
        }
        Some((false, None)) => ("comp_fix_claude_sandbox_inline", json!({}), "启动命令的 --settings 里的 sandbox.enabled 改成 true".into()),
        None => {
            let file = shown(&dir.join(".claude/settings.json"), home);
            ("comp_fix_claude_sandbox", json!({"file": file}), format!("在 {file} 里把 sandbox.enabled 设成 true（没有就加上）"))
        }
    };
    Some(Check::AllowAll(Why::coded(NO_SANDBOX_CODE, json!({}), NO_SANDBOX_SAY).fixed(fix_code, args, fix)))
}

/// The system's settings for Claude Code, above all others; none in tests.
#[cfg(all(target_os = "macos", not(test)))]
const MANAGED: &[&str] = &["/Library/Application Support/ClaudeCode/managed-settings.json"];
#[cfg(all(target_os = "linux", not(test)))]
const MANAGED: &[&str] = &["/etc/claude-code/managed-settings.json"];
#[cfg(all(windows, not(test)))]
const MANAGED: &[&str] = &["C:\\Program Files\\ClaudeCode\\managed-settings.json"];
#[cfg(any(test, not(any(target_os = "macos", target_os = "linux", windows))))]
const MANAGED: &[&str] = &[];

/// Claude Code's `--settings` in the start command: its value.
fn settings_arg(start: &[String]) -> Option<String> {
    let mut it = start.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "--settings" {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix("--settings=") {
            return Some(v.to_string());
        }
    }
    None
}

/// Settings as Claude Code reads them: comments taken, a byte order mark too.
fn parse_jsonc(text: &str) -> Option<Value> {
    rapp_patrol::jsonc::parse(text.trim_start_matches('\u{feff}')).ok().map(|n| rapp_patrol::jsonc::value(&n))
}

/// What Claude Code's sandbox runs on Linux, and the package each comes in (the same name on Debian, Ubuntu,
/// Raspberry Pi OS, Arch and Omarchy, Fedora).
const LINUX_SANDBOX_TOOLS: [(&str, &str); 2] = [("bwrap", "bubblewrap"), ("socat", "socat")];

/// Linux: None when both programs of [`LINUX_SANDBOX_TOOLS`] are here (`has` says whether one is installed), else why the
/// Host is not started: Claude Code starts without the sandbox it was set to use, and does not say so.
/// `os_release` is /etc/os-release, for the command that installs them.
fn linux_sandbox_tools(has: impl Fn(&str) -> bool, os_release: &str) -> Option<Check> {
    let missing: Vec<&str> = LINUX_SANDBOX_TOOLS.iter().filter(|(prog, _)| !has(prog)).map(|(_, pkg)| *pkg).collect();
    if missing.is_empty() {
        return None;
    }
    let tools = missing.join(" ");
    let cmd = install_command(os_release, &tools);
    let say = format!("这台 Linux 没装 {tools}，Host 用的 Claude Code 进不了沙箱，它能自己批准自己的任务。装上再上岗");
    let fix = format!("在这台上运行 {cmd}");
    let why = Why::coded(NO_SANDBOX_TOOLS_CODE, json!({"tools": tools}), say).fixed("comp_fix_install_sandbox_tools", json!({"cmd": cmd}), fix);
    Some(Check::AllowAll(why))
}

/// The command that installs `packages` on the system /etc/os-release (`os_release`) describes: pacman on Arch and the
/// systems built on it (Omarchy, EndeavourOS, Manjaro), dnf on Fedora, apt-get elsewhere (Debian and the rest, as before).
fn install_command(os_release: &str, packages: &str) -> String {
    let words: Vec<String> = os_release
        .lines()
        .filter_map(|l| l.strip_prefix("ID=").or_else(|| l.strip_prefix("ID_LIKE=")))
        .flat_map(|v| v.trim().trim_matches(['"', '\'']).split_whitespace().map(str::to_ascii_lowercase).collect::<Vec<_>>())
        .collect();
    let is = |id: &str| words.iter().any(|w| w == id);
    if is("arch") || is("omarchy") {
        format!("sudo pacman -S --needed {packages}")
    } else if is("fedora") {
        format!("sudo dnf install -y {packages}")
    } else {
        format!("sudo apt-get install -y {packages}")
    }
}

/// [`linux_sandbox_tools`]'s code.
pub const NO_SANDBOX_TOOLS_CODE: &str = "comp_claude_no_sandbox_tools";

/// Whether `prog` is installed: on the service's `PATH` (short under systemd) or in the system's own places.
#[cfg(not(test))]
fn installed(prog: &str) -> bool {
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    path.into_iter().chain(["/usr/bin", "/bin", "/usr/local/bin", "/usr/sbin", "/sbin"].map(PathBuf::from)).any(|d| d.join(prog).is_file())
}

/// In tests both are there: what is tested is [`linux_sandbox_tools`], not this machine.
#[cfg(test)]
fn installed(_: &str) -> bool {
    true
}

/// Claude Code without its sandbox (SF-261213-31 ②): its Bash reaches `local/`, so the Host could approve its own jobs.
pub const NO_SANDBOX_SAY: &str = "Host 用的 Claude Code 没开沙箱，它能自己批准自己的任务。开了沙箱再上岗";
/// [`NO_SANDBOX_SAY`]'s code.
pub const NO_SANDBOX_CODE: &str = "comp_claude_no_sandbox";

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

    /// Claude Code's sandbox on, for the checks after it (SF-261213-31 ②).
    const ON: &str = r#"{"sandbox":{"enabled":true}}"#;

    /// Linux (Linux alignment check #1): Claude Code's sandbox needs bubblewrap's `bwrap` and `socat` there, and without
    /// them it starts with no sandbox at all. Then the Host is not started, and the fix says what to install.
    #[test]
    fn linux_without_bwrap_or_socat_is_not_started() {
        assert_eq!(linux_sandbox_tools(|_| true, DEBIAN), None);
        let Some(Check::AllowAll(why)) = linux_sandbox_tools(|p| p == "socat", DEBIAN) else { panic!() };
        assert_eq!(why.say_codes[0].code, NO_SANDBOX_TOOLS_CODE);
        assert!(why.say.contains("bubblewrap") && !why.say.contains("socat"), "{why:?}");
        assert_eq!(why.fix.as_deref(), Some("在这台上运行 sudo apt-get install -y bubblewrap"));
        assert_eq!(crate::components::Coded::list(&why.fix_codes)[0]["code"], "comp_fix_install_sandbox_tools");
        let Some(Check::AllowAll(why)) = linux_sandbox_tools(|_| false, DEBIAN) else { panic!() };
        assert_eq!(crate::components::Coded::list(&why.say_codes)[0]["args"], json!({"tools": "bubblewrap socat"}));
        assert_eq!(crate::components::Coded::list(&why.fix_codes)[0]["args"], json!({"cmd": "sudo apt-get install -y bubblewrap socat"}));
    }

    const DEBIAN: &str = "PRETTY_NAME=\"Debian GNU/Linux 12 (bookworm)\"\nID=debian\n";

    /// Omarchy is Arch: the fix there says pacman, not apt-get (linux-parity #2). Arch-likes and Fedora too; a system
    /// that says nothing gets apt-get, as before.
    #[test]
    fn the_fix_uses_the_systems_own_package_manager() {
        let fix = |os: &str| match linux_sandbox_tools(|_| false, os) {
            Some(Check::AllowAll(why)) => crate::components::Coded::list(&why.fix_codes)[0]["args"]["cmd"].as_str().unwrap().to_string(),
            other => panic!("{other:?}"),
        };
        assert_eq!(fix("NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n"), "sudo pacman -S --needed bubblewrap socat");
        assert_eq!(fix("NAME=\"EndeavourOS\"\nID=\"endeavouros\"\nID_LIKE=\"arch\"\n"), "sudo pacman -S --needed bubblewrap socat");
        assert_eq!(fix("ID=fedora\nVERSION_ID=41\n"), "sudo dnf install -y bubblewrap socat");
        assert_eq!(fix("ID=raspbian\nID_LIKE=debian\n"), "sudo apt-get install -y bubblewrap socat");
        assert_eq!(fix(""), "sudo apt-get install -y bubblewrap socat");
    }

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
            check(&argv(&["claude", "--settings", ON]), &dir, &home)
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
            let got = check(&argv(&["claude", "--settings", ON]), &dir, &home);
            assert_eq!(got == Check::Fine, counts, "{}: {got:?}", file.display());
        }
    }

    /// SF-261213-31 ②: without its sandbox, Claude Code's Bash reads and writes `local/` (only the Read and Edit tools are
    /// kept out): the Host could write its own approval. Not started then. The setting that counts is the one Claude Code
    /// takes: the start command's `--settings`, then the Host directory's `settings.local.json`, its `settings.json`, the
    /// user's.
    #[test]
    fn claude_without_its_sandbox_is_not_started() {
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        let deny = r#""permissions":{"deny":["Bash(osascript *)"]}"#;
        let put = |f: &Path, sandbox: Option<bool>| {
            let s = sandbox.map_or(String::new(), |on| format!(r#","sandbox":{{"enabled":{on}}}"#));
            std::fs::write(f, format!("{{{deny}{s}}}")).unwrap();
        };
        let (project, local, user) = (dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json"), home.join(".claude/settings.json"));
        let c = |a: &[&str]| check(&argv(a), &dir, &home);
        let stopped = |got: Check| match got {
            Check::AllowAll(w) => w.say_codes.first().map(|c| c.code.clone()) == Some(NO_SANDBOX_CODE.into()),
            _ => false,
        };
        // No file says: not started, and the fix says where to turn it on.
        put(&project, None);
        let Check::AllowAll(why) = c(&["claude"]) else { panic!("{:?}", c(&["claude"])) };
        assert_eq!(why.say, NO_SANDBOX_SAY);
        assert!(why.fix.as_deref().unwrap_or("").contains(".claude/settings.json"), "{why:?}");
        assert_eq!(crate::components::Coded::list(&why.fix_codes)[0]["code"], "comp_fix_claude_sandbox");
        // On in any of them, and none above it says off.
        put(&project, Some(true));
        assert_eq!(c(&["claude"]), Check::Fine);
        put(&project, None);
        put(&user, Some(true));
        assert_eq!(c(&["claude"]), Check::Fine, "the user's");
        put(&local, Some(true));
        assert_eq!(c(&["claude"]), Check::Fine);
        // Off above wins.
        put(&project, Some(false));
        assert_eq!(c(&["claude"]), Check::Fine, "settings.local.json is above settings.json");
        put(&local, Some(false));
        put(&project, Some(true));
        let got = c(&["claude"]);
        assert!(stopped(c(&["claude"])), "{got:?}");
        let Check::AllowAll(why) = got else { panic!() };
        assert!(why.fix.as_deref().unwrap_or("").contains("settings.local.json"), "{why:?}");
        std::fs::remove_file(&local).unwrap();
        // The start command's own settings, inline or a file from the Host directory, above all of them.
        assert!(stopped(c(&["claude", "--settings", r#"{"sandbox":{"enabled":false}}"#])));
        std::fs::write(dir.join("s.json"), r#"{"sandbox":{"enabled":false}}"#).unwrap();
        assert!(stopped(c(&["claude", "--settings", "s.json"])));
        assert!(stopped(c(&["claude", "--settings=s.json"])));
        assert_eq!(c(&["claude", "--settings", r#"{"model":"x"}"#]), Check::Fine, "one that says nothing of it");
        // A file that cannot be read says nothing; a comment does not keep it from being read.
        std::fs::write(&project, "{not json").unwrap();
        put(&user, None);
        assert!(stopped(c(&["claude"])));
        std::fs::write(&project, format!("// mine\n{{{deny},\"sandbox\":{{\"enabled\":true}}}}")).unwrap();
        assert_eq!(c(&["claude"]), Check::Fine);
        // Other harnesses have no such switch here (the settings page says what they cannot keep out).
        assert_eq!(c(&["opencode"]), Check::Fine);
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
            assert_eq!(c(&["claude", "--settings", ON]), Check::Warn(osascript_warn()), "no deny list: a warning, not a stop");
        } else {
            assert_eq!(c(&["claude", "--settings", ON]), Check::Fine, "osascript is a Mac's");
        }
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["claude", "--settings", ON]), Check::Fine);
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"deny":["Bash(osascript *)"]}}"#).unwrap();
        assert_eq!(c(&["codex"]), Check::Fine, "other harnesses: no warning");
        assert_eq!(c(&["opencode"]), Check::Fine);
        assert!(matches!(c(&["claude", "--dangerously-skip-permissions"]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("--dangerously-skip-permissions")));
        assert!(matches!(c(&["claude", "--permission-mode", "bypassPermissions"]), Check::AllowAll(_)));
        assert_eq!(c(&["claude", "--permission-mode", "plan", "--settings", ON]), Check::Fine);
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
        assert_eq!(c(&["/usr/local/bin/claude", "--settings", ON]), Check::Fine);
        // The files: the setting itself, or another one beside it.
        let local = dir.join(".claude/settings.local.json");
        std::fs::write(&local, r#"{"permissions":{"defaultMode":"acceptEdits"},"env":{"zqsecret":"1"}}"#).unwrap();
        assert_eq!(c(&["claude", "--settings", ON]), Check::Fine);
        std::fs::write(&local, r#"{"permissions":{"defaultMode":"bypassPermissions"},"env":{"zqsecret":"1"}}"#).unwrap();
        let Check::AllowAll(why) = c(&["claude", "--settings", ON]) else { panic!() };
        let why = why.fix.unwrap();
        assert!(why.contains("settings.local.json") && !why.contains("zqsecret"), "{why}");
        std::fs::write(&local, "{not json").unwrap();
        assert_eq!(c(&["claude", "--settings", ON]), Check::Fine, "one that cannot be read does not stop it");
        std::fs::write(home.join(".claude/settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#).unwrap();
        assert!(matches!(c(&["claude", "--settings", ON]), Check::AllowAll(w) if w.fix.as_deref().unwrap_or("").contains("~/.claude/settings.json")));
        // With codes for the app's language (i18n spec §2.3): the file is what is filled in.
        let Check::AllowAll(why) = c(&["claude", "--settings", ON]) else { panic!() };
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
