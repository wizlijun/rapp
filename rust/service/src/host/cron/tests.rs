use super::*;
use rapp_patrol::cron::{Schedule, Who};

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

#[test]
fn the_owners_list_and_approvals() {
    let t = tempfile::tempdir().unwrap();
    let (dir, ap) = (t.path().join("h"), t.path().join("local").join(APPROVED));
    std::fs::create_dir_all(&dir).unwrap();
    let v = act_at(&dir, Some(&ap), "list", None, None, None, T).unwrap();
    assert_eq!((&v["ok"], &v["rev"], &v["jobs"]), (&json!(true), &Value::Null, &json!([])));
    // No file yet: put at "".
    let jobs = json!([line_job("e", "30m"), cmd_job("mine", "make")]);
    let v = act_at(&dir, Some(&ap), "put", None, Some(""), Some(jobs.clone()), T).unwrap();
    assert_eq!(v["ok"], true, "{v}");
    let rev = v["rev"].as_str().unwrap().to_string();
    assert_eq!(v["jobs"][1]["approval"], "ok", "the owner's own command: {v}");
    assert!(Approved::load(Some(&ap)).has(&cron::load(&dir).unwrap().0.jobs[1]));
    // At an old revision: stale, with what is there now.
    let v = act_at(&dir, Some(&ap), "put", None, Some(""), Some(json!([])), T).unwrap();
    assert_eq!((&v["ok"], &v["error"], &v["rev"]), (&json!(false), &json!("stale"), &json!(rev)));
    assert!(act_at(&dir, Some(&ap), "put", None, None, Some(json!([])), T).is_err(), "rev required");

    // The Host adds one; another device approves it.
    cron::change(&dir, None, |f| f.add(cmd_job("backup", "make backup"), Who::Host, T)).unwrap();
    let v = act_at(&dir, Some(&ap), "list", None, None, None, T).unwrap();
    let b = v["jobs"].as_array().unwrap().iter().find(|j| j["id"] == "backup").unwrap().clone();
    assert_eq!(b["approval"], "pending");
    assert!(b["sig"].is_string());
    assert_eq!(act_at(&dir, Some(&ap), "approve", Some("backup"), Some("not-what-was-seen"), None, T), Err(CHANGED.into()));
    let v = act_at(&dir, Some(&ap), "approve", Some("backup"), b["sig"].as_str(), None, T).unwrap();
    let b = v["jobs"].as_array().unwrap().iter().find(|j| j["id"] == "backup").unwrap().clone();
    assert_eq!(b["approval"], "ok", "{v}");
    // 不要 on another: stopped as the owner's.
    act_at(&dir, Some(&ap), "reject", Some("mine"), None, None, T).unwrap();
    let f = cron::load(&dir).unwrap().0;
    assert!(f.find("mine").unwrap().owner_stopped());
    act_at(&dir, Some(&ap), "run", Some("e"), None, None, T).unwrap();
    assert!(cron::load_state(&dir).jobs["e"].run_now);
    assert!(act_at(&dir, Some(&ap), "approve", None, None, None, T).is_err());
    assert!(act_at(&dir, Some(&ap), "zq", None, None, None, T).is_err());
    let edits = std::fs::read_to_string(dir.join(cron::EDITS)).unwrap();
    assert!(edits.contains("\"approve\"") && edits.contains("\"reject\"") && edits.contains("\"owner\""), "{edits}");
}

#[test]
fn a_look_runs_what_is_approved_and_shows_what_waits() {
    let t = tempfile::tempdir().unwrap();
    let (dir, ap) = (t.path().join("h"), t.path().join("local").join(APPROVED));
    std::fs::create_dir_all(&dir).unwrap();
    cron::change(&dir, None, |f| f.add(cmd_job("backup", "make backup"), Who::Host, T)).unwrap();
    // The component's say becomes the job say, once.
    let say = json!({"every_minutes": 15, "text": "巡检"});
    let l = look(&dir, Some(&ap), Some(&say), true, T, &[], 2).unwrap();
    assert!(l.sends && l.acts.is_empty());
    assert_eq!(l.pending.len(), 1);
    assert_eq!((&l.pending[0]["id"], &l.pending[0]["command"], &l.pending[0]["when"]), (&json!("backup"), &json!("make backup"), &json!("每 1 小时")));
    assert!(cron::load(&dir).unwrap().0.find("say").is_some());
    // This machine's app approved it (it writes the record itself): the file follows, and it runs from its next time.
    let f = cron::load(&dir).unwrap().0;
    Approved::add(&ap, &[f.find("backup").unwrap()]).unwrap();
    let l = look(&dir, Some(&ap), Some(&say), false, T + 1, &[], 2).unwrap();
    assert!(l.pending.is_empty());
    assert_eq!(cron::load(&dir).unwrap().0.find("backup").unwrap().approval, Some(Approval::Ok));
    let l = look(&dir, Some(&ap), Some(&say), false, T + 15 * 60_000 + 1, &[], 2).unwrap();
    assert_eq!(l.acts, [Act::Line { id: "say".into(), message: "巡检".into() }]);
    let l = look(&dir, Some(&ap), Some(&say), false, T + 60 * 60_000 + 1, &["say".into()], 2).unwrap();
    assert!(matches!(&l.acts[..], [Act::Command { job }] if job.id == "backup"), "{:?}", l.acts);
    // The Host changed the command after it was approved: it waits again.
    cron::change(&dir, None, |f| f.edit("backup", cron::Patch { payload: Some(cmd_job("backup", "rm -rf x").payload), ..Default::default() }, Who::Host, T)).unwrap();
    // A hand-edited approval does not count.
    cron::change(&dir, None, |f| f.approve("backup").map(drop)).unwrap();
    let l = look(&dir, Some(&ap), Some(&say), false, T + 3 * 60 * 60_000, &[], 2).unwrap();
    assert_eq!(l.pending.len(), 1, "{l:?}");
}

#[test]
fn only_the_app_approves() {
    let op = |act: &str| Op::HostCron { act: act.into(), job: Some("b".into()), rev: None, jobs: None };
    assert!(refused(&op("approve"), true));
    assert!(!refused(&op("approve"), false), "another device, key-trusted");
    assert!(!refused(&op("reject"), true), "no is always fine");
    assert!(!refused(&op("put"), true));
}

#[test]
fn the_wake_reason_carries_the_last_lines() {
    let r = Ran { id: "b".into(), ok: false, started_ms: 0, ended_ms: 0, exit: Some(2), summary: Some((1..=12).map(|i| format!("l{i}")).collect::<Vec<_>>().join("\n")), how: Some("退出码 2".into()) };
    assert_eq!(wake_reason(&r), "定时任务 b 出错了（退出码 2）：l3 ⏎ l4 ⏎ l5 ⏎ l6 ⏎ l7 ⏎ l8 ⏎ l9 ⏎ l10 ⏎ l11 ⏎ l12");
    assert_eq!(wake_reason(&Ran { summary: None, ..r.clone() }), "定时任务 b 出错了（退出码 2），没有输出");
    let long = wake_reason(&Ran { summary: Some("字".repeat(1000)), ..r });
    assert!(long.len() < 900 && long.contains('…'), "{}", long.len());
}

#[test]
fn a_failure_wakes_the_host_once_an_hour() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    cron::change(dir, None, |f| f.add(cmd_job("b", "false"), Who::Owner, T)).unwrap();
    let r = |ok: bool, at: i64| Ran { id: "b".into(), ok, started_ms: at, ended_ms: at, exit: Some(1), summary: Some("boom".into()), how: Some("退出码 1".into()) };
    assert!(finished(dir, &r(false, T)).unwrap());
    assert!(!finished(dir, &r(false, T + 60_000)).unwrap());
    assert_eq!(round::wakes(dir), ["定时任务 b 出错了（退出码 1）：boom"]);
    assert!(!finished(dir, &r(true, T + 120_000)).unwrap());
    let runs = cron::runs(dir, Some("b"), 10);
    assert_eq!(runs.iter().map(|r| r.status.as_str()).collect::<Vec<_>>(), ["ok", "error", "error"]);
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
