//! What `rapp chat` reads, on this device or another one: the Host's terminal row (`term_ls`), the end of its terminal's
//! timeline (rapp-term `record` with `tail`, `Op::TermRecord` on another device), the records of the Host's terminals
//! that ended; and what was seen of each last (plan R6), for when its device is offline.

use crate::state::State;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long one device may take for one request.
pub const WAIT: Duration = Duration::from_secs(12);
/// About how much of the end of a timeline is read: the latest turns (a stop's screen is up to 16 KB). Another device
/// gives at most 48 KB a page.
pub const TAIL: u64 = 40 << 10;
/// How many earlier terminals of the Host a log goes back to.
pub const EARLIER: usize = 3;
/// How many turns of each Host the cache keeps.
const CACHED: usize = 5;
const CACHE: &str = "chat-cache.json";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dev {
    pub id: String,
    pub name: String,
    pub local: bool,
}

/// This device, then the devices it knows.
pub fn devices(state: &State) -> Vec<Dev> {
    let (id, name) = {
        let cfg = state.cfg.lock().unwrap();
        (cfg.id.clone().unwrap_or_default(), cfg.name.clone())
    };
    let mut out = vec![Dev { id, name, local: true }];
    out.extend(crate::pipe::known_hosts(&state.home).into_iter().map(|h| Dev { id: h.id, name: h.name, local: false }));
    out
}

/// The device named `word` (its id or its name, in any case): one of [`devices`], else one that `rapp term` and `rapp host
/// send` find (`ipc::device_or_id`): by the name the center service keeps for it, or by its id alone (chat-unknown 12-31:
/// a Host seated by another device, reached by the relay, was `unknown device` here and nowhere else).
pub fn device(state: &State, word: &str) -> Option<Dev> {
    let w = word.to_lowercase();
    let mut devs = devices(state);
    if let Some(i) = devs.iter().position(|d| d.id.to_lowercase() == w || d.name.to_lowercase() == w) {
        return Some(devs.swap_remove(i));
    }
    match crate::ipc::device_or_id(state, word) {
        crate::ipc::Device::Remote(id, name) => Some(Dev { id, name, local: false }),
        crate::ipc::Device::Local => devs.into_iter().next(),
        crate::ipc::Device::Unknown => None,
    }
}

/// The seats (`seats`, device ids) that are not among `devs` and that [`device`] still finds: a Host another device
/// seated, whose device is not in this one's list but can be asked all the same. Named by the center service, else by the
/// name the seats keep for its device (`names`), else by its id.
pub fn seated(state: &State, devs: &[Dev], seats: &[String], names: impl Fn(&str) -> Option<String>) -> Vec<Dev> {
    let mut out: Vec<Dev> = Vec::new();
    for id in seats {
        if devs.iter().chain(out.iter()).any(|d| &d.id == id) {
            continue;
        }
        if let Some(mut d) = device(state, id).filter(|d| !d.local && &d.id == id) {
            if d.name == d.id {
                if let Some(n) = names(id).filter(|n| !n.is_empty()) {
                    d.name = n;
                }
            }
            out.push(d);
        }
    }
    out
}

/// The Host's terminal among the rows of `term_ls`.
pub fn host_row(reply: &Value) -> Option<Value> {
    reply["terms"].as_array()?.iter().find(|r| r["host_agent"] == true).cloned()
}

/// The device's Host terminal row, none when it has no Host; the error when the device could not be asked.
pub async fn host_of(state: &Arc<State>, dev: &Dev) -> Result<Option<Value>, String> {
    host_row_of(state, dev, false).await
}

/// [`host_of`], the row with `docs` (rt-docs): what the Host handed the owner that the owner has not opened, as its device
/// has it. An older device gives none.
pub async fn host_with_docs(state: &Arc<State>, dev: &Dev) -> Result<Option<Value>, String> {
    host_row_of(state, dev, true).await
}

async fn host_row_of(state: &Arc<State>, dev: &Dev, docs: bool) -> Result<Option<Value>, String> {
    let mut cmd = json!({"cmd": "term_ls"});
    if docs {
        cmd["docs"] = json!(true);
    }
    if !dev.local {
        cmd["device"] = json!(dev.id);
    }
    let r = tokio::time::timeout(WAIT, crate::term_cmd::handle(state, &cmd, None, std::future::pending())).await;
    let r = r.map_err(|_| "offline".to_string())?;
    if r["ok"] != true {
        return Err(r["error"].as_str().unwrap_or("offline").to_string());
    }
    Ok(host_row(&r))
}

/// The end of a timeline, as it came.
#[derive(Debug, Default, PartialEq)]
pub struct Tail {
    pub lines: Vec<Value>,
    /// The device does not know `tail` (older): what it gave is the beginning, and is not used.
    pub old: bool,
}

/// The answer to a `record` asked with `tail`: its lines, unless it did not know `tail`.
pub fn tail_of(r: &Value) -> Result<Tail, String> {
    if r["ok"] != true {
        return match r["error"].as_str() {
            Some("unknown op") => Ok(Tail { old: true, ..Default::default() }),
            Some(e) => Err(e.to_string()),
            None => Err("bad reply".into()),
        };
    }
    if r["tail"] != true {
        return Ok(Tail { old: true, ..Default::default() });
    }
    Ok(Tail { lines: r["lines"].as_array().cloned().unwrap_or_default(), old: false })
}

/// About the last `bytes` of the timeline of terminal `term` (key or id) on `dev`.
pub async fn tail(state: &Arc<State>, dev: &Dev, term: &str, bytes: u64) -> Result<Tail, String> {
    let r = if dev.local {
        crate::term::local(state, &json!({"op": "record", "term": term, "tail": bytes}), WAIT).await
    } else {
        let op = Op::TermRecord { term: term.to_string(), from: 0, tail: Some(bytes) };
        match tokio::time::timeout(WAIT, crate::pipe::request(state, &dev.id, &op)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(e.as_str().to_string()),
            Err(_) => return Err("offline".into()),
        }
    };
    tail_of(&r)
}

/// The keys of the Host's terminals (named `name`) on `dev` that ended, the last to end first; none when that cannot be
/// asked.
pub async fn ended_hosts(state: &Arc<State>, dev: &Dev, name: &str) -> Vec<String> {
    let r = if dev.local {
        crate::term::local(state, &json!({"op": "hist"}), WAIT).await
    } else {
        match tokio::time::timeout(WAIT, crate::pipe::request(state, &dev.id, &Op::EndedTerms { parked: false, from: 0 })).await {
            Ok(Ok(r)) => r,
            _ => return vec![],
        }
    };
    ended_named(&r, name)
}

/// [`ended_hosts`] of the answer `r` (`hist`'s `hist`, or another device's `rows`).
pub fn ended_named(r: &Value, name: &str) -> Vec<String> {
    let rows = r["hist"].as_array().or(r["rows"].as_array()).cloned().unwrap_or_default();
    let mut named: Vec<(u64, String)> = rows
        .iter()
        .filter(|row| row["name"] == name)
        .filter_map(|row| {
            let at = row["end"]["at"].as_u64().or(row["at"].as_u64()).or(row["saved"].as_u64()).unwrap_or(0);
            Some((at, row["key"].as_str()?.to_string()))
        })
        .collect();
    named.sort_by_key(|n| std::cmp::Reverse(n.0));
    named.into_iter().map(|(_, k)| k).take(EARLIER).collect()
}

/// Like [`ended_named`], every one of them, the first to end first (`rapp host tally` reads them all).
pub fn ended_all(r: &Value, name: &str) -> Vec<String> {
    let rows = r["hist"].as_array().or(r["rows"].as_array()).cloned().unwrap_or_default();
    let mut named: Vec<(u64, String)> = rows
        .iter()
        .filter(|row| row["name"] == name)
        .filter_map(|row| {
            let at = row["end"]["at"].as_u64().or(row["at"].as_u64()).or(row["saved"].as_u64()).unwrap_or(0);
            Some((at, row["key"].as_str()?.to_string()))
        })
        .collect();
    named.sort();
    named.dedup_by(|a, b| a.1 == b.1);
    named.into_iter().map(|(_, k)| k).collect()
}

/// The most pages of one list or one timeline read by [`ended_every`] and [`record_all`] (48 KB a page: about 48 MB).
pub const ALL_PAGES: usize = 1000;

/// One page of `op` on `dev` (rapp-term's `req` here, `op` on another device).
async fn page(state: &Arc<State>, dev: &Dev, req: &Value, op: &Op) -> Result<Value, String> {
    let r = if dev.local {
        crate::term::local(state, req, WAIT).await
    } else {
        match tokio::time::timeout(WAIT, crate::pipe::request(state, &dev.id, op)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => return Err(e.as_str().to_string()),
            Err(_) => return Err("offline".into()),
        }
    };
    match r["ok"] == true {
        true => Ok(r),
        false => Err(r["error"].as_str().unwrap_or("bad reply").to_string()),
    }
}

/// The keys of every ended terminal of the Host (named `name`) on `dev`, the first to end first; none when that cannot be
/// asked.
pub async fn ended_every(state: &Arc<State>, dev: &Dev, name: &str) -> Vec<String> {
    if dev.local {
        return match page(state, dev, &json!({"op": "hist"}), &Op::EndedTerms { parked: false, from: 0 }).await {
            Ok(r) => ended_all(&r, name),
            Err(_) => vec![],
        };
    }
    // Another device lists the parked ones apart.
    let mut rows = vec![];
    for parked in [false, true] {
        let mut from = 0;
        for _ in 0..ALL_PAGES {
            let Ok(r) = page(state, dev, &Value::Null, &Op::EndedTerms { parked, from }).await else { break };
            rows.extend(r["rows"].as_array().cloned().unwrap_or_default());
            match r["next"].as_u64() {
                Some(n) if n > from => from = n,
                _ => break,
            }
        }
    }
    ended_all(&json!({"rows": rows}), name)
}

/// The whole timeline of terminal `term` (key or id) on `dev`, page by page; and whether it was cut: at [`ALL_PAGES`], or
/// a page after the first could not be read (what came before it is kept).
pub async fn record_all(state: &Arc<State>, dev: &Dev, term: &str) -> Result<(Vec<Value>, bool), String> {
    let mut lines = vec![];
    let mut from = 0;
    for _ in 0..ALL_PAGES {
        let req = json!({"op": "record", "term": term, "from": from});
        let r = match page(state, dev, &req, &Op::TermRecord { term: term.to_string(), from, tail: None }).await {
            Ok(r) => r,
            Err(_) if !lines.is_empty() => return Ok((lines, true)),
            Err(e) => return Err(e),
        };
        lines.extend(r["lines"].as_array().cloned().unwrap_or_default());
        match r["next"].as_u64() {
            Some(n) if n > from => from = n,
            _ => return Ok((lines, false)),
        }
    }
    Ok((lines, true))
}

/// What was seen of one Host last.
#[derive(Clone, Debug, PartialEq)]
pub struct Cached {
    pub name: String,
    pub rows: Vec<Value>,
    pub at: u64,
}

fn cache_path(home: &Path) -> PathBuf {
    home.join(CACHE)
}

pub fn cached(home: &Path, dev: &str) -> Option<Cached> {
    let v: Value = serde_json::from_slice(&std::fs::read(cache_path(home)).ok()?).ok()?;
    let c = &v[dev];
    Some(Cached { name: c["name"].as_str()?.to_string(), rows: c["rows"].as_array().cloned().unwrap_or_default(), at: c["at"].as_u64()? })
}

/// Keeps the last [`CACHED`] of `rows` of the Host of `dev`, seen at `at`. Best effort.
pub fn keep(home: &Path, dev: &str, name: &str, rows: &[Value], at: u64) {
    let path = cache_path(home);
    let mut v: Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or(json!({}));
    let rows = &rows[rows.len().saturating_sub(CACHED)..];
    v[dev] = json!({"name": name, "rows": rows, "at": at});
    let tmp = path.with_extension("tmp");
    if write_private(&tmp, v.to_string().as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

/// A file only its owner can read.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(path)?.write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_row_is_the_host_agent_row() {
        let r = json!({"ok": true, "terms": [{"id": "a", "name": "x"}, {"id": "b", "name": "森·太一", "host_agent": true}]});
        assert_eq!(host_row(&r).unwrap()["id"], "b");
        assert_eq!(host_row(&json!({"ok": true, "terms": [{"id": "a"}]})), None);
    }

    #[test]
    fn old_peer_without_tail_is_marked() {
        let old = tail_of(&json!({"ok": true, "term": "t", "live": true, "row": {}, "lines": [{"t": "open", "at": 1}]})).unwrap();
        assert!(old.old && old.lines.is_empty());
        assert!(tail_of(&json!({"error": "unknown op"})).unwrap().old);
        assert_eq!(tail_of(&json!({"error": "not found"})), Err("not found".into()));
        let new = tail_of(&json!({"ok": true, "tail": true, "from": 9, "lines": [{"t": "in", "at": 2}]})).unwrap();
        assert!(!new.old && new.lines.len() == 1);
    }

    #[test]
    fn ended_records_of_the_host_last_first() {
        let here = json!({"ok": true, "hist": [
            {"key": "k1", "name": "森·太一", "started": 1, "saved": 5, "end": {"how": "exited", "at": 10}},
            {"key": "k2", "name": "别的", "end": {"at": 30}},
            {"key": "k3", "name": "森·太一", "end": {"at": 20}},
        ]});
        assert_eq!(ended_named(&here, "森·太一"), ["k3", "k1"]);
        let far = json!({"ok": true, "rows": [{"key": "a", "name": "h", "at": 3}, {"key": "b", "name": "h", "at": 7}]});
        assert_eq!(ended_named(&far, "h"), ["b", "a"]);
    }

    #[test]
    fn ended_all_takes_every_one_oldest_first() {
        let here = json!({"ok": true, "hist": [
            {"key": "k1", "name": "森·太一", "end": {"at": 10}},
            {"key": "k2", "name": "别的", "end": {"at": 30}},
            {"key": "k3", "name": "森·太一", "end": {"at": 20}},
            {"key": "k4", "name": "森·太一", "end": {"at": 5}},
            {"key": "k5", "name": "森·太一", "end": {"at": 40}},
        ]});
        assert_eq!(ended_all(&here, "森·太一"), ["k4", "k1", "k3", "k5"]);
        assert!(ended_all(&json!({"ok": true}), "x").is_empty());
    }

    #[test]
    fn offline_gives_the_cache_with_its_time() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(cached(d.path(), "1"), None);
        let rows: Vec<Value> = (0..8).map(|n| json!({"kind": "turn", "at": n})).collect();
        keep(d.path(), "1", "小布", &rows, 99);
        keep(d.path(), "2", "老布", &rows[..1], 98);
        let c = cached(d.path(), "1").unwrap();
        assert_eq!((c.name.as_str(), c.at, c.rows.len()), ("小布", 99, CACHED));
        assert_eq!(c.rows[0]["at"], 3);
        assert_eq!(cached(d.path(), "2").unwrap().rows.len(), 1);
    }
}
