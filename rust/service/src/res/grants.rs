//! Each session's list of files handed over. Kept in memory only; a session's list goes when the session ends.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Most items one session's list holds.
pub const MAX_GRANTS: usize = 500;
/// How long a session with a random key must be missing from every answer before its list goes.
const MISSING_MS: u64 = 60_000;

/// How a file got on the list. Wire: `"said" | "put" | "screen"`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How { Said, Put, Screen }

impl How {
    pub fn as_str(self) -> &'static str {
        match self {
            How::Said => "said",
            How::Put => "put",
            How::Screen => "screen",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Grant {
    /// Resolved (links followed) when it was added.
    pub path: PathBuf,
    pub how: How,
    /// Who handed it over (a program or device name).
    pub by: String,
    /// Unix milliseconds.
    pub at: u64,
    pub seen: Option<String>,
    /// A person tapped it (only matters for `Screen`).
    pub ok: bool,
}

#[derive(Default)]
struct List {
    /// The one handed over longest ago first: it is the next to go.
    items: Vec<Grant>,
    /// When an answer first left the session out, if every answer since has.
    missed: Option<u64>,
}

/// Session id → its list.
#[derive(Default)]
pub struct Grants(Mutex<HashMap<String, List>>);

impl Grants {
    /// False when `g.path` is already in `term`'s list and the entry there is kept as it is.
    /// The one exception: a listed `Screen` item that a program now hands over (`Said` or `Put`) is
    /// upgraded (how, by, at; `seen` kept) and gives true.
    /// A full list first drops the oldest untapped `Screen` item, else the one handed over longest ago; handing a
    /// listed file over again counts, so nothing that one `res_add` reports is dropped by the rest of it.
    pub fn add(&self, term: &str, g: Grant) -> bool {
        let mut m = self.0.lock().unwrap();
        let v = &mut m.entry(term.to_string()).or_default().items;
        if let Some(i) = v.iter().position(|x| x.path == g.path) {
            if g.how == How::Screen { return false; }
            let mut x = v.remove(i);
            let upgrade = x.how == How::Screen;
            if upgrade { (x.how, x.by, x.at) = (g.how, g.by, g.at); }
            v.push(x);
            return upgrade;
        }
        if v.len() >= MAX_GRANTS {
            let i = v.iter().position(|x| x.how == How::Screen && !x.ok).unwrap_or(0);
            v.remove(i);
        }
        v.push(g);
        true
    }

    /// In the order they would go.
    pub fn list(&self, term: &str) -> Vec<Grant> {
        self.0.lock().unwrap().get(term).map(|l| l.items.clone()).unwrap_or_default()
    }

    /// A person tapped this item.
    pub fn mark_ok(&self, term: &str, path: &Path) {
        if let Some(g) = self.0.lock().unwrap().get_mut(term).and_then(|l| l.items.iter_mut().find(|x| x.path == path)) { g.ok = true; }
    }

    /// Takes in one answer about which sessions run (`live`), the only thing that drops lists. A session too busy to
    /// report is left out of an answer, so the list of one with a random key goes only once every answer for `MISSING_MS`
    /// left it out; any other id can be used again by another session, so its list goes at once. `now`: ms on a clock that never goes back.
    pub fn keep_only(&self, live: &[String], now: u64) {
        self.0.lock().unwrap().retain(|id, l| {
            if live.contains(id) {
                l.missed = None;
                return true;
            }
            random(id) && now.saturating_sub(*l.missed.get_or_insert(now)) < MISSING_MS
        });
    }
}

/// Whether `id` is a pty's with a random key (16 lowercase hex), never given twice. An old holder's has the session's name there.
fn random(id: &str) -> bool {
    id.strip_prefix("term:pty:").is_some_and(|k| k.len() == 16 && k.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(p: &str, how: How, at: u64) -> Grant { Grant { path: PathBuf::from(p), how, by: "t".into(), at, seen: None, ok: false } }

    #[test]
    fn add_twice_keeps_the_first() {
        let s = Grants::default();
        assert!(s.add("t", g("/a", How::Said, 1)));
        assert!(!s.add("t", g("/a", How::Put, 2)));
        let l = s.list("t");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].at, 1);
    }

    #[test]
    fn full_list_evicts_unclicked_screen_first() {
        let s = Grants::default();
        for i in 0..MAX_GRANTS - 1 { s.add("t", g(&format!("/s{i}"), How::Said, i as u64)); }
        s.add("t", g("/screen", How::Screen, 999));
        assert_eq!(s.list("t").len(), MAX_GRANTS);
        assert!(s.add("t", g("/new", How::Said, 1000)));
        let l = s.list("t");
        assert_eq!(l.len(), MAX_GRANTS);
        assert!(!l.iter().any(|x| x.path == Path::new("/screen")));
        assert!(l.iter().any(|x| x.path == Path::new("/s0")));
        // Without an untapped Screen item the oldest goes.
        assert!(s.add("t", g("/newer", How::Said, 1001)));
        assert!(!s.list("t").iter().any(|x| x.path == Path::new("/s0")));
    }

    #[test]
    fn said_or_put_upgrades_a_listed_screen_item() {
        let s = Grants::default();
        s.add("t", Grant { seen: Some("s".into()), ..g("/a", How::Screen, 1) });
        assert!(s.add("t", Grant { by: "u".into(), ..g("/a", How::Put, 5) }));
        let l = s.list("t");
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].how, l[0].by.as_str(), l[0].at, l[0].seen.as_deref()), (How::Put, "u", 5, Some("s")));
        // Anything else keeps the entry.
        assert!(!s.add("t", g("/a", How::Screen, 9)));
        assert!(!s.add("t", g("/a", How::Said, 9)));
        assert_eq!(s.list("t")[0].at, 5);
    }

    #[test]
    fn mark_ok_sets_the_flag() {
        let s = Grants::default();
        s.add("t", g("/a", How::Screen, 1));
        s.mark_ok("t", Path::new("/a"));
        assert!(s.list("t")[0].ok);
    }

    #[test]
    fn keep_only_drops_a_reusable_id_at_once() {
        let s = Grants::default();
        // The last four: ptys of an old holder, whose id is the name they were given.
        let ids = ["term:tmux:b", "term:tmux:a", "term:pty@h:a", "term:pty:work", "term:pty:00000000000000a", "term:pty:00000000000000AA", "term:pty:0000000000000000a"];
        for t in ids { s.add(t, g("/x", How::Said, 1)); }
        s.keep_only(&["term:tmux:b".to_string()], 0);
        assert_eq!(ids.map(|t| s.list(t).len()), [1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn handed_over_again_is_the_last_to_go() {
        let s = Grants::default();
        s.add("t", g("/screen", How::Screen, 0));
        for i in 1..MAX_GRANTS { s.add("t", g(&format!("/s{i}"), How::Said, i as u64)); }
        // Both stood first in line; each is said again, then a new file comes.
        assert!(!s.add("t", g("/s1", How::Said, 900)));
        assert!(s.add("t", g("/screen", How::Said, 901)));
        assert!(s.add("t", g("/new", How::Said, 902)));
        let l = s.list("t");
        let has = |p: &str| l.iter().any(|x| x.path == Path::new(p));
        assert!(l.len() == MAX_GRANTS && has("/s1") && has("/screen") && has("/new") && !has("/s2"));
    }

    #[test]
    fn keep_only_drops_a_pty_once_missing_for_a_minute() {
        let s = Grants::default();
        let (a, live) = ("term:pty:00000000000000aa", ["term:pty:00000000000000aa".to_string()]);
        s.add(a, g("/x", How::Said, 1));
        s.keep_only(&[], 1_000);
        s.keep_only(&[], 1_000 + MISSING_MS - 1);
        assert_eq!(s.list(a).len(), 1, "missing for less than a minute");
        // Seen again: the minute starts over at the next miss, however long ago the first one was.
        s.keep_only(&live, 1_000 + MISSING_MS);
        s.keep_only(&[], 500_000);
        assert_eq!(s.list(a).len(), 1);
        s.add(a, g("/y", How::Said, 2));
        s.keep_only(&[], 500_000 + MISSING_MS - 1);
        assert_eq!(s.list(a).len(), 2);
        s.keep_only(&[], 500_000 + MISSING_MS);
        assert!(s.list(a).is_empty());
    }
}
