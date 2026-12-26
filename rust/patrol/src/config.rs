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
    /// The lessons file (lesson-used spec §3): its `## <n>` entries are what a Host is asked about when it ends a terminal.
    pub lessons: Option<String>,
}

/// `lessons` (lesson-used spec §3): whether the Host is asked, at `rapp term end`, which lessons it used; and when one
/// counts as a candidate (`uses` terminals over `days` days) or as long unused (last used more than `demote_days` ago).
#[derive(Debug, Clone, PartialEq)]
pub struct LessonRules {
    pub ask: bool,
    pub uses: u32,
    pub days: u32,
    pub demote_days: u32,
}

impl Default for LessonRules {
    fn default() -> LessonRules {
        LessonRules { ask: true, uses: 3, days: 2, demote_days: 90 }
    }
}

/// The quota shares (额度) the owner may give, in % of the daily budget; 0 is off.
pub const MAZE_SHARES: [u8; 5] = [0, 5, 10, 20, 30];

/// `maze.nap` (小睡): whether the Host may nap when it is idle, after how long idle and for how long at most.
#[derive(Debug, Clone, PartialEq)]
pub struct NapRules {
    pub on: bool,
    pub idle_minutes: u32,
    pub max_minutes: u32,
}

/// `maze.dream` (梦境时段): the local window the Host may dream in, and whether it follows the owner's hours.
#[derive(Debug, Clone, PartialEq)]
pub struct DreamRules {
    pub start: chrono::NaiveTime,
    pub end: chrono::NaiveTime,
    pub adapt: bool,
}

/// `maze` (host-roles-maze spec): the owner's rules for the maze. The settings page writes the whole block; the Host
/// never changes it.
#[derive(Debug, Clone, PartialEq)]
pub struct MazeRules {
    pub share: u8,
    pub nap: NapRules,
    pub dream: DreamRules,
}

impl Default for MazeRules {
    fn default() -> MazeRules {
        let hm = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).expect("a valid time");
        MazeRules {
            share: 30,
            nap: NapRules { on: true, idle_minutes: 20, max_minutes: 15 },
            dream: DreamRules { start: hm(22, 0), end: hm(10, 0), adapt: true },
        }
    }
}

impl MazeRules {
    /// `maze` read over the defaults; each key may be left out, one not known is refused.
    fn parse(v: &Value) -> Result<MazeRules, String> {
        let mut m = MazeRules::default();
        for (k, v) in obj(v, "maze")? {
            match k.as_str() {
                "share" => {
                    m.share = v
                        .as_u64()
                        .and_then(|n| u8::try_from(n).ok())
                        .filter(|n| MAZE_SHARES.contains(n))
                        .ok_or("maze.share 只能是 0、5、10、20、30")?;
                }
                "nap" => {
                    for (k, v) in obj(v, "maze.nap")? {
                        let n = |lo: u64, hi: u64| {
                            v.as_u64().filter(|n| (lo..=hi).contains(n)).map(|n| n as u32).ok_or(format!("maze.nap.{k} 要是 {lo} 到 {hi} 的整数"))
                        };
                        match k.as_str() {
                            "on" => m.nap.on = v.as_bool().ok_or("maze.nap.on 要是 true 或 false")?,
                            "idle_minutes" => m.nap.idle_minutes = n(5, 240)?,
                            "max_minutes" => m.nap.max_minutes = n(1, 60)?,
                            _ => return Err(format!("不认识 maze.nap.{k}")),
                        }
                    }
                }
                "dream" => {
                    for (k, v) in obj(v, "maze.dream")? {
                        let time = || {
                            v.as_str()
                                .filter(|s| s.len() == 5)
                                .and_then(|s| chrono::NaiveTime::parse_from_str(s, "%H:%M").ok())
                                .ok_or(format!("maze.dream.{k} 要是 HH:MM（00:00 到 23:59）"))
                        };
                        match k.as_str() {
                            "start" => m.dream.start = time()?,
                            "end" => m.dream.end = time()?,
                            "adapt" => m.dream.adapt = v.as_bool().ok_or("maze.dream.adapt 要是 true 或 false")?,
                            _ => return Err(format!("不认识 maze.dream.{k}")),
                        }
                    }
                    if m.dream.start == m.dream.end {
                        return Err("maze.dream 的 start 和 end 不能一样".into());
                    }
                }
                _ => return Err(format!("不认识 maze.{k}")),
            }
        }
        Ok(m)
    }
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
    pub lessons: LessonRules,
    pub maze: MazeRules,
    /// Minutes one turn of the Host at work may take before the owner is told (reliability step 1 §6.1); 0 is off.
    pub stuck_minutes: u64,
}

/// [`Config::stuck_minutes`] where the file says none.
pub const STUCK_MINUTES: u64 = 10;

impl Default for Config {
    fn default() -> Config {
        Config {
            every_minutes: 15,
            report: Report { bad: true, recovered: true, status: true, decide: true, daily: true },
            blocked_rounds: 0,
            files: Files {
                decide: Some("ASK.md".into()),
                status: Some("STATUS.md".into()),
                log: Some(crate::names::LOG.0.into()),
                lessons: Some("LESSONS.md".into()),
            },
            watch: ["PATROL.md", "MISSION.md", "CORE.md", "SOUL.md", "CLAUDE.md", "AGENTS.md", ".claude/settings.json", ".claude/skills", ".agents/skills", FILE]
                .map(String::from)
                .to_vec(),
            max_events: 2000,
            profile: None,
            lessons: LessonRules::default(),
            maze: MazeRules::default(),
            stuck_minutes: STUCK_MINUTES,
        }
    }
}

impl Config {
    /// The whole default, as `rapp host init` writes it.
    pub fn default_json() -> String {
        Config::default_json_inner(None, None)
    }

    /// The default with a `profile` of the Host's name and today as the start day.
    /// A name longer than a profile's (a terminal's may be) is cut to fit: `check` would refuse it.
    pub fn default_json_with(name: &str, today: NaiveDate) -> String {
        Config::default_json_in(None, name, today)
    }

    /// `default_json_with`, naming a file the old Chinese name where `dir` has that one and not the new one.
    pub fn default_json_in(dir: Option<&Path>, name: &str, today: NaiveDate) -> String {
        let name: String = rapp_net::name::one_line(name).chars().take(crate::profile::NAME_MAX).collect();
        let name = name.trim_end();
        Config::default_json_inner(dir, Some(json!({"name": name, "since": today.format("%Y-%m-%d").to_string()})))
    }

    fn default_json_inner(dir: Option<&Path>, profile: Option<Value>) -> String {
        let c = Config::default();
        let pick = |s: &str| dir.map_or_else(|| s.to_string(), |d| in_use(d, s));
        let file = |f: &Option<String>| f.as_deref().map(pick);
        let mut v = json!({
            "version": 1,
            "every_minutes": c.every_minutes,
            "report": {"bad": true, "recovered": true, "status": true, "decide": true, "daily": true},
            "blocked_rounds": c.blocked_rounds,
            "files": {"decide": file(&c.files.decide), "status": file(&c.files.status), "log": file(&c.files.log)},
            "watch": c.watch.iter().map(|s| pick(s)).collect::<Vec<_>>(),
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
                            "lessons" => c.files.lessons = p,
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
                "lessons" => {
                    for (k, v) in obj(v, "lessons")? {
                        let n = |max: u64| v.as_u64().filter(|n| (1..=max).contains(n)).map(|n| n as u32).ok_or(format!("lessons.{k} 要是 1 到 {max} 的整数"));
                        match k.as_str() {
                            "ask" => c.lessons.ask = v.as_bool().ok_or("lessons.ask 要是 true 或 false")?,
                            "uses" => c.lessons.uses = n(100)?,
                            "days" => c.lessons.days = n(100)?,
                            "demote_days" => c.lessons.demote_days = n(3650)?,
                            _ => return Err(format!("不认识 lessons.{k}")),
                        }
                    }
                }
                "maze" => c.maze = MazeRules::parse(v)?,
                "stuck_minutes" => {
                    c.stuck_minutes = v.as_u64().filter(|n| *n <= 1440).ok_or("stuck_minutes 要是 0 到 1440 的整数")?;
                }
                // Where builds of the model tier branch kept the confirmed rows before they moved to
                // `.rapp-host/models-confirmed` (`models::CONFIRMED`); never released: read as nothing.
                "models_confirmed" => {}
                _ => return Err(format!("不认识的字段：{k}")),
            }
        }
        Ok(c)
    }

    /// Where the file `name` of `files` is, if it is used.
    pub fn file(&self, dir: &Path, name: &Option<String>) -> Option<PathBuf> {
        self.file_name(dir, name).and_then(|s| rel(dir, &s).ok())
    }

    /// The name of the file in use: `name`, or its old Chinese name when `name` is one of the new defaults, is not
    /// in `dir` and the old one is. A name written as something else is used as written.
    pub fn file_name(&self, dir: &Path, name: &Option<String>) -> Option<String> {
        name.as_deref().map(|s| in_use(dir, s))
    }

    /// `watch` with the same fallback to old names for each entry.
    pub fn watch_paths(&self, dir: &Path) -> Vec<String> {
        self.watch.iter().map(|s| in_use(dir, s)).collect()
    }
}

/// `name`, or its old name when the new one is absent from `dir` and the old one is there.
fn in_use(dir: &Path, name: &str) -> String {
    if let (Some(old), Ok(new_p)) = (crate::names::old_of(name), rel(dir, name)) {
        if !new_p.exists() && rel(dir, old).is_ok_and(|p| p.exists()) {
            return old.to_string();
        }
    }
    name.to_string()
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
        assert_eq!(d.files.log.as_deref(), Some("log/patrol.md"));
        assert_eq!((d.files.decide.as_deref(), d.files.status.as_deref()), (Some("ASK.md"), Some("STATUS.md")));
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
        // Written by development builds only: read as nothing.
        assert_eq!(Config::parse(&json!({"models_confirmed": "ab12"})).unwrap(), d);
    }

    #[test]
    fn lessons_rules_default_and_parse() {
        let d = Config::default();
        assert_eq!(d.lessons, LessonRules { ask: true, uses: 3, days: 2, demote_days: 90 });
        assert_eq!(d.files.lessons.as_deref(), Some("LESSONS.md"));
        // `rapp host init` writes neither: left out is the default.
        let init: Value = serde_json::from_str(&Config::default_json()).unwrap();
        assert!(init.get("lessons").is_none() && init["files"].get("lessons").is_none(), "{init}");
        let c = Config::parse(&json!({"lessons": {"ask": false, "uses": 5, "days": 3, "demote_days": 30}, "files": {"lessons": "经验/条目.md"}})).unwrap();
        assert_eq!(c.lessons, LessonRules { ask: false, uses: 5, days: 3, demote_days: 30 });
        assert_eq!(c.files.lessons.as_deref(), Some("经验/条目.md"));
        let c = Config::parse(&json!({"lessons": {"days": 1}, "files": {"lessons": null}})).unwrap();
        assert_eq!((c.lessons.ask, c.lessons.uses, c.lessons.days, c.files.lessons), (true, 3, 1, None));
        for bad in [
            json!({"lessons": {"zq": 1}}),
            json!({"lessons": {"ask": 1}}),
            json!({"lessons": {"uses": 0}}),
            json!({"lessons": {"days": 101}}),
            json!({"lessons": {"demote_days": 3651}}),
            json!({"lessons": 3}),
            json!({"files": {"lessons": "../x.md"}}),
        ] {
            assert!(Config::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn maze_defaults_and_parse() {
        let d = Config::default();
        assert_eq!(d.maze.share, 30);
        assert_eq!((d.maze.nap.on, d.maze.nap.idle_minutes, d.maze.nap.max_minutes), (true, 20, 15));
        assert_eq!((d.maze.dream.start.to_string(), d.maze.dream.end.to_string(), d.maze.dream.adapt), ("22:00:00".into(), "10:00:00".into(), true));
        let init: Value = serde_json::from_str(&Config::default_json()).unwrap();
        assert!(init.get("maze").is_none(), "rapp host init writes no maze");
        let c = Config::parse(&json!({"maze": {"share": 0, "nap": {"on": false}, "dream": {"start": "23:30", "end": "07:00", "adapt": false}}})).unwrap();
        assert_eq!((c.maze.share, c.maze.nap.on, c.maze.nap.idle_minutes), (0, false, 20));
        assert_eq!(c.maze.dream.start.format("%H:%M").to_string(), "23:30");
        for share in MAZE_SHARES {
            assert_eq!(Config::parse(&json!({"maze": {"share": share}})).unwrap().maze.share, share);
        }
        for bad in [
            json!({"maze": {"share": 15}}), json!({"maze": {"share": 40}}), json!({"maze": {"zq": 1}}),
            json!({"maze": {"nap": {"idle_minutes": 0}}}), json!({"maze": {"nap": {"max_minutes": 61}}}),
            json!({"maze": {"dream": {"start": "25:00"}}}), json!({"maze": {"dream": {"start": "10:00", "end": "10:00"}}}),
            json!({"maze": 3}),
            json!({"maze": {"nap": {"zq": 1}}}), json!({"maze": {"dream": {"zq": 1}}}), json!({"maze": {"nap": {"on": 1}}}),
            json!({"maze": {"nap": {"idle_minutes": 4}}}), json!({"maze": {"nap": {"idle_minutes": 241}}}), json!({"maze": {"nap": {"max_minutes": 0}}}),
            json!({"maze": {"dream": {"start": "9:5x"}}}), json!({"maze": {"dream": {"end": 7}}}), json!({"maze": {"dream": {"adapt": "yes"}}}),
        ] {
            assert!(Config::parse(&bad).is_err(), "{bad}");
        }
        assert_eq!(Config::parse(&json!({"maze": {"share": 15}})).unwrap_err(), "maze.share 只能是 0、5、10、20、30");
    }

    /// `stuck_minutes` (reliability step 1 §6.1): how long one turn of the Host at work is before the owner is told; 0 is
    /// off. `rapp host init` writes none.
    #[test]
    fn stuck_minutes_defaults_to_ten() {
        assert_eq!(Config::default().stuck_minutes, 10);
        assert_eq!(Config::parse(&json!({})).unwrap().stuck_minutes, 10);
        assert_eq!(Config::parse(&json!({"stuck_minutes": 0})).unwrap().stuck_minutes, 0);
        assert_eq!(Config::parse(&json!({"stuck_minutes": 25})).unwrap().stuck_minutes, 25);
        for bad in [json!({"stuck_minutes": -1}), json!({"stuck_minutes": "10"}), json!({"stuck_minutes": 1441}), json!({"stuck_minutes": 2.5})] {
            assert_eq!(Config::parse(&bad).unwrap_err(), "stuck_minutes 要是 0 到 1440 的整数", "{bad}");
        }
        let init: Value = serde_json::from_str(&Config::default_json()).unwrap();
        assert!(init.get("stuck_minutes").is_none(), "{init}");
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
    fn defaults_are_english() {
        let c = Config::default();
        assert_eq!(c.files.decide.as_deref(), Some("ASK.md"));
        assert_eq!(c.files.status.as_deref(), Some("STATUS.md"));
        assert_eq!(c.files.log.as_deref(), Some("log/patrol.md"));
        let want = ["PATROL.md", "MISSION.md", "CORE.md", "SOUL.md", "CLAUDE.md", "AGENTS.md", ".claude/settings.json", ".claude/skills", ".agents/skills", "rapp-host.json"];
        assert_eq!(c.watch, want);
    }

    #[test]
    fn default_falls_back_to_old_file() {
        let t = tempfile::tempdir().unwrap();
        let cfg = Config::default();
        std::fs::write(t.path().join("等你定.md"), "x").unwrap();
        assert!(cfg.file(t.path(), &cfg.files.decide).unwrap().ends_with("等你定.md"));
        assert_eq!(cfg.file_name(t.path(), &cfg.files.decide).as_deref(), Some("等你定.md"));
        std::fs::write(t.path().join("ASK.md"), "x").unwrap();
        assert!(cfg.file(t.path(), &cfg.files.decide).unwrap().ends_with("ASK.md"));
        // The watch list falls back one by one.
        std::fs::write(t.path().join("巡检清单.md"), "x").unwrap();
        let w = cfg.watch_paths(t.path());
        assert_eq!((w[0].as_str(), w[1].as_str()), ("巡检清单.md", "MISSION.md"));
    }

    #[test]
    fn written_name_is_used_as_written() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("等你定.md"), "x").unwrap();
        std::fs::write(t.path().join("ASK.md"), "x").unwrap();
        let cfg = Config::parse(&json!({"files": {"decide": "等你定.md"}})).unwrap();
        assert!(cfg.file(t.path(), &cfg.files.decide).unwrap().ends_with("等你定.md"));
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
