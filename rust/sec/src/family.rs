//! The family's rules (spec §4.1 L6 L8, §4.2 A1 A2 A7): every computer's hourly counts (`Local`), the relay's digest
//! and the baseline. L6 is of an address range; the rest are of a device, merged into one finding per device and UTC
//! day (§4.4). Until the baseline has learned 14 days, L8, A1 and A2 are only 低 and say 「还在熟悉」.
//!
//! Run it before the same counts are learned: what the baseline already has is not new.

use crate::baseline::{tier_named, went_through, Baseline, Seen};
use crate::digest::{ip2, Digest};
use crate::event::Tier;
use crate::finding::{finding_id, rank, Evidence, Finding, From, Subject, HIGH, LOW, MEDIUM};
use crate::local::{Count, Local};
use crate::rules::{scan, Known};
use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// L6: refusals of one range in one hour; this many or more is 中, as is reaching this many computers.
pub const L6_TIMES: u64 = 3;
pub const L6_MANY: u64 = 10;
pub const L6_DEVICES: usize = 3;
/// A7: logs of this many computers read in one hour.
pub const A7_DEVICES: usize = 3;
/// The hint of a baseline rule before the baseline has learned enough.
pub const LEARNING: &str = "还在熟悉";
const DAY: u64 = 86_400;
/// L6 counts these; `timeout` and `tls handshake eof` are the network's noise.
const L6_REFUSED: [&str; 4] = ["refused:not trusted", "refused:host key mismatch", "refused:password required", "refused:bad password"];
/// A `trust` that went through. The service writes `known` (a device it knew) and `logged_in`; `guest` is not paired.
const PAIRED: [&str; 5] = ["known", "logged_in", "ok", "paired", "trusted"];
/// A1 looks at these: a session, a port opened, files read or written.
const VISITS: [&str; 4] = ["session_start", "forward_open", "files", "logs"];

/// The owner's quiet hours (local time of the computer that sums up), from `from_h` up to `to_h`: what A1 goes by
/// before the baseline knows a device's hours.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quiet {
    pub from_h: u8,
    pub to_h: u8,
}

impl Default for Quiet {
    fn default() -> Self {
        Quiet { from_h: 1, to_h: 6 }
    }
}

impl Quiet {
    pub fn contains(&self, hour: u8) -> bool {
        if self.from_h <= self.to_h {
            hour >= self.from_h && hour < self.to_h
        } else {
            hour >= self.from_h || hour < self.to_h
        }
    }
}

/// One count, with the computer it came from and its time.
struct Row<'a> {
    dev: &'a str,
    t: u64,
    c: &'a Count,
}

fn fp8(fp: &str) -> String {
    fp.chars().take(8).collect()
}

/// Where a count came from, for the evidence.
fn source_of(dev: &str) -> String {
    if dev.is_empty() { "本机".into() } else { dev.into() }
}

/// Of L6: the hours over the threshold of one range and day, each with its level.
type Hours<'a, 'b> = BTreeMap<(&'a str, String), Vec<(&'static str, Vec<&'b Row<'a>>)>>;

/// Of L8: by new range, how many, since when, the whole address the relay saw, and how many from where.
type Ranges = BTreeMap<String, (u64, u64, Option<String>, BTreeMap<String, u64>)>;

/// What one rule found of one device on one day.
struct Part {
    rule: &'static str,
    level: &'static str,
    count: u64,
    first: u64,
    last: u64,
    scope: Option<String>,
    from: Option<From>,
    title: String,
    fix: String,
    actions: &'static [&'static str],
    sources: BTreeMap<String, u64>,
    /// `count` by hour.
    hours: BTreeMap<u64, u64>,
}

impl Part {
    fn new(rule: &'static str, level: &'static str) -> Part {
        Part {
            rule,
            level,
            count: 0,
            first: u64::MAX,
            last: 0,
            scope: None,
            from: None,
            title: String::new(),
            fix: String::new(),
            actions: &["正常", "30 天别报"],
            sources: BTreeMap::new(),
            hours: BTreeMap::new(),
        }
    }

    fn add(&mut self, t: u64, n: u64, source: String) {
        self.count = self.count.saturating_add(n);
        self.first = self.first.min(t);
        self.last = self.last.max(t);
        let s = self.sources.entry(source).or_default();
        *s = s.saturating_add(n);
        let h = self.hours.entry(t - t % 3600).or_default();
        *h = h.saturating_add(n);
    }
}

/// The findings of the family's counts `locals` (each with its `device`) and the relay's `d`, against `base`.
/// `tz_min`: the local time's offset east of UTC of the computer that sums up.
pub fn family(locals: &[Local], d: Option<&Digest>, base: &Baseline, now: u64, tz_min: i32, quiet: Quiet) -> Vec<Finding> {
    let mut rows: Vec<Row> = locals
        .iter()
        .flat_map(|l| {
            let dev = l.device.as_deref().unwrap_or_default();
            l.counts.iter().filter_map(move |c| Some(Row { dev, t: time::parse(&c.hour)?, c }))
        })
        .collect();
    rows.sort_by_key(|r| r.t);
    let mut out = l6(&rows, d);
    out.extend(devices(&rows, d, base, now, tz_min, quiet));
    out.sort_by(|a, b| rank(&b.level).cmp(&rank(&a.level)).then(a.first.cmp(&b.first)).then(a.id.cmp(&b.id)));
    out
}

/// L6: a range refused again and again, by devices that did not pair within a day.
fn l6(rows: &[Row], d: Option<&Digest>) -> Vec<Finding> {
    let enrolled: BTreeSet<String> = d.map(|d| d.enrolls.iter().filter(|e| e.result == "ok").map(|e| fp8(&e.fp)).collect()).unwrap_or_default();
    let ok_at: Vec<(&str, u64)> = rows
        .iter()
        .filter(|r| r.c.kind == "trust" && PAIRED.contains(&r.c.result.as_str()) && !r.c.fp8.is_empty())
        .map(|r| (r.c.fp8.as_str(), r.t))
        .collect();
    let paired = |f: &str, t: u64| !f.is_empty() && (enrolled.contains(f) || ok_at.iter().any(|(o, at)| *o == f && at.abs_diff(t) <= DAY));
    let mut hours: BTreeMap<(&str, u64), Vec<&Row>> = BTreeMap::new();
    for r in rows {
        if r.c.kind == "trust" && L6_REFUSED.contains(&r.c.result.as_str()) && !r.c.ip2.is_empty() && !paired(&r.c.fp8, r.t) {
            hours.entry((r.c.ip2.as_str(), r.t)).or_default().push(r);
        }
    }
    // The hours over the threshold, by range and day.
    let mut days: Hours = BTreeMap::new();
    for ((range, t), list) in hours {
        let n = list.iter().fold(0u64, |a, r| a.saturating_add(r.c.n));
        if n < L6_TIMES {
            continue;
        }
        let devs: BTreeSet<&str> = list.iter().map(|r| r.dev).collect();
        let level = if n >= L6_MANY || devs.len() >= L6_DEVICES { MEDIUM } else { LOW };
        days.entry((range, time::day(t))).or_default().push((level, list));
    }
    let mut out = Vec::new();
    for ((range, day), hs) in days {
        let level = hs.iter().map(|(l, _)| *l).max_by_key(|l| rank(l)).unwrap_or(LOW);
        let mut p = Part::new("L6", level);
        let mut devs = BTreeSet::new();
        let mut fps = BTreeSet::new();
        let mut name = None;
        for r in hs.iter().flat_map(|(_, l)| l) {
            p.add(r.t, r.c.n, source_of(r.dev));
            devs.insert(r.dev);
            if !r.c.fp8.is_empty() {
                fps.insert(r.c.fp8.as_str());
            }
            if r.c.name.is_some() {
                name = r.c.name.clone();
            }
        }
        let one = (fps.len() == 1).then(|| fps.iter().next().map(|f| f.to_string())).flatten();
        let subject = Subject { name: one.as_ref().and(name), fp8: one, ..Subject::default() };
        p.title = if devs.len() >= L6_DEVICES {
            format!("有设备从 {range} 来连 {} 台电脑，被拒了 {} 次", devs.len(), p.count)
        } else {
            format!("有设备从 {range} 来连，被拒了 {} 次", p.count)
        };
        p.fix = "是你自己的新设备，配对以后就不报了；不是的话它连不进来，留意就好".into();
        p.scope = Some(range.to_string());
        p.from = Some(From { ip: range.to_string(), ip2: range.to_string() });
        out.push(finding(range, &day, vec![p], subject, None));
    }
    out
}

/// What a tier's first time reads as: 「第一次开终端」.
fn act_of(t: Tier) -> &'static str {
    match t {
        Tier::List => "看列表",
        Tier::Term => "开终端",
        Tier::Screen => "看桌面",
        Tier::Forward => "转发端口",
        Tier::Files => "读写文件",
        Tier::Settings => "改设置",
    }
}

fn revoke_line(fp8: &str) -> String {
    format!("吊销这台：{}", crate::rules::revoke_line(fp8))
}

/// L8, A1, A2 and A7, one finding per device and day.
fn devices(rows: &[Row], d: Option<&Digest>, base: &Baseline, now: u64, tz_min: i32, quiet: Quiet) -> Vec<Finding> {
    // A3 of the relay's rules (L8 with it is 高).
    let a3: BTreeSet<String> = d
        .map(|d| scan(d, &Known::default(), "").findings.into_iter().filter(|f| f.rule.iter().any(|r| r == "A3")).filter_map(|f| f.subject.fp8).collect())
        .unwrap_or_default();
    // The relay's connections by device and day: range → (time, whole address).
    let mut relay: BTreeMap<(String, String), BTreeMap<String, (u64, String)>> = BTreeMap::new();
    for g in d.map(|d| d.groups.as_slice()).unwrap_or_default() {
        let (f, Some(t)) = (fp8(&g.fp), time::parse(&g.t)) else { continue };
        if f.is_empty() || g.ip.is_empty() {
            continue;
        }
        relay.entry((f, time::day(t))).or_default().entry(ip2(&g.ip)).or_insert((t, g.ip.clone()));
    }
    let mut by: BTreeMap<(String, String), Vec<&Row>> = BTreeMap::new();
    for r in rows.iter().filter(|r| !r.c.fp8.is_empty()) {
        by.entry((r.c.fp8.clone(), time::day(r.t))).or_default().push(r);
    }
    let keys: BTreeSet<(String, String)> = by.keys().chain(relay.keys()).cloned().collect();
    let empty = Vec::new();
    let mut out = Vec::new();
    for key in keys {
        let (f, day) = (&key.0, &key.1);
        let rows = by.get(&key).unwrap_or(&empty);
        let seen = base.devices.get(f);
        let learned = base.learned(f, now);

        // L8: a range this device was not seen from (only of a device the baseline knows).
        let mut ranges: Ranges = BTreeMap::new();
        if let Some(s) = seen {
            for r in rows.iter().filter(|r| !r.c.ip2.is_empty() && !s.ip2.contains(&r.c.ip2)) {
                let e = ranges.entry(r.c.ip2.clone()).or_insert((0, r.t, None, BTreeMap::new()));
                e.0 = e.0.saturating_add(r.c.n);
                *e.3.entry(source_of(r.dev)).or_default() += r.c.n;
            }
            for (range, (t, ip)) in relay.get(&key).into_iter().flatten().filter(|(range, _)| !s.ip2.contains(*range)) {
                let e = ranges.entry(range.clone()).or_insert((0, *t, None, BTreeMap::new()));
                e.0 = e.0.max(1);
                e.1 = e.1.min(*t);
                e.2 = Some(ip.clone());
                e.3.entry("中继".into()).or_insert(1);
            }
        }
        // A2: a tier it has not used (listing is not one to learn).
        let tiers_seen = seen.map(|s| &s.tiers);
        let new_tier: Vec<(&Row, Tier)> = rows
            .iter()
            .filter(|r| went_through(r.c))
            .filter_map(|r| Some((*r, tier_named(&r.c.kind)?)))
            .filter(|(_, t)| *t != Tier::List && !tiers_seen.is_some_and(|s| s.contains(t)))
            .collect();
        // A1: a visit in the quiet hours; once learned, only at one of them it is not seen at.
        let night = |t: u64| -> bool {
            let wh = time::week_hour(t, tz_min);
            quiet.contains(wh % 24) && !(learned && seen.is_some_and(|s| s.hours.contains(&wh)))
        };
        let visits: Vec<&Row> = rows.iter().copied().filter(|r| VISITS.contains(&r.c.kind.as_str()) && went_through(r.c) && night(r.t)).collect();
        // A7: logs of 3 computers or more within an hour.
        let mut logs: BTreeMap<u64, Vec<&Row>> = BTreeMap::new();
        for r in rows.iter().filter(|r| r.c.kind == "logs" && went_through(r.c)) {
            logs.entry(r.t).or_default().push(r);
        }
        let logs: Vec<Vec<&Row>> = logs.into_values().filter(|l| l.iter().map(|r| r.dev).collect::<BTreeSet<_>>().len() >= A7_DEVICES).collect();

        let (l8, a2) = (!ranges.is_empty(), !new_tier.is_empty());
        let a3 = a3.contains(f);
        let s = Subject {
            name: rows.iter().rev().find_map(|r| r.c.name.clone()),
            fp8: Some(f.clone()),
            mine: seen.is_some_and(|s: &Seen| s.mine),
            ..Subject::default()
        };
        let who = s.who();
        let mut parts = Vec::new();
        if l8 {
            let level = if !learned { LOW } else if a2 || a3 { HIGH } else { LOW };
            let mut p = Part::new("L8", level);
            for (n, t, _, sources) in ranges.values() {
                p.count = p.count.saturating_add(*n);
                p.first = p.first.min(*t);
                p.last = p.last.max(*t);
                for (src, m) in sources {
                    *p.sources.entry(src.clone()).or_default() += m;
                }
            }
            for r in rows.iter().filter(|r| ranges.contains_key(&r.c.ip2)) {
                p.last = p.last.max(r.t);
                let h = p.hours.entry(r.t - r.t % 3600).or_default();
                *h = h.saturating_add(r.c.n);
            }
            // A range only the relay saw counts once, at its hour.
            for (range, (_, t, _, _)) in &ranges {
                if !rows.iter().any(|r| r.c.ip2 == *range) {
                    *p.hours.entry(t - t % 3600).or_default() += 1;
                }
            }
            let (range, (_, _, ip, _)) = ranges.iter().max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(b.0.cmp(a.0))).expect("not empty");
            p.title = format!("{who} 从一个没见过的地方来连（{range}）");
            p.fix = format!("是你换了网络（4G、出差、换了宽带）就点「正常」；不是你，就换一个设备密码，再{}", revoke_line(f));
            p.actions = &["正常", "30 天别报", "吊销这台"];
            p.scope = Some(range.clone());
            p.from = Some(From { ip: ip.clone().unwrap_or_else(|| range.clone()), ip2: range.clone() });
            parts.push(p);
        }
        if a2 {
            let level = if !learned { LOW } else if l8 { HIGH } else { MEDIUM };
            let mut p = Part::new("A2", level);
            for (r, _) in &new_tier {
                p.add(r.t, r.c.n, source_of(r.dev));
            }
            let tier = new_tier.iter().map(|(_, t)| *t).max().expect("not empty");
            let act = act_of(tier);
            p.title = format!("{who} 第一次{act}");
            p.fix = format!("是你开始用它{act}，就点「正常」；不是你，就{}", revoke_line(f));
            p.actions = &["正常", "30 天别报", "吊销这台"];
            p.scope = Some(tier.name().into());
            parts.push(p);
        }
        if !visits.is_empty() {
            let level = if !learned { LOW } else if l8 { MEDIUM } else { LOW };
            let mut p = Part::new("A1", level);
            for r in &visits {
                p.add(r.t, r.c.n, source_of(r.dev));
            }
            let hour = time::week_hour(p.first, tz_min) % 24;
            p.title = format!("{who} 在 {hour:02}:00 来访，平时这个时候没有动静");
            p.fix = "是你自己，或者 Host 的定时任务，就点「正常」；不是的话，看看这台设备在谁手里".into();
            parts.push(p);
        }
        if !logs.is_empty() {
            let mut p = Part::new("A7", MEDIUM);
            let mut most = 0;
            for hour in &logs {
                most = most.max(hour.iter().map(|r| r.dev).collect::<BTreeSet<_>>().len());
                for r in hour {
                    p.add(r.t, r.c.n, source_of(r.dev));
                }
            }
            p.title = format!("{who} 在 1 小时里读了 {most} 台电脑的日志");
            p.fix = "是你在 rApp 里看日志，或者 Host 在查问题，就不用管".into();
            parts.push(p);
        }
        if parts.is_empty() {
            continue;
        }
        let hint = (!learned).then_some(LEARNING);
        out.push(finding(f, day, parts, s, hint));
    }
    out
}

/// One finding of the parts of one subject (`key`: its fp8 or range) on `day`: led by the worst part, of two as
/// bad the one whose id is smaller (§4.4).
fn finding(key: &str, day: &str, parts: Vec<Part>, subject: Subject, learning: Option<&str>) -> Finding {
    let id_of = |p: &Part| finding_id(p.rule, key, day);
    let lead = parts
        .iter()
        .max_by(|a, b| rank(a.level).cmp(&rank(b.level)).then_with(|| id_of(b).cmp(&id_of(a))))
        .expect("not empty");
    let rules: BTreeSet<&str> = parts.iter().map(|p| p.rule).collect();
    let first = parts.iter().map(|p| p.first).min().unwrap_or(0);
    let last = parts.iter().map(|p| p.last).max().unwrap_or(first).max(first);
    let mut sources: BTreeMap<&str, u64> = BTreeMap::new();
    for p in &parts {
        for (s, n) in &p.sources {
            let e = sources.entry(s.as_str()).or_default();
            *e = e.saturating_add(*n);
        }
    }
    let baseline_rule = matches!(lead.rule, "L8" | "A1" | "A2");
    let scopes = parts.iter().filter_map(|p| Some((p.rule.to_string(), p.scope.clone()?))).collect();
    let segs = crate::finding::segs_of(parts.iter().flat_map(|p| p.hours.keys().copied()));
    let by_hour = crate::finding::by_hour(lead.hours.iter().map(|(h, n)| (*h, *n)));
    Finding {
        id: id_of(lead),
        rule: rules.iter().map(|r| r.to_string()).collect(),
        level: lead.level.into(),
        title: lead.title.clone(),
        hint: learning.filter(|_| baseline_rule).map(String::from),
        subject,
        from: lead.from.clone().or_else(|| parts.iter().find_map(|p| p.from.clone())),
        target: None,
        count: lead.count,
        first: time::format(first),
        last: time::format(last),
        effect: None,
        evidence: sources.into_iter().map(|(s, n)| Evidence { source: s.into(), date: day.into(), n }).collect(),
        fix: Some(lead.fix.clone()),
        actions: lead.actions.iter().map(|a| a.to_string()).collect(),
        state: "新".into(),
        scope: lead.scope.clone(),
        note: None,
        segs,
        quiet_until: None,
        scopes,
        by_hour,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_hours_wrap_midnight() {
        let q = Quiet::default();
        assert!(!q.contains(0) && q.contains(1) && q.contains(5) && !q.contains(6));
        let late = Quiet { from_h: 23, to_h: 6 };
        assert!(late.contains(23) && late.contains(0) && late.contains(5) && !late.contains(6) && !late.contains(22));
    }
}
