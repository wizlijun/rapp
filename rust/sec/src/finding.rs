//! Findings (spec §6.1): one per event, with a fixed id, and how they read in a terminal.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;

pub const HIGH: &str = "高";
pub const MEDIUM: &str = "中";
pub const LOW: &str = "低";
/// A part of a day starts more than this long after the last time it was seen (spec §4.4).
pub const SEG_GAP: u64 = 2 * 3600;

/// 3 for 高, 2 for 中, 1 for 低.
pub fn rank(level: &str) -> u8 {
    match level {
        HIGH => 3,
        MEDIUM => 2,
        LOW => 1,
        _ => 0,
    }
}

/// Who a finding is about. `fp` is whole, for the local terminal's revoke line; `fp8` is what other places show.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Subject {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub fp8: Option<String>,
    #[serde(default)]
    pub fp: Option<String>,
    pub mine: bool,
}

impl Subject {
    /// The device's name, else its ID, else its fingerprint's start.
    pub fn who(&self) -> String {
        match (&self.name, &self.id, &self.fp8) {
            (Some(n), _, _) => n.clone(),
            (None, Some(id), _) => format!("编号 {id}"),
            (None, None, Some(f)) => format!("设备 {f}"),
            _ => "一台设备".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct From {
    pub ip: String,
    pub ip2: String,
}

/// What it caused: the locks (spec §4.7) and this tenant's devices locked out with it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Effect {
    /// `ip`: the public address's key (every device behind it), `fp`: the device's own.
    pub key: String,
    pub waves: u32,
    pub max_secs: u64,
    pub total_secs: u64,
    #[serde(default)]
    pub hit: Vec<Subject>,
    /// The cause is not one of this tenant's devices.
    #[serde(default)]
    pub other_cause: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub source: String,
    pub date: String,
    pub n: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub id: String,
    pub rule: Vec<String>,
    pub level: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    pub subject: Subject,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<From>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub count: u64,
    pub first: String,
    pub last: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
    pub evidence: Vec<Evidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    pub actions: Vec<String>,
    /// `新`, `已看`, `正常`, `已处理`.
    pub state: String,
    /// What the 「正常」 list knows it by besides the rule and the device: an IP range, a tier's name, a port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// The owner's note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The parts of one day it was seen in (spec §4.4: a part starts more than 2 hours after the last one).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub segs: u32,
    /// 「30 天别报」 until then (RFC 3339): still kept, not reminded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_until: Option<String>,
    /// Each rule's scope (`scope` is the lead rule's): what 「正常」 writes for that rule.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scopes: BTreeMap<String, String>,
    /// `count` by hour (the hour's start, RFC 3339 UTC): what the book merges hour by hour, so windows that overlap
    /// neither count an hour twice nor lose one.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_hour: BTreeMap<String, u64>,
}

impl Finding {
    /// What the 「正常」 list knows `rule` of this finding by: its own scope; without one (a finding from before
    /// `scopes`), of a finding of one rule its `scope`, of L8 and L6 the range it came from, of A2 a tier's name and of
    /// A4 a port in `scope`.
    pub fn scope_of(&self, rule: &str) -> Option<String> {
        if let Some(s) = self.scopes.get(rule) {
            return Some(s.clone());
        }
        if self.rule.len() == 1 {
            return self.scope.clone();
        }
        let scope = self.scope.as_deref().unwrap_or_default();
        match rule {
            "L8" | "L6" => self.from.as_ref().map(|f| f.ip2.clone()),
            "A2" if crate::baseline::tier_named(scope).is_some_and(|t| t.name() == scope) => Some(scope.into()),
            "A4" if !scope.is_empty() && scope.bytes().all(|b| b.is_ascii_digit()) => Some(scope.into()),
            _ => None,
        }
    }
}

/// The parts of a day `times` (seconds, any order) fall in: a part starts more than `SEG_GAP` after the time before.
pub fn segs_of(times: impl IntoIterator<Item = u64>) -> u32 {
    let mut ts: Vec<u64> = times.into_iter().collect();
    ts.sort_unstable();
    let mut segs = 0u32;
    for (i, t) in ts.iter().enumerate() {
        if i == 0 || *t > ts[i - 1].saturating_add(SEG_GAP) {
            segs = segs.saturating_add(1);
        }
    }
    segs
}

/// Counts (time, n) by the hour they fall in, as `by_hour` keeps them.
pub fn by_hour(counts: impl IntoIterator<Item = (u64, u64)>) -> BTreeMap<String, u64> {
    let mut by: BTreeMap<u64, u64> = BTreeMap::new();
    for (t, n) in counts {
        let e = by.entry(t - t % 3600).or_default();
        *e = e.saturating_add(n);
    }
    by.into_iter().map(|(h, n)| (crate::time::format(h), n)).collect()
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// What this run could not look at.
    pub coverage: Vec<String>,
}

/// The fixed id (spec §4.4): the first 12 hex digits of SHA-256 over `rule|subject|day`.
pub fn finding_id(rule: &str, subject: &str, day: &str) -> String {
    let h = Sha256::digest(format!("{rule}|{subject}|{day}").as_bytes());
    h.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Two findings of the same device as one (spec §4.4): the rules together, led by the worse one (of two as bad, the
/// one whose id is smaller), which gives the id, level, title and what to do; the span of both; what one knows of
/// the device that the other does not; the evidence of both.
pub fn merge(a: Finding, b: Finding) -> Finding {
    let a_leads = match rank(&a.level).cmp(&rank(&b.level)) {
        std::cmp::Ordering::Equal => a.id <= b.id,
        o => o == std::cmp::Ordering::Greater,
    };
    let (mut m, o) = if a_leads { (a, b) } else { (b, a) };
    let rules: std::collections::BTreeSet<String> = m.rule.drain(..).chain(o.rule).collect();
    m.rule = rules.into_iter().collect();
    let secs = |s: &str| crate::time::parse(s);
    if secs(&o.first).is_some_and(|t| secs(&m.first).is_none_or(|f| t < f)) {
        m.first = o.first;
    }
    if secs(&o.last).is_some_and(|t| secs(&m.last).is_none_or(|l| t > l)) {
        m.last = o.last;
    }
    let s = &mut m.subject;
    s.id = s.id.take().or(o.subject.id);
    s.name = s.name.take().or(o.subject.name);
    s.fp8 = s.fp8.take().or(o.subject.fp8);
    s.fp = s.fp.take().or(o.subject.fp);
    s.mine |= o.subject.mine;
    m.from = m.from.or(o.from);
    m.target = m.target.or(o.target);
    m.effect = m.effect.or(o.effect);
    m.fix = m.fix.or(o.fix);
    m.scope = m.scope.or(o.scope);
    for (rule, scope) in o.scopes {
        m.scopes.entry(rule).or_insert(scope);
    }
    m.segs = m.segs.max(o.segs);
    m.note = m.note.or(o.note);
    for e in o.evidence {
        if !m.evidence.contains(&e) {
            m.evidence.push(e);
        }
    }
    m
}

/// The morning report's line (spec §6.3): 「安全巡检：昨天 0 件高、2 件中、5 件低」.
pub fn daily_line(c: &crate::book::Counts) -> String {
    format!("安全巡检：昨天 {} 件高、{} 件中、{} 件低", c.high, c.medium, c.low)
}

impl Report {
    /// For the local terminal: every finding in full (whole IPs), then what was not looked at. `at` shows a stored
    /// UTC time (the CLI shows local time).
    pub fn text(&self, at: &dyn Fn(&str) -> String) -> String {
        let mut out = String::new();
        if self.findings.is_empty() {
            out.push_str("安全巡检：没有发现\n");
        }
        for f in &self.findings {
            out.push_str(&format!("安全巡检 · {}", f.level));
            if let Some(h) = &f.hint {
                out.push_str(&format!(" · {h}"));
            }
            out.push_str(&format!("\n\n{}\n", f.title));
            let s = &f.subject;
            if s.id.is_some() || s.fp8.is_some() {
                let mut who = s.who();
                if let (Some(_), Some(id)) = (&s.name, &s.id) {
                    who.push_str(&format!("（{id}）"));
                }
                let whose = if s.mine { "自家设备" } else { "不认得的设备" };
                let fp = s.fp8.as_deref().map(|f| format!("，指纹 {f}")).unwrap_or_default();
                out.push_str(&format!("- 谁：{who}，{whose}{fp}\n"));
            }
            if let Some(from) = &f.from {
                out.push_str(&format!("- 从哪：{}\n", from.ip));
            }
            if let Some(t) = &f.target {
                out.push_str(&format!("- 连了谁：编号 {t}，中继不认识它\n"));
            }
            let span = if f.first == f.last { at(&f.first) } else { format!("{}–{}", at(&f.first), at(&f.last)) };
            out.push_str(&format!("- 几次：{span} 共 {} 次\n", f.count));
            if let Some(e) = &f.effect {
                if e.waves > 0 {
                    let key = if e.key == "ip" { "同一个公网 IP " } else { "这台设备" };
                    out.push_str(&format!("- 后果：{key}被锁 {} 波，最长 {} 秒，一共 {} 秒", e.waves, e.max_secs, e.total_secs));
                } else {
                    out.push_str("- 后果：有连接被锁");
                }
                if !e.hit.is_empty() {
                    let names: Vec<String> = e.hit.iter().map(Subject::who).collect();
                    out.push_str(&format!("；{} 这段时间连不上", names.join("、")));
                }
                out.push('\n');
            }
            if let Some(fix) = &f.fix {
                out.push_str(&format!("- 怎么办：{fix}\n"));
            }
            out.push_str(&format!("- 发现编号：{}（{}）\n\n", f.id, f.rule.join("、")));
            let buttons: Vec<String> = f.actions.iter().map(|a| format!("[{a}]")).collect();
            out.push_str(&format!("{}\n\n", buttons.join("   ")));
        }
        for c in &self.coverage {
            out.push_str(&format!("没查全：{c}\n"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_id_is_twelve_hex_and_stable() {
        let a = finding_id("L1", "93889334", "2026-12-28");
        assert_eq!(a.len(), 12);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(a, finding_id("L1", "93889334", "2026-12-28"));
        assert_ne!(a, finding_id("L1", "93889334", "2026-12-29"));
    }

    fn finding(id: &str, rule: &str, level: &str, first: &str, last: &str) -> Finding {
        Finding {
            id: id.into(),
            rule: vec![rule.into()],
            level: level.into(),
            title: format!("{rule} title"),
            hint: None,
            subject: Subject { fp8: Some("90b4b70c".into()), ..Subject::default() },
            from: None,
            target: None,
            count: 2,
            first: first.into(),
            last: last.into(),
            effect: None,
            evidence: vec![Evidence { source: rule.into(), date: "2026-12-30".into(), n: 2 }],
            fix: Some(format!("{rule} fix")),
            actions: vec!["正常".into()],
            state: "新".into(),
            scope: None,
            note: None,
            segs: 0,
            quiet_until: None,
            scopes: BTreeMap::new(),
            by_hour: BTreeMap::new(),
        }
    }

    #[test]
    fn segs_and_hours() {
        let h = 3600;
        assert_eq!(segs_of([]), 0);
        assert_eq!(segs_of([5 * h, h, 3 * h]), 1, "2 hours apart is the same part");
        assert_eq!(segs_of([h, 3 * h + 1, 8 * h]), 3);
        assert_eq!(segs_of([u64::MAX, 0]), 2);
        let by = by_hour([(1_798_592_400 + 10, 2), (1_798_592_400 + 3599, 1), (1_798_592_400 + 3600, 4)]);
        assert_eq!(by.into_iter().collect::<Vec<_>>(), vec![("2026-12-30T01:00:00Z".to_string(), 3), ("2026-12-30T02:00:00Z".to_string(), 4)]);
    }

    #[test]
    fn scope_of_each_rule() {
        let mut f = finding("aaaaaaaaaaaa", "A1", MEDIUM, "2026-12-30T01:00:00Z", "2026-12-30T01:00:00Z");
        f.rule.push("L8".into());
        f.from = Some(From { ip: "112.97.1.1".into(), ip2: "112.97.x.x".into() });
        assert_eq!((f.scope_of("A1"), f.scope_of("L8")), (None, Some("112.97.x.x".to_string())), "from before scopes");
        f.scopes.insert("L8".into(), "113.1.x.x".into());
        assert_eq!(f.scope_of("L8").as_deref(), Some("113.1.x.x"));
        let mut a2 = finding("bbbbbbbbbbbb", "A2", HIGH, "2026-12-30T01:00:00Z", "2026-12-30T01:00:00Z");
        a2.rule.push("L8".into());
        a2.scope = Some("term".into());
        assert_eq!((a2.scope_of("A2").as_deref(), a2.scope_of("L8")), (Some("term"), None));
    }

    #[test]
    fn merge_takes_the_worst_level_and_its_id() {
        let mut relay = finding("bbbbbbbbbbbb", "L1", MEDIUM, "2026-12-30T02:00:00Z", "2026-12-30T03:00:00Z");
        relay.subject.id = Some("938893344".into());
        relay.subject.mine = true;
        relay.from = Some(From { ip: "27.38.1.2".into(), ip2: "27.38.x.x".into() });
        let mut local = finding("cccccccccccc", "A2", HIGH, "2026-12-30T01:00:00Z", "2026-12-30T02:30:00Z");
        local.subject.name = Some("iPhoneDuo".into());
        local.scope = Some("term".into());
        local.scopes.insert("A2".into(), "term".into());
        relay.scopes.insert("L8".into(), "27.38.x.x".into());
        for m in [merge(relay.clone(), local.clone()), merge(local.clone(), relay.clone())] {
            assert_eq!(m.id, "cccccccccccc");
            assert_eq!(m.level, HIGH);
            assert_eq!(m.rule, vec!["A2".to_string(), "L1".to_string()]);
            assert_eq!((m.title.as_str(), m.scope.as_deref()), ("A2 title", Some("term")));
            assert_eq!((m.first.as_str(), m.last.as_str()), ("2026-12-30T01:00:00Z", "2026-12-30T03:00:00Z"));
            assert_eq!(m.subject.id.as_deref(), Some("938893344"));
            assert_eq!(m.subject.name.as_deref(), Some("iPhoneDuo"));
            assert!(m.subject.mine);
            assert_eq!(m.from.as_ref().map(|f| f.ip2.as_str()), Some("27.38.x.x"));
            assert_eq!(m.evidence.len(), 2);
            assert_eq!(m.scopes.len(), 2, "each rule keeps its own scope");
        }
        // As bad: the smaller id leads.
        let a = finding("aaaaaaaaaaaa", "L8", MEDIUM, "2026-12-30T01:00:00Z", "2026-12-30T01:00:00Z");
        assert_eq!(merge(relay.clone(), a.clone()).id, "aaaaaaaaaaaa");
        assert_eq!(merge(a.clone(), relay.clone()).id, "aaaaaaaaaaaa");
        // The same evidence twice is kept once.
        assert_eq!(merge(a.clone(), a.clone()).evidence.len(), 1);
    }

    #[test]
    fn levels_rank() {
        assert!(rank(HIGH) > rank(MEDIUM) && rank(MEDIUM) > rank(LOW));
    }
}
