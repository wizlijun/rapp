//! `rapp-host.json` (spec §4): the owner's rules. Every field may be left out; one not known is refused.

use crate::profile::Profile;
use chrono::{Local, NaiveDate};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const FILE: &str = "rapp-host.json";
/// What the commands say where there is no config.
pub const NO_CONFIG: &str = "这里不是 Host 目录（没有 rapp-host.json），先运行 rapp host init";

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub bad: bool,
    pub recovered: bool,
    pub status: bool,
    pub decide: bool,
    pub daily: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Files {
    pub decide: Option<String>,
    pub status: Option<String>,
    pub log: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub every_minutes: u64,
    pub report: Report,
    pub blocked_rounds: u32,
    pub files: Files,
    pub watch: Vec<String>,
    pub max_events: usize,
    pub profile: Option<Profile>,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            every_minutes: 15,
            report: Report { bad: true, recovered: true, status: true, decide: true, daily: true },
            blocked_rounds: 0,
            files: Files {
                decide: Some("等你定.md".into()),
                status: Some("现状.md".into()),
                log: Some("实验/巡检日志.md".into()),
            },
            watch: ["巡检清单.md", "角色说明.md", "CLAUDE.md", "AGENTS.md", ".claude/settings.json", ".claude/skills", FILE]
                .map(String::from)
                .to_vec(),
            max_events: 2000,
            profile: None,
        }
    }
}

impl Config {
    /// The whole default, as `rapp host init` writes it.
    pub fn default_json() -> String {
        Config::default_json_inner(None)
    }

    /// The default with a `profile` of the Host's name and today as the start day.
    /// A name longer than a profile's (a terminal's may be) is cut to fit: `check` would refuse it.
    pub fn default_json_with(name: &str, today: NaiveDate) -> String {
        let name: String = name.chars().take(crate::profile::NAME_MAX).collect();
        Config::default_json_inner(Some(json!({"name": name, "since": today.format("%Y-%m-%d").to_string()})))
    }

    fn default_json_inner(profile: Option<Value>) -> String {
        let c = Config::default();
        let mut v = json!({
            "version": 1,
            "every_minutes": c.every_minutes,
            "report": {"bad": true, "recovered": true, "status": true, "decide": true, "daily": true},
            "blocked_rounds": c.blocked_rounds,
            "files": {"decide": c.files.decide, "status": c.files.status, "log": c.files.log},
            "watch": c.watch,
            "max_events": c.max_events,
        });
        if let Some(p) = profile {
            v["profile"] = p;
        }
        serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
    }

    pub fn load(dir: &Path) -> Result<Config, String> {
        let text = match std::fs::read_to_string(dir.join(FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(NO_CONFIG.into()),
            Err(e) => return Err(format!("{FILE} 读不了：{e}")),
        };
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{FILE} 不是合法的 JSON：{e}"))?;
        Config::parse(&v).map_err(|e| format!("{FILE} 不对：{e}"))
    }

    pub fn parse(v: &Value) -> Result<Config, String> {
        Config::parse_at(v, Local::now().date_naive())
    }

    /// `parse` with the local date given.
    pub fn parse_at(v: &Value, today: NaiveDate) -> Result<Config, String> {
        let mut c = Config::default();
        let o = v.as_object().ok_or("要是一个 JSON 对象")?;
        for (k, v) in o {
            match k.as_str() {
                "version" => {
                    if v.as_u64() != Some(1) {
                        return Err("version 只能是 1".into());
                    }
                }
                "every_minutes" => {
                    c.every_minutes = v.as_u64().filter(|n| (1..=1440).contains(n)).ok_or("every_minutes 要是 1 到 1440 的整数")?;
                }
                "report" => {
                    let r = obj(v, "report")?;
                    for (k, v) in r {
                        let b = v.as_bool().ok_or(format!("report.{k} 要是 true 或 false"))?;
                        match k.as_str() {
                            "bad" => c.report.bad = b,
                            "recovered" => c.report.recovered = b,
                            "status" => c.report.status = b,
                            "decide" => c.report.decide = b,
                            "daily" => c.report.daily = b,
                            _ => return Err(format!("不认识 report.{k}")),
                        }
                    }
                }
                "blocked_rounds" => {
                    c.blocked_rounds = v.as_u64().filter(|n| *n <= 100).ok_or("blocked_rounds 要是 0 到 100 的整数")? as u32;
                }
                "files" => {
                    for (k, v) in obj(v, "files")? {
                        let p = match v {
                            Value::Null => None,
                            Value::String(s) => {
                                rel(Path::new(""), s).map_err(|e| format!("files.{k}：{e}"))?;
                                Some(s.clone())
                            }
                            _ => return Err(format!("files.{k} 要是文字或 null")),
                        };
                        match k.as_str() {
                            "decide" => c.files.decide = p,
                            "status" => c.files.status = p,
                            "log" => c.files.log = p,
                            _ => return Err(format!("不认识 files.{k}")),
                        }
                    }
                }
                "watch" => {
                    let a = v.as_array().ok_or("watch 要是文字的列表")?;
                    c.watch = a
                        .iter()
                        .map(|w| {
                            let s = w.as_str().ok_or("watch 要是文字的列表")?;
                            rel(Path::new(""), s).map_err(|e| format!("watch：{e}"))?;
                            Ok(s.to_string())
                        })
                        .collect::<Result<_, String>>()?;
                }
                "max_events" => {
                    c.max_events = v.as_u64().filter(|n| (10..=100_000).contains(n)).ok_or("max_events 要是 10 到 100000 的整数")? as usize;
                }
                "profile" => c.profile = Some(Profile::parse(v, today)?),
                _ => return Err(format!("不认识的字段：{k}")),
            }
        }
        Ok(c)
    }

    /// Where the file `name` of `files` is, if it is used.
    pub fn file(&self, dir: &Path, name: &Option<String>) -> Option<PathBuf> {
        name.as_deref().and_then(|s| rel(dir, s).ok())
    }
}

fn obj<'a>(v: &'a Value, name: &str) -> Result<&'a Map<String, Value>, String> {
    v.as_object().ok_or(format!("{name} 要是一个 JSON 对象"))
}

/// `s`, a path relative to the Host's directory written with `/` (or `\\`), joined to `dir`. Absolute ones, `..`
/// and empty ones are refused: everything stays in the Host's directory.
pub fn rel(dir: &Path, s: &str) -> Result<PathBuf, String> {
    if s.is_empty() || s.starts_with('/') || s.starts_with('\\') || s.contains(':') {
        return Err(format!("{s:?} 要是 Host 目录里的相对路径"));
    }
    let mut p = dir.to_path_buf();
    for part in s.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return Err(format!("{s:?} 不能有 ..")),
            part => p.push(part),
        }
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_and_unknown_field() {
        let d = Config::default();
        assert_eq!(Config::parse(&json!({})).unwrap(), d);
        let back: Value = serde_json::from_str(&Config::default_json()).unwrap();
        assert_eq!(Config::parse(&back).unwrap(), d);
        assert_eq!(d.files.log.as_deref(), Some("实验/巡检日志.md"));
        assert_eq!((d.every_minutes, d.blocked_rounds), (15, 0));
        let c = Config::parse(&json!({"every_minutes": 5, "report": {"daily": false}, "files": {"status": null}, "blocked_rounds": 1})).unwrap();
        assert_eq!((c.every_minutes, c.report.daily, c.report.bad, c.files.status.clone(), c.blocked_rounds), (5, false, true, None, 1));
        for bad in [
            json!({"zq": 1}),
            json!({"every_minutes": 0}),
            json!({"every_minutes": 1441}),
            json!({"report": {"zq": true}}),
            json!({"report": {"bad": 1}}),
            json!({"files": {"log": 3}}),
            json!({"version": 2}),
            json!([1]),
        ] {
            assert!(Config::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn config_rejects_absolute_and_dotdot() {
        for bad in ["/etc/x", "../x", "a/../../x", "", "C:\\x", "\\\\srv\\x"] {
            assert!(Config::parse(&json!({"files": {"log": bad}})).is_err(), "{bad}");
            assert!(Config::parse(&json!({"watch": [bad]})).is_err(), "{bad}");
        }
        assert_eq!(rel(Path::new("/h"), "实验/巡检日志.md").unwrap(), Path::new("/h").join("实验").join("巡检日志.md"));
        assert_eq!(rel(Path::new("/h"), "a\\b").unwrap(), Path::new("/h").join("a").join("b"));
    }

    #[test]
    fn load_says_where_there_is_none() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(Config::load(t.path()), Err(NO_CONFIG.into()));
        std::fs::write(t.path().join(FILE), "{nope").unwrap();
        assert!(Config::load(t.path()).unwrap_err().contains("JSON"));
        std::fs::write(t.path().join(FILE), Config::default_json()).unwrap();
        assert_eq!(Config::load(t.path()).unwrap(), Config::default());
    }
}
