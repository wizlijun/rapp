//! This service's own way out to the relay (`state.outbound`: port maps, other devices' port lists, `hosts`, the
//! center through a share), apart from its registration (`relay_link`) and the hub's. When that way failed and
//! nothing else said so, every map and port list broke with the relay itself fine (2026-12-18): now its state is in
//! the status (`relay_out`, spec 2026-12-18-rapp-service-down-banner §5), it is checked again every
//! `CHECK_EVERY` while it fails (each failure moves it to a new UDP port), and a request that runs out of time
//! while it fails says `relay unreachable`, not `offline`.

use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use rapp_wire::Key;
use serde_json::{json, Value};
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::task::JoinHandle;

/// While the way out fails, it is tried again this often.
pub const CHECK_EVERY: Duration = Duration::from_secs(15);

/// What a request that ran out of time says: `relay unreachable` while the way out to the relay fails, else
/// `offline`.
pub fn unreached(state: &State) -> &'static str {
    if state.outbound.relay_failing() {
        "relay unreachable"
    } else {
        "offline"
    }
}

/// `"relay_out"` (`ok` / `error`, null before any try) and `"relay_out_error"` for the status.
pub fn status(state: &State) -> (Option<&'static str>, Option<String>) {
    match state.outbound.relay_health() {
        None => (None, None),
        Some(Ok(())) => (Some("ok"), None),
        Some(Err(e)) => (Some("error"), Some(e)),
    }
}

/// The relay and key as configured now; None without either.
fn road(state: &State) -> Option<(String, Key)> {
    let cfg = state.cfg.lock().unwrap();
    Some((cfg.relay.clone()?, cfg.key.as_deref()?.parse().ok()?))
}

/// IPC `relay_check` (the bar's 「重试」): tries the way out now.
pub async fn check(state: &State) -> Value {
    let Some((addr, key)) = road(state) else { return err("relay not set") };
    match state.outbound.check_relay(&addr, &key).await {
        Ok(()) => ok(json!({})),
        Err(e) => err(&format!("{e:#}")),
    }
}

/// Hears every change of the way out (logged as `relay_out`, and the status pushed), and tries it again every
/// `CHECK_EVERY` while it fails.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    let weak: Weak<State> = Arc::downgrade(&state);
    state.outbound.on_relay(Arc::new(move |e: Option<&str>| {
        let Some(s) = weak.upgrade() else { return };
        let v = match e {
            None => json!({"state": "ok"}),
            Some(e) => json!({"state": "error", "error": e}),
        };
        s.log.event(if e.is_some() { Lvl::Warn } else { Lvl::Info }, "relay_out", v);
        s.notify();
    }));
    let weak = Arc::downgrade(&state);
    drop(state);
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(CHECK_EVERY);
        tick.tick().await;
        loop {
            tick.tick().await;
            let Some(state) = weak.upgrade() else { return };
            if !state.outbound.relay_failing() {
                continue;
            }
            if let Some((addr, key)) = road(&state) {
                let _ = state.outbound.check_relay(&addr, &key).await;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The way out failing shows in the status with why, a request out of time then says `relay unreachable`,
    /// and 「重试」 without a relay says so.
    #[tokio::test]
    async fn a_failing_way_out_is_in_the_status_and_says_relay_unreachable() {
        let d = crate::term_cmd::tests::dev(|_| None).await;
        let state = &d.svc.state;
        assert_eq!(unreached(state), "offline");
        assert_eq!(state.status()["relay_out"], Value::Null);
        assert_eq!(check(state).await["error"], "relay not set");
        {
            let mut cfg = state.cfg.lock().unwrap();
            cfg.relay = Some("nosuch.invalid:22028".into());
            cfg.key = Some(Key { relay: Some([7; 16]), root: [1; 16] }.to_string());
        }
        let r = check(state).await;
        assert!(r["error"].as_str().is_some_and(|e| e.starts_with("relay unreachable")), "{r}");
        let st = state.status();
        assert_eq!(st["relay_out"], "error");
        assert!(st["relay_out_error"].as_str().is_some_and(|e| e.starts_with("relay unreachable")), "{st}");
        assert_eq!(unreached(state), "relay unreachable");
    }
}
