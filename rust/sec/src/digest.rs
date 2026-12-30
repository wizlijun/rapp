//! A tenant's digest (spec §7.1): what the relay saw of one tenant's devices, counted, never its raw lines.
//!
//! The relay keeps one `Tally` per tenant in memory for 48 hours, fed every line it audits for that tenant, and answers
//! `audit_digest` from it. An admin's export of the audit (`rapp-relay audit`, one JSON line each) gives the same
//! digest through `from_export`, for `rapp sec scan --relay-audit`.

use crate::time;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How far back a digest reaches (spec §7.1: `since` at most 2880 minutes).
pub const KEEP_SECS: u64 = 48 * 3600;
pub const MAX_SINCE_MIN: u32 = 2880;
/// Groups in one reply; the rest follow with `cursor`.
pub const PAGE: usize = 2000;
/// Lines kept of each list (`enrolls`, `lockouts`, `revoked`) and groups a tally holds at most: a device that floods
/// its tenant's audit cannot grow the relay's memory without bound. What does not fit is counted in `lost`.
pub const MAX_LIST: usize = 2000;
pub const MAX_GROUPS: usize = 100_000;

/// Connections counted in one 10-minute slot: by event, result, device, public IP (no port) and target ID.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// The slot's start.
    pub t: String,
    pub ev: String,
    pub result: String,
    pub fp: String,
    pub ip: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub n: u64,
}

/// One device enrolled in the tenant (from the relay's registry; from `register` lines in an export).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub fp: String,
    #[serde(default)]
    pub id: Option<String>,
    /// None: it was there before anything the digest covers.
    #[serde(default)]
    pub enrolled_at: Option<String>,
    #[serde(default)]
    pub revoked: bool,
    /// `computer` or `phone`, as the device first said in `register`; None: it never said (or an older relay).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Enroll {
    pub t: String,
    pub fp: String,
    pub ip: String,
    pub result: String,
}

/// A key the relay locked: `kind` `fp` (a device's own) or `ip` (a public address's, which every device behind it
/// shares).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Lockout {
    pub t: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
    pub secs: u64,
}

/// A revoked device that came back and was turned away at the handshake.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Revoked {
    pub t: String,
    pub fp: String,
    pub ip: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Digest {
    /// The window's start.
    #[serde(default)]
    pub since: String,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub enrolls: Vec<Enroll>,
    #[serde(default)]
    pub lockouts: Vec<Lockout>,
    #[serde(default)]
    pub revoked: Vec<Revoked>,
    /// Ask again with this for the next page of `groups`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    #[serde(default)]
    pub truncated: bool,
    /// Lines the tally could not keep (its caps).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lost: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Digest {
    /// Drops what happened before `secs` (an export covers more than was asked for).
    pub fn keep_since(&mut self, secs: u64) {
        let after = |t: &str| time::parse(t).is_some_and(|t| t >= secs);
        let slot = time::slot(secs);
        self.groups.retain(|g| time::parse(&g.t).is_some_and(|t| t >= slot));
        self.enrolls.retain(|e| after(&e.t));
        self.lockouts.retain(|e| after(&e.t));
        self.revoked.retain(|e| after(&e.t));
        self.since = time::format(secs);
    }

    /// Adds the next page's groups (the lists come with the first page only).
    pub fn extend(&mut self, next: Digest) {
        self.groups.extend(next.groups);
        self.cursor = next.cursor;
        self.truncated = next.truncated;
        self.lost = self.lost.max(next.lost);
    }
}

/// `27.38.1.2` of `27.38.1.2:5000`, `2408:8000::1` of `[2408:8000::1]:5000`; what has no port stays as it is.
pub fn ip_of(from: &str) -> String {
    if let Some(rest) = from.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(rest).to_string();
    }
    match from.rsplit_once(':') {
        Some((ip, port)) if !ip.contains(':') && port.bytes().all(|b| b.is_ascii_digit()) => ip.to_string(),
        _ => from.to_string(),
    }
}

/// The two leading parts of an address (spec Q3: only these are compared): `27.38.x.x`, `2408:8000::x`.
pub fn ip2(ip: &str) -> String {
    if ip.contains(':') {
        let parts: Vec<&str> = ip.split(':').filter(|p| !p.is_empty()).take(2).collect();
        format!("{}::x", parts.join(":"))
    } else {
        let parts: Vec<&str> = ip.split('.').take(2).collect();
        format!("{}.x.x", parts.join("."))
    }
}

type Key = (u64, String, String, String, String, Option<String>);

/// What a device asked for, as counted: an ID, or `<bad>` for anything else (a device chooses this text, and one
/// that sends kilobytes of made-up IDs must not grow the relay's memory or the digest by that much).
pub fn norm_to(to: &str) -> String {
    let ok = to.len() == 9 && to.bytes().all(|b| b.is_ascii_digit());
    if ok { to.to_string() } else { "<bad>".to_string() }
}

/// `locked, retry in 12s` counts as `locked`: one group, whatever the seconds.
pub fn norm_result(r: &str) -> String {
    if r.starts_with("locked") {
        "locked".into()
    } else {
        r.chars().take(32).collect()
    }
}

/// One tenant's counts over the last 48 hours, in memory (the relay holds one per tenant).
#[derive(Default, Debug, Clone)]
pub struct Tally {
    groups: BTreeMap<Key, u64>,
    enrolls: Vec<(u64, Enroll)>,
    lockouts: Vec<(u64, Lockout)>,
    revoked: Vec<(u64, Revoked)>,
    lost: u64,
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_string()
}

fn push_capped<T>(list: &mut Vec<(u64, T)>, t: u64, item: T, lost: &mut u64) {
    if list.len() >= MAX_LIST {
        list.remove(0);
        *lost += 1;
    }
    list.push((t, item));
}

impl Tally {
    /// Counts one audit line of the tenant. Lines it has no use for, or without a time, are left out.
    pub fn add(&mut self, line: &Value) {
        let Some(t) = line["t"].as_str().and_then(time::parse) else { return };
        let ev = line["ev"].as_str().unwrap_or_default();
        match ev {
            "register" | "connect" | "relayed" | "device_moved" => {
                let to = match ev {
                    "register" => line["id"].as_str(),
                    "device_moved" => None,
                    _ => line["to"].as_str(),
                };
                // A relayed line of a splice has no result: it got through.
                let result = line["result"].as_str().unwrap_or(if ev == "device_moved" { "moved" } else { "ok" });
                let key = (time::slot(t), ev.to_string(), norm_result(result), s(line, "fp"), ip_of(&s(line, "from")), to.map(norm_to));
                if !self.groups.contains_key(&key) && self.groups.len() >= MAX_GROUPS {
                    self.lost += 1;
                    return;
                }
                *self.groups.entry(key).or_insert(0) += 1;
            }
            "enroll" => {
                let e = Enroll { t: time::format(t), fp: s(line, "fp"), ip: ip_of(&s(line, "from")), result: s(line, "result") };
                push_capped(&mut self.enrolls, t, e, &mut self.lost);
            }
            "lockout" => {
                let kind = line["kind"].as_str().unwrap_or("fp").to_string();
                let l = Lockout {
                    t: time::format(t),
                    kind,
                    fp: line["fp"].as_str().map(String::from),
                    ip: line["ip"].as_str().map(String::from),
                    secs: line["secs"].as_u64().unwrap_or(0),
                };
                push_capped(&mut self.lockouts, t, l, &mut self.lost);
            }
            "revoked" => {
                let r = Revoked { t: time::format(t), fp: s(line, "fp"), ip: ip_of(&s(line, "from")) };
                push_capped(&mut self.revoked, t, r, &mut self.lost);
            }
            _ => {}
        }
    }

    /// Forgets what is older than `KEEP_SECS` before `now`, and the count of lines not kept (it said so for a while).
    pub fn prune(&mut self, now: u64) {
        self.lost = 0;
        let cut = time::slot(now.saturating_sub(KEEP_SECS));
        self.groups.retain(|k, _| k.0 >= cut);
        let cut = now.saturating_sub(KEEP_SECS);
        self.enrolls.retain(|e| e.0 >= cut);
        self.lockouts.retain(|e| e.0 >= cut);
        self.revoked.retain(|e| e.0 >= cut);
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.enrolls.is_empty() && self.lockouts.is_empty() && self.revoked.is_empty()
    }

    /// What happened from `since` on: at most `page` groups after `cursor` (the last group the page before gave),
    /// oldest slot first; the lists only with the first page. `devices` is the caller's to fill. A cursor that does not
    /// read as one starts from the beginning.
    pub fn digest(&self, since: u64, cursor: Option<&str>, page: usize) -> Digest {
        use std::ops::Bound;
        let after: Option<Key> = cursor.and_then(|c| c.strip_prefix("k:")).and_then(|j| serde_json::from_str(j).ok());
        let start = time::slot(since);
        let lower = match &after {
            Some(k) => Bound::Excluded(k.clone()),
            None => Bound::Included((start, String::new(), String::new(), String::new(), String::new(), None)),
        };
        let mut groups = Vec::new();
        let mut more = false;
        let mut last: Option<&Key> = None;
        for (k, n) in self.groups.range((lower, Bound::Unbounded)).filter(|(k, _)| k.0 >= start) {
            if groups.len() == page {
                more = true;
                break;
            }
            let (t, ev, result, fp, ip, to) = k;
            groups.push(Group { t: time::format(*t), ev: ev.clone(), result: result.clone(), fp: fp.clone(), ip: ip.clone(), to: to.clone(), n: *n });
            last = Some(k);
        }
        let first = after.is_none();
        Digest {
            since: time::format(since),
            enrolls: if first { self.enrolls.iter().filter(|e| e.0 >= since).map(|e| e.1.clone()).collect() } else { Vec::new() },
            lockouts: if first { self.lockouts.iter().filter(|e| e.0 >= since).map(|e| e.1.clone()).collect() } else { Vec::new() },
            revoked: if first { self.revoked.iter().filter(|e| e.0 >= since).map(|e| e.1.clone()).collect() } else { Vec::new() },
            cursor: if more { last.and_then(|k| serde_json::to_string(k).ok()).map(|j| format!("k:{j}")) } else { None },
            truncated: more,
            groups,
            devices: Vec::new(),
            lost: self.lost,
        }
    }
}

/// The digest of `tenant` in an admin's export of the relay's audit (`rapp-relay audit`, every directory: lines of
/// several tenants and the relay's own). `tenant` None: the only tenant in it. Returns the digest and the tenant.
///
/// The relay's own `lockout` lines name no tenant: one of key `fp:<fp>` is this tenant's when the device is; one of
/// an IP (`ip:<ip>`, or a bare address for a wrong key) is when this tenant's devices connected from that address
/// within 10 minutes of it (spec §7.4). Devices come from `register` lines; one first seen enrolling (`enroll` ok
/// before any other line of it) has that as `enrolled_at`, the others were there before.
pub fn from_export(lines: &[Value], tenant: Option<&str>) -> Result<(Digest, String), String> {
    let tenants: BTreeSet<&str> = lines.iter().filter_map(|l| l["tenant"].as_str()).collect();
    let tenant = match tenant {
        Some(t) => {
            if !tenants.contains(t) {
                return Err(format!("导出的审计里没有这一家（{t}）"));
            }
            t.to_string()
        }
        None => match tenants.len() {
            0 => return Err("导出的审计里没有哪一家的记录：导出时不要只导出中继自己的（--tenant relay）".into()),
            1 => tenants.iter().next().map(|t| t.to_string()).unwrap_or_default(),
            n => return Err(format!("导出的审计里有 {n} 家，用 --tenant 指定是哪一家")),
        },
    };
    let mut timed: Vec<(u64, &Value)> = lines.iter().filter_map(|l| Some((l["t"].as_str().and_then(time::parse)?, l))).collect();
    timed.sort_by_key(|(t, _)| *t);
    let mine: Vec<(u64, &Value)> = timed.iter().filter(|(_, l)| l["tenant"].as_str() == Some(tenant.as_str())).cloned().collect();
    let mut tally = Tally::default();
    let mut ids: HashMap<String, String> = HashMap::new();
    let mut first_seen: HashMap<String, (u64, bool)> = HashMap::new();
    let mut from_ip: Vec<(u64, String)> = Vec::new();
    for (t, l) in &mine {
        tally.add(l);
        let (ev, fp) = (l["ev"].as_str().unwrap_or_default(), s(l, "fp"));
        if fp.is_empty() {
            continue;
        }
        let enrolled = ev == "enroll" && l["result"] == "ok";
        first_seen.entry(fp.clone()).or_insert((*t, enrolled));
        if ev == "register" && matches!(l["result"].as_str(), Some("new" | "ok" | "replaced")) {
            if let Some(id) = l["id"].as_str() {
                ids.insert(fp.clone(), id.to_string());
            }
        }
        if matches!(ev, "connect" | "relayed" | "register") {
            from_ip.push((*t, ip_of(&s(l, "from"))));
        }
    }
    let fps: BTreeSet<String> = first_seen.keys().cloned().collect();
    // A relay from 2026-12-28 on writes each lock into the tenant's audit too: then its own lines are the ones to read
    // (the relay's would count every lock twice).
    let has_own_locks = !tally.lockouts.is_empty();
    for (t, l) in timed.iter().filter(|(_, l)| !has_own_locks && l["tenant"].is_null() && l["ev"] == "lockout") {
        let key = s(l, "key");
        let secs = l["secs"].as_u64().unwrap_or(0);
        let lock = if let Some(fp) = key.strip_prefix("fp:") {
            fps.contains(fp).then(|| Lockout { t: time::format(*t), kind: "fp".into(), fp: Some(fp.into()), ip: None, secs })
        } else if let Some(ip) = key.strip_prefix("ip:") {
            let near = from_ip.iter().any(|(at, from)| from == ip && at.abs_diff(*t) <= time::SLOT);
            near.then(|| Lockout { t: time::format(*t), kind: "ip".into(), fp: None, ip: Some(ip.to_string()), secs })
        } else {
            // A bare address: a wrong key on `enroll` locked it, which keeps no device from connecting.
            None
        };
        if let Some(lock) = lock {
            tally.lockouts.push((*t, lock));
        }
    }
    tally.lockouts.sort_by_key(|l| l.0);
    let since = timed.first().map(|(t, _)| *t).unwrap_or(0);
    let mut d = tally.digest(since, None, usize::MAX);
    d.devices = fps
        .iter()
        .map(|fp| {
            let (t, enrolled) = first_seen[fp];
            Device { fp: fp.clone(), id: ids.get(fp).cloned(), enrolled_at: enrolled.then(|| time::format(t)), revoked: false, kind: None }
        })
        .collect();
    Ok((d, tenant))
}

/// The tenant whose lines name device `fp` (this machine's own, to pick its family out of an export of several).
pub fn tenant_of(lines: &[Value], fp: &str) -> Option<String> {
    // The latest: a device that moved lives in the family it moved to.
    lines.iter().rev().find(|l| l["fp"].as_str() == Some(fp) && l["tenant"].is_string()).and_then(|l| l["tenant"].as_str()).map(String::from)
}

/// The lines of an export file: one JSON object a line; blank lines and lines that are not one are skipped.
pub fn parse_lines(text: &str) -> Vec<Value> {
    text.lines().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()).filter(Value::is_object).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: u64 = 1_798_438_200; // 2026-12-28T06:10:00Z

    fn line(t: u64, ev: &str, fields: Value) -> Value {
        let mut v = fields;
        v["t"] = time::format(t).into();
        v["ev"] = ev.into();
        v
    }

    #[test]
    fn ip_of_strips_port() {
        assert_eq!(ip_of("27.38.1.2:5000"), "27.38.1.2");
        assert_eq!(ip_of("[2408:8000::1]:5"), "2408:8000::1");
        assert_eq!(ip_of("27.38.1.2"), "27.38.1.2");
        assert_eq!(ip2("27.38.1.2"), "27.38.x.x");
        assert_eq!(ip2("2408:8000:1:2::1"), "2408:8000::x");
    }

    #[test]
    fn tally_groups_by_ten_minutes() {
        let mut t = Tally::default();
        let c = |at| line(at, "connect", json!({"fp": "aa", "from": "1.2.3.4:9", "to": "512345678", "result": "unknown id"}));
        t.add(&c(T0 + 120));
        t.add(&c(T0 + 540));
        t.add(&c(T0 + 660));
        t.add(&json!({"ev": "connect"})); // no time: left out
        let d = t.digest(T0, None, PAGE);
        assert_eq!(d.groups.len(), 2);
        assert_eq!((d.groups[0].t.as_str(), d.groups[0].n), ("2026-12-28T06:10:00Z", 2));
        assert_eq!(d.groups[0].ip, "1.2.3.4");
        assert_eq!(d.groups[0].to.as_deref(), Some("512345678"));
        assert_eq!(d.groups[1].n, 1);
        assert!(!d.truncated && d.cursor.is_none());
    }

    #[test]
    fn relayed_splices_count_as_ok_and_lists_are_kept() {
        let mut t = Tally::default();
        t.add(&line(T0, "relayed", json!({"fp": "aa", "from": "1.2.3.4:9", "to": "123456789", "secs": 3.0})));
        t.add(&line(T0, "enroll", json!({"fp": "bb", "from": "5.6.7.8:1", "result": "ok"})));
        t.add(&line(T0, "lockout", json!({"kind": "fp", "fp": "aa", "secs": 1})));
        t.add(&line(T0, "revoked", json!({"fp": "cc", "from": "9.9.9.9:2"})));
        let d = t.digest(T0, None, PAGE);
        assert_eq!(d.groups[0].result, "ok");
        assert_eq!(d.enrolls[0].ip, "5.6.7.8");
        assert_eq!(d.lockouts[0].secs, 1);
        assert_eq!(d.revoked[0].fp, "cc");
    }

    #[test]
    fn digest_pages_with_cursor() {
        let mut t = Tally::default();
        for i in 0..2500u64 {
            t.add(&line(T0, "connect", json!({"fp": format!("{i:04}"), "from": "1.2.3.4:9", "to": "512345678", "result": "unknown id"})));
        }
        t.add(&line(T0, "enroll", json!({"fp": "bb", "from": "5.6.7.8:1", "result": "ok"})));
        let a = t.digest(T0, None, 2000);
        assert_eq!(a.groups.len(), 2000);
        assert!(a.truncated);
        assert_eq!(a.enrolls.len(), 1);
        let b = t.digest(T0, a.cursor.as_deref(), 2000);
        assert_eq!(b.groups.len(), 500);
        assert!(!b.truncated && b.cursor.is_none());
        assert!(b.enrolls.is_empty(), "lists come with the first page only");
        let mut all = a.clone();
        all.extend(b);
        let fps: BTreeSet<_> = all.groups.iter().map(|g| g.fp.clone()).collect();
        assert_eq!(fps.len(), 2500);
    }

    #[test]
    fn tally_prunes_after_48h() {
        let mut t = Tally::default();
        t.add(&line(T0, "connect", json!({"fp": "aa", "from": "1.2.3.4:9", "to": "1", "result": "bad id"})));
        t.add(&line(T0, "enroll", json!({"fp": "bb", "from": "5.6.7.8:1", "result": "ok"})));
        t.prune(T0 + KEEP_SECS - 1);
        assert!(!t.is_empty());
        t.prune(T0 + KEEP_SECS + time::SLOT);
        assert!(t.is_empty());
    }

    #[test]
    fn made_up_ids_and_lock_seconds_do_not_grow_the_tally() {
        let mut t = Tally::default();
        for i in 0..50u64 {
            let to = format!("{}{}", "9".repeat(4000), i);
            t.add(&line(T0, "connect", json!({"fp": "aa", "from": "1.2.3.4:9", "to": to, "result": "bad id"})));
            t.add(&line(T0, "connect", json!({"fp": "aa", "from": "1.2.3.4:9", "to": "512345678", "result": format!("locked, retry in {i}s")})));
        }
        let d = t.digest(T0, None, PAGE);
        assert_eq!(d.groups.len(), 2, "{:?}", d.groups.iter().map(|g| (&g.to, &g.result)).collect::<Vec<_>>());
        assert!(d.groups.iter().any(|g| g.to.as_deref() == Some("<bad>") && g.n == 50));
        assert!(d.groups.iter().any(|g| g.result == "locked" && g.n == 50));
    }

    #[test]
    fn a_page_goes_on_after_the_last_group_even_when_more_come_in() {
        let mut t = Tally::default();
        let c = |fp: &str| line(T0, "connect", json!({"fp": fp, "from": "1.2.3.4:9", "to": "512345678", "result": "unknown id"}));
        for fp in ["b", "d", "f"] {
            t.add(&c(fp));
        }
        let a = t.digest(T0, None, 2);
        assert_eq!(a.groups.iter().map(|g| g.fp.as_str()).collect::<Vec<_>>(), ["b", "d"]);
        // One that sorts first comes in between the pages: the next page neither repeats nor skips.
        t.add(&c("a"));
        let b = t.digest(T0, a.cursor.as_deref(), 2);
        assert_eq!(b.groups.iter().map(|g| g.fp.as_str()).collect::<Vec<_>>(), ["f"]);
        assert!(t.digest(T0, Some("k:junk"), 10).groups.len() == 4, "a cursor that does not read starts over");
    }

    #[test]
    fn export_reads_a_new_relays_own_lockouts_once_and_no_bare_address() {
        let lines = vec![
            line(T0, "connect", json!({"tenant": "default", "fp": "f1", "from": "27.38.1.2:5", "to": "512345678", "result": "unknown id"})),
            line(T0 + 5, "lockout", json!({"tenant": "default", "kind": "fp", "fp": "f1", "secs": 1})),
            line(T0 + 5, "lockout", json!({"key": "fp:f1", "secs": 1})),
            line(T0 + 6, "lockout", json!({"key": "27.38.1.2", "secs": 1})),
        ];
        let (d, _) = from_export(&lines, None).unwrap();
        assert_eq!(d.lockouts.len(), 1, "{:?}", d.lockouts);
        let old = vec![lines[0].clone(), lines[3].clone()];
        let (d, _) = from_export(&old, None).unwrap();
        assert!(d.lockouts.is_empty(), "a wrong key's lock on an address locks no connect: {:?}", d.lockouts);
    }

    #[test]
    fn lost_is_said_until_the_next_prune() {
        let mut t = Tally::default();
        for i in 0..(MAX_LIST + 1) {
            t.add(&line(T0, "enroll", json!({"fp": format!("{i}"), "from": "5.6.7.8:1", "result": "bad key"})));
        }
        assert_eq!(t.digest(T0, None, PAGE).lost, 1);
        t.prune(T0 + 60);
        assert_eq!(t.digest(T0, None, PAGE).lost, 0);
    }

    #[test]
    fn caps_hold_memory() {
        let mut t = Tally::default();
        for i in 0..(MAX_LIST + 5) {
            t.add(&line(T0, "enroll", json!({"fp": format!("{i}"), "from": "5.6.7.8:1", "result": "bad key"})));
        }
        let d = t.digest(T0, None, PAGE);
        assert_eq!(d.enrolls.len(), MAX_LIST);
        assert_eq!(d.lost, 5);
    }

    #[test]
    fn export_skips_junk_lines() {
        let text = "\n not json\n[1,2]\n{\"t\":\"2026-12-28T06:10:00Z\",\"ev\":\"connect\",\"tenant\":\"default\"}\n";
        assert_eq!(parse_lines(text).len(), 1);
    }

    #[test]
    fn export_picks_only_this_tenant() {
        let a = "a".repeat(64);
        let lines = vec![
            line(T0, "register", json!({"tenant": "default", "fp": "f1", "id": "938893344", "from": "27.38.1.2:5", "result": "ok"})),
            line(T0 + 10, "connect", json!({"tenant": "default", "fp": "f1", "from": "27.38.1.2:5", "to": "512345678", "result": "unknown id"})),
            line(T0 + 10, "connect", json!({"tenant": a, "fp": "x1", "from": "8.8.8.8:5", "to": "512345678", "result": "unknown id"})),
            line(T0 + 20, "lockout", json!({"key": "ip:27.38.1.2", "secs": 1})),
            line(T0 + 20, "lockout", json!({"key": "ip:8.8.8.8", "secs": 1})),
            line(T0 + 20, "lockout", json!({"key": "fp:f1", "secs": 1})),
            line(T0 + 20, "lockout", json!({"key": "fp:x1", "secs": 1})),
        ];
        assert!(from_export(&lines, None).is_err(), "two tenants: which one is ambiguous");
        assert_eq!(tenant_of(&lines, "x1"), Some(a.clone()));
        assert_eq!(tenant_of(&lines, "f1").as_deref(), Some("default"));
        assert_eq!(tenant_of(&lines, "zz"), None);
        let (d, t) = from_export(&lines, Some("default")).unwrap();
        assert_eq!(t, "default");
        assert!(d.groups.iter().all(|g| g.fp == "f1"));
        assert_eq!(d.lockouts.len(), 2, "{:?}", d.lockouts);
        assert!(d.lockouts.iter().any(|l| l.kind == "ip" && l.ip.as_deref() == Some("27.38.1.2")));
        assert!(d.lockouts.iter().any(|l| l.kind == "fp" && l.fp.as_deref() == Some("f1")));
        assert_eq!(d.devices, vec![Device { fp: "f1".into(), id: Some("938893344".into()), enrolled_at: None, revoked: false, kind: None }]);
    }
}
