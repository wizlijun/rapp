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

/// The command of `p`'s `statusLine`.
fn command(p: Provider, home: &Path) -> Option<String> {
    let (_, m) = read_json(&settings_path(p, home)?).ok()?;
    m.get("statusLine").and_then(|s| s["command"].as_str()).map(String::from)
}

/// Whether `statusLine` points at the relay for `p` (`--agy` for agy, without `--agy` for Claude), and its program is
/// there.
pub fn linked(p: Provider, home: &Path) -> bool {
    command(p, home).is_some_and(|c| is_relay_for(p, &c) && !program_gone(&c))
}

/// Whether `statusLine` points at the relay for `p` by a program that is not there any more: an update took that
/// version away (Linux alignment check #2; Windows, WinMan 01-02). It is to be linked again.
pub fn gone(p: Provider, home: &Path) -> bool {
    command(p, home).is_some_and(|c| is_relay_for(p, &c) && program_gone(&c))
}

/// Whether `cmd` starts with a program of one version of rApp by its whole path that is not there: the headless Linux
/// package's (`'/opt/rapp/0.15.3/rapp-cli' statusline`) or Windows' (`"C:\Program Files\rapp\app-0.15.3\rapp-cli.exe"
/// statusline`), quoted as [`super::relay_command`] writes it, or not. Only those layouts drop old versions
/// ([`rapp_net::bins::is_version_dir`]); a path of any other shape is never taken for gone.
fn program_gone(cmd: &str) -> bool {
    let cmd = cmd.trim_start();
    let first = match cmd.chars().next() {
        Some(q @ ('\'' | '"')) => cmd[1..].split(q).next(),
        _ => cmd.split_whitespace().next(),
    };
    let Some(f) = first.map(Path::new).filter(|f| f.is_absolute()) else { return false };
    let version = f.parent().and_then(Path::file_name).and_then(|v| v.to_str()).unwrap_or("");
    rapp_net::bins::is_version_dir(version) && !f.is_file()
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
    let old_cmd = old.as_ref().and_then(|s| s["command"].as_str());
    if old_cmd.is_some_and(|c| is_relay_for(p, c) && !program_gone(c)) {
        return Ok(());
    }
    // Ours already, by a program that is gone: what was there before the first link stays what is kept.
    let kept_path = keep.join(format!("{}-statusline.json", p.id()));
    let again = old_cmd.is_some_and(is_any_relay);
    let first: Value = if again { std::fs::read(&kept_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() } else { Value::Null };
    let (existed, before, old) = if again {
        let old = first.get("old").filter(|o| !o.is_null()).cloned();
        let mut was = m.clone();
        match &old {
            Some(o) => was.insert("statusLine".into(), o.clone()),
            None => was.remove("statusLine"),
        };
        let mut b = serde_json::to_vec_pretty(&Value::Object(was)).map_err(|e| Said::from(e.to_string()))?;
        b.push(b'\n');
        (first["existed"].as_bool().unwrap_or(true), Some(b), old)
    } else {
        (before.is_some(), before, old)
    };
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
    if !(again && relay_keep.is_file()) {
        write(&relay_keep, json!({"command": orig_cmd}).to_string().as_bytes(), owner, Some(0o600))?;
    }
    let saved = json!({"existed": existed, "before": before.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()), "after": String::from_utf8_lossy(&after), "old": old});
    rapp_net::config::write_private(&kept_path, saved.to_string().as_bytes()).map_err(|e| Said::from(format!("{e:#}")))?;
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

    /// Linux alignment check #2: a status bar linked to a program an update took away (`/opt/rapp/<old version>/rapp-cli`)
    /// is not linked; linking again points it at the one that stays and keeps the user's own command and the file as it
    /// was. A relay named without a path is never gone.
    #[test]
    fn a_relay_whose_program_is_gone_is_linked_again() {
        let text = r#"{"model":"opus","statusLine":{"type":"command","command":"~/bin/mine"}}"#;
        let (home, keep) = setup(Some(text));
        let bin = tempfile::tempdir().unwrap();
        let (old, new) = (bin.path().join("0.1.0/rapp-cli"), bin.path().join("current/rapp-cli"));
        for f in [&old, &new] {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, "").unwrap();
        }
        let relay = |f: &Path| format!("'{}' statusline", f.display());
        let h = home.path();
        link(Provider::Claude, h, keep.path(), &relay(&old), None).unwrap();
        assert!(linked(Provider::Claude, h) && !gone(Provider::Claude, h));
        std::fs::remove_file(&old).unwrap();
        assert!(!linked(Provider::Claude, h) && gone(Provider::Claude, h));
        link(Provider::Claude, h, keep.path(), &relay(&new), None).unwrap();
        assert!(linked(Provider::Claude, h) && !gone(Provider::Claude, h));
        let now: Value = serde_json::from_str(&settings(h).unwrap()).unwrap();
        assert_eq!(now["statusLine"]["command"], relay(&new));
        let orig: Value = serde_json::from_slice(&std::fs::read(relay_dir(h).join("claude.orig.json")).unwrap()).unwrap();
        assert_eq!(orig["command"], "~/bin/mine", "the user's own command is still passed on");
        unlink(Provider::Claude, h, keep.path(), None).unwrap();
        let back: Value = serde_json::from_str(&settings(h).unwrap()).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(text).unwrap());
        // Without a path there is nothing to look for.
        let (home2, keep2) = setup(Some("{}"));
        link(Provider::Claude, home2.path(), keep2.path(), "rapp statusline", None).unwrap();
        assert!(linked(Provider::Claude, home2.path()) && !gone(Provider::Claude, home2.path()));
    }

    /// WinMan 01-02: Windows keeps `<install>\app-<version>\` for two versions as well, and agy's status bar still named
    /// `app-0.15.114\rapp-cli.exe` long after it was gone: that is not linked, it is gone, and linking again (to
    /// `bin\rapp.exe`) keeps the user's own command. Claude Code's is the same. A program of that shape that is not our
    /// relay is never ours to take.
    #[test]
    fn a_windows_relay_whose_version_is_gone_is_linked_again() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("app-0.15.114").join("rapp-cli.exe");
        let new = root.path().join("bin").join("rapp.exe");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, "").unwrap();
        let relay = |f: &Path, agy: bool| format!("\"{}\" statusline{}", f.display(), if agy { " --agy" } else { "" });
        for p in [Provider::Agy, Provider::Claude] {
            let agy = p == Provider::Agy;
            let (home, keep) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let h = home.path();
            let path = settings_path(p, h).unwrap();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, json!({"statusLine":{"type":"command","command":"C:\\bar\\mine.cmd"}}).to_string()).unwrap();
            link(p, h, keep.path(), &relay(&old, agy), None).unwrap();
            assert!(!linked(p, h) && gone(p, h), "{p:?}: app-0.15.114 is not there");
            link(p, h, keep.path(), &relay(&new, agy), None).unwrap();
            assert!(linked(p, h) && !gone(p, h), "{p:?}");
            let now: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(now["statusLine"]["command"], relay(&new, agy));
            let orig: Value = serde_json::from_slice(&std::fs::read(relay_dir(h).join(format!("{}.orig.json", p.id()))).unwrap()).unwrap();
            assert_eq!(orig["command"], "C:\\bar\\mine.cmd", "{p:?}: the user's own command is still passed on");
        }
        // Not our relay: left alone however its program is.
        let (home, _keep) = setup(Some(&json!({"statusLine":{"type":"command","command":format!("\"{}\" --bar", root.path().join("app-1.0/mine.exe").display())}}).to_string()));
        assert!(!linked(Provider::Claude, home.path()) && !gone(Provider::Claude, home.path()));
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
