//! Spec 2026-12-28-rapp-security-patrol-design §10, items 1 and 14 (L1, L2, L4, A3).

use rapp_sec::digest::{from_export, Device, Digest, Enroll, Group, Lockout};
use rapp_sec::sample::{self, DUO_ID, GONE_ID, IP};
use rapp_sec::{scan, time, Known};
use std::collections::HashSet;

const T0: u64 = 1_798_438_200; // 2026-12-28T06:10:00Z

fn known() -> Known {
    Known { names: sample::names(), ..Known::default() }
}

fn fails(fp: &str, t: u64, to: &str, n: u64) -> Group {
    Group { t: time::format(time::slot(t)), ev: "connect".into(), result: "unknown id".into(), fp: fp.into(), ip: IP.into(), to: Some(to.into()), n }
}

fn device(fp: &str, id: &str) -> Device {
    Device { fp: fp.into(), id: Some(id.into()), enrolled_at: Some("2026-11-01T00:00:00Z".into()), revoked: false, kind: None }
}

fn digest(groups: Vec<Group>) -> Digest {
    Digest { since: time::format(T0 - 3600), groups, devices: vec![device(&sample::duo_fp(), DUO_ID)], ..Digest::default() }
}

#[test]
fn today_is_one_finding() {
    let s = sample::today();
    assert_eq!(s.waves, 4);
    let (d, tenant) = from_export(&s.lines, None).unwrap();
    assert_eq!(tenant, sample::TENANT);
    let r = scan(&d, &known(), "中继审计（导出）");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert!(f.rule.contains(&"L1".to_string()) && f.rule.contains(&"L2".to_string()), "{:?}", f.rule);
    assert_eq!(f.level, "中");
    assert_eq!(f.subject.id.as_deref(), Some(DUO_ID));
    assert_eq!(f.subject.name.as_deref(), Some("iPhoneDuo"));
    assert!(f.subject.mine);
    assert_eq!(f.target.as_deref(), Some(GONE_ID));
    assert_eq!(f.count, s.fails);
    let e = f.effect.as_ref().expect("an effect");
    assert_eq!(e.key, "ip");
    assert_eq!(e.waves, 4, "{e:?}");
    assert_eq!(e.max_secs, s.max_secs);
    assert_eq!(e.max_secs, 300);
    assert_eq!(e.hit.iter().filter_map(|h| h.name.as_deref()).collect::<Vec<_>>(), ["PodcastMan"]);
    let fix = f.fix.as_deref().unwrap();
    assert!(fix.contains("删掉这个编号") && fix.contains("重新添加"), "{fix}");
    assert_eq!(f.hint.as_deref(), Some("多半是设置错了"));
    assert_eq!(f.from.as_ref().unwrap().ip, IP);
    assert!(f.first.starts_with("2026-12-28T06:1") && f.last.starts_with("2026-12-28T07:59"), "{} {}", f.first, f.last);
    // The same data again: the same id (spec §4.4).
    assert_eq!(scan(&d, &known(), "x").findings[0].id, f.id);
    let text = r.text(&|t| t.to_string());
    assert!(text.contains("iPhoneDuo") && text.contains(IP) && text.contains("4 波"), "{text}");
}

#[test]
fn l1_needs_five_in_ten_minutes() {
    let duo = sample::duo_fp();
    let four = digest(vec![fails(&duo, T0, GONE_ID, 4)]);
    assert!(scan(&four, &known(), "x").findings.is_empty());
    // Two slots next to each other count together; two slots apart do not.
    let split = digest(vec![fails(&duo, T0, GONE_ID, 3), fails(&duo, T0 + 600, GONE_ID, 2)]);
    assert_eq!(scan(&split, &known(), "x").findings.len(), 1);
    let apart = digest(vec![fails(&duo, T0, GONE_ID, 3), fails(&duo, T0 + 1800, GONE_ID, 2)]);
    assert!(scan(&apart, &known(), "x").findings.is_empty());
    let five = digest(vec![fails(&duo, T0, GONE_ID, 5)]);
    let f = &scan(&five, &known(), "x").findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str(), f.subject.mine), (vec!["L1".to_string()], "中", true));
}

#[test]
fn l1_counts_a_lockout_below_five() {
    let duo = sample::duo_fp();
    let mut d = digest(vec![fails(&duo, T0, GONE_ID, 2)]);
    d.lockouts.push(Lockout { t: time::format(T0 + 30), kind: "fp".into(), fp: Some(duo.clone()), ip: None, secs: 1 });
    let r = scan(&d, &known(), "x");
    assert_eq!(r.findings.len(), 1);
    assert_eq!(r.findings[0].rule, ["L1", "L2"]);
    assert_eq!(r.findings[0].effect.as_ref().unwrap().key, "fp");
}

#[test]
fn l1_stranger_is_high() {
    let x = sample::fp('d');
    let mut d = digest(vec![fails(&x, T0, GONE_ID, 6)]);
    d.devices.push(Device { fp: x.clone(), id: None, enrolled_at: Some(time::format(T0)), revoked: false, kind: None });
    d.enrolls.push(Enroll { t: time::format(T0), fp: x.clone(), ip: IP.into(), result: "ok".into() });
    let r = scan(&d, &known(), "x");
    assert_eq!(r.findings.len(), 1, "L1 and L4 of one device are one finding");
    let f = &r.findings[0];
    assert_eq!(f.level, "高");
    assert!(!f.subject.mine);
    assert_eq!(f.rule, ["L1", "L4"]);
}

#[test]
fn l2_other_cause_is_not_ours() {
    let pod = sample::pod_fp();
    let mut d = digest(vec![Group { t: time::format(T0), ev: "connect".into(), result: "locked, retry in 4s".into(), fp: pod.clone(), ip: IP.into(), to: Some(DUO_ID.into()), n: 2 }]);
    d.devices.push(device(&pod, sample::POD_ID));
    d.lockouts.push(Lockout { t: time::format(T0 + 5), kind: "ip".into(), fp: None, ip: Some(IP.into()), secs: 4 });
    let r = scan(&d, &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["L2".to_string()], "中"));
    let e = f.effect.as_ref().unwrap();
    assert!(e.other_cause);
    assert_eq!(e.hit[0].name.as_deref(), Some("PodcastMan"));
    assert!(f.title.contains("不是你家的设备"));
    assert!(f.subject.fp8.is_none(), "no device of this family is blamed");
}

#[test]
fn l4_new_device_is_high() {
    let x = sample::fp('e');
    let mut d = digest(vec![]);
    d.devices.push(Device { fp: x.clone(), id: Some("333333333".into()), enrolled_at: Some(time::format(T0 + 60)), revoked: false, kind: None });
    d.enrolls.push(Enroll { t: time::format(T0 + 60), fp: x.clone(), ip: "112.97.1.2".into(), result: "ok".into() });
    let r = scan(&d, &known(), "x");
    assert_eq!(r.findings.len(), 1);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["L4".to_string()], "高"));
    assert_eq!(f.actions[0], "是我加的");
    // The owner revokes it on a computer of the family; the relay's admin is the last way.
    let fix = f.fix.as_deref().unwrap();
    assert!(fix.starts_with("是你加的就不用管。不是的话，在电脑上的 rApp 里打开这条发现，点「吊销这台」"), "{fix}");
    assert!(fix.contains(&format!("在电脑上跑 rapp sec revoke {}", &x[..8])), "the revoke line names the device: {fix}");
    assert!(fix.ends_with("也可以让中继管理员来做"), "{fix}");
    assert!(!fix.contains("rapp-relay") && !fix.contains(&x), "{fix}");
    // One this machine knows (a trusted device) is not new.
    let mine = Known { mine: HashSet::from([x.clone()]), ..known() };
    assert!(scan(&d, &mine, "x").findings.is_empty());
}

#[test]
fn l4_old_device_reenroll_not_reported() {
    // Enrolled long ago, enrolls again after a key change: not a new device.
    let duo = sample::duo_fp();
    let mut d = digest(vec![]);
    d.enrolls.push(Enroll { t: time::format(T0), fp: duo, ip: IP.into(), result: "ok".into() });
    assert!(scan(&d, &known(), "x").findings.is_empty());
    // A wrong key is not an enrollment.
    let mut d = digest(vec![]);
    d.enrolls.push(Enroll { t: time::format(T0), fp: sample::fp('f'), ip: IP.into(), result: "key changed".into() });
    assert!(scan(&d, &known(), "x").findings.is_empty());
}

#[test]
fn a3_scan_is_high() {
    let duo = sample::duo_fp();
    let ids = ["500000001", "500000002", "500000003", "500000004", "500000005"];
    let d = digest(ids.iter().map(|id| fails(&duo, T0, id, 1)).collect());
    let r = scan(&d, &known(), "x");
    assert_eq!(r.findings.len(), 1);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["A3".to_string()], "高"));
    assert!(f.title.contains("5 个不存在的编号"), "{}", f.title);
    let four = digest(ids[..4].iter().map(|id| fails(&duo, T0, id, 1)).collect());
    assert!(scan(&four, &known(), "x").findings.is_empty());
}

#[test]
fn a3_counts_an_id_once_across_two_slots() {
    // Three IDs that are gone, tried at 06:05 and again at 06:11: three IDs, not six.
    let duo = sample::duo_fp();
    let t = T0 - 300;
    let ids = ["500000001", "500000002", "500000003"];
    let mut groups: Vec<Group> = ids.iter().map(|id| fails(&duo, t, id, 1)).collect();
    groups.extend(ids.iter().map(|id| fails(&duo, t + 360, id, 1)));
    assert!(scan(&digest(groups), &known(), "x").findings.is_empty());
}

#[test]
fn a3_ignores_wakeup_probes() {
    // A phone waking up asks for all six hosts of the family: offline or ok, never a finding.
    let duo = sample::duo_fp();
    let ids = ["100000001", "100000002", "100000003", "100000004", "100000005", "100000006"];
    let groups = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Group { t: time::format(T0), ev: "connect".into(), result: if i % 2 == 0 { "offline" } else { "ok" }.into(), fp: duo.clone(), ip: IP.into(), to: Some(id.to_string()), n: 3 })
        .collect();
    assert!(scan(&digest(groups), &known(), "x").findings.is_empty());
}

#[test]
fn nothing_new_is_no_finding() {
    let r = scan(&Digest::default(), &Known::default(), "x");
    assert!(r.findings.is_empty() && r.coverage.is_empty());
    assert!(r.text(&|t| t.to_string()).contains("没有发现"));
}
