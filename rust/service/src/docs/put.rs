//! One changed paragraph, from a person's device or from a command (step 2 spec §7). When somebody else changed the same one,
//! the file stays as it is and both are kept, for the person to choose. And when a program writes an old copy of the whole
//! document over what a person changed, that is found out and told.

use super::watch::Shared;
use super::write::{hold, Job, Next, Wrote};
use super::{At, Docs, Who, WRITE_OFF};
use crate::res::local::now_ms;
use super::place::No;
use rapp_docs::edit::{self, Among, Applied, Edit};
use rapp_docs::log::How;
use rapp_docs::marks;
use rapp_docs::merge;
use rapp_net::line::{err, ok, FILES_LINE, MAX_LINE};
use rapp_net::msg::{DocEdit, DocWhole};
#[cfg(test)]
use rapp_net::msg::DocPart;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// That version is not kept (any more), or never was one.
const NO_VERSION: &str = "no version";
/// The version a whole document was made on is not kept (step 3 spec §5.3): it is read again, and made anew.
const NO_BASE: &str = "no base";
/// How many clashes an answer tells at most, and how long a text of one may be in it.
const CLASHES: usize = 20;
const CLASH_TEXT: usize = 6 * 1024;
/// How many versions a list has.
const LOG_ROWS: usize = 200;
/// So many of the last versions are looked through for what a change was made on.
const LOOK_BACK: usize = 50;
/// The most `old` and `new` may be together.
const MOST: usize = 32 * 1024;
/// How long a change that was put back by itself is told so.
const REDONE_MS: u64 = 24 * 60 * 60 * 1000;
/// How many texts from before it a change remembers.
const OLDER: usize = 5;
/// What a person changed is looked after for so long.
pub(super) const LOOK_AFTER_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// Both sides of a paragraph that two changed (`conflicts/<id>.json`, §7.4).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct Copy {
    pub id: String,
    pub mid: String,
    pub at: u64,
    pub by: Option<String>,
    /// The version it was changed on, and the last one there was when it came.
    pub base: String,
    pub n: u64,
    pub heading: String,
    pub was: String,
    pub mine: String,
    /// What is there now; empty: nothing that can be told.
    pub now: String,
    pub before: String,
    pub after: String,
    /// `open` until one was chosen, then which.
    pub state: String,
    /// What `mine` was before the person went on from it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
    /// The changes that did that.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<String>,
    /// When it is one sentence (step 3 spec §10): the paragraph it is in, as each side had it. `was`, `mine` and `now` are
    /// that sentence then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub para: Option<merge::Para>,
}

/// One change a person made (`edits/<mid>.json`, §7.5).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct Kept {
    pub mid: String,
    pub at: u64,
    pub n: u64,
    pub heading: String,
    pub old: String,
    pub new: String,
    pub state: Stands,
    /// What was there before `old`, when the person had changed that too: a program may have it still.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub older: Vec<String>,
    /// When it was put back by itself after it was overwritten (step 3 spec §7); then it is not again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<u64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Stands {
    /// It is there, or somebody went on from it.
    Ok,
    /// What was there before it is back.
    Covered,
    /// The person does not want to hear of it any more: brought back, or let go.
    Settled,
}

impl Docs {
    /// `doc_put`: the paragraph `e.old` becomes `e.new`. `base`: the version it was changed on. `redo`: the change it brings
    /// back. Blocks, as all of these do.
    pub(super) fn put(&self, at: &At, mid: &str, base: &str, e: &DocEdit, redo: Option<&str>, who: &Who) -> Value {
        if !good_name(mid) || e.old.trim().is_empty() || e.old.len() + e.new.len() > MOST {
            return err("bad_args");
        }
        // Asked again: answered as before, and nobody is waited for.
        if let Some(a) = self.shared.store.answered(&at.real, mid) {
            return a;
        }
        // A command waits for a person who is changing it on a phone (step 3 spec §6.3); a person does not.
        let waited = if who.cli {
            let change = Edit { heading: e.heading.clone(), old: e.old.clone(), new: e.new.clone(), before: e.before.clone(), after: e.after.clone() };
            self.wait_held(&at.real, |now| match edit::apply(&bare(now), &change) {
                Applied::New { text, .. } => Some(text),
                _ => None,
            })
        } else {
            std::time::Duration::ZERO
        };
        with_wait(self.put_now(at, mid, base, e, redo, who), waited)
    }

    fn put_now(&self, at: &At, mid: &str, base: &str, e: &DocEdit, redo: Option<&str>, who: &Who) -> Value {
        let s = &self.shared;
        let lock = s.writing.asked(&at.real);
        let _mine = hold(&lock);
        if let Some(a) = s.store.answered(&at.real, mid) {
            return a;
        }
        let e = Edit { heading: e.heading.clone(), old: e.old.clone(), new: e.new.clone(), before: e.before.clone(), after: e.after.clone() };
        // It may be what is there now, which nobody has looked at yet.
        let now = || std::fs::read(&at.real).ok().filter(|b| rapp_docs::rev(b) == base);
        let made_on = s.store.content(&at.real, base).or_else(now).map(|b| bare(&String::from_utf8_lossy(&b)).into_owned());
        let among = match &made_on {
            Some(t) => edit::places(t, &e),
            // A command may not say on which: it has just read it.
            None if base.is_empty() => Among::default(),
            None => s.seen_among(&at.real, &e),
        };
        let mut was = None;
        let wrote = self.write(&Job { real: &at.real, mid: Some(mid), who, companion: false, later: false }, &mut |b| {
            was = Some(b.to_vec());
            changed_among(b, &e, among)
        });
        self.may_cover(at, who, &wrote, was);
        let n = match &wrote {
            Wrote::Done { n, .. } | Wrote::Same { n, .. } => *n,
            Wrote::Conflict(_) => {
                // Step 3: sentence by sentence, on the version it was made on.
                if let Some(a) = made_on.as_deref().and_then(|t| self.put_merged(at, mid, base, t, &e, who)) {
                    if let (Some(of), true) = (redo, a["ok"] == true) {
                        s.settle(&at.real, of);
                    }
                    return a;
                }
                if who.cli {
                    return json!({"ok": false, "error": "conflict", "now": s.stands_there(&at.real, base, &e)});
                }
                let copies: Vec<Copy> = s.files(&at.real, "conflicts");
                if let Some(c) = copies.iter().find(|c| c.mid == mid || c.with.iter().any(|m| m == mid)) {
                    // It is one already, but the service ended before it said so.
                    return s.keep_copy(&at.real, mid, c);
                }
                // The person went on from words of theirs that never got into the document. Those that were in it when this was
                // written are other ones.
                let own = made_on.is_none_or(|t| !has(&t, &e.old));
                let (mut base, mut was) = (base.to_string(), e.old.clone());
                if let Some(mut c) = own.then(|| not_taken(copies, &e)).flatten() {
                    if c.state == "open" {
                        // Still one thing to choose.
                        c.earlier.push(std::mem::replace(&mut c.mine, e.new));
                        c.with.push(mid.into());
                        c.now = s.stands_there(&at.real, &c.base, &Edit { heading: c.heading.clone(), old: c.was.clone(), new: String::new(), before: c.before.clone(), after: c.after.clone() });
                        return s.keep_copy(&at.real, mid, &c);
                    }
                    (base, was) = (c.base, c.was);
                }
                let now = s.stands_there(&at.real, &base, &Edit { old: was.clone(), ..e.clone() });
                let copy = Copy {
                    id: s.new_id(&at.real, mid),
                    mid: mid.into(),
                    at: now_ms(),
                    by: who.name.clone(),
                    base,
                    n: s.store.rows(&at.real, now_ms()).last().map_or(0, |r| r.n),
                    heading: e.heading,
                    was,
                    mine: e.new,
                    now,
                    before: e.before,
                    after: e.after,
                    state: "open".into(),
                    earlier: vec![],
                    with: vec![],
                    para: None,
                };
                return s.keep_copy(&at.real, mid, &copy);
            }
            other => return refused(other),
        };
        if !who.cli {
            s.look_after_new(&at.real, Kept { mid: mid.into(), at: now_ms(), n, heading: e.heading, old: e.old, new: e.new, state: Stands::Ok, older: vec![], auto: None });
        }
        if let Some(of) = redo {
            s.settle(&at.real, of);
        }
        refused(&wrote)
    }

    /// `doc_put` with `whole` (step 3 spec §5.3): the whole document, handed over in `doc_up` pieces, made on version
    /// `base`, is merged with what is there now, first block by block, then sentence by sentence. When a sentence both
    /// changed is another on each side, not a byte is written: the program hears where, and makes it anew on what is there.
    /// `exact`: not merged at all when `base` is not what is there. Blocks.
    pub(super) fn put_whole(&self, at: &At, mid: &str, base: &str, whole: &DocWhole, exact: bool, who: &Who) -> Value {
        if !good_name(mid) {
            return err("bad_args");
        }
        let s = &self.shared;
        // Asked again: the pieces may be gone, and nobody is waited for.
        if let Some(a) = s.store.answered(&at.real, mid) {
            return a;
        }
        let mine = match s.up_whole(&whole.up, whole.size, &whole.rev) {
            Ok(b) => b,
            Err(no) => return no,
        };
        let Ok(mine) = String::from_utf8(mine) else { return err("not text") };
        if rapp_docs::has_conflict_marks(&mine) {
            return refused(&Wrote::No(No::Git));
        }
        let waited = self.wait_held(&at.real, |now| {
            let made_on = s.store.content(&at.real, base).map(|b| String::from_utf8_lossy(&b).into_owned());
            let made_on = made_on.or_else(|| (rapp_docs::rev(now.as_bytes()) == base).then(|| now.to_string()))?;
            Some(merge::merge(&made_on, now, &mine)).filter(|m| m.clashes.is_empty()).map(|m| m.text)
        });
        let a = with_wait(self.put_whole_now(at, mid, base, exact, who, &mine), waited);
        // Taken, or refused for good: the pieces are not needed any more. Busy, they are asked for again.
        if a["error"] != "busy" {
            s.up_done(&whole.up);
        }
        a
    }

    fn put_whole_now(&self, at: &At, mid: &str, base: &str, exact: bool, who: &Who, mine: &str) -> Value {
        let s = &self.shared;
        let lock = s.writing.asked(&at.real);
        let _mine = hold(&lock);
        if let Some(a) = s.store.answered(&at.real, mid) {
            return a;
        }
        let there = std::fs::read(&at.real).ok();
        let there_rev = there.as_deref().map(rapp_docs::rev);
        let is_there = there_rev.as_deref() == Some(base);
        let made_on = s.store.content(&at.real, base).or_else(|| there.filter(|_| is_there));
        // A version that is not kept is not guessed at: on another one somebody's words would seem taken out.
        // Not that one: changed since, whether it is kept or not (§5.1).
        if exact && !is_there {
            return json!({"ok": false, "error": "stale", "rev": there_rev});
        }
        let Some(made_on) = made_on.map(|b| String::from_utf8_lossy(&b).into_owned()) else { return err(NO_BASE) };
        let (mut clashed, mut merged, mut was) = (None, false, None);
        // Answered once all of it is known, as it is then.
        let job = Job { real: &at.real, mid: Some(mid), who, companion: false, later: true };
        let wrote = self.write_whole(&job, &mut |b| {
            was = Some(b.to_vec());
            clashed = None;
            let Ok(now) = std::str::from_utf8(b) else { return Next::Conflict(Value::Null) };
            merged = rapp_docs::rev(b) != base;
            let m = merge::merge(&made_on, now, mine);
            if !m.clashes.is_empty() {
                clashed = Some((m.clashes, rapp_docs::rev(b)));
                return Next::Conflict(Value::Null);
            }
            if m.text.as_bytes() == b { Next::Same } else { Next::Write(m.text.into_bytes()) }
        });
        self.may_cover(at, who, &wrote, was);
        let kept = |a: Value| {
            let _ = s.store.answer(&at.real, mid, now_ms(), &a);
            a
        };
        match wrote {
            Wrote::Done { n, rev } => kept(json!({"ok": true, "n": n, "rev": rev, "merged": merged})),
            Wrote::Same { n, rev } => kept(json!({"ok": true, "n": n, "rev": rev, "same": true})),
            Wrote::Conflict(_) => match clashed {
                Some((clashes, rev)) => clash_answer(clashes, &rev),
                // Somebody wrote again and again.
                None => err("busy"),
            },
            other => refused(&other),
        }
    }

    /// A change of a person or a command that does not fit what is there (step 3 spec §6.2): the document as it was made on,
    /// with the change in it, merged with what is there now. All of it written: `merged`. A clash: a command's writes
    /// nothing; a person's writes what came together, and each clash is a copy to choose. None: as in step 2 (the change is
    /// not in what it was made on, a command clashed, or nothing came together and each clash is a paragraph).
    fn put_merged(&self, at: &At, mid: &str, base: &str, made_on: &str, e: &Edit, who: &Who) -> Option<Value> {
        let Applied::New { text: mine, .. } = edit::apply(made_on, e) else { return None };
        let s = &self.shared;
        let real = &at.real;
        let (mut clashes, mut part, mut was) = (vec![], None, None);
        // Answered once the copies are kept: cut short before, it is all done again when it is asked again.
        let job = Job { real, mid: Some(mid), who, companion: false, later: true };
        let wrote = self.write(&job, &mut |b| {
            (clashes, part, was) = (vec![], None, Some(b.to_vec()));
            let Ok(now) = std::str::from_utf8(b) else { return Next::Conflict(Value::Null) };
            let m = merge::merge(made_on, now, &mine);
            let same = m.text.as_bytes() == b;
            // A sentence the count misses (spec §4.1 step 5) is not written without: as in step 2 then.
            let counted = m.clashes.iter().any(merge::Clash::counted);
            if !m.clashes.is_empty() && (who.cli || counted || same && m.clashes.iter().all(|c| sentence_of(c).is_none())) {
                return Next::Conflict(Value::Null);
            }
            part = changed_part(now, &m.text);
            clashes = m.clashes;
            if same { Next::Same } else { Next::Write(m.text.into_bytes()) }
        });
        self.may_cover(at, who, &wrote, was);
        let (n, rev) = match &wrote {
            Wrote::Done { n, rev } | Wrote::Same { n, rev } => (*n, rev.clone()),
            Wrote::Conflict(_) => return None,
            other => return Some(refused(other)),
        };
        if let (false, Wrote::Done { .. }, Some((old, new))) = (who.cli, &wrote, part) {
            s.look_after_new(real, Kept { mid: mid.into(), at: now_ms(), n, heading: e.heading.clone(), old, new, state: Stands::Ok, older: vec![], auto: None });
        }
        if clashes.is_empty() {
            let mut a = super::write::done(n, &rev);
            a["merged"] = json!(true);
            let _ = s.store.answer(real, mid, now_ms(), &a);
            return Some(a);
        }
        let mut ids = vec![];
        for c in clashes {
            let para = sentence_of(&c);
            let heading = if c.heading.is_empty() { e.heading.clone() } else { c.heading };
            let copy = Copy {
                id: s.new_id(real, mid),
                mid: mid.into(),
                at: now_ms(),
                by: who.name.clone(),
                base: base.into(),
                n,
                heading,
                was: c.was,
                mine: c.mine,
                now: c.now,
                before: c.before,
                after: c.after,
                state: "open".into(),
                earlier: vec![],
                with: vec![],
                para,
            };
            let file = s.store.folder(real).join("conflicts").join(format!("{}.json", copy.id));
            // Not kept is not answered: the device has it still, and asks again.
            if s.store.save(&file, &serde_json::to_vec(&copy).unwrap_or_default(), false).is_err() {
                return Some(err("full"));
            }
            ids.push(copy.id);
        }
        let a = json!({"ok": false, "error": "conflict", "conflict": ids[0], "conflicts": ids, "n": n, "rev": rev});
        let _ = s.store.answer(real, mid, now_ms(), &a);
        s.tell_more();
        Some(a)
    }

    /// `doc_pick`: settles the conflict `id`.
    pub(super) fn pick(&self, at: &At, mid: &str, id: &str, take: &str, who: &Who) -> Value {
        if !good_name(mid) || !good_name(id) || !matches!(take, "mine" | "now" | "both" | "file") {
            return err("bad_args");
        }
        let s = &self.shared;
        let real = &at.real;
        let lock = s.writing.asked(real);
        let _mine = hold(&lock);
        if let Some(a) = s.store.answered(real, mid) {
            return a;
        }
        let file = s.store.folder(real).join("conflicts").join(format!("{id}.json"));
        let copy = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Copy>(&b).ok());
        let Some(mut copy) = copy else { return err("gone") };
        if copy.state != "open" {
            // Somebody chose already, on another device: that stays, and nothing is left to do.
            let last = s.store.rows(real, now_ms()).pop();
            let (n, rev) = last.map_or((0, String::new()), |r| (r.n, r.rev));
            return ok(json!({"n": n, "rev": rev, "took": copy.state}));
        }
        let both = take == "both" && !copy.now.is_empty() && !copy.mine.is_empty();
        let para = copy.para.clone();
        let new = match (both, &para) {
            (true, Some(_)) => joined(&copy.now, &copy.mine),
            (true, None) => format!("{}\n\n{}", copy.now, copy.mine),
            (false, _) => copy.mine.clone(),
        };
        let e = Edit { heading: copy.heading.clone(), old: copy.now.clone(), new, before: copy.before.clone(), after: copy.after.clone() };
        // The paragraph a sentence was put in, as it became.
        let picked = std::cell::RefCell::new(None);
        // With nothing there now, it goes where it was.
        let make = |b: &[u8]| match &para {
            Some(p) => {
                let Some(e) = in_paragraph(b, &copy, p, &e.new) else { return Next::Conflict(Value::Null) };
                let next = changed(b, &once(b, &e));
                *picked.borrow_mut() = Some(e);
                next
            }
            None if e.old.trim().is_empty() => put_in(b, &e),
            None => changed(b, &once(b, &e)),
        };
        let wrote = match take {
            "now" => self.write(&Job { real, mid: Some(mid), who, companion: false, later: false }, &mut |_| Next::Same),
            "both" if copy.mine.is_empty() => self.write(&Job { real, mid: Some(mid), who, companion: false, later: false }, &mut |_| Next::Same),
            "file" => {
                let mut whole = None;
                let read = self.write(&Job { real, mid: None, who, companion: false, later: false }, &mut |b| match make(b) {
                    Next::Conflict(v) => Next::Conflict(v),
                    Next::Same => {
                        whole = Some(b.to_vec());
                        Next::Same
                    }
                    Next::Write(b) => {
                        whole = Some(b);
                        Next::Same
                    }
                });
                match (read, whole) {
                    (same @ Wrote::Same { .. }, Some(whole)) => match self.beside(real, &copy, &whole, who) {
                        Ok(()) => same,
                        Err(no) => no,
                    },
                    (other, _) => other,
                }
            }
            _ => self.write(&Job { real, mid: Some(mid), who, companion: false, later: false }, &mut |b| make(b)),
        };
        match &wrote {
            Wrote::Done { n, .. } | Wrote::Same { n, .. } => {
                copy.state = take.into();
                if s.store.save(&file, &serde_json::to_vec(&copy).unwrap_or_default(), false).is_err() {
                    return err("full");
                }
                let (n, answer) = (*n, refused(&wrote));
                if s.store.answered(real, mid).is_none() {
                    let _ = s.store.answer(real, mid, now_ms(), &answer);
                }
                if matches!(take, "mine" | "both") && !copy.now.is_empty() {
                    let e = picked.borrow_mut().take().unwrap_or(e);
                    s.look_after_new(real, Kept { mid: mid.into(), at: now_ms(), n, heading: e.heading, old: e.old, new: e.new, state: Stands::Ok, older: vec![], auto: None });
                }
                s.tell_more();
                answer
            }
            Wrote::Conflict(_) => {
                // It is another one by now: the person has not seen that.
                match copy.para.take() {
                    Some(p) => copy.para = Some(again(real, &mut copy, p)),
                    None => copy.now = s.stands_there(real, &copy.base, &Edit { old: copy.was.clone(), ..e }),
                }
                s.keep_copy(real, mid, &copy)
            }
            other => refused(other),
        }
    }

    /// `doc_restore`: the whole document becomes version `rev` again. The one it was before is kept, as of any write.
    pub(super) fn restore(&self, at: &At, mid: &str, rev: &str, who: &Who) -> Value {
        if !good_name(mid) {
            return err("bad_args");
        }
        let s = &self.shared;
        let lock = s.writing.asked(&at.real);
        let _mine = hold(&lock);
        if let Some(a) = s.store.answered(&at.real, mid) {
            return a;
        }
        let Some(whole) = s.store.content(&at.real, rev) else { return err(NO_VERSION) };
        match super::place::content(&whole) {
            // From the middle of a merge, or no text: nothing here could change the document after that. It is the version that
            // is so, not the document.
            Err(No::Git) => return json!({"ok": false, "error": "unwritable", "why": "git_version"}),
            Err(no) => return refused(&Wrote::No(no)),
            Ok(()) => {}
        }
        let by = Who { how: How::Restore, ..who.clone() };
        let mut was = None;
        let wrote = self.write(&Job { real: &at.real, mid: Some(mid), who: &by, companion: false, later: false }, &mut |b| {
            was = Some(b.to_vec());
            Next::Write(whole.clone())
        });
        self.may_cover(at, &by, &wrote, was);
        match wrote {
            // Somebody wrote again and again: there is nothing to choose between.
            Wrote::Conflict(_) => err("busy"),
            other => refused(&other),
        }
    }

    /// A program may have written over what a person changed by a command too.
    fn may_cover(&self, at: &At, who: &Who, wrote: &Wrote, was: Option<Vec<u8>>) {
        let s = &self.shared;
        if let (true, Wrote::Done { rev, .. }) = (who.cli, wrote) {
            if let Some(now) = s.store.content(&at.real, rev) {
                s.overwritten_by(&at.real, was.as_deref(), &now, who.how);
            }
        }
    }

    /// `doc_log`: the last versions, the newest first.
    /// `doc_log`: the versions, newest first. `v` 3: with the terminal, the computer and the parts of each (step 3 spec §8).
    pub(super) fn log(&self, at: &At, v: u64) -> Value {
        let rows = self.shared.store.rows(&at.real, now_ms());
        let begun = std::time::Instant::now();
        let row = |r: &rapp_docs::log::Row| {
            let mut v3 = json!({"n": r.n, "rev": r.rev, "at": r.at, "how": r.how, "by": r.by, "bytes": r.bytes});
            if v < 3 {
                return v3;
            }
            let v = &mut v3;
            // Step 3 (spec §8): from which terminal and computer, and what it changed, when that is known.
            if let Some(t) = &r.term {
                v["term"] = json!(t);
            }
            if let Some(f) = &r.from {
                v["from"] = json!(f);
            }
            let parts = r.prev.as_deref().filter(|_| begun.elapsed() < super::redo::PARTS_OF).and_then(|p| self.shared.parts_of(&at.real, p, &r.rev));
            if let Some(Value::Object(p)) = parts {
                v.as_object_mut().expect("an object").extend(p);
            }
            v3
        };
        ok(json!({"rows": rows.iter().rev().take(LOG_ROWS).map(row).collect::<Vec<_>>()}))
    }

    /// Puts `whole` into a file of its own beside the document, named after who wrote it and when.
    fn beside(&self, real: &Path, copy: &Copy, whole: &[u8], who: &Who) -> Result<(), Wrote> {
        let stem = real.file_stem().unwrap_or_default().to_string_lossy();
        let ext = real.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
        let by: String = copy.by.as_deref().unwrap_or("?").chars().filter(|c| !bad(*c)).take(40).collect();
        let name = format!("{stem}.冲突-{}-{}", by.trim(), local_stamp(now_ms(), "%m%d%H%M%S"));
        for i in 1..100 {
            let again = if i == 1 { String::new() } else { format!("-{i}") };
            let to = real.with_file_name(format!("{name}{again}{ext}"));
            match self.write_new(&Job { real: &to, mid: None, who, companion: false, later: false }, whole) {
                Some(Wrote::Done { .. }) => return Ok(()),
                // There is one of that name.
                None => {}
                Some(no) => return Err(no),
            }
        }
        Err(Wrote::Busy)
    }

    /// `doc_skip`: the person does not want the change `of` back.
    pub(super) fn skip(&self, at: &At, mid: &str, of: &str) -> Value {
        if !good_name(mid) || !good_name(of) {
            return err("bad_args");
        }
        let lock = self.shared.writing.asked(&at.real);
        let _mine = hold(&lock);
        self.shared.settle(&at.real, of);
        ok(json!({}))
    }

    /// `doc_asks`: what waits for a person, the oldest first; of too much, the newest.
    pub(super) fn asks(&self, at: &At) -> Value {
        let s = &self.shared;
        let mut conflicts: Vec<Copy> = s.files(&at.real, "conflicts");
        conflicts.retain(|c| c.state == "open");
        conflicts.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        let mut covered: Vec<Kept> = s.files(&at.real, "edits");
        covered.retain(|k| k.state == Stands::Covered);
        covered.sort_by(|a, b| (a.at, &a.mid).cmp(&(b.at, &b.mid)));
        let mut room = FILES_LINE - 4096;
        let mut more_than = false;
        let mut fit = |all: Vec<Value>| -> Vec<Value> {
            let mut out: Vec<Value> = all
                .into_iter()
                .rev()
                .map_while(|v| {
                    let left = room.checked_sub(v.to_string().len() + 1);
                    more_than |= left.is_none();
                    room = left?;
                    Some(v)
                })
                .collect();
            out.reverse();
            out
        };
        // What the person wrote before that is kept, and not told.
        let conflicts = fit(conflicts.into_iter().map(|c| json!(Copy { earlier: vec![], with: vec![], ..c })).collect());
        let covered = fit(covered.iter().map(|k| json!({"mid": k.mid, "at": k.at, "n": k.n, "heading": k.heading, "old": k.old, "new": k.new})).collect());
        let redone = fit(s.redone(&at.real).iter().map(|k| json!({"mid": k.mid, "of": k.mid.strip_prefix("redo-"), "at": k.at, "n": k.n, "heading": k.heading, "old": k.old, "new": k.new, "auto": k.auto})).collect());
        let mut v = json!({"conflicts": conflicts, "covered": covered});
        if !redone.is_empty() {
            v["redone"] = json!(redone);
        }
        if more_than {
            v["more_than"] = json!(true);
        }
        ok(v)
    }
}

impl Shared {
    /// The content of version `rev`, or with none what the document is now, and its `rev`. `Err` is the refusal as a reply.
    pub(super) fn text_of(&self, at: &At, rev: &str) -> Result<(String, Vec<u8>), Value> {
        if !rev.is_empty() {
            return self.store.content(&at.real, rev).map(|b| (rev.into(), b)).ok_or_else(|| err(NO_VERSION));
        }
        match self.read_quiet(&at.real) {
            Ok(Some(b)) => Ok((rapp_docs::rev(&b), b)),
            Ok(None) => Err(err("gone")),
            Err(Wrote::No(super::place::No::TooBig)) => Err(err("too big")),
            Err(_) => Err(err("failed")),
        }
    }

    /// The changes that were put back by themselves of late, and nobody let go of yet (step 3 spec §7).
    pub(super) fn redone(&self, path: &Path) -> Vec<Kept> {
        let mut all: Vec<Kept> = self.files(path, "edits");
        all.retain(|k| k.mid.starts_with("redo-") && k.state == Stands::Ok && k.auto.is_some_and(|t| now_ms().saturating_sub(t) <= REDONE_MS));
        all.sort_by(|a, b| (a.at, &a.mid).cmp(&(b.at, &b.mid)));
        all
    }

    /// How many conflicts of the document at `path` are open, and how many changes were covered.
    pub fn asked(&self, path: &Path) -> (usize, usize) {
        let conflicts = self.files::<Copy>(path, "conflicts").iter().filter(|c| c.state == "open").count();
        let covered = self.files::<Kept>(path, "edits").iter().filter(|k| k.state == Stands::Covered).count();
        (conflicts, covered)
    }

    /// The good files of folder `kind` of the document at `path`.
    pub(super) fn files<T: serde::de::DeserializeOwned>(&self, path: &Path, kind: &str) -> Vec<T> {
        let dir = std::fs::read_dir(self.store.folder(path).join(kind));
        dir.into_iter().flatten().flatten().filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok()).collect()
    }

    /// What stands where `e.old` was at version `base`, without the marks of notes; empty when that cannot be told.
    fn stands_there(&self, path: &Path, base: &str, e: &Edit) -> String {
        let text = |b: Vec<u8>| String::from_utf8(b).ok().map(|t| bare(&t).into_owned());
        let was = self.store.content(path, base).and_then(text).filter(|t| has(t, &e.old)).or_else(|| {
            // It was not said, or is not kept, or the person went on from their own words: the last version that had it.
            let rows = self.store.rows(path, now_ms());
            rows.iter().rev().filter_map(|r| self.store.content(path, &r.rev).and_then(text)).find(|t| has(t, &e.old))
        });
        let now = std::fs::read(path).ok().and_then(text);
        let (Some(was), Some(now)) = (was, now) else { return String::new() };
        edit::region_of(&was, &now, e).map(|r| marks::plain(&now[r]).text).unwrap_or_default()
    }

    /// In how many places `e.old` was, when the version it was made on is not kept: as many as there ever were of late, in the
    /// versions that are, and in what the device says was around it.
    fn seen_among(&self, path: &Path, e: &Edit) -> Among {
        let around = format!("{}{}{}", e.before, e.old, e.after);
        let rows = self.store.rows(path, now_ms());
        let kept = rows.iter().rev().take(LOOK_BACK).filter_map(|r| self.store.content(path, &r.rev));
        kept.map(|b| bare(&String::from_utf8_lossy(&b)).into_owned()).chain([around]).map(|t| edit::places(&t, e)).fold(Among::default(), Among::most)
    }

    /// Keeps `copy`, and says so to `mid`.
    fn keep_copy(&self, path: &Path, mid: &str, copy: &Copy) -> Value {
        let file = self.store.folder(path).join("conflicts").join(format!("{}.json", copy.id));
        // Not kept is not answered: the device has it still, and asks again.
        if self.store.save(&file, &serde_json::to_vec(copy).unwrap_or_default(), false).is_err() {
            return err("full");
        }
        let answer = json!({"ok": false, "error": "conflict", "conflict": copy.id});
        let _ = self.store.answer(path, mid, now_ms(), &answer);
        self.tell_more();
        answer
    }

    /// `c_20261221-153012-iphone7`: when, and the device as its changes are called.
    fn new_id(&self, path: &Path, mid: &str) -> String {
        let device: String = mid.split('-').next().unwrap_or_default().chars().filter(char::is_ascii_alphanumeric).take(16).collect();
        let id = format!("c_{}-{device}", local_stamp(now_ms(), "%Y%m%d-%H%M%S"));
        let dir = self.store.folder(path).join("conflicts");
        // Taken at once, as an empty file, so that two made at the same time never share one; one not kept is not read.
        let _ = std::fs::create_dir_all(&dir);
        let take = |id: &String| match std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join(format!("{id}.json"))) {
            Ok(_) => true,
            // Then it is not kept, and that is said (full).
            Err(e) => e.kind() != std::io::ErrorKind::AlreadyExists,
        };
        std::iter::once(id.clone()).chain((2..).map(|i| format!("{id}-{i}"))).find(take).expect("one is free")
    }

    fn edit_file(&self, path: &Path, mid: &str) -> PathBuf {
        self.store.folder(path).join("edits").join(format!("{mid}.json"))
    }

    /// The person changed something: from now on it is looked whether that is overwritten. If it was what they had written
    /// before, that one is not looked after any more, but what was there before it is another that may come back.
    fn look_after_new(&self, path: &Path, mut k: Kept) {
        let mut last: Vec<Kept> = self.files(path, "edits");
        last.retain(|l| l.state != Stands::Settled && l.mid != k.mid && l.heading == k.heading && !l.new.trim().is_empty() && has(&l.new, &k.old) && has(&k.old, &l.new));
        if let Some(mut l) = last.into_iter().max_by_key(|l| (l.at, l.n)) {
            k.older = std::mem::take(&mut l.older);
            k.older.push(l.old.clone());
            k.older.retain(|o| *o != k.old && *o != k.new);
            let extra = k.older.len().saturating_sub(OLDER);
            k.older.drain(..extra);
            l.state = Stands::Settled;
            self.look_after(path, &l);
        }
        self.look_after(path, &k);
    }

    /// If that cannot be kept, the change is made all the same.
    fn look_after(&self, path: &Path, k: &Kept) {
        let _ = self.store.save(&self.edit_file(path, &k.mid), &serde_json::to_vec(k).unwrap_or_default(), false);
    }

    /// The change `of` is not looked after any more.
    fn settle(&self, path: &Path, of: &str) {
        if !good_name(of) {
            return;
        }
        let Some(mut k) = std::fs::read(self.edit_file(path, of)).ok().and_then(|b| serde_json::from_slice::<Kept>(&b).ok()) else { return };
        k.state = Stands::Settled;
        self.look_after(path, &k);
        self.tell_more();
    }

    /// The document at `path` was `before`, and somebody else has made `now` of it: which changes of a person did that cover, and
    /// which did it bring back?
    pub fn overwritten(&self, path: &Path, before: Option<&[u8]>, now: &[u8]) {
        self.overwritten_by(path, before, now, How::External)
    }

    /// The same, of a version that came `how`: what it covered is put back by itself (step 3 spec §7), but not when it was
    /// put back on purpose, nor when documents may not be written.
    pub fn overwritten_by(&self, path: &Path, before: Option<&[u8]>, now: &[u8], how: How) {
        let mut kept: Vec<Kept> = self.files(path, "edits");
        kept.retain(|k| k.state != Stands::Settled && now_ms().saturating_sub(k.at) <= LOOK_AFTER_MS);
        if kept.is_empty() {
            return;
        }
        let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let (before, now) = (before.map(text), text(now));
        let mut told = false;
        for mut k in kept {
            // What is taken out is there when what it was is not.
            let there = |t: &str| if k.new.trim().is_empty() { !has(t, &k.old) } else { has(t, &k.new) };
            // Come back, and not only there: another paragraph may say the same.
            let back = |old: &&String| before.as_deref().is_none_or(|b| times(&now, old) > times(b, old));
            let state = if there(&now) {
                Stands::Ok
            } else if k.state == Stands::Covered && has(&now, &k.old) {
                Stands::Covered
            } else if !before.as_deref().is_none_or(there) {
                Stands::Ok
            } else if let Some(old) = std::iter::once(&k.old).chain(&k.older).find(back).cloned() {
                if old != k.old {
                    // It is that one now that is to be changed again.
                    k.older.retain(|o| *o != old);
                    let last = std::mem::replace(&mut k.old, old);
                    k.older.push(last);
                }
                Stands::Covered
            } else {
                Stands::Ok
            };
            if state != k.state {
                k.state = state;
                self.look_after(path, &k);
                told = true;
                // What rApp put back is never put back by itself again (§7 step 2), even before it says so.
                if state == Stands::Covered && k.auto.is_none() && !k.mid.starts_with("redo-") && how != How::Restore && *self.write.borrow() {
                    self.redo_later(path, &k.mid);
                }
            }
        }
        if told {
            self.tell_more();
        }
    }
}

/// Whether `para` is in `text` as whole lines.
fn has(text: &str, para: &str) -> bool {
    times(text, para) > 0
}

/// The last conflict of `all` in which `e.old` was the person's side and did not get into the document.
fn not_taken(mut all: Vec<Copy>, e: &Edit) -> Option<Copy> {
    all.retain(|c| !matches!(c.state.as_str(), "mine" | "both") && c.heading == e.heading && has(&c.mine, &e.old) && has(&e.old, &c.mine));
    let near = |c: &Copy| usize::from(c.before == e.before) + usize::from(c.after == e.after);
    all.into_iter().max_by(|a, b| (near(a), a.at, &a.id).cmp(&(near(b), b.at, &b.id)))
}

/// How often it is.
fn times(text: &str, para: &str) -> usize {
    let (text, para) = (marks::plain(&bare(text)).text, marks::plain(&bare(para)).text);
    let para = para.trim_matches('\n');
    if para.is_empty() {
        return 0;
    }
    let ends = |at: usize| (at == 0 || text[..at].ends_with('\n')) && (at + para.len() == text.len() || text[at + para.len()..].starts_with('\n'));
    text.match_indices(para).filter(|(at, _)| ends(*at)).count()
}

/// `text` as the calculations want it: without the mark at the beginning, and every line end one `\n`.
pub(super) fn bare(text: &str) -> Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains("\r\n") { Cow::Owned(text.replace("\r\n", "\n")) } else { Cow::Borrowed(text) }
}

/// The document `bytes` with the change `e`; whatever is not of it stays to the byte.
fn changed(bytes: &[u8], e: &Edit) -> Next {
    changed_among(bytes, e, Among::default())
}

/// The same for one that was made on a version with `among` paragraphs that say what it had.
fn changed_among(bytes: &[u8], e: &Edit, among: Among) -> Next {
    let Ok(text) = std::str::from_utf8(bytes) else { return Next::Conflict(Value::Null) };
    match edit::apply_among(&bare(text), e, among) {
        Applied::New { text: new, .. } => Next::Write(dressed(text, &new).into()),
        Applied::Already => Next::Same,
        Applied::Conflict => Next::Conflict(Value::Null),
    }
}

/// `e` without what was around it, if the document `bytes` has `e.old` just once: the person has seen that one, and all around
/// it may be new.
fn once(bytes: &[u8], e: &Edit) -> Edit {
    let alone = times(&String::from_utf8_lossy(bytes), &e.old) == 1;
    if alone { Edit { old: e.old.clone(), new: e.new.clone(), ..Edit::default() } } else { e.clone() }
}

/// The document `bytes` with `e.new` as a paragraph where `e` says that it was: behind what was before it, or before what was
/// behind it, else at the end.
fn put_in(bytes: &[u8], e: &Edit) -> Next {
    let Ok(text) = std::str::from_utf8(bytes) else { return Next::Conflict(Value::Null) };
    let new = e.new.trim_matches('\n');
    if new.trim().is_empty() {
        return Next::Same;
    }
    let bare = bare(text);
    let line = |l: Option<&str>| l.map(str::trim_end).filter(|l| !l.is_empty()).map(String::from);
    let once = |l: &String| {
        let mut at = 0;
        let mut found = vec![];
        for x in bare.split_inclusive('\n') {
            if x.trim_end() == l.as_str() {
                found.push((at, at + x.trim_end_matches('\n').len()));
            }
            at += x.len();
        }
        (found.len() == 1).then(|| found[0])
    };
    let (before, after) = (e.before.replace("\r\n", "\n"), e.after.replace("\r\n", "\n"));
    // Not the first one of what was told, which may have been cut.
    let above = line(before.trim_end().rsplit_once('\n').map(|(_, l)| l).or(before.trim_end().strip_prefix("#").map(|_| before.trim_end())));
    let below = line(after.trim_start().split_once('\n').map(|(l, _)| l).or(Some(after.trim_start())));
    let out = if let Some((_, end)) = above.as_ref().and_then(once) {
        format!("{}\n\n{new}{}", &bare[..end], &bare[end..])
    } else if let Some((start, _)) = below.as_ref().and_then(once) {
        format!("{}{new}\n\n{}", &bare[..start], &bare[start..])
    } else {
        format!("{}\n\n{new}\n", bare.trim_end_matches('\n'))
    };
    Next::Write(dressed(text, &out).into())
}

/// `new`, made of `bare(orig)`, as `orig` is: what is the same in both keeps its very bytes, and what is new gets the line
/// ends `orig` has.
fn dressed(orig: &str, new: &str) -> String {
    let head = orig.len() - orig.strip_prefix('\u{feff}').unwrap_or(orig).len();
    let was = bare(orig);
    if !orig.contains("\r\n") {
        return format!("{}{new}", &orig[..head]);
    }
    let same = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|(x, y)| x == y).count();
    let front = same(&mut was.bytes().zip(new.bytes()));
    let most = was.len().min(new.len()) - front;
    let back = same(&mut was.bytes().rev().zip(new.bytes().rev()).take(most));
    // Where in `orig` a place in `was` is: each `\r\n` before it is one longer.
    let place = |at: usize| {
        let (mut i, mut j) = (head, 0);
        let b = orig.as_bytes();
        while j < at {
            i += if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
            j += 1;
        }
        i
    };
    let mut out = orig.as_bytes()[..place(front)].to_vec();
    for b in &new.as_bytes()[front..new.len() - back] {
        if *b == b'\n' {
            out.push(b'\r');
        }
        out.push(*b);
    }
    out.extend_from_slice(&orig.as_bytes()[place(was.len() - back)..]);
    String::from_utf8(out).expect("whole letters: what is cut is put together again")
}

/// The answer to a whole document that clashed (step 3 spec §12.1): where, in the order of the file, as many as fit in one
/// line and at most [CLASHES].
fn clash_answer(clashes: Vec<merge::Clash>, rev: &str) -> Value {
    let cut = |s: String| {
        if s.len() <= CLASH_TEXT {
            return s;
        }
        let mut end = CLASH_TEXT;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    };
    let (mut room, mut out, mut more) = (MAX_LINE - 8192, vec![], false);
    for c in clashes {
        if out.len() == CLASHES {
            more = true;
            break;
        }
        let mut v = json!({"heading": cut(c.heading), "was": cut(c.was), "mine": cut(c.mine), "now": cut(c.now), "before": cut(c.before), "after": cut(c.after)});
        if c.whole {
            v["whole"] = json!(true);
        }
        let Some(left) = room.checked_sub(v.to_string().len() + 1) else {
            more = true;
            break;
        };
        room = left;
        out.push(v);
    }
    let mut a = json!({"ok": false, "error": "conflict", "rev": rev, "clashes": out});
    if more {
        a["more_than"] = json!(true);
    }
    a
}

/// `a`, and how long it waited for a person to let go (ms), if it did.
fn with_wait(mut a: Value, waited: std::time::Duration) -> Value {
    if !waited.is_zero() && a.is_object() {
        a["waited"] = json!(waited.as_millis() as u64);
    }
    a
}

/// The paragraph of a clash that is one sentence of it; None when the sentence is all there is of it, or it is no sentence.
fn sentence_of(c: &merge::Clash) -> Option<merge::Para> {
    c.para.clone().filter(|p| !(p.was == c.was && p.mine == c.mine && p.now == c.now))
}

/// What of `now` became another in `new`, whole paragraphs, without the marks: `(old, new)`. None: nothing.
fn changed_part(now: &str, new: &str) -> Option<(String, String)> {
    let (a, b) = (bare(now), bare(new));
    let (a, b) = (a.as_ref(), b.as_ref());
    let mut front = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - front;
    let mut back = a.bytes().rev().zip(b.bytes().rev()).take(most).take_while(|(x, y)| x == y).count();
    if front == a.len() && front == b.len() {
        return None;
    }
    // Where both are between letters.
    while !a.is_char_boundary(front) || !b.is_char_boundary(front) {
        front -= 1;
    }
    while !a.is_char_boundary(a.len() - back) || !b.is_char_boundary(b.len() - back) {
        back -= 1;
    }
    // From the paragraph it begins in to the one it ends in.
    front = a[..front].rfind("\n\n").map_or(0, |i| i + 2);
    while !b.is_char_boundary(front) {
        front -= 1;
    }
    let tail = |t: &str, back: usize| t.len() - back;
    let end_a = a[tail(a, back).max(front)..].find("\n\n").map_or(a.len(), |i| tail(a, back).max(front) + i);
    back = a.len() - end_a;
    let end_b = b.len().saturating_sub(back).max(front);
    if !b.is_char_boundary(end_b) || !b[end_b..].eq(&a[end_a..]) {
        return None;
    }
    let plain = |s: &str| marks::plain(s).text.trim_matches('\n').to_string();
    Some((plain(&a[front..end_a]), plain(&b[front..end_b])))
}

/// `now` and `mine`, two sentences, in one: the one that is there first, a space between them, but none in Chinese.
fn joined(now: &str, mine: &str) -> String {
    let (head, tail) = (now.trim_end(), &now[now.trim_end().len()..]);
    let mine = mine.trim();
    if head.is_empty() {
        return format!("{mine}{tail}");
    }
    let wide = |c: Option<char>| c.is_some_and(|c| matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF));
    let gap = if wide(head.chars().last()) || wide(mine.chars().next()) { "" } else { " " };
    format!("{head}{gap}{mine}{tail}")
}

/// The paragraph of the document `bytes` that the sentence of `copy` is in, as the change that makes `new` of that
/// sentence there (step 3 spec §10). None when it is not to be found.
fn in_paragraph(bytes: &[u8], copy: &Copy, para: &merge::Para, new: &str) -> Option<Edit> {
    let text = bare(std::str::from_utf8(bytes).ok()?).into_owned();
    let plain = marks::plain(&text).text;
    let (block, at) = paragraph_of(&plain, copy, para)?;
    let here = &plain[block.clone()];
    let now = copy.now.trim();
    let changed = if now.is_empty() {
        // It is not there: it goes behind the sentence that was before it in what the person wrote.
        let new = new.trim();
        let mut out = here.to_string();
        let gap = |a: &str, b: &str| if joined("x", b).len() == 1 + b.len() || a.is_empty() || a.ends_with(char::is_whitespace) { "" } else { " " };
        match at {
            Some(i) => out.insert_str(i, &format!("{}{new}", gap(&here[..i], new))),
            None => out.insert_str(0, &format!("{new}{}", if joined("x", new).len() == 1 + new.len() { "" } else { " " })),
        }
        out
    } else {
        let i = at?;
        let new = new.trim();
        let rest = &here[i + now.len()..];
        if new.is_empty() {
            // Taken out, and the space after it.
            let rest = rest.trim_start_matches([' ', '\t']);
            format!("{}{rest}", if rest.is_empty() { here[..i].trim_end() } else { &here[..i] })
        } else {
            format!("{}{new}{rest}", &here[..i])
        }
    };
    let around = |s: &str, back: bool| -> String {
        if back { s.chars().rev().take(merge::AROUND).collect::<Vec<_>>().into_iter().rev().collect() } else { s.chars().take(merge::AROUND).collect() }
    };
    Some(Edit {
        heading: copy.heading.clone(),
        old: here.to_string(),
        new: changed,
        before: around(&plain[..block.start], true),
        after: around(&plain[block.end..], false),
    })
}

/// Where the sentence of `copy` is in `plain`: its paragraph, and in it where it begins, or with none there where it would
/// go. The paragraph that is as the other one had it is the one; else the one that has the sentence where the person saw it.
fn paragraph_of(plain: &str, copy: &Copy, para: &merge::Para) -> Option<(std::ops::Range<usize>, Option<usize>)> {
    let now = copy.now.trim();
    let blocks = merge::blocks(plain);
    let near = |r: &std::ops::Range<usize>| {
        let (before, after) = (copy.before.trim_end(), copy.after.trim_start());
        let tail: String = before.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
        let head: String = after.chars().take(40).collect();
        usize::from(!tail.is_empty() && plain[..r.end].contains(tail.trim())) + usize::from(!head.is_empty() && plain[r.start..].contains(head.trim()))
    };
    let best = blocks
        .into_iter()
        .filter(|r| if now.is_empty() { plain[r.clone()] == *para.now || shared(&plain[r.clone()], &para.now) > 0 } else { plain[r.clone()].contains(now) })
        .max_by_key(|r| (plain[r.clone()] == *para.now, shared(&plain[r.clone()], &para.now), near(r), std::cmp::Reverse(r.start)))?;
    let here = &plain[best.clone()];
    if !now.is_empty() {
        // Of several, the one nearest where it was.
        let want = para.now.find(now).unwrap_or(0);
        let at = here.match_indices(now).map(|(i, _)| i).min_by_key(|i| i.abs_diff(want));
        return Some((best, at));
    }
    // Behind the last sentence of what was before it in what the person wrote, if that is there.
    let mine = copy.mine.trim();
    let k = para.mine.find(mine).unwrap_or(0);
    let before = &para.mine[..k];
    let last = merge::units(before).into_iter().map(|u| before[u].trim()).rfind(|u| !u.is_empty());
    let at = match last {
        Some(u) => here.find(u).map(|i| i + u.len()),
        None => None,
    };
    Some((best, at.or((k > 0).then_some(here.len()))))
}

/// How many sentences `a` and `b` have in common.
fn shared(a: &str, b: &str) -> usize {
    let theirs: std::collections::HashSet<&str> = merge::units(b).into_iter().map(|u| b[u].trim()).filter(|u| !u.is_empty()).collect();
    merge::units(a).into_iter().filter(|u| theirs.contains(a[u.clone()].trim())).count()
}

/// The paragraph of a sentence copy that changed again before it was chosen: as it is now, and the sentence in it that is
/// most like the one there was.
fn again(real: &Path, copy: &mut Copy, mut para: merge::Para) -> merge::Para {
    let Some(text) = std::fs::read(real).ok().and_then(|b| String::from_utf8(b).ok()) else { return para };
    let plain = marks::plain(&bare(&text)).text;
    let best = merge::blocks(&plain).into_iter().max_by_key(|r| shared(&plain[r.clone()], &para.now).max(shared(&plain[r.clone()], &para.was)));
    let Some(best) = best else { return para };
    let block = plain[best].to_string();
    let like = |u: &str| {
        let a: Vec<char> = u.chars().collect();
        let b: Vec<char> = copy.now.trim().chars().collect();
        a.iter().zip(&b).take_while(|(x, y)| x == y).count() + a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count()
    };
    let units: Vec<&str> = merge::units(&block).into_iter().map(|u| block[u].trim()).filter(|u| !u.is_empty()).collect();
    let old: std::collections::HashSet<&str> = merge::units(&para.now).into_iter().map(|u| para.now[u].trim()).collect();
    copy.now = units.iter().filter(|u| !old.contains(**u)).max_by_key(|u| like(u)).map_or(String::new(), |u| u.to_string());
    para.now = block;
    para
}

/// Whether `s` may be the name of a file here: the ids devices make.
pub(super) fn good_name(s: &str) -> bool {
    (1..=100).contains(&s.len()) && !s.starts_with('.') && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The time `ms` as this computer's clock shows it.
fn local_stamp(ms: u64, format: &str) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms as i64).single().map(|t| t.format(format).to_string()).unwrap_or_default()
}

/// The answer (§7.2) to what became of a change; a conflict has more to it.
pub(super) fn refused(w: &Wrote) -> Value {
    match w {
        Wrote::Done { n, rev } | Wrote::Same { n, rev } => super::write::done(*n, rev),
        Wrote::Conflict(_) => err("conflict"),
        Wrote::Busy => err("busy"),
        Wrote::Full => err("full"),
        Wrote::No(no) => json!({"ok": false, "error": "unwritable", "why": no.as_str()}),
        Wrote::Gone => err("gone"),
        Wrote::Off => err(WRITE_OFF),
        Wrote::Moved(to) => json!({"ok": false, "error": super::home::MOVED, "to": to}),
    }
}

#[cfg(test)]
mod tests {
    use super::super::write::tests::ready;
    use super::super::write::Step;
    use super::*;
    use std::fs;

    const DOC: &str = "# T\n\nintro\n\n## One\n\nfirst words here\n\nsecond\n\n## Two\n\nlast\n";

    struct Rig {
        home: PathBuf,
        docs: Docs,
        at: At,
        _dirs: [tempfile::TempDir; 2],
    }

    fn rig(text: &str) -> Rig {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let real = fs::canonicalize(files.path()).unwrap().join("a.md");
        fs::write(&real, text).unwrap();
        let docs = Docs::new(home.path());
        ready(&docs);
        Rig { home: home.path().into(), docs, at: At { real, term: "t".into(), open: false }, _dirs: [home, files] }
    }

    /// Two copies made at once each get a name of their own, also when two services work on the same data for a moment (a
    /// word was lost so in the load test, while one was stopped and the next one started).
    #[test]
    fn two_copies_at_once_have_names_of_their_own() {
        let r = rig(DOC);
        let ids: std::collections::HashSet<String> = (0..5).map(|_| r.docs.shared.new_id(&r.at.real, "iphone-1")).collect();
        assert_eq!(ids.len(), 5, "{ids:?}");
    }

    fn phone() -> Who {
        Who { name: Some("iPhone 7".into()), how: How::App, cli: false, term: None, from: None }
    }

    fn change(old: &str, new: &str) -> DocEdit {
        DocEdit { heading: "One".into(), old: old.into(), new: new.into(), before: "## One\n\n".into(), after: "\n\nsecond".into() }
    }

    impl Rig {
        fn text(&self) -> String {
            fs::read_to_string(&self.at.real).unwrap()
        }

        /// Somebody else writes the document, and it is seen.
        fn outside(&self, text: &str) {
            fs::write(&self.at.real, text).unwrap();
            self.docs.shared.saw(&self.at.real, text.as_bytes(), None);
        }

        fn put(&self, mid: &str, base: &str, old: &str, new: &str) -> Value {
            self.docs.put(&self.at, mid, &rapp_docs::rev(base.as_bytes()), &change(old, new), None, &phone())
        }

        fn rows(&self) -> Vec<rapp_docs::log::Row> {
            self.docs.shared.store.rows(&self.at.real, now_ms())
        }

        fn asks(&self, what: &str) -> Vec<Value> {
            self.docs.asks(&self.at)[what].as_array().unwrap().clone()
        }

        fn pick(&self, mid: &str, id: &Value, take: &str) -> Value {
            self.docs.pick(&self.at, mid, id.as_str().unwrap(), take, &phone())
        }

        /// The phone changed `first words here` to `mine` while somebody else made `theirs` of it: the id of the copy.
        fn clash(&self) -> Value {
            self.outside(DOC);
            self.outside(&DOC.replace("first words here", "theirs"));
            let r = self.put("iphone7-1a-1", DOC, "first words here", "mine");
            assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("conflict")), "{r}");
            r["conflict"].clone()
        }
    }

    #[test]
    fn one_paragraph_changes_and_nothing_else() {
        let r = rig(DOC);
        let a = r.put("m-1", DOC, "first words here", "FIRST\nand more");
        let want = DOC.replace("first words here", "FIRST\nand more");
        assert_eq!(r.text(), want);
        assert_eq!(a, json!({"ok": true, "n": 2, "rev": rapp_docs::rev(want.as_bytes())}));
        let last = r.rows().pop().unwrap();
        assert_eq!((last.how, last.by.as_deref(), last.mid.as_deref()), (How::App, Some("iPhone 7"), Some("m-1")));
        // Taken out.
        r.put("m-2", &want, "second", "");
        assert_eq!(r.text(), want.replace("second\n\n", ""));
    }

    #[test]
    fn a_crlf_file_stays_one() {
        // With a line that ends in another way, as they do, and no line end at the end.
        let was = "\u{feff}# T\r\n\r\n## One\r\n\r\nfirst\r\nwords\r\n\r\nother end\nsecond\r\n\r\nlast";
        let r = rig(was);
        assert_eq!(r.put("m-1", was, "first\nwords", "FIRST\n\nnew words")["ok"], true);
        assert_eq!(r.text(), was.replace("first\r\nwords", "FIRST\r\n\r\nnew words"));
        // The very first paragraph, right behind the mark.
        let r = rig("\u{feff}first\r\n");
        assert_eq!(r.docs.put(&r.at, "m", "", &DocEdit { old: "first".into(), new: "one".into(), ..Default::default() }, None, &phone())["ok"], true);
        assert_eq!(r.text(), "\u{feff}one\r\n");
    }

    #[test]
    fn the_same_mid_is_answered_the_same() {
        let mut r = rig(DOC);
        let first = r.put("m-1", DOC, "first words here", "x y z");
        for _ in 0..4 {
            assert_eq!(r.put("m-1", DOC, "first words here", "x y z"), first);
        }
        assert_eq!(r.rows().len(), 2);
        r.outside(DOC);
        r.docs = Docs::new(&r.home);
        ready(&r.docs);
        assert_eq!(r.put("m-1", DOC, "first words here", "x y z"), first);
        assert_eq!((r.text(), r.rows().len()), (DOC.into(), 3));
        // A conflict too, and there is one copy.
        let r = rig(DOC);
        let id = r.clash();
        for _ in 0..4 {
            assert_eq!(r.put("iphone7-1a-1", DOC, "first words here", "mine")["conflict"], id);
        }
        assert_eq!(r.asks("conflicts").len(), 1);
    }

    #[test]
    fn done_already_is_done() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "x y z");
        fs::remove_file(r.docs.shared.store.folder(&r.at.real).join("done.ndjson")).unwrap();
        let a = r.put("m-1", DOC, "first words here", "x y z");
        assert_eq!((&a["ok"], &a["n"], r.rows().len()), (&json!(true), &json!(2), 2), "{a}");
    }

    #[test]
    fn another_paragraph_does_not_matter() {
        let r = rig(DOC);
        r.outside(DOC);
        let now = DOC.replace("last", "LAST").replace("intro", "a new beginning\n\nof two");
        r.outside(&now);
        assert_eq!(r.put("m-1", DOC, "first words here", "mine")["ok"], true);
        assert_eq!(r.text(), now.replace("first words here", "mine"));
    }

    #[test]
    fn the_same_paragraph_is_a_conflict() {
        let r = rig(DOC);
        let id = r.clash();
        assert_eq!(r.text(), DOC.replace("first words here", "theirs"));
        let id = id.as_str().unwrap();
        assert!(id.starts_with("c_") && id.ends_with("-iphone7"), "{id}");
        let c = r.asks("conflicts").remove(0);
        assert_eq!((&c["was"], &c["mine"], &c["now"]), (&json!("first words here"), &json!("mine"), &json!("theirs")), "{c}");
        assert_eq!((&c["id"], &c["mid"], &c["by"], &c["n"], &c["state"]), (&json!(id), &json!("iphone7-1a-1"), &json!("iPhone 7"), &json!(2), &json!("open")));
        assert_eq!(c["base"], rapp_docs::rev(DOC.as_bytes()));
        assert_eq!(r.docs.shared.asked(&r.at.real), (1, 0));
        // What it was changed on is not kept any more.
        let r = rig(&DOC.replace("first words here", "theirs"));
        assert_eq!(r.put("m-2", DOC, "first words here", "mine")["error"], "conflict");
        assert_eq!(r.asks("conflicts")[0]["now"], "");
    }

    #[test]
    fn a_command_gets_no_copy() {
        let r = rig(DOC);
        r.outside(DOC);
        r.outside(&DOC.replace("first words here", "theirs"));
        let agent = Who { name: Some("claude".into()), how: How::Cli, cli: true, term: None, from: None };
        let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(DOC.as_bytes()), &change("first words here", "mine"), None, &agent);
        assert_eq!(a, json!({"ok": false, "error": "conflict", "now": "theirs"}));
        assert!(r.asks("conflicts").is_empty());
        assert!(!r.docs.shared.store.folder(&r.at.real).join("conflicts").exists());
        // It did not say what it had read.
        let a = r.docs.put(&r.at, "m-1b", "", &change("first words here", "mine"), None, &agent);
        assert_eq!(a["now"], "theirs", "{a}");
        // And what it changes is nobody's to be looked after.
        assert_eq!(r.docs.put(&r.at, "m-2", "", &change("theirs", "its own"), None, &agent)["ok"], true);
        r.outside(&DOC.replace("first words here", "theirs"));
        assert!(r.asks("covered").is_empty());
    }

    #[test]
    fn four_ways_to_choose() {
        let theirs = DOC.replace("first words here", "theirs");
        for (take, want) in [("mine", DOC.replace("first words here", "mine")), ("now", theirs.clone()), ("both", DOC.replace("first words here", "theirs\n\nmine")), ("file", theirs.clone())] {
            let r = rig(DOC);
            let id = r.clash();
            let before = r.rows().len();
            let a = r.pick("p-1", &id, take);
            assert_eq!((&a["ok"], &a["rev"]), (&json!(true), &json!(rapp_docs::rev(want.as_bytes()))), "{take}: {a}");
            assert_eq!(r.text(), want, "{take}");
            assert!(r.asks("conflicts").is_empty() && r.docs.shared.asked(&r.at.real).0 == 0, "{take}");
            assert_eq!(r.rows().len(), before + usize::from(take == "mine" || take == "both"), "{take}");
            assert_eq!(r.pick("p-1", &id, take), a, "asked again");
            let mut beside: Vec<String> = fs::read_dir(r.at.real.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            beside.retain(|n| n != "a.md");
            if take == "file" {
                assert_eq!(beside.len(), 1);
                let name = beside.remove(0);
                let digits = name.strip_prefix("a.冲突-iPhone 7-").and_then(|n| n.strip_suffix(".md")).unwrap_or_else(|| panic!("{name}"));
                assert!(digits.len() == 10 && digits.bytes().all(|b| b.is_ascii_digit()), "{name}");
                assert_eq!(fs::read_to_string(r.at.real.with_file_name(&name)).unwrap(), DOC.replace("first words here", "mine"));
            } else {
                assert!(beside.is_empty(), "{take}: {beside:?}");
            }
            // Somebody chose already: that is what it is, and it is said which.
            let again = r.pick("p-2", &id, "mine");
            assert_eq!((&again["ok"], &again["took"], r.text()), (&json!(true), &json!(take), want.clone()));
        }
        let r = rig(DOC);
        let id = r.clash();
        for (id, take) in [(id.as_str().unwrap(), "all"), ("c_nope", "mine"), ("../../x", "mine")] {
            assert_eq!(r.docs.pick(&r.at, "p", id, take, &phone())["ok"], false, "{id} {take}");
        }
        assert_eq!(r.text(), theirs);
    }

    #[test]
    fn it_changed_again_while_somebody_chose() {
        let r = rig(DOC);
        let id = r.clash();
        let again = DOC.replace("first words here", "theirs, once more");
        r.outside(&again);
        let a = r.pick("p-1", &id, "mine");
        assert_eq!((&a["error"], &a["conflict"]), (&json!("conflict"), &id), "{a}");
        assert_eq!(r.text(), again);
        assert_eq!(r.asks("conflicts")[0]["now"], "theirs, once more");
        assert_eq!(r.pick("p-1", &id, "mine"), a, "the same choice is not made on what the person has not seen");
        assert_eq!(r.pick("p-2", &id, "mine")["ok"], true);
        assert_eq!(r.text(), DOC.replace("first words here", "mine"));
    }

    /// The heading has another name by now, and the paragraphs around it are others: what is there now is there once.
    #[test]
    fn it_can_be_chosen_though_all_around_it_is_new() {
        let was = "# T\n\n## Step 1\n\nfirst\n\nnext one\n\nlast line of it\n";
        let now = "# T\n\n## Getting ready\n\ntheir first words\n\nanother next one\n\nlast line of it\n";
        for (take, want) in [("mine", now.replace("their first words", "mine")), ("both", now.replace("their first words", "their first words\n\nmine")), ("file", now.into())] {
            let r = rig(was);
            r.outside(was);
            r.outside(now);
            let e = DocEdit { heading: "Step 1".into(), old: "first".into(), new: "mine".into(), before: "## Step 1\n\n".into(), after: "\n\nnext one".into() };
            let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(was.as_bytes()), &e, None, &phone());
            assert!(r.asks("conflicts")[0]["now"].as_str().unwrap().contains("their first words"), "{a}");
            assert_eq!(r.pick("p-1", &a["conflict"], take)["ok"], true, "{take}: {:?}", r.asks("conflicts"));
            assert_eq!(r.text(), want, "{take}");
        }
    }

    /// Nothing is there any more to be chosen instead: mine goes where it was.
    #[test]
    fn mine_when_the_paragraph_is_gone() {
        for (now, want) in [
            (DOC.replace("first words here\n\n", ""), DOC.replace("first words here", "mine")),
            ("all new\n".to_string(), "all new\n\nmine\n".to_string()),
            ("no end".to_string(), "no end\n\nmine\n".to_string()),
        ] {
            let r = rig(DOC);
            r.outside(DOC);
            r.outside(&now);
            let a = r.put("m-1", DOC, "first words here", "mine");
            assert_eq!(r.asks("conflicts")[0]["now"], "", "{a}");
            assert_eq!(r.pick("p-1", &a["conflict"], "both")["ok"], true);
            assert_eq!(r.text(), want);
        }
    }

    #[test]
    fn overwritten_is_told_revised_is_not() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let with_mine = r.text();
        r.outside(&with_mine.replace("mine", "a third thing"));
        assert!(r.asks("covered").is_empty());
        r.outside(&with_mine);
        // The whole of an old copy, with something new elsewhere.
        r.outside(&DOC.replace("last", "LAST"));
        let c = r.asks("covered").remove(0);
        assert_eq!((&c["mid"], &c["heading"], &c["old"], &c["new"], &c["n"]), (&json!("m-1"), &json!("One"), &json!("first words here"), &json!("mine"), &json!(2)), "{c}");
        assert_eq!(r.docs.shared.asked(&r.at.real), (0, 1));
        // Brought back, and that is the end of it.
        let a = r.docs.put(&r.at, "m-2", "", &change("first words here", "mine"), Some("m-1"), &phone());
        assert_eq!((&a["ok"], r.text()), (&json!(true), DOC.replace("last", "LAST").replace("first words here", "mine")));
        assert!(r.asks("covered").is_empty());
        r.outside(DOC);
        let told: Vec<Value> = r.asks("covered").iter().map(|c| c["mid"].clone()).collect();
        assert_eq!(told, ["m-2"], "only the one that brought it back");
        assert_eq!(r.docs.skip(&r.at, "s-1", "m-2"), json!({"ok": true}));
        assert!(r.asks("covered").is_empty());
        r.outside(&DOC.replace("last", "x"));
        assert!(r.asks("covered").is_empty() && r.docs.shared.asked(&r.at.real) == (0, 0));
    }

    /// A command may put an old one back too; when a person does, they know.
    #[test]
    fn a_command_that_goes_back_covers_too() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let old = rapp_docs::rev(DOC.as_bytes());
        assert_eq!(r.docs.restore(&r.at, "m-2", &old, &phone())["ok"], true);
        assert!(r.asks("covered").is_empty());
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let agent = Who { name: Some("claude".into()), how: How::Cli, cli: true, term: None, from: None };
        assert_eq!(r.docs.restore(&r.at, "m-2", &old, &agent)["ok"], true);
        assert_eq!((r.asks("covered").len(), r.rows().pop().unwrap().how), (1, How::Restore));
    }

    /// Another paragraph says what this one said: that is not this one come back.
    #[test]
    fn another_one_with_the_old_words_is_not_it() {
        let doc = DOC.replace("second", "first words here");
        let r = rig(&doc);
        assert_eq!(r.put("m-1", &doc, "first words here", "Monday")["ok"], true, "the first of the two");
        let mine = r.text();
        assert_eq!(mine.matches("first words here").count(), 1);
        r.outside(&mine.replace("Monday", "Tuesday"));
        assert!(r.asks("covered").is_empty());
        r.outside(&mine);
        r.outside(&doc);
        assert_eq!(r.asks("covered").len(), 1, "and now it did");
    }

    /// Changed twice, and a program has it from before the first time.
    #[test]
    fn two_changes_and_a_copy_from_before_both() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        r.put("m-2", &r.text(), "mine", "mine again");
        r.outside(&DOC.replace("last", "LAST"));
        let c = r.asks("covered");
        assert_eq!((c.len(), &c[0]["mid"], &c[0]["old"], &c[0]["new"]), (1, &json!("m-2"), &json!("first words here"), &json!("mine again")), "{c:?}");
        // So it can be brought back as it is told.
        assert_eq!(r.docs.put(&r.at, "m-3", "", &change("first words here", "mine again"), Some("m-2"), &phone())["ok"], true);
        assert!(r.asks("covered").is_empty());
        // The one between is what it had.
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let first = r.text();
        r.put("m-2", &first, "mine", "mine again");
        r.outside(&first);
        assert_eq!((r.asks("covered").len(), &r.asks("covered")[0]["old"]), (1, &json!("mine")));
    }

    #[test]
    fn what_was_made_shorter_or_taken_out_is_missed_too() {
        for new in ["first", "", "first words here, and more"] {
            let r = rig(DOC);
            r.put("m-1", DOC, "first words here", new);
            r.outside(DOC);
            assert_eq!(r.asks("covered").len(), 1, "{new:?}");
            // Whoever covered it puts it back.
            r.outside(&DOC.replace("first words here", if new.is_empty() { "third" } else { new }));
            assert!(r.asks("covered").is_empty(), "{new:?}");
        }
    }

    #[test]
    fn too_much_is_refused() {
        let r = rig(DOC);
        let bad = err("bad_args");
        assert_eq!(r.put("m-1", DOC, "first words here", &"x".repeat(MOST)), bad);
        assert_eq!(r.put("m-1", DOC, " \n", "x"), bad);
        for mid in ["", "a/b", "../x", ".x", "a b", &"x".repeat(101)] {
            assert_eq!(r.put(mid, DOC, "first words here", "x"), bad, "{mid:?}");
        }
        assert_eq!(r.text(), DOC);
        assert_eq!(r.put("m-1", DOC, "first words here", &"x".repeat(MOST - 16))["ok"], true);
    }

    #[test]
    fn why_not_is_said() {
        let r = rig("<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n");
        assert_eq!(r.put("m", "", "x", "z"), json!({"ok": false, "error": "unwritable", "why": "git"}));
        let r = rig(DOC);
        r.docs.shared.write.send_replace(false);
        assert_eq!(r.put("m", DOC, "second", "z"), err("write_off"));
        r.docs.shared.write.send_replace(true);
        let git = r.at.real.with_file_name(".git");
        fs::create_dir(&git).unwrap();
        fs::write(git.join("MERGE_HEAD"), "").unwrap();
        assert_eq!(r.put("m", DOC, "second", "z"), err("busy"));
        fs::remove_dir_all(git).unwrap();
        assert_eq!(r.put("m", DOC, "second", "z")["ok"], true, "that was no answer to keep");
    }

    /// The person went on from their own words before they were heard of here: that is one thing to choose, not two.
    #[test]
    fn a_change_of_words_that_wait_for_a_choice() {
        let r = rig(DOC);
        r.outside(DOC);
        r.outside(&DOC.replace("first words here", "theirs"));
        assert_eq!(r.put("m-1", DOC, "first words here", "mine")["error"], "conflict");
        let first = r.asks("conflicts")[0].clone();
        let a = r.put("m-2", DOC, "mine", "mine, and more");
        assert_eq!((&a["error"], &a["conflict"]), (&json!("conflict"), &first["id"]), "{a}");
        let c = r.asks("conflicts");
        assert_eq!((c.len(), &c[0]["mine"], &c[0]["now"], &c[0]["was"]), (1, &json!("mine, and more"), &json!("theirs"), &json!("first words here")), "{c:?}");
        // What was written first is not thrown away.
        let kept = fs::read_to_string(r.docs.shared.store.folder(&r.at.real).join("conflicts").join(format!("{}.json", first["id"].as_str().unwrap()))).unwrap();
        assert!(kept.contains("\"mine\""), "{kept}");
        assert_eq!(r.pick("m-3", &first["id"], "mine")["ok"], true);
        assert_eq!(r.text(), DOC.replace("first words here", "mine, and more"));
    }

    /// The same when theirs was chosen already.
    #[test]
    fn a_change_of_words_that_were_let_go() {
        let r = rig(DOC);
        r.outside(DOC);
        r.outside(&DOC.replace("first words here", "theirs"));
        r.put("m-1", DOC, "first words here", "mine");
        let id = r.asks("conflicts")[0]["id"].clone();
        r.pick("m-2", &id, "now");
        assert_eq!(r.put("m-3", DOC, "mine", "mine, and more")["error"], "conflict");
        let c = r.asks("conflicts");
        assert_eq!((c.len(), &c[0]["now"]), (1, &json!("theirs")), "{c:?}");
    }

    /// The phone had it from a version nobody kept.
    #[test]
    fn what_is_there_now_is_told_without_the_version() {
        let r = rig(DOC);
        r.outside(DOC);
        r.outside(&DOC.replace("first words here", "theirs"));
        assert_eq!(r.put("m-1", "never seen", "first words here", "mine")["error"], "conflict");
        assert_eq!(r.asks("conflicts")[0]["now"], "theirs");
    }

    /// Two that say the same under one heading: when the one that was meant is another by now, the other is left alone.
    #[test]
    fn the_other_one_that_says_the_same_is_left_alone() {
        let two = "# T\n\n## One\n\nto be said\n\nsecond\n\nto be said\n\nthird\n";
        let r = rig(two);
        r.outside(two);
        let theirs = two.replacen("to be said", "said by them", 1);
        r.outside(&theirs);
        assert_eq!(r.put("m-1", two, "to be said", "mine")["error"], "conflict");
        assert_eq!((r.text(), &r.asks("conflicts")[0]["now"]), (theirs, &json!("said by them")));
        // With both of them there it is the one that was meant.
        r.outside(two);
        assert_eq!(r.put("m-2", two, "to be said", "mine")["ok"], true);
        assert_eq!(r.text(), two.replacen("to be said", "mine", 1));
    }

    fn at_place(old: &str, new: &str, before: &str, after: &str) -> DocEdit {
        DocEdit { heading: "One".into(), old: old.into(), new: new.into(), before: before.into(), after: after.into() }
    }

    /// Without the version it was made on nobody knows that there were two of them.
    #[test]
    fn without_its_version_the_other_one_is_left_alone() {
        let two = "# T\n\n## One\n\nto be said\n\nsecond\n\nto be said\n\nthird\n";
        let theirs = two.replacen("to be said", "said by them", 1);
        let r = rig(&theirs);
        r.outside(&theirs);
        let e = at_place("to be said", "mine", "# T\n\n## One\n\n", "\n\nsecond\n\nto be said\n\nthird\n");
        let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(two.as_bytes()), &e, None, &phone());
        assert_eq!((&a["error"], r.text()), (&json!("conflict"), theirs), "{a}");
    }

    /// Another paragraph says what the person wrote in a conflict: that one has nothing to do with it.
    #[test]
    fn a_paragraph_that_says_the_same_is_another_conflict() {
        let was = "# T\n\n## One\n\nnot begun\n\nsecond\n\ndone\n\nlast\n";
        let r = rig(was);
        r.outside(was);
        r.outside(&was.replace("not begun", "theirs, the first").replace("done", "theirs, the other"));
        let base = rapp_docs::rev(was.as_bytes());
        let first = at_place("not begun", "done", "# T\n\n## One\n\n", "\n\nsecond\n\ndone\n\nlast\n");
        assert_eq!(r.docs.put(&r.at, "m-1", &base, &first, None, &phone())["error"], "conflict");
        let other = at_place("done", "done, and seen", "# T\n\n## One\n\nnot begun\n\nsecond\n\n", "\n\nlast\n");
        assert_eq!(r.docs.put(&r.at, "m-2", &base, &other, None, &phone())["error"], "conflict");
        let c: Vec<Value> = r.asks("conflicts").iter().map(|c| json!([c["was"], c["mine"], c["now"]])).collect();
        assert_eq!(c, [json!(["not begun", "done", "theirs, the first"]), json!(["done", "done, and seen", "theirs, the other"])]);
    }

    /// What was chosen is in the document: a later change of it has nothing to do with what was there before.
    #[test]
    fn a_choice_that_was_written_is_no_old_conflict() {
        let r = rig(DOC);
        let id = r.clash();
        r.pick("m-2", &id, "mine");
        let base = r.text();
        assert!(base.contains("mine"));
        r.outside(&base.replace("mine", "another by them\n\nfirst words here and there"));
        assert_eq!(r.put("m-3", &base, "mine", "mine, and more")["error"], "conflict");
        let c = r.asks("conflicts");
        assert_eq!((c.len(), &c[0]["was"]), (1, &json!("mine")), "{c:?}");
    }

    /// The phone went on from its own words, on the version from before them.
    #[test]
    fn what_became_of_the_persons_own_words_is_told() {
        let r = rig(DOC);
        r.outside(DOC);
        assert_eq!(r.put("m-1", DOC, "first words here", "mine")["ok"], true);
        r.outside(&DOC.replace("first words here", "theirs"));
        assert_eq!(r.put("m-2", DOC, "mine", "mine, and more")["error"], "conflict");
        assert_eq!(r.asks("conflicts")[0]["now"], "theirs");
    }

    /// The service ended between the copy and the answer.
    #[test]
    fn a_change_that_was_taken_into_a_conflict_is_taken_once() {
        let r = rig(DOC);
        let id = r.clash();
        assert_eq!(r.put("m-2", DOC, "mine", "mine, and more")["conflict"], id);
        fs::remove_file(r.docs.shared.store.folder(&r.at.real).join("done.ndjson")).unwrap();
        let docs = Docs::new(&r.home);
        ready(&docs);
        let a = docs.put(&r.at, "m-2", &rapp_docs::rev(DOC.as_bytes()), &change("mine", "mine, and more"), None, &phone());
        assert_eq!((&a["conflict"], r.asks("conflicts").len()), (&id, 1), "{a}");
    }

    /// A version from the middle of a merge, or that is no text, would leave a document nobody can change here.
    #[test]
    fn a_version_that_may_not_be_written_does_not_come_back() {
        let r = rig(DOC);
        r.outside(DOC);
        let git = "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
        r.outside(git);
        r.outside(DOC);
        let a = r.docs.restore(&r.at, "m-1", &rapp_docs::rev(git.as_bytes()), &phone());
        assert_eq!((a, r.text().as_str()), (json!({"ok": false, "error": "unwritable", "why": "git_version"}), DOC));
    }

    #[test]
    fn what_is_read_only_is_not_written() {
        let r = rig(DOC);
        let was = fs::metadata(&r.at.real).unwrap().permissions();
        let mut no = was.clone();
        no.set_readonly(true);
        fs::set_permissions(&r.at.real, no.clone()).unwrap();
        assert_eq!(r.docs.shared.why(&r.at.real), Some("readonly"));
        assert_eq!(r.put("m", DOC, "second", "z"), json!({"ok": false, "error": "unwritable", "why": "readonly"}));
        assert_eq!((r.text(), fs::metadata(&r.at.real).unwrap().permissions()), (DOC.to_string(), no));
        fs::set_permissions(&r.at.real, was).unwrap();
        assert_eq!(r.put("m", DOC, "second", "z")["ok"], true, "that was no answer to keep");
    }

    /// The notes on a paragraph stay with their words.
    #[test]
    fn marks_stay_with_their_words() {
        let was = DOC.replace("first words here", "first {==words==}{>>why<<} here");
        let r = rig(&was);
        assert_eq!(r.put("m-1", &was, "first words here", "now these words here")["ok"], true);
        assert_eq!(r.text(), DOC.replace("first words here", "now these {==words==}{>>why<<} here"));
        // As a program had it before: the marks do not hide that.
        r.outside(&was);
        assert_eq!(r.asks("covered").len(), 1);
    }

    #[test]
    fn many_do_not_burst_the_line() {
        let r = rig(DOC);
        r.outside(DOC);
        r.outside(&DOC.replace("first words here", "theirs"));
        for i in 0..40 {
            assert_eq!(r.put(&format!("m-{i}"), DOC, "first words here", &format!("{i} {}", "x".repeat(30_000)))["error"], "conflict");
        }
        let a = r.docs.asks(&r.at);
        assert!(serde_json::to_vec(&a).unwrap().len() < FILES_LINE);
        assert_eq!(a["more_than"], true);
        let c = a["conflicts"].as_array().unwrap();
        assert!(c.len() > 20 && c.last().unwrap()["mine"].as_str().unwrap().starts_with("39 "), "the newest are there: {}", c.len());
    }

    // ---- step 3: the whole document from a command (spec §5.3) ----

    /// A paragraph of two sentences.
    const TWO: &str = "# T\n\nintro\n\n## One\n\nFirst words here. Second words here.\n\nsecond\n\n## Two\n\nlast\n";

    fn agent() -> Who {
        Who { name: Some("claude".into()), how: How::Cli, cli: true, term: Some("rapp-3".into()), from: None }
    }

    impl Rig {
        /// Hands `mine` over in pieces, as the command does, and puts it on `base` (its text).
        fn whole(&self, mid: &str, base: &str, mine: &str, exact: bool) -> Value {
            self.whole_rev(mid, &rapp_docs::rev(base.as_bytes()), mine, exact)
        }

        fn whole_rev(&self, mid: &str, base: &str, mine: &str, exact: bool) -> Value {
            let up = format!("u-{mid}");
            let mut at = 0;
            while at < mine.len() {
                let mut end = (at + 1000).min(mine.len());
                while !mine.is_char_boundary(end) {
                    end += 1;
                }
                assert_eq!(self.docs.shared.up_piece(&up, at as u64, &mine[at..end])["ok"], true);
                at = end;
            }
            let w = DocWhole { up, size: mine.len() as u64, rev: rapp_docs::rev(mine.as_bytes()) };
            self.docs.put_whole(&self.at, mid, base, &w, exact, &agent())
        }
    }

    #[test]
    fn a_whole_document_on_what_is_there() {
        let r = rig(DOC);
        let mine = DOC.replace("last", "the last one");
        let a = r.whole("cli-1", DOC, &mine, false);
        assert_eq!(a, json!({"ok": true, "n": 2, "rev": rapp_docs::rev(mine.as_bytes()), "merged": false}));
        assert_eq!(r.text(), mine);
        let last = r.rows().pop().unwrap();
        assert_eq!((last.how, last.by.as_deref(), last.mid.as_deref(), last.term.as_deref()), (How::Cli, Some("claude"), Some("cli-1"), Some("rapp-3")));
        // Asked again: written once.
        for _ in 0..5 {
            assert_eq!(r.whole("cli-1", DOC, &mine, false)["n"], 2);
        }
        assert_eq!(r.rows().len(), 2);
    }

    #[test]
    fn a_whole_document_is_merged_on_what_it_was_made_on() {
        let r = rig(TWO);
        r.outside(TWO);
        // Another sentence of the same paragraph, and another paragraph.
        let now = TWO.replace("Second words here.", "Their second words.").replace("intro", "the intro");
        r.outside(&now);
        let mine = TWO.replace("First words here.", "My first words.").replace("last", "LAST");
        let a = r.whole("cli-1", TWO, &mine, false);
        assert_eq!((&a["ok"], &a["merged"]), (&json!(true), &json!(true)), "{a}");
        assert_eq!(r.text(), TWO.replace("First words here.", "My first words.").replace("Second words here.", "Their second words.").replace("intro", "the intro").replace("last", "LAST"));
    }

    /// Made on a version five back: what came after it is all there (design §4.9 item 10).
    #[test]
    fn five_versions_back() {
        let r = rig(DOC);
        r.outside(DOC);
        let mut now = DOC.to_string();
        for (i, w) in ["intro", "second", "last"].iter().enumerate() {
            now = now.replace(w, &format!("{w} {i}"));
            r.outside(&now);
        }
        now = now.replace("# T", "# T\n\nA new start.");
        r.outside(&now);
        now = format!("{now}\nThe very end.\n");
        r.outside(&now);
        let mine = DOC.replace("first words here", "words of the agent");
        assert_eq!(r.whole("cli-1", DOC, &mine, false)["ok"], true);
        let t = r.text();
        for want in ["intro 0", "second 1", "last 2", "A new start.", "The very end.", "words of the agent"] {
            assert!(t.contains(want), "{want}: {t}");
        }
    }

    /// Both changed the same sentence: not a byte is written, and the command hears what is there.
    #[test]
    fn the_same_sentence_from_a_command_writes_nothing() {
        let r = rig(DOC);
        r.outside(DOC);
        let now = DOC.replace("first words here", "theirs here");
        r.outside(&now);
        let rows = r.rows().len();
        let mine = DOC.replace("first words here", "mine here").replace("last", "LAST");
        let a = r.whole("cli-1", DOC, &mine, false);
        assert_eq!((&a["ok"], &a["error"], &a["rev"]), (&json!(false), &json!("conflict"), &json!(rapp_docs::rev(now.as_bytes()))), "{a}");
        let c = &a["clashes"];
        assert_eq!((c.as_array().unwrap().len(), &c[0]["was"], &c[0]["mine"], &c[0]["now"], &c[0]["heading"]), (1, &json!("first words here"), &json!("mine here"), &json!("theirs here"), &json!("One")), "{a}");
        assert!(a.get("more_than").is_none());
        assert_eq!((r.text(), r.rows().len()), (now, rows));
        // Agents are not a person's business.
        assert!(r.asks("conflicts").is_empty() && !r.docs.shared.store.folder(&r.at.real).join("conflicts").exists());
    }

    #[test]
    fn without_its_version_nothing_is_guessed() {
        let r = rig(DOC);
        let a = r.whole_rev("cli-1", &rapp_docs::rev(b"never kept"), &DOC.replace("last", "x"), false);
        assert_eq!(a, err("no base"));
        let a = r.whole_rev("cli-2", "", &DOC.replace("last", "x"), false);
        assert_eq!(a, err("no base"));
        assert_eq!(r.text(), DOC);
    }

    #[test]
    fn exact_is_not_merged() {
        let r = rig(DOC);
        r.outside(DOC);
        let now = DOC.replace("intro", "the intro");
        r.outside(&now);
        let a = r.whole("cli-1", DOC, &DOC.replace("last", "x"), true);
        assert_eq!(a, json!({"ok": false, "error": "stale", "rev": rapp_docs::rev(now.as_bytes())}));
        assert_eq!(r.text(), now);
        assert_eq!(r.whole("cli-2", &now, &now.replace("last", "x"), true)["ok"], true);
    }

    #[test]
    fn the_same_is_nothing_to_do() {
        let r = rig(DOC);
        r.outside(DOC);
        let a = r.whole("cli-1", DOC, DOC, false);
        assert_eq!(a, json!({"ok": true, "n": 1, "rev": rapp_docs::rev(DOC.as_bytes()), "same": true}));
        assert_eq!(r.rows().len(), 1);
    }

    #[test]
    fn a_whole_document_keeps_the_marks() {
        let was = DOC.replace("first words here", "first {==words==}{>>why<<} here");
        let r = rig(&was);
        r.outside(&was);
        // The agent read it without marks (`--plain`), and lost none of the words.
        let mine = DOC.replace("last", "LAST");
        assert_eq!(r.whole("cli-1", &was, &mine, false)["ok"], true);
        assert_eq!(r.text(), was.replace("last", "LAST"));
    }

    #[test]
    fn pieces_that_are_not_the_whole_are_refused() {
        let r = rig(DOC);
        r.docs.shared.up_piece("u-x", 0, "abc");
        let w = DocWhole { up: "u-x".into(), size: 4, rev: rapp_docs::rev(b"abcd") };
        let a = r.docs.put_whole(&r.at, "cli-1", &rapp_docs::rev(DOC.as_bytes()), &w, false, &agent());
        assert_eq!(a, json!({"ok": false, "error": "bad_args", "why": "pieces"}));
        assert_eq!(r.text(), DOC);
    }

    #[test]
    fn no_conflict_marks_come_in() {
        let r = rig(DOC);
        let mine = format!("{DOC}<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n");
        assert_eq!(r.whole("cli-1", DOC, &mine, false), json!({"ok": false, "error": "unwritable", "why": "git"}));
        assert_eq!(r.text(), DOC);
    }

    #[test]
    fn with_writing_off_not_a_byte() {
        let r = rig(DOC);
        r.docs.shared.write.send_replace(false);
        assert_eq!(r.whole("cli-1", DOC, &DOC.replace("last", "x"), false), err("write_off"));
        assert_eq!((r.text(), r.rows().len()), (DOC.to_string(), 0));
    }

    /// Many clashes, long ones: the answer fits in one line all the same.
    #[test]
    fn many_clashes_fit_in_a_line() {
        let base: String = (0..60).map(|i| format!("Paragraph {i} says this.\n\n")).collect();
        let r = rig(&base);
        r.outside(&base);
        let now: String = (0..60).map(|i| format!("Paragraph {i} says {}.\n\n", "theirs ".repeat(400))).collect();
        r.outside(&now);
        let mine: String = (0..60).map(|i| format!("Paragraph {i} says {}.\n\n", "mine ".repeat(400))).collect();
        let a = r.whole("cli-1", &base, &mine, false);
        assert_eq!(a["error"], "conflict");
        assert!(serde_json::to_vec(&a).unwrap().len() < rapp_net::line::MAX_LINE - 4096, "{}", a.to_string().len());
        let n = a["clashes"].as_array().unwrap().len();
        assert!((1..=20).contains(&n) && a["more_than"] == true, "{n}");
        assert_eq!(r.text(), now);
    }

    /// Somebody wrote another sentence of the paragraph while it was written: that is merged too (spec §5.3, last part).
    #[test]
    fn written_in_between_is_merged_again() {
        let r = rig(TWO);
        r.outside(TWO);
        let theirs = TWO.replace("Second words here.", "Theirs too.");
        let (f, t, mut first) = (r.at.real.clone(), theirs.clone(), true);
        *r.docs.shared.writing.hook.lock().unwrap() = Some(Box::new(move |s| {
            if s == super::super::write::Step::Made && std::mem::take(&mut first) {
                fs::write(&f, &t).unwrap();
            }
            false
        }));
        let mine = TWO.replace("First words here.", "Mine first.");
        assert_eq!(r.whole("cli-1", TWO, &mine, false)["ok"], true);
        assert_eq!(r.text(), TWO.replace("First words here.", "Mine first.").replace("Second words here.", "Theirs too."));
    }


    // ---- step 3: a paragraph or a section from a phone, merged sentence by sentence (spec §6.2, §10) ----

    fn two_change(old: &str, new: &str) -> DocEdit {
        DocEdit { heading: "One".into(), old: old.into(), new: new.into(), before: "## One\n\n".into(), after: "\n\nsecond".into() }
    }

    const PARA: &str = "First words here. Second words here.";

    impl Rig {
        /// The other one changed the second sentence of the paragraph of `TWO` to `theirs`.
        fn theirs_two(&self, theirs: &str) -> String {
            self.outside(TWO);
            let now = TWO.replace("Second words here.", theirs);
            self.outside(&now);
            now
        }

        fn put_two(&self, mid: &str, new: &str, who: &Who) -> Value {
            self.docs.put(&self.at, mid, &rapp_docs::rev(TWO.as_bytes()), &two_change(PARA, new), None, who)
        }
    }

    #[test]
    fn another_sentence_of_the_paragraph_is_merged() {
        let r = rig(TWO);
        let now = r.theirs_two("Their second words.");
        let a = r.put_two("m-1", "My first words. Second words here.", &phone());
        let want = now.replace("First words here.", "My first words.");
        assert_eq!(a, json!({"ok": true, "n": 3, "rev": rapp_docs::rev(want.as_bytes()), "merged": true}));
        assert_eq!(r.text(), want);
        assert!(r.asks("conflicts").is_empty());
        // What the person wrote is looked after as it is in the file.
        r.outside(&now);
        assert_eq!(r.asks("covered").len(), 1, "{:?}", r.asks("covered"));
    }

    /// The same sentence: what else the person changed is written, and that one sentence waits for a choice.
    #[test]
    fn the_same_sentence_keeps_a_copy_and_writes_the_rest() {
        let r = rig(TWO);
        let now = r.theirs_two("Their second words.");
        let a = r.put_two("iphone7-1a-1", "My first words. My second words.", &phone());
        let want = now.replace("First words here.", "My first words.");
        assert_eq!((&a["ok"], &a["error"], &a["n"], &a["rev"]), (&json!(false), &json!("conflict"), &json!(3), &json!(rapp_docs::rev(want.as_bytes()))), "{a}");
        assert_eq!(a["conflicts"], json!([a["conflict"]]));
        assert_eq!(r.text(), want);
        let c = r.asks("conflicts").remove(0);
        assert_eq!((&c["id"], &c["was"], &c["mine"], &c["now"]), (&a["conflict"], &json!("Second words here."), &json!("My second words."), &json!("Their second words.")), "{c}");
        assert_eq!(c["para"], json!({"was": PARA, "mine": "My first words. My second words.", "now": "First words here. Their second words."}));
        assert_eq!((&c["heading"], &c["by"], &c["state"]), (&json!("One"), &json!("iPhone 7"), &json!("open")));
        // Asked again, the same; nothing more is written, and there is one copy.
        for _ in 0..3 {
            assert_eq!(r.put_two("iphone7-1a-1", "My first words. My second words.", &phone()), a);
        }
        assert_eq!((r.asks("conflicts").len(), r.rows().len()), (1, 3));
    }

    /// Chinese, and letters of two bytes: where they differ is never in the middle of one.
    #[test]
    fn what_changed_is_never_cut_in_a_letter() {
        assert_eq!(changed_part("甲乙。丙。", "甲丁。丙。"), Some(("甲乙。丙。".into(), "甲丁。丙。".into())));
        assert_eq!(changed_part("x\n\naé b", "x\n\na© b"), Some(("aé b".into(), "a© b".into())));
        let doc = "# 计划\n\n## 一\n\n先存缓存。再换数据库。\n\n最后\n";
        let r = rig(doc);
        r.outside(doc);
        r.outside(&doc.replace("再换数据库。", "再换两个数据库。"));
        let e = DocEdit { heading: "一".into(), old: "先存缓存。再换数据库。".into(), new: "先冲缓存。再换数据库。".into(), ..Default::default() };
        assert_eq!(r.docs.put(&r.at, "m-1", &rapp_docs::rev(doc.as_bytes()), &e, None, &phone())["ok"], true);
        assert_eq!(r.text(), doc.replace("先存缓存。再换数据库。", "先冲缓存。再换两个数据库。"));
    }

    /// What came together is in the file, and the rest is a copy: dying in between, or the copy not kept, the same change
    /// asked again still ends in the copy (step 3 spec §15).
    #[test]
    fn a_partial_merge_cut_short_keeps_its_copies() {
        for die in [Step::Logged, Step::Answered] {
            let r = rig(TWO);
            let now = r.theirs_two("Their second words.");
            let mut once = true;
            *r.docs.shared.writing.hook.lock().unwrap() = Some(Box::new(move |s| s == die && std::mem::take(&mut once)));
            let a = r.put_two("iphone7-1a-1", "My first words. My second words.", &phone());
            assert_ne!(a["ok"], true, "{die:?}: {a}");
            let a = r.put_two("iphone7-1a-1", "My first words. My second words.", &phone());
            assert_eq!((&a["error"], a["conflicts"].as_array().map(Vec::len)), (&json!("conflict"), Some(1)), "{die:?}: {a}");
            assert_eq!(r.text(), now.replace("First words here.", "My first words."));
            assert_eq!(r.asks("conflicts").len(), 1, "{die:?}");
        }
    }

    /// A program that wrote the person's paragraph back as it was and changed another sentence of it besides changed that
    /// paragraph itself (step 2 §7.5: revised, not overwritten): it is left as it is.
    #[test]
    fn a_paragraph_changed_again_is_not_put_back() {
        let r = rig(TWO);
        assert_eq!(r.put_two("m-1", "My first words. Second words here.", &phone())["ok"], true);
        let program = TWO.replace("Second words here.", "Program second.");
        r.outside(&program);
        assert!(r.asks("covered").is_empty() && r.docs.shared.redos_due().is_empty());
        assert_eq!(r.text(), program);
    }

    /// Kept on another computer now: nothing is put back here.
    #[test]
    fn not_put_back_once_moved() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let to = rapp_net::msg::DocTo { device: "2".into(), name: "x".into(), path: "/y".into(), at: 1 };
        assert_eq!(r.docs.moved(&r.at.real, Some(to))["ok"], true);
        r.outside(DOC);
        assert_eq!(r.docs.redo(&r.at.real, "m-1")["error"], "moved");
        assert_eq!(r.text(), DOC);
    }

    /// A whole document asked again is answered as it was the first time.
    #[test]
    fn a_whole_document_asked_again_is_answered_the_same() {
        let r = rig(TWO);
        let now = r.theirs_two("Their second words.");
        let a = r.whole("w-1", TWO, &TWO.replace("First words here.", "My first words."), false);
        assert_eq!(a["merged"], true, "{a}");
        assert_eq!(r.whole("w-1", TWO, &TWO.replace("First words here.", "My first words."), false), a);
        assert_eq!(r.text(), now.replace("First words here.", "My first words."));
    }

    #[test]
    fn a_sentence_is_chosen_four_ways() {
        for (take, want) in [
            ("mine", "My first words. My second words."),
            ("now", "My first words. Their second words."),
            ("both", "My first words. Their second words. My second words."),
            ("file", "My first words. Their second words."),
        ] {
            let r = rig(TWO);
            r.theirs_two("Their second words.");
            let id = r.put_two("m-1", "My first words. My second words.", &phone())["conflict"].clone();
            let a = r.pick("p-1", &id, take);
            assert_eq!(a["ok"], true, "{take}: {a}");
            assert_eq!(r.text(), TWO.replace(PARA, want), "{take}");
            assert!(r.asks("conflicts").is_empty(), "{take}");
            if take == "file" {
                let beside: Vec<_> = fs::read_dir(r.at.real.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| *p != r.at.real).collect();
                assert_eq!(fs::read_to_string(&beside[0]).unwrap(), TWO.replace(PARA, "My first words. My second words."));
            }
        }
    }

    /// Two kept in Chinese are put together with no space.
    #[test]
    fn both_sentences_in_chinese() {
        let doc = "# 计划\n\n## 一\n\n先换缓存。再换数据库。\n\n最后\n";
        let r = rig(doc);
        r.outside(doc);
        r.outside(&doc.replace("再换数据库。", "再换两个数据库。"));
        let e = DocEdit { heading: "一".into(), old: "先换缓存。再换数据库。".into(), new: "先换缓存。下周再换数据库。".into(), before: String::new(), after: String::new() };
        let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(doc.as_bytes()), &e, None, &phone());
        assert_eq!(a["error"], "conflict", "{a}");
        assert_eq!(r.pick("p-1", &a["conflict"], "both")["ok"], true);
        assert_eq!(r.text(), doc.replace("再换数据库。", "再换两个数据库。下周再换数据库。"));
    }

    #[test]
    fn two_clashes_are_two_copies() {
        let doc = "# T\n\n## One\n\nA one. B one. C one.\n\nend\n";
        let r = rig(doc);
        r.outside(doc);
        r.outside(&doc.replace("A one.", "A theirs.").replace("C one.", "C theirs."));
        let e = DocEdit { heading: "One".into(), old: "A one. B one. C one.".into(), new: "A mine. B mine. C mine.".into(), ..Default::default() };
        let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(doc.as_bytes()), &e, None, &phone());
        assert_eq!(a["conflicts"].as_array().map(Vec::len), Some(2), "{a}");
        assert_eq!(a["conflict"], a["conflicts"][0]);
        assert_eq!(r.text(), doc.replace("A one. B one. C one.", "A theirs. B mine. C theirs."));
        let c = r.asks("conflicts");
        let both: Vec<Value> = c.iter().map(|c| json!([c["mine"], c["now"]])).collect();
        assert_eq!(both, [json!(["A mine.", "A theirs."]), json!(["C mine.", "C theirs."])]);
        assert_eq!(r.pick("p-1", &a["conflicts"][1], "mine")["ok"], true);
        assert_eq!(r.pick("p-2", &a["conflicts"][0], "mine")["ok"], true);
        assert_eq!(r.text(), doc.replace("A one. B one. C one.", "A mine. B mine. C mine."));
    }

    /// A section: a heading and the paragraphs under it.
    #[test]
    fn a_section_from_a_phone() {
        let r = rig(TWO);
        r.outside(TWO);
        let now = TWO.replace("\nsecond\n", "\nsecond, by them\n");
        r.outside(&now);
        let old = format!("## One\n\n{PARA}\n\nsecond");
        let e = DocEdit { heading: "One".into(), old: old.clone(), new: old.replace("First words here.", "Mine first."), ..Default::default() };
        let a = r.docs.put(&r.at, "m-1", &rapp_docs::rev(TWO.as_bytes()), &e, None, &phone());
        assert_eq!(a["ok"], true, "{a}");
        assert_eq!(r.text(), now.replace("First words here.", "Mine first."));
    }

    /// `rapp doc edit`: merged as well, but a clash writes nothing, as in step 2.
    #[test]
    fn a_command_edit_is_merged_or_not_written() {
        let r = rig(TWO);
        let now = r.theirs_two("Their second words.");
        let a = r.put_two("cli-1", "My first words. Second words here.", &agent());
        assert_eq!(a["ok"], true, "{a}");
        let want = now.replace("First words here.", "My first words.");
        assert_eq!(r.text(), want);
        let a = r.docs.put(&r.at, "cli-2", &rapp_docs::rev(TWO.as_bytes()), &two_change(PARA, "First words here. My second."), None, &agent());
        assert_eq!((&a["ok"], &a["error"]), (&json!(false), &json!("conflict")), "{a}");
        assert!(a["now"].as_str().unwrap().contains("Their second words."), "{a}");
        assert_eq!(r.text(), want);
        assert!(r.asks("conflicts").is_empty());
    }

    /// A phone of step 2 knows no `para`: it chooses by `mine` and `now`, and that is right all the same.
    #[test]
    fn a_sentence_copy_without_para() {
        let r = rig(TWO);
        r.theirs_two("Their second words.");
        let id = r.put_two("m-1", "My first words. My second words.", &phone())["conflict"].clone();
        let file = r.docs.shared.store.folder(&r.at.real).join("conflicts").join(format!("{}.json", id.as_str().unwrap()));
        let mut v: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("para");
        fs::write(&file, v.to_string()).unwrap();
        assert_eq!(r.pick("p-1", &id, "mine")["ok"], true);
        assert_eq!(r.text(), TWO.replace(PARA, "My first words. My second words."));
    }


    // ---- step 3: put back by itself, who wrote what, held on a phone (spec §6.3, §7, §8) ----

    #[test]
    fn overwritten_is_put_back_once() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        let now = DOC.replace("last", "LAST");
        r.outside(&now);
        assert_eq!(r.docs.shared.redos_due(), [(r.at.real.clone(), "m-1".to_string())]);
        let a = r.docs.redo(&r.at.real, "m-1");
        assert_eq!(a["ok"], true, "{a}");
        assert_eq!(r.text(), now.replace("first words here", "mine"));
        let last = r.rows().pop().unwrap();
        assert_eq!((last.how, last.by.as_deref(), last.mid.as_deref()), (How::Merge, Some("rApp"), Some("redo-m-1")));
        assert!(r.asks("covered").is_empty());
        let redone = r.docs.asks(&r.at)["redone"].clone();
        assert_eq!((&redone[0]["mid"], &redone[0]["of"], &redone[0]["new"]), (&json!("redo-m-1"), &json!("m-1"), &json!("mine")), "{redone}");
        // Once only.
        assert_eq!(r.docs.redo(&r.at.real, "m-1")["ok"], false);
        // Overwritten again: told, and not put back.
        r.outside(&now);
        assert_eq!(r.asks("covered")[0]["mid"], "redo-m-1");
        assert_eq!(r.docs.shared.redos_due().len(), 1, "no other one");
        assert_eq!(r.docs.redo(&r.at.real, "redo-m-1")["ok"], false);
        assert_eq!(r.text(), now);
        // Let go of: not told any more.
        r.docs.skip(&r.at, "s-1", "redo-m-1");
        assert!(r.docs.asks(&r.at).get("redone").is_none());
    }

    #[test]
    fn what_was_put_back_on_purpose_or_with_writing_off_is_not() {
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        assert_eq!(r.docs.restore(&r.at, "m-2", &rapp_docs::rev(DOC.as_bytes()), &agent())["ok"], true);
        assert_eq!(r.asks("covered").len(), 1);
        assert!(r.docs.shared.redos_due().is_empty());
        let r = rig(DOC);
        r.put("m-1", DOC, "first words here", "mine");
        r.docs.shared.write.send_replace(false);
        r.outside(DOC);
        assert_eq!(r.asks("covered").len(), 1);
        assert!(r.docs.shared.redos_due().is_empty());
    }

    #[test]
    fn the_log_says_who_from_where_and_what() {
        let r = rig(DOC);
        r.outside(DOC);
        let mine = DOC.replace("last", "last of all");
        let far = Who { from: Some("MacBook Air".into()), ..agent() };
        let up = "u-x";
        r.docs.shared.up_piece(up, 0, &mine);
        let w = DocWhole { up: up.into(), size: mine.len() as u64, rev: rapp_docs::rev(mine.as_bytes()) };
        assert_eq!(r.docs.put_whole(&r.at, "cli-1", &rapp_docs::rev(DOC.as_bytes()), &w, false, &far)["ok"], true);
        let log = r.docs.log(&r.at, 3);
        let row = &log["rows"][0];
        assert_eq!((&row["by"], &row["term"], &row["from"], &row["how"]), (&json!("claude"), &json!("rapp-3"), &json!("MacBook Air"), &json!("cli")), "{row}");
        assert_eq!(row["parts"], json!([{"heading": "Two", "do": "changed"}]));
        // The first has none before it; a phone's has no term nor from.
        assert!(log["rows"][1].get("parts").is_none() && log["rows"][1].get("term").is_none(), "{log}");
        r.put("m-1", &mine, "first words here", "first words here, and more");
        let row = r.docs.log(&r.at, 3)["rows"][0].clone();
        assert!(row.get("term").is_none() && row.get("from").is_none(), "{row}");
        assert_eq!(row["parts"], json!([{"heading": "One", "do": "changed"}]));
        // Asked as in step 2: the rows of step 2, and nothing more.
        let old = r.docs.log(&r.at, 0);
        for row in old["rows"].as_array().unwrap() {
            let keys: Vec<&String> = row.as_object().unwrap().keys().collect();
            assert_eq!(keys, ["at", "by", "bytes", "how", "n", "rev"], "{row}");
        }
    }

    /// A command waits while a person changes that part on a phone; another part it does not wait for.
    #[test]
    fn a_command_waits_for_what_is_held() {
        let r = rig(DOC);
        r.outside(DOC);
        *r.docs.shared.holds.wait.lock().unwrap() = Some(std::time::Duration::from_millis(300));
        r.docs.shared.hold_part(&r.at.real, "iPhone 7", &DocPart { heading: "One".into(), old: "first words here".into() }, false);
        let a = r.whole("cli-1", DOC, &DOC.replace("last", "LAST"), false);
        assert!(a["ok"] == true && a.get("waited").is_none(), "{a}");
        let now = r.text();
        let a = r.whole("cli-2", &now, &now.replace("first words here", "agent words"), false);
        assert!(a["ok"] == true && a["waited"].as_u64().unwrap() >= 300, "{a}");
        // `rapp doc edit` too; a phone does not wait.
        let e = change("agent words", "agent words, again");
        let a = r.docs.put(&r.at, "cli-3", "", &e, None, &agent());
        assert!(a.get("waited").is_none(), "nothing held there now: {a}");
        r.docs.shared.hold_part(&r.at.real, "iPhone 7", &DocPart { heading: "One".into(), old: "agent words, again".into() }, false);
        let a = r.docs.put(&r.at, "cli-4", "", &change("agent words, again", "x"), None, &agent());
        assert!(a["waited"].as_u64().unwrap() >= 300, "{a}");
        let a = r.put("m-1", &r.text(), "x", "y");
        assert!(a.get("waited").is_none(), "{a}");
    }

}
