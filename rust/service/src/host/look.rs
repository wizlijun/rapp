//! The switches and the level lines of dressing up (self-appearance spec 2026-12-28 §4, §9, §10.3; plan Task 4).
//!
//! - All the Hosts: the center service's document `host-look`, `{"night": bool, "lines": [n2, n3, n4, n5] | null}`: the night
//!   round on for everybody, and how many things levels 2 to 5 take. Only the owner changes it (`host_look_set` is one of
//!   `ipc::OWNER_ONLY`). Not there, unreadable or no center service: off, no lines.
//! - One Host: `.rapp-host/look.json` in its directory, `{"night": bool}`; no file is off. A file of its own, not `rapp-host.json`:
//!   an older rApp refuses keys it does not know there and would stop the maze.
//!
//! Both are off until the owner turns them on (spec §9 step 4). The lines are no permission (spec §4).

use crate::state::State;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const DOC: &str = "host-look";
pub const FILE: &str = "look.json";
/// How many lines: levels 2 to 5.
pub const LINES: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Global {
    pub night: bool,
    pub lines: Option<Vec<u64>>,
}

/// The document `host-look` as read; whatever is wrong in it is off and no lines.
pub fn parse_global(v: &Value) -> Global {
    let lines = v["lines"].as_array().and_then(|a| a.iter().map(Value::as_u64).collect::<Option<Vec<u64>>>()).filter(|l| check_lines(l).is_ok());
    Global { night: v["night"] == true, lines }
}

/// Lines that can be: four, each above the one before, the first above 0.
pub fn check_lines(v: &[u64]) -> Result<(), &'static str> {
    if v.len() != LINES {
        return Err("要写 4 个数：升到 2、3、4、5 级各要多少件");
    }
    if v[0] == 0 || v.windows(2).any(|w| w[1] <= w[0]) {
        return Err("4 个数要一个比一个大，第一个大于 0");
    }
    Ok(())
}

fn file(dir: &Path) -> PathBuf {
    dir.join(".rapp-host").join(FILE)
}

/// Whether the night round is on for the Host in `dir`: off with no file or one not read.
pub fn host_on(dir: &Path) -> bool {
    std::fs::read(file(dir)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).is_some_and(|v| v["night"] == true)
}

/// Turns the night round of the Host in `dir` on or off.
pub fn set_host(dir: &Path, on: bool) -> Result<(), String> {
    let p = file(dir);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, json!({"night": on}).to_string()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The document as the center service has it now, and whether it could be read.
pub async fn global(state: &Arc<State>) -> (Global, bool) {
    match crate::center_doc::get_doc(state, DOC).await {
        Ok((_, v)) => (parse_global(&v), true),
        Err(_) => (Global::default(), false),
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn err(e: &str) -> Value {
    json!({"ok": false, "error": e})
}

/// `host_look`: the switches and the lines. `host_look_set` (the owner's): `{"all": true, "night": bool}` everybody's switch,
/// `{"night": bool}` this device's Host's, `{"lines": [..] | null}` the lines.
pub async fn ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let dir = crate::host::settings::host_dir(state);
    if cmd["cmd"] == "host_look_set" {
        if let Some(l) = cmd.get("lines") {
            let lines = match l {
                Value::Null => None,
                l => match l.as_array().and_then(|a| a.iter().map(Value::as_u64).collect::<Option<Vec<u64>>>()) {
                    Some(v) => {
                        if let Err(e) = check_lines(&v) {
                            return err(e);
                        }
                        Some(v)
                    }
                    None => return err("usage"),
                },
            };
            let r = crate::center_doc::edit_doc(state, DOC, now_ms(), &|mut v: Value| {
                if !v.is_object() {
                    v = json!({});
                }
                v["lines"] = json!(lines);
                v
            })
            .await;
            if let Err(e) = r {
                return err(e);
            }
        }
        if let Some(on) = cmd["night"].as_bool() {
            match cmd["all"] == true {
                true => {
                    let r = crate::center_doc::edit_doc(state, DOC, now_ms(), &|mut v: Value| {
                        if !v.is_object() {
                            v = json!({});
                        }
                        v["night"] = json!(on);
                        v
                    })
                    .await;
                    if let Err(e) = r {
                        return err(e);
                    }
                }
                false => {
                    let Some(d) = &dir else { return err("no host") };
                    if let Err(e) = set_host(d, on) {
                        return err(&e);
                    }
                }
            }
        }
    }
    let (g, center) = global(state).await;
    json!({"ok": true, "night_all": g.night, "night_here": dir.as_deref().is_some_and(host_on), "lines": g.lines, "center": center})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_defaults_off() {
        assert_eq!(parse_global(&Value::Null), Global::default());
        assert_eq!(parse_global(&json!({"night": "yes", "lines": [1, 2]})), Global::default());
        let g = parse_global(&json!({"night": true, "lines": [10, 30, 60, 100]}));
        assert_eq!(g, Global { night: true, lines: Some(vec![10, 30, 60, 100]) });
        assert_eq!(parse_global(&json!({"lines": [10, 10, 60, 100]})).lines, None, "lines that cannot be are none");
    }

    #[test]
    fn lines_must_rise() {
        assert!(check_lines(&[10, 30, 60, 100]).is_ok());
        assert!(check_lines(&[10, 10, 60, 100]).is_err());
        assert!(check_lines(&[0, 1, 2, 3]).is_err());
        assert!(check_lines(&[10, 30, 60]).is_err());
    }

    #[test]
    fn host_switch_defaults_off_and_round_trips() {
        let t = tempfile::tempdir().unwrap();
        assert!(!host_on(t.path()));
        set_host(t.path(), true).unwrap();
        assert!(host_on(t.path()));
        set_host(t.path(), false).unwrap();
        assert!(!host_on(t.path()));
        std::fs::write(file(t.path()), "{bad").unwrap();
        assert!(!host_on(t.path()), "unreadable is off");
    }

    #[test]
    fn look_set_is_owner_only() {
        assert!(crate::ipc::OWNER_ONLY.contains(&"host_look_set"));
        assert!(!crate::ipc::OWNER_ONLY.contains(&"host_look"), "anybody may look");
    }
}
