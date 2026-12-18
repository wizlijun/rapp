//! Quota windows (AI usage spec §7, §8, §10): what was read, when; a window past its reset time counts as reset; the
//! warning level of each, with the 5-hour window's speed forecast from the last 30 minutes of readings.

use serde_json::{json, Value};
use std::collections::BTreeMap;

/// One quota window as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    /// `5h`, `week`, or another length (`7d`, `24h`, …).
    pub kind: String,
    /// For quotas counted per model (agy).
    pub model: Option<String>,
    pub used_pct: f64,
    pub resets_at: Option<i64>,
    pub read_at: i64,
}

impl Window {
    pub fn new(kind: String, model: Option<String>, used_pct: f64, resets_at: Option<i64>, read_at: i64) -> Window {
        Window { kind, model, used_pct: used_pct.clamp(0.0, 100.0), resets_at, read_at }
    }

    fn key(&self) -> String {
        format!("{}|{}", self.kind, self.model.as_deref().unwrap_or(""))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Warn,
    Danger,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Warn => "warn",
            Level::Danger => "danger",
        }
    }
}

pub const WARN_PCT: f64 = 80.0;
pub const DANGER_PCT: f64 = 95.0;
/// How far back the speed forecast looks, and how much the window must have grown in that time.
const TREND_SECS: i64 = 30 * 60;
const TREND_RISE: f64 = 5.0;

/// The readings of the last 30 minutes, per window, for the speed forecast.
#[derive(Default)]
pub struct Trend(BTreeMap<String, Vec<(i64, f64)>>);

impl Trend {
    /// Remembers `w` (once per reading time), forgetting what is older than 30 minutes or before a reset.
    pub fn note(&mut self, provider: &str, w: &Window) {
        let pts = self.0.entry(format!("{provider}|{}", w.key())).or_default();
        if pts.last().is_some_and(|(t, _)| *t >= w.read_at) {
            return;
        }
        // A drop means the window started over.
        if pts.last().is_some_and(|(_, u)| w.used_pct + 1.0 < *u) {
            pts.clear();
        }
        pts.push((w.read_at, w.used_pct));
        pts.retain(|(t, _)| w.read_at - t <= TREND_SECS);
    }

    /// Minutes until `w` runs out at the last 30 minutes' pace, when it would run out before it resets.
    pub fn eta_min(&self, provider: &str, w: &Window, now: i64) -> Option<i64> {
        if w.kind != "5h" {
            return None;
        }
        let pts = self.0.get(&format!("{provider}|{}", w.key()))?;
        eta(pts, w, now)
    }
}

/// The least-squares slope of `pts` (percent per second), if it rose at least `TREND_RISE` within 30 minutes.
fn eta(pts: &[(i64, f64)], w: &Window, now: i64) -> Option<i64> {
    if pts.len() < 2 {
        return None;
    }
    let (first, last) = (pts.first()?, pts.last()?);
    if last.0 - first.0 > TREND_SECS || last.1 - first.1 < TREND_RISE {
        return None;
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0 as f64).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = pts.iter().map(|p| (p.0 as f64 - mx) * (p.1 - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p.0 as f64 - mx).powi(2)).sum();
    if sxx <= 0.0 || sxy <= 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    let at = last.0 as f64 + (100.0 - last.1) / slope;
    let mins = ((at - now as f64) / 60.0).max(0.0).round() as i64;
    match w.resets_at {
        Some(r) if (at as i64) >= r => None,
        _ => Some(mins),
    }
}

/// A window as sent (`{kind, model?, used_pct, resets_at, read_at, level, eta_min?, recovered?}`) and its level. Past its
/// reset time it is reset: used 0, `recovered`, never a warning.
pub fn window_json(provider: &str, w: &Window, trend: &Trend, now: i64) -> (Value, Level) {
    let mut v = json!({"kind": w.kind, "used_pct": round1(w.used_pct), "resets_at": w.resets_at, "read_at": w.read_at});
    if let Some(m) = &w.model {
        v["model"] = json!(m);
    }
    if w.resets_at.is_some_and(|r| r <= now) {
        v["used_pct"] = json!(0.0);
        v["recovered"] = json!(true);
        v["level"] = json!("ok");
        return (v, Level::Ok);
    }
    let mut level = if w.used_pct >= DANGER_PCT {
        Level::Danger
    } else if w.used_pct >= WARN_PCT {
        Level::Warn
    } else {
        Level::Ok
    };
    if let Some(m) = trend.eta_min(provider, w, now) {
        v["eta_min"] = json!(m);
        level = level.max(Level::Warn);
    }
    v["level"] = json!(level.as_str());
    (v, level)
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// What `rapp statusline` recorded for Claude (`{"at","rate_limits":{"five_hour":{..},"seven_day":{..}},"model"}`): its
/// windows, each read when the relay last took it (`rapp_read_at`, else the record's `at`). A window missing from the
/// record is not there.
pub fn claude_windows(rec: &Value) -> Vec<Window> {
    let at = super::time::parse(&rec["at"]).unwrap_or(0);
    let rl = &rec["rate_limits"];
    let mut out = Vec::new();
    for (key, kind) in [("five_hour", "5h"), ("seven_day", "week"), ("seven_day_opus", "week"), ("seven_day_sonnet", "week")] {
        let w = &rl[key];
        let Some(used) = pct_of(w) else { continue };
        let model = match key {
            "seven_day_opus" => Some("opus".to_string()),
            "seven_day_sonnet" => Some("sonnet".to_string()),
            _ => None,
        };
        let read = w["rapp_read_at"].as_i64().unwrap_or(at);
        out.push(Window::new(kind.into(), model, used, reset_of(w, at), read));
    }
    out
}

/// A used share in percent: `used_percentage` / `used_percent` / `utilization` (0–100), or `remaining_fraction`
/// (0–1) / `remaining_percent`.
fn pct_of(w: &Value) -> Option<f64> {
    for k in ["used_percentage", "used_percent", "utilization", "usedPercentage", "usedPercent"] {
        if let Some(x) = w[k].as_f64() {
            return Some(x);
        }
    }
    if let Some(f) = w["remaining_fraction"].as_f64().or(w["remainingFraction"].as_f64()) {
        return Some((1.0 - f) * 100.0);
    }
    if let Some(p) = w["remaining_percent"].as_f64().or(w["remainingPercent"].as_f64()) {
        return Some(100.0 - p);
    }
    None
}

fn reset_of(w: &Value, at: i64) -> Option<i64> {
    for k in ["resets_at", "reset_at", "reset_time", "resetTime", "resetsAt"] {
        if let Some(t) = super::time::parse(&w[k]) {
            return Some(t);
        }
    }
    w["resets_in_seconds"].as_i64().or(w["reset_in_seconds"].as_i64()).map(|s| at + s)
}

/// What `rapp statusline --agy` recorded: agy's quota, counted per model, in whatever shape its status-bar JSON had
/// (spec §7.4: the field names are checked on a real machine). Takes a Claude-like `rate_limits` too, and any list
/// (or map) of buckets that each name a model and say how much is used or left.
pub fn agy_windows(rec: &Value) -> Vec<Window> {
    let at = super::time::parse(&rec["at"]).unwrap_or(0);
    let mut out = claude_windows(rec);
    let mut buckets = Vec::new();
    find_buckets(&rec["data"], &mut buckets, 0);
    for (name, b) in buckets {
        let Some(used) = pct_of(&b) else { continue };
        let model = ["model", "model_name", "display_name", "displayName", "model_id", "label", "bucket_name", "name"]
            .iter()
            .find_map(|k| b[*k].as_str().map(String::from));
        // agy names a bucket by model family and window, `gemini-5h` / `3p-weekly`: the window is read from the name.
        let named = name.as_deref().and_then(agy_bucket);
        let model = model.or_else(|| named.as_ref().map(|(family, _)| family.clone())).or(name);
        let kind = match (b["window_minutes"].as_u64(), named) {
            (Some(m), _) => super::adapters::kind_of_minutes(m),
            (None, Some((_, kind))) => kind,
            (None, None) => "5h".to_string(),
        };
        let read = b["rapp_read_at"].as_i64().unwrap_or(at);
        out.push(Window::new(kind, model, used, reset_of(&b, read), read));
    }
    out
}

/// What `rapp statusline --agy` recorded of the account: `(plan, email)` from `data.plan_tier` and `data.email`.
pub fn agy_account(rec: &Value) -> (Option<String>, Option<String>) {
    let d = &rec["data"];
    let email = d["email"]
        .as_str()
        .or_else(|| d["account"]["email"].as_str())
        .map(str::trim)
        .filter(|e| e.contains('@'))
        .map(String::from);
    let plan = d["plan_tier"].as_str().or_else(|| d["plan"].as_str()).and_then(agy_plan);
    (plan, email)
}

fn agy_plan(raw: &str) -> Option<String> {
    let t = raw.trim().to_ascii_lowercase();
    if t.is_empty() {
        return None;
    }
    if t.contains("ultra") {
        Some("google-ai-ultra".into())
    } else if t.contains("pro") {
        Some("google-ai-pro".into())
    } else if t == "api" || t.contains("pay-as-you-go") || t.contains("pay as you go") || t.contains("payg") {
        Some("api".into())
    } else {
        None
    }
}

/// A bucket name that says its window, `gemini-5h` / `3p-weekly`: (model family, window kind).
fn agy_bucket(name: &str) -> Option<(String, String)> {
    let (family, window) = name.rsplit_once('-')?;
    let kind = match window.to_ascii_lowercase().as_str() {
        "5h" => "5h",
        "weekly" | "week" | "7d" => "week",
        "daily" | "day" | "1d" => "1d",
        _ => return None,
    };
    (!family.is_empty()).then(|| (family.to_string(), kind.to_string()))
}

/// Objects that carry a used/left share, with the key they were under (a map of models). The context window's
/// fill (`context_window.used_percentage`) is no quota.
fn find_buckets(v: &Value, out: &mut Vec<(Option<String>, Value)>, depth: u32) {
    if depth > 5 {
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|x| find_buckets(x, out, depth + 1)),
        Value::Object(m) => {
            for (k, x) in m {
                if k == "context_window" {
                    continue;
                }
                if x.is_object() && pct_of(x).is_some() {
                    out.push((Some(k.clone()), x.clone()));
                } else if x.is_array() {
                    for item in x.as_array().into_iter().flatten() {
                        if pct_of(item).is_some() {
                            out.push((None, item.clone()));
                        } else {
                            find_buckets(item, out, depth + 1);
                        }
                    }
                } else if k != "rate_limits" {
                    find_buckets(x, out, depth + 1);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(used: f64, resets_at: Option<i64>, read_at: i64) -> Window {
        Window::new("5h".into(), None, used, resets_at, read_at)
    }

    #[test]
    fn levels_follow_the_table() {
        let t = Trend::default();
        let now = 1000;
        assert_eq!(window_json("c", &w(79.9, Some(5000), now), &t, now).1, Level::Ok);
        assert_eq!(window_json("c", &w(80.0, Some(5000), now), &t, now).1, Level::Warn);
        assert_eq!(window_json("c", &w(95.0, Some(5000), now), &t, now).1, Level::Danger);
        assert_eq!(window_json("c", &w(100.0, None, now), &t, now).1, Level::Danger);
    }

    #[test]
    fn a_window_past_its_reset_is_reset() {
        let (v, l) = window_json("c", &w(99.0, Some(900), 800), &Trend::default(), 1000);
        assert_eq!(l, Level::Ok);
        assert_eq!((&v["used_pct"], &v["recovered"]), (&json!(0.0), &json!(true)));
    }

    #[test]
    fn the_speed_forecast_warns_before_the_line() {
        let mut t = Trend::default();
        // 40% → 60% in 20 minutes: 1% a minute, 40 minutes to go, well before the reset 2 h out.
        for i in 0..=20 {
            t.note("c", &w(40.0 + i as f64, Some(10_000), i * 60));
        }
        let now = 20 * 60;
        let (v, l) = window_json("c", &w(60.0, Some(now + 7200), now), &t, now);
        assert_eq!(l, Level::Warn, "{v}");
        assert_eq!(v["eta_min"], 40);
        // The same pace, but the window resets before it runs out: no forecast.
        let (v, l) = window_json("c", &w(60.0, Some(now + 600), now), &t, now);
        assert_eq!(l, Level::Ok, "{v}");
    }

    #[test]
    fn a_slow_rise_is_no_forecast() {
        let mut t = Trend::default();
        for i in 0..=20 {
            t.note("c", &w(40.0 + i as f64 * 0.1, Some(100_000), i * 60));
        }
        assert!(t.eta_min("c", &w(42.0, Some(100_000), 1200), 1200).is_none());
    }

    #[test]
    fn claude_records() {
        let rec = json!({"at": 1000, "rate_limits": {"five_hour": {"used_percentage": 62.0, "resets_at": 9000}}});
        let ws = claude_windows(&rec);
        assert_eq!(ws, vec![Window::new("5h".into(), None, 62.0, Some(9000), 1000)]);
        assert!(claude_windows(&json!({"at": 1})).is_empty());
        // Each window was read when the relay took it, not when the record was last written.
        let rec = json!({"at": 1000, "rate_limits": {"five_hour": {"used_percentage": 62.0, "resets_at": 9000, "rapp_read_at": 700}}});
        assert_eq!(claude_windows(&rec)[0].read_at, 700);
    }

    #[test]
    fn a_claude_window_kept_past_its_reset_shows_recovered() {
        // The relay keeps a 5-hour window Claude Code stopped reporting (SF-261212-16): it is still a 5 小时 row.
        let rec = json!({"at": 2000, "rate_limits": {"five_hour": {"used_percentage": 40.0, "resets_at": 1500, "rapp_read_at": 1000},
            "seven_day": {"used_percentage": 22.0, "resets_at": 90000, "rapp_read_at": 2000}}});
        let ws = claude_windows(&rec);
        assert_eq!(ws.iter().map(|w| w.kind.as_str()).collect::<Vec<_>>(), ["5h", "week"]);
        let (v, l) = window_json("claude", &ws[0], &Trend::default(), 2000);
        assert_eq!((l, &v["kind"], &v["recovered"], &v["used_pct"]), (Level::Ok, &json!("5h"), &json!(true), &json!(0.0)));
    }

    #[test]
    fn agy_buckets_in_either_shape() {
        let list = json!({"at": 1000, "data": {"quota": {"buckets": [
            {"model": "gemini-3-pro", "remaining_fraction": 0.2, "reset_time": "2026-12-01T18:00:00Z"},
            {"model": "gemini-3-flash", "used_percent": 10.0},
        ]}}});
        let ws = agy_windows(&list);
        assert_eq!(ws.len(), 2, "{ws:?}");
        assert_eq!(ws[0].model.as_deref(), Some("gemini-3-pro"));
        assert!((ws[0].used_pct - 80.0).abs() < 1e-9);
        let map = json!({"at": 1000, "data": {"quotas": {"Gemini Pro": {"remainingPercent": 30}}}});
        let ws = agy_windows(&map);
        assert_eq!((ws[0].model.as_deref(), ws[0].used_pct), (Some("Gemini Pro"), 70.0));
    }

    #[test]
    fn agy_names_its_window_and_its_context_is_no_quota() {
        // The shape agy 1.5 hands its status bar.
        let rec = json!({"at": 1000, "data": {
            "context_window": {"used_percentage": 12.0, "remaining_percentage": 88.0},
            "quota": {
                "3p-5h": {"remaining_fraction": 1},
                "3p-weekly": {"remaining_fraction": 1},
                "gemini-5h": {"remaining_fraction": 0.99, "reset_time": "2026-12-10T09:18:27Z"},
                "gemini-weekly": {"remaining_fraction": 0.94, "reset_in_seconds": 600},
            },
        }});
        let ws = agy_windows(&rec);
        let got: Vec<_> = ws.iter().map(|w| (w.model.as_deref().unwrap_or(""), w.kind.as_str())).collect();
        assert_eq!(got, [("3p", "5h"), ("3p", "week"), ("gemini", "5h"), ("gemini", "week")], "{ws:?}");
        assert!((ws[3].used_pct - 6.0).abs() < 1e-6);

        let full = json!({"at": 2000, "data": {
            "email": "oldbruce@gmail.com",
            "plan_tier": "Google AI Ultra",
            "quota": {"gemini-5h": {"remaining_fraction": 0.7, "reset_in_seconds": 300, "rapp_read_at": 1500}},
        }});
        assert_eq!(agy_account(&full), (Some("google-ai-ultra".into()), Some("oldbruce@gmail.com".into())));
        let w = &agy_windows(&full)[0];
        assert_eq!((w.read_at, w.resets_at), (1500, Some(1800)));
    }
}
