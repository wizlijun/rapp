//! The 「正常」 list (spec §4.3, §6.5), kept on the computer that sums up (`<RAPP_HOME>/local/sec/allow.json`): what the
//! owner said is usual, by rule, device and scope (an address range, a tier's name, a port), for 90 days by default;
//! and the devices they said 「是我加的」 of, for good. 「30 天别报」 is not here: it is the finding's `quiet_until`.

use crate::finding::Finding;
use serde::{Deserialize, Serialize};

const DAY: u64 = 86_400;
/// 「正常」 lasts this long unless told otherwise.
pub const OK_DAYS: u32 = 90;
/// What runs out within this long is asked about in the morning report.
pub const EXPIRING_SECS: u64 = 7 * DAY;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Allow {
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// `L8`; `*` of 「是我加的」.
    pub rule: String,
    /// Blank: a finding about an address range, not a device.
    pub fp8: String,
    /// None: any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// `ok` (「正常」) or `mine` (「是我加的」).
    pub why: String,
    pub at: u64,
    /// None: for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

fn fp8_of(f: &Finding) -> &str {
    f.subject.fp8.as_deref().unwrap_or_default()
}

impl Item {
    fn live(&self, now: u64) -> bool {
        self.until.is_none_or(|u| now < u)
    }
}

impl Allow {
    /// The owner said 「正常」 of `f`: each of its rules, of its device and that rule's scope (`Finding::scope_of`),
    /// for `days`.
    pub fn ok(&mut self, f: &Finding, days: u32, now: u64) {
        let fp8 = fp8_of(f).to_string();
        for rule in &f.rule {
            let scope = f.scope_of(rule);
            self.items.retain(|i| !(i.why == "ok" && &i.rule == rule && i.fp8 == fp8 && i.scope == scope));
            self.items.push(Item {
                rule: rule.clone(),
                fp8: fp8.clone(),
                scope,
                why: "ok".into(),
                at: now,
                until: Some(now.saturating_add(u64::from(days) * DAY)),
            });
        }
    }

    /// The owner said 「是我加的」 of a device (L4): known for good.
    pub fn mine(&mut self, fp8: &str, now: u64) {
        if self.is_mine(fp8) {
            return;
        }
        self.items.push(Item { rule: "*".into(), fp8: fp8.into(), scope: None, why: "mine".into(), at: now, until: None });
    }

    /// Whether the owner said 「是我加的」 of this device (the rules count it as known, spec §4.5).
    pub fn is_mine(&self, fp8: &str) -> bool {
        !fp8.is_empty() && self.items.iter().any(|i| i.why == "mine" && i.fp8 == fp8)
    }

    /// Whether the owner already said `f` is usual: every rule of it is on the list, of the same device and that
    /// rule's scope (an item without a scope covers any), and not run out. 「是我加的」 covers the new device (L4) only: what the
    /// device does later is still compared against the baseline (spec §10 item 9).
    pub fn covers(&self, f: &Finding, now: u64) -> bool {
        let fp8 = fp8_of(f);
        !f.rule.is_empty()
            && f.rule.iter().all(|rule| {
                self.items.iter().any(|i| {
                    let rule_ok = match i.why.as_str() {
                        "mine" => rule == "L4",
                        _ => i.rule == *rule || i.rule == "*",
                    };
                    rule_ok && i.fp8 == fp8 && (i.scope.is_none() || i.scope == f.scope_of(rule)) && i.live(now)
                })
            })
    }

    /// What runs out within 7 days (the morning report asks whether to keep it).
    pub fn expiring(&self, now: u64) -> Vec<&Item> {
        self.items.iter().filter(|i| i.until.is_some_and(|u| u > now && u - now <= EXPIRING_SECS)).collect()
    }

    /// Drops what ran out.
    pub fn prune(&mut self, now: u64) {
        self.items.retain(|i| i.live(now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::{Subject, LOW};

    const T0: u64 = 1_798_592_400;

    fn finding(rule: &[&str], fp8: Option<&str>, scope: Option<&str>) -> Finding {
        Finding {
            id: "0123456789ab".into(),
            rule: rule.iter().map(|r| r.to_string()).collect(),
            level: LOW.into(),
            title: "x".into(),
            hint: None,
            subject: Subject { fp8: fp8.map(String::from), ..Subject::default() },
            from: None,
            target: None,
            count: 1,
            first: "2026-12-30T01:00:00Z".into(),
            last: "2026-12-30T01:00:00Z".into(),
            effect: None,
            evidence: vec![],
            fix: None,
            actions: vec![],
            state: "新".into(),
            scope: scope.map(String::from),
            note: None,
            segs: 0,
            quiet_until: None,
            scopes: Default::default(),
            by_hour: Default::default(),
        }
    }

    #[test]
    fn ok_of_merged_rules_keeps_each_rule_s_scope() {
        // A1 leads (no scope of its own); L8 came from 112.97.x.x.
        let mut f = finding(&["A1", "L8"], Some("90b4b70c"), None);
        f.scopes.insert("L8".into(), "112.97.x.x".into());
        let mut a = Allow::default();
        a.ok(&f, OK_DAYS, T0);
        let l8: Vec<&Item> = a.items.iter().filter(|i| i.rule == "L8").collect();
        assert_eq!(l8.len(), 1);
        assert_eq!(l8[0].scope.as_deref(), Some("112.97.x.x"), "not every range");
        assert!(a.covers(&f, T0 + DAY));
        let mut other = finding(&["L8"], Some("90b4b70c"), Some("113.1.x.x"));
        other.scopes.insert("L8".into(), "113.1.x.x".into());
        assert!(!a.covers(&other, T0 + DAY), "another range is reported");
        let mut both = f.clone();
        both.scopes.insert("L8".into(), "113.1.x.x".into());
        assert!(!a.covers(&both, T0 + DAY));
        // A2 led with L8: the tier and the range, each to its rule.
        let mut g = finding(&["A2", "L8"], Some("90b4b70c"), Some("term"));
        g.scopes = [("A2".to_string(), "term".to_string()), ("L8".to_string(), "112.97.x.x".to_string())].into();
        let mut a = Allow::default();
        a.ok(&g, OK_DAYS, T0);
        let scopes: Vec<(&str, Option<&str>)> = a.items.iter().map(|i| (i.rule.as_str(), i.scope.as_deref())).collect();
        assert_eq!(scopes, vec![("A2", Some("term")), ("L8", Some("112.97.x.x"))]);
        let mut screen = g.clone();
        screen.scopes.insert("A2".into(), "screen".into());
        assert!(!a.covers(&screen, T0 + DAY));
    }

    #[test]
    fn ok_covers_the_same_rule_device_and_scope() {
        let f = finding(&["L8"], Some("90b4b70c"), Some("112.97.x.x"));
        let mut a = Allow::default();
        a.ok(&f, OK_DAYS, T0);
        a.ok(&f, OK_DAYS, T0 + 10);
        assert_eq!(a.items.len(), 1, "said twice is one item");
        assert!(a.covers(&f, T0 + 89 * DAY));
        assert!(!a.covers(&f, T0 + 10 + 90 * DAY));
        assert!(!a.covers(&finding(&["L8"], Some("90b4b70c"), Some("113.1.x.x")), T0));
        assert!(!a.covers(&finding(&["L8"], Some("aaaaaaaa"), Some("112.97.x.x")), T0));
        assert!(!a.covers(&finding(&["A2", "L8"], Some("90b4b70c"), Some("112.97.x.x")), T0), "A2 was not said");
        // A finding of a range, no device.
        let l6 = finding(&["L6"], None, Some("112.97.x.x"));
        a.ok(&l6, 30, T0);
        assert!(a.covers(&l6, T0 + 29 * DAY));
        assert!(!a.covers(&l6, T0 + 30 * DAY));
        let json = serde_json::to_value(&a.items[0]).unwrap();
        assert_eq!(json["why"], "ok");
        assert_eq!(json["scope"], "112.97.x.x");
    }

    #[test]
    fn mine_is_for_good_and_covers_the_new_device_only() {
        let mut a = Allow::default();
        a.mine("90b4b70c", T0);
        a.mine("90b4b70c", T0);
        assert_eq!(a.items.len(), 1);
        assert!(a.is_mine("90b4b70c") && !a.is_mine("aaaaaaaa") && !a.is_mine(""));
        assert!(a.covers(&finding(&["L4"], Some("90b4b70c"), None), T0 + 3650 * DAY));
        assert!(!a.covers(&finding(&["A2"], Some("90b4b70c"), Some("term")), T0));
        let json = serde_json::to_value(&a.items[0]).unwrap();
        assert_eq!((json["rule"].as_str(), json.get("until")), (Some("*"), None));
        a.prune(T0 + 3650 * DAY);
        assert_eq!(a.items.len(), 1);
    }

    #[test]
    fn expiring_and_prune() {
        let mut a = Allow::default();
        a.ok(&finding(&["L8"], Some("90b4b70c"), Some("112.97.x.x")), 90, T0);
        a.ok(&finding(&["A2"], Some("90b4b70c"), Some("term")), 30, T0);
        let now = T0 + 84 * DAY;
        let soon: Vec<&str> = a.expiring(now).iter().map(|i| i.rule.as_str()).collect();
        assert_eq!(soon, vec!["L8"]);
        assert!(a.expiring(T0).is_empty());
        a.prune(now);
        assert_eq!(a.items.len(), 1);
        a.prune(T0 + 90 * DAY);
        assert!(a.items.is_empty());
    }
}
