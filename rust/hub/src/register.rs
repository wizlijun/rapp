//! Phones and pads register their device id with the relay (spec 2026-12-02 §4.2). Only the hub
//! that owns `service.json` (`owns_access`: an app with no rapp-service) does: on a PC the service
//! registers, and the GUI's hub, which shares its key, would take that registration away.
//!
//! The relay keeps a registration on disk, so the phone need not stay connected for it: the hub
//! registers on every new connection to the relay, and at start dials once for it when
//! `relay-registered.json` does not name the relay and id in use. `id taken` is told to the app
//! once (`{"event":"id_taken","id"}`), which picks a new id; this run never tries that id again.
//! The hub serves no one: what the relay pushes to it is closed. The relay's list of revoked fingerprints it pushes is
//! kept in `relay-revoked.json` (P4 plan design 3), for the `hosts` event's `revoked`.

use crate::Hub;
use rapp_conn::relay::{Pushed, RelayConn};
use rapp_wire::msg::DeviceKind;
use rapp_wire::Fp;
use rapp_net::log::{Log, Lvl};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the relay answers a register whose id another device holds.
const ID_TAKEN: &str = "id taken";
/// Where the last registration that went through is kept, next to `service.json`.
const FILE: &str = "relay-registered.json";
const REGISTER_WAIT: Duration = Duration::from_secs(10);
/// The relay's list of revoked fingerprints, as last pushed, in the home.
pub(crate) const REVOKED_FILE: &str = "relay-revoked.json";

#[derive(Serialize, Deserialize, Default)]
struct Revoked {
    fps: Vec<String>,
}

/// Keeps `fps` as the relay's list (the whole file is replaced).
pub(crate) fn save_revoked(home: &Path, fps: &[Fp]) -> anyhow::Result<()> {
    rapp_net::config::write_json(&home.join(REVOKED_FILE), &Revoked { fps: fps.iter().map(|f| f.to_string()).collect() })
}

/// The relay's list as last kept; empty when there is none.
pub(crate) fn revoked_on_file(home: &Path) -> Vec<String> {
    rapp_net::config::read_json::<Revoked>(&home.join(REVOKED_FILE)).ok().flatten().unwrap_or_default().fps
}

/// What this device tells the relay it is: a phone or a pad is a phone (it may not revoke), anything else a computer.
fn own_kind() -> DeviceKind {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        DeviceKind::Phone
    } else {
        DeviceKind::Computer
    }
}

/// The ids the relay said are taken, in this run.
#[derive(Default)]
pub(crate) struct Taken(Mutex<HashSet<String>>);

/// `relay-registered.json`: this id was registered on this relay.
#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct OnFile {
    relay: String,
    id: String,
}

/// Whether `relay-registered.json` in `home` names `relay` and `id`.
fn on_file(home: &Path, relay: &str, id: &str) -> bool {
    let f: Option<OnFile> = rapp_net::config::read_json(&home.join(FILE)).ok().flatten();
    f.is_some_and(|f| f.relay == relay && f.id == id)
}

fn write_file(home: &Path, relay: &str, id: &str) -> anyhow::Result<()> {
    rapp_net::config::write_json(&home.join(FILE), &OnFile { relay: relay.into(), id: id.into() })
}

impl Hub {
    /// The relay address and the id to register there: None when this hub does not register (the
    /// service on this machine does), no relay or key is set, the id is missing or not valid, or the
    /// relay said it is taken.
    fn register_target(&self) -> Option<(String, String)> {
        if !self.owns_access {
            return None;
        }
        let home = self.at_home().0;
        let settings = rapp_conn::settings::load(&home);
        let (Some(relay), Some(_)) = (settings.relay, settings.key) else { return None };
        let id = rapp_conn::settings::own_id(&home);
        if id.is_empty() || self.taken.0.lock().unwrap().contains(&id) {
            return None;
        }
        Some((relay, id))
    }

    /// Registers this device's id on `conn` (no LAN addresses: nobody dials a phone), when this hub
    /// registers at all. A registration that went through is kept in `relay-registered.json`.
    pub(crate) async fn register_on(&self, conn: &RelayConn) {
        let Some((relay, id)) = self.register_target() else { return };
        let r = tokio::time::timeout(REGISTER_WAIT, conn.register(&id, &[], Some(own_kind()))).await;
        match r {
            Ok(Ok(())) => {
                let home = self.at_home().0;
                if !on_file(&home, &relay, &id) {
                    match write_file(&home, &relay, &id) {
                        Ok(()) => self.log.event(Lvl::Info, "relay_registered", json!({"id": id})),
                        Err(e) => self.log.event(Lvl::Warn, "relay_register", json!({"id": id, "error": format!("{e:#}")})),
                    }
                }
                // Asks for the relay's list of center services (center spec §11): an app with its own local ports maps
                // each, so it finds one without adding its device. A relay from before this refuses it.
                if self.ports.get().is_some() {
                    if let Ok(Err(e)) = tokio::time::timeout(REGISTER_WAIT, conn.center(None)).await {
                        self.log.event(Lvl::Info, "relay_center", json!({"ok": false, "error": format!("{e:#}")}));
                    }
                }
            }
            Ok(Err(e)) if e.chain().any(|c| c.to_string() == ID_TAKEN) => {
                // Said once, even when two connections hear it at the same time.
                if self.taken.0.lock().unwrap().insert(id.clone()) {
                    self.log.event(Lvl::Warn, "id_taken", json!({"id": id}));
                    self.emit(json!({"event":"id_taken","id":id}), &None).await;
                }
            }
            Ok(Err(e)) => self.log.event(Lvl::Warn, "relay_register", json!({"id": id, "error": format!("{e:#}")})),
            Err(_) => self.log.event(Lvl::Warn, "relay_register", json!({"id": id, "error": "timed out"})),
        }
    }
}

/// At start: when `relay-registered.json` does not name the relay and id in use, dials the relay
/// once and registers there (in the background, like every dial of `relay()`).
pub(crate) async fn at_start(hub: Arc<Hub>) {
    let Some((relay, id)) = hub.register_target() else { return };
    if on_file(&hub.at_home().0, &relay, &id) {
        return;
    }
    hub.log.event(Lvl::Info, "relay_register_due", json!({"id": id}));
    match hub.relay().await {
        Ok(Some((conn, _))) => hub.register_on(&conn).await,
        Ok(None) => {}
        Err(e) => hub.log.event(Lvl::Warn, "relay_register", json!({"id": id, "error": format!("{e:#}")})),
    }
}

/// Closes what the relay pushes on `conn` for as long as it lasts: a lookup of this device goes
/// unanswered (the relay tells the asker `offline`), a stream relayed to it ends at once. One log
/// line each, with the other side's address only. The relay's list of center services goes to `ports`; its list of
/// revoked fingerprints to `relay-revoked.json` in `home`.
pub(crate) fn refuse_pushes(log: Log, conn: RelayConn, ports: Option<Arc<crate::ports::HubPorts>>, home: PathBuf) {
    tokio::spawn(async move {
        loop {
            let (kind, peer) = match conn.next_push().await {
                Ok(Pushed::Incoming { peer, reply }) => {
                    drop(reply);
                    ("connect", peer)
                }
                Ok(Pushed::Relayed { peer, stream, .. }) => {
                    drop(stream);
                    ("relay", peer)
                }
                Ok(Pushed::Closed { .. }) | Err(_) => return,
                Ok(Pushed::Centers { seq, centers }) => {
                    if let Some(p) = &ports {
                        p.relay_centers(conn.id(), seq, centers.into_iter().map(|c| (c.id, c.port)).collect());
                    }
                    continue;
                }
                Ok(Pushed::Revoked(fps)) => {
                    if let Err(e) = save_revoked(&home, &fps) {
                        log.event(Lvl::Warn, "relay_revoked_save", json!({"error": format!("{e:#}")}));
                    }
                    continue;
                }
                Ok(Pushed::GoingAway { .. }) => continue,
            };
            log.event(Lvl::Info, "relay_incoming_closed", json!({"kind": kind, "peer": peer}));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_relays_revoked_list_is_kept_whole() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert!(revoked_on_file(home).is_empty());
        let (a, b) = (rapp_wire::Fp([1; 32]), rapp_wire::Fp([2; 32]));
        save_revoked(home, &[a, b]).unwrap();
        assert_eq!(revoked_on_file(home), [a.to_string(), b.to_string()]);
        save_revoked(home, &[]).unwrap();
        assert!(revoked_on_file(home).is_empty());
        let text = std::fs::read_to_string(home.join(REVOKED_FILE)).unwrap();
        assert!(text.contains("\"fps\""), "{text}");
    }

    #[test]
    fn a_phone_says_it_is_a_phone() {
        let want = if cfg!(any(target_os = "ios", target_os = "android")) { DeviceKind::Phone } else { DeviceKind::Computer };
        assert_eq!(own_kind(), want);
    }

    #[test]
    fn on_file_needs_the_same_relay_and_id() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert!(!on_file(home, "r:1", "123456789"));
        write_file(home, "r:1", "123456789").unwrap();
        assert!(on_file(home, "r:1", "123456789"));
        assert!(!on_file(home, "r:2", "123456789"));
        assert!(!on_file(home, "r:1", "223456789"));
        std::fs::write(home.join(FILE), b"not json").unwrap();
        assert!(!on_file(home, "r:1", "123456789"));
    }
}
