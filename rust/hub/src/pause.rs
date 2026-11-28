//! `{"cmd":"presence","paused":bool}`: the app went to the background, or came back.
//!
//! Without `quiet_paused` (iOS) only the presence probe skips its ticks. With it (Android spec §2.3)
//! the hub goes quiet: the loops that dial (presence, the share asks, the network monitor, the LAN
//! upgrade, the offline watches) skip their turns, a local connection to a share port is refused,
//! and a second after the pause every connection is closed: the cached host links, the relay, the
//! share connections and the host watches on them. That is done again every second while paused,
//! for one that a request in flight opened meanwhile. The UDP socket and the localhost listeners
//! stay open; nothing goes out on them. When the pause ends the loops run at once: a presence
//! round, a share ask, and the relay dialed again.

use crate::{labels, load, terms, Hub};
use rapp_net::log::Lvl;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

const HUSH_EVERY: Duration = Duration::from_secs(1);

impl Hub {
    /// Whether the GUI paused presence (the app is in the background).
    pub(crate) fn paused(&self) -> bool {
        *self.paused.borrow()
    }

    /// Paused, and with `quiet_paused`: nothing may go out.
    pub(crate) fn quiet(&self) -> bool {
        self.quiet_paused && self.paused()
    }

    /// For a loop's `resumed` branch.
    pub(crate) fn pause_watch(&self) -> watch::Receiver<bool> {
        self.paused.subscribe()
    }

    pub(crate) fn set_paused(self: &Arc<Self>, paused: bool) {
        let was = self.paused.send_replace(paused);
        if !self.quiet_paused || was == paused {
            return;
        }
        self.log.event(Lvl::Info, "quiet", json!({"on": paused}));
        if paused {
            tokio::spawn(hush_while_paused(self.clone()));
        }
    }

    /// Closes every connection the hub holds. A relay that refused the key stays cached, so the
    /// same key is not dialed again (`Hub::relay`).
    async fn hush(&self) {
        terms::stop_gone(self, &[]);
        labels::stop_gone(self, &[]);
        load::stop_gone(self, &[]).await;
        let links: Vec<_> = self.links.lock().unwrap().drain().map(|(_, l)| l).collect();
        for l in links {
            l.close(b"background");
        }
        {
            let mut relay = self.relay.lock().await;
            if relay.as_ref().is_some_and(|c| c.conn.refused().is_none()) {
                if let Some(c) = relay.take() {
                    c.conn.close();
                }
            }
        }
        if let Some(p) = self.ports.get() {
            p.hush();
        }
    }
}

async fn hush_while_paused(hub: Arc<Hub>) {
    let mut rx = hub.pause_watch();
    loop {
        tokio::select! {
            _ = tokio::time::sleep(HUSH_EVERY) => {}
            _ = rx.wait_for(|p| !*p) => return,
        }
        hub.hush().await;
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
