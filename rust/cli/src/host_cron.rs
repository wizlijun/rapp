//! `rapp host cron …` (cron spec 2026-12-10 §6): the Host's own scheduled jobs. Whoever runs it is the Host: only the
//! app edits as the owner. The file is `rapp-patrol`'s; the Host component runs the jobs; what the Host adds, changes or
//! removes goes to its owner as one `info` (`host-cron-<id>`) and into `log/cron-edits.jsonl`.

use crate::ipc::{self, Gone};
use crate::out::Out;
use rapp_patrol::cron::sched::at_given;
use rapp_patrol::cron::{self, ActiveHours, Approval, Changed, Job, Patch, Payload, Schedule, Who};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

const CALL: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Default)]
pub struct Args {
    pub id: Option<String>,
    pub name: Option<String>,
    pub at: Option<String>,
    pub every: Option<String>,
    pub cron: Option<String>,
    pub tz: Option<String>,
    pub message: Option<String>,
    pub command: Option<String>,
    pub argv: Option<Vec<String>>,
    pub cwd: Option<String>,
    pub env: Option<BTreeMap<String, String>>,
    pub active_start: Option<String>,
    pub active_end: Option<String>,
    pub no_active_hours: bool,
    pub timeout: Option<u64>,
    pub delete_after_run: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub enum Cmd {
    List { all: bool },
    Add(Box<Args>),
    Edit { id: String, args: Box<Args> },
    Rm { id: String },
    Enable { id: String, on: bool },
    Run { id: String },
    Runs { id: Option<String>, limit: usize },
    Status,
}

pub const SUBS: &str = "list、add、edit、rm、enable、disable、run、runs 或 status";

/// `rest` after `rapp host cron`; `--dir` and `--json` are taken out by the caller's `dir` and `json`.
pub fn parse(rest: &[String]) -> Result<(Cmd, Option<String>, bool), String> {
    let Some((sub, rest)) = rest.split_first() else { return Err(format!("rapp host cron 后面要写 {SUBS}")) };
    let (mut a, mut words, mut all, mut json, mut dir, mut limit) = (Args::default(), Vec::new(), false, false, None, 20usize);
    let mut it = rest.iter();
    let val = |it: &mut std::slice::Iter<String>, f: &str| it.next().cloned().ok_or(format!("{f} 后面要写值"));
    while let Some(f) = it.next() {
        match f.as_str() {
            "--json" => json = true,
            "--all" if sub == "list" => all = true,
            "--dir" => dir = Some(val(&mut it, f)?),
            "--limit" if sub == "runs" => limit = val(&mut it, f)?.parse().map_err(|_| "--limit 要写一个数")?,
            "--id" => a.id = Some(val(&mut it, f)?),
            "--name" => a.name = Some(val(&mut it, f)?),
            "--at" => a.at = Some(val(&mut it, f)?),
            "--every" => a.every = Some(val(&mut it, f)?),
            "--cron" => a.cron = Some(val(&mut it, f)?),
            "--tz" => a.tz = Some(val(&mut it, f)?),
            "--message" => a.message = Some(val(&mut it, f)?),
            "--command" => a.command = Some(val(&mut it, f)?),
            "--command-argv" => {
                let v = val(&mut it, f)?;
                a.argv = Some(serde_json::from_str(&v).map_err(|_| "--command-argv 要写一个 JSON 字符串数组，比如 '[\"git\",\"status\"]'")?);
            }
            "--cwd" => a.cwd = Some(val(&mut it, f)?),
            "--env" => {
                let v = val(&mut it, f)?;
                let (k, x) = v.split_once('=').ok_or("--env 要写成 名字=值")?;
                a.env.get_or_insert_with(BTreeMap::new).insert(k.into(), x.into());
            }
            "--active-hours-start" => a.active_start = Some(val(&mut it, f)?),
            "--active-hours-end" => a.active_end = Some(val(&mut it, f)?),
            "--no-active-hours" => a.no_active_hours = true,
            "--timeout-seconds" => a.timeout = Some(val(&mut it, f)?.parse().map_err(|_| "--timeout-seconds 要写一个数，0 是不限")?),
            "--delete-after-run" => a.delete_after_run = Some(true),
            "--keep-after-run" => a.delete_after_run = Some(false),
            x if x.starts_with("--") => return Err(format!("不认识的选项：{x}")),
            w => words.push(w.to_string()),
        }
    }
    let one = |words: &[String]| -> Result<String, String> {
        match words {
            [id] => Ok(id.clone()),
            [] => Err("要写任务的 id".into()),
            [_, x, ..] => Err(format!("多写了：{x}")),
        }
    };
    let none = |words: &[String]| words.first().map_or(Ok(()), |w| Err(format!("多写了：{w}")));
    let edits = matches!(sub.as_str(), "add" | "edit");
    if !edits && a != Args::default() {
        return Err(format!("rapp host cron {sub} 不收任务的选项"));
    }
    let cmd = match sub.as_str() {
        "list" => none(&words).map(|_| Cmd::List { all })?,
        "status" => none(&words).map(|_| Cmd::Status)?,
        "add" => {
            none(&words)?;
            if [&a.at, &a.every, &a.cron].iter().filter(|x| x.is_some()).count() != 1 {
                return Err("要写一个时刻：--at、--every 或 --cron 选一个".into());
            }
            if [a.message.is_some(), a.command.is_some(), a.argv.is_some()].iter().filter(|x| **x).count() != 1 {
                return Err("要写做什么：--message、--command 或 --command-argv 选一个".into());
            }
            Cmd::Add(Box::new(a))
        }
        "edit" => {
            let id = one(&words)?;
            if [&a.at, &a.every, &a.cron].iter().filter(|x| x.is_some()).count() > 1 {
                return Err("--at、--every、--cron 只能写一个".into());
            }
            if [a.message.is_some(), a.command.is_some(), a.argv.is_some()].iter().filter(|x| **x).count() > 1 {
                return Err("--message、--command、--command-argv 只能写一个".into());
            }
            Cmd::Edit { id, args: Box::new(a) }
        }
        "rm" => Cmd::Rm { id: one(&words)? },
        "enable" => Cmd::Enable { id: one(&words)?, on: true },
        "disable" => Cmd::Enable { id: one(&words)?, on: false },
        "run" => Cmd::Run { id: one(&words)? },
        "runs" => match words.len() {
            0 => Cmd::Runs { id: None, limit },
            _ => Cmd::Runs { id: Some(one(&words)?), limit },
        },
        s => return Err(format!("不认识的命令：host cron {s}（可以用 {SUBS}）")),
    };
    Ok((cmd, dir, json))
}

/// The schedule `a` gives, if it gives one; `at` relative to `now_ms`.
fn schedule_of(a: &Args, now_ms: i64) -> Result<Option<Schedule>, String> {
    Ok(if let Some(at) = &a.at {
        Some(Schedule::At { at: at_given(at, now_ms)? })
    } else if let Some(e) = &a.every {
        Some(Schedule::Every { every: e.clone() })
    } else {
        a.cron.as_ref().map(|expr| Schedule::Cron { expr: expr.clone(), tz: a.tz.clone() })
    })
}

/// The payload `a` gives, if it gives one.
fn payload_of(a: &Args) -> Option<Payload> {
    if let Some(m) = &a.message {
        return Some(Payload::AgentTurn { message: m.clone() });
    }
    (a.command.is_some() || a.argv.is_some()).then(|| Payload::Command { command: a.command.clone(), argv: a.argv.clone(), cwd: a.cwd.clone(), env: a.env.clone() })
}

fn hours_of(a: &Args) -> Result<Option<Option<ActiveHours>>, String> {
    if a.no_active_hours {
        return Ok(Some(None));
    }
    match (&a.active_start, &a.active_end) {
        (Some(s), Some(e)) => Ok(Some(Some(ActiveHours { start: s.clone(), end: e.clone() }))),
        (None, None) => Ok(None),
        _ => Err("时段要同时写 --active-hours-start 和 --active-hours-end".into()),
    }
}

/// An id from the name when it can be one, else from the time.
fn id_for(name: &str, now_ms: i64) -> String {
    let slug: String = name.trim().to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let slug = slug.trim_matches('-').to_string();
    if cron::valid_id(&slug) {
        return slug;
    }
    format!("job-{:x}", now_ms.rem_euclid(0x10_0000))
}

pub fn job_of(a: &Args, now_ms: i64) -> Result<Job, String> {
    let schedule = schedule_of(a, now_ms)?.ok_or("要写一个时刻")?;
    let payload = payload_of(a).ok_or("要写做什么")?;
    let name = a.name.clone().unwrap_or_default();
    let id = a.id.clone().unwrap_or_else(|| id_for(&name, now_ms));
    let mut j = Job::line(&id, &name, schedule, "");
    j.payload = payload;
    j.active_hours = hours_of(a)?.flatten();
    j.timeout_seconds = a.timeout;
    j.delete_after_run = a.delete_after_run;
    Ok(j)
}

pub fn patch_of(a: &Args, now_ms: i64) -> Result<Patch, String> {
    if a.id.is_some() {
        return Err("id 不能改；要换 id 就删了再加".into());
    }
    Ok(Patch {
        name: a.name.clone(),
        enabled: None,
        schedule: schedule_of(a, now_ms)?,
        payload: payload_of(a),
        active_hours: hours_of(a)?,
        delete_after_run: a.delete_after_run,
        timeout_seconds: a.timeout.map(Some),
    })
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// What the Host's owner is told (§6): 「Host 加了定时任务 daily：每天 09:00 送话」.
pub fn notice(act: &str, job: &Job) -> String {
    let what = if job.payload.is_command() { "跑命令" } else { "送话" };
    let wait = if job.approval == Some(Approval::Pending) { "，等你批准" } else { "" };
    format!("Host {act}定时任务 {}：{} {what}{wait}", job.id, job.when())
}

/// Tells the owner, as `rapp emit info` does; nothing when the service is not there.
async fn tell(text: &str, id: &str) {
    let mut c = json!({"cmd": "emit", "level": "info", "text": text, "key": format!("host-cron-{id}")});
    if let Some(s) = std::env::var("RAPP_TERM").ok().filter(|s| !s.is_empty()) {
        c["session"] = json!(s);
    }
    let _ = ipc::call(c, CALL).await;
}

fn line_of(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut l = format!("{}  {}  {}", s("id"), s("when"), s("what"));
    if v["enabled"] == false {
        l += "  （停着）";
    }
    if v["approval"] == "pending" {
        l += "  （等东家批准）";
    }
    l += &format!("  {}加的", if v["createdBy"] == "host" { "Host " } else { "东家" });
    let st = &v["state"];
    if let Some(last) = st["lastRunStatus"].as_str() {
        l += &format!("  上次：{last}");
    }
    if let Some(next) = st["nextRunAtMs"].as_i64() {
        l += &format!("  下次：{}", cron::sched::Zone::Local.wall(next).format("%m-%d %H:%M"));
    }
    l
}

pub async fn run(out: Out, dir: &Path, cmd: Cmd) {
    let fail = |e: String| -> ! { out.fail("failed", &e, None) };
    let approved = |j: &Job| j.approval == Some(Approval::Ok);
    match cmd {
        Cmd::List { all } => {
            let (file, rev) = cron::load(dir).unwrap_or_else(|e| fail(e));
            let st = cron::load_state(dir);
            let jobs: Vec<Value> = cron::view(&file, &st, &approved).into_iter().filter(|v| all || v["enabled"] == true).collect();
            let text = if jobs.is_empty() {
                if all { "没有定时任务".to_string() } else { "没有开着的定时任务（--all 看全部）".to_string() }
            } else {
                jobs.iter().map(line_of).collect::<Vec<_>>().join("\n")
            };
            out.ok(json!({"rev": rev, "jobs": jobs}), &text)
        }
        Cmd::Status => {
            let (file, _) = cron::load(dir).unwrap_or_else(|e| fail(e));
            let st = cron::load_state(dir);
            let on = match ipc::call(json!({"cmd": "components"}), CALL).await {
                Ok(r) => r["components"].as_array().into_iter().flatten().any(|c| c["id"] == "host" && c["on"] == true),
                Err(Gone) => false,
            };
            let next = file
                .jobs
                .iter()
                .filter(|j| j.enabled)
                .filter_map(|j| st.jobs.get(&j.id).and_then(|s| s.next_run_at_ms).map(|t| (t, j)))
                .min_by_key(|(t, _)| *t);
            let mut lines = vec![if on { "调度：Host 组件开着，到点就跑".to_string() } else { "调度：Host 组件没开，定时任务都不跑".to_string() }];
            lines.push(format!("任务：{} 条，开着 {} 条", file.jobs.len(), file.jobs.iter().filter(|j| j.enabled).count()));
            if let Some((t, j)) = next {
                lines.push(format!("下一个：{} {}（{}）", j.id, cron::sched::Zone::Local.wall(t).format("%m-%d %H:%M"), j.what()));
            }
            let v = json!({"component_on": on, "jobs": file.jobs.len(), "next": next.map(|(t, j)| json!({"id": j.id, "atMs": t}))});
            out.ok(v, &lines.join("\n"))
        }
        Cmd::Runs { id, limit } => {
            let r = cron::runs(dir, id.as_deref(), limit);
            let text = if r.is_empty() {
                "还没有运行记录".to_string()
            } else {
                r.iter()
                    .map(|l| {
                        let at = cron::sched::Zone::Local.wall(l.ended_at_ms).format("%m-%d %H:%M");
                        let mut s = format!("{at}  {}  {}", l.job_id, l.status);
                        if let Some(e) = l.exit {
                            s += &format!("  退出码 {e}");
                        }
                        if let Some(x) = &l.summary {
                            s += &format!("  {}", x.replace('\n', " ⏎ "));
                        }
                        s
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            out.ok(json!({"runs": r}), &text)
        }
        Cmd::Run { id } => {
            cron::run_now(dir, &id).unwrap_or_else(|e| fail(e));
            out.ok(json!({"id": id, "queued": true}), "Host 组件下一次看的时候（半分钟内）跑；命令任务要东家批准过才跑")
        }
        Cmd::Add(a) => {
            let now = now_ms();
            let job = job_of(&a, now).unwrap_or_else(|e| out.fail("usage", &e, None));
            let id = job.id.clone();
            let added = edit_file(dir, |f| {
                f.add(job, Who::Host, now)?;
                Ok(f.find(&id).cloned())
            })
            .unwrap_or_else(|e| fail(e))
            .unwrap_or_else(|| fail("没加上".into()));
            done(out, dir, "加了", "add", &added, now).await
        }
        Cmd::Edit { id, args } => {
            let now = now_ms();
            let p = patch_of(&args, now).unwrap_or_else(|e| out.fail("usage", &e, None));
            let job = edit_file(dir, |f| {
                f.edit(&id, p, Who::Host, now)?;
                Ok(f.find(&id).cloned())
            })
            .unwrap_or_else(|e| fail(e))
            .unwrap_or_else(|| fail("没改成".into()));
            done(out, dir, "改了", "edit", &job, now).await
        }
        Cmd::Enable { id, on } => {
            let now = now_ms();
            let job = edit_file(dir, |f| {
                f.edit(&id, Patch { enabled: Some(on), ..Default::default() }, Who::Host, now)?;
                Ok(f.find(&id).cloned())
            })
            .unwrap_or_else(|e| fail(e))
            .unwrap_or_else(|| fail("没改成".into()));
            let (word, act) = if on { ("打开了", "enable") } else { ("停了", "disable") };
            done(out, dir, word, act, &job, now).await
        }
        Cmd::Rm { id } => {
            let now = now_ms();
            let job = edit_file(dir, |f| f.remove(&id, Who::Host)).unwrap_or_else(|e| fail(e));
            done(out, dir, "删了", "rm", &job, now).await
        }
    }
}

/// `f` on `cron.json`, at whatever revision it is.
fn edit_file<R>(dir: &Path, f: impl FnOnce(&mut cron::CronFile) -> Result<R, String>) -> Result<R, String> {
    match cron::change(dir, None, f)? {
        Changed::Done { out, .. } => Ok(out),
        Changed::Stale { .. } => Err("cron.json 刚被改过，再运行一次".into()),
    }
}

/// Recorded, the owner told, and said.
async fn done(out: Out, dir: &Path, word: &str, act: &str, job: &Job, now: i64) -> ! {
    if let Err(e) = cron::record_edit(dir, Who::Host, act, &job.id, &job.when(), now) {
        eprintln!("改好了，但没记进 {}：{e}", cron::EDITS);
    }
    let text = notice(word, job);
    tell(&text, &job.id).await;
    let mut said = text.replacen("Host ", "", 1);
    if job.approval == Some(Approval::Pending) {
        said += "。东家在 app 里点了「批准」才会跑";
    }
    out.ok(json!({"job": job}), &said)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(Cmd, Option<String>, bool), String> {
        parse(&shell_words(s))
    }

    /// Words split on spaces, with '…' kept whole.
    fn shell_words(s: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut quoted = false;
        for c in s.chars() {
            match c {
                '\'' => quoted = !quoted,
                ' ' if !quoted => {
                    if !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                    }
                }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }

    #[test]
    fn commands_parse() {
        assert_eq!(p("list").unwrap(), (Cmd::List { all: false }, None, false));
        assert_eq!(p("list --all --json --dir /h").unwrap(), (Cmd::List { all: true }, Some("/h".into()), true));
        assert_eq!(p("status").unwrap().0, Cmd::Status);
        assert_eq!(p("rm daily").unwrap().0, Cmd::Rm { id: "daily".into() });
        assert_eq!(p("enable daily").unwrap().0, Cmd::Enable { id: "daily".into(), on: true });
        assert_eq!(p("disable daily").unwrap().0, Cmd::Enable { id: "daily".into(), on: false });
        assert_eq!(p("run daily").unwrap().0, Cmd::Run { id: "daily".into() });
        assert_eq!(p("runs daily --limit 5").unwrap().0, Cmd::Runs { id: Some("daily".into()), limit: 5 });
        assert_eq!(p("runs").unwrap().0, Cmd::Runs { id: None, limit: 20 });
        let Cmd::Add(a) = p("add --name 每天看日报 --cron '0 9 * * *' --tz UTC+9 --message '读昨天的日志' --active-hours-start 08:00 --active-hours-end 22:00").unwrap().0 else {
            panic!()
        };
        assert_eq!((a.cron.as_deref(), a.tz.as_deref(), a.message.as_deref()), (Some("0 9 * * *"), Some("UTC+9"), Some("读昨天的日志")));
        let Cmd::Add(a) = p("add --id usage --every 1d --command-argv '[\"rapp\",\"usage\"]' --timeout-seconds 30 --env A=1").unwrap().0 else { panic!() };
        assert_eq!(a.argv, Some(vec!["rapp".to_string(), "usage".into()]));
        assert_eq!(a.env, Some([("A".to_string(), "1".to_string())].into()));
        let Cmd::Edit { id, args } = p("edit usage --every 2d --keep-after-run").unwrap().0 else { panic!() };
        assert_eq!((id.as_str(), args.every.as_deref(), args.delete_after_run), ("usage", Some("2d"), Some(false)));
        for (bad, why) in [
            ("", "后面要写"),
            ("zq", "不认识的命令"),
            ("add --message x", "要写一个时刻"),
            ("add --every 1h --cron '* * * * *' --message x", "要写一个时刻"),
            ("add --every 1h", "要写做什么"),
            ("add --every 1h --message x --command y", "要写做什么"),
            ("add --every 1h --command-argv nope", "JSON"),
            ("add --every 1h --message x --env AB", "名字=值"),
            ("edit", "id"),
            ("edit a b", "多写了"),
            ("rm a --every 1h", "不收任务的选项"),
            ("list x", "多写了"),
            ("runs a --limit x", "一个数"),
            ("list --zq", "不认识的选项"),
            ("add --every", "后面要写值"),
        ] {
            let e = p(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn jobs_and_changes_from_the_options() {
        let now = 1_800_000_000_000;
        let (Cmd::Add(a), _, _) = p("add --name 'Daily Report' --cron '0 9 * * 1-5' --message 看日报").unwrap() else { panic!() };
        let j = job_of(&a, now).unwrap();
        assert_eq!((j.id.as_str(), j.when(), j.what()), ("daily-report", "工作日 09:00".to_string(), "送话：看日报".to_string()));
        let (Cmd::Add(a), _, _) = p("add --name 日报 --at 20m --command 'make report' --delete-after-run").unwrap() else { panic!() };
        let j = job_of(&a, now).unwrap();
        assert!(j.id.starts_with("job-") && j.check().is_ok(), "{}", j.id);
        assert!(matches!(j.schedule, Schedule::At { ref at } if cron::sched::at_instant(at) == Ok(now + 20 * 60_000)));
        let (Cmd::Edit { args, .. }, _, _) = p("edit x --no-active-hours --timeout-seconds 0").unwrap() else { panic!() };
        let patch = patch_of(&args, now).unwrap();
        assert_eq!((patch.active_hours, patch.timeout_seconds, patch.schedule), (Some(None), Some(Some(0)), None));
        let (Cmd::Edit { args, .. }, _, _) = p("edit x --id y").unwrap() else { panic!() };
        assert!(patch_of(&args, now).is_err());
        let (Cmd::Edit { args, .. }, _, _) = p("edit x --active-hours-start 09:00").unwrap() else { panic!() };
        assert!(patch_of(&args, now).is_err());
    }

    #[test]
    fn what_the_owner_is_told() {
        let mut j = Job::line("daily", "", Schedule::Cron { expr: "0 9 * * *".into(), tz: None }, "x");
        assert_eq!(notice("加了", &j), "Host 加了定时任务 daily：每天 09:00 送话");
        j.payload = Payload::Command { command: Some("make".into()), argv: None, cwd: None, env: None };
        j.approval = Some(Approval::Pending);
        assert_eq!(notice("加了", &j), "Host 加了定时任务 daily：每天 09:00 跑命令，等你批准");
    }

    #[test]
    fn the_cli_edits_the_file_as_the_host() {
        let t = tempfile::tempdir().unwrap();
        let (Cmd::Add(a), _, _) = p("add --id c --every 1h --command make").unwrap() else { panic!() };
        let j = job_of(&a, 1).unwrap();
        let added = edit_file(t.path(), |f| {
            f.add(j, Who::Host, 1)?;
            Ok(f.find("c").cloned())
        })
        .unwrap()
        .unwrap();
        assert_eq!((added.created_by, added.approval), (Who::Host, Some(Approval::Pending)));
        assert!(line_of(&cron::view(&cron::load(t.path()).unwrap().0, &Default::default(), &|_| false)[0]).contains("等东家批准"));
    }
}
