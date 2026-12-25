//! How long the Host's turn has been at work, and the line it began with (reliability step 1 §6, C): for the notice to
//! the owner and for the refusal of `rapp host send`.

use crate::chat::{fetch, turns};
use crate::state::State;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

/// The most characters of the line a turn began with that are given; more are cut, and `…` put after them.
pub(crate) const CAUSE_MAX: usize = 60;
/// How long rapp-term may take for the end of the timeline.
const WAIT: Duration = Duration::from_secs(5);
/// A line put in at most this long after the status began still began it: whole seconds, the status and the timeline
/// each on its own.
const SLACK: u64 = 2;

/// The line the turn of the Host's terminal `term` at work since `since` began with, as the round table reads it (the
/// end of the terminal's timeline, `chat::turns`): without its source, on one line, at most [`CAUSE_MAX`] characters.
/// Secrets as the timeline masks them. None when there is none, or it cannot be read.
pub(crate) async fn turn_cause(state: &Arc<State>, term: &str, since: u64) -> Option<String> {
    let r = crate::term::local(state, &json!({"op": "record", "term": term, "tail": fetch::TAIL}), WAIT).await;
    let t = fetch::tail_of(&r).ok().filter(|t| !t.old)?;
    cause_in(term.trim_start_matches("term:pty:"), &t.lines, since)
}

/// [`turn_cause`] of the timeline `lines` of the terminal `key`: the words of the last turn that began by `since`, if
/// it had not stopped before then (a program at work again without a line in between began on its own). Lines put in
/// later, while it works, began nothing.
pub(crate) fn cause_in(key: &str, lines: &[Value], since: u64) -> Option<String> {
    let rows = turns::rows(key, lines);
    let turn = rows.iter().rev().find_map(|r| match r {
        turns::Row::Turn(t) if t.at <= since.saturating_add(SLACK) => Some(t),
        _ => None,
    })?;
    if turn.answer.as_ref().is_some_and(|a| a.at < since) {
        return None;
    }
    cut(turn.text.as_deref()?)
}

/// `text` on one line, cut after [`CAUSE_MAX`] characters; none when it has no words.
pub(crate) fn cut(text: &str) -> Option<String> {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.is_empty() {
        return None;
    }
    if one.chars().count() <= CAUSE_MAX {
        return Some(one);
    }
    Some(one.chars().take(CAUSE_MAX).collect::<String>() + "…")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_cause_is_cut_at_sixty_chars() {
        let sixty = "字".repeat(60);
        assert_eq!(cut(&sixty).as_deref(), Some(sixty.as_str()));
        assert_eq!(cut(&"字".repeat(61)), Some(format!("{sixty}…")));
        assert_eq!(cut("巡检：看一下\n  日志"), Some("巡检：看一下 日志".into()), "one line");
        assert_eq!(cut(" \n "), None);
    }

    #[test]
    fn the_cause_is_the_line_the_turn_began_with() {
        let lines = [
            json!({"t": "in", "at": 100, "src": "text", "text": "巡检：看一下"}),
            json!({"t": "stop", "at": 120, "state": "done", "seq": 3, "text": "⏺ 好"}),
            json!({"t": "in", "at": 200, "src": "text", "text": "修 ‹密钥› 的 bug（来自本机命令行，不用回话）"}),
            // Typed while it works: not what began the turn.
            json!({"t": "in", "at": 260, "src": "text", "text": "顺便看日志"}),
        ];
        assert_eq!(cause_in("1", &lines, 201).as_deref(), Some("修 ‹密钥› 的 bug"));
        assert_eq!(cause_in("1", &lines[..1], 101).as_deref(), Some("巡检：看一下"));
        // At work again after it stopped, with no line in between: nothing began it.
        assert_eq!(cause_in("1", &lines[..2], 130), None);
        // Typed in the terminal: no words kept.
        let keys = [json!({"t": "in", "at": 200, "src": "keys"})];
        assert_eq!(cause_in("1", &keys, 201), None);
        assert_eq!(cause_in("1", &[], 201), None);
        // A question and its answer in between: still the line of the turn.
        let asked = [
            json!({"t": "in", "at": 200, "src": "text", "text": "发版"}),
            json!({"t": "stop", "at": 210, "state": "blocked", "kind": "permission", "seq": 4, "text": "Allow?"}),
            json!({"t": "in", "at": 215, "src": "keys"}),
        ];
        assert_eq!(cause_in("1", &asked, 216).as_deref(), Some("发版"));
    }
}
