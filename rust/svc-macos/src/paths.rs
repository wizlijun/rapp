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
/// The prelogin security event ledger (security patrol spec §7.2.7): written by `rapp-service --prelogin` (root),
/// read by the owner's `rapp-service` through an ACL (`sec_dir::prepare`). Must be `sec_dir_in(SUPPORT_DIR)`.
pub const SEC_DIR: &str = "/Library/Application Support/rapp/sec";
/// `daemon.log`, `prelogin.log` and `hand.log` live here.
pub const LOG_DIR: &str = "/Library/Logs/rapp";
pub const SOCK: &str = "/var/run/rapp/daemon.sock";
pub const SOCK_ENV: &str = "RAPP_DAEMON_SOCK";
/// The screen-only daemon (`rapp-daemon daemon --screen-only`) and its hands.
pub const SCREEN_SOCK: &str = "/var/run/rapp/screen.sock";
pub const SCREEN_SOCK_ENV: &str = "RAPP_SCREEN_SOCK";
/// Installed by `sudo rapp screen install` (scripts/pkg/screen-install.sh).
pub const SCREEN_DAEMON_PLIST: &str = "/Library/LaunchDaemons/com.rapp.screen-daemon.plist";
pub const APP: &str = "/Applications/rapp.app";

/// Prelogin restart backoff: 1, 2, 4 … capped at 60 s.
pub const BACKOFF_FIRST: Duration = Duration::from_secs(1);
pub const BACKOFF_MAX: Duration = Duration::from_secs(60);
pub const HANDOFF_GRACE: Duration = Duration::from_secs(10);
pub const HELLO_CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
pub const SPAWN_HOST_CONCURRENCY: usize = 4;

/// The prelogin security event ledger in `support` (the daemon's `SUPPORT_DIR`; a temporary one in tests).
pub fn sec_dir_in(support: &std::path::Path) -> PathBuf {
    support.join("sec")
}

/// The daemon socket; tests override it with `RAPP_DAEMON_SOCK`.
pub fn sock_path() -> PathBuf {
    env_or(SOCK_ENV, SOCK)
}

/// The screen-only daemon's socket; tests override it with `RAPP_SCREEN_SOCK`.
pub fn screen_sock_path() -> PathBuf {
    env_or(SCREEN_SOCK_ENV, SCREEN_SOCK)
}

fn env_or(var: &str, default: &str) -> PathBuf {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default))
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

    #[test]
    fn sec_dir_is_in_the_support_dir() {
        assert_eq!(sec_dir_in(std::path::Path::new(SUPPORT_DIR)), std::path::PathBuf::from(SEC_DIR));
        assert_eq!(SEC_DIR, "/Library/Application Support/rapp/sec");
    }

    #[test]
    fn screen_sock_env_override() {
        std::env::set_var("RAPP_SCREEN_SOCK", "/tmp/s.sock");
        assert_eq!(screen_sock_path(), std::path::PathBuf::from("/tmp/s.sock"));
        std::env::remove_var("RAPP_SCREEN_SOCK");
        assert_eq!(screen_sock_path(), std::path::PathBuf::from(SCREEN_SOCK));
    }
}
