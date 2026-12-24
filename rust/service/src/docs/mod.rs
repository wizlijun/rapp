//! 「实时文档」 (live documents spec 2026-12-21): the documents that are open on phones are looked at here, each version is
//! kept, and the phones are told that there is a new one. Since step 2 the user's devices and this computer's own programs
//! may also ask for its versions and notes, and change it if the component's setting lets them; nothing else writes one.

pub mod component;
mod hold;
mod home;
mod notes;
mod open;
mod place;
mod put;
mod redo;
mod seen;
pub mod serve;
mod store;
mod swap;
mod up;
pub mod watch;
mod write;

use crate::state::State;
use rapp_docs::log::How;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The component's id.
pub const ID: &str = "docs";
/// The component's setting does not let anybody write.
pub const WRITE_OFF: &str = "write_off";
/// How long a request waits for a component that was switched on, or set up anew, just now.
const START_WAIT: Duration = Duration::from_secs(2);

/// What the component and the requests share.
pub struct Docs {
    shared: Arc<watch::Shared>,
    /// The sessions of the documents watched (`serve`).
    sessions: serve::Sessions,
}

/// Who asks for a change.
#[derive(Clone)]
pub struct Who {
    /// The `by` of the version it makes: the device, or the AI tool.
    pub name: Option<String>,
    pub how: How,
    /// A program on this computer asked, not a person.
    pub cli: bool,
    /// The terminal it came from, by its name, when a program there asked and that is known (step 3 spec §8.1).
    pub term: Option<String>,
    /// The device it came from when that is another computer: the name this one knows it by, from the connection.
    pub from: Option<String>,
}

/// A document that may be asked about: whoever asks was let to it.
#[derive(Clone)]
pub struct At {
    /// Links followed.
    pub real: PathBuf,
    /// The session it is of; empty for a program on this computer.
    pub term: String,
    /// It is one of those kept open.
    pub open: bool,
}

/// The terminal an address names for a document that is kept open with none.
const NO_TERM: &str = "term:pty:none";

/// The folders this computer's terminals know of: where each works, and what each handed over.
async fn near(state: &Arc<State>) -> Vec<PathBuf> {
    let list = crate::term::local(state, &json!({"op": "list"}), Duration::from_secs(5)).await;
    let mut out = vec![];
    for t in list["terms"].as_array().into_iter().flatten() {
        if let Some(cwd) = t["cwd"].as_str().filter(|c| !c.is_empty()) {
            out.push(PathBuf::from(cwd));
        }
        if let Some(id) = t["id"].as_str() {
            out.extend(state.res.list(id).into_iter().map(|g| g.path));
        }
    }
    out
}

/// The mid of a write, by which it is answered again (step 3 spec §11.5).
fn mid_of(op: &Op) -> Option<&str> {
    match op {
        Op::DocPut { mid, .. } | Op::DocNote { mid, .. } | Op::DocPick { mid, .. } | Op::DocRestore { mid, .. } | Op::DocSkip { mid, .. } => Some(mid),
        _ => None,
    }
}

/// Whether `op` may change something.
fn writes(op: &Op) -> bool {
    matches!(op, Op::DocPut { .. } | Op::DocNote { .. } | Op::DocPick { .. } | Op::DocRestore { .. } | Op::DocSkip { .. } | Op::DocUp { .. })
}

impl Docs {
    /// `home` is the device's `local/`. Touches nothing on the disk.
    pub fn new(home: &Path) -> Docs {
        Docs { shared: Arc::new(watch::Shared::new(home)), sessions: Default::default() }
    }

    /// Whether documents may be written, as the component is set up now.
    pub fn may_write(&self) -> bool {
        *self.shared.write.borrow()
    }

    fn set_write(&self, on: bool) {
        if self.shared.write.send_replace(on) != on {
            self.tell_more();
        }
    }

    /// Something `more` says may have changed: those who watch are told if it did.
    fn tell_more(&self) {
        self.shared.tell_more();
    }

    /// Hands every document that changed to the notes, for as long as it is awaited; first they go on with what is left.
    async fn tell_notes(&self, state: &Arc<State>) -> std::convert::Infallible {
        // What was cut off is ended first: until then nothing is written.
        let _ = self.running().wait_for(|r| *r).await;
        notes::start(state).await;
        loop {
            self.shared.touched.told.notified().await;
            for real in std::mem::take(&mut *self.shared.touched.docs.lock().unwrap()) {
                let state = state.clone();
                tokio::spawn(async move { notes::seen(&state, &At { real, term: String::new(), open: false }).await });
            }
        }
    }

    /// Why `op` is not even looked at: the component is off, does not run, or lets nobody write.
    async fn refuses(&self, state: &Arc<State>, op: &Op) -> Option<Value> {
        if !state.components.is_on(ID) {
            return Some(crate::components::off_reply(ID));
        }
        let mut running = self.running();
        if !matches!(tokio::time::timeout(START_WAIT, running.wait_for(|r| *r)).await, Ok(Ok(_))) {
            return Some(err(serve::NOT_READY));
        }
        (writes(op) && !self.may_write()).then(|| err(WRITE_OFF))
    }

    /// The answer to `op` about `at`, whoever asked: another device or a program here. Another device gets `doc_get`
    /// in another way (`serve`).
    pub(crate) async fn ask(&self, state: &Arc<State>, at: &At, op: Op, who: &Who) -> Value {
        if let Some(no) = self.refuses(state, &op).await {
            return no;
        }
        // Kept on another computer now (step 3 spec §11.5): nothing is written here.
        // What it did before is answered as then (by its mid), so that a switch back knows what got in.
        if writes(&op) {
            let (docs, real, mid) = (self.shared.clone(), at.real.clone(), mid_of(&op).map(str::to_owned));
            let moved = move || {
                docs.moved_refusal(&real).map(|no| {
                    // One being done now is answered once it is.
                    let lock = docs.writing.asked(&real);
                    let _done = write::hold(&lock);
                    mid.and_then(|m| docs.store.answered(&real, &m)).unwrap_or(no)
                })
            };
            if let Ok(Some(no)) = tokio::task::spawn_blocking(moved).await {
                return no;
            }
        }
        // Where this computer has a document (§11.2): what its terminals know of comes in too.
        let near = match &op {
            Op::DocFind { .. } => near(state).await,
            _ => vec![],
        };
        let took = matches!(op, Op::DocTake { .. });
        let mut a = match op {
            Op::DocNotes { .. } => notes::read(state, at).await,
            Op::DocNote { mid, act, .. } => notes::act(state, at, &mid, &act, who).await,
            Op::DocGet { rev, .. } => match self.get(at, &rev).await.map(|(rev, b)| (rev, b.len(), String::from_utf8(b))) {
                Ok((rev, size, Ok(text))) => {
                    // Which version it is (step 3 spec §5.1); 0: none kept is that one.
                    let (docs, real, r) = (self.shared.clone(), at.real.clone(), rev.clone());
                    let rows = move || docs.store.rows(&real, crate::res::local::now_ms()).iter().rev().find(|row| row.rev == r).map_or(0, |row| row.n);
                    let n = tokio::task::spawn_blocking(rows).await.unwrap_or(0);
                    ok(json!({"size": size, "rev": rev, "text": text, "n": n}))
                }
                Ok(_) => err("not text"),
                Err(no) => no,
            },
            op => {
                let (docs, at, who) = (state.docs.clone(), at.clone(), who.clone());
                let work = move || match op {
                    Op::DocPut { mid, base, edit: Some(edit), whole: None, redo, .. } => docs.put(&at, &mid, &base, &edit, redo.as_deref(), &who),
                    Op::DocPut { mid, base, edit: None, whole: Some(whole), exact, .. } => docs.put_whole(&at, &mid, &base, &whole, exact, &who),
                    // Neither or both is no request.
                    Op::DocPut { .. } => err("bad_args"),
                    Op::DocUp { up, at: from, text, .. } => docs.shared.up_piece(&up, from, &text),
                    Op::DocHold { part, off, .. } => {
                        if docs.shared.hold_part(&at.real, who.name.as_deref().unwrap_or("?"), &part, off) {
                            docs.tell_more();
                        }
                        ok(json!({}))
                    }
                    Op::DocPick { mid, id, take, .. } => docs.pick(&at, &mid, &id, &take, &who),
                    Op::DocSkip { mid, of, .. } => docs.skip(&at, &mid, &of),
                    Op::DocAsks { .. } => docs.asks(&at),
                    Op::DocRestore { mid, rev, .. } => docs.restore(&at, &mid, &rev, &who),
                    Op::DocLog { v, .. } => docs.log(&at, v),
                    Op::DocList => docs.list_docs(),
                    Op::DocFind { home } => docs.find(&home, near),
                    Op::DocTake { from, .. } => docs.take(&at.real, &from),
                    Op::DocMoved { to, .. } => docs.moved(&at.real, to),
                    _ => err("unknown op"),
                };
                tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| err("failed"))
            }
        };
        if took && a["ok"] == true {
            // How the phones ask for it: with no terminal, as the documents that are kept open.
            let path = a["path"].as_str().unwrap_or_default().to_string();
            a["addr"] = json!(crate::sink::own_id(state).map(|id| rapp_net::res_addr::format(&id, NO_TERM, &path)));
        }
        a
    }

    /// Version `rev` of the document, or what it is now: its `rev` and its bytes.
    async fn get(&self, at: &At, rev: &str) -> Result<(String, Vec<u8>), Value> {
        let (shared, at, rev) = (self.shared.clone(), at.clone(), rev.to_string());
        tokio::task::spawn_blocking(move || shared.text_of(&at, &rev)).await.unwrap_or_else(|_| Err(err("failed")))
    }

    /// What a device that knows step 2 hears of the document at `real` besides its versions (step 2 spec §13.2); one that
    /// knows step 3 (`knows` 3) hears more (step 3 spec §12.2).
    async fn more(self: &Arc<Self>, real: &Path, knows: u64) -> Value {
        let (docs, real) = (self.clone(), real.to_path_buf());
        let work = move || {
            let why = docs.shared.why(&real);
            let (conflicts, covered) = docs.shared.asked(&real);
            let mut v = json!({
                "write": why.is_none(), "why": why, "open": docs.shared.is_open(&real), "note_rev": notes::note_rev(&docs, &real),
                "conflicts": conflicts, "covered": covered,
            });
            if knows >= 3 {
                v["home"] = docs.shared.home_json(&real);
                v["held"] = json!(docs.shared.held(&real));
                v["moved"] = docs.shared.moved_json(&real);
                v["redone"] = json!(docs.shared.redone(&real).len());
                v["merge"] = json!(true);
            }
            v
        };
        tokio::task::spawn_blocking(work).await.unwrap_or(Value::Null)
    }
}
