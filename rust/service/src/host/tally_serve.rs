//! `host_tally` (plan Task 2): a Host's whole terminal history read and counted (`host::tally`), on this device or another one.
//! What was counted is kept in `<local>/host-tally.json` (`{<device id>: [<id>…]}`), so the count only goes up, also when
//! history is gone.
//!
//! The answer is for looking at only: nothing that allows or refuses reads it (self-appearance spec §4).

use super::tally::{self, Timeline};
use crate::chat::fetch;
use crate::state::State;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

const KEPT: &str = "host-tally.json";
/// The days of the list, unless asked.
pub const DAYS: u64 = 7;

/// The ids counted before for the Host of `dev`; none when not read.
pub fn kept(home: &Path, dev: &str) -> BTreeSet<String> {
    let v: Value = std::fs::read(home.join(KEPT)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    v[dev].as_array().into_iter().flatten().filter_map(|i| i.as_str().map(String::from)).collect()
}

/// Adds `ids` to those kept for `dev`. Best effort.
pub fn keep(home: &Path, dev: &str, ids: &BTreeSet<String>) {
    let path = home.join(KEPT);
    let mut all: BTreeMap<String, BTreeSet<String>> =
        std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mine = all.entry(dev.to_string()).or_default();
    let before = mine.len();
    mine.extend(ids.iter().cloned());
    if mine.len() == before && path.exists() {
        return;
    }
    let tmp = path.with_extension("tmp");
    if let Ok(b) = serde_json::to_vec(&all) {
        if fetch::write_private(&tmp, &b).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// The messages the Host's timed jobs send it (`rapp host cron`), trimmed.
fn cron_messages(dir: &Path) -> BTreeSet<String> {
    let Ok((file, _)) = rapp_patrol::cron::load(dir) else { return BTreeSet::new() };
    file.jobs
        .iter()
        .filter_map(|j| match &j.payload {
            rapp_patrol::cron::Payload::AgentTurn { message } => Some(message.trim().to_string()),
            _ => None,
        })
        .collect()
}

fn err(e: &str) -> Value {
    json!({"ok": false, "error": e})
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `{"cmd":"host_tally","device"?:…,"days"?:7}`.
pub async fn reply(state: &Arc<State>, cmd: &Value) -> Value {
    let dev = match cmd["device"].as_str() {
        Some(w) => match fetch::device(state, w) {
            Some(d) => d,
            None => return err("unknown device"),
        },
        None => fetch::devices(state).swap_remove(0),
    };
    let days = cmd["days"].as_u64().unwrap_or(DAYS);
    let row = match fetch::host_of(state, &dev).await {
        Ok(Some(row)) => row,
        Ok(None) => return err("no host"),
        Err(e) => return err(&e),
    };
    let (Some(id), name) = (row["id"].as_str(), row["name"].as_str().unwrap_or_default().to_string()) else { return err("no host") };
    let mut keys = fetch::ended_every(state, &dev, &name).await;
    let key = id.trim_start_matches("term:pty:").to_string();
    keys.retain(|k| *k != key);
    keys.push(key);
    let mut tls = vec![];
    let (mut cut, mut unread) = (false, 0);
    for k in keys {
        match fetch::record_all(state, &dev, &k).await {
            Ok((lines, c)) => {
                cut |= c;
                tls.push(Timeline { key: k, lines });
            }
            Err(_) => unread += 1,
        }
    }
    let now = now();
    let kept = kept(&state.home, &dev.id);
    // The timed jobs' messages, this device's Host only: another device's are not read from here.
    let cron = match dev.local {
        true => crate::host::settings::host_dir(state).map(|d| cron_messages(&d)).unwrap_or_default(),
        false => BTreeSet::new(),
    };
    let t = tally::tally(&tls, now, &kept, &cron);
    let counted: BTreeSet<String> = t.items.iter().filter(|i| i.mark == tally::Mark::Counted).map(|i| i.id.clone()).collect();
    keep(&state.home, &dev.id, &counted);
    let (g, _) = super::look::global(state).await;
    let recent: Vec<Value> = tally::recent(&t, now, days).iter().map(|i| i.to_json()).collect();
    json!({
        "ok": true, "device": dev.id, "device_name": dev.name, "name": name, "since": t.since, "total": t.total,
        "waiting": t.waiting, "returned": t.returned, "level": tally::level(t.total, g.lines.as_deref()), "lines": g.lines,
        "days": days, "recent": recent, "terminals": tls.len(), "unread": unread, "cut": cut,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_file_adds_and_never_drops() {
        let t = tempfile::tempdir().unwrap();
        assert!(kept(t.path(), "1").is_empty());
        keep(t.path(), "1", &BTreeSet::from(["o:1".to_string()]));
        keep(t.path(), "1", &BTreeSet::from(["o:2".to_string()]));
        keep(t.path(), "2", &BTreeSet::from(["w:wx-a".to_string()]));
        keep(t.path(), "1", &BTreeSet::new());
        assert_eq!(kept(t.path(), "1"), BTreeSet::from(["o:1".to_string(), "o:2".to_string()]));
        assert_eq!(kept(t.path(), "2").len(), 1);
        std::fs::write(t.path().join(KEPT), "{bad").unwrap();
        assert!(kept(t.path(), "1").is_empty(), "a bad file reads as nothing");
    }
}
