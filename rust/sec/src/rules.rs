//! The digest's rules (spec §4.1, §4.2): L1 (an ID that is not there, again and again), L2 (locked), L3 (the old
//! network key), L4 (a new device), L5 (a revoked device back), A3 (many IDs that are not there, as in a scan), A5 (a
//! device moved between families) and A6 (someone took one of the family's IDs), run on a digest and merged into one
//! finding per device (§4.4).

use crate::digest::{ip2, Digest, Enroll, Group, Lockout, Revoked};
use crate::finding::{finding_id, Effect, Evidence, Finding, From, Report, Subject, HIGH, LOW, MEDIUM};
use crate::time::{self, SLOT};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// L1 and A3: this many within 10 minutes.
pub const L1_TIMES: u64 = 5;
pub const A3_IDS: usize = 5;
/// §4.7: a lockout within this long after the last lock ran out is the same wave.
pub const WAVE_GAP: u64 = 120;
/// L3: wrong keys of one device in a UTC day.
pub const L3_TIMES: usize = 3;
/// L5: more than this many in a UTC day is 高.
pub const L5_HIGH: usize = 10;
const DAY: u64 = 86_400;

/// What this machine knows besides the digest (spec §4.5).
#[derive(Default, Debug, Clone)]
pub struct Known {
    /// Device names by ID: this machine's own list.
    pub names: HashMap<String, String>,
    /// Fingerprints this machine knows as the owner's (its own, the devices it trusts).
    pub mine: HashSet<String>,
    /// The window's start; None: the digest's own.
    pub since: Option<u64>,
}

/// One wave of locks on one key (§4.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wave {
    pub start: u64,
    pub end: u64,
    pub max_secs: u64,
    pub total_secs: u64,
}

/// Lockouts of one key, oldest first, counted into waves.
pub fn waves(locks: &[&Lockout]) -> Vec<Wave> {
    let mut timed: Vec<(u64, u64)> = locks.iter().filter_map(|l| Some((time::parse(&l.t)?, l.secs))).collect();
    timed.sort();
    let mut out: Vec<Wave> = Vec::new();
    for (t, secs) in timed {
        match out.last_mut() {
            Some(w) if t <= w.end.saturating_add(WAVE_GAP) => {
                w.end = w.end.max(t.saturating_add(secs));
                w.max_secs = w.max_secs.max(secs);
                w.total_secs = w.total_secs.saturating_add(secs);
            }
            _ => out.push(Wave { start: t, end: t.saturating_add(secs), max_secs: secs, total_secs: secs }),
        }
    }
    out
}

fn is_fail(g: &Group) -> bool {
    matches!(g.ev.as_str(), "connect" | "relayed") && matches!(g.result.as_str(), "unknown id" | "bad id")
}

fn is_locked(g: &Group) -> bool {
    matches!(g.ev.as_str(), "connect" | "relayed") && g.result.starts_with("locked")
}

fn fp8(fp: &str) -> String {
    fp.chars().take(8).collect()
}

/// Whether failures per slot reach `at_least` in one slot or two next to each other: "within 10 minutes" on 10-minute
/// slots (so up to 20 minutes at worst).
fn within_ten(slots: &BTreeMap<u64, u64>, at_least: u64) -> bool {
    slots.iter().any(|(t, n)| *n >= at_least || slots.get(&(t + SLOT)).is_some_and(|m| n.saturating_add(*m) >= at_least))
}

/// The same for different IDs: two slots next to each other count each ID once.
fn ids_within_ten(slots: &BTreeMap<u64, BTreeSet<&str>>, at_least: usize) -> bool {
    slots.iter().any(|(t, ids)| ids.len() >= at_least || slots.get(&(t + SLOT)).is_some_and(|more| ids.union(more).count() >= at_least))
}

/// What the rules found of one device, before it becomes a finding.
#[derive(Default)]
struct Case {
    rules: BTreeSet<&'static str>,
    /// Failed connects by target.
    fails: BTreeMap<String, u64>,
    ips: BTreeMap<String, u64>,
    first: Option<u64>,
    last: Option<u64>,
    a3_ids: usize,
    enrolls: u64,
    enroll_ip: Option<String>,
    locks: Vec<Lockout>,
    locked_n: u64,
    /// L3: enrolls with the old key, and whether on two UTC days running.
    key_changed: u64,
    key_running: bool,
    /// L5: handshakes turned away, and the most in one UTC day.
    revoked: u64,
    revoked_day_max: usize,
    /// A5.
    moved: u64,
    /// A6: registers that wanted one of the family's IDs, the first such ID and the fingerprint it belongs to.
    taken: u64,
    taken_id: Option<String>,
    taken_of: Option<String>,
    /// Every time it was seen at, for the parts of the day.
    times: Vec<u64>,
    /// What each count is of, by time: `fails` (the failed connects in `fails`), `L3`, `L4`, `L5`, `A5`, `A6`.
    by: BTreeMap<&'static str, Vec<(u64, u64)>>,
}

impl Case {
    fn seen(&mut self, t: u64) {
        self.first = Some(self.first.map_or(t, |f| f.min(t)));
        self.last = Some(self.last.map_or(t, |l| l.max(t)));
        self.times.push(t);
    }

    fn tally(&mut self, what: &'static str, t: u64, n: u64) {
        self.by.entry(what).or_default().push((t, n));
    }

    /// A target's failed connects, by slot, into `fails` (once).
    fn fail(&mut self, to: &str, slots: &BTreeMap<u64, u64>) {
        if self.fails.insert(to.to_string(), slots.values().sum()).is_none() {
            let v = self.by.entry("fails").or_default();
            v.extend(slots.iter().map(|(t, n)| (*t, *n)));
        }
    }
}

/// The findings of `d` (`source`: where it came from, for the evidence).
pub fn scan(d: &Digest, k: &Known, source: &str) -> Report {
    let since = k.since.or_else(|| time::parse(&d.since)).unwrap_or(0);
    let devices: HashMap<&str, &crate::digest::Device> = d.devices.iter().map(|x| (x.fp.as_str(), x)).collect();
    let new_in_window: HashSet<&str> =
        d.enrolls.iter().filter(|e| e.result == "ok").map(|e| e.fp.as_str()).collect();
    let known = |fp: &str| -> bool {
        if k.mine.contains(fp) {
            return true;
        }
        match devices.get(fp) {
            None => false,
            Some(dev) => match dev.enrolled_at.as_deref().and_then(time::parse) {
                None => true,
                Some(at) => at < since && !(new_in_window.contains(fp) && at >= since),
            },
        }
    };
    let subject = |fp: &str| -> Subject {
        let id = devices.get(fp).and_then(|d| d.id.clone());
        Subject { name: id.as_ref().and_then(|i| k.names.get(i).cloned()), id, fp8: Some(fp8(fp)), fp: Some(fp.to_string()), mine: known(fp) }
    };

    // L1: one device, one ID that is not there. A3: one device, many.
    let mut per_target: BTreeMap<(&str, &str), BTreeMap<u64, u64>> = BTreeMap::new();
    let mut per_device: BTreeMap<&str, BTreeMap<u64, BTreeSet<&str>>> = BTreeMap::new();
    let mut ips: BTreeMap<&str, BTreeMap<String, u64>> = BTreeMap::new();
    let mut span: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    for g in d.groups.iter().filter(|g| is_fail(g)) {
        let Some(t) = time::parse(&g.t) else { continue };
        let to = g.to.as_deref().unwrap_or("");
        *per_target.entry((&g.fp, to)).or_default().entry(t).or_insert(0) += g.n;
        per_device.entry(&g.fp).or_default().entry(t).or_default().insert(to);
        *ips.entry(&g.fp).or_default().entry(g.ip.clone()).or_insert(0) += g.n;
        let e = span.entry(&g.fp).or_insert((t, t));
        *e = (e.0.min(t), e.1.max(t));
    }
    // A lockout of a device's own key, or of an address it failed from while it failed, is its.
    let lock_of = |fp: &str, l: &Lockout| -> bool {
        let Some(t) = time::parse(&l.t) else { return false };
        match l.kind.as_str() {
            "fp" => l.fp.as_deref() == Some(fp),
            _ => {
                let (Some((a, b)), Some(ip)) = (span.get(fp), l.ip.as_deref()) else { return false };
                ips.get(fp).is_some_and(|m| m.contains_key(ip)) && t + SLOT >= *a && t <= b + 2 * SLOT
            }
        }
    };
    let mut cases: BTreeMap<String, Case> = BTreeMap::new();
    for ((fp, to), slots) in &per_target {
        // A lock counts for an ID this device failed on just before it.
        let locked = d.lockouts.iter().filter(|l| lock_of(fp, l)).filter_map(|l| time::parse(&l.t)).any(|lt| {
            slots.keys().any(|t| *t <= lt && lt < t + 2 * SLOT)
        });
        if !(within_ten(slots, L1_TIMES) || locked) {
            continue;
        }
        let c = cases.entry(fp.to_string()).or_default();
        c.rules.insert("L1");
        c.fail(to, slots);
        for t in slots.keys() {
            // A slot's counts may come from anywhere in it.
            c.seen(*t);
            c.seen(*t + SLOT - 1);
        }
    }
    for (fp, slots) in &per_device {
        if !ids_within_ten(slots, A3_IDS) {
            continue;
        }
        let c = cases.entry(fp.to_string()).or_default();
        c.rules.insert("A3");
        c.a3_ids = slots.values().flatten().collect::<BTreeSet<_>>().len();
        for ((_, to), s) in per_target.iter().filter(|((f, _), _)| f == fp) {
            c.fail(to, s);
        }
        for t in slots.keys() {
            // A slot's counts may come from anywhere in it.
            c.seen(*t);
            c.seen(*t + SLOT - 1);
        }
    }
    for c in cases.iter_mut() {
        if let Some(m) = ips.get(c.0.as_str()) {
            c.1.ips = m.clone();
        }
    }
    // L4: a device that enrolled and is not one this machine knows.
    for e in d.enrolls.iter().filter(|e| e.result == "ok" && !known(&e.fp)) {
        let Some(t) = time::parse(&e.t) else { continue };
        let c = cases.entry(e.fp.clone()).or_default();
        c.rules.insert("L4");
        c.enrolls += 1;
        c.enroll_ip.get_or_insert_with(|| e.ip.clone());
        c.seen(t);
        c.tally("L4", t, 1);
    }
    // L3: a device still on the old key: 3 times in a UTC day, or on two days running.
    let mut wrong: BTreeMap<&str, BTreeMap<u64, Vec<&Enroll>>> = BTreeMap::new();
    for e in d.enrolls.iter().filter(|e| e.result == "key changed") {
        let Some(t) = time::parse(&e.t) else { continue };
        wrong.entry(&e.fp).or_default().entry(t / DAY).or_default().push(e);
    }
    for (fp, days) in &wrong {
        let running = days.keys().any(|day| days.contains_key(&(day + 1)));
        if !(running || days.values().any(|v| v.len() >= L3_TIMES)) {
            continue;
        }
        let c = cases.entry(fp.to_string()).or_default();
        c.rules.insert("L3");
        c.key_running = running;
        for e in days.values().flatten() {
            c.key_changed += 1;
            *c.ips.entry(e.ip.clone()).or_insert(0) += 1;
            if let Some(t) = time::parse(&e.t) {
                c.seen(t);
                c.tally("L3", t, 1);
            }
        }
    }
    // L5: a revoked device turned away at the handshake, once a day or more.
    let mut back: BTreeMap<&str, BTreeMap<u64, Vec<&Revoked>>> = BTreeMap::new();
    for r in &d.revoked {
        let Some(t) = time::parse(&r.t) else { continue };
        back.entry(&r.fp).or_default().entry(t / DAY).or_default().push(r);
    }
    for (fp, days) in &back {
        let c = cases.entry(fp.to_string()).or_default();
        c.rules.insert("L5");
        c.revoked_day_max = days.values().map(Vec::len).max().unwrap_or(0);
        for r in days.values().flatten() {
            c.revoked += 1;
            *c.ips.entry(r.ip.clone()).or_insert(0) += 1;
            if let Some(t) = time::parse(&r.t) {
                c.seen(t);
                c.tally("L5", t, 1);
            }
        }
    }
    // A5: moved into or out of the family. A6: a register that wanted an ID one of the family's devices holds.
    let ours: HashMap<&str, &str> = d.devices.iter().filter_map(|x| Some((x.id.as_deref()?, x.fp.as_str()))).collect();
    for g in &d.groups {
        let Some(t) = time::parse(&g.t) else { continue };
        let owner = match (g.ev.as_str(), g.result.as_str()) {
            ("device_moved", _) => None,
            ("register", "id taken") => match g.to.as_deref().and_then(|to| Some((to, *ours.get(to)?))) {
                Some((to, owner)) if owner != g.fp => Some((to, owner)),
                _ => continue,
            },
            _ => continue,
        };
        let c = cases.entry(g.fp.clone()).or_default();
        match owner {
            None => {
                c.rules.insert("A5");
                c.moved += g.n;
                c.tally("A5", t, g.n);
            }
            Some((to, owner)) => {
                c.rules.insert("A6");
                c.taken += g.n;
                c.tally("A6", t, g.n);
                c.taken_id.get_or_insert_with(|| to.to_string());
                c.taken_of.get_or_insert_with(|| owner.to_string());
            }
        }
        *c.ips.entry(g.ip.clone()).or_insert(0) += g.n;
        c.seen(t);
    }
    // L2: the locks, given to the device that caused them.
    let mut used = vec![false; d.lockouts.len()];
    for (fp, c) in cases.iter_mut() {
        for (i, l) in d.lockouts.iter().enumerate() {
            if lock_of(fp, l) {
                used[i] = true;
                c.locks.push(l.clone());
            }
        }
        if !c.locks.is_empty() {
            c.rules.insert("L2");
        }
    }
    // Locked connects: of a device that is a case, its own; of another one, hit by a case's address lock; else alone.
    let mut hits: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut alone: BTreeMap<(String, String), u64> = BTreeMap::new();
    for g in d.groups.iter().filter(|g| is_locked(g)) {
        let Some(t) = time::parse(&g.t) else { continue };
        if let Some(c) = cases.get_mut(&g.fp) {
            c.locked_n += g.n;
            continue;
        }
        let by = cases.iter().find(|(_, c)| {
            c.locks.iter().any(|l| {
                l.kind == "ip" && l.ip.as_deref() == Some(g.ip.as_str()) && time::parse(&l.t).is_some_and(|lt| t + SLOT >= lt && t <= lt.saturating_add(l.secs).saturating_add(SLOT))
            })
        });
        match by {
            Some((cause, _)) => {
                hits.entry(cause.clone()).or_default().insert(g.fp.clone());
            }
            None => *alone.entry((g.fp.clone(), g.ip.clone())).or_insert(0) += g.n,
        }
    }
    // A lockout no case explains: of a device's own key, that device's; of an address, someone else's.
    let mut own_locks: BTreeMap<String, Vec<Lockout>> = BTreeMap::new();
    let mut other_locks: BTreeMap<String, Vec<Lockout>> = BTreeMap::new();
    for l in d.lockouts.iter().enumerate().filter(|(i, _)| !used[*i]).map(|(_, l)| l) {
        match (l.kind.as_str(), &l.fp, &l.ip) {
            ("fp", Some(fp), _) => own_locks.entry(fp.clone()).or_default().push(l.clone()),
            (_, _, Some(ip)) => other_locks.entry(ip.clone()).or_default().push(l.clone()),
            _ => {}
        }
    }
    for ((fp, ip), n) in std::mem::take(&mut alone) {
        if own_locks.contains_key(&fp) || ips.contains_key(fp.as_str()) {
            let c = cases.entry(fp.clone()).or_default();
            c.rules.insert("L2");
            c.locked_n += n;
            c.ips.entry(ip).or_insert(0);
        } else {
            alone.insert((fp, ip), n);
        }
    }
    for (fp, locks) in own_locks {
        let c = cases.entry(fp).or_default();
        c.rules.insert("L2");
        for l in locks {
            if let Some(t) = time::parse(&l.t) {
                c.seen(t);
            }
            c.locks.push(l);
        }
    }
    for c in cases.values_mut() {
        if c.first.is_none() {
            // Only locked connects: they are all this case has of time.
            c.first = Some(since);
            c.last = Some(since);
        }
    }

    let mut findings: Vec<Finding> = Vec::new();
    for (fp, c) in &cases {
        findings.push(device_finding(fp, c, subject(fp), hits.get(fp), &subject, source));
    }
    // Someone else on the same public address: every IP with such locks or locked devices of this tenant.
    let mut other_ips: BTreeSet<String> = other_locks.keys().cloned().collect();
    other_ips.extend(alone.keys().map(|(_, ip)| ip.clone()));
    for ip in other_ips {
        let locks = other_locks.get(&ip).cloned().unwrap_or_default();
        let hit: Vec<Subject> = alone.keys().filter(|(_, i)| *i == ip).map(|(fp, _)| subject(fp)).collect();
        let n: u64 = alone.iter().filter(|((_, i), _)| *i == ip).map(|(_, n)| *n).sum();
        findings.push(other_finding(&ip, &locks, hit, n, since, source));
    }
    findings.sort_by(|a, b| crate::finding::rank(&b.level).cmp(&crate::finding::rank(&a.level)).then(a.first.cmp(&b.first)).then(a.id.cmp(&b.id)));
    let mut coverage = Vec::new();
    if d.truncated {
        coverage.push("中继摘要只拿到一部分（记录太多）".to_string());
    }
    if d.lost > 0 {
        coverage.push(format!("中继有 {} 条记录没记进摘要（太多了）", d.lost));
    }
    Report { findings, coverage }
}

fn level_of(rule: &str, mine: bool, c: &Case) -> &'static str {
    match rule {
        "L1" if mine => MEDIUM,
        "L2" => MEDIUM,
        "L3" if c.key_running => MEDIUM,
        "L3" => LOW,
        "L5" if c.revoked_day_max > L5_HIGH => HIGH,
        "L5" | "A5" | "A6" => MEDIUM,
        _ => HIGH,
    }
}

fn effect_of(locks: &[Lockout], hit: Vec<Subject>, other_cause: bool) -> Option<Effect> {
    if locks.is_empty() && hit.is_empty() && !other_cause {
        return None;
    }
    // The address's key when there is one (it is what locks the family), else the device's own.
    let by_ip: Vec<&Lockout> = locks.iter().filter(|l| l.kind == "ip").collect();
    let by_fp: Vec<&Lockout> = locks.iter().filter(|l| l.kind != "ip").collect();
    let (key, chosen) = if by_ip.is_empty() { ("fp", by_fp) } else { ("ip", by_ip) };
    // Of an address: each IP's waves on their own.
    let mut per_key: BTreeMap<String, Vec<&Lockout>> = BTreeMap::new();
    for l in chosen {
        per_key.entry(l.ip.clone().or(l.fp.clone()).unwrap_or_default()).or_default().push(l);
    }
    let ws: Vec<Wave> = per_key.values().flat_map(|v| waves(v)).collect();
    Some(Effect {
        key: key.into(),
        waves: ws.len() as u32,
        max_secs: ws.iter().map(|w| w.max_secs).max().unwrap_or(0),
        total_secs: ws.iter().fold(0u64, |a, w| a.saturating_add(w.total_secs)),
        hit,
        other_cause,
    })
}

/// How the owner revokes the device of fingerprint `fp` (P4): on a computer of the family, in the app or with the CLI (by
/// the fingerprint's first 8 digits); the relay's admin last.
pub(crate) fn revoke_line(fp: &str) -> String {
    let fp8: String = fp.chars().take(8).collect();
    format!("在电脑上的 rApp 里打开这条发现，点「吊销这台」；或者在电脑上跑 rapp sec revoke {fp8}；也可以让中继管理员来做")
}

fn device_finding(fp: &str, c: &Case, s: Subject, hit: Option<&BTreeSet<String>>, subject: &dyn Fn(&str) -> Subject, source: &str) -> Finding {
    let mine = s.mine;
    let lead = c
        .rules
        .iter()
        .copied()
        .max_by(|a, b| crate::finding::rank(level_of(a, mine, c)).cmp(&crate::finding::rank(level_of(b, mine, c))).then(b.cmp(a)))
        .unwrap_or("L2");
    let level = level_of(lead, mine, c);
    let first = c.first.unwrap_or(0);
    let last = c.last.unwrap_or(first);
    let target = c.fails.iter().max_by_key(|(to, n)| (**n, std::cmp::Reverse((*to).clone()))).map(|(to, _)| to.clone()).filter(|t| !t.is_empty());
    let fails: u64 = c.fails.values().sum();
    let (count, of) = match lead {
        "L3" => (c.key_changed, Some("L3")),
        "L5" => (c.revoked, Some("L5")),
        "A5" => (c.moved, Some("A5")),
        "A6" => (c.taken, Some("A6")),
        _ if fails > 0 => (fails, Some("fails")),
        _ if c.enrolls > 0 => (c.enrolls, Some("L4")),
        // Locked connects have no hours of their own here: the book merges these as before.
        _ => (c.locked_n.max(c.locks.len() as u64), None),
    };
    let by_hour = of.and_then(|w| c.by.get(w)).map(|v| crate::finding::by_hour(v.iter().copied())).unwrap_or_default();
    let ip = c.ips.iter().max_by_key(|(_, n)| **n).map(|(ip, _)| ip.clone()).or(c.enroll_ip.clone());
    let hit: Vec<Subject> = hit.map(|h| h.iter().map(|f| subject(f)).collect()).unwrap_or_default();
    let effect = effect_of(&c.locks, hit, false);
    let who = s.who();
    let waves = effect.as_ref().map_or(0, |e| e.waves);
    let locked_text = match effect.as_ref().map(|e| e.key.as_str()) {
        Some("ip") if waves > 0 => format!("，把家里的网连累锁了 {waves} 次"),
        Some(_) if waves > 0 => format!("，自己被中继锁了 {waves} 次"),
        _ => String::new(),
    };
    let to = target.clone().unwrap_or_default();
    let (title, hint, fix, actions): (String, Option<&str>, String, &[&str]) = match lead {
        "L1" if mine => (
            format!("{who} 一直在连一个已经不存在的编号{locked_text}"),
            Some("多半是设置错了"),
            format!("在 {who} 上打开设备列表，删掉这个编号（{to}），或者重新添加那台电脑"),
            &["正常", "30 天别报", "吊销这台"],
        ),
        "L1" => (
            format!("一台不认得的设备一直在连一个不存在的编号{locked_text}"),
            None,
            revoke_line(fp),
            &["正常", "30 天别报", "吊销这台"],
        ),
        "A3" => (
            format!("{who} 在 10 分钟里连了 {} 个不存在的编号，像是在扫编号{locked_text}", c.a3_ids),
            None,
            format!("是你的设备就看看它存着的设备列表；不是的话，{}", revoke_line(fp)),
            &["正常", "吊销这台", "稍后再说"],
        ),
        "L3" => (
            format!("{who} 还拿着旧的入网 key，{count} 次都没连上"),
            None,
            "这台还拿着旧 key，在它上面重新输入入网 key".to_string(),
            &["正常", "30 天别报"],
        ),
        "L5" => (
            format!("吊销过的 {who} 又来连了 {count} 次"),
            None,
            "它还开着，在那台设备上退出 rApp 或卸载".to_string(),
            &["正常", "30 天别报"],
        ),
        "A5" => (
            format!("{who} 换了一家：用另一家的入网 key 入了网"),
            None,
            "是你拿另一家的 key 入的网就不用管".to_string(),
            &["正常", "吊销这台", "稍后再说"],
        ),
        "A6" => {
            let id = c.taken_id.clone().unwrap_or_default();
            let owner = match c.taken_of.as_deref().and_then(|o| subject(o).name) {
                Some(name) => format!("{name}（编号 {id}）"),
                None => format!("编号 {id}"),
            };
            (format!("{who} 想用 {owner} 的编号"), None, "这台需要重新生成编号".to_string(), &["正常", "30 天别报"])
        }
        "L4" => (
            "有一台新设备加入了你的网，是你加的吗？".to_string(),
            None,
            format!("是你加的就不用管。不是的话，{}", revoke_line(fp)),
            &["是我加的", "吊销这台", "稍后再说"],
        ),
        _ => (
            format!("{who} 被中继锁了{}", if waves > 0 { format!(" {waves} 波") } else { String::new() }),
            None,
            "等锁自己解开；一直被锁就看看这台设备存着的设备列表".to_string(),
            &["正常", "30 天别报"],
        ),
    };
    let subject_key = s.fp8.clone().unwrap_or_else(|| ip.as_deref().map(ip2).unwrap_or_default());
    let day = time::day(first);
    Finding {
        id: finding_id(lead, &subject_key, &day),
        rule: c.rules.iter().map(|r| r.to_string()).collect(),
        level: level.into(),
        title,
        hint: hint.map(String::from),
        subject: s,
        from: ip.map(|ip| From { ip2: ip2(&ip), ip }),
        target,
        count,
        first: time::format(first),
        last: time::format(last),
        effect,
        evidence: vec![Evidence { source: source.into(), date: day, n: count }],
        fix: Some(fix),
        actions: actions.iter().map(|a| a.to_string()).collect(),
        state: "新".into(),
        scope: None,
        note: None,
        segs: crate::finding::segs_of(c.times.iter().copied()),
        quiet_until: None,
        scopes: Default::default(),
        by_hour,
    }
}

fn other_finding(ip: &str, locks: &[Lockout], hit: Vec<Subject>, locked_n: u64, since: u64, source: &str) -> Finding {
    let times: Vec<u64> = locks.iter().filter_map(|l| time::parse(&l.t)).collect();
    let first = times.iter().copied().min().unwrap_or(since);
    let last = times.iter().copied().max().unwrap_or(first);
    let count = locked_n.max(locks.len() as u64);
    let day = time::day(first);
    Finding {
        id: finding_id("L2", &ip2(ip), &day),
        rule: vec!["L2".into()],
        level: MEDIUM.into(),
        title: "同一个公网 IP 上别的连接出错（不是你家的设备），你家的设备跟着被锁了".into(),
        hint: None,
        subject: Subject::default(),
        from: Some(From { ip: ip.into(), ip2: ip2(ip) }),
        target: None,
        count,
        first: time::format(first),
        last: time::format(last),
        effect: effect_of(locks, hit, true),
        evidence: vec![Evidence { source: source.into(), date: day, n: count }],
        fix: Some("等锁自己解开；中继升级以后，别人的错不会再连累你家的设备".into()),
        actions: vec!["正常".into(), "30 天别报".into()],
        state: "新".into(),
        scope: None,
        note: None,
        segs: crate::finding::segs_of(times.iter().copied()),
        quiet_until: None,
        scopes: Default::default(),
        by_hour: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::digest::Lockout;

    fn lock(t: u64, secs: u64) -> Lockout {
        Lockout { t: time::format(t), kind: "ip".into(), fp: None, ip: Some("1.2.3.4".into()), secs }
    }

    #[test]
    fn waves_count_by_120s_gap() {
        let t0 = 1_798_438_200;
        // 1, 2, 4 s in a row: one wave; then 10 minutes later another.
        let ls = [lock(t0, 1), lock(t0 + 3, 2), lock(t0 + 8, 4), lock(t0 + 600, 1), lock(t0 + 600 + 1 + 119, 2)];
        let refs: Vec<&Lockout> = ls.iter().collect();
        let w = waves(&refs);
        assert_eq!(w.len(), 2, "{w:?}");
        assert_eq!((w[0].max_secs, w[0].total_secs), (4, 7));
        assert_eq!((w[1].max_secs, w[1].total_secs), (2, 3));
        let late = [lock(t0, 1), lock(t0 + 1 + 121, 1)];
        assert_eq!(waves(&late.iter().collect::<Vec<_>>()).len(), 2);
        // Whatever an export says, no overflow.
        let huge = [lock(t0, u64::MAX), lock(t0 + 1, u64::MAX)];
        assert_eq!(waves(&huge.iter().collect::<Vec<_>>())[0].total_secs, u64::MAX);
    }
}
