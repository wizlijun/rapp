//! The Host's ledger files in .rapp-host/ (spec 2026-12-10-rapp-host-profile-p1 §4.3, §4.4): one row a day in
//! days.jsonl, the gaps of attendance in attendance.jsonl, the heartbeat in beat. Lines that cannot be read are
//! skipped when reading and kept when writing.

use crate::store::{append_line, write_atomic, Store};
use chrono::{Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const DAYS: &str = "days.jsonl";
pub const ATTENDANCE: &str = "attendance.jsonl";
/// The heartbeat file: its modification time is the heartbeat (written by the attendance code).
pub const BEAT: &str = "beat";

/// Minutes of one day spent down, by why.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Down {
    #[serde(default)]
    pub service: u64,
    #[serde(default)]
    pub term: u64,
    #[serde(default)]
    pub off: u64,
}

/// One local day of the Host's life.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DayRow {
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_min: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub busy_min: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_min: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tasks: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_model: Option<BTreeMap<String, f64>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub partial: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_min: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down_min: Option<Down>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub backfilled: bool,
    /// When the row was last worked out, seconds since the Unix epoch.
    pub at: u64,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Why {
    Service,
    Off,
    Term,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Back {
    Rapp,
    Start,
}

/// A stretch the Host was not there: `to` is none until it is back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gap {
    pub from: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u64>,
    pub why: Why,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Back>,
}

fn path(dir: &Path, name: &str) -> PathBuf {
    Store::of(dir).root.join(name)
}

/// The non-empty lines of a file; none when it is not there.
fn lines(p: &Path) -> Result<Vec<String>, String> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(t.lines().filter(|l| !l.trim().is_empty()).map(String::from).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("读不了 {}：{e}", p.display())),
    }
}

fn save(p: &Path, lines: &[String]) -> Result<(), String> {
    let mut text = lines.join("\n");
    text.push('\n');
    write_atomic(p, text.as_bytes())
}

/// Every day row that can be read, in file order.
pub fn days(dir: &Path) -> Vec<DayRow> {
    lines(&path(dir, DAYS)).unwrap_or_default().iter().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Every gap that can be read, in file order.
pub fn gaps(dir: &Path) -> Vec<Gap> {
    lines(&path(dir, ATTENDANCE)).unwrap_or_default().iter().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Seconds since the Unix epoch of local midnight at the start of `day`.
pub fn day_start(day: NaiveDate) -> u64 {
    let n = day.and_hms_opt(0, 0, 0).unwrap_or_default();
    let t = Local.from_local_datetime(&n).earliest().or_else(|| Local.from_local_datetime(&n).latest());
    t.map(|t| t.timestamp()).unwrap_or_else(|| n.and_utc().timestamp()).max(0) as u64
}

/// When `day` ends: local midnight at the start of the next one.
pub fn day_end(day: NaiveDate) -> u64 {
    day_start(day.succ_opt().unwrap_or(day))
}

/// Put `row` in days.jsonl, in place of the row of the same date. A row that is settled (worked out after its
/// day ended) stays as it is and false comes back.
pub fn upsert_day(dir: &Path, row: &DayRow) -> Result<bool, String> {
    let p = path(dir, DAYS);
    let mut all = lines(&p)?;
    let new = serde_json::to_string(row).map_err(|e| e.to_string())?;
    let mut found = None;
    for (i, l) in all.iter().enumerate() {
        let Ok(old) = serde_json::from_str::<DayRow>(l) else { continue };
        if old.date != row.date {
            continue;
        }
        let ended = NaiveDate::parse_from_str(&old.date, "%Y-%m-%d").map(day_end).unwrap_or(u64::MAX);
        if old.at >= ended {
            return Ok(false);
        }
        found = Some(i);
        break;
    }
    match found {
        Some(i) => all[i] = new,
        None => all.push(new),
    }
    save(&p, &all)?;
    Ok(true)
}

/// Put `rows` before every row in days.jsonl: days before the ledger began, oldest first.
pub fn prepend_days(dir: &Path, rows: &[DayRow]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    let p = path(dir, DAYS);
    let mut all = rows.iter().map(|r| serde_json::to_string(r).map_err(|e| e.to_string())).collect::<Result<Vec<_>, _>>()?;
    all.extend(lines(&p)?);
    save(&p, &all)
}

/// A gap that has begun, as the last line of attendance.jsonl.
pub fn open_gap(dir: &Path, g: &Gap) -> Result<(), String> {
    let line = serde_json::to_string(g).map_err(|e| e.to_string())?;
    append_line(&path(dir, ATTENDANCE), &line)
}

/// The last gap without a `to` ends at `to`. False when there is none.
pub fn close_gap(dir: &Path, to: u64, back: Back) -> Result<bool, String> {
    let p = path(dir, ATTENDANCE);
    let mut all = lines(&p)?;
    let open = all.iter().rposition(|l| serde_json::from_str::<Gap>(l).is_ok_and(|g| g.to.is_none()));
    let Some(i) = open else { return Ok(false) };
    let mut g: Gap = serde_json::from_str(&all[i]).map_err(|e| e.to_string())?;
    g.to = Some(to);
    g.back = Some(back);
    all[i] = serde_json::to_string(&g).map_err(|e| e.to_string())?;
    save(&p, &all)?;
    Ok(true)
}

/// Minutes of `day` spent in `gaps`, by why; a gap still open lasts until `now`.
pub fn down_in(gaps: &[Gap], day: NaiveDate, now: u64) -> Down {
    down_in_by(gaps, day, now, 60)
}

/// `down_in`, in minutes of `minute` seconds.
pub fn down_in_by(gaps: &[Gap], day: NaiveDate, now: u64, minute: u64) -> Down {
    let minute = minute.max(1);
    let (start, end) = (day_start(day), day_end(day));
    let (mut service, mut term, mut off) = (0u64, 0u64, 0u64);
    for g in gaps {
        let (a, b) = (g.from.max(start), g.to.unwrap_or(now).min(end));
        if b <= a {
            continue;
        }
        match g.why {
            Why::Service => service += b - a,
            Why::Term => term += b - a,
            Why::Off => off += b - a,
        }
    }
    Down { service: service / minute, term: term / minute, off: off / minute }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    /// Local `day` at h:m as epoch seconds.
    fn at(day: &str, h: u32, m: u32) -> u64 {
        let n = date(day).and_hms_opt(h, m, 0).unwrap();
        Local.from_local_datetime(&n).earliest().unwrap().timestamp() as u64
    }

    fn row(day: &str, at: u64) -> DayRow {
        DayRow { date: day.into(), work_min: Some(60), at, ..Default::default() }
    }

    fn put(dir: &Path, name: &str, text: &str) {
        let p = path(dir, name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn line(r: &DayRow) -> String {
        serde_json::to_string(r).unwrap()
    }

    #[test]
    fn upsert_keeps_settled_rows() {
        let t = tempfile::tempdir().unwrap();
        let yesterday = row("2026-12-09", at("2026-12-10", 0, 5));
        let today = row("2026-12-10", at("2026-12-10", 9, 0));
        put(t.path(), DAYS, &format!("{}\n{}\n", line(&yesterday), line(&today)));
        let before = std::fs::read_to_string(path(t.path(), DAYS)).unwrap();
        let again = DayRow { work_min: Some(1), ..row("2026-12-09", at("2026-12-10", 8, 0)) };
        assert!(!upsert_day(t.path(), &again).unwrap());
        assert_eq!(std::fs::read_to_string(path(t.path(), DAYS)).unwrap(), before);
        let newer = DayRow { work_min: Some(99), ..row("2026-12-10", at("2026-12-10", 10, 0)) };
        assert!(upsert_day(t.path(), &newer).unwrap());
        let all = days(t.path());
        assert_eq!(all.len(), 2);
        assert_eq!(all[1].work_min, Some(99));
        assert_eq!(all[0], yesterday);
        // A day not there yet is added.
        assert!(upsert_day(t.path(), &row("2026-12-11", at("2026-12-11", 1, 0))).unwrap());
        assert_eq!(days(t.path()).len(), 3);
    }

    #[test]
    fn bad_lines_are_skipped_and_kept() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (row("2026-12-09", 1), row("2026-12-10", at("2026-12-10", 9, 0)));
        put(t.path(), DAYS, &format!("{}\n{{nope\n{}\n", line(&a), line(&b)));
        assert_eq!(days(t.path()).len(), 2);
        assert!(upsert_day(t.path(), &DayRow { work_min: Some(5), ..b.clone() }).unwrap());
        let text = std::fs::read_to_string(path(t.path(), DAYS)).unwrap();
        assert!(text.lines().any(|l| l == "{nope"), "{text}");
        assert_eq!(days(t.path()).len(), 2);
    }

    #[test]
    fn gap_open_then_close() {
        let t = tempfile::tempdir().unwrap();
        open_gap(t.path(), &Gap { from: 100, to: None, why: Why::Term, back: None }).unwrap();
        let g = gaps(t.path());
        assert_eq!(g.len(), 1);
        assert!(g[0].to.is_none());
        assert!(close_gap(t.path(), 700, Back::Rapp).unwrap());
        let text = std::fs::read_to_string(path(t.path(), ATTENDANCE)).unwrap();
        assert!(text.contains("\"to\":700") && text.contains("\"back\":\"rapp\"") && text.contains("\"why\":\"term\""), "{text}");
        assert!(!close_gap(t.path(), 800, Back::Start).unwrap(), "nothing is open");
    }

    #[test]
    fn prepend_goes_first_and_keeps_bad_lines() {
        let t = tempfile::tempdir().unwrap();
        let today = row("2026-12-10", at("2026-12-10", 9, 0));
        put(t.path(), DAYS, &format!("{}\n{{nope\n", line(&today)));
        let old = [row("2026-12-08", 1), row("2026-12-09", 2)];
        prepend_days(t.path(), &old).unwrap();
        let text = std::fs::read_to_string(path(t.path(), DAYS)).unwrap();
        assert!(text.lines().any(|l| l == "{nope"), "{text}");
        let dates: Vec<String> = days(t.path()).into_iter().map(|r| r.date).collect();
        assert_eq!(dates, ["2026-12-08", "2026-12-09", "2026-12-10"]);
        prepend_days(t.path(), &[]).unwrap();
        assert_eq!(std::fs::read_to_string(path(t.path(), DAYS)).unwrap(), text);
    }

    #[test]
    fn down_by_a_short_minute() {
        let g = [Gap { from: at("2026-12-10", 11, 0), to: Some(at("2026-12-10", 11, 0) + 7), why: Why::Term, back: None }];
        assert_eq!(down_in_by(&g, date("2026-12-10"), at("2026-12-10", 12, 0), 2).term, 3);
        assert_eq!(down_in(&g, date("2026-12-10"), at("2026-12-10", 12, 0)).term, 0);
    }

    #[test]
    fn down_splits_at_midnight() {
        let g = [Gap { from: at("2026-12-09", 23, 50), to: Some(at("2026-12-10", 0, 20)), why: Why::Term, back: None }];
        let now = at("2026-12-10", 12, 0);
        assert_eq!(down_in(&g, date("2026-12-09"), now).term, 10);
        assert_eq!(down_in(&g, date("2026-12-10"), now).term, 20);
        let open = [Gap { from: at("2026-12-10", 11, 0), to: None, why: Why::Service, back: None }];
        assert_eq!(down_in(&open, date("2026-12-10"), now), Down { service: 60, term: 0, off: 0 });
    }
}
