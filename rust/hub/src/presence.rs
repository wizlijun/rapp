//! Presence probe: every `every`, ask each saved host `Op::Ping` and emit `presence`.
//! Quiet by design: no `route`/`reconnecting` lines, and hub.log gets one `presence` line only when
//! a host's state changes. A host whose probe fails on auth (bad password) is left alone, shown
//! offline, until the user acts on it, so probes never pile up `auth_fail` lines on A. A host whose
//! A asked for its password on any hello (`Hub::refusals`), or whose direct connection A closed for a
//! password change, is reported offline with that answer, without asking, until a hello gets in
//! (`login_host`); such a refusal, and its end, are reported at once (`Hub::presence_now`), not at
//! the next round. A host that
//! does not answer, or has no saved address, is offline, not a halt, so it is seen when it comes back.
//! A does not log pings either. A host reached through the relay is probed with the relay's `connect`
//! (online iff it answers ok), never with a relayed stream. The relay counts `unknown id` against
//! this device, so a probe asks it only about hosts it may know (`link::probe_asks_relay`), and not
//! again in this run about one it said it does not know; one it said that of twice running is left
//! alone for an hour by every probe path, a relayed stream included (`misses`), and a probe writes a
//! `route` line only for `unknown id` or `locked…` (one per host in 10 minutes). An offline `presence`
//! carries the `error` that says why (`unknown id: …` when the relay does not know the ID).

use crate::link::QUIET;
use crate::{load, terms};
use crate::Hub;
use rapp_net::log::Lvl;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{interval, MissedTickBehavior};

/// Online = A answered, or an older A said "unknown op" (it is there, it just predates `ping`).
pub(crate) fn online<T>(r: &anyhow::Result<T>) -> bool {
    match r {
        Ok(_) => true,
        Err(e) => e.to_string() == "unknown op",
    }
}

/// Hosts to report at once, out of the round: a refusal heard or cleared, a connection A closed for
/// its password (`Hub::presence_now`). One pending entry per host however often it is asked for.
#[derive(Default)]
pub(crate) struct Now {
    ids: Mutex<HashSet<String>>,
    wake: Notify,
}

impl Now {
    pub(crate) fn ask(&self, id: &str) {
        self.ids.lock().unwrap().insert(id.to_string());
        self.wake.notify_one();
    }

    fn take(&self) -> HashSet<String> {
        std::mem::take(&mut *self.ids.lock().unwrap())
    }
}

impl Hub {
    /// Presence reports `id` now rather than at its next round (when presence runs at all). The
    /// report is the round's own, so it keeps the round's log line and watches in step.
    pub(crate) fn presence_now(&self, id: &str) {
        self.presence_now.ask(id);
    }

    /// The user asked to connect to `id` again: the next request finds its way anew (the LAN too, even when a failed move
    /// held it off) and what is watched there is asked for from the start. Sessions on the old link keep it. The link to
    /// the relay is checked as well: it may be what is wrong.
    pub(crate) async fn start_over(&self, id: &str) {
        self.log.event(Lvl::Info, "start_over", json!({"id": id}));
        self.stop_watches(id).await;
        self.uncache(id);
        self.upgrade_now(id);
        self.net_suspect();
    }

    /// Stops all that is watched on host `id`.
    pub(crate) async fn stop_watches(&self, id: &str) {
        terms::stop_watch(self, id);
        crate::labels::stop_watch(self, id);
        crate::components::stop_watch(self, id);
        crate::screen::stop_watch(self, id);
        load::stop_watch(self, id).await;
        crate::ai_usage::stop_watch(self, id).await;
    }
}

pub(crate) async fn run(hub: Arc<Hub>, every: Duration) {
    let mut tick = interval(every);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last: HashMap<String, bool> = HashMap::new();
    let mut wake = hub.net.wake.subscribe();
    let mut pause = hub.pause_watch();
    // A device the user folded in an earlier run is not probed at start either.
    hub.folded_ready().await;
    loop {
        // The network changed (`Hub::rebind`), or a quiet pause ended: a round now, and the next one
        // `every` after it. A host asked for out of the round (`Hub::presence_now`): that host now, and
        // the round as it was.
        let only = tokio::select! {
            _ = tick.tick() => None,
            _ = wake.changed() => { tick.reset(); None }
            _ = crate::pause::resumed(hub.quiet_paused, &mut pause) => { tick.reset(); None }
            _ = hub.presence_now.wake.notified() => Some(hub.presence_now.take()),
        };
        if hub.paused() {
            // Dropped, hosts asked for out of the round included: the first round after the resume (at
            // once where the resume starts one, else at the next tick) reports every host.
            continue;
        }
        let mut hosts = hub.hosts.all();
        match &only {
            None => {
                terms::stop_gone(&hub, &hosts);
                crate::labels::stop_gone(&hub, &hosts);
                crate::components::stop_gone(&hub, &hosts);
                crate::screen::stop_gone(&hub, &hosts);
                load::stop_gone(&hub, &hosts).await;
                crate::ai_usage::stop_gone(&hub, &hosts).await;
            }
            Some(ids) => hosts.retain(|h| ids.contains(&h.id)),
        }
        for host in hosts {
            // Paused in the middle of the round: the rest wait for the round the resume starts, and the
            // host being probed is not reported (its probe was given up, which says nothing about it).
            if hub.quiet() {
                break;
            }
            // Folded in the GUI: left alone; when it is opened again its first report counts as a change.
            if hub.folded(&host.id) {
                last.remove(&host.id);
                continue;
            }
            // A host a session waits for is asked by its watch, on its own cadence.
            if hub.probe_halt.lock().unwrap().contains(&host.id) || hub.watches.has(&host.id) {
                continue;
            }
            let r = QUIET.scope(true, hub.probe(&host)).await;
            if hub.quiet() || r.as_ref().is_err_and(crate::pause::is_background) {
                break;
            }
            if hub.hosts.get(&host.id).is_none() || hub.folded(&host.id) {
                last.remove(&host.id);
                continue; // removed or folded while the probe was in flight: no watch starts, nothing is said
            }
            let online = online(&r);
            if online {
                terms::ensure_watch(&hub, &host);
                crate::labels::ensure_watch(&hub, &host);
                crate::components::ensure_watch(&hub, &host);
                crate::screen::ensure_watch(&hub, &host);
                load::ensure_watch(&hub, &host);
                crate::ai_usage::ensure_watch(&hub, &host);
            } else {
                hub.stop_watches(&host.id).await;
            }
            if last.insert(host.id.clone(), online) != Some(online) {
                hub.log.event(Lvl::Info, "presence", json!({"id":host.id,"online":online}));
            }
            let mut ev = json!({"event":"presence","id":host.id,"online":online});
            if let (false, Err(e)) = (online, &r) {
                ev["error"] = format!("{e:#}").into();
            }
            hub.emit(ev, &None).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::online;
    use anyhow::anyhow;

    #[test]
    fn unknown_op_counts_as_online() {
        assert!(online(&Ok(())));
        assert!(online::<()>(&Err(anyhow!("unknown op"))));
        assert!(!online::<()>(&Err(anyhow!("offline"))));
        assert!(!online::<()>(&Err(anyhow!("timed out"))));
    }
}
