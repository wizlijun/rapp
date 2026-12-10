//! The Host's ledger as the Host component keeps it (Host profile spec §4.3, §4.4, §6): the attendance at every look,
//! the day rows from the AI usage records, the days the service missed, and the days before the ledger began.

use crate::ai_usage::{self, Shared};
use chrono::{Local, NaiveDate, TimeZone};
use rapp_patrol::attend::Attend;
use rapp_patrol::config::Config;
use rapp_patrol::ledger::{self, DayRow};
use rapp_patrol::profile::Profile;
use std::collections::BTreeSet;
use std::path::Path;

/// The ledger is worked out again after this many minutes (of `HostOpts::minute`).
const EVERY: u64 = 5;

/// The local date of a Unix time.
fn date_of(t: u64) -> NaiveDate {
    Local.timestamp_opt(t as i64, 0).earliest().map(|d| d.date_naive()).unwrap_or_default()
}

fn ymd(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Day `d` of the Host's team from the AI usage records, worked out at `now`; only the date and `at` without them.
fn team_row(ai: Option<&Shared>, d: &str, now: u64) -> DayRow {
    let mut r = DayRow { date: d.into(), at: now, ..Default::default() };
    let Some(h) = ai.and_then(|s| ai_usage::host_day(s, d)) else { return r };
    let c = h.crew.unwrap_or_default();
    (r.work_min, r.busy_min, r.self_min) = (Some(c.work_min), Some(c.busy_min), Some(c.self_min));
    (r.tasks, r.tokens, r.usd) = (Some(c.tasks), Some(c.tokens), Some(c.usd));
    r.by_model = (!c.by_model.is_empty()).then_some(c.by_model);
    r.partial = c.partial;
    // No fee is no pay: shown as 「—」, not as nothing paid.
    r.fee_usd = h.fee_usd.filter(|f| *f > 0.0);
    r.device_usd = Some(h.device_usd.unwrap_or(0.0));
    r
}

/// Works out today's row of the ledger in `dir` at `now`, the earlier rows not settled yet (one last time: it is
/// past their day), and the days between the last row and today, which the service missed (no time up, gaps as the
/// attendance has them). `ai`: the AI usage records, when the service keeps them.
pub fn write(ai: Option<&Shared>, dir: &Path, attend: &Attend, now: u64) -> Result<(), String> {
    let today = date_of(now);
    let rows = ledger::days(dir);
    let gaps = ledger::gaps(dir);
    let dated: Vec<(NaiveDate, &DayRow)> = rows.iter().filter_map(|r| Some((parse(&r.date)?, r))).collect();
    let mut due = BTreeSet::from([today]);
    due.extend(dated.iter().filter(|(d, r)| *d < today && r.at < ledger::day_end(*d)).map(|(d, _)| *d));
    if let Some(last) = dated.iter().map(|(d, _)| *d).max() {
        let mut d = last;
        while let Some(next) = d.succ_opt().filter(|n| *n < today) {
            if !dated.iter().any(|(x, _)| *x == next) {
                due.insert(next);
            }
            d = next;
        }
    }
    for d in due {
        let day = ymd(d);
        let old = dated.iter().find(|(x, _)| *x == d).map(|(_, r)| *r);
        let mut row = team_row(ai, &day, now);
        row.up_min = Some(attend.up_min(&day).or(old.and_then(|r| r.up_min)).unwrap_or(0));
        row.down_min = Some(ledger::down_in_by(&gaps, d, now, attend.minute()));
        ledger::upsert_day(dir, &row)?;
    }
    Ok(())
}

/// The days from the profile's start day up to the ledger's (its first row not backfilled; today without one) that
/// have no row yet: the tasks run in the Host's directory before the ledger began are marked as its own, and each day
/// gets a row with `backfilled`, without attendance. True when done, or when there is nothing to do it with; false
/// while the AI usage records are not loaded or still being read from the logs.
pub fn backfill(ai: Option<&Shared>, dir: &Path, profile: &Profile, now: u64) -> Result<bool, String> {
    let (Some(since), Some(ai)) = (profile.since, ai) else { return Ok(true) };
    if ai.snapshot.lock().unwrap()["backfilling"] != false {
        return Ok(false);
    }
    let rows = ledger::days(dir);
    let start = rows.iter().find(|r| !r.backfilled).and_then(|r| parse(&r.date)).unwrap_or_else(|| date_of(now));
    match ai.store.lock().unwrap().as_mut() {
        Some(st) => st.mark_self(dir, ledger::day_start(start) as i64),
        None => return Ok(false),
    };
    let have: BTreeSet<&str> = rows.iter().map(|r| r.date.as_str()).collect();
    let mut add = Vec::new();
    let mut d = since;
    while d < start {
        let day = ymd(d);
        if !have.contains(day.as_str()) {
            add.push(DayRow { backfilled: true, ..team_row(Some(ai), &day, now) });
        }
        let Some(next) = d.succ_opt() else { break };
        d = next;
    }
    ledger::prepend_days(dir, &add)?;
    Ok(true)
}

/// Attendance and the ledger over one run of the Host component. Used on a thread of its own: the disk may be slow.
pub struct Books {
    /// Seconds in one of its minutes.
    minute: u64,
    /// None before the first look.
    attend: Option<Attend>,
    /// The profile whose days before the ledger are still to be backfilled.
    backfill: Option<Profile>,
    /// When the ledger was last worked out, and that local day.
    wrote: Option<(u64, NaiveDate)>,
}

impl Books {
    pub fn new(minute: u64) -> Books {
        Books { minute, attend: None, backfill: None, wrote: None }
    }

    /// One look at the Host (`Attend::look`); the first one starts the attendance (`svc_started`: when the service came
    /// up) and reads the profile once. The ledger is worked out at the first look, at the first of a new day, every
    /// `EVERY` minutes, and after a round of the patrol (`round`).
    #[allow(clippy::too_many_arguments)]
    pub fn look(
        &mut self,
        ai: Option<&Shared>,
        svc_started: u64,
        dir: &Path,
        now: u64,
        present: bool,
        held_off: bool,
        round: bool,
    ) -> Result<(), String> {
        let attend = match &mut self.attend {
            Some(a) => a,
            None => {
                self.backfill = Config::load(dir).ok().and_then(|c| c.profile).filter(|p| p.since.is_some());
                self.attend.insert(Attend::start(dir, self.minute, svc_started, now))
            }
        };
        attend.look(dir, now, present, held_off)?;
        let today = date_of(now);
        let every = EVERY * self.minute;
        let due = round || self.wrote.is_none_or(|(t, d)| d != today || now.saturating_sub(t) >= every || now < t);
        if !due {
            return Ok(());
        }
        write(ai, dir, attend, now)?;
        self.wrote = Some((now, today));
        if let Some(p) = &self.backfill {
            if backfill(ai, dir, p, now)? {
                self.backfill = None;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_usage::adapters::{Ev, Meta, Provider};
    use crate::ai_usage::store::{Crew, Store};
    use crate::ai_usage::AiUsageOpts;
    use rapp_patrol::ledger::Down;
    use serde_json::json;

    fn days_ago(n: u64) -> NaiveDate {
        Local::now().date_naive().checked_sub_days(chrono::Days::new(n)).unwrap()
    }

    fn noon(d: NaiveDate) -> u64 {
        ledger::day_start(d) + 12 * 3600
    }

    /// An attendance that saw the Host there for the two minutes up to `now`.
    fn attend(dir: &Path, now: u64) -> Attend {
        let mut a = Attend::start(dir, 60, now - 120, now - 120);
        for i in 0..5 {
            a.look(dir, now - 120 + 30 * i, true, false).unwrap();
        }
        a
    }

    /// AI usage records with one Claude task per `(session, cwd, at)`, four minutes of work from `at`.
    fn records(dir: &Path, tasks: &[(&str, &str, u64)]) -> Shared {
        let mut st = Store::load(dir);
        for (s, cwd, at) in tasks {
            for dt in [0, 240] {
                st.apply(&Ev { provider: Provider::Claude, session: (*s).into(), at: (*at + dt) as i64, sub: false, usage: None });
            }
            st.meta(Provider::Claude, s, &Meta { title: None, cwd: Some((*cwd).into()) });
        }
        let sh = Shared::new(AiUsageOpts::system());
        *sh.store.lock().unwrap() = Some(st);
        *sh.snapshot.lock().unwrap() = json!({"backfilling": false});
        sh
    }

    fn file(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(".rapp-host").join(ledger::DAYS)).unwrap_or_default()
    }

    #[test]
    fn ledger_without_ai_usage_has_attendance_only() {
        let t = tempfile::tempdir().unwrap();
        let now = noon(days_ago(0));
        write(None, t.path(), &attend(t.path(), now), now).unwrap();
        let want = DayRow { date: ymd(days_ago(0)), up_min: Some(2), down_min: Some(Down::default()), at: now, ..Default::default() };
        assert_eq!(ledger::days(t.path()), [want]);
    }

    #[test]
    fn ledger_with_ai_usage_has_the_team() {
        let (t, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let now = noon(days_ago(0));
        let sh = records(data.path(), &[("a", "/h", now - 3600), ("b", "/w", now - 3600)]);
        sh.store.lock().unwrap().as_mut().unwrap().set_crew("claude:a", Crew::Own);
        write(Some(&sh), t.path(), &attend(t.path(), now), now).unwrap();
        let r = &ledger::days(t.path())[0];
        assert_eq!((r.work_min, r.self_min, r.tasks, r.usd), (Some(4), Some(4), Some(1), Some(0.0)));
        // No row of the device's that day, no fee set.
        assert_eq!((r.device_usd, r.fee_usd, r.by_model.as_ref()), (Some(0.0), None, None));
        assert_eq!(r.up_min, Some(2));
    }

    #[test]
    fn missing_days_are_filled() {
        let t = tempfile::tempdir().unwrap();
        let now = noon(days_ago(0));
        let old = DayRow { date: ymd(days_ago(3)), up_min: Some(500), at: ledger::day_end(days_ago(3)) + 10, ..Default::default() };
        ledger::upsert_day(t.path(), &old).unwrap();
        write(None, t.path(), &attend(t.path(), now), now).unwrap();
        let rows = ledger::days(t.path());
        let dates: Vec<String> = rows.iter().map(|r| r.date.clone()).collect();
        assert_eq!(dates, [3, 2, 1, 0].map(|n| ymd(days_ago(n))));
        assert_eq!(rows[0], old);
        for r in &rows[1..3] {
            assert_eq!((r.up_min, r.backfilled, r.at), (Some(0), false, now), "{r:?}");
        }
    }

    #[test]
    fn a_row_not_settled_is_worked_out_once_more() {
        let t = tempfile::tempdir().unwrap();
        let now = noon(days_ago(0));
        let y = DayRow { date: ymd(days_ago(1)), up_min: Some(7), at: noon(days_ago(1)), ..Default::default() };
        ledger::upsert_day(t.path(), &y).unwrap();
        let a = attend(t.path(), now);
        write(None, t.path(), &a, now).unwrap();
        let rows = ledger::days(t.path());
        // What the attendance of this run does not know stays as it was.
        assert_eq!((rows[0].up_min, rows[0].at), (Some(7), now));
        write(None, t.path(), &a, now + 600).unwrap();
        assert_eq!(ledger::days(t.path())[0].at, now, "settled");
    }

    #[test]
    fn backfill_rows_are_marked() {
        let (t, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let host = t.path().to_str().unwrap();
        let now = noon(days_ago(0));
        let tasks = [("a", host, noon(days_ago(3))), ("b", "/elsewhere", noon(days_ago(2))), ("c", host, now - 3600)];
        let sh = records(data.path(), &tasks);
        let p = Profile { since: Some(days_ago(5)), ..Default::default() };
        assert!(backfill(Some(&sh), t.path(), &p, now).unwrap());
        let rows = ledger::days(t.path());
        let dates: Vec<String> = rows.iter().map(|r| r.date.clone()).collect();
        assert_eq!(dates, [5, 4, 3, 2, 1].map(|n| ymd(days_ago(n))));
        for r in &rows {
            assert!(r.backfilled && r.up_min.is_none() && r.down_min.is_none(), "{r:?}");
            assert_eq!(r.self_min, r.work_min, "{r:?}");
        }
        assert_eq!((rows[2].work_min, rows[2].tasks), (Some(4), Some(1)));
        assert_eq!(rows[3].work_min, Some(0), "not the Host's");
        let crew = |s: &str| sh.store.lock().unwrap().as_ref().unwrap().tasks[&format!("claude:{s}")].crew;
        assert_eq!((crew("a"), crew("b"), crew("c")), (Some(Crew::Own), None, None), "only before the ledger began");
        let before = file(t.path());
        assert!(backfill(Some(&sh), t.path(), &p, now).unwrap());
        assert_eq!(file(t.path()), before);
    }

    #[test]
    fn backfill_stops_at_the_ledger_and_goes_first() {
        let (t, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let now = noon(days_ago(0));
        let sh = records(data.path(), &[]);
        let first = DayRow { date: ymd(days_ago(2)), up_min: Some(1), at: ledger::day_end(days_ago(2)), ..Default::default() };
        ledger::upsert_day(t.path(), &first).unwrap();
        assert!(backfill(Some(&sh), t.path(), &Profile { since: Some(days_ago(4)), ..Default::default() }, now).unwrap());
        let rows = ledger::days(t.path());
        let dates: Vec<String> = rows.iter().map(|r| r.date.clone()).collect();
        assert_eq!(dates, [4, 3, 2].map(|n| ymd(days_ago(n))));
        // The start day written earlier: the days before it come in front.
        assert!(backfill(Some(&sh), t.path(), &Profile { since: Some(days_ago(6)), ..Default::default() }, now).unwrap());
        let dates: Vec<String> = ledger::days(t.path()).iter().map(|r| r.date.clone()).collect();
        assert_eq!(dates, [6, 5, 4, 3, 2].map(|n| ymd(days_ago(n))));
    }

    #[test]
    fn backfill_waits_for_the_records() {
        let (t, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let now = noon(days_ago(0));
        let p = Profile { since: Some(days_ago(2)), ..Default::default() };
        let sh = records(data.path(), &[]);
        *sh.snapshot.lock().unwrap() = json!({"backfilling": true});
        assert!(!backfill(Some(&sh), t.path(), &p, now).unwrap());
        *sh.snapshot.lock().unwrap() = json!({"backfilling": false});
        let st = sh.store.lock().unwrap().take();
        assert!(!backfill(Some(&sh), t.path(), &p, now).unwrap());
        assert!(ledger::days(t.path()).is_empty());
        *sh.store.lock().unwrap() = st;
        assert!(backfill(Some(&sh), t.path(), &p, now).unwrap());
        assert_eq!(ledger::days(t.path()).len(), 2);
        // Without the AI usage component there is nothing to do it with.
        assert!(backfill(None, tempfile::tempdir().unwrap().path(), &p, now).unwrap());
    }

    #[test]
    fn books_write_every_five_minutes_and_after_a_round() {
        let (t, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let now = noon(days_ago(0));
        let cfg = json!({"profile": {"since": ymd(days_ago(2))}});
        std::fs::write(t.path().join(rapp_patrol::config::FILE), cfg.to_string()).unwrap();
        let sh = records(data.path(), &[]);
        let st = sh.store.lock().unwrap().take();
        let mut b = Books::new(60);
        let at = |b: &mut Books, t2: u64, round: bool| {
            b.look(Some(&sh), now, t.path(), t2, true, false, round).unwrap();
            ledger::days(t.path()).iter().find(|r| !r.backfilled).unwrap().at
        };
        assert_eq!(at(&mut b, now, false), now, "at the first look");
        assert_eq!(at(&mut b, now + 30, false), now);
        assert!(ledger::days(t.path()).iter().all(|r| !r.backfilled), "the records are not loaded yet");
        *sh.store.lock().unwrap() = st;
        assert_eq!(at(&mut b, now + 60, true), now + 60, "after a round");
        assert_eq!(ledger::days(t.path()).iter().filter(|r| r.backfilled).count(), 2, "and backfilled then");
        assert_eq!(at(&mut b, now + 359, false), now + 60);
        assert_eq!(at(&mut b, now + 360, false), now + 360);
    }
}
