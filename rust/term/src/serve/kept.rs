//! The terminals opened to stay (`rapp term open --keep`, `rapp term keep`): they are not counted among the
//! [`MAX_CHILDREN`](super::MAX_CHILDREN) of the one that opened them, which may have up to [`MAX_KEPT`] of them instead.
//! The ids are kept in `kept.json` in the terminal directory, so a serve started again knows them still.
//!
//! One that was taken away (a signal, a restart of the machine or the service) is opened again by serve (kept-restart spec):
//! what came of that is kept in `restart.json` beside it ([`Book`]), so that a serve started again still knows when to stop.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The most terminals one caller keeps open at a time.
pub const MAX_KEPT: usize = 4;

/// The ids (`term:pty:<key>`) of the terminals opened to stay.
pub type Kept = Arc<Mutex<BTreeSet<String>>>;

fn path(term_dir: &Path) -> PathBuf {
    term_dir.join("kept.json")
}

/// The ids in `kept.json`; none when it is not there or cannot be read.
pub fn load(term_dir: &Path) -> BTreeSet<String> {
    std::fs::read(path(term_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write `ids` to `kept.json`, whole or not at all.
pub fn save(term_dir: &Path, ids: &BTreeSet<String>) -> std::io::Result<()> {
    let to = path(term_dir);
    let tmp = term_dir.join(format!("kept.json.{}.tmp", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec(ids).map_err(std::io::Error::other)?)?;
    std::fs::rename(&tmp, &to).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// How many times a kept terminal is opened again within [`WINDOW`] before that stops (kept-restart spec §5).
pub const MOST: usize = 3;
/// Seconds.
pub const WINDOW: u64 = 600;

/// What became of the openings again of one kept terminal.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// It was marked to stay by the Host Agent terminal: what it runs is let through as the Host's (spec §6).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub host: bool,
    /// The Unix seconds it was opened again, the last [`WINDOW`] of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub at: Vec<u64>,
    /// When opening it again stopped, [`MOST`] times in [`WINDOW`] being enough; none while it goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<u64>,
    /// The holder of the one opened again last, while that may be the one alive: its card says so (`restarted`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// What came of what that one ran ([`TermRow::restart_ran`](crate::list::TermRow::restart_ran)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ran: Option<String>,
    /// How what it ran took its conversation up ([`resume::Fill::how`](crate::pty::resume::Fill::how)), when it ran something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<String>,
    /// Why only its shell was opened (boot-resume spec §7.3): `latest`, `many`, `nocmd`, `untyped`, `ungated`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A kept terminal that is not opened again any more, as the list shows it: never its directory or command.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct StoppedRow {
    pub id: String,
    pub name: String,
    /// When that stopped (Unix seconds).
    pub at: u64,
    /// How many times it was opened again before.
    pub n: usize,
    /// It is handed to the Host (adopt-term spec §2.4): the Host is told it stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adopted: bool,
}

/// What may be done now for a kept terminal that is gone ([`Book::may`]).
#[derive(Debug, PartialEq)]
pub enum May {
    Open,
    /// Not any more: it stopped before.
    Stopped,
    /// Not any more: it stops now.
    StopsNow,
}

/// [`Entry`] of each kept terminal, by id, written to `restart.json` at every change.
pub struct Book {
    file: PathBuf,
    map: Mutex<BTreeMap<String, Entry>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Book {
    /// The book in `term_dir`; empty when there is none or it cannot be read.
    pub fn load(term_dir: &Path) -> Book {
        let file = term_dir.join("restart.json");
        let map = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Book { file, map: Mutex::new(map) }
    }

    fn change<T>(&self, f: impl FnOnce(&mut BTreeMap<String, Entry>) -> T) -> T {
        let mut map = lock(&self.map);
        let before = map.clone();
        let out = f(&mut map);
        map.retain(|_, e| *e != Entry::default());
        if *map != before {
            let dir = self.file.parent().unwrap_or(Path::new("."));
            let tmp = dir.join(format!("restart.json.{}.tmp", std::process::id()));
            let body = serde_json::to_vec(&*map).expect("always serializes");
            if std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, &self.file)).is_err() {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        out
    }

    /// Notes that `id` was marked to stay, by the Host Agent terminal (`host`) or by another.
    pub fn marked(&self, id: &str, host: bool) {
        self.change(|m| m.entry(id.to_string()).or_default().host = host);
    }

    /// Forgets `id`: it is kept no more.
    pub fn forget(&self, id: &str) {
        self.change(|m| m.remove(id));
    }

    /// Forgets every id but those in `kept`.
    pub fn retain(&self, kept: &BTreeSet<String>) {
        self.change(|m| m.retain(|id, _| kept.contains(id)));
    }

    pub fn entry(&self, id: &str) -> Entry {
        lock(&self.map).get(id).cloned().unwrap_or_default()
    }

    /// Whether `id` may be opened again at `now`: not when it stopped; and it stops now when it was opened again [`MOST`]
    /// times within the last [`WINDOW`].
    pub fn may(&self, id: &str, now: u64) -> May {
        self.change(|m| {
            let e = m.entry(id.to_string()).or_default();
            if e.stopped.is_some() {
                return May::Stopped;
            }
            e.at.retain(|t| now.saturating_sub(*t) < WINDOW);
            if e.at.len() >= MOST {
                e.stopped = Some(now);
                return May::StopsNow;
            }
            May::Open
        })
    }

    /// Notes that `id` was opened again at `now`, its holder `pid`.
    pub fn opened(&self, id: &str, now: u64, pid: u32) {
        self.change(|m| {
            let e = m.entry(id.to_string()).or_default();
            e.at.retain(|t| now.saturating_sub(*t) < WINDOW);
            e.at.push(now);
            e.pid = Some(pid);
            (e.ran, e.how, e.why) = (None, None, None);
        });
    }

    /// Notes how what `id`, opened again with holder `pid`, ran took up its conversation, and why only its shell was opened;
    /// nothing when that is no longer the one.
    pub fn note(&self, id: &str, pid: u32, how: Option<&str>, why: Option<&str>) {
        self.change(|m| {
            if let Some(e) = m.get_mut(id).filter(|e| e.pid == Some(pid)) {
                (e.how, e.why) = (how.map(String::from), why.map(String::from));
            }
        });
    }

    /// Notes what came of what `id`, opened again with holder `pid`, ran; none when that is no longer the one.
    pub fn set_ran(&self, id: &str, pid: u32, ran: &str) {
        self.change(|m| {
            if let Some(e) = m.get_mut(id).filter(|e| e.pid == Some(pid)) {
                e.ran = Some(ran.into());
            }
        });
    }

    /// What came of what the terminal `id`, alive with holder `pid`, ran when it was opened again.
    pub fn ran(&self, id: &str, pid: u32) -> Option<String> {
        lock(&self.map).get(id).filter(|e| e.pid == Some(pid)).and_then(|e| e.ran.clone())
    }

    /// Notes that `id` is alive, its holder `pid`: one that stopped and was opened by a person (any holder but the last one
    /// opened again) goes on from nothing again. Whether that changed anything.
    pub fn alive(&self, id: &str, pid: u32) -> bool {
        self.change(|m| match m.get_mut(id) {
            Some(e) if e.stopped.is_some() && e.pid != Some(pid) => {
                (e.stopped, e.at, e.pid, e.ran, e.how, e.why) = (None, Vec::new(), None, None, None, None);
                true
            }
            _ => false,
        })
    }

    /// The Unix second the terminal `id`, alive with holder `pid`, was opened again; none when that one was not.
    pub fn restarted(&self, id: &str, pid: u32) -> Option<u64> {
        let map = lock(&self.map);
        let e = map.get(id).filter(|e| e.pid == Some(pid))?;
        e.at.last().copied()
    }

    /// The ids that stopped, with when and after how many, of those in `kept`.
    pub fn stopped(&self, kept: &BTreeSet<String>) -> Vec<(String, u64, usize)> {
        lock(&self.map)
            .iter()
            .filter(|(id, _)| kept.contains(*id))
            .filter_map(|(id, e)| Some((id.clone(), e.stopped?, e.at.len())))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_fourth_within_ten_minutes_and_a_person_starts_it_over() {
        let d = tempfile::tempdir().unwrap();
        let b = Book::load(d.path());
        let id = "term:pty:a";
        for (n, t) in [100, 200, 300].into_iter().enumerate() {
            assert_eq!(b.may(id, t), May::Open, "{n}");
            b.opened(id, t, 10 + n as u32);
        }
        assert_eq!(b.may(id, 400), May::StopsNow);
        assert_eq!(b.may(id, 2000), May::Stopped, "until a person opens it");
        // Written down: a serve started again knows.
        let again = Book::load(d.path());
        assert_eq!(again.stopped(&[id.to_string()].into()), [(id.to_string(), 400, 3)]);
        assert!(again.stopped(&BTreeSet::new()).is_empty(), "only those still kept");
        // The last one opened again is not a person's.
        assert!(!again.alive(id, 12));
        assert!(again.alive(id, 99));
        assert_eq!(again.may(id, 2001), May::Open);
        assert!(again.stopped(&[id.to_string()].into()).is_empty());
    }

    #[test]
    fn older_than_ten_minutes_do_not_count() {
        let d = tempfile::tempdir().unwrap();
        let b = Book::load(d.path());
        let id = "term:pty:a";
        for t in [0, 300, 590] {
            b.opened(id, t, 1);
        }
        // 0 is 600 s old by now.
        assert_eq!(b.may(id, 600), May::Open);
        b.opened(id, 600, 2);
        assert_eq!(b.may(id, 601), May::StopsNow);
    }

    #[test]
    fn restarted_only_for_the_holder_opened_again_and_host_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let b = Book::load(d.path());
        b.marked("term:pty:a", true);
        assert_eq!(b.restarted("term:pty:a", 7), None);
        b.opened("term:pty:a", 50, 7);
        assert_eq!((b.restarted("term:pty:a", 7), b.restarted("term:pty:a", 8)), (Some(50), None));
        assert!(Book::load(d.path()).entry("term:pty:a").host);
        b.forget("term:pty:a");
        assert_eq!(Book::load(d.path()).entry("term:pty:a"), Entry::default());
        b.marked("term:pty:c", true);
        b.marked("term:pty:d", true);
        b.retain(&["term:pty:d".to_string()].into());
        assert_eq!((b.entry("term:pty:c").host, b.entry("term:pty:d").host), (false, true));
        b.forget("term:pty:d");
        // An entry with nothing in it is not written.
        b.marked("term:pty:b", false);
        assert_eq!(std::fs::read_to_string(d.path().join("restart.json")).unwrap(), "{}");
    }

    #[test]
    fn how_and_why_go_with_the_holder_and_a_new_opening() {
        let d = tempfile::tempdir().unwrap();
        let b = Book::load(d.path());
        b.opened("term:pty:a", 50, 7);
        b.note("term:pty:a", 8, Some("id"), None);
        assert_eq!((b.entry("term:pty:a").how, b.entry("term:pty:a").why), (None, None), "another holder's");
        b.note("term:pty:a", 7, None, Some("many"));
        assert_eq!(Book::load(d.path()).entry("term:pty:a").why.as_deref(), Some("many"));
        b.opened("term:pty:a", 60, 9);
        assert_eq!(b.entry("term:pty:a").why, None);
    }

    #[test]
    fn saved_and_loaded() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).is_empty(), "none before");
        let ids: BTreeSet<String> = ["term:pty:a".to_string(), "term:pty:b".to_string()].into();
        save(d.path(), &ids).unwrap();
        assert_eq!(load(d.path()), ids);
        std::fs::write(d.path().join("kept.json"), "not json").unwrap();
        assert!(load(d.path()).is_empty(), "an unreadable file is none");
    }
}
