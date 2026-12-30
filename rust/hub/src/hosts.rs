//! `hosts.json` (0600): `[{"id","name","password","lan":[...],"fp"?,"route"?}]`. Password in clear (D8); `""`
//! for a host added over `rapp/2`, and dropped once a host saved the old way is reached over `rapp/2`.
//! `fp` is the fingerprint of the host's device key, once seen. `route` is `"relay"` for a host the user
//! forced onto the relay; absent (or anything else) is automatic.

use anyhow::Result;
use rapp_wire::Fp;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Host {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub lan: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<Fp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// What system the host last said it is (`list_apps` `os`), for its mark in B's overview.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub os: Option<String>,
}

impl Host {
    /// The user forced this host onto the relay.
    pub fn forced_relay(&self) -> bool {
        self.route.as_deref() == Some("relay")
    }
}

pub struct Hosts {
    /// The file and the list swap together (reload), so one lock.
    state: Mutex<(PathBuf, Vec<Host>)>,
}

impl Hosts {
    pub fn load(home: &Path) -> Result<Hosts> {
        let path = home.join("hosts.json");
        let list = rapp_net::config::read_json(&path)?.unwrap_or_default();
        Ok(Hosts { state: Mutex::new((path, list)) })
    }

    /// Switches to `<dir>/hosts.json` (absent = empty); on error the old file and list stay.
    pub fn reload(&self, dir: &Path) -> Result<()> {
        let path = dir.join("hosts.json");
        let list = rapp_net::config::read_json(&path)?.unwrap_or_default();
        *self.state.lock().unwrap() = (path, list);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<Host> {
        self.state.lock().unwrap().1.iter().find(|h| h.id == id).cloned()
    }

    pub fn all(&self) -> Vec<Host> {
        self.state.lock().unwrap().1.clone()
    }

    /// `[{"id","name"}]`
    #[cfg(test)]
    pub fn summary(&self) -> Value {
        self.summary_marked(&[])
    }

    /// `summary`, with `"revoked": true` on each host whose fingerprint is in `revoked` (the relay's list).
    pub fn summary_marked(&self, revoked: &[String]) -> Value {
        let state = self.state.lock().unwrap();
        let list = &state.1;
        // `lan` (A's LAN addresses, for 屏幕共享) only when known; the password never leaves the hub.
        let row = |h: &Host| {
            let mut v = json!({"id": h.id, "name": h.name});
            if !h.lan.is_empty() {
                v["lan"] = json!(h.lan);
            }
            if let Some(fp) = &h.fp {
                v["fp"] = fp.to_string().into();
            }
            if h.forced_relay() {
                v["route"] = "relay".into();
            }
            if let Some(os) = &h.os {
                v["os"] = os.as_str().into();
            }
            if h.fp.is_some_and(|fp| revoked.contains(&fp.to_string())) {
                v["revoked"] = true.into();
            }
            v
        };
        Value::Array(list.iter().map(row).collect())
    }

    /// Inserts or replaces by id; saves only when something changed.
    pub fn upsert(&self, host: Host) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == host.id) {
            Some(h) if *h == host => return Ok(()),
            Some(h) => *h = host,
            None => list.push(host),
        }
        rapp_net::config::write_json(path, &*list)
    }

    /// Remembers `fp` for a host that is still saved; true when that changed the file.
    pub fn set_fp(&self, id: &str, fp: Fp) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == id) {
            Some(h) if h.fp != Some(fp) => h.fp = Some(fp),
            _ => return Ok(false),
        }
        rapp_net::config::write_json(path, &*list)?;
        Ok(true)
    }

    /// Saves the name a saved host now says hello with (it was renamed there); true when that changed the file.
    pub fn set_name(&self, id: &str, name: &str) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == id) {
            Some(h) if h.name != name => h.name = name.to_string(),
            _ => return Ok(false),
        }
        rapp_net::config::write_json(path, &*list)?;
        Ok(true)
    }

    /// Drops the password of a saved host (one saved the old way, now reached over `rapp/2`); true when
    /// that changed the file.
    pub fn clear_password(&self, id: &str) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == id) {
            Some(h) if !h.password.is_empty() => h.password.clear(),
            _ => return Ok(false),
        }
        rapp_net::config::write_json(path, &*list)?;
        Ok(true)
    }

    /// Saves what system a saved host said it is; written only when it changed. False for a host not saved.
    pub fn set_os(&self, id: &str, os: &str) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == id) {
            Some(h) if h.os.as_deref() != Some(os) => h.os = Some(os.into()),
            _ => return Ok(false),
        }
        rapp_net::config::write_json(path, &*list)?;
        Ok(true)
    }
    /// Sets the `route` of a host that is still saved; true when that changed the file.
    pub fn set_route(&self, id: &str, route: Option<String>) -> Result<bool> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        match list.iter_mut().find(|h| h.id == id) {
            Some(h) if h.route != route => h.route = route,
            _ => return Ok(false),
        }
        rapp_net::config::write_json(path, &*list)?;
        Ok(true)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        let (path, list) = &mut *state;
        let before = list.len();
        list.retain(|h| h.id != id);
        if list.len() == before {
            return Ok(());
        }
        rapp_net::config::write_json(path, &*list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str) -> Host {
        Host { id: "1".into(), name: name.into(), password: "p".into(), lan: vec![], fp: None, route: None, os: None }
    }

    #[test]
    fn summary_carries_lan_addresses_only_when_known_and_never_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        hosts.upsert(host("a")).unwrap();
        hosts
            .upsert(Host {
                id: "2".into(),
                name: "b".into(),
                password: "secret".into(),
                lan: vec!["192.168.1.5:22028".into()],
                fp: None,
                route: None,
                os: None,
            })
            .unwrap();
        assert_eq!(
            hosts.summary(),
            json!([{"id": "1", "name": "a"}, {"id": "2", "name": "b", "lan": ["192.168.1.5:22028"]}])
        );
        assert!(!hosts.summary().to_string().contains("secret"));
    }

    #[test]
    fn a_revoked_host_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        hosts.upsert(host("a")).unwrap();
        hosts.upsert(Host { id: "2".into(), name: "b".into(), ..host("b") }).unwrap();
        let (fa, fb): (Fp, Fp) = ("ab".repeat(32).parse().unwrap(), "cd".repeat(32).parse().unwrap());
        hosts.set_fp("1", fa).unwrap();
        hosts.set_fp("2", fb).unwrap();
        let revoked = vec![fb.to_string(), "ef".repeat(32)];
        let v = hosts.summary_marked(&revoked);
        assert_eq!(v[0].get("revoked"), None);
        assert_eq!(v[1]["revoked"], true);
        assert_eq!(hosts.summary_marked(&[]), hosts.summary());
    }

    #[test]
    fn name_is_saved_only_when_it_changed_and_only_on_a_saved_host() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        hosts.upsert(host("a")).unwrap();
        assert!(hosts.set_name("1", "书房").unwrap());
        assert!(!hosts.set_name("1", "书房").unwrap());
        assert!(!hosts.set_name("gone", "x").unwrap());
        assert_eq!(Hosts::load(dir.path()).unwrap().summary()[0]["name"], "书房");
    }

    #[test]
    fn fp_is_listed_saved_and_set_only_on_a_saved_host() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        hosts.upsert(host("a")).unwrap();
        let fp: Fp = "ab".repeat(32).parse().unwrap();
        assert!(hosts.set_fp("1", fp).unwrap());
        assert!(!hosts.set_fp("1", fp).unwrap());
        assert!(!hosts.set_fp("gone", fp).unwrap());
        assert_eq!(hosts.summary(), json!([{"id": "1", "name": "a", "fp": "ab".repeat(32)}]));
        assert_eq!(Hosts::load(dir.path()).unwrap().get("1").unwrap().fp, Some(fp));
        // A host without a password reads (`password` is written, not required).
        let h: Host = serde_json::from_str(r#"{"id":"2","name":"b"}"#).unwrap();
        assert_eq!((h.password.as_str(), h.fp), ("", None));
    }

    #[test]
    fn clear_password_drops_only_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        let fp: Fp = "ab".repeat(32).parse().unwrap();
        let lan = vec!["192.168.1.5:22028".into()];
        let saved = Host { lan, fp: Some(fp), route: Some("relay".into()), os: Some("macos".into()), ..host("a") };
        hosts.upsert(saved.clone()).unwrap();
        assert!(hosts.clear_password("1").unwrap());
        let loaded = Hosts::load(dir.path()).unwrap().get("1").unwrap();
        assert_eq!(loaded, Host { password: String::new(), ..saved });
        assert!(!hosts.clear_password("1").unwrap(), "no password left to clear");
        assert!(!hosts.clear_password("gone").unwrap());
    }

    #[test]
    fn os_is_listed_saved_and_set_only_on_a_saved_host() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        hosts.upsert(host("a")).unwrap();
        assert!(hosts.set_os("1", "macos").unwrap());
        assert!(!hosts.set_os("1", "macos").unwrap());
        assert!(!hosts.set_os("gone", "macos").unwrap());
        assert!(hosts.get("gone").is_none());
        assert_eq!(hosts.summary(), json!([{"id": "1", "name": "a", "os": "macos"}]));
        assert_eq!(Hosts::load(dir.path()).unwrap().get("1").unwrap().os.as_deref(), Some("macos"));
        assert!(hosts.set_os("1", "omarchy").unwrap());
        assert_eq!(hosts.get("1").unwrap().os.as_deref(), Some("omarchy"));
        let h: Host = serde_json::from_str(r#"{"id":"2","name":"b"}"#).unwrap();
        assert_eq!(h.os, None);
    }

    #[test]
    fn route_reads_absent_as_auto_and_is_written_only_when_forced() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = Hosts::load(dir.path()).unwrap();
        let h: Host = serde_json::from_str(r#"{"id":"2","name":"b"}"#).unwrap();
        assert_eq!(h.route, None);
        assert!(!h.forced_relay());
        hosts.upsert(host("a")).unwrap();
        assert!(hosts.set_route("1", Some("relay".into())).unwrap());
        assert!(!hosts.set_route("1", Some("relay".into())).unwrap());
        assert!(!hosts.set_route("gone", Some("relay".into())).unwrap());
        assert!(hosts.get("1").unwrap().forced_relay());
        assert_eq!(hosts.summary(), json!([{"id": "1", "name": "a", "route": "relay"}]));
        let file = || -> Value { rapp_net::config::read_json(&dir.path().join("hosts.json")).unwrap().unwrap() };
        assert_eq!(file()[0]["route"], "relay");
        assert!(hosts.set_route("1", None).unwrap());
        assert!(file()[0].get("route").is_none(), "{}", file());
        assert_eq!(hosts.summary(), json!([{"id": "1", "name": "a"}]));
    }

    #[test]
    fn old_versions_ignore_route() {
        // 0.6.0's `Host` without `fp`: what an older hub reads `hosts.json` as.
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct OldHost {
            id: String,
            name: String,
            #[serde(default)]
            password: String,
            #[serde(default)]
            lan: Vec<String>,
        }
        let text = format!(
            r#"[{{"id":"1","name":"a","password":"","lan":[],"fp":"{}","route":"relay","os":"macos"}}]"#,
            "ab".repeat(32)
        );
        let old: Vec<OldHost> = serde_json::from_str(&text).unwrap();
        assert_eq!(old.len(), 1);
    }

    #[test]
    fn reload_switches_the_file() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let h = |id: &str| Host {
            id: id.into(),
            name: id.into(),
            password: "p".into(),
            lan: vec![],
            fp: None,
            route: None,
            os: None,
        };
        rapp_net::config::write_json(&a.path().join("hosts.json"), &[h("x")]).unwrap();
        rapp_net::config::write_json(&b.path().join("hosts.json"), &[h("y")]).unwrap();
        let hosts = Hosts::load(a.path()).unwrap();
        hosts.reload(b.path()).unwrap();
        assert_eq!(hosts.all(), vec![h("y")]);
        let a_before = std::fs::read(a.path().join("hosts.json")).unwrap();
        hosts.upsert(h("z")).unwrap();
        assert_eq!(std::fs::read(a.path().join("hosts.json")).unwrap(), a_before);
        let saved: Vec<Host> = rapp_net::config::read_json(&b.path().join("hosts.json")).unwrap().unwrap();
        assert_eq!(saved, vec![h("y"), h("z")]);
        let bad = tempfile::tempdir().unwrap();
        std::fs::write(bad.path().join("hosts.json"), "{not json").unwrap();
        assert!(hosts.reload(bad.path()).is_err());
        assert_eq!(hosts.all(), vec![h("y"), h("z")]);
    }
}
