//! `{"cmd":"presence","paused":bool}`: the app went to the background, or came back.
//!
//! Without `quiet_paused` (iOS) only the presence probe skips its ticks. With it (Android spec §2.3)
//! the hub goes quiet: the loops that dial (presence, the share asks, the network monitor, the LAN
//! upgrade, the offline watches) skip their turns and give up a dial in flight, a request from the GUI
//! is refused as offline, and a local connection to a share port is refused. A second after the pause
//! the hub is hushed: what is still dialing gives up, and every connection is closed: the cached host
//! links, the relay, the share connections and the host watches on them. That is done again every
//! second while paused. The UDP socket and the localhost listeners stay open; nothing goes out on
//! them. When the pause ends the loops run at once: a presence round, a share ask, and the relay
//! dialed again.
//!
//! A resume always wins over the sweep of the pause before it: each pause has its own epoch, and the
//! sweep closes nothing once the epoch moved on, checked under the same lock the resume takes.

use crate::{labels, load, terms, Hub};
use anyhow::Result;
use rapp_net::log::Lvl;
use serde_json::json;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

const HUSH_EVERY: Duration = Duration::from_secs(1);

/// Work refused, or given up, because the app is in the background. The GUI shows it as offline.
#[derive(Debug)]
pub(crate) struct Background;

impl std::fmt::Display for Background {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("offline: in the background")
    }
}

impl std::error::Error for Background {}

pub(crate) fn is_background(e: &anyhow::Error) -> bool {
    e.downcast_ref::<Background>().is_some()
}

impl Hub {
    /// Whether the GUI paused presence (the app is in the background).
    pub(crate) fn paused(&self) -> bool {
        *self.paused.borrow()
    }

    /// Paused, and with `quiet_paused`: nothing may go out.
    pub(crate) fn quiet(&self) -> bool {
        self.quiet_paused && self.paused()
    }

    /// Quiet, and past the grace after the pause: nothing may stay connected either.
    pub(crate) fn hushed(&self) -> bool {
        *self.hushed.borrow()
    }

    /// For a loop's `resumed` branch.
    pub(crate) fn pause_watch(&self) -> watch::Receiver<bool> {
        self.paused.subscribe()
    }

    pub(crate) fn set_paused(self: &Arc<Self>, paused: bool) {
        let epoch = {
            let mut epoch = self.pause_epoch.lock().unwrap();
            let was = self.paused.send_replace(paused);
            if !self.quiet_paused || was == paused {
                return;
            }
            *epoch += 1;
            if !paused {
                self.hushed.send_replace(false);
            }
            *epoch
        };
        self.log.event(Lvl::Info, "quiet", json!({"on": paused}));
        if paused {
            tokio::spawn(hush_while_paused(self.clone(), epoch));
        }
    }

    /// Background work (presence, the LAN upgrade, the network monitor): refused while quiet, and given
    /// up when the pause comes in its middle.
    pub(crate) async fn unless_quiet<T>(&self, f: impl Future<Output = Result<T>>) -> Result<T> {
        self.cut(self.quiet(), &self.paused, f).await
    }

    /// A request of the GUI's: refused while quiet; one already on its way may finish in the grace after
    /// the pause, and is given up once the hub is hushed.
    pub(crate) async fn unless_away<T>(&self, f: impl Future<Output = Result<T>>) -> Result<T> {
        self.cut(self.quiet(), &self.hushed, f).await
    }

    /// A dial of the relay, which a request in the grace may still need: refused, or given up, once
    /// the hub is hushed.
    pub(crate) async fn unless_hushed<T>(&self, f: impl Future<Output = Result<T>>) -> Result<T> {
        self.cut(false, &self.hushed, f).await
    }

    /// `f`, unless `refuse`, or until `gate` turns true. Only with `quiet_paused`.
    async fn cut<T>(&self, refuse: bool, gate: &watch::Sender<bool>, f: impl Future<Output = Result<T>>) -> Result<T> {
        if !self.quiet_paused {
            return f.await;
        }
        let mut rx = gate.subscribe();
        if refuse || *rx.borrow_and_update() {
            return Err(Background.into());
        }
        tokio::select! {
            biased;
            _ = rx.wait_for(|on| *on) => Err(Background.into()),
            r = f => r,
        }
    }

    /// Hushes the hub for the pause of `epoch`: what is dialing gives up, and every connection is
    /// closed. A relay that refused the key stays cached, so the same key is not dialed again
    /// (`Hub::relay`). False, and nothing done, once that pause has ended.
    async fn hush(&self, epoch: u64) -> bool {
        {
            let now = self.pause_epoch.lock().unwrap();
            if *now != epoch {
                return false;
            }
            self.hushed.send_replace(true);
        }
        // A dial in flight holds the relay until it gives up, which `hushed` has just told it to.
        let mut relay = self.relay.lock().await;
        let (load, ai) = {
            let now = self.pause_epoch.lock().unwrap();
            if *now != epoch {
                return false;
            }
            terms::stop_gone(self, &[]);
            labels::stop_gone(self, &[]);
            crate::components::stop_gone(self, &[]);
            let load = load::take_all(self);
            let ai = crate::ai_usage::take_all(self);
            for (_, l) in self.links.lock().unwrap().drain() {
                l.close(b"background");
            }
            if relay.as_ref().is_some_and(|c| c.conn.refused().is_none()) {
                if let Some(c) = relay.take() {
                    c.conn.close();
                }
            }
            if let Some(p) = self.ports.get() {
                p.hush();
            }
            (load, ai)
        };
        drop(relay);
        load::gone(self, load).await;
        crate::ai_usage::gone(self, ai).await;
        true
    }
}

async fn hush_while_paused(hub: Arc<Hub>, epoch: u64) {
    let mut rx = hub.pause_watch();
    loop {
        tokio::select! {
            _ = tokio::time::sleep(HUSH_EVERY) => {}
            _ = rx.wait_for(|p| !*p) => return,
        }
        if !hub.hush(epoch).await {
            return;
        }
    }
}

/// A loop's `select!` branch: with `quiet` (`quiet_paused`), returns when the pause ends, so the
/// loop runs its turn at once; never returns without.
pub(crate) async fn resumed(quiet: bool, rx: &mut watch::Receiver<bool>) {
    if quiet {
        while rx.changed().await.is_ok() {
            if !*rx.borrow_and_update() {
                return;
            }
        }
    }
    std::future::pending().await
}

#[cfg(test)]
mod tests {
    use crate::terms::Watch;
    use crate::{Opts, UpgradeTimes};

    /// The sweep checks the pause's epoch, sets `hushed`, then waits for the relay (a dial in flight holds
    /// it). A resume that lands in that wait must win: the sweep closes nothing once it has the relay.
    #[tokio::test]
    async fn a_resume_while_the_sweep_waits_for_the_relay_leaves_everything_open() {
        let dir = tempfile::tempdir().unwrap();
        let opts = Opts {
            home: dir.path().to_path_buf(),
            bin_dir: None,
            log: rapp_net::log::Log::file(&dir.path().join("logs"), "hub.log"),
            presence_every: None,
            upgrade: UpgradeTimes::default(),
            name: Some("Tab".into()),
            owns_access: true,
            embed_only: true,
            dual_stack: false,
            log_dir: None,
            map_ports: None,
            quiet_paused: true,
            await_folded: false,
            marker_dir: dir.path().join("config"),
        };
        let hub = crate::build(opts, tokio::io::sink()).unwrap();
        // What the resumed hub holds: a device's load watch.
        hub.load.0.lock().unwrap().insert("h1".into(), Watch::Unsupported);
        let relay = hub.relay.lock().await;
        hub.set_paused(true);
        let epoch = *hub.pause_epoch.lock().unwrap();
        let sweep = tokio::spawn({
            let hub = hub.clone();
            async move { hub.hush(epoch).await }
        });
        // Past the first check: hushed, and waiting for the relay.
        hub.hushed.subscribe().wait_for(|h| *h).await.unwrap();
        hub.set_paused(false);
        drop(relay);
        assert!(!sweep.await.unwrap(), "the sweep went on after the resume");
        assert!(!hub.hushed(), "still hushed after the resume");
        assert!(hub.load.0.lock().unwrap().contains_key("h1"), "the sweep closed what the resumed hub holds");
    }
}
