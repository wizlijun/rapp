//! What the relay said `unknown id` to (`rapp_ports::misses`, shared with the service; security patrol spec §7.3): a
//! host it said that of twice running is left alone by whatever asks by itself (presence probes, rechecks, what
//! follows an open document) for `HOLD`: no `connect` and no relayed stream to it. The user acting on the host still
//! asks.
//!
//! And what a probe writes to hub.log: only a `route` line whose answer may get this device locked out at the relay
//! (`unknown id`, `locked…`), at most one per host per `ROUTE_GAP`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

pub(crate) use rapp_ports::misses::{Misses, HOLD};

/// At most one `route` line per host from probes in this long.
pub(crate) const ROUTE_GAP: Duration = Duration::from_secs(10 * 60);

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