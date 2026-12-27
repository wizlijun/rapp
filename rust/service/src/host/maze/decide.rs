//! The maze state machine (plan Task 5): no IO; the time comes in as a unix second and the local time beside it.

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::components::Why;
pub use crate::host::maze::MazeRules;
use crate::host::maze::{ASLEEP_AFTER, HEADROOM_MIN, SUB_LEFT_MIN, WAKE_BEFORE_END_HOURS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Nap,
    Dream,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum Phase {
    #[default]
    Standby,
    In { kind: Kind, since: u64 },
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MazeState {
    pub phase: Phase,
    #[serde(default, with = "ymd")]
    pub woke_on: Option<NaiveDate>,
    #[serde(default)]
    pub idle_since: Option<u64>,
    /// The maze was entered since the last maze notes: the next getting up sends notes (review 2).
    #[serde(default)]
    pub had_maze: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Roles {
    pub pm: Vec<String>,
    pub gardener: bool,
}

pub struct Awake {
    pub headroom: Option<u8>,
    pub sub_left: Option<f64>,
    pub quota_left: bool,
    pub busy_terms: u32,
    /// No AI usage to make a budget of yet (no data, or the AI-usage component off): the maze does not begin.
    pub no_budget: bool,
}

pub struct Inputs<'a> {
    pub now: u64,
    pub local: NaiveDateTime,
    pub roles: Option<&'a Roles>,
    pub rules: &'a MazeRules,
    pub host_busy: bool,
    pub awake: &'a Awake,
    pub owner_last: Option<u64>,
    /// Whether `owner-seen` could be read: when not, `owner_last` says nothing and nothing goes by it (review 1).
    pub owner_read: bool,
    pub quota: u64,
    pub used: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    NewWork,
    OwnerUp,
    OwnerGlance,
    Busy(Why),
    QuotaSpent,
    /// The quota was set to off (share 0).
    QuotaOff,
    NoCenter,
    NapOver,
    NoRole,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Stay,
    Start { kind: Kind, minutes: u32, tokens: u64 },
    Up { reason: Reason, notes: bool },
}

/// The first of the three stay-awake checks (spec §7) that fails, coded for the app; None when all three hold.
/// No load reading (`headroom` None) is no headroom (Host 12-20: when in doubt, stay awake); no subscription reading
/// leaves today's quota to say (§7.2).
pub fn awake_why(a: &Awake) -> Option<Why> {
    match a.headroom {
        None => return Some(Why::coded("maze_awake_load_unknown", json!({}), "读不到电脑负载")),
        Some(n) if n < HEADROOM_MIN => {
            return Some(Why::coded("maze_awake_load", json!({"n": n}), format!("电脑余力 {n}，不到 {HEADROOM_MIN}")));
        }
        Some(_) => {}
    }
    if let Some(left) = a.sub_left.filter(|&l| l < SUB_LEFT_MIN) {
        let pct = left.round() as i64;
        return Some(Why::coded("maze_awake_sub", json!({"pct": pct}), format!("AI 订阅只剩 {pct}%")));
    }
    if a.no_budget {
        return Some(Why::coded("maze_awake_no_budget", json!({}), "还没有 AI 用量数据，迷宫不开始"));
    }
    if !a.quota_left {
        return Some(Why::coded("maze_awake_quota", json!({}), "今天的迷宫额度用完了"));
    }
    if a.busy_terms > 0 {
        let n = a.busy_terms;
        return Some(Why::coded("maze_awake_terms", json!({"n": n}), format!("{n} 个终端在干活")));
    }
    None
}

/// Whether `local` is inside the window `start`..`end` (end not included); a window may run past midnight.
pub fn in_window(local: NaiveTime, start: NaiveTime, end: NaiveTime) -> bool {
    match start < end {
        true => start <= local && local < end,
        false => local >= start || local < end,
    }
}

/// The end of the night `local` belongs to: inside the window the end coming up, outside it the last one. Its date is
/// the day the owner gets up (`woke_on`).
pub(crate) fn night_end(local: NaiveDateTime, r: &MazeRules) -> NaiveDateTime {
    let (t, d, end) = (local.time(), local.date(), r.dream.end);
    let day = match (in_window(t, r.dream.start, end), t < end) {
        (true, true) | (false, false) => d,
        (true, false) => d.succ_opt().unwrap_or(d),
        (false, true) => d.pred_opt().unwrap_or(d),
    };
    day.and_time(end)
}

/// The unix second of a local time near `i.local`.
fn unix_of(i: &Inputs, t: NaiveDateTime) -> i64 {
    i.now as i64 + (t - i.local).num_seconds()
}

/// What to do this minute (plan Task 5): the first rule that holds wins.
pub fn decide(s: &MazeState, i: &Inputs) -> (MazeState, Step) {
    let mut n = s.clone();
    match i.host_busy {
        true => n.idle_since = None,
        false => n.idle_since = n.idle_since.or(Some(i.now)),
    }
    let inside = matches!(s.phase, Phase::In { .. });
    let end = night_end(i.local, i.rules);
    let wake_day = end.date();
    let cut = end - Duration::hours(WAKE_BEFORE_END_HOURS);
    let up = |mut n: MazeState, reason: Reason, notes: bool| {
        n.phase = Phase::Standby;
        n.idle_since = (!i.host_busy).then_some(i.now);
        if reason == Reason::OwnerUp {
            n.woke_on = Some(wake_day);
        }
        if notes {
            n.had_maze = false;
        }
        (n, Step::Up { reason, notes })
    };
    let stop = |n: MazeState, reason: Reason| match inside {
        true => up(n, reason, false),
        false => (n, Step::Stay),
    };

    match i.roles {
        _ if i.rules.share == 0 => return stop(n, Reason::QuotaOff),
        None => return stop(n, Reason::NoCenter),
        Some(r) if r.pm.is_empty() && !r.gardener => return stop(n, Reason::NoRole),
        Some(_) => {}
    }
    if i.host_busy {
        return stop(n, Reason::NewWork);
    }
    // The owner is up and this day is not marked yet (standing by: the dream had ended already, by the quota or a
    // stay-awake check, or there was none). Notes only when there was some maze since the last ones.
    let notes_due = n.woke_on != Some(wake_day);
    let owner = i.owner_last.filter(|_| i.owner_read);
    if !inside && notes_due && i.local >= cut && owner.is_some_and(|o| o as i64 >= unix_of(i, cut)) {
        if n.had_maze {
            return up(n, Reason::OwnerUp, true);
        }
        n.woke_on = Some(wake_day);
    }
    let notes_due = n.woke_on != Some(wake_day);
    if i.awake.no_budget || !i.awake.quota_left || i.used >= i.quota {
        return stop(n, Reason::QuotaSpent);
    }
    if let Some(why) = awake_why(i.awake) {
        return stop(n, Reason::Busy(why));
    }
    let window = in_window(i.local.time(), i.rules.dream.start, i.rules.dream.end);
    match s.phase {
        Phase::In { kind: Kind::Dream, since } => {
            if owner.is_some_and(|o| o > since) {
                return match i.local < cut {
                    true => up(n, Reason::OwnerGlance, false),
                    false => up(n, Reason::OwnerUp, notes_due),
                };
            }
            match window {
                false => up(n, Reason::OwnerUp, notes_due),
                true => (n, Step::Stay),
            }
        }
        Phase::In { kind: Kind::Nap, since } => match i.now.saturating_sub(since) >= u64::from(i.rules.nap.max_minutes) * 60 {
            true => up(n, Reason::NapOver, false),
            false => (n, Step::Stay),
        },
        Phase::Standby => {
            let tokens = i.quota - i.used;
            let asleep = i.owner_read && i.owner_last.is_none_or(|o| i.now.saturating_sub(o) >= ASLEEP_AFTER);
            if window && notes_due && asleep {
                let minutes = (end - i.local).num_minutes().max(1) as u32;
                n.phase = Phase::In { kind: Kind::Dream, since: i.now };
                n.had_maze = true;
                return (n, Step::Start { kind: Kind::Dream, minutes, tokens });
            }
            let idle = u64::from(i.rules.nap.idle_minutes) * 60;
            if i.rules.nap.on && n.idle_since.is_some_and(|t| i.now.saturating_sub(t) >= idle) {
                n.phase = Phase::In { kind: Kind::Nap, since: i.now };
                n.had_maze = true;
                return (n, Step::Start { kind: Kind::Nap, minutes: i.rules.nap.max_minutes, tokens });
            }
            (n, Step::Stay)
        }
    }
}

/// "7.4M", "600K", "900": token counts as the line to the Host says them.
fn token_words(n: u64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1e6),
        1_000.. => format!("{:.0}K", n as f64 / 1e3),
        _ => n.to_string(),
    }
}

/// The line that sends the Host into the maze (spec §10); the skill `rapp-host-maze` reads it.
pub fn start_line(kind: Kind, minutes: u32, tokens: u64, roles: &Roles) -> String {
    let kind = match kind {
        Kind::Nap => "小睡",
        Kind::Dream => "梦境",
    };
    let mut parts = vec![];
    if !roles.pm.is_empty() {
        parts.push(format!("项目经理（{}）", roles.pm.join("、")));
    }
    if roles.gardener {
        parts.push("畅想家".to_string());
    }
    format!("迷宫：{kind}，最多 {minutes} 分钟，最多 {} token；角色：{}", token_words(tokens), parts.join("、"))
}

/// The line that sends the Host to look at its clothes, after the dream's (self-appearance spec §10.3); the skill
/// `rapp-host-look` reads it.
pub fn look_line() -> String {
    "换装：今晚回顾一次（照技能 rapp-host-look），换了、没换都在 lab/look.md 记一句".to_string()
}

/// The line that brings the Host back online (spec §6).
pub fn up_line(reason: &Reason, notes: bool) -> String {
    let why = match reason {
        Reason::NewWork => "有新活",
        Reason::OwnerUp => "东家起床了",
        Reason::OwnerGlance => "东家醒了一下",
        Reason::Busy(w) => w.say.as_str(),
        Reason::QuotaSpent => "今天的额度用完了",
        Reason::QuotaOff => "额度关了",
        Reason::NoCenter => "读不到中心服务",
        Reason::NapOver => "小睡到点了",
        Reason::NoRole => "不再担任角色",
    };
    let then = if notes { "，然后发迷宫笔记" } else { "" };
    format!("上线：{why}，2 分钟内收尾{then}")
}

/// `Option<NaiveDate>` as "YYYY-MM-DD" (chrono's serde feature is off in this workspace).
mod ymd {
    use chrono::NaiveDate;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(d: &Option<NaiveDate>, s: S) -> Result<S::Ok, S::Error> {
        match d {
            Some(d) => s.serialize_str(&d.format("%Y-%m-%d").to_string()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<NaiveDate>, D::Error> {
        let s: Option<String> = Option::deserialize(d)?;
        Ok(s.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_patrol::config::{DreamRules, NapRules};

    const NOW0: u64 = 1_766_000_000; // a fixed unix second; local times are laid out around it

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    /// The unix second of a local time, with "2026-12-20 00:00" at NOW0.
    fn ts(s: &str) -> u64 {
        (NOW0 as i64 + (dt(s) - dt("2026-12-20 00:00")).num_seconds()) as u64
    }

    fn both() -> Roles {
        Roles { pm: vec!["rapp".into(), "hemory".into()], gardener: true }
    }

    fn ok_awake() -> Awake {
        Awake { headroom: Some(80), sub_left: Some(60.0), quota_left: true, busy_terms: 0, no_budget: false }
    }

    struct At {
        local: String,
        owner: Option<u64>,
        roles: Option<Roles>,
        rules: MazeRules,
        busy: bool,
        awake: Awake,
        quota: u64,
        used: u64,
        owner_read: bool,
    }

    fn at(local: &str, owner: Option<u64>) -> At {
        At {
            local: local.into(),
            owner,
            roles: Some(both()),
            rules: MazeRules::default(),
            busy: false,
            awake: ok_awake(),
            quota: 7_440_000,
            used: 0,
            owner_read: true,
        }
    }

    fn run(s: &MazeState, a: &At) -> (MazeState, Step) {
        let i = Inputs {
            now: ts(&a.local),
            local: dt(&a.local),
            roles: a.roles.as_ref(),
            rules: &a.rules,
            host_busy: a.busy,
            awake: &a.awake,
            owner_last: a.owner,
            owner_read: a.owner_read,
            quota: a.quota,
            used: a.used,
        };
        decide(s, &i)
    }

    fn dreaming(since: &str) -> MazeState {
        MazeState { phase: Phase::In { kind: Kind::Dream, since: ts(since) }, ..MazeState::default() }
    }

    fn napping(since: &str) -> MazeState {
        MazeState { phase: Phase::In { kind: Kind::Nap, since: ts(since) }, ..MazeState::default() }
    }

    /// Standing by, idle since `s`, the notes of that day already out.
    fn idle_since(s: &str) -> MazeState {
        MazeState { idle_since: Some(ts(s)), woke_on: Some(dt(s).date()), ..MazeState::default() }
    }

    fn up(reason: Reason, notes: bool) -> Step {
        Step::Up { reason, notes }
    }

    #[test]
    fn plain_host_never_enters() {
        let mut a = at("2026-12-21 00:10", Some(ts("2026-12-20 20:00")));
        a.roles = Some(Roles { pm: vec![], gardener: false });
        let (s, step) = run(&idle_since("2026-12-20 23:00"), &a);
        assert_eq!((s.phase, step), (Phase::Standby, Step::Stay));
        let (s, step) = run(&dreaming("2026-12-21 00:00"), &a);
        assert_eq!((s.phase, step), (Phase::Standby, up(Reason::NoRole, false)));
    }

    #[test]
    fn share_zero_never_enters() {
        let mut a = at("2026-12-21 00:10", Some(ts("2026-12-20 20:00")));
        a.rules.share = 0;
        assert_eq!(run(&idle_since("2026-12-20 23:00"), &a).1, Step::Stay);
        // Host 12-20: its own words, not 不再担任角色.
        assert_eq!(run(&napping("2026-12-21 00:05"), &a).1, up(Reason::QuotaOff, false));
        assert_eq!(up_line(&Reason::QuotaOff, false), "上线：额度关了，2 分钟内收尾");
    }

    #[test]
    fn center_unreadable_never_starts_and_wakes() {
        let mut a = at("2026-12-21 00:10", Some(ts("2026-12-20 20:00")));
        a.roles = None;
        let (s, step) = run(&idle_since("2026-12-20 23:00"), &a);
        assert_eq!((s.phase, step), (Phase::Standby, Step::Stay));
        let (s, step) = run(&dreaming("2026-12-21 00:00"), &a);
        assert_eq!((s.phase, step), (Phase::Standby, up(Reason::NoCenter, false)));
    }

    #[test]
    fn each_awake_check_blocks_and_wakes() {
        let cases: [(Awake, &str); 6] = [
            (Awake { headroom: Some(39), ..ok_awake() }, "maze_awake_load"),
            // Host 12-20: no load reading is no headroom.
            (Awake { headroom: None, ..ok_awake() }, "maze_awake_load_unknown"),
            // Host 12-20: no AI usage yet says so, not 额度用完了.
            (Awake { no_budget: true, quota_left: false, ..ok_awake() }, "maze_awake_no_budget"),
            (Awake { sub_left: Some(19.0), ..ok_awake() }, "maze_awake_sub"),
            (Awake { quota_left: false, ..ok_awake() }, "maze_awake_quota"),
            (Awake { busy_terms: 1, ..ok_awake() }, "maze_awake_terms"),
        ];
        for (awake, code) in cases {
            assert_eq!(awake_why(&awake).map(|w| w.say_codes[0].code.clone()).as_deref(), Some(code));
            let mut a = at("2026-12-21 00:10", Some(ts("2026-12-20 20:00")));
            a.awake = awake;
            assert_eq!(run(&idle_since("2026-12-20 23:00"), &a).1, Step::Stay, "{code}");
            let (s, step) = run(&dreaming("2026-12-21 00:00"), &a);
            assert_eq!(s.phase, Phase::Standby, "{code}");
            match (code, step) {
                ("maze_awake_quota" | "maze_awake_no_budget", Step::Up { reason: Reason::QuotaSpent, notes: false }) => {}
                (_, Step::Up { reason: Reason::Busy(w), notes: false }) if code != "maze_awake_quota" && code != "maze_awake_no_budget" => {
                    assert_eq!(w.say_codes[0].code, code)
                }
                (_, other) => panic!("{code}: {other:?}"),
            }
        }
        assert_eq!(awake_why(&ok_awake()), None);
        assert_eq!(awake_why(&Awake { headroom: None, ..ok_awake() }).unwrap().say, "读不到电脑负载");
        let none = Awake { no_budget: true, quota_left: false, ..ok_awake() };
        assert_eq!(awake_why(&none).unwrap().say, "还没有 AI 用量数据，迷宫不开始");
        // No subscription to read: only today's quota counts.
        assert_eq!(awake_why(&Awake { sub_left: None, ..ok_awake() }), None);
        let w = awake_why(&Awake { busy_terms: 3, ..ok_awake() }).unwrap();
        assert_eq!((w.say.as_str(), w.say_codes[0].args.clone()), ("3 个终端在干活", serde_json::json!({"n": 3})));
    }

    #[test]
    fn nap_after_20_idle_minutes_for_15() {
        let a = at("2026-12-20 14:00", Some(ts("2026-12-20 13:30")));
        assert_eq!(run(&idle_since("2026-12-20 13:41"), &a).1, Step::Stay, "19 minutes is not yet");
        let mut a2 = at("2026-12-20 14:00", Some(ts("2026-12-20 13:30")));
        a2.used = 440_000;
        let (s, step) = run(&idle_since("2026-12-20 13:40"), &a2);
        assert_eq!(step, Step::Start { kind: Kind::Nap, minutes: 15, tokens: 7_000_000 });
        assert_eq!(s.phase, Phase::In { kind: Kind::Nap, since: ts("2026-12-20 14:00") });
        assert_eq!(run(&s, &at("2026-12-20 14:14", None)).1, Step::Stay);
        let (s, step) = run(&s, &at("2026-12-20 14:15", None));
        assert_eq!((s.phase.clone(), step), (Phase::Standby, up(Reason::NapOver, false)));
        // Waking starts the idle clock again: no second nap straight away.
        assert_eq!(run(&s, &at("2026-12-20 14:16", None)).1, Step::Stay);
    }

    #[test]
    fn nap_off_means_no_nap() {
        let mut a = at("2026-12-20 14:00", None);
        a.rules.nap.on = false;
        assert_eq!(run(&idle_since("2026-12-20 12:00"), &a).1, Step::Stay);
    }

    #[test]
    fn owner_seen_inside_30_minutes_blocks_dream() {
        let mut a = at("2026-12-21 00:10", Some(ts("2026-12-20 23:41")));
        a.rules.nap.on = false;
        assert_eq!(run(&MazeState::default(), &a).1, Step::Stay);
        // Already dreaming and the owner moves: up at the next minute.
        let a = at("2026-12-21 01:00", Some(ts("2026-12-21 00:59")));
        assert_eq!(run(&dreaming("2026-12-21 00:10"), &a).1, up(Reason::OwnerGlance, false));
    }

    #[test]
    fn dream_starts_30_minutes_after_owner_left() {
        let (s, step) = run(&MazeState::default(), &at("2026-12-21 00:10", Some(ts("2026-12-20 23:40"))));
        assert_eq!(step, Step::Start { kind: Kind::Dream, minutes: 590, tokens: 7_440_000 });
        assert_eq!(s.phase, Phase::In { kind: Kind::Dream, since: ts("2026-12-21 00:10") });
        assert_eq!(
            start_line(Kind::Dream, 590, 7_440_000, &both()),
            "迷宫：梦境，最多 590 分钟，最多 7.4M token；角色：项目经理（rapp、hemory）、畅想家"
        );
        assert_eq!(
            start_line(Kind::Nap, 15, 600_000, &Roles { pm: vec![], gardener: true }),
            "迷宫：小睡，最多 15 分钟，最多 600K token；角色：畅想家"
        );
        assert_eq!(up_line(&Reason::OwnerUp, true), "上线：东家起床了，2 分钟内收尾，然后发迷宫笔记");
        assert_eq!(up_line(&Reason::NapOver, false), "上线：小睡到点了，2 分钟内收尾");
        // Outside the window there is no dream.
        let mut a = at("2026-12-20 20:00", None);
        a.rules.nap.on = false;
        assert_eq!(run(&MazeState::default(), &a).1, Step::Stay);
    }

    #[test]
    fn night_glance_before_five_no_notes() {
        let (s, step) = run(&dreaming("2026-12-21 00:10"), &at("2026-12-21 03:30", Some(ts("2026-12-21 03:30"))));
        assert_eq!((s.phase.clone(), step), (Phase::Standby, up(Reason::OwnerGlance, false)));
        assert_eq!(s.woke_on, None);
        let (_, step) = run(&s, &at("2026-12-21 03:59", Some(ts("2026-12-21 03:30"))));
        assert!(!matches!(step, Step::Start { kind: Kind::Dream, .. }), "{step:?}");
        let (s, step) = run(&s, &at("2026-12-21 04:00", Some(ts("2026-12-21 03:30"))));
        assert_eq!(step, Step::Start { kind: Kind::Dream, minutes: 360, tokens: 7_440_000 });
        assert!(matches!(s.phase, Phase::In { kind: Kind::Dream, .. }));
    }

    #[test]
    fn owner_moves_after_five_wakes_with_notes() {
        let (s, step) = run(&dreaming("2026-12-21 00:10"), &at("2026-12-21 08:40", Some(ts("2026-12-21 08:40"))));
        assert_eq!((s.phase.clone(), step), (Phase::Standby, up(Reason::OwnerUp, true)));
        assert_eq!(s.woke_on, NaiveDate::from_ymd_opt(2026, 12, 21));
        // No more dreams that day, though the window runs till 10:00 and the owner goes quiet.
        let mut a = at("2026-12-21 09:30", Some(ts("2026-12-21 08:40")));
        a.rules.nap.on = false;
        assert_eq!(run(&s, &a).1, Step::Stay);
        // That night is another day.
        let (_, step) = run(&s, &at("2026-12-21 23:30", Some(ts("2026-12-21 22:50"))));
        assert!(matches!(step, Step::Start { kind: Kind::Dream, .. }), "{step:?}");
    }

    #[test]
    fn the_wake_line_follows_the_window_end() {
        // 22:00–10:00: 04:59 is a glance, 05:00 is up.
        let s = dreaming("2026-12-21 00:10");
        assert_eq!(run(&s, &at("2026-12-21 04:59", Some(ts("2026-12-21 04:59")))).1, up(Reason::OwnerGlance, false));
        assert_eq!(run(&s, &at("2026-12-21 05:00", Some(ts("2026-12-21 05:00")))).1, up(Reason::OwnerUp, true));
        // 06:00–14:00: the line is 09:00.
        let late = |local: &str| {
            let mut a = at(local, Some(ts(local)));
            a.rules.dream.start = NaiveTime::from_hms_opt(6, 0, 0).unwrap();
            a.rules.dream.end = NaiveTime::from_hms_opt(14, 0, 0).unwrap();
            a
        };
        let s = dreaming("2026-12-21 06:40");
        assert_eq!(run(&s, &late("2026-12-21 08:59")).1, up(Reason::OwnerGlance, false));
        assert_eq!(run(&s, &late("2026-12-21 09:00")).1, up(Reason::OwnerUp, true));
    }

    #[test]
    fn window_end_counts_as_up() {
        let (s, step) = run(&dreaming("2026-12-21 00:10"), &at("2026-12-21 10:00", Some(ts("2026-12-20 23:40"))));
        assert_eq!((s.phase.clone(), step), (Phase::Standby, up(Reason::OwnerUp, true)));
        assert_eq!(s.woke_on, NaiveDate::from_ymd_opt(2026, 12, 21));
    }

    #[test]
    fn notes_once_a_day() {
        let woke = MazeState {
            phase: Phase::In { kind: Kind::Dream, since: ts("2026-12-21 07:00") },
            woke_on: NaiveDate::from_ymd_opt(2026, 12, 21),
            idle_since: None,
            had_maze: true,
        };
        assert_eq!(run(&woke, &at("2026-12-21 10:00", None)).1, up(Reason::OwnerUp, false));
        // Standing by, the owner up again later that day: no second notes.
        let standby = MazeState { woke_on: NaiveDate::from_ymd_opt(2026, 12, 21), ..MazeState::default() };
        let mut a = at("2026-12-21 15:00", Some(ts("2026-12-21 15:00")));
        a.rules.nap.on = false;
        assert_eq!(run(&standby, &a).1, Step::Stay);
    }

    #[test]
    fn quota_spent_stops_and_stays_stopped_until_noon() {
        let mut a = at("2026-12-21 02:50", Some(ts("2026-12-20 23:40")));
        a.used = 7_440_000;
        a.awake.quota_left = false;
        let (s, step) = run(&dreaming("2026-12-21 00:10"), &a);
        assert_eq!((s.phase.clone(), step), (Phase::Standby, up(Reason::QuotaSpent, false)));
        // Used up even when the usage records lag behind quota_left.
        let mut lag = at("2026-12-21 02:50", Some(ts("2026-12-20 23:40")));
        lag.used = 7_500_000;
        assert_eq!(run(&dreaming("2026-12-21 00:10"), &lag).1, up(Reason::QuotaSpent, false));
        let mut later = at("2026-12-21 11:30", Some(ts("2026-12-21 08:00")));
        later.used = 7_440_000;
        later.awake.quota_left = false;
        assert_eq!(run(&idle_since("2026-12-21 09:00"), &later).1, Step::Stay);
        // A new share after noon: a nap again.
        let (_, step) = run(&idle_since("2026-12-21 09:00"), &at("2026-12-21 12:01", Some(ts("2026-12-21 08:00"))));
        assert!(matches!(step, Step::Start { kind: Kind::Nap, .. }), "{step:?}");
    }

    #[test]
    fn new_work_wakes_at_once() {
        let mut a = at("2026-12-21 01:00", Some(ts("2026-12-20 23:40")));
        a.busy = true;
        let (s, step) = run(&dreaming("2026-12-21 00:10"), &a);
        assert_eq!((s.phase, step), (Phase::Standby, up(Reason::NewWork, false)));
        let (s, step) = run(&idle_since("2026-12-21 00:00"), &a);
        assert_eq!((s.idle_since, step), (None, Step::Stay));
    }

    #[test]
    fn a_day_as_the_spec_tells_it() {
        let owner = ts("2026-12-20 23:40");
        let mut s = MazeState::default();
        let mut go = |a: At| {
            let (n, step) = run(&s, &a);
            s = n;
            step
        };
        // 23:40 the phone goes down.
        assert_eq!(go(at("2026-12-20 23:40", Some(owner))), Step::Stay);
        // 00:10 thirty minutes of quiet: a dream.
        assert!(matches!(go(at("2026-12-21 00:10", Some(owner))), Step::Start { kind: Kind::Dream, minutes: 590, .. }));
        assert_eq!(go(at("2026-12-21 01:00", Some(owner))), Step::Stay);
        // 02:50 the quota is spent.
        let mut spent = at("2026-12-21 02:50", Some(owner));
        spent.used = 7_440_000;
        spent.awake.quota_left = false;
        assert_eq!(go(spent), up(Reason::QuotaSpent, false));
        // 03:30 a glance: no notes.
        let mut glance = at("2026-12-21 03:30", Some(ts("2026-12-21 03:30")));
        glance.used = 7_440_000;
        glance.awake.quota_left = false;
        assert_eq!(go(glance), Step::Stay);
        // 04:10 quiet again, but nothing left to dream with.
        let mut quiet = at("2026-12-21 04:10", Some(ts("2026-12-21 03:30")));
        quiet.used = 7_440_000;
        quiet.awake.quota_left = false;
        assert_eq!(go(quiet), Step::Stay);
        // 08:40 rApp opens on the Mac: up, with the maze notes.
        let mut morning = at("2026-12-21 08:40", Some(ts("2026-12-21 08:40")));
        morning.used = 7_440_000;
        morning.awake.quota_left = false;
        assert_eq!(go(morning), up(Reason::OwnerUp, true));
        // 13:40 work, 13:41 idle; 14:01 twenty idle minutes: a nap.
        let mut work = at("2026-12-21 13:40", Some(ts("2026-12-21 13:30")));
        work.busy = true;
        assert_eq!(go(work), Step::Stay);
        assert_eq!(go(at("2026-12-21 13:41", Some(ts("2026-12-21 13:30")))), Step::Stay);
        assert!(matches!(go(at("2026-12-21 14:01", Some(ts("2026-12-21 13:30")))), Step::Start { kind: Kind::Nap, minutes: 15, .. }));
        // 14:05 the owner opens a terminal and writes code: awake.
        let mut code = at("2026-12-21 14:05", Some(ts("2026-12-21 14:05")));
        code.awake.busy_terms = 1;
        assert!(matches!(go(code), Step::Up { reason: Reason::Busy(_), notes: false }));
    }

    /// Review 1: `owner-seen` not read is no sign of the owner either way.
    #[test]
    fn owner_unreadable_neither_starts_nor_wakes() {
        let mut a = at("2026-12-21 00:10", None);
        a.owner_read = false;
        a.rules.nap.on = false;
        assert_eq!(run(&MazeState::default(), &a).1, Step::Stay, "no dream on a guess");
        for local in ["2026-12-21 03:30", "2026-12-21 08:40"] {
            let mut a = at(local, None);
            a.owner_read = false;
            let (s, step) = run(&dreaming("2026-12-21 00:10"), &a);
            assert_eq!(step, Step::Stay, "{local}: no glance, no getting up");
            assert_eq!(s.woke_on, None);
        }
        let mut a = at("2026-12-21 08:40", Some(ts("2026-12-21 08:40")));
        a.owner_read = false;
        let standby = MazeState { had_maze: true, ..MazeState::default() };
        assert_eq!(run(&standby, &a).1, Step::Stay, "no notes on a guess");
    }

    /// Review 2: a night without any maze sends no notes, but the owner up still ends that night's dreams.
    #[test]
    fn no_maze_no_morning_notes() {
        let mut a = at("2026-12-21 08:40", Some(ts("2026-12-21 08:40")));
        a.rules.nap.on = false;
        let (s, step) = run(&MazeState::default(), &a);
        assert_eq!(step, Step::Stay);
        assert_eq!(s.woke_on, NaiveDate::from_ymd_opt(2026, 12, 21));
        let mut later = at("2026-12-21 09:30", Some(ts("2026-12-21 08:40")));
        later.rules.nap.on = false;
        assert_eq!(run(&s, &later).1, Step::Stay, "no dream after the owner got up");
        // A nap the day before counts: its notes go out.
        let napped = MazeState { had_maze: true, ..MazeState::default() };
        let (s, step) = run(&napped, &a);
        assert_eq!(step, up(Reason::OwnerUp, true));
        assert!(!s.had_maze, "sent");
    }

    #[test]
    fn windows_cross_midnight_or_not() {
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert!(in_window(t(23, 0), t(22, 0), t(10, 0)));
        assert!(in_window(t(9, 59), t(22, 0), t(10, 0)));
        assert!(!in_window(t(10, 0), t(22, 0), t(10, 0)));
        assert!(!in_window(t(21, 59), t(22, 0), t(10, 0)));
        assert!(in_window(t(6, 0), t(6, 0), t(14, 0)));
        assert!(!in_window(t(14, 0), t(6, 0), t(14, 0)));
        assert!(!in_window(t(5, 0), t(6, 0), t(14, 0)));
    }

    #[test]
    fn state_reads_back_from_json() {
        let s = MazeState {
            phase: Phase::In { kind: Kind::Dream, since: 5 },
            woke_on: NaiveDate::from_ymd_opt(2026, 12, 21),
            idle_since: Some(3),
            had_maze: true,
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["woke_on"], "2026-12-21");
        assert_eq!(serde_json::from_value::<MazeState>(v).unwrap(), s);
        let _ = (NapRules { on: true, idle_minutes: 1, max_minutes: 1 }, DreamRules { start: NaiveTime::MIN, end: NaiveTime::MIN, adapt: false });
    }
}
