//! What each device usually does (spec §4.3), kept on the computer that sums up (`<RAPP_HOME>/local/sec/baseline.json`):
//! by fingerprint's start, the address ranges it came from, the hours of the week it was active at, the tiers it
//! used and the IDs it connected to. The baseline rules (`family`: L8, A1, A2) compare against it once it has 14 days.

use crate::digest::{ip2, Digest};
use crate::event::Tier;
use crate::local::Count;
use crate::time;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// How long the baseline learns before its rules say more than 低 (spec §4.3).
pub const LEARN_SECS: u64 = 14 * 86_400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Baseline {
    /// By fp8.
    #[serde(default)]
    pub devices: BTreeMap<String, Seen>,
    /// The oldest time learned from (seconds); 0: nothing yet.
    #[serde(default)]
    pub from: u64,
}

/// What one device was seen doing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    #[serde(default)]
    pub ip2: BTreeSet<String>,
    /// 0..168: weekday × 24 + hour, in the local time of the computer that sums up (`time::week_hour`).
    #[serde(default)]
    pub hours: BTreeSet<u8>,
    #[serde(default)]
    pub tiers: BTreeSet<Tier>,
    #[serde(default)]
    pub ids: BTreeSet<String>,
    /// When it was first learned (seconds); of a device the owner said 「是我加的」 of, when they said it.
    #[serde(default)]
    pub first: u64,
    /// The owner said 「是我加的」: it learns for `LEARN_SECS` from then on.
    #[serde(default)]
    pub mine: bool,
}

/// The tier a count's kind names: a tier's name, or `logs` (a read of the logs is the files tier); None for events.
pub fn tier_named(kind: &str) -> Option<Tier> {
    Some(match kind {
        "list" => Tier::List,
        "term" => Tier::Term,
        "screen" => Tier::Screen,
        "forward" => Tier::Forward,
        "files" | "logs" => Tier::Files,
        "settings" => Tier::Settings,
        _ => return None,
    })
}

/// Whether a count is of something the device did, not of something it was turned away from. A request (a tier's
/// kind) went through only when its result is `ok`: the ledger writes the error text of one that failed.
pub fn went_through(c: &Count) -> bool {
    if tier_named(&c.kind).is_some() {
        return c.result == "ok";
    }
    !c.result.starts_with("refused")
        && !matches!(c.kind.as_str(), "forward_refused" | "relay_revoked" | "relay_bad_key" | "password_locked")
}

fn fp8(fp: &str) -> String {
    fp.chars().take(8).collect()
}

impl Baseline {
    /// Learns `counts` (every computer's) and the relay's `d` (its connections that went through). `tz_min`: the
    /// local time's offset east of UTC of the computer that sums up; `skip`: fp8s not to learn (revoked devices, and
    /// those with a 高 the owner has not handled: an attack must not become usual).
    pub fn learn(&mut self, counts: &[Count], d: Option<&Digest>, tz_min: i32, skip: &BTreeSet<String>) {
        for c in counts {
            if c.fp8.is_empty() || skip.contains(&c.fp8) || !went_through(c) {
                continue;
            }
            let Some(t) = time::parse(&c.hour) else { continue };
            let s = self.seen(&c.fp8, t);
            if !c.ip2.is_empty() {
                s.ip2.insert(c.ip2.clone());
            }
            s.hours.insert(time::week_hour(t, tz_min));
            if let Some(tier) = tier_named(&c.kind) {
                s.tiers.insert(tier);
            }
        }
        let Some(d) = d else { return };
        for g in &d.groups {
            let f = fp8(&g.fp);
            if g.result != "ok" || f.is_empty() || skip.contains(&f) {
                continue;
            }
            let Some(t) = time::parse(&g.t) else { continue };
            let s = self.seen(&f, t);
            if !g.ip.is_empty() {
                s.ip2.insert(ip2(&g.ip));
            }
            s.hours.insert(time::week_hour(t, tz_min));
            if let Some(to) = g.to.as_ref().filter(|to| !to.is_empty()) {
                s.ids.insert(to.clone());
            }
        }
    }

    fn seen(&mut self, fp8: &str, t: u64) -> &mut Seen {
        self.from = if self.from == 0 { t } else { self.from.min(t) };
        let s = self.devices.entry(fp8.to_string()).or_insert_with(|| Seen { first: t, ..Seen::default() });
        // Of a device the owner just said is theirs, the 14 days run from when they said it.
        if !s.mine && (s.first == 0 || t < s.first) {
            s.first = t;
        }
        s
    }

    /// Whether it has learned 14 days.
    pub fn ready(&self, now: u64) -> bool {
        self.from > 0 && now.saturating_sub(self.from) >= LEARN_SECS
    }

    /// Whether the baseline rules may go past 低 for this device: the baseline is ready, and the device is not one
    /// the owner said 「是我加的」 of less than 14 days ago.
    pub fn learned(&self, fp8: &str, now: u64) -> bool {
        self.ready(now) && self.devices.get(fp8).is_none_or(|s| !s.mine || now.saturating_sub(s.first) >= LEARN_SECS)
    }

    /// The owner said 「是我加的」 (spec §10 item 9): the device is known from now on, and learns for 14 days.
    pub fn mine(&mut self, fp8: &str, now: u64) {
        let s = self.devices.entry(fp8.to_string()).or_default();
        s.mine = true;
        s.first = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::digest::Group;

    const T0: u64 = 1_798_592_400; // 2026-12-30T01:00:00Z

    fn count(fp8: &str, ip2: &str, kind: &str, result: &str) -> Count {
        Count { hour: time::format(T0), fp8: fp8.into(), ip2: ip2.into(), kind: kind.into(), result: result.into(), n: 1, name: None }
    }

    #[test]
    fn baseline_skips_revoked_and_open_highs() {
        let mut b = Baseline::default();
        assert!(!b.ready(T0), "nothing learned is not ready");
        let counts = [
            count("aaaaaaaa", "27.38.x.x", "term", "ok"),
            count("aaaaaaaa", "27.38.x.x", "logs", "ok"),
            count("aaaaaaaa", "112.97.x.x", "trust", "refused:bad password"),
            count("aaaaaaaa", "113.1.x.x", "screen", "refused"),
            // A request that failed: the ledger writes its error text.
            count("aaaaaaaa", "114.1.x.x", "settings", "no such terminal"),
            count("bbbbbbbb", "27.38.x.x", "settings", "ok"),
            count("", "27.38.x.x", "term", "ok"),
        ];
        let d = Digest {
            groups: vec![
                Group { t: time::format(T0), ev: "connect".into(), result: "ok".into(), fp: "a".repeat(64), ip: "27.19.1.1".into(), to: Some("938893344".into()), n: 2 },
                Group { t: time::format(T0), ev: "connect".into(), result: "unknown id".into(), fp: "a".repeat(64), ip: "8.8.8.8".into(), to: Some("512345678".into()), n: 9 },
                Group { t: time::format(T0), ev: "connect".into(), result: "ok".into(), fp: "c".repeat(64), ip: "27.19.1.1".into(), to: None, n: 1 },
            ],
            ..Digest::default()
        };
        let skip: BTreeSet<String> = ["bbbbbbbb".to_string(), "cccccccc".to_string()].into();
        b.learn(&counts, Some(&d), 480, &skip);
        assert_eq!(b.devices.keys().collect::<Vec<_>>(), vec!["aaaaaaaa"], "skipped and unnamed are not learned");
        let s = &b.devices["aaaaaaaa"];
        assert_eq!(s.ip2, ["27.38.x.x".to_string(), "27.19.x.x".to_string()].into(), "refused ranges are not usual");
        assert_eq!(s.tiers, [Tier::Term, Tier::Files].into());
        assert_eq!(s.ids, ["938893344".to_string()].into());
        assert_eq!(s.hours, [time::week_hour(T0, 480)].into());
        assert_eq!((s.first, b.from, s.mine), (T0, T0, false));
        assert!(!b.ready(T0 + LEARN_SECS - 1));
        assert!(b.ready(T0 + LEARN_SECS));
        // Older data moves the start back.
        b.learn(&[Count { hour: time::format(T0 - 86_400), ..count("aaaaaaaa", "27.38.x.x", "term", "ok") }], None, 0, &BTreeSet::new());
        assert_eq!((b.devices["aaaaaaaa"].first, b.from), (T0 - 86_400, T0 - 86_400));
        // A round trip through baseline.json.
        let back: Baseline = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(back, b);
    }

    #[test]
    fn mine_restarts_the_device_s_learning() {
        let mut b = Baseline { from: T0 - 30 * 86_400, ..Baseline::default() };
        assert!(b.learned("aaaaaaaa", T0));
        b.mine("aaaaaaaa", T0);
        assert!(!b.learned("aaaaaaaa", T0 + LEARN_SECS - 1));
        assert!(b.learned("aaaaaaaa", T0 + LEARN_SECS));
        assert!(b.learned("bbbbbbbb", T0), "others are not held back");
        // Learning older data does not shorten it.
        b.learn(&[Count { hour: time::format(T0 - 86_400), ..count("aaaaaaaa", "27.38.x.x", "term", "ok") }], None, 0, &BTreeSet::new());
        assert_eq!(b.devices["aaaaaaaa"].first, T0);
    }
}
