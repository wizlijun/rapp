//! Linking a CLI's status bar to `rapp statusline` (AI usage spec §7.2, §7.4): the only way Claude Code and agy give
//! out their quota. `link` points the CLI's `statusLine` at the relay and keeps what was there: the original value
//! (where the relay finds it, to pass its input on) and the whole file as it was. `unlink` puts the file back byte for
//! byte when nothing else changed in it since, and otherwise only puts the old `statusLine` back.

use super::adapters::Provider;
use crate::host::settings::Said;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// The settings file whose `statusLine` is changed.
pub fn settings_path(p: Provider, home: &Path) -> Option<PathBuf> {
    match p {
        Provider::Claude => Some(home.join(".claude").join("settings.json")),
        Provider::Agy => Some(home.join(".gemini").join("antigravity-cli").join("settings.json")),
        Provider::Codex | Provider::Gemini => None,
    }
}

/// The relay's own directory under the user's home (`~/.config/rapp/statusline`), where it records what it is given
/// and finds the command it passes it on to. Not the component's directory: the relay runs as the user, and the
/// service may run as the system.
pub fn relay_dir(home: &Path) -> PathBuf {
    home.join(".config").join("rapp").join("statusline")
}

/// The file's bytes (None when there is none) and its object.
type Read = (Option<Vec<u8>>, Map<String, Value>);

/// 「这个 CLI 不用接入」.
fn nothing_to_link() -> Said {
    Said::coded("ai_no_link_needed", json!({}), "这个 CLI 不用接入")
}

/// 「写不了设置文件：…」.
fn unwritable(e: std::io::Error) -> Said {
    Said::coded("ai_settings_unwritable", json!({"error": e.to_string()}), format!("写不了设置文件：{e}"))
}

fn read_json(path: &Path) -> Result<Read, Said> {
    match std::fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(m)) => Ok((Some(bytes), m)),
            Ok(_) => Err(Said::coded("ai_settings_not_object", json!({}), "设置文件不是一个 JSON 对象")),
            Err(_) => Err(Said::coded("ai_settings_bad", json!({}), "设置文件里有注释或格式不对，不能自动接入")),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((None, Map::new())),
        Err(e) => Err(Said::coded("ai_settings_unreadable", json!({"error": e.to_string()}), format!("读不了设置文件：{e}"))),
    }
}

/// Whether `statusLine` points at the relay for `p` (`--agy` for agy, without `--agy` for Claude).
pub fn linked(p: Provider, home: &Path) -> bool {
    let Some(path) = settings_path(p, home) else { return false };
    let Ok((_, m)) = read_json(&path) else { return false };
    m.get("statusLine").and_then(|s| s["command"].as_str()).is_some_and(|c| is_relay_for(p, c))
}

fn is_any_relay(cmd: &str) -> bool {
    cmd.contains("rapp") && cmd.contains("statusline")
}

fn is_relay_for(p: Provider, cmd: &str) -> bool {
    let agy_flag = cmd.split_whitespace().any(|w| w == "--agy");
    is_any_relay(cmd) && ((p == Provider::Agy) == agy_flag)
}

/// Who owns the user's files, when the service is not that user (macOS system mode): new files are given to them.
pub type Owner = Option<(u32, u32)>;

fn write(path: &Path, bytes: &[u8], owner: Owner, mode: Option<u32>) -> Result<(), Said> {
    if let Some(dir) = path.parent() {
        let failed = |e: std::io::Error| Said::coded("ai_mkdir_failed", json!({"error": e.to_string()}), format!("建不了目录：{e}"));
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    // Written beside it and moved over it, so the CLI never reads half a file.
    let tmp = path.with_extension("rapp-tmp");
    std::fs::write(&tmp, bytes).map_err(unwritable)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let keep = std::fs::metadata(path).ok().map(|m| m.permissions().mode() & 0o777);
        if let Some(m) = mode.or(keep) {
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(m));
        }
        if let Some((uid, gid)) = owner {
            let _ = std::os::unix::fs::chown(&tmp, Some(uid), Some(gid));
        }
    }
    #[cfg(not(unix))]
    let _ = (owner, mode);
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        unwritable(e)
    })
}

fn check_writable(path: &Path) -> Result<(), Said> {
    match std::fs::metadata(path) {
        Ok(m) if m.permissions().readonly() => Err(Said::coded("ai_settings_read_only", json!({}), "设置文件是只读的")),
        _ => Ok(()),
    }
}

/// Points `p`'s status bar at `relay` (the command line of `rapp statusline`). `keep`: the component's directory,
/// where the file as it was and the file as written are kept for `unlink`.
pub fn link(p: Provider, home: &Path, keep: &Path, relay: &str, owner: Owner) -> Result<(), Said> {
    let path = settings_path(p, home).ok_or_else(nothing_to_link)?;
    let (before, mut m) = read_json(&path)?;
    check_writable(&path)?;
    let old = m.get("statusLine").cloned();
    if old.as_ref().and_then(|s| s["command"].as_str()).is_some_and(|c| is_relay_for(p, c)) {
        return Ok(());
    }
    let mut line = json!({"type": "command", "command": relay});
    if p == Provider::Agy {
        // agy can show its own status line and ours stacked.
        line["stack_with_default"] = json!(true);
    }
    m.insert("statusLine".into(), line);
    let mut after = serde_json::to_vec_pretty(&Value::Object(m)).map_err(|e| Said::from(e.to_string()))?;
    after.push(b'\n');
    // What the relay passes its input on to: the user's own status-bar command, if there was one (never our own relay).
    let orig_cmd = old.as_ref().and_then(|s| s["command"].as_str()).filter(|c| !is_any_relay(c)).map(String::from);
    let relay_keep = relay_dir(home).join(format!("{}.orig.json", p.id()));
    write(&relay_keep, json!({"command": orig_cmd}).to_string().as_bytes(), owner, Some(0o600))?;
    let saved = json!({"existed": before.is_some(), "before": before.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()), "after": String::from_utf8_lossy(&after), "old": old});
    rapp_net::config::write_private(&keep.join(format!("{}-statusline.json", p.id())), saved.to_string().as_bytes()).map_err(|e| Said::from(format!("{e:#}")))?;
    write(&path, &after, owner, None)
}

/// Puts `p`'s status bar back as it was before `link`.
pub fn unlink(p: Provider, home: &Path, keep: &Path, owner: Owner) -> Result<(), Said> {
    let path = settings_path(p, home).ok_or_else(nothing_to_link)?;
    let kept_path = keep.join(format!("{}-statusline.json", p.id()));
    let kept: Value = std::fs::read(&kept_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let now = std::fs::read(&path).ok();
    check_writable(&path)?;
    if now.as_deref().map(String::from_utf8_lossy).as_deref() == kept["after"].as_str() {
        // Nothing else changed since: the file goes back exactly as it was.
        match (kept["existed"].as_bool(), kept["before"].as_str()) {
            (Some(true), Some(b)) => write(&path, b.as_bytes(), owner, None)?,
            _ => std::fs::remove_file(&path)
                .map_err(|e| Said::coded("ai_settings_undeletable", json!({"error": e.to_string()}), format!("删不了设置文件：{e}")))?,
        }
    } else {
        let (_, mut m) = read_json(&path)?;
        let ours = m.get("statusLine").and_then(|s| s["command"].as_str()).is_some_and(is_any_relay);
        if ours {
            match kept.get("old").filter(|o| !o.is_null()) {
                Some(old) => m.insert("statusLine".into(), old.clone()),
                None => m.remove("statusLine"),
            };
            let mut bytes = serde_json::to_vec_pretty(&Value::Object(m)).map_err(|e| Said::from(e.to_string()))?;
            bytes.push(b'\n');
            write(&path, &bytes, owner, None)?;
        }
    }
    let _ = std::fs::remove_file(&kept_path);
    let _ = std::fs::remove_file(relay_dir(home).join(format!("{}.orig.json", p.id())));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(text: Option<&str>) -> (tempfile::TempDir, tempfile::TempDir) {
        let (home, keep) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        if let Some(t) = text {
            std::fs::create_dir_all(home.path().join(".claude")).unwrap();
            std::fs::write(home.path().join(".claude/settings.json"), t).unwrap();
        }
        (home, keep)
    }

    fn settings(home: &Path) -> Option<String> {
        std::fs::read_to_string(home.join(".claude/settings.json")).ok()
    }

    #[test]
    fn link_and_unlink_put_the_file_back_byte_for_byte() {
        let text = "{\n  \"model\": \"opus\",\n    \"statusLine\": {\"type\":\"command\",\"command\":\"~/bin/mine\"}\n}";
        let (home, keep) = setup(Some(text));
        link(Provider::Claude, home.path(), keep.path(), "/opt/rapp statusline", None).unwrap();
        assert!(linked(Provider::Claude, home.path()));
        let now: Value = serde_json::from_str(&settings(home.path()).unwrap()).unwrap();
        assert_eq!(now["model"], "opus");
        let orig: Value = serde_json::from_slice(&std::fs::read(relay_dir(home.path()).join("claude.orig.json")).unwrap()).unwrap();
        assert_eq!(orig["command"], "~/bin/mine");
        // Linking twice changes nothing.
        link(Provider::Claude, home.path(), keep.path(), "/opt/rapp statusline", None).unwrap();
        unlink(Provider::Claude, home.path(), keep.path(), None).unwrap();
        assert_eq!(settings(home.path()).as_deref(), Some(text));
        assert!(!linked(Provider::Claude, home.path()));
    }

    #[test]
    fn no_settings_file_is_removed_again() {
        let (home, keep) = setup(None);
        link(Provider::Claude, home.path(), keep.path(), "rapp statusline", None).unwrap();
        assert!(settings(home.path()).is_some());
        unlink(Provider::Claude, home.path(), keep.path(), None).unwrap();
        assert!(settings(home.path()).is_none());
    }

    #[test]
    fn other_changes_since_are_kept() {
        let (home, keep) = setup(Some(r#"{"a":1}"#));
        link(Provider::Claude, home.path(), keep.path(), "rapp statusline", None).unwrap();
        let mut v: Value = serde_json::from_str(&settings(home.path()).unwrap()).unwrap();
        v["b"] = json!(2);
        std::fs::write(home.path().join(".claude/settings.json"), v.to_string()).unwrap();
        unlink(Provider::Claude, home.path(), keep.path(), None).unwrap();
        let after: Value = serde_json::from_str(&settings(home.path()).unwrap()).unwrap();
        assert_eq!(after, json!({"a":1,"b":2}));
    }

    #[test]
    fn the_user_unlinked_by_hand_is_not_linked() {
        let (home, keep) = setup(Some("{}"));
        link(Provider::Claude, home.path(), keep.path(), "rapp statusline", None).unwrap();
        std::fs::write(home.path().join(".claude/settings.json"), "{}").unwrap();
        assert!(!linked(Provider::Claude, home.path()));
    }

    #[test]
    fn agy_link_requires_agy_flag_and_stacks_with_default() {
        let (home, keep) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let path = settings_path(Provider::Agy, home.path()).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // A statusLine copied from Claude without `--agy` is NOT linked for agy (it would write claude.json), and
        // linking repairs it without chaining into `rapp statusline`.
        std::fs::write(&path, r#"{"model":"Gemini 4 Neon (High)","statusLine":{"type":"command","command":"rapp statusline"}}"#).unwrap();
        assert!(!linked(Provider::Agy, home.path()));
        link(Provider::Agy, home.path(), keep.path(), "'/opt/rapp-cli' statusline --agy", None).unwrap();
        assert!(linked(Provider::Agy, home.path()));
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(now["statusLine"]["command"], "'/opt/rapp-cli' statusline --agy");
        assert_eq!(now["statusLine"]["stack_with_default"], true);
        let orig: Value = serde_json::from_slice(&std::fs::read(relay_dir(home.path()).join("agy.orig.json")).unwrap()).unwrap();
        assert!(orig["command"].is_null(), "misconfigured relay must not be chained as user orig command");
    }

    #[test]
    fn comments_and_read_only_files_are_refused() {
        let (home, keep) = setup(Some("// mine\n{}"));
        let bad = link(Provider::Claude, home.path(), keep.path(), "rapp statusline", None).unwrap_err();
        assert!(bad.contains("注释"));
        assert_eq!(bad.err(), json!({"ok": false, "error": "设置文件里有注释或格式不对，不能自动接入", "code": "ai_settings_bad", "args": {}}));
        let (home, keep) = setup(Some("{}"));
        let p = home.path().join(".claude/settings.json");
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&p, perm).unwrap();
        assert!(link(Provider::Claude, home.path(), keep.path(), "rapp statusline", None).unwrap_err().contains("只读"));
    }
}
