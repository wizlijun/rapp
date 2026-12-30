//! The Host's scheduled jobs in the service (cron spec 2026-12-10 §4, §5, §10, §12): what the Host component does about
//! them at each look (the lines into `Mem::lines`, the commands run here), and `host_cron`, the owner's request.
//!
//! A command job runs only when a person approved it as it is now: the SHA-256 of its command, whole (`command_sig`), in
//! this service's own `local/host-cron/<id>`. `cron.json`'s `approval` is never taken: the Host, as the same system user,
//! writes that file, but its sandbox does not open `local/`. Nothing the Host reaches makes or keeps an approval: writing a
//! job (`put` too, from any path) approves nothing; the local IPC may not approve, nor forward an approval; a record
//! goes when its job goes, changes in any way, is stopped by its owner or said no to. Approving is a person's: this
//! machine's app writes the record itself, a phone or another key-trusted device asks over the device link.

use super::component::off_thread_for;
use super::serve::{READ_WAIT, SLOW};
use crate::components::{Coded, Why};
use crate::state::State;
use rapp_net::line::err;
use rapp_net::msg::Op;
use rapp_patrol::cron::{self, Act, Approval, Changed, CronFile, Job, Payload, RunLine, Schedule, Who};
use rapp_patrol::round;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};

/// The approvals, one file a job, in the data root's `local/`.
pub const APPROVED: &str = "host-cron";
/// Commands at once (§4), whichever component started them.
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
/// [`CHANGED`]'s code.
pub const CHANGED_CODE: &str = "cron_changed";
/// An approval names what the person saw: its `sig`.
pub const NO_REV: &str = "批准要带上看到的那条命令（rev）";
/// [`NO_REV`]'s code.
pub const NO_REV_CODE: &str = "cron_no_rev";

/// A `host_cron` that did not go through: its words, and their code when they have one (i18n spec §2.3).
#[derive(Debug, Clone, PartialEq)]
pub struct Fail {
    pub say: String,
    pub code: Option<Coded>,
}

impl Fail {
    fn coded(code: &str, args: Value, say: impl Into<String>) -> Fail {
        Fail { say: say.into(), code: Some(Coded::new(code, args)) }
    }

    /// `{"ok":false,"error"}`, with `code` and `args` when it has them.
    pub fn reply(&self) -> Value {
        let mut v = err(&self.say);
        if let Some(c) = &self.code {
            (v["code"], v["args"]) = (json!(c.code), c.args.clone());
        }
        v
    }
}

impl From<String> for Fail {
    fn from(say: String) -> Fail {
        Fail { say, code: None }
    }
}

impl From<&str> for Fail {
    fn from(say: &str) -> Fail {
        Fail { say: say.into(), code: None }
    }
}
/// Where commands cannot run yet.
pub const NO_COMMANDS: &str = "这台设备上还不能跑命令任务";
/// A command once that was running when the service went away.
const CUT_SHORT: &str = "没跑完：rApp 服务中途重启了";
/// A command stopped because the Host component was.
const STOPPED: &str = "Host 组件关了，已停掉";

/// The jobs a person approved: each job's id, and the `command_sig` approved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Approved(pub BTreeMap<String, String>);

impl Approved {
    /// What `dir` (this service's `local/host-cron`) holds; none without one.
    pub fn load(dir: Option<&Path>) -> Approved {
        let mut out = BTreeMap::new();
        for e in dir.and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let Ok(name) = e.file_name().into_string() else { continue };
            if !cron::valid_id(&name) {
                continue;
            }
            if let Ok(sig) = std::fs::read_to_string(e.path()) {
                out.insert(name, sig.trim().to_string());
            }
        }
        Approved(out)
    }

    pub fn has(&self, j: &Job) -> bool {
        j.command_sig().is_some_and(|s| self.0.get(&j.id) == Some(&s))
    }

    /// `j` approved as it is now, written into `dir`.
    pub fn add(dir: &Path, j: &Job) -> Result<(), String> {
        let path = record(dir, &j.id)?;
        let sig = j.command_sig().ok_or("送话的任务不用批准")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        rapp_patrol::store::write_atomic(&path, sig.as_bytes())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    /// The approval of job `id` gone.
    pub fn revoke(dir: &Path, id: &str) -> Result<(), String> {
        match std::fs::remove_file(record(dir, id)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }
}

/// The record of job `id` in `dir`: a job's id only (checked first), so the path never leaves `dir`.
fn record(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !cron::valid_id(id) {
        return Err(format!("{}：{id:?}", cron::ID_RULE));
    }
    let path = dir.join(id);
    if path.parent() != Some(dir) {
        return Err(format!("{}：{id:?}", cron::ID_RULE));
    }
    Ok(path)
}

/// What a command job neither reads nor writes (SF-261213-31 ④): this service's `local/` (its keys, its password, the
/// approvals), and the data root's when that is another.
pub fn walls(state: &State) -> Vec<PathBuf> {
    let mut w = vec![state.home.clone()];
    if let Some(root) = state.own_name.data_root() {
        let l = rapp_net::config::local(root);
        if !w.contains(&l) {
            w.push(l);
        }
    }
    w
}

/// Where this service keeps `Approved`; none without a data root.
pub fn approved_path(state: &State) -> Option<PathBuf> {
    Some(rapp_net::config::local(state.own_name.data_root()?).join(APPROVED))
}

/// The record and the file agree (under `cron.json`'s lock, with `f` as it is): an approval goes when its job went, was
/// changed in any way, stopped by its owner or said no to; each command job's `approval` says what the record says (one
/// said no to stays so), and one approved since the last look is noted as its owner's (the app wrote the record).
pub(crate) fn settle(dir: &Path, approved: Option<&Path>, f: &mut CronFile, now_ms: i64) -> Result<Approved, String> {
    let mut a = Approved::load(approved);
    if let Some(ap) = approved {
        let stale: Vec<String> = a
            .0
            .keys()
            .filter(|id| match f.find(id) {
                None => true,
                Some(j) => j.command_sig().as_deref() != a.0.get(*id).map(String::as_str) || j.owner_stopped() || j.approval == Some(Approval::Rejected),
            })
            .cloned()
            .collect();
        for id in stale {
            Approved::revoke(ap, &id)?;
            a.0.remove(&id);
        }
    }
    for j in f.jobs.iter_mut().filter(|j| j.payload.is_command()) {
        let want = if a.has(j) {
            Approval::Ok
        } else if j.approval == Some(Approval::Rejected) {
            Approval::Rejected
        } else {
            Approval::Pending
        };
        if j.approval != Some(want) {
            if want == Approval::Ok {
                // Only this machine's app writes a record that no request made: it was approved there.
                cron::record_edit_from(dir, Who::Owner, "approve", &j.id, &j.when(), now_ms, Some(&json!({"via": "app"})))?;
            }
            j.approval = Some(want);
        }
    }
    Ok(a)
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

/// The command jobs that wait for a person, as the component's list shows them to any device (§10): what they are
/// called and when, never what they run (that is for key-trusted devices, through `host_cron` and `host_get`).
pub fn pending_of(jobs: &[Job]) -> Vec<Value> {
    jobs.iter().map(|j| json!({"id": j.id, "name": j.name, "when": j.when(), "sig": j.command_sig()})).collect()
}

/// What one look of the component found.
#[derive(Debug, Default)]
pub struct Looked {
    pub acts: Vec<Act>,
    /// Whether some job that is on sends lines.
    pub sends: bool,
    pub pending: Vec<Value>,
    /// The component's old `say` could not be made a job: why, for the person to put right.
    pub problem: Option<Why>,
}

/// One look (§4). `first`: the first of this component: `say` made the job `say` (§7), and the lines decided before and
/// not sent queued again. Then what is due at `now_ms`. `busy`: the jobs still at it (a line waiting, a command running);
/// `free`: how many commands may start. Skips are recorded here; jobs that do not repeat and whose time went by are
/// removed or stopped.
pub fn look(dir: &Path, approved: Option<&Path>, say: Option<&Value>, first: bool, now_ms: i64, busy: &[String], free: usize) -> Result<Looked, String> {
    let mut problem = None;
    if first {
        if let Changed::Done { out: Err(e), .. } = cron::change(dir, None, |f| Ok(f.migrate_say(say, now_ms)))? {
            problem = Some(Why::from(e));
        }
    }
    let Changed::Done { out: (a, ignored), .. } = cron::change(dir, None, |f| Ok((settle(dir, approved, f, now_ms)?, f.ignored)))? else { unreachable!("no rev asked") };
    if ignored > 0 && problem.is_none() {
        let say = format!("cron.json 里有 {ignored} 条任务写得不对，没有管它们；用 rapp host cron 或 Host 设置重新加");
        problem = Some(Why::coded("comp_cron_ignored", json!({"n": ignored}), say));
    }
    let mut acts = Vec::new();
    let mut held: Vec<String> = busy.to_vec();
    let mut cut = Vec::new();
    let (d, sends) = cron::change_state(dir, |st, file| {
        if first {
            // A command once that started and is not running: the service went away mid-run (§12 D24).
            for j in file.jobs.iter().filter(|j| j.enabled && j.payload.is_command() && matches!(j.schedule, Schedule::At { .. }) && !busy.contains(&j.id)) {
                if st.jobs.get(&j.id).is_some_and(|s| s.done) {
                    cut.push((j.id.clone(), j.delete_after_run.unwrap_or(true)));
                }
            }
            for j in file.jobs.iter().filter(|j| j.enabled && !busy.contains(&j.id)) {
                if let Some(message) = st.jobs.get(&j.id).and_then(|s| s.queued.clone()) {
                    held.push(j.id.clone());
                    acts.push(Act::Line { id: j.id.clone(), message });
                }
            }
        }
        let d = cron::decide(file, st, now_ms, &|j| a.has(j), &|id| held.iter().any(|q| q == id), free);
        (d, file.jobs.iter().any(|j| j.enabled && !j.payload.is_command()))
    })?;
    for (id, _) in &cut {
        let line = RunLine { job_id: id.clone(), status: "error".into(), started_at_ms: now_ms, ended_at_ms: now_ms, exit: None, summary: Some(CUT_SHORT.into()) };
        cron::record_run(dir, &line)?;
    }
    for act in &d.acts {
        if let Act::Skip { id, why } = act {
            let line = RunLine { job_id: id.clone(), status: "skipped".into(), started_at_ms: now_ms, ended_at_ms: now_ms, exit: None, summary: Some(why.clone()) };
            cron::record_run(dir, &line)?;
        }
    }
    if !d.spent.is_empty() || !cut.is_empty() {
        cron::change(dir, None, |f| {
            for (id, delete) in d.spent.iter().chain(&cut) {
                spend(f, id, *delete);
            }
            Ok(())
        })?;
    }
    acts.extend(d.acts);
    Ok(Looked { pending: pending_of(&d.pending), acts, sends, problem })
}

/// A job that does not repeat, done with: removed, or stopped (§12 D11).
fn spend(f: &mut CronFile, id: &str, delete: bool) {
    if delete {
        let _ = f.remove(id, Who::Owner);
    } else if let Some(j) = f.jobs.iter_mut().find(|j| j.id == id) {
        j.enabled = false;
    }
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

/// `r` recorded (§4): a line of the runs, what runs left; a job that does not repeat removed or stopped; and, when it
/// failed, `wake` says so and the Host has not been woken for this job within the hour, the reason to wake it queued.
/// Whether one was.
pub fn finished(dir: &Path, r: &Ran, wake: bool) -> Result<bool, String> {
    let line = RunLine {
        job_id: r.id.clone(),
        status: if r.ok { "ok" } else { "error" }.into(),
        started_at_ms: r.started_ms,
        ended_at_ms: r.ended_ms,
        exit: r.exit,
        summary: r.summary.clone().or_else(|| r.how.clone()),
    };
    cron::record_run(dir, &line)?;
    let (alert, once) = cron::change_state(dir, |st, file| match file.find(&r.id) {
        Some(j) => (cron::ran(st, j, r.ok, r.ended_ms), matches!(j.schedule, Schedule::At { .. }).then(|| j.delete_after_run.unwrap_or(true))),
        None => (false, None),
    })?;
    if let Some(delete) = once {
        cron::change(dir, None, |f| {
            spend(f, &r.id, delete);
            Ok(())
        })?;
    }
    let alert = alert && wake;
    if alert {
        round::queue_wake(dir, &wake_reason(r))?;
    }
    Ok(alert)
}

/// 「定时任务 backup 出错了（退出码 1）：<its last lines>」, one line with nothing in it that moves the Host's cursor.
pub fn wake_reason(r: &Ran) -> String {
    let how = r.how.clone().unwrap_or_else(|| "出错".into());
    let text = r.summary.as_deref().unwrap_or("").trim();
    let lines: Vec<String> = text.lines().map(|l| l.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()).collect();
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

// ---- the commands running ----

/// A command running: started by the component of `gen`; `pid` leads its process group once it started (on Windows,
/// `job` holds its Win32 Job Object); `stopped` when that component stopped it.
struct Running {
    gen: u64,
    pid: Option<u32>,
    #[cfg(windows)]
    job: Option<std::sync::Arc<WinJob>>,
    stopped: bool,
}

/// A Win32 Job Object configured with `KILL_ON_JOB_CLOSE` so timeouts, component stops, and handle drops terminate
/// the command and every descendant process it spawned.
#[cfg(windows)]
struct WinJob(windows_sys::Win32::Foundation::HANDLE);

// SAFETY: A Win32 Job Object handle can be terminated and closed from any thread; ownership is tracked by Arc.
#[cfg(windows)]
unsafe impl Send for WinJob {}
#[cfg(windows)]
unsafe impl Sync for WinJob {}

#[cfg(windows)]
impl WinJob {
    fn attach(process: std::os::windows::io::RawHandle) -> Option<std::sync::Arc<WinJob>> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        // SAFETY: Valid Win32 Job Object creation, configuration, and assignment; closed on failure or in Drop.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 || AssignProcessToJobObject(job, process) == 0 {
                CloseHandle(job);
                return None;
            }
            Some(std::sync::Arc::new(WinJob(job)))
        }
    }

    fn terminate(&self) {
        // SAFETY: `self.0` is a live Job Object handle until Drop runs after the last Arc is released.
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.0, 1);
        }
    }
}

#[cfg(windows)]
impl Drop for WinJob {
    fn drop(&mut self) {
        // SAFETY: Closes the Job Object handle once the last Arc<WinJob> drops.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

/// The commands running in this service, by job: one at a time each, `MAX_RUNNING` in all, across components.
static RUNNING: Mutex<BTreeMap<String, Running>> = Mutex::new(BTreeMap::new());
static GEN: AtomicU64 = AtomicU64::new(1);

fn running() -> std::sync::MutexGuard<'static, BTreeMap<String, Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The jobs whose command runs now.
pub fn running_ids() -> Vec<String> {
    running().keys().cloned().collect()
}

/// How many more commands may start.
pub fn free() -> usize {
    MAX_RUNNING.saturating_sub(running().len())
}

/// One component's hold on the commands it starts: they are stopped when it goes (§4: the component off, nothing runs).
pub struct Guard(u64);

impl Guard {
    pub fn new() -> Guard {
        Guard(GEN.fetch_add(1, Ordering::SeqCst))
    }

    /// Job `id`'s command taken as running for this component; false when it already runs, or there is no room.
    pub fn claim(&self, id: &str) -> bool {
        let mut r = running();
        if r.contains_key(id) || r.len() >= MAX_RUNNING {
            return false;
        }
        r.insert(
            id.into(),
            Running {
                gen: self.0,
                pid: None,
                #[cfg(windows)]
                job: None,
                stopped: false,
            },
        );
        true
    }
}

impl Default for Guard {
    fn default() -> Guard {
        Guard::new()
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        for r in running().values_mut().filter(|r| r.gen == self.0) {
            r.stopped = true;
            #[cfg(windows)]
            if let Some(job) = &r.job {
                job.terminate();
            }
            if let Some(pid) = r.pid {
                kill_group(pid);
            }
        }
    }
}

/// Job `id`'s command started as `pid`; false when its component stopped meanwhile (then it is stopped too).
fn started(id: &str, pid: Option<u32>, #[cfg(windows)] job: Option<std::sync::Arc<WinJob>>) -> bool {
    let mut r = running();
    match r.get_mut(id) {
        Some(x) if x.stopped => false,
        Some(x) => {
            x.pid = pid;
            #[cfg(windows)]
            {
                x.job = job;
            }
            true
        }
        None => true,
    }
}

/// A run of job `id` under way: its place in `RUNNING` is given back when it ends, whichever way (a panic too).
pub struct Holding {
    id: String,
    done: bool,
}

impl Holding {
    pub fn new(id: &str) -> Holding {
        Holding { id: id.into(), done: false }
    }

    /// It ended: whether its component had stopped it.
    pub fn finish(mut self) -> bool {
        self.done = true;
        release(&self.id)
    }
}

impl Drop for Holding {
    fn drop(&mut self) {
        if !self.done {
            release(&self.id);
        }
    }
}

/// Job `id`'s command ended; whether its component had stopped it.
pub fn release(id: &str) -> bool {
    running().remove(id).is_some_and(|r| r.stopped)
}

/// Stops the process group `pid` leads.
pub(super) fn kill_group(pid: u32) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(pid) {
        // SAFETY: a signal to a job's own process group, which it leads.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Runs `job` for a component (`guard` claimed it): its end recorded, the Host woken when it failed, unless the component
/// stopped it. Whether a wake was queued.
/// `fast`: how much faster than the wall clock the jobs' clock runs (1 but in tests).
/// `walls`: rApp's `local/` (its keys, the approvals): the command neither reads nor writes there (SF-261213-31 ④).
pub async fn run_for(dir: PathBuf, job: Job, fast: i64, walls: Vec<PathBuf>) -> (Ran, bool) {
    let held = Holding::new(&job.id);
    let mut r = run_in(dir.clone(), job, &walls).await;
    (r.started_ms, r.ended_ms) = (r.started_ms.saturating_mul(fast), r.ended_ms.saturating_mul(fast));
    let stopped = held.finish();
    if stopped {
        (r.ok, r.how) = (false, Some(STOPPED.into()));
    }
    let done = off_thread_for(READ_WAIT, {
        let (dir, r) = (dir, r.clone());
        move || finished(&dir, &r, !stopped)
    })
    .await;
    (r, matches!(done, Some(Ok(true))))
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

/// The command of `job`, to run in `dir` (or its own `cwd`, from `dir`): `command` through `sh -lc` (`cmd.exe /d /s /c`
/// on Windows), `argv` as it is.
fn command_of(dir: &Path, job: &Job, walls: &[PathBuf]) -> Result<tokio::process::Command, String> {
    let Payload::Command { command, argv, cwd, env } = &job.payload else { return Err("not a command".into()) };
    #[cfg(windows)]
    let mut c = {
        // No wall here yet (SF-261213-31 ④ is macOS's): what it may reach is the service's.
        let _ = walls;
        match (command, argv) {
            (Some(line), _) => {
                let mut c = tokio::process::Command::new("cmd.exe");
                c.args(["/d", "/s", "/c"]).raw_arg(format!("\"{line}\""));
                c
            }
            (None, Some(a)) if !a.is_empty() => {
                let mut c = tokio::process::Command::new(&a[0]);
                c.args(&a[1..]);
                c
            }
            _ => return Err("没有命令".into()),
        }
    };
    #[cfg(not(windows))]
    let mut c = {
        let (prog, args): (String, Vec<String>) = match (command, argv) {
            (Some(line), _) => ("sh".into(), vec!["-lc".into(), line.clone()]),
            (None, Some(a)) if !a.is_empty() => (a[0].clone(), a[1..].to_vec()),
            _ => return Err("没有命令".into()),
        };
        walled(&prog, &args, walls)?
    };
    let wd = cwd.as_deref().map_or_else(|| dir.to_path_buf(), |w| dir.join(w));
    c.current_dir(wd).env("RAPP_HOST_DIR", dir).env("RAPP_CRON_JOB", &job.id);
    for (k, v) in env.iter().flatten() {
        c.env(k, v);
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    c.process_group(0);
    #[cfg(windows)]
    c.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    Ok(c)
}

/// macOS's own sandbox, which a command job runs in (SF-261213-31 ④).
#[cfg(target_os = "macos")]
const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// `prog` with `args`, walled off from `walls` (rApp's `local/`): on macOS under `sandbox-exec`, which neither reads nor
/// writes there but `ipc.token` and `ipc.sock`, so that `rapp` works as in the Host's own sandbox; whatever it starts is
/// walled off too. On Linux under bubblewrap the same way ([`bwrap_wall`], linux-parity #14). Where there is no such
/// sandbox here it would run without one: not run then.
#[cfg(unix)]
fn walled(prog: &str, args: &[String], walls: &[PathBuf]) -> Result<tokio::process::Command, String> {
    #[cfg(target_os = "macos")]
    if !walls.is_empty() {
        if !Path::new(SANDBOX_EXEC).exists() {
            return Err(NO_WALL.into());
        }
        let mut c = tokio::process::Command::new(SANDBOX_EXEC);
        c.arg("-p").arg(wall_profile(walls)).arg(prog).args(args);
        return Ok(c);
    }
    #[cfg(target_os = "linux")]
    if !walls.is_empty() {
        let Some(bwrap) = BWRAP.iter().map(Path::new).find(|p| p.is_file()) else {
            return Err(NO_BWRAP.into());
        };
        let mut c = tokio::process::Command::new(bwrap);
        c.args(bwrap_wall(walls, prog, args));
        return Ok(c);
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = walls;
    let mut c = tokio::process::Command::new(prog);
    c.args(args);
    Ok(c)
}

/// Why a command job did not start: no sandbox to run it in.
#[cfg(target_os = "macos")]
const NO_WALL: &str = "这台电脑上找不到隔开 rApp 数据的沙箱（sandbox-exec），没有运行";

/// Where bubblewrap's `bwrap` is (the package's place first).
#[cfg(target_os = "linux")]
const BWRAP: [&str; 3] = ["/usr/bin/bwrap", "/bin/bwrap", "/usr/local/bin/bwrap"];

/// [`NO_WALL`] on Linux.
#[cfg(target_os = "linux")]
const NO_BWRAP: &str = "这台电脑上找不到隔开 rApp 数据的沙箱（bubblewrap 的 bwrap），没有运行";

/// bubblewrap's arguments that run `prog` with `args` walled off from `walls`: the whole system as it is (devices too),
/// each wall covered by an empty tmpfs, as written and as it is once its links are followed, with `ipc.token` (read only)
/// and `ipc.sock` put back, when there, so that `rapp` works; it goes when the service does.
#[cfg(any(target_os = "linux", test))]
fn bwrap_wall(walls: &[PathBuf], prog: &str, args: &[String]) -> Vec<std::ffi::OsString> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for w in walls {
        for p in [Some(w.clone()), std::fs::canonicalize(w).ok()].into_iter().flatten() {
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
    }
    let mut a: Vec<std::ffi::OsString> = ["--die-with-parent", "--dev-bind", "/", "/"].map(Into::into).to_vec();
    for d in &dirs {
        let (token, sock) = (d.join("ipc.token"), d.join("ipc.sock"));
        a.extend(["--tmpfs".into(), d.clone().into_os_string()]);
        a.extend(["--ro-bind-try".into(), token.clone().into_os_string(), token.into_os_string()]);
        a.extend(["--bind-try".into(), sock.clone().into_os_string(), sock.into_os_string()]);
    }
    a.push("--".into());
    a.push(prog.into());
    a.extend(args.iter().map(Into::into));
    a
}

/// The `sandbox-exec` profile that walls `walls` off: each as it is written and as it is once its links are followed
/// (`/var` is `/private/var`), the sandbox sees the latter. The rules after the wall open what `rapp` needs: the later
/// rule wins.
#[cfg(target_os = "macos")]
fn wall_profile(walls: &[PathBuf]) -> String {
    let q = |p: &Path| format!("\"{}\"", p.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""));
    let mut dirs: Vec<PathBuf> = Vec::new();
    for w in walls {
        for p in [Some(w.clone()), std::fs::canonicalize(w).ok()].into_iter().flatten() {
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
    }
    let mut s = String::from("(version 1)\n(allow default)\n");
    for d in &dirs {
        s += &format!("(deny file-read* file-write* (subpath {}))\n", q(d));
    }
    for d in &dirs {
        s += &format!("(allow file-read* (literal {}))\n", q(&d.join("ipc.token")));
        s += &format!("(allow file-read* file-write* network-outbound (literal {}))\n", q(&d.join("ipc.sock")));
    }
    s
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Runs command job `job` in `dir` (§4): ok on exit 0; an error on another, on a signal, past its time (then it is
/// stopped, with whatever it started), or when it cannot start. What it printed: stdout, else stderr, its end. On
/// Unix a process group stops the whole tree; on Windows a Win32 Job Object (`KILL_ON_JOB_CLOSE`) does the same.
#[cfg(test)]
pub async fn run(dir: PathBuf, job: Job) -> Ran {
    run_in(dir, job, &[]).await
}

/// [`run`], walled off from `walls` ([`run_for`]).
pub async fn run_in(dir: PathBuf, job: Job, walls: &[PathBuf]) -> Ran {
    let started_ms = now_ms();
    let fail = |how: String| Ran { id: job.id.clone(), ok: false, started_ms, ended_ms: now_ms(), exit: None, summary: None, how: Some(how) };
    if !cfg!(any(unix, windows)) {
        return fail(NO_COMMANDS.into());
    }
    let mut child = match command_of(&dir, &job, walls).and_then(|mut c| c.spawn().map_err(|e| e.to_string())) {
        Ok(c) => c,
        Err(e) => return fail(format!("启动不了：{e}")),
    };
    let pid = child.id();
    #[cfg(windows)]
    let win_job = child.raw_handle().and_then(WinJob::attach);
    #[cfg(windows)]
    let still_on = started(&job.id, pid, win_job.clone());
    #[cfg(not(windows))]
    let still_on = started(&job.id, pid);
    if !still_on {
        #[cfg(windows)]
        if let Some(j) = &win_job {
            j.terminate();
        }
        if let Some(p) = pid {
            kill_group(p);
        }
        let _ = child.kill().await;
    }
    let (out, errs) = (tokio::spawn(tail(child.stdout.take())), tokio::spawn(tail(child.stderr.take())));
    let limit = job.timeout();
    let status = if limit == 0 {
        Some(child.wait().await)
    } else {
        match tokio::time::timeout(Duration::from_secs(limit), child.wait()).await {
            Ok(s) => Some(s),
            Err(_) => {
                #[cfg(windows)]
                if let Some(j) = &win_job {
                    j.terminate();
                }
                if let Some(p) = pid {
                    kill_group(p);
                }
                let _ = child.kill().await;
                None
            }
        }
    };
    #[cfg(windows)]
    drop(win_job);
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

/// Whether `op` is an approval that came through the local IPC (`local`), which the Host reaches: refused, here and
/// before it is forwarded to another device (§10).
pub fn refused(op: &Op, local: bool) -> bool {
    local && matches!(op, Op::HostCron { act, .. } if act == "approve")
}

/// The screens an approval may say it was pressed on (`Op::HostCron`'s `ui`): a computer's app, a phone's, a tablet's.
pub const UIS: [&str; 3] = ["desktop", "phone", "tablet"];

/// Where a request from another device came from, as its approval records it: `by` (the log fields of the connection:
/// `by` the first digits of its key's fingerprint, checked when it connected; `name` and `id` as it says) and the screen
/// it says (`ui`, one of [`UIS`] or left out).
pub fn approver(by: &Value, ui: Option<&str>) -> Value {
    let mut v = json!({"via": "device"});
    for (k, from) in [("fp", "by"), ("device", "name"), ("id", "id")] {
        if let Some(s) = by[from].as_str().filter(|s| !s.is_empty()) {
            v[k] = json!(s);
        }
    }
    if let Some(u) = ui.filter(|u| UIS.contains(u)) {
        v["ui"] = json!(u);
    }
    v
}

/// The owner's request (§7, §10). `local`: it came through the local IPC, which may not approve. `by`: who asked, as the
/// log fields have it (another device's, for its approval's record).
pub async fn answer(state: &State, dir: Option<PathBuf>, op: Op, local: bool, by: &Value) -> Value {
    if refused(&op, local) {
        return err(APPROVE_IN_APP);
    }
    let Op::HostCron { act, job: id, rev, jobs, ui } = op else { return err("unknown op") };
    let Some(dir) = dir else { return err(super::settings::NO_DIR) };
    let approved = approved_path(state);
    let from = (!local).then(|| approver(by, ui.as_deref()));
    let r = off_thread_for(READ_WAIT, move || act_at_from(&dir, approved.as_deref(), &act, id.as_deref(), rev.as_deref(), jobs, now_ms(), from.as_ref())).await;
    r.unwrap_or_else(|| Err(SLOW.into())).unwrap_or_else(|e| e.reply())
}

/// `host_cron` in `dir`, at `now_ms`. Only `approve` approves, and only what the person saw (`rev`, its sig).
#[cfg(test)]
pub fn act_at(dir: &Path, approved: Option<&Path>, act: &str, id: Option<&str>, rev: Option<&str>, jobs: Option<Value>, now_ms: i64) -> Result<Value, String> {
    act_at_from(dir, approved, act, id, rev, jobs, now_ms, None).map_err(|f| f.say)
}

/// [`act_at`], an approval recorded as `from` there ([`approver`]).
#[allow(clippy::too_many_arguments)]
pub fn act_at_from(dir: &Path, approved: Option<&Path>, act: &str, id: Option<&str>, rev: Option<&str>, jobs: Option<Value>, now_ms: i64, from: Option<&Value>) -> Result<Value, Fail> {
    // A job's id, checked before anything is done with it.
    let need_id = || match id {
        None | Some("") => Err(Fail::coded("cron_no_id", json!({}), "要写任务的 id")),
        Some(i) if !cron::valid_id(i) => {
            let shown = format!("{i:?}");
            Err(Fail::coded("cron_bad_id", json!({"id": shown}), format!("{}：{shown}", cron::ID_RULE)))
        }
        Some(i) => Ok(i),
    };
    match act {
        "list" => {}
        "put" => {
            let rev = rev.ok_or("rev required")?;
            let list: Vec<Job> = serde_json::from_value(jobs.unwrap_or(Value::Null))
                .map_err(|e| Fail::coded("cron_bad_list", json!({"err": e.to_string()}), format!("任务列表不对：{e}")))?;
            let at = Some(Some(rev).filter(|r| !r.is_empty()));
            let put = cron::change(dir, at, |f| {
                let touched = f.put(list, now_ms)?;
                settle(dir, approved, f, now_ms)?;
                Ok(touched)
            })?;
            match put {
                Changed::Stale { .. } => {
                    let mut v = view(dir, approved)?;
                    v["ok"] = json!(false);
                    v["error"] = json!("stale");
                    return Ok(v);
                }
                Changed::Done { out: touched, .. } => {
                    let (file, _) = cron::load(dir)?;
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
            let want = rev.filter(|r| !r.is_empty()).ok_or_else(|| Fail::coded(NO_REV_CODE, json!({}), NO_REV))?;
            let path = approved.ok_or_else(|| Fail::coded("cron_no_data_dir", json!({}), "这台设备没有数据目录，记不下批准"))?;
            // The code of the words the change ends with, when they are these.
            let mut code = None;
            let done = cron::change(dir, None, |f| {
                let mut coded = |c: &str, args: Value, say: String| -> Result<(), String> {
                    code = Some(Coded::new(c, args));
                    Err(say)
                };
                let Some(j) = f.find(id) else { return coded("cron_no_job", json!({"id": id}), format!("没有 id 是 {id} 的任务")) };
                if j.command_sig().as_deref() != Some(want) {
                    return coded(CHANGED_CODE, json!({}), CHANGED.to_string());
                }
                if j.owner_stopped() {
                    return coded("cron_job_stopped", json!({}), "这条任务停着，先打开再批准".into());
                }
                Approved::add(path, j)?;
                let j = f.approve(id)?.clone();
                cron::record_edit_from(dir, Who::Owner, "approve", id, &j.when(), now_ms, from)?;
                Ok(())
            })
            .map_err(|say| Fail { say, code: code.take() })?;
            if !matches!(done, Changed::Done { .. }) {
                return Err(Fail::coded("cron_busy", json!({}), "cron.json 刚被改过，再点一次"));
            }
            cron::change_state(dir, |st, _| {
                if let Some(s) = st.jobs.get_mut(id) {
                    (s.next_run_at_ms, s.sig) = (None, None);
                }
            })?;
        }
        "reject" => {
            let id = need_id()?;
            cron::change(dir, None, |f| {
                f.reject(id, now_ms)?;
                if let Some(p) = approved {
                    Approved::revoke(p, id)?;
                }
                Ok(())
            })?;
            cron::record_edit(dir, Who::Owner, "reject", id, "", now_ms)?;
        }
        "run" => cron::run_now(dir, need_id()?)?,
        _ => return Err(Fail::coded("cron_bad_act", json!({}), "act 只能是 list、put、approve、reject 或 run")),
    }
    let mut v = view(dir, approved)?;
    v["ok"] = json!(true);
    Ok(v)
}

#[cfg(test)]
mod tests;
