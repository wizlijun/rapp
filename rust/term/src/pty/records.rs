//! The records of the terminals that are not alive: the snapshots in `saved/` (how each ended, if it could still say), kept in
//! memory. A list of what can be restored is asked for every two seconds, and there can be thousands of them.

use super::hist;
use super::saved::{self, Loaded, Snapshot};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

/// Only those cut off within this many seconds are offered to be restored, and only so many: a list is one line, and the
/// live terminals must have room in it.
const MAX_AGE: u64 = 30 * 86_400;
const MAX_OFFERED: usize = 50;
/// How many records stay; past that the oldest go.
const MAX_RECORDS: usize = 5000;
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
    #[cfg(test)]
    reads: usize,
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
    /// The terminals to offer to be restored, oldest `started` first: those cut off in the last 30 days, the 50 newest. Not
    /// those in `live`, nor one whose holder is [`held`](saved::held) (`boot` as there).
    pub fn restorable(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64) -> Vec<Snapshot> {
        let dead = self.dead(term_dir, live, boot).into_iter();
        let offered = dead.filter(|s| s.restorable() && now.saturating_sub(s.saved) <= MAX_AGE);
        let mut out: Vec<Snapshot> = offered.take(MAX_OFFERED).cloned().collect();
        out.sort_by(|a, b| (a.started, &a.key).cmp(&(b.started, &b.key)));
        out
    }

    /// All terminals that are not alive, the last to end first.
    pub fn ended(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<Snapshot> {
        self.dead(term_dir, live, boot).into_iter().cloned().collect()
    }

    /// Deletes the records `keys`, their timelines too, but for those of terminals that are alive. With no keys only what
    /// [`Index::restorable`] offers, never what the user ended. How many went.
    pub fn forget(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>, now: u64, keys: &[String]) -> usize {
        let go: Vec<String> = match keys {
            [] => self.restorable(term_dir, live, boot, now).into_iter().map(|s| s.key).collect(),
            _ => self.dead(term_dir, live, boot).into_iter().filter(|s| keys.contains(&s.key)).map(|s| s.key.clone()).collect(),
        };
        go.iter().for_each(|k| self.remove(term_dir, k));
        go.len()
    }

    /// The snapshots of all terminals that are not alive now, the last to end first. Cleans up as it goes: the oldest past
    /// [`MAX_RECORDS`], files that are no snapshots, and timelines that were never begun.
    fn dead(&mut self, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<&Snapshot> {
        let again = self.looked.is_none_or(|t| t.elapsed() >= AGAIN);
        // Nothing is deleted for what is only remembered.
        if self.refresh(term_dir, again) {
            let bad = self.files.iter().filter(|(k, f)| f.got == Loaded::Bad && !live.contains(*k));
            bad.for_each(|(k, _)| saved::remove(term_dir, k));
            if self.files.len() > MAX_RECORDS {
                let dead = not_alive(&self.files, term_dir, live, boot);
                let oldest: Vec<String> = dead.into_iter().skip(MAX_RECORDS).map(|s| s.key.clone()).collect();
                oldest.iter().for_each(|k| self.remove(term_dir, k));
            }
            if again {
                hist::sweep(term_dir, |k| live.contains(k) || self.files.contains_key(k));
                self.looked = Some(Instant::now());
            }
        }
        not_alive(&self.files, term_dir, live, boot)
    }

    fn remove(&mut self, term_dir: &Path, key: &str) {
        // First: without its snapshot nobody would find it again.
        hist::remove(term_dir, key);
        saved::remove(term_dir, key);
        self.files.remove(key);
        // If it could not be deleted it is still there.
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

/// The snapshots in `files` of terminals that are neither in `live` nor held, the last to end first.
fn not_alive<'a>(files: &'a BTreeMap<String, File>, term_dir: &Path, live: &HashSet<String>, boot: Option<u64>) -> Vec<&'a Snapshot> {
    let snaps = files.values().filter_map(|f| match &f.got {
        Loaded::Snap(s) => Some(&**s),
        _ => None,
    });
    let mut out: Vec<&Snapshot> = snaps.filter(|s| !live.contains(&s.key) && !saved::held(term_dir, s, boot)).collect();
    // Of one that could not say when it ended, the last that is known of it.
    let at = |s: &Snapshot| s.end.as_ref().map_or(s.saved, |e| e.at);
    out.sort_by(|a, b| (at(b), &b.key).cmp(&(at(a), &a.key)));
    out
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
    fn past_5000_the_oldest_go_with_their_timelines() {
        if is_root() {
            return;
        }
        let d = short_dir();
        let _l = holder_socket(d.path());
        let dead = MAX_RECORDS as u64 + 3;
        for n in 1..=dead {
            put(d.path(), &if n % 2 == 0 { cut(n, 1000 + n) } else { ended("exited", n, 1000 + n) });
        }
        // Older than all of them: one alive, one whose holder is too busy to answer, and one that cannot be read now.
        let [live, busy, locked] = [dead + 1, dead + 2, dead + 3];
        put(d.path(), &cut(live, 1));
        put(d.path(), &Snapshot { pid: Some(std::process::id()), ..cut(busy, 2) });
        put(d.path(), &cut(locked, 3));
        lock_out(&saved::path(d.path(), &k(locked)), 0);
        let lines: Vec<_> = [1, 2, 3, 4, live, busy, locked].iter().map(|n| timeline(d.path(), *n, "{}\n")).collect();
        let mut i = Index::default();
        assert_eq!(i.restorable(d.path(), &[k(live)].into(), Some(1), 10_000).len(), 50);
        let there = |n: u64| saved::path(d.path(), &k(n)).exists();
        assert_eq!([1, 2, 3, 4, live, busy, locked].map(there), [false, false, false, true, true, true, true]);
        assert_eq!(lines.iter().map(|p| p.exists()).collect::<Vec<_>>(), [false, false, false, true, true, true, true]);
        let all = i.ended(d.path(), &[k(live)].into(), Some(1));
        assert_eq!((all.len(), all[0].started, all[MAX_RECORDS - 1].started), (MAX_RECORDS, dead, 4));
        assert_eq!(plates(d.path()), MAX_RECORDS + 3);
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

    #[cfg(unix)]
    #[test]
    fn forget_all_leaves_history() {
        let d = short_dir();
        let _l = holder_socket(d.path());
        let [live, busy] = [7, 8];
        for s in [
            cut(1, NOW),
            ended("signal", 2, NOW),
            ended("exited", 3, NOW),
            ended("ended", 4, NOW),
            // Too old to be offered.
            cut(5, NOW - 31 * DAY),
            ended("exited", 6, NOW),
            cut(live, NOW),
            Snapshot { pid: Some(std::process::id()), ..cut(busy, NOW) },
        ] {
            timeline(d.path(), s.started, "{}\n");
            put(d.path(), &s);
        }
        let left = || {
            let there = |p: fn(&Path, &str) -> std::path::PathBuf| (1..=8).filter(|n| p(d.path(), &k(*n)).exists()).collect::<Vec<u64>>();
            let plates = there(saved::path);
            assert_eq!(there(hist::path), plates);
            plates
        };
        let mut i = Index::default();
        let mut forget = |keys: &[String]| i.forget(d.path(), &[k(live)].into(), None, NOW, keys);
        assert_eq!((forget(&[]), left()), (2, vec![3, 4, 5, 6, 7, 8]));
        assert_eq!((forget(&[]), left()), (0, vec![3, 4, 5, 6, 7, 8]));
        assert_eq!((forget(&[k(3), k(5), k(live), k(busy), k(99), "../x".into()]), left()), (2, vec![4, 6, 7, 8]));
        assert_eq!((forget(&[]), left()), (0, vec![4, 6, 7, 8]));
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
