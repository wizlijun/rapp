//! `hosts` (`rapp hosts`) without asking every device each time (hosts-probe spec §3). What each device offers is kept
//! for `FRESH_FOR` and given from there; one ask per device at a time, and those that come while it runs take its
//! answer (with what it did to the local ports). What every request to another device goes through besides (held
//! after two `unknown id`s, failures a moment ago, the cap a minute) is `pipe_guard`, for all callers alike.

use serde_json::Value;
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long what a device offers is given without asking it again. Shares change by hand, seldom; a window that asks
/// every few seconds then asks each device about once a minute. `rapp hosts --fresh` asks at once.
pub const FRESH_FOR: Duration = Duration::from_secs(60);

/// How a row came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Got {
    /// Kept from an ask within `FRESH_FOR`, or one that ended while this one waited.
    Kept,
    Asked,
}

#[derive(Default)]
pub struct Probes {
    kept: Mutex<HashMap<String, Kept>>,
    /// One lock per device: the ask that holds it is the only one out to it.
    flights: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

#[derive(Clone)]
struct Kept {
    at: Instant,
    row: Value,
}

/// Whether what came at `at` is still given at `now`: less than `FRESH_FOR` old.
fn young(at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(at) < FRESH_FOR
}

impl Probes {
    /// The row of the device `id` (`{"shares": …}` or `{"error": …}`): kept, unless `fresh` or older than
    /// `FRESH_FOR`; else `ask` gives it, and it is kept. `now` is the clock (the tests' own).
    pub async fn row<Fut>(&self, id: &str, fresh: bool, now: impl Fn() -> Instant, ask: impl FnOnce() -> Fut) -> (Value, Got)
    where
        Fut: Future<Output = Value>,
    {
        let start = now();
        if !fresh {
            if let Some(row) = self.kept_where(id, |at| young(at, start)) {
                return (row, Got::Kept);
            }
        }
        let flight = self.flights.lock().unwrap().entry(id.to_string()).or_default().clone();
        let _one = flight.lock().await;
        // An ask that ended while this one waited answers this one too, `fresh` or not.
        if let Some(row) = self.kept_where(id, |at| at >= start || (!fresh && young(at, start))) {
            return (row, Got::Kept);
        }
        let row = ask().await;
        self.kept.lock().unwrap().insert(id.to_string(), Kept { at: now(), row: row.clone() });
        (row, Got::Asked)
    }

    /// The row kept for `id`, when `when` takes the time it came.
    fn kept_where(&self, id: &str, when: impl Fn(Instant) -> bool) -> Option<Value> {
        let kept = self.kept.lock().unwrap();
        let k = kept.get(id)?;
        when(k.at).then(|| k.row.clone())
    }

    /// Only the devices of `ids` are kept (`hosts.json` now).
    pub fn keep(&self, ids: &[String]) {
        self.kept.lock().unwrap().retain(|id, _| ids.contains(id));
        self.flights.lock().unwrap().retain(|id, f| ids.contains(id) || Arc::strong_count(f) > 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe::PipeErr;
    use crate::pipe_guard::{Guard, Plan};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const UNKNOWN: &str = "614083765";
    const GOOD: &str = "111111111";

    /// One `list_shares` as `pipe::ask` sends it, through `guard`. The relay knows `GOOD` and not `UNKNOWN`; neither
    /// has a LAN address that answers. Counts what reached the relay, per device.
    fn list_shares(guard: &Guard, relay: &Mutex<HashMap<String, usize>>, id: &str, t: Instant) -> Value {
        let offline = json!({"error": "offline"});
        match guard.plan(id, true, true, t) {
            Plan::Answered(_) => offline,
            Plan::Send { relay: false } => {
                guard.after(id, false, Err(&PipeErr::Offline), Some("offline"), t);
                offline
            }
            Plan::Send { relay: true } => {
                *relay.lock().unwrap().entry(id.to_string()).or_default() += 1;
                if id == UNKNOWN {
                    guard.after(id, true, Err(&PipeErr::Offline), Some("unknown id"), t);
                    offline
                } else {
                    guard.after(id, true, Ok("relay"), None, t);
                    json!({"shares": [{"port": 22}]})
                }
            }
        }
    }

    /// Acceptance (hosts-probe spec §8): `hosts` every 3 s for an hour, one device the relay does not know: the relay
    /// is asked about it at most twice; the other device's answer comes every time. With `fresh` as well.
    #[tokio::test]
    async fn an_hour_of_asking_every_three_seconds_asks_the_relay_about_an_unknown_id_twice() {
        for fresh in [false, true] {
            let (probes, guard, relay) = (Probes::default(), Guard::default(), Mutex::new(HashMap::new()));
            let t0 = Instant::now();
            for i in 0..1200u32 {
                let t = t0 + Duration::from_secs(3) * i;
                for id in [UNKNOWN, GOOD] {
                    let (row, _) = probes.row(id, fresh, || t, || async { list_shares(&guard, &relay, id, t) }).await;
                    let want = if id == GOOD { json!({"shares": [{"port": 22}]}) } else { json!({"error": "offline"}) };
                    assert_eq!(row, want, "{i} {id}");
                }
            }
            let relay = relay.into_inner().unwrap();
            assert_eq!(relay.get(UNKNOWN), Some(&2), "fresh {fresh}: {relay:?}");
            // Kept a minute: once a minute; asked fresh: every time.
            assert_eq!(relay.get(GOOD), Some(if fresh { &1200 } else { &60 }), "fresh {fresh}");
            assert!(guard.said_unknown(UNKNOWN, t0 + Duration::from_secs(3 * 1199)).is_some_and(|h| h.is_some()));
        }
    }

    #[tokio::test]
    async fn what_was_asked_within_the_minute_is_given_and_fresh_asks_again() {
        let (p, t0, n) = (Probes::default(), Instant::now(), AtomicUsize::new(0));
        let ask = || async {
            n.fetch_add(1, Ordering::SeqCst);
            json!({"shares": []})
        };
        assert_eq!(p.row(GOOD, false, || t0, ask).await.1, Got::Asked);
        assert_eq!(p.row(GOOD, false, || t0 + FRESH_FOR - Duration::from_secs(1), ask).await.1, Got::Kept);
        assert_eq!(p.row(GOOD, true, || t0 + Duration::from_secs(1), ask).await.1, Got::Asked);
        assert_eq!(p.row(GOOD, false, || t0 + Duration::from_secs(1) + FRESH_FOR, ask).await.1, Got::Asked);
        assert_eq!(n.load(Ordering::SeqCst), 3);
        // A device taken off the list is not kept.
        p.keep(&[]);
        assert_eq!(p.row(GOOD, false, || t0 + Duration::from_secs(2) + FRESH_FOR, ask).await.1, Got::Asked);
    }

    /// Callers that come while an ask to the device runs take its answer: one ask goes out, `fresh` or not.
    #[tokio::test]
    async fn asks_at_the_same_time_send_one() {
        let (p, n) = (Probes::default(), AtomicUsize::new(0));
        let (go, rx) = tokio::sync::watch::channel(false);
        let ask = || async {
            n.fetch_add(1, Ordering::SeqCst);
            let mut rx = rx.clone();
            let _ = rx.wait_for(|go| *go).await;
            json!({"shares": [{"port": 1}]})
        };
        let release = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            go.send_replace(true);
        };
        let (a, b, c, ()) = tokio::join!(
            p.row(GOOD, false, Instant::now, ask),
            p.row(GOOD, true, Instant::now, ask),
            p.row(GOOD, true, Instant::now, ask),
            release
        );
        assert_eq!(n.load(Ordering::SeqCst), 1);
        assert_eq!([a.1, b.1, c.1].iter().filter(|g| **g == Got::Asked).count(), 1);
        assert!(a.0 == b.0 && b.0 == c.0);
    }
}
