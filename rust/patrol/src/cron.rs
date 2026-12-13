//! The Host's scheduled jobs (cron spec 2026-12-10): `cron.json` in the Host's directory, what a job is, who may change
//! what (§6, §10), when each is due (§4), and the records of runs and edits. Running them is the caller's: the Host
//! component sends the lines and runs the commands, `rapp host cron` only edits.
//!
//! What a run leaves (last, next, errors in a row) is kept in `.rapp-host/cron-state.json`, not in `cron.json`: the file's
//! `rev` moves only when what the jobs are changes, so a page holding it does not go stale because a job ran.

pub mod sched;

use crate::profile::tag;
use crate::store::{append_line, write_atomic, Store};
use sched::{at_instant, cron_after, hm, parse_every, Cron, Zone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

pub const FILE: &str = "cron.json";
pub const RUNS: &str = "log/cron-runs.jsonl";
pub const EDITS: &str = "log/cron-edits.jsonl";
/// In `.rapp-host/`.
const STATE: &str = "cron-state.json";
/// One edit at a time; not the patrol's lock, which a round holds while it asks for the terminals.
const LOCK: &str = "cron-lock";
/// Held while the runs are added to and pruned.
const RUNS_LOCK: &str = "cron-runs-lock";
const LOCK_WAIT: Duration = Duration::from_secs(3);

pub const ID_MAX: usize = 40;
pub const NAME_MAX: usize = 40;
/// A line sent to the Host: what rapp-term takes in one reply.
pub const MESSAGE_MAX: usize = 3000;
pub const COMMAND_MAX: usize = 2000;
/// A command's default limit, in seconds (§4); 0 is none.
pub const TIMEOUT_DEFAULT: u64 = 600;
pub const TIMEOUT_MAX: u64 = 86_400;
/// After 1, 2, 3, 4, 5 or more errors in a row, a job that repeats waits at least this long (§4).
pub const BACKOFF_MS: [i64; 5] = [30_000, 60_000, 300_000, 900_000, 3_600_000];
/// A failing command wakes the Host once an hour at most (§4).
pub const ALERT_EVERY_MS: i64 = 3_600_000;
/// With `skipMissed`, a time passed by more than this was missed.
pub const MISSED_GRACE_MS: i64 = 5 * 60_000;
/// Runs are kept 7 days, 200 a job (§4).
pub const KEEP_MS: i64 = 7 * 86_400_000;
pub const KEEP_PER_JOB: usize = 200;
/// What a command prints when there is nothing to say (§4).
pub const NO_REPLY: &str = "NO_REPLY";

/// Said when the Host would switch on, or add again, a job its owner stopped (§6).
pub const OWNER_STOPPED: &str = "这条任务是东家停掉的，你不能再打开或重加；要用就写进 ASK.md 问东家";
pub const ID_RULE: &str = "id 只能用小写字母开头，由小写字母、数字、- 和 _ 组成，最多 40 个字符";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Host,
    #[default]
    Owner,
}

impl Who {
    pub fn word(self) -> &'static str {
        match self {
            Who::Host => "Host",
            Who::Owner => "东家",
        }
    }
}

/// Whether a command job may run (§10): `ok` once its owner said so. Only what is written here for people to read;
/// what lets it run is the service's own record (the job's `command_sig` in its `local/`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Approval {
    Pending,
    Ok,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Schedule {
    /// Once: `2026-12-12T15:00` (this device's time) or with an offset.
    At { at: String },
    /// `10m`, `1h`, `1d`.
    Every { every: String },
    Cron {
        expr: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tz: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Payload {
    /// A line to the Host's own terminal.
    AgentTurn { message: String },
    /// A command in the Host's directory: `command` through the shell, or `argv` as it is.
    Command {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        argv: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        env: Option<BTreeMap<String, String>>,
    },
}

impl Payload {
    pub fn is_command(&self) -> bool {
        matches!(self, Payload::Command { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActiveHours {
    pub start: String,
    pub end: String,
}

impl ActiveHours {
    /// Whether `t` is within; a span past midnight (22:00–06:00) works.
    pub fn holds(&self, t: chrono::NaiveTime) -> bool {
        let (Ok(a), Ok(b)) = (hm(&self.start), hm(&self.end)) else { return true };
        let t = t.with_nanosecond_zero();
        if a <= b {
            a <= t && t < b
        } else {
            t >= a || t < b
        }
    }
}

trait NoNanos {
    fn with_nanosecond_zero(self) -> Self;
}

impl NoNanos for chrono::NaiveTime {
    fn with_nanosecond_zero(self) -> Self {
        use chrono::Timelike;
        self.with_second(0).and_then(|t| t.with_nanosecond(0)).unwrap_or(self)
    }
}

fn yes() -> bool {
    true
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub schedule: Schedule,
    pub payload: Payload,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_hours: Option<ActiveHours>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delete_after_run: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
    #[serde(default)]
    pub created_by: Who,
    #[serde(default)]
    pub updated_by: Who,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub created_at_ms: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub updated_at_ms: i64,
}

/// Whether `id` may name a job.
pub fn valid_id(id: &str) -> bool {
    id.len() <= ID_MAX
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn plain(s: &str) -> bool {
    !s.chars().any(char::is_control)
}

impl Job {
    /// A line to the Host, on `schedule`, by its owner.
    pub fn line(id: &str, name: &str, schedule: Schedule, message: &str) -> Job {
        Job {
            id: id.into(),
            name: name.into(),
            enabled: true,
            schedule,
            payload: Payload::AgentTurn { message: message.into() },
            active_hours: None,
            delete_after_run: None,
            timeout_seconds: None,
            created_by: Who::Owner,
            updated_by: Who::Owner,
            approval: None,
            created_at_ms: 0,
            updated_at_ms: 0,
        }
    }

    /// Why it is not a job; nothing of what it says is repeated but what a person must change.
    pub fn check(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!("{ID_RULE}：{}", self.id));
        }
        if self.name.chars().count() > NAME_MAX || !plain(&self.name) {
            return Err(format!("名字最多 {NAME_MAX} 个字，不能有控制字符"));
        }
        zone_of(&self.schedule)?;
        match &self.schedule {
            Schedule::At { at } => at_instant(at).map(|_| ())?,
            Schedule::Every { every } => parse_every(every).map(|_| ())?,
            Schedule::Cron { expr, .. } => Cron::parse(expr).map(|_| ())?,
        }
        match &self.payload {
            Payload::AgentTurn { message } => {
                if message.trim().is_empty() || message.len() > MESSAGE_MAX || !plain(message) {
                    return Err(format!("送的话要写，最多 {MESSAGE_MAX} 字节，不能换行"));
                }
            }
            Payload::Command { command, argv, cwd, env } => {
                match (command, argv) {
                    (Some(c), None) => {
                        if c.trim().is_empty() || c.len() > COMMAND_MAX || !plain(c) {
                            return Err(format!("命令要写，最多 {COMMAND_MAX} 字节，不能换行"));
                        }
                    }
                    (None, Some(a)) => {
                        if a.first().is_none_or(|p| p.is_empty()) || a.iter().any(|w| !plain(w)) || a.iter().map(String::len).sum::<usize>() > COMMAND_MAX {
                            return Err("argv 要是一串字，第一个是程序，不能有控制字符".into());
                        }
                    }
                    _ => return Err("跑命令的任务要写 command 或 argv，只写一个".into()),
                }
                if cwd.as_ref().is_some_and(|c| c.is_empty() || !plain(c)) {
                    return Err("cwd 要写目录，不能有控制字符".into());
                }
                for (k, v) in env.iter().flatten() {
                    let ok = k.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                    if !ok || v.contains('\0') {
                        return Err(format!("环境变量名只能用字母、数字和 _：{k}"));
                    }
                }
            }
        }
        if let Schedule::Cron { expr, .. } = &self.schedule {
            if Cron::parse(expr)?.next_after(chrono::Local::now().naive_local()).is_none() {
                return Err(format!("cron {expr} 永远不会到点"));
            }
        }
        if let Some(h) = &self.active_hours {
            let (a, b) = (hm(&h.start)?, hm(&h.end)?);
            if a == b {
                return Err("时段的开始和结束不能一样".into());
            }
        }
        if self.timeout_seconds.is_some_and(|t| t > TIMEOUT_MAX) {
            return Err(format!("超时最多 {TIMEOUT_MAX} 秒"));
        }
        Ok(())
    }

    /// Stopped by its owner: the Host may not switch it on (§6).
    pub fn owner_stopped(&self) -> bool {
        !self.enabled && self.updated_by == Who::Owner
    }

    /// What its owner approves when a command job is approved: its id and its command, whole (through the shell or
    /// as argv, where, with what in its environment, how long it may take), as the SHA-256 of that, in hex. None for a
    /// line.
    pub fn command_sig(&self) -> Option<String> {
        use sha2::{Digest, Sha256};
        let Payload::Command { command, argv, cwd, env } = &self.payload else { return None };
        let whole = json!({"v": 1, "id": self.id, "shell": command, "argv": argv, "cwd": cwd, "env": env, "timeout": self.timeout()});
        let sum = Sha256::digest(whole.to_string().as_bytes());
        Some(sum.iter().map(|b| format!("{b:02x}")).collect())
    }

    pub fn timeout(&self) -> u64 {
        self.timeout_seconds.unwrap_or(TIMEOUT_DEFAULT)
    }

    /// How its schedule reads (§7): 「每天 09:00」「工作日 10:00」「每 30 分钟」「12 月 12 日 15:00 一次」.
    pub fn when(&self) -> String {
        when(&self.schedule)
    }

    /// What it does, in a few words: 「送话：…」 or 「跑 `…`」.
    pub fn what(&self) -> String {
        match &self.payload {
            Payload::AgentTurn { message } => format!("送话：{}", crate::chars(message, 40)),
            Payload::Command { command: Some(c), .. } => format!("跑 `{}`", crate::chars(c, 80)),
            Payload::Command { argv: Some(a), .. } => format!("跑 `{}`", crate::chars(&a.join(" "), 80)),
            Payload::Command { .. } => "跑命令".into(),
        }
    }

    /// Whether it repeats: a missed time of one that does not is not made up later.
    pub fn repeats(&self) -> bool {
        !matches!(self.schedule, Schedule::At { .. })
    }
}

/// The zone of `s`'s times.
pub fn zone_of(s: &Schedule) -> Result<Zone, String> {
    match s {
        Schedule::Cron { tz, .. } => Zone::parse(tz.as_deref()),
        _ => Ok(Zone::Local),
    }
}

const WEEK: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

/// How `s` reads to a person.
pub fn when(s: &Schedule) -> String {
    match s {
        Schedule::Every { every } => match parse_every(every) {
            Ok(ms) if ms % 86_400_000 == 0 => match ms / 86_400_000 {
                1 => "每天一次".into(),
                n => format!("每 {n} 天"),
            },
            Ok(ms) if ms % 3_600_000 == 0 => format!("每 {} 小时", ms / 3_600_000),
            Ok(ms) => format!("每 {} 分钟", ms / 60_000),
            Err(_) => format!("每 {every}"),
        },
        Schedule::At { at } => match at_instant(at) {
            Ok(ms) => Zone::Local.wall(ms).format("%-m 月 %-d 日 %H:%M 一次").to_string(),
            Err(_) => format!("{at} 一次"),
        },
        Schedule::Cron { expr, tz } => {
            let zone = Zone::parse(tz.as_deref()).ok().and_then(|z| z.label()).map(|l| format!("（{l}）")).unwrap_or_default();
            cron_words(expr).map(|w| w + &zone).unwrap_or_else(|| format!("cron {expr}{zone}"))
        }
    }
}

/// A cron expression of one minute, some hours, every day of the month and every month, in words.
fn cron_words(expr: &str) -> Option<String> {
    let c = Cron::parse(expr).ok()?;
    let f: Vec<&str> = expr.split_whitespace().collect();
    if f[2] != "*" || f[3] != "*" {
        return None;
    }
    let (m, hours) = c.at_minute()?;
    if hours.is_empty() || hours.len() > 4 {
        return None;
    }
    let times = hours.iter().map(|h| format!("{h:02}:{m:02}")).collect::<Vec<_>>().join("、");
    let days: Vec<u32> = (0..7).filter(|d| c.dow & (1 << d) != 0).collect();
    let day = match days[..] {
        _ if days.len() == 7 => "每天".to_string(),
        [1, 2, 3, 4, 5] => "工作日".into(),
        [0, 6] => "周末".into(),
        _ => format!("每周{}", days.iter().map(|d| WEEK[*d as usize]).collect::<Vec<_>>().join("、")),
    };
    Some(format!("{day} {times}"))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CronFile {
    #[serde(default = "one")]
    pub version: u32,
    /// Times missed are not made up at all (§4); off: once, the same day.
    #[serde(default, skip_serializing_if = "is_false")]
    pub skip_missed: bool,
    #[serde(default)]
    pub jobs: Vec<Job>,
    /// The Host component's `say` last made into the job `say` (§7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say_migrated: Option<Value>,
    /// Jobs the owner stopped and the Host then removed: the Host may not add them again (§6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owner_stopped: Vec<String>,
    /// How many jobs the file had that fail their check (a bad id, a bad time, an id twice): left out, never acted on
    /// (written by hand; an id is a file's name in places).
    #[serde(skip)]
    pub ignored: usize,
}

fn one() -> u32 {
    1
}

impl Default for CronFile {
    fn default() -> Self {
        CronFile { version: 1, skip_missed: false, jobs: Vec::new(), say_migrated: None, owner_stopped: Vec::new(), ignored: 0 }
    }
}

/// What may change in a job; none: as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patch {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub schedule: Option<Schedule>,
    pub payload: Option<Payload>,
    pub active_hours: Option<Option<ActiveHours>>,
    pub delete_after_run: Option<bool>,
    pub timeout_seconds: Option<Option<u64>>,
}

impl CronFile {
    pub fn find(&self, id: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    fn index(&self, id: &str) -> Result<usize, String> {
        self.jobs.iter().position(|j| j.id == id).ok_or_else(|| format!("没有 id 是 {id} 的任务"))
    }

    /// Checks every job and that no id is there twice.
    pub fn check(&self) -> Result<(), String> {
        for (i, j) in self.jobs.iter().enumerate() {
            j.check().map_err(|e| format!("任务 {}：{e}", j.id))?;
            if self.jobs[..i].iter().any(|o| o.id == j.id) {
                return Err(format!("有两条任务的 id 都是 {}", j.id));
            }
        }
        Ok(())
    }

    /// Adds `job` for `who`: a command the Host adds waits for its owner (§10).
    pub fn add(&mut self, mut job: Job, who: Who, now_ms: i64) -> Result<(), String> {
        job.check()?;
        if self.find(&job.id).is_some() {
            return Err(format!("已经有一条 id 是 {} 的任务，要改就用 edit", job.id));
        }
        match who {
            Who::Host if self.owner_stopped.contains(&job.id) => return Err(OWNER_STOPPED.into()),
            Who::Host => {}
            Who::Owner => self.owner_stopped.retain(|i| *i != job.id),
        }
        (job.created_by, job.updated_by, job.created_at_ms, job.updated_at_ms) = (who, who, now_ms, now_ms);
        // Writing a job approves nothing, whoever writes it: only 批准 does (§10).
        job.approval = job.payload.is_command().then_some(Approval::Pending);
        self.jobs.push(job);
        Ok(())
    }

    /// Changes job `id` for `who`; the Host may not change one its owner stopped (§6). A command the Host writes or changes waits for its owner again; a change of time or of
    /// the switch alone does not (§10).
    pub fn edit(&mut self, id: &str, p: Patch, who: Who, now_ms: i64) -> Result<(), String> {
        let i = self.index(id)?;
        let old = self.jobs[i].clone();
        // Not even another name: a change by the Host would make it the Host's to switch on.
        if who == Who::Host && old.owner_stopped() {
            return Err(OWNER_STOPPED.into());
        }
        let mut j = old.clone();
        if let Some(v) = p.name {
            j.name = v;
        }
        if let Some(v) = p.enabled {
            j.enabled = v;
        }
        if let Some(v) = p.schedule {
            j.schedule = v;
        }
        if let Some(v) = p.payload {
            j.payload = v;
        }
        if let Some(v) = p.active_hours {
            j.active_hours = v;
        }
        if let Some(v) = p.delete_after_run {
            j.delete_after_run = Some(v);
        }
        if let Some(v) = p.timeout_seconds {
            j.timeout_seconds = v;
        }
        j.check()?;
        if j == old {
            return Ok(());
        }
        j.approval = approval_after(&old, &j);
        (j.updated_by, j.updated_at_ms) = (who, now_ms);
        self.jobs[i] = j;
        Ok(())
    }

    /// Removes job `id`. One its owner stopped, removed by the Host, may not come back from the Host (§6).
    pub fn remove(&mut self, id: &str, who: Who) -> Result<Job, String> {
        let i = self.index(id)?;
        let j = self.jobs.remove(i);
        if who == Who::Host && j.owner_stopped() && !self.owner_stopped.contains(&j.id) {
            self.owner_stopped.push(j.id.clone());
        }
        Ok(j)
    }

    /// The owner's list, whole (the settings page's 写入): what is new is added, what changed is changed, what is not
    /// there any more is removed, all as the owner's. The ids it changed, added or removed.
    pub fn put(&mut self, jobs: Vec<Job>, now_ms: i64) -> Result<Vec<String>, String> {
        let mut next = CronFile { jobs: Vec::new(), ..self.clone() };
        let mut touched = Vec::new();
        for mut j in jobs {
            match self.find(&j.id) {
                None => {
                    // As the owner adds it, whoever the page says made it.
                    j.approval = None;
                    next.add(j.clone(), Who::Owner, now_ms)?;
                    touched.push(j.id);
                }
                Some(old) => {
                    // What the page cannot change: who made it and when, and the approval, but as a change says.
                    (j.created_by, j.created_at_ms, j.updated_by, j.updated_at_ms, j.approval) =
                        (old.created_by, old.created_at_ms, old.updated_by, old.updated_at_ms, old.approval);
                    j.check().map_err(|e| format!("任务 {}：{e}", j.id))?;
                    if next.find(&j.id).is_some() {
                        return Err(format!("有两条任务的 id 都是 {}", j.id));
                    }
                    if j != *old {
                        j.approval = approval_after(old, &j);
                        (j.updated_by, j.updated_at_ms) = (Who::Owner, now_ms);
                        touched.push(j.id.clone());
                    }
                    next.jobs.push(j);
                }
            }
        }
        for old in &self.jobs {
            if next.find(&old.id).is_none() {
                touched.push(old.id.clone());
            }
        }
        *self = next;
        Ok(touched)
    }

    /// The owner approved command job `id` (§10): it runs from its next time on.
    pub fn approve(&mut self, id: &str) -> Result<&Job, String> {
        let i = self.index(id)?;
        let j = &mut self.jobs[i];
        if !j.payload.is_command() {
            return Err("送话的任务不用批准".into());
        }
        j.approval = Some(Approval::Ok);
        Ok(&self.jobs[i])
    }

    /// The owner said no (§10): stopped, as the owner's.
    pub fn reject(&mut self, id: &str, now_ms: i64) -> Result<(), String> {
        let i = self.index(id)?;
        let j = &mut self.jobs[i];
        (j.enabled, j.updated_by, j.updated_at_ms) = (false, Who::Owner, now_ms);
        if j.payload.is_command() {
            j.approval = Some(Approval::Rejected);
        }
        Ok(())
    }

    /// The Host component's `say` (§7) as the job `say`: made or changed when `say` is not what was made last time; stopped
    /// when `say` was taken away since. Whether the file changed.
    pub fn migrate_say(&mut self, say: Option<&Value>, now_ms: i64) -> Result<bool, String> {
        let cannot = |why: String| Err(format!("原来的定时送话没能变成定时任务（{why}），到 Host 设置里重新加一条"));
        match (say.filter(|s| !s.is_null()), self.say_migrated.clone()) {
            (Some(s), last) if last.as_ref() != Some(s) => {
                let (Some(every), Some(text)) = (s["every_minutes"].as_u64().filter(|n| *n >= 1), s["text"].as_str()) else {
                    return cannot("间隔或要说的话不对".into());
                };
                let schedule = Schedule::Every { every: format!("{every}m") };
                let job = Job { created_at_ms: now_ms, updated_at_ms: now_ms, ..Job::line("say", "定时送话", schedule, text) };
                if let Err(e) = job.check() {
                    return cannot(e);
                }
                match self.jobs.iter_mut().find(|j| j.id == "say") {
                    Some(j) => {
                        (j.schedule, j.payload, j.enabled, j.approval) = (job.schedule, job.payload, true, None);
                        (j.updated_by, j.updated_at_ms) = (Who::Owner, now_ms);
                    }
                    None => self.jobs.push(job),
                }
                self.owner_stopped.retain(|i| i != "say");
                self.say_migrated = Some(s.clone());
                Ok(true)
            }
            (None, Some(_)) => {
                if let Some(j) = self.jobs.iter_mut().find(|j| j.id == "say") {
                    (j.enabled, j.updated_by, j.updated_at_ms) = (false, Who::Owner, now_ms);
                }
                self.say_migrated = None;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// The approval of `new`, changed from `old`: a command written or changed waits for 批准, whoever wrote it, and so
/// does one said no to and switched on again; anything else keeps what it had. Only for people to read: what lets a
/// command run is the service's own record (§10).
fn approval_after(old: &Job, new: &Job) -> Option<Approval> {
    if !new.payload.is_command() {
        return None;
    }
    if old.payload != new.payload || (new.enabled && !old.enabled && old.approval == Some(Approval::Rejected)) {
        return Some(Approval::Pending);
    }
    old.approval
}

// ---- the file ----

/// `cron.json` of `dir` and its revision; none there: no jobs, and no revision.
pub fn load(dir: &Path) -> Result<(CronFile, Option<String>), String> {
    match std::fs::read(dir.join(FILE)) {
        Ok(b) => {
            let mut f: CronFile = serde_json::from_slice(&b).map_err(|e| format!("{FILE} 不对：{e}"))?;
            // What fails its check is left out before anything is done with it.
            let all = std::mem::take(&mut f.jobs);
            let n = all.len();
            for j in all {
                if j.check().is_ok() && f.find(&j.id).is_none() {
                    f.jobs.push(j);
                }
            }
            f.ignored = n - f.jobs.len();
            f.owner_stopped.retain(|id| valid_id(id));
            Ok((f, Some(tag(&b))))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((CronFile::default(), None)),
        Err(e) => Err(format!("{FILE} 读不了：{e}")),
    }
}

/// How `change` ended.
#[derive(Debug, PartialEq)]
pub enum Changed<R> {
    /// Written (or nothing to write); the revision now.
    Done { rev: Option<String>, out: R },
    /// The file is not at the revision given: nothing written; what it is now.
    Stale { rev: Option<String>, file: CronFile },
}

/// `f` on the file, under its lock, then the file checked and written when it changed. `rev`: only if the file is still at
/// that revision (`Some(None)`: only if there is none yet); none: whatever it is at.
pub fn change<R>(dir: &Path, rev: Option<Option<&str>>, f: impl FnOnce(&mut CronFile) -> Result<R, String>) -> Result<Changed<R>, String> {
    let _lock = Store::of(dir).lock_named(LOCK, LOCK_WAIT)?;
    let (mut file, now) = load(dir)?;
    if let Some(want) = rev {
        if want != now.as_deref() {
            return Ok(Changed::Stale { rev: now, file });
        }
    }
    let before = file.clone();
    let out = f(&mut file)?;
    if file == before {
        return Ok(Changed::Done { rev: now, out });
    }
    file.check()?;
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())? + "\n";
    write_atomic(&dir.join(FILE), text.as_bytes())?;
    Ok(Changed::Done { rev: Some(tag(text.as_bytes())), out })
}

// ---- what runs leave ----

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_at_ms: Option<i64>,
    /// `ok`, `error` or `skipped`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run_at_ms: Option<i64>,
    /// Errors in a row.
    #[serde(default)]
    pub errors: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_alert_at_ms: Option<i64>,
    /// `rapp host cron run` asked for one now.
    #[serde(default, skip_serializing_if = "is_false")]
    pub run_now: bool,
    /// The schedule the next time was worked out for: another one starts over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sig: Option<String>,
    /// A job that does not repeat has had its time.
    #[serde(default, skip_serializing_if = "is_false")]
    pub done: bool,
    /// Its line, decided and not yet sent: queued again after a restart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CronState {
    #[serde(default)]
    pub jobs: BTreeMap<String, JobState>,
}

pub fn load_state(dir: &Path) -> CronState {
    Store::of(dir).load(STATE).unwrap_or_default()
}

/// `f` on what runs left, under the lock; the jobs no file has any more are forgotten.
pub fn change_state<R>(dir: &Path, f: impl FnOnce(&mut CronState, &CronFile) -> R) -> Result<R, String> {
    let s = Store::of(dir);
    let _lock = s.lock_named(LOCK, LOCK_WAIT)?;
    let (file, _) = load(dir)?;
    let mut st = load_state(dir);
    let before = st.clone();
    let out = f(&mut st, &file);
    st.jobs.retain(|id, _| file.find(id).is_some());
    if st != before {
        s.save(STATE, &st)?;
    }
    Ok(out)
}

/// `rapp host cron run`: job `id` runs at the component's next look.
pub fn run_now(dir: &Path, id: &str) -> Result<(), String> {
    change_state(dir, |st, file| {
        if file.find(id).is_none() {
            return Err(format!("没有 id 是 {id} 的任务"));
        }
        st.jobs.entry(id.into()).or_default().run_now = true;
        Ok(())
    })?
}

/// What is to be done about one job at a look.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Send its line.
    Line { id: String, message: String },
    /// Run its command.
    Command { job: Box<Job> },
    /// Its time passed without it: why, for the record.
    Skip { id: String, why: String },
}

/// What a look decided: what to do, and the command jobs that wait for their owner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decided {
    pub acts: Vec<Act>,
    pub pending: Vec<Job>,
    /// Jobs that do not repeat and whose time went by without them: removed (`true`, `deleteAfterRun`) or stopped. One
    /// that ran is removed or stopped once its run ends.
    pub spent: Vec<(String, bool)>,
}

/// The first time of `job` after `now_ms`: `every` from now, `at` its own (passed or not).
fn first(job: &Job, now_ms: i64) -> Option<i64> {
    match &job.schedule {
        Schedule::Every { every } => parse_every(every).ok().map(|ms| now_ms + ms),
        Schedule::At { at } => at_instant(at).ok(),
        Schedule::Cron { expr, .. } => cron_after(&Cron::parse(expr).ok()?, zone_of(&job.schedule).ok()?, now_ms),
    }
}

/// The last time of `job` not after `now_ms`, given that `next` (not after it) is one.
fn last_slot(job: &Job, next: i64, now_ms: i64) -> i64 {
    let Schedule::Cron { expr, .. } = &job.schedule else { return next };
    let (Ok(c), Ok(z)) = (Cron::parse(expr), zone_of(&job.schedule)) else { return next };
    // From at most a day and a bit back: only whether it was today matters.
    let mut slot = next.max(now_ms - 26 * 3_600_000);
    if slot != next {
        match cron_after(&c, z, slot - 1) {
            Some(s) if s <= now_ms => slot = s,
            _ => return next,
        }
    }
    while let Some(s) = cron_after(&c, z, slot).filter(|s| *s <= now_ms) {
        slot = s;
    }
    slot
}

/// What is due at `now_ms` (§2.2, §4): each job that is on and approved, at most one time each however many were missed;
/// a time missed on an earlier day is skipped (or any passed by more than `MISSED_GRACE_MS`, with `skipMissed`), as is
/// one outside the job's hours. `approved`: whether a command job's owner said yes; `queued`: this job is still at it (a
/// line of it waits to be sent, its command runs): a time that comes meanwhile is that one; `free`: how many commands
/// may start now. `st` is moved on for what is decided.
pub fn decide(file: &CronFile, st: &mut CronState, now_ms: i64, approved: &dyn Fn(&Job) -> bool, queued: &dyn Fn(&str) -> bool, mut free: usize) -> Decided {
    let mut d = Decided::default();
    // One switched off starts over when it is on again: from then, nothing made up.
    for job in file.jobs.iter().filter(|j| !j.enabled) {
        if let Some(s) = st.jobs.get_mut(&job.id) {
            (s.next_run_at_ms, s.sig, s.run_now) = (None, None, false);
        }
    }
    for job in file.jobs.iter().filter(|j| j.enabled) {
        let cmd = job.payload.is_command();
        if cmd && job.approval == Some(Approval::Rejected) {
            continue;
        }
        let s = st.jobs.entry(job.id.clone()).or_default();
        if cmd && !approved(job) {
            // From its next time once approved, not from one it waited through.
            (s.next_run_at_ms, s.sig, s.run_now) = (None, None, false);
            d.pending.push(job.clone());
            continue;
        }
        let sig = serde_json::to_string(&job.schedule).unwrap_or_default();
        if s.sig.as_deref() != Some(sig.as_str()) {
            (s.sig, s.next_run_at_ms, s.done) = (Some(sig), None, false);
        }
        let busy = cmd && free == 0;
        let held = queued(&job.id);
        if s.run_now && held && !cmd {
            // The line asked for is the one still waiting.
            s.run_now = false;
        } else if s.run_now && !held && !busy {
            s.run_now = false;
            d.acts.push(act_of(job, s));
            free -= usize::from(cmd);
            continue;
        }
        if s.done {
            continue;
        }
        let Some(next) = s.next_run_at_ms.or_else(|| first(job, now_ms)) else { continue };
        s.next_run_at_ms = Some(next);
        if now_ms < next || busy {
            continue;
        }
        let slot = last_slot(job, next, now_ms);
        let zone = zone_of(&job.schedule).unwrap_or(Zone::Local);
        let outcome = if !matches!(job.schedule, Schedule::Every { .. }) && zone.wall(slot).date() != zone.wall(now_ms).date() {
            Outcome::Skip("错过了，过了当天不补")
        } else if file.skip_missed && now_ms - slot > MISSED_GRACE_MS {
            Outcome::Skip("错过了（设了错过不补）")
        } else if job.active_hours.as_ref().is_some_and(|h| !h.holds(zone.wall(now_ms).time())) {
            Outcome::Skip("不在时段里")
        } else if held {
            // Its last line still waits for the Host, or its command still runs: this time is that one.
            Outcome::Merged
        } else {
            Outcome::Run
        };
        // The next time, from now: those missed are not counted.
        match &job.schedule {
            Schedule::At { .. } => {
                (s.next_run_at_ms, s.done) = (None, true);
                if !matches!(outcome, Outcome::Run) {
                    d.spent.push((job.id.clone(), job.delete_after_run.unwrap_or(true)));
                }
            }
            Schedule::Every { every } => s.next_run_at_ms = parse_every(every).ok().map(|ms| now_ms + ms),
            Schedule::Cron { .. } => s.next_run_at_ms = first(job, now_ms),
        }
        match outcome {
            Outcome::Merged => {}
            Outcome::Skip(w) => {
                s.last_run_status = Some("skipped".into());
                d.acts.push(Act::Skip { id: job.id.clone(), why: w.into() });
            }
            Outcome::Run => {
                d.acts.push(act_of(job, s));
                free -= usize::from(cmd);
            }
        }
    }
    d
}

enum Outcome {
    Run,
    Skip(&'static str),
    Merged,
}

/// What to do about `job` now; a line is kept in `s` until it went.
fn act_of(job: &Job, s: &mut JobState) -> Act {
    match &job.payload {
        Payload::AgentTurn { message } => {
            s.queued = Some(message.clone());
            Act::Line { id: job.id.clone(), message: message.clone() }
        }
        Payload::Command { .. } => Act::Command { job: Box::new(job.clone()) },
    }
}

/// How a run of job `id` ended at `ended_ms` (`ok` or not), into what runs left: a job that repeats waits longer after
/// errors in a row (§4). Whether the Host is to be woken for it (an error, at most once an hour).
pub fn ran(st: &mut CronState, job: &Job, ok: bool, ended_ms: i64) -> bool {
    let s = st.jobs.entry(job.id.clone()).or_default();
    (s.last_run_at_ms, s.last_run_status, s.queued) = (Some(ended_ms), Some(if ok { "ok" } else { "error" }.into()), None);
    if ok {
        s.errors = 0;
        return false;
    }
    s.errors = s.errors.saturating_add(1);
    if job.repeats() {
        let wait = BACKOFF_MS[(s.errors as usize).min(BACKOFF_MS.len()) - 1];
        s.next_run_at_ms = Some(s.next_run_at_ms.unwrap_or(0).max(ended_ms + wait));
    }
    let alert = s.last_alert_at_ms.is_none_or(|t| ended_ms - t >= ALERT_EVERY_MS || ended_ms < t);
    if alert {
        s.last_alert_at_ms = Some(ended_ms);
    }
    alert
}

// ---- records ----

/// One run, in `log/cron-runs.jsonl`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunLine {
    pub job_id: String,
    /// `ok`, `error` or `skipped`.
    pub status: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// `line` added to the runs, and those older than 7 days, or past 200 of one job, dropped.
pub fn record_run(dir: &Path, line: &RunLine) -> Result<(), String> {
    // Two commands ending at once each add their line.
    let _lock = Store::of(dir).lock_named(RUNS_LOCK, LOCK_WAIT)?;
    let path = dir.join(RUNS);
    append_line(&path, &serde_json::to_string(line).map_err(|e| e.to_string())?)?;
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut per: BTreeMap<String, usize> = BTreeMap::new();
    let mut keep: Vec<&str> = Vec::new();
    for l in all.iter().rev() {
        let Ok(r) = serde_json::from_str::<RunLine>(l) else { continue };
        let n = per.entry(r.job_id.clone()).or_default();
        if line.ended_at_ms - r.ended_at_ms > KEEP_MS || *n >= KEEP_PER_JOB {
            continue;
        }
        *n += 1;
        keep.push(l);
    }
    if keep.len() != all.len() {
        keep.reverse();
        write_atomic(&path, (keep.join("\n") + "\n").as_bytes())?;
    }
    Ok(())
}

/// The runs of job `id` (all with none), newest first, at most `limit`.
pub fn runs(dir: &Path, id: Option<&str>, limit: usize) -> Vec<RunLine> {
    let text = std::fs::read_to_string(dir.join(RUNS)).unwrap_or_default();
    let mut out: Vec<RunLine> = text.lines().filter_map(|l| serde_json::from_str::<RunLine>(l).ok()).filter(|r| id.is_none_or(|i| r.job_id == i)).collect();
    out.reverse();
    out.truncate(limit);
    out
}

/// Who did what to which job, in `log/cron-edits.jsonl` (§6).
pub fn record_edit(dir: &Path, who: Who, act: &str, job: &str, when: &str, now_ms: i64) -> Result<(), String> {
    record_edit_from(dir, who, act, job, when, now_ms, None)
}

/// [`record_edit`], with `from`: where it was done (an approval: this machine's app, or the device it came from and the
/// screen it was pressed on).
pub fn record_edit_from(dir: &Path, who: Who, act: &str, job: &str, when: &str, now_ms: i64, from: Option<&Value>) -> Result<(), String> {
    let mut line = json!({"atMs": now_ms, "by": who, "act": act, "jobId": job, "when": when});
    if let Some(f) = from {
        line["from"] = f.clone();
    }
    append_line(&dir.join(EDITS), &line.to_string())
}

/// Each job with what runs left (as `state`), approval as `approved` says, and how it reads: what lists and pages show.
pub fn view(file: &CronFile, st: &CronState, approved: &dyn Fn(&Job) -> bool) -> Vec<Value> {
    file.jobs
        .iter()
        .map(|j| {
            let mut v = serde_json::to_value(j).unwrap_or_default();
            let s = st.jobs.get(&j.id).cloned().unwrap_or_default();
            v["state"] = json!({
                "lastRunAtMs": s.last_run_at_ms, "lastRunStatus": s.last_run_status,
                "nextRunAtMs": if j.enabled && !s.done { s.next_run_at_ms } else { None },
            });
            if j.payload.is_command() {
                v["approval"] = json!(match (j.approval, approved(j)) {
                    (Some(Approval::Rejected), _) => Approval::Rejected,
                    (_, true) => Approval::Ok,
                    _ => Approval::Pending,
                });
            }
            v["when"] = json!(j.when());
            v["what"] = json!(j.what());
            v
        })
        .collect()
}

#[cfg(test)]
mod tests;
