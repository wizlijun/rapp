//! The trace of handed-over files (spec §4.5): one JSON line per action in `devices/<id>/res-log/<day>.jsonl`. It
//! stays on this device and is the only log with paths; no log has contents.

use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::io::{Result, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Appends `line` to the file of its local day (of its `ts`, ms). Its fields: `ts`, `op` (`add` | `get` | `put` | `ok`),
/// `dir` (`local` | `in` | `out`), `peer`, `term`, `path`, `bytes`, `how`, `ui`, `result`. Directory and file are this
/// user's only.
pub fn write(data: &Path, device: &str, line: &Value) -> Result<()> {
    let dir = rapp_net::config::device(data, device).join("res-log");
    super::store::private_dir(&dir)?;
    let day = crate::ai_usage::time::day((line["ts"].as_u64().unwrap_or(0) / 1000) as i64);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    // One write, so lines of requests at the same time never mix.
    opts.open(dir.join(format!("{day}.jsonl")))?.write_all(format!("{line}\n").as_bytes())
}

/// `write`; a failure is one warning without the path and never fails the request.
pub fn note(state: &State, data: &Path, device: &str, line: &Value) {
    if let Err(e) = write(data, device, line) {
        state.log.event(Lvl::Warn, "res_log_failed", json!({"err": e.kind().to_string()}));
    }
}

/// `note`, off the async threads.
pub async fn noted(state: &Arc<State>, data: PathBuf, device: String, line: Value) {
    let state = state.clone();
    let _ = tokio::task::spawn_blocking(move || note(&state, &data, &device, &line)).await;
}

/// The line (`ok`) of a person's first tap on `path`, a file found on the screen of `term`: on this device (`dir` is
/// `local`, no `peer`), or on `peer` (`out`).
pub async fn tapped(state: &Arc<State>, ts: u64, (dir, peer): (&str, Option<&str>), term: &str, path: &Path) {
    let Ok((data, device)) = super::local::here(state) else { return };
    let line = json!({"ts": ts, "op": "ok", "dir": dir, "peer": peer, "term": term, "path": path.to_string_lossy(), "bytes": 0,
        "how": super::grants::How::Screen.as_str(), "ui": true, "result": "ok"});
    noted(state, data, device, line).await;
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
        let day = |ts: i64| std::fs::read_to_string(dir.join(format!("{}.jsonl", crate::ai_usage::time::day(ts)))).unwrap();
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
