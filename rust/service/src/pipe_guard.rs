//! What `pipe` does before and after each request it sends another device, for every caller alike (`rapp hosts`,
//! `rapp chat ls` and the round table polling it, `rapp doctor --net`, `rapp load`, `rapp tokens`, the state sink,
//! forwards…) (hosts-probe spec §4). The relay counts each `unknown id` against this device, and enough of them lock
//! it out (the relay in service until 0.15.295 locks every device behind the same public address with it). So:
//!
//! - **Held**: the relay said `unknown id` of a device twice running (`rapp_ports::misses`, as the hub's probes): for
//!   an hour nothing about it goes through the relay; its LAN addresses are still tried.
//! - **Failed a moment ago**: a request that can go out again (not `Op::once`) to a device the relay did not reach
//!   within `FAIL_FOR` gets that answer, and is not sent. A forward (a port's connection, a KVM's datagrams) only
//!   within `FORWARD_FAIL_FOR`: a player or a browser on this computer is trying again, and the relay's `offline`
//!   costs this device nothing there (tv-relay-stream).
//! - **At most `PER_MIN` a minute** of such requests through the relay to devices not reached last time, all devices
//!   together; past that they get the last answer. Devices that answer are never held back.
//! - **Merged**: the same read-only request to the same device while one is out takes its answer (`merges`).

use crate::pipe::PipeErr;
use rapp_net::msg::Op;
use rapp_ports::misses::Misses;
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a device that was not reached is answered so without asking again (a request that can go out again).
pub const FAIL_FOR: Duration = Duration::from_secs(15);
/// `FAIL_FOR` for a forward: a camera on the TV whose device was away for a moment plays again within this long of its
/// coming back, not 15 s later. What goes through the relay to devices not reached is still at most `PER_MIN`.
pub const FORWARD_FAIL_FOR: Duration = Duration::from_secs(2);

/// How long the last `Offline` answers `op` for without asking again.
pub fn fail_for(op: &Op) -> Duration {
    match op {
        Op::Forward { .. } | Op::KvmUdp { .. } => FORWARD_FAIL_FOR,
        _ => FAIL_FOR,
    }
}
/// Requests a minute through the relay to devices not reached last time, all together. A window that asks every 2 s
/// about two such devices (three requests each) past `FAIL_FOR` needs about 24.
pub const PER_MIN: usize = 30;
const MINUTE: Duration = Duration::from_secs(60);

/// What one merged request gives every caller: the reply and the path it went by.
pub type Answer = Result<(Value, &'static str), PipeErr>;

/// What to do with a request.
#[derive(Debug, PartialEq)]
pub enum Plan {
    /// Send it; `relay`: through the relay too (else the LAN only).
    Send { relay: bool },
    /// Not sent: this is its answer.
    Answered(PipeErr),
}

#[derive(Default)]
pub struct Guard {
    inner: Mutex<Inner>,
    flights: Mutex<HashMap<String, Arc<tokio::sync::OnceCell<Answer>>>>,
}

#[derive(Default)]
struct Inner {
    misses: Misses,
    /// Devices not reached by their last request: when, and why.
    failed: HashMap<String, (Instant, PipeErr)>,
    /// When each request through the relay to a device in `failed` went out, in the last minute.
    sent: VecDeque<Instant>,
}

impl Guard {
    /// Before a request to `id` at `now`. `relay`: one is set; `again`: the request may go out again (not
    /// `Op::once`): what the user does once is sent whatever came before, though not through the relay while held.
    pub fn plan(&self, id: &str, relay: bool, again: bool, now: Instant) -> Plan {
        self.plan_held(id, relay, again, FAIL_FOR, now)
    }

    /// `plan`, the last failure answering for `hold` (`fail_for` of the request).
    pub fn plan_held(&self, id: &str, relay: bool, again: bool, hold: Duration, now: Instant) -> Plan {
        let mut g = self.inner.lock().unwrap();
        let relay = relay && !g.misses.held(id, now);
        let Some((at, why)) = g.failed.get(id).cloned().filter(|_| again) else { return Plan::Send { relay } };
        if now.saturating_duration_since(at) < hold {
            return Plan::Answered(why);
        }
        if relay && !g.take(now) {
            return Plan::Answered(why);
        }
        Plan::Send { relay }
    }

    /// After a request to `id` at `now`: `relayed`, it could go through the relay; `got`, the path it went by or why it
    /// failed; `said`, what the relay said of the device (`rapp_ports::request_heard`). The relay's `unknown id` adds
    /// one to the device's run, and the second in a row holds it (true: held from now); reaching it other than on the
    /// LAN, or the relay's `offline`, ends the run. Not reached through the relay (`Offline`) puts it in `failed`;
    /// reached takes it out.
    pub fn after(&self, id: &str, relayed: bool, got: Result<&str, &PipeErr>, said: Option<&str>, now: Instant) -> bool {
        let mut g = self.inner.lock().unwrap();
        let mut held = false;
        if relayed {
            match (got, said) {
                (Ok(path), _) if path != "lan" => g.misses.known(id),
                (Err(_), Some("unknown id")) => held = g.misses.missed(id, now),
                (Err(_), Some("offline")) => g.misses.known(id),
                _ => {}
            }
        }
        match got {
            Ok(_) => drop(g.failed.remove(id)),
            // Only what cost the relay something: a LAN that did not answer (or no relay set) is tried again at once,
            // and a device that has just been added, or has just come up, is found.
            Err(e @ PipeErr::Offline) if relayed => drop(g.failed.insert(id.to_string(), (now, e.clone()))),
            Err(_) => {}
        }
        held
    }

    /// When the relay's last answer about `id` in this run was `unknown id`: how much longer it is held (None: not yet,
    /// that was the first).
    pub fn said_unknown(&self, id: &str, now: Instant) -> Option<Option<Duration>> {
        let g = self.inner.lock().unwrap();
        g.misses.unknown(id).then(|| g.misses.held_for(id, now))
    }

    /// Whether a request to `id` goes through the relay now (one is set, and `id` is not held).
    pub fn relay_open(&self, id: &str, relay: bool, now: Instant) -> bool {
        relay && !self.inner.lock().unwrap().misses.held(id, now)
    }

    /// The one request out for `key` (a device and a request), or a new one: callers that come meanwhile share it.
    pub fn flight(&self, key: &str) -> Arc<tokio::sync::OnceCell<Answer>> {
        self.flights.lock().unwrap().entry(key.to_string()).or_default().clone()
    }

    /// `flight` has its answer: the next request for `key` goes out anew.
    pub fn landed(&self, key: &str, cell: &Arc<tokio::sync::OnceCell<Answer>>) {
        let mut f = self.flights.lock().unwrap();
        if f.get(key).is_some_and(|c| Arc::ptr_eq(c, cell)) {
            f.remove(key);
        }
    }
}

impl Inner {
    fn take(&mut self, now: Instant) -> bool {
        while self.sent.front().is_some_and(|t| now.saturating_duration_since(*t) >= MINUTE) {
            self.sent.pop_front();
        }
        if self.sent.len() >= PER_MIN {
            return false;
        }
        self.sent.push_back(now);
        true
    }
}

/// The requests that only read, whose answer callers asking the same at the same time can share: what `hosts`,
/// `chat ls`, `doctor --net`, `load` and `tokens` ask each device.
pub fn merges(op: &Op) -> bool {
    match op {
        Op::TermCmd { cmd, .. } => cmd == "ls",
        Op::ListShares | Op::Ping | Op::Load { .. } | Op::TermRecord { .. } | Op::EndedTerms { .. } | Op::AiUsage => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_ports::misses::HOLD;

    const UNKNOWN: &str = "614083765";
    const GOOD: &str = "111111111";

    /// A stand-in for the network: the relay knows `GOOD` and not `UNKNOWN`; neither has a LAN address that answers.
    /// Sends what `plan` says to, tells `after`, and counts what reached the relay per device.
    fn send(g: &Guard, relay_asks: &mut HashMap<&'static str, usize>, id: &'static str, again: bool, t: Instant) -> Result<(), PipeErr> {
        match g.plan(id, true, again, t) {
            Plan::Answered(e) => Err(e),
            Plan::Send { relay: false } => {
                g.after(id, false, Err(&PipeErr::Offline), Some("offline"), t);
                Err(PipeErr::Offline)
            }
            Plan::Send { relay: true } => {
                *relay_asks.entry(id).or_default() += 1;
                if id == UNKNOWN {
                    g.after(id, true, Err(&PipeErr::Offline), Some("unknown id"), t);
                    Err(PipeErr::Offline)
                } else {
                    g.after(id, true, Ok("relay"), None, t);
                    Ok(())
                }
            }
        }
    }

    /// Acceptance (hosts-probe spec §8): `chat ls` every 2 s for an hour (its `term_ls` and the end of the timeline to
    /// each device), one device the relay does not know: the relay is asked about it twice; the other answers every time.
    #[test]
    fn chat_ls_every_two_seconds_for_an_hour_asks_the_relay_about_an_unknown_id_twice() {
        let (g, t0, mut relay) = (Guard::default(), Instant::now(), HashMap::new());
        for i in 0..1800u32 {
            let t = t0 + Duration::from_secs(2) * i;
            for id in [UNKNOWN, GOOD] {
                for _ in 0..2 {
                    let r = send(&g, &mut relay, id, true, t);
                    assert_eq!(r.is_ok(), id == GOOD, "{i} {id}");
                }
            }
        }
        assert_eq!(relay.get(UNKNOWN), Some(&2), "{relay:?}");
        assert_eq!(relay.get(GOOD), Some(&3600));
        let end = t0 + Duration::from_secs(2 * 1799);
        assert!(g.said_unknown(UNKNOWN, end).is_some_and(|h| h.is_some()));
        assert!(!g.relay_open(UNKNOWN, true, end) && g.relay_open(GOOD, true, end));
        // Past the hour from the hold (the second ask, once `FAIL_FOR` had passed), it is asked again; still unknown,
        // held again.
        let later = t0 + HOLD + MINUTE;
        assert!(send(&g, &mut relay, UNKNOWN, true, later).is_err());
        assert_eq!(relay.get(UNKNOWN), Some(&3));
        assert!(!g.relay_open(UNKNOWN, true, later));
    }

    /// What the user does once is sent however the device answered before (not through the relay while held).
    #[test]
    fn a_request_that_goes_out_once_is_never_answered_from_before() {
        let (g, t0, mut relay) = (Guard::default(), Instant::now(), HashMap::new());
        for _ in 0..2 {
            let _ = send(&g, &mut relay, UNKNOWN, false, t0);
        }
        assert_eq!(relay.get(UNKNOWN), Some(&2));
        assert_eq!(g.plan(UNKNOWN, true, false, t0), Plan::Send { relay: false }, "held: LAN only");
        assert_eq!(g.plan(UNKNOWN, true, true, t0), Plan::Answered(PipeErr::Offline), "failed a moment ago");
        assert_eq!(g.plan(GOOD, true, false, t0), Plan::Send { relay: true });
        assert_eq!(g.plan(GOOD, false, true, t0), Plan::Send { relay: false }, "no relay set");
    }

    /// A forward to a device the relay did not reach is tried again after `FORWARD_FAIL_FOR`, not `FAIL_FOR`: the camera
    /// on the TV plays again soon after its device is back (tv-relay-stream). Still within `PER_MIN`.
    #[test]
    fn a_forward_is_tried_again_sooner() {
        let (g, t0, s) = (Guard::default(), Instant::now(), Duration::from_secs);
        let fwd = fail_for(&Op::Forward { port: 8766 });
        assert_eq!((fwd, fail_for(&Op::KvmUdp { port: 1 }), fail_for(&Op::Ping)), (FORWARD_FAIL_FOR, FORWARD_FAIL_FOR, FAIL_FOR));
        assert!(FORWARD_FAIL_FOR < FAIL_FOR);
        g.after(GOOD, true, Err(&PipeErr::Offline), Some("offline"), t0);
        let at = |d| t0 + d;
        assert_eq!(g.plan_held(GOOD, true, true, fwd, at(FORWARD_FAIL_FOR - Duration::from_millis(1))), Plan::Answered(PipeErr::Offline));
        assert_eq!(g.plan_held(GOOD, true, true, fwd, at(FORWARD_FAIL_FOR)), Plan::Send { relay: true });
        // Anything else is still answered from before.
        assert_eq!(g.plan(GOOD, true, true, at(FORWARD_FAIL_FOR)), Plan::Answered(PipeErr::Offline));
        // A player that keeps trying a device that stays away: at most PER_MIN go out in a minute.
        let mut sent = 0;
        for i in 0..120u64 {
            let t = t0 + s(3) + Duration::from_millis(500) * i as u32;
            if g.plan_held(GOOD, true, true, fwd, t) == (Plan::Send { relay: true }) {
                sent += 1;
                g.after(GOOD, true, Err(&PipeErr::Offline), Some("offline"), t);
            }
        }
        assert!(sent <= PER_MIN, "{sent}");
        assert!(sent >= 25, "about one every FORWARD_FAIL_FOR: {sent}");
    }

    #[test]
    fn a_device_not_reached_is_answered_so_for_fail_for_and_reached_starts_over() {
        let (g, t0) = (Guard::default(), Instant::now());
        // Not through the relay: tried again at once.
        g.after(GOOD, false, Err(&PipeErr::Offline), None, t0);
        assert_eq!(g.plan(GOOD, false, true, t0), Plan::Send { relay: false });
        g.after(GOOD, true, Err(&PipeErr::Offline), Some("offline"), t0);
        assert_eq!(g.plan(GOOD, true, true, t0 + FAIL_FOR - Duration::from_secs(1)), Plan::Answered(PipeErr::Offline));
        assert_eq!(g.plan(GOOD, true, true, t0 + FAIL_FOR), Plan::Send { relay: true });
        g.after(GOOD, true, Ok("relay"), None, t0 + FAIL_FOR);
        assert_eq!(g.plan(GOOD, true, true, t0 + FAIL_FOR), Plan::Send { relay: true });
        assert!(g.said_unknown(GOOD, t0).is_none(), "offline is not unknown");
        // Refusals and the like are the device's answer, not a failure to reach it.
        g.after(GOOD, true, Err(&PipeErr::Refused("not shared".into())), None, t0);
        assert_eq!(g.plan(GOOD, true, true, t0), Plan::Send { relay: true });
    }

    /// At most `PER_MIN` a minute through the relay to devices not reached last time, all together; those that answer
    /// are not counted, and a held one (LAN only) is not either.
    #[test]
    fn at_most_per_min_a_minute_to_devices_not_reached() {
        let (g, t0) = (Guard::default(), Instant::now());
        let ids: Vec<String> = (0..PER_MIN + 1).map(|i| (100_000_000 + i).to_string()).collect();
        for id in &ids {
            g.after(id, true, Err(&PipeErr::Offline), Some("offline"), t0);
        }
        let t = t0 + FAIL_FOR;
        for id in &ids[..PER_MIN] {
            assert_eq!(g.plan(id, true, true, t), Plan::Send { relay: true }, "{id}");
        }
        assert_eq!(g.plan(&ids[PER_MIN], true, true, t), Plan::Answered(PipeErr::Offline));
        assert_eq!(g.plan(GOOD, true, true, t), Plan::Send { relay: true }, "a device that answered is not held back");
        assert_eq!(g.plan(&ids[PER_MIN], false, true, t), Plan::Send { relay: false }, "LAN only: not counted");
        assert_eq!(g.plan(&ids[PER_MIN], true, true, t + MINUTE), Plan::Send { relay: true }, "a minute on");
    }

    #[test]
    fn only_requests_that_read_are_merged() {
        assert!(merges(&Op::ListShares) && merges(&Op::Ping) && merges(&Op::AiUsage));
        assert!(merges(&Op::TermCmd { cmd: "ls".into(), caller: None, args: Value::Null }));
        assert!(!merges(&Op::TermCmd { cmd: "open".into(), caller: None, args: Value::Null }));
        assert!(!merges(&Op::AiUsageRefresh));
    }

    /// Callers asking the same at the same time share one request.
    #[tokio::test]
    async fn the_same_request_at_the_same_time_goes_out_once() {
        let g = Guard::default();
        let n = std::sync::atomic::AtomicUsize::new(0);
        let ask = || async {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok((serde_json::json!({"ok": true}), "relay"))
        };
        let one = async {
            let cell = g.flight("k");
            let r = cell.get_or_init(ask).await.clone();
            g.landed("k", &cell);
            r
        };
        let (a, b, c) = tokio::join!(one, async {
            let cell = g.flight("k");
            cell.get_or_init(ask).await.clone()
        }, async {
            let cell = g.flight("k");
            cell.get_or_init(ask).await.clone()
        });
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(a.is_ok() && b == a && c == a);
        // Landed: the next one goes out anew.
        let cell = g.flight("k");
        cell.get_or_init(ask).await.clone().unwrap();
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 2);
    }
}
