//! The book of findings (spec §4.4), kept on the computer that sums up (`<RAPP_HOME>/local/sec/findings.jsonl`, one
//! finding a line, 90 days): what each scan finds is merged into it by the fixed id, so scans every 15 minutes over
//! windows that overlap neither count a thing twice nor bring it up as new again.

use crate::finding::{rank, Finding, HIGH, LOW, MEDIUM};
use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub use crate::finding::daily_line;

/// A finding seen again within this long of its last time is the same one, even past midnight (its id then names
/// the day before); seen again later than this, it is a new part of the day.
pub const SAME_GAP: u64 = 2 * 3600;
/// Findings are kept this many days after they were last seen.
pub const KEEP_DAYS: u64 = 90;
/// 「30 天别报」.
pub const QUIET_SECS: u64 = 30 * 86_400;
/// A 低 seen in this many parts of a day is 中.
pub const LOW_SEGS: u32 = 3;
const DAY: u64 = 86_400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Book {
    pub findings: Vec<Finding>,
}

/// What a merge changed: ids the book did not have, and ids that got worse.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Merged {
    pub new: Vec<String>,
    pub raised: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Counts {
    pub high: u32,
    pub medium: u32,
    pub low: u32,
}

impl Counts {
    fn add(&mut self, level: &str) {
        match level {
            HIGH => self.high += 1,
            MEDIUM => self.medium += 1,
            LOW => self.low += 1,
            _ => {}
        }
    }
}

fn secs(s: &str) -> u64 {
    time::parse(s).unwrap_or(0)
}

/// Who a finding is about, as the book matches findings whose id differs: of a device its fp8, else the address
/// range it came from.
fn subject_of(f: &Finding) -> Option<(bool, &str)> {
    match (f.subject.fp8.as_deref(), f.from.as_ref()) {
        (Some(fp8), _) if !fp8.is_empty() => Some((true, fp8)),
        (_, Some(from)) if !from.ip2.is_empty() => Some((false, from.ip2.as_str())),
        _ => None,
    }
}

/// The parts of a day the hours of `by_hour` fall in.
fn hour_segs(f: &Finding) -> u32 {
    crate::finding::segs_of(f.by_hour.keys().filter_map(|h| time::parse(h)))
}

impl Book {
    /// The book of `findings.jsonl`; lines that are not a finding are skipped.
    pub fn parse(text: &str) -> Book {
        Book { findings: text.lines().filter_map(|l| serde_json::from_str::<Finding>(l.trim()).ok()).collect() }
    }

    /// `findings.jsonl`: one finding a line.
    pub fn text(&self) -> String {
        self.findings.iter().filter_map(|f| serde_json::to_string(f).ok()).map(|l| l + "\n").collect()
    }

    /// Merges what a scan found. The same id is the same finding; so is one of the same subject (fp8, or the range
    /// of a finding without a device) with a rule in common, seen the same UTC day or within `SAME_GAP` of it (its id
    /// differs when another rule leads it now, or it names the day before): of several such, the one whose id is
    /// smaller (§4.4). It stays under its first id: hour by hour (`by_hour`) its count does not grow by what an
    /// overlapping window saw again, nor lose what an earlier window saw; it is as bad as the worse of the two; it
    /// comes back as 新 when the owner had said 正常 or handled it and it got worse. A 低 seen in 3 parts of a day is 中.
    pub fn merge(&mut self, found: Vec<Finding>, now: u64) -> Merged {
        let mut m = Merged::default();
        for f in found {
            let (nf, nl) = (secs(&f.first), secs(&f.last));
            let at = self.findings.iter().rposition(|o| o.id == f.id).or_else(|| {
                let who = subject_of(&f)?;
                let day = time::day(nf);
                self.findings
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| {
                        let (of, ol) = (secs(&o.first), secs(&o.last));
                        let near = time::day(of) == day || (nf < ol.saturating_add(SAME_GAP) && nl.saturating_add(SAME_GAP) > of);
                        near && subject_of(o) == Some(who) && o.rule.iter().any(|r| f.rule.contains(r))
                    })
                    .min_by(|a, b| a.1.id.cmp(&b.1.id))
                    .map(|(i, _)| i)
            });
            let Some(i) = at else {
                let mut f = f;
                f.segs = f.segs.max(hour_segs(&f)).max(1);
                let id = f.id.clone();
                self.findings.push(f);
                let o = self.findings.last_mut().expect("just pushed");
                if low_to_medium(o) && !m.raised.contains(&id) {
                    m.raised.push(id.clone());
                }
                if !m.new.contains(&id) {
                    m.new.push(id);
                }
                continue;
            };
            let o = &mut self.findings[i];
            let (of, ol) = (secs(&o.first), secs(&o.last));
            let overlap = nf <= ol;
            if !o.by_hour.is_empty() && !f.by_hour.is_empty() {
                // Hour by hour, the most any window saw of it; the parts of the day are those of the hours together.
                for (h, n) in &f.by_hour {
                    let e = o.by_hour.entry(h.clone()).or_default();
                    *e = (*e).max(*n);
                }
                o.count = o.by_hour.values().fold(0u64, |a, n| a.saturating_add(*n));
                o.segs = o.segs.max(f.segs).max(hour_segs(o)).max(1);
            } else {
                // Of a finding without hours: a window that overlaps saw it again; one 2 hours after is a new part.
                o.by_hour.clear();
                o.count = if overlap { o.count.max(f.count) } else { o.count.saturating_add(f.count) };
                o.segs = if !overlap && nf > ol.saturating_add(SAME_GAP) { o.segs.max(1).saturating_add(f.segs.max(1)) } else { o.segs.max(f.segs).max(1) };
            }
            if nf < of {
                o.first = f.first.clone();
            }
            if nl > ol {
                o.last = f.last.clone();
            }
            let rules: BTreeSet<String> = o.rule.drain(..).chain(f.rule.iter().cloned()).collect();
            o.rule = rules.into_iter().collect();
            for (rule, scope) in &f.scopes {
                o.scopes.entry(rule.clone()).or_insert_with(|| scope.clone());
            }
            for e in f.evidence {
                match o.evidence.iter_mut().find(|x| x.source == e.source && x.date == e.date) {
                    Some(x) => x.n = if overlap { x.n.max(e.n) } else { x.n.saturating_add(e.n) },
                    None => o.evidence.push(e),
                }
            }
            let s = &mut o.subject;
            s.id = s.id.take().or(f.subject.id);
            s.name = s.name.take().or(f.subject.name);
            s.fp8 = s.fp8.take().or(f.subject.fp8);
            s.fp = s.fp.take().or(f.subject.fp);
            s.mine |= f.subject.mine;
            let mut raised = false;
            if rank(&f.level) > rank(&o.level) {
                o.level = f.level;
                o.title = f.title;
                o.hint = f.hint;
                o.fix = f.fix;
                o.actions = f.actions;
                o.from = f.from.or(o.from.take());
                o.effect = f.effect.or(o.effect.take());
                o.scope = o.scope.take().or(f.scope);
                raised = true;
            }
            raised |= low_to_medium(o);
            if raised {
                if matches!(o.state.as_str(), "正常" | "已处理") {
                    o.state = "新".into();
                }
                if !m.raised.contains(&o.id) {
                    m.raised.push(o.id.clone());
                }
            }
        }
        // 「30 天别报」 that ran out.
        for f in &mut self.findings {
            if f.quiet_until.as_deref().and_then(time::parse).is_some_and(|t| t <= now) {
                f.quiet_until = None;
            }
        }
        m
    }

    pub fn get(&self, id: &str) -> Option<&Finding> {
        self.findings.iter().find(|f| f.id == id)
    }

    /// `新`, `已看`, `正常` or `已处理`.
    pub fn set_state(&mut self, id: &str, state: &str) -> Option<&Finding> {
        let f = self.findings.iter_mut().find(|f| f.id == id)?;
        f.state = state.into();
        Some(f)
    }

    /// 「30 天别报」: still kept, not reminded until then.
    pub fn quiet(&mut self, id: &str, now: u64) -> Option<&Finding> {
        let f = self.findings.iter_mut().find(|f| f.id == id)?;
        f.quiet_until = Some(time::format(now.saturating_add(QUIET_SECS)));
        Some(f)
    }

    /// The findings seen between `day_start` and `day_end` (the morning report's 「昨天」), by level.
    pub fn counts_on(&self, day_start: u64, day_end: u64) -> Counts {
        let mut c = Counts::default();
        for f in self.findings.iter().filter(|f| secs(&f.first) < day_end && secs(&f.last) >= day_start) {
            c.add(&f.level);
        }
        c
    }

    /// The findings the owner has not said 正常 of or handled, by level.
    pub fn open(&self) -> Counts {
        let mut c = Counts::default();
        for f in self.findings.iter().filter(|f| !matches!(f.state.as_str(), "正常" | "已处理")) {
            c.add(&f.level);
        }
        c
    }

    /// Drops what was last seen more than 90 days ago.
    pub fn prune(&mut self, now: u64) {
        let keep = now.saturating_sub(KEEP_DAYS * DAY);
        self.findings.retain(|f| secs(&f.last) >= keep);
    }
}

/// 低 in 3 parts of a day is 中 (§4).
fn low_to_medium(f: &mut Finding) -> bool {
    if f.level == LOW && f.segs >= LOW_SEGS {
        f.level = MEDIUM.into();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::{by_hour, finding_id, Evidence, Subject, HIGH, LOW, MEDIUM};

    const FP8: &str = "90b4b70c";
    const D1: u64 = 1_798_588_800; // 2026-12-30T00:00:00Z
    const H: u64 = 3600;

    /// A finding of rule `rule` of the phone, seen from `first` to `last` (all of `count` in the first one's hour),
    /// with the id of its first day.
    fn f(rule: &str, level: &str, first: u64, last: u64, count: u64) -> Finding {
        Finding {
            id: finding_id(rule, FP8, &time::day(first)),
            rule: vec![rule.into()],
            level: level.into(),
            title: format!("{rule} {level}"),
            hint: None,
            subject: Subject { fp8: Some(FP8.into()), ..Subject::default() },
            from: None,
            target: None,
            count,
            first: time::format(first),
            last: time::format(last),
            effect: None,
            evidence: vec![Evidence { source: "本机".into(), date: time::day(first), n: count }],
            fix: None,
            actions: vec!["正常".into(), "30 天别报".into()],
            state: "新".into(),
            scope: None,
            note: None,
            segs: 0,
            quiet_until: None,
            scopes: Default::default(),
            by_hour: by_hour([(first, count)]),
        }
    }

    /// Of a scan whose window saw `hours` (hour offsets from D1, one each).
    fn seen(rule: &str, level: &str, hours: &[u64]) -> Finding {
        let mut x = f(rule, level, D1 + hours[0] * H, D1 + hours[hours.len() - 1] * H, hours.len() as u64);
        x.by_hour = by_hour(hours.iter().map(|h| (D1 + h * H, 1)));
        x.segs = crate::finding::segs_of(hours.iter().map(|h| D1 + h * H));
        x
    }

    #[test]
    fn sliding_windows_keep_old_hours_and_add_new_ones() {
        let mut b = Book::default();
        let mut one = f("L7", MEDIUM, D1 + H, D1 + 2 * H, 5);
        one.by_hour = by_hour([(D1 + H, 3), (D1 + 2 * H, 2)]);
        b.merge(vec![one], D1 + 2 * H);
        // The next window starts in hour 2 and sees hour 3 too.
        let mut two = f("L7", MEDIUM, D1 + 2 * H, D1 + 3 * H, 6);
        two.by_hour = by_hour([(D1 + 2 * H, 2), (D1 + 3 * H, 4)]);
        b.merge(vec![two], D1 + 3 * H);
        assert_eq!(b.findings.len(), 1);
        assert_eq!(b.findings[0].count, 9, "{:?}", b.findings[0].by_hour);
        assert_eq!(b.findings[0].by_hour.len(), 3);
        // A window that saw only part of an hour does not take away what an earlier one saw of it.
        let mut part = f("L7", MEDIUM, D1 + H, D1 + H, 1);
        part.by_hour = by_hour([(D1 + H, 1)]);
        b.merge(vec![part], D1 + 3 * H);
        assert_eq!(b.findings[0].count, 9);
    }

    #[test]
    fn another_rule_leading_later_that_day_is_the_same_one() {
        let mut b = Book::default();
        let low = f("L8", LOW, D1 + H, D1 + H, 1);
        b.merge(vec![low.clone()], D1 + H);
        // Five hours later A2 comes with it and leads: another id, the same device and day, L8 in common.
        let mut worse = f("A2", HIGH, D1 + 6 * H, D1 + 6 * H, 2);
        worse.rule.push("L8".into());
        assert_ne!(worse.id, low.id);
        let m = b.merge(vec![worse], D1 + 6 * H);
        assert!(m.new.is_empty(), "{m:?}");
        assert_eq!(m.raised, vec![low.id.clone()]);
        assert_eq!(b.findings.len(), 1);
        assert_eq!((b.findings[0].id.as_str(), b.findings[0].level.as_str()), (low.id.as_str(), HIGH));
        // The next day is another one.
        let m = b.merge(vec![f("L8", LOW, D1 + 30 * H, D1 + 30 * H, 1)], D1 + 30 * H);
        assert_eq!(m.new.len(), 1);
        // Of two it could be, the one whose id is smaller.
        let mut b = Book::default();
        let (l8, a2) = (f("L8", LOW, D1 + H, D1 + H, 1), f("A2", MEDIUM, D1 + 2 * H, D1 + 2 * H, 1));
        b.merge(vec![l8.clone(), a2.clone()], D1 + 2 * H);
        assert_eq!(b.findings.len(), 2);
        let mut both = f("A1", MEDIUM, D1 + 8 * H, D1 + 8 * H, 1);
        both.rule = vec!["A2".into(), "L8".into()];
        b.merge(vec![both], D1 + 8 * H);
        assert_eq!(b.findings.len(), 2);
        let smaller = l8.id.clone().min(a2.id.clone());
        assert_eq!(b.get(&smaller).map(|x| x.rule.len()), Some(2), "{:#?}", b.findings);
    }

    #[test]
    fn overlapping_scans_do_not_double_count() {
        let mut b = Book::default();
        let one = f("L7", MEDIUM, D1 + H, D1 + 3 * H, 5);
        let m = b.merge(vec![one.clone()], D1 + 3 * H);
        assert_eq!((m.new, m.raised.len()), (vec![one.id.clone()], 0));
        let m = b.merge(vec![one.clone()], D1 + 3 * H + 900);
        assert!(m.new.is_empty() && m.raised.is_empty(), "{m:?}");
        assert_eq!(b.findings.len(), 1);
        assert_eq!((b.findings[0].count, b.findings[0].segs), (5, 1));
        assert_eq!(b.findings[0].evidence[0].n, 5);
        // The next scan's window still holds the first ones, and two more.
        b.merge(vec![f("L7", MEDIUM, D1 + H, D1 + 3 * H + 600, 7)], D1 + 4 * H);
        assert_eq!((b.findings[0].count, b.findings[0].last.as_str()), (7, time::format(D1 + 3 * H + 600).as_str()));
        assert_eq!(b.findings[0].evidence.len(), 1);
        assert_eq!(b.findings[0].evidence[0].n, 7);
    }

    #[test]
    fn across_midnight_within_two_hours_is_one() {
        let mut b = Book::default();
        let late = f("L8", LOW, D1 - 30 * 60, D1 - 30 * 60, 1); // 2026-12-29T23:30
        let early = f("L8", LOW, D1 + 40 * 60, D1 + 40 * 60, 2); // 2026-12-30T00:40
        assert_ne!(late.id, early.id);
        b.merge(vec![late.clone()], D1);
        let m = b.merge(vec![early], D1 + H);
        assert!(m.new.is_empty(), "{m:?}");
        assert_eq!(b.findings.len(), 1);
        let one = &b.findings[0];
        assert_eq!(one.id, late.id);
        assert_eq!((one.count, one.first.as_str(), one.last.as_str()), (3, late.first.as_str(), time::format(D1 + 40 * 60).as_str()));
        assert!(b.get(&late.id).is_some());
        // Another rule of the same device is another finding.
        let m = b.merge(vec![f("A2", MEDIUM, D1 + 50 * 60, D1 + 50 * 60, 1)], D1 + H);
        assert_eq!(m.new.len(), 1);
    }

    #[test]
    fn three_hours_apart_is_a_new_one() {
        let mut b = Book::default();
        let late = f("L8", LOW, D1 - 30 * 60, D1 - 30 * 60, 1);
        let next = f("L8", LOW, D1 + 2 * H + 40 * 60, D1 + 2 * H + 40 * 60, 1);
        b.merge(vec![late], D1);
        let m = b.merge(vec![next.clone()], D1 + 3 * H);
        assert_eq!(m.new, vec![next.id]);
        assert_eq!(b.findings.len(), 2);
    }

    #[test]
    fn low_three_segments_a_day_is_medium() {
        // Scans that each see only what is new.
        let mut b = Book::default();
        b.merge(vec![f("L8", LOW, D1 + H, D1 + H, 1)], D1 + H);
        b.merge(vec![f("L8", LOW, D1 + 4 * H, D1 + 4 * H, 1)], D1 + 4 * H);
        assert_eq!((b.findings[0].segs, b.findings[0].level.as_str(), b.findings[0].count), (2, LOW, 2));
        // Within 2 hours of the last: the same part.
        b.merge(vec![f("L8", LOW, D1 + 5 * H, D1 + 5 * H, 1)], D1 + 5 * H);
        assert_eq!(b.findings[0].segs, 2);
        let m = b.merge(vec![f("L8", LOW, D1 + 8 * H, D1 + 8 * H, 1)], D1 + 8 * H);
        assert_eq!((b.findings[0].segs, b.findings[0].level.as_str()), (3, MEDIUM));
        assert_eq!(m.raised, vec![b.findings[0].id.clone()]);
        // Seen every hour, by windows of 6 hours that overlap: one part, however far the windows reach.
        let mut b = Book::default();
        for end in 1..=10u64 {
            let hours: Vec<u64> = (end.saturating_sub(5).max(1)..=end).collect();
            let m = b.merge(vec![seen("L8", LOW, &hours)], D1 + end * H);
            assert!(m.raised.is_empty(), "hour {end}: {m:?}");
        }
        assert_eq!((b.findings.len(), b.findings[0].segs, b.findings[0].level.as_str(), b.findings[0].count), (1, 1, LOW, 10));
        // Windows that overlap and saw it in hours 1, 4 and 7: three parts.
        let mut b = Book::default();
        b.merge(vec![seen("L8", LOW, &[1, 4])], D1 + 4 * H);
        b.merge(vec![seen("L8", LOW, &[1, 4])], D1 + 4 * H + 900);
        assert_eq!((b.findings[0].segs, b.findings[0].count), (2, 2));
        let m = b.merge(vec![seen("L8", LOW, &[4, 7])], D1 + 7 * H);
        assert_eq!((b.findings[0].segs, b.findings[0].level.as_str(), b.findings[0].count), (3, MEDIUM, 3));
        assert_eq!(m.raised.len(), 1);
        // A window that saw all three at once.
        let mut b = Book::default();
        let m = b.merge(vec![seen("L8", LOW, &[1, 4, 7])], D1 + 7 * H);
        assert_eq!((b.findings[0].segs, b.findings[0].level.as_str()), (3, MEDIUM));
        assert_eq!((m.new.len(), m.raised.len()), (1, 1));
    }

    #[test]
    fn ok_stays_ok_unless_it_gets_worse() {
        let mut b = Book::default();
        let low = f("L8", LOW, D1 + H, D1 + H, 1);
        b.merge(vec![low.clone()], D1 + H);
        assert_eq!(b.set_state(&low.id, "正常").map(|x| x.state.clone()), Some("正常".to_string()));
        assert!(b.set_state("nope", "正常").is_none());
        b.findings[0].note = Some("换了 4G".into());
        let m = b.merge(vec![low.clone()], D1 + 2 * H);
        assert!(m.raised.is_empty());
        assert_eq!(b.findings[0].state, "正常");
        let mut worse = f("L8", HIGH, D1 + H, D1 + 2 * H, 2);
        worse.rule.push("A2".into());
        let m = b.merge(vec![worse], D1 + 2 * H);
        assert_eq!(m.raised, vec![low.id.clone()]);
        let x = &b.findings[0];
        assert_eq!((x.state.as_str(), x.level.as_str(), x.title.as_str()), ("新", HIGH, "L8 高"));
        assert_eq!(x.rule, vec!["A2".to_string(), "L8".to_string()]);
        assert_eq!(x.note.as_deref(), Some("换了 4G"), "the owner's note stays");
        // 已看 is left as it is: only 正常 and 已处理 come back as 新.
        b.set_state(&low.id, "已看");
        b.merge(vec![f("L8", HIGH, D1 + H, D1 + 3 * H, 3)], D1 + 3 * H);
        assert_eq!(b.findings[0].state, "已看");
    }

    #[test]
    fn quiet_and_counts() {
        let mut b = Book::default();
        let now = D1 + 10 * H;
        b.merge(vec![f("L8", LOW, D1 + H, D1 + H, 1), f("L7", MEDIUM, D1 + 2 * H, D1 + 2 * H, 3), f("L4", HIGH, D1 - 86_400, D1 - 86_400, 1)], now);
        let id = finding_id("L7", FP8, "2026-12-30");
        assert_eq!(b.quiet(&id, now).and_then(|x| x.quiet_until.clone()), Some(time::format(now + 30 * 86_400)));
        let today = b.counts_on(D1, D1 + 86_400);
        assert_eq!((today.high, today.medium, today.low), (0, 1, 1));
        let yesterday = b.counts_on(D1 - 86_400, D1);
        assert_eq!((yesterday.high, yesterday.medium, yesterday.low), (1, 0, 0));
        b.set_state(&finding_id("L4", FP8, "2026-12-29"), "已处理");
        b.set_state(&id, "已看");
        let open = b.open();
        assert_eq!((open.high, open.medium, open.low), (0, 1, 1));
    }

    #[test]
    fn daily_line_reads() {
        assert_eq!(daily_line(&Counts { high: 0, medium: 2, low: 5 }), "安全巡检：昨天 0 件高、2 件中、5 件低");
    }

    #[test]
    fn prune_keeps_90_days() {
        let mut b = Book::default();
        let now = D1 + 100 * 86_400;
        b.merge(vec![f("L8", LOW, now - 91 * 86_400, now - 91 * 86_400, 1), f("L7", LOW, now - 89 * 86_400, now - 89 * 86_400, 1)], now);
        b.prune(now);
        assert_eq!(b.findings.len(), 1);
        assert_eq!(b.findings[0].rule, vec!["L7".to_string()]);
    }

    #[test]
    fn a_finding_over_thousands_of_years_merges_at_once() {
        let mut b = Book::default();
        let mut wide = f("L8", LOW, 0, 0, 1);
        (wide.id, wide.last) = ("ffffffffffff".into(), "9999-12-31T23:59:59Z".into());
        let start = std::time::Instant::now();
        b.merge(vec![f("L8", LOW, D1, D1, 1)], D1);
        b.merge(vec![wide.clone()], D1);
        b.merge(vec![wide], D1);
        assert!(start.elapsed() < std::time::Duration::from_secs(1), "{:?}", start.elapsed());
    }

    #[test]
    fn parse_skips_bad_lines() {
        let mut b = Book::default();
        b.merge(vec![f("L8", LOW, D1, D1, 1), f("L7", MEDIUM, D1, D1, 3)], D1);
        let text = b.text();
        assert_eq!(text.lines().count(), 2);
        assert!(text.ends_with('\n'));
        let back = Book::parse(&format!("junk\n{{}}\n\n{text}{{\"id\":1}}\n"));
        assert_eq!(back.findings, b.findings);
        assert!(Book::parse("").findings.is_empty());
        assert_eq!(Book::default().text(), "");
    }
}
