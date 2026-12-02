//! The data root (data-dir spec §1, R23): this device's `devices/<id>/device.json`. rapp no longer
//! keeps the root in git (center-sync spec §7.8); an existing `.git` or `.gitignore` is left alone.

use anyhow::Result;
use rapp_net::config::{device, write_private};
use serde_json::json;
use std::path::Path;

/// `devices/<id>/device.json` (R23); not rewritten when the content is the same.
pub fn write_device_json(root: &Path, id: &str, name: &str) -> Result<()> {
    let v = json!({"id": id, "name": name, "os": std::env::consts::OS, "version": env!("CARGO_PKG_VERSION")});
    let mut bytes = serde_json::to_vec_pretty(&v)?;
    bytes.push(b'\n');
    let path = device(root, id).join("device.json");
    if std::fs::read(&path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    write_private(&path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn device_json_is_written_only_when_it_changes() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        write_device_json(root, "123456789", "test-a").unwrap();
        let p = root.join("devices/123456789/device.json");
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        let want = json!({"id": "123456789", "name": "test-a", "os": std::env::consts::OS, "version": env!("CARGO_PKG_VERSION")});
        assert_eq!(v, want);
        let before = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        write_device_json(root, "123456789", "test-a").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), before);
    }
}
