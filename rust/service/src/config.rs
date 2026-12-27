//! `service.json` (0600): id, name, password, optional ports (spec §3).

use anyhow::Result;
use rapp_net::crypto::{is_valid_id, random_id, random_password};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_PORT: u16 = rapp_net::addr::DEFAULT_PEER_PORT;
pub const DEFAULT_IPC_PORT: u16 = 22029;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipc_port: Option<u16>,
    /// Where `latest.json` is fetched from; `rapp_update::DEFAULT_URL` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_url: Option<String>,
    /// The proxy scheduled checks and downloads go through (`rapp update proxy`, headless design §5); a `--proxy` of
    /// `rapp update` wins. None: straight out, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_proxy: Option<String>,
    /// Install by itself when nobody is using rApp (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<bool>,
    /// The scheduled checks (default true); the 检查更新 button works either way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_updates: Option<bool>,
    /// Lock A when the last remote app or desktop closes (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_lock: Option<bool>,
    /// 不锁屏: keep A awake and skip auto-lock (default false).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_lock: Option<bool>,
    /// 有活在跑时不睡: no idle sleep while a terminal is at work (default true; awake spec §2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub awake: Option<bool>,
    /// The relay as `host:port`; with `key`, the service keeps a connection to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    /// The key text (`rapp…`); devices holding the same key trust each other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// "each": log every forwarded connection; otherwise one summary line per device and port (`forward_log::Mode`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward_log: Option<String>,
    /// Set by `load_or_init` when it dropped a 0.5.5 (relay1) `relay` + `key`; never saved.
    #[serde(skip)]
    pub legacy_dropped: bool,
    /// Set by `load_or_init` when it filled in the host name as the name (a new data root); never
    /// saved. macOS may then add the account (`default_name`, multi-account design §6.1).
    #[serde(skip)]
    pub name_defaulted: bool,
}

impl Config {
    /// Reads `service.json`, filling in id / password / name on first start.
    /// An old `secret` field is ignored and drops out on the next save; empty `relay` / `key` count as unset.
    /// A `key` that is not a 0.6 key (0.5.5's relay1 key) is dropped with its `relay`, and the file saved.
    pub fn load_or_init(home: &Path) -> Result<Config> {
        let path = home.join("service.json");
        let mut cfg: Config = rapp_net::config::read_json(&path)?.unwrap_or_default();
        cfg.relay = cfg.relay.take().filter(|s| !s.is_empty());
        cfg.key = cfg.key.take().filter(|s| !s.is_empty());
        if cfg.key.as_deref().is_some_and(|k| k.parse::<rapp_wire::Key>().is_err()) {
            (cfg.relay, cfg.key, cfg.legacy_dropped) = (None, None, true);
        }
        let has_id = cfg.id.as_deref().is_some_and(is_valid_id);
        let fresh = !has_id || cfg.password.is_empty() || cfg.name.is_empty() || cfg.legacy_dropped;
        if !has_id {
            cfg.id = Some(random_id());
        }
        if cfg.password.is_empty() {
            cfg.password = random_password();
        }
        if cfg.name.is_empty() {
            cfg.name = rapp_net::config::hostname();
            cfg.name_defaulted = true;
        }
        if fresh {
            cfg.save(home)?;
        }
        Ok(cfg)
    }

    /// Reads `service.json` strictly read-only without ever writing or generating files, and
    /// never through a symlink (`O_NOFOLLOW` on unix: a symlink is an error, not followed).
    /// Used by the `--prelogin` instance (Windows spec §7.6; macOS design §5.6, run as root).
    pub fn load_readonly(home: &Path) -> Result<Config> {
        let path = home.join("service.json");
        let mut cfg: Config = rapp_net::config::read_json_nofollow(&path)?.unwrap_or_default();
        cfg.relay = cfg.relay.take().filter(|s| !s.is_empty());
        cfg.key = cfg.key.take().filter(|s| !s.is_empty());
        if cfg.key.as_deref().is_some_and(|k| k.parse::<rapp_wire::Key>().is_err()) {
            (cfg.relay, cfg.key) = (None, None);
        }
        Ok(cfg)
    }

    pub fn save(&self, home: &Path) -> Result<()> {
        rapp_net::config::write_json(&home.join("service.json"), self)
    }

    #[cfg(feature = "full")]
    pub fn update_url(&self) -> String {
        self.update_url.clone().unwrap_or_else(|| rapp_update::DEFAULT_URL.to_string())
    }

    pub fn auto_update(&self) -> bool {
        self.auto_update.unwrap_or(true)
    }

    pub fn auto_lock(&self) -> bool {
        self.auto_lock.unwrap_or(true)
    }

    pub fn no_lock(&self) -> bool {
        self.no_lock.unwrap_or(false)
    }

    pub fn awake(&self) -> bool {
        self.awake.unwrap_or(true)
    }

    pub fn check_updates(&self) -> bool {
        self.check_updates.unwrap_or(true)
    }
}

/// A new data root's name: `<host>-<account>` when its ports `shifted` (another account's rApp
/// runs on this Mac, multi-account design §6.1), else the host name.
pub fn default_name(host: &str, user: &str, shifted: bool) -> String {
    if shifted && !user.is_empty() {
        format!("{host}-{user}")
    } else {
        host.to_string()
    }
}

/// This account's short name (`getpwuid_r(geteuid())`), else `$USER`, else empty.
#[cfg(target_os = "macos")]
pub fn account_name() -> String {
    use std::ffi::CStr;
    // SAFETY: geteuid takes no pointers and cannot fail.
    let uid = unsafe { libc::geteuid() };
    // SAFETY: passwd is plain data; all-zero is a valid initial value.
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: getpwuid_r writes into `pw` and `buf`, both live for the call; `out` points at `pw` or is null.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc == 0 && !out.is_null() && !pw.pw_name.is_null() {
        // SAFETY: pw_name is a NUL-terminated string inside `buf`, still alive.
        let name = unsafe { CStr::from_ptr(pw.pw_name) }.to_string_lossy().trim().to_string();
        if !name.is_empty() {
            return name;
        }
    }
    std::env::var("USER").map(|u| u.trim().to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::crypto::is_valid_id;

    #[test]
    fn first_start_picks_its_own_id_and_keeps_it() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load_or_init(dir.path()).unwrap();
        let id = cfg.id.clone().expect("an ID of its own");
        assert!(is_valid_id(&id));
        assert_eq!(Config::load_or_init(dir.path()).unwrap().id, Some(id));
    }

    #[test]
    fn a_name_filled_in_now_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load_or_init(dir.path()).unwrap();
        assert!(cfg.name_defaulted);
        assert!(!Config::load_or_init(dir.path()).unwrap().name_defaulted, "saved: not filled in again");
        let named = tempfile::tempdir().unwrap();
        Config { name: "书房".into(), ..Default::default() }.save(named.path()).unwrap();
        assert!(!Config::load_or_init(named.path()).unwrap().name_defaulted);
        let text = std::fs::read_to_string(dir.path().join("service.json")).unwrap();
        assert!(!text.contains("name_defaulted"), "{text}");
    }

    #[test]
    fn the_default_name_adds_the_account_only_when_the_ports_moved() {
        assert_eq!(default_name("mac", "bob", true), "mac-bob");
        assert_eq!(default_name("mac", "bob", false), "mac");
        assert_eq!(default_name("mac", "", true), "mac");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_account_name_is_this_users() {
        let out = std::process::Command::new("id").arg("-un").output().unwrap();
        assert_eq!(account_name(), String::from_utf8(out.stdout).unwrap().trim());
    }

    #[test]
    fn existing_id_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let old = Config { id: Some("123456789".into()), ..Default::default() };
        old.save(dir.path()).unwrap();
        assert_eq!(Config::load_or_init(dir.path()).unwrap().id.as_deref(), Some("123456789"));
    }

    #[test]
    fn a_relay1_key_is_dropped_with_its_relay_and_a_0_6_key_kept() {
        let dir = tempfile::tempdir().unwrap();
        let key = rapp_wire::Key::new_local().to_string();
        let good = Config { relay: Some("vps:22026".into()), key: Some(key.clone()), ..Default::default() };
        good.save(dir.path()).unwrap();
        let cfg = Config::load_or_init(dir.path()).unwrap();
        assert_eq!(
            (cfg.relay.as_deref(), cfg.key.as_deref(), cfg.legacy_dropped),
            (Some("vps:22026"), Some(&*key), false)
        );
        let old = Config { relay: Some("vps:21116".into()), key: Some("relay1-key".into()), ..Default::default() };
        old.save(dir.path()).unwrap();
        let cfg = Config::load_or_init(dir.path()).unwrap();
        assert_eq!((cfg.relay.as_deref(), cfg.key.as_deref(), cfg.legacy_dropped), (None, None, true));
        let again = Config::load_or_init(dir.path()).unwrap();
        assert!(!again.legacy_dropped && again.relay.is_none(), "saved without them");
    }

    #[test]
    fn auto_lock_defaults_on_and_saves_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Config::default().auto_lock());
        let cfg = Config { auto_lock: Some(false), ..Default::default() };
        cfg.save(dir.path()).unwrap();
        let back: Config = rapp_net::config::read_json(&dir.path().join("service.json")).unwrap().unwrap();
        assert!(!back.auto_lock());
    }

    #[test]
    fn awake_defaults_on_and_saves_off() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Config::default().awake());
        let cfg = Config { awake: Some(false), ..Default::default() };
        cfg.save(dir.path()).unwrap();
        let back: Config = rapp_net::config::read_json(&dir.path().join("service.json")).unwrap().unwrap();
        assert!(!back.awake());
    }

    #[test]
    fn config_no_lock_defaults_off_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!Config::default().no_lock());
        let cfg = Config { no_lock: Some(true), ..Default::default() };
        cfg.save(dir.path()).unwrap();
        let back: Config = rapp_net::config::read_json(&dir.path().join("service.json")).unwrap().unwrap();
        assert!(back.no_lock());
    }
}
