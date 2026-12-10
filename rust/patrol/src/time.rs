//! The time of a round: local, as the Host's files have it.

use chrono::{Datelike, Local, NaiveDateTime, Offset};

#[derive(Clone, Debug)]
pub struct Now {
    pub at: NaiveDateTime,
    /// Seconds since the Unix epoch.
    pub epoch: u64,
    /// "JST" at UTC+9 (as the Host's logs have it), else "UTC+h" or "UTC+h:mm".
    pub zone: String,
}

impl Now {
    pub fn local() -> Now {
        let t = Local::now();
        Now { at: t.naive_local(), epoch: t.timestamp().max(0) as u64, zone: zone(t.offset().fix().local_minus_utc()) }
    }

    /// For tests: `at` in JST.
    pub fn at(at: NaiveDateTime, epoch: u64) -> Now {
        Now { at, epoch, zone: "JST".into() }
    }

    /// `MM-DD HH:MM`: what a report starts with.
    pub fn stamp(&self) -> String {
        self.at.format("%m-%d %H:%M").to_string()
    }

    /// `YYYY-MM-DD HH:MM`.
    pub fn full(&self) -> String {
        self.at.format("%Y-%m-%d %H:%M").to_string()
    }

    pub fn day(&self) -> String {
        self.at.format("%Y-%m-%d").to_string()
    }

    pub fn month_day(&self) -> String {
        format!("{:02}-{:02}", self.at.month(), self.at.day())
    }
}

/// The label of an offset east of UTC, in seconds.
pub fn zone(secs: i32) -> String {
    if secs == 9 * 3600 {
        return "JST".into();
    }
    let sign = if secs < 0 { '-' } else { '+' };
    let (h, m) = (secs.abs() / 3600, secs.abs() % 3600 / 60);
    if m == 0 {
        format!("UTC{sign}{h}")
    } else {
        format!("UTC{sign}{h}:{m:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones() {
        assert_eq!(zone(32400), "JST");
        assert_eq!(zone(0), "UTC+0");
        assert_eq!(zone(-5 * 3600), "UTC-5");
        assert_eq!(zone(5 * 3600 + 1800), "UTC+5:30");
    }
}
