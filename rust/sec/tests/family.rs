//! Spec 2026-12-28-rapp-security-patrol-design §4.1 L6 L8, §4.2 A1 A2 A7, §4.3 and §10 items 8 and 9: the family's
//! rules on every computer's hourly counts, the baseline and the 「正常」 list.

use rapp_sec::allow::Allow;
use rapp_sec::book::Book;
use rapp_sec::baseline::{Baseline, Seen, LEARN_SECS};
use rapp_sec::digest::{Digest, Enroll};
use rapp_sec::event::Tier;
use rapp_sec::family::{family, Quiet, LEARNING};
use rapp_sec::finding::{finding_id, Finding, HIGH, LOW, MEDIUM};
use rapp_sec::{time, Count, Local};
use std::collections::BTreeSet;

const T0: u64 = 1_798_592_400; // 2026-12-30T01:00:00Z
const DAY: u64 = 86_400;
const FP8: &str = "90b4b70c";
const HOME: &str = "27.38.x.x";

fn count(t: u64, fp8: &str, ip2: &str, kind: &str, result: &str, n: u64) -> Count {
    Count {
        hour: time::format(t - t % 3600),
        fp8: fp8.into(),
        ip2: ip2.into(),
        kind: kind.into(),
        result: result.into(),
        n,
        name: (!fp8.is_empty()).then(|| "iPhoneDuo".to_string()),
    }
}

fn on(device: &str, counts: Vec<Count>) -> Local {
    Local { device: Some(device.into()), findings: vec![], counts, coverage: vec![] }
}

/// Learned long ago: the phone from home, at every hour, only listing.
fn learned(tiers: &[Tier]) -> Baseline {
    let mut b = Baseline { from: T0 - 30 * DAY, ..Baseline::default() };
    b.devices.insert(
        FP8.into(),
        Seen { ip2: [HOME.to_string()].into(), hours: (0..168).collect(), tiers: tiers.iter().copied().collect(), first: T0 - 30 * DAY, ..Seen::default() },
    );
    b
}

fn run(locals: &[Local], base: &Baseline, now: u64) -> Vec<Finding> {
    family(locals, None, base, now, 0, Quiet::default())
}

fn with(fs: &[Finding], rule: &str) -> Vec<Finding> {
    fs.iter().filter(|f| f.rule.iter().any(|r| r == rule)).cloned().collect()
}

#[test]
fn l6_three_from_one_range_is_low_noise_is_not() {
    let bad = vec![count(T0, "deadbeef", "112.97.x.x", "trust", "refused:bad password", 3)];
    let fs = run(&[on("111111111", bad)], &learned(&[Tier::List]), T0 + 600);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    let f = &fs[0];
    assert_eq!((f.rule.clone(), f.level.as_str(), f.count), (vec!["L6".to_string()], LOW, 3));
    assert_eq!(f.scope.as_deref(), Some("112.97.x.x"));
    assert_eq!(f.id, finding_id("L6", "112.97.x.x", "2026-12-30"));
    assert_eq!(f.state, "新");
    // Two is not three.
    let two = vec![count(T0, "deadbeef", "112.97.x.x", "trust", "refused:not trusted", 2)];
    assert!(run(&[on("111111111", two)], &learned(&[Tier::List]), T0).is_empty());
    // Network noise is not counted.
    for noise in ["refused:timeout", "refused:tls handshake eof"] {
        let c = vec![count(T0, "deadbeef", "112.97.x.x", "trust", noise, 5)];
        assert!(run(&[on("111111111", c)], &learned(&[Tier::List]), T0).is_empty(), "{noise}");
    }
    // Three, but in different hours.
    let spread: Vec<Count> = (0..3).map(|i| count(T0 + i * 3600, "", "112.97.x.x", "trust", "refused:host key mismatch", 1)).collect();
    assert!(run(&[on("111111111", spread)], &learned(&[Tier::List]), T0 + 4 * 3600).is_empty());
}

#[test]
fn l6_three_devices_is_medium() {
    let one = |dev: &str| on(dev, vec![count(T0, "", "112.97.x.x", "trust", "refused:password required", 1)]);
    let fs = run(&[one("111111111"), one("222222222"), one("333333333")], &learned(&[Tier::List]), T0);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!((fs[0].level.as_str(), fs[0].count), (MEDIUM, 3));
    let ten = vec![count(T0, "", "112.97.x.x", "trust", "refused:bad password", 10)];
    assert_eq!(run(&[on("111111111", ten)], &learned(&[Tier::List]), T0)[0].level, MEDIUM);
}

#[test]
fn l6_paired_within_a_day_is_dropped() {
    let refused = count(T0, "deadbeef", "112.97.x.x", "trust", "refused:not trusted", 3);
    let paired = count(T0 + 5 * 3600, "deadbeef", "112.97.x.x", "trust", "logged_in", 1);
    let fs = run(&[on("111111111", vec![refused.clone(), paired])], &Baseline::default(), T0 + 6 * 3600);
    assert!(with(&fs, "L6").is_empty(), "{fs:#?}");
    // Paired two days later is too late.
    let late = count(T0 + 2 * DAY, "deadbeef", "112.97.x.x", "trust", "logged_in", 1);
    let fs = run(&[on("111111111", vec![refused.clone(), late])], &Baseline::default(), T0 + 2 * DAY);
    assert_eq!(with(&fs, "L6").len(), 1, "{fs:#?}");
    // Enrolled with the relay.
    let d = Digest {
        enrolls: vec![Enroll { t: time::format(T0), fp: format!("deadbeef{}", "0".repeat(56)), ip: "112.97.1.1".into(), result: "ok".into() }],
        ..Digest::default()
    };
    let fs = family(&[on("111111111", vec![refused])], Some(&d), &Baseline::default(), T0, 0, Quiet::default());
    assert!(with(&fs, "L6").is_empty(), "{fs:#?}");
}

#[test]
fn l6_known_trust_is_paired() {
    // The service writes a trust that went through as `known` (a device it knew), `logged_in` or `guest`.
    let refused = count(T0, "deadbeef", "112.97.x.x", "trust", "refused:not trusted", 3);
    let known = count(T0 + 3600, "deadbeef", "112.97.x.x", "trust", "known", 1);
    let fs = run(&[on("111111111", vec![refused, known])], &Baseline::default(), T0 + 2 * 3600);
    assert!(with(&fs, "L6").is_empty(), "{fs:#?}");
}

#[test]
fn l8_new_range_is_low_and_ok_keeps_it_quiet_90_days() {
    let base = learned(&[Tier::List]);
    let from = |t: u64, ip2: &str| vec![on("111111111", vec![count(t, FP8, ip2, "list", "ok", 2)])];
    let fs = run(&from(T0, "112.97.x.x"), &base, T0);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    let f = &fs[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["L8".to_string()], LOW));
    assert_eq!(f.scope.as_deref(), Some("112.97.x.x"));
    assert_eq!(f.subject.fp8.as_deref(), Some(FP8));
    assert!(f.hint.is_none(), "{:?}", f.hint);
    let fix = f.fix.as_deref().unwrap();
    assert!(fix.contains("不是你，就换一个设备密码，再吊销这台：在电脑上的 rApp 里打开这条发现，点「吊销这台」"), "{fix}");
    assert!(fix.contains(&format!("rapp sec revoke {FP8}")) && !fix.contains("rapp-relay"), "{fix}");
    // From home: nothing.
    assert!(run(&from(T0, HOME), &base, T0).is_empty());

    let mut allow = Allow::default();
    allow.ok(f, 90, T0);
    let again = run(&from(T0 + 89 * DAY, "112.97.x.x"), &base, T0 + 89 * DAY);
    assert_eq!(again.len(), 1);
    assert!(allow.covers(&again[0], T0 + 89 * DAY));
    let later = run(&from(T0 + 91 * DAY, "112.97.x.x"), &base, T0 + 91 * DAY);
    assert!(!allow.covers(&later[0], T0 + 91 * DAY));
    // Another range is reported as before.
    let other = run(&from(T0 + DAY, "113.1.x.x"), &base, T0 + DAY);
    assert_eq!(other.len(), 1);
    assert!(!allow.covers(&other[0], T0 + DAY));
}

#[test]
fn l8_with_a2_is_high() {
    let fs = run(&[on("111111111", vec![count(T0, FP8, "112.97.x.x", "term", "ok", 1)])], &learned(&[Tier::List]), T0);
    assert_eq!(fs.len(), 1, "one finding per device: {fs:#?}");
    let f = &fs[0];
    assert_eq!(f.rule, vec!["A2".to_string(), "L8".to_string()]);
    assert_eq!(f.level, HIGH);
    // 「正常」: this tier from this range.
    let mut allow = Allow::default();
    allow.ok(f, 90, T0);
    let at = |ip2: &str, kind: &str| run(&[on("111111111", vec![count(T0 + DAY, FP8, ip2, kind, "ok", 1)])], &learned(&[Tier::List]), T0 + DAY);
    assert!(allow.covers(&at("112.97.x.x", "term")[0], T0 + DAY));
    assert!(!allow.covers(&at("113.1.x.x", "term")[0], T0 + DAY), "another range");
    assert!(!allow.covers(&at("112.97.x.x", "screen")[0], T0 + DAY), "another tier");
}

#[test]
fn ok_of_a1_with_l8_keeps_only_that_range_quiet() {
    // Learned; at 03:00, a quiet hour it is not seen at, from a new range: A1 leads (中), with L8.
    let mut base = learned(&[Tier::List, Tier::Files]);
    let night = T0 + 2 * 3600;
    base.devices.get_mut(FP8).unwrap().hours.remove(&time::week_hour(night, 0));
    let visit = |ip2: &str, t: u64| vec![on("111111111", vec![count(t, FP8, ip2, "files", "ok", 1)])];
    let fs = run(&visit("112.97.x.x", night), &base, night);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!((fs[0].rule.clone(), fs[0].level.as_str()), (vec!["A1".to_string(), "L8".to_string()], MEDIUM));
    assert_eq!(fs[0].scope_of("L8").as_deref(), Some("112.97.x.x"));
    let mut allow = Allow::default();
    allow.ok(&fs[0], 90, night);
    // The same range a week later: quiet. Another range: reported.
    let week = night + 7 * DAY;
    assert!(allow.covers(&run(&visit("112.97.x.x", week), &base, week)[0], week));
    let other = run(&visit("113.1.x.x", week), &base, week);
    assert_eq!(other.len(), 1);
    assert!(!allow.covers(&other[0], week), "{:?}", allow.items);
}

#[test]
fn low_in_three_parts_of_a_day_is_medium_in_the_book() {
    let base = learned(&[Tier::List]);
    let at = |h: u64| count(T0 + h * 3600, FP8, "112.97.x.x", "list", "ok", 1);
    let fs = run(&[on("111111111", vec![at(0), at(3), at(7)])], &base, T0 + 8 * 3600);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!((fs[0].level.as_str(), fs[0].segs, fs[0].count, fs[0].by_hour.len()), (LOW, 3, 3, 3));
    let mut book = Book::default();
    let m = book.merge(fs, T0 + 8 * 3600);
    assert_eq!(book.findings[0].level, MEDIUM);
    assert_eq!(m.raised.len(), 1);
    // Every hour of the day is one part.
    let all: Vec<Count> = (0..8).map(at).collect();
    let fs = run(&[on("111111111", all)], &base, T0 + 8 * 3600);
    assert_eq!(fs[0].segs, 1);
}

#[test]
fn a1_night_visit_is_low_learning() {
    // Three days of learning: not enough.
    let mut base = learned(&[Tier::List, Tier::Term]);
    base.from = T0 - 3 * DAY;
    let night = T0 + 2 * 3600; // 03:00
    let fs = run(&[on("111111111", vec![count(night, FP8, HOME, "session_start", "ok", 1)])], &base, night);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    let f = &fs[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["A1".to_string()], LOW));
    assert_eq!(f.hint.as_deref(), Some(LEARNING));
    // At noon it is not.
    let noon = T0 + 11 * 3600;
    assert!(run(&[on("111111111", vec![count(noon, FP8, HOME, "session_start", "ok", 1)])], &base, noon).is_empty());
    // The quiet hours are this computer's local ones: 03:00 UTC is 11:00 in Beijing.
    let fs = family(&[on("111111111", vec![count(night, FP8, HOME, "session_start", "ok", 1)])], None, &base, night, 480, Quiet::default());
    assert!(fs.is_empty(), "{fs:#?}");
    // Learned: a quiet hour it was not seen at.
    let mut base = learned(&[Tier::List, Tier::Term, Tier::Files]);
    base.devices.get_mut(FP8).unwrap().hours.remove(&time::week_hour(night, 0));
    let fs = run(&[on("111111111", vec![count(night, FP8, HOME, "files", "ok", 1)])], &base, night);
    assert_eq!(with(&fs, "A1").len(), 1, "{fs:#?}");
    assert!(fs[0].hint.is_none());
    // An hour outside the quiet ones is not, even one it was not seen at.
    base.devices.get_mut(FP8).unwrap().hours.remove(&time::week_hour(noon, 0));
    let fs = run(&[on("111111111", vec![count(noon, FP8, HOME, "files", "ok", 1)])], &base, noon);
    assert!(fs.is_empty(), "{fs:#?}");
    // Nor a quiet hour it is seen at.
    let usual = learned(&[Tier::List, Tier::Term, Tier::Files]);
    let fs = run(&[on("111111111", vec![count(night, FP8, HOME, "files", "ok", 1)])], &usual, night);
    assert!(fs.is_empty(), "{fs:#?}");
    // With a new range: 中.
    let fs = run(&[on("111111111", vec![count(night, FP8, "112.97.x.x", "files", "ok", 1)])], &base, night);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!(fs[0].rule, vec!["A1".to_string(), "L8".to_string()]);
    assert_eq!(fs[0].level, MEDIUM);
}

#[test]
fn a2_new_tier_is_medium_after_learning() {
    let base = learned(&[Tier::List]);
    let fs = run(&[on("111111111", vec![count(T0 + 10 * 3600, FP8, HOME, "term", "ok", 4)])], &base, T0 + 11 * 3600);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    let f = &fs[0];
    assert_eq!((f.rule.clone(), f.level.as_str(), f.count), (vec!["A2".to_string()], MEDIUM, 4));
    assert_eq!(f.scope.as_deref(), Some("term"));
    let fix = f.fix.as_deref().unwrap();
    assert!(fix.contains("不是你，就吊销这台：在电脑上的 rApp 里") && fix.contains(&format!("rapp sec revoke {FP8}")), "{fix}");
    // Listing is not a tier it has to learn; a refused request did not do it.
    assert!(run(&[on("111111111", vec![count(T0, FP8, HOME, "list", "ok", 4)])], &base, T0).is_empty());
    assert!(run(&[on("111111111", vec![count(T0, FP8, HOME, "term", "refused", 4)])], &base, T0).is_empty());
    // A request that failed (the ledger writes its error text) did not do it either: A2 is of requests that went through.
    assert!(run(&[on("111111111", vec![count(T0, FP8, HOME, "term", "no such terminal", 4)])], &base, T0).is_empty());
    // Learning: 低.
    let mut young = base.clone();
    young.from = T0 - DAY;
    let fs = run(&[on("111111111", vec![count(T0, FP8, HOME, "term", "ok", 4)])], &young, T0);
    assert_eq!((fs[0].level.as_str(), fs[0].hint.as_deref()), (LOW, Some(LEARNING)));
}

#[test]
fn mine_learns_for_14_days_before_a2() {
    // The baseline is old; the owner says 「是我加的」 of a new phone today.
    let mut base = Baseline { from: T0 - 60 * DAY, ..Baseline::default() };
    base.mine(FP8, T0);
    assert_eq!(base.devices[FP8].first + LEARN_SECS, T0 + 14 * DAY);
    assert!(base.devices[FP8].mine);
    let day1 = vec![on("111111111", vec![count(T0 + DAY, FP8, HOME, "term", "ok", 1)])];
    let fs = run(&day1, &base, T0 + DAY);
    assert!(!fs.is_empty());
    assert!(fs.iter().all(|f| f.level == LOW && f.hint.as_deref() == Some(LEARNING)), "{fs:#?}");
    assert_eq!(with(&fs, "A2").len(), 1);
    // It learns for 14 days.
    for d in 1..14 {
        let c: Vec<Count> = (0..24).map(|h| count(T0 + d * DAY + h * 3600, FP8, HOME, "term", "ok", 1)).collect();
        base.learn(&c, None, 0, &BTreeSet::new());
    }
    let at = T0 + 15 * DAY;
    assert!(run(&[on("111111111", vec![count(at, FP8, HOME, "term", "ok", 1)])], &base, at).is_empty());
    let fs = run(&[on("111111111", vec![count(at, FP8, HOME, "screen", "ok", 1)])], &base, at);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!((fs[0].rule.clone(), fs[0].level.as_str()), (vec!["A2".to_string()], MEDIUM));
    assert_eq!(fs[0].scope.as_deref(), Some("screen"));
}

#[test]
fn a7_logs_of_three_devices_in_an_hour_is_medium() {
    let base = learned(&[Tier::List, Tier::Files]);
    let read = |dev: &str| on(dev, vec![count(T0 + 600, FP8, HOME, "logs", "ok", 1)]);
    let fs = run(&[read("111111111"), read("222222222"), read("333333333")], &base, T0 + 3600);
    assert_eq!(fs.len(), 1, "{fs:#?}");
    assert_eq!((fs[0].rule.clone(), fs[0].level.as_str()), (vec!["A7".to_string()], MEDIUM));
    assert!(run(&[read("111111111"), read("222222222")], &base, T0 + 3600).is_empty());
    // Three in different hours is not.
    let at = |dev: &str, h: u64| on(dev, vec![count(T0 + h * 3600, FP8, HOME, "logs", "ok", 1)]);
    assert!(run(&[at("111111111", 0), at("222222222", 1), at("333333333", 2)], &base, T0 + 3 * 3600).is_empty());
}
