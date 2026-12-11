//! The times of the Host's scheduled jobs (cron spec 2026-12-10 §3, §4): 5-field cron expressions (the day of the month
//! and the day of the week are either, as in Vixie cron), `every` and `at`, the zone, and the next time after
//! an instant. Instants are Unix milliseconds; a wall clock is a `NaiveDateTime` in the job's zone.

use chrono::{DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc};

/// What a zone may be written as.
pub const TZ_RULE: &str = "tz 只能不写（用这台设备的时区）、写 UTC，或写固定时差，比如 +09:00、UTC+9";

/// The zone a job's times are read in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    /// This device's, daylight saving and all.
    Local,
    Fixed(FixedOffset),
}

impl Zone {
    /// None or empty: this device's. Else `UTC`, `UTC+9`, `+09:00`, `-0530`; IANA names are not known here.
    pub fn parse(tz: Option<&str>) -> Result<Zone, String> {
        let Some(s) = tz.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(Zone::Local) };
        if s.eq_ignore_ascii_case("local") {
            return Ok(Zone::Local);
        }
        let upper = s.to_ascii_uppercase();
        let rest = upper.strip_prefix("UTC").or_else(|| upper.strip_prefix("GMT")).unwrap_or(&upper);
        if rest.is_empty() {
            return Ok(Zone::Fixed(FixedOffset::east_opt(0).ok_or(TZ_RULE)?));
        }
        let (sign, num) = match rest.chars().next() {
            Some('+') => (1, &rest[1..]),
            Some('-') => (-1, &rest[1..]),
            _ => return Err(TZ_RULE.into()),
        };
        let (h, m) = match num.split_once(':') {
            Some((h, m)) => (h, m),
            None if num.len() == 4 => (&num[..2], &num[2..]),
            None => (num, "0"),
        };
        let digits = |x: &str| !x.is_empty() && x.len() <= 2 && x.chars().all(|c| c.is_ascii_digit());
        if !digits(h) || !digits(m) {
            return Err(TZ_RULE.into());
        }
        let (h, m): (i32, i32) = (h.parse().map_err(|_| TZ_RULE)?, m.parse().map_err(|_| TZ_RULE)?);
        if h > 14 || m > 59 {
            return Err(TZ_RULE.into());
        }
        FixedOffset::east_opt(sign * (h * 3600 + m * 60)).map(Zone::Fixed).ok_or_else(|| TZ_RULE.into())
    }

    /// The wall clock at instant `ms`.
    pub fn wall(&self, ms: i64) -> NaiveDateTime {
        let utc = DateTime::<Utc>::from_timestamp_millis(ms).unwrap_or_default();
        match self {
            Zone::Local => utc.with_timezone(&Local).naive_local(),
            Zone::Fixed(o) => utc.with_timezone(o).naive_local(),
        }
    }

    /// The instant of wall clock `t`: the earlier of two (the hour that repeats), none in the hour that is skipped.
    pub fn instant(&self, t: NaiveDateTime) -> Option<i64> {
        match self {
            Zone::Local => Local.from_local_datetime(&t).earliest().map(|d| d.timestamp_millis()),
            Zone::Fixed(o) => o.from_local_datetime(&t).earliest().map(|d| d.timestamp_millis()),
        }
    }

    /// How it reads after a time: nothing for this device's.
    pub fn label(&self) -> Option<String> {
        match self {
            Zone::Local => None,
            Zone::Fixed(o) => Some(crate::time::zone(o.local_minus_utc()).replace("JST", "UTC+9")),
        }
    }
}

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

/// A 5-field cron expression: minute, hour, day of the month, month, day of the week (0 and 7 are Sunday).
#[derive(Clone, Debug, PartialEq)]
pub struct Cron {
    pub min: u64,
    pub hour: u32,
    pub dom: u32,
    pub month: u16,
    pub dow: u8,
    /// The field starts with `*`: with both restricted a day is either's, else both's (Vixie cron).
    pub dom_any: bool,
    pub dow_any: bool,
}

/// One field's values as bits; `names` stand for `base` on.
fn field(s: &str, lo: u32, hi: u32, names: &[&str], base: u32, what: &str) -> Result<u64, String> {
    let bad = || format!("cron 表达式的「{what}」不对：{s}");
    let val = |x: &str| -> Result<u32, String> {
        if let Ok(n) = x.parse::<u32>() {
            return Ok(n);
        }
        let up = x.to_ascii_uppercase();
        names.iter().position(|n| *n == up).map(|i| i as u32 + base).ok_or_else(bad)
    };
    let mut mask = 0u64;
    for part in s.split(',') {
        let (range, step) = match part.split_once('/') {
            Some((r, st)) => (r, Some(st.parse::<u32>().ok().filter(|n| *n >= 1).ok_or_else(bad)?)),
            None => (part, None),
        };
        let (a, b) = if range == "*" {
            (lo, hi)
        } else if let Some((x, y)) = range.split_once('-') {
            (val(x)?, val(y)?)
        } else {
            let v = val(range)?;
            (v, if step.is_some() { hi } else { v })
        };
        if a < lo || b > hi || a > b {
            return Err(bad());
        }
        let mut v = a;
        while v <= b {
            mask |= 1 << v;
            v += step.unwrap_or(1);
        }
    }
    Ok(mask)
}

impl Cron {
    pub fn parse(expr: &str) -> Result<Cron, String> {
        let f: Vec<&str> = expr.split_whitespace().collect();
        if f.len() != 5 {
            return Err("cron 表达式要写 5 段：分 时 日 月 星期，比如 0 9 * * 1-5".into());
        }
        let mut dow = field(f[4], 0, 7, &DAYS, 0, "星期")?;
        if dow & (1 << 7) != 0 {
            dow = (dow | 1) & 0x7f;
        }
        Ok(Cron {
            min: field(f[0], 0, 59, &[], 0, "分")?,
            hour: field(f[1], 0, 23, &[], 0, "时")? as u32,
            dom: field(f[2], 1, 31, &[], 0, "日")? as u32,
            month: field(f[3], 1, 12, &MONTHS, 1, "月")? as u16,
            dow: dow as u8,
            dom_any: f[2].starts_with('*'),
            dow_any: f[4].starts_with('*'),
        })
    }

    pub fn day(&self, d: NaiveDate) -> bool {
        if self.month & (1 << d.month()) == 0 {
            return false;
        }
        let dom = self.dom & (1 << d.day()) != 0;
        let dow = self.dow & (1 << d.weekday().num_days_from_sunday()) != 0;
        match (self.dom_any, self.dow_any) {
            (true, true) => true,
            (true, false) => dow,
            (false, true) => dom,
            (false, false) => dom || dow,
        }
    }

    /// The first minute after `after` (strictly) that matches, within 5 years.
    pub fn next_after(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        let start = after.with_second(0)?.with_nanosecond(0)? + Duration::minutes(1);
        let mut day = start.date();
        for _ in 0..(366 * 5) {
            if self.day(day) {
                let first = day == start.date();
                for h in (if first { start.hour() } else { 0 })..24 {
                    if self.hour & (1 << h) == 0 {
                        continue;
                    }
                    let from = if first && h == start.hour() { start.minute() } else { 0 };
                    if let Some(m) = (from..60).find(|m| self.min & (1 << m) != 0) {
                        return Some(day.and_time(NaiveTime::from_hms_opt(h, m, 0)?));
                    }
                }
            }
            day = day.succ_opt()?;
        }
        None
    }

    /// The single minute and the hours, when it is one minute of some hours: for how it reads.
    pub fn at_minute(&self) -> Option<(u32, Vec<u32>)> {
        (self.min.count_ones() == 1).then(|| (self.min.trailing_zeros(), (0..24).filter(|h| self.hour & (1 << h) != 0).collect()))
    }
}

/// The first instant after `after_ms` that `c` matches in `zone`.
pub fn cron_after(c: &Cron, zone: Zone, after_ms: i64) -> Option<i64> {
    let mut wall = zone.wall(after_ms);
    for _ in 0..4 {
        let n = c.next_after(wall)?;
        if let Some(ms) = zone.instant(n).filter(|ms| *ms > after_ms) {
            return Some(ms);
        }
        wall = n;
    }
    None
}

/// `10m`, `1h`, `1d` in milliseconds: at least a minute, at most a year.
pub fn parse_every(s: &str) -> Result<i64, String> {
    let bad = || format!("every 要写成 10m、1h、1d 这样（至少 1 分钟）：{s}");
    let s = s.trim();
    let unit = s.chars().last().ok_or_else(bad)?;
    let n: i64 = s[..s.len() - unit.len_utf8()].parse().map_err(|_| bad())?;
    let ms = match unit {
        'm' => n.checked_mul(60_000),
        'h' => n.checked_mul(3_600_000),
        'd' => n.checked_mul(86_400_000),
        _ => None,
    }
    .ok_or_else(bad)?;
    if !(60_000..=366 * 86_400_000).contains(&ms) {
        return Err(bad());
    }
    Ok(ms)
}

/// When `at` is: `2026-12-12T15:00` (this device's time), with seconds or a space, or with an offset
/// (`2026-12-12T15:00:00+09:00`).
pub fn at_instant(s: &str) -> Result<i64, String> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Ok(d.timestamp_millis());
    }
    for f in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(t) = NaiveDateTime::parse_from_str(s, f) {
            return Zone::Local.instant(t).ok_or_else(|| format!("这个时刻在这台设备上不存在（夏令时跳过的那一小时）：{s}"));
        }
    }
    Err(format!("at 要写成 2026-12-12T15:00 这样，或 20m、2h、1d 这样的相对时间：{s}"))
}

/// `at` as given to a command: relative (`20m`) from `now_ms`, else as `at_instant`; written back as this device's
/// time when it was relative.
pub fn at_given(s: &str, now_ms: i64) -> Result<String, String> {
    if let Ok(ms) = parse_every(s) {
        return Ok(Zone::Local.wall(now_ms + ms).format("%Y-%m-%dT%H:%M:%S").to_string());
    }
    at_instant(s).map(|_| s.trim().to_string())
}

/// `HH:MM`.
pub fn hm(s: &str) -> Result<NaiveTime, String> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").map_err(|_| format!("时段要写成 09:00 这样：{s}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    fn next(expr: &str, after: &str) -> String {
        Cron::parse(expr).unwrap().next_after(t(after)).unwrap().format("%Y-%m-%d %H:%M").to_string()
    }

    #[test]
    fn next_times() {
        // 2026-12-11 is a Friday.
        assert_eq!(next("0 9 * * *", "2026-12-11 08:59"), "2026-12-11 09:00");
        assert_eq!(next("0 9 * * *", "2026-12-11 09:00"), "2026-12-12 09:00", "strictly after");
        assert_eq!(next("0 10 * * 1-5", "2026-12-11 10:30"), "2026-12-14 10:00", "Friday after ten: Monday");
        assert_eq!(next("0 10 * * mon", "2026-12-11 10:30"), "2026-12-14 10:00");
        assert_eq!(next("*/15 * * * *", "2026-12-11 10:07"), "2026-12-11 10:15");
        assert_eq!(next("30 23 31 * *", "2026-12-01 00:00"), "2026-12-31 23:30");
        assert_eq!(next("0 0 31 * *", "2027-01-31 01:00"), "2027-03-31 00:00", "February has none");
        assert_eq!(next("0 0 29 2 *", "2026-03-01 00:00"), "2028-02-29 00:00");
        assert_eq!(next("0 12 * * 0", "2026-12-11 00:00"), "2026-12-13 12:00");
        assert_eq!(next("0 12 * * 7", "2026-12-11 00:00"), "2026-12-13 12:00", "7 is Sunday too");
        assert_eq!(next("5,35 8-9 * * *", "2026-12-11 08:06"), "2026-12-11 08:35");
        assert_eq!(next("0 9 * jan,dec *", "2026-11-30 10:00"), "2026-12-01 09:00");
        // Both days restricted: either (the 1st, or a Monday).
        assert_eq!(next("0 9 1 * 1", "2026-12-11 10:00"), "2026-12-14 09:00");
        assert_eq!(next("0 9 1 * 1", "2026-12-29 10:00"), "2027-01-01 09:00");
        // A step on the day of the week counts as a star there.
        assert_eq!(next("0 9 1 * */1", "2026-12-11 10:00"), "2027-01-01 09:00");
        assert!(Cron::parse("0 9 31 2 *").unwrap().next_after(t("2026-01-01 00:00")).is_none());
    }

    #[test]
    fn bad_expressions() {
        for e in ["", "* * * *", "* * * * * *", "60 * * * *", "* 24 * * *", "* * 0 * *", "* * * 13 *", "* * * * 8", "*/0 * * * *", "5-1 * * * *", "x * * * *", "1,,2 * * * *"] {
            assert!(Cron::parse(e).is_err(), "{e}");
        }
    }

    #[test]
    fn zones() {
        assert_eq!(Zone::parse(None), Ok(Zone::Local));
        assert_eq!(Zone::parse(Some("")), Ok(Zone::Local));
        let fixed = |s: i32| Ok(Zone::Fixed(FixedOffset::east_opt(s).unwrap()));
        assert_eq!(Zone::parse(Some("UTC")), fixed(0));
        assert_eq!(Zone::parse(Some("UTC+9")), fixed(9 * 3600));
        assert_eq!(Zone::parse(Some("+09:00")), fixed(9 * 3600));
        assert_eq!(Zone::parse(Some("-0530")), fixed(-(5 * 3600 + 1800)));
        for bad in ["Asia/Tokyo", "+15", "UTC+9:60", "9", "+", "+1:2:3"] {
            assert!(Zone::parse(Some(bad)).is_err(), "{bad}");
        }
        // 2026-12-11 00:00 UTC is 09:00 at UTC+9.
        let z = Zone::parse(Some("UTC+9")).unwrap();
        let ms = Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap().timestamp_millis();
        assert_eq!(z.wall(ms), t("2026-12-11 09:00"));
        assert_eq!(z.instant(t("2026-12-11 09:00")), Some(ms));
        let c = Cron::parse("0 9 * * *").unwrap();
        assert_eq!(cron_after(&c, z, ms), Some(ms + 86_400_000));
        assert_eq!(cron_after(&c, z, ms - 1), Some(ms));
        assert_eq!(z.label().as_deref(), Some("UTC+9"));
    }

    #[test]
    fn every_and_at() {
        assert_eq!(parse_every("10m"), Ok(600_000));
        assert_eq!(parse_every("1h"), Ok(3_600_000));
        assert_eq!(parse_every("2d"), Ok(2 * 86_400_000));
        for bad in ["0m", "10", "m", "10s", "1.5h", "-1m", "400d", "十m"] {
            assert!(parse_every(bad).is_err(), "{bad}");
        }
        assert!(at_instant("2026-12-12T15:00").is_ok());
        assert!(at_instant("2026-12-12 15:00:30").is_ok());
        assert_eq!(at_instant("2026-12-12T15:00:00+09:00"), Ok(Utc.with_ymd_and_hms(2026, 12, 12, 6, 0, 0).unwrap().timestamp_millis()));
        assert!(at_instant("tomorrow").is_err());
        let now = Utc.with_ymd_and_hms(2026, 12, 11, 0, 0, 0).unwrap().timestamp_millis();
        let rel = at_given("20m", now).unwrap();
        assert_eq!(at_instant(&rel), Ok(now + 20 * 60_000));
        assert_eq!(at_given(" 2026-12-12T15:00 ", now).unwrap(), "2026-12-12T15:00");
        assert!(hm("9:00").is_ok() && hm("23:59").is_ok() && hm("24:00").is_err() && hm("x").is_err());
    }
}
