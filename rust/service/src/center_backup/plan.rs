//! When this device takes a copy, which tier, how many it keeps, and where (reliability step 1 spec §9.3, §9.8).
//! Pure: the time is given.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// A copy a day ...
pub const EVERY: u64 = 24 * 3600;
/// ... the first one this long after a center service is first seen.
pub const FIRST_AFTER: u64 = 10 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Light,
    Full,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Light => "light",
            Tier::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Option<Tier> {
        match s {
            "light" => Some(Tier::Light),
            "full" => Some(Tier::Full),
            _ => None,
        }
    }
}

/// What this device takes and how many it keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub tier: Tier,
    pub keep: usize,
}

/// `own`: the center service is this device's. `light` off: nothing at all. The center's own device
/// always takes the full tier and keeps 7; another keeps 7 light ones, or 3 full ones once the owner turned
/// that on.
pub fn want(own: bool, light: bool, full: bool) -> Option<Want> {
    if !light {
        return None;
    }
    Some(match (own, full) {
        (true, _) => Want { tier: Tier::Full, keep: 7 },
        (false, true) => Want { tier: Tier::Full, keep: 3 },
        (false, false) => Want { tier: Tier::Light, keep: 7 },
    })
}

/// `center-backups/state.json`: per center service (its store), when it was first seen and the last copy of
/// each tier.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Book {
    #[serde(default)]
    pub stores: BTreeMap<String, Seen>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Seen {
    pub first: u64,
    /// By tier name.
    #[serde(default)]
    pub took: BTreeMap<String, Took>,
}

/// The last copy of a tier.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Took {
    /// When it was taken.
    pub at: u64,
    /// When it was last looked at (taken, or skipped as the same).
    pub checked: u64,
    /// The tier's size in the center's health then.
    pub size: u64,
    /// The bytes of its files.
    pub bytes: u64,
    /// Its directory under the store's.
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// Not yet.
    Not,
    /// Time for one, and the tier changed (or it was asked for now).
    Take,
    /// Time for one, but the tier is the same size as at the last copy.
    Same,
}

/// Whether a copy of `tier` is due at `now`, the tier being `size` bytes in the center's health.
pub fn due(now: u64, seen: &Seen, tier: Tier, size: u64, forced: bool) -> Due {
    if forced {
        return Due::Take;
    }
    match seen.took.get(tier.as_str()) {
        None if now >= seen.first.saturating_add(FIRST_AFTER) => Due::Take,
        None => Due::Not,
        Some(t) if now < t.checked.saturating_add(EVERY) => Due::Not,
        Some(t) if t.size == size => Due::Same,
        Some(_) => Due::Take,
    }
}

/// The directory name of a copy taken at `now` (UTC): `20261227T031500Z-light`.
pub fn name(now: u64, tier: Tier) -> String {
    let t = chrono::DateTime::from_timestamp(i64::try_from(now).unwrap_or(0), 0).unwrap_or_default();
    format!("{}-{}", t.format("%Y%m%dT%H%M%SZ"), tier.as_str())
}

/// The tier of a copy's directory name; None for anything else.
pub fn tier_of(name: &str) -> Option<Tier> {
    let (time, tier) = name.split_once('-')?;
    let b = time.as_bytes();
    let ok = b.len() == 16 && b[8] == b'T' && b[15] == b'Z' && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit);
    ok.then(|| Tier::parse(tier)).flatten()
}

/// Of the copies in `names`, those of `tier` past the newest `keep`, oldest first.
pub fn past(names: &[String], tier: Tier, keep: usize) -> Vec<String> {
    let mut of: Vec<&String> = names.iter().filter(|n| tier_of(n) == Some(tier)).collect();
    of.sort();
    let n = of.len().saturating_sub(keep);
    of.into_iter().take(n).cloned().collect()
}

/// The names of the directories in `dir`.
pub fn dirs(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| e.file_name().into_string().ok()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_tier_and_how_many() {
        assert_eq!(want(true, true, false), Some(Want { tier: Tier::Full, keep: 7 }));
        assert_eq!(want(true, true, true), Some(Want { tier: Tier::Full, keep: 7 }));
        assert_eq!(want(false, true, false), Some(Want { tier: Tier::Light, keep: 7 }));
        assert_eq!(want(false, true, true), Some(Want { tier: Tier::Full, keep: 3 }));
        assert_eq!(want(false, false, true), None);
        assert_eq!(want(true, false, false), None);
    }

    #[test]
    fn the_first_ten_minutes_after_then_a_day() {
        let seen = Seen { first: 1000, took: BTreeMap::new() };
        assert_eq!(due(1000, &seen, Tier::Light, 5, false), Due::Not);
        assert_eq!(due(1000 + FIRST_AFTER - 1, &seen, Tier::Light, 5, false), Due::Not);
        assert_eq!(due(1000 + FIRST_AFTER, &seen, Tier::Light, 5, false), Due::Take);
        assert_eq!(due(1000, &seen, Tier::Light, 5, true), Due::Take);
        let mut seen = seen;
        seen.took.insert("light".into(), Took { at: 2000, checked: 2000, size: 5, bytes: 4, name: "x".into() });
        assert_eq!(due(2000 + EVERY - 1, &seen, Tier::Light, 6, false), Due::Not);
        assert_eq!(due(2000 + EVERY, &seen, Tier::Light, 6, false), Due::Take);
        // Not a byte changed: skipped.
        assert_eq!(due(2000 + EVERY, &seen, Tier::Light, 5, false), Due::Same);
        assert_eq!(due(2000 + EVERY, &seen, Tier::Light, 5, true), Due::Take);
        // The other tier has its own clock.
        assert_eq!(due(2001, &seen, Tier::Full, 5, false), Due::Take);
    }

    #[test]
    fn names_and_what_goes() {
        assert_eq!(name(1_798_000_000, Tier::Light), "20261223T042640Z-light");
        assert_eq!(tier_of("20261223T042640Z-full"), Some(Tier::Full));
        for no in [".part-20261223T042640Z-full", "20261223T042640Z-all", "x-light", "20261223X042640Z-light"] {
            assert_eq!(tier_of(no), None, "{no}");
        }
        let names: Vec<String> = (0..9).map(|i| name(1_798_000_000 + i * EVERY, if i % 2 == 0 { Tier::Light } else { Tier::Full })).chain(["other".to_string()]).collect();
        // 5 light (0, 2, 4, 6, 8) and 4 full (1, 3, 5, 7).
        assert_eq!(past(&names, Tier::Light, 3), [names[0].clone(), names[2].clone()]);
        assert_eq!(past(&names, Tier::Full, 3), [names[1].clone()]);
        assert_eq!(past(&names, Tier::Full, 7), Vec::<String>::new());
    }
}
