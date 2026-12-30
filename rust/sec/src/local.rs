//! One computer's own ledger, turned into findings and counts (spec §4.1 L7, §4.2 A4): what `sec_findings` answers
//! the computer that sums up. The findings are this computer's alone; the counts, by hour, are what the family's rules
//! (`family`) and the baseline read.

use crate::digest::{ip2, ip_of};
use crate::event::{cut, tier_of, Event};
use crate::finding::{finding_id, rank, Evidence, Finding, From, Subject, HIGH, LOW, MEDIUM};
use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// L7: this many wrong passwords within `L7_SECS`.
pub const L7_TIMES: u64 = 3;
pub const L7_SECS: u64 = 600;

/// Events of one hour counted together: by device, address range, kind (a tier's name for a request, `logs` for a
/// log read, else the event) and result.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Count {
    /// The hour's start, RFC 3339 UTC.
    pub hour: String,
    /// Blank: the events named none.
    pub fp8: String,
    /// `27.38.x.x`; blank: no address.
    pub ip2: String,
    pub kind: String,
    /// Of a `trust` refused: `refused:<reason>`.
    pub result: String,
    pub n: u64,
    /// The name the device last gave itself, cut to `event::NAME_MAX`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// One computer's answer to `sec_findings`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Local {
    /// The computer's ID (the caller fills it in).
    #[serde(default)]
    pub device: Option<String>,
    pub findings: Vec<Finding>,
    pub counts: Vec<Count>,
    /// What it could not look at.
    #[serde(default)]
    pub coverage: Vec<String>,
}

/// The range of the event's address; blank without one.
fn range_of(e: &Event) -> String {
    e.peer.as_deref().filter(|p| !p.is_empty()).map(|p| ip2(&ip_of(p))).unwrap_or_default()
}

fn fp8_of(e: &Event) -> Option<&str> {
    e.fp8.as_deref().filter(|f| !f.is_empty())
}

/// Who an event is about: its device, else its address's range.
fn key_of(e: &Event) -> String {
    fp8_of(e).map(String::from).unwrap_or_else(|| range_of(e))
}

fn kind_of(e: &Event) -> String {
    if e.ev != "request" {
        return e.ev.clone();
    }
    let op = e.op.as_deref().unwrap_or_default();
    if op == "logs" {
        return "logs".into();
    }
    e.tier.unwrap_or_else(|| tier_of(op)).name().into()
}

fn result_of(e: &Event) -> String {
    let r = e.result.clone().unwrap_or_default();
    match (&e.ev[..], &r[..], &e.reason) {
        ("trust", "refused", Some(why)) => format!("refused:{why}"),
        _ => r,
    }
}

/// What one rule found of one device on one day.
enum What {
    Locked,
    Changed,
    Bad { logged_in: bool },
    Forward { port: Option<u16> },
}

struct Part {
    what: What,
    count: u64,
    first: u64,
    last: u64,
    /// `count` by time.
    times: Vec<(u64, u64)>,
}

impl Part {
    fn rule(&self) -> &'static str {
        match self.what {
            What::Forward { .. } => "A4",
            _ => "L7",
        }
    }

    fn level(&self) -> &'static str {
        match self.what {
            What::Locked => HIGH,
            What::Bad { logged_in: true } => LOW,
            _ => MEDIUM,
        }
    }
}

/// hour, fp8, ip2, kind, result.
type CountKey = (String, String, String, String, String);

/// The first time `L7_TIMES` wrong passwords (times and counts, oldest first) fall within `L7_SECS`.
fn first_burst(list: &[(u64, u64)]) -> Option<u64> {
    let (mut lo, mut sum) = (0, 0u64);
    for hi in 0..list.len() {
        sum = sum.saturating_add(list[hi].1);
        while list[hi].0.saturating_sub(list[lo].0) > L7_SECS {
            sum = sum.saturating_sub(list[lo].1);
            lo += 1;
        }
        if sum >= L7_TIMES {
            return Some(list[lo].0);
        }
    }
    None
}

/// The findings and counts of `events` from `since` on (`source`: where they came from, for the evidence). One
/// finding per device (or address range, of events that name no device) and UTC day; of wrong passwords, the day a
/// burst started (one over midnight is one).
pub fn local(events: &[Event], since: u64, source: &str) -> Local {
    let mut timed: Vec<(u64, &Event)> = events.iter().filter_map(|e| Some((time::parse(&e.t)?, e))).filter(|(t, _)| *t >= since).collect();
    timed.sort_by_key(|(t, _)| *t);

    // Of one device and day: the parts, and its events (the last says who it is).
    let mut parts: BTreeMap<(String, String), Vec<Part>> = BTreeMap::new();
    let mut of_key: BTreeMap<(String, String), Vec<&Event>> = BTreeMap::new();
    let mut bad: BTreeMap<String, Vec<(u64, u64, &Event)>> = BTreeMap::new();
    let mut once: BTreeMap<(String, String, u8, Option<u16>), Part> = BTreeMap::new();
    for (t, e) in &timed {
        let key = (key_of(e), time::day(*t));
        let (order, what) = match (&e.ev[..], e.result.as_deref(), e.reason.as_deref()) {
            ("trust", Some("refused"), Some("bad password")) => {
                bad.entry(key.0).or_default().push((*t, e.n, e));
                continue;
            }
            ("password_locked", _, _) => (0, What::Locked),
            ("password_changed", _, _) => (1, What::Changed),
            ("forward_refused", _, Some("not allowed")) => (3, What::Forward { port: e.port }),
            _ => continue,
        };
        let port = match what {
            What::Forward { port } => port,
            _ => None,
        };
        let p = once.entry((key.0.clone(), key.1.clone(), order, port)).or_insert(Part { what, count: 0, first: *t, last: *t, times: Vec::new() });
        p.count = p.count.saturating_add(e.n);
        p.last = *t;
        p.times.push((*t, e.n));
        of_key.entry(key).or_default().push(e);
    }
    for ((key, day, _, _), p) in once {
        parts.entry((key, day)).or_default().push(p);
    }
    // L7: 3 wrong in 10 minutes; 低 when the same device then logged in. Wrong ones of a device within 2 hours of
    // each other are one run, across midnight too; a run with a burst is the device's on the day the burst started.
    for (key, list) in bad {
        let mut runs: Vec<&[(u64, u64, &Event)]> = Vec::new();
        let mut from = 0;
        for i in 1..=list.len() {
            if i == list.len() || list[i].0 > list[i - 1].0.saturating_add(crate::finding::SEG_GAP) {
                runs.push(&list[from..i]);
                from = i;
            }
        }
        let mut days: BTreeMap<String, Part> = BTreeMap::new();
        for run in runs {
            let times: Vec<(u64, u64)> = run.iter().map(|(t, n, _)| (*t, *n)).collect();
            let Some(start) = first_burst(&times) else { continue };
            let device = run.iter().find_map(|(_, _, e)| fp8_of(e));
            let logged_in = device.is_some_and(|fp8| {
                timed.iter().any(|(t, e)| *t >= start && e.ev == "trust" && e.result.as_deref() == Some("logged_in") && fp8_of(e) == Some(fp8))
            });
            let count = times.iter().fold(0u64, |a, (_, n)| a.saturating_add(*n));
            let (first, last) = (times[0].0, times[times.len() - 1].0);
            let day = time::day(start);
            let evs = of_key.entry((key.clone(), day.clone())).or_default();
            evs.extend(run.iter().map(|(_, _, e)| *e));
            evs.sort_by_key(|e| time::parse(&e.t));
            match days.get_mut(&day) {
                // Another run that day: still 中 unless every one was followed by a login.
                Some(p) => {
                    p.count = p.count.saturating_add(count);
                    (p.first, p.last) = (p.first.min(first), p.last.max(last));
                    p.times.extend(times);
                    if let What::Bad { logged_in: l } = &mut p.what {
                        *l &= logged_in;
                    }
                }
                None => {
                    days.insert(day, Part { what: What::Bad { logged_in }, count, first, last, times });
                }
            }
        }
        for (day, p) in days {
            // The parts before it are the lock and the change: a burst goes after them.
            let v = parts.entry((key.clone(), day)).or_default();
            let at = v.iter().position(|p| matches!(p.what, What::Forward { .. })).unwrap_or(v.len());
            v.insert(at, p);
        }
    }

    let mut findings = Vec::new();
    for ((key, day), list) in &parts {
        let events = of_key.get(&(key.clone(), day.clone())).map(Vec::as_slice).unwrap_or_default();
        findings.push(finding(key, day, list, events, source));
    }
    findings.sort_by(|a, b| rank(&b.level).cmp(&rank(&a.level)).then(a.first.cmp(&b.first)).then(a.id.cmp(&b.id)));

    let mut groups: BTreeMap<CountKey, (u64, Option<String>)> = BTreeMap::new();
    for (t, e) in &timed {
        let hour = time::format(t - t % 3600);
        let g = groups.entry((hour, fp8_of(e).unwrap_or_default().to_string(), range_of(e), kind_of(e), result_of(e))).or_insert((0, None));
        g.0 = g.0.saturating_add(e.n);
        if let Some(name) = &e.name {
            g.1 = Some(cut(name));
        }
    }
    let counts = groups.into_iter().map(|((hour, fp8, ip2, kind, result), (n, name))| Count { hour, fp8, ip2, kind, result, n, name }).collect();
    Local { device: None, findings, counts, coverage: Vec::new() }
}

fn finding(key: &str, day: &str, parts: &[Part], events: &[&Event], source: &str) -> Finding {
    // The worst part leads; of two as bad, the one first in `parts` (lock, change, wrong passwords, ports).
    let mut lead = &parts[0];
    for p in &parts[1..] {
        if rank(p.level()) > rank(lead.level()) {
            lead = p;
        }
    }
    let fp8 = events.iter().rev().find_map(|e| fp8_of(e)).map(String::from);
    let s = Subject {
        id: events.iter().rev().find_map(|e| e.id.clone()),
        name: events.iter().rev().find_map(|e| e.name.as_deref()).map(cut),
        fp8: fp8.clone(),
        fp: None,
        mine: false,
    };
    let from = events.iter().rev().find_map(|e| e.peer.as_deref().filter(|p| !p.is_empty())).map(|p| {
        let ip = ip_of(p);
        From { ip2: ip2(&ip), ip }
    });
    let who = s.who();
    let (title, hint, fix, actions, scope): (String, Option<&str>, String, &[&str], Option<String>) = match lead.what {
        What::Locked => (
            format!("{who} 输错了太多次设备密码，被锁住了"),
            None,
            "是你自己输错的，等一会儿再输；不是你，就换一个设备密码".into(),
            &["正常", "30 天别报"],
            None,
        ),
        What::Changed => ("设备密码改过了，是你改的吗？".into(), None, "是你改的就不用管；不是你，马上再换一个".into(), &["正常", "稍后再说"], None),
        What::Bad { logged_in } => (
            format!("{who} 在 10 分钟里输错了 {} 次设备密码", lead.count),
            logged_in.then_some("后来登录成功了"),
            "是你自己输错的就不用管；不是你，就换一个设备密码".into(),
            &["正常", "30 天别报"],
            None,
        ),
        What::Forward { port } => {
            let (p, dev) = (port.map_or("<端口>".to_string(), |p| p.to_string()), fp8.clone().unwrap_or_else(|| "<设备>".into()));
            (
                format!("{who} 想用转发的端口 {p}，可它不在这个端口的名单里"),
                None,
                format!("是你的设备，就把它加进名单：rapp share {p} --allow {dev}（名单里原来的设备也要一起写上，用逗号隔开）"),
                &["正常", "30 天别报"],
                port.map(|p| p.to_string()),
            )
        }
    };
    let rules: BTreeSet<&str> = parts.iter().map(Part::rule).collect();
    let first = parts.iter().map(|p| p.first).min().unwrap_or(0);
    let end = parts.iter().map(|p| p.last).max().unwrap_or(first);
    // A4's port: the lead's, else the first part's.
    let mut scopes: BTreeMap<String, String> = BTreeMap::new();
    for p in std::iter::once(lead).chain(parts) {
        if let What::Forward { port: Some(port) } = p.what {
            scopes.entry("A4".into()).or_insert_with(|| port.to_string());
        }
    }
    let segs = crate::finding::segs_of(parts.iter().flat_map(|p| p.times.iter().map(|(t, _)| *t)));
    Finding {
        id: finding_id(lead.rule(), key, day),
        rule: rules.iter().map(|r| r.to_string()).collect(),
        level: lead.level().into(),
        title,
        hint: hint.map(String::from),
        subject: s,
        from,
        target: None,
        count: lead.count,
        first: time::format(first),
        last: time::format(end),
        effect: None,
        evidence: vec![Evidence { source: source.into(), date: day.to_string(), n: lead.count }],
        fix: Some(fix),
        actions: actions.iter().map(|a| a.to_string()).collect(),
        state: "新".into(),
        scope,
        note: None,
        segs,
        quiet_until: None,
        scopes,
        by_hour: crate::finding::by_hour(lead.times.iter().copied()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Tier;
    use crate::finding::{HIGH, LOW, MEDIUM};

    const T0: u64 = 1_798_592_400; // 2026-12-30T01:00:00Z
    const FP8: &str = "90b4b70c";

    fn ev(t: u64, ev: &str, f: impl FnOnce(&mut Event)) -> Event {
        let mut e = Event::new(&time::format(t), ev);
        e.fp8 = Some(FP8.into());
        e.peer = Some("27.38.1.2:5000".into());
        e.id = Some("938893344".into());
        e.name = Some("iPhoneDuo".into());
        f(&mut e);
        e
    }

    fn bad(t: u64) -> Event {
        ev(t, "trust", |e| {
            e.result = Some("refused".into());
            e.reason = Some("bad password".into());
        })
    }

    #[test]
    fn l7_three_bad_passwords_in_ten_minutes_is_medium() {
        let l = local(&[bad(T0), bad(T0 + 120), bad(T0 + 500)], T0 - 3600, "本机");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        let f = &l.findings[0];
        assert_eq!((f.rule.clone(), f.level.as_str(), f.count), (vec!["L7".to_string()], MEDIUM, 3));
        assert_eq!(f.id, finding_id("L7", FP8, "2026-12-30"));
        assert_eq!(f.evidence[0].source, "本机");
        assert_eq!(f.subject.fp8.as_deref(), Some(FP8));
        assert_eq!(f.subject.name.as_deref(), Some("iPhoneDuo"));
        assert_eq!(f.from.as_ref().unwrap().ip, "27.38.1.2");
        assert_eq!(f.state, "新");
        assert!(local(&[bad(T0), bad(T0 + 120)], T0 - 3600, "x").findings.is_empty(), "two is not three");
        assert!(local(&[bad(T0), bad(T0 + 660), bad(T0 + 1320)], T0 - 3600, "x").findings.is_empty(), "11 minutes apart");
        // Without a fingerprint, by the address's range.
        let anon: Vec<Event> = [T0, T0 + 1, T0 + 2]
            .iter()
            .map(|t| {
                let mut e = bad(*t);
                e.fp8 = None;
                e
            })
            .collect();
        let f = &local(&anon, T0 - 3600, "x").findings[0];
        assert_eq!(f.id, finding_id("L7", "27.38.x.x", "2026-12-30"));
        assert!(f.subject.fp8.is_none());
        // What happened before `since` is not looked at.
        assert!(local(&[bad(T0), bad(T0 + 120), bad(T0 + 500)], T0 + 100, "x").findings.is_empty());
    }

    #[test]
    fn l7_across_utc_midnight_is_one_burst() {
        let midnight = T0 - 3600; // 2026-12-30T00:00:00Z
        let l = local(&[bad(midnight - 120), bad(midnight - 60), bad(midnight + 60)], midnight - 3600, "x");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        let f = &l.findings[0];
        assert_eq!((f.level.as_str(), f.count), (MEDIUM, 3));
        assert_eq!(f.id, finding_id("L7", FP8, "2026-12-29"), "dated by the burst's start");
        // Two wrong ones before midnight and one long after are not a burst.
        assert!(local(&[bad(midnight - 120), bad(midnight - 60), bad(midnight + 3600)], midnight - 3600, "x").findings.is_empty());
    }

    #[test]
    fn l7_huge_counts_do_not_overflow() {
        let mut huge = bad(T0);
        huge.n = u64::MAX;
        let l = local(&[huge.clone(), bad(T0 + 700), { let mut h = huge.clone(); h.t = time::format(T0 + 1400); h }, bad(T0 + 2100)], T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        assert_eq!(l.findings[0].count, u64::MAX);
    }

    #[test]
    fn l7_then_logged_in_is_low() {
        let ok = ev(T0 + 600, "trust", |e| e.result = Some("logged_in".into()));
        let l = local(&[bad(T0), bad(T0 + 60), bad(T0 + 120), ok], T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        assert_eq!(l.findings[0].level, LOW);
        // A login of another device does not count.
        let other = ev(T0 + 600, "trust", |e| {
            e.result = Some("logged_in".into());
            e.fp8 = Some("aaaaaaaa".into());
        });
        assert_eq!(local(&[bad(T0), bad(T0 + 60), bad(T0 + 120), other], T0 - 3600, "x").findings[0].level, MEDIUM);
    }

    #[test]
    fn l7_locked_is_high_changed_is_medium() {
        let l = local(&[ev(T0, "password_locked", |_| {})], T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1);
        assert_eq!((l.findings[0].rule.clone(), l.findings[0].level.as_str()), (vec!["L7".to_string()], HIGH));
        // A change on this machine (the local IPC) names no device.
        let mut changed = Event::new(&time::format(T0), "password_changed");
        changed.n = 1;
        let l = local(&[changed], T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1);
        let f = &l.findings[0];
        assert_eq!(f.level, MEDIUM);
        assert_eq!(f.title, "设备密码改过了，是你改的吗？");
        // Locked after three wrong ones: one finding, as bad as the lock.
        let l = local(&[bad(T0), bad(T0 + 60), bad(T0 + 120), ev(T0 + 121, "password_locked", |_| {})], T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        assert_eq!(l.findings[0].level, HIGH);
    }

    #[test]
    fn a4_not_allowed_forward_is_medium_once_a_day() {
        let refused = |t: u64, reason: &str| {
            ev(t, "forward_refused", |e| {
                e.port = Some(3000);
                e.reason = Some(reason.into());
            })
        };
        let five: Vec<Event> = (0..5).map(|i| refused(T0 + i * 60, "not allowed")).collect();
        let l = local(&five, T0 - 3600, "x");
        assert_eq!(l.findings.len(), 1, "{:#?}", l.findings);
        let f = &l.findings[0];
        assert_eq!((f.rule.clone(), f.level.as_str(), f.count), (vec!["A4".to_string()], MEDIUM, 5));
        assert!(f.fix.as_deref().unwrap().contains("rapp share 3000 --allow 90b4b70c"), "{:?}", f.fix);
        assert_eq!(f.scope.as_deref(), Some("3000"));
        assert!(local(&[refused(T0, "no such port")], T0 - 3600, "x").findings.is_empty());
        // The next day is another one.
        let two_days = [refused(T0, "not allowed"), refused(T0 + 86_400, "not allowed")];
        assert_eq!(local(&two_days, T0 - 3600, "x").findings.len(), 2);
    }

    #[test]
    fn counts_group_by_hour_peer_range_and_tier() {
        let req = |t: u64, peer: &str, op: &str, tier: Tier| {
            ev(t, "request", |e| {
                e.peer = Some(peer.into());
                e.op = Some(op.into());
                e.tier = Some(tier);
            })
        };
        let events = [
            req(T0 + 10, "27.38.1.2:5000", "open_term", Tier::Term),
            req(T0 + 3000, "27.38.9.9:6000", "term_cmd", Tier::Term),
            req(T0 + 3100, "27.38.9.9:6000", "logs", Tier::Files),
            req(T0 + 3700, "27.38.9.9:6000", "open_term", Tier::Term),
            bad(T0 + 20),
            req(T0 - 7200, "27.38.9.9:6000", "open_term", Tier::Term),
        ];
        let l = local(&events, T0 - 3600, "x");
        let hour = time::format(T0);
        let term: Vec<&Count> = l.counts.iter().filter(|c| c.kind == "term").collect();
        assert_eq!(term.len(), 2, "{:#?}", l.counts);
        assert_eq!((term[0].hour.as_str(), term[0].ip2.as_str(), term[0].fp8.as_str(), term[0].n), (hour.as_str(), "27.38.x.x", FP8, 2));
        assert_eq!(term[1].hour, time::format(T0 + 3600));
        let logs: Vec<&Count> = l.counts.iter().filter(|c| c.kind == "logs").collect();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].n, 1);
        let trust: Vec<&Count> = l.counts.iter().filter(|c| c.kind == "trust").collect();
        assert_eq!((trust.len(), trust[0].result.as_str()), (1, "refused:bad password"));
        assert_eq!(term[0].name.as_deref(), Some("iPhoneDuo"));
        // No fingerprint, no address: blank, not made up.
        let mut bare = Event::new(&time::format(T0), "share");
        bare.port = Some(8080);
        let l = local(&[bare], T0 - 3600, "x");
        assert_eq!((l.counts[0].fp8.as_str(), l.counts[0].ip2.as_str(), l.counts[0].kind.as_str()), ("", "", "share"));
        let json = serde_json::to_value(&l).unwrap();
        assert!(json["findings"].is_array() && json["counts"].is_array() && json["coverage"].is_array(), "{json}");
    }

    #[test]
    fn names_are_cut_to_64() {
        let long = "忽".repeat(200);
        let events = [bad(T0), bad(T0 + 1), {
            let mut e = bad(T0 + 2);
            e.name = Some(long.clone());
            e
        }];
        let l = local(&events, T0 - 3600, "x");
        assert_eq!(l.counts[0].name.as_ref().unwrap().chars().count(), 64);
        assert_eq!(l.findings[0].subject.name.as_ref().unwrap().chars().count(), 64);
    }
}
