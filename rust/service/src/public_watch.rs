//! A device made public while others are connected (`rapp lock public on`, the app's settings) shows them out
//! (app-lock R15): the gates refuse every new connection, and this ends the ones already in, like a password change.

use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// How often the public mark is looked at.
pub const EVERY: Duration = Duration::from_secs(5);

/// The close code and reason the gates give a visitor of a public computer.
pub const CLOSE_PUBLIC: u32 = 1;
pub const PUBLIC_DEVICE: &str = "public device";

/// The JetKVM build has no app lock, so no public mark (rapp-edge design §3.1).
#[cfg(not(feature = "full"))]
pub fn spawn(_state: Arc<State>, _every: Duration) -> Option<JoinHandle<()>> {
    None
}

/// Looks at the public mark every `every`; when it turns on, every connection in is closed. None without app-lock places.
#[cfg(feature = "full")]
pub fn spawn(state: Arc<State>, every: Duration) -> Option<JoinHandle<()>> {
    state.applock.as_ref()?;
    Some(tokio::spawn(async move {
        let mut was = state.is_public();
        let mut tick = tokio::time::interval(every);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await;
        loop {
            tick.tick().await;
            let now = state.is_public();
            if now && !was {
                let closed = state.conns.close_all_with(CLOSE_PUBLIC, PUBLIC_DEVICE);
                state
                    .log
                    .event(Lvl::Info, "public_on", json!({"closed": closed}));
                state.notify();
            }
            was = now;
        }
    }))
}
