//! The daily budget (日预算) and the maze's share of it (host-roles-maze spec): the daily budget is this device's tokens
//! over the 7 local days before today, divided by 7 (tokens = input + cache_write + output, as `rapp tokens daily`
//! counts them); one share covers noon to noon, local time, and "today" is the day that window opened.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::Value;
use std::collections::BTreeMap;

/// The share used when the Host's `rapp-host.json` cannot be read (the default of `maze.share`).
pub const DEFAULT_SHARE: u8 = 30;

/// The budget of one day: the 7 days before today, their daily mean, and the maze's share of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Budget {
    pub week: u64,
    pub daily: u64,
    pub share: u8,
    pub maze: u64,
}

/// A daily row's tokens: input + cache_write + output (cache reads are not counted).
pub fn day_tokens(row: &Value) -> u64 {
    let t = &row["tokens"];
    ["input", "cache_write", "output"].iter().map(|k| t[k].as_u64().unwrap_or(0)).sum()
}

/// The budget from the daily rows (by local date `YYYY-MM-DD`) for local day `today`: its 7 days before, a day with no
/// row counting 0. `share` is in %.
pub fn budget_of(daily: &BTreeMap<String, Value>, today: &str, share: u8) -> Budget {
    let week = match NaiveDate::parse_from_str(today, "%Y-%m-%d") {
        Ok(d) => (1..=7)
            .map(|n| (d - Duration::days(n)).format("%Y-%m-%d").to_string())
            .map(|day| daily.get(&day).map_or(0, day_tokens))
            .sum(),
        Err(_) => 0,
    };
    let daily = week / 7;
    Budget { week, daily, share, maze: daily * u64::from(share) / 100 }
}

/// The budget of the window `local` falls in: [`budget_of`] the day the window opened, so it stays the same from noon
/// to noon and does not change at midnight.
pub fn budget_for(daily: &BTreeMap<String, Value>, local: NaiveDateTime, share: u8) -> Budget {
    let opened = quota_window(local).0.date().format("%Y-%m-%d").to_string();
    budget_of(daily, &opened, share)
}

/// The noon-to-noon window (local time) that `local` falls in: one maze share covers it.
pub fn quota_window(local: NaiveDateTime) -> (NaiveDateTime, NaiveDateTime) {
    let noon = local.date().and_time(NaiveTime::from_hms_opt(12, 0, 0).expect("noon"));
    if local >= noon {
        (noon, noon + Duration::days(1))
    } else {
        (noon - Duration::days(1), noon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    #[test]
    fn budget_is_the_seven_days_before_today() {
        let row = |d: &str, n: u64| (d.to_string(), json!({"date": d, "tokens": {"input": n, "cache_write": 0, "output": 0, "cache_read": 999}}));
        let daily: BTreeMap<_, _> = [row("2026-12-12", 1), row("2026-12-13", 7_000_000), row("2026-12-19", 7_000_000), row("2026-12-20", 50_000_000)].into();
        let b = budget_of(&daily, "2026-12-20", 30);
        assert_eq!(b.week, 14_000_000, "12-13..12-19; today and 12-12 are out; cache_read not counted");
        assert_eq!((b.daily, b.maze), (2_000_000, 600_000));
        assert_eq!(budget_of(&daily, "2026-12-20", 0).maze, 0);
        assert_eq!(budget_of(&BTreeMap::new(), "2026-12-20", 30).daily, 0);
    }

    #[test]
    fn day_tokens_adds_input_cache_write_and_output() {
        assert_eq!(day_tokens(&json!({"tokens": {"input": 1, "cache_write": 20, "output": 300, "cache_read": 4000}})), 321);
        assert_eq!(day_tokens(&json!({})), 0);
    }

    #[test]
    fn budget_for_stays_fixed_in_one_window() {
        let row = |d: &str, n: u64| (d.to_string(), json!({"tokens": {"input": n}}));
        // 12-12 light, 12-19 heavy: a budget by calendar day would jump at midnight.
        let daily: BTreeMap<_, _> = [row("2026-12-12", 0), row("2026-12-13", 7_000_000), row("2026-12-19", 70_000_000)].into();
        let t = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        let evening = budget_for(&daily, t("2026-12-19 23:59"), 30);
        let night = budget_for(&daily, t("2026-12-20 00:01"), 30);
        let morning = budget_for(&daily, t("2026-12-20 11:59"), 30);
        assert_eq!(evening, night);
        assert_eq!(night, morning);
        assert_eq!(night, budget_of(&daily, "2026-12-19", 30), "the window opened on 12-19: days 12-12..12-18");
        // The next window opens at noon and takes 12-19 in.
        assert_eq!(budget_for(&daily, t("2026-12-20 12:00"), 30), budget_of(&daily, "2026-12-20", 30));
        assert_ne!(budget_for(&daily, t("2026-12-20 12:00"), 30), night);
    }

    #[test]
    fn the_window_runs_noon_to_noon() {
        let t = |s: &str| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        assert_eq!(quota_window(t("2026-12-20 03:00")), (t("2026-12-19 12:00"), t("2026-12-20 12:00")));
        assert_eq!(quota_window(t("2026-12-20 12:00")), (t("2026-12-20 12:00"), t("2026-12-21 12:00")));
        assert_eq!(quota_window(t("2026-12-20 23:59")), (t("2026-12-20 12:00"), t("2026-12-21 12:00")));
    }
}
