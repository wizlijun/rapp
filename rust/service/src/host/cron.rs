//! The Host's scheduled jobs in the service (cron spec 2026-12-10 §4, §5, §10): what the Host component does about
//! them at each look (the lines into `Mem::lines`, the commands run here), and `host_cron`, the owner's request.
//!
//! A command job runs only when this service has its owner's approval on record: the job's `command_sig` in
//! `local/host-cron.json`. `cron.json`'s `approval` only says so for people to read; the Host, as the same system user,
//! can write that file, but its sandbox does not open `local/`. Approving goes through the app only (exec-permission
//! spec §4.3, as 放行): this machine's app writes the record itself, another device asks over the device link. The local
//! IPC may say no, never yes: the Host's harness reaches it.

use super::component::off_thread_for;
use super::serve::{READ_WAIT, SLOW};
use crate::state::State;
use rapp_net::line::err;
use rapp_net::msg::Op;
use rapp_patrol::cron::{self, Act, Approval, Changed, Job, Payload, RunLine, Who};
use rapp_patrol::round;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};

/// The record of approved command jobs, in the data root's `local/`.
pub const APPROVED: &str = "host-cron.json";
/// Commands at once (§4).
pub const MAX_RUNNING: usize = 2;
/// The bytes of a command's output kept: its end.
const OUT_KEEP: usize = 4000;
/// The lines of output a wake carries, and their bytes at most.
const WAKE_LINES: usize = 10;
const WAKE_BYTES: usize = 800;
/// The local IPC asked to approve: only the app does that.
pub const APPROVE_IN_APP: &str = "approve in the app";
/// The command was changed after the person saw it.
pub const CHANGED: &str = "这条任务的命令刚改过，再看一眼";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Approved {
    /// A job's id, and the `command_sig` its owner approved.
    #[serde(default)]
    pub approved: BTreeMap<String, String>,
}

impl Approved {
    pub fn load(path: Option<&Path>) -> Approved {
        path.and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn has(&self, j: &Job) -> bool {
        j.command_sig().is_some_and(|s| self.approved.get(&j.id) == Some(&s))
    }

    /// `jobs` approved as they are now, and written.
    pub fn add(path: &Path, jobs: &[&Job]) -> Result<(), String> {
        let mut a = Approved::load(Some(path));
        for j in jobs {
            if let Some(s) = j.command_sig() {
                a.approved.insert(j.id.clone(), s);
            }
        }
        let b = serde_json::to_vec_pretty(&a).map_err(|e| e.to_string())?;
        rapp_patrol::store::write_atomic(path, &b)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

/// Where this service keeps `Approved`; none without a data root.
pub fn approved_path(state: &State) -> Option<PathBuf> {
    Some(rapp_net::config::local(state.own_name.data_root()?).join(APPROVED))
}

/// The jobs as lists and pages show them (`cron::view`), each command job with its `sig`: what an approval names.
pub fn view(dir: &Path, approved: Option<&Path>) -> Result<Value, String> {
    let (file, rev) = cron::load(dir)?;
    let st = cron::load_state(dir);
    let a = Approved::load(approved);
    let mut jobs = cron::view(&file, &st, &|j| a.has(j));
    for (v, j) in jobs.iter_mut().zip(&file.jobs) {
        if let Some(s) = j.command_sig() {
            v["sig"] = json!(s);
        }
    }
    Ok(json!({"rev": rev, "skipMissed": file.skip_missed, "jobs": jobs}))
}

/// The command jobs that wait for their owner, as the component shows them (§10): what 「需要你」 makes its row of.
pub fn pending_of(jobs: &[Job]) -> Vec<Value> {
    jobs.iter()
        .map(|j| {
            let cmd = match &j.payload {
                Payload::Command { command: Some(c), .. } => c.clone(),
                Payload::Command { argv: Some(a), .. } => a.join(" "),
                _ => String::new(),
            };
            json!({"id": j.id, "name": j.name, "when": j.when(), "command": cmd, "sig": j.command_sig()})
        })
        .collect()
}

/// What one look of the component found.
#[derive(Debug, Default)]
pub struct Looked {
    pub acts: Vec<Act>,
    /// Whether some job that is on sends lines.
    pub sends: bool,
    pub pending: Vec<Value>,
}

/// One look (§4): first `say` made the job `say` when `migrate` (§7), then what is due at `now_ms`. `queued`: the jobs
/// whose line still waits; `free`: how many commands may start. Skips are recorded here; jobs that do not repeat and
/// had their time are removed when they say so.
pub fn look(dir: &Path, approved: Option<&Path>, say: Option<&Value>, migrate: bool, now_ms: i64, queued: &[String], free: usize) -> Result<Looked, String> {
    if migrate {
        cron::change(dir, None, |f| Ok(f.migrate_say(say, now_ms)))?;
    }
    let a = Approved::load(approved);
    // What the file says of approval follows the record (the app wrote it, or another device asked).
    cron::change(dir, None, |f| {
        for j in f.jobs.iter_mut().filter(|j| j.payload.is_command() && j.approval == Some(Approval::Pending)) {
            if a.has(j) {
                j.approval = Some(Approval::Ok);
            }
        }
        Ok(())
    })?;
    let (d, sends) = cron::change_state(dir, |st, file| {
        let d = cron::decide(file, st, now_ms, &|j| a.has(j), &|id| queued.iter().any(|q| q == id), free);
        (d, file.jobs.iter().any(|j| j.enabled && !j.payload.is_command()))
    })?;
    for act in &d.acts {
        if let Act::Skip { id, why } = act {
            let line = RunLine { job_id: id.clone(), status: "skipped".into(), started_at_ms: now_ms, ended_at_ms: now_ms, exit: None, summary: Some(why.clone()) };
            cron::record_run(dir, &line)?;
        }
    }
    if !d.spent.is_empty() {
        cron::change(dir, None, |f| {
            for id in &d.spent {
                let _ = f.remove(id, Who::Owner);
            }
            Ok(())
        })?;
    }
    Ok(Looked { pending: pending_of(&d.pending), acts: d.acts, sends })
}

/// How a run of one job ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Ran {
    pub id: String,
    pub ok: bool,
    pub started_ms: i64,
    pub ended_ms: i64,
    pub exit: Option<i32>,
    /// What it printed (its end), or why it did not run; none: nothing to say (`NO_REPLY`, or nothing at all).
    pub summary: Option<String>,
    /// How it failed, in words: 「退出码 1」「超时，已停掉」.
    pub how: Option<String>,
}

/// `r` recorded (§4): a line of the runs, what runs left; and, when it failed and the Host has not been woken for this
/// job within the hour, the reason to wake it queued. Whether one was.
pub fn finished(dir: &Path, r: &Ran) -> Result<bool, String> {
    let line = RunLine {
        job_id: r.id.clone(),
        status: if r.ok { "ok" } else { "error" }.into(),
        started_at_ms: r.started_ms,
        ended_at_ms: r.ended_ms,
        exit: r.exit,
        summary: r.summary.clone().or_else(|| r.how.clone()),
    };
    cron::record_run(dir, &line)?;
    let alert = cron::change_state(dir, |st, file| file.find(&r.id).map(|j| cron::ran(st, j, r.ok, r.ended_ms)).unwrap_or(false))?;
    if alert {
        round::queue_wake(dir, &wake_reason(r))?;
    }
    Ok(alert)
}

/// 「定时任务 backup 出错了（退出码 1）：<its last lines>」.
pub fn wake_reason(r: &Ran) -> String {
    let how = r.how.clone().unwrap_or_else(|| "出错".into());
    let text = r.summary.as_deref().unwrap_or("").trim();
    let lines: Vec<&str> = text.lines().collect();
    let tail = lines[lines.len().saturating_sub(WAKE_LINES)..].join(" ⏎ ");
    let tail = if tail.len() > WAKE_BYTES {
        let mut start = tail.len() - WAKE_BYTES;
        while !tail.is_char_boundary(start) {
            start += 1;
        }
        format!("…{}", &tail[start..])
    } else {
        tail
    };
    if tail.is_empty() {
        format!("定时任务 {} 出错了（{how}），没有输出", r.id)
    } else {
        format!("定时任务 {} 出错了（{how}）：{tail}", r.id)
    }
}

/// The end of what `r` gives, at most `OUT_KEEP` bytes.
async fn tail<R: AsyncRead + Unpin>(r: Option<R>) -> Vec<u8> {
    let Some(mut r) = r else { return Vec::new() };
    let (mut keep, mut buf) = (Vec::new(), [0u8; 8192]);
    loop {
        match r.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                keep.extend_from_slice(&buf[..n]);
                if keep.len() > 2 * OUT_KEEP {
                    keep.drain(..keep.len() - OUT_KEEP);
                }
            }
        }
    }
    if keep.len() > OUT_KEEP {
        keep.drain(..keep.len() - OUT_KEEP);
    }
    keep
}

/// The command of `job`, to run in `dir` (or its own `cwd`, from `dir`).
fn command_of(dir: &Path, job: &Job) -> Result<tokio::process::Command, String> {
    let Payload::Command { command, argv, cwd, env } = &job.payload else { return Err("not a command".into()) };
    let mut c = match (command, argv) {
        (Some(line), _) => shell(line),
        (None, Some(a)) if !a.is_empty() => {
            let mut c = tokio::process::Command::new(&a[0]);
            c.args(&a[1..]);
            c
        }
        _ => return Err("没有命令".into()),
    };
    let wd = cwd.as_deref().map_or_else(|| dir.to_path_buf(), |w| dir.join(w));
    c.current_dir(wd).env("RAPP_HOST_DIR", dir).env("RAPP_CRON_JOB", &job.id);
    for (k, v) in env.iter().flatten() {
        c.env(k, v);
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    c.process_group(0);
    Ok(c)
}

#[cfg(not(windows))]
fn shell(line: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("sh");
    c.arg("-lc").arg(line);
    c
}

#[cfg(windows)]
fn shell(line: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new("cmd.exe");
    c.args(["/d", "/s", "/c"]).raw_arg(format!("\"{line}\""));
    c
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Runs command job `job` in `dir` (§4): ok on exit 0; an error on another, on a signal, past its time (then it is
/// stopped, with whatever it started), or when it cannot start. What it printed: stdout, else stderr, its end.
pub async fn run(dir: PathBuf, job: Job) -> Ran {
    let started_ms = now_ms();
    let fail = |how: String| Ran { id: job.id.clone(), ok: false, started_ms, ended_ms: now_ms(), exit: None, summary: None, how: Some(how) };
    let mut child = match command_of(&dir, &job).and_then(|mut c| c.spawn().map_err(|e| e.to_string())) {
        Ok(c) => c,
        Err(e) => return fail(format!("启动不了：{e}")),
    };
    let pid = child.id();
    let (out, errs) = (tokio::spawn(tail(child.stdout.take())), tokio::spawn(tail(child.stderr.take())));
    let limit = job.timeout();
    let status = if limit == 0 {
        Some(child.wait().await)
    } else {
        match tokio::time::timeout(Duration::from_secs(limit), child.wait()).await {
            Ok(s) => Some(s),
            Err(_) => {
                #[cfg(unix)]
                if let Some(pid) = pid.and_then(|p| i32::try_from(p).ok()) {
                    // SAFETY: a signal to the job's own process group, which it leads.
                    unsafe { libc::kill(-pid, libc::SIGKILL) };
                }
                #[cfg(not(unix))]
                let _ = pid;
                let _ = child.kill().await;
                None
            }
        }
    };
    // Whatever it left behind may hold the pipes open: what came by then is what there is.
    let grab = |h: tokio::task::JoinHandle<Vec<u8>>| async move { tokio::time::timeout(Duration::from_secs(2), h).await.ok().and_then(Result::ok).unwrap_or_default() };
    let (out, errs) = (grab(out).await, grab(errs).await);
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    let said = Some(text(&out)).filter(|s| !s.is_empty()).or_else(|| Some(text(&errs)).filter(|s| !s.is_empty()));
    let said = said.filter(|s| s != cron::NO_REPLY);
    let ended_ms = now_ms();
    let (ok, exit, how) = match status {
        None => (false, None, Some(format!("超过 {limit} 秒，已停掉"))),
        Some(Err(e)) => (false, None, Some(format!("等不到它结束：{e}"))),
        Some(Ok(s)) if s.success() => (true, s.code(), None),
        Some(Ok(s)) => match s.code() {
            Some(c) => (false, Some(c), Some(format!("退出码 {c}"))),
            None => (false, None, Some("被信号停了".into())),
        },
    };
    Ran { id: job.id, ok, started_ms, ended_ms, exit, summary: said, how }
}

// ---- host_cron ----

/// Whether `op` is an approval that came through the local IPC (`local`): refused, as only the app approves (§10).
pub fn refused(op: &Op, local: bool) -> bool {
    local && matches!(op, Op::HostCron { act, .. } if act == "approve")
}

/// The owner's request (§7, §10). `local`: it came through the local IPC, which may not approve.
pub async fn answer(state: &State, dir: Option<PathBuf>, op: Op, local: bool) -> Value {
    if refused(&op, local) {
        return err(APPROVE_IN_APP);
    }
    let Op::HostCron { act, job: id, rev, jobs } = op else { return err("unknown op") };
    let Some(dir) = dir else { return err(super::settings::NO_DIR) };
    let approved = approved_path(state);
    let r = off_thread_for(READ_WAIT, move || act_at(&dir, approved.as_deref(), &act, id.as_deref(), rev.as_deref(), jobs, now_ms())).await;
    r.unwrap_or_else(|| Err(SLOW.into())).unwrap_or_else(|e| err(&e))
}

/// `host_cron` in `dir`, at `now_ms`.
pub fn act_at(dir: &Path, approved: Option<&Path>, act: &str, id: Option<&str>, rev: Option<&str>, jobs: Option<Value>, now_ms: i64) -> Result<Value, String> {
    let need_id = || id.filter(|i| !i.is_empty()).ok_or("要写任务的 id");
    match act {
        "list" => {}
        "put" => {
            let rev = rev.ok_or("rev required")?;
            let list: Vec<Job> = serde_json::from_value(jobs.unwrap_or(Value::Null)).map_err(|e| format!("任务列表不对：{e}"))?;
            let at = Some(Some(rev).filter(|r| !r.is_empty()));
            match cron::change(dir, at, |f| f.put(list, now_ms))? {
                Changed::Stale { .. } => {
                    let mut v = view(dir, approved)?;
                    v["ok"] = json!(false);
                    v["error"] = json!("stale");
                    return Ok(v);
                }
                Changed::Done { out: touched, .. } => {
                    let (file, _) = cron::load(dir)?;
                    // The owner's own commands, written now, are approved as they are.
                    let mine: Vec<&Job> = file.jobs.iter().filter(|j| touched.contains(&j.id) && j.approval == Some(Approval::Ok)).collect();
                    if let (Some(p), false) = (approved, mine.is_empty()) {
                        Approved::add(p, &mine)?;
                    }
                    for t in &touched {
                        let when = file.find(t).map(|j| j.when()).unwrap_or_default();
                        let act = if file.find(t).is_some() { "put" } else { "rm" };
                        cron::record_edit(dir, Who::Owner, act, t, &when, now_ms)?;
                    }
                }
            }
        }
        "approve" => {
            let id = need_id()?;
            let path = approved.ok_or("这台设备没有数据目录，记不下批准")?;
            // `rev`: the job's command as the person saw it; one changed since is not approved.
            let Changed::Done { out: job, .. } = cron::change(dir, None, |f| {
                if let (Some(want), Some(j)) = (rev, f.find(id)) {
                    if j.command_sig().as_deref() != Some(want) {
                        return Err(CHANGED.into());
                    }
                }
                f.approve(id).cloned()
            })?
            else {
                return Err("cron.json 刚被改过，再点一次".into());
            };
            Approved::add(path, &[&job])?;
            cron::record_edit(dir, Who::Owner, "approve", id, &job.when(), now_ms)?;
            cron::change_state(dir, |st, _| {
                if let Some(s) = st.jobs.get_mut(id) {
                    (s.next_run_at_ms, s.sig) = (None, None);
                }
            })?;
        }
        "reject" => {
            let id = need_id()?;
            cron::change(dir, None, |f| f.reject(id, now_ms))?;
            cron::record_edit(dir, Who::Owner, "reject", id, "", now_ms)?;
        }
        "run" => cron::run_now(dir, need_id()?)?,
        _ => return Err("act 只能是 list、put、approve、reject 或 run".into()),
    }
    let mut v = view(dir, approved)?;
    v["ok"] = json!(true);
    Ok(v)
}

#[cfg(test)]
mod tests;
