//! What the relay said `unknown id` to, in memory only (security patrol spec §7.3; hosts-probe spec §4). The relay
//! counts each such answer against the device that asked, and the relay in service until 0.15.295 locks the public
//! address with it: every device behind it is locked out. A device it said that of twice running, with no answer in
//! between that shows it knows the ID, is left alone for `HOLD`. One table for the embedded hub (`rapp_hub`, its
//! probes) and the service (every request it sends another device). A new run starts from nothing.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long a device stays left alone after its second `unknown id` in a row.
pub const HOLD: Duration = Duration::from_secs(60 * 60);
/// `unknown id`s in a row that hold a device.
pub const IN_A_ROW: u32 = 2;

#[derive(Default)]
pub struct Misses {
    by_id: HashMap<String, Miss>,
    /// IDs the relay showed it knows in this run (found, relayed to, or said offline): one it then says `unknown id`
    /// of was registered there and is gone, which the app may say as such. Of any other one it cannot be sure.
    found: HashSet<String>,
}

#[derive(Default)]
struct Miss {
    in_a_row: u32,
    until: Option<Instant>,
}

impl Misses {
    /// The relay said `unknown id` of `id` at `now`. True when that holds it from now (the second in a row, or any
    /// after it: each one holds it for another `HOLD`).
    pub fn missed(&mut self, id: &str, now: Instant) -> bool {
        let m = self.by_id.entry(id.to_string()).or_default();
        m.in_a_row = m.in_a_row.saturating_add(1);
        if m.in_a_row < IN_A_ROW {
            return false;
        }
        m.until = Some(now + HOLD);
        true
    }

    /// The relay knows `id` (it found it, relayed to it, or said it is offline): the run of `unknown id` ends.
    pub fn known(&mut self, id: &str) {
        self.by_id.remove(id);
        self.found.insert(id.to_string());
    }

    /// Whether the relay showed it knew `id` earlier in this run.
    pub fn was_found(&self, id: &str) -> bool {
        self.found.contains(id)
    }

    /// Whether `id` is left alone at `now`.
    pub fn held(&self, id: &str, now: Instant) -> bool {
        self.held_for(id, now).is_some()
    }

    /// How much longer `id` is left alone, from `now`; None: it is not.
    pub fn held_for(&self, id: &str, now: Instant) -> Option<Duration> {
        let until = self.by_id.get(id)?.until?;
        let left = until.checked_duration_since(now)?;
        (!left.is_zero()).then_some(left)
    }

    /// Whether the last answer of the relay about `id` in this run was `unknown id`.
    pub fn unknown(&self, id: &str) -> bool {
        self.by_id.get(id).is_some_and(|m| m.in_a_row > 0)
    }

    /// A device added again starts from nothing.
    pub fn forget(&mut self, id: &str) {
        self.by_id.remove(id);
        self.found.remove(id);
    }

    pub fn clear(&mut self) {
        self.by_id.clear();
        self.found.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_relay_knew_is_kept_until_the_host_is_added_again() {
        let mut m = Misses::default();
        assert!(!m.was_found("a"));
        m.known("a");
        assert!(m.was_found("a"));
        // An unknown id afterwards does not make it forget it knew the ID: that is how it is known to be gone.
        m.missed("a", Instant::now());
        assert!(m.was_found("a"));
        m.forget("a");
        assert!(!m.was_found("a"));
        m.known("b");
        m.clear();
        assert!(!m.was_found("b"));
    }

    #[test]
    fn two_unknown_ids_in_a_row_hold_a_host_for_an_hour() {
        let (mut m, t0) = (Misses::default(), Instant::now());
        assert!(!m.missed("a", t0), "one is not yet a hold");
        assert!(!m.held("a", t0));
        assert!(m.unknown("a"), "but it is said");
        assert!(m.missed("a", t0 + Duration::from_secs(5)));
        assert!(m.held("a", t0 + Duration::from_secs(5)));
        assert_eq!(m.held_for("a", t0 + Duration::from_secs(5)), Some(HOLD));
        assert!(m.held("a", t0 + Duration::from_secs(5) + HOLD - Duration::from_secs(1)));
        assert!(!m.held("a", t0 + Duration::from_secs(5) + HOLD), "an hour on, it is asked again");
        assert_eq!(m.held_for("a", t0 + Duration::from_secs(5) + HOLD), None);
        assert!(!m.held("b", t0), "only that host");
        assert!(!m.unknown("b"));
    }

    #[test]
    fn a_find_in_between_starts_the_count_again() {
        let (mut m, t0) = (Misses::default(), Instant::now());
        m.missed("a", t0);
        m.known("a");
        assert!(!m.unknown("a"));
        assert!(!m.missed("a", t0), "not two in a row");
        assert!(!m.held("a", t0));
        assert!(m.missed("a", t0));
        m.known("a");
        assert!(!m.held("a", t0), "found: no longer held");
    }

    #[test]
    fn another_unknown_id_after_the_hour_holds_it_again() {
        let (mut m, t0) = (Misses::default(), Instant::now());
        m.missed("a", t0);
        m.missed("a", t0);
        let later = t0 + HOLD + Duration::from_secs(1);
        assert!(!m.held("a", later));
        assert!(m.missed("a", later), "still in a row: held at once");
        assert!(m.held("a", later + HOLD - Duration::from_secs(1)));
        m.forget("a");
        assert!(!m.held("a", later));
        m.missed("b", t0);
        m.missed("b", t0);
        m.clear();
        assert!(!m.held("b", t0));
    }
}
