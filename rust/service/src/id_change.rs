//! A new device id after the relay said `id taken` (spec 2026-12-02 §4.4).
//!
//! Writes the new id into `service.json` (every other field stays as it is) and notes the change
//! in `id-changed.json` for the GUI to show. The caller restarts the service: the outbox,
//! `devices/<id>/` and the state service all use the id, so it is never switched while running.

use anyhow::{Context, Result};
use rapp_net::crypto::random_id;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// How many new ids a device takes before it stops and shows the error.
pub const MAX_CHANGES: u32 = 3;
pub const FILE: &str = "id-changed.json";

#[derive(Serialize, Deserialize)]
struct Changed {
    /// The id this device had before the first change.
    from: String,
    to: String,
    at: u64,
    n: u32,
}

/// Takes a new id (not `old`). None: it has already changed [`MAX_CHANGES`] times.
pub fn regenerate(home: &Path, old: &str) -> Result<Option<String>> {
    let file = home.join(FILE);
    let prev: Option<Changed> = rapp_net::config::read_json(&file).unwrap_or(None);
    let n = prev.as_ref().map_or(0, |c| c.n);
    if n >= MAX_CHANGES {
        return Ok(None);
    }
    let new = std::iter::repeat_with(random_id).find(|i| i != old).expect("endless");
    let path = home.join("service.json");
    let mut cfg: Value = rapp_net::config::read_json(&path)?.unwrap_or_else(|| Value::Object(Default::default()));
    cfg.as_object_mut().context("service.json is not an object")?.insert("id".into(), Value::String(new.clone()));
    // The note first: a crash in between leaves a note for an id that was not taken, never a changed
    // id without its note.
    let from = prev.map_or_else(|| old.to_string(), |c| c.from);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    rapp_net::config::write_json(&file, &Changed { from, to: new.clone(), at, n: n + 1 })?;
    rapp_net::config::write_json(&path, &cfg)?;
    Ok(Some(new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_net::crypto::is_valid_id;
    use serde_json::json;

    fn home_with(id: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let cfg = json!({"id": id, "name": "n", "password": "p", "port": 1, "extra": {"a": [1]}});
        rapp_net::config::write_json(&dir.path().join("service.json"), &cfg).unwrap();
        dir
    }

    fn read(dir: &Path, f: &str) -> Value {
        serde_json::from_slice(&std::fs::read(dir.join(f)).unwrap()).unwrap()
    }

    #[test]
    fn writes_both_files_and_keeps_the_other_fields() {
        let dir = home_with("123456789");
        let new = regenerate(dir.path(), "123456789").unwrap().expect("a new id");
        assert!(is_valid_id(&new));
        assert_ne!(new, "123456789");
        let cfg = read(dir.path(), "service.json");
        assert_eq!(cfg, json!({"id": new, "name": "n", "password": "p", "port": 1, "extra": {"a": [1]}}));
        let ch = read(dir.path(), FILE);
        assert_eq!((&ch["from"], &ch["to"], &ch["n"]), (&json!("123456789"), &json!(new), &json!(1)));
        assert!(ch["at"].as_u64().unwrap() > 1_700_000_000);
    }

    #[test]
    fn keeps_the_first_old_id_and_stops_after_three() {
        let dir = home_with("123456789");
        let mut cur = "123456789".to_string();
        for n in 1..=3 {
            cur = regenerate(dir.path(), &cur).unwrap().expect("changes");
            let ch = read(dir.path(), FILE);
            assert_eq!((&ch["from"], &ch["to"], &ch["n"]), (&json!("123456789"), &json!(cur), &json!(n)));
        }
        assert_eq!(regenerate(dir.path(), &cur).unwrap(), None);
        assert_eq!(read(dir.path(), "service.json")["id"], json!(cur));
    }
}
