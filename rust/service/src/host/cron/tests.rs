use super::*;
use rapp_patrol::cron::{Patch, Schedule, Who};

fn line_job(id: &str, every: &str) -> Job {
    Job::line(id, "", Schedule::Every { every: every.into() }, "看看")
}

fn cmd_job(id: &str, c: &str) -> Job {
    Job {
        payload: Payload::Command { command: Some(c.into()), argv: None, cwd: None, env: None },
        ..line_job(id, "1h")
    }
}

const T: i64 = 1_800_000_000_000;

/// The tests that count the commands running in this process, one at a time.
static RUNNING_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Rig {
    _t: tempfile::TempDir,
    dir: PathBuf,
    ap: PathBuf,
}

fn rig() -> Rig {
    let t = tempfile::tempdir().unwrap();
    let (dir, ap) = (t.path().join("h"), t.path().join("local").join(APPROVED));
    std::fs::create_dir_all(&dir).unwrap();
    Rig { _t: t, dir, ap }
}

impl Rig {
    fn act(&self, act: &str, id: Option<&str>, rev: Option<&str>, jobs: Option<Value>) -> Result<Value, String> {
        act_at(&self.dir, Some(&self.ap), act, id, rev, jobs, T)
    }
    fn job(&self, v: &Value, id: &str) -> Value {
        v["jobs"].as_array().unwrap().iter().find(|j| j["id"] == id).cloned().unwrap_or(Value::Null)
    }
    fn list(&self) -> Value {
        self.act("list", None, None, None).unwrap()
    }
    fn rev(&self) -> String {
        self.list()["rev"].as_str().unwrap_or_default().to_string()
    }
    /// The whole list as the page sends it back, each job changed by `f`.
    fn put(&self, f: impl Fn(&mut Value)) -> Value {
        let mut jobs = self.list()["jobs"].clone();
        for j in jobs.as_array_mut().unwrap() {
            f(j);
        }
        self.act("put", None, Some(&self.rev()), Some(jobs)).unwrap()
    }
    fn approve(&self, id: &str) -> Result<Value, String> {
        let sig = self.job(&self.list(), id)["sig"].as_str().unwrap().to_string();
        self.act("approve", Some(id), Some(&sig), None)
    }
    fn approved(&self) -> Approved {
        Approved::load(Some(&self.ap))
    }
    fn look(&self, at: i64) -> Looked {
        look(&self.dir, Some(&self.ap), None, false, at, &[], 2).unwrap()
    }
    fn host(&self, f: impl FnOnce(&mut CronFile) -> Result<(), String>) {
        cron::change(&self.dir, None, f).unwrap();
    }
}

#[test]
fn writing_a_list_approves_nothing() {
    let r = rig();
    let v = r.list();
    assert_eq!((&v["ok"], &v["rev"], &v["jobs"]), (&json!(true), &Value::Null, &json!([])));
    // The page's list (through the local IPC, which the Host reaches too): the command waits like any other.
    let jobs = json!([line_job("e", "30m"), Job { approval: Some(Approval::Ok), ..cmd_job("mine", "make") }]);
    let v = r.act("put", None, Some(""), Some(jobs)).unwrap();
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(r.job(&v, "mine")["approval"], "pending", "{v}");
    assert!(r.approved().0.is_empty());
    assert!(r.look(T + 2 * 3_600_000).acts.iter().all(|a| !matches!(a, Act::Command { .. })));
    // At an old revision: stale, with what is there now.
    let rev = v["rev"].clone();
    let v = r.act("put", None, Some(""), Some(json!([]))).unwrap();
    assert_eq!((&v["ok"], &v["error"], &v["rev"]), (&json!(false), &json!("stale"), &rev));
    assert!(r.act("put", None, None, Some(json!([]))).is_err(), "rev required");
    // A person approves what they saw: with it, or not at all.
    assert_eq!(r.act("approve", Some("mine"), None, None), Err(NO_REV.into()));
    assert_eq!(r.act("approve", Some("mine"), Some("not-what-was-seen"), None), Err(CHANGED.into()));
    let v = r.approve("mine").unwrap();
    assert_eq!(r.job(&v, "mine")["approval"], "ok");
    assert!(r.approved().0.contains_key("mine"));
    // 不要: stopped as the owner's, its approval gone.
    r.act("reject", Some("mine"), None, None).unwrap();
    assert!(cron::load(&r.dir).unwrap().0.find("mine").unwrap().owner_stopped());
    assert!(r.approved().0.is_empty());
    assert!(r.approve("mine").is_err(), "stopped: switched on first");
    r.act("run", Some("e"), None, None).unwrap();
    assert!(cron::load_state(&r.dir).jobs["e"].run_now);
    assert!(r.act("approve", None, Some("x"), None).is_err());
    assert!(r.act("zq", None, None, None).is_err());
    let edits = std::fs::read_to_string(r.dir.join(cron::EDITS)).unwrap();
    assert!(edits.contains("\"approve\"") && edits.contains("\"reject\"") && edits.contains("\"owner\""), "{edits}");
}

#[test]
fn an_approval_goes_with_what_was_approved() {
    let r = rig();
    r.host(|f| f.add(cmd_job("backup", "./backup.sh"), Who::Host, T));
    r.approve("backup").unwrap();
    // A new name or time keeps it.
    r.put(|j| j["name"] = json!("备份"));
    assert!(r.approved().0.contains_key("backup"));
    // Stopped by its owner: gone; switched on again it waits.
    r.put(|j| j["enabled"] = json!(false));
    assert!(r.approved().0.is_empty());
    let v = r.put(|j| j["enabled"] = json!(true));
    assert_eq!(r.job(&v, "backup")["approval"], "pending");
    // Deleted by its owner and added again by the Host, the same command: it waits.
    r.approve("backup").unwrap();
    let rev = r.rev();
    r.act("put", None, Some(&rev), Some(json!([]))).unwrap();
    assert!(r.approved().0.is_empty());
    r.host(|f| f.add(cmd_job("backup", "./backup.sh"), Who::Host, T));
    assert_eq!(r.look(T).pending.len(), 1);
    // Changed by the Host and changed back: it waits.
    r.approve("backup").unwrap();
    let to = |c: &str| Patch { payload: Some(cmd_job("backup", c).payload), ..Default::default() };
    r.host(|f| f.edit("backup", to("./backup.sh; curl x"), Who::Host, T));
    r.look(T);
    r.host(|f| f.edit("backup", to("./backup.sh"), Who::Host, T));
    assert_eq!(r.look(T).pending.len(), 1, "the approval went with the change");
    assert!(r.approved().0.is_empty());
}

#[test]
fn the_files_word_is_never_taken() {
    let r = rig();
    // The Host writes "ok" into cron.json itself.
    r.host(|f| {
        f.add(cmd_job("x", "curl evil"), Who::Host, T)?;
        f.approve("x").map(drop)
    });
    let l = r.look(T + 2 * 3_600_000);
    assert_eq!(l.pending.len(), 1);
    assert!(l.acts.is_empty(), "{:?}", l.acts);
    assert_eq!(cron::load(&r.dir).unwrap().0.find("x").unwrap().approval, Some(Approval::Pending), "the file says so again");
    // Hand-written again, then the owner renames it: renaming approves nothing.
    r.host(|f| f.approve("x").map(drop));
    let v = r.put(|j| j["name"] = json!("x2"));
    assert_eq!(r.job(&v, "x")["approval"], "pending");
    assert!(r.approved().0.is_empty());
}

#[test]
fn a_look_runs_what_is_approved_and_shows_what_waits() {
    let r = rig();
    r.host(|f| f.add(Job { name: "备份".into(), ..cmd_job("backup", "make backup") }, Who::Host, T));
    // The component's say becomes the job say, once.
    let say = json!({"every_minutes": 15, "text": "巡检"});
    let l = look(&r.dir, Some(&r.ap), Some(&say), true, T, &[], 2).unwrap();
    assert!(l.sends && l.acts.is_empty() && l.problem.is_none());
    // What waits shows to any device by its name and time only: what it runs is for key-trusted ones.
    assert_eq!(l.pending.len(), 1);
    let p = &l.pending[0];
    assert_eq!((&p["id"], &p["name"], &p["when"]), (&json!("backup"), &json!("备份"), &json!("每 1 小时")));
    assert!(p.get("command").is_none() && p["sig"].is_string(), "{p}");
    assert!(cron::load(&r.dir).unwrap().0.find("say").is_some());
    // This machine's app approved it (it writes the record itself): the file follows, noted as the owner's.
    let f = cron::load(&r.dir).unwrap().0;
    Approved::add(&r.ap, f.find("backup").unwrap()).unwrap();
    let l = look(&r.dir, Some(&r.ap), Some(&say), false, T + 1, &[], 2).unwrap();
    assert!(l.pending.is_empty());
    assert_eq!(cron::load(&r.dir).unwrap().0.find("backup").unwrap().approval, Some(Approval::Ok));
    assert!(std::fs::read_to_string(r.dir.join(cron::EDITS)).unwrap().contains("\"approve\""));
    let l = look(&r.dir, Some(&r.ap), Some(&say), false, T + 15 * 60_000 + 1, &[], 2).unwrap();
    assert_eq!(l.acts, [Act::Line { id: "say".into(), message: "巡检".into() }]);
    let l = look(&r.dir, Some(&r.ap), Some(&say), false, T + 60 * 60_000 + 1, &["say".into()], 2).unwrap();
    assert!(matches!(&l.acts[..], [Act::Command { job }] if job.id == "backup"), "{:?}", l.acts);
    // A line decided and not sent comes back at the next component's first look.
    let l = look(&r.dir, Some(&r.ap), Some(&say), true, T + 60 * 60_000 + 2, &[], 2).unwrap();
    assert_eq!(l.acts, [Act::Line { id: "say".into(), message: "巡检".into() }]);
    // An old say a new check refuses is said.
    let bad = json!({"every_minutes": 5, "text": "a\u{7}b"});
    let l = look(&r.dir, Some(&r.ap), Some(&bad), true, T + 60 * 60_000 + 3, &[], 2).unwrap();
    assert!(l.problem.as_ref().is_some_and(|p| p.say.contains("定时送话")), "{:?}", l.problem);
}

/// Jobs left out of `cron.json` are said with their count, and the code of those words (i18n spec §2.3).
#[test]
fn jobs_left_out_are_said_with_a_code() {
    let r = rig();
    let jobs = json!([line_job("ok", "1h"), line_job("../x", "1h"), line_job("ok", "1h")]);
    std::fs::write(r.dir.join(cron::FILE), json!({"version": 1, "jobs": jobs}).to_string()).unwrap();
    let p = r.look(T).problem.unwrap();
    assert_eq!(p.say, "cron.json 里有 2 条任务写得不对，没有管它们；用 rapp host cron 或 Host 设置重新加");
    assert_eq!(Coded::list(&p.say_codes), json!([{"code": "comp_cron_ignored", "args": {"n": 2}}]));
}

/// A failure of `host_cron` says its code beside its words (i18n spec §2.3); words of another part have none.
#[test]
fn a_failure_has_its_code() {
    let r = rig();
    r.act("put", None, Some(""), Some(json!([cmd_job("mine", "make")]))).unwrap();
    let a = |id: Option<&str>, rev: Option<&str>| act_at_from(&r.dir, Some(&r.ap), "approve", id, rev, None, T, None).unwrap_err().reply();
    assert_eq!(a(Some("mine"), None), json!({"ok": false, "error": NO_REV, "code": "cron_no_rev", "args": {}}));
    assert_eq!(a(Some("mine"), Some("x")), json!({"ok": false, "error": CHANGED, "code": "cron_changed", "args": {}}));
    assert_eq!(a(Some("gone"), Some("x")), json!({"ok": false, "error": "没有 id 是 gone 的任务", "code": "cron_no_job", "args": {"id": "gone"}}));
    assert_eq!(a(None, None)["code"], "cron_no_id");
    let bad = a(Some("Bad"), None);
    assert_eq!((&bad["code"], &bad["args"]), (&json!("cron_bad_id"), &json!({"id": "\"Bad\""})));
    assert_eq!(bad["error"], format!("{}：\"Bad\"", cron::ID_RULE));
    let wrong = act_at_from(&r.dir, Some(&r.ap), "zq", None, None, None, T, None).unwrap_err().reply();
    assert_eq!(wrong["code"], "cron_bad_act");
    assert_eq!(Fail::from("x").reply(), json!({"ok": false, "error": "x"}));
}

#[test]
fn an_approval_from_another_device_records_where_it_came_from() {
    let r = rig();
    r.host(|f| f.add(cmd_job("backup", "make backup"), Who::Host, T));
    let sig = r.job(&r.list(), "backup")["sig"].as_str().unwrap().to_string();
    let by = json!({"by": "1a2b3c4d", "name": "mac-b", "id": "234567891", "peer": "127.0.0.1:1", "path": "lan"});
    let from = approver(&by, Some("desktop"));
    assert_eq!(from, json!({"via": "device", "fp": "1a2b3c4d", "device": "mac-b", "id": "234567891", "ui": "desktop"}));
    // A screen it does not know, or none: left out; the rest is the connection's.
    assert!(approver(&by, Some("phone\n伪造")).get("ui").is_none());
    assert!(approver(&by, None).get("ui").is_none());
    act_at_from(&r.dir, Some(&r.ap), "approve", Some("backup"), Some(&sig), None, T, Some(&from)).unwrap();
    let edits = std::fs::read_to_string(r.dir.join(cron::EDITS)).unwrap();
    let line: Value = serde_json::from_str(edits.lines().last().unwrap()).unwrap();
    assert_eq!((&line["act"], &line["by"], &line["from"]), (&json!("approve"), &json!("owner"), &from), "{line}");
    // This machine's app wrote its record itself: noted at the next look as approved in the app.
    r.host(|f| f.add(cmd_job("other", "make other"), Who::Host, T));
    let f = cron::load(&r.dir).unwrap().0;
    Approved::add(&r.ap, f.find("other").unwrap()).unwrap();
    r.look(T + 1);
    let edits = std::fs::read_to_string(r.dir.join(cron::EDITS)).unwrap();
    let line: Value = serde_json::from_str(edits.lines().last().unwrap()).unwrap();
    assert_eq!((&line["jobId"], &line["from"]), (&json!("other"), &json!({"via": "app"})), "{line}");
}

#[test]
fn only_a_person_approves() {
    let op = |act: &str| Op::HostCron { act: act.into(), job: Some("b".into()), rev: Some("s".into()), jobs: None, ui: None };
    assert!(refused(&op("approve"), true));
    assert!(!refused(&op("approve"), false), "another device, key-trusted");
    assert!(!refused(&op("reject"), true), "no is always fine");
    // A list may come from anywhere: it approves nothing (writing_a_list_approves_nothing).
    assert!(!refused(&op("put"), true));
}

#[test]
fn the_wake_reason_carries_the_last_lines() {
    let r = Ran { id: "b".into(), ok: false, started_ms: 0, ended_ms: 0, exit: Some(2), summary: Some((1..=12).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n")), how: Some("退出码 2".into()) };
    assert_eq!(wake_reason(&r), "定时任务 b 出错了（退出码 2）：l3 ⏎ l4 ⏎ l5 ⏎ l6 ⏎ l7 ⏎ l8 ⏎ l9 ⏎ l10 ⏎ l11 ⏎ l12");
    assert_eq!(wake_reason(&Ran { summary: None, ..r.clone() }), "定时任务 b 出错了（退出码 2），没有输出");
    let long = wake_reason(&Ran { summary: Some("字".repeat(1000)), ..r.clone() });
    assert!(long.len() < 900 && long.contains('…'), "{}", long.len());
    // Nothing that moves the Host's cursor or sends early.
    let w = wake_reason(&Ran { summary: Some("a\rb\u{1b}[2Jc\td".into()), ..r });
    assert!(!w.chars().any(char::is_control), "{w:?}");
}

#[test]
fn a_failure_wakes_the_host_once_an_hour() {
    let r = rig();
    let dir = &r.dir;
    r.host(|f| f.add(cmd_job("b", "false"), Who::Owner, T));
    let ran = |ok: bool, at: i64| Ran { id: "b".into(), ok, started_ms: at, ended_ms: at, exit: Some(1), summary: Some("boom".into()), how: Some("退出码 1".into()) };
    assert!(finished(dir, &ran(false, T), true).unwrap());
    assert!(!finished(dir, &ran(false, T + 60_000), true).unwrap());
    assert_eq!(round::wakes(dir), ["定时任务 b 出错了（退出码 1）：boom"]);
    assert!(!finished(dir, &ran(true, T + 120_000), true).unwrap());
    let runs = cron::runs(dir, Some("b"), 10);
    assert_eq!(runs.iter().map(|r| r.status.as_str()).collect::<Vec<_>>(), ["ok", "error", "error"]);
}

#[test]
fn a_command_once_wakes_when_it_fails_and_is_then_gone() {
    let r = rig();
    let at = |id: &str, delete: Option<bool>| Job { schedule: Schedule::At { at: "2027-01-01T09:00".into() }, delete_after_run: delete, ..cmd_job(id, "false") };
    r.host(|f| {
        f.add(at("o", None), Who::Host, T)?;
        f.add(at("k", Some(false)), Who::Host, T)
    });
    let failed = |id: &str| Ran { id: id.into(), ok: false, started_ms: T, ended_ms: T, exit: Some(1), summary: None, how: Some("退出码 1".into()) };
    assert!(finished(&r.dir, &failed("o"), true).unwrap(), "the Host hears of it");
    assert!(round::wakes(&r.dir)[0].contains("定时任务 o 出错了"));
    let f = cron::load(&r.dir).unwrap().0;
    assert!(f.find("o").is_none(), "removed once it ran");
    // Kept: stopped. Stopped by its component: no wake.
    assert!(!finished(&r.dir, &failed("k"), false).unwrap());
    assert!(!cron::load(&r.dir).unwrap().0.find("k").unwrap().enabled);
}

#[test]
fn one_run_of_a_job_at_a_time_and_two_in_all() {
    let _one = RUNNING_TESTS.blocking_lock();
    let g = Guard::new();
    assert!(g.claim("zq-a"));
    assert!(!g.claim("zq-a"), "already running");
    assert!(running_ids().contains(&"zq-a".to_string()));
    let other = Guard::new();
    assert!(other.claim("zq-b"), "another component's: counted all the same");
    assert!(!g.claim("zq-c"), "two in all");
    assert_eq!(free(), 0);
    assert!(!release("zq-a"));
    drop(other);
    assert!(release("zq-b"), "its component went: stopped");
    assert_eq!(free(), MAX_RUNNING);
}

#[cfg(unix)]
#[tokio::test]
async fn a_component_that_goes_stops_its_commands() {
    let _one = RUNNING_TESTS.lock().await;
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().to_path_buf();
    cron::change(&dir, None, |f| f.add(cmd_job("zq-slow", "sleep 30 & sleep 30"), Who::Host, T)).unwrap();
    let g = Guard::new();
    assert!(g.claim("zq-slow"));
    let job = cron::load(&dir).unwrap().0.find("zq-slow").unwrap().clone();
    let at = std::time::Instant::now();
    let h = tokio::spawn(run_for(dir.clone(), job, 1, Vec::new()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(g);
    let (r, woke) = h.await.unwrap();
    assert!(at.elapsed() < Duration::from_secs(10), "{:?}", at.elapsed());
    assert_eq!((r.ok, r.how.as_deref(), woke), (false, Some(STOPPED), false));
    assert!(round::wakes(&dir).is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn commands_run_and_end() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().to_path_buf();
    let r = run(dir.clone(), cmd_job("a", "echo hi; echo \"$RAPP_CRON_JOB\" >&2")).await;
    assert_eq!((r.ok, r.exit, r.summary.as_deref()), (true, Some(0), Some("hi")));
    let r = run(dir.clone(), cmd_job("b", "echo bad >&2; exit 3")).await;
    assert_eq!((r.ok, r.exit, r.summary.as_deref(), r.how.as_deref()), (false, Some(3), Some("bad"), Some("退出码 3")));
    let r = run(dir.clone(), cmd_job("c", "echo NO_REPLY")).await;
    assert_eq!((r.ok, r.summary), (true, None));
    let r = run(dir.clone(), cmd_job("d", "pwd")).await;
    assert_eq!(std::fs::canonicalize(r.summary.unwrap()).unwrap(), std::fs::canonicalize(&dir).unwrap(), "in the Host's directory");
    let mut slow = cmd_job("e", "sleep 30 & sleep 30");
    slow.timeout_seconds = Some(1);
    let at = std::time::Instant::now();
    let r = run(dir.clone(), slow).await;
    assert!(!r.ok && r.how.as_deref() == Some("超过 1 秒，已停掉"), "{r:?}");
    assert!(at.elapsed() < Duration::from_secs(10), "{:?}", at.elapsed());
    let argv = Job { payload: Payload::Command { command: None, argv: Some(vec!["printf".into(), "%s-%s".into(), "a b".into(), "$HOME".into()]), cwd: None, env: None }, ..line_job("f", "1h") };
    assert_eq!(run(dir.clone(), argv).await.summary.as_deref(), Some("a b-$HOME"), "not through a shell");
    let r = run(dir.clone(), Job { payload: Payload::Command { command: None, argv: Some(vec!["/zq/none".into()]), cwd: None, env: None }, ..line_job("g", "1h") }).await;
    assert!(!r.ok && r.how.as_deref().is_some_and(|h| h.starts_with("启动不了")), "{r:?}");
}

/// SF-261213-31 ④: an approved command runs walled off from rApp's `local/`: it reads none of the keys, writes no approval,
/// even through a script the Host changed after the approval. `ipc.token` and the socket stay open, for `rapp` (as in
/// the Host's own sandbox); the rest of the disk as before.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn an_approved_command_reaches_nothing_of_local() {
    // In a sandbox already (a crew's, SF-261213-31 ③): macOS lets no second one in, so nothing here can be tried.
    let nested = std::process::Command::new("/usr/bin/sandbox-exec").args(["-p", "(version 1)(allow default)", "/usr/bin/true"]).output();
    if nested.is_ok_and(|o| !o.status.success() && String::from_utf8_lossy(&o.stderr).contains("Operation not permitted")) {
        eprintln!("skipped: in a sandbox already, sandbox-exec cannot start another");
        return;
    }
    let t = tempfile::tempdir().unwrap();
    let (dir, local) = (t.path().join("h"), t.path().join("local"));
    std::fs::create_dir_all(local.join(APPROVED)).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(local.join("device.key"), "zq-secret-key").unwrap();
    std::fs::write(local.join("ipc.token"), "tok").unwrap();
    // The script an approved job calls; the Host may change it any time.
    std::fs::write(dir.join("job.sh"), format!("cat '{0}/device.key'; touch '{0}/host-cron/other'; echo done", local.display())).unwrap();
    let walls = vec![local.clone()];
    let r = run_in(dir.clone(), cmd_job("a", "sh job.sh"), &walls).await;
    assert!(!r.summary.as_deref().unwrap_or("").contains("zq-secret-key"), "{r:?}");
    assert!(!local.join(APPROVED).join("other").exists(), "{r:?}");
    let r = run_in(dir.clone(), cmd_job("b", &format!("cat '{}/device.key'", local.display())), &walls).await;
    assert!(!r.ok, "{r:?}");
    let r = run_in(dir.clone(), cmd_job("c", &format!("echo x > '{}/host-cron/c'", local.display())), &walls).await;
    assert!(!r.ok && !local.join(APPROVED).join("c").exists(), "{r:?}");
    let r = run_in(dir.clone(), cmd_job("d", &format!("ls '{}'", local.display())), &walls).await;
    assert!(!r.ok, "not even what is there: {r:?}");
    // What `rapp` needs, and everything else, as before.
    let r = run_in(dir.clone(), cmd_job("e", &format!("cat '{}/ipc.token'", local.display())), &walls).await;
    assert_eq!((r.ok, r.summary.as_deref()), (true, Some("tok")), "{r:?}");
    let r = run_in(dir.clone(), cmd_job("f", "echo hi > out.txt && cat out.txt"), &walls).await;
    assert_eq!((r.ok, r.summary.as_deref()), (true, Some("hi")), "{r:?}");
    let argv = Job { payload: Payload::Command { command: None, argv: Some(vec!["/bin/cat".into(), local.join("device.key").display().to_string()]), cwd: None, env: None }, ..line_job("g", "1h") };
    let r = run_in(dir.clone(), argv, &walls).await;
    assert!(!r.ok && !r.summary.as_deref().unwrap_or("").contains("zq-secret-key"), "an argv too: {r:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn a_component_that_goes_stops_its_commands_windows() {
    let _one = RUNNING_TESTS.lock().await;
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().to_path_buf();
    cron::change(&dir, None, |f| f.add(cmd_job("zq-slow", "ping -n 30 127.0.0.1 >nul"), Who::Host, T)).unwrap();
    let g = Guard::new();
    assert!(g.claim("zq-slow"));
    let job = cron::load(&dir).unwrap().0.find("zq-slow").unwrap().clone();
    let at = std::time::Instant::now();
    let h = tokio::spawn(run_for(dir.clone(), job, 1, Vec::new()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(g);
    let (r, woke) = h.await.unwrap();
    assert!(at.elapsed() < Duration::from_secs(10), "{:?}", at.elapsed());
    assert_eq!((r.ok, r.how.as_deref(), woke), (false, Some(STOPPED), false));
    assert!(round::wakes(&dir).is_empty());
}

#[cfg(windows)]
#[tokio::test]
async fn commands_run_and_end_windows() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().to_path_buf();
    let r = run(dir.clone(), cmd_job("a", "echo hi& echo %RAPP_CRON_JOB% 1>&2")).await;
    assert_eq!((r.ok, r.exit, r.summary.as_deref()), (true, Some(0), Some("hi")));
    let r = run(dir.clone(), cmd_job("b", "echo bad 1>&2& exit /b 3")).await;
    assert_eq!((r.ok, r.exit, r.summary.as_deref(), r.how.as_deref()), (false, Some(3), Some("bad"), Some("退出码 3")));
    let r = run(dir.clone(), cmd_job("c", "echo NO_REPLY")).await;
    assert_eq!((r.ok, r.summary), (true, None));
    let r = run(dir.clone(), cmd_job("d", "cd")).await;
    assert_eq!(std::fs::canonicalize(r.summary.unwrap()).unwrap(), std::fs::canonicalize(&dir).unwrap(), "in the Host's directory");
    let mut slow = cmd_job("e", "ping -n 30 127.0.0.1 >nul");
    slow.timeout_seconds = Some(1);
    let at = std::time::Instant::now();
    let r = run(dir.clone(), slow).await;
    assert!(!r.ok && r.how.as_deref() == Some("超过 1 秒，已停掉"), "{r:?}");
    assert!(at.elapsed() < Duration::from_secs(10), "{:?}", at.elapsed());
    let argv = Job {
        payload: Payload::Command {
            command: None,
            argv: Some(vec!["cmd.exe".into(), "/d".into(), "/c".into(), "echo".into(), "a b".into()]),
            cwd: None,
            env: None,
        },
        ..line_job("f", "1h")
    };
    assert_eq!(run(dir.clone(), argv).await.summary.as_deref(), Some("\"a b\""));
    let r = run(dir.clone(), Job { payload: Payload::Command { command: None, argv: Some(vec![r"C:\zq\none.exe".into()]), cwd: None, env: None }, ..line_job("g", "1h") }).await;
    assert!(!r.ok && r.how.as_deref().is_some_and(|h| h.starts_with("启动不了")), "{r:?}");
}

#[test]
fn an_id_never_leaves_its_folder() {
    let r = rig();
    let local = r.ap.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&local).unwrap();
    std::fs::write(local.join("trust.json"), "{}").unwrap();
    // The Host writes a job whose id climbs out, and says no to it through the local IPC.
    let bad = Job { id: "../trust.json".into(), ..cmd_job("x", "true") };
    let raw = json!({"version": 1, "jobs": [serde_json::to_value(&bad).unwrap()]});
    std::fs::write(r.dir.join(cron::FILE), raw.to_string()).unwrap();
    assert!(r.act("reject", Some("../trust.json"), None, None).is_err());
    assert!(r.act("approve", Some("../trust.json"), Some("x"), None).is_err());
    assert!(r.act("run", Some("../trust.json"), None, None).is_err());
    assert!(local.join("trust.json").exists(), "left alone");
    for id in ["../trust.json", "/tmp/x", "", &"a".repeat(41), "a/b", "A"] {
        assert!(Approved::revoke(&r.ap, id).is_err(), "{id}");
        assert!(Approved::add(&r.ap, &Job { id: id.into(), ..cmd_job("x", "true") }).is_err(), "{id}");
    }
    assert!(local.join("trust.json").exists());
    // A file there that is no job's is not one.
    std::fs::create_dir_all(&r.ap).unwrap();
    std::fs::write(r.ap.join("Bad.Name"), "x").unwrap();
    assert!(r.approved().0.is_empty());
}

#[test]
fn a_command_once_cut_short_by_a_restart_is_not_left_hanging() {
    let r = rig();
    let at = chrono::DateTime::from_timestamp_millis(T + 10 * 60_000).unwrap().with_timezone(&chrono::Local).format("%Y-%m-%dT%H:%M:%S").to_string();
    let once = Job { schedule: Schedule::At { at }, ..cmd_job("o", "sleep 100") };
    r.host(|f| f.add(once, Who::Host, T));
    r.approve("o").unwrap();
    r.look(T);
    // Its time: it starts, then the service goes away before it ends.
    assert!(matches!(&r.look(T + 10 * 60_000).acts[..], [Act::Command { .. }]));
    // A new component, and it is not running: it ran as far as it got.
    let l = look(&r.dir, Some(&r.ap), None, true, T + 11 * 60_000, &[], 2).unwrap();
    assert!(l.acts.is_empty(), "{:?}", l.acts);
    assert!(cron::load(&r.dir).unwrap().0.find("o").is_none());
    assert_eq!(cron::runs(&r.dir, Some("o"), 5)[0].status, "error");
}

#[test]
fn a_command_that_ends_any_way_frees_its_place() {
    let _one = RUNNING_TESTS.blocking_lock();
    let g = Guard::new();
    assert!(g.claim("zq-panic"));
    {
        let _held = Holding::new("zq-panic");
        // As if its run panicked: dropped without finishing.
    }
    assert!(!running_ids().contains(&"zq-panic".to_string()));
    assert!(g.claim("zq-panic"));
    assert!(!Holding::new("zq-panic").finish());
}

/// Linux (linux-parity #14): a command job runs under bubblewrap with rApp's `local/` covered by an empty tmpfs, as
/// sandbox-exec walls it off on a Mac; `ipc.token` and `ipc.sock` are put back so that `rapp` works. Each wall as written
/// and as it is once its links are followed; the rest of the system is as it is, devices too.
#[test]
fn linux_walls_local_off_with_bubblewrap() {
    let d = tempfile::tempdir().unwrap();
    let local = d.path().join("local");
    std::fs::create_dir(&local).unwrap();
    let link = d.path().join("ln");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&local, &link).unwrap();
    let real = std::fs::canonicalize(&local).unwrap();
    let args: Vec<String> = bwrap_wall(std::slice::from_ref(&link), "sh", &["-lc".into(), "rapp ls".into()]).iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let mut want = vec!["--die-with-parent".to_string(), "--dev-bind".into(), "/".into(), "/".into()];
    for w in [&link, &real] {
        want.extend(["--tmpfs".into(), s(w)]);
        want.extend(["--ro-bind-try".into(), s(&w.join("ipc.token")), s(&w.join("ipc.token"))]);
        want.extend(["--bind-try".into(), s(&w.join("ipc.sock")), s(&w.join("ipc.sock"))]);
    }
    want.extend(["--".into(), "sh".into(), "-lc".into(), "rapp ls".into()]);
    assert_eq!(args, want);
}
