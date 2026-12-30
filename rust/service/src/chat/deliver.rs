//! What came of a line sent to a Host (round-table spec 2026-12-22 §9 rule 3): it went in, it read it, it did not go, or
//! nobody can tell. Pure.

use serde_json::Value;

/// When a line that went in is read, from the answer of `host_send`: `now` (it was free), `step` (at work: once the
/// tools it runs are done), `turn` (at work: once the turn is over), `typing` (it waits until nobody types in the Host's
/// terminal), `held` (not in yet: rApp keeps it for the end of the turn, its program having no way for that). By its
/// `how`; an answer without one, by whether it went to a status.
pub fn when(sent: &Value) -> &'static str {
    if sent["held"] == true {
        return "held";
    }
    if sent["queued"] == true {
        return "typing";
    }
    match sent["how"].as_str() {
        Some("reply") => "now",
        Some("say") => "step",
        Some("queue") => "turn",
        _ if sent["seq"].is_u64() => "now",
        _ => "step",
    }
}

/// How long before the answer a line may have been read already (the clocks of two devices, and the time it took).
const SLACK: u64 = 5;

/// When the Host read the line `text` sent at `sent_at`, from the rows of its chat (`chat_log`'s `rows`): the first turn since
/// whose words, without their source and the lines rApp put after them (say-all, spoken-say), are `text`, and that no
/// other terminal sent.
pub fn read_at(rows: &[Value], text: &str, sent_at: u64) -> Option<u64> {
    let text = text.trim();
    rows.iter()
        .filter(|r| r["kind"] == "turn" && r["who"]["kind"] != "term")
        .filter(|r| r["at"].as_u64().is_some_and(|at| at + SLACK >= sent_at))
        .find(|r| r["text"].as_str().is_some_and(|t| super::bare_words(t).0.trim() == text))
        .and_then(|r| r["at"].as_u64())
}

/// Marks `"read": true` on each turn a line of `sent` (`[{text, sent_at}]`) went in as; each turn once.
pub fn mark(rows: &mut [Value], sent: &Value) {
    let mut taken: Vec<u64> = vec![];
    for s in sent.as_array().into_iter().flatten() {
        let (Some(text), Some(at)) = (s["text"].as_str(), s["sent_at"].as_u64()) else { continue };
        let free: Vec<Value> = rows.iter().filter(|r| !r["at"].as_u64().is_some_and(|a| taken.contains(&a))).cloned().collect();
        if let Some(found) = read_at(&free, text, at) {
            taken.push(found);
            if let Some(r) = rows.iter_mut().find(|r| r["kind"] == "turn" && r["at"] == found && r["read"] != true) {
                r["read"] = Value::Bool(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn turn(at: u64, who: &str, text: &str) -> Value {
        json!({"kind": "turn", "at": at, "who": {"kind": who}, "text": text})
    }

    #[test]
    fn read_matches_by_words_before_the_source_and_time() {
        // The words are kept without the source the line got at its end (turns::split_source).
        let rows = vec![turn(100, "me", "看一下日志"), turn(200, "term", "看一下日志"), turn(300, "me", "看一下日志")];
        assert_eq!(read_at(&rows, "看一下日志", 90), Some(100));
        assert_eq!(read_at(&rows, " 看一下日志 ", 104), Some(100));
        // Sent after it: a later one.
        assert_eq!(read_at(&rows, "看一下日志", 150), Some(300));
        // Another Host's line of the same words is not ours.
        assert_eq!(read_at(&[turn(200, "term", "看一下日志")], "看一下日志", 150), None);
        assert_eq!(read_at(&rows, "别的", 0), None);
    }

    /// say-all, spoken-say: the lines rApp put after the words are not looked at; the words are.
    #[test]
    fn a_line_with_the_lines_after_it_is_found_by_its_words() {
        let (all, spoken) = (crate::chat::all_hint(Some("峻哥"), true), crate::chat::spoken_hint(None));
        let rows = vec![turn(100, "me", &format!("看一下日志\n{all}\n{spoken}"))];
        assert_eq!(read_at(&rows, "看一下日志", 99), Some(100));
    }

    #[test]
    fn the_same_words_twice_are_two_turns() {
        let mut rows = vec![turn(100, "me", "好"), turn(110, "me", "好")];
        mark(&mut rows, &json!([{"text": "好", "sent_at": 99}, {"text": "好", "sent_at": 108}]));
        assert_eq!((rows[0]["read"].clone(), rows[1]["read"].clone()), (json!(true), json!(true)));
        let mut rows = vec![turn(100, "me", "好")];
        mark(&mut rows, &json!([{"text": "好", "sent_at": 99}, {"text": "好", "sent_at": 99}]));
        assert_eq!(rows[0]["read"], json!(true));
    }

    #[test]
    fn when_follows_how() {
        assert_eq!(when(&json!({"ok": true, "seq": 7})), "now");
        assert_eq!(when(&json!({"ok": true, "seq": null})), "step");
        assert_eq!(when(&json!({"ok": true, "queued": true})), "typing");
        assert_eq!(when(&json!({"ok": true, "seq": 7, "how": "reply"})), "now");
        assert_eq!(when(&json!({"ok": true, "seq": null, "how": "say"})), "step");
        assert_eq!(when(&json!({"ok": true, "seq": null, "how": "queue"})), "turn");
        assert_eq!(when(&json!({"ok": true, "queued": true, "how": "queue"})), "typing");
        assert_eq!(when(&json!({"ok": true, "queued": true, "held": true})), "held");
    }
}
