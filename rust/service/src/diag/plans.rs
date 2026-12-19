//! What the AI tool wrote (resource-diag spec §6), what a person may do with it (§7) and the record of it (§9). Plain
//! functions on directories: the data root, the Host's directory and the service's approvals; the tests use temporary
//! ones.

use crate::host::settings::Said;
use rapp_patrol::cron::{self, CronFile, Patch, Who};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The largest `plans.json` read.
pub const PLANS_BYTES: u64 = 256 * 1024;
/// The largest `run.json` read.
pub const META_BYTES: u64 = 64 * 1024;
/// The most characters of a run number that is not one kept in a record.
pub const RUN_CLIP: usize = 40;
/// The plans taken, at most.
pub const PLANS_MAX: usize = 8;
/// The jobs one plan may pause.
pub const JOBS_MAX: usize = 20;
/// The records `log` gives.
pub const LOG_MAX: usize = 100;
/// The one kind rApp carries out.
pub const PAUSE: &str = "pause_host_cron";
pub const ADVICE: &str = "advice";

pub const CHANGED: &str = "方案刚改过，再看一眼";
pub const DONE: &str = "这个方案已经执行过";
pub const NO_HOST: &str = "这台电脑没有 Host，没有定时任务可停";
pub const ADVICE_ONLY: &str = "这是建议，rApp 不会替你做";
pub const NOT_OURS: &str = "rApp 不会做这一类";
pub const ALL_STOPPED: &str = "这几条都已经停着了";
pub const BAD_RUN: &str = "诊断编号不对";

/// The words above with their codes (i18n spec §2.3).
fn said(text: &'static str) -> Said {
    let code = match text {
        CHANGED => "diag_changed",
        DONE => "diag_done",
        NO_HOST => "diag_no_host",
        ADVICE_ONLY => "diag_advice_only",
        NOT_OURS => "diag_not_ours",
        ALL_STOPPED => "diag_all_stopped",
        BAD_RUN => "diag_bad_run",
        _ => return Said::from(text),
    };
    Said::coded(code, json!({}), text)
}

/// 「Host 没有这条定时任务：a、b」.
fn no_jobs(ids: &[&str]) -> Said {
    let list = ids.join("、");
    Said::coded("diag_no_jobs", json!({"jobs": list}), format!("Host 没有这条定时任务：{list}"))
}

/// 「没有这次诊断：<run>」.
fn no_run(run: &str) -> Said {
    Said::coded("diag_no_run", json!({"run": run}), format!("没有这次诊断：{run}"))
}

/// One plan as `show` gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// From 1, in the file's order (plans without a title are not counted).
    pub n: u64,
    pub title: String,
    pub why: String,
    pub effect: String,
    /// `pause_host_cron` or `advice`.
    pub kind: String,
    pub jobs: Vec<String>,
    pub steps: String,
    pub runnable: bool,
    /// Only for one that can run.
    pub sig: Option<String>,
    /// Sent as `note` with `note_code` / `note_args`.
    pub note: Option<Said>,
    /// The jobs of a pause, as the Host has them now: `{id, name, when, on}`.
    pub detail: Vec<Value>,
}

impl Plan {
    pub fn json(&self) -> Value {
        let mut v = json!({"n": self.n, "title": self.title, "why": self.why, "effect": self.effect, "kind": self.kind, "runnable": self.runnable});
        if self.kind == PAUSE {
            (v["jobs"], v["detail"]) = (json!(self.jobs), json!(self.detail));
        } else {
            v["steps"] = json!(self.steps);
        }
        if let Some(s) = &self.sig {
            v["sig"] = json!(s);
        }
        if let Some(n) = &self.note {
            n.put(&mut v, "note");
        }
        v
    }
}

/// Plan `n` of run `run`, a pause of `jobs`: the first 16 hex digits of their SHA-256.
pub fn sig(run: &str, n: u64, kind: &str, jobs: &[String]) -> String {
    let sum = Sha256::digest(format!("{run}\n{n}\n{kind}\n{}", jobs.join(",")).as_bytes());
    sum.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `v` as text, trimmed, at most `max` characters.
fn clip(v: &Value, max: usize) -> String {
    v.as_str().map(|s| s.trim().chars().take(max).collect()).unwrap_or_default()
}

/// The Host's jobs as they are: None without a Host directory.
pub type Jobs = Option<Result<CronFile, String>>;

/// The Host's jobs in `host` (None, or one that is not a directory: no Host).
pub fn jobs_of(host: Option<&Path>) -> Jobs {
    let dir = host.filter(|d| d.is_dir())?;
    Some(cron::load(dir).map(|(f, _)| f))
}

/// `plans.json` (its bytes) of run `run`, checked against the Host's jobs: the summary and the plans, or why it cannot be
/// read.
pub fn parse(run: &str, bytes: &[u8], jobs: &Jobs) -> Result<(String, Vec<Plan>), Said> {
    if bytes.len() as u64 > PLANS_BYTES {
        return Err(too_big("plans.json", PLANS_BYTES));
    }
    let bad = |e: serde_json::Error| Said::coded("diag_plans_bad_json", json!({"error": e.to_string()}), format!("plans.json 不是合法的 JSON：{e}"));
    let v: Value = serde_json::from_slice(bytes).map_err(bad)?;
    let list = v["plans"].as_array().ok_or_else(|| Said::coded("diag_plans_no_list", json!({}), "plans.json 里没有 plans 列表"))?;
    let mut plans = Vec::new();
    for p in list.iter().take(PLANS_MAX) {
        let title = clip(&p["title"], 80);
        if title.is_empty() {
            continue;
        }
        let n = plans.len() as u64 + 1;
        let mut plan = Plan { n, title, why: clip(&p["why"], 600), effect: clip(&p["effect"], 600), ..Plan::default() };
        match p["kind"].as_str() {
            Some(PAUSE) => {
                plan.kind = PAUSE.into();
                pause_plan(&mut plan, run, &p["jobs"], jobs);
            }
            k => {
                plan.kind = ADVICE.into();
                plan.steps = clip(&p["steps"], 600);
                if k != Some(ADVICE) {
                    plan.note = Some(said(NOT_OURS));
                }
            }
        }
        plans.push(plan);
    }
    Ok((clip(&v["summary"], 300), plans))
}

/// A pause: its jobs checked against the Host's; runnable, with its `sig`, when every one is there and one at least is on.
fn pause_plan(plan: &mut Plan, run: &str, given: &Value, jobs: &Jobs) {
    let ids: Vec<String> = given.as_array().into_iter().flatten().map(|j| j.as_str().unwrap_or("").to_string()).collect();
    plan.jobs = ids.iter().take(JOBS_MAX).cloned().collect();
    let why = if ids.is_empty() || ids.len() > JOBS_MAX || !given.is_array() {
        Some(Said::coded("diag_jobs_count", json!({"max": JOBS_MAX}), format!("要停的任务要写 1 到 {JOBS_MAX} 个 id")))
    } else if let Some(bad) = ids.iter().find(|i| !cron::valid_id(i)) {
        Some(Said::coded("diag_bad_job_id", json!({"id": format!("{bad:?}")}), format!("任务 id 不对：{bad:?}")))
    } else {
        match jobs {
            None => Some(said(NO_HOST)),
            Some(Err(e)) => Some(Said::coded("diag_jobs_unreadable", json!({"error": e}), format!("读不了 Host 的定时任务：{e}"))),
            Some(Ok(file)) => {
                let missing: Vec<&str> = ids.iter().filter(|i| file.find(i).is_none()).map(String::as_str).collect();
                plan.detail = ids
                    .iter()
                    .filter_map(|i| file.find(i))
                    .map(|j| json!({"id": j.id, "name": j.name, "when": j.when(), "on": j.enabled}))
                    .collect();
                let off: Vec<&str> = ids.iter().filter(|i| file.find(i).is_some_and(|j| !j.enabled)).map(String::as_str).collect();
                if !missing.is_empty() {
                    Some(no_jobs(&missing))
                } else if off.len() == ids.len() {
                    Some(said(ALL_STOPPED))
                } else {
                    if !off.is_empty() {
                        let list = off.join("、");
                        plan.note = Some(Said::coded("diag_skip_stopped", json!({"jobs": list}), format!("已经停着的会跳过：{list}")));
                    }
                    None
                }
            }
        }
    };
    match why {
        Some(w) => plan.note = Some(w),
        None => {
            plan.runnable = true;
            plan.sig = Some(sig(run, plan.n, PAUSE, &plan.jobs));
        }
    }
}

/// The bytes of `path` when it is a plain file (not a link, a pipe or a folder) of at most `max` bytes; None when there
/// is nothing there. A named pipe put there must not hold up a reader (`apply` holds its lock while it reads).
pub fn read_plain(path: &Path, max: u64) -> Result<Option<Vec<u8>>, Said> {
    use std::io::Read;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let unreadable = |e: std::io::Error| Said::coded("diag_file_unreadable", json!({"file": name, "error": e.to_string()}), format!("{name} 读不了：{e}"));
    let not_plain = || Said::coded("diag_not_plain", json!({"file": name}), format!("{name} 不是普通文件"));
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(unreadable(e)),
        Ok(m) if !m.file_type().is_file() => return Err(not_plain()),
        Ok(m) if m.len() > max => return Err(too_big(&name, max)),
        Ok(_) => {}
    }
    let mut open = std::fs::OpenOptions::new();
    open.read(true);
    // Swapped for a pipe or a link since: not followed, not waited on.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut open, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let f = open.open(path).map_err(unreadable)?;
    if !f.metadata().map_err(unreadable)?.is_file() {
        return Err(not_plain());
    }
    let mut bytes = Vec::new();
    f.take(max + 1).read_to_end(&mut bytes).map_err(unreadable)?;
    if bytes.len() as u64 > max {
        return Err(too_big(&name, max));
    }
    Ok(Some(bytes))
}

/// 「<name> 太大了（超过 N KB）」.
fn too_big(name: &str, max: u64) -> Said {
    Said::coded("diag_file_too_big", json!({"file": name, "kb": max / 1024}), format!("{name} 太大了（超过 {} KB）", max / 1024))
}

// ---- runs ----

/// Whether `s` names a run: `YYYYMMDD-HHMMSS`, maybe `-2`…
pub fn valid_run(s: &str) -> bool {
    let digits = |t: &str, n: std::ops::RangeInclusive<usize>| n.contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit());
    match s.split('-').collect::<Vec<_>>().as_slice() {
        [d, t] => digits(d, 8..=8) && digits(t, 6..=6),
        [d, t, k] => digits(d, 8..=8) && digits(t, 6..=6) && digits(k, 1..=3),
        _ => false,
    }
}

/// The runs in `diag`, oldest first.
pub fn runs(diag: &Path) -> Vec<String> {
    let mut all: Vec<String> =
        std::fs::read_dir(diag).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| valid_run(n)).collect();
    let key = |r: &String| (r[..15].to_string(), r.get(16..).and_then(|m| m.parse::<u32>().ok()).unwrap_or(1));
    all.sort_by_key(key);
    all
}

/// What `show` answers for run `run` (the newest without one) in `root`'s `diag/`.
pub fn show_at(root: &Path, host: Option<&Path>, run: Option<&str>) -> Result<Value, Said> {
    let diag = root.join(super::DIR);
    let run = match run.filter(|r| !r.is_empty()) {
        Some(r) if !valid_run(r) => return Err(said(BAD_RUN)),
        Some(r) if !diag.join(r).is_dir() => return Err(no_run(r)),
        Some(r) => r.to_string(),
        None => match runs(&diag).pop() {
            Some(r) => r,
            None => return Ok(json!({"ok": true, "state": "none", "plans": []})),
        },
    };
    let dir = diag.join(&run);
    let meta: Value =
        read_plain(&dir.join(super::RUN_FILE), META_BYTES).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let name = super::term_name(&run);
    let mut v = json!({"ok": true, "run": run, "at": meta["at"], "tool": meta["tool"], "term": meta["term"], "name": name, "dir": dir, "plans": []});
    match read_plans(&dir, &run, &jobs_of(host)) {
        Ok(None) => v["state"] = json!("waiting"),
        Err(why) => {
            v["state"] = json!("bad");
            why.put(&mut v, "why");
        }
        Ok(Some((summary, plans))) => {
            let done = done_of(root, &run);
            let list: Vec<Value> = plans
                .iter()
                .map(|p| {
                    let mut j = p.json();
                    if let Some(ts) = done.iter().find(|(n, _)| *n == p.n).map(|(_, ts)| ts) {
                        j["done"] = json!(ts);
                    }
                    j
                })
                .collect();
            (v["state"], v["summary"], v["plans"]) = (json!("ready"), json!(summary), json!(list));
        }
    }
    Ok(v)
}

/// The plans of the run in `dir`; none yet without a `plans.json`.
fn read_plans(dir: &Path, run: &str, jobs: &Jobs) -> Result<Option<(String, Vec<Plan>)>, Said> {
    match read_plain(&dir.join(super::PLANS_FILE), PLANS_BYTES)? {
        None => Ok(None),
        Some(bytes) => parse(run, &bytes, jobs).map(Some),
    }
}

// ---- the record ----

/// `<root>/local/diag-log.jsonl`: the service's own, out of the Host's reach.
pub fn log_path(root: &Path) -> PathBuf {
    rapp_net::config::local(root).join(super::LOG_FILE)
}

/// Every record, oldest first.
fn records(root: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(log_path(root)).unwrap_or_default();
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(Value::is_object).collect()
}

/// The records, newest first, at most [`LOG_MAX`].
pub fn log_at(root: &Path) -> Vec<Value> {
    let mut all = records(root);
    all.reverse();
    all.truncate(LOG_MAX);
    all
}

/// The plans of `run` carried out, with the time of it (the newest first).
fn done_of(root: &Path, run: &str) -> Vec<(u64, Value)> {
    let mut all: Vec<(u64, Value)> =
        records(root).into_iter().filter(|r| r["run"] == run && r["ok"] == true).filter_map(|r| Some((r["plan"].as_u64()?, r["ts"].clone()))).collect();
    all.reverse();
    all
}

fn append(root: &Path, line: &Value) -> Result<(), String> {
    let path = log_path(root);
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    let mut open = std::fs::OpenOptions::new();
    open.append(true).create(true);
    #[cfg(unix)]
    {
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    }
    let dir = path.parent().ok_or("no dir")?;
    make.create(dir).map_err(|e| e.to_string())?;
    open.open(&path).and_then(|mut f| f.write_all(format!("{line}\n").as_bytes())).map_err(|e| e.to_string())
}

// ---- apply ----

/// One `apply` at a time: two of the same plan must not both find it not done yet.
static APPLYING: Mutex<()> = Mutex::new(());

/// What `apply` is asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub run: String,
    pub plan: u64,
    pub sig: String,
}

/// Carries out plan `ask.plan` of run `ask.run` (§7) for `by` at `now_ms`, and records it, done or not: `{ok, record}`, or
/// `{ok: false, error, record}`. A run number that is not one is kept cut to [`RUN_CLIP`] characters. `host`: the Host's directory; `approved`: the service's approvals of command jobs.
pub fn apply_at(root: &Path, host: Option<&Path>, approved: Option<&Path>, ask: &Ask, by: Value, now_ms: i64) -> Value {
    let _one = APPLYING.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = json!({
        "ts": now_ms, "run": ask.run.chars().take(RUN_CLIP).collect::<String>(), "plan": ask.plan, "title": "", "kind": "", "jobs": [], "paused": [], "skipped": [], "ok": false, "by": by,
    });
    let done = carry_out(root, host, approved, ask, &mut rec, now_ms);
    match done {
        Ok(Paused { paused, skipped, warning }) => {
            (rec["ok"], rec["paused"], rec["skipped"]) = (json!(true), json!(paused), json!(skipped));
            if let Some(w) = warning {
                rec["warning"] = json!(w);
            }
        }
        // Kept with its code: `log` shows it again later, in the language of whoever looks then.
        Err(e) => e.put(&mut rec, "error"),
    }
    let kept = append(root, &rec);
    let mut out = match rec["ok"] == true {
        true => json!({"ok": true, "record": rec}),
        false => json!({"ok": false, "error": rec["error"], "record": rec}),
    };
    if rec.get("error_code").is_some() {
        (out["code"], out["args"]) = (rec["error_code"].clone(), rec["error_args"].clone());
    }
    let warnings: Vec<String> =
        rec["warning"].as_str().map(String::from).into_iter().chain(kept.err().map(|e| format!("执行记录没写进去：{e}"))).collect();
    if !warnings.is_empty() {
        out["warning"] = json!(warnings.join("；"));
    }
    out
}

/// The checks, then the pause: what was paused and what was off already.
fn carry_out(root: &Path, host: Option<&Path>, approved: Option<&Path>, ask: &Ask, rec: &mut Value, now_ms: i64) -> Result<Paused, Said> {
    if !valid_run(&ask.run) {
        return Err(said(BAD_RUN));
    }
    let dir = root.join(super::DIR).join(&ask.run);
    if !dir.is_dir() {
        return Err(no_run(&ask.run));
    }
    let jobs = jobs_of(host);
    let not_yet = || Said::coded("diag_plans_not_written", json!({}), "方案还没写好");
    let (_, plans) = read_plans(&dir, &ask.run, &jobs)?.ok_or_else(not_yet)?;
    let no_plan = || Said::coded("diag_no_plan", json!({"n": ask.plan}), format!("没有第 {} 个方案", ask.plan));
    let plan = plans.iter().find(|p| p.n == ask.plan).ok_or_else(no_plan)?;
    (rec["title"], rec["kind"], rec["jobs"]) = (json!(plan.title), json!(plan.kind), json!(plan.jobs));
    if plan.kind != PAUSE {
        return Err(said(ADVICE_ONLY));
    }
    if done_of(root, &ask.run).iter().any(|(n, _)| *n == plan.n) {
        return Err(said(DONE));
    }
    if !plan.runnable {
        return Err(plan.note.clone().unwrap_or_else(|| Said::coded("diag_cannot_run", json!({}), "这个方案不能执行")));
    }
    if plan.sig.as_deref() != Some(ask.sig.as_str()) {
        return Err(said(CHANGED));
    }
    let host = host.filter(|d| d.is_dir()).ok_or_else(|| said(NO_HOST))?;
    pause(host, approved, &plan.jobs, now_ms)
}

/// What a pause did: the jobs switched off, those off already, and what went wrong once `cron.json` was written (the note
/// in `log/cron-edits.jsonl`): the pause stands, so it is done all the same.
#[derive(Debug, Default, PartialEq)]
pub struct Paused {
    pub paused: Vec<String>,
    pub skipped: Vec<String>,
    pub warning: Option<String>,
}

/// Every one of `ids` checked first, then those on switched off in one write of `cron.json`, as the owner's (cron spec §6:
/// the Host may not switch them on again), each noted in `log/cron-edits.jsonl`. Those off already are left as they are.
pub fn pause(host: &Path, approved: Option<&Path>, ids: &[String], now_ms: i64) -> Result<Paused, Said> {
    let (mut paused, mut skipped) = (Vec::new(), Vec::new());
    // The job gone since the plan was read: said with its code once out of `change`, which takes plain words.
    let mut gone_id = None;
    let changed = cron::change(host, None, |f| {
        if let Some(gone) = ids.iter().find(|i| f.find(i).is_none()) {
            gone_id = Some(gone.clone());
            return Err(no_jobs(&[gone.as_str()]).say);
        }
        for id in ids {
            match f.find(id).is_some_and(|j| j.enabled) {
                true => {
                    f.edit(id, Patch { enabled: Some(false), ..Patch::default() }, Who::Owner, now_ms)?;
                    paused.push(id.clone());
                }
                false => skipped.push(id.clone()),
            }
        }
        // As the owner's stop on the settings page: an approval of a command goes with it.
        crate::host::cron::settle(host, approved, f, now_ms)?;
        Ok(f.clone())
    })
    .map_err(|e| match &gone_id {
        Some(gone) => no_jobs(&[gone.as_str()]),
        None => Said::from(e),
    })?;
    let file = match changed {
        cron::Changed::Done { out, .. } => out,
        cron::Changed::Stale { .. } => return Err(Said::coded("diag_cron_changed", json!({}), "cron.json 刚被改过，再试一次")),
    };
    let mut warning = None;
    for id in &paused {
        let when = file.find(id).map(|j| j.when()).unwrap_or_default();
        if let Err(e) = cron::record_edit(host, Who::Owner, "disable", id, &when, now_ms) {
            warning.get_or_insert(format!("已经暂停了，但 Host 的改动记录没写进去：{e}"));
        }
    }
    Ok(Paused { paused, skipped, warning })
}
