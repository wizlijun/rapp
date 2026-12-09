//! `<home>/components.json` (components spec §6): which components are on on this device, and their settings.
//! Kept apart from `service.json`, so a bad edit here never touches the device's identity or password.
//!
//! `{"version":1,"components":{"load":{"on":true},"ai_usage":{"on":true,"rev":3,"config":{..}}}}`. A component missing
//! from the file runs with its defaults. Entries and keys this version does not know are kept as they are.

use anyhow::{Context, Result};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const NAME: &str = "components.json";
/// The version written; a newer file is still read (its `on`, `rev` and `config` mean the same) and keeps its number.
pub const VERSION: u64 = 1;

/// One component's saved state; every part optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// None: its default.
    pub on: Option<bool>,
    /// Bumped on each settings save (§8.1): a save made from an older read is `stale`.
    pub rev: u64,
    /// Null: none saved.
    pub config: Value,
    /// The version of the component's settings this entry was last saved at (`config_version`); none from a version that
    /// did not write it.
    pub version: Option<u64>,
}

pub struct File {
    path: PathBuf,
    version: u64,
    entries: Map<String, Value>,
    /// Why the file could not be read. Everything then runs on its defaults, and the file is left as it is until a
    /// save from the GUI or the CLI writes it again.
    broken: Option<String>,
}

impl File {
    /// No file at all (the pre-login instance): defaults, and nothing is ever written.
    pub fn none() -> File {
        File { path: PathBuf::new(), version: VERSION, entries: Map::new(), broken: None }
    }

    pub fn load(home: &Path) -> File {
        let path = home.join(NAME);
        let mut f = File { path: path.clone(), version: VERSION, entries: Map::new(), broken: None };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return f,
            Err(e) => {
                f.broken = Some(format!("read {NAME}: {e}"));
                return f;
            }
        };
        match parse(&text) {
            Ok((version, entries)) => {
                f.version = version;
                f.entries = entries;
            }
            Err(why) => f.broken = Some(why),
        }
        f
    }

    pub fn broken(&self) -> Option<&str> {
        self.broken.as_deref()
    }

    pub fn entry(&self, id: &str) -> Entry {
        let Some(v) = self.entries.get(id) else { return Entry::default() };
        let (on, rev, version) = (v["on"].as_bool(), v["rev"].as_u64().unwrap_or(0), v["config_version"].as_u64());
        Entry { on, rev, config: v["config"].clone(), version }
    }

    /// Saves `next` as `id`'s entry, keeping every other entry and every key of this one it does not set. In memory
    /// only once the file is written; a broken file is replaced (the user saved on purpose).
    pub fn save(&mut self, id: &str, next: &Entry) -> Result<()> {
        if self.path.as_os_str().is_empty() {
            anyhow::bail!("no {NAME} here");
        }
        let mut entries = self.entries.clone();
        let mut item = match entries.remove(id) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        match next.on {
            Some(on) => item.insert("on".into(), on.into()),
            None => item.remove("on"),
        };
        match next.rev {
            0 => item.remove("rev"),
            rev => item.insert("rev".into(), rev.into()),
        };
        match &next.config {
            Value::Null => item.remove("config"),
            c => item.insert("config".into(), c.clone()),
        };
        match next.version {
            Some(v) => item.insert("config_version".into(), v.into()),
            None => item.remove("config_version"),
        };
        entries.insert(id.to_string(), Value::Object(item));
        let version = self.version.max(VERSION);
        let doc = json!({"version": version, "components": entries});
        let text = serde_json::to_vec_pretty(&doc)?;
        rapp_net::config::write_private(&self.path, &text).with_context(|| format!("write {NAME}"))?;
        self.version = version;
        self.entries = entries;
        self.broken = None;
        Ok(())
    }
}

/// The version and the entries; Err says why the file is unusable.
fn parse(text: &str) -> Result<(u64, Map<String, Value>), String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("{NAME}: {e}"))?;
    let Value::Object(mut doc) = v else { return Err(format!("{NAME}: not an object")) };
    let version = doc.get("version").and_then(Value::as_u64).unwrap_or(VERSION);
    match doc.remove("components") {
        None | Some(Value::Null) => Ok((version, Map::new())),
        Some(Value::Object(m)) => Ok((version, m)),
        Some(_) => Err(format!("{NAME}: components is not an object")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, text: &str) {
        std::fs::write(dir.join(NAME), text).unwrap();
    }

    #[test]
    fn a_missing_file_is_all_defaults() {
        let d = tempfile::tempdir().unwrap();
        let f = File::load(d.path());
        assert!(f.broken().is_none());
        assert_eq!(f.entry("load"), Entry::default());
    }

    #[test]
    fn a_broken_file_is_defaults_and_left_alone() {
        let d = tempfile::tempdir().unwrap();
        for bad in ["{", "[]", r#"{"components":[1]}"#] {
            write(d.path(), bad);
            let f = File::load(d.path());
            assert!(f.broken().is_some(), "{bad}");
            assert_eq!(f.entry("load"), Entry::default());
            assert_eq!(std::fs::read_to_string(d.path().join(NAME)).unwrap(), bad);
        }
    }

    #[test]
    fn saving_over_a_broken_file_mends_it() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "{");
        let mut f = File::load(d.path());
        f.save("load", &Entry { on: Some(false), ..Default::default() }).unwrap();
        assert!(f.broken().is_none());
        let again = File::load(d.path());
        assert!(again.broken().is_none());
        assert_eq!(again.entry("load").on, Some(false));
    }

    #[test]
    fn entries_and_keys_it_does_not_know_are_kept() {
        let d = tempfile::tempdir().unwrap();
        write(
            d.path(),
            r#"{"version":7,"future":1,"components":{"later":{"on":true,"x":1},"load":{"on":true,"note":"n"}}}"#,
        );
        let mut f = File::load(d.path());
        assert_eq!(f.entry("load").on, Some(true));
        f.save("load", &Entry { on: Some(false), ..Default::default() }).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(d.path().join(NAME)).unwrap()).unwrap();
        assert_eq!(v["version"], 7);
        assert_eq!(v["components"]["later"], json!({"on":true,"x":1}));
        assert_eq!(v["components"]["load"], json!({"on":false,"note":"n"}));
    }

    #[test]
    fn rev_and_config_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let mut f = File::load(d.path());
        let e = Entry { on: Some(true), rev: 3, config: json!({"a":1}), version: None };
        f.save("ai_usage", &e).unwrap();
        assert_eq!(File::load(d.path()).entry("ai_usage"), e);
    }

    #[test]
    fn version_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let mut f = File::load(d.path());
        let e = Entry { on: Some(true), rev: 1, config: json!({"a":1}), version: Some(2) };
        f.save("host", &e).unwrap();
        assert_eq!(File::load(d.path()).entry("host"), e);
        f.save("host", &Entry { version: None, ..e }).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(d.path().join(NAME)).unwrap()).unwrap();
        assert!(v["components"]["host"].get("config_version").is_none(), "{v}");
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        File::load(d.path()).save("load", &Entry { on: Some(true), ..Default::default() }).unwrap();
        let mode = std::fs::metadata(d.path().join(NAME)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn none_never_writes() {
        assert!(File::none().save("load", &Entry::default()).is_err());
    }
}
