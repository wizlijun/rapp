//! The words the Host left in an app's input box, by app, in `local/app-left.json` (plan 2026-12-13-rapp-app-keys, Task 5):
//! what `rapp-host app` said was there when a send, a clear or a key stopped with the Host's words still in the box. A clear
//! or a key later goes by it: only those very words, in that conversation, are the Host's to change. One a day old is gone;
//! which terminal left it does not matter.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub(crate) const LEFT_FILE: &str = "app-left.json";
/// After this long what was left is no longer the Host's, in milliseconds: it would be by chance that the box holds it still.
pub(crate) const LEFT_FOR: i64 = 24 * 60 * 60 * 1000;

/// The words left in the box of an app: the conversation, by the name the app gives it; the words as they were read; the
/// terminal whose command left them; and when (Unix milliseconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Left {
    pub title: String,
    pub text: String,
    pub caller: Option<String>,
    pub at: i64,
}

type All = HashMap<String, Left>;

/// `change` made to what is kept, one change at a time; a file that cannot be read is none. What it changed is written,
/// and that is the result.
fn with<T>(home: &Path, change: impl FnOnce(&mut All) -> T) -> (T, std::io::Result<()>) {
    static FILE: Mutex<()> = Mutex::new(());
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let path = home.join(LEFT_FILE);
    let (mut all, unread): (All, bool) = match rapp_net::config::read_json(&path) {
        Ok(read) => (read.unwrap_or_default(), false),
        Err(_) => (All::default(), true),
    };
    let before = all.clone();
    let r = change(&mut all);
    // One that could not be read is written anew once there is something to change.
    let wrote = match all != before || (unread && !all.is_empty()) {
        true => rapp_net::config::write_json(&path, &all).map_err(std::io::Error::other),
        false => Ok(()),
    };
    (r, wrote)
}

/// What was left in the box of the app `id`, when that was less than [`LEFT_FOR`] ago; one older is deleted on the way.
/// A file that cannot be read is none.
pub(crate) fn get(home: &Path, id: &str, now: i64) -> Option<Left> {
    with(home, |all| {
        all.retain(|_, l| now - l.at < LEFT_FOR);
        all.get(id).cloned()
    })
    .0
}

/// What is kept for the app `id`, as the reply `r` of `rapp-host app` says the box ended: the Host's words (`boxEnd`
/// "mine", with `boxLeft` and `title`) are kept, in place of what was; an empty box or someone else's words in the same
/// conversation (`title`) forget it; a box not read, or of another conversation, changes nothing. A file that cannot be read is written anew.
pub(crate) fn settle(home: &Path, id: &str, r: &Value, caller: Option<&str>, now: i64) -> std::io::Result<()> {
    let title = r["title"].as_str();
    let left = match (r["boxEnd"].as_str(), r["boxLeft"].as_str().filter(|s| !s.is_empty()), title) {
        (Some("mine"), Some(text), Some(title)) => Some(Left { title: title.into(), text: text.into(), caller: caller.map(Into::into), at: now }),
        (Some("empty" | "other"), ..) => None,
        _ => return Ok(()),
    };
    with(home, |all| match left {
        Some(l) => {
            all.insert(id.into(), l);
        }
        // Only the box of the conversation it was left in says whether it is there still.
        None => {
            if all.get(id).is_some_and(|l| Some(l.title.as_str()) == title) {
                all.remove(id);
            }
        }
    })
    .1
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    const NOW: i64 = 1_800_000_000_000;
    const TITLE: &str = "acc-1 回复测试";

    fn mine(text: &str) -> Value {
        json!({"ok": false, "error": "human", "boxEnd": "mine", "boxLeft": text, "title": TITLE})
    }

    fn file(home: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(home.join(LEFT_FILE)).unwrap()).unwrap()
    }

    #[test]
    fn a_left_text_is_kept_per_app_and_the_new_one_wins() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq-半句"), Some("term:pty:a"), NOW).unwrap();
        settle(d.path(), "grok-bot", &mine("别的"), None, NOW).unwrap();
        let want = Left { title: TITLE.into(), text: "zq-半句".into(), caller: Some("term:pty:a".into()), at: NOW };
        assert_eq!(get(d.path(), "claude-desktop", NOW), Some(want));
        settle(d.path(), "claude-desktop", &mine("zq-半"), Some("term:pty:b"), NOW + 5).unwrap();
        let want = Left { title: TITLE.into(), text: "zq-半".into(), caller: Some("term:pty:b".into()), at: NOW + 5 };
        assert_eq!(get(d.path(), "claude-desktop", NOW + 5), Some(want));
        assert_eq!(get(d.path(), "grok-bot", NOW).unwrap().text, "别的");
        assert_eq!(get(d.path(), "antigravity-app", NOW), None);
        assert_eq!(file(d.path()).as_object().unwrap().len(), 2);
    }

    #[test]
    fn a_left_text_older_than_a_day_is_gone() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW - LEFT_FOR + 1).unwrap();
        assert!(get(d.path(), "claude-desktop", NOW).is_some());
        assert!(file(d.path()).get("claude-desktop").is_some());
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW - LEFT_FOR).unwrap();
        assert_eq!(get(d.path(), "claude-desktop", NOW), None);
        assert_eq!(file(d.path()), json!({}));
    }

    #[test]
    fn an_empty_or_other_box_forgets_it() {
        let d = tempfile::tempdir().unwrap();
        for end in ["empty", "other"] {
            settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
            settle(d.path(), "claude-desktop", &json!({"ok": true, "boxEnd": end, "title": TITLE}), None, NOW).unwrap();
            assert_eq!(get(d.path(), "claude-desktop", NOW), None, "{end}");
            assert_eq!(file(d.path()), json!({}), "{end}");
        }
    }

    /// Final review I2: what another conversation's box ended as says nothing of this one's.
    #[test]
    fn an_empty_or_other_box_forgets_it_only_in_its_own_chat() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
        for end in ["empty", "other"] {
            for r in [json!({"ok": true, "boxEnd": end, "title": "另一个对话"}), json!({"ok": true, "boxEnd": end})] {
                settle(d.path(), "claude-desktop", &r, None, NOW).unwrap();
                assert_eq!(get(d.path(), "claude-desktop", NOW).unwrap().text, "zq", "{r}");
            }
        }
        settle(d.path(), "claude-desktop", &json!({"ok": true, "boxEnd": "empty", "title": TITLE}), None, NOW).unwrap();
        assert_eq!(get(d.path(), "claude-desktop", NOW), None);
    }

    #[test]
    fn an_unread_box_keeps_it() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
        for r in [json!({"ok": false, "error": "host"}), json!({"ok": false, "boxEnd": "maybe", "title": TITLE}), json!(null)] {
            settle(d.path(), "claude-desktop", &r, None, NOW).unwrap();
            assert_eq!(get(d.path(), "claude-desktop", NOW).unwrap().text, "zq", "{r}");
        }
    }

    #[test]
    fn mine_without_words_or_title_keeps_what_was_there() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
        for r in [
            json!({"boxEnd": "mine", "boxLeft": "", "title": TITLE}),
            json!({"boxEnd": "mine", "title": TITLE}),
            json!({"boxEnd": "mine", "boxLeft": 7, "title": TITLE}),
            json!({"boxEnd": "mine", "boxLeft": "x"}),
            json!({"boxEnd": "mine", "boxLeft": "x", "title": 1}),
        ] {
            settle(d.path(), "claude-desktop", &r, None, NOW).unwrap();
            assert_eq!(get(d.path(), "claude-desktop", NOW).unwrap().text, "zq", "{r}");
        }
    }

    #[test]
    fn the_file_is_private() {
        let d = tempfile::tempdir().unwrap();
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
        assert_eq!(std::fs::metadata(d.path().join(LEFT_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_none_and_is_written_anew() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join(LEFT_FILE), "{not json").unwrap();
        assert_eq!(get(d.path(), "claude-desktop", NOW), None);
        settle(d.path(), "claude-desktop", &mine("zq"), None, NOW).unwrap();
        assert_eq!(get(d.path(), "claude-desktop", NOW).unwrap().text, "zq");
        assert_eq!(file(d.path())["claude-desktop"]["text"], "zq");
    }
}
