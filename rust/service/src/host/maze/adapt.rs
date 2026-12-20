//! The dream window follows the owner (spec §8, plan Task 9): every Monday, from the last 14 days of the owner's first
//! and last activity, the window becomes an hour before they fall asleep to an hour after they get up, 14 hours at most.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Timelike, Weekday};
use serde_json::{json, Value};

/// How many days back are looked at, and how many of them must have something.
pub const LOOK_DAYS: i64 = 14;
pub const MIN_DAYS: usize = 7;
/// The widest window, in hours.
pub const MAX_HOURS: i64 = 14;
/// Times before this hour are the night before's (they sort after the evening).
const NIGHT_HOUR: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sleep {
    pub asleep: NaiveTime,
    pub wake: NaiveTime,
}

/// Minutes from midnight, those before 05:00 a day later.
fn night_minutes(t: NaiveTime) -> i64 {
    let m = i64::from(t.hour() * 60 + t.minute());
    if t.hour() < NIGHT_HOUR { m + 24 * 60 } else { m }
}

fn median(mut v: Vec<i64>) -> i64 {
    v.sort_unstable();
    let n = v.len();
    match n % 2 {
        1 => v[n / 2],
        _ => (v[n / 2 - 1] + v[n / 2]) / 2,
    }
}

fn at_minutes(m: i64) -> NaiveTime {
    let m = m.rem_euclid(24 * 60) as u32;
    NaiveTime::from_hms_opt(m / 60, m % 60, 0).unwrap_or(NaiveTime::MIN)
}

/// When the owner falls asleep and gets up, the median of the 14 days before `today`; None with fewer than 7 of them.
pub fn sleep_of(days: &BTreeMap<NaiveDate, (NaiveTime, NaiveTime)>, today: NaiveDate) -> Option<Sleep> {
    let rows: Vec<&(NaiveTime, NaiveTime)> = days.range(today - Duration::days(LOOK_DAYS)..today).map(|(_, r)| r).collect();
    if rows.len() < MIN_DAYS {
        return None;
    }
    let wake = median(rows.iter().map(|(first, _)| night_minutes(*first)).collect());
    let asleep = median(rows.iter().map(|(_, last)| night_minutes(*last)).collect());
    Some(Sleep { asleep: at_minutes(asleep), wake: at_minutes(wake) })
}

/// The window for `s`: an hour before falling asleep to an hour after getting up, cut at its end to 14 hours.
pub fn window_of(s: &Sleep) -> (NaiveTime, NaiveTime) {
    let start = night_minutes(s.asleep) - 60;
    let mut end = night_minutes(s.wake) + 60;
    if end <= start {
        end += 24 * 60;
    }
    let end = end.min(start + MAX_HOURS * 60);
    (at_minutes(start), at_minutes(end))
}

/// Whether to adapt today: it is on, it is a Monday, and today's was not done yet.
pub fn adapt_due(today: NaiveDate, adapted_on: Option<&str>, on: bool) -> bool {
    on && today.weekday() == Weekday::Mon && adapted_on != Some(today.format("%Y-%m-%d").to_string().as_str())
}

/// Writes `maze.dream.start` / `end` of `rapp-host.json` in `dir`, the rest of `maze` and the file as they are. False
/// when the file changed meanwhile (the next minute tries again).
pub fn write_window(dir: &Path, window: (NaiveTime, NaiveTime), today: NaiveDate) -> Result<bool, String> {
    let rev = rapp_patrol::edit::rev(dir)?;
    let bytes = std::fs::read(dir.join(rapp_patrol::config::FILE)).map_err(|e| e.to_string())?;
    let file: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let mut maze = match &file["maze"] {
        Value::Object(_) => file["maze"].clone(),
        _ => json!({}),
    };
    if !maze["dream"].is_object() {
        maze["dream"] = json!({});
    }
    maze["dream"]["start"] = json!(window.0.format("%H:%M").to_string());
    maze["dream"]["end"] = json!(window.1.format("%H:%M").to_string());
    match rapp_patrol::edit::set(dir, &rev, &json!({"maze": maze}), today)? {
        rapp_patrol::edit::Set::Done { .. } => Ok(true),
        rapp_patrol::edit::Set::Stale { .. } => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    /// `n` days before 2026-12-21 (a Monday), alternating between the two rows.
    fn days(n: i64, a: (NaiveTime, NaiveTime), b: (NaiveTime, NaiveTime)) -> BTreeMap<NaiveDate, (NaiveTime, NaiveTime)> {
        (1..=n).map(|i| (d("2026-12-21") - Duration::days(i), if i % 2 == 0 { a } else { b })).collect()
    }

    #[test]
    fn sleep_is_the_median_of_14_days() {
        let ds = days(14, (t(8, 30), t(1, 0)), (t(8, 50), t(1, 20)));
        let s = sleep_of(&ds, d("2026-12-21")).unwrap();
        assert_eq!(s, Sleep { asleep: t(1, 10), wake: t(8, 40) });
        assert_eq!(window_of(&s), (t(0, 10), t(9, 40)));
        // Older days and today are not looked at.
        let mut more = ds.clone();
        more.insert(d("2026-11-01"), (t(5, 0), t(5, 0)));
        more.insert(d("2026-12-21"), (t(5, 0), t(5, 0)));
        assert_eq!(sleep_of(&more, d("2026-12-21")), Some(s));
    }

    #[test]
    fn too_few_days_no_change() {
        assert_eq!(sleep_of(&days(6, (t(8, 30), t(1, 0)), (t(8, 50), t(1, 20))), d("2026-12-21")), None);
        assert!(sleep_of(&days(7, (t(8, 30), t(1, 0)), (t(8, 50), t(1, 20))), d("2026-12-21")).is_some());
    }

    #[test]
    fn window_is_at_most_14_hours() {
        assert_eq!(window_of(&Sleep { asleep: t(20, 0), wake: t(12, 0) }), (t(19, 0), t(9, 0)));
        assert_eq!(window_of(&Sleep { asleep: t(23, 0), wake: t(7, 0) }), (t(22, 0), t(8, 0)));
    }

    #[test]
    fn late_night_counts_for_the_day_before() {
        // Half the nights end at 23:00, half at 03:00 (after midnight): the middle is 01:00, not 13:00.
        let s = sleep_of(&days(14, (t(8, 0), t(23, 0)), (t(8, 0), t(3, 0))), d("2026-12-21")).unwrap();
        assert_eq!(s.asleep, t(1, 0));
    }

    #[test]
    fn adapts_only_on_monday_when_on() {
        assert!(adapt_due(d("2026-12-21"), None, true));
        assert!(!adapt_due(d("2026-12-21"), None, false), "adapt off");
        assert!(!adapt_due(d("2026-12-22"), None, true), "a Tuesday");
        assert!(!adapt_due(d("2026-12-21"), Some("2026-12-21"), true), "done today");
        assert!(adapt_due(d("2026-12-28"), Some("2026-12-21"), true));
        let dir = tempfile::tempdir().unwrap();
        let mut v: Value = serde_json::from_str(&rapp_patrol::Config::default_json()).unwrap();
        v["maze"] = json!({"share": 10, "dream": {"start": "22:00", "end": "10:00", "adapt": true}});
        let text = serde_json::to_string_pretty(&v).unwrap();
        std::fs::write(dir.path().join(rapp_patrol::config::FILE), &text).unwrap();
        assert!(write_window(dir.path(), (t(0, 10), t(9, 40)), d("2026-12-21")).unwrap());
        let after = std::fs::read_to_string(dir.path().join(rapp_patrol::config::FILE)).unwrap();
        let w: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(w["maze"], json!({"share": 10, "dream": {"start": "00:10", "end": "09:40", "adapt": true}}));
        let cut = |s: &str| s[..s.find("\"maze\"").unwrap()].to_string();
        assert_eq!(cut(&after), cut(&text), "the keys before maze are byte for byte the same");
        let c = rapp_patrol::Config::load(dir.path()).unwrap();
        assert_eq!((c.maze.dream.start, c.maze.dream.end, c.maze.share), (t(0, 10), t(9, 40), 10));
    }
}
