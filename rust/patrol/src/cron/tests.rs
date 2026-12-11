use super::*;
use chrono::{TimeZone, Utc};

/// 2026-12-11 00:00 UTC: 09:00 at UTC+9, a Friday.
fn t0() -> i64 {
    Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap().timestamp_millis()
}

const MIN: i64 = 60_000;
const HOUR: i64 = 60 * MIN;
const DAY: i64 = 24 * HOUR;

fn daily(id: &str, expr: &str) -> Job {
    Job::line(id, "", Schedule::Cron { expr: expr.into(), tz: Some("UTC+9".into()) }, "读日报")
}

fn every(id: &str, e: &str) -> Job {
    Job::line(id, "", Schedule::Every { every: e.into() }, "巡检")
}

fn command(id: &str, c: &str) -> Job {
    Job {
        payload: Payload::Command { command: Some(c.into()), argv: None, cwd: None, env: None },
        ..Job::line(id, "", Schedule::Every { every: "1h".into() }, "x")
    }
}

fn file_of(jobs: Vec<Job>) -> CronFile {
    CronFile { jobs, ..CronFile::default() }
}

fn yes(_: &Job) -> bool {
    true
}

fn no(_: &str) -> bool {
    false
}

fn look(f: &CronFile, st: &mut CronState, at: i64) -> Vec<Act> {
    decide(f, st, at, &yes, &no, 2).acts
}

fn line(id: &str) -> Act {
    Act::Line { id: id.into(), message: "读日报".into() }
}

#[test]
fn a_daily_job_runs_at_its_time_once() {
    let f = file_of(vec![daily("d", "0 10 * * *")]);
    let mut st = CronState::default();
    assert_eq!(look(&f, &mut st, t0()), [], "first look: its time is worked out");
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + HOUR));
    assert_eq!(look(&f, &mut st, t0() + HOUR - 1), []);
    assert_eq!(look(&f, &mut st, t0() + HOUR + 20_000), [line("d")]);
    assert_eq!(look(&f, &mut st, t0() + HOUR + 50_000), [], "once");
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + HOUR + DAY));
}

#[test]
fn missed_times_are_made_up_once_the_same_day_only() {
    let f = file_of(vec![daily("d", "0 * * * *")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0() + MIN);
    // Asleep from 09:01 to 13:30: one line for 10:00 to 13:00.
    assert_eq!(look(&f, &mut st, t0() + 4 * HOUR + 30 * MIN), [line("d")]);
    assert_eq!(look(&f, &mut st, t0() + 4 * HOUR + 31 * MIN), []);
    // Asleep past midnight (UTC+9) into the next day at 00:30: 00:00 is today's, made up.
    assert_eq!(look(&f, &mut st, t0() + 15 * HOUR + 30 * MIN), [line("d")]);

    let f = file_of(vec![daily("d", "0 22 * * *")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    // 22:00 missed, seen at 08:00 the next day: not made up.
    let skipped = look(&f, &mut st, t0() + 23 * HOUR);
    assert_eq!(skipped, [Act::Skip { id: "d".into(), why: "错过了，过了当天不补".into() }]);
    assert_eq!(st.jobs["d"].last_run_status.as_deref(), Some("skipped"));
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + 13 * HOUR + DAY), "tonight's");
}

#[test]
fn skip_missed_makes_up_nothing() {
    let mut f = file_of(vec![daily("d", "0 10 * * *")]);
    f.skip_missed = true;
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    assert_eq!(look(&f, &mut st, t0() + HOUR + 4 * MIN), [line("d")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    assert!(matches!(&look(&f, &mut st, t0() + HOUR + 6 * MIN)[..], [Act::Skip { .. }]));
}

#[test]
fn every_job_and_its_hours() {
    let f = file_of(vec![every("e", "30m")]);
    let mut st = CronState::default();
    assert_eq!(look(&f, &mut st, t0()), []);
    assert_eq!(look(&f, &mut st, t0() + 30 * MIN), [Act::Line { id: "e".into(), message: "巡检".into() }]);
    // Asleep for a day: one, then 30 minutes from then.
    assert_eq!(look(&f, &mut st, t0() + 2 * DAY).len(), 1);
    assert_eq!(st.jobs["e"].next_run_at_ms, Some(t0() + 2 * DAY + 30 * MIN));

    // Only 09:00–10:00 at UTC+9; a span past midnight works too.
    let mut j = daily("h", "*/30 * * * *");
    j.active_hours = Some(ActiveHours { start: "09:00".into(), end: "10:00".into() });
    let f = file_of(vec![j]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    assert_eq!(look(&f, &mut st, t0() + 30 * MIN), [line("h")]);
    assert!(matches!(&look(&f, &mut st, t0() + 60 * MIN)[..], [Act::Skip { why, .. }] if why == "不在时段里"));
    let night = ActiveHours { start: "22:00".into(), end: "06:00".into() };
    let at = |h, m| chrono::NaiveTime::from_hms_opt(h, m, 0).unwrap();
    assert!(night.holds(at(23, 0)) && night.holds(at(5, 59)) && !night.holds(at(6, 0)) && !night.holds(at(12, 0)));
}

#[test]
fn a_line_still_waiting_takes_the_next_time_in() {
    let f = file_of(vec![every("e", "10m")]);
    let mut st = CronState::default();
    decide(&f, &mut st, t0(), &yes, &no, 2);
    let d = decide(&f, &mut st, t0() + 10 * MIN, &yes, &|_| true, 2);
    assert_eq!(d.acts, []);
    assert_eq!(st.jobs["e"].next_run_at_ms, Some(t0() + 20 * MIN));
}

#[test]
fn commands_wait_for_approval_and_for_room() {
    let f = file_of(vec![command("a", "true"), command("b", "true"), command("c", "true")]);
    let mut st = CronState::default();
    let d = decide(&f, &mut st, t0(), &|j| j.id != "c", &no, 2);
    assert_eq!(d.pending.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(), ["c"]);
    assert!(st.jobs["c"].next_run_at_ms.is_none());
    // Approved later: from its next time after that.
    decide(&f, &mut st, t0() + 30 * MIN, &yes, &no, 2);
    assert_eq!(st.jobs["c"].next_run_at_ms, Some(t0() + 90 * MIN));
    // At most 2 at a time: the third waits for the next look, still due.
    let mut st = CronState::default();
    decide(&f, &mut st, t0(), &yes, &no, 2);
    let d = decide(&f, &mut st, t0() + HOUR, &yes, &no, 2);
    assert_eq!(d.acts.len(), 2);
    assert_eq!(decide(&f, &mut st, t0() + HOUR + 1, &yes, &no, 0).acts, []);
    let d = decide(&f, &mut st, t0() + HOUR + 2, &yes, &no, 1);
    assert!(matches!(&d.acts[..], [Act::Command { job }] if job.id == "c"), "{:?}", d.acts);
}

#[test]
fn run_now_and_at_jobs() {
    let f = file_of(vec![daily("d", "0 10 * * *")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    st.jobs.get_mut("d").unwrap().run_now = true;
    assert_eq!(look(&f, &mut st, t0() + MIN), [line("d")]);
    assert_eq!(look(&f, &mut st, t0() + 2 * MIN), []);
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + HOUR), "its own time stays");

    let soon = sched::Zone::Local.wall(t0() + 10 * MIN).format("%Y-%m-%dT%H:%M:%S").to_string();
    let once = Job { delete_after_run: None, ..Job::line("o", "", Schedule::At { at: soon }, "提醒") };
    let f = file_of(vec![once.clone()]);
    let mut st = CronState::default();
    assert_eq!(decide(&f, &mut st, t0(), &yes, &no, 2).acts, []);
    let d = decide(&f, &mut st, t0() + 10 * MIN, &yes, &no, 2);
    assert_eq!(d.acts, [Act::Line { id: "o".into(), message: "提醒".into() }]);
    assert!(d.spent.is_empty(), "removed once it went, not before");
    assert_eq!(st.jobs["o"].queued.as_deref(), Some("提醒"), "a line waiting is kept over a restart");
    assert_eq!(decide(&f, &mut st, t0() + 11 * MIN, &yes, &no, 2).acts, [], "once");
    // Kept: it does not run again.
    let f = file_of(vec![Job { delete_after_run: Some(false), ..once }]);
    let mut st = CronState::default();
    let d = decide(&f, &mut st, t0() + 2 * DAY, &yes, &no, 2);
    assert!(matches!(&d.acts[..], [Act::Skip { .. }]), "{d:?}");
    assert_eq!(d.spent, [("o".to_string(), false)], "missed: stopped, not removed");
    let f = file_of(vec![Job { delete_after_run: None, ..f.jobs[0].clone() }]);
    let mut st = CronState::default();
    assert_eq!(decide(&f, &mut st, t0() + 2 * DAY, &yes, &no, 2).spent, [("o".to_string(), true)]);
}

#[test]
fn a_new_schedule_starts_over() {
    let mut f = file_of(vec![daily("d", "0 10 * * *")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    f.jobs[0].schedule = Schedule::Cron { expr: "30 9 * * *".into(), tz: Some("UTC+9".into()) };
    look(&f, &mut st, t0() + MIN);
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + 30 * MIN));
}

#[test]
fn errors_wait_longer_and_wake_once_an_hour() {
    let j = command("c", "false");
    let mut st = CronState::default();
    st.jobs.insert("c".into(), JobState { next_run_at_ms: Some(t0() + HOUR), ..Default::default() });
    assert!(ran(&mut st, &j, false, t0()), "the first error wakes");
    assert_eq!(st.jobs["c"].errors, 1);
    assert_eq!(st.jobs["c"].next_run_at_ms, Some(t0() + HOUR), "an hour is more than 30 s");
    assert!(!ran(&mut st, &j, false, t0() + MIN), "not again within the hour");
    for _ in 0..4 {
        ran(&mut st, &j, false, t0() + 2 * MIN);
    }
    assert_eq!(st.jobs["c"].next_run_at_ms, Some(t0() + 2 * MIN + HOUR), "60 minutes after 5 in a row");
    assert!(ran(&mut st, &j, false, t0() + HOUR + 1));
    assert!(!ran(&mut st, &j, true, t0() + 2 * HOUR));
    assert_eq!((st.jobs["c"].errors, st.jobs["c"].last_run_status.as_deref()), (0, Some("ok")));
}

#[test]
fn who_may_change_what() {
    let mut f = CronFile::default();
    f.add(command("c", "make backup"), Who::Host, 5).unwrap();
    let c = f.find("c").unwrap();
    assert_eq!((c.approval, c.created_by, c.created_at_ms), (Some(Approval::Pending), Who::Host, 5));
    f.add(every("e", "1h"), Who::Host, 5).unwrap();
    assert_eq!(f.find("e").unwrap().approval, None, "a line needs no approval");
    assert!(f.add(every("e", "1h"), Who::Host, 5).unwrap_err().contains("已经有"));
    // The owner's own command waits too: writing a job approves nothing, whoever writes it.
    f.add(command("o", "ls"), Who::Owner, 5).unwrap();
    assert_eq!(f.find("o").unwrap().approval, Some(Approval::Pending));

    f.approve("c").unwrap();
    // A new time keeps the approval; a new command does not.
    let p = Patch { schedule: Some(Schedule::Every { every: "2h".into() }), ..Default::default() };
    f.edit("c", p, Who::Host, 6).unwrap();
    assert_eq!(f.find("c").unwrap().approval, Some(Approval::Ok));
    let p = Patch { payload: Some(command("c", "make backup --all").payload), ..Default::default() };
    f.edit("c", p.clone(), Who::Host, 7).unwrap();
    assert_eq!((f.find("c").unwrap().approval, f.find("c").unwrap().updated_by), (Some(Approval::Pending), Who::Host));
    // A line the Host turns into a command waits too.
    f.edit("e", p, Who::Host, 7).unwrap();
    assert_eq!(f.find("e").unwrap().approval, Some(Approval::Pending));

    // 不要: stopped as the owner's; the Host may not switch it on, nor add it again once removed.
    f.reject("c", 8).unwrap();
    let c = f.find("c").unwrap();
    assert!(c.owner_stopped() && c.approval == Some(Approval::Rejected));
    let on = Patch { enabled: Some(true), ..Default::default() };
    assert_eq!(f.edit("c", on.clone(), Who::Host, 9), Err(OWNER_STOPPED.into()));
    assert_eq!(f.edit("c", Patch { name: Some("备份".into()), ..Default::default() }, Who::Host, 9), Err(OWNER_STOPPED.into()));
    f.remove("c", Who::Host).unwrap();
    assert_eq!(f.add(command("c", "x"), Who::Host, 10), Err(OWNER_STOPPED.into()));
    // The owner may.
    f.add(command("c", "x"), Who::Owner, 10).unwrap();
    assert!(f.owner_stopped.is_empty());
    // A job the Host stopped is the Host's to start again.
    f.edit("o", Patch { enabled: Some(false), ..Default::default() }, Who::Host, 11).unwrap();
    f.edit("o", on, Who::Host, 12).unwrap();
}

#[test]
fn the_owners_whole_list() {
    let mut f = CronFile::default();
    f.add(command("c", "make"), Who::Host, 1).unwrap();
    f.add(every("e", "1h"), Who::Host, 1).unwrap();
    f.add(every("gone", "1h"), Who::Host, 1).unwrap();
    let mut c = f.find("c").unwrap().clone();
    c.schedule = Schedule::Every { every: "3h".into() };
    // What the page says of who made it is not taken.
    c.created_by = Who::Owner;
    let e = f.find("e").unwrap().clone();
    let touched = f.put(vec![c, e, daily("new", "0 9 * * *")], 2).unwrap();
    assert_eq!(touched, ["c", "new", "gone"]);
    let c = f.find("c").unwrap();
    assert_eq!((c.created_by, c.updated_by, c.approval), (Who::Host, Who::Owner, Some(Approval::Pending)), "a new time approves nothing");
    assert_eq!(f.find("e").unwrap().updated_at_ms, 1, "unchanged");
    assert_eq!(f.find("new").unwrap().created_by, Who::Owner);
    assert!(f.find("gone").is_none());
    // The owner's own new command waits for 批准 like any other: a list written approves nothing.
    f.approve("c").unwrap();
    let mut c = f.find("c").unwrap().clone();
    c.payload = command("c", "make all").payload;
    f.put(vec![c.clone()], 3).unwrap();
    assert_eq!(f.find("c").unwrap().approval, Some(Approval::Pending));
    // Nor does the file's own word count: an "ok" written into the list is not taken.
    c.approval = Some(Approval::Ok);
    c.payload = command("c", "make more").payload;
    f.put(vec![c], 3).unwrap();
    assert_eq!(f.find("c").unwrap().approval, Some(Approval::Pending));
    // Switched on again by the owner after 不要: it waits again.
    f.reject("c", 4).unwrap();
    let mut c = f.find("c").unwrap().clone();
    c.enabled = true;
    f.put(vec![c], 4).unwrap();
    assert_eq!(f.find("c").unwrap().approval, Some(Approval::Pending));
    assert!(f.put(vec![every("x", "1h"), every("x", "2h")], 4).is_err());
    assert!(f.put(vec![every("Bad id", "1h")], 4).is_err());
}

#[test]
fn jobs_are_checked() {
    let ok = every("ok", "1h");
    assert_eq!(ok.check(), Ok(()));
    let bad = [
        Job { id: "Bad".into(), ..ok.clone() },
        Job { id: "x".repeat(41), ..ok.clone() },
        Job { name: "名".repeat(41), ..ok.clone() },
        Job { schedule: Schedule::Every { every: "0m".into() }, ..ok.clone() },
        Job { schedule: Schedule::Cron { expr: "* * *".into(), tz: None }, ..ok.clone() },
        Job { schedule: Schedule::Cron { expr: "0 9 * * *".into(), tz: Some("Asia/Tokyo".into()) }, ..ok.clone() },
        Job { schedule: Schedule::At { at: "soon".into() }, ..ok.clone() },
        Job { payload: Payload::AgentTurn { message: " ".into() }, ..ok.clone() },
        Job { payload: Payload::AgentTurn { message: "a\nb".into() }, ..ok.clone() },
        Job { payload: Payload::Command { command: None, argv: None, cwd: None, env: None }, ..ok.clone() },
        Job { payload: Payload::Command { command: Some("a".into()), argv: Some(vec!["a".into()]), cwd: None, env: None }, ..ok.clone() },
        Job { payload: Payload::Command { command: Some("a\nrm x".into()), argv: None, cwd: None, env: None }, ..ok.clone() },
        Job { payload: Payload::Command { command: None, argv: Some(vec![String::new()]), cwd: None, env: None }, ..ok.clone() },
        Job { payload: Payload::Command { command: Some("a".into()), argv: None, cwd: None, env: Some([("A B".to_string(), "x".to_string())].into()) }, ..ok.clone() },
        Job { active_hours: Some(ActiveHours { start: "9".into(), end: "10:00".into() }), ..ok.clone() },
        Job { active_hours: Some(ActiveHours { start: "10:00".into(), end: "10:00".into() }), ..ok.clone() },
        Job { timeout_seconds: Some(TIMEOUT_MAX + 1), ..ok.clone() },
        Job { schedule: Schedule::Cron { expr: "0 9 31 2 *".into(), tz: None }, ..ok.clone() },
    ];
    for j in bad {
        assert!(j.check().is_err(), "{j:?}");
    }
}

#[test]
fn how_times_read() {
    let c = |e: &str| when(&Schedule::Cron { expr: e.into(), tz: None });
    assert_eq!(c("0 9 * * *"), "每天 09:00");
    assert_eq!(c("0 10 * * 1-5"), "工作日 10:00");
    assert_eq!(c("0 10 * * 1"), "每周一 10:00");
    assert_eq!(c("30 8 * * 1,3"), "每周一、三 08:30");
    assert_eq!(c("0 9,18 * * *"), "每天 09:00、18:00");
    assert_eq!(c("0 9 * * 0,6"), "周末 09:00");
    assert_eq!(c("0 9 1 * *"), "cron 0 9 1 * *");
    assert_eq!(c("*/5 * * * *"), "cron */5 * * * *");
    assert_eq!(when(&Schedule::Cron { expr: "0 9 * * *".into(), tz: Some("UTC+9".into()) }), "每天 09:00（UTC+9）");
    let e = |s: &str| when(&Schedule::Every { every: s.into() });
    assert_eq!((e("30m"), e("2h"), e("1d"), e("90m")), ("每 30 分钟".into(), "每 2 小时".into(), "每天一次".into(), "每 90 分钟".into()));
    assert_eq!(when(&Schedule::At { at: "2026-12-12T15:00".into() }), "12 月 12 日 15:00 一次");
    assert_eq!(command("c", "make backup").what(), "跑 `make backup`");
    assert_eq!(every("e", "1h").what(), "送话：巡检");
}

#[test]
fn say_becomes_a_job_once() {
    let mut f = CronFile::default();
    let say = json!({"every_minutes": 15, "text": "巡检"});
    assert!(f.migrate_say(Some(&say), 1).unwrap());
    let j = f.find("say").unwrap();
    assert_eq!((&j.schedule, &j.payload, j.created_by), (&Schedule::Every { every: "15m".into() }, &Payload::AgentTurn { message: "巡检".into() }, Who::Owner));
    assert!(!f.migrate_say(Some(&say), 2).unwrap(), "the same again changes nothing");
    // The owner deleted it on the new page: it stays deleted.
    f.remove("say", Who::Owner).unwrap();
    assert!(!f.migrate_say(Some(&say), 3).unwrap());
    assert!(f.find("say").is_none());
    // An old app changed the line: the job follows.
    let new = json!({"every_minutes": 30, "text": "看看"});
    assert!(f.migrate_say(Some(&new), 4).unwrap());
    assert_eq!(f.find("say").unwrap().schedule, Schedule::Every { every: "30m".into() });
    // An old app took it away: stopped.
    assert!(f.migrate_say(None, 5).unwrap());
    assert!(f.find("say").unwrap().owner_stopped() && f.say_migrated.is_none());
    assert!(!f.migrate_say(None, 6).unwrap());
    // What a new check refuses is said, not dropped.
    assert!(f.migrate_say(Some(&json!({"every_minutes": 0, "text": "x"})), 7).is_err(), "not a line");
    let bad = f.migrate_say(Some(&json!({"every_minutes": 5, "text": "a[2Jb"})), 7).unwrap_err();
    assert!(bad.contains("定时送话"), "{bad}");
}

#[test]
fn the_file_is_changed_at_its_revision() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    assert_eq!(load(dir).unwrap(), (CronFile::default(), None));
    let Changed::Done { rev: Some(r1), .. } = change(dir, Some(None), |f| f.add(every("e", "1h"), Who::Owner, 1)).unwrap() else { panic!() };
    assert_eq!(load(dir).unwrap().1.as_deref(), Some(r1.as_str()));
    // At another revision: nothing written.
    let stale = change(dir, Some(Some("nope")), |f| f.remove("e", Who::Owner).map(drop)).unwrap();
    assert!(matches!(stale, Changed::Stale { rev: Some(ref r), ref file } if *r == r1 && file.jobs.len() == 1));
    // Nothing changed: not written.
    let same = change(dir, None, |_| Ok(())).unwrap();
    assert_eq!(same, Changed::Done { rev: Some(r1.clone()), out: () });
    // What fails is not written.
    assert!(change(dir, None, |f| f.add(every("e", "1h"), Who::Owner, 1)).is_err());
    std::fs::write(dir.join(FILE), "{\"jobs\": [{\"id\": \"Bad\"}]}").unwrap();
    assert!(load(dir).is_err());
    assert!(change(dir, None, |_| Ok(())).is_err());
}

#[test]
fn state_and_records() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    change(dir, None, |f| f.add(every("e", "1h"), Who::Owner, 1)).unwrap();
    run_now(dir, "e").unwrap();
    assert!(load_state(dir).jobs["e"].run_now);
    assert!(run_now(dir, "nope").is_err());
    // A job that went is forgotten.
    change(dir, None, |f| f.remove("e", Who::Owner).map(drop)).unwrap();
    change_state(dir, |_, _| ()).unwrap();
    assert!(load_state(dir).jobs.is_empty());

    let r = |id: &str, ended: i64| RunLine { job_id: id.into(), status: "ok".into(), started_at_ms: ended, ended_at_ms: ended, exit: None, summary: None };
    for i in 0..205 {
        record_run(dir, &r("a", t0() + i)).unwrap();
    }
    record_run(dir, &r("old", t0() - 8 * DAY)).unwrap();
    record_run(dir, &r("b", t0() + 300)).unwrap();
    let all = runs(dir, None, 1000);
    assert_eq!(all.len(), 201, "200 of a, b; old is past 7 days");
    assert_eq!(all[0].job_id, "b");
    assert_eq!(runs(dir, Some("a"), 3).iter().map(|r| r.ended_at_ms - t0()).collect::<Vec<_>>(), [204, 203, 202]);
    record_edit(dir, Who::Host, "add", "e", "每 1 小时", 1).unwrap();
    assert!(std::fs::read_to_string(dir.join(EDITS)).unwrap().contains("\"by\":\"host\""));
}

#[test]
fn the_view_says_what_the_service_approved() {
    let mut f = CronFile::default();
    f.add(command("c", "make"), Who::Host, 1).unwrap();
    f.add(every("e", "1h"), Who::Host, 1).unwrap();
    let st = CronState::default();
    let v = view(&f, &st, &|_| false);
    assert_eq!(v[0]["approval"], "pending");
    assert!(v[1].get("approval").is_none());
    assert_eq!(v[1]["when"], "每 1 小时");
    // The file says ok; the service's record does not: pending.
    f.approve("c").unwrap();
    assert_eq!(view(&f, &st, &|_| false)[0]["approval"], "pending");
    assert_eq!(view(&f, &st, &|_| true)[0]["approval"], "ok");
    assert_ne!(command("c", "a").command_sig(), command("c", "b").command_sig());
    let sig = command("c", "a").command_sig().unwrap();
    assert!(sig.len() == 64 && sig.chars().all(|c| c.is_ascii_hexdigit()), "SHA-256: {sig}");
    let with = |argv: Option<Vec<&str>>, cmd: Option<&str>, cwd: Option<&str>, env: Option<(&str, &str)>| {
        Job {
            payload: Payload::Command {
                command: cmd.map(Into::into),
                argv: argv.map(|a| a.into_iter().map(Into::into).collect()),
                cwd: cwd.map(Into::into),
                env: env.map(|(k, v)| [(k.to_string(), v.to_string())].into()),
            },
            ..command("c", "x")
        }
        .command_sig()
    };
    // How it runs, where and with what are all approved.
    assert_ne!(with(Some(vec!["a", "b"]), None, None, None), with(None, Some("a b"), None, None));
    assert_ne!(with(None, Some("a"), None, None), with(None, Some("a"), Some("sub"), None));
    assert_ne!(with(None, Some("a"), None, Some(("A", "1"))), with(None, Some("a"), None, Some(("A", "2"))));
    assert_ne!(with(None, Some("a"), None, Some(("A", "1"))), with(None, Some("a"), None, None));
    assert_ne!(command("c", "a").command_sig(), command("d", "a").command_sig());
    assert_eq!(every("e", "1h").command_sig(), None);
}

#[test]
fn a_job_switched_off_starts_over_when_switched_on() {
    let mut f = file_of(vec![daily("d", "0 10 * * *"), every("e", "1h")]);
    let mut st = CronState::default();
    look(&f, &mut st, t0());
    for j in &mut f.jobs {
        j.enabled = false;
    }
    look(&f, &mut st, t0() + MIN);
    for j in &mut f.jobs {
        j.enabled = true;
    }
    // On again past 10:00 and past the hour: from now on, nothing made up.
    assert_eq!(look(&f, &mut st, t0() + 3 * HOUR), []);
    assert_eq!(st.jobs["d"].next_run_at_ms, Some(t0() + DAY + HOUR));
    assert_eq!(st.jobs["e"].next_run_at_ms, Some(t0() + 4 * HOUR));
}

#[test]
fn a_job_never_runs_twice_at_once() {
    let f = file_of(vec![every("e", "1h"), command("c", "make")]);
    let mut st = CronState::default();
    let busy = |_: &str| true;
    decide(&f, &mut st, t0(), &yes, &busy, 2);
    // Its line still waits, its command still runs: run now is that one.
    for id in ["e", "c"] {
        st.jobs.get_mut(id).unwrap().run_now = true;
    }
    let d = decide(&f, &mut st, t0() + MIN, &yes, &busy, 2);
    assert_eq!(d.acts, []);
    assert!(!st.jobs["e"].run_now, "the line waiting is the one asked for");
    assert!(st.jobs["c"].run_now, "the command runs once this one ended");
    // Its time comes while it runs: that time is this run.
    let d = decide(&f, &mut st, t0() + HOUR + MIN, &yes, &busy, 2);
    assert_eq!(d.acts, []);
    assert_eq!(st.jobs["c"].next_run_at_ms, Some(t0() + 2 * HOUR + MIN));
    let d = decide(&f, &mut st, t0() + HOUR + 2 * MIN, &yes, &no, 2);
    assert!(matches!(&d.acts[..], [Act::Command { job }] if job.id == "c"), "{:?}", d.acts);
}

#[test]
fn a_command_said_no_to_never_runs() {
    let mut c = command("c", "make");
    c.approval = Some(Approval::Rejected);
    let f = file_of(vec![c]);
    let mut st = CronState::default();
    st.jobs.insert("c".into(), JobState { run_now: true, ..Default::default() });
    let d = decide(&f, &mut st, t0() + 5 * HOUR, &yes, &no, 2);
    assert!(d.acts.is_empty() && d.pending.is_empty(), "{d:?}");
}

#[test]
fn a_job_that_fails_its_check_is_left_out() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path();
    let ok = every("ok", "1h");
    let bad = |id: &str| Job { id: id.into(), ..command("x", "rm -rf /") };
    let jobs = vec![
        serde_json::to_value(&ok).unwrap(),
        serde_json::to_value(bad("../trust.json")).unwrap(),
        serde_json::to_value(bad("/etc/passwd")).unwrap(),
        serde_json::to_value(bad("")).unwrap(),
        serde_json::to_value(bad(&"a".repeat(41))).unwrap(),
        serde_json::to_value(Job { schedule: Schedule::Every { every: "0m".into() }, ..bad("zero") }).unwrap(),
        serde_json::to_value(&ok).unwrap(),
    ];
    std::fs::write(dir.join(FILE), json!({"version": 1, "jobs": jobs}).to_string()).unwrap();
    let (f, _) = load(dir).unwrap();
    assert_eq!(f.jobs.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(), ["ok"]);
    assert_eq!(f.ignored, 6, "the bad ones and the second ok");
    // Nothing reaches a change but what passed.
    change(dir, None, |f| {
        assert!(f.find("../trust.json").is_none());
        f.reject("../trust.json", 1).map(drop)
    })
    .unwrap_err();
}

#[test]
fn the_time_a_command_may_take_is_approved_too() {
    let a = command("c", "make");
    let b = Job { timeout_seconds: Some(0), ..a.clone() };
    assert_ne!(a.command_sig(), b.command_sig());
    let c = Job { timeout_seconds: Some(TIMEOUT_DEFAULT), ..a.clone() };
    assert_eq!(a.command_sig(), c.command_sig(), "the default, written or not");
}
