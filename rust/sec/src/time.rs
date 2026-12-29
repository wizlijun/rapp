//! RFC 3339 UTC times (what the relay's audit writes) and seconds since 1970, without a date library.

use std::time::{SystemTime, UNIX_EPOCH};

/// A digest counts in slots this long (spec §7.1): what L1 and A3 count "within 10 minutes" on.
pub const SLOT: u64 = 600;

/// Seconds of `2026-12-28T06:12:34.567Z` (fractions dropped); None for anything else.
pub fn parse(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    if *b.last()? != b'Z' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u64> {
        let p = s.get(r)?;
        p.bytes().all(|c| c.is_ascii_digit()).then(|| p.parse().ok())?
    };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, se) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let rest = &s[19..s.len() - 1];
    if !(rest.is_empty() || (rest.starts_with('.') && rest.len() > 1 && rest[1..].bytes().all(|c| c.is_ascii_digit()))) {
        return None;
    }
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 || y < 1970 {
        return None;
    }
    let days = days_from_civil(y as i64, mo as i64, d as i64);
    u64::try_from(days).ok().map(|days| days * 86_400 + h * 3600 + mi * 60 + se)
}

/// `2026-12-28T06:10:00Z`.
pub fn format(secs: u64) -> String {
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let s = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

/// `2026-12-28`: the UTC day.
pub fn day(secs: u64) -> String {
    format(secs)[..10].to_string()
}

/// The start of the slot `secs` is in.
pub fn slot(secs: u64) -> u64 {
    secs - secs % SLOT
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// Howard Hinnant's algorithms (public domain).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { yoe + era * 400 + 1 } else { yoe + era * 400 }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_round_trips() {
        assert_eq!(parse("2026-12-28T06:12:34.567Z"), Some(1_798_438_354));
        assert_eq!(parse("2026-12-28T06:12:34Z"), Some(1_798_438_354));
        assert_eq!(format(1_798_438_354), "2026-12-28T06:12:34Z");
        assert_eq!(day(1_798_438_354), "2026-12-28");
        assert_eq!(parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse(&format(951_782_400)), Some(951_782_400)); // 2000-02-29
        for bad in ["", "2026-12-28", "2026-12-28T06:12:34", "2026-13-01T00:00:00Z", "2026-12-28T06:12:34.Z", "x026-12-28T06:12:34Z"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(slot(1_798_438_354), 1_798_438_200);
    }
}
