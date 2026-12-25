//! 有话说 (round-table spec §8, 东家 12-25 定): a Host has something to say only when it waits for the owner to decide —
//! an `emit` of level `ask` from its terminal (`rapp emit ask`, `rapp host emit --level ask`) that the owner has not
//! dealt with (`handled`, 「知道了」) and that nothing later of the same key took back (`clear`, or a line of another
//! level). Its answers alone, lines between Hosts, files it handed over are not: they are in its chat, not on the table.
//! The emits are the center service's (`/v1/queue`, as the phone's 需要你 has them); without one there are none.

use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};

use crate::state::State;

/// The most of `/v1/queue` read, newest first: a page as the app reads one.
const PAGE: &str = "/v1/queue?limit=200";
const PAGE_MAX: usize = 8 << 20;
/// How long a page read is used again: `chat_ls` is asked every few seconds.
const FRESH: u64 = 10;

/// The open asks of the terminal `term` on device `device` among `events` (newest first, as `/v1/queue` gives
/// them): the latest line of each key decides; a line with no key is one of its own.
pub fn open_asks<'a>(events: &'a [Value], device: &str, term: &str) -> Vec<&'a Value> {
    let mut decided: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for e in events {
        if e["t"] != "emit" || e["id"].as_str() != Some(device) || e["session"].as_str() != Some(term) {
            continue;
        }
        if let Some(k) = e["key"].as_str().filter(|k| !k.is_empty()) {
            if !decided.insert(k) {
                continue;
            }
        }
        if e["level"] == "ask" && e["handled"] != true {
            out.push(e);
        }
    }
    out
}

/// A page as read: when (Unix seconds), and its events.
type Page = Option<(u64, Arc<Vec<Value>>)>;

fn cache() -> &'static Mutex<Page> {
    static C: OnceLock<Mutex<Page>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The center service's latest events, newest first; read again after [`FRESH`] seconds. None: no center service, or
/// it did not answer (nothing is then counted as an ask).
pub async fn events(state: &Arc<State>, now: u64) -> Option<Arc<Vec<Value>>> {
    if let Some((at, e)) = cache().lock().unwrap_or_else(|e| e.into_inner()).clone() {
        if now.saturating_sub(at) < FRESH {
            return Some(e);
        }
    }
    let v = crate::center_doc::get_json(state, PAGE, PAGE_MAX).await.ok()?;
    let e = Arc::new(v["events"].as_array().cloned().unwrap_or_default());
    *cache().lock().unwrap_or_else(|e| e.into_inner()) = Some((now, e.clone()));
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn emit(level: &str, key: Option<&str>, text: &str) -> Value {
        let mut e = json!({"t": "emit", "src": "emit", "id": "d1", "session": "term:pty:h", "level": level, "text": text});
        if let Some(k) = key {
            e["key"] = json!(k);
        }
        e
    }

    #[test]
    fn only_asks_not_dealt_with_or_taken_back() {
        let mut handled = emit("ask", None, "看过了");
        handled["handled"] = json!(true);
        let mut other_term = emit("ask", None, "小弟的");
        other_term["session"] = json!("term:pty:crew");
        let mut other_dev = emit("ask", None, "另一台的");
        other_dev["id"] = json!("d2");
        // Newest first.
        let events = vec![
            emit("info", Some("rel"), "发好了"),
            emit("ask", Some("pr"), "合吗？"),
            emit("clear", Some("old"), ""),
            emit("ask", None, "要不要发？"),
            handled,
            other_term,
            other_dev,
            json!({"t": "status", "id": "d1", "session": "term:pty:h", "level": "ask"}),
            emit("ask", Some("rel"), "发 0.15.240？"),
            emit("ask", Some("old"), "旧的"),
            emit("info", None, "收到"),
            emit("done", None, "做完了"),
        ];
        let asks: Vec<&str> = open_asks(&events, "d1", "term:pty:h").iter().map(|e| e["text"].as_str().unwrap()).collect();
        assert_eq!(asks, ["合吗？", "要不要发？"]);
        assert!(open_asks(&events, "d3", "term:pty:h").is_empty());
        assert!(open_asks(&[], "d1", "term:pty:h").is_empty());
    }
}
