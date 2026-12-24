//! What people changed since a terminal looked last (`rapp doc diff`, step 2 spec §10): only what they changed from their
//! devices, whoever else wrote in between. Up to where each terminal has seen is in `d_…/seen.json`.

use super::put::bare;
use super::watch::Shared;
use super::write::hold;
use super::{At, Docs};
use crate::res::local::now_ms;
use rapp_docs::log::{How, Row};
use rapp_docs::{anchor, marks};
use rapp_net::line::{err, ok};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The ids of changes that commands ask for begin so (`rapp doc`).
const BY_COMMAND: &str = "cli-";
/// The most terminals of one document.
const MOST: usize = 64;

/// Up to which version a terminal has seen, and when it looked.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Look {
    n: u64,
    rev: String,
    at: u64,
}

impl Docs {
    /// `doc_diff`: the changes people made since `at.term` asked last, the oldest first. Blocks.
    pub(super) fn diff(&self, at: &At) -> Value {
        let s = &self.shared;
        let lock = s.writing.asked(&at.real);
        let _mine = hold(&lock);
        let rows = s.store.rows(&at.real, now_ms());
        let file = s.store.folder(&at.real).join("seen.json");
        let mut looks: BTreeMap<String, Look> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let Some(last) = rows.last() else { return ok(json!({"n": 0, "since": 0, "changes": []})) };
        // Of versions that were counted anew, it has seen none.
        let known = |l: &&Look| l.n <= last.n && rows.iter().all(|r| r.n != l.n || r.rev == l.rev);
        let since = looks.get(&at.term).filter(known).map_or(0, |l| l.n);
        let person = |r: &Row| match r.how {
            How::App => true,
            How::Restore => !r.mid.as_deref().unwrap_or_default().starts_with(BY_COMMAND),
            _ => false,
        };
        let changes: Vec<Value> = rows.iter().filter(|r| r.n > since && person(r)).filter_map(|r| s.changed_in(at, r)).collect();
        looks.insert(at.term.clone(), Look { n: last.n, rev: last.rev.clone(), at: now_ms() });
        while looks.len() > MOST {
            let oldest = looks.iter().min_by_key(|(_, l)| l.at).map(|(t, _)| t.clone()).expect("there are some");
            looks.remove(&oldest);
        }
        if s.store.save(&file, &serde_json::to_vec(&looks).unwrap_or_default(), false).is_err() {
            return err("full");
        }
        ok(json!({"n": last.n, "since": since, "changes": changes}))
    }
}

impl Shared {
    /// What version `r` changed; None when that is only marks of notes.
    fn changed_in(&self, at: &At, r: &Row) -> Option<Value> {
        let mut v = json!({"n": r.n, "at": r.at, "by": r.by, "how": r.how});
        if r.how == How::Restore {
            return Some(v);
        }
        let text = |rev: &str| {
            let b = self.store.content(&at.real, rev)?;
            Some(marks::plain(&bare(&String::from_utf8_lossy(&b))).text)
        };
        // Without what was there before, only that there was a change can be told.
        if let (Some(was), Some(now)) = (r.prev.as_deref().and_then(text), text(&r.rev)) {
            let (heading, old, new) = spot(&was, &now)?;
            (v["heading"], v["old"], v["new"]) = (json!(heading), json!(old), json!(new));
        }
        Some(v)
    }
}

/// The paragraphs that are not the same in `was` and `now`, from the first to the last, and the heading they are under. None:
/// it is all the same.
fn spot(was: &str, now: &str) -> Option<(String, String, String)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (was.split('\n').collect(), now.split('\n').collect());
    let mut head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut tail = a.iter().rev().zip(b.iter().rev()).take(a.len().min(b.len()) - head).take_while(|(x, y)| x == y).count();
    if head + tail == a.len() && head + tail == b.len() {
        return None;
    }
    // Whole paragraphs: no line that is the same goes on in one that is not.
    let words = |l: Option<&&str>| l.is_some_and(|l| !l.trim().is_empty());
    while head > 0 && words(a.get(head - 1)) && (words(a.get(head)) || words(b.get(head))) {
        head -= 1;
    }
    let before = |l: &[&str], tail: usize| (l.len() - tail).checked_sub(1).is_some_and(|i| words(l.get(i)));
    while tail > 0 && words(a.get(a.len() - tail)) && (before(&a, tail) || before(&b, tail)) {
        tail -= 1;
    }
    let part = |l: &[&str]| l[head..l.len() - tail].join("\n").trim_matches('\n').to_string();
    let at = b[..head].iter().map(|l| l.len() + 1).sum::<usize>().min(now.len());
    Some((anchor::heading_at(now, at).0, part(&a), part(&b)))
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::ready;
    use super::super::Who;
    use super::*;
    use rapp_net::msg::DocEdit;

    const DOC: &str = "# T\n\nintro\n\n## One\n\nfirst\nline\n\nsecond\n\n## Two\n\nlast\n";

    #[test]
    fn diff_is_since_last_time() {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let real = std::fs::canonicalize(files.path()).unwrap().join("a.md");
        std::fs::write(&real, DOC).unwrap();
        let docs = Docs::new(home.path());
        ready(&docs);
        let at = |term: &str| At { real: real.clone(), term: term.into(), open: false };
        let put = |mid: &str, old: &str, new: &str, cli: bool| {
            let who = Who { name: Some(if cli { "claude" } else { "iPhone" }.into()), how: if cli { How::Cli } else { How::App }, cli, term: None, from: None };
            let e = DocEdit { old: old.into(), new: new.into(), ..Default::default() };
            assert_eq!(docs.put(&at(""), mid, "", &e, None, &who)["ok"], true, "{mid}");
        };
        let told = |term: &str| {
            let r = docs.diff(&at(term));
            let of = |c: &Value| ["heading", "old", "new", "by"].map(|k| c[k].as_str().unwrap_or("?").to_string());
            r["changes"].as_array().unwrap().iter().map(of).collect::<Vec<_>>()
        };
        assert!(told("t1").is_empty());
        put("m-1", "first\nline", "FIRST\nline", false);
        put("cli-1", "second", "2nd", true);
        assert_eq!(told("t1"), [["One", "first\nline", "FIRST\nline", "iPhone"].map(String::from)]);
        put("cli-2", "2nd", "second", true);
        put("m-2", "last", "", false);
        // What an agent wrote is not told, and what was told is not told again.
        assert_eq!(told("t1"), [["Two", "last", "", "iPhone"].map(String::from)]);
        assert!(told("t1").is_empty());
        assert_eq!(told("t2").len(), 2, "each terminal for itself");
        // Back to the beginning: by a person, and by a command.
        let first = rapp_docs::rev(DOC.as_bytes());
        let agent = Who { name: Some("claude".into()), how: How::Cli, cli: true, term: None, from: None };
        assert_eq!(docs.restore(&at(""), "cli-3", &first, &agent)["ok"], true);
        assert!(told("t1").is_empty());
        put("cli-4", "second", "2nd", true);
        assert_eq!(docs.restore(&at(""), "m-3", &first, &Who { name: None, how: How::App, cli: false, term: None, from: None })["ok"], true);
        let r = docs.diff(&at("t1"));
        assert_eq!((r["changes"].as_array().unwrap().len(), &r["changes"][0]["how"], &r["changes"][0]["old"]), (1, &json!("restore"), &Value::Null), "{r}");
        // The versions are counted anew.
        std::fs::remove_file(home.path().join("docs/docs.json")).unwrap();
        put("m-4", "intro", "INTRO", false);
        assert_eq!(told("t2").len(), 1);
    }

    #[test]
    fn whole_paragraphs() {
        let of = |a: &str, b: &str| spot(a, b).map(|(h, o, n)| [h, o, n]);
        assert_eq!(of("a\n\nb\nc\n\nd", "a\n\nb\nx\n\nd"), Some(["", "b\nc", "b\nx"].map(String::from)));
        assert_eq!(of("# H\n\na\n\nb\n", "# H\n\na\n\nnew\n\nb\n"), Some(["H", "", "new"].map(String::from)));
        assert_eq!(of("a", "b"), Some(["", "a", "b"].map(String::from)));
        assert_eq!(of("a\n", "a\n"), None);
    }
}
