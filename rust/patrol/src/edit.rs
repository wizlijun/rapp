//! Edits to `rapp-host.json` that keep the rest: only the keys sent change, every other key keeps its bytes and its
//! place (spec 2026-12-10-rapp-host-settings-design). The whole result is checked by `Config::parse_at` before it is
//! written, under the same lock as the patrol.

use crate::config::{Config, FILE, NO_CONFIG};
use crate::profile::{tag, AVATAR_MAX, CALL_MAX};
use crate::store::{write_atomic, Store};
use chrono::NaiveDate;
use indexmap::IndexMap;
use serde_json::{value::RawValue, Value};
use std::path::Path;

/// The keys the settings page may send.
pub const KEYS: [&str; 6] = ["every_minutes", "report", "blocked_rounds", "watch", "profile", "maze"];

type Raw = IndexMap<String, Box<RawValue>>;

/// How long an edit waits for a round of the patrol, or the component's books, to let go of the lock: less than the
/// service gives the whole request.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Debug, Clone, PartialEq)]
pub enum Set {
    /// Written; the new revision.
    Done { rev: String },
    /// The file changed since `rev`: nothing written; the current revision and content.
    Stale { rev: String, config: Value },
}

fn read(dir: &Path) -> Result<Vec<u8>, String> {
    match std::fs::read(dir.join(FILE)) {
        Ok(b) => Ok(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(NO_CONFIG.into()),
        Err(e) => Err(format!("{FILE} 读不了：{e}")),
    }
}

/// The revision of `rapp-host.json`.
pub fn rev(dir: &Path) -> Result<String, String> {
    Ok(tag(&read(dir)?))
}

fn parse_raw(bytes: &[u8]) -> Result<Raw, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("{FILE} 不是合法的 JSON 对象：{e}"))
}

/// `v` pretty-printed, its later lines indented one level to sit under a key.
fn raw_of(v: &impl serde::Serialize) -> Result<Box<RawValue>, String> {
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?.replace('\n', "\n  ");
    RawValue::from_string(s).map_err(|e| e.to_string())
}

/// Check `map` as a config, then write it under the lock. Returns the new revision.
fn commit(dir: &Path, map: &Raw, today: NaiveDate) -> Result<String, String> {
    let text = serde_json::to_string_pretty(map).map_err(|e| e.to_string())? + "\n";
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Config::parse_at(&v, today).map_err(|e| format!("{FILE} 不对：{e}"))?;
    write_atomic(&dir.join(FILE), text.as_bytes())?;
    Ok(tag(text.as_bytes()))
}

/// Set the keys of `set` (an object of [`KEYS`]); the others stay as they are. `rev` is what the caller last saw.
pub fn set(dir: &Path, rev: &str, set: &Value, today: NaiveDate) -> Result<Set, String> {
    let sent = set.as_object().ok_or("要改的内容得是一个对象")?;
    if let Some(k) = sent.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(format!("{k} 不能从这里改"));
    }
    let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
    let bytes = read(dir)?;
    let now = tag(&bytes);
    if now != rev {
        let config = serde_json::from_slice(&bytes).map_err(|e| format!("{FILE} 不是合法的 JSON：{e}"))?;
        return Ok(Set::Stale { rev: now, config });
    }
    let mut map = parse_raw(&bytes)?;
    for (k, v) in sent {
        map.insert(k.clone(), raw_of(v)?);
    }
    Ok(Set::Done { rev: commit(dir, &map, today)? })
}

/// Set (or, when empty, remove) `profile.call`; the rest of the profile keeps its text. No revision check.
pub fn set_call(dir: &Path, call: &str, today: NaiveDate) -> Result<String, String> {
    if call.chars().count() > CALL_MAX || call.chars().any(|c| c.is_control()) {
        return Err(format!("称呼最多 {CALL_MAX} 个字，不能有控制字符"));
    }
    let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
    let bytes = read(dir)?;
    let mut map = parse_raw(&bytes)?;
    let mut profile: Raw = match map.get("profile") {
        Some(p) => serde_json::from_str(p.get()).map_err(|_| "profile 要是一个对象".to_string())?,
        None => Raw::new(),
    };
    if call.is_empty() {
        if profile.shift_remove("call").is_none() {
            return Ok(tag(&bytes));
        }
    } else {
        profile.insert("call".into(), raw_of(&call)?);
    }
    map.insert("profile".into(), raw_of(&profile)?);
    commit(dir, &map, today)
}

/// The file name `bytes` would be saved under, or why it cannot be an avatar: nothing is written.
pub fn avatar_name(bytes: &[u8]) -> Result<&'static str, String> {
    if bytes.len() as u64 > AVATAR_MAX {
        return Err(format!("头像最大 {} KB", AVATAR_MAX / 1024));
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        Ok("avatar.png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Ok("avatar.jpg")
    } else {
        Err("头像只能是 PNG 或 JPEG 图片".into())
    }
}

/// Write the avatar picture: PNG or JPEG by its first bytes, at most [`AVATAR_MAX`]. Returns the file name.
pub fn save_avatar(dir: &Path, bytes: &[u8]) -> Result<String, String> {
    let name = avatar_name(bytes)?;
    let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
    write_atomic(&dir.join(name), bytes)?;
    let other = if name == "avatar.png" { "avatar.jpg" } else { "avatar.png" };
    let _ = std::fs::remove_file(dir.join(other));
    Ok(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = "{\n  \"version\": 1,\n  \"files\": {\"decide\": \"ASK.md\", \"status\": \"STATUS.md\", \"log\": \"log/patrol.md\"},\n  \"every_minutes\": 15,\n  \"watch\": [\"PATROL.md\"],\n  \"report\": {\"daily\": true},\n  \"max_events\": 50\n}\n";
    const TODAY: fn() -> NaiveDate = || NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();

    fn host(text: &str) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(FILE), text).unwrap();
        t
    }
    fn keys(dir: &Path) -> Vec<String> {
        parse_raw(&std::fs::read(dir.join(FILE)).unwrap()).unwrap().keys().cloned().collect()
    }
    fn files_line(s: &str) -> &str {
        s.lines().find(|l| l.contains("\"files\"")).unwrap()
    }

    #[test]
    fn set_keeps_other_keys_and_order() {
        let t = host(FIXTURE);
        let r = rev(t.path()).unwrap();
        let before = keys(t.path());
        let out = set(t.path(), &r, &json!({"every_minutes": 30, "report": {"daily": false}}), TODAY()).unwrap();
        assert!(matches!(out, Set::Done { .. }));
        assert_eq!(keys(t.path()), before);
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert_eq!(files_line(&text), files_line(FIXTURE));
        assert!(text.contains("  \"max_events\": 50\n"));
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["every_minutes"], 30);
        assert_eq!(v["report"]["daily"], false);
        if let Set::Done { rev: n } = out {
            assert_eq!(n, rev(t.path()).unwrap());
        }
    }

    #[test]
    fn stale_rev_refused() {
        let t = host(FIXTURE);
        let out = set(t.path(), "nope", &json!({"every_minutes": 30}), TODAY()).unwrap();
        match out {
            Set::Stale { rev: r, config } => {
                assert_eq!(r, rev(t.path()).unwrap());
                assert_eq!(config["every_minutes"], 15);
            }
            o => panic!("{o:?}"),
        }
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
    }

    #[test]
    fn unknown_key_refused() {
        let t = host(FIXTURE);
        let r = rev(t.path()).unwrap();
        let e = set(t.path(), &r, &json!({"files": {}}), TODAY()).unwrap_err();
        assert!(e.contains("files"), "{e}");
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
    }

    #[test]
    fn invalid_result_refused() {
        let t = host(FIXTURE);
        let r = rev(t.path()).unwrap();
        assert!(set(t.path(), &r, &json!({"every_minutes": 0}), TODAY()).is_err());
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), FIXTURE);
    }

    #[test]
    fn set_takes_maze() {
        let t = host(FIXTURE);
        let r = rev(t.path()).unwrap();
        let out = set(t.path(), &r, &json!({"maze": {"share": 10}}), TODAY()).unwrap();
        assert!(matches!(out, Set::Done { .. }));
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert_eq!(files_line(&text), files_line(FIXTURE));
        // maze goes last, so the line before it only gains a comma.
        assert!(text.contains("  \"max_events\": 50,\n  \"maze\": {"), "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["maze"]["share"], 10);
        let r = rev(t.path()).unwrap();
        assert!(set(t.path(), &r, &json!({"maze": {"share": 15}}), TODAY()).is_err());
        assert_eq!(std::fs::read_to_string(t.path().join(FILE)).unwrap(), text);
        assert_eq!(KEYS, ["every_minutes", "report", "blocked_rounds", "watch", "profile", "maze"]);
    }

    #[test]
    fn set_call_only_touches_call() {
        let text = "{\n  \"version\": 1,\n  \"profile\": {\n    \"name\": \"小汇\",\n    \"since\": \"2026-12-01\"\n  }\n}\n";
        let t = host(text);
        set_call(t.path(), "峻哥", TODAY()).unwrap();
        let s = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert!(s.contains("\"name\": \"小汇\"") && s.contains("\"since\": \"2026-12-01\""), "{s}");
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["profile"]["call"], "峻哥");
        assert_eq!(v["profile"].as_object().unwrap().len(), 3);
        set_call(t.path(), "", TODAY()).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(FILE)).unwrap()).unwrap();
        assert!(v["profile"].get("call").is_none());
        assert_eq!(v["profile"]["name"], "小汇");

        let t = host("{\n  \"version\": 1,\n  \"max_events\": 50\n}\n");
        set_call(t.path(), "峻哥", TODAY()).unwrap();
        assert_eq!(keys(t.path()), ["version", "max_events", "profile"]);
        let v: Value = serde_json::from_str(&std::fs::read_to_string(t.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(v["profile"]["call"], "峻哥");
    }

    #[test]
    fn avatar_magic_and_size() {
        let t = host(FIXTURE);
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.extend_from_slice(&[0; 16]);
        assert_eq!(save_avatar(t.path(), &png).unwrap(), "avatar.png");
        assert_eq!(std::fs::read(t.path().join("avatar.png")).unwrap(), png);
        let mut big = png.clone();
        big.resize(600 * 1024, 0);
        assert!(save_avatar(t.path(), &big).is_err());
        assert!(save_avatar(t.path(), b"hello world").is_err());
        assert_eq!(save_avatar(t.path(), &[0xff, 0xd8, 0xff, 0xe0, 0]).unwrap(), "avatar.jpg");
        assert!(!t.path().join("avatar.png").exists());
    }
}
