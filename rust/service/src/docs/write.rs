//! The one way a document is written (step 2 spec §6): by another device, a command, a version put back, a note.
//!
//! What is there is kept as a version first. Then the new file and the old one change places (`swap`), and the old one is
//! looked at: if somebody wrote it in between, that is kept too, and the change is made again on it. So nothing anybody
//! wrote is lost, whoever was first.

use super::place::{self, No};
use super::store::{Kept, Sign};
use super::swap::{self, SwapErr};
use super::watch::{DocState, Now, Shared, MAX_BYTES};
use super::{Docs, Who};
use crate::res::local::{now_ms, open_file};
use rapp_docs::edit::{self, Applied, Edit};
use rapp_docs::log::How;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{ErrorKind, Read, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// How often a change is made again on what somebody wrote in between.
const ROUNDS: usize = 5;
/// And how often while nobody's words are lost by that, which ends when the other one makes a pause.
const MORE: usize = 50;
/// So many of what was there in between are remembered.
const KEPT: usize = 8;
/// How often it is tried to put back what they wrote after that.
const BACK: usize = 50;
/// And how often more, a while later each, when the file is in use; then it goes back when the service starts again.
const AGAIN: usize = 5;
/// An empty file is given this much to be filled: some programs empty one before they write it.
const EMPTY: Duration = Duration::from_secs(1);

/// What is to become of a document.
pub enum Next {
    Write(Vec<u8>),
    /// It is as it should be.
    Same,
    /// It cannot be done to it as it is now; what the caller wants to know of that.
    Conflict(Value),
}

/// What became of it.
#[derive(Debug, PartialEq)]
pub enum Wrote {
    Done { n: u64, rev: String },
    Same { n: u64, rev: String },
    /// Nothing was written. Null: somebody else wrote each time in between.
    Conflict(Value),
    /// Git, or somebody else, is at work on it: later.
    Busy,
    /// What there is cannot be kept, so nothing is written.
    Full,
    No(No),
    Gone,
    /// Documents may not be written (any more).
    Off,
    /// It is kept on another computer now (step 3 spec §11.5), also when that came while this one waited.
    Moved(rapp_net::msg::DocTo),
}

pub struct Job<'a> {
    /// Links followed.
    pub real: &'a Path,
    pub mid: Option<&'a str>,
    pub who: &'a Who,
    /// It is the `.note.md` beside a document: only notes write one, and it need not be there yet.
    pub companion: bool,
    /// Its answer is kept by the one that asked, once all of it is done: a merge that keeps copies too (step 3 spec §6.2).
    /// Cut short before that, the change is done again when it is asked again.
    pub later: bool,
}

/// The waits; a test has shorter ones.
#[derive(Clone, Copy)]
pub(super) struct Waits {
    /// A file that changed less than this ago may be in the middle of being written.
    pub quiet: Duration,
    /// It is read all the same after this.
    pub most: Duration,
    /// The old file is looked at again after this: a program may have had it open.
    pub late: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        Waits { quiet: Duration::from_millis(40), most: Duration::from_millis(300), late: Duration::from_secs(2) }
    }
}

/// What the writes share.
#[derive(Default)]
pub(super) struct Writing {
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    pub waits: Mutex<Waits>,
    /// Folders on disks that cannot swap files.
    no_swap: Mutex<HashSet<PathBuf>>,
    #[cfg(test)]
    pub hook: Mutex<Option<Hook>>,
    /// What a swap does instead, when it says (tests): fails as it can on Windows.
    #[cfg(test)]
    pub fake_swap: Mutex<Option<FakeSwap>>,
    recovered: AtomicBool,
    asks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

/// Between which steps a test does something; `true`: the service dies there.
#[cfg(test)]
type Hook = Box<dyn FnMut(Step) -> bool + Send>;

/// Given `temp` and the document; None: the real swap.
#[cfg(test)]
type FakeSwap = Box<dyn FnMut(&Path, &Path) -> Option<Result<(), SwapErr>> + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// What there is and what is to be are kept.
    Kept,
    /// The new file is there, beside the old one.
    Made,
    /// They changed places.
    Swapped,
    /// The old one was looked at, and is what it was.
    Looked,
    /// There is a line for the new version.
    Logged,
    /// The answer is kept.
    Answered,
}

impl Writing {
    /// Who holds it is the only one to write the document at `path`, or to take in what it is.
    pub fn lock(&self, path: &Path) -> Arc<Mutex<()>> {
        let mut locks = self.locks.lock().unwrap();
        locks.retain(|_, l| Arc::strong_count(l) > 1);
        locks.entry(path.into()).or_default().clone()
    }

    /// Who holds it is the only one to answer a change of the document at `path`, from looking whether it was answered to
    /// keeping the answer. Taken before [`Writing::lock`].
    pub fn asked(&self, path: &Path) -> Arc<Mutex<()>> {
        let mut locks = self.asks.lock().unwrap();
        locks.retain(|_, l| Arc::strong_count(l) > 1);
        locks.entry(path.into()).or_default().clone()
    }

    /// Whether the disk of `path` was found not to swap files.
    pub fn cannot(&self, path: &Path) -> bool {
        path.parent().is_some_and(|d| self.no_swap.lock().unwrap().contains(d))
    }

    /// The files at `temp` and `real` change places (`swap::swap`), once nobody is in the way (`swap::patiently`).
    fn swap(&self, temp: &Path, real: &Path) -> Result<(), SwapErr> {
        swap::patiently(|| {
            #[cfg(test)]
            if let Some(r) = self.fake_swap.lock().unwrap().as_mut().and_then(|f| f(temp, real)) {
                return r;
            }
            swap::swap(temp, real)
        })
    }

    #[cfg(test)]
    fn dies(&self, step: Step) -> bool {
        self.hook.lock().unwrap().as_mut().is_some_and(|h| h(step))
    }

    #[cfg(not(test))]
    fn dies(&self, _: Step) -> bool {
        false
    }
}

/// A panic elsewhere left nothing half done that the files do not tell.
pub(super) fn hold(lock: &Mutex<()>) -> MutexGuard<'_, ()> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// One swap, from before it until the old file is thrown away, in `docs/work/`: enough to know after a crash what happened.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Flight {
    path: PathBuf,
    /// Where the new file is, and after the swap the old one.
    temp: PathBuf,
    /// What was there; None: nothing.
    from: Option<String>,
    to: String,
    how: How,
    by: Option<String>,
    mid: Option<String>,
    /// Who it is of besides (step 3 spec §8.1); not written when not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    term: Option<String>,
    #[serde(default, rename = "from_device", skip_serializing_if = "Option::is_none")]
    from_device: Option<String>,
    /// [Job::later].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    later: bool,
    at: u64,
    stage: Stage,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Stage {
    /// The new file is being made.
    Making,
    /// It is whole, and may have been swapped.
    Ready,
    /// All is done; the old file waits to be looked at once more.
    Done,
}

/// The old file after a swap.
struct Old {
    /// Its line in `docs/work/`.
    work: PathBuf,
    flight: Flight,
    bytes: Vec<u8>,
}

/// Why a file did not get to its place. Nothing was changed.
enum Not {
    /// Where there was none there is one now.
    There,
    Wrote(Wrote),
    /// The service died (tests).
    Died,
}

impl From<Wrote> for Not {
    fn from(w: Wrote) -> Not {
        Not::Wrote(w)
    }
}

impl Docs {
    /// Writes a document: `make` gets what it is now and says what it is to be; when somebody writes in between, it is
    /// asked again. Blocks. The answer to `mid` is kept once it is written.
    pub(super) fn write(&self, job: &Job, make: &mut dyn FnMut(&[u8]) -> Next) -> Wrote {
        let lock = self.shared.writing.lock(job.real);
        let _mine = hold(&lock);
        self.shared.write_held(job, make)
    }

    /// [`Docs::write`] for a whole document (step 3 spec §5.3): what several wrote at once is merged sentence by sentence.
    pub(super) fn write_whole(&self, job: &Job, make: &mut dyn FnMut(&[u8]) -> Next) -> Wrote {
        let lock = self.shared.writing.lock(job.real);
        let _mine = hold(&lock);
        self.shared.write_held_as(job, make, true)
    }

    /// Makes a document that is not there yet; None: there is one. Blocks.
    pub(super) fn write_new(&self, job: &Job, bytes: &[u8]) -> Option<Wrote> {
        let lock = self.shared.writing.lock(job.real);
        let _mine = hold(&lock);
        if let Err(no) = self.shared.allowed(job.real, job.companion) {
            return Some(no);
        }
        match self.shared.exchange(job, None, bytes) {
            Ok(_) => Some(self.shared.written(job, bytes, None, None)),
            Err(Not::There) => None,
            Err(Not::Wrote(no)) => Some(no),
            Err(Not::Died) => Some(Wrote::Busy),
        }
    }
}

impl Shared {
    /// The document at `path` was found to be `bytes`, not written by us. `changed_ms`: when nobody was looking, when the file
    /// says it changed. Its lock is held.
    pub fn saw(&self, path: &Path, bytes: &[u8], changed_ms: Option<u64>) -> Kept {
        let last = self.store.rows(path, now_ms()).pop();
        let before = last.and_then(|r| self.store.content(path, &r.rev));
        let kept = self.store.note(path, bytes, now_ms(), changed_ms);
        if kept.new {
            self.overwritten(path, before.as_deref(), bytes);
        }
        kept
    }

    /// Whether `path` may be written, as things are now.
    fn allowed(&self, path: &Path, companion: bool) -> Result<(), Wrote> {
        if !*self.write.borrow() {
            return Err(Wrote::Off);
        }
        if self.writing.cannot(path) {
            return Err(Wrote::No(No::Fs));
        }
        let (home, data) = (rapp_net::config::user_home().ok_or(Wrote::No(No::Place))?, self.data());
        // A link may have taken the place of the file, or of a folder on the way to it.
        let there = std::fs::canonicalize(path).ok();
        if there.as_deref().is_some_and(|p| p != path) || there.is_none() && std::fs::canonicalize(path.parent().unwrap_or(path)).ok().as_deref() != path.parent() {
            return Err(Wrote::Gone);
        }
        let may = if companion { place::check(path, &home, &data, true) } else { place::may(path, &home, &data) };
        may.map_err(Wrote::No)
    }

    /// Why nobody may write the document at `real`, as far as that can be told now.
    pub fn why(&self, real: &Path) -> Option<&'static str> {
        let found = self.allowed(real, false).and_then(|()| match std::fs::read(real) {
            Ok(b) => place::content(&b).map_err(Wrote::No),
            Err(_) => Ok(()),
        });
        match found {
            Err(Wrote::Off) => Some("off"),
            Err(Wrote::No(no)) => Some(no.as_str()),
            _ => None,
        }
    }

    /// The data root.
    pub fn data(&self) -> PathBuf {
        self.home.parent().unwrap_or(&self.home).to_path_buf()
    }

    fn write_held(self: &Arc<Self>, job: &Job, make: &mut dyn FnMut(&[u8]) -> Next) -> Wrote {
        self.write_held_as(job, make, false)
    }

    /// `sentences`: what several wrote at once is put together sentence by sentence, as a whole document is merged.
    fn write_held_as(self: &Arc<Self>, job: &Job, make: &mut dyn FnMut(&[u8]) -> Next, sentences: bool) -> Wrote {
        if let Err(no) = self.allowed(job.real, job.companion) {
            return no;
        }
        // Kept on another computer now (step 3 spec §11.5), also when that came while this waited: nothing asked for is
        // written, of the document or of its notes. What somebody else wrote is still taken in.
        if job.who.how != How::External {
            let doc = if job.companion { place::doc_of(job.real) } else { Some(job.real.to_path_buf()) };
            if let Some(to) = doc.and_then(|d| self.moved_to(&d)) {
                return Wrote::Moved(to);
            }
        }
        if self.store.takes_no_more() {
            return Wrote::Full;
        }
        if place::repo_busy(job.real, SystemTime::now()) {
            return Wrote::Busy;
        }
        // What there is, and what is thought to be in the file. They differ while somebody else's words are out of it.
        let mut base = match self.read_quiet(job.real) {
            Ok(None) if !job.companion => return Wrote::Gone,
            Ok(b) => b,
            Err(no) => return no,
        };
        if let Some(b) = &base {
            if let Err(no) = place::content(b) {
                return Wrote::No(no);
            }
            if !self.saw(job.real, b, changed_ms(job.real)).stored {
                return Wrote::Full;
            }
        }
        let mut there = base.clone();
        // The file with their words, while ours is in its place.
        let mut theirs: Option<Old> = None;
        // What several wrote at once, when no file has all of it: it is to be written though `make` has nothing more to change.
        let mut whole: Option<Vec<u8>> = None;
        // What was in the file for a moment.
        let mut ours: Vec<Vec<u8>> = vec![];
        for round in 0..MORE {
            if round >= ROUNDS && whole.is_none() {
                break;
            }
            let all = whole.take().and_then(|all| match make(&all) {
                Next::Write(b) => Some(b),
                Next::Same => Some(all),
                Next::Conflict(_) => None,
            });
            let next = match all.map_or_else(|| make(base.as_deref().unwrap_or_default()), Next::Write) {
                Next::Write(b) if Some(&b) == base.as_ref() => Err(Next::Same),
                Next::Write(b) if b.len() as u64 > MAX_BYTES => {
                    self.put_back(job.real, theirs, there.as_deref().unwrap_or_default());
                    return Wrote::No(No::TooBig);
                }
                Next::Write(b) => Ok(b),
                other => Err(other),
            };
            let bytes = match next {
                Ok(b) => b,
                Err(end) => {
                    if theirs.is_none() && matches!(end, Next::Conflict(_)) {
                        // Perhaps it was read in the middle of being written.
                        match self.read_quiet(job.real) {
                            Ok(Some(now)) if Some(&now) != base.as_ref() && place::content(&now).is_ok() => {
                                self.saw(job.real, &now, None);
                                (base, there) = (Some(now.clone()), Some(now));
                                continue;
                            }
                            _ => {}
                        }
                    }
                    let had = theirs.is_some();
                    if !self.put_back(job.real, theirs.take(), there.as_deref().unwrap_or_default()) && had && matches!(end, Next::Same) {
                        // What is as it should be is theirs, and another file took its place before it went back (Windows):
                        // the change is made again on that.
                        match self.read_quiet(job.real) {
                            Ok(Some(now)) if place::content(&now).is_ok() => {
                                self.saw(job.real, &now, None);
                                (base, there) = (Some(now.clone()), Some(now));
                                continue;
                            }
                            _ => return Wrote::Busy,
                        }
                    }
                    return self.unwritten(job, end);
                }
            };
            let old = match self.exchange(job, there.as_deref(), &bytes) {
                Ok(old) => old,
                Err(Not::Died) => return Wrote::Busy,
                Err(Not::There) => {
                    // Another file took the place (Windows; or where there was none). Words of theirs that are out of the file
                    // go back first, onto that one: what is read next has them.
                    self.put_back(job.real, theirs.take(), there.as_deref().unwrap_or_default());
                    let Ok(Some(now)) = self.read_quiet(job.real) else { return Wrote::Busy };
                    if let Err(no) = place::content(&now) {
                        return Wrote::No(no);
                    }
                    self.saw(job.real, &now, None);
                    (base, there) = (Some(now.clone()), Some(now));
                    continue;
                }
                Err(Not::Wrote(no)) => {
                    self.put_back(job.real, theirs, there.as_deref().unwrap_or_default());
                    return no;
                }
            };
            if old.as_ref().map(|o| &o.bytes) == there.as_ref() {
                if self.writing.dies(Step::Looked) {
                    return Wrote::Busy;
                }
                return self.written(job, &bytes, old, theirs);
            }
            let Some(old) = old else { return Wrote::Busy };
            // Somebody wrote in between. Their file is ours to read now, and what is in its place is without their words.
            if let Err(no) = place::content(&old.bytes) {
                self.saw(job.real, &old.bytes, None);
                self.put_back(job.real, Some(old), &bytes);
                return Wrote::No(no);
            }
            self.saw(job.real, &old.bytes, None);
            if theirs.is_some() {
                // It may be written on one of ours in which the words of the one before were missing: on that which it left
                // as it was, but for what it put in.
                ours.extend(there.take());
                if ours.len() > KEPT {
                    ours.remove(0);
                }
                let on = ours.iter().rev().min_by_key(|o| change(&lines(o), &lines(&old.bytes)).0.len());
                whole = on.and_then(|on| if sentences { both_sentences(on, &old.bytes, &bytes) } else { both(on, &old.bytes, &bytes) });
            }
            (base, there) = (Some(old.bytes.clone()), Some(bytes));
            if let Some(before) = theirs.replace(old) {
                self.later(before);
            }
        }
        self.put_back(job.real, theirs, there.as_deref().unwrap_or_default());
        Wrote::Conflict(Value::Null)
    }

    /// The answer when `make` wanted nothing written.
    fn unwritten(&self, job: &Job, end: Next) -> Wrote {
        if let Next::Conflict(v) = end {
            return Wrote::Conflict(v);
        }
        let last = self.store.rows(job.real, now_ms()).pop();
        let Some(last) = last else { return Wrote::Gone };
        if let Some(mid) = job.mid.filter(|_| !job.later) {
            let _ = self.store.answer(job.real, mid, now_ms(), &done(last.n, &last.rev));
        }
        Wrote::Same { n: last.n, rev: last.rev }
    }

    /// `bytes` are in the file, and nobody's words are out of it.
    fn written(self: &Arc<Self>, job: &Job, bytes: &[u8], old: Option<Old>, theirs: Option<Old>) -> Wrote {
        let kept = match job.who.how {
            // Somebody else's words, put where they belong.
            How::External => self.saw(job.real, bytes, None),
            how => self.store.add_signed(job.real, bytes, now_ms(), how, sign_of(job.who, job.mid)),
        };
        if self.writing.dies(Step::Logged) {
            return Wrote::Busy;
        }
        if let Some(mid) = job.mid.filter(|_| !job.later) {
            let _ = self.store.answer(job.real, mid, now_ms(), &done(kept.n, &kept.rev));
        }
        if self.writing.dies(Step::Answered) {
            return Wrote::Busy;
        }
        for o in [old, theirs].into_iter().flatten() {
            self.later(o);
        }
        self.tell(job.real, &kept, bytes);
        Wrote::Done { n: kept.n, rev: kept.rev }
    }

    /// Those who watch the document hear of the version just written at once.
    fn tell(&self, path: &Path, kept: &Kept, bytes: &[u8]) {
        self.told(path, |now| {
            *now = Now {
                doc: kept.doc.clone(),
                epoch: kept.epoch.clone(),
                n: kept.n,
                rev: kept.rev.clone(),
                size: bytes.len() as u64,
                at: kept.at,
                state: DocState::Ok,
            }
        });
        self.touched.add(path);
    }

    /// Puts `bytes` in the place of the document, and gives the file that was there; `there`: what it is thought to be, None:
    /// nothing.
    fn exchange(self: &Arc<Self>, job: &Job, there: Option<&[u8]>, bytes: &[u8]) -> Result<Option<Old>, Not> {
        let real = job.real;
        if there.is_some() {
            self.store.hold(real, bytes).map_err(not_written)?;
        }
        if self.writing.dies(Step::Kept) {
            return Err(Not::Died);
        }
        let name = format!("{}-{}", rapp_docs::doc_id(&real.to_string_lossy()), rapp_net::crypto::random_hex(8));
        let work = self.store.dir().join("work").join(format!("{name}.json"));
        let mut flight = Flight {
            path: real.into(),
            temp: self.store.dir().join("tmp").join(format!("{name}.tmp")),
            from: there.map(rapp_docs::rev),
            to: rapp_docs::rev(bytes),
            how: job.who.how,
            by: job.who.name.clone(),
            mid: job.mid.map(String::from),
            term: job.who.term.clone(),
            from_device: job.who.from.clone(),
            later: job.later,
            at: now_ms(),
            stage: Stage::Ready,
        };
        let r = match self.fly(job, there.is_some(), bytes, &work, &mut flight) {
            // The data root is on another disk: beside the document, and there it is known of before it is made.
            Err(Not::Wrote(Wrote::No(No::Fs))) if !self.writing.cannot(real) => {
                let _ = std::fs::remove_file(&flight.temp);
                flight.temp = real.with_file_name(format!(".rapp-{}.tmp", rapp_net::crypto::random_hex(8)));
                flight.stage = Stage::Making;
                self.save_flight(&work, &flight).map_err(not_written)?;
                flight.stage = Stage::Ready;
                self.fly(job, there.is_some(), bytes, &work, &mut flight)
            }
            r => r,
        };
        match r {
            Err(Not::Died) => return Err(Not::Died),
            Err(no) => {
                let out = swap::taken_out(&flight.temp);
                if out == flight.temp {
                    let _ = std::fs::remove_file(&flight.temp);
                    let _ = std::fs::remove_file(&work);
                } else if matches!(no, Not::There) && there.is_some() {
                    // Windows: the old one was taken out, and somebody else's file took its place before ours did. Ours is
                    // not needed; the old one is looked at like any that was swapped out, and the change made again.
                    let _ = std::fs::remove_file(&flight.temp);
                    let bytes = std::fs::read(&out).unwrap_or_default();
                    self.later(Old { work, flight: Flight { temp: out, ..flight }, bytes });
                }
                // If not, the old one goes back when the service starts again.
                return Err(no);
            }
            Ok(()) => {}
        }
        if self.writing.dies(Step::Swapped) {
            return Err(Not::Died);
        }
        if there.is_none() {
            let _ = std::fs::remove_file(&work);
            return Ok(None);
        }
        flight.temp = swap::taken_out(&flight.temp);
        // As it was, or with what somebody else has written, or is still writing.
        let mut old = std::fs::read(&flight.temp).unwrap_or_default();
        if Some(old.as_slice()) != there {
            old = self.read_quiet(&flight.temp).ok().flatten().unwrap_or(old);
        }
        Ok(Some(Old { work, flight, bytes: old }))
    }

    /// Makes the new file and swaps it with the one in its place. `No::Fs`: that cannot be done from where it is made.
    fn fly(&self, job: &Job, there: bool, bytes: &[u8], work: &Path, flight: &mut Flight) -> Result<(), Not> {
        let real = job.real;
        self.make(&flight.temp, bytes, there.then_some(real))?;
        self.save_flight(work, flight).map_err(not_written)?;
        if self.writing.dies(Step::Made) {
            return Err(Not::Died);
        }
        // Once more, right before it: a folder may have become a link, and the switch may have been turned.
        self.allowed(real, job.companion)?;
        let r = if there { self.writing.swap(&flight.temp, real) } else { swap::place_new(&flight.temp, real) };
        match r {
            Ok(()) => Ok(()),
            Err(SwapErr::Io(e)) if e.kind() == ErrorKind::AlreadyExists => Err(Not::There),
            Err(SwapErr::Io(e)) if e.kind() == ErrorKind::CrossesDevices => Err(Wrote::No(No::Fs).into()),
            Err(SwapErr::Unsupported) => {
                // The one beside it would fare no better.
                self.writing.no_swap.lock().unwrap().extend(real.parent().map(Path::to_path_buf));
                self.tell_more();
                Err(Wrote::No(No::Fs).into())
            }
            // Still in somebody's way: not that it is somebody else's file.
            Err(SwapErr::Io(e)) if swap::passing(&e) && !swap::denied(real) => Err(Wrote::Busy.into()),
            Err(SwapErr::Io(e)) => Err(not_written(e)),
        }
    }

    /// The file `temp` with `bytes`, on the disk, and with what belongs to `like`.
    fn make(&self, temp: &Path, bytes: &[u8], like: Option<&Path>) -> Result<(), Not> {
        self.store.make_room(temp).map_err(not_written)?;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, if like.is_some() { 0o600 } else { 0o666 });
        // So that it can be given the access list of the one it is to replace.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::access_mode(
            &mut opts,
            windows_sys::Win32::Foundation::GENERIC_WRITE | windows_sys::Win32::Storage::FileSystem::WRITE_DAC,
        );
        let made = opts.open(temp).and_then(|mut f| {
            f.write_all(bytes)?;
            if let Some(orig) = like {
                swap::like(&f, orig)?;
            }
            f.sync_all()
        });
        made.map_err(not_written)
    }

    fn save_flight(&self, work: &Path, flight: &Flight) -> std::io::Result<()> {
        self.store.save(work, &serde_json::to_vec(flight)?, false)
    }

    /// Puts the file with somebody else's words back in the place of `ours`. Whether it is there (or there was none).
    fn put_back(self: &Arc<Self>, real: &Path, theirs: Option<Old>, ours: &[u8]) -> bool {
        self.put_back_tries(real, theirs, ours, AGAIN)
    }

    /// `put_back`; when the file is in use, it is tried `tries` times more, a while later each.
    fn put_back_tries(self: &Arc<Self>, real: &Path, theirs: Option<Old>, ours: &[u8], tries: usize) -> bool {
        let Some(mut old) = theirs else { return true };
        let who = Who { name: None, how: How::External, cli: false, term: None, from: None };
        let job = Job { real, mid: None, who: &who, companion: place::is_note(real), later: false };
        // What is thought to be in the file, and what goes there instead of the old one as it is.
        let (mut there, mut all) = (ours.to_vec(), None::<Vec<u8>>);
        // Whether theirs can never go back: another file took the place of the document, or there is none any more. Or not
        // now: the file is in use.
        let (mut back, mut no_place, mut in_use) = (false, false, false);
        for _ in 0..BACK {
            let put = if let Some(all) = all.take() {
                let Ok(Some(new)) = self.exchange(&job, Some(&there), &all) else { continue };
                self.saw(real, &all, None);
                self.later(std::mem::replace(&mut old, new));
                all
            } else {
                if self.allowed(real, true).is_err_and(|no| no == Wrote::Gone) {
                    no_place = true;
                    break;
                }
                if let Err(e) = self.writing.swap(&old.flight.temp, real) {
                    self.taken_too(real, &old.flight.temp);
                    no_place = matches!(&e, SwapErr::Io(e) if matches!(e.kind(), ErrorKind::AlreadyExists | ErrorKind::NotFound));
                    in_use = !no_place;
                    break;
                }
                // What went back may have been written while it was out of its place, by a program that had it open: that is
                // a version too, and what is in the file now.
                if let Some(b) = self.read_quiet(real).ok().flatten().filter(|b| *b != old.bytes && place::content(b).is_ok()) {
                    self.saw(real, &b, None);
                    old.bytes = b;
                }
                let out = self.read_quiet(&old.flight.temp).ok().flatten().unwrap_or_default();
                std::mem::replace(&mut old.bytes, out)
            };
            back = true;
            old.flight.to = rapp_docs::rev(&put);
            if old.bytes == there {
                break;
            }
            // And once more somebody wrote. That is newer than what was just put back, and may have been written on what was
            // there without it.
            self.saw(real, &old.bytes, None);
            all = both(&there, &old.bytes, &put).filter(|all| *all != old.bytes && place::content(all).is_ok());
            there = put;
        }
        if back || no_place {
            // Whoever had the one open that has lost its place now may still write it. Or theirs stays a version.
            self.later(old);
        } else if in_use && tries > 0 {
            self.back_later(real, old, there, tries - 1);
        }
        // If not, theirs is a version, and what tells of it stays: it goes back when the service starts again.
        if let Ok(Some(now)) = self.read_quiet(real) {
            self.saw(real, &now, None);
        }
        back
    }

    /// Theirs goes back a while later: the file was in use.
    fn back_later(self: &Arc<Self>, real: &Path, old: Old, ours: Vec<u8>, tries: usize) {
        let (shared, wait, real) = (self.clone(), self.writing.waits.lock().unwrap().late, real.to_path_buf());
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let lock = shared.writing.lock(&real);
            let _mine = hold(&lock);
            shared.put_back_tries(&real, Some(old), &ours, tries);
        });
    }

    /// After a swap of `temp` that failed (Windows): what was in the place of the document and is out of it now, because
    /// another file took its place in between, is a version, and goes. `taken_out` would find it instead of `temp`.
    fn taken_too(&self, real: &Path, temp: &Path) {
        let out = swap::taken_out(temp);
        if out == temp {
            return;
        }
        let Ok(b) = std::fs::read(&out) else { return };
        let kept = if place::content(&b).is_ok() { self.saw(real, &b, None).stored } else { self.store.put_aside(real, &b, now_ms()).is_ok() };
        if kept {
            let _ = std::fs::remove_file(&out);
        }
    }

    /// Looks at an old file once more after a while, and throws it away then.
    fn later(self: &Arc<Self>, mut old: Old) {
        old.flight.stage = Stage::Done;
        old.flight.from = Some(rapp_docs::rev(&old.bytes));
        if self.save_flight(&old.work, &old.flight).is_err() {
            return;
        }
        let (shared, wait) = (self.clone(), self.writing.waits.lock().unwrap().late);
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let lock = shared.writing.lock(&old.flight.path);
            let _mine = hold(&lock);
            shared.look_again(&old.work, &old.flight, Some(&old.bytes));
        });
    }

    /// The old file, whose place another one took: a program that had it open may have gone on writing it. Then what it wrote
    /// is a version, and goes into the document.
    fn look_again(self: &Arc<Self>, work: &Path, flight: &Flight, was: Option<&[u8]>) {
        let real = &flight.path;
        let late = self.read_quiet(&flight.temp).ok().flatten();
        let late = late.filter(|b| Some(rapp_docs::rev(b)) != flight.from && place::content(b).is_ok());
        if let Some(late) = late {
            let kept = flight.from.as_ref().and_then(|r| self.store.content(real, r));
            let from = was.map(<[u8]>::to_vec).or(kept).unwrap_or_default();
            let who = Who { name: None, how: How::External, cli: false, term: None, from: None };
            let job = Job { real, mid: None, who: &who, companion: place::is_note(real), later: false };
            let ours = &flight.to;
            let mut noted = false;
            let wrote = self.write_held(&job, &mut |now| {
                if !std::mem::replace(&mut noted, true) {
                    self.saw(real, &late, None);
                }
                if let Some(both) = merge(&from, &late, now) {
                    return Next::Write(both);
                }
                // Both changed the same words. As if it had written after us: what a person wrote is found missing then.
                if rapp_docs::rev(now) == *ours {
                    return Next::Write(late.clone());
                }
                Next::Conflict(Value::Null)
            });
            if !matches!(wrote, Wrote::Done { .. }) {
                if !noted {
                    self.saw(real, &late, None);
                }
                // The last version is the one in the file.
                if let Ok(Some(now)) = self.read_quiet(real) {
                    self.saw(real, &now, None);
                }
            }
        }
        self.let_go(work, flight);
    }

    /// Throws the old file of `flight` away, once what is in it is ours or a version. What can be no version is put aside in
    /// the store; and if nothing can be kept, the file stays where it is until the service starts again.
    fn let_go(&self, work: &Path, flight: &Flight) {
        let real = &flight.path;
        match std::fs::read(&flight.temp) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => return,
            Ok(b) => {
                let rev = rapp_docs::rev(&b);
                if rev != flight.to && self.store.content(real, &rev).is_none() {
                    let kept = if place::content(&b).is_ok() {
                        let kept = self.saw(real, &b, None).stored;
                        // The last version is the one in the file.
                        if let Ok(Some(now)) = self.read_quiet(real) {
                            self.saw(real, &now, None);
                        }
                        kept
                    } else {
                        self.store.put_aside(real, &b, now_ms()).is_ok()
                    };
                    if !kept {
                        return;
                    }
                }
                let _ = std::fs::remove_file(&flight.temp);
            }
        }
        let _ = std::fs::remove_file(work);
    }

    /// The file at `path` once nobody seems to be writing it, or after a while all the same; None: there is none.
    pub fn read_quiet(&self, path: &Path) -> Result<Option<Vec<u8>>, Wrote> {
        let Waits { quiet, most, .. } = *self.writing.waits.lock().unwrap();
        let began = Instant::now();
        loop {
            let changed = || std::fs::symlink_metadata(path).and_then(|m| Ok((m.modified()?, m.len()))).ok();
            let before = changed();
            let file = match open_file(path) {
                Ok((f, m)) if m.len() > MAX_BYTES => {
                    drop(f);
                    return Err(Wrote::No(No::TooBig));
                }
                Ok((f, _)) => f,
                Err("gone") if began.elapsed() < quiet => {
                    // Some programs take a file away before they put the new one there.
                    std::thread::sleep(quiet / 4);
                    continue;
                }
                Err("gone") => return Ok(None),
                // Windows: a program has it open so that nobody else may, as while it puts a new one in its place.
                Err(_) if in_use(path) && began.elapsed() < most => {
                    std::thread::sleep(quiet / 4);
                    continue;
                }
                Err(_) if in_use(path) => return Err(Wrote::Busy),
                Err(_) => return Err(Wrote::No(No::Owner)),
            };
            let mut bytes = vec![];
            if file.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_err() {
                return Err(Wrote::Busy);
            }
            let fresh = before.is_some_and(|(at, _)| at.elapsed().is_ok_and(|d| d < quiet));
            // Some programs empty it before they write it.
            let emptied = bytes.is_empty() && self.store.rows(path, now_ms()).last().is_some_and(|r| r.bytes > 0);
            let most = if emptied { most.max(EMPTY.min(most * 4)) } else { most };
            if !fresh && !emptied && changed() == before || began.elapsed() >= most {
                return Ok(Some(bytes));
            }
            std::thread::sleep(quiet);
        }
    }

    /// Ends what was cut off when the service last ended, once. Blocks.
    pub fn recover(self: &Arc<Self>) {
        if self.writing.recovered.swap(true, Ordering::SeqCst) {
            return;
        }
        let (work, tmp) = (self.store.dir().join("work"), self.store.dir().join("tmp"));
        for f in std::fs::read_dir(&work).into_iter().flatten().flatten().map(|e| e.path()) {
            let flight = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Flight>(&b).ok());
            match flight {
                Some(flight) => {
                    let lock = self.writing.lock(&flight.path);
                    let _mine = hold(&lock);
                    self.finish(&f, &flight);
                }
                None => drop(std::fs::remove_file(&f)),
            }
        }
        // What no line told of was never whole.
        for f in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
            let _ = std::fs::remove_file(f.path());
        }
    }

    /// Ends one swap that was cut off.
    fn finish(self: &Arc<Self>, work: &Path, flight: &Flight) {
        let real = &flight.path;
        let flight = &Flight { temp: swap::taken_out(&flight.temp), ..flight.clone() };
        if flight.from.is_some() && std::fs::symlink_metadata(real).is_err() && flight.temp.extension().is_some_and(|e| e == "old") {
            // Neither of the two got into its place (Windows).
            let _ = swap::place_new(&flight.temp, real);
            if let Ok(Some(now)) = self.read_quiet(real) {
                self.saw(real, &now, None);
            }
        }
        let rev_of = |b: &Option<Vec<u8>>| b.as_deref().map(rapp_docs::rev);
        let (now, temp) = (std::fs::read(real).ok(), std::fs::read(&flight.temp).ok());
        if flight.stage == Stage::Done {
            return self.look_again(work, flight, None);
        }
        if flight.stage == Stage::Ready && rev_of(&now).as_ref() == Some(&flight.to) && rev_of(&temp).as_ref() != Some(&flight.to) {
            // It was swapped.
            if rev_of(&temp) == flight.from {
                let bytes = now.unwrap_or_default();
                let sign = Sign { by: flight.by.as_deref(), mid: flight.mid.as_deref(), term: flight.term.as_deref(), from: flight.from_device.as_deref() };
                let kept = self.store.add_signed(real, &bytes, now_ms(), flight.how, sign);
                if let Some(mid) = flight.mid.as_ref().filter(|m| !flight.later && self.store.answered(real, m).is_none()) {
                    let _ = self.store.answer(real, mid, now_ms(), &done(kept.n, &kept.rev));
                }
            } else if let Some(theirs) = &temp {
                // And took somebody else's words out, before anybody was told: theirs go back, ours come again.
                self.saw(real, theirs, None);
                if self.allowed(real, true).is_ok() || self.allowed(real, false).is_ok() {
                    let _ = self.writing.swap(&flight.temp, real);
                }
            }
        }
        self.let_go(work, flight);
    }
}

/// What the log says of who made a version.
fn sign_of<'a>(who: &'a Who, mid: Option<&'a str>) -> Sign<'a> {
    Sign { by: who.name.as_deref(), mid, term: who.term.as_deref(), from: who.from.as_deref() }
}

/// What a change that was made is answered.
pub(super) fn done(n: u64, rev: &str) -> Value {
    json!({"ok": true, "n": n, "rev": rev})
}

/// Whether the file at `path` cannot be opened because another program has it open, letting nobody else in (Windows).
fn in_use(path: &Path) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    cfg!(windows) && std::fs::File::open(path).err().and_then(|e| e.raw_os_error()).is_some_and(|c| c == SHARING_VIOLATION || c == LOCK_VIOLATION)
}

/// When the file at `path` says it last changed (Unix milliseconds).
fn changed_ms(path: &Path) -> Option<u64> {
    let at = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    at.duration_since(SystemTime::UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
}

/// Why a file could not be written.
fn not_written(e: std::io::Error) -> Not {
    Not::Wrote(match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Wrote::Full,
        ErrorKind::PermissionDenied => Wrote::No(No::Owner),
        ErrorKind::ReadOnlyFilesystem | ErrorKind::Unsupported => Wrote::No(No::Fs),
        ErrorKind::NotFound => Wrote::Gone,
        _ => Wrote::Busy,
    })
}

/// What two made of `from`, one of them `one` and the other `two`, in one text, line by line. None when they changed the same
/// lines.
fn both(from: &[u8], one: &[u8], two: &[u8]) -> Option<Vec<u8>> {
    let (from, one, two) = (lines(from), lines(one), lines(two));
    let (mut a, mut b) = (change(&from, &one), change(&from, &two));
    if a.0 == b.0 && a.0.is_empty() {
        // The one that was there first is the first, and what it ends with may be what the other begins with.
        let same = (0..=a.1.len().min(b.1.len())).rev().find(|n| b.1.ends_with(&a.1[..*n])).unwrap_or(0);
        let at = a.0.start;
        return Some([&from[..at], &b.1, &a.1[same..], &from[at..]].concat().concat());
    }
    if a.0.start > b.0.start || a.0.start == b.0.start && a.0.end > b.0.end {
        std::mem::swap(&mut a, &mut b);
    }
    (a.0.end <= b.0.start).then(|| [&from[..a.0.start], &a.1, &from[a.0.end..b.0.start], &b.1, &from[b.0.end..]].concat().concat())
}

/// [both], sentence by sentence (step 3 spec §4); by lines when that does not come together.
fn both_sentences(from: &[u8], one: &[u8], two: &[u8]) -> Option<Vec<u8>> {
    if let (Ok(f), Ok(o), Ok(t)) = (std::str::from_utf8(from), std::str::from_utf8(one), std::str::from_utf8(two)) {
        let m = rapp_docs::merge::merge(f, o, t);
        if m.clashes.is_empty() {
            return Some(m.text.into_bytes());
        }
    }
    both(from, one, two)
}

fn lines(b: &[u8]) -> Vec<&[u8]> {
    b.split_inclusive(|c| *c == b'\n').collect()
}

/// Which lines of `from` are others in `to`, and what they are there.
fn change<'a>(from: &[&[u8]], to: &[&'a [u8]]) -> (std::ops::Range<usize>, Vec<&'a [u8]>) {
    let head = from.iter().zip(to).take_while(|(x, y)| x == y).count();
    let left = from.len().min(to.len()) - head;
    let tail = from.iter().rev().zip(to.iter().rev()).take(left).take_while(|(x, y)| x == y).count();
    (head..from.len() - tail, to[head..to.len() - tail].to_vec())
}

/// `now` with what somebody changed when they made `to` of `from`: from the first line that is another to the last. None when
/// that is not in `now` as it was.
fn merge(from: &[u8], to: &[u8], now: &[u8]) -> Option<Vec<u8>> {
    let (from, to, now) = (std::str::from_utf8(from).ok()?, std::str::from_utf8(to).ok()?, std::str::from_utf8(now).ok()?);
    if from == now {
        return Some(to.into());
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (from.split_inclusive('\n').collect(), to.split_inclusive('\n').collect());
    let mut head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let left = a.len().min(b.len()) - head;
    let mut tail = a.iter().rev().zip(b.iter().rev()).take(left).take_while(|(x, y)| x == y).count();
    // Whole paragraphs, and at least one: that is how a place is found again.
    let empty = |l: &str| l.trim().is_empty();
    while head > 0 && a[head..a.len() - tail].iter().all(|l| empty(l)) {
        head -= 1;
    }
    while tail > 0 && a[head..a.len() - tail].iter().all(|l| empty(l)) {
        tail -= 1;
    }
    while head > 0 && !empty(a[head - 1]) {
        head -= 1;
    }
    while tail > 0 && !empty(a[a.len() - tail]) {
        tail -= 1;
    }
    let (old, new) = (a[head..a.len() - tail].concat(), b[head..b.len() - tail].concat());
    if old.trim().is_empty() {
        return None;
    }
    let (before, after) = (a[..head].concat(), a[a.len() - tail..].concat());
    if now.matches(&old).count() == 1 {
        return Some(now.replacen(&old, &new, 1).into());
    }
    // Marks of notes and other line ends are not for the way below.
    if !rapp_docs::marks::find(&old).is_empty() || !rapp_docs::marks::find(&new).is_empty() || now.contains('\r') {
        return None;
    }
    let e = Edit {
        heading: rapp_docs::anchor::heading_at(from, before.len()).0,
        old,
        new,
        before: before.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect(),
        after: after.chars().take(200).collect(),
    };
    match edit::apply(now, &e) {
        Applied::New { text, .. } => Some(text.into()),
        Applied::Already => Some(now.into()),
        Applied::Conflict => None,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicUsize;

    const ONE: &str = "# T\n\nours: 0\n\nbetween\n\ntheirs: 0\n";

    struct Rig {
        home: PathBuf,
        docs: Docs,
        f: PathBuf,
        _dirs: [tempfile::TempDir; 2],
    }

    /// Documents that may be written, one of them, and short waits.
    fn rig() -> Rig {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let f = fs::canonicalize(files.path()).unwrap().join("a.md");
        fs::write(&f, ONE).unwrap();
        let home_at = home.path().join("local");
        fs::create_dir(&home_at).unwrap();
        let r = Rig { docs: Docs::new(&home_at), home: home_at, f, _dirs: [home, files] };
        ready(&r.docs);
        r
    }

    pub(in crate::docs) fn ready(docs: &Docs) {
        docs.shared.write.send_replace(true);
        *docs.shared.writing.waits.lock().unwrap() = quick();
    }

    fn quick() -> Waits {
        Waits { quiet: Duration::from_millis(5), most: Duration::from_millis(50), late: Duration::from_millis(100) }
    }

    fn phone() -> Who {
        Who { name: Some("phone".into()), how: How::App, cli: false, term: None, from: None }
    }

    /// Sets the line `who: ` of `text` to `to`.
    fn set(text: &str, who: &str, to: &str) -> String {
        let line = |l: &str| if l.starts_with(&format!("{who}: ")) { format!("{who}: {to}") } else { l.into() };
        text.split('\n').map(line).collect::<Vec<_>>().join("\n")
    }

    fn text(p: &Path) -> String {
        fs::read_to_string(p).unwrap()
    }

    impl Rig {
        fn hook(&self, h: impl FnMut(Step) -> bool + Send + 'static) {
            *self.docs.shared.writing.hook.lock().unwrap() = Some(Box::new(h));
        }

        /// Writes our line.
        fn ours(&self, mid: &str, to: &str) -> Wrote {
            let who = phone();
            let job = Job { real: &self.f, mid: Some(mid), who: &who, companion: false, later: false };
            self.docs.write(&job, &mut |b| {
                let now = std::str::from_utf8(b).unwrap();
                if now.contains("ours: ") { Next::Write(set(now, "ours", to).into()) } else { Next::Conflict(json!("no line")) }
            })
        }

        fn rows(&self) -> Vec<rapp_docs::log::Row> {
            self.docs.shared.store.rows(&self.f, now_ms())
        }

        fn kept(&self, text: &str) -> bool {
            self.docs.shared.store.content(&self.f, &rapp_docs::rev(text.as_bytes())).is_some_and(|b| b == text.as_bytes())
        }

        /// The files in `docs/tmp` and `docs/work`.
        fn left(&self) -> Vec<PathBuf> {
            let list = |d: &str| fs::read_dir(self.home.join("docs").join(d)).into_iter().flatten().map(|e| e.unwrap().path());
            list("tmp").chain(list("work")).collect()
        }

        fn beside(&self) -> usize {
            fs::read_dir(self.f.parent().unwrap()).unwrap().count()
        }
    }

    /// How a swap fails as it can on Windows (step 2 spec §6.1).
    #[derive(Clone, Copy, Debug)]
    enum Fails {
        /// Somebody has one of the two open for longer than it waits (os error 32): busy, and both are as they were.
        InUse,
        /// Somebody else wrote while there was no file (os error 1177): theirs is in the place, the old one under its third
        /// name, and `temp` as it was.
        Gap,
        /// As `Gap`, and what came in is what went out.
        GapSame,
        /// As `Gap`, and that one was taken away again.
        GapGone,
        /// A program that had the file going in open writes it (`LATE`) right before; then the swap is made.
        Late,
        /// Windows' os error 5 (access denied), as while another program renames a file to the same name: both are as they were.
        Denied,
    }

    /// What a program wrote that had the file open while it was out of its place.
    const LATE: &str = "# T\n\nours: late\n\nbetween\n\ntheirs: late\n";

    /// What somebody wrote while there was no file.
    const GAP: &str = "# T\n\nours: gap\n\nbetween\n\ntheirs: gap\n";

    impl Rig {
        /// The swaps from now on, one after the other as `plan` says; None, and all after the last: the real one.
        fn swaps(&self, plan: Vec<Option<Fails>>) {
            let mut plan = plan.into_iter();
            *self.docs.shared.writing.fake_swap.lock().unwrap() = Some(Box::new(move |temp, real| {
                let how = plan.next().flatten()?;
                if matches!(how, Fails::Late) {
                    fs::write(temp, LATE).unwrap();
                    return None;
                }
                Some(match how {
                    Fails::InUse => Err(SwapErr::Io(std::io::Error::other("os error 32"))),
                    Fails::Denied => Err(SwapErr::Io(swap::windows_error(5))),
                    Fails::Gap | Fails::GapSame | Fails::GapGone => {
                        fs::rename(real, swap::third(temp)).unwrap();
                        match how {
                            Fails::Gap => fs::write(real, GAP).unwrap(),
                            Fails::GapSame => drop(fs::copy(swap::third(temp), real).unwrap()),
                            _ => {}
                        }
                        Err(SwapErr::Io(ErrorKind::AlreadyExists.into()))
                    }
                    Fails::Late => unreachable!(),
                })
            }));
        }

        /// Somebody writes `text` right before our first swap.
        fn between(&self, text: &str) {
            let (f, t, mut first) = (self.f.clone(), text.to_string(), true);
            self.hook(move |s| {
                if s == Step::Made && std::mem::take(&mut first) {
                    fs::write(&f, &t).unwrap();
                }
                false
            });
        }

        /// Until nothing is left in `docs/tmp` and `docs/work`, for at most two seconds.
        fn all_let_go(&self) -> bool {
            let end = Instant::now() + Duration::from_secs(2);
            while !self.left().is_empty() {
                if Instant::now() > end {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            true
        }
    }

    /// Their words were swapped out, ours could not take the place (busy), and when theirs were to go back somebody else's file
    /// had taken it (Windows): theirs are a version, and no file of theirs stays behind.
    #[test]
    fn put_back_where_another_one_is_now() {
        let r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps(vec![None, Some(Fails::InUse), Some(Fails::Gap)]);
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        assert_eq!(text(&r.f), GAP);
        assert!(r.kept(&theirs) && r.kept(GAP));
        assert!(r.all_let_go(), "{:?}", r.left());
        assert_eq!(r.beside(), 1);
    }

    /// As before, but the file was in use when theirs were to go back: they go back a while later.
    /// Windows says access denied for a moment while another program renames its file to the same name: that is waited
    /// for as one who has it open, and it is written.
    #[test]
    fn denied_for_a_moment_is_waited_for() {
        let r = rig();
        r.swaps(vec![Some(Fails::Denied), Some(Fails::Denied)]);
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        assert!(text(&r.f).contains("ours: 1\n"));
    }

    /// And when it stays so: busy, to be tried again. It is not said to be somebody else's file: whose it is was looked at
    /// before, and it still may be moved.
    #[test]
    fn denied_all_along_is_busy() {
        let r = rig();
        r.swaps((0..200).map(|_| Some(Fails::Denied)).collect());
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        assert_eq!(text(&r.f), ONE);
        assert!(r.all_let_go());
    }

    #[test]
    fn put_back_busy_tries_again() {
        let r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps(vec![None, Some(Fails::InUse), Some(Fails::InUse), Some(Fails::InUse)]);
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        assert!(r.all_let_go(), "{:?}", r.left());
        assert_eq!(text(&r.f), theirs);
        assert_eq!(r.beside(), 1);
    }

    /// In use each time it is tried: theirs stay, and go back when the service starts again.
    #[test]
    fn put_back_busy_waits_for_the_next_start() {
        let mut r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps([None, Some(Fails::InUse)].into_iter().chain(std::iter::repeat_n(Some(Fails::InUse), 1 + AGAIN)).collect());
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        std::thread::sleep(Duration::from_millis(100 * (AGAIN as u64 + 3)));
        assert_eq!(r.left().len(), 2);
        r.docs = Docs::new(&r.home);
        ready(&r.docs);
        r.docs.shared.recover();
        assert_eq!(text(&r.f), theirs);
        assert!(r.all_let_go(), "{:?}", r.left());
    }

    /// Their words were swapped out, and while ours went in once more somebody else's file took the place, and was taken away
    /// (Windows): nothing stays behind.
    #[test]
    fn gone_in_the_gap_with_their_words_out() {
        let r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps(vec![None, Some(Fails::GapGone)]);
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        assert!(r.kept(&theirs));
        assert!(r.all_let_go(), "{:?}", r.left());
    }

    /// Their words were swapped out, a program that had their file open wrote it while it was out, and then it went back:
    /// what it wrote is a version, and in the file.
    #[test]
    fn written_while_out_and_put_back() {
        let r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps(vec![None, Some(Fails::InUse), Some(Fails::Late)]);
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        assert_eq!(text(&r.f), LATE);
        assert!(r.kept(&theirs) && r.kept(LATE));
        assert!(r.all_let_go(), "{:?}", r.left());
    }

    /// Their words were swapped out, and while ours went in once more there was a gap (Windows): their words go back, ours are
    /// made again on them, and what is said to be there is.
    #[test]
    fn their_words_out_and_a_gap() {
        let r = rig();
        let theirs = set(ONE, "theirs", "1");
        r.between(&theirs);
        r.swaps(vec![None, Some(Fails::GapSame)]);
        let both = set(&theirs, "ours", "1");
        let w = r.ours("m", "1");
        assert!(matches!(w, Wrote::Done { .. } | Wrote::Same { .. }), "{w:?}");
        assert_eq!(text(&r.f), both);
        let a = r.docs.shared.store.answered(&r.f, "m").unwrap();
        assert_eq!(r.docs.shared.store.content(&r.f, a["rev"].as_str().unwrap()).unwrap(), both.as_bytes());
        assert!(r.all_let_go(), "{:?}", r.left());
        assert_eq!(r.beside(), 1);
    }

    /// Somebody else's file took the place in between (Windows): the change is made again on it, and nothing stays behind.
    #[test]
    fn written_again_on_what_came_in_the_gap() {
        let r = rig();
        r.swaps(vec![Some(Fails::Gap)]);
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        assert_eq!(text(&r.f), set(GAP, "ours", "1"));
        assert!(r.kept(ONE) && r.kept(GAP));
        assert!(r.all_let_go(), "{:?}", r.left());
        assert_eq!(r.beside(), 1);
    }

    fn by_rename(f: &Path, text: &str) {
        let t = f.with_file_name(format!("{}.new", rapp_net::crypto::random_hex(4)));
        fs::write(&t, text).unwrap();
        fs::rename(&t, f).unwrap();
    }

    #[test]
    fn a_write_keeps_the_old_one_first() {
        let r = rig();
        let new = set(ONE, "ours", "1");
        assert_eq!(r.ours("m-1", "1"), Wrote::Done { n: 2, rev: rapp_docs::rev(new.as_bytes()) });
        assert_eq!(text(&r.f), new);
        assert!(r.kept(ONE) && r.kept(&new));
        let rows = r.rows();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].how, &rows[0].by, &rows[0].mid), (How::External, &None, &None));
        assert_eq!((rows[1].how, rows[1].by.as_deref(), rows[1].mid.as_deref()), (How::App, Some("phone"), Some("m-1")));
        assert_eq!(r.docs.shared.store.answered(&r.f, "m-1"), Some(done(2, &rapp_docs::rev(new.as_bytes()))));
        // It is as it should be already.
        assert_eq!(r.ours("m-2", "1"), Wrote::Same { n: 2, rev: rapp_docs::rev(new.as_bytes()) });
        assert_eq!(r.rows().len(), 2);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(r.left(), Vec::<PathBuf>::new());
    }

    /// Kept on another computer now (step 3 spec §11.5): nothing asked for is written, of the document or of its notes;
    /// what somebody else wrote is still taken in (second review of the merge).
    #[test]
    fn kept_elsewhere_nothing_asked_is_written() {
        let r = rig();
        let to = rapp_net::msg::DocTo { device: "2".into(), name: "MacBook Air".into(), path: "/y/a.md".into(), at: 1 };
        assert_eq!(r.docs.moved(&r.f, Some(to.clone()))["ok"], true);
        assert_eq!(r.ours("m", "1"), Wrote::Moved(to.clone()));
        let (who, note) = (phone(), r.f.with_file_name("a.note.md"));
        let job = Job { real: &note, mid: None, who: &who, companion: true, later: false };
        assert_eq!(r.docs.write(&job, &mut |_| Next::Write(b"notes".to_vec())), Wrote::Moved(to));
        assert!(!note.exists());
        let outside = Who { name: None, how: How::External, cli: false, term: None, from: None };
        let job = Job { real: &r.f, mid: None, who: &outside, companion: false, later: false };
        assert!(matches!(r.docs.write(&job, &mut |_| Next::Write(b"theirs".to_vec())), Wrote::Done { .. }));
        assert_eq!(text(&r.f), "theirs");
    }

    #[test]
    fn what_may_not_be_written_is_as_it_was() {
        let r = rig();
        let was = fs::metadata(&r.f).unwrap().modified().unwrap();
        r.docs.shared.write.send_replace(false);
        assert_eq!(r.ours("m", "1"), Wrote::Off);
        r.docs.shared.write.send_replace(true);
        let git = r.f.with_file_name(".git");
        fs::create_dir(&git).unwrap();
        fs::write(git.join("index.lock"), "").unwrap();
        assert_eq!(r.ours("m", "1"), Wrote::Busy);
        fs::remove_dir_all(&git).unwrap();
        fs::hard_link(&r.f, r.f.with_file_name("b.md")).unwrap();
        assert_eq!(r.ours("m", "1"), Wrote::No(No::Link));
        fs::remove_file(r.f.with_file_name("b.md")).unwrap();
        // Switched off, or turned into a link, at the last moment.
        let shared = r.docs.shared.clone();
        r.hook(move |s| {
            if s == Step::Made {
                shared.write.send_replace(false);
            }
            false
        });
        assert_eq!(r.ours("m", "1"), Wrote::Off);
        assert_eq!((text(&r.f), fs::metadata(&r.f).unwrap().modified().unwrap()), (ONE.into(), was));
        assert!(r.left().is_empty() && r.beside() == 1);
        fs::remove_file(&r.f).unwrap();
        r.docs.shared.write.send_replace(true);
        assert_eq!(r.ours("m", "1"), Wrote::Gone);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_became_a_link_is_not_followed() {
        let r = rig();
        let (dir, other) = (r.f.parent().unwrap().join("d"), r.home.join("other"));
        for d in [&dir, &other] {
            fs::create_dir(d).unwrap();
            fs::write(d.join("a.md"), ONE).unwrap();
        }
        let (d, o) = (dir.clone(), other.clone());
        r.hook(move |s| {
            if s == Step::Made {
                fs::rename(&d, d.with_file_name("was")).unwrap();
                std::os::unix::fs::symlink(&o, &d).unwrap();
            }
            false
        });
        let who = phone();
        let real = dir.join("a.md");
        let job = Job { real: &real, mid: None, who: &who, companion: false, later: false };
        assert_eq!(r.docs.write(&job, &mut |_| Next::Write(b"new".to_vec())), Wrote::Gone);
        assert_eq!(text(&other.join("a.md")), ONE);
    }

    #[test]
    fn someone_writes_in_between() {
        for direct in [true, false] {
            let r = rig();
            let (f, mut first) = (r.f.clone(), true);
            let theirs = set(ONE, "theirs", "1");
            let t = theirs.clone();
            r.hook(move |s| {
                if s == Step::Made && std::mem::take(&mut first) {
                    if direct { fs::write(&f, &t).unwrap() } else { by_rename(&f, &t) }
                }
                false
            });
            assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
            assert_eq!(text(&r.f), set(&theirs, "ours", "1"));
            assert!(r.kept(&theirs));
            let how: Vec<How> = r.rows().iter().map(|r| r.how).collect();
            assert_eq!(how, [How::External, How::External, How::App]);
        }
    }

    #[test]
    fn always_in_between_gives_up() {
        let r = rig();
        let (f, i) = (r.f.clone(), Arc::new(Mutex::new(0)));
        let at = i.clone();
        r.hook(move |s| {
            if s == Step::Made {
                let mut i = at.lock().unwrap();
                *i += 1;
                fs::write(&f, set(ONE, "theirs", &i.to_string())).unwrap();
            }
            false
        });
        assert_eq!(r.ours("m", "1"), Wrote::Conflict(Value::Null));
        assert_eq!(*i.lock().unwrap(), 5);
        assert_eq!(text(&r.f), set(ONE, "theirs", "5"));
        for i in 1..=5 {
            assert!(r.kept(&set(ONE, "theirs", &i.to_string())), "{i}");
        }
        assert_eq!(r.rows().last().unwrap().rev, rapp_docs::rev(text(&r.f).as_bytes()));
        std::thread::sleep(Duration::from_millis(400));
        assert!(r.left().is_empty() && r.beside() == 1, "{:?}", r.left());
    }

    /// Their change is in the way of ours: theirs stays, to the letter.
    #[test]
    fn in_between_and_in_the_way() {
        let r = rig();
        let (f, mut first) = (r.f.clone(), true);
        r.hook(move |s| {
            if s == Step::Made && std::mem::take(&mut first) {
                fs::write(&f, "all of it is new").unwrap();
            }
            false
        });
        assert_eq!(r.ours("m", "1"), Wrote::Conflict(json!("no line")));
        assert_eq!(text(&r.f), "all of it is new");
        assert_eq!(r.rows().last().unwrap().rev, rapp_docs::rev(b"all of it is new"));
    }

    /// While ours was in its place for a moment, somebody opened that one, and went on writing it after theirs was put back.
    #[test]
    fn a_late_writer_of_one_that_was_taken_back() {
        let r = rig();
        let open = Arc::new(Mutex::new(None));
        let (f, o) = (r.f.clone(), open.clone());
        r.hook(move |s| {
            match s {
                Step::Made => fs::write(&f, "all of it is new").unwrap(),
                Step::Swapped => *o.lock().unwrap() = Some(fs::File::options().write(true).open(&f).unwrap()),
                _ => {}
            }
            false
        });
        assert_eq!(r.ours("m", "1"), Wrote::Conflict(json!("no line")));
        let mut open = open.lock().unwrap().take().unwrap();
        open.set_len(0).unwrap();
        open.write_all(b"written late").unwrap();
        drop(open);
        std::thread::sleep(Duration::from_millis(500));
        assert!(r.kept("written late"));
        assert!(r.left().is_empty(), "{:?}", r.left());
    }

    #[test]
    fn a_late_writer_is_seen() {
        use std::io::Seek;
        for (line, both) in [("theirs", true), ("ours", false)] {
            let r = rig();
            *r.docs.shared.writing.waits.lock().unwrap() = Waits { late: Waits::default().late, ..quick() };
            let mut open = fs::File::options().read(true).write(true).open(&r.f).unwrap();
            assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
            std::thread::sleep(Duration::from_secs(1));
            let late = set(ONE, line, "late");
            open.set_len(0).unwrap();
            open.rewind().unwrap();
            open.write_all(late.as_bytes()).unwrap();
            drop(open);
            std::thread::sleep(Duration::from_secs(2));
            assert!(r.kept(&late), "{line}");
            // In the way of ours it is as if it had written after us.
            let want = if both { set(&late, "ours", "1") } else { late };
            assert_eq!(text(&r.f), want);
            assert_eq!(r.rows().last().unwrap().rev, rapp_docs::rev(want.as_bytes()));
        }
    }

    #[cfg(unix)]
    mod attrs {
        use super::*;
        use std::os::unix::ffi::OsStrExt;

        const NAME: &std::ffi::CStr = c"user.rapp.test";

        pub fn put(p: &Path, v: &[u8]) -> bool {
            let p = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
            // SAFETY: names end in a zero, and the value is as long as told.
            unsafe {
                #[cfg(target_os = "macos")]
                return libc::setxattr(p.as_ptr(), NAME.as_ptr(), v.as_ptr().cast(), v.len(), 0, 0) == 0;
                #[cfg(not(target_os = "macos"))]
                return libc::setxattr(p.as_ptr(), NAME.as_ptr(), v.as_ptr().cast(), v.len(), 0) == 0;
            }
        }

        pub fn get(p: &Path) -> Vec<u8> {
            let p = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
            let mut b = vec![0u8; 64];
            // SAFETY: as above, and the buffer is as long as told.
            let n = unsafe {
                #[cfg(target_os = "macos")]
                let n = libc::getxattr(p.as_ptr(), NAME.as_ptr(), b.as_mut_ptr().cast(), b.len(), 0, 0);
                #[cfg(not(target_os = "macos"))]
                let n = libc::getxattr(p.as_ptr(), NAME.as_ptr(), b.as_mut_ptr().cast(), b.len());
                n
            };
            b.truncate(n.max(0) as usize);
            b
        }
    }

    #[cfg(unix)]
    #[test]
    fn what_belongs_to_the_file_stays() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let r = rig();
        fs::set_permissions(&r.f, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(attrs::put(&r.f, b"mine"));
        // Another group of ours, if there is one.
        let mut groups = vec![0; 64];
        // SAFETY: it has room for as many as told.
        let n = unsafe { libc::getgroups(64, groups.as_mut_ptr()) };
        let gid = fs::metadata(&r.f).unwrap().gid();
        if let Some(g) = groups[..n.max(0) as usize].iter().find(|g| **g != gid) {
            std::os::unix::fs::chown(&r.f, None, Some(*g)).unwrap();
        }
        #[cfg(target_os = "macos")]
        {
            let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
            let times = std::os::macos::fs::FileTimesExt::set_created(fs::FileTimes::new(), long_ago);
            fs::File::options().write(true).open(&r.f).unwrap().set_times(times).unwrap();
        }
        let was = fs::metadata(&r.f).unwrap();
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        let is = fs::metadata(&r.f).unwrap();
        assert_eq!((is.mode(), is.uid(), is.gid(), is.nlink()), (was.mode(), was.uid(), was.gid(), 1));
        assert_eq!(is.mode() & 0o777, 0o640);
        assert_eq!(attrs::get(&r.f), b"mine");
        #[cfg(target_os = "macos")]
        assert_eq!(is.created().unwrap(), was.created().unwrap());
        assert!(is.modified().unwrap() > was.modified().unwrap());
        assert!(is.modified().unwrap().elapsed().is_ok_and(|d| d < Duration::from_secs(60)), "it changed just now");
    }

    /// What `ReplaceFileW` kept, the swap in two steps keeps too: the access list, when it was made, and that it is hidden.
    #[cfg(windows)]
    #[test]
    fn what_belongs_to_the_file_stays_on_windows() {
        use std::os::windows::fs::{FileTimesExt, MetadataExt};
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Security::{GetKernelObjectSecurity, DACL_SECURITY_INFORMATION};
        use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_HIDDEN};
        let dacl = |p: &Path| {
            let f = fs::File::open(p).unwrap();
            let mut need = 0u32;
            // SAFETY: asked with no room, it only says how much it needs; then the buffer has that room.
            unsafe { GetKernelObjectSecurity(f.as_raw_handle(), DACL_SECURITY_INFORMATION, std::ptr::null_mut(), 0, &mut need) };
            let mut sd = vec![0u8; need as usize];
            assert_ne!(unsafe { GetKernelObjectSecurity(f.as_raw_handle(), DACL_SECURITY_INFORMATION, sd.as_mut_ptr().cast(), need, &mut need) }, 0);
            sd
        };
        let r = rig();
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        fs::File::options().write(true).open(&r.f).unwrap().set_times(fs::FileTimes::new().set_created(long_ago)).unwrap();
        let name: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(r.f.as_os_str()).chain([0]).collect();
        // SAFETY: the name ends in a zero and lives until it returns.
        assert_ne!(unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(name.as_ptr(), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_ARCHIVE) }, 0);
        let (was, was_dacl) = (fs::metadata(&r.f).unwrap(), dacl(&r.f));
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        let is = fs::metadata(&r.f).unwrap();
        assert_eq!(is.created().unwrap(), was.created().unwrap());
        assert_eq!(is.file_attributes() & FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_HIDDEN);
        assert_eq!(dacl(&r.f), was_dacl);
        assert!(is.modified().unwrap() > was.modified().unwrap());
        assert_eq!(text(&r.f), set(ONE, "ours", "1"));
    }

    #[test]
    fn nothing_is_left_beside_the_document() {
        let r = rig();
        r.ours("m-1", "1");
        assert_eq!(r.beside(), 1);
        fs::write(&r.f, "nothing of ours").unwrap();
        assert_eq!(r.ours("m-2", "2"), Wrote::Conflict(json!("no line")));
        assert_eq!(r.beside(), 1);
        fs::write(&r.f, [0xff, 0xfe]).unwrap();
        assert_eq!(r.ours("m-3", "2"), Wrote::No(No::Kind));
        assert_eq!(r.beside(), 1);
    }

    /// The data root is on another disk: the new file is made beside the document, and is gone after.
    #[cfg(target_os = "linux")]
    #[test]
    fn from_another_disk() {
        use std::os::unix::fs::MetadataExt;
        let mut r = rig();
        let Ok(shm) = tempfile::tempdir_in("/dev/shm") else { return };
        if fs::metadata(shm.path()).unwrap().dev() == fs::metadata(&r.f).unwrap().dev() {
            return;
        }
        r.f = fs::canonicalize(shm.path()).unwrap().join("a.md");
        fs::write(&r.f, ONE).unwrap();
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        assert_eq!(text(&r.f), set(ONE, "ours", "1"));
        std::thread::sleep(Duration::from_millis(400));
        assert!(r.left().is_empty() && r.beside() == 1);
        for step in [Step::Made, Step::Swapped] {
            r.hook(move |s| s == step);
            r.ours("m", "2");
            let docs = Docs::new(&r.home);
            ready(&docs);
            docs.shared.recover();
            assert!(r.left().is_empty() && r.beside() == 1, "{step:?}");
        }
    }

    #[test]
    fn cut_off_at_every_step() {
        for step in [Step::Kept, Step::Made, Step::Swapped, Step::Looked, Step::Logged, Step::Answered] {
            let mut r = rig();
            r.hook(move |s| s == step);
            r.ours("m", "1");
            let new = set(ONE, "ours", "1");
            // Another service, on the same files.
            r.docs = Docs::new(&r.home);
            ready(&r.docs);
            r.docs.shared.recover();
            let now = text(&r.f);
            assert!(now == ONE || now == new, "{step:?}");
            assert_eq!(now == new, !matches!(step, Step::Kept | Step::Made), "{step:?}");
            let rows = r.rows();
            assert_eq!(rows.last().unwrap().rev, rapp_docs::rev(now.as_bytes()), "{step:?}");
            assert_eq!(r.docs.shared.store.answered(&r.f, "m").is_some(), now == new, "{step:?}");
            assert!(r.left().is_empty() && r.beside() == 1, "{step:?}: {:?}", r.left());
            // The phone asks again, and it is there once.
            assert!(!matches!(r.ours("m", "1"), Wrote::Conflict(_)));
            assert_eq!(text(&r.f), new);
            assert_eq!(r.rows().iter().filter(|r| r.mid.as_deref() == Some("m")).count(), 1, "{step:?}");
        }
    }

    /// Swapped, and the service died before it saw that somebody else had written in between.
    #[test]
    fn cut_off_with_somebody_s_words_out_of_it() {
        let mut r = rig();
        let theirs = set(ONE, "theirs", "1");
        let (f, t) = (r.f.clone(), theirs.clone());
        r.hook(move |s| {
            if s == Step::Made {
                fs::write(&f, &t).unwrap();
            }
            s == Step::Swapped
        });
        r.ours("m", "1");
        r.docs = Docs::new(&r.home);
        ready(&r.docs);
        r.docs.shared.recover();
        assert_eq!(text(&r.f), theirs);
        assert!(r.kept(&theirs) && r.docs.shared.store.answered(&r.f, "m").is_none());
    }

    /// While somebody's words are out of the file, another one writes on what is there without them.
    #[test]
    fn written_on_while_words_are_out_of_it() {
        for note in [false, true] {
            // One paragraph all of it, as a companion is, or several.
            let gap = if note { "" } else { "\n" };
            let one = if note { "ours: 0\nbetween\nend\n".to_string() } else { ONE.to_string() };
            let r = rig();
            fs::write(&r.f, &one).unwrap();
            let (f, first, mut step) = (r.f.clone(), one.clone(), 0);
            r.hook(move |s| {
                step += 1;
                let add = |t: &str, more: &str| fs::write(&f, format!("{t}{gap}{more}\n")).unwrap();
                match (s, step) {
                    (Step::Made, 2) => add(&first, "- theirs A"),
                    (Step::Swapped, 3) => add(&fs::read_to_string(&f).unwrap(), "- theirs B"),
                    _ => {}
                }
                false
            });
            let wrote = r.ours("m", "1");
            let t = text(&r.f);
            assert!(matches!(wrote, Wrote::Done { .. }), "{note}: {wrote:?} {t}");
            assert_eq!([t.matches("theirs A").count(), t.matches("theirs B").count(), t.matches("ours: 1").count()], [1, 1, 1], "{note}: {t}");
        }
    }

    #[test]
    fn what_two_put_in_is_there_once() {
        let of = |from: &str, one: &str, two: &str| both(from.as_bytes(), one.as_bytes(), two.as_bytes()).map(|b| String::from_utf8(b).unwrap());
        let is = |t: &str| Some(t.to_string());
        assert_eq!(of("a\n", "a\n3\n4\n", "a\n1\n2\n3\n"), is("a\n1\n2\n3\n4\n"));
        assert_eq!(of("a\n", "a\n1\n", "a\n1\n"), is("a\n1\n"));
        assert_eq!(of("a\n", "a\n1\n", "a\n2\n"), is("a\n2\n1\n"));
        assert_eq!(of("a\nb\nc\n", "x\nb\nc\n", "a\nb\ny\n"), is("x\nb\ny\n"));
        assert_eq!(of("a\nb\nc\n", "a\nx\nc\n", "a\ny\nc\n"), None);
    }

    /// The same, and it is written on what was there two times before: it was slow.
    #[test]
    fn written_on_the_one_before_the_last() {
        let r = rig();
        let (f, mut was, mut step) = (r.f.clone(), String::new(), 0);
        r.hook(move |s| {
            step += 1;
            let now = fs::read_to_string(&f).unwrap();
            let add = |t: &str, more: &str| fs::write(&f, format!("{t}\n- theirs {more}\n")).unwrap();
            match (s, step) {
                (Step::Made, 2) => add(&now, "A"),
                (Step::Swapped, 3) => was = now,
                (Step::Made, 5) => add(&now, "B"),
                (Step::Swapped, 6) => add(&was, "C"),
                _ => {}
            }
            false
        });
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        let t = text(&r.f);
        assert_eq!(["theirs A", "theirs B", "theirs C", "ours: 1"].map(|w| t.matches(w).count()), [1; 4], "{t}");
    }

    /// The same, and ours cannot be written on what they wrote: what goes back has the words of both of them, and not ours.
    #[test]
    fn written_on_while_words_go_back() {
        let r = rig();
        let first = ONE.replace("ours: 0\n\n", "");
        let (f, t, mut step) = (r.f.clone(), first.clone(), 0);
        r.hook(move |s| {
            step += 1;
            match (s, step) {
                (Step::Made, 2) => fs::write(&f, &t).unwrap(),
                (Step::Swapped, 3) => fs::write(&f, format!("{}\n- theirs B\n", fs::read_to_string(&f).unwrap())).unwrap(),
                _ => {}
            }
            false
        });
        assert!(matches!(r.ours("m", "1"), Wrote::Conflict(_)));
        assert_eq!(text(&r.f), format!("{first}\n- theirs B\n"));
        assert_eq!(r.rows().last().unwrap().rev, rapp_docs::rev(text(&r.f).as_bytes()));
    }

    /// One that writes and writes, on whatever is there: that ends some time, and nothing of it is missing.
    #[test]
    fn written_on_again_and_again() {
        let r = rig();
        let (f, mut i) = (r.f.clone(), 0);
        r.hook(move |s| {
            if s == Step::Made && i == 0 || s == Step::Swapped && i < 12 {
                i += 1;
                fs::write(&f, format!("{}\n- theirs {i:02}\n", fs::read_to_string(&f).unwrap())).unwrap();
            }
            false
        });
        let wrote = r.ours("m", "1");
        let t = text(&r.f);
        assert!(matches!(wrote, Wrote::Done { .. }), "{wrote:?} {t}");
        let missing: Vec<i32> = (1..=12).filter(|i| t.matches(&format!("- theirs {i:02}\n")).count() != 1).collect();
        assert!(missing.is_empty() && t.contains("ours: 1"), "{missing:?} {t}");
    }

    /// The same, and it was written once more before the service was there again: whose file that is cannot be told, but
    /// what was in it is a version.
    #[test]
    fn cut_off_and_written_again() {
        let mut r = rig();
        let theirs = set(ONE, "theirs", "1");
        let (f, t) = (r.f.clone(), theirs.clone());
        r.hook(move |s| {
            if s == Step::Made {
                fs::write(&f, &t).unwrap();
            }
            s == Step::Swapped
        });
        r.ours("m", "1");
        fs::write(&r.f, "all of it is new").unwrap();
        r.docs = Docs::new(&r.home);
        ready(&r.docs);
        r.docs.shared.recover();
        assert_eq!(text(&r.f), "all of it is new");
        assert!(r.kept(&theirs));
        assert_eq!(r.rows().last().unwrap().rev, rapp_docs::rev(b"all of it is new"));
        assert!(r.left().is_empty());
    }

    /// What was written late is no text: it is no version, and is not thrown away either.
    #[test]
    fn written_late_and_no_text() {
        for late in [vec![0u8, 0xff, 1], vec![b'x'; MAX_BYTES as usize + 1], b"<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n".to_vec()] {
            let r = rig();
            let mut open = fs::File::options().write(true).open(&r.f).unwrap();
            assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
            open.set_len(0).unwrap();
            open.write_all(&late).unwrap();
            drop(open);
            let end = Instant::now() + Duration::from_secs(5);
            while !r.left().is_empty() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut found = vec![];
            for d in fs::read_dir(r.home.join("docs/lost")).into_iter().flatten().flatten() {
                for d in fs::read_dir(d.path()).unwrap().flatten() {
                    found.extend(fs::read_dir(d.path()).unwrap().flatten().map(|f| fs::read(f.path()).unwrap()));
                }
            }
            assert!(found.contains(&late), "{} found", found.len());
            assert_eq!(text(&r.f), set(ONE, "ours", "1"));
        }
    }

    /// On Windows the old file has a third name for a moment, and may keep it when something holds on to it.
    #[test]
    fn cut_off_with_the_old_one_under_its_third_name() {
        for gone in [false, true] {
            let mut r = rig();
            let theirs = set(ONE, "theirs", "1");
            let (f, t) = (r.f.clone(), theirs.clone());
            r.hook(move |s| {
                if s == Step::Made {
                    fs::write(&f, &t).unwrap();
                }
                s == Step::Swapped
            });
            r.ours("m", "1");
            let temp = r.left().into_iter().find(|p| p.extension().is_some_and(|e| e == "tmp")).unwrap();
            let mut old = temp.clone().into_os_string();
            old.push(".old");
            fs::rename(&temp, &old).unwrap();
            if gone {
                // Ours did not get into its place.
                fs::rename(&r.f, &temp).unwrap();
            }
            r.docs = Docs::new(&r.home);
            ready(&r.docs);
            r.docs.shared.recover();
            assert_eq!(text(&r.f), theirs, "{gone}");
            assert!(r.kept(&theirs) && r.left().is_empty(), "{gone}: {:?}", r.left());
        }
    }

    /// A program emptied it, and takes a moment to write it.
    #[test]
    fn an_emptied_one_is_waited_for() {
        let r = rig();
        assert!(matches!(r.ours("m-0", "0.5"), Wrote::Done { .. }));
        fs::write(&r.f, "").unwrap();
        let (f, t) = (r.f.clone(), set(ONE, "theirs", "1"));
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            fs::write(&f, t).unwrap();
        });
        std::thread::sleep(Duration::from_millis(20));
        assert!(matches!(r.ours("m", "1"), Wrote::Done { .. }));
        slow.join().unwrap();
        assert_eq!(text(&r.f), set(&set(ONE, "theirs", "1"), "ours", "1"));
    }

    #[test]
    fn a_full_disk_writes_nothing() {
        for late in [false, true] {
            let mut r = rig();
            let (store, full) = super::super::store::tests::failing(&r.home, ErrorKind::StorageFull);
            let shared = Shared::with(&r.home, store);
            r.docs = Docs { shared: Arc::new(shared), sessions: Default::default() };
            ready(&r.docs);
            full.store(!late, Ordering::SeqCst);
            r.hook(move |s| {
                full.store(s == Step::Kept || !late, Ordering::SeqCst);
                false
            });
            assert_eq!(r.ours("m", "1"), Wrote::Full);
            assert_eq!(text(&r.f), ONE);
            assert!(r.beside() == 1);
        }
    }

    /// What must stay takes all there is: nothing is written, and nothing is dropped for it.
    #[test]
    fn full_of_what_must_stay_is_full() {
        let mut r = rig();
        let shared = Shared::with(&r.home, super::super::store::Store::new(&r.home).with_cap(60));
        r.docs = Docs { shared: Arc::new(shared), sessions: Default::default() };
        ready(&r.docs);
        assert!(matches!(r.ours("m-1", "1"), Wrote::Done { .. }));
        r.docs.shared.store.prune(now_ms());
        let was = text(&r.f);
        assert_eq!(r.ours("m-2", "2"), Wrote::Full);
        assert_eq!((text(&r.f), r.rows().len()), (was, 2));
    }

    #[test]
    fn a_companion_is_made_and_takes_nobody_s_place() {
        let r = rig();
        let note = place::companion(&r.f).unwrap();
        let who = phone();
        let job = Job { real: &note, mid: None, who: &who, companion: true, later: false };
        let add = |b: &[u8]| Next::Write([b, b"- one\n"].concat());
        assert!(matches!(r.docs.write(&job, &mut { add }), Wrote::Done { n: 1, .. }));
        assert_eq!(text(&note), "- one\n");
        assert!(matches!(r.docs.write(&job, &mut { add }), Wrote::Done { n: 2, .. }));
        assert_eq!(r.docs.shared.store.rows(&note, now_ms()).len(), 2);
        assert!(!r.home.join("docs/lost").exists());
        // note.md made one at the same moment.
        fs::remove_file(&note).unwrap();
        let (n, mut first) = (note.clone(), true);
        r.hook(move |s| {
            if s == Step::Made && std::mem::take(&mut first) {
                fs::write(&n, "- theirs\n").unwrap();
            }
            false
        });
        assert!(matches!(r.docs.write(&job, &mut { add }), Wrote::Done { .. }));
        assert_eq!(text(&note), "- theirs\n- one\n");
        // As a document it is not written.
        let job = Job { companion: false, ..job };
        assert_eq!(r.docs.write(&job, &mut { add }), Wrote::No(No::Kind));
    }

    #[test]
    fn what_they_changed_goes_into_what_is_there() {
        let at = |a: &str, b: &str, now: &str| merge(a.as_bytes(), b.as_bytes(), now.as_bytes()).map(|b| String::from_utf8(b).unwrap());
        let (theirs, ours) = (set(ONE, "theirs", "1"), set(ONE, "ours", "1"));
        assert_eq!(at(ONE, &theirs, &ours), Some(set(&ours, "theirs", "1")));
        assert_eq!(at(ONE, &format!("{ONE}\nmore\n"), &ours), Some(format!("{ours}\nmore\n")));
        assert_eq!(at(ONE, &format!("first\n\n{ONE}"), &ours), Some(format!("first\n\n{ours}")));
        assert_eq!(at(ONE, &set(ONE, "ours", "2"), &ours), None);
        assert_eq!(at(ONE, "", &ours), None);
    }

    /// The other program. On Windows, and here when the swaps go in two steps as there, it tries again for a moment when the
    /// file is not there or in use: a swap has such a moment there (step 2 spec §6.1). `waited` counts how often. Elsewhere
    /// that never is, and it fails at once.
    struct Other {
        waited: AtomicUsize,
        patient: bool,
    }

    impl Other {
        fn again<T>(&self, f: impl Fn() -> std::io::Result<T>) -> T {
            const ACCESS_DENIED: i32 = 5;
            const SHARING_VIOLATION: i32 = 32;
            let end = Instant::now() + Duration::from_secs(2);
            loop {
                match f() {
                    Ok(v) => return v,
                    Err(e)
                        if (cfg!(windows) || self.patient)
                            && Instant::now() < end
                            && (e.kind() == ErrorKind::NotFound || cfg!(windows) && matches!(e.raw_os_error(), Some(ACCESS_DENIED | SHARING_VIOLATION))) =>
                    {
                        self.waited.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(e) => panic!("{e:?}"),
                }
            }
        }
    }

    type Theirs = fn(&Path, &str, &Other);

    fn in_place(f: &Path, t: &str, o: &Other) {
        o.again(|| fs::write(f, t));
    }

    fn renamed(f: &Path, t: &str, o: &Other) {
        let new = f.with_file_name(format!("{}.new", rapp_net::crypto::random_hex(4)));
        fs::write(&new, t).unwrap();
        o.again(|| fs::rename(&new, f));
    }

    /// Opens the file, and writes it a moment later, as an editor that keeps it open: what it opened may have lost its place
    /// by then.
    fn held(f: &Path, t: &str, o: &Other) {
        let mut file = o.again(|| fs::OpenOptions::new().write(true).open(f));
        std::thread::sleep(Duration::from_micros(u64::from(u8::from_str_radix(&rapp_net::crypto::random_hex(1), 16).unwrap()) * 8));
        file.set_len(0).unwrap();
        file.write_all(t.as_bytes()).unwrap();
    }

    /// How our swaps go.
    #[derive(Clone, Copy, PartialEq)]
    enum Swaps {
        /// As they do here.
        Here,
        /// In two steps, as on Windows (`swap::in_two`), with up to two milliseconds in between. Not run on Windows
        /// (`three_hundred_rounds_as_on_windows`).
        #[cfg_attr(windows, allow(dead_code))]
        InTwo,
        /// In two steps, the second one over what is there: what `ReplaceFileW` seems to do (step 2 spec §6.1).
        OverInTwo,
    }

    /// A moment between the two steps: up to two milliseconds.
    fn moment() {
        std::thread::sleep(Duration::from_micros(u64::from(u8::from_str_radix(&rapp_net::crypto::random_hex(1), 16).unwrap()) * 8));
    }

    /// Two write at once, `n` times each at least: we with a swap, the other one `how`. Whatever the other one wrote and did
    /// not write over itself is a version.
    fn rounds(n: usize, how: Theirs, swaps: Swaps) {
        let (lost, written, seen) = rounds_on(n, how, swaps);
        assert!(lost.is_empty(), "{} of {written} lost: {:?}; swaps: {seen:?}", lost.len(), lost.iter().map(|l| l.replace('\n', "|")).collect::<Vec<_>>());
    }

    /// What of theirs was lost, of how many in between, and how the swaps ended.
    fn rounds_on(n: usize, how: Theirs, swaps: Swaps) -> (Vec<String>, usize, std::collections::BTreeMap<String, usize>) {
        let r = rig();
        let seen: Arc<Mutex<std::collections::BTreeMap<String, usize>>> = Arc::default();
        let tally = seen.clone();
        // Since when the swap is in somebody's way (`swap::passing`), and the longest that lasted.
        let mut since: Option<Instant> = None;
        *r.docs.shared.writing.fake_swap.lock().unwrap() = Some(Box::new(move |temp, real| {
            let done = match swaps {
                Swaps::Here => swap::swap(temp, real),
                // Now and then access denied, as on Windows while the other one renames its file to the same name.
                Swaps::InTwo if u8::from_str_radix(&rapp_net::crypto::random_hex(1), 16).unwrap() < 6 => {
                    Err(SwapErr::Io(swap::windows_error(5)))
                }
                Swaps::InTwo => swap::in_two(temp, real, moment),
                Swaps::OverInTwo => {
                    let old = swap::third(temp);
                    fs::rename(real, &old).unwrap();
                    moment();
                    fs::rename(temp, real).unwrap();
                    fs::rename(&old, temp).unwrap();
                    Ok(())
                }
            };
            let k = match &done {
                Ok(()) => "ok".to_string(),
                Err(SwapErr::Io(e)) => format!("{:?} {:?}", e.kind(), e.raw_os_error()),
                Err(e) => format!("{e:?}"),
            };
            let mut tally = tally.lock().unwrap();
            *tally.entry(k).or_default() += 1;
            match &done {
                Err(SwapErr::Io(e)) if swap::passing(e) => drop(since.get_or_insert_with(Instant::now)),
                _ => {
                    if let Some(at) = since.take() {
                        let ms = at.elapsed().as_millis() as usize;
                        let most = tally.entry("longest in the way (ms)".into()).or_default();
                        *most = (*most).max(ms);
                    }
                }
            }
            Some(done)
        }));
        let other = Other { waited: AtomicUsize::new(0), patient: swaps != Swaps::Here };
        let (written, over) = (Mutex::new(vec![]), AtomicBool::new(false));
        let made: Mutex<std::collections::BTreeMap<String, usize>> = Mutex::default();
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut last: Option<String> = None;
                for i in 0.. {
                    if i >= n && over.load(Ordering::SeqCst) {
                        break;
                    }
                    let now = other.again(|| fs::read_to_string(&r.f));
                    if let Some(l) = last.take().filter(|l| *l != now) {
                        written.lock().unwrap().push(l);
                    }
                    let base = if now.contains("theirs: ") { now } else { ONE.into() };
                    let new = set(&base, "theirs", &format!("{i} {}", rapp_net::crypto::random_hex(4)));
                    how(&r.f, &new, &other);
                    last = Some(new);
                    // About as often as we do, and never in step.
                    let pause = u64::from_str_radix(&rapp_net::crypto::random_hex(2), 16).unwrap() % 40_000;
                    std::thread::sleep(Duration::from_micros(pause));
                }
            });
            s.spawn(|| {
                for i in 0..n {
                    let w = r.ours(&format!("m-{i}"), &i.to_string());
                    let k = match w { Wrote::Done { .. } => "done".to_string(), Wrote::Same { .. } => "same".into(), w => format!("{w:?}") };
                    *made.lock().unwrap().entry(k).or_default() += 1;
                }
                over.store(true, Ordering::SeqCst);
            });
        });
        let seen = seen.lock().unwrap().clone();
        // Until every old file was looked at once more.
        let end = Instant::now() + Duration::from_secs(60);
        while !r.left().is_empty() {
            assert!(Instant::now() < end, "swaps: {seen:?}; {:?}", r.left().iter().map(|p| (p.clone(), fs::read_to_string(p))).collect::<Vec<_>>());
            std::thread::sleep(Duration::from_millis(50));
        }
        let written = written.into_inner().unwrap();
        let lost: Vec<String> = written.iter().filter(|w| !r.kept(w) && text(&r.f) != **w).cloned().collect();
        // And ours: each that was said to be there is in one too.
        for i in 0..n {
            if let Some(a) = r.docs.shared.store.answered(&r.f, &format!("m-{i}")) {
                let b = r.docs.shared.store.content(&r.f, a["rev"].as_str().unwrap()).unwrap();
                assert!(String::from_utf8(b).unwrap().contains(&format!("ours: {i}\n")), "{i}; swaps: {seen:?}");
            }
        }
        let made = made.into_inner().unwrap();
        eprintln!("ours: {made:?}; {} of theirs in between, {} lost; not there or in use {} times; swaps: {seen:?}", written.len(), lost.len(), other.waited.into_inner());
        // "same": they read ours in the moment it was there, and wrote on that.
        assert!(made.get("done").unwrap_or(&0) + made.get("same").unwrap_or(&0) > n * 9 / 10 && r.beside() == 1, "{made:?}");
        // The file is ours all along: never said to be somebody else's, read only and so on.
        assert!(!made.keys().any(|k| k.starts_with("No(")), "{made:?}; swaps: {seen:?}");
        (lost, written.len(), seen)
    }

    #[test]
    fn three_hundred_rounds() {
        rounds(300, in_place, Swaps::Here);
        rounds(300, renamed, Swaps::Here);
        rounds(300, held, Swaps::Here);
    }

    /// The swaps in two steps as on Windows, here too, and the other one in that moment.
    ///
    /// Not on Windows: there the swap already is in two steps and in the way of the other one for real, and
    /// `three_hundred_rounds` is that (Windows round 5, report-5: 8 runs of 8, 24 trips with 0 lost, real os error 5 3–60
    /// times a trip, all waited for, at most 23–69 ms). This one puts its moments and its os error 5 on top of those; in the
    /// trip of `renamed` 29–31 of 300 were `Conflict` then, and done + same 269–270, on the line of > 270: two failures on top
    /// of each other, not what the product does. Here, where the swap is one step, it is how the Windows way is run.
    #[cfg(not(windows))]
    #[test]
    fn three_hundred_rounds_as_on_windows() {
        rounds(300, in_place, Swaps::InTwo);
        rounds(300, renamed, Swaps::InTwo);
        rounds(300, held, Swaps::InTwo);
    }

    /// Why not `ReplaceFileW`: a second step over what is there loses what the other one wrote in between.
    #[test]
    #[ignore = "shows a loss; minutes"]
    fn over_in_two_loses() {
        let (lost, written, seen) = rounds_on(300, in_place, Swaps::OverInTwo);
        eprintln!("{} of {written} lost; swaps: {seen:?}", lost.len());
        assert!(!lost.is_empty());
    }

    #[test]
    #[ignore = "takes minutes"]
    fn four_thousand_rounds() {
        rounds(4000, in_place, Swaps::Here);
        rounds(4000, renamed, Swaps::Here);
    }
}
