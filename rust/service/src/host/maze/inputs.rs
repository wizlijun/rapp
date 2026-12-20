//! The numbers behind the three stay-awake checks (spec §7) and what the maze has used (plan Task 6).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::ai_usage::store::{Crew, Task};

/// A plain shell counts as busy while somebody typed into it this recently (seconds): a service left running with
/// nobody at it does not keep the Host awake.
pub const TYPED_WITHIN: u64 = 30 * 60;

/// One terminal of this device as the maze looks at it.
#[derive(Debug, Clone, PartialEq)]
pub struct TermLook {
    /// The Host's own terminal.
    pub host_agent: bool,
    /// Opened to stay (a service): never busy.
    pub keep: bool,
    /// The state it shows (`working`, `idle`, …).
    pub state: String,
    /// The program, when it says which it is (an AI tool reporting its state).
    pub app: Option<String>,
    /// When something was last typed into it.
    pub input: Option<u64>,
}

/// How many terminals are at work (spec §7.3, Host decision 2): not the Host's own, not one opened to stay; an AI
/// tool that says it is working, or a shell somebody typed into in the last 30 minutes.
pub fn busy_terms(rows: &[TermLook], now: u64) -> u32 {
    let typed = |r: &TermLook| r.input.is_some_and(|t| now.saturating_sub(t) <= TYPED_WITHIN);
    let busy = |r: &&TermLook| !r.host_agent && !r.keep && r.state == "working" && (r.app.is_some() || typed(r));
    rows.iter().filter(busy).count() as u32
}

/// What is left, in percent, of the tightest subscription window of these providers (all when `providers` is
/// empty), from the AI-usage snapshot (`subscriptions[].windows[].used_pct`); None without any window.
pub fn sub_left(snapshot: &Value, providers: &[&str]) -> Option<f64> {
    let subs = snapshot["subscriptions"].as_array()?;
    let mine = |s: &&Value| providers.is_empty() || s["provider"].as_str().is_some_and(|p| providers.contains(&p));
    let used = subs
        .iter()
        .filter(mine)
        .flat_map(|s| s["windows"].as_array().into_iter().flatten())
        .filter_map(|w| w["used_pct"].as_f64())
        .fold(None, |m: Option<f64>, u| Some(m.map_or(u, |m| m.max(u))))?;
    Some((100.0 - used).max(0.0))
}

/// The tokens (input + cache writes + output, as `rapp tokens daily` counts them) the Host's own tasks used inside
/// `spans` (unix seconds): each task's tokens by the share of its working time that falls inside them.
pub fn maze_used(tasks: &BTreeMap<String, Task>, spans: &[(u64, u64)]) -> u64 {
    let spans: Vec<(i64, i64)> = spans.iter().map(|&(a, b)| (a as i64, b as i64)).collect();
    let mut sum = 0u64;
    for t in tasks.values().filter(|t| t.crew == Some(Crew::Own)) {
        let tokens: u64 = t.days.values().flat_map(|m| m.values()).map(|u| u.tokens.input + u.tokens.cache_write + u.tokens.output).sum();
        let long: i64 = t.segs.iter().map(|&(a, b)| (b - a).max(0)).sum();
        if long == 0 {
            // Single events only: whole when one falls inside a span.
            let inside = t.segs.iter().any(|&(a, _)| spans.iter().any(|&(f, u)| f <= a && a <= u));
            sum += if inside { tokens } else { 0 };
            continue;
        }
        let over: i64 = t.segs.iter().flat_map(|&(a, b)| spans.iter().map(move |&(f, u)| (b.min(u) - a.max(f)).max(0))).sum();
        sum += (u128::from(tokens) * over as u128 / long as u128) as u64;
    }
    sum
}

/// The providers whose quota counts for the Host's program; empty (all) for one it does not know.
pub fn providers_of(program: &str) -> Vec<&'static str> {
    ["claude", "codex", "agy"].into_iter().filter(|p| program.contains(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn busy_terms_skips_keep_host_and_idle_services() {
        let t = |host, keep, state: &str, app: Option<&str>, input: Option<u64>| TermLook {
            host_agent: host,
            keep,
            state: state.into(),
            app: app.map(String::from),
            input,
        };
        let now = 100_000;
        let rows = [
            t(true, false, "working", Some("claude-code"), None),   // the Host itself: no
            t(false, true, "working", Some("claude-code"), None),   // opened to stay: no
            t(false, false, "working", None, Some(now - 3 * 3600)), // a node service nobody typed into for 3 hours: no
            t(false, false, "working", None, Some(now - 60)),       // the owner just ran cargo build in a shell: yes
            t(false, false, "working", Some("codex"), None),        // an AI at work (the owner's or a 小弟): yes
            t(false, false, "idle", Some("claude-code"), None),     // idle: no
        ];
        assert_eq!(busy_terms(&rows, now), 2);
        assert_eq!(busy_terms(&[t(false, false, "working", None, None)], now), 0, "never typed into");
        assert_eq!(busy_terms(&[], now), 0);
    }

    #[test]
    fn sub_left_takes_the_tightest_window() {
        let snap = json!({"subscriptions": [
            {"provider": "claude", "windows": [{"kind": "5h", "used_pct": 60.0}, {"kind": "7d", "used_pct": 85.0}]},
            {"provider": "codex", "windows": [{"kind": "5h", "used_pct": 95.0}]},
            {"provider": "agy", "windows": []},
        ]});
        assert_eq!(sub_left(&snap, &["claude"]), Some(15.0));
        assert_eq!(sub_left(&snap, &[]), Some(5.0));
        assert_eq!(sub_left(&snap, &["agy"]), None);
        assert_eq!(sub_left(&json!({"subscriptions": []}), &[]), None);
        assert_eq!(sub_left(&Value::Null, &["claude"]), None);
    }

    #[test]
    fn providers_follow_the_program() {
        assert_eq!(providers_of("claude"), vec!["claude"]);
        assert_eq!(providers_of("codex"), vec!["codex"]);
        assert_eq!(providers_of("agy"), vec!["agy"]);
        assert!(providers_of("opencode").is_empty());
    }

    fn task(crew: Option<Crew>, segs: Vec<(i64, i64)>, input: u64) -> Task {
        let mut t: Task = serde_json::from_value(json!({"provider": "claude", "session": "s", "start": 0, "last": 0})).unwrap();
        t.crew = crew;
        t.segs = segs;
        let mut u = crate::ai_usage::store::Use::default();
        u.tokens.input = input;
        u.tokens.cache_write = input / 10;
        u.tokens.output = input / 10;
        u.tokens.cache_read = 1_000_000; // not counted
        t.days.insert("2026-12-21".into(), [("opus".to_string(), u)].into());
        t
    }

    #[test]
    fn maze_used_counts_only_host_own_inside_spans() {
        let tasks: BTreeMap<String, Task> = [
            ("own".to_string(), task(Some(Crew::Own), vec![(1000, 2000)], 1_000_000)),     // half inside
            ("child".to_string(), task(Some(Crew::Child), vec![(1000, 2000)], 5_000_000)), // a 小弟's: no
            ("owner".to_string(), task(None, vec![(1000, 2000)], 5_000_000)),              // the owner's: no
            ("before".to_string(), task(Some(Crew::Own), vec![(0, 900)], 7_000_000)),     // outside the spans: no
        ]
        .into();
        assert_eq!(maze_used(&tasks, &[(1500, 2500)]), 600_000, "(1M + 0.1M + 0.1M) × 1/2");
        assert_eq!(maze_used(&tasks, &[]), 0);
        // Two spans over the same task add up; a single event inside a span counts whole.
        let point: BTreeMap<String, Task> = [("p".to_string(), task(Some(Crew::Own), vec![(1200, 1200)], 100))].into();
        assert_eq!(maze_used(&point, &[(1000, 1300)]), 120);
        assert_eq!(maze_used(&tasks, &[(1000, 1250), (1750, 2000)]), 600_000);
    }
}
