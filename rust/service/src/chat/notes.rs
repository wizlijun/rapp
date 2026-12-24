//! The suggestions of the group chat (round-table spec 2026-12-22 §7.3, plan Task 19): a line another Host puts in with
//! `rapp chat note`, seen by the owner in the group chat only, never sent into a terminal. The one thing the chat keeps of its
//! own; in the center service's prefs document `chat-notes`, none without one (`no_center`).

use crate::state::State;
use rapp_net::line::{err, ok};
use serde_json::{json, Value};
use std::sync::Arc;

/// The name of the prefs document.
pub const DOC: &str = "chat-notes";
/// The most notes kept; older ones are dropped.
pub const MAX_NOTES: usize = 500;
/// The most bytes of one note.
pub const MAX_TEXT: usize = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    /// Unix seconds.
    pub at: u64,
    /// The device whose Host put it in, and the Host's name then.
    pub device: String,
    pub name: String,
    pub text: String,
}

impl Note {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "at": self.at, "device": self.device, "name": self.name, "text": self.text})
    }

    fn of(v: &Value) -> Option<Note> {
        let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        Some(Note { id: s("id")?, at: v["at"].as_u64()?, device: s("device")?, name: v["name"].as_str().unwrap_or_default().to_string(), text: s("text")? })
    }
}

/// The notes of the document `v`, oldest first; one that is not as it should be is left out.
pub fn from_json(v: &Value) -> Vec<Note> {
    v["notes"].as_array().into_iter().flatten().filter_map(Note::of).collect()
}

pub fn to_json(notes: &[Note]) -> Value {
    json!({"v": 1, "notes": notes.iter().map(Note::to_json).collect::<Vec<_>>()})
}

/// The document `v` with `note` after the others, and only the last [`MAX_NOTES`] kept. One with its id already there is not
/// added again (a write tried twice).
pub fn add(v: &Value, note: &Note) -> Value {
    let mut notes = from_json(v);
    if !notes.iter().any(|n| n.id == note.id) {
        notes.push(note.clone());
    }
    let drop = notes.len().saturating_sub(MAX_NOTES);
    to_json(&notes[drop..])
}

/// The words of a note, or why they are not one: `empty`, `too long`.
pub fn words(text: &str) -> Result<&str, &'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Err("empty");
    }
    if t.len() > MAX_TEXT {
        return Err("too long");
    }
    Ok(t)
}

/// Whether the caller may put in a note: the process runs in this device's Host terminal (`caller`, the terminal it runs in;
/// `host`, the Host's terminal row here), and not in a card marked 外部风险 (`card`). The Host's name, or `not host`.
pub fn host_caller(caller: Option<&str>, host: Option<&Value>, card: bool) -> Result<String, &'static str> {
    if card {
        return Err("not host");
    }
    let (Some(term), Some(row)) = (caller, host) else { return Err("not host") };
    if row["id"].as_str() != Some(term) {
        return Err("not host");
    }
    Ok(row["name"].as_str().unwrap_or_default().to_string())
}

/// `chat_note` `{"text", "caller"?}`. Who calls is the terminal the process at the other end runs in (`by_process`: none in
/// one, or that could not be told), never the `caller` it names: any process can name the Host's terminal (`RAPP_TERM`).
/// Only where the system does not say which process it is (`by_process` none: TCP on Windows) does `caller` go, as for
/// `rapp host send` (host-send spec §4.1).
pub async fn ipc(state: &Arc<State>, cmd: &Value, by_process: Option<Option<String>>, card: Option<&(String, String)>) -> Value {
    let text = match words(cmd["text"].as_str().unwrap_or_default()) {
        Ok(t) => t.to_string(),
        Err(e) => return err(e),
    };
    let caller = match (card, by_process) {
        (Some(_), _) => None,
        (None, Some(term)) => term,
        (None, None) => match crate::term_cmd::caller_of(state, cmd["caller"].as_str(), None).await {
            Ok(c) => c.map(|(term, _, _)| term),
            // The terminal it runs in did not answer: who calls cannot be told.
            Err(()) => return err("busy"),
        },
    };
    let here = super::fetch::devices(state).into_iter().next().expect("this device");
    if here.id.is_empty() {
        return err("no id");
    }
    let host = match caller {
        Some(_) => super::fetch::host_of(state, &here).await.ok().flatten(),
        None => None,
    };
    let name = match host_caller(caller.as_deref(), host.as_ref(), card.is_some()) {
        Ok(n) => n,
        Err(e) => return err(e),
    };
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let now_ms = t.as_millis() as u64;
    // Two in one millisecond are two notes.
    let note = Note { id: format!("{}-{}", here.id, t.as_nanos()), at: now_ms / 1000, device: here.id.clone(), name, text };
    match crate::center_doc::edit_doc(state, DOC, now_ms, &|v| add(&v, &note)).await {
        Ok(()) => ok(json!({"note": note.to_json()})),
        Err(e) => err(e),
    }
}

/// The notes there are: none and `no_center` without a center service, none and the error when it did not answer.
pub async fn load(state: &Arc<State>) -> (Vec<Note>, &'static str) {
    match crate::center_doc::get_doc(state, DOC).await {
        Ok((_, v)) => (from_json(&v), "ok"),
        Err("no_center") => (vec![], "no_center"),
        Err(_) => (vec![], "error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(n: u64) -> Note {
        Note { id: format!("d-{n}"), at: n, device: "d".into(), name: "小布".into(), text: format!("第 {n} 条") }
    }

    #[test]
    fn notes_keep_the_last_500() {
        let mut v = Value::Null;
        for n in 0..(MAX_NOTES as u64 + 7) {
            v = add(&v, &note(n));
        }
        let notes = from_json(&v);
        assert_eq!(notes.len(), MAX_NOTES);
        assert_eq!(notes[0].at, 7, "the oldest went");
        assert_eq!(notes.last().unwrap().at, MAX_NOTES as u64 + 6);
        assert_eq!(v["v"], 1);
    }

    #[test]
    fn a_note_written_twice_is_kept_once() {
        let v = add(&add(&Value::Null, &note(1)), &note(1));
        assert_eq!(from_json(&v).len(), 1);
    }

    #[test]
    fn bad_notes_read_as_none() {
        let v = json!({"notes": [{"id": "a", "at": 1, "device": "d", "text": "x"}, {"id": "b", "at": "1", "device": "d", "text": "x"}, {"id": "", "at": 1, "device": "d", "text": "x"}, 5]});
        let n = from_json(&v);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].id.as_str(), n[0].name.as_str()), ("a", ""));
        assert!(from_json(&json!(null)).is_empty());
        assert_eq!(from_json(&to_json(&[note(3)])), vec![note(3)]);
    }

    #[test]
    fn note_outside_host_term_is_refused() {
        let host = json!({"id": "term:pty:9", "name": "森·太一", "host_agent": true});
        assert_eq!(host_caller(Some("term:pty:9"), Some(&host), false), Ok("森·太一".into()));
        // Another terminal of this device (a crew's), or none (a command line, a script).
        assert_eq!(host_caller(Some("term:pty:3"), Some(&host), false), Err("not host"));
        assert_eq!(host_caller(None, Some(&host), false), Err("not host"));
        // No Host on this device.
        assert_eq!(host_caller(Some("term:pty:9"), None, false), Err("not host"));
        // A card marked 外部风险, whatever it runs in.
        assert_eq!(host_caller(Some("term:pty:9"), Some(&host), true), Err("not host"));
    }

    #[test]
    fn words_are_checked() {
        assert_eq!(words("  看一下登录那件事 "), Ok("看一下登录那件事"));
        assert_eq!(words(" \n "), Err("empty"));
        assert_eq!(words(&"字".repeat(700)), Err("too long"));
    }
}
