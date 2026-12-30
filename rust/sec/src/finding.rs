//! Findings (spec §6.1): one per event, with a fixed id, and how they read in a terminal.

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

pub const HIGH: &str = "高";
pub const MEDIUM: &str = "中";
pub const LOW: &str = "低";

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
        }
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
