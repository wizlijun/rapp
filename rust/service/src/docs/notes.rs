//! The notes on a document (step 2 spec §9). One is in two places: a mark in the text, and a node in the `.note.md` beside it,
//! both as note.md writes them. Of a document outside note.md's vaults, with no such file beside it, they are in
//! `side.note.md` in its folder in the store, and nothing is put into the text.
//!
//! The mark goes first, then the node: a node with no mark is turned into plain text by note.md, and the question is lost.
//! What a node has no room for is in `anchors.json` in the same folder: what is around the words, to find them by later, and
//! what is still to be written. An agent that writes a whole document anew often loses the marks; they are put back where the
//! words are, if that is sure, and only then.
//!
//! Everything about the notes of one document happens under its [`Seat`].

use super::place::{self, No};
use super::write::{hold, Job, Next as To, Wrote};
use super::{At, Docs, Who};
use crate::res::local::now_ms;
use crate::state::State;
use rapp_docs::anchor::{self, Found, Page, Want};
use rapp_docs::log::How;
use rapp_docs::marks::{self, Kind, Mark, NoMark};
use rapp_docs::note::{self, Change, Node, Type, Under, PLACE};
use rapp_net::line::{err, ok};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// The longest words a note is on, and the longest note, in letters.
const QUOTE: usize = 1000;
const TEXT: usize = 4000;
/// An answer; a request is one line, and it has to fit.
const ANSWER: usize = 40_000;
/// How often one note is put back in so long.
const BACK: usize = 2;
const BACK_MS: u64 = 10 * 60 * 1000;
/// One that is in neither file is forgotten after this.
const GONE_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// So many lines are put right at once: each costs one look at the whole file.
const LINES: usize = 50;
/// The list of the notes is one line, no longer than `FILES_LINE`.
const MOST_LIST: usize = 900 * 1024;
/// The waits before something that could not be written is tried again: this, doubled each time, up to the other.
const RETRY: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(60);

/// How long a document is left to whoever is writing it.
#[derive(Clone, Copy)]
struct Pace {
    /// Nobody wrote it for so long: a mark may go into it.
    quiet: Duration,
    /// A note does not wait longer than this for that.
    most: Duration,
}

const PACE: Pace = Pace { quiet: Duration::from_secs(5), most: Duration::from_secs(30) };

/// `anchors.json`.
#[derive(Serialize, Deserialize, Clone, Default)]
struct Book {
    /// The document.
    path: PathBuf,
    #[serde(default)]
    notes: Vec<Rec>,
    /// What is to be done yet, in its order.
    #[serde(default)]
    todo: Vec<Todo>,
}

/// One note, with all that is known of it.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Rec {
    /// What it is called, for good.
    key: String,
    /// `created` of its node.
    created: String,
    /// The words of its node as they were last seen; None: it has none.
    node: Option<String>,
    /// The words it is on. "" for one at a place that was made in note.md.
    quote: String,
    /// What it says.
    text: String,
    /// It is a highlight.
    #[serde(default)]
    mark: bool,
    heading: String,
    before: String,
    after: String,
    line: u32,
    line_hash: String,
    status: Option<String>,
    #[serde(default)]
    asks: Vec<Ask>,
    /// Its words are not there any more, or it cannot be told where.
    #[serde(default)]
    dangling: bool,
    /// It is in `side.note.md`.
    #[serde(default)]
    own: bool,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    folded: bool,
    /// When it was put back (Unix milliseconds).
    #[serde(default)]
    back: Vec<u64>,
    /// Why it cannot be written; it waits all the same.
    #[serde(default)]
    why: Option<String>,
    /// Since when it is in neither file (Unix milliseconds): somebody took it out, or this is another branch.
    #[serde(default)]
    gone: Option<u64>,
}

/// One more question on the same words.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Ask {
    key: String,
    created: String,
    text: String,
    status: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Todo {
    mid: String,
    at: u64,
    by: Option<String>,
    cli: bool,
    key: String,
    act: Act,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "do", rename_all = "lowercase")]
enum Act {
    /// `marked`: its mark is in the text already.
    Add { marked: bool },
    Ask { created: String, text: String },
    Text { text: String },
    Close,
    Open,
    Hang { quote: String, heading: String, before: String, after: String },
    Reply { text: String },
    Done { text: String },
}

/// What was asked for, as it came.
struct New {
    act: Act,
    /// The note to be made.
    add: Option<Rec>,
    key: String,
}

fn act_of(v: &Value, cli: bool) -> Option<New> {
    let word = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
    let within = |s: &str, most: usize| s.chars().count() <= most;
    let (quote, text) = (word("quote"), word("text"));
    if !within(&quote, QUOTE) || !within(&text, if cli { ANSWER } else { TEXT }) {
        return None;
    }
    let heading: String = word("heading").chars().take(QUOTE).collect();
    // Their spaces and line ends say something.
    let around = |k: &str| v[k].as_str().unwrap_or_default();
    let (before, after) = (anchor::last(around("before"), 30).to_string(), anchor::first(around("after"), 30).to_string());
    let asking = |text: String| if note::asks(&text) { text } else { format!("{text}？") };
    let (add, act) = match (v["do"].as_str()?, cli) {
        ("add", false) => {
            let kind = v["kind"].as_str()?;
            let mark = kind == "mark";
            if quote.is_empty() || !["note", "question", "mark"].contains(&kind) || mark != text.is_empty() {
                return None;
            }
            let text = if kind == "question" { asking(text) } else { text };
            (Some(Rec { quote, text, mark, heading, before, after, ..Rec::default() }), Act::Add { marked: false })
        }
        ("ask", false) if !text.is_empty() => (None, Act::Ask { created: String::new(), text: asking(text) }),
        ("text", false) if !text.is_empty() => (None, Act::Text { text }),
        ("close", false) => (None, Act::Close),
        ("open", false) => (None, Act::Open),
        ("hang", false) if !quote.is_empty() => (None, Act::Hang { quote, heading, before, after }),
        ("reply", true) if !text.is_empty() => (None, Act::Reply { text }),
        ("done", true) => (None, Act::Done { text }),
        _ => return None,
    };
    let key = v["key"].as_str().unwrap_or_default().to_string();
    (add.is_some() || !key.is_empty()).then_some(New { act, add, key })
}

/// Says what is to change, from the nodes of a file and the number of one of them; None: it is not there.
type Make<'m, 'c> = &'m mut dyn FnMut(&[Node], usize) -> Option<Vec<Change<'c>>>;

/// What became of something that was to be done.
enum Did {
    Done,
    Later,
    /// It cannot be done; the answer that says why.
    Never(Value),
}

fn unwritable(why: &str) -> Value {
    let mut v = err("unwritable");
    v["why"] = json!(why);
    v
}

fn no_mark(e: NoMark) -> Value {
    err(match e {
        NoMark::NoPlace => "no_place",
        NoMark::Overlap => "overlap",
    })
}

fn did(w: Wrote) -> Did {
    match w {
        Wrote::Done { .. } | Wrote::Same { .. } => Did::Done,
        Wrote::No(no) => Did::Never(unwritable(no.as_str())),
        Wrote::Gone => Did::Never(err("gone")),
        Wrote::Conflict(_) | Wrote::Busy | Wrote::Full | Wrote::Off => Did::Later,
        Wrote::Moved(to) => Did::Never(json!({"ok": false, "error": super::home::MOVED, "to": to})),
    }
}

fn iso(ms: u64) -> String {
    let at = chrono::DateTime::from_timestamp_millis(ms as i64).unwrap_or_default();
    at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn ms_of(iso: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(iso).ok().map(|t| t.timestamp_millis())
}

/// The question or the note that is the words of the annotation `i`.
fn child(nodes: &[Node], i: usize) -> Option<usize> {
    note::children(nodes, i).find(|&k| matches!(nodes[k].ty, Type::Note | Type::Question))
}

/// What note.md names the node of a mark.
fn node_words(m: &Mark) -> &str {
    if m.kind == Kind::Point { PLACE } else { &m.quote }
}

/// Whether two notes say the same: in a table a bar is written in another way.
fn alike(a: &str, b: &str) -> bool {
    a.trim().replace('|', "｜") == b.trim().replace('|', "｜")
}

impl Rec {
    fn want(&self) -> Want<'_> {
        let hash = Some(self.line_hash.as_str()).filter(|h| !h.is_empty());
        Want { quote: &self.quote, heading: &self.heading, before: &self.before, after: &self.after, line_hash: hash }
    }

    /// Where its words are in `page`, if that is sure.
    fn find(&self, page: &Page) -> Option<Range<usize>> {
        let lines = self.quote.replace("\r\n", "\n").replace('\n', if page.md().contains("\r\n") { "\r\n" } else { "\n" });
        match page.find(&Want { quote: &lines, ..self.want() }) {
            Found::At(r) => Some(r),
            _ => None,
        }
    }

    /// Its words are at `at` now.
    fn is_at(&mut self, page: &Page, at: &Range<usize>) {
        let h = page.here(at);
        (self.heading, self.before, self.after, self.line, self.line_hash) = (h.heading, h.before, h.after, h.line, h.line_hash);
        self.dangling = false;
    }

    /// Its mark is `m`.
    fn has(&mut self, page: &Page, m: &Mark) {
        let md = page.md();
        let at = match m.kind {
            Kind::Wrap => {
                let from = md[m.at.clone()].find(&m.quote).map_or(m.at.start, |i| m.at.start + i);
                from..from + m.quote.len()
            }
            // Its words are before it; if they are not, all there is to go by is the place.
            _ => self.find(page).filter(|r| r.end <= m.at.start && !md[r.end..m.at.start].contains("\n\n")).unwrap_or(m.at.end..m.at.end),
        };
        self.is_at(page, &at);
        self.gone = None;
    }

    /// Whether `m` is a mark of this one, whose words are at `at` in `md`.
    fn is_mark(&self, md: &str, at: &Range<usize>, m: &Mark) -> bool {
        let there = match m.kind {
            Kind::Point => at.end <= m.at.start && !md[at.end..m.at.start].contains('\n'),
            _ => m.at.start <= at.start && at.end <= m.at.end,
        };
        there && (m.kind == Kind::High) == self.mark && (self.mark || alike(&m.note, &self.text))
    }

    /// It is put back once more; false when that was often enough.
    fn once_more(&mut self) -> bool {
        let now = now_ms();
        self.back.retain(|t| now.saturating_sub(*t) < BACK_MS);
        let ok = self.back.len() < BACK;
        if ok {
            self.back.push(now);
        }
        ok
    }

    fn kind(&self) -> Type {
        if note::asks(&self.text) { Type::Question } else { Type::Note }
    }

    fn closed(&self) -> bool {
        self.folded || self.status.as_deref() == Some("closed")
    }
}

/// The nodes of `recs`, which are in one file, by their numbers.
fn links(nodes: &[Node], recs: &[&Rec]) -> Vec<Option<usize>> {
    let mut out = vec![None; recs.len()];
    let mut taken = HashSet::new();
    let is = |i: usize, r: &Rec| nodes[i].ty == Type::Annotation || r.mark && nodes[i].ty == Type::Highlight;
    let time = |i: usize, r: &Rec| nodes[i].created.as_deref().unwrap_or_default() == r.created;
    let words = |i: usize, r: &Rec| Some(&nodes[i].text) == r.node.as_ref();
    let says = |i: usize, r: &Rec| child(nodes, i).is_some_and(|c| alike(&nodes[c].text, &r.text));
    for step in 0..4 {
        for (k, r) in recs.iter().enumerate().filter(|(_, r)| r.node.is_some()) {
            if out[k].is_some() {
                continue;
            }
            let test = |i: usize| match step {
                0 => is(i, r) && time(i, r) && words(i, r) && (!r.created.is_empty() || says(i, r)),
                // note.md took it off its place.
                1 => nodes[i].ty == Type::Manual && !r.created.is_empty() && time(i, r) && words(i, r),
                // Its words were changed in the text, where the mark is around them.
                2 => is(i, r) && !r.created.is_empty() && time(i, r),
                _ => is(i, r) && r.created.is_empty() && time(i, r) && words(i, r),
            };
            out[k] = (0..nodes.len()).find(|i| !taken.contains(i) && test(*i));
            taken.extend(out[k]);
        }
    }
    out
}

/// Which of `marks` each of `recs` has in `page`. Where there are as many as there are notes that say the same of the same words,
/// they go by their order; else by what is around them.
fn pairs(page: &Page, marks: &[Mark], recs: &[&Rec]) -> Vec<Option<usize>> {
    let mut out = vec![None; recs.len()];
    let mut seen = vec![false; recs.len()];
    for k in 0..recs.len() {
        let Some(words) = recs[k].node.as_deref().filter(|_| !seen[k] && !recs[k].mark) else { continue };
        let says = &recs[k].text;
        let mut left: Vec<usize> = (0..marks.len()).filter(|&m| marks[m].kind != Kind::High && node_words(&marks[m]) == words && alike(&marks[m].note, says)).collect();
        let mut same: Vec<usize> = (k..recs.len()).filter(|&j| recs[j].node.as_deref() == Some(words) && alike(&recs[j].text, says) && !recs[j].mark).collect();
        same.iter().for_each(|&j| seen[j] = true);
        if left.len() == same.len() {
            same.sort_by_key(|&j| recs[j].line);
            same.iter().zip(left).for_each(|(&j, m)| out[j] = Some(m));
            continue;
        }
        for j in same {
            let Some(at) = recs[j].find(page) else { continue };
            if let Some(i) = left.iter().position(|&m| recs[j].is_mark(page.md(), &at, &marks[m])) {
                out[j] = Some(left.remove(i));
            }
        }
    }
    out
}

/// The headings above the byte `at` that note.md makes nodes of, the topmost first: all but those of the first level.
fn above(all: &[anchor::Heading], at: usize) -> Vec<&anchor::Heading> {
    let mut out: Vec<&anchor::Heading> = vec![];
    for h in all.iter().filter(|h| h.at <= at) {
        out.retain(|o| h.level > 1 && o.level < h.level);
        if h.level > 1 {
            out.push(h);
        }
    }
    out
}

/// `md` with the mark of `r`, and the mark. `Err(None)`: its words are not there.
fn put(md: &str, r: &Rec) -> Result<(String, Mark), Option<NoMark>> {
    let at = r.find(&Page::new(md)).ok_or(None)?;
    if let Some(m) = marks::find(md).into_iter().find(|m| r.is_mark(md, &at, m)) {
        // It got there before the service ended the last time.
        return Ok((md.into(), m));
    }
    marks::place(md, at, if r.mark { Kind::High } else { Kind::Wrap }, &r.text).map_err(Some)
}

/// The place where the notes of one document are worked on, by one at a time.
#[derive(Default)]
struct Seat {
    lock: Mutex<()>,
    /// There is a task that writes what is to be written.
    runs: AtomicBool,
    kick: Notify,
}

/// By the service, as a test has several, and the document.
type Seats = HashMap<(usize, PathBuf), Arc<Seat>>;

static SEATS: LazyLock<Mutex<Seats>> = LazyLock::new(Mutex::default);

fn seat(docs: &Docs, real: &Path) -> Arc<Seat> {
    let mut seats = SEATS.lock().unwrap();
    seats.retain(|_, s| Arc::strong_count(s) > 1);
    seats.entry((Arc::as_ptr(&docs.shared) as usize, real.into())).or_default().clone()
}

/// When there is something to do again.
#[derive(Debug, PartialEq)]
enum When {
    /// When something changes.
    Never,
    In(Duration),
    /// It did not work: after a while, and a longer one each time.
    Again,
    /// When documents may be written.
    On,
}

/// The notes of one document, while they are worked on.
struct Desk<'a> {
    docs: &'a Docs,
    real: &'a Path,
    pace: Pace,
    book: Book,
    /// `anchors.json` as it is.
    saved: Vec<u8>,
    rev: Option<String>,
}

impl<'a> Desk<'a> {
    /// None: what is known of them cannot be read now, and must not be written over.
    fn open(docs: &'a Docs, real: &'a Path, pace: Pace) -> Option<Desk<'a>> {
        let at = docs.shared.store.folder(real).join("anchors.json");
        let mut saved = match std::fs::read(&at) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(_) => return None,
        };
        let book = serde_json::from_slice::<Book>(&saved).unwrap_or_else(|_| {
            if !std::mem::take(&mut saved).is_empty() {
                // Somebody may still read in it.
                let _ = std::fs::rename(&at, at.with_extension("json.bad"));
            }
            Book { path: real.into(), ..Book::default() }
        });
        Some(Desk { docs, real, pace, book, saved, rev: note_rev(docs, real) })
    }

    fn save(&mut self) -> bool {
        let Ok(bytes) = serde_json::to_vec(&self.book) else { return false };
        let nothing = self.saved.is_empty() && self.book.notes.is_empty() && self.book.todo.is_empty();
        if bytes == self.saved || nothing {
            return true;
        }
        let store = &self.docs.shared.store;
        let ok = store.save(&store.folder(self.real).join("anchors.json"), &bytes, false).is_ok();
        if ok {
            self.saved = bytes;
        }
        ok
    }

    /// Those who watch hear that the notes are others, if they are.
    fn tell(&self) {
        if note_rev(self.docs, self.real) != self.rev {
            self.docs.tell_more();
        }
    }

    fn md(&self) -> Option<String> {
        String::from_utf8(std::fs::read(self.real).ok()?).ok()
    }

    fn file(&self, own: bool) -> Option<PathBuf> {
        if own { Some(self.docs.shared.store.folder(self.real).join("side.note.md")) } else { place::companion(self.real) }
    }

    fn file_text(&self, own: bool) -> Option<String> {
        std::fs::read_to_string(self.file(own)?).ok()
    }

    /// Whether new notes go into rApp's own file (§9.2).
    fn own(&self) -> bool {
        place::companion(self.real).is_none_or(|p| !p.exists() && place::vaults(self.real).is_empty())
    }

    /// Which note `key` is, or is a question below.
    fn number(&self, key: &str) -> Option<usize> {
        self.book.notes.iter().position(|r| r.key == key || r.asks.iter().any(|a| a.key == key))
    }

    /// A time no other note has: they are told apart by it.
    fn time(&self) -> String {
        let taken: HashSet<&str> = self.book.notes.iter().flat_map(|r| std::iter::once(&r.created).chain(r.asks.iter().map(|a| &a.created))).map(String::as_str).collect();
        (now_ms()..).map(iso).find(|t| !taken.contains(t.as_str())).expect("time goes on")
    }

    fn free_key(&self, key: String) -> String {
        if self.number(&key).is_none() {
            return key;
        }
        (2..).map(|n| format!("{key}|{n}")).find(|k| self.number(k).is_none()).expect("one is free")
    }

    /// Takes in what is in the files: notes made in note.md, and what became of ours there.
    fn know(&mut self) {
        for own in [false, true] {
            let Some(note::Outline { nodes, sound: true }) = self.file_text(own).map(|t| note::parse(&t)) else { continue };
            let mine: Vec<usize> = (0..self.book.notes.len()).filter(|&k| self.book.notes[k].own == own).collect();
            let at = links(&nodes, &mine.iter().map(|&k| &self.book.notes[k]).collect::<Vec<_>>());
            for (&k, i) in mine.iter().zip(&at) {
                if let Some(i) = i.filter(|&i| nodes[i].ty == Type::Annotation) {
                    self.learn(k, &nodes, i);
                }
            }
            // Those that wait for a node, or whose node is plain text now: a new one that says the same is for them.
            let adding = |key: &str| self.book.todo.iter().any(|t| t.key == key && matches!(t.act, Act::Add { .. }));
            let waits = |k: usize, at: Option<usize>| at.map_or(adding(&self.book.notes[k].key), |i| nodes[i].ty == Type::Manual);
            let mut wait: Vec<usize> = mine.iter().zip(&at).filter(|(k, at)| waits(**k, **at)).map(|(k, _)| *k).collect();
            for i in (0..nodes.len()).filter(|i| nodes[*i].ty == Type::Annotation && !at.contains(&Some(*i))) {
                let says = child(&nodes, i).map_or("", |c| &nodes[c].text);
                let same = |k: &usize| {
                    let r = &self.book.notes[*k];
                    let words = r.node.as_ref().unwrap_or(&r.quote);
                    (*words == nodes[i].text || r.node.is_none() && nodes[i].text == PLACE) && alike(&r.text, says)
                };
                if let Some(n) = wait.iter().position(same) {
                    wait.remove(n);
                    continue;
                }
                let key = self.free_key(note::key(&nodes, i));
                let created = nodes[i].created.clone().unwrap_or_default();
                self.book.notes.push(Rec { key, created, line: nodes[i].line.unwrap_or(0), own, ..Rec::default() });
                self.learn(self.book.notes.len() - 1, &nodes, i);
            }
        }
    }

    /// The note `k` is what its node `i` says.
    fn learn(&mut self, k: usize, nodes: &[Node], i: usize) {
        let words = child(nodes, i);
        let mut asks = vec![];
        for q in note::children(nodes, i).filter(|&q| Some(q) != words && matches!(nodes[q].ty, Type::Note | Type::Question)) {
            let n = &nodes[q];
            let created = n.created.clone().unwrap_or_default();
            let known = self.book.notes[k].asks.iter().find(|a| a.created == created && (!created.is_empty() || a.text == n.text));
            let key = known.map(|a| a.key.clone()).unwrap_or_else(|| self.free_key(note::key(nodes, q)));
            asks.push(Ask { key, created, text: n.text.clone(), status: n.status.clone() });
        }
        // Those that are not there yet, or went away while the person had other words for them.
        let waits = |a: &&Ask| {
            let is = |t: &Todo| matches!(&t.act, Act::Ask { created, .. } if *created == a.created) || matches!(t.act, Act::Text { .. }) && t.key == a.key;
            self.book.todo.iter().any(is)
        };
        let more: Vec<Ask> = self.book.notes[k].asks.iter().filter(|a| waits(a) && !asks.iter().any(|b| b.created == a.created)).cloned().collect();
        asks.extend(more);
        let r = &mut self.book.notes[k];
        if r.node.as_ref() != Some(&nodes[i].text) {
            r.quote = if nodes[i].text == PLACE { String::new() } else { nodes[i].text.clone() };
            r.node = Some(nodes[i].text.clone());
        }
        r.text = words.map_or(String::new(), |c| nodes[c].text.clone());
        r.status = words.and_then(|c| nodes[c].status.clone());
        (r.asks, r.gone) = (asks, None);
    }

    /// Writes the text of the document.
    fn write(&self, who: &Who, make: &mut dyn FnMut(&str) -> Option<String>) -> Wrote {
        let job = Job { real: self.real, mid: None, who, companion: false, later: false };
        self.docs.write(&job, &mut |b| match std::str::from_utf8(b).ok().and_then(&mut *make) {
            Some(t) => To::Write(t.into_bytes()),
            None => To::Conflict(Value::Null),
        })
    }

    /// Writes the file the notes are in. `make` gets its text, a new one's if there is none, and gives it back changed.
    fn note(&self, own: bool, who: &Who, make: &mut dyn FnMut(&str) -> Option<String>) -> Did {
        let Some(at) = self.file(own) else { return Did::Never(unwritable(No::Kind.as_str())) };
        let title = self.real.file_stem().unwrap_or_default().to_string_lossy();
        let mut why = err("no_note");
        let mut full = |t: &str| {
            let t = if t.is_empty() { note::fresh(&title, &iso(now_ms())) } else { t.to_string() };
            if !note::parse(&t).sound {
                why = unwritable("fence");
                return None;
            }
            let new = make(&t)?;
            Some(if own || new == t { new } else { self.lines(new) })
        };
        if own {
            let was = std::fs::read_to_string(&at).unwrap_or_default();
            return match full(&was) {
                Some(new) if new == was || self.docs.shared.store.save(&at, new.as_bytes(), false).is_ok() => Did::Done,
                Some(_) => Did::Later,
                None => Did::Never(why),
            };
        }
        let job = Job { real: &at, mid: None, who, companion: true, later: false };
        let mut refused = false;
        let wrote = self.docs.write(&job, &mut |b| {
            let new = std::str::from_utf8(b).ok().and_then(&mut full);
            refused = new.is_none();
            new.map_or(To::Conflict(Value::Null), |t| To::Write(t.into_bytes()))
        });
        match wrote {
            Wrote::Conflict(_) if refused => Did::Never(why),
            w => did(w),
        }
    }

    /// `text`, the file beside the document, with the right lines where they are sure.
    fn lines(&self, text: String) -> String {
        let Some(md) = self.md() else { return text };
        let nodes = note::parse(&text).nodes;
        let line = |at: usize| md[..at].matches('\n').count() as u32 + 1;
        // Marks and headings by what their nodes are called, with their lines in the text.
        let mut there: HashMap<(bool, String, String), Vec<u32>> = HashMap::new();
        for m in marks::find(&md).iter().filter(|m| m.kind != Kind::High) {
            there.entry((true, node_words(m).into(), m.note.trim().into())).or_default().push(line(m.at.start));
        }
        for h in anchor::headings(&md).into_iter().filter(|h| h.level > 1) {
            there.entry((false, h.text, String::new())).or_default().push(h.line);
        }
        let mut own: HashMap<(bool, String, String), Vec<usize>> = HashMap::new();
        for (i, n) in nodes.iter().enumerate().filter(|(_, n)| matches!(n.ty, Type::Annotation | Type::Toc)) {
            let says = child(&nodes, i).filter(|_| n.ty == Type::Annotation).map_or(String::new(), |c| nodes[c].text.trim().into());
            own.entry((n.ty == Type::Annotation, n.text.clone(), says)).or_default().push(i);
        }
        let mut changes: Vec<Change> = vec![];
        for (what, is) in &own {
            let Some(lines) = there.get(what).filter(|l| l.len() == is.len()) else { continue };
            let wrong = is.iter().zip(lines).filter(|(i, l)| nodes[**i].line != Some(**l));
            changes.extend(wrong.map(|(&of, &line)| Change::Line { of, line }));
        }
        changes.truncate(LINES);
        // The head says when it was changed, and that is so already.
        let updated = text.lines().find_map(|l| l.strip_prefix("updated: ")).map_or_else(|| iso(now_ms()), String::from);
        if changes.is_empty() { text } else { note::change(&text, &changes, &updated).unwrap_or(text) }
    }

    /// How long until nobody has written the document for a while. What we wrote does not count: that is no agent at work.
    fn quiet_in(&self) -> Duration {
        let Ok(age) = std::fs::metadata(self.real).and_then(|m| m.modified()).map(|t| t.elapsed().unwrap_or_default()) else { return Duration::ZERO };
        if age >= self.pace.quiet {
            return Duration::ZERO;
        }
        let last = self.docs.shared.store.rows(self.real, now_ms()).pop();
        let ours = last.filter(|r| r.how != How::External).is_some_and(|r| std::fs::read(self.real).is_ok_and(|b| rapp_docs::rev(&b) == r.rev));
        if ours { Duration::ZERO } else { self.pace.quiet - age }
    }

    /// Whether `t` is written into the text of the document, too.
    fn in_text(&self, t: &Todo) -> bool {
        let Some(r) = self.book.notes.iter().find(|r| r.key == t.key && !r.own) else { return false };
        match t.act {
            Act::Add { marked } => !marked,
            Act::Text { .. } => r.node.is_some() && !r.dangling,
            Act::Hang { .. } => true,
            _ => false,
        }
    }

    /// Does what is to be done and may be done now.
    fn work(&mut self) -> When {
        let mut when = When::Never;
        let mut held: HashSet<usize> = HashSet::new();
        for t in self.book.todo.clone() {
            // Those of one note stay in their order.
            let k = self.number(&t.key).unwrap_or(usize::MAX);
            if held.contains(&k) {
                continue;
            }
            if self.in_text(&t) {
                let left = (Duration::from_millis(t.at) + self.pace.most).saturating_sub(Duration::from_millis(now_ms()));
                let wait = self.quiet_in().min(left);
                if !wait.is_zero() {
                    held.insert(k);
                    when = match when {
                        When::In(d) => When::In(d.min(wait)),
                        When::Never => When::In(wait),
                        w => w,
                    };
                    continue;
                }
            }
            match self.do_it(&t) {
                Did::Done => self.is_done(&t, Some("ok")),
                Did::Never(e) if ["no_note", "no_place", "overlap", "bad_args"].iter().any(|w| e["error"] == *w) => {
                    if e["error"] == "no_note" {
                        self.keep_words(&t);
                    }
                    self.is_done(&t, None);
                }
                d => {
                    if let (Did::Never(e), Some(r)) = (d, self.book.notes.get_mut(k)) {
                        r.why = e["why"].as_str().or(e["error"].as_str()).map(String::from);
                    }
                    held.insert(k);
                    when = When::Again;
                }
            }
            self.save();
        }
        when
    }

    /// The note of `t` went out of both files after new words or a question were taken in. The person's phone does not have them
    /// any more: the note is one from here on whose place is gone, and has them.
    fn keep_words(&mut self, t: &Todo) {
        let Some(k) = self.number(&t.key) else { return };
        let Act::Text { text } = &t.act else {
            if matches!(t.act, Act::Ask { .. }) {
                // It has the question already.
                let r = &mut self.book.notes[k];
                (r.node, r.dangling, r.gone) = (None, true, None);
            }
            return;
        };
        let new = marks::clean_note(text, false);
        let open = note::asks(&new).then(|| "open".to_string());
        let r = &mut self.book.notes[k];
        match r.asks.iter_mut().find(|a| a.key == t.key) {
            Some(a) => (a.text, a.status) = (new, open),
            None => (r.text, r.status, r.done) = (new, open, false),
        }
        (r.node, r.dangling, r.gone) = (None, true, None);
    }

    /// Whether the note `k` was in the files, and is in none of them now.
    fn is_gone(&self, k: usize, md: &str) -> bool {
        let r = &self.book.notes[k];
        if r.own || r.node.is_none() {
            return false;
        }
        let beside = self.file_text(false).map(|t| note::parse(&t));
        if beside.as_ref().is_some_and(|o| !o.sound) {
            return false;
        }
        let (recs, at) = self.there(&beside.map(|o| o.nodes).unwrap_or_default());
        let Some(i) = recs.iter().position(|&o| o == k) else { return true };
        at[i].is_none() && pairs(&Page::new(md), &marks::find(md), &recs.iter().map(|&o| &self.book.notes[o]).collect::<Vec<_>>())[i].is_none()
    }

    /// `t` is not to be done any more. `state`: it was done, and that is its answer from now on, unless it has one.
    fn is_done(&mut self, t: &Todo, state: Option<&str>) {
        if let Some(k) = self.number(&t.key) {
            self.book.notes[k].why = None;
        }
        let store = &self.docs.shared.store;
        if let Some(state) = state.filter(|_| store.answered(self.real, &t.mid).is_none()) {
            let _ = store.answer(self.real, &t.mid, now_ms(), &self.answer(t, state));
        }
        self.book.todo.retain(|o| o.mid != t.mid);
    }

    /// The answer to `t`: of a new question its own key.
    fn answer(&self, t: &Todo, state: &str) -> Value {
        let asked = match &t.act {
            Act::Ask { created, .. } => self.book.notes.iter().flat_map(|r| &r.asks).find(|a| a.created == *created).map(|a| a.key.clone()),
            _ => None,
        };
        ok(json!({"key": asked.unwrap_or(t.key.clone()), "state": state}))
    }

    /// Everything that is due: what was asked for, and then what others have lost.
    fn pass(&mut self) -> When {
        if self.file_text(false).is_none() && self.saved.is_empty() {
            return When::Never;
        }
        if self.md().is_none() {
            // It may only be on its way from one place to another.
            return if self.book.todo.is_empty() { When::Never } else { When::Again };
        }
        if !self.docs.may_write() {
            return if self.book.todo.is_empty() { When::Never } else { When::On };
        }
        self.know();
        let when = self.work();
        let wait = self.quiet_in();
        let when = match when {
            When::Again => When::Again,
            w if wait.is_zero() => if self.care() { w } else { When::Again },
            When::In(d) => When::In(d.min(wait)),
            _ => When::In(wait),
        };
        self.save();
        self.tell();
        when
    }

    /// Does `t`. It may have been done in part before the service ended.
    fn do_it(&mut self, t: &Todo) -> Did {
        let who = Who { name: t.by.clone(), how: if t.cli { How::Cli } else { How::App }, cli: t.cli, term: None, from: None };
        let Some(k) = self.number(&t.key) else { return Did::Never(err("no_note")) };
        let r = self.book.notes[k].clone();
        let ask = r.asks.iter().position(|a| a.key == t.key);
        let question = ask.is_some() || r.kind() == Type::Question && !r.mark;
        match &t.act {
            Act::Add { marked } => {
                if !marked {
                    if let Some(not) = self.mark(k, &who) {
                        return not;
                    }
                }
                if self.book.notes[k].node.is_none() {
                    // Its words are gone: it waits on none for the person.
                    return Did::Done;
                }
                if let Some(Act::Add { marked }) = self.book.todo.iter_mut().find(|o| o.mid == t.mid).map(|o| &mut o.act) {
                    *marked = true;
                }
                if !self.save() {
                    return Did::Later;
                }
                let d = self.add_node(k, &who);
                if matches!(d, Did::Done) && r.mark && !r.own {
                    // The highlight is in the text, and nothing is ever said of it.
                    self.book.notes.remove(k);
                }
                d
            }
            // It is made with the note itself, if that ever gets a node.
            Act::Ask { .. } if r.node.is_none() => Did::Done,
            Act::Ask { created, text } => match self.whole(k) {
                Some(not) => not,
                None => self.ask(k, created, text, &who),
            },
            Act::Text { text } => self.say(k, ask, text, &who),
            Act::Close | Act::Open => {
                let to = if matches!(t.act, Act::Close) { "closed" } else { "open" };
                if question && r.node.is_some() {
                    let d = self.on_words(k, ask, &who, &mut |nodes, q| {
                        let other = nodes[q].ty == Type::Question && nodes[q].status.as_deref() != Some(to);
                        Some(if other { vec![Change::Status { of: q, to }] } else { vec![] })
                    });
                    if !matches!(d, Did::Done) {
                        return d;
                    }
                }
                let r = &mut self.book.notes[k];
                match ask {
                    Some(a) => r.asks[a].status = Some(to.into()),
                    None if question => r.status = Some(to.into()),
                    None => r.folded = to == "closed",
                }
                Did::Done
            }
            Act::Hang { quote, heading, before, after } => {
                let new = &mut self.book.notes[k];
                (new.quote, new.heading, new.before, new.after) = (quote.clone(), heading.clone(), before.clone(), after.clone());
                new.line_hash.clear();
                self.hang(k, r, &who)
            }
            Act::Reply { text } | Act::Done { text } => {
                let reply = matches!(t.act, Act::Reply { .. });
                if reply && !question {
                    return Did::Never(err("bad_args"));
                }
                if question {
                    let (body, by) = (if text.is_empty() { "已改" } else { text }, t.by.as_deref().unwrap_or("agent"));
                    let d = self.on_words(k, ask, &who, &mut |nodes, q| {
                        let has = note::children(nodes, q).any(|a| nodes[a].ty == Type::Answer);
                        Some(if !reply && has { vec![] } else { vec![Change::Answer { of: q, body, by }] })
                    });
                    if !matches!(d, Did::Done) {
                        return d;
                    }
                }
                if !reply && ask.is_none() {
                    self.book.notes[k].done = true;
                }
                self.know();
                Did::Done
            }
        }
    }

    /// The question `text` below the note `k`, unless it is there.
    fn ask(&mut self, k: usize, created: &str, text: &str, who: &Who) -> Did {
        let d = self.change(k, who, created, &mut |nodes, i| {
            let there = nodes.iter().any(|n| n.created.as_deref() == Some(created) && n.ty == Type::Question);
            Some(if there { vec![] } else { vec![Change::Ask { of: i, text }] })
        });
        if matches!(d, Did::Done) {
            self.know();
        }
        d
    }

    /// Puts the mark of the note `k` into the text; or, when there goes none, finds its words. If they are gone it has no node
    /// from then on. What is given back is why it was not done.
    fn mark(&mut self, k: usize, who: &Who) -> Option<Did> {
        let r = self.book.notes[k].clone();
        if r.own {
            let Some(md) = self.md() else { return Some(Did::Later) };
            let page = Page::new(&md);
            let found = r.find(&page);
            let r = &mut self.book.notes[k];
            // It stands in a list, where no line may end and no fence start.
            let words = if r.quote.contains(['\n', '\r']) || r.quote.starts_with("```") { PLACE.into() } else { r.quote.clone() };
            r.text = marks::clean_note(&r.text, false);
            r.node = found.is_some().then_some(words);
            match found {
                Some(at) => r.is_at(&page, &at),
                None => r.dangling = true,
            }
            return None;
        }
        let (mut got, mut lost) = (None, false);
        let wrote = self.write(who, &mut |md| {
            let done = put(md, &r);
            lost = done.is_err();
            got = done.ok();
            got.as_ref().map(|(t, _)| t.clone())
        });
        let r = &mut self.book.notes[k];
        match (did(wrote), got) {
            (Did::Done, Some((md, m))) => {
                r.node = Some(node_words(&m).into());
                if !r.mark {
                    r.text = m.note.clone();
                }
                r.has(&Page::new(&md), &m);
                None
            }
            (Did::Never(no), _) if no["error"] == "unwritable" => Some(Did::Never(no)),
            _ if lost => {
                (r.node, r.dangling) = (None, true);
                None
            }
            _ => Some(Did::Later),
        }
    }

    /// Makes the node of the note `k`, unless there is one: note.md may have been first.
    fn add_node(&mut self, k: usize, who: &Who) -> Did {
        let r = self.book.notes[k].clone();
        let Some(words) = r.node.clone() else { return Did::Never(err("no_note")) };
        let others: HashSet<&str> = self.book.notes.iter().filter(|o| o.key != r.key).map(|o| o.created.as_str()).collect();
        let Some(md) = self.md() else { return Did::Later };
        let heads = anchor::headings(&md);
        let at = md.split_inclusive('\n').take(r.line.saturating_sub(1) as usize).map(str::len).sum::<usize>();
        let under: Vec<Under> = above(&heads, at).into_iter().map(|h| Under { text: &h.text, line: h.line }).collect();
        let (ty, kind) = if r.mark { (Type::Highlight, Type::Highlight) } else { (Type::Annotation, r.kind()) };
        let mut created = r.created.clone();
        let d = self.note(r.own, who, &mut |text| {
            let nodes = note::parse(text).nodes;
            let says = |i: usize| r.mark || child(&nodes, i).is_some_and(|c| alike(&nodes[c].text, &r.text));
            let free = |n: &Node| n.created.as_deref().is_none_or(|c| !others.contains(c));
            let twin = (0..nodes.len()).find(|&i| nodes[i].ty == ty && nodes[i].text == words && says(i) && free(&nodes[i]));
            let mut text = match twin {
                Some(i) => {
                    created = nodes[i].created.clone().unwrap_or_default();
                    text.to_string()
                }
                None => {
                    created = r.created.clone();
                    note::change(text, &[Change::Add { under: &under, quote: &words, line: r.line, kind, text: &r.text }], &r.created)?
                }
            };
            // The questions that were asked before it had a node.
            for a in &r.asks {
                let nodes = note::parse(&text).nodes;
                let i = (0..nodes.len()).find(|&i| nodes[i].ty == ty && nodes[i].created.as_deref().unwrap_or_default() == created && nodes[i].text == words)?;
                if !note::children(&nodes, i).any(|q| nodes[q].created.as_deref() == Some(&a.created) && nodes[q].text == a.text) {
                    text = note::change(&text, &[Change::Ask { of: i, text: &a.text }], &a.created)?;
                }
            }
            Some(text)
        });
        let r = &mut self.book.notes[k];
        r.created = created;
        if kind == Type::Question && r.status.is_none() {
            r.status = Some("open".into());
        }
        d
    }

    /// Changes the file of the note `k`: `make` gets its nodes and the number of its own.
    fn change<'c>(&self, k: usize, who: &Who, now: &str, make: Make<'_, 'c>) -> Did {
        let r = &self.book.notes[k];
        if r.node.is_none() {
            return Did::Never(err("no_note"));
        }
        self.note(r.own, who, &mut |text| {
            let nodes = note::parse(text).nodes;
            let mine: Vec<&Rec> = self.book.notes.iter().filter(|o| o.own == r.own).collect();
            let i = links(&nodes, &mine)[mine.iter().position(|o| o.key == r.key)?]?;
            let changes = make(&nodes, i)?;
            if changes.is_empty() { Some(text.into()) } else { note::change(text, &changes, now) }
        })
    }

    /// The same for the words of the note: its question or its note, or those of its question `ask`.
    fn on_words<'c>(&self, k: usize, ask: Option<usize>, who: &Who, make: Make<'_, 'c>) -> Did {
        let ask = ask.map(|a| self.book.notes[k].asks[a].clone());
        self.change(k, who, &iso(now_ms()), &mut |nodes, i| {
            let first = child(nodes, i)?;
            let is = |q: &usize, a: &Ask| *q != first && nodes[*q].created.as_deref().unwrap_or_default() == a.created && (!a.created.is_empty() || nodes[*q].text == a.text);
            let q = match &ask {
                None => first,
                Some(a) => note::children(nodes, i).find(|q| is(q, a))?,
            };
            make(nodes, q)
        })
    }

    /// The node of the note `k` is a note again if note.md made plain text of it, and there again if its mark is.
    fn whole(&mut self, k: usize) -> Option<Did> {
        let r = &self.book.notes[k];
        if r.own || r.node.is_none() {
            return None;
        }
        let (recs, at) = self.there(&self.file_text(false).map(|t| note::parse(&t).nodes).unwrap_or_default());
        let i = recs.iter().position(|&o| o == k)?;
        let ty = at[i].and_then(|n| Some(self.file_text(false).map(|t| note::parse(&t).nodes)?.get(n)?.ty));
        let md = self.md()?;
        let (page, all) = (Page::new(&md), marks::find(&md));
        let marked = || pairs(&page, &all, &recs.iter().map(|&o| &self.book.notes[o]).collect::<Vec<_>>())[i];
        let d = match (ty, marked()) {
            (Some(Type::Manual), _) => self.lift(k),
            (None, Some(m)) => {
                // Below the heading that it is under now.
                self.book.notes[k].has(&page, &all[m]);
                self.add_node(k, &itself())
            }
            _ => return None,
        };
        (!matches!(d, Did::Done)).then_some(d)
    }

    /// Other words for a note, in its mark and in its node.
    fn say(&mut self, k: usize, ask: Option<usize>, text: &str, who: &Who) -> Did {
        // As long as it says what it did: its node is found by that.
        if let Some(not) = self.whole(k) {
            return not;
        }
        let r = self.book.notes[k].clone();
        let mut new = marks::clean_note(text, false);
        if ask.is_none() && !r.own && r.node.is_some() {
            let mut there = true;
            let wrote = self.write(who, &mut |md| {
                let all = marks::find(md);
                let mine: Vec<&Rec> = self.book.notes.iter().filter(|o| !o.own && o.gone.is_none()).collect();
                let i = mine.iter().position(|o| o.key == r.key).and_then(|i| pairs(&Page::new(md), &all, &mine)[i]);
                there = i.is_some();
                let m = &all[i?];
                let line = md[..m.at.start].rfind('\n').map_or(0, |i| i + 1);
                let rest = md[line..].split('\n').next().unwrap_or_default();
                // A bar would end the cell of a table.
                new = marks::clean_note(text, marks::plain(rest).text.contains('|'));
                let end = m.at.end - "<<}".len();
                Some(format!("{}{new}{}", &md[..end - m.note.len()], &md[end..]))
            });
            match did(wrote) {
                Did::Done => {}
                // It has none: its words are gone, or this was done before.
                _ if !there => {}
                d => return d,
            }
        }
        if r.node.is_some() {
            let d = self.on_words(k, ask, who, &mut |nodes, q| {
                Some(if nodes[q].text == new { vec![] } else { vec![Change::Text { of: q, text: &new }] })
            });
            if let (Some(a), Did::Never(e)) = (ask, &d) {
                if e["error"] == "no_note" {
                    // The question went away below its note: it is asked again, as it is now.
                    return self.ask(k, &r.asks[a].created, &new, who);
                }
            }
            if !matches!(d, Did::Done) {
                return d;
            }
        }
        let open = note::asks(&new).then(|| "open".to_string());
        let r = &mut self.book.notes[k];
        match ask {
            Some(a) => (r.asks[a].text, r.asks[a].status) = (new, open),
            None => (r.text, r.status, r.done) = (new, open, false),
        }
        Did::Done
    }

    /// Puts the note `k`, which was on nothing, on the words it has now. `was`: what it was before.
    fn hang(&mut self, k: usize, was: Rec, who: &Who) -> Did {
        if let Some(not) = self.mark(k, who) {
            self.book.notes[k] = was;
            return not;
        }
        let Some(new) = self.book.notes[k].node.clone() else {
            // The words are gone again.
            self.book.notes[k] = Rec { dangling: true, ..was };
            return Did::Never(err("no_place"));
        };
        let Some(old) = was.node else { return self.add_node(k, who) };
        // Its node has the old words yet.
        self.book.notes[k].node = Some(old.clone());
        let d = self.change(k, who, &iso(now_ms()), &mut |nodes, i| {
            // One that note.md made plain text of is a note again: it has a mark.
            let lift = (nodes[i].ty == Type::Manual).then_some(Change::Raise { of: i, ty: Type::Annotation, line: None, status: None });
            let words = (nodes[i].text != new).then_some(Change::Quote { of: i, text: &new });
            Some(words.into_iter().chain(lift).collect())
        });
        match d {
            Did::Done => self.book.notes[k].node = Some(new),
            // It was thrown away.
            Did::Never(e) if e["error"] == "no_note" => {
                self.book.notes[k].node = Some(new);
                return self.add_node(k, who);
            }
            // The mark is found where it is the next time.
            d => return d,
        }
        Did::Done
    }

    /// Looks whether all is as it was left, and mends what others lost (§9.4). False: something is to be tried again.
    fn care(&mut self) -> bool {
        self.know();
        let Some(md) = self.md() else { return true };
        let page = Page::new(&md);
        for r in self.book.notes.iter_mut().filter(|r| r.own && r.node.is_some()) {
            match r.find(&page) {
                Some(at) => r.is_at(&page, &at),
                None => r.dangling = true,
            }
        }
        let beside = self.file_text(false).map(|t| note::parse(&t));
        if beside.as_ref().is_some_and(|o| !o.sound) {
            // Nobody can tell what is in it.
            return true;
        }
        let now = now_ms();
        self.book.notes.retain(|r| r.gone.is_none_or(|t| now.saturating_sub(t) < GONE_MS));
        let nodes = beside.map(|o| o.nodes).unwrap_or_default();
        let busy: HashSet<String> = self.book.todo.iter().map(|t| t.key.clone()).collect();
        let all = marks::find(&md);
        let (recs, at) = self.there(&nodes);
        let has = pairs(&page, &all, &recs.iter().map(|&k| &self.book.notes[k]).collect::<Vec<_>>());
        let moved = self.rewritten(&page, &all, &nodes, &recs, &at, &has);
        let mut fine = true;
        for ((k, node), mark) in recs.into_iter().zip(at).zip(has) {
            let r = &mut self.book.notes[k];
            if busy.contains(&r.key) || r.node.is_none() {
                continue;
            }
            match (mark, node.map(|i| nodes[i].ty)) {
                (Some(m), Some(Type::Annotation)) => r.has(&page, &all[m]),
                (Some(m), is) => {
                    r.has(&page, &all[m]);
                    if r.once_more() && matches!(if is.is_some() { self.lift(k) } else { self.add_node(k, &itself()) }, Did::Later) {
                        // It was not even tried.
                        self.book.notes[k].back.pop();
                        fine = false;
                    }
                }
                (None, Some(Type::Annotation)) => {
                    let found = r.find(&page).is_some();
                    if let Some(&m) = moved.get(&k) {
                        fine &= self.follow(k, &page, &all[m]);
                    } else if r.closed() || !found {
                        r.dangling = !found;
                    } else if r.once_more() {
                        fine &= self.put_back(k);
                    } else {
                        r.dangling = true;
                    }
                }
                // Somebody took it out.
                (None, _) => {
                    r.gone.get_or_insert(now);
                }
            }
        }
        fine
    }

    /// Notes whose words are gone while there is a mark that says the same and is nobody's: somebody wrote its words anew and left
    /// the note on them, as an agent is told to. By their numbers, with that mark; not where several could be meant, and not for one
    /// that is closed, or has been without its words for longer: then the mark is another one that says the same.
    fn rewritten(&self, page: &Page, all: &[Mark], nodes: &[Node], recs: &[usize], at: &[Option<usize>], has: &[Option<usize>]) -> HashMap<usize, usize> {
        let mut lone: Vec<(usize, bool)> = vec![];
        for ((&k, node), mark) in recs.iter().zip(at).zip(has) {
            let r = &self.book.notes[k];
            let noted = node.is_some_and(|i| nodes[i].ty == Type::Annotation);
            if mark.is_none() && noted && !r.mark && r.node.is_some() && r.find(page).is_none() {
                lone.push((k, !r.closed() && !r.dangling));
            }
        }
        let free: Vec<usize> = (0..all.len()).filter(|m| all[*m].kind == Kind::Wrap && !has.contains(&Some(*m))).collect();
        let mut out = HashMap::new();
        for &(k, may) in &lone {
            let says = &self.book.notes[k].text;
            let mine: Vec<usize> = free.iter().copied().filter(|&m| alike(&all[m].note, says)).collect();
            if let ([m], 1, true) = (&mine[..], lone.iter().filter(|(o, _)| alike(&self.book.notes[*o].text, says)).count(), may) {
                let mut there = self.book.notes[k].clone();
                there.has(page, &all[*m]);
                let r = &self.book.notes[k];
                let same = |a: &str, b: &str| !a.trim().is_empty() && a == b;
                if there.heading == r.heading || same(&there.before, &r.before) || same(&there.after, &r.after) {
                    out.insert(k, *m);
                }
            }
        }
        out
    }

    /// The note `k` is on the words of `m` now. False: not yet.
    fn follow(&mut self, k: usize, page: &Page, m: &Mark) -> bool {
        let d = self.change(k, &itself(), &iso(now_ms()), &mut |nodes, i| {
            Some(if nodes[i].text == m.quote { vec![] } else { vec![Change::Quote { of: i, text: &m.quote }] })
        });
        let r = &mut self.book.notes[k];
        match d {
            Did::Done => {
                (r.quote, r.node) = (m.quote.clone(), Some(m.quote.clone()));
                r.has(page, m);
                true
            }
            Did::Later => false,
            Did::Never(_) => {
                r.dangling = true;
                true
            }
        }
    }

    /// The notes that are in the file beside the document, whose nodes are `nodes`, or should be, and the node of each.
    fn there(&self, nodes: &[Node]) -> (Vec<usize>, Vec<Option<usize>>) {
        let all: Vec<usize> = (0..self.book.notes.len()).filter(|&k| !self.book.notes[k].own).collect();
        let at = links(nodes, &all.iter().map(|&k| &self.book.notes[k]).collect::<Vec<_>>());
        all.into_iter().zip(at).filter(|(k, at)| at.is_some() || self.book.notes[*k].gone.is_none()).unzip()
    }

    /// The mark of `k` was lost, and its words are there. False: not now.
    fn put_back(&mut self, k: usize) -> bool {
        // That it was tried is on the disk first: a service that dies of it does not try for ever.
        if !self.save() {
            return false;
        }
        let r = self.book.notes[k].clone();
        let (mut got, mut lost) = (None, false);
        let wrote = self.write(&itself(), &mut |md| {
            got = if r.node.as_deref() == Some(PLACE) {
                r.find(&Page::new(md)).and_then(|at| marks::place(md, at, Kind::Point, &r.text).ok())
            } else {
                // Only the mark it had: its node has the words of that.
                put(md, &r).ok().filter(|(_, m)| Some(node_words(m)) == r.node.as_deref())
            };
            lost = got.is_none();
            got.as_ref().map(|(t, _)| t.clone())
        });
        let r = &mut self.book.notes[k];
        match (did(wrote), got) {
            (Did::Done, Some((md, m))) => r.has(&Page::new(&md), &m),
            (Did::Later, _) if !lost => {
                r.back.pop();
                return false;
            }
            _ => r.dangling = true,
        }
        true
    }

    /// note.md made plain text of the node of `k`, and its mark is there: it is a note again.
    fn lift(&mut self, k: usize) -> Did {
        let r = self.book.notes[k].clone();
        let others: HashSet<&str> = self.book.notes.iter().filter(|o| o.key != r.key).map(|o| o.created.as_str()).collect();
        let now = iso(now_ms());
        let mut created = r.created.clone();
        let d = self.note(false, &itself(), &mut |text| {
            let nodes = note::parse(text).nodes;
            let i = links(&nodes, &[&r])[0]?;
            if nodes[i].ty != Type::Manual {
                return Some(text.into());
            }
            let same = |n: &Node| n.ty == Type::Annotation && Some(&n.text) == r.node.as_ref();
            let says = |i: usize| child(&nodes, i).is_some_and(|c| alike(&nodes[c].text, &r.text));
            let free = |n: &Node| n.created.as_deref().is_none_or(|c| !others.contains(c));
            // note.md found the mark, and made another node for it.
            let twin = (0..nodes.len()).find(|&t| same(&nodes[t]) && says(t) && free(&nodes[t]));
            let text = match twin {
                None => note::change(text, &[Change::Raise { of: i, ty: Type::Annotation, line: Some(r.line), status: None }], &now)?,
                Some(t) => {
                    created = nodes[t].created.clone().unwrap_or_default();
                    note::change(text, &[Change::Merge { from: i, into: t }], &now)?
                }
            };
            // Its words, and the questions below it.
            let nodes = note::parse(&text).nodes;
            let i = (0..nodes.len()).find(|&n| same(&nodes[n]) && nodes[n].created.as_deref().unwrap_or_default() == created)?;
            let mut changes = vec![];
            let mut own = child(&nodes, i);
            for c in note::children(&nodes, i) {
                let n = &nodes[c];
                let ask = r.asks.iter().find(|a| Some(&a.created) == n.created.as_ref() && a.text == n.text);
                if n.ty == Type::Manual && own.is_none() && alike(&n.text, &r.text) {
                    own = Some(c);
                    changes.push(Change::Raise { of: c, ty: r.kind(), line: None, status: r.status.as_deref() });
                } else if let Some(a) = ask.filter(|_| n.ty == Type::Manual) {
                    let ty = if note::asks(&a.text) { Type::Question } else { Type::Note };
                    changes.push(Change::Raise { of: c, ty, line: None, status: a.status.as_deref() });
                } else if own == Some(c) && n.ty == Type::Question && n.status != r.status {
                    changes.extend(r.status.as_deref().map(|to| Change::Status { of: c, to }));
                }
            }
            if changes.is_empty() { Some(text) } else { note::change(&text, &changes, &now) }
        });
        self.book.notes[k].created = created;
        d
    }

    /// Takes in what is asked for. `Err` is the answer when it cannot be.
    fn accept(&mut self, New { mut act, add, mut key }: New, mid: &str, who: &Who, md: &str) -> Result<Todo, Value> {
        if let Some(mut r) = add {
            r.own = self.own();
            fits(md, &r)?;
            self.can(&r)?;
            if let Some(text) = self.file_text(r.own).filter(|t| !note::parse(t).sound) {
                return Err(unwritable(if rapp_docs::has_conflict_marks(&text) { No::Git.as_str() } else { "fence" }));
            }
            r.created = self.time();
            key = self.free_key(format!("{}|{}", r.created, r.quote.replace(['\r', '\n'], " ")));
            r.key = key.clone();
            self.book.notes.push(r);
        } else {
            let k = self.number(&key).ok_or_else(|| err("no_note"))?;
            if matches!(act, Act::Text { .. } | Act::Ask { .. }) && self.is_gone(k, md) {
                // The person's phone still has what they wrote.
                return Err(err("no_note"));
            }
            let r = &self.book.notes[k];
            if matches!(act, Act::Text { .. } | Act::Hang { .. }) {
                // Both files change, or none.
                self.can(r)?;
            }
            if who.cli && r.node.is_none() {
                // It is not where an agent answers it, and may never be.
                return Err(err(if r.dangling { "no_note" } else { "busy" }));
            }
            match &mut act {
                // Below the note itself, not below another question.
                Act::Ask { created, text } => {
                    *created = self.time();
                    *text = marks::clean_note(text, false);
                    let own = self.free_key(format!("{created}|{text}"));
                    key = r.key.clone();
                    self.book.notes[k].asks.push(Ask { key: own, created: created.clone(), text: text.clone(), status: Some("open".into()) });
                }
                Act::Hang { quote, heading, before, after } => {
                    let (page, all) = (Page::new(md), marks::find(md));
                    let mine: Vec<&Rec> = self.book.notes.iter().filter(|o| !o.own && o.gone.is_none()).collect();
                    let has = pairs(&page, &all, &mine);
                    let there = mine.iter().zip(&has).any(|(o, m)| o.key == r.key && m.is_some());
                    // It may have found its words by itself meanwhile.
                    if r.key != key || there && !alike(quote, &r.quote) {
                        return Err(err("bad_args"));
                    }
                    let (quote, heading, before, after) = (quote.clone(), heading.clone(), before.clone(), after.clone());
                    let new = Rec { quote, heading, before, after, line_hash: String::new(), ..r.clone() };
                    // A mark on these words that says the same, and is nobody's, is the one it had.
                    let its = new.find(&page).and_then(|at| (0..all.len()).find(|&m| !has.contains(&Some(m)) && new.is_mark(md, &at, &all[m])));
                    if !there && its.is_none() {
                        fits(md, &new)?;
                    }
                }
                _ => {}
            }
        }
        let t = Todo { mid: mid.into(), at: now_ms(), by: who.name.clone(), cli: who.cli, key, act };
        self.book.todo.push(t.clone());
        Ok(t)
    }

    /// Whether what a new note needs can be written, as far as that shows now: its mark is not to be there alone.
    fn can(&self, r: &Rec) -> Result<(), Value> {
        if r.own {
            return Ok(());
        }
        let shared = &self.docs.shared;
        if shared.writing.cannot(self.real) {
            return Err(unwritable(No::Fs.as_str()));
        }
        let home = rapp_net::config::user_home().ok_or(No::Place);
        let at = place::companion(self.real).ok_or(No::Kind);
        home.and_then(|h| place::check(&at?, &h, &shared.data(), true)).map_err(|no| unwritable(no.as_str()))
    }

    /// `doc_notes`.
    fn list(&mut self) -> Value {
        self.know();
        let md = self.md().unwrap_or_default();
        let page = Page::new(&md);
        let all = marks::find(&md);
        let mut items = vec![];
        for own in [false, true] {
            let nodes = self.file_text(own).map(|t| note::parse(&t).nodes).unwrap_or_default();
            let (recs, at) = if own {
                let recs: Vec<usize> = (0..self.book.notes.len()).filter(|&k| self.book.notes[k].own).collect();
                let at = links(&nodes, &recs.iter().map(|&k| &self.book.notes[k]).collect::<Vec<_>>());
                (recs, at)
            } else {
                self.there(&nodes)
            };
            let recs: Vec<&Rec> = recs.into_iter().map(|k| &self.book.notes[k]).collect();
            let has = if own { vec![None; recs.len()] } else { pairs(&page, &all, &recs) };
            for ((r, node), mark) in recs.iter().zip(at).zip(has) {
                let mut r = (*r).clone();
                let todo: Vec<&Act> = self.book.todo.iter().filter(|t| t.key == r.key).map(|t| &t.act).collect();
                let adding = todo.iter().any(|a| matches!(a, Act::Add { .. }));
                let node = node.filter(|&i| nodes[i].ty != Type::Manual);
                if node.is_none() && mark.is_none() && r.node.is_some() && !adding {
                    // It was taken out.
                    continue;
                }
                match mark {
                    Some(m) => r.has(&page, &all[m]),
                    None => match r.find(&page).filter(|_| !r.dangling) {
                        Some(at) => r.is_at(&page, &at),
                        None => r.dangling = true,
                    },
                }
                let mut state = if r.dangling { "dangling" } else { "ok" };
                for a in todo {
                    match a {
                        Act::Text { text } => r.text = text.clone(),
                        Act::Hang { quote, .. } => r.quote = quote.clone(),
                        Act::Add { .. } => {}
                        _ => continue,
                    }
                    state = "waiting";
                }
                items.push(item(&r, state, &nodes, node));
            }
        }
        items.sort_by_key(|i| (i["state"] == "dangling", i["line"].as_u64()));
        let home = match items.is_empty() && !self.file(false).is_some_and(|p| p.exists()) {
            true => "none",
            false if self.own() => "own",
            false => "beside",
        };
        let over = shorten(&mut items, MOST_LIST);
        let mut v = ok(json!({"note_rev": self.rev, "home": home, "items": items}));
        if over {
            v["more_than"] = json!(true);
        }
        v
    }
}

/// Takes the oldest out until the rest is no longer than `most` bytes; true when some went.
fn shorten(items: &mut Vec<Value>, most: usize) -> bool {
    let mut sizes: Vec<(Option<i64>, usize, usize)> = items.iter().enumerate().map(|(i, v)| (v["at"].as_i64(), i, v.to_string().len() + 1)).collect();
    let mut size: usize = sizes.iter().map(|s| s.2).sum();
    sizes.sort();
    let mut out = HashSet::new();
    for (_, i, len) in sizes {
        if size <= most {
            break;
        }
        size -= len;
        out.insert(i);
    }
    let mut n = 0..;
    items.retain(|_| !out.contains(&n.next().expect("no end")));
    !out.is_empty()
}

/// Whether the words of `r` take a mark as the document is now. Words that are not there may come back.
fn fits(md: &str, r: &Rec) -> Result<(), Value> {
    if r.own {
        return Ok(());
    }
    match r.find(&Page::new(md)) {
        Some(at) => marks::place(md, at, if r.mark { Kind::High } else { Kind::Wrap }, &r.text).map(drop).map_err(no_mark),
        None if anchor::only_in_code(md, &r.quote) => Err(no_mark(NoMark::NoPlace)),
        None => Ok(()),
    }
}

/// rApp itself, which puts back what was lost.
fn itself() -> Who {
    Who { name: None, how: How::Merge, cli: false, term: None, from: None }
}

/// One note for `doc_notes`; `node` is its own in `nodes`.
fn item(r: &Rec, state: &str, nodes: &[Node], node: Option<usize>) -> Value {
    let answer = |q: Option<usize>| {
        let a = q.and_then(|q| note::children(nodes, q).find(|&a| nodes[a].ty == Type::Answer))?;
        let at = nodes[a].answered.as_deref().and_then(ms_of);
        Some(json!({"text": note::answer_text(nodes, a), "by": nodes[a].by, "at": at}))
    };
    let first = node.and_then(|i| child(nodes, i));
    let ask = |a: &Ask| {
        let is = |q: &usize| Some(*q) != first && nodes[*q].created.as_deref().unwrap_or_default() == a.created && nodes[*q].text == a.text;
        let mut v = json!({"key": a.key, "text": a.text, "status": a.status, "at": ms_of(&a.created)});
        if let Some(a) = answer(node.and_then(|i| note::children(nodes, i).find(is))) {
            v["answer"] = a;
        }
        v
    };
    let kind = match r.kind() {
        _ if r.mark => "mark",
        Type::Question => "question",
        _ => "note",
    };
    let status = (kind == "question").then(|| r.status.as_deref().unwrap_or("open"));
    let mut v = json!({
        "key": r.key, "kind": kind, "quote": r.quote, "heading": r.heading, "line": r.line, "state": state, "text": r.text,
        "status": status, "at": ms_of(&r.created), "asks": r.asks.iter().map(ask).collect::<Vec<_>>(), "done": r.done, "folded": r.closed(),
    });
    if let Some(a) = answer(first) {
        v["answer"] = a;
    }
    if let Some(why) = r.why.as_deref().filter(|_| state == "waiting") {
        v["why"] = json!(why);
    }
    v
}

fn list(docs: &Docs, real: &Path) -> Value {
    let seat = seat(docs, real);
    let _mine = hold(&seat.lock);
    Desk::open(docs, real, PACE).map_or_else(|| err(super::serve::NOT_READY), |mut d| d.list())
}

fn pass(docs: &Docs, real: &Path, pace: Pace) -> When {
    let seat = seat(docs, real);
    let _mine = hold(&seat.lock);
    Desk::open(docs, real, pace).map_or(When::Again, |mut d| d.pass())
}

/// `doc_note`. What does not go into the text of the document is done when this returns.
fn take(docs: &Docs, real: &Path, mid: &str, act: &Value, who: &Who, pace: Pace) -> Value {
    let seat = seat(docs, real);
    let _mine = hold(&seat.lock);
    let store = &docs.shared.store;
    if let Some(a) = store.answered(real, mid) {
        return a;
    }
    let Some(mut desk) = Desk::open(docs, real, pace) else { return err("busy") };
    if let Some(t) = desk.book.todo.iter().find(|t| t.mid == mid) {
        return desk.answer(t, "waiting");
    }
    let Some(new) = act_of(act, who.cli).filter(|_| !mid.is_empty()) else { return err("bad_args") };
    let home = rapp_net::config::user_home().ok_or(No::Place);
    if let Err(no) = home.and_then(|h| place::may(real, &h, &docs.shared.data())) {
        return unwritable(no.as_str());
    }
    let bytes = {
        // The document is one the store knows from here on, and what it is now is kept: nobody of us writes it meanwhile.
        let lock = docs.shared.writing.lock(real);
        let _writes = hold(&lock);
        let bytes = match docs.shared.read_quiet(real) {
            Ok(Some(b)) => b,
            Ok(None) => return err("gone"),
            Err(Wrote::No(no)) => return unwritable(no.as_str()),
            Err(_) => return err("busy"),
        };
        if let Err(no) = place::content(&bytes) {
            return unwritable(no.as_str());
        }
        if !docs.shared.saw(real, &bytes, None).stored {
            return err("full");
        }
        bytes
    };
    desk.know();
    let t = match desk.accept(new, mid, who, &String::from_utf8_lossy(&bytes)) {
        Ok(t) => t,
        Err(no) => return no,
    };
    if !desk.save() {
        return err("full");
    }
    let first = !desk.book.todo.iter().any(|o| o.mid != t.mid && desk.number(&o.key) == desk.number(&t.key));
    let now = first && !matches!(t.act, Act::Add { .. }) && !desk.in_text(&t);
    let answer = match if now { desk.do_it(&t) } else { Did::Later } {
        Did::Never(no) => {
            desk.is_done(&t, None);
            if let Act::Ask { created, .. } = &t.act {
                // The phone has it still.
                desk.book.notes.iter_mut().for_each(|r| r.asks.retain(|a| a.created != *created));
            }
            desk.save();
            return no;
        }
        Did::Later => desk.answer(&t, "waiting"),
        Did::Done => desk.answer(&t, "ok"),
    };
    let _ = store.answer(real, mid, now_ms(), &answer);
    if answer["state"] == "ok" {
        desk.is_done(&t, None);
        desk.save();
    }
    desk.tell();
    answer
}

/// Runs `f` where it may wait for the disk. None: it broke.
async fn aside<T: Send + 'static>(state: &Arc<State>, real: &Path, f: impl FnOnce(&Docs, &Path) -> T + Send + 'static) -> Option<T> {
    let (docs, real) = (state.docs.clone(), real.to_path_buf());
    tokio::task::spawn_blocking(move || f(&docs, &real)).await.ok()
}

/// `doc_notes`: its answer (§13.1).
pub(super) async fn read(state: &Arc<State>, at: &At) -> Value {
    aside(state, &at.real, list).await.unwrap_or_else(|| err(super::serve::NOT_READY))
}

/// `doc_note`: does `act` (§9.3, §9.5), once for each `mid`.
pub(super) async fn act(state: &Arc<State>, at: &At, mid: &str, act: &Value, who: &Who) -> Value {
    let (mid, act) = (mid.to_string(), act.clone());
    let who = Who { name: who.name.clone(), how: who.how, cli: who.cli, term: who.term.clone(), from: who.from.clone() };
    let r = aside(state, &at.real, move |docs, real| take(docs, real, &mid, &act, &who, PACE)).await;
    kick(state, &at.real);
    r.unwrap_or_else(|| err(super::serve::NOT_READY))
}

/// The document or its `.note.md` has changed, whoever did it. Each time, at once: waiting until nobody writes is up to it.
pub(super) async fn seen(state: &Arc<State>, at: &At) {
    if !place::is_note(&at.real) {
        kick(state, &at.real);
    }
}

/// Goes on with what the last run left. Called as the component starts.
pub(super) async fn start(state: &Arc<State>) {
    let dir = state.docs.shared.store.dir().to_path_buf();
    let work = move || {
        let books = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| std::fs::read(e.path().join("anchors.json")).ok());
        books.filter_map(|b| serde_json::from_slice::<Book>(&b).ok()).filter(|b| !b.todo.is_empty()).map(|b| b.path).collect::<Vec<PathBuf>>()
    };
    for real in tokio::task::spawn_blocking(work).await.unwrap_or_default() {
        kick(state, &real);
    }
}

/// What tells one state of the notes on `real` from another; None: there are none. It may read the disk.
pub(super) fn note_rev(docs: &Docs, real: &Path) -> Option<String> {
    let folder = docs.shared.store.folder(real);
    let files = [place::companion(real), Some(folder.join("side.note.md")), Some(folder.join("anchors.json"))];
    let revs = files.map(|f| f.and_then(|f| std::fs::read(f).ok()).map(|b| rapp_docs::rev(&b)));
    revs.iter().any(Option::is_some).then(|| rapp_docs::rev(revs.map(Option::unwrap_or_default).join(" ").as_bytes())[..16].to_string())
}

/// Has the notes of `real` looked after, now and until nothing is left to do.
fn kick(state: &Arc<State>, real: &Path) {
    let seat = seat(&state.docs, real);
    if seat.runs.swap(true, Ordering::SeqCst) {
        seat.kick.notify_one();
    } else {
        tokio::spawn(run(state.clone(), real.to_path_buf(), seat));
    }
}

async fn run(state: Arc<State>, real: PathBuf, seat: Arc<Seat>) {
    let mut wait = RETRY;
    loop {
        let when = aside(&state, &real, |docs, real| pass(docs, real, PACE)).await.unwrap_or(When::Again);
        if when != When::Again {
            wait = RETRY;
        }
        match when {
            When::Never => {
                seat.runs.store(false, Ordering::SeqCst);
                let more = pause(Duration::ZERO, &seat).await;
                if !more || seat.runs.swap(true, Ordering::SeqCst) {
                    return;
                }
            }
            When::On => {
                if state.docs.shared.write.subscribe().wait_for(|on| *on).await.is_err() {
                    return;
                }
            }
            When::In(d) => drop(pause(d, &seat).await),
            When::Again => {
                pause(wait, &seat).await;
                wait = (wait * 2).min(RETRY_MOST);
            }
        }
    }
}

/// Waits `d`, or until something changes: then it is true.
async fn pause(d: Duration, seat: &Seat) -> bool {
    tokio::time::timeout(d, seat.kick.notified()).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::super::write::Waits;
    use super::*;
    use std::fs;
    use std::time::Instant;

    const DOC: &str = "# Plan\n\nIt goes in two steps.\n\n## Steps\n\nFirst the cache, then the database. Each can be taken back.\n\nWe look at it twice.\n\n## Table\n\n| a | b |\n|---|---|\n| the cell | two |\n\n```\nlet it = 1;\n```\n";
    const QUICK: Pace = Pace { quiet: Duration::from_millis(50), most: Duration::from_millis(600) };

    struct Rig {
        docs: Docs,
        home: PathBuf,
        f: PathBuf,
        _dirs: [tempfile::TempDir; 2],
    }

    fn phone() -> Who {
        Who { name: Some("phone".into()), how: How::App, cli: false, term: None, from: None }
    }

    fn agent() -> Who {
        Who { name: Some("claude/1".into()), how: How::Cli, cli: true, term: None, from: None }
    }

    fn docs_at(home: &Path) -> Docs {
        let docs = Docs::new(home);
        docs.shared.write.send_replace(true);
        *docs.shared.writing.waits.lock().unwrap() = Waits { quiet: Duration::from_millis(5), most: Duration::from_millis(50), late: Duration::from_millis(50) };
        docs
    }

    /// A document in a vault.
    fn rig() -> Rig {
        let r = outside();
        fs::create_dir(r.f.with_file_name(".notemd")).unwrap();
        fs::write(r.f.with_file_name(".notemd").join("vault-id"), "x").unwrap();
        r
    }

    /// One that is in none.
    fn outside() -> Rig {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let f = fs::canonicalize(files.path()).unwrap().join("plan.md");
        fs::write(&f, DOC).unwrap();
        let at = home.path().join("local");
        fs::create_dir(&at).unwrap();
        Rig { docs: docs_at(&at), home: at, f, _dirs: [home, files] }
    }

    fn add(kind: &str, quote: &str, text: &str) -> Value {
        json!({"do":"add","kind":kind,"quote":quote,"heading":"Steps","before":"","after":"","text":text})
    }

    impl Rig {
        fn take(&self, act: Value, who: &Who) -> Value {
            take(&self.docs, &self.f, &rapp_net::crypto::random_hex(8), &act, who, QUICK)
        }

        fn ok(&self, act: Value, who: &Who) -> String {
            let r = self.take(act.clone(), who);
            assert_eq!(r["ok"], true, "{act}: {r}");
            r["key"].as_str().unwrap().into()
        }

        /// Until nothing is left to do.
        fn settle(&self) {
            let end = Instant::now() + Duration::from_secs(20);
            loop {
                match pass(&self.docs, &self.f, QUICK) {
                    When::Never => return,
                    When::In(d) => std::thread::sleep(d),
                    w => {
                        assert!(Instant::now() < end, "{w:?}: {}\n{}", self.text(), self.notes());
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
            }
        }

        fn text(&self) -> String {
            fs::read_to_string(&self.f).unwrap()
        }

        fn beside(&self) -> PathBuf {
            self.f.with_file_name("plan.note.md")
        }

        fn notes(&self) -> String {
            fs::read_to_string(self.beside()).unwrap_or_default()
        }

        fn items(&self) -> Vec<Value> {
            list(&self.docs, &self.f)["items"].as_array().unwrap().clone()
        }

        fn one(&self) -> Value {
            let items = self.items();
            assert_eq!(items.len(), 1, "{items:?}");
            items[0].clone()
        }

        /// Somebody else writes.
        fn other(&self, p: &Path, text: &str) {
            fs::write(p, text).unwrap();
        }

        /// The service ended, and is there again.
        fn again(&mut self) {
            self.docs = docs_at(&self.home);
        }

        fn node(&self, text: &str) -> Node {
            let nodes = note::parse(&self.notes()).nodes;
            let mut is = nodes.iter().filter(|n| n.text == text);
            let one = is.next().unwrap_or_else(|| panic!("no {text}: {}", self.notes())).clone();
            assert!(is.next().is_none(), "two of {text}: {}", self.notes());
            one
        }
    }

    /// What note.md leaves of the notes when it finds no marks.
    fn demoted(notes: &str) -> String {
        let gone = |l: &&str| !["type:: annotation", "type:: question", "type:: note", "line:: ", "status:: "].iter().any(|f| l.trim_start().starts_with(f));
        let toc = |l: &str| l.trim_start().starts_with("line:: ") && l.starts_with("  l");
        notes.split_inclusive('\n').filter(|l| gone(l) || toc(l)).collect()
    }

    #[test]
    fn a_note_is_in_both_files() {
        let r = rig();
        let a = r.take(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        assert_eq!(a["state"], "waiting", "{a}");
        let it = r.one();
        assert_eq!((&it["state"], &it["key"], &it["kind"], &it["text"]), (&json!("waiting"), &a["key"], &json!("question"), &json!("smaller steps?")));
        assert_eq!((r.text().as_str(), r.beside().exists()), (DOC, false));
        r.settle();
        assert_eq!(r.text(), DOC.replace("First the cache, then the database", "{==First the cache, then the database==}{>>smaller steps?<<}"));
        let created = r.node("smaller steps?").created.unwrap();
        let want = "- Steps\n  type:: toc\n  line:: 5\n  - First the cache, then the database\n    type:: annotation\n    line:: 7\n    created:: T\n    - smaller steps?\n      type:: question\n      status:: open\n      created:: T\n";
        assert!(r.notes().starts_with("---\ntype: Outline Note\ntitle: plan\n"), "{}", r.notes());
        assert!(r.notes().replace(&created, "T").ends_with(&format!("---\n{want}")), "{}", r.notes());
        let it = r.one();
        assert_eq!((&it["state"], &it["key"], &it["line"], &it["heading"], &it["status"]), (&json!("ok"), &a["key"], &json!(7), &json!("Steps"), &json!("open")), "{it}");
        assert_eq!(list(&r.docs, &r.f)["home"], "beside");
        // The mark was first.
        let store = &r.docs.shared.store;
        let (text, notes) = (store.rows(&r.f, now_ms()), store.rows(&r.beside(), now_ms()));
        assert!(text.last().unwrap().at <= notes.last().unwrap().at);
        assert_eq!((text.last().unwrap().how, text.last().unwrap().by.as_deref()), (How::App, Some("phone")));
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Never);
    }

    #[test]
    fn the_same_change_twice_is_one() {
        let r = rig();
        let ask = || take(&r.docs, &r.f, "m-1", &add("note", "Each can be taken back", "good"), &phone(), QUICK);
        let first = ask();
        assert_eq!(ask(), first);
        r.settle();
        assert_eq!(ask(), first);
        assert_eq!((r.items().len(), r.text().matches("{>>").count()), (1, 1));
    }

    #[test]
    fn it_waits_for_who_is_writing() {
        let r = rig();
        let slow = Pace { quiet: Duration::from_secs(1), most: Duration::from_secs(3) };
        r.ok(add("note", "Each can be taken back", "good"), &phone());
        r.other(&r.f, &DOC.replace("twice", "2 times"));
        assert!(matches!(pass(&r.docs, &r.f, slow), When::In(d) if d <= slow.quiet));
        assert!(!r.text().contains("{>>"));
        // Somebody who never stops does not hold it up for ever.
        let began = Instant::now();
        let mut n = 0;
        while !r.text().contains("{>>") {
            assert!(began.elapsed() < Duration::from_secs(10));
            if began.elapsed() < slow.most {
                r.other(&r.f, &format!("{DOC}\nline {n}\n"));
                n += 1;
            }
            pass(&r.docs, &r.f, slow);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(began.elapsed() >= slow.most / 2, "{:?}", began.elapsed());
        r.settle();
        assert!(r.text().contains("==}{>>good<<}") && r.text().contains("\nline "), "{}", r.text());
    }

    #[test]
    fn cut_off_between_the_two() {
        let mut r = rig();
        r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        // The mark gets there; the node does not, as its file makes no sense just then.
        r.other(&r.beside(), "- x\n  - ```\n    open\n");
        std::thread::sleep(QUICK.quiet);
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Again);
        assert_eq!(r.text().matches("{>>").count(), 1);
        assert_eq!(r.one()["state"], "waiting");
        r.again();
        r.other(&r.beside(), "- x\n");
        r.settle();
        assert_eq!(r.text().matches("{>>").count(), 1);
        assert_eq!(r.node("smaller steps?").status.as_deref(), Some("open"));
        assert_eq!(r.one()["state"], "ok");

        // It ended after the mark was written, and before that was put down.
        let mut r = rig();
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        r.other(&r.f, &DOC.replace("First the cache, then the database", "{==First the cache, then the database==}{>>good<<}"));
        r.again();
        r.settle();
        assert_eq!((r.text().matches("{>>").count(), r.items().len()), (1, 1));
    }

    #[test]
    fn note_md_got_there_first() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        let there = "- Steps\n  type:: toc\n  line:: 5\n  - First the cache, then the database\n    type:: annotation\n    line:: 7\n    created:: 2026-12-21T01:00:00.000Z\n    - smaller steps?\n      type:: question\n      status:: open\n      created:: 2026-12-21T01:00:00.001Z\n";
        r.other(&r.beside(), there);
        r.settle();
        assert_eq!(r.notes(), there);
        assert_eq!((&r.one()["key"], &r.one()["state"]), (&json!(key), &json!("ok")));
        // And it can be answered by that key.
        r.ok(json!({"do":"reply","key":key,"text":"Yes."}), &agent());
        assert_eq!(r.one()["answer"]["text"], "Yes.");
    }

    #[test]
    fn beside_in_a_vault_own_outside() {
        let mut r = outside();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        assert_eq!(r.text(), DOC);
        assert_eq!(fs::read_dir(r.f.parent().unwrap()).unwrap().count(), 1);
        let v = list(&r.docs, &r.f);
        assert_eq!((&v["home"], &v["items"][0]["state"], &v["items"][0]["line"]), (&json!("own"), &json!("ok"), &json!(7)), "{v}");
        r.again();
        r.ok(json!({"do":"reply","key":key,"text":"Yes."}), &agent());
        assert_eq!((&r.one()["answer"]["text"], &r.one()["status"]), (&json!("Yes."), &json!("answered")));
        // The words go: it is on nothing, and the text is as they left it.
        r.other(&r.f, "# Plan\n\nnothing\n");
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((&r.one()["state"], r.text().as_str()), (&json!("dangling"), "# Plan\n\nnothing\n"));
        // A highlight is one to see there.
        r.other(&r.f, DOC);
        r.ok(add("mark", "two steps", ""), &phone());
        r.settle();
        assert!(r.items().iter().any(|i| i["kind"] == "mark" && i["quote"] == "two steps"), "{:?}", r.items());

        // Where there is a file beside it, that is the one.
        let r = outside();
        r.other(&r.beside(), "- mine\n");
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        r.settle();
        assert!(r.text().contains("{>>good<<}") && r.notes().contains("- mine\n"), "{}", r.notes());
        assert_eq!(list(&r.docs, &r.f)["home"], "beside");
    }

    #[test]
    fn the_mark_is_put_back_twice_at_most() {
        let r = rig();
        r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        let marked = r.text();
        for n in 0..3 {
            let new = DOC.replace("It goes", &format!("{n}: it goes"));
            r.other(&r.f, &new);
            std::thread::sleep(QUICK.quiet);
            r.settle();
            if n < 2 {
                assert_eq!(r.text(), marked.replace("It goes", &format!("{n}: it goes")), "{n}");
                assert_eq!(r.one()["state"], "ok");
            } else {
                assert_eq!(r.text(), new);
                assert_eq!(r.one()["state"], "dangling");
            }
        }
        // Somebody else brings it back.
        r.other(&r.f, &marked);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!(r.one()["state"], "ok");
    }

    #[test]
    fn one_that_was_closed_is_not_put_back() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.ok(json!({"do":"close","key":key}), &phone());
        assert_eq!((r.node("smaller steps?").status.as_deref(), &r.one()["folded"]), (Some("closed"), &json!(true)));
        r.other(&r.f, DOC);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!(r.text(), DOC);
        r.ok(json!({"do":"open","key":key}), &phone());
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert!(r.text().contains("{>>smaller steps?<<}"));
    }

    #[test]
    fn one_that_was_taken_out_stays_out() {
        let r = rig();
        r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.other(&r.f, DOC);
        r.other(&r.beside(), &demoted(&r.notes()));
        let notes = r.notes();
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((r.text(), r.notes(), r.items().len()), (DOC.into(), notes, 0));
    }

    #[test]
    fn a_demoted_node_comes_back_once() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.ok(json!({"do":"reply","key":key,"text":"Yes, in three."}), &agent());
        r.ok(json!({"do":"ask","key":key,"text":"and then"}), &phone());
        let (text, whole) = (r.text(), r.notes());
        r.other(&r.beside(), &demoted(&whole));
        assert_eq!(r.node("smaller steps?").ty, Type::Manual);
        r.settle();
        let nodes = |t: &str| note::parse(t).nodes;
        assert_eq!(nodes(&r.notes()), nodes(&whole), "{}", r.notes());
        assert_eq!(r.text(), text);

        // note.md has made another one since.
        let twin = "  - First the cache, then the database\n    type:: annotation\n    line:: 7\n    created:: 2026-12-21T09:00:00.000Z\n    - smaller steps?\n      type:: question\n      status:: open\n      created:: 2026-12-21T09:00:00.000Z\n";
        r.other(&r.beside(), &demoted(&whole).replacen("  line:: 5\n", &format!("  line:: 5\n{twin}"), 1));
        r.settle();
        assert_eq!(r.node("First the cache, then the database").created.as_deref(), Some("2026-12-21T09:00:00.000Z"));
        assert_eq!(r.node("smaller steps?").status.as_deref(), Some("answered"));
        let it = r.one();
        assert_eq!((&it["key"], &it["answer"]["text"], &it["asks"][0]["text"], &it["asks"][0]["status"]), (&json!(key), &json!("Yes, in three."), &json!("and then？"), &json!("open")), "{it}\n{}", r.notes());
    }

    #[test]
    fn the_words_changed_it_hangs() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.ok(json!({"do":"reply","key":key,"text":"Yes."}), &agent());
        let new = DOC.replace("First the cache, then the database.", "All of it at once.");
        r.other(&r.f, &new);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        let it = r.one();
        assert_eq!((&it["state"], &it["quote"], r.text()), (&json!("dangling"), &json!("First the cache, then the database"), new.clone()));
        let hang = |quote: &str| json!({"do":"hang","key":key,"quote":quote,"heading":"Steps","before":"","after":""});
        assert_eq!(r.take(hang("let it = 1"), &phone()), err("no_place"));
        r.ok(hang("All of it at once"), &phone());
        assert_eq!(r.one()["state"], "waiting");
        r.settle();
        assert_eq!(r.text(), new.replace("All of it at once", "{==All of it at once==}{>>smaller steps?<<}"));
        let it = r.one();
        assert_eq!((&it["state"], &it["key"], &it["quote"], &it["answer"]["text"]), (&json!("ok"), &json!(key), &json!("All of it at once"), &json!("Yes.")), "{it}");
        assert_eq!(r.node("All of it at once").ty, Type::Annotation);
        // One that is on its words is not moved.
        assert_eq!(r.take(hang("two steps"), &phone()), err("bad_args"));

        // One whose words were gone before it got there has no node, and gets one.
        let r = rig();
        let key = r.ok(add("note", "First the cache, then the database", "good"), &phone());
        r.other(&r.f, &new);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((&r.one()["state"], r.beside().exists(), r.text()), (&json!("dangling"), false, new.clone()));
        r.ok(json!({"do":"hang","key":key,"quote":"All of it at once","heading":"","before":"","after":""}), &phone());
        r.settle();
        assert_eq!((&r.one()["state"], &r.one()["key"], r.node("good").ty), (&json!("ok"), &json!(key), Type::Note));
    }

    #[test]
    fn who_may_do_what() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        for d in ["reply", "done"] {
            assert_eq!(r.take(json!({"do":d,"key":key,"text":"x"}), &phone()), err("bad_args"), "{d}");
        }
        for d in ["close", "open", "ask", "text", "adopt"] {
            assert_eq!(r.take(json!({"do":d,"key":key,"text":"x"}), &agent()), err("bad_args"), "{d}");
        }
        assert_eq!(r.take(add("note", "two steps", "x"), &agent()), err("bad_args"));
        assert_eq!(r.take(json!({"do":"reply","key":"nothing","text":"x"}), &agent()), err("no_note"));
        assert_eq!(r.take(json!({"do":"close"}), &phone()), err("bad_args"));
        assert_eq!(r.take(add("note", "two steps", ""), &phone()), err("bad_args"));
        assert_eq!(r.take(add("note", &"x".repeat(1001), "x"), &phone()), err("bad_args"));
        assert_eq!(r.take(add("note", "let it = 1", "x"), &phone()), err("no_place"));
        assert_eq!(r.take(add("note", "the cache, then", "x"), &phone()), err("overlap"));
        fs::create_dir(r.f.with_file_name("ssot")).unwrap();
        let f = r.f.with_file_name("ssot").join("a.md");
        fs::write(&f, DOC).unwrap();
        let no = take(&r.docs, &f, "m-9", &add("note", "two steps", "x"), &phone(), QUICK);
        assert_eq!(no, json!({"ok":false,"error":"unwritable","why":"vault"}));
        r.other(&r.beside(), "- x\n  - ```\n    open\n");
        assert_eq!(r.take(add("note", "two steps", "x"), &phone()), unwritable("fence"));
        r.other(&r.beside(), "<<<<<<< a\n- x\n=======\n- y\n>>>>>>> b\n");
        assert_eq!(r.take(add("note", "two steps", "x"), &phone()), unwritable("git"));
    }

    #[test]
    fn a_question_without_a_mark_gets_one() {
        let r = rig();
        r.ok(add("question", "two steps", "为什么不是一步"), &phone());
        r.ok(add("note", "We look at it twice", "who?"), &phone());
        r.settle();
        assert!(r.text().contains("{>>为什么不是一步？<<}"), "{}", r.text());
        assert_eq!(r.node("为什么不是一步？").ty, Type::Question);
        // What note.md would take for a question is one.
        assert_eq!(r.node("who?").ty, Type::Question);
        assert!(r.items().iter().all(|i| i["kind"] == "question" && i["status"] == "open"));
    }

    #[test]
    fn answers_and_other_words() {
        let r = rig();
        let q = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        let n = r.ok(add("note", "the cell", "a | b"), &phone());
        r.settle();
        assert!(r.text().contains("| {==the cell==}{>>a ｜ b<<} | two |"), "{}", r.text());
        assert_eq!(r.take(json!({"do":"reply","key":n,"text":"x"}), &agent()), err("bad_args"));
        let long = "One.\n\n```\ncode\n```\n\n- a\n- b";
        r.ok(json!({"do":"reply","key":q,"text":"no"}), &agent());
        r.ok(json!({"do":"reply","key":q,"text":long}), &agent());
        let at = |key: &str| r.items().into_iter().find(|i| i["key"] == key).unwrap();
        assert_eq!((&at(&q)["answer"]["text"], &at(&q)["answer"]["by"], &at(&q)["status"]), (&json!(long), &json!("claude/1"), &json!("answered")));
        assert!(at(&q)["answer"]["at"].is_u64());
        // One more question, and its own answer.
        let more = r.ok(json!({"do":"ask","key":q,"text":"and after that?"}), &phone());
        assert_ne!(more, q);
        r.ok(json!({"do":"reply","key":more,"text":"Then the rest."}), &agent());
        let it = at(&q);
        assert_eq!((&it["asks"][0]["key"], &it["asks"][0]["answer"]["text"], &it["answer"]["text"]), (&json!(more), &json!("Then the rest."), &json!(long)));
        // Done.
        r.ok(json!({"do":"done","key":n}), &agent());
        assert_eq!((&at(&n)["done"], &at(&n)["kind"]), (&json!(true), &json!("note")));
        r.ok(json!({"do":"text","key":q,"text":"even smaller steps?"}), &phone());
        assert_eq!((&at(&q)["text"], &at(&q)["state"]), (&json!("even smaller steps?"), &json!("waiting")));
        r.settle();
        assert!(r.text().contains("==}{>>even smaller steps?<<}") && !r.text().contains(">>smaller"), "{}", r.text());
        assert_eq!((&at(&q)["text"], &at(&q)["status"], &at(&q)["state"]), (&json!("even smaller steps?"), &json!("open"), &json!("ok")));
        r.ok(json!({"do":"text","key":n,"text":"c | d"}), &phone());
        r.settle();
        assert!(r.text().contains("{>>c ｜ d<<}"));
        // A question with no answer gets a short one.
        let d = r.ok(add("question", "two steps", "why?"), &phone());
        r.settle();
        r.ok(json!({"do":"done","key":d}), &agent());
        assert_eq!((&at(&d)["answer"]["text"], &at(&d)["done"]), (&json!("已改"), &json!(true)));
        r.ok(json!({"do":"close","key":n}), &phone());
        assert_eq!((&at(&n)["folded"], &at(&n)["status"]), (&json!(true), &Value::Null));
    }

    #[test]
    fn notes_made_in_note_md_are_there_too() {
        let r = rig();
        let text = DOC.replace("two steps", "{==two steps==}{>>why?<<}").replace("twice.", "twice.{>>when<<}");
        r.other(&r.f, &text);
        let notes = "- two steps\n  type:: annotation\n  line:: 1\n  created:: 2026-12-21T01:00:00.000Z\n  - why?\n    type:: question\n    status:: open\n    created:: 2026-12-21T01:00:00.000Z\n- Steps\n  type:: toc\n  line:: 5\n  - ※\n    type:: annotation\n    line:: 9\n    created:: 2026-12-21T01:00:01.000Z\n    - when\n      type:: note\n      created:: 2026-12-21T01:00:01.000Z\n- by hand\n";
        r.other(&r.beside(), notes);
        let items = r.items();
        assert_eq!((items.len(), &items[0]["key"], &items[0]["line"], &items[1]["quote"], &items[1]["line"]), (2, &json!("2026-12-21T01:00:00.000Z|two steps"), &json!(3), &json!(""), &json!(9)));
        // Looking changes nothing.
        assert_eq!((r.text(), r.notes()), (text.clone(), notes.into()));
        assert!(!r.home.join("docs").exists());
        // An agent writes it all anew, and drops one.
        std::thread::sleep(QUICK.quiet);
        r.docs.shared.saw(&r.f, text.as_bytes(), None);
        r.settle();
        r.other(&r.f, &text.replace("{==two steps==}{>>why?<<}", "two steps"));
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!(r.text(), text);
        r.ok(json!({"do":"reply","key":items[0]["key"],"text":"So."}), &agent());
        assert_eq!(r.node("why?").status.as_deref(), Some("answered"));
        assert_eq!(r.node("two steps").line, Some(3), "the line is right now");
        assert_eq!(r.node("by hand").ty, Type::Manual);
    }

    #[test]
    fn two_write_the_companion_at_once() {
        let r = rig();
        let many: String = (0..50).map(|i| format!("this is sentence number {i:02}.\n\n")).collect();
        r.other(&r.f, &many);
        r.other(&r.beside(), "- top\n");
        std::thread::scope(|s| {
            s.spawn(|| {
                for i in 0..50 {
                    // As a program does that looks whether its text is still the one it has read.
                    loop {
                        let was = r.notes();
                        let new = format!("{was}- theirs {i:02}\n");
                        let t = r.f.with_file_name(format!("t{i}"));
                        fs::write(&t, &new).unwrap();
                        if r.notes() == was {
                            fs::rename(&t, r.beside()).unwrap();
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(4));
                }
            });
            for i in 0..50 {
                r.ok(add("note", &format!("this is sentence number {i:02}"), &format!("ours {i:02}")), &phone());
            }
            r.settle();
        });
        std::thread::sleep(Duration::from_millis(200));
        r.settle();
        let nodes = note::parse(&r.notes()).nodes;
        let ours: Vec<String> = (0..50).map(|i| format!("ours {i:02}")).filter(|t| nodes.iter().filter(|n| n.text == *t).count() != 1).collect();
        let theirs: Vec<String> = (0..50).map(|i| format!("theirs {i:02}")).filter(|t| nodes.iter().filter(|n| n.text == *t).count() != 1).collect();
        assert!(ours.is_empty() && theirs.is_empty(), "{ours:?} {theirs:?}\n{}", r.notes());
        assert_eq!(r.text().matches("{>>").count(), 50);
    }

    #[test]
    fn switched_off_it_waits() {
        let r = rig();
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        r.docs.shared.write.send_replace(false);
        std::thread::sleep(QUICK.quiet);
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::On);
        assert_eq!((r.text().as_str(), r.beside().exists()), (DOC, false));
        assert_eq!(r.one()["state"], "waiting");
        r.docs.shared.write.send_replace(true);
        r.settle();
        assert_eq!(r.one()["state"], "ok");
        // Nothing of theirs is mended either.
        r.docs.shared.write.send_replace(false);
        r.other(&r.f, DOC);
        std::thread::sleep(QUICK.quiet);
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Never);
        assert_eq!(r.text(), DOC);
    }

    #[test]
    fn a_question_on_a_note_that_never_got_there_is_kept() {
        let r = rig();
        let key = r.ok(add("note", "First the cache, then the database", "good"), &phone());
        let more = r.ok(json!({"do":"ask","key":key,"text":"and then?"}), &phone());
        assert_ne!(more, key);
        assert_eq!(r.one()["asks"][0]["text"], "and then?");
        // An agent does not answer what is not there yet.
        assert_eq!(r.take(json!({"do":"done","key":key}), &agent()), err("busy"));
        r.other(&r.f, &DOC.replace("First the cache, then the database.", "All of it at once."));
        std::thread::sleep(QUICK.quiet);
        r.settle();
        let it = r.one();
        assert_eq!((&it["state"], &it["asks"][0]["text"], it["asks"].as_array().unwrap().len()), (&json!("dangling"), &json!("and then?"), 1), "{it}");
        r.ok(json!({"do":"hang","key":key,"quote":"All of it at once","heading":"","before":"","after":""}), &phone());
        r.settle();
        let it = r.one();
        assert_eq!((&it["state"], &it["asks"][0]["text"], it["asks"].as_array().unwrap().len()), (&json!("ok"), &json!("and then?"), 1), "{it}");
        assert_eq!((r.node("and then?").ty, r.node("and then?").status.as_deref()), (Type::Question, Some("open")));
        assert_eq!(it["asks"][0]["key"], json!(more));
        r.ok(json!({"do":"reply","key":more,"text":"The end."}), &agent());
        assert_eq!(r.one()["asks"][0]["answer"]["text"], "The end.");
    }

    /// The person wrote other words for a note that somebody took out of both files, or another branch does not have.
    #[test]
    fn words_for_a_note_that_is_gone_are_not_lost() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        let gone = || {
            r.other(&r.f, DOC);
            fs::remove_file(r.beside()).unwrap();
        };
        let (text, notes) = (r.text(), r.notes());
        gone();
        r.settle();
        for act in ["text", "ask"] {
            assert_eq!(r.take(json!({"do":act,"key":key,"text":"in three?"}), &phone()), err("no_note"), "{act}: the phone keeps it");
        }
        // Back again, it was taken; and gone before it is written.
        r.other(&r.f, &text);
        r.other(&r.beside(), &notes);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        r.other(&r.f, &format!("{text}\nmore\n"));
        let a = r.take(json!({"do":"text","key":key,"text":"in three?"}), &phone());
        assert_eq!(a["state"], "waiting", "{a}");
        gone();
        r.settle();
        let it = r.one();
        assert_eq!((&it["text"], &it["state"], &it["key"]), (&json!("in three?"), &json!("dangling"), &json!(key)), "{it}");
        assert_eq!(r.text(), DOC);
    }

    #[test]
    fn other_words_for_one_that_was_made_plain_text() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.other(&r.beside(), &demoted(&r.notes()));
        r.ok(json!({"do":"text","key":key,"text":"in three?"}), &phone());
        r.settle();
        let it = r.one();
        assert_eq!((&it["text"], &it["state"], &it["key"]), (&json!("in three?"), &json!("ok"), &json!(key)), "{it}\n{}", r.notes());
        assert_eq!((r.node("in three?").ty, r.text().matches("in three?").count(), r.notes().contains("smaller")), (Type::Question, 1, false), "{}", r.notes());
    }

    /// An agent does what it was asked, and keeps the mark as it was told.
    #[test]
    fn a_sentence_that_was_rewritten_in_its_mark_keeps_its_note() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.ok(json!({"do":"reply","key":key,"text":"Yes."}), &agent());
        r.other(&r.f, &r.text().replace("{==First the cache, then the database==}", "{==The cache in two steps, the database after==}"));
        std::thread::sleep(QUICK.quiet);
        r.settle();
        let it = r.one();
        assert_eq!((&it["state"], &it["quote"], &it["key"]), (&json!("ok"), &json!("The cache in two steps, the database after"), &json!(key)), "{it}");
        assert_eq!((&it["answer"]["text"], r.node("The cache in two steps, the database after").ty), (&json!("Yes."), Type::Annotation));
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Never);
    }

    /// Git is at work, so that what is asked for waits.
    fn locked(r: &Rig, on: bool) {
        let git = r.f.with_file_name(".git");
        let _ = fs::create_dir(&git);
        let lock = git.join("index.lock");
        if on { fs::write(lock, "").unwrap() } else { fs::remove_file(lock).unwrap() }
    }

    /// A question that was taken in, whose note is gone before it is written: the phone has it no more.
    #[test]
    fn a_question_on_a_note_that_goes_away_is_not_lost() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        locked(&r, true);
        let a = r.take(json!({"do":"ask","key":key,"text":"in three?"}), &phone());
        assert_eq!(a["state"], "waiting", "{a}");
        r.other(&r.f, DOC);
        fs::remove_file(r.beside()).unwrap();
        locked(&r, false);
        r.settle();
        let it = r.one();
        assert_eq!((&it["asks"][0]["text"], &it["state"]), (&json!("in three?"), &json!("dangling")), "{it}");
    }

    /// The question itself went away, as note.md does with one it did not make: with its new words it is there again.
    #[test]
    fn other_words_for_a_question_that_went_away() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        let before = r.notes();
        let ask = r.ok(json!({"do":"ask","key":key,"text":"how many?"}), &phone());
        r.settle();
        locked(&r, true);
        let a = r.take(json!({"do":"text","key":ask,"text":"in three?"}), &phone());
        assert_eq!(a["state"], "waiting", "{a}");
        r.other(&r.beside(), &before);
        locked(&r, false);
        r.settle();
        let it = r.one();
        assert_eq!((it["asks"].as_array().unwrap().len(), &it["asks"][0]["text"], &it["state"]), (1, &json!("in three?"), &json!("ok")), "{it}");
        assert_eq!((r.node("in three?").ty, r.notes().contains("how many?")), (Type::Question, false), "{}", r.notes());
    }

    #[test]
    fn a_question_on_one_that_was_made_plain_text() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        r.other(&r.beside(), &demoted(&r.notes()));
        r.ok(json!({"do":"ask","key":key,"text":"in three?"}), &phone());
        r.settle();
        let it = r.one();
        assert_eq!((&it["asks"][0]["text"], &it["state"]), (&json!("in three?"), &json!("ok")), "{it}\n{}", r.notes());
        assert_eq!((r.node("in three?").ty, r.node("smaller steps?").ty), (Type::Question, Type::Question));
    }

    /// One whose words went away long ago is not the one somebody writes now, though it says the same.
    #[test]
    fn an_old_note_does_not_take_a_new_mark() {
        for closed in [true, false] {
            let r = rig();
            let key = r.ok(add("question", "First the cache, then the database", "shorter?"), &phone());
            r.settle();
            if closed {
                r.ok(json!({"do":"close","key":key}), &phone());
                r.settle();
            }
            let line = r.text().lines().find(|l| l.contains("{==")).unwrap().to_string();
            r.other(&r.f, &r.text().replace(&line, "Something else."));
            std::thread::sleep(QUICK.quiet);
            r.settle();
            r.other(&r.f, &r.text().replace("We look at it twice", "{==We look at it twice==}{>>shorter?<<}"));
            std::thread::sleep(QUICK.quiet);
            r.settle();
            let it = r.items().into_iter().find(|i| i["key"] == key).unwrap();
            assert_eq!((&it["state"], &it["quote"]), (&json!("dangling"), &json!("First the cache, then the database")), "closed {closed}: {it}");
        }
    }

    /// Its file beside the document may not be written: then its mark in the text is not changed either.
    #[cfg(unix)]
    #[test]
    fn other_words_are_in_both_files_or_in_none() {
        use std::os::unix::fs::PermissionsExt;
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        fs::set_permissions(r.beside(), fs::Permissions::from_mode(0o444)).unwrap();
        let text = r.text();
        let a = r.take(json!({"do":"text","key":key,"text":"in three?"}), &phone());
        assert_eq!((&a["error"], &a["why"]), (&json!("unwritable"), &json!("readonly")), "{a}");
        r.settle();
        assert_eq!(r.text(), text);
    }

    /// The node that is made again goes below the heading its words are under now.
    #[test]
    fn a_node_that_is_made_again_is_where_the_words_are() {
        let r = rig();
        let key = r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        fs::remove_file(r.beside()).unwrap();
        r.other(&r.f, &format!("## Before it all\n\n{}\n{}", "a\n\n".repeat(12), r.text()));
        r.ok(json!({"do":"text","key":key,"text":"in three?"}), &phone());
        r.settle();
        assert!(!r.notes().contains("Before it all") && r.notes().contains("in three?"), "{}", r.notes());
    }

    /// Two that say the same: nobody can tell which mark is whose.
    #[test]
    fn of_two_rewritten_ones_none_is_guessed() {
        let r = rig();
        r.ok(add("question", "First the cache, then the database", "why?"), &phone());
        r.ok(add("question", "Each can be taken back", "why?"), &phone());
        r.settle();
        let text = r.text().replace("{==First the cache, then the database==}", "{==The cache in two steps==}").replace("{==Each can be taken back==}", "{==All of them can be undone==}");
        r.other(&r.f, &text);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert!(r.items().iter().all(|i| i["state"] == "dangling"), "{:?}", r.items());
        assert_eq!(r.text(), text);
        // The person says which: that mark is taken, and none is added.
        let key = r.items().iter().find(|i| i["quote"] == "Each can be taken back").unwrap()["key"].clone();
        r.ok(json!({"do":"hang","key":key,"quote":"All of them can be undone","heading":"","before":"","after":""}), &phone());
        r.settle();
        let two = r.items().into_iter().find(|i| i["key"] == key).unwrap();
        assert_eq!((&two["state"], &two["quote"]), (&json!("ok"), &json!("All of them can be undone")), "{two}");
        // The other one waits for the person, too.
        assert!(r.items().iter().any(|i| i["quote"] == "First the cache, then the database" && i["state"] == "dangling"), "{:?}", r.items());
        assert_eq!(r.text(), text);
    }

    #[test]
    fn it_says_why_it_waits() {
        let r = rig();
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        // The file beside it gets another name meanwhile.
        r.other(&r.beside(), "- x\n");
        fs::hard_link(r.beside(), r.f.with_file_name("other")).unwrap();
        std::thread::sleep(QUICK.quiet);
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Again);
        assert_eq!((&r.one()["state"], &r.one()["why"]), (&json!("waiting"), &json!("link")));
        // The next one is not even begun.
        assert_eq!(r.take(add("note", "two steps", "x"), &phone()), unwritable("link"));
        fs::remove_file(r.f.with_file_name("other")).unwrap();
        r.settle();
        assert_eq!((&r.one()["state"], &r.one()["why"]), (&json!("ok"), &Value::Null));
    }

    #[test]
    fn another_branch_and_back() {
        let r = rig();
        let key = r.ok(add("note", "in two steps.\n\n## Steps\n\nFirst the cache", "good"), &phone());
        r.settle();
        r.ok(json!({"do":"done","key":key}), &agent());
        let (text, notes, it) = (r.text(), r.notes(), r.one());
        assert_eq!(it["done"], true);
        assert_eq!(r.node("※").ty, Type::Annotation);
        r.other(&r.f, DOC);
        fs::remove_file(r.beside()).unwrap();
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((r.items().len(), r.text().as_str(), r.beside().exists()), (0, DOC, false));
        r.other(&r.f, &text);
        r.other(&r.beside(), &notes);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((r.one(), r.text(), r.notes()), (it, text, notes));
    }

    #[test]
    fn git_at_work_does_not_use_it_up() {
        let r = rig();
        r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        fs::create_dir(r.f.with_file_name(".git")).unwrap();
        fs::write(r.f.with_file_name(".git").join("index.lock"), "").unwrap();
        r.other(&r.beside(), &demoted(&r.notes()));
        for _ in 0..4 {
            assert_eq!(pass(&r.docs, &r.f, QUICK), When::Again);
        }
        fs::remove_file(r.f.with_file_name(".git").join("index.lock")).unwrap();
        r.settle();
        assert_eq!(r.node("smaller steps?").ty, Type::Question);
    }

    #[test]
    fn a_file_with_git_marks_is_left_alone() {
        let r = rig();
        r.ok(add("question", "First the cache, then the database", "smaller steps?"), &phone());
        r.settle();
        let both = format!("<<<<<<< a\n{}=======\n- x\n>>>>>>> b\n", demoted(&r.notes()));
        r.other(&r.beside(), &both);
        r.other(&r.f, DOC);
        std::thread::sleep(QUICK.quiet);
        r.settle();
        assert_eq!((r.text().as_str(), r.notes()), (DOC, both));
    }

    #[cfg(unix)]
    #[test]
    fn a_book_that_cannot_be_read_is_not_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let r = rig();
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        let at = r.docs.shared.store.folder(&r.f).join("anchors.json");
        let was = fs::read(&at).unwrap();
        fs::set_permissions(&at, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(r.take(add("note", "two steps", "x"), &phone()), err("busy"));
        assert_eq!(pass(&r.docs, &r.f, QUICK), When::Again);
        fs::set_permissions(&at, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read(&at).unwrap(), was);
        r.settle();
        assert_eq!(r.one()["state"], "ok");
    }

    #[test]
    fn lines_may_end_in_two_signs() {
        let r = rig();
        r.other(&r.f, &DOC.replace('\n', "\r\n"));
        r.ok(add("note", "in two steps.\n\n## Steps\n\nFirst the cache", "good"), &phone());
        r.settle();
        assert_eq!(r.one()["state"], "ok");
        assert_eq!(r.text(), DOC.replace('\n', "\r\n").replace("First the cache", "First the cache{>>good<<}"));
    }

    #[test]
    fn many_notes_on_a_long_document() {
        let r = rig();
        let long: String = (0..20_000).map(|i| format!("this is the sentence number {i:05}, and it goes on and on and on till it is long enough.\n\n")).collect();
        let mut text = long.clone();
        let mut notes = String::new();
        for i in 0..300 {
            let quote = format!("sentence number {:05}", i * 60);
            text = text.replacen(&quote, &format!("{{=={quote}==}}{{>>n{i}<<}}"), 1);
            notes.push_str(&format!("- {quote}\n  type:: annotation\n  created:: 2026-12-21T01:00:{:02}.{:03}Z\n  - n{i}\n    type:: note\n", i / 100, i % 100));
        }
        r.other(&r.f, &text);
        r.other(&r.beside(), &notes);
        let began = Instant::now();
        assert_eq!(r.items().len(), 300);
        assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    }

    #[test]
    fn a_list_that_is_too_long_loses_the_oldest() {
        let mut items: Vec<Value> = [3, 1, 2].iter().map(|at| json!({"at": at, "text": "x".repeat(100)})).collect();
        assert!(!shorten(&mut items, 1000));
        assert!(shorten(&mut items, 260));
        assert_eq!(items.iter().map(|i| i["at"].as_u64().unwrap()).collect::<Vec<_>>(), [3, 2]);
    }

    #[test]
    fn a_book_that_makes_no_sense_is_set_aside() {
        let r = rig();
        r.ok(add("note", "First the cache, then the database", "good"), &phone());
        r.settle();
        let at = r.docs.shared.store.folder(&r.f).join("anchors.json");
        fs::write(&at, "{").unwrap();
        r.settle();
        assert_eq!((r.one()["state"].as_str(), fs::read(at.with_extension("json.bad")).unwrap()), (Some("ok"), b"{".to_vec()));
    }
}
