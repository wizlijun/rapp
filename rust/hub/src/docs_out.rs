//! What the person changed in documents of other devices and did not get there yet (live documents step 2, §11). Each change
//! is on the disk before the app is told that it is saved, and goes once that device has answered it: written, kept as a
//! conflict, or taken in. Nothing has a time limit, and nothing is thrown away but by the person.
//!
//! `{"cmd":"doc_do","req","id","addr","base","do":{"kind",…}}` saves one: `edit` (`edit`), `note` (`act`), `pick` (`conflict`,
//! `take`), `restore` (`rev`), `redo` and `skip` (`of`). It is answered `{"event":"doc_do","req","ok":true,"mid"}`, or
//! `"ok":false` with `queue_full`, `cannot write` or `bad_args`. `{"cmd":"doc_out"}` lists them:
//! `{"items":[{"mid","id","addr","path","at","kind","state":"waiting|stuck","why","text"}]}`, and `{"cmd":"doc_drop","mid"}`
//! throws one away. `{"cmd":"doc_read","id","addr","what"}` asks the device: `notes`, `log`, `asks`, `version` (`rev`; answered
//! with the `path` of a copy here), `list` (no `addr`).
//!
//! The changes of one document go one at a time, in their order; those of others do not wait for them. On the disk:
//! `<local>/docs-out/<device>/<document>/<8 digits>-<mid>.json`; `more/` beside the devices has what each document's device
//! last said may be done with it, `view/` the texts the app shows.

use crate::docs::{roused, NOT_NOW, NOT_UP, WORKER};
use crate::link::{Refused, BESIDE};
use crate::res::{asked, why};
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_docs::edit::{apply_among, Among, Applied, Edit};
use rapp_net::config::write_private;
use rapp_net::msg::{DocEdit, Op};
use rapp_net::res_addr;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio::time::{sleep, timeout, Instant};

/// So many changes, or bytes of them, are kept at most.
const MOST: usize = 500;
const MOST_BYTES: u64 = 5 * 1024 * 1024;
/// The old and the new words of one paragraph together: a request is one line (`MAX_LINE`).
const EDIT_BYTES: usize = 32 * 1024;
const QUOTE: usize = 1000;
const TEXT: usize = 4000;
/// The waits before a change that could not go now is sent again, the last one from then on.
const WAITS: [u64; 5] = [2, 4, 8, 15, 30];
/// The same for a device that wants its password first.
const LOGIN_WAIT: Duration = Duration::from_secs(300);
/// A change that was written is still shown until the copy here has it, for so long at most.
const LANDING: Duration = Duration::from_secs(30);
/// A version of a document that comes with `doc_get` is this long at most, and is here in so long.
const MOST_DOC: u64 = 2 * 1024 * 1024;
const GET_WAIT: Duration = Duration::from_secs(60);
/// A hold that the device does not take in so long is let go: the next one comes in 10 s.
const HOLD_WAIT: Duration = Duration::from_secs(10);
/// A change that was on its way to a device a document moves away from is asked again within this.
const SETTLE_WAIT: Duration = Duration::from_secs(20);
/// What a device said about a document is forgotten after so many days.
const MORE_DAYS: u64 = 30;

/// The terminal in the address of a document that was opened in none. No session has it.
pub(crate) const NO_TERM: &str = "term:pty:none";

/// A document: its device, and its id there.
pub(crate) type Key = (String, String);

/// Where the changes of a document go once another device keeps it (step 3 spec §11.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub device: String,
    pub addr: String,
    pub term: String,
    pub path: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum How {
    Waiting,
    /// It will never go as it is. The person copies it, or drops it.
    Stuck,
}

/// One change.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Item {
    mid: String,
    /// When it was made (Unix ms).
    at: u64,
    device: String,
    addr: String,
    term: String,
    path: String,
    /// The version it was made on.
    base: String,
    #[serde(rename = "do")]
    what: What,
    /// It may have reached the device: it does not change any more.
    sent: bool,
    state: How,
    /// Why it did not go yet, or never will: the device's word.
    why: Option<String>,
    #[serde(skip)]
    file: PathBuf,
    #[serde(skip)]
    size: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum What {
    Edit { edit: DocEdit },
    Note { act: Value },
    Pick { conflict: String, take: String },
    Restore { rev: String },
    Redo { of: String },
    Skip { of: String },
}

impl What {
    fn kind(&self) -> &'static str {
        match self {
            What::Edit { .. } => "edit",
            What::Note { .. } => "note",
            What::Pick { .. } => "pick",
            What::Restore { .. } => "restore",
            What::Redo { .. } => "redo",
            What::Skip { .. } => "skip",
        }
    }

    /// The words the person wrote, to be copied when it cannot go.
    fn text(&self) -> &str {
        match self {
            What::Edit { edit } => &edit.new,
            What::Note { act } => act["text"].as_str().filter(|t| !t.is_empty()).or(act["quote"].as_str()).unwrap_or_default(),
            _ => "",
        }
    }

    /// Whether a device could take it at all.
    fn fits(&self) -> bool {
        let name = |s: &str| !s.is_empty() && s.len() <= 200;
        match self {
            What::Edit { edit } => {
                let around = edit.heading.len() + edit.before.len() + edit.after.len();
                !edit.old.trim().is_empty() && edit.old.len() + edit.new.len() <= EDIT_BYTES && around <= EDIT_BYTES / 4
            }
            What::Note { act } => {
                let short = |k: &str, most: usize| act[k].as_str().unwrap_or_default().chars().count() <= most;
                let does = matches!(act["do"].as_str(), Some("add" | "ask" | "text" | "close" | "open" | "hang"));
                does && short("quote", QUOTE) && short("text", TEXT) && act.to_string().len() <= EDIT_BYTES
            }
            What::Pick { conflict, take } => name(conflict) && ["mine", "now", "both", "file"].contains(&take.as_str()),
            What::Restore { rev: s } | What::Redo { of: s } | What::Skip { of: s } => name(s),
        }
    }
}

impl Item {
    fn key(&self) -> Key {
        (self.device.clone(), rapp_docs::doc_id(&self.path))
    }

    fn told(&self) -> Value {
        json!({"mid": self.mid, "id": self.device, "addr": self.addr, "path": self.path, "at": self.at, "kind": self.what.kind(),
               "state": self.state, "why": self.why, "text": self.what.text()})
    }

    fn save(&mut self) -> Result<()> {
        let bytes = serde_json::to_vec(self)?;
        write_private(&self.file, &bytes)?;
        self.size = bytes.len() as u64;
        Ok(())
    }
}

/// How many changes of a document wait, and how many cannot go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Count {
    pub waiting: usize,
    pub stuck: usize,
}

/// A change that is written there, till the copy here has it.
struct Landing {
    key: Key,
    edit: DocEdit,
    since: Instant,
}

/// The changes, in the order they were made.
#[derive(Default)]
struct Kept {
    /// The private directory they were read from; None before that.
    home: Option<PathBuf>,
    items: Vec<Item>,
    landing: Vec<Landing>,
}

/// Why a change was not taken.
type No = &'static str;

impl Kept {
    /// Reads what is in `home`, unless that is what is here.
    fn open(&mut self, home: &Path) {
        if self.home.as_deref() == Some(home) {
            return;
        }
        *self = Kept { home: Some(home.into()), ..Kept::default() };
        let root = home.join("docs-out");
        for dir in dirs(&root.join("more")).chain([root.join("view")]) {
            forget_old(&dir);
        }
        for doc in dirs(&root).filter(|d| named(d, rapp_net::crypto::is_valid_id)).flat_map(|d| dirs(&d)) {
            for file in files(&doc) {
                if !named(&file, |n| n.ends_with(".json")) {
                    continue;
                }
                // One that cannot be read now is there the next time.
                let Ok(bytes) = std::fs::read(&file) else { continue };
                let size = bytes.len() as u64;
                match serde_json::from_slice::<Item>(&bytes).ok().map(|i| (i, size)) {
                    Some((item, size)) if doc.ends_with(Path::new(&item.device).join(item.key().1)) => {
                        self.items.push(Item { file, size, ..item });
                    }
                    // It is not thrown away: somebody may still read in it.
                    _ => drop(std::fs::rename(&file, file.with_extension("json.bad"))),
                }
            }
        }
        // By their numbers, which are the first of their names.
        self.items.sort_by(|a, b| (a.key(), a.file.file_name()).cmp(&(b.key(), b.file.file_name())));
    }

    fn of<'a>(&'a self, key: &'a Key) -> impl DoubleEndedIterator<Item = &'a Item> {
        self.items.iter().filter(move |i| i.key() == *key)
    }

    fn at(&mut self, mid: &str) -> Option<&mut Item> {
        self.items.iter_mut().find(|i| i.mid == mid)
    }

    /// Saves `new` and says what it is called: another change of the same words that did not go yet takes it in.
    fn add(&mut self, mut new: Item) -> Result<String, No> {
        if !new.what.fits() {
            return Err("bad_args");
        }
        let key = new.key();
        if let What::Edit { edit } = &new.what {
            let last = self.of(&key).next_back().map(|i| i.mid.clone());
            if let Some(mid) = last.filter(|m| self.items.iter().any(|i| i.mid == *m && !i.sent && i.state == How::Waiting)) {
                let item = self.at(&mid).expect("just seen");
                let again = match &item.what {
                    // What is around it, too: another paragraph may say the same.
                    What::Edit { edit: was } if goes_on(was, edit) => Some(DocEdit { new: edit.new.clone(), ..was.clone() }),
                    _ => None,
                };
                if let Some(edit) = again {
                    if edit.old.trim() == edit.new.trim() {
                        // As it was before: there is nothing to send.
                        let mid = item.mid.clone();
                        self.forget(&mid)?;
                        return Ok(mid);
                    }
                    let mut both = Item { what: What::Edit { edit }, ..item.clone() };
                    if !both.what.fits() {
                        return Err("bad_args");
                    }
                    both.save().map_err(|_| "cannot write")?;
                    *item = both;
                    return Ok(mid);
                }
            }
        }
        if self.items.len() >= MOST || self.items.iter().map(|i| i.size).sum::<u64>() + new.what.text().len() as u64 > MOST_BYTES {
            return Err("queue_full");
        }
        let home = self.home.as_ref().expect("opened");
        let dir = home.join("docs-out").join(&key.0).join(&key.1);
        // Behind all that are there, the bad ones too.
        let last = files(&dir).filter_map(|f| f.file_name()?.to_str()?.split_once('-')?.0.parse::<u64>().ok()).max();
        new.file = dir.join(format!("{:08}-{}.json", last.unwrap_or(0) + 1, new.mid));
        new.save().map_err(|_| {
            let _ = std::fs::remove_file(new.file.with_extension("tmp"));
            "cannot write"
        })?;
        let mid = new.mid.clone();
        self.items.push(new);
        Ok(mid)
    }

    /// The person gives `mid` up. A change that went on from its words is one of the words from before it then: nobody else has
    /// ever seen those in between.
    fn drop_it(&mut self, mid: &str) -> Result<(), No> {
        let gone = self.items.iter().position(|i| i.mid == mid).map(|n| (n, self.items[n].clone()));
        self.forget(mid)?;
        let Some((n, gone)) = gone else { return Ok(()) };
        let What::Edit { edit: was } = &gone.what else { return Ok(()) };
        let next = self.items.iter_mut().skip(n).find(|i| i.key() == gone.key() && matches!(&i.what, What::Edit { edit } if goes_on(was, edit)));
        if let Some(i) = next {
            let mut on = i.clone();
            if let What::Edit { edit } = &mut on.what {
                edit.old.clone_from(&was.old);
            }
            on.base = gone.base;
            // Not kept, it stays as it was; the device finds out.
            if on.save().is_ok() {
                *i = on;
            }
        }
        Ok(())
    }

    /// What waits for the document `from` waits for `to` from now on, in its order and on the version it was made on (step 3
    /// spec §11.4). Each is written there before it goes here: cut off between, the next time finds it there and takes it from
    /// here. How many went.
    fn move_to(&mut self, from: &Key, to: &Target) -> Result<usize, No> {
        let key: Key = (to.device.clone(), rapp_docs::doc_id(&to.path));
        if key == *from {
            return Ok(0);
        }
        let home = self.home.clone().expect("opened");
        let dir = home.join("docs-out").join(&key.0).join(&key.1);
        let mut last = files(&dir).filter_map(|f| f.file_name()?.to_str()?.split_once('-')?.0.parse::<u64>().ok()).max().unwrap_or(0);
        let (mut moved, mut gone) = (0, vec![]);
        // A pick, a putting back, a redo and a skip are about what is on the first one: they stay for it.
        let goes = |i: &Item| i.key() == *from && matches!(i.what, What::Edit { .. } | What::Note { .. });
        let theirs: Vec<usize> = (0..self.items.len()).filter(|&n| goes(&self.items[n])).collect();
        let mut failed = None;
        for n in theirs {
            let old = self.items[n].clone();
            if self.items.iter().any(|i| i.mid == old.mid && i.key() == key) {
                drop(std::fs::remove_file(&old.file));
                gone.push(n);
                continue;
            }
            last += 1;
            let again = old.state == How::Stuck && old.why.as_deref() == Some(crate::docs_moved::MOVED);
            let mut new = Item {
                device: to.device.clone(),
                addr: to.addr.clone(),
                term: to.term.clone(),
                path: to.path.clone(),
                // Not there yet: it may take in the next one of the same words.
                sent: false,
                // Refused as it was being moved away: it goes there as any other.
                state: if again { How::Waiting } else { old.state },
                why: if old.state == How::Stuck && !again { old.why.clone() } else { None },
                file: dir.join(format!("{last:08}-{}.json", old.mid)),
                ..old.clone()
            };
            if new.save().is_err() {
                failed = Some("cannot write");
                break;
            }
            // Both are there now: the next time takes it from here (above).
            self.items[n] = new;
            moved += 1;
            if matches!(std::fs::remove_file(&old.file), Err(e) if e.kind() != std::io::ErrorKind::NotFound) {
                failed = Some("cannot write");
                break;
            }
        }
        for n in gone.into_iter().rev() {
            self.items.remove(n);
        }
        // Only when it is empty.
        let _ = std::fs::remove_dir(home.join("docs-out").join(&from.0).join(&from.1));
        self.items.sort_by(|a, b| (a.key(), a.file.file_name()).cmp(&(b.key(), b.file.file_name())));
        failed.map_or(Ok(moved), Err)
    }

    /// `mid` goes, from the disk too.
    fn forget(&mut self, mid: &str) -> Result<(), No> {
        let Some(i) = self.items.iter().position(|i| i.mid == mid) else { return Ok(()) };
        match std::fs::remove_file(&self.items[i].file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err("cannot write"),
            _ => {}
        }
        if let Some(dir) = self.items[i].file.parent() {
            // Only when it is empty.
            let _ = std::fs::remove_dir(dir);
        }
        self.items.remove(i);
        Ok(())
    }
}

/// Whether `next` changes the words that `was` put there. What is around them, too: another paragraph may say the same.
fn goes_on(was: &DocEdit, next: &DocEdit) -> bool {
    let place = |e: &'_ DocEdit| (e.heading.clone(), e.before.clone(), e.after.clone());
    was.new.trim() == next.old.trim() && !was.new.trim().is_empty() && place(was) == place(next)
}

fn entries(dir: &Path) -> impl Iterator<Item = std::fs::DirEntry> {
    std::fs::read_dir(dir).into_iter().flatten().flatten()
}

fn dirs(dir: &Path) -> impl Iterator<Item = PathBuf> {
    entries(dir).filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path())
}

fn files(dir: &Path) -> impl Iterator<Item = PathBuf> {
    entries(dir).filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| e.path())
}

fn named(path: &Path, is: impl Fn(&str) -> bool) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(is)
}

/// Takes the files out of `dir` that nobody needed for long.
fn forget_old(dir: &Path) {
    let old = |f: &PathBuf| {
        let age = std::fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        age.is_some_and(|a| a > Duration::from_secs(MORE_DAYS * 24 * 60 * 60))
    };
    for f in files(dir).filter(old) {
        let _ = std::fs::remove_file(f);
    }
}

/// The changes, and the tasks that send them.
pub(crate) struct Out {
    kept: Mutex<Kept>,
    /// One task for each document that has some to go.
    tasks: Mutex<HashMap<Key, AbortHandle>>,
    /// Goes up when anything about them changes.
    changed: watch::Sender<u64>,
    /// Goes up when a device may take now what it did not.
    again: watch::Sender<u64>,
    /// How many each device has not got, as the app was told last.
    left: tokio::sync::Mutex<BTreeMap<String, usize>>,
    /// Documents another device keeps now (step 3 spec §11).
    pub(crate) moved: crate::docs_moved::State,
    /// The documents whose last change that was written was put together with what others wrote (step 3 spec §6.4).
    merged: Mutex<std::collections::HashSet<Key>>,
}

impl Default for Out {
    fn default() -> Self {
        Out {
            kept: Mutex::default(),
            tasks: Mutex::default(),
            changed: watch::channel(0).0,
            again: watch::channel(0).0,
            left: tokio::sync::Mutex::default(),
            moved: Default::default(),
            merged: Mutex::default(),
        }
    }
}

impl Out {
    pub(crate) fn changed(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn told(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// Something the app is told of a document is another now.
    pub(crate) fn poke(&self) {
        self.told();
    }

    /// Whether the last change of `key` that was written was put together with others' (step 3 spec §6.4).
    pub(crate) fn merged(&self, key: &Key) -> bool {
        self.merged.lock().unwrap().contains(key)
    }

    fn merge_told(&self, key: &Key, merged: bool) {
        let mut all = self.merged.lock().unwrap();
        if merged {
            all.insert(key.clone());
        } else {
            all.remove(key);
        }
    }

    /// Moves what waits for documents that another device keeps now, as far as that was not done (cut off, or the disk did not
    /// take it then), and sends it.
    pub(crate) async fn resettle(&self, hub: &Arc<Hub>) {
        let h = hub.clone();
        let work = move || {
            let mut kept = h.docs_out.kept.lock().unwrap();
            let home = h.at_home().0;
            kept.open(&home);
            let mut keys = vec![];
            for (from, to) in crate::docs_moved::settle(&home) {
                if kept.move_to(&from, &to).is_ok_and(|n| n > 0) {
                    keys.push((to.device.clone(), rapp_docs::doc_id(&to.path)));
                }
            }
            keys
        };
        let keys = tokio::task::spawn_blocking(work).await.unwrap_or_default();
        if !keys.is_empty() {
            self.told();
            tell_left(hub).await;
        }
        for key in keys {
            send(hub, key);
        }
    }

    /// What waits for the document `from` goes to `to` from now on (step 3 spec §11.4).
    pub(crate) async fn move_doc(&self, hub: &Arc<Hub>, from: &Key, to: Target) {
        if let Some(t) = self.tasks.lock().unwrap().remove(from) {
            t.abort();
        }
        let key: Key = (to.device.clone(), rapp_docs::doc_id(&to.path));
        let (h, from_key) = (hub.clone(), from.clone());
        let work = move || {
            let mut kept = h.docs_out.kept.lock().unwrap();
            kept.open(&h.at_home().0);
            kept.move_to(&from_key, &to)
        };
        // Not all of it, when the disk did not take it: the rest goes the next time (`resettle`).
        let _ = tokio::task::spawn_blocking(work).await;
        self.told();
        tell_left(hub).await;
        send(hub, key);
    }

    /// Before the document `key` moves away from a device that can be asked (back where it came from, step 3 spec §11.5), and
    /// once that device was told so: what was sent there and not answered yet is asked again, by its mid. What it wrote of
    /// that, it answers as before, and that is done here; the rest it refuses now, and goes along with the document. `Err`:
    /// why it could not be asked.
    pub(crate) async fn settle_sent(&self, hub: &Arc<Hub>, key: &Key) -> Result<(), String> {
        if let Some(t) = self.tasks.lock().unwrap().remove(key) {
            t.abort();
        }
        let sent: Vec<Item> = self.kept.lock().unwrap().of(key).filter(|i| i.sent && i.state == How::Waiting).cloned().collect();
        for item in sent {
            let r = timeout(SETTLE_WAIT, give(hub, &item)).await.map_err(|_| "offline".to_string())?;
            let end = match settled(&r) {
                None => continue,
                Some(End::Later(why)) => return Err(why),
                Some(end) => end,
            };
            let (h, k) = (hub.clone(), key.clone());
            let _ = tokio::task::spawn_blocking(move || h.docs_out.heard_of(&k, &item.mid, &end)).await;
        }
        Ok(())
    }

    /// A device lets itself be written to again.
    pub(crate) fn again(&self) {
        self.again.send_modify(|n| *n += 1);
    }

    pub(crate) fn stop_all(&self) {
        for (_, t) in self.tasks.lock().unwrap().drain() {
            t.abort();
        }
        self.moved.stop();
    }

    pub(crate) fn count(&self, key: &Key) -> Count {
        let kept = self.kept.lock().unwrap();
        let waiting = kept.of(key).filter(|i| i.state == How::Waiting).count();
        Count { waiting, stuck: kept.of(key).count() - waiting }
    }

    /// `text`, the copy of the document `key`, with what is not in it yet. None when that is nothing: there is no change, or
    /// the words it was made on are others by now.
    pub(crate) fn over(&self, key: &Key, text: &str) -> Option<String> {
        let mut kept = self.kept.lock().unwrap();
        let mut now = text.replace("\r\n", "\n");
        let mut any = false;
        // `done`: it may be in the copy. Then it is made only where all around it is as it was: else it is another paragraph that
        // says the same.
        let mut put = |edit: &DocEdit, done: bool| match apply_among(&now, &words(edit), if done { Among::UNKNOWN } else { Among::default() }) {
            Applied::New { text, .. } => {
                (now, any) = (text, true);
                true
            }
            _ => false,
        };
        // Those that are written there came first. One that does not fit any more is in the copy.
        kept.landing.retain(|l| l.key != *key || l.since.elapsed() < LANDING && put(&l.edit, true));
        for i in kept.of(key).filter(|i| i.state == How::Waiting) {
            if let What::Edit { edit } = &i.what {
                let there = i.sent && !edit.new.trim().is_empty() && text.replace("\r\n", "\n").contains(edit.new.trim());
                put(edit, there);
            }
        }
        any.then_some(now)
    }

    /// The first change of `key` that is to go. It may be there from then on: that is put down first, or a later change of the
    /// same words would be lost in it.
    fn turn(&self, key: &Key) -> Turn {
        let mut kept = self.kept.lock().unwrap();
        let Some(mut next) = kept.of(key).find(|i| i.state == How::Waiting).cloned() else {
            // Under the lock: one that comes now finds no task, and starts one.
            self.tasks.lock().unwrap().remove(key);
            return Turn::Over;
        };
        if !next.sent {
            next.sent = true;
            if next.save().is_err() {
                return Turn::Not(next.mid);
            }
            *kept.at(&next.mid).expect("just seen") = next.clone();
        }
        Turn::Send(Box::new(next))
    }

    /// The device answered `mid`.
    #[cfg(test)]
    fn heard(&self, mid: &str, end: &End) {
        self.heard_at(None, mid, end);
    }

    /// The device of `key` answered `mid`: nothing when that change is another document's by now (step 3 spec §11.4).
    fn heard_of(&self, key: &Key, mid: &str, end: &End) {
        self.heard_at(Some(key), mid, end);
    }

    fn heard_at(&self, key: Option<&Key>, mid: &str, end: &End) {
        let mut kept = self.kept.lock().unwrap();
        if key.is_some_and(|k| !kept.items.iter().any(|i| i.mid == mid && i.key() == *k)) {
            return;
        }
        let Some(item) = kept.at(mid) else { return };
        match end {
            End::Done { written } => {
                let landing = match &item.what {
                    What::Edit { edit } if *written => Some(Landing { key: item.key(), edit: edit.clone(), since: Instant::now() }),
                    _ => None,
                };
                kept.landing.extend(landing);
                if kept.forget(mid).is_err() {
                    // It is asked again after a restart, and answered the same.
                    kept.items.retain(|i| i.mid != mid);
                }
            }
            End::Later(why) => {
                if item.why.as_ref() == Some(why) {
                    return;
                }
                item.why = Some(why.clone());
            }
            End::Never(why) => {
                (item.state, item.why) = (How::Stuck, Some(why.clone()));
                let _ = item.save();
            }
        }
        drop(kept);
        self.told();
    }
}

fn words(e: &DocEdit) -> Edit {
    let DocEdit { heading, old, new, before, after } = e.clone();
    Edit { heading, old, new, before, after }
}

/// What the task of a document does next.
enum Turn {
    Send(Box<Item>),
    /// The disk does not take that this one goes.
    Not(String),
    /// Nothing is to go: it ends.
    Over,
}

/// What became of a change that was sent.
#[derive(Debug, PartialEq, Eq)]
enum End {
    /// The device has it: it goes from here. `written`: it is in the document now.
    Done { written: bool },
    /// Not now; why.
    Later(String),
    Never(String),
}

/// What an answer means (spec §7.2).
/// What a device that is being left says of one that was sent there and asked again (`settle_sent`). None: it goes along
/// with the document: refused as moved, or taken and not written yet (a note that waits for the file; it is not written
/// there any more).
fn settled(answer: &Result<Value>) -> Option<End> {
    if matches!(answer, Ok(v) if v["state"] == "waiting") {
        return None;
    }
    match end_of(answer) {
        End::Never(why) if why == crate::docs_moved::MOVED => None,
        end => Some(end),
    }
}

fn end_of(answer: &Result<Value>) -> End {
    let e = match answer {
        Ok(_) => return End::Done { written: true },
        Err(e) => e,
    };
    let said = why(e);
    match said.as_str() {
        "conflict" => End::Done { written: false },
        "busy" | "full" => End::Later(said),
        "write_off" | "component_off" => End::Later("off".into()),
        "unknown op" => End::Later("old".into()),
        "password required" | "bad password" | "password changed" | "not trusted" => End::Later("login".into()),
        w if w == "offline" || w == "no reply" || NOT_NOW.contains(&w) || NOT_UP.contains(&w) || w.starts_with(WORKER) => {
            End::Later(if w == "offline" { "offline" } else { "not now" }.into())
        }
        w => {
            // Why the document cannot be written (§4.2) says more than that it cannot.
            let more = e.downcast_ref::<Refused>().and_then(|r| r.reply["why"].as_str()).filter(|_| w == "unwritable");
            End::Never(more.unwrap_or(w).into())
        }
    }
}

/// Sends what is left from the last run. Called as the hub starts.
pub(crate) async fn start(hub: Arc<Hub>) {
    let h = hub.clone();
    let keys = tokio::task::spawn_blocking(move || {
        let mut kept = h.docs_out.kept.lock().unwrap();
        let home = h.at_home().0;
        kept.open(&home);
        // A move that was cut off is done now.
        for (from, to) in crate::docs_moved::settle(&home) {
            let _ = kept.move_to(&from, &to);
        }
        kept.items.iter().map(Item::key).collect::<std::collections::BTreeSet<Key>>()
    });
    let keys = keys.await.unwrap_or_default();
    crate::docs_moved::start(&hub);
    tell_left(&hub).await;
    for key in keys {
        send(&hub, key);
    }
}

/// `{"event":"docs_out","devices":{"<id>":3}}`, whenever another number of changes has not got to a device: the app has a way
/// to them also when their document cannot be opened any more. Nothing while there are none.
async fn tell_left(hub: &Hub) {
    // Held until the app has it: they are told in their order.
    let mut left = hub.docs_out.left.lock().await;
    let now = {
        let kept = hub.docs_out.kept.lock().unwrap();
        let mut n: BTreeMap<String, usize> = BTreeMap::new();
        kept.items.iter().for_each(|i| *n.entry(i.device.clone()).or_default() += 1);
        n
    };
    if *left != now {
        left.clone_from(&now);
        hub.emit(json!({"event": "docs_out", "devices": now}), &None).await;
    }
}

/// Sends what `key` has again, after it was stopped for a switch that did not happen.
pub(crate) fn send_again(hub: &Arc<Hub>, key: &Key) {
    send(hub, key.clone());
}

/// Starts sending what `key` has, unless that goes on.
fn send(hub: &Arc<Hub>, key: Key) {
    let mut tasks = hub.docs_out.tasks.lock().unwrap();
    tasks.entry(key.clone()).or_insert_with(|| tokio::spawn(run(hub.clone(), key)).abort_handle());
}

/// Sends the changes of one document, each when the one before it was answered.
async fn run(hub: Arc<Hub>, key: Key) {
    let out = &hub.docs_out;
    let (mut pause, mut wake, mut again) = (hub.pause_watch(), hub.net.wake.subscribe(), out.again.subscribe());
    pause.mark_unchanged();
    wake.mark_unchanged();
    let mut fails = 0;
    loop {
        // In the background nothing goes out.
        while hub.quiet() {
            if pause.wait_for(|p| !*p).await.is_err() {
                return;
            }
        }
        again.mark_unchanged();
        let (h, k) = (hub.clone(), key.clone());
        let (mid, end) = match tokio::task::spawn_blocking(move || h.docs_out.turn(&k)).await {
            Ok(Turn::Send(item)) => {
                let end = tokio::select! {
                    r = give(&hub, &item) => {
                        // Put together with what others wrote (step 3 spec §6.4): the app says so.
                        let merged = r.as_ref().is_ok_and(|v| v["merged"] == true);
                        if matches!(item.what, What::Edit { .. }) && r.is_ok() {
                            out.merge_told(&key, merged);
                        }
                        end_of(&r)
                    }
                    // Whether it still gets there does not show: it is sent again, and done once.
                    _ = roused(&hub, &mut pause, &mut wake) => {
                        fails = 0;
                        continue;
                    }
                };
                (item.mid, end)
            }
            Ok(Turn::Not(mid)) => (mid, End::Later("cannot write".into())),
            Ok(Turn::Over) | Err(_) => return,
        };
        let (h, k) = (hub.clone(), key.clone());
        let heard = move || {
            h.docs_out.heard_of(&k, &mid, &end);
            end
        };
        let Ok(end) = tokio::task::spawn_blocking(heard).await else { return };
        tell_left(&hub).await;
        let End::Later(why) = end else {
            fails = 0;
            continue;
        };
        let wait = if why == "login" { LOGIN_WAIT } else { Duration::from_secs(WAITS[fails.min(WAITS.len() - 1)]) };
        fails += 1;
        tokio::select! {
            _ = sleep(wait) => {}
            _ = roused(&hub, &mut pause, &mut wake) => fails = 0,
            _ = again.changed() => fails = 0,
        }
    }
}

/// Sends one change to its device, and gives the good answer.
async fn give(hub: &Hub, item: &Item) -> Result<Value> {
    let Ok(host) = hub.host(&item.device) else { bail!("no device") };
    let (term, path, mid, base) = (item.term.clone(), item.path.clone(), item.mid.clone(), item.base.clone());
    let ask = |op: Op| {
        let host = host.clone();
        async move { BESIDE.scope(true, hub.request(&host, &op)).await.map(|(_, r, _)| r) }
    };
    let op = match item.what.clone() {
        What::Edit { edit } => Op::DocPut { term, path, mid, base, edit: Some(edit), whole: None, exact: false, redo: None },
        What::Note { act } => Op::DocNote { term, path, mid, act },
        What::Pick { conflict, take } => Op::DocPick { term, path, mid, id: conflict, take },
        What::Restore { rev } => Op::DocRestore { term, path, mid, rev },
        What::Skip { of } => Op::DocSkip { term, path, mid, of },
        What::Redo { of } => {
            // The device knows what was overwritten. When it does not any more, it is back already.
            let asks = ask(Op::DocAsks { term: term.clone(), path: path.clone() }).await?;
            let Some(was) = asks["covered"].as_array().into_iter().flatten().find(|c| c["mid"] == of.as_str()) else { return Ok(asks) };
            let edit = serde_json::from_value::<DocEdit>(was.clone()).context("bad reply")?;
            Op::DocPut { term, path, mid, base, edit: Some(edit), whole: None, exact: false, redo: Some(of) }
        }
    };
    ask(op).await
}

/// `doc_hold` (step 3 spec §6.3): it goes to the device as it is said, and is not answered. The app says it again every 10
/// seconds while the person writes, and `off` once that is over; nothing of it is kept here.
pub(crate) async fn hold(hub: &Arc<Hub>, v: &Value) -> Result<()> {
    let a = asked(hub, v)?;
    // Nobody hears an answer to it: one that makes no sense is dropped.
    let Ok(part) = serde_json::from_value::<rapp_net::msg::DocPart>(v["part"].clone()) else { return Ok(()) };
    if part.old.trim().is_empty() || part.old.len() > EDIT_BYTES || part.heading.len() > EDIT_BYTES / 4 {
        return Ok(());
    }
    if hub.quiet() {
        return Ok(());
    }
    let op = Op::DocHold { term: a.term, path: a.path, part, off: v["off"] == true };
    let _ = timeout(HOLD_WAIT, BESIDE.scope(true, hub.request(&a.host, &op))).await;
    Ok(())
}

/// `doc_do`, `doc_out`, `doc_drop` and `doc_read`.
pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    match cmd {
        "doc_do" => {
            let r = take(hub, v).await;
            Ok(match r {
                Ok(mid) => json!({"event":"doc_do","ok":true,"mid":mid}),
                Err(e) => json!({"event":"doc_do","ok":false,"error":e}),
            })
        }
        "doc_out" => {
            let items = on_disk(hub, |kept| kept.items.iter().map(Item::told).collect::<Vec<Value>>()).await?;
            Ok(json!({"event":"doc_out","items":items}))
        }
        "doc_drop" => {
            let mid = v["mid"].as_str().context("missing mid")?.to_string();
            let gone = on_disk(hub, move |kept| kept.drop_it(&mid)).await?;
            hub.docs_out.told();
            tell_left(hub).await;
            Ok(match gone {
                Ok(()) => json!({"event":"doc_drop","ok":true}),
                Err(e) => json!({"event":"doc_drop","ok":false,"error":e}),
            })
        }
        _ => read(hub, v).await,
    }
}

/// `f` with the changes of the home there is now, where it may wait for the disk.
async fn on_disk<T: Send + 'static>(hub: &Arc<Hub>, f: impl FnOnce(&mut Kept) -> T + Send + 'static) -> Result<T> {
    let hub = hub.clone();
    let work = move || {
        let mut kept = hub.docs_out.kept.lock().unwrap();
        kept.open(&hub.at_home().0);
        f(&mut kept)
    };
    Ok(tokio::task::spawn_blocking(work).await?)
}

async fn take(hub: &Arc<Hub>, v: &Value) -> Result<String, No> {
    let a = asked(hub, v).map_err(|_| "bad_args")?;
    let what: What = serde_json::from_value(v["do"].clone()).map_err(|_| "bad_args")?;
    let base = v["base"].as_str().unwrap_or_default().to_string();
    if base.len() > 64 {
        return Err("bad_args");
    }
    let item = Item {
        mid: new_mid(&hub.name()),
        at: now_ms(),
        device: a.id.into(),
        addr: v["addr"].as_str().unwrap_or_default().into(),
        term: a.term,
        path: a.path,
        base,
        what,
        sent: false,
        state: How::Waiting,
        why: None,
        file: PathBuf::new(),
        size: 0,
    };
    let work = move |kept: &mut Kept| {
        let mut item = item;
        // Another device keeps it now (step 3 spec §11.4): a change and a note go there, as those that waited did.
        if matches!(item.what, What::Edit { .. } | What::Note { .. }) {
            let home = kept.home.clone().expect("opened");
            if let Some((_, to)) = crate::docs_moved::now_at(&crate::docs_moved::load(&home), &item.key()) {
                let to = to.target();
                (item.device, item.addr, item.term, item.path) = (to.device, to.addr, to.term, to.path);
            }
        }
        let key = item.key();
        kept.add(item).map(|mid| (mid, key))
    };
    let (mid, key) = on_disk(hub, work).await.map_err(|_| "cannot write")??;
    hub.docs_out.told();
    tell_left(hub).await;
    send(hub, key);
    Ok(mid)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The name of a new change: it is told from all others by it, on every device, for ever. It is a file's name, too.
fn new_mid(name: &str) -> String {
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).take(12).collect::<String>().to_ascii_lowercase();
    let name = if name.is_empty() { "phone" } else { &name };
    format!("{name}-{:x}-{:08x}", now_ms(), rand::random::<u32>())
}

/// Asks a device something about a document.
async fn read(hub: &Arc<Hub>, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let what = v["what"].as_str().context("missing what")?;
    let host = hub.host(id)?;
    let ask = |op: Op| async move { BESIDE.scope(true, hub.request(&host, &op)).await.map_err(|e| anyhow::anyhow!(why(&e))) };
    let mut r = if what == "list" {
        let (_, mut r, _) = ask(Op::DocList).await?;
        for d in r["docs"].as_array_mut().into_iter().flatten() {
            // One that was opened in no terminal needs a name for it in its address all the same.
            let term = d["term"].as_str().filter(|t| !t.is_empty()).unwrap_or(NO_TERM);
            d["addr"] = json!(res_addr::format(id, term, d["path"].as_str().unwrap_or_default()));
        }
        r
    } else {
        let a = asked(hub, v)?;
        let (term, path) = (a.term.clone(), a.path.clone());
        match what {
            "notes" => ask(Op::DocNotes { term, path }).await?.1,
            // Of step 3 each version says who and what it changed (step 3 spec §8.3); one of step 2 does not hear the `v`.
            "log" => ask(Op::DocLog { term, path, v: 3 }).await?.1,
            "asks" => ask(Op::DocAsks { term, path }).await?.1,
            "compare" => {
                let (ra, rb) = (v["a"].as_str().unwrap_or_default(), v["b"].as_str().unwrap_or_default());
                crate::docs_compare::read(hub, &a, ra, rb).await?
            }
            "version" => {
                let rev = v["rev"].as_str().filter(|r| r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit())).context("bad rev")?;
                let at = view_dir(&a.home).join(format!("{}-{}.md", rapp_docs::doc_id(&path), &rev[..16]));
                let (_, bytes) = version(hub, &a.host, Op::DocGet { term, path, rev: rev.into() }).await?;
                let dest = at.clone();
                tokio::task::spawn_blocking(move || write_private(&dest, &bytes)).await??;
                json!({"rev": rev, "path": at})
            }
            _ => bail!("bad what"),
        }
    };
    let r = r.as_object_mut().context("bad reply")?;
    r.remove("ok");
    let mut ev = json!({"event":"doc_read","id":id,"what":what});
    ev.as_object_mut().expect("an object").extend(std::mem::take(r));
    Ok(ev)
}

/// A version of a document, and its `rev`, from the device `host` with `op`, a `doc_get`.
pub(crate) async fn version(hub: &Hub, host: &crate::hosts::Host, op: Op) -> Result<(String, Vec<u8>)> {
    let get = async {
        let asked = BESIDE.scope(true, hub.request(host, &op)).await;
        let (mut s, head, _) = asked.map_err(|e| anyhow::anyhow!(why(&e)))?;
        let size = head["size"].as_u64().filter(|n| *n <= MOST_DOC).context("too big")?;
        let mut bytes = vec![0; size as usize];
        s.read_exact(&mut bytes).await.context("offline")?;
        let rev = rapp_docs::rev(&bytes);
        if head["rev"] != rev.as_str() {
            bail!("broken off");
        }
        Ok((rev, bytes))
    };
    timeout(GET_WAIT, get).await.context("offline")?
}

fn view_dir(home: &Path) -> PathBuf {
    home.join("docs-out").join("view")
}

/// Where the text goes that the app shows in the page `tag`: the copy with what is not in it yet.
pub(crate) fn view_path(home: &Path, tag: &str) -> PathBuf {
    let plain = !tag.is_empty() && tag.len() <= 40 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    view_dir(home).join(if plain { format!("{tag}.md") } else { format!("{}.md", &rapp_docs::rev(tag.as_bytes())[..16]) })
}

fn more_path(home: &Path, key: &Key) -> PathBuf {
    home.join("docs-out").join("more").join(&key.0).join(format!("{}.json", key.1))
}

/// What the device last said may be done with the document `key`; it stands while the device cannot be asked.
pub(crate) fn remembered(home: &Path, key: &Key) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(more_path(home, key)).ok()?).ok().filter(Value::is_object)
}

pub(crate) fn remember(home: &Path, key: &Key, more: Option<&Value>) {
    let at = more_path(home, key);
    match more {
        Some(more) => drop(write_private(&at, more.to_string().as_bytes())),
        None => drop(std::fs::remove_file(at)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "123456789";

    fn item(path: &str, what: Value) -> Item {
        let addr = res_addr::format(ID, "term:pty:work", path);
        serde_json::from_value(json!({"mid": new_mid("My iPhone"), "at": 1, "device": ID, "addr": addr, "term": "term:pty:work",
            "path": path, "base": "b", "do": what, "sent": false, "state": "waiting", "why": null}))
        .unwrap()
    }

    fn edit(old: &str, new: &str) -> Value {
        json!({"kind":"edit","edit":{"heading":"T","old":old,"new":new,"before":"","after":""}})
    }

    fn kept(home: &Path) -> Kept {
        let mut k = Kept::default();
        k.open(home);
        k
    }

    fn mids(k: &Kept) -> Vec<String> {
        k.items.iter().map(|i| i.mid.clone()).collect()
    }

    fn all_files(dir: &Path) -> Vec<PathBuf> {
        files(dir).chain(dirs(dir).flat_map(|d| all_files(&d))).collect()
    }

    #[test]
    fn saved_before_it_says_so() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        assert!(!home.path().join("docs-out").exists(), "looking leaves no trace");
        let mid = k.add(item("/a.md", edit("one", "two"))).unwrap();
        let there = all_files(&home.path().join("docs-out"));
        assert_eq!(there.len(), 1);
        let dir = home.path().join("docs-out").join(ID).join(rapp_docs::doc_id("/a.md"));
        assert_eq!(there[0], dir.join(format!("00000001-{mid}.json")));
        assert_eq!(kept(home.path()).items[0].what.text(), "two");
        // The disk does not take it: it is not taken here either.
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("docs-out"), "in the way").unwrap();
        let mut k = kept(other.path());
        assert_eq!(k.add(item("/a.md", edit("one", "two"))), Err("cannot write"));
        assert!(k.items.is_empty());
    }

    #[test]
    fn a_restart_has_them_all_in_order() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let mut given = vec![];
        for i in 0..12 {
            given.push(k.add(item("/a.md", edit(&format!("line {i}"), &format!("LINE {i}")))).unwrap());
        }
        k.add(item("/b.md", json!({"kind":"note","act":{"do":"add","kind":"note","quote":"q","text":"n"}}))).unwrap();
        // The first ones went; the numbers go on behind the last.
        for mid in given.drain(..3) {
            k.forget(&mid).unwrap();
        }
        given.push(k.add(item("/a.md", json!({"kind":"skip","of":"m"}))).unwrap());
        let again = kept(home.path());
        let key = item("/a.md", edit("a", "b")).key();
        assert_eq!(again.of(&key).map(|i| i.mid.clone()).collect::<Vec<_>>(), given);
        assert_eq!((again.items.len(), mids(&again).len()), (11, 11));
        // Another account's are its own.
        let other = tempfile::tempdir().unwrap();
        let mut k = again;
        k.open(other.path());
        assert!(k.items.is_empty());
    }

    #[test]
    fn the_same_paragraph_twice_is_one() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let first = k.add(item("/a.md", edit("one", "two"))).unwrap();
        let mut second = item("/a.md", edit("two\n", "three"));
        second.base = "later".into();
        assert_eq!(k.add(second).unwrap(), first);
        for k in [&k, &kept(home.path())] {
            let What::Edit { edit } = &k.items[0].what else { panic!() };
            assert_eq!((k.items.len(), edit.old.as_str(), edit.new.as_str(), k.items[0].base.as_str()), (1, "one", "three", "b"));
        }
        // As it was: nothing is left to go.
        assert_eq!(k.add(item("/a.md", edit("three", "one"))).unwrap(), first);
        assert!(k.items.is_empty() && all_files(home.path()).is_empty());

        // One that may be there already stays as it is, and so does one with something behind it.
        let first = k.add(item("/a.md", edit("one", "two"))).unwrap();
        k.at(&first).unwrap().sent = true;
        let second = k.add(item("/a.md", edit("two", "three"))).unwrap();
        assert_ne!(first, second);
        k.add(item("/a.md", json!({"kind":"skip","of":"m"}))).unwrap();
        assert_eq!(k.add(item("/a.md", edit("three", "four"))).map(|_| k.items.len()), Ok(4));
        // Other words, and another document.
        k.add(item("/a.md", edit("else", "x"))).unwrap();
        k.add(item("/b.md", edit("four", "x"))).unwrap();
        assert_eq!(k.items.len(), 6);
    }

    #[test]
    fn two_paragraphs_that_say_the_same_stay_two() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let at = |old: &str, new: &str, before: &str| json!({"kind":"edit","edit":{"heading":"T","old":old,"new":new,"before":before,"after":"\n"}});
        k.add(item("/a.md", at("Yes", "No", "one\n"))).unwrap();
        k.add(item("/a.md", at("No", "Yes", "five\n"))).unwrap();
        k.add(item("/a.md", at("Yes", "Yes, 12-20", "nine\n"))).unwrap();
        let texts: Vec<&str> = k.items.iter().map(|i| i.what.text()).collect();
        assert_eq!(texts, ["No", "Yes", "Yes, 12-20"]);
        k.add(item("/a.md", at("Yes, 12-20", "Yes, 12-21", "nine\n"))).unwrap();
        assert_eq!((k.items.len(), k.items[2].what.text()), (3, "Yes, 12-21"));
    }

    #[test]
    fn what_goes_is_what_is_kept() {
        let home = tempfile::tempdir().unwrap();
        let out = Out::default();
        *out.kept.lock().unwrap() = kept(home.path());
        let first = item("/a.md", edit("one", "two"));
        let key = first.key();
        let mid = out.kept.lock().unwrap().add(first).unwrap();
        let Turn::Send(goes) = out.turn(&key) else { panic!() };
        assert_eq!((goes.mid.as_str(), goes.sent, goes.what.text()), (mid.as_str(), true, "two"));
        // From then on another change of the same words is one of its own.
        let next = out.kept.lock().unwrap().add(item("/a.md", edit("two", "three"))).unwrap();
        assert_ne!(next, mid);
        out.heard(&mid, &End::Done { written: true });
        let Turn::Send(goes) = out.turn(&key) else { panic!() };
        assert_eq!(goes.what.text(), "three");
        out.heard(&next, &End::Done { written: true });
        assert!(matches!(out.turn(&key), Turn::Over));
    }

    /// What was written after a change that is given up is on the words from before it.
    #[test]
    fn what_followed_a_dropped_change() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let first = k.add(item("/a.md", edit("one", "two"))).unwrap();
        k.at(&first).unwrap().sent = true;
        k.add(item("/a.md", edit("two", "three"))).unwrap();
        k.drop_it(&first).unwrap();
        for k in [&k, &kept(home.path())] {
            let What::Edit { edit } = &k.items[0].what else { panic!() };
            assert_eq!((k.items.len(), edit.old.as_str(), edit.new.as_str()), (1, "one", "three"));
        }
    }

    /// The copy here has the change by now: it is not made once more, on another paragraph that says the same.
    #[test]
    fn a_change_that_landed_is_not_made_on_the_next_one() {
        let home = tempfile::tempdir().unwrap();
        let out = Out::default();
        *out.kept.lock().unwrap() = kept(home.path());
        let two = "## T\n\nto be said\n\nx\n\nto be said\n\ny\n";
        let what = json!({"kind":"edit","edit":{"heading":"T","old":"to be said","new":"said","before":"## T\n\n","after":"\n\nx\n\nto be said"}});
        let i = item("/a.md", what);
        let key = i.key();
        let mid = out.kept.lock().unwrap().add(i).unwrap();
        let done = two.replacen("to be said", "said", 1);
        assert_eq!(out.over(&key, two).as_deref(), Some(done.as_str()));
        out.heard(&mid, &End::Done { written: true });
        assert_eq!(out.over(&key, two).as_deref(), Some(done.as_str()), "the copy is the old one yet");
        assert_eq!(out.over(&key, &done), None);
        // And so before its answer is here.
        let what = json!({"kind":"edit","edit":{"heading":"T","old":"to be said","new":"said","before":"## T\n\n","after":"\n\nx\n\nto be said"}});
        let i = item("/b.md", what);
        let key = i.key();
        let mid = out.kept.lock().unwrap().add(i).unwrap();
        out.kept.lock().unwrap().at(&mid).unwrap().sent = true;
        assert_eq!(out.over(&key, two).as_deref(), Some(done.as_str()));
        assert_eq!(out.over(&key, &done), None);
    }

    #[cfg(unix)]
    #[test]
    fn one_that_cannot_be_read_now_stays() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        k.add(item("/a.md", edit("one", "two"))).unwrap();
        let file = k.items[0].file.clone();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        assert!(kept(home.path()).items.is_empty());
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(kept(home.path()).items.len(), 1);
    }

    #[test]
    fn five_hundred_and_no_more() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let one = item("/a.md", edit("one", "two"));
        k.items = (0..MOST - 1).map(|i| Item { mid: format!("m{i}"), sent: true, ..one.clone() }).collect();
        assert!(k.add(one.clone()).is_ok());
        assert_eq!(k.add(one.clone()), Err("queue_full"));
        k.items = vec![Item { size: MOST_BYTES, sent: true, ..one.clone() }];
        assert_eq!(k.add(one), Err("queue_full"));
    }

    #[test]
    fn a_half_written_file_is_left_out() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let a = k.add(item("/a.md", edit("one", "two"))).unwrap();
        let b = k.add(item("/a.md", edit("three", "four"))).unwrap();
        let (one, two) = (k.items[0].file.clone(), k.items[1].file.clone());
        let half = std::fs::read(&one).unwrap()[..40].to_vec();
        std::fs::write(&one, &half).unwrap();
        // One that is of another document is as good as broken.
        let stray = home.path().join("docs-out").join(ID).join("d_0000000000000000");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::copy(&two, stray.join("00000001-x.json")).unwrap();
        let mut k = kept(home.path());
        assert_eq!(mids(&k), std::slice::from_ref(&b));
        assert_eq!(std::fs::read(one.with_extension("json.bad")).unwrap(), half);
        assert!(stray.join("00000001-x.json.bad").exists());
        // The number of a broken one is not given again.
        let c = k.add(item("/a.md", edit("five", "six"))).unwrap();
        assert!(k.items[1].file.ends_with(format!("00000003-{c}.json")), "{:?}", k.items[1].file);
        let _ = a;
    }

    #[test]
    fn what_no_device_would_take_is_not_taken() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let long = "x".repeat(EDIT_BYTES);
        for bad in [
            edit("", "x"),
            edit(" \n", "x"),
            edit("a", &long),
            json!({"kind":"note","act":{"do":"reply","text":"x"}}),
            json!({"kind":"note","act":{"do":"add","quote":"q".repeat(1001)}}),
            json!({"kind":"note","act":{"do":"add","quote":"q","text":"字".repeat(4001)}}),
            json!({"kind":"pick","conflict":"c","take":"all"}),
            json!({"kind":"redo","of":""}),
        ] {
            assert_eq!(k.add(item("/a.md", bad.clone())), Err("bad_args"), "{bad}");
        }
        assert!(k.add(item("/a.md", json!({"kind":"note","act":{"do":"add","quote":"q","text":"字".repeat(4000)}}))).is_ok());
        assert!(k.add(item("/a.md", edit("a", &long[1..]))).is_ok());
    }

    #[test]
    fn an_answer_says_what_becomes_of_it() {
        let refused = |r: Value| end_of(&Err(Refused { error: r["error"].as_str().unwrap().into(), reply: r.clone() }.into()));
        assert_eq!(end_of(&Ok(json!({"ok":true}))), End::Done { written: true });
        assert_eq!(refused(json!({"error":"conflict"})), End::Done { written: false });
        for (said, why) in [
            ("busy", "busy"), ("full", "full"), ("not ready", "not now"), ("write_off", "off"), ("component_off", "off"),
            ("unknown op", "old"), ("password required", "login"), ("terminal worker unreachable: x", "not now"),
        ] {
            assert_eq!(refused(json!({"error": said})), End::Later(why.into()), "{said}");
        }
        assert_eq!(end_of(&Err(anyhow::anyhow!("timed out"))), End::Later("offline".into()));
        for said in ["too big", "denied", "not handed over", "no session", "gone", "bad_args", "no_place", "overlap", "no_note"] {
            assert_eq!(refused(json!({"error": said})), End::Never(said.into()));
        }
        assert_eq!(refused(json!({"error":"unwritable","why":"vault"})), End::Never("vault".into()));
    }

    /// Step 3 §11.4: what waits for a document that another device keeps now goes there, once, also when that was cut off.
    #[test]
    fn what_waits_moves_once_even_when_cut_off() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let a = k.add(item("/a.md", edit("one", "two"))).unwrap();
        k.at(&a).unwrap().sent = true;
        let b = k.add(item("/a.md", json!({"kind":"note","act":{"do":"add","kind":"note","quote":"q","text":"n"}}))).unwrap();
        k.add(item("/b.md", edit("x", "y"))).unwrap();
        let from = item("/a.md", edit("a", "b")).key();
        let to = Target { device: "234567891".into(), addr: "rapp://234567891/term:pty:none/e/a.md".into(), term: NO_TERM.into(), path: "/e/a.md".into() };
        // Cut off after the first one was written there: it is there and here.
        let there = home.path().join("docs-out").join(&to.device).join(rapp_docs::doc_id(&to.path));
        std::fs::create_dir_all(&there).unwrap();
        let mut copy = k.items[0].clone();
        (copy.device, copy.path, copy.addr) = (to.device.clone(), to.path.clone(), to.addr.clone());
        copy.file = there.join(format!("00000001-{a}.json"));
        copy.save().unwrap();
        let mut k = kept(home.path());
        assert_eq!(k.items.len(), 4);
        k.move_to(&from, &to).unwrap();
        for k in [&k, &kept(home.path())] {
            let new_key = (to.device.clone(), rapp_docs::doc_id(&to.path));
            let moved: Vec<&Item> = k.of(&new_key).collect();
            assert_eq!(moved.iter().map(|i| i.mid.clone()).collect::<Vec<_>>(), [a.clone(), b.clone()]);
            assert!(moved.iter().all(|i| i.path == "/e/a.md" && i.addr == to.addr && i.base == "b"));
            assert_eq!(k.of(&from).count(), 0);
            assert_eq!(k.items.len(), 3, "the other document stays");
        }
        assert!(!home.path().join("docs-out").join(ID).join(&from.1).exists());
        // Again: nothing more to do.
        assert_eq!(k.move_to(&from, &to), Ok(0));
    }

    /// A sending that was cut off by a switch still hears its answer: it is not about the change that moved.
    #[test]
    fn an_answer_for_where_it_was_leaves_what_moved() {
        let home = tempfile::tempdir().unwrap();
        let out = Out::default();
        *out.kept.lock().unwrap() = kept(home.path());
        let first = item("/a.md", edit("one", "two"));
        let from = first.key();
        let mid = out.kept.lock().unwrap().add(first).unwrap();
        let to = Target { device: "234567891".into(), addr: "rapp://234567891/term:pty:none/e/a.md".into(), term: NO_TERM.into(), path: "/e/a.md".into() };
        out.kept.lock().unwrap().move_to(&from, &to).unwrap();
        out.heard_of(&from, &mid, &End::Done { written: true });
        out.heard_of(&from, &mid, &End::Never("moved".into()));
        let k = out.kept.lock().unwrap();
        assert_eq!((k.items.len(), k.items[0].state, k.items[0].path.as_str()), (1, How::Waiting, "/e/a.md"));
    }

    /// Only a change and a note go to the device that keeps it now: the rest are about what is on the first one.
    #[test]
    fn what_is_of_the_first_one_stays_there() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        for what in [edit("one", "two"), json!({"kind":"pick","conflict":"c","take":"mine"}), json!({"kind":"restore","rev":"r"}),
            json!({"kind":"redo","of":"m"}), json!({"kind":"skip","of":"m"}), json!({"kind":"note","act":{"do":"add","kind":"note","quote":"q","text":"n"}})] {
            k.add(item("/a.md", what)).unwrap();
        }
        let from = item("/a.md", edit("a", "b")).key();
        let to = Target { device: "234567891".into(), addr: "a".into(), term: NO_TERM.into(), path: "/e/a.md".into() };
        assert_eq!(k.move_to(&from, &to), Ok(2));
        let kinds = |key: &Key| k.of(key).map(|i| i.what.kind()).collect::<Vec<_>>();
        assert_eq!(kinds(&from), ["pick", "restore", "redo", "skip"]);
        assert_eq!(kinds(&("234567891".into(), rapp_docs::doc_id("/e/a.md"))), ["edit", "note"]);
    }

    /// Refused while it was being moved away (step 3 spec §11.5): where it goes now it is sent again, as any other (review of
    /// the merge, item 12). Stuck for another reason, it stays so.
    #[test]
    fn refused_as_moved_goes_again_there() {
        let home = tempfile::tempdir().unwrap();
        let mut k = kept(home.path());
        let a = k.add(item("/a.md", edit("one", "two"))).unwrap();
        let b = k.add(item("/a.md", edit("three", "four"))).unwrap();
        for (mid, why) in [(&a, "moved"), (&b, "vault")] {
            let i = k.at(mid).unwrap();
            (i.state, i.why, i.sent) = (How::Stuck, Some(why.into()), true);
        }
        let from = item("/a.md", edit("a", "b")).key();
        let to = Target { device: "234567891".into(), addr: "a".into(), term: NO_TERM.into(), path: "/e/a.md".into() };
        assert_eq!(k.move_to(&from, &to), Ok(2));
        let new_key = ("234567891".to_string(), rapp_docs::doc_id("/e/a.md"));
        let states: Vec<(String, How, Option<String>)> = k.of(&new_key).map(|i| (i.mid.clone(), i.state, i.why.clone())).collect();
        assert_eq!(states, [(a, How::Waiting, None), (b, How::Stuck, Some("vault".into()))]);
    }

    /// Asked again before the document moves away from a device (step 3 spec §11.5): refused as moved, or taken and not
    /// written yet (a note that waits for the file), it goes along; what it did is done here (second review of the merge).
    #[test]
    fn what_goes_along_when_asked_again() {
        let moved = Refused { error: "moved".into(), reply: json!({"ok":false,"error":"moved","to":{"device":"2"}}) };
        assert_eq!(settled(&Err(moved.into())), None);
        assert_eq!(settled(&Ok(json!({"ok":true,"state":"waiting"}))), None);
        assert_eq!(settled(&Ok(json!({"ok":true,"n":3}))), Some(End::Done { written: true }));
        assert_eq!(settled(&Err(anyhow::anyhow!("timed out"))), Some(End::Later("offline".into())));
    }

    #[test]
    fn a_change_has_a_name_of_its_own() {
        let mids: std::collections::HashSet<String> = (0..1000).map(|_| new_mid("峻哥的 iPhone 17 Pro Max")).collect();
        assert_eq!(mids.len(), 1000);
        assert!(mids.iter().all(|m| m.starts_with("iphone17prom-") && m.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')), "{mids:?}");
        assert!(new_mid("手机").starts_with("phone-"));
        let home = Path::new("/h");
        assert!(view_path(home, "r1").ends_with("docs-out/view/r1.md"));
        assert_eq!(view_path(home, "../../x").parent(), view_path(home, "r1").parent());
    }
}
