//! The owner's last sign of life (spec §8): each device and each app writes into the center service's `owner-seen`
//! document when the owner was around this minute; the Host reads the newest. Times only, never what was done.
//!
//! `{"v":1,"by":{"<who>": <unix ms>, …}}`: `<who>` is a device id, or `app-` and the first 12 of an app's fingerprint.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use rapp_patrol::terms as patrol_terms;
use serde_json::{json, Map, Value};

use crate::state::State;

pub const DOC: &str = "owner-seen";
/// Entries older than this go when the document is written (milliseconds).
pub const KEEP_MS: u64 = 30 * 24 * 3600 * 1000;
/// How often this device looks for the owner's typing.
const EVERY: Duration = Duration::from_secs(60);
const TOLD_WAIT: Duration = Duration::from_secs(5);

/// `doc` with `who` seen at `at_ms` (the later one kept) and entries older than 30 days before `now_ms` gone; a
/// document that is not one starts empty.
pub fn merge_seen(doc: Value, who: &str, at_ms: u64, now_ms: u64) -> Value {
    let mut doc = match doc {
        Value::Object(m) if m.get("by").is_some_and(Value::is_object) => m,
        _ => Map::new(),
    };
    let mut by = match doc.remove("by") {
        Some(Value::Object(by)) => by,
        _ => Map::new(),
    };
    let floor = now_ms.saturating_sub(KEEP_MS);
    by.retain(|_, v| v.as_u64().is_some_and(|t| t >= floor));
    let had = by.get(who).and_then(Value::as_u64).unwrap_or(0);
    by.insert(who.to_string(), json!(had.max(at_ms)));
    doc.insert("v".into(), json!(1));
    doc.insert("by".into(), Value::Object(by));
    Value::Object(doc)
}

/// The newest entry, in unix seconds; None when there is none.
pub fn last_seen(data: &Value) -> Option<u64> {
    data["by"].as_object()?.values().filter_map(Value::as_u64).max().map(|ms| ms / 1000)
}

/// Whether the owner typed into one of their own terminals (not the Host's, not one of its 小弟 or one handed to it)
/// after `since`. `inputs`: when each terminal was last typed into, by id.
pub fn typed_by_owner(rows: &[patrol_terms::Row], inputs: &BTreeMap<String, u64>, since: u64) -> bool {
    let hosts = patrol_terms::people_with(rows, &[]);
    rows.iter()
        .filter(|r| !r.host_agent && !hosts.contains_key(&r.id))
        .any(|r| inputs.get(&r.id).is_some_and(|&t| t > since))
}

/// When somebody last typed into the terminal `t` (a `told` row): its `typed` where it says one, 0 being never; an
/// old holder says no `typed` and its `input` stands in, a program's reply counted too (better the owner counted
/// than the Host asleep while they type there; Host 12-20).
pub fn owner_typed(t: &Value) -> Option<u64> {
    match t.get("typed") {
        Some(v) => v.as_u64(),
        None => t["input"].as_u64(),
    }
    .filter(|&n| n > 0)
}

/// When somebody last typed into each terminal (`typed` in rapp-term's `told` answer): a program's reply or say is
/// not the owner (Host 12-20).
pub fn inputs_from_ls(v: &Value) -> BTreeMap<String, u64> {
    let terms = v["terms"].as_array().into_iter().flatten();
    terms.filter_map(|t| Some((t["id"].as_str()?.to_string(), owner_typed(t)?))).collect()
}

/// Every minute: the owner typed here since the last look → this device's entry is now. Nothing without a center
/// service, a device id or rapp-term; failures wait for the next minute.
pub(crate) fn spawn(state: Arc<State>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut since = now_secs();
        let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + EVERY, EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tick.tick().await;
            let now = now_secs();
            report(&state, since, now).await;
            since = now;
        }
    })
}

async fn report(state: &Arc<State>, since: u64, now: u64) {
    // Nobody to tell: rapp-term is not even asked.
    if !crate::center_doc::has_center(state) || !crate::term::usable(state) {
        return;
    }
    let Some(device) = crate::sink::own_id(state) else { return };
    let v = crate::term::local(state, &json!({"op": "told"}), TOLD_WAIT).await;
    if !typed_by_owner(&patrol_terms::rows_from_ls(&v), &inputs_from_ls(&v), since) {
        return;
    }
    let now_ms = now * 1000;
    let _ = crate::center_doc::edit_doc(state, DOC, now_ms, &|d| merge_seen(d, &device, now_ms, now_ms)).await;
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 3600 * 1000;

    #[test]
    fn merge_keeps_the_newest_and_prunes_old() {
        let now = 100 * DAY;
        let doc = json!({"v": 1, "by": {"250068177": now - 5_000, "app-0123456789ab": now - 31 * DAY, "537063009": now - 29 * DAY, "bad": "x"}});
        let m = merge_seen(doc.clone(), "250068177", now - 9_000, now);
        assert_eq!(m, json!({"v": 1, "by": {"250068177": now - 5_000, "537063009": now - 29 * DAY}}), "older time kept out, 31 days gone");
        let m = merge_seen(doc, "250068177", now, now);
        assert_eq!(m["by"]["250068177"], json!(now));
        for bad in [Value::Null, json!("x"), json!({"v": 1, "by": 3}), json!([1])] {
            assert_eq!(merge_seen(bad.clone(), "app-0123456789ab", now, now), json!({"v": 1, "by": {"app-0123456789ab": now}}), "{bad}");
        }
        // Other keys of a later version stay.
        assert_eq!(merge_seen(json!({"v": 1, "by": {}, "x": 1}), "a", now, now)["x"], json!(1));
    }

    #[test]
    fn last_seen_is_the_newest_of_all() {
        assert_eq!(last_seen(&json!({"v": 1, "by": {"a": 1_766_000_000_500u64, "b": 1_766_000_009_999u64}})), Some(1_766_000_009));
        assert_eq!(last_seen(&json!({"v": 1, "by": {}})), None);
        assert_eq!(last_seen(&Value::Null), None);
        assert_eq!(last_seen(&json!({"v": 1, "by": {"a": "x"}})), None);
    }

    #[test]
    fn reports_only_owner_typing() {
        let v = json!({"terms": [
            {"id": "term:pty:h", "name": "host", "host_agent": true, "typed": 1_010},
            {"id": "term:pty:c", "name": "crew", "by": {"dev": "250068177", "term": "term:pty:h", "name": "host"}, "typed": 1_010},
            {"id": "term:pty:o", "name": "mine", "typed": 1_005, "input": 1_005},
            {"id": "term:pty:q", "name": "quiet"},
            // Host 12-20: only what programs sent (rapp term send, host send): not the owner typing.
            {"id": "term:pty:r", "name": "sent", "typed": 0, "input": 1_020},
            // An old holder says no `typed`: its `input` stands in (better the owner counted than the Host asleep).
            {"id": "term:pty:x", "name": "old", "input": 1_007},
        ]});
        let rows = patrol_terms::rows_from_ls(&v);
        let inputs = inputs_from_ls(&v);
        assert_eq!(inputs, BTreeMap::from([("term:pty:h".to_string(), 1_010), ("term:pty:c".to_string(), 1_010), ("term:pty:o".to_string(), 1_005), ("term:pty:x".to_string(), 1_007)]));
        assert!(typed_by_owner(&rows, &inputs, 1_000));
        assert!(typed_by_owner(&rows, &inputs, 1_005), "the old holder's input");
        assert!(!typed_by_owner(&rows, &inputs, 1_007), "only after since");
        let host_and_crew: BTreeMap<String, u64> = inputs.into_iter().filter(|(id, _)| id != "term:pty:o" && id != "term:pty:x").collect();
        assert!(!typed_by_owner(&rows, &host_and_crew, 1_000), "the Host and its 小弟 are not the owner");
        assert!(!typed_by_owner(&[], &BTreeMap::new(), 0));
    }
}
