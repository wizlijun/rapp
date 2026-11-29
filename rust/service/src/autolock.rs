//! Locks A 10 s after the last remote app or desktop closes (spec 2026-11-15 §6).

use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

pub const GRACE: Duration = Duration::from_secs(10);

/// A session that keeps A unlocked: a viewing session, not a file-transfer side connection or a terminal.
pub fn counted(app: &str, side: bool) -> bool {
    !side && !app.starts_with("term:")
}

/// On Windows, auto-lock is only active when installed as a system service (spec §6.9).
pub(crate) fn allowed(windows: bool, resident: Option<crate::supervise::Resident>) -> bool {
    !windows || resident == Some(crate::supervise::Resident::System)
}

/// Auto-lock is on and 不锁屏 is off (and permitted by resident mode on Windows).
fn armed(state: &State) -> bool {
    if !allowed(cfg!(windows), state.resident) {
        return false;
    }
    let cfg = state.cfg.lock().unwrap();
    cfg.auto_lock() && !cfg.no_lock()
}

pub fn spawn(state: Arc<State>, grace: Duration) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut rx = state.changed.subscribe();
        let mut prev = state.counted_sessions();
        let mut deadline: Option<Instant> = None;
        loop {
            tokio::select! {
                r = rx.changed() => {
                    if r.is_err() {
                        return;
                    }
                    let n = state.counted_sessions();
                    let on = armed(&state);
                    if n > 0 || !on {
                        deadline = None;
                    } else if prev > 0 {
                        deadline = Some(Instant::now() + grace);
                    }
                    prev = n;
                }
                _ = tokio::time::sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    deadline = None;
                    if state.counted_sessions() == 0 && armed(&state) {
                        match crate::workers::lock(&state).await {
                            Ok(true) => state.log.event(Lvl::Info, "auto_lock", json!({})),
                            Ok(false) => state.log.msg(Lvl::Info, "auto-lock: already locked"),
                            Err(e) => state.log.event(Lvl::Warn, "auto_lock_failed", json!({"error": format!("{e:#}")})),
                        }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counted_is_every_viewing_session_but_terminals_and_side_connections() {
        for app in ["com.apple.TextEdit", "desktop:", "desktop:2"] {
            assert!(counted(app, false), "{app}");
        }
        assert!(!counted("term:abc", false));
        assert!(!counted("com.apple.TextEdit", true));
    }

    #[test]
    fn autolock_is_off_in_user_mode_on_windows() {
        use crate::supervise::Resident;
        assert!(!allowed(true, None));
        assert!(!allowed(true, Some(Resident::User)));
        assert!(allowed(true, Some(Resident::System)));
        assert!(allowed(false, None));
        assert!(allowed(false, Some(Resident::User)));
    }
}
