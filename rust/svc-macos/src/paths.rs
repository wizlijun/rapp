//! Fixed locations and timing for the macOS system service.

use std::path::PathBuf;
use std::time::Duration;

pub const DAEMON_LABEL: &str = "com.rapp.daemon";
pub const AGENT_LABEL: &str = "com.rapp.service";
pub const DAEMON_PLIST: &str = "/Library/LaunchDaemons/com.rapp.daemon.plist";
pub const AGENT_PLIST: &str = "/Library/LaunchAgents/com.rapp.service.plist";
pub const SUPPORT_DIR: &str = "/Library/Application Support/rapp";
pub const OWNER_FILE: &str = "/Library/Application Support/rapp/owner";
pub const UPDATE_URL_FILE: &str = "/Library/Application Support/rapp/update-url";
pub const PREVIOUS_DIR: &str = "/Library/Application Support/rapp/previous";
pub const INSTALL_LEVEL_FILE: &str = "/Library/Application Support/rapp/install-level";
/// Where `rapp-daemon` downloads and unpacks new versions (root-owned, 0700).
pub const CACHE_DIR: &str = "/Library/Caches/rapp/update";
pub const LOG_DIR: &str = "/Library/Logs/rapp";
pub const SOCK: &str = "/var/run/rapp/daemon.sock";
pub const SOCK_ENV: &str = "RAPP_DAEMON_SOCK";
pub const APP: &str = "/Applications/rapp.app";

/// Prelogin restart backoff: 1, 2, 4 … capped at 60 s.
pub const BACKOFF_FIRST: Duration = Duration::from_secs(1);
pub const BACKOFF_MAX: Duration = Duration::from_secs(60);
pub const HANDOFF_GRACE: Duration = Duration::from_secs(10);
pub const HELLO_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
pub const SPAWN_HOST_CONCURRENCY: usize = 4;

/// The daemon socket; tests override it with `RAPP_DAEMON_SOCK`.
pub fn sock_path() -> PathBuf {
    std::env::var_os(SOCK_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(SOCK))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sock_env_override() {
        std::env::set_var("RAPP_DAEMON_SOCK", "/tmp/t.sock");
        assert_eq!(sock_path(), std::path::PathBuf::from("/tmp/t.sock"));
        std::env::remove_var("RAPP_DAEMON_SOCK");
        assert_eq!(sock_path(), std::path::PathBuf::from(SOCK));
    }
}
