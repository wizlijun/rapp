//! Follow the screen (spec 2026-12-08 login window, §4): a device whose `list_apps` capabilities carry
//! `follows_screen` has one `watch_screen` stream, every line of it a `screen` event with the device's id;
//! it starts when the bit is seen, stops when the device goes offline and starts again when it is back.
//! `hand_over` is asked of the device.

use crate::hosts::Host;
use crate::link::QUIET;
use crate::Hub;
use anyhow::{Context, Result};
use rapp_net::line::{check, read_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// Hosts whose bit was seen, the watch each has, and who was last on each screen.
#[derive(Default)]
pub(crate) struct Screens {
    on: Mutex<HashSet<String>>,
    tasks: Mutex<HashMap<String, JoinHandle<()>>>,
    /// Host id → who is on its screen (`who_key`) and when that last changed (None: as first heard).
    seen: Mutex<HashMap<String, (String, Option<Instant>)>>,
}

/// Who a `screen` is: the person or the login window, not whether the system component is there.
fn who_key(screen: &Value) -> String {
    format!("{}/{}/{}", screen["who"], screen["name"], screen["own"])
}

/// Whether a `list_apps` reply says the device follows the screen.
pub(crate) fn follows(reply: &Value) -> bool {
    reply["capabilities"]["follows_screen"] == true
}

/// The event for one line of the stream from device `id`.
fn screen_event(id: &str, line: &Value) -> Value {
    json!({"event":"screen","id":id,"screen":line["screen"]})
}

impl Screens {
    /// Records whether `id` follows the screen; true when a watch is now wanted.
    fn set(&self, id: &str, on: bool) -> bool {
        let mut set = self.on.lock().unwrap();
        if on {
            set.insert(id.to_string());
        } else {
            set.remove(id);
        }
        on
    }

    fn wanted(&self, id: &str) -> bool {
        self.on.lock().unwrap().contains(id)
    }

    fn stop(&self, id: &str) {
        if let Some(task) = self.tasks.lock().unwrap().remove(id) {
            task.abort();
        }
        self.seen.lock().unwrap().remove(id);
    }

    /// A line of `id`'s stream said `screen`: notes when who is on it changed.
    fn heard(&self, id: &str, screen: &Value, now: Instant) {
        let key = who_key(screen);
        let mut seen = self.seen.lock().unwrap();
        match seen.get_mut(id) {
            Some((was, at)) if *was != key => (*was, *at) = (key, Some(now)),
            Some(_) => {}
            None => {
                seen.insert(id.to_string(), (key, None));
            }
        }
    }

    /// Whether who is on `id`'s screen changed in the last `within`.
    pub(crate) fn moved_within(&self, id: &str, within: Duration) -> bool {
        self.seen.lock().unwrap().get(id).and_then(|(_, at)| *at).is_some_and(|at| at.elapsed() <= within)
    }
}

/// A `list_apps` reply came from `host`: its watch starts if it carries the bit, and stops if it does not.
pub(crate) fn note_apps(hub: &Arc<Hub>, host: &Host, reply: &Value) {
    if hub.screens.set(&host.id, follows(reply)) {
        ensure_watch(hub, host);
    } else {
        hub.screens.stop(&host.id);
    }
}

/// Starts `host`'s watch if it is wanted and none runs.
pub(crate) fn ensure_watch(hub: &Arc<Hub>, host: &Host) {
    if hub.folded(&host.id) {
        return; // folded in the GUI: nothing is watched there
    }
    if !hub.screens.wanted(&host.id) {
        return;
    }
    let mut tasks = hub.screens.tasks.lock().unwrap();
    if tasks.get(&host.id).is_some_and(|t| !t.is_finished()) {
        return;
    }
    tasks.insert(host.id.clone(), tokio::spawn(watch(hub.clone(), host.clone())));
}

/// `id` went offline: the watch stops; the bit is kept, so the watch starts when it is back.
pub(crate) fn stop_watch(hub: &Hub, id: &str) {
    hub.screens.stop(id);
}

/// Forgets the hosts no longer in `hosts`.
pub(crate) fn stop_gone(hub: &Hub, hosts: &[Host]) {
    let gone: Vec<String> = hub.screens.on.lock().unwrap().iter().filter(|id| !hosts.iter().any(|h| h.id == **id)).cloned().collect();
    for id in gone {
        hub.screens.set(&id, false);
        hub.screens.stop(&id);
    }
}

/// `hand_over {id}` → `handed_over`.
pub(crate) async fn hand_over(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v.get("id").and_then(Value::as_str).context("missing id")?;
    let host = hub.host(id)?;
    hub.request(&host, &Op::HandOver).await?;
    Ok(json!({"event":"handed_over","id":id}))
}

/// One watch: each line is a `screen` event. Quiet, as the other watches are. Ends with the stream; the next
/// presence round starts it again. A device that predates it (`unknown op`) is not asked again.
async fn watch(hub: Arc<Hub>, host: Host) {
    let id = host.id.as_str();
    let mut path = "";
    let Err(e) = QUIET.scope(true, follow(&hub, &host, &mut path)).await;
    if hub.hosts.get(id).is_none() {
        return;
    }
    if !path.is_empty() {
        hub.stream_ended(id, path, &e);
    }
    if format!("{e:#}") == "unknown op" {
        hub.screens.set(id, false);
    }
}

async fn follow(hub: &Hub, host: &Host, path: &mut &'static str) -> Result<std::convert::Infallible> {
    let (mut s, mut r, went) = hub.request(host, &Op::WatchScreen).await?;
    *path = went;
    loop {
        hub.screens.heard(&host.id, &r["screen"], Instant::now());
        hub.emit(screen_event(&host.id, &r), &None).await;
        r = check(read_json(&mut s).await?)?;
    }
}

#[cfg(test)]
mod tests {
    use super::{follows, screen_event, Screens};
    use serde_json::json;
    use std::time::{Duration, Instant};

    #[test]
    fn screen_stream_only_for_follows_screen() {
        assert!(follows(&json!({"capabilities":{"follows_screen":true}})));
        assert!(!follows(&json!({"capabilities":{"ports":true}})));
        assert!(!follows(&json!({"apps":[]})));
        let s = Screens::default();
        assert!(!s.wanted("d1"));
        assert!(s.set("d1", true));
        assert!(s.wanted("d1"));
        assert!(!s.wanted("d2"));
        assert!(!s.set("d1", false));
        assert!(!s.wanted("d1"));
    }

    /// A following session that closes right after its device's screen changed was moved by it, not cut off.
    #[test]
    fn screen_moves_are_timed() {
        let s = Screens::default();
        let now = Instant::now();
        let me = json!({"who":"user","name":"bob","own":true,"installed":true});
        s.heard("d1", &me, now);
        assert!(!s.moved_within("d1", Duration::from_secs(2)), "the first line is no change");
        // Only `installed` changed: still the same person on the screen.
        s.heard("d1", &json!({"who":"user","name":"bob","own":true,"installed":false}), now);
        assert!(!s.moved_within("d1", Duration::from_secs(2)));
        s.heard("d1", &json!({"who":"loginwindow","own":false,"installed":true}), now);
        assert!(s.moved_within("d1", Duration::from_secs(2)));
        assert!(!s.moved_within("d2", Duration::from_secs(2)));
        let long_ago = now - Duration::from_secs(5);
        s.heard("d2", &me, long_ago);
        s.heard("d2", &json!({"who":"loginwindow","own":false}), long_ago);
        assert!(!s.moved_within("d2", Duration::from_secs(2)), "a change long ago");
        s.stop("d1");
        assert!(!s.moved_within("d1", Duration::from_secs(2)), "forgotten with its watch");
    }

    #[test]
    fn screen_event_carries_device_id() {
        let line = json!({"ok":true,"screen":{"who":"user","name":"bob","own":false,"installed":true}});
        assert_eq!(
            screen_event("d1", &line),
            json!({"event":"screen","id":"d1","screen":{"who":"user","name":"bob","own":false,"installed":true}})
        );
    }
}
