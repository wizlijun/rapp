//! The upgrade from a single-key data volume (spec 2026-12-03 relay multi-user §14.1): the key hash,
//! the devices and the audit move into `users/<admin id>/` (or `users/default/` without
//! `RAPP_RELAY_ADMIN`). Every step is a rename on the same file system and can be redone: an
//! interrupted move is finished at the next start, from `users/.migrating`.

use anyhow::{bail, Context, Result};
use rapp_net::config::{read_json, write_json};
use rapp_net::log::timestamp;
use serde_json::{json, Value};
use std::path::Path;
use std::time::SystemTime;

use crate::store::{create_private_dir, is_tenant, sync_dir, DEFAULT, REVOKED, USERS};

const MIGRATING: &str = ".migrating";
/// What moves, in this order.
const MOVED: [&str; 3] = ["join", "devices.json", "audit"];

/// What happened, for the `migrate` audit line (None: nothing to do).
pub fn run(data: &Path, admin: Option<&str>) -> Result<Option<Value>> {
    run_until(data, admin, usize::MAX)
}

/// `run`, stopping after `steps` steps as if the power had gone (for tests).
#[doc(hidden)]
pub fn run_until(data: &Path, admin: Option<&str>, steps: usize) -> Result<Option<Value>> {
    let target = admin.unwrap_or(DEFAULT);
    if !is_tenant(target) {
        bail!("RAPP_RELAY_ADMIN: not a user id: {target:?}");
    }
    let users = data.join(USERS);
    let staging = users.join(MIGRATING);
    let old_layout = MOVED[..2].iter().any(|f| data.join(f).exists());
    if !staging.exists() && (!old_layout || users.is_dir() && has_tenants(&users)?) {
        return Ok(None);
    }
    let mut left = steps;
    let mut step = |_: &str| -> bool {
        if left == 0 {
            return false;
        }
        left -= 1;
        true
    };
    if !step("staging") {
        return Ok(None);
    }
    create_private_dir(&users)?;
    create_private_dir(&staging)?;
    sync_dir(data);
    let mut moved = Vec::new();
    for f in MOVED {
        let from = data.join(f);
        if from.symlink_metadata().is_err() {
            continue;
        }
        if !step(f) {
            return Ok(None);
        }
        let to = staging.join(f);
        if to.symlink_metadata().is_ok() {
            bail!("{} and {} both exist; move one aside by hand", from.display(), to.display());
        }
        std::fs::rename(&from, &to).with_context(|| format!("move {} into {}", from.display(), staging.display()))?;
        sync_dir(&staging);
        sync_dir(data);
        moved.push(f);
    }
    if !step("revoked") {
        return Ok(None);
    }
    let revoked = carry_revocations(data, &staging)?;
    if !step("rename") {
        return Ok(None);
    }
    let dest = users.join(target);
    if dest.exists() {
        bail!("{} exists already; the upgrade cannot move the old data there", dest.display());
    }
    std::fs::rename(&staging, &dest).with_context(|| format!("rename {} to {}", staging.display(), dest.display()))?;
    sync_dir(&users);
    Ok(Some(json!({"to": crate::store::short(target), "moved": moved, "revoked": revoked})))
}

fn has_tenants(users: &Path) -> Result<bool> {
    Ok(std::fs::read_dir(users)?.flatten().any(|e| is_tenant(&e.file_name().to_string_lossy())))
}

/// Writes every device the old `devices.json` has as revoked into the global `revoked.json` (kept
/// entries stay). Rewriting it again gives the same file, so this step can be redone.
fn carry_revocations(data: &Path, staging: &Path) -> Result<usize> {
    let Some(old) = read_json::<Value>(&staging.join("devices.json"))? else { return Ok(0) };
    let path = data.join(REVOKED);
    let mut list: Value = read_json(&path)?.unwrap_or_else(|| json!({"version": 1, "revoked": []}));
    let have: std::collections::HashSet<String> =
        list["revoked"].as_array().into_iter().flatten().filter_map(|e| e["fp"].as_str().map(String::from)).collect();
    let now = timestamp(SystemTime::now());
    let mut n = 0;
    for d in old["devices"].as_array().into_iter().flatten() {
        if d["revoked"] != true {
            continue;
        }
        let Some(fp) = d["fp"].as_str() else { continue };
        n += 1;
        if !have.contains(fp) {
            if let Some(a) = list["revoked"].as_array_mut() {
                a.push(json!({"fp": fp, "at": now}));
            }
        }
    }
    if n > 0 {
        write_json(&path, &list)?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_volume() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        std::fs::write(p.join("join"), format!("{}\n", "a".repeat(64))).unwrap();
        let devices = json!({"version": 1, "devices": [
            {"fp": "1".repeat(64), "tenant": "default", "id": "123456789", "enrolled_at": "2026-01-01T00:00:00.000Z", "revoked": false},
            {"fp": "2".repeat(64), "tenant": "default", "id": null, "enrolled_at": "2026-01-01T00:00:00.000Z", "revoked": true},
        ]});
        std::fs::write(p.join("devices.json"), devices.to_string()).unwrap();
        std::fs::create_dir(p.join("audit")).unwrap();
        std::fs::write(p.join("audit/2026-01-01.jsonl"), "{}\n").unwrap();
        std::fs::write(p.join("relay.key"), "k").unwrap();
        std::fs::write(p.join("config.json"), "{}").unwrap();
        d
    }

    fn assert_moved(p: &Path, to: &str) {
        let dir = p.join("users").join(to);
        assert!(dir.join("join").is_file() && dir.join("devices.json").is_file());
        assert!(dir.join("audit/2026-01-01.jsonl").is_file());
        assert!(!p.join("join").exists() && !p.join("devices.json").exists() && !p.join("audit").exists());
        assert!(p.join("relay.key").exists() && p.join("config.json").exists());
        assert!(!p.join("users/.migrating").exists());
        let r: Value = serde_json::from_slice(&std::fs::read(p.join("revoked.json")).unwrap()).unwrap();
        assert_eq!(r["revoked"].as_array().unwrap().len(), 1);
        assert_eq!(r["revoked"][0]["fp"], "2".repeat(64));
    }

    #[test]
    fn moves_into_the_admin_id_or_default() {
        let admin = "c".repeat(64);
        let d = old_volume();
        let rec = run(d.path(), Some(&admin)).unwrap().unwrap();
        assert_eq!(rec["moved"], json!(["join", "devices.json", "audit"]));
        assert_eq!(rec["to"], "cccccccc");
        assert_moved(d.path(), &admin);
        assert!(run(d.path(), Some(&admin)).unwrap().is_none(), "nothing the second time");
        let d = old_volume();
        run(d.path(), None).unwrap().unwrap();
        assert_moved(d.path(), "default");
    }

    #[test]
    fn a_stop_after_any_step_is_finished_by_the_next_start() {
        let admin = "c".repeat(64);
        for steps in 0..6 {
            let d = old_volume();
            assert!(run_until(d.path(), Some(&admin), steps).unwrap().is_none(), "step {steps}");
            // A second interruption on the way, then a full run.
            run_until(d.path(), Some(&admin), 1).unwrap();
            run(d.path(), Some(&admin)).unwrap();
            assert_moved(d.path(), &admin);
        }
    }

    #[test]
    fn a_fresh_volume_or_a_new_layout_is_left_alone() {
        let d = tempfile::tempdir().unwrap();
        assert!(run(d.path(), None).unwrap().is_none());
        assert!(!d.path().join("users").exists());
        std::fs::create_dir_all(d.path().join("users/default")).unwrap();
        std::fs::write(d.path().join("join"), "x").unwrap();
        assert!(run(d.path(), None).unwrap().is_none());
        assert!(d.path().join("join").exists());
    }

    #[test]
    fn a_bad_admin_id_is_refused() {
        let d = old_volume();
        assert!(run(d.path(), Some("../x")).is_err());
        assert!(d.path().join("join").exists());
    }
}
