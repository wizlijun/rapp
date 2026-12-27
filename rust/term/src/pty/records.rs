//! The records of the terminals that are not alive: the snapshots in `saved/` (how each ended, if it could still say), kept in
//! memory. A list of what can be restored is asked for every two seconds, and there can be thousands of them.

use super::saved::{self, Loaded, Snapshot};
use super::{archive, hist};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// Only those cut off within this many seconds are offered to be restored, and only so many: a list is one line, and the
/// live terminals must have room in it.
const MAX_AGE: u64 = 30 * 86_400;
const MAX_OFFERED: usize = 50;
/// Whether the records of ended terminals are kept.
pub(crate) const HISTORY: bool = true;
/// How many records stay where they are; past that the oldest go into the archive (term-archive spec §2.2).
const MAX_RECORDS: usize = 5000;
/// How many go into the archive at one look at most: the others go at the next ones.
const MAX_PASS: usize = 50;
/// File systems keep times in steps of up to this: a change less than this old may be followed by one with the same time.
const TICK: Duration = Duration::from_secs(2);
/// How often all is looked at though the directory has not changed, for a file that was changed in place.
const AGAIN: Duration = Duration::from_secs(600);

/// The snapshots of one `term` directory as last seen. A file is read again only when it changed.
#[derive(Default)]
pub struct Index {
    /// By key.
    files: BTreeMap<String, File>,
    /// The time `saved/` had at the last look, if any later change gives it another.
    settled: Option<SystemTime>,
    /// When all was last looked at because of [`AGAIN`].
    looked: Option<Instant>,
    /// The last cleanup left records it could not archive: they are tried again after [`AGAIN`], not at every look.
    stuck: bool,
    /// The snapshots in the archive as last read, by key: one is read again only when its file is another.
    shelf: BTreeMap<String, Shelved>,
    /// How many bytes the archive may take instead of [`archive::MAX_BYTES`].
    #[cfg(test)]
    max_bytes: Option<u64>,
    /// The terminals being restored, by key. No holder answers for them yet, so whoever asks says which they are: they are
    /// offered still, and not deleted.
    pub starting: HashMap<String, Start>,
    #[cfg(test)]
    reads: usize,
}

/// How many terminals that are not alive there are: those put away to be taken up again (`parked`), and all others.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Tally {
    pub parked: usize,
    pub ended: usize,
}

/// What came of [`Index::delete`].
#[derive(Default, Debug, PartialEq)]
pub struct Deleted {
    /// How many were deleted.
    pub n: usize,
    /// Those that were not.
    pub left: Vec<Left>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Left {
    pub key: String,
    pub why: &'static str,
}

/// Why a record was not deleted ([`Left::why`]).
pub mod why {
    pub const ALIVE: &str = "alive";
    /// [`Start::UnderWay`](super::Start::UnderWay).
    pub const RESTORING: &str = "restoring";
    /// [`Start::MayCome`](super::Start::MayCome).
    pub const MAY_COME: &str = "may come";
    pub const NOT_FOUND: &str = "not found";
    /// It could not be read or deleted, or has changed meanwhile.
    pub const FAILED: &str = "failed";
}

/// How far a terminal being restored is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Start {
    UnderWay,
    /// It failed, and the window may come all the same. The user can clear it: that does not harm it.
    MayCome,
}

/// A file of the archive as last read.
struct Shelved {
    stamp: Stamp,
    got: Loaded,
}

struct File {
    stamp: Stamp,
    /// Whether any later change gives it another stamp.
    settled: bool,
    got: Loaded,
}

/// What changes with a file: its time, size and inode (0 on Windows).
type Stamp = (Option<SystemTime>, u64, u64);

fn stamp(m: &std::fs::Metadata) -> Stamp {
    #[cfg(unix)]
    let ino = std::os::unix::fs::MetadataExt::ino(m);
    #[cfg(not(unix))]
    let ino = 0;
    (m.modified().ok(), m.len(), ino)
}

/// Whether a change after `now` has another time than `changed`.
fn settled(changed: Option<SystemTime>, now: SystemTime) -> bool {
    changed.is_some_and(|t| now.duration_since(t).is_ok_and(|age| age > TICK))
}

impl Index {
    /// The terminals to offer to be restored, oldest `started` first: those cut off in the last 30 days and not cleared, the 50
    /// newest. Not those in `live`, nor one whose holder is [`held`](saved::held) (`boot` as there).
    pub fn restorable(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> Vec<Snapshot> {
        self.listed(term_dir, live, boot, now).0
    }

    /// [`Index::restorable`], and how many are not alive, from the same look.
    pub fn listed(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> (Vec<Snapshot>, Tally) {
        if self.tidy(term_dir, live, boot) && !HISTORY {
            self.prune(term_dir, live, boot, now);
        }
        let dead = self.not_alive(term_dir, live, boot);
        let parked = dead.iter().filter(|s| s.end.as_ref().is_some_and(|e| e.how == "parked")).count();
        let tally = Tally { parked, ended: dead.len() - parked };
        let mut out = offered_of(dead, now);
        out.sort_by(|a, b| (a.started, &a.key).cmp(&(b.started, &b.key)));
        (out, tally)
    }

    /// All terminals that are not alive, the last to end first; those in the archive too, [`archived`](Snapshot::archived).
    pub fn ended(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<Snapshot> {
        self.tidy(term_dir, live, boot);
        let mut out: Vec<Snapshot> = self.not_alive(term_dir, live, boot).into_iter().cloned().collect();
        self.read_shelf(term_dir);
        // One that has its snapshot in `saved/` as well was taken out, or not yet all put in: that snapshot counts.
        let shelved = self.shelf.iter().filter(|(k, _)| !self.files.contains_key(*k) && !live.contains(*k));
        out.extend(shelved.filter_map(|(_, f)| match &f.got {
            Loaded::Snap(s) => Some((**s).clone()),
            _ => None,
        }));
        out.sort_by(|a, b| (ended_at(b), &b.key).cmp(&(ended_at(a), &a.key)));
        out
    }

    /// Brings `shelf` up to date with the archive. Left as it was when the archive cannot be looked at.
    fn read_shelf(&mut self, term_dir: &Path) {
        let Ok(all) = archive::list(term_dir) else { return };
        let there: HashSet<&str> = all.iter().map(|e| e.key.as_str()).collect();
        self.shelf.retain(|k, _| there.contains(k.as_str()));
        for e in &all {
            let stamp = (e.modified, e.size, e.ino);
            let known = |f: &Shelved| f.stamp == stamp && f.got != Loaded::Unreadable;
            if !self.shelf.get(&e.key).is_some_and(known) {
                self.shelf.insert(e.key.clone(), Shelved { stamp, got: archive::head(term_dir, &e.key) });
            }
        }
    }

    /// Never offers the terminals `keys` again; for none all that could be restored, or the next would be offered in place of
    /// the 50. How many that were. Only those that could still be restored: the keys may be from a while ago. They stay in the
    /// history. Where none is kept they are deleted, and for no keys only those that are offered now.
    pub fn clear(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64, keys: &[String]) -> usize {
        self.clear_with(term_dir, live, boot, now, keys, HISTORY)
    }

    fn clear_with(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64, keys: &[String], keep: bool) -> usize {
        if !self.tidy(term_dir, live, boot) {
            return 0;
        }
        let mut go = match keys {
            [] if !keep => self.offered(term_dir, live, boot, now),
            _ => {
                let dead = self.not_alive(term_dir, live, boot).into_iter();
                dead.filter(|s| s.restorable() && (keys.is_empty() || keys.contains(&s.key))).cloned().collect()
            }
        };
        go.retain(|s| self.starting.get(&s.key) != Some(&Start::UnderWay));
        let done = |s: &&Snapshot| if keep { self.mark_cleared(term_dir, s) } else { self.remove(term_dir, s) };
        go.iter().filter(done).count()
    }

    /// Offers the terminals `keys` again, that were cleared: a clean undone (term-clean spec §6). Only those not alive nor being
    /// restored. The keys of those it did.
    pub fn unclear(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, keys: &[String]) -> Vec<String> {
        if keys.is_empty() || !self.tidy(term_dir, live, boot) {
            return Vec::new();
        }
        let back: Vec<Snapshot> = self
            .not_alive(term_dir, live, boot)
            .into_iter()
            .filter(|s| s.cleared && keys.contains(&s.key) && !self.starting.contains_key(&s.key))
            .cloned()
            .collect();
        let mut done = Vec::new();
        for s in back {
            self.look_again_at(&s.key);
            if saved::mark_uncleared(term_dir, &s) {
                done.push(s.key);
            }
        }
        done
    }

    /// Deletes the records `keys`, snapshots and timelines. A timeline is also deleted when its snapshot is gone. Not those of
    /// terminals that are alive or being restored, nor one whose snapshot cannot be read now.
    pub fn delete(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, keys: &[String]) -> Deleted {
        let mut done = Deleted::default();
        if keys.is_empty() {
            return done;
        }
        let known = self.tidy(term_dir, live, boot);
        for key in keys.iter().collect::<BTreeSet<_>>() {
            let gone = if known { self.delete_one(term_dir, live, boot, key) } else { Err(why::FAILED) };
            match gone {
                Ok(()) => done.n += 1,
                Err(why) => done.left.push(Left { key: key.clone(), why }),
            }
        }
        done
    }

    /// The error is one of [`why`].
    fn delete_one(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, key: &str) -> Result<(), &'static str> {
        if live.contains(key) {
            return Err(why::ALIVE);
        }
        match self.starting.get(key) {
            Some(Start::UnderWay) => return Err(why::RESTORING),
            Some(Start::MayCome) => return Err(why::MAY_COME),
            None => {}
        }
        let snap = match self.files.get(key).map(|f| &f.got) {
            Some(Loaded::Snap(s)) if saved::held(term_dir, s, boot) => return Err(why::ALIVE),
            Some(Loaded::Snap(s)) => Some(s.clone()),
            Some(Loaded::Unreadable) => return Err(why::FAILED),
            Some(Loaded::Bad | Loaded::Missing) | None => None,
        };
        match snap {
            Some(s) => self.remove(term_dir, &s).then_some(()).ok_or(why::FAILED),
            None => {
                self.shelf.remove(key);
                match (hist::remove(term_dir, key), archive::remove(term_dir, key)) {
                    (Ok(line), Ok(packed)) if line || packed => Ok(()),
                    (Ok(_), Ok(_)) => Err(why::NOT_FOUND),
                    _ => Err(why::FAILED),
                }
            }
        }
    }

    /// Brings `files` up to date and cleans up: the oldest past [`MAX_RECORDS`] go into the archive, and the oldest there past
    /// what it may take are deleted; files that are no snapshots and timelines that were never begun are deleted. False when `files` are only what is remembered: nothing may be deleted or changed for that.
    fn tidy(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> bool {
        let again = self.looked.is_none_or(|t| t.elapsed() >= AGAIN);
        if !self.refresh(term_dir, again) {
            return false;
        }
        let in_use = |k: &str| live.contains(k) || self.starting.contains_key(k);
        if again {
            hist::sweep(term_dir, |k| in_use(k) || self.files.contains_key(k));
            self.looked = Some(Instant::now());
        }
        let bad = self.files.iter().filter(|(k, f)| f.got == Loaded::Bad && !in_use(k));
        for (key, stamp) in bad.map(|(k, f)| (k.clone(), f.stamp)).collect::<Vec<_>>() {
            // Perhaps it has been written again since: then it is one like any other.
            self.read(term_dir, &key, stamp, SystemTime::now());
            if self.files.get(&key).is_some_and(|f| f.got == Loaded::Bad) {
                self.look_again_at(&key);
                saved::remove(term_dir, &key);
            }
        }
        let mut moved = 0;
        if self.files.len() > MAX_RECORDS && (again || !self.stuck) {
            let all;
            (moved, all) = self.archive_past(term_dir, live, boot, MAX_RECORDS);
            self.stuck = !all;
        }
        if moved > 0 || again {
            let _ = archive::trim(term_dir, self.max_bytes());
        }
        true
    }

    fn max_bytes(&self) -> u64 {
        #[cfg(test)]
        if let Some(max) = self.max_bytes {
            return max;
        }
        archive::MAX_BYTES
    }

    /// Moves the records of terminals neither alive nor being restored into the archive, but for the `max` newest, the oldest
    /// first and [`MAX_PASS`] at most. How many went, and whether all that were tried did.
    fn archive_past(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, max: usize) -> (usize, bool) {
        let dead = self.not_alive(term_dir, live, boot).into_iter().filter(|s| !self.starting.contains_key(&s.key));
        let past: Vec<&Snapshot> = dead.skip(max).collect();
        let go: Vec<Snapshot> = past.into_iter().rev().take(MAX_PASS).cloned().collect();
        let moved = go.iter().filter(|s| self.archive(term_dir, s)).count();
        (moved, moved == go.len())
    }

    /// Moves the record `s` into the archive, unless a holder has written another snapshot meanwhile; whether it did. Nothing is
    /// deleted unless it is in the archive.
    fn archive(&mut self, term_dir: &Path, s: &Snapshot) -> bool {
        let mut as_it_was = false;
        let done = saved::if_unchanged(term_dir, s, || {
            archive::put(term_dir, s).inspect_err(|_| as_it_was = true)?;
            // Then the snapshot, which stays when this fails: the archive then has it twice, and the snapshot counts.
            hist::remove(term_dir, &s.key).inspect_err(|_| as_it_was = true)?;
            std::fs::remove_file(saved::path(term_dir, &s.key))
        });
        if !as_it_was {
            self.look_again_at(&s.key);
        }
        done
    }

    /// Where no history is kept only what is offered stays.
    fn prune(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) {
        self.remove_past(term_dir, live, boot, MAX_OFFERED, |s| now.saturating_sub(s.saved) <= MAX_AGE);
    }

    /// Deletes the records of terminals neither alive nor being restored, but for the `max` newest of those that `keep` takes.
    /// Whether all of them went.
    fn remove_past(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, max: usize, keep: impl Fn(&Snapshot) -> bool) -> bool {
        let dead = self.not_alive(term_dir, live, boot).into_iter().filter(|s| !self.starting.contains_key(&s.key));
        let (kept, mut go): (Vec<&Snapshot>, Vec<&Snapshot>) = dead.partition(|s| keep(s));
        go.extend(kept.into_iter().skip(max));
        let go: Vec<Snapshot> = go.into_iter().cloned().collect();
        go.iter().filter(|s| !self.remove(term_dir, s)).count() == 0
    }

    /// What [`Index::restorable`] gives, the last to end first.
    fn offered(&self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> Vec<Snapshot> {
        offered_of(self.not_alive(term_dir, live, boot), now)
    }

    /// The snapshots of terminals that are neither in `live` nor held, the last to end first.
    fn not_alive(&self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<&Snapshot> {
        let snaps = self.files.values().filter_map(|f| match &f.got {
            Loaded::Snap(s) => Some(&**s),
            _ => None,
        });
        let mut out: Vec<&Snapshot> = snaps.filter(|s| !live.contains(&s.key) && !saved::held(term_dir, s, boot)).collect();
        out.sort_by(|a, b| (ended_at(b), &b.key).cmp(&(ended_at(a), &a.key)));
        out
    }

    fn mark_cleared(&mut self, term_dir: &Path, s: &Snapshot) -> bool {
        self.look_again_at(&s.key);
        saved::mark_cleared(term_dir, s)
    }

    /// Deletes the record `s` and its timeline, unless a holder has written another snapshot meanwhile; whether it did.
    fn remove(&mut self, term_dir: &Path, s: &Snapshot) -> bool {
        let mut as_it_was = false;
        let done = saved::if_unchanged(term_dir, s, || {
            // First, and the snapshot stays when this fails: without it nobody would find the timeline again. An archive it may
            // have as well is that of the same record.
            archive::remove(term_dir, &s.key).inspect_err(|_| as_it_was = true)?;
            hist::remove(term_dir, &s.key).inspect_err(|_| as_it_was = true)?;
            std::fs::remove_file(saved::path(term_dir, &s.key))
        });
        if !as_it_was {
            self.look_again_at(&s.key);
        }
        done
    }

    /// The snapshot of `key` changes, or has. It is read again the next time.
    fn look_again_at(&mut self, key: &str) {
        self.files.remove(key);
        self.settled = None;
    }

    /// Brings `files` up to date; with `again` even if the directory has not changed. False when that could not be done: they
    /// are then as they were, as far as they could not be looked at.
    fn refresh(&mut self, term_dir: &Path, again: bool) -> bool {
        let now = SystemTime::now();
        let dir = saved::dir(term_dir);
        let changed = std::fs::metadata(&dir).and_then(|m| m.modified()).ok();
        if !again && changed.is_some() && changed == self.settled {
            // Why one could not be read does not show in the directory.
            let retry = self.files.iter().filter(|(_, f)| f.got == Loaded::Unreadable);
            for (key, stamp) in retry.map(|(k, f)| (k.clone(), f.stamp)).collect::<Vec<_>>() {
                self.read(term_dir, &key, stamp, now);
            }
            return true;
        }
        self.settled = None;
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) => {
                let none = e.kind() == std::io::ErrorKind::NotFound;
                if none {
                    self.files.clear();
                }
                return none;
            }
        };
        let (mut there, mut whole) = (HashSet::new(), true);
        for e in entries {
            let Ok(e) = e else {
                whole = false;
                continue;
            };
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                // A write in progress; one left over for an hour is dead.
                let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
                if old.is_some_and(|a| a.as_secs() > 3600) {
                    let _ = std::fs::remove_file(e.path());
                }
                continue;
            }
            let Some(key) = name.strip_suffix(".json").filter(|k| saved::key_ok(k)) else {
                let _ = std::fs::remove_file(e.path());
                continue;
            };
            let stamp = match e.metadata() {
                Ok(m) => stamp(&m),
                Err(e) => {
                    whole &= e.kind() == std::io::ErrorKind::NotFound;
                    continue;
                }
            };
            let known = |f: &File| f.settled && f.stamp == stamp && f.got != Loaded::Unreadable;
            if !self.files.get(key).is_some_and(known) {
                self.read(term_dir, key, stamp, now);
            }
            there.insert(key.to_string());
        }
        if whole {
            self.files.retain(|k, _| there.contains(k));
            self.settled = changed.filter(|_| settled(changed, now));
        }
        whole
    }

    /// Reads the snapshot of `key`, which had `stamp` just before, at `now`.
    fn read(&mut self, term_dir: &Path, key: &str, stamp: Stamp, now: SystemTime) {
        #[cfg(test)]
        {
            self.reads += 1;
        }
        match saved::load(term_dir, key) {
            Loaded::Missing => self.files.remove(key),
            got => self.files.insert(key.into(), File { stamp, settled: settled(stamp.0, now), got }),
        };
    }
}

/// When `s` ended; of one that could not say, the last that is known of it.
fn ended_at(s: &Snapshot) -> u64 {
    s.end.as_ref().map_or(s.saved, |e| e.at)
}

/// Of `dead` ([`Index::not_alive`]), those to offer to be restored at `now`, the last to end first.
fn offered_of(dead: Vec<&Snapshot>, now: u64) -> Vec<Snapshot> {
    let dead = dead.into_iter();
    dead.filter(|s| s.restorable() && now.saturating_sub(s.saved) <= MAX_AGE).take(MAX_OFFERED).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::super::saved::End;
    use super::*;
    use std::time::SystemTime;

    const DAY: u64 = 86_400;
    const NOW: u64 = 100 * DAY;

    fn k(n: u64) -> String {
        format!("{n:016x}")
    }

    /// One cut off at `saved`.
    fn cut(n: u64, saved: u64) -> Snapshot {
        Snapshot { v: 1, key: k(n), name: "t".into(), started: n, saved, ..Default::default() }
    }

    fn ended(how: &str, n: u64, at: u64) -> Snapshot {
        Snapshot { end: Some(End { how: how.into(), at, ..Default::default() }), ..cut(n, at) }
    }

    /// Written as it is: `saved::write` waits for the disk, which takes long for thousands.
    fn put(d: &Path, s: &Snapshot) {
        std::fs::create_dir_all(d.join("saved")).unwrap();
        std::fs::write(saved::path(d, &s.key), serde_json::to_vec(s).unwrap()).unwrap();
    }

    fn timeline(d: &Path, n: u64, text: &str) -> std::path::PathBuf {
        std::fs::create_dir_all(d.join("hist")).unwrap();
        let p = hist::path(d, &k(n));
        std::fs::write(&p, text).unwrap();
        p
    }

    fn plates(d: &Path) -> usize {
        std::fs::read_dir(d.join("saved")).unwrap().count()
    }

    fn started(v: &[Snapshot]) -> Vec<u64> {
        v.iter().map(|s| s.started).collect()
    }

    /// What is offered, and all that are not alive, when none is.
    fn both(i: &mut Index, d: &Path) -> (Vec<u64>, Vec<u64>) {
        (started(&i.restorable(d, &HashSet::new(), None, NOW)), started(&i.ended(d, &HashSet::new(), None)))
    }

    fn set_time(p: &Path, t: SystemTime) {
        std::fs::File::options().read(true).write(p.is_file()).open(p).unwrap().set_modified(t).unwrap();
    }

    fn ago(secs: u64) -> SystemTime {
        SystemTime::now() - Duration::from_secs(secs)
    }

    /// `saved/` and all in it were last changed an hour ago.
    #[cfg(unix)]
    fn age(d: &Path) {
        for e in std::fs::read_dir(d.join("saved")).unwrap() {
            set_time(&e.unwrap().path(), ago(3600));
        }
        set_time(&d.join("saved"), ago(3600));
    }

    #[test]
    fn tally_counts_parked_and_the_rest() {
        let d = tempfile::tempdir().unwrap();
        for s in [
            ended("parked", 1, NOW - 10),
            ended("parked", 2, NOW - 20),
            ended("ended", 3, NOW - 30),
            ended("exited", 4, NOW - 40),
            cut(5, NOW - 50),
            ended("parked", 6, NOW - 5),
        ] {
            put(d.path(), &s);
        }
        let live: HashSet<String> = [k(6)].into();
        let mut i = Index::default();
        let (offered, tally) = i.listed(d.path(), &live, None, NOW);
        assert_eq!(tally, Tally { parked: 2, ended: 3 });
        assert_eq!(offered, i.restorable(d.path(), &live, None, NOW));
        assert_eq!(started(&offered), [5]);
    }

    #[test]
    fn one_the_user_ended_is_history_and_never_offered() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &ended("exited", 1, NOW - 10));
        put(d.path(), &ended("ended", 2, NOW - 50));
        put(d.path(), &ended("signal", 3, NOW - 40));
        put(d.path(), &cut(4, NOW - 30));
        // Of a later version.
        put(d.path(), &ended("parked", 5, NOW - 20));
        assert_eq!(both(&mut Index::default(), d.path()), (vec![3, 4], vec![1, 5, 4, 3, 2]));
        assert_eq!(plates(d.path()), 5);
    }

    #[cfg(unix)]
    #[test]
    fn the_newest_50_are_offered_and_all_stay() {
        let d = tempfile::tempdir().unwrap();
        for n in 1..=60 {
            put(d.path(), &cut(n, NOW - 100 + n));
        }
        let (offered, all) = both(&mut Index::default(), d.path());
        assert_eq!(offered, (11..=60).collect::<Vec<_>>());
        assert_eq!((all.len(), plates(d.path())), (60, 60));
        // Those the user ended take no place of them.
        for n in 61..=120 {
            put(d.path(), &ended("exited", n, NOW - 1));
        }
        assert_eq!(both(&mut Index::default(), d.path()).0, offered);
    }

    #[cfg(unix)]
    #[test]
    fn one_of_31_days_ago_is_not_offered_and_stays() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &cut(1, NOW - 31 * DAY));
        put(d.path(), &ended("signal", 2, NOW - 31 * DAY));
        put(d.path(), &cut(3, NOW - 29 * DAY));
        assert_eq!(both(&mut Index::default(), d.path()), (vec![3], vec![3, 2, 1]));
        assert_eq!(plates(d.path()), 3);
    }

    /// With the same times the order is the same again: a list that differs is sent again.
    #[test]
    fn equal_times_have_one_order() {
        let d = tempfile::tempdir().unwrap();
        for n in (1..=60).rev() {
            put(d.path(), &Snapshot { started: 7, ..cut(n, NOW) });
        }
        let keys = |i: &mut Index| i.restorable(d.path(), &HashSet::new(), None, NOW).into_iter().map(|s| s.key).collect::<Vec<_>>();
        let want: Vec<String> = (11..=60).map(k).collect();
        assert_eq!((keys(&mut Index::default()), keys(&mut Index::default())), (want.clone(), want));
    }

    /// A holder of this process's pid with its socket bound under `term`, so `held` sees it alive.
    #[cfg(unix)]
    fn holder_socket(term: &Path) -> std::os::unix::net::UnixListener {
        let sock = crate::pty::local::socket_path(term, std::process::id()).unwrap();
        std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
        std::os::unix::net::UnixListener::bind(sock).unwrap()
    }

    #[cfg(unix)]
    fn short_dir() -> tempfile::TempDir {
        tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap()
    }

    #[cfg(unix)]
    fn lock_out(p: &Path, mode: u32) {
        std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    fn is_root() -> bool {
        let root = unsafe { libc::geteuid() } == 0;
        if root {
            eprintln!("note: root reads any file; the test is skipped");
        }
        root
    }

    #[cfg(unix)]
    #[test]
    fn past_5000_the_oldest_go_into_the_archive_with_their_timelines() {
        if is_root() {
            return;
        }
        let d = short_dir();
        let _l = holder_socket(d.path());
        let dead = MAX_RECORDS as u64 + 3;
        for n in 1..=dead {
            put(d.path(), &if n % 2 == 0 { cut(n, 1000 + n) } else { ended("exited", n, 1000 + n) });
        }
        // Older than all of them: one alive, one whose holder is too busy to answer, one that cannot be read now, and two being
        // restored.
        let [live, busy, locked, starts, late] = [1, 2, 3, 4, 5].map(|n| dead + n);
        put(d.path(), &cut(live, 1));
        put(d.path(), &Snapshot { pid: Some(std::process::id()), ..cut(busy, 2) });
        put(d.path(), &cut(locked, 3));
        put(d.path(), &cut(starts, 4));
        put(d.path(), &cut(late, 5));
        lock_out(&saved::path(d.path(), &k(locked)), 0);
        let seen = [1, 2, 3, 4, live, busy, locked, starts, late];
        let lines: Vec<_> = seen.iter().map(|n| timeline(d.path(), *n, "{}\n")).collect();
        let mut i = Index { starting: [(k(starts), Start::UnderWay), (k(late), Start::MayCome)].into(), ..Default::default() };
        assert_eq!(i.restorable(d.path(), &[k(live)].into(), Some(1), 10_000).len(), 50);
        let there = |n: u64| saved::path(d.path(), &k(n)).exists();
        assert_eq!(seen.map(|n| !there(n)), [true, true, true, false, false, false, false, false, false]);
        assert_eq!(lines.iter().map(|p| p.exists()).collect::<Vec<_>>(), seen.map(there));
        assert_eq!(seen.map(|n| archive::has(d.path(), &k(n))), seen.map(|n| !there(n)));
        let (snap, line) = archive::read(d.path(), &k(1)).unwrap();
        assert_eq!((snap.started, snap.archived, line), (1, true, b"{}\n".to_vec()));
        let all = i.ended(d.path(), &[k(live)].into(), Some(1));
        assert_eq!((all.len(), all[0].started, all[MAX_RECORDS - 1].started), (MAX_RECORDS + 5, dead, 4));
        let shelved: Vec<(u64, bool)> = all[MAX_RECORDS..MAX_RECORDS + 3].iter().map(|s| (s.started, s.archived)).collect();
        assert_eq!(shelved, [(3, true), (2, true), (1, true)]);
        assert_eq!(all.iter().filter(|s| s.archived).count(), 3);
        assert_eq!(plates(d.path()), MAX_RECORDS + 5);
    }

    /// Nothing is deleted that is not in the archive.
    #[test]
    fn past_5000_none_goes_when_the_archive_cannot_be_written() {
        let d = tempfile::tempdir().unwrap();
        let dead = MAX_RECORDS as u64 + 3;
        for n in 1..=dead {
            put(d.path(), &ended("exited", n, 1000 + n));
        }
        let lines: Vec<_> = [1, 2, 3].iter().map(|n| timeline(d.path(), *n, "{}\n")).collect();
        std::fs::write(archive::dir(d.path()), b"in the way").unwrap();
        let mut i = Index::default();
        let all = i.ended(d.path(), &HashSet::new(), None);
        assert_eq!((all.len(), plates(d.path())), (dead as usize, dead as usize));
        assert!(lines.iter().all(|p| p.exists()));
        std::fs::remove_file(archive::dir(d.path())).unwrap();
        i.looked = None;
        assert_eq!(i.ended(d.path(), &HashSet::new(), None).len(), dead as usize);
        assert_eq!((plates(d.path()), lines.iter().any(|p| p.exists())), (MAX_RECORDS, false));
    }

    /// So many are packed at one look at most; the others at the next ones.
    #[test]
    fn past_5000_they_go_50_at_a_look() {
        let d = tempfile::tempdir().unwrap();
        let dead = MAX_RECORDS as u64 + 120;
        for n in 1..=dead {
            put(d.path(), &ended("exited", n, 1000 + n));
        }
        let mut i = Index::default();
        let mut left = Vec::new();
        for _ in 0..4 {
            i.restorable(d.path(), &HashSet::new(), None, NOW);
            left.push(plates(d.path()));
        }
        assert_eq!(left, [MAX_RECORDS + 70, MAX_RECORDS + 20, MAX_RECORDS, MAX_RECORDS]);
        // The oldest went.
        assert!((1..=120).all(|n| archive::has(d.path(), &k(n))) && !archive::has(d.path(), &k(121)));
        assert_eq!(i.ended(d.path(), &HashSet::new(), None).len(), dead as usize);
    }

    /// Past what the archive may take the first archived go, after a look that archived some.
    #[test]
    fn past_the_most_the_archive_loses_its_oldest() {
        let d = tempfile::tempdir().unwrap();
        let dead = MAX_RECORDS as u64 + 4;
        for n in 1..=dead {
            put(d.path(), &ended("exited", n, 1000 + n));
        }
        // Already archived, and long ago.
        archive::put(d.path(), &ended("exited", dead + 1, 1)).unwrap();
        set_time(&archive::path(d.path(), &k(dead + 1)), ago(86_400));
        let one = std::fs::metadata(archive::path(d.path(), &k(dead + 1))).unwrap().len();
        let mut i = Index { max_bytes: Some(4 * one + 20), ..Default::default() };
        i.restorable(d.path(), &HashSet::new(), None, NOW);
        let mut kept: Vec<String> = archive::list(d.path()).unwrap().into_iter().map(|e| e.key).collect();
        kept.sort();
        assert_eq!(kept, [1, 2, 3, 4].map(k));
    }

    /// One in the archive can be deleted; one that is in it and in `saved/` as well goes from both.
    #[test]
    fn delete_takes_it_from_the_archive() {
        let d = tempfile::tempdir().unwrap();
        archive::put(d.path(), &ended("exited", 1, NOW)).unwrap();
        put(d.path(), &ended("exited", 2, NOW));
        archive::put(d.path(), &ended("exited", 2, NOW)).unwrap();
        let mut i = Index::default();
        let all = i.ended(d.path(), &HashSet::new(), None);
        assert_eq!(all.iter().map(|s| (s.started, s.archived)).collect::<Vec<_>>(), [(2, false), (1, true)]);
        assert_eq!(i.delete(d.path(), &HashSet::new(), None, &[k(1), k(2), k(3)]), deleted(2, &[(3, why::NOT_FOUND)]));
        assert_eq!(archive::list(d.path()).unwrap(), []);
        assert!(i.ended(d.path(), &HashSet::new(), None).is_empty());
    }

    /// Without its snapshot nobody would find the timeline again. It is not tried at every look, and no other goes in its place.
    #[cfg(unix)]
    #[test]
    fn past_5000_one_whose_timeline_cannot_go_stays() {
        if is_root() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dead = MAX_RECORDS as u64 + 3;
        for n in 1..=dead {
            put(d.path(), &ended("exited", n, 1000 + n));
        }
        let told = timeline(d.path(), 1, "{}\n");
        lock_out(&d.path().join("hist"), 0o500);
        let mut i = Index::default();
        let all = |i: &mut Index| {
            let all = started(&i.ended(d.path(), &HashSet::new(), None));
            (all.len(), all[MAX_RECORDS - 1], all.last().copied())
        };
        // 2 and 3 have no timeline: they went into the archive. 1 is there too, but its snapshot stays and counts.
        let kept = (MAX_RECORDS + 3, 4, Some(1));
        assert_eq!((all(&mut i), all(&mut i)), (kept, kept));
        age(d.path());
        all(&mut i);
        let reads = i.reads;
        assert_eq!((all(&mut i), i.reads), (kept, reads));
        lock_out(&d.path().join("hist"), 0o700);
        assert_eq!(all(&mut i), kept);
        // As after 10 minutes.
        i.looked = None;
        all(&mut i);
        assert_eq!((all(&mut i).0, told.exists(), plates(d.path())), (MAX_RECORDS + 3, false, MAX_RECORDS));
        assert!(archive::read(d.path(), &k(1)).unwrap().1 == b"{}\n");
    }

    /// Another terminal has the pid by now.
    #[cfg(unix)]
    #[test]
    fn one_that_ended_is_not_held() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let me = Some(std::process::id());
        put(d.path(), &Snapshot { pid: me, ..ended("exited", 1, NOW) });
        put(d.path(), &Snapshot { pid: me, ..ended("signal", 2, NOW) });
        put(d.path(), &Snapshot { pid: me, ..cut(3, NOW) });
        assert_eq!(both(&mut Index::default(), d.path()), (vec![2], vec![2, 1]));
    }

    #[cfg(unix)]
    #[test]
    fn unchanged_files_are_not_read_again() {
        let d = tempfile::tempdir().unwrap();
        for n in 1..=5 {
            put(d.path(), &cut(n, NOW));
        }
        age(d.path());
        let mut i = Index::default();
        let reads = |i: &mut Index| {
            let before = i.reads;
            (started(&i.restorable(d.path(), &HashSet::new(), None, NOW)), i.reads - before)
        };
        assert_eq!(reads(&mut i), (vec![1, 2, 3, 4, 5], 5));
        assert_eq!(reads(&mut i), (vec![1, 2, 3, 4, 5], 0));
        // As a holder writes it.
        saved::write(d.path(), &ended("exited", 2, NOW)).unwrap();
        assert_eq!(reads(&mut i), (vec![1, 3, 4, 5], 1));
        age(d.path());
        reads(&mut i);
        assert_eq!(reads(&mut i), (vec![1, 3, 4, 5], 0));
        // As one of an older version does when it ends, and a new one.
        saved::remove(d.path(), &k(3));
        assert_eq!(reads(&mut i), (vec![1, 4, 5], 0));
        saved::write(d.path(), &cut(6, NOW)).unwrap();
        assert_eq!(reads(&mut i), (vec![1, 4, 5, 6], 1));
    }

    /// Neither the times nor the size nor the inode tell.
    #[cfg(unix)]
    #[test]
    fn a_change_in_the_same_tick_is_seen() {
        let d = tempfile::tempdir().unwrap();
        let tick = SystemTime::now();
        let write = |name: &str| {
            put(d.path(), &Snapshot { name: name.into(), ..cut(1, NOW) });
            set_time(&saved::path(d.path(), &k(1)), tick);
            set_time(&d.path().join("saved"), tick);
        };
        let mut i = Index::default();
        for name in ["a", "b", "c"] {
            write(name);
            assert_eq!(i.restorable(d.path(), &HashSet::new(), None, NOW)[0].name, name);
        }
    }

    /// By hand, say: the directory does not change with it.
    #[cfg(unix)]
    #[test]
    fn a_file_changed_in_place_is_seen_in_the_end() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &cut(1, NOW));
        age(d.path());
        let mut i = Index::default();
        assert_eq!(both(&mut i, d.path()).0, [1]);
        put(d.path(), &ended("exited", 1, NOW));
        i.looked = Instant::now().checked_sub(AGAIN);
        assert_eq!(both(&mut i, d.path()), (vec![], vec![1]));
    }

    /// It was no good while its terminal was alive, and has been written again since.
    #[cfg(unix)]
    #[test]
    fn a_bad_file_is_read_again_before_it_goes() {
        let d = tempfile::tempdir().unwrap();
        for n in [1, 2] {
            put(d.path(), &cut(n, NOW));
            std::fs::write(saved::path(d.path(), &k(n)), "{").unwrap();
        }
        age(d.path());
        let mut i = Index::default();
        assert!(i.ended(d.path(), &[k(1), k(2)].into(), None).is_empty());
        // In place: the directory does not tell.
        put(d.path(), &cut(1, NOW));
        both(&mut i, d.path());
        assert!(saved::read(d.path(), &k(1)).is_some() && !saved::path(d.path(), &k(2)).exists());
        assert_eq!(both(&mut i, d.path()), (vec![1], vec![1]));
    }

    #[cfg(unix)]
    #[test]
    fn one_that_cannot_be_read_stays_and_is_tried_again() {
        if is_root() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &cut(1, NOW));
        put(d.path(), &cut(2, NOW));
        let p = saved::path(d.path(), &k(1));
        lock_out(&p, 0);
        set_time(&d.path().join("saved"), ago(3600));
        let mut i = Index::default();
        assert_eq!(both(&mut i, d.path()), (vec![2], vec![2]));
        assert!(p.exists());
        lock_out(&p, 0o600);
        assert_eq!(both(&mut i, d.path()).0, [1, 2]);
        // For the moment nobody can look into the directory: what was there still is.
        let dir = d.path().join("saved");
        put(d.path(), &cut(3, NOW));
        lock_out(&dir, 0);
        let meanwhile = both(&mut i, d.path()).0;
        lock_out(&dir, 0o700);
        assert_eq!((meanwhile, both(&mut i, d.path()).0), (vec![1, 2], vec![1, 2, 3]));
    }

    /// Two cut off, two the user ended, one cut off too long ago to be offered, one alive, one whose holder is too busy to answer,
    /// and two being restored. All have a timeline.
    #[cfg(unix)]
    fn some_of_each(d: &Path) -> (Index, HashSet<String>) {
        for s in [
            cut(1, NOW),
            ended("signal", 2, NOW),
            ended("exited", 3, NOW),
            ended("ended", 4, NOW),
            cut(5, NOW - 31 * DAY),
            cut(LIVE, NOW),
            Snapshot { pid: Some(std::process::id()), ..cut(BUSY, NOW) },
            cut(STARTS, NOW),
            cut(LATE, NOW),
        ] {
            timeline(d, s.started, "{}\n");
            put(d, &s);
        }
        let starting = [(k(STARTS), Start::UnderWay), (k(LATE), Start::MayCome)].into();
        (Index { starting, ..Default::default() }, [k(LIVE)].into())
    }

    #[cfg(unix)]
    const LIVE: u64 = 6;
    #[cfg(unix)]
    const BUSY: u64 = 7;
    #[cfg(unix)]
    const STARTS: u64 = 8;
    #[cfg(unix)]
    const LATE: u64 = 9;

    /// Which of them have a snapshot, and which a timeline.
    #[cfg(unix)]
    fn left(d: &Path) -> (Vec<u64>, Vec<u64>) {
        let there = |p: fn(&Path, &str) -> std::path::PathBuf| (1..=9).filter(|n| p(d, &k(*n)).exists()).collect();
        (there(saved::path), there(hist::path))
    }

    #[cfg(unix)]
    fn all() -> (Vec<u64>, Vec<u64>) {
        ((1..=9).collect(), (1..=9).collect())
    }

    fn deleted(n: usize, left: &[(u64, &'static str)]) -> Deleted {
        Deleted { n, left: left.iter().map(|&(n, why)| Left { key: k(n), why }).collect() }
    }

    #[cfg(unix)]
    #[test]
    fn clearing_leaves_history() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let cleared = |d: &Path| (1..=9).filter(|n| saved::read(d, &k(*n)).unwrap().cleared).collect::<Vec<u64>>();
        let (mut i, live) = some_of_each(d.path());
        let history = started(&i.ended(d.path(), &live, None));
        assert_eq!(history.len(), 7);
        // All that could be restored, but what is being. One whose start failed is only offered again otherwise.
        assert_eq!(started(&i.restorable(d.path(), &live, None, NOW)), [1, 2, STARTS, LATE]);
        assert_eq!(i.clear(d.path(), &live, None, NOW, &[]), 4);
        assert_eq!(started(&i.restorable(d.path(), &live, None, NOW)), [STARTS]);
        assert_eq!((cleared(d.path()), left(d.path())), (vec![1, 2, 5, LATE], all()));
        assert_eq!(i.clear(d.path(), &live, None, NOW, &[]), 0);
        assert_eq!(started(&i.ended(d.path(), &live, None)), history);

        // With keys, whatever became of them since they were copied.
        let d = short_dir();
        let _l = holder_socket(d.path());
        let (mut i, live) = some_of_each(d.path());
        let keys: Vec<String> = (2..=99).map(k).chain(["../x".into()]).collect();
        assert_eq!(i.clear(d.path(), &live, None, NOW, &keys), 3);
        assert_eq!((cleared(d.path()), left(d.path())), (vec![2, 5, LATE], all()));
        assert_eq!(started(&i.ended(d.path(), &live, None)), history);
    }

    #[cfg(unix)]
    #[test]
    fn clearing_all_leaves_no_next_50_to_offer() {
        let d = short_dir();
        (1..=120).for_each(|n| put(d.path(), &cut(n, NOW - 200 + n)));
        let (mut i, live) = (Index::default(), HashSet::new());
        assert_eq!(i.restorable(d.path(), &live, None, NOW).len(), MAX_OFFERED);
        assert_eq!(i.clear(d.path(), &live, None, NOW, &[]), 120);
        assert_eq!((i.restorable(d.path(), &live, None, NOW).len(), i.ended(d.path(), &live, None).len()), (0, 120));
    }

    #[cfg(unix)]
    #[test]
    fn unclearing_puts_it_back() {
        let d = short_dir();
        (1..=3).for_each(|n| put(d.path(), &cut(n, NOW - 200 + n)));
        put(d.path(), &ended("ended", 4, NOW - 10));
        let (mut i, mut live) = (Index::default(), HashSet::new());
        assert_eq!(i.clear(d.path(), &live, None, NOW, &[k(1), k(2)]), 2);
        assert_eq!(started(&i.restorable(d.path(), &live, None, NOW)), [3]);
        // One alive, one never cleared, one that is no record: left alone.
        live.insert(k(2));
        let back = i.unclear(d.path(), &live, None, &[k(1), k(2), k(3), k(4), k(9)]);
        assert_eq!(back, [k(1)]);
        live.clear();
        assert_eq!(started(&i.restorable(d.path(), &live, None, NOW)), [1, 3]);
        assert!(saved::read(d.path(), &k(2)).unwrap().cleared);
        assert_eq!(i.unclear(d.path(), &live, None, &[]), Vec::<String>::new());
    }

    #[cfg(unix)]
    #[test]
    fn only_a_named_record_is_deleted_and_never_one_in_use() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let (mut i, live) = some_of_each(d.path());
        assert_eq!((i.delete(d.path(), &live, None, &[]), left(d.path())), (Deleted::default(), all()));
        let keys = [1, 1, 3, LIVE, BUSY, STARTS, LATE, 99].map(k);
        let rest = vec![2, 4, 5, LIVE, BUSY, STARTS, LATE];
        let kept = [(LIVE, why::ALIVE), (BUSY, why::ALIVE), (STARTS, why::RESTORING), (LATE, why::MAY_COME), (99, why::NOT_FOUND)];
        assert_eq!((i.delete(d.path(), &live, None, &keys), left(d.path())), (deleted(2, &kept), (rest.clone(), rest)));
        let odd = Deleted { n: 0, left: vec![Left { key: "../x".into(), why: why::NOT_FOUND }] };
        assert_eq!(i.delete(d.path(), &live, None, &["../x".into()]), odd);
        // One whose snapshot is gone or no good still has its timeline.
        saved::remove(d.path(), &k(2));
        std::fs::write(saved::path(d.path(), &k(4)), "{").unwrap();
        saved::remove(d.path(), &k(LIVE));
        saved::remove(d.path(), &k(STARTS));
        assert_eq!(i.delete(d.path(), &live, None, &[2, 4, LIVE, STARTS].map(k)), deleted(2, &[(LIVE, why::ALIVE), (STARTS, why::RESTORING)]));
        assert_eq!(left(d.path()), (vec![5, BUSY, LATE], vec![5, LIVE, BUSY, STARTS, LATE]));
    }

    #[cfg(unix)]
    #[test]
    fn one_whose_timeline_cannot_go_is_not_deleted() {
        if is_root() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &cut(1, NOW));
        // Of 2 there is only the timeline.
        let lines = [1, 2].map(|n| timeline(d.path(), n, "{}\n"));
        lock_out(&d.path().join("hist"), 0o500);
        let mut i = Index::default();
        let keys = [1, 2, 3].map(k);
        let done = i.delete(d.path(), &HashSet::new(), None, &keys);
        let all = started(&i.ended(d.path(), &HashSet::new(), None));
        lock_out(&d.path().join("hist"), 0o700);
        assert_eq!(done, deleted(0, &[(1, why::FAILED), (2, why::FAILED), (3, why::NOT_FOUND)]));
        assert!(all == [1] && lines.iter().all(|p| p.exists()) && plates(d.path()) == 1);
        assert_eq!(i.delete(d.path(), &HashSet::new(), None, &keys), deleted(2, &[(3, why::NOT_FOUND)]));
        assert!(!lines.iter().any(|p| p.exists()) && plates(d.path()) == 0);
    }

    /// The snapshot was no good when it was last looked at, and its holder, which does not answer, has written it again.
    #[cfg(unix)]
    #[test]
    fn one_that_turns_out_good_keeps_its_timeline() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let told = timeline(d.path(), 1, "{}\n");
        put(d.path(), &cut(1, NOW));
        std::fs::write(saved::path(d.path(), &k(1)), "{").unwrap();
        age(d.path());
        let mut i = Index::default();
        assert!(i.ended(d.path(), &[k(1)].into(), None).is_empty());
        // In place: the directory does not tell.
        put(d.path(), &Snapshot { pid: Some(std::process::id()), ..cut(1, NOW) });
        assert_eq!(i.delete(d.path(), &HashSet::new(), None, &[k(1)]), deleted(0, &[(1, why::ALIVE)]));
        assert!(told.exists() && saved::read(d.path(), &k(1)).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn what_cannot_be_looked_at_is_neither_cleared_nor_deleted() {
        if is_root() {
            return;
        }
        let d = short_dir();
        let (mut i, live) = some_of_each(d.path());
        i.ended(d.path(), &live, None);
        let (dir, locked) = (d.path().join("saved"), saved::path(d.path(), &k(3)));
        lock_out(&locked, 0);
        assert_eq!(i.delete(d.path(), &live, None, &[k(3)]), deleted(0, &[(3, why::FAILED)]));
        lock_out(&locked, 0o600);
        // It can be written and not listed.
        std::fs::write(dir.join(".new"), "").unwrap();
        lock_out(&dir, 0o300);
        let done = (i.clear(d.path(), &live, None, NOW, &[]), i.clear(d.path(), &live, None, NOW, &[k(1)]), i.delete(d.path(), &live, None, &[k(1), k(3)]));
        lock_out(&dir, 0o700);
        assert_eq!((done, left(d.path())), ((0, 0, deleted(0, &[(1, why::FAILED), (3, why::FAILED)])), all()));
        assert!(!saved::read(d.path(), &k(1)).unwrap().cleared);
    }

    /// As on Windows, which has no history to leave it in.
    #[cfg(unix)]
    #[test]
    fn without_a_history_clearing_deletes() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let (mut i, live) = some_of_each(d.path());
        assert_eq!(i.clear_with(d.path(), &live, None, NOW, &[], false), 3);
        let rest = vec![3, 4, 5, LIVE, BUSY, STARTS];
        assert_eq!(left(d.path()), (rest.clone(), rest));
    }

    /// The same: 30 days, and the 50 newest.
    #[cfg(unix)]
    #[test]
    fn without_a_history_the_old_ones_go() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        for n in 1..=55 {
            put(d.path(), &cut(n, NOW - 100 + n));
        }
        let [live, busy, starts, old] = [56, 57, 58, 59];
        for n in [live, busy, starts, old] {
            put(d.path(), &Snapshot { pid: (n == busy).then(std::process::id), ..cut(n, NOW - 31 * DAY) });
        }
        let mut i = Index { starting: [(k(starts), Start::UnderWay)].into(), ..Default::default() };
        i.restorable(d.path(), &[k(live)].into(), None, NOW);
        i.prune(d.path(), &[k(live)].into(), None, NOW);
        let there: Vec<u64> = (1..=59).filter(|n| saved::path(d.path(), &k(*n)).exists()).collect();
        assert_eq!(there, (6..=58).collect::<Vec<_>>());
    }

    #[test]
    fn a_timeline_nothing_was_written_in_goes_after_a_day() {
        let d = tempfile::tempdir().unwrap();
        let of = |n: u64, text: &str, age: u64| {
            let p = timeline(d.path(), n, text);
            set_time(&p, ago(age));
            p
        };
        let left_over = of(1, "", DAY + 60);
        let last = d.path().join("hist/.last");
        std::fs::write(&last, "").unwrap();
        set_time(&last, ago(2 * DAY));
        put(d.path(), &ended("exited", 4, NOW));
        let stay = [of(2, "", DAY - 60), of(3, "{}\n", 2 * DAY), of(4, "", 2 * DAY), of(5, "", 2 * DAY), last];
        Index::default().restorable(d.path(), &[k(5)].into(), None, NOW);
        assert!(!left_over.exists());
        assert!(stay.iter().all(|p| p.exists()), "{stay:?}");
    }
}
