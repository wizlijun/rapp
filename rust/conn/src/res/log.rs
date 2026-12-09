//! The trace of handed-over files (spec §4.5): one JSON line per action in `devices/<id>/res-log/<day>.jsonl`. It
//! stays on this device and is the only log with paths; no log has contents.

use chrono::{Local, TimeZone};
use serde_json::{json, Value};
use std::io::{Result, Write};
use std::path::Path;

/// The local day of `t` (unix seconds), as `YYYY-MM-DD`.
pub fn day(t: i64) -> String {
    Local.timestamp_opt(t, 0).single().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default()
}

/// Appends `line` to the file of its local day (of its `ts`, ms). Its fields: `ts`, `op` (`add` | `get` | `preview` | `put` | `open` | `ok`),
/// `dir` (`local` | `in` | `out`), `peer`, `term`, `path`, `bytes`, `how`, `ui`, `result`. Directory and file are this
/// user's only.
pub fn write(data: &Path, device: &str, line: &Value) -> Result<()> {
    let dir = rapp_net::config::device(data, device).join("res-log");
    super::store::private_dir(&dir)?;
    let day = day((line["ts"].as_u64().unwrap_or(0) / 1000) as i64);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    // One write, so lines of requests at the same time never mix.
    opts.open(dir.join(format!("{day}.jsonl")))?.write_all(format!("{line}\n").as_bytes())
}

/// The line of a get that this device asked for at `ts` (ms) and that ended with `reply`: of a file of `peer`, or of its
/// own (None). `bytes` came for it.
pub fn got(ts: u64, peer: Option<&str>, (term, path): (&str, &str), ui: bool, bytes: u64, reply: &Value) -> Value {
    let result = reply["error"].as_str().or(reply["why"].as_str()).unwrap_or("ok");
    let dir = if peer.is_some() { "in" } else { "local" };
    json!({"ts": ts, "op": "get", "dir": dir, "peer": peer, "term": term, "path": path, "bytes": bytes, "how": null, "ui": ui, "result": result})
}

/// The line of a put from this device into session `term` of `peer`, begun at `ts` (ms), that ended with `reply`; `path` is the
/// file here. `bytes` went for it.
pub fn sent(ts: u64, peer: &str, (term, path): (&str, &str), ui: bool, bytes: u64, reply: &Value) -> Value {
    let result = reply["error"].as_str().unwrap_or("ok");
    json!({"ts": ts, "op": "put", "dir": "out", "peer": peer, "term": term, "path": path, "bytes": bytes, "how": null, "ui": ui, "result": result})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_appended_to_their_day() {
        let t = tempfile::tempdir().unwrap();
        for (ts, path) in [(1_796_083_200_000u64, "/a\nb"), (1_796_083_200_001, "/c"), (1_796_083_200_000 + 3 * 86_400_000, "/d")] {
            write(t.path(), "123456789", &json!({"ts": ts, "path": path})).unwrap();
        }
        let dir = t.path().join("devices/123456789/res-log");
        let day = |ts: i64| std::fs::read_to_string(dir.join(format!("{}.jsonl", super::day(ts)))).unwrap();
        let lines: Vec<Value> = day(1_796_083_200).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.iter().map(|l| l["path"].as_str().unwrap()).collect::<Vec<_>>(), ["/a\nb", "/c"]);
        assert_eq!(day(1_796_083_200 + 3 * 86_400).lines().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_directory_that_is_open_to_others_is_closed() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("devices/123456789/res-log");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        write(t.path(), "123456789", &json!({"ts": 1})).unwrap();
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn a_place_that_cannot_be_written_is_an_error() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("devices"), "a file").unwrap();
        assert!(write(t.path(), "123456789", &json!({"ts": 1})).is_err());
    }
}
