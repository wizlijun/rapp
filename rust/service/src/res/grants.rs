//! Each session's list of files handed over. A session's list goes when the session ends, and not before: the service is
//! restarted by every update while the sessions live on, so the lists are in a file too (`Grants::load`, `Grants::save`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// In the service's `local/`, which is a denied place itself.
const FILE: &str = "res-lists.json";

/// Most items one session's list holds.
pub const MAX_GRANTS: usize = 500;
/// How long a session with a lasting key must be missing from every answer before its list goes.
const MISSING_MS: u64 = 60_000;

/// How a file got on the list. Wire: `"said" | "put" | "screen"`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Grant {
    /// Resolved (links followed) when it was added.
    pub path: PathBuf,
    pub how: How,
    /// Who handed it over (a program or device name).
    pub by: String,
    /// Unix milliseconds.
    pub at: u64,
    pub seen: Option<String>,
    /// A person tapped it (only matters for `Screen` items and folders).
    pub ok: bool,
    /// A folder, not a file. Files written before there were folders have none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dir: bool,
    /// The owner opened this file (rt-docs): a person's tap on it in rApp, on any device (`ui`). Never a program's read.
    /// Files written before there was this have none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub opened: bool,
}

impl Grant {
    /// Only found on the screen: nobody handed it over or tapped it. It is not in the file, and the first to go.
    pub(super) fn untapped(&self) -> bool { self.how == How::Screen && !self.ok }

    /// Waits for a person's tap: an untapped `Screen` item, or a folder nobody opened yet, however it got on the list.
    fn tappable(&self) -> bool { self.untapped() || (self.dir && !self.ok) }
}

#[derive(Default)]
struct List {
    /// The one handed over longest ago first: it is the next to go.
    items: Vec<Grant>,
    /// When an answer first left the session out, if every answer since has.
    missed: Option<u64>,
    turns: Turns,
}

/// Held by whoever looks at files for the list of a session: those on its screen, the sizes of those handed over, and
/// what is in one of its folders. Looking can hang, so each has its own turn, and at most one thread hangs for it.
#[derive(Clone, Default)]
pub(super) struct Turns {
    pub screen: Arc<tokio::sync::Mutex<()>>,
    pub sizes: Arc<tokio::sync::Mutex<()>>,
    pub dir: Arc<tokio::sync::Mutex<()>>,
}

/// Counts the changes after which a session's number of files handed over (`Grants::said`) can be another.
struct Wake(tokio::sync::watch::Sender<u64>);

impl Default for Wake {
    fn default() -> Wake { Wake(tokio::sync::watch::channel(0).0) }
}

impl Wake {
    fn fire(&self) { self.0.send_modify(|n| *n += 1); }
}

#[derive(Default)]
struct Lists {
    /// By session id.
    of: HashMap<String, List>,
    /// One more with every change that belongs in the file.
    turn: u64,
}

/// Every session's list. In the file are those of ids never given to another session (`lasting`): any other id can mean
/// another session after a restart.
#[derive(Default)]
pub struct Grants {
    lists: Mutex<Lists>,
    /// None: they are in memory only.
    file: Option<PathBuf>,
    /// Held while the file is written, from before the lists are read for it.
    writing: Mutex<()>,
    /// The `turn` that is in the file.
    saved: AtomicU64,
    /// Fired when what `said` counts may have changed; `Put` and `Screen` items never fire it.
    wake: Wake,
}

/// What is in the file.
#[derive(Serialize, Deserialize)]
struct Kept {
    lists: BTreeMap<String, Vec<Grant>>,
}

impl Grants {
    /// The lists kept in `home`. A missing file is no lists. So is one that cannot be read; the second value then says why,
    /// without anything that is in it. The next `save` replaces it.
    pub fn load(home: &Path) -> (Grants, Option<String>) {
        let file = home.join(FILE);
        let (kept, why) = match std::fs::read(&file) {
            Ok(b) => match serde_json::from_slice::<Kept>(&b) {
                Ok(k) => (k.lists, None),
                // Its own text can quote the file.
                Err(e) => (BTreeMap::new(), Some(format!("{:?} error in line {}", e.classify(), e.line()))),
            },
            Err(e) if e.kind() == ErrorKind::NotFound => (BTreeMap::new(), None),
            Err(e) => (BTreeMap::new(), Some(e.kind().to_string())),
        };
        let list = |(id, mut items): (String, Vec<Grant>)| {
            items.drain(..items.len().saturating_sub(MAX_GRANTS));
            (id, List { items, ..Default::default() })
        };
        let of = kept.into_iter().filter(|(id, _)| lasting(id)).map(list).collect();
        (Grants { lists: Mutex::new(Lists { of, turn: 0 }), file: Some(file), ..Default::default() }, why)
    }

    /// Whether the file is behind the lists.
    pub fn unsaved(&self) -> bool {
        self.file.is_some() && self.lists.lock().unwrap().turn != self.saved.load(Ordering::SeqCst)
    }

    /// Writes the file when it is behind. Whoever waited for another's write finds its own change written with it, or writes
    /// what is newest then; never an older state over a newer one. `Err` is the kind of the failure, without a path: the
    /// next `save` tries again. Blocks.
    pub fn save(&self) -> Result<(), String> {
        let Some(file) = &self.file else { return Ok(()) };
        let _one = self.writing.lock().unwrap();
        let (turn, lists) = {
            let l = self.lists.lock().unwrap();
            if l.turn == self.saved.load(Ordering::SeqCst) { return Ok(()); }
            // JSON has no path that is not text, and neither has an address.
            let items = |l: &List| l.items.iter().filter(|g| !g.untapped() && g.path.to_str().is_some()).cloned().collect::<Vec<Grant>>();
            let lists = l.of.iter().filter(|(id, _)| lasting(id)).map(|(id, l)| (id.clone(), items(l)));
            (l.turn, lists.filter(|(_, items)| !items.is_empty()).collect())
        };
        let text = serde_json::to_vec(&Kept { lists }).map_err(|_| "not written".to_string())?;
        rapp_net::config::write_private(file, &text)
            .map_err(|e| e.chain().find_map(|c| c.downcast_ref::<std::io::Error>()).map_or("not written".into(), |e| e.kind().to_string()))?;
        self.saved.store(turn, Ordering::SeqCst);
        Ok(())
    }

    /// False when `g.path` is already in `term`'s list and the entry there is kept as it is.
    /// The exceptions give true: a listed `Screen` item that a program now hands over (`Said` or `Put`) is
    /// upgraded (how, by, at; `seen` kept); and a listed item handed over as a folder when it was a file, or the
    /// reverse, takes `dir` from `g` and is no longer tapped: what a person tapped was the other one.
    /// A full list first drops the oldest untapped `Screen` item, else the one handed over longest ago; handing a
    /// listed file over again counts, so nothing that one `res_add` reports is dropped by the rest of it.
    /// A `Screen` item only ever takes the place of an untapped one: false too when a full list has none. An untapped
    /// one that is found again is the last of them to go.
    pub fn add(&self, term: &str, g: Grant) -> bool {
        let said = g.how == How::Said && !g.dir;
        let Lists { of, turn } = &mut *self.lists.lock().unwrap();
        let v = &mut of.entry(term.to_string()).or_default().items;
        let listed = v.iter().position(|x| x.path == g.path);
        if g.how == How::Screen {
            // No change for the file, whatever happens here.
            if let Some(i) = listed {
                if v[i].untapped() { v[i..].rotate_left(1); }
                return false;
            }
            if v.len() >= MAX_GRANTS {
                let Some(i) = v.iter().position(Grant::untapped) else { return false };
                v.remove(i);
            }
            v.push(g);
            return true;
        }
        // Also when only its place changes: that says which goes next.
        *turn += u64::from(lasting(term));
        if let Some(i) = listed {
            let mut x = v.remove(i);
            let counted = |x: &Grant| x.how == How::Said && !x.dir;
            let was = counted(&x);
            let upgrade = x.how == How::Screen;
            if upgrade { (x.how, x.by, x.at) = (g.how, g.by, g.at); }
            let flipped = x.dir != g.dir;
            if flipped { (x.dir, x.ok) = (g.dir, false); }
            if counted(&x) != was { self.wake.fire(); }
            v.push(x);
            return upgrade || flipped;
        }
        self.make_room(v);
        v.push(g);
        if said { self.wake.fire(); }
        true
    }

    /// Makes room in a full list for a file handed over: the oldest untapped `Screen` item goes, else the one handed over
    /// longest ago.
    fn make_room(&self, v: &mut Vec<Grant>) {
        if v.len() >= MAX_GRANTS {
            let i = v.iter().position(Grant::untapped).unwrap_or(0);
            if v.remove(i).how == How::Said { self.wake.fire(); }
        }
    }

    /// How many files of `term` a program handed over (`Said`), not counting folders, nor those in the data root `data`:
    /// they are the service's own, and not for a person to be told about.
    pub fn said(&self, term: &str, data: &Path) -> usize {
        let roots = Grants::roots_of(data);
        let l = self.lists.lock().unwrap();
        l.of.get(term).map_or(0, |l| l.items.iter().filter(|g| g.how == How::Said && !g.dir && !Grants::own(&roots, &g.path)).count())
    }

    /// The data root as written and as it resolves: paths on a list are resolved ones, and the root may be a link.
    pub fn roots_of(data: &Path) -> Vec<PathBuf> {
        let mut roots = vec![data.to_path_buf()];
        roots.extend(std::fs::canonicalize(data).ok().filter(|c| c != data));
        roots
    }

    /// Whether `path` is in the data root (`roots_of`): the service's own, and not counted by `said`.
    pub fn own(roots: &[PathBuf], path: &Path) -> bool {
        roots.iter().any(|r| super::check::under(path, r))
    }

    /// Changes after each of which `said` may give another number.
    pub fn said_changes(&self) -> tokio::sync::watch::Receiver<u64> {
        self.wake.0.subscribe()
    }

    /// The sessions whose list has `path` (links followed): as a file, or in a folder of it; the one that handed it over
    /// last first. A session that has ended may still be among them.
    pub fn terms_with(&self, path: &Path) -> Vec<String> {
        let has = |g: &&Grant| if g.dir { super::check::under(path, &g.path) } else { g.path == path };
        let l = self.lists.lock().unwrap();
        let mut found: Vec<(u64, &String)> = l.of.iter().filter_map(|(id, l)| l.items.iter().filter(has).map(|g| g.at).max().map(|at| (at, id))).collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        found.into_iter().map(|(_, id)| id.clone()).collect()
    }

    /// In the order they would go.
    pub fn list(&self, term: &str) -> Vec<Grant> {
        self.lists.lock().unwrap().of.get(term).map(|l| l.items.clone()).unwrap_or_default()
    }

    /// Those of `term`, as long as its list is there.
    pub(super) fn turns(&self, term: &str) -> Turns {
        self.lists.lock().unwrap().of.entry(term.to_string()).or_default().turns.clone()
    }

    /// A person tapped this item, a folder when `dir` and a file when not. True when it is a `Screen` one, or a folder
    /// however it got there, that nobody had tapped before.
    pub fn mark_ok(&self, term: &str, path: &Path, dir: bool) -> bool {
        let Lists { of, turn } = &mut *self.lists.lock().unwrap();
        let tapped = of.get_mut(term).is_some_and(|l| tap(&mut l.items, path, dir));
        *turn += u64::from(tapped && lasting(term));
        tapped
    }

    /// A person (the owner) opened the file `path` of `term`'s list in rApp (rt-docs): it is no longer one the owner has not
    /// seen. True when it was not marked so before. A folder item at `path` is not the file.
    pub fn mark_opened(&self, term: &str, path: &Path) -> bool {
        let Lists { of, turn } = &mut *self.lists.lock().unwrap();
        let Some(g) = of.get_mut(term).and_then(|l| l.items.iter_mut().find(|x| x.path == path && !x.dir && !x.opened)) else { return false };
        g.opened = true;
        // An untapped `Screen` item is not in the file; one that was opened is tapped by then.
        *turn += u64::from(lasting(term) && !g.untapped());
        true
    }

    /// A person opened `path`, a file in a folder of `term`'s list: it joins the list as a tapped `Screen` item, so what
    /// follows from a listed file (pictures it refers to, its card) follows from it too. Already listed: as `mark_ok` for a
    /// file, and a folder item at `path` (one that was there before) stays as it is. A full list makes room as for a file
    /// handed over.
    pub fn add_tapped(&self, term: &str, path: PathBuf, at: u64) -> bool {
        let Lists { of, turn } = &mut *self.lists.lock().unwrap();
        let v = &mut of.entry(term.to_string()).or_default().items;
        let tapped = if v.iter().any(|x| x.path == path) {
            tap(v, &path, false)
        } else {
            self.make_room(v);
            v.push(Grant { path, how: How::Screen, by: term.to_string(), at, seen: None, ok: true, dir: false, opened: false });
            true
        };
        *turn += u64::from(tapped && lasting(term));
        tapped
    }

    /// Takes in one answer about which sessions run (`live`), the only thing that drops lists. A session too busy to
    /// report is left out of an answer, so the list of one with a lasting key goes only once every answer for `MISSING_MS`
    /// left it out; any other id can be used again by another session, so its list goes at once. `now`: ms on a clock that never goes back.
    pub fn keep_only(&self, live: &[String], now: u64) {
        let Lists { of, turn } = &mut *self.lists.lock().unwrap();
        of.retain(|id, l| {
            if live.contains(id) {
                l.missed = None;
                return true;
            }
            let lasting = lasting(id);
            let stays = lasting && now.saturating_sub(*l.missed.get_or_insert(now)) < MISSING_MS;
            *turn += u64::from(lasting && !stays && !l.items.iter().all(Grant::untapped));
            if !stays && l.items.iter().any(|g| g.how == How::Said) { self.wake.fire(); }
            stays
        });
    }
}

/// Marks the item at `path`, a folder when `dir`, tapped, if it waits for that (`Grant::tappable`).
fn tap(items: &mut [Grant], path: &Path, dir: bool) -> bool {
    let Some(g) = items.iter_mut().find(|x| x.path == path && x.dir == dir && x.tappable()) else { return false };
    g.ok = true;
    true
}

/// Whether `id` is a pty's with a key of its own, old or new, never given to another session (one restored after a reboot has
/// its own again). An old holder's has the session's name there.
fn lasting(id: &str) -> bool {
    id.strip_prefix("term:pty:").is_some_and(rapp_term::key::ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(p: &str, how: How, at: u64) -> Grant { Grant { path: PathBuf::from(p), how, by: "t".into(), at, seen: None, ok: false, dir: false, opened: false } }
    fn folder(p: &str, how: How) -> Grant { Grant { dir: true, ..g(p, how, 1) } }

    #[test]
    fn terms_with_finds_a_file_and_what_is_in_a_folder() {
        let s = Grants::default();
        s.add("a", g("/w/x.md", How::Said, 2));
        s.add("b", folder("/w", How::Said));
        s.add("c", g("/w/y.md", How::Put, 1));
        s.add("d", g("/w/x.md", How::Screen, 1));
        assert_eq!(s.terms_with(Path::new("/w/x.md")), ["a", "b", "d"]);
        assert_eq!(s.terms_with(Path::new("/w/d/z.md")), ["b"]);
        assert!(s.terms_with(Path::new("/v/x.md")).is_empty());
    }

    #[test]
    fn opened_marks_a_file_once_and_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        s.add(A, g("/a.md", How::Said, 1));
        s.add(A, folder("/d", How::Said));
        s.save().unwrap();
        assert!(!s.mark_opened(A, Path::new("/d")), "a folder is not a file opened");
        assert!(!s.mark_opened(A, Path::new("/none.md")) && !s.mark_opened("other", Path::new("/a.md")));
        assert!(!s.unsaved());
        assert!(s.mark_opened(A, Path::new("/a.md")));
        assert!(s.list(A)[0].opened && s.unsaved());
        assert!(!s.mark_opened(A, Path::new("/a.md")), "once");
        s.save().unwrap();
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert_eq!(text.matches(r#""opened""#).count(), 1, "only the opened one says so: {text}");
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none());
        assert!(r.list(A)[0].opened && !r.list(A)[1].opened);
        // Handed over again: still opened (the owner opened it once, rt-docs).
        r.add(A, g("/a.md", How::Said, 9));
        assert!(r.list(A).iter().find(|x| x.path == Path::new("/a.md")).unwrap().opened);
    }

    #[test]
    fn a_screen_item_opened_stays_opened_when_it_is_handed_over() {
        let s = Grants::default();
        assert!(s.add_tapped(A, PathBuf::from("/x.md"), 1));
        assert!(s.mark_opened(A, Path::new("/x.md")));
        s.add(A, g("/x.md", How::Said, 2));
        let x = &s.list(A)[0];
        assert_eq!((x.how, x.opened), (How::Said, true));
    }

    #[test]
    fn said_counts_no_folders() {
        let s = Grants::default();
        s.add("t", g("/a", How::Said, 1));
        s.add("t", folder("/d", How::Said));
        assert_eq!(s.said("t", Path::new("/data")), 1);
    }

    #[test]
    fn a_folder_is_kept_with_dir() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        s.add(A, folder("/d", How::Said));
        s.add(A, g("/f", How::Said, 1));
        s.save().unwrap();
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert!(text.contains(r#""dir":true"#) && text.matches(r#""dir""#).count() == 1, "only the folder says so: {text}");
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none());
        assert_eq!(r.list(A), s.list(A));
        assert!(r.list(A)[0].dir && !r.list(A)[1].dir);
        // A file written before there were folders.
        std::fs::write(t.path().join(FILE), format!(r#"{{"lists":{{"{A}":[{{"path":"/old","how":"said","by":"t","at":1,"seen":null,"ok":false}}]}}}}"#)).unwrap();
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none());
        assert_eq!(r.list(A), [g("/old", How::Said, 1)]);
    }

    #[test]
    fn a_folder_in_the_place_of_a_file_is_one() {
        let s = Grants::default();
        let mut wake = s.said_changes();
        // Tapped as a file on the screen, then handed over as a folder: the folder is nobody's tap.
        s.add("t", g("/x", How::Screen, 1));
        assert!(s.mark_ok("t", Path::new("/x"), false));
        wake.mark_unchanged();
        assert!(s.add("t", folder("/x", How::Said)));
        assert_eq!(s.list("t"), [Grant { dir: true, ok: false, ..g("/x", How::Said, 1) }]);
        assert!(!wake.has_changed().unwrap(), "no file more or less");
        // Handed over as a file again: one more file.
        assert!(s.add("t", g("/x", How::Said, 2)));
        assert_eq!((s.list("t")[0].dir, s.said("t", Path::new("/data"))), (false, 1));
        assert!(wake.has_changed().unwrap());
        // The same once more changes nothing but its place.
        assert!(!s.add("t", g("/x", How::Said, 3)));
        // A folder put there, by another device: not counted either way.
        wake.mark_unchanged();
        assert!(s.add("t", folder("/x", How::Put)));
        assert!(s.list("t")[0].dir);
        assert_eq!(s.said("t", Path::new("/data")), 0);
        assert!(wake.has_changed().unwrap(), "the item is still a said one, and no longer a file");
    }

    #[test]
    fn mark_ok_marks_a_handed_over_folder() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        s.add(A, folder("/d", How::Said));
        s.add(A, g("/f", How::Said, 1));
        s.save().unwrap();
        // A file opened at the path of a folder item (the folder became a file) does not open the folder.
        assert!(!s.mark_ok(A, Path::new("/d"), false));
        assert!(!s.add_tapped(A, PathBuf::from("/d"), 2));
        assert!(!s.list(A)[0].ok && s.list(A).len() == 2 && !s.unsaved());
        assert!(s.mark_ok(A, Path::new("/d"), true));
        assert!(s.list(A)[0].ok && s.unsaved());
        s.save().unwrap();
        assert!(!s.mark_ok(A, Path::new("/d"), true));
        assert!(!s.mark_ok(A, Path::new("/f"), false));
        assert!(!s.unsaved());
    }

    #[test]
    fn add_tapped_table() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        // New: a tapped screen item.
        assert!(s.add_tapped(A, PathBuf::from("/n"), 7));
        assert_eq!(s.list(A), [Grant { ok: true, by: A.into(), ..g("/n", How::Screen, 7) }]);
        assert!(s.unsaved());
        s.save().unwrap();
        // Found on the screen before: now tapped, in its place.
        s.add(A, g("/u", How::Screen, 1));
        assert!(s.add_tapped(A, PathBuf::from("/u"), 8));
        assert_eq!(s.list(A)[1], Grant { ok: true, ..g("/u", How::Screen, 1) });
        assert!(s.unsaved());
        s.save().unwrap();
        // Handed over: as it is.
        s.add(A, g("/s", How::Said, 1));
        s.save().unwrap();
        let before = s.list(A);
        assert!(!s.add_tapped(A, PathBuf::from("/s"), 9));
        assert_eq!(s.list(A), before);
        assert!(!s.unsaved());
        // A full list makes room as a handed-over file does.
        let s = Grants::default();
        for i in 0..MAX_GRANTS { s.add("t", g(&format!("/s{i}"), How::Said, i as u64)); }
        let rx = s.said_changes();
        assert!(s.add_tapped("t", PathBuf::from("/new"), 1));
        let l = s.list("t");
        assert!(l.len() == MAX_GRANTS && !l.iter().any(|x| x.path == Path::new("/s0")) && l.last().unwrap().path == Path::new("/new"));
        assert!(rx.has_changed().unwrap());
    }

    #[test]
    fn said_counts_what_programs_handed_over_outside_the_data_root() {
        let s = Grants::default();
        for (p, how) in [("/a", How::Said), ("/b", How::Said), ("/c", How::Put), ("/d", How::Screen), ("/data/local/x", How::Said)] {
            s.add("t", g(p, how, 1));
        }
        assert_eq!(s.said("t", Path::new("/data")), 2);
        assert_eq!(s.said("other", Path::new("/data")), 0);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_data_root_is_the_data_root() {
        let t = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(t.path()).unwrap().join("data");
        std::fs::create_dir(&real).unwrap();
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let s = Grants::default();
        s.add("t", g(real.join("x").to_str().unwrap(), How::Said, 1));
        s.add("t", g("/elsewhere/y", How::Said, 1));
        assert_eq!(s.said("t", &link), 1);
        assert_eq!(s.said("t", &real), 1);
        assert!(Grants::own(&Grants::roots_of(&link), &real.join("x")));
    }

    #[test]
    fn a_put_that_evicts_a_said_item_wakes() {
        let s = Grants::default();
        for i in 0..MAX_GRANTS { s.add("t", g(&format!("/s{i}"), How::Said, i as u64)); }
        let rx = s.said_changes();
        s.add("t", g("/p", How::Put, 1));
        assert!(rx.has_changed().unwrap());
    }

    #[test]
    fn only_a_said_change_wakes() {
        let s = Grants::default();
        let mut rx = s.said_changes();
        s.add("t", g("/p", How::Put, 1));
        s.add("t", g("/s", How::Screen, 1));
        assert!(!rx.has_changed().unwrap());
        s.add("t", g("/a", How::Said, 1));
        assert!(rx.has_changed().unwrap());
        rx.borrow_and_update();
        // Said again, nothing new.
        s.add("t", g("/a", How::Said, 2));
        assert!(!rx.has_changed().unwrap());
        // A screen item that a program then hands over counts now.
        s.add("t", g("/s", How::Said, 3));
        assert!(rx.has_changed().unwrap());
        rx.borrow_and_update();
        s.keep_only(&[], 0);
        assert!(rx.has_changed().unwrap());
    }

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
        assert!(s.mark_ok("t", Path::new("/a"), false));
        assert!(s.list("t")[0].ok);
        // Only the first tap, and only on what needs one.
        s.add("t", g("/b", How::Said, 1));
        for p in ["/a", "/b", "/none"] { assert!(!s.mark_ok("t", Path::new(p), false), "{p}"); }
    }

    #[test]
    fn screen_items_never_push_out_said_ones() {
        let s = Grants::default();
        for i in 0..MAX_GRANTS { s.add("t", g(&format!("/s{i}"), How::Said, 1)); }
        let before = s.list("t");
        assert!(!s.add("t", g("/screen", How::Screen, 2)));
        assert_eq!(s.list("t"), before);
        // A tapped one stays as well; an untapped one makes room.
        let s = Grants::default();
        for p in ["/tapped", "/old"] { s.add("t", g(p, How::Screen, 1)); }
        s.mark_ok("t", Path::new("/tapped"), false);
        for i in 2..MAX_GRANTS { s.add("t", g(&format!("/s{i}"), How::Said, 1)); }
        assert!(s.add("t", g("/new", How::Screen, 2)));
        let l = s.list("t");
        let has = |p: &str| l.iter().any(|x| x.path == Path::new(p));
        assert!(l.len() == MAX_GRANTS && has("/tapped") && has("/s2") && has("/new") && !has("/old"));
    }

    #[test]
    fn a_screen_item_seen_again_is_the_last_of_them_to_go() {
        let s = Grants::default();
        for p in ["/1", "/2"] { s.add("t", g(p, How::Screen, 1)); }
        assert!(!s.add("t", g("/1", How::Screen, 5)));
        assert_eq!(s.list("t"), [g("/2", How::Screen, 1), g("/1", How::Screen, 1)]);
        // Those that others put there keep their place.
        s.mark_ok("t", Path::new("/2"), false);
        s.add("t", g("/3", How::Said, 1));
        let before = s.list("t");
        for p in ["/2", "/3"] { assert!(!s.add("t", g(p, How::Screen, 9))); }
        assert_eq!(s.list("t"), before);
    }

    #[test]
    fn an_untapped_screen_item_is_not_saved() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        for p in ["/a", "/b", "/a"] { s.add(A, g(p, How::Screen, 1)); }
        s.add(B, g("/b", How::Screen, 1));
        assert!(!s.unsaved());
        // Nor is the end of a session that has no others.
        s.keep_only(&[A.to_string()], 0);
        s.keep_only(&[A.to_string()], MISSING_MS);
        assert!(s.list(B).is_empty() && !s.unsaved());
        s.add(B, g("/b", How::Screen, 1));
        s.mark_ok(A, Path::new("/a"), false);
        assert!(s.unsaved());
        s.save().unwrap();
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none());
        assert_eq!(r.list(A), [Grant { ok: true, ..g("/a", How::Screen, 1) }]);
        assert!(!std::fs::read_to_string(t.path().join(FILE)).unwrap().contains(B), "no empty list");
    }

    #[test]
    fn keep_only_drops_a_reusable_id_at_once() {
        let s = Grants::default();
        // The last five: ptys of an old holder, whose id is the name they were given.
        let ids = ["term:tmux:b", "term:tmux:a", "term:pty@h:a", "term:pty:work", "term:pty:00000000000000a", "term:pty:00000000000000AA", "term:pty:0000000000000000a", "term:pty:1796734500t0a"];
        for t in ids { s.add(t, g("/x", How::Said, 1)); }
        s.keep_only(&["term:tmux:b".to_string()], 0);
        assert_eq!(ids.map(|t| s.list(t).len()), [1, 0, 0, 0, 0, 0, 0, 0]);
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

    const A: &str = "term:pty:00000000000000aa";
    const B: &str = "term:pty:00000000000000bb";
    /// Its key has the time in it, as those of new terminals have.
    const N: &str = "term:pty:1796734500T0A";

    #[test]
    fn the_lists_of_lasting_ids_are_read_again() {
        let t = tempfile::tempdir().unwrap();
        let (s, why) = Grants::load(t.path());
        assert!(why.is_none() && !s.unsaved());
        // Nothing for the file: no file.
        for id in ["term:tmux:work", "term:pty:work"] { s.add(id, g("/no", How::Said, 1)); }
        assert!(!s.unsaved());
        s.save().unwrap();
        assert!(!t.path().join(FILE).exists());
        s.add(A, g("/2", How::Said, 2));
        s.add(A, Grant { seen: Some("./1".into()), ..g("/1", How::Screen, 1) });
        s.add(B, g("/3", How::Put, 3));
        s.mark_ok(A, Path::new("/1"), false);
        assert!(s.unsaved() && !t.path().join(FILE).exists(), "written once, not by every change");
        s.save().unwrap();
        assert!(!s.unsaved());
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none() && !r.unsaved());
        assert_eq!((r.list(A), r.list(B)), (s.list(A), s.list(B)));
        assert!(r.list(A)[1].ok && r.list("term:tmux:work").is_empty() && r.list("term:pty:work").is_empty());
        let text = std::fs::read_to_string(t.path().join(FILE)).unwrap();
        assert!(!text.contains("/no") && !text.contains("work"), "{text}");
        // A tap and a new place in the line are changes; a second tap is none.
        s.mark_ok(A, Path::new("/1"), false);
        assert!(!s.unsaved());
        s.add(A, g("/2", How::Said, 9));
        assert!(s.unsaved());
        s.save().unwrap();
        assert_eq!(Grants::load(t.path()).0.list(A).last().unwrap().path, Path::new("/2"));
    }

    #[test]
    fn old_and_new_keys_last_and_a_name_does_not() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        s.add(N, g("/new", How::Said, 1));
        assert!(s.unsaved());
        for id in [A, "term:pty:work"] { s.add(id, g("/x", How::Said, 1)); }
        s.save().unwrap();
        let (r, why) = Grants::load(t.path());
        assert!(why.is_none());
        assert_eq!([N, A, "term:pty:work"].map(|id| r.list(id).len()), [1, 1, 0]);
        // Too busy to be in one answer: the list stays.
        r.keep_only(&[], 0);
        assert_eq!([N, A].map(|id| r.list(id).len()), [1, 1]);
    }

    #[test]
    fn the_list_of_an_ended_session_leaves_the_file() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        for id in [A, B] { s.add(id, g("/x", How::Said, 1)); }
        s.save().unwrap();
        // It ended while the service was away: the minute begins with the first answer.
        let (s, _) = Grants::load(t.path());
        s.keep_only(&[B.to_string()], 5);
        assert!(!s.unsaved() && s.list(A).len() == 1);
        s.keep_only(&[B.to_string()], 5 + MISSING_MS);
        assert!(s.unsaved());
        s.save().unwrap();
        let (s, _) = Grants::load(t.path());
        assert_eq!((s.list(A).len(), s.list(B).len()), (0, 1));
    }

    #[test]
    fn a_file_that_is_no_list_is_none() {
        let t = tempfile::tempdir().unwrap();
        let bad = format!(r#"{{"lists":{{"{A}":[{{"path":"/secret","how":"/secret","by":"t","at":1,"seen":null,"ok":false}}]}}}}"#);
        for text in ["", "{", "[]", "{}", r#"{"lists":["/secret"]}"#, &bad] {
            std::fs::write(t.path().join(FILE), text).unwrap();
            let (s, why) = Grants::load(t.path());
            assert!(s.list(A).is_empty() && why.as_ref().is_some_and(|w| !w.contains("secret")), "{text}: {why:?}");
            s.add(A, g("/x", How::Said, 1));
            s.save().unwrap();
            assert_eq!(Grants::load(t.path()).0.list(A).len(), 1);
        }
        // More than a list holds: the newest. An id that can mean another session: nothing.
        let many: Vec<Grant> = (0..MAX_GRANTS + 3).map(|i| g(&format!("/{i}"), How::Said, 1)).collect();
        let lists = BTreeMap::from([(A.to_string(), many.clone()), ("term:tmux:a".to_string(), many)]);
        std::fs::write(t.path().join(FILE), serde_json::to_vec(&Kept { lists }).unwrap()).unwrap();
        let (s, why) = Grants::load(t.path());
        assert!(why.is_none() && s.list(A).len() == MAX_GRANTS && s.list(A)[0].path == Path::new("/3") && s.list("term:tmux:a").is_empty());
    }

    #[test]
    fn a_failed_write_is_told_without_the_path_and_tried_again() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("secret");
        std::fs::write(&home, "a file").unwrap();
        // Not `load`: reading below a file fails too.
        let s = Grants { file: Some(home.join(FILE)), ..Default::default() };
        s.add(A, g("/x", How::Said, 1));
        let why = s.save().unwrap_err();
        assert!(!why.contains("secret") && s.unsaved(), "{why}");
        std::fs::remove_file(&home).unwrap();
        s.save().unwrap();
        assert_eq!(Grants::load(&home).0.list(A).len(), 1);
    }

    #[test]
    fn changes_at_once_are_all_in_the_file() {
        let t = tempfile::tempdir().unwrap();
        let (s, _) = Grants::load(t.path());
        std::thread::scope(|on| {
            for n in 0..8 {
                let (s, t) = (&s, &t);
                on.spawn(move || {
                    for i in 0..10 {
                        s.add(if n % 2 == 0 { A } else { B }, g(&format!("/{n}/{i}"), How::Said, 1));
                        s.save().unwrap();
                        let path = format!("\"/{n}/{i}\"");
                        assert!(std::fs::read_to_string(t.path().join(FILE)).unwrap().contains(&path), "there once it is saved, and from then on");
                    }
                });
            }
        });
        let (r, _) = Grants::load(t.path());
        assert!(!s.unsaved() && r.list(A) == s.list(A) && r.list(B) == s.list(B));
        assert_eq!((r.list(A).len(), r.list(B).len()), (40, 40));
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
