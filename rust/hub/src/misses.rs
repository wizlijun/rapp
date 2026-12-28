//! What the relay said `unknown id` to, in memory only (security patrol spec §7.3). The relay counts each such answer
//! against this device, and enough of them lock out every device behind the same public address. A host it said that
//! of twice running, with no answer in between that shows it knows the ID, is left alone by whatever asks by itself
//! (presence probes, rechecks, what follows an open document) for `HOLD`: no `connect` and no relayed stream to it. The
//! user acting on the host still asks. A new run starts from nothing.
//!
//! And what a probe writes to hub.log: only a `route` line whose answer may get this device locked out at the relay
//! (`unknown id`, `locked…`), at most one per host per `ROUTE_GAP`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long a host stays left alone after its second `unknown id` in a row.
pub(crate) const HOLD: Duration = Duration::from_secs(60 * 60);
/// `unknown id`s in a row that hold a host.
pub(crate) const IN_A_ROW: u32 = 2;
/// At most one `route` line per host from probes in this long.
pub(crate) const ROUTE_GAP: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(crate) struct Misses {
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
    pub(crate) fn missed(&mut self, id: &str, now: Instant) -> bool {
        let m = self.by_id.entry(id.to_string()).or_default();
        m.in_a_row = m.in_a_row.saturating_add(1);
        if m.in_a_row < IN_A_ROW {
            return false;
        }
        m.until = Some(now + HOLD);
        true
    }

    /// The relay knows `id` (it found it, relayed to it, or said it is offline): the run of `unknown id` ends.
    pub(crate) fn known(&mut self, id: &str) {
        self.by_id.remove(id);
        self.found.insert(id.to_string());
    }

    /// Whether the relay showed it knew `id` earlier in this run.
    pub(crate) fn was_found(&self, id: &str) -> bool {
        self.found.contains(id)
    }

    /// Whether `id` is left alone at `now`.
    pub(crate) fn held(&self, id: &str, now: Instant) -> bool {
        self.by_id.get(id).and_then(|m| m.until).is_some_and(|until| now < until)
    }

    /// A host added again starts from nothing.
    pub(crate) fn forget(&mut self, id: &str) {
        self.by_id.remove(id);
        self.found.remove(id);
    }

    pub(crate) fn clear(&mut self) {
        self.by_id.clear();
        self.found.clear();
    }
}

/// When each host last had a `route` line from a probe.
#[derive(Default)]
pub(crate) struct RouteGap {
    last: HashMap<String, Instant>,
}

impl RouteGap {
    /// Whether a probe's line about `id` goes out at `now`; it counts as written when it does.
    pub(crate) fn due(&mut self, id: &str, now: Instant) -> bool {
        if self.last.get(id).is_some_and(|t| now.saturating_duration_since(*t) < ROUTE_GAP) {
            return false;
        }
        self.last.insert(id.to_string(), now);
        true
    }

    pub(crate) fn clear(&mut self) {
        self.last.clear();
    }
}

/// A failure a probe writes down in a `route` line: what may get this device locked out at the relay.
pub(crate) fn probe_writes(why: &str) -> bool {
    why.starts_with("unknown id") || why.starts_with("locked")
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
        assert!(m.missed("a", t0 + Duration::from_secs(5)));
        assert!(m.held("a", t0 + Duration::from_secs(5)));
        assert!(m.held("a", t0 + Duration::from_secs(5) + HOLD - Duration::from_secs(1)));
        assert!(!m.held("a", t0 + Duration::from_secs(5) + HOLD), "an hour on, it is asked again");
        assert!(!m.held("b", t0), "only that host");
    }

    #[test]
    fn a_find_in_between_starts_the_count_again() {
        let (mut m, t0) = (Misses::default(), Instant::now());
        m.missed("a", t0);
        m.known("a");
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

    #[test]
    fn a_probe_writes_one_route_line_per_host_in_ten_minutes() {
        let (mut g, t0) = (RouteGap::default(), Instant::now());
        assert!(g.due("a", t0));
        assert!(!g.due("a", t0 + ROUTE_GAP - Duration::from_secs(1)));
        assert!(g.due("b", t0), "each host its own");
        assert!(g.due("a", t0 + ROUTE_GAP));
        g.clear();
        assert!(g.due("a", t0 + ROUTE_GAP));
    }

    #[test]
    fn a_probe_writes_down_only_what_may_lock_this_device_out() {
        for why in ["unknown id", "unknown id: the relay doesn't know this ID", "locked, retry in 4s"] {
            assert!(probe_writes(why), "{why}");
        }
        for why in ["offline", "no reply", "timed out", "relay unreachable: timed out", "bad password", "offline: no LAN address answered"] {
            assert!(!probe_writes(why), "{why}");
        }
    }
}
