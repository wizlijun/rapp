//! Times: unix seconds in, local calendar days out (summaries are per local day, spec §9.4).

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Utc};
pub use rapp_conn::res::log::day;

pub fn now() -> i64 {
    Utc::now().timestamp()
}

/// An RFC 3339 time (`2026-12-01T13:49:54.837Z`), or a number of seconds or milliseconds since 1970.
pub fn parse(v: &serde_json::Value) -> Option<i64> {
    match v {
        serde_json::Value::String(s) => DateTime::parse_from_rfc3339(s).ok().map(|t| t.timestamp()),
        serde_json::Value::Number(n) => {
            let x = n.as_f64()?;
            // Milliseconds once past the year 33658 in seconds.
            Some(if x > 1e12 { (x / 1000.0) as i64 } else { x as i64 })
        }
        _ => None,
    }
}

/// Seconds this device's local time is ahead of UTC at `t` (Tokyo: 32400), so another device can tell which day its
/// 「今天」 covers.
pub fn utc_offset(t: i64) -> i32 {
    Local.timestamp_opt(t, 0).single().map_or(0, |d| d.offset().local_minus_utc())
}

/// The start and end (exclusive) of local day `d`, in unix seconds.
pub fn bounds(d: &str) -> Option<(i64, i64)> {
    let date = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    let start = Local.from_local_datetime(&date.and_hms_opt(0, 0, 0)?).earliest()?.timestamp();
    let next = date.succ_opt()?;
    let end = Local.from_local_datetime(&next.and_hms_opt(0, 0, 0)?).earliest()?.timestamp();
    Some((start, end))
}

/// The local day `n` days before `t`'s.
pub fn days_before(t: i64, n: i64) -> String {
    let d = Local.timestamp_opt(t, 0).single().map(|d| d.date_naive()).unwrap_or_default();
    (d - chrono::Duration::days(n)).format("%Y-%m-%d").to_string()
}

/// `(weekday 1..=7 with Monday 1, day of month)` of local day `d`.
pub fn week_and_month(d: &str) -> Option<(u32, u32)> {
    let date = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    Some((date.weekday().number_from_monday(), date.day()))
}

/// How many days the month of local day `d` has.
pub fn month_days(d: &str) -> Option<u32> {
    let date = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    let (y, m) = (date.year(), date.month());
    let next = if m == 12 { NaiveDate::from_ymd_opt(y + 1, 1, 1)? } else { NaiveDate::from_ymd_opt(y, m + 1, 1)? };
    u32::try_from((next - date.with_day(1)?).num_days()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_the_forms_the_clis_write() {
        assert_eq!(parse(&json!("2026-12-01T00:00:00Z")), Some(1796083200));
        assert_eq!(parse(&json!("2026-12-01T08:00:00+08:00")), Some(1796083200));
        assert_eq!(parse(&json!(1796083200)), Some(1796083200));
        assert_eq!(parse(&json!(1796083200123u64)), Some(1796083200));
        assert_eq!(parse(&json!("nope")), None);
    }

    #[test]
    fn months_have_their_days() {
        assert_eq!(month_days("2026-12-10"), Some(31));
        assert_eq!(month_days("2028-02-01"), Some(29));
        assert_eq!(month_days("2026-11-30"), Some(30));
        assert_eq!(month_days("nope"), None);
    }

    #[test]
    fn a_day_has_its_bounds() {
        let t = 1796083200 + 3600;
        let d = day(t);
        let (s, e) = bounds(&d).unwrap();
        assert!(s <= t && t < e);
        assert!((82800..=90000).contains(&(e - s)));
        assert_eq!(day(e), days_before(e, 0));
        assert_eq!(days_before(t, 1), day(s - 1));
    }

    #[test]
    fn the_offset_puts_midnight_at_the_day_start() {
        let t = 1796083200 + 3600;
        let (s, _) = bounds(&day(t)).unwrap();
        // Local midnight is a whole day in local seconds.
        assert_eq!((s + i64::from(utc_offset(s))).rem_euclid(86400), 0);
    }
}
