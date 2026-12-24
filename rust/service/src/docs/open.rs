//! The documents that programs on this computer keep open (step 2 spec §5.3, `rapp doc open`), in `docs/open.json`: they are
//! looked at as long as the component runs, whether anybody watches or not, and the user's other devices reach them after
//! the terminal that opened them has ended.

use super::watch::{Shared, MAX_BYTES};
use super::Docs;
use crate::res::local::{fit, now_ms, user_home};
use rapp_net::line::{err, ok};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The most of them; those that devices watch are counted by themselves.
const MOST: usize = 32;

/// One of them.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(super) struct Open {
    /// Links followed.
    pub path: PathBuf,
    /// When it was opened (Unix milliseconds), and by which session: its id and its name then.
    pub at: u64,
    pub term: String,
    pub title: String,
    /// The computer it was kept on before this one took it (step 3 spec §11.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<rapp_net::msg::DocFrom>,
}

#[derive(Serialize, Deserialize)]
struct List {
    version: u32,
    docs: Vec<Open>,
}

/// None until they were read from the disk.
#[derive(Default)]
pub(super) struct Opened(Mutex<Option<Vec<Open>>>);

impl Shared {
    /// What `f` makes of the list; it is written if `f` says so. Blocks the first time, and when it is written.
    fn on_list<T>(&self, f: impl FnOnce(&mut Vec<Open>) -> (T, bool)) -> std::io::Result<T> {
        let mut list = self.opened.0.lock().unwrap();
        let at = self.store.dir().join("open.json");
        let docs = list.get_or_insert_with(|| match std::fs::read(&at) {
            Err(_) => vec![],
            Ok(b) => serde_json::from_slice::<List>(&b).map(|l| l.docs).unwrap_or_else(|_| {
                // It makes no sense: kept beside the next one.
                let _ = std::fs::rename(&at, at.with_file_name("open.json.bad"));
                vec![]
            }),
        });
        let mut next = docs.clone();
        let (said, changed) = f(&mut next);
        if changed {
            self.store.save(&at, &serde_json::to_vec(&List { version: 1, docs: next.clone() })?, false)?;
            *docs = next;
        }
        Ok(said)
    }

    /// Keeps `new` open, in the place of the same one; false when there are too many, or it could not be kept.
    pub(super) fn keep_open(&self, new: Open) -> bool {
        let done = self.on_list(|l| {
            l.retain(|o| o.path != new.path);
            let fits = l.len() < MOST;
            if fits {
                l.push(new);
            }
            (fits, fits)
        });
        if done.as_ref().is_ok_and(|d| *d) {
            self.changed_list();
        }
        done.unwrap_or(false)
    }

    /// Those that are kept open, in the order they were opened.
    pub fn opened(&self) -> Vec<Open> {
        self.on_list(|l| (l.clone(), false)).unwrap_or_default()
    }

    /// Whether the document at `real` is one of them.
    pub fn is_open(&self, real: &Path) -> bool {
        self.on_list(|l| (l.iter().any(|o| o.path == real), false)).unwrap_or_default()
    }

    /// The document `path` names, links followed, if it is one of them and may still be read.
    pub fn open_at(&self, path: &Path) -> Option<PathBuf> {
        let real = std::fs::canonicalize(path).ok().filter(|p| self.is_open(p))?;
        fit(&real, &user_home().ok()?, &self.data()).ok().map(|(p, _)| p)
    }
}

impl Docs {
    /// `doc_open`: keeps the document at `path` open, for session `term` (named `title`). Blocks, as the others here.
    pub(super) fn open_doc(&self, path: &Path, term: &str, title: &str) -> Value {
        let s = &self.shared;
        let found = user_home().and_then(|home| fit(path, &home, &s.data()));
        let (real, size) = match found {
            Ok(f) => f,
            Err(why) => return err(why),
        };
        if size > MAX_BYTES {
            return err("too big");
        }
        match std::fs::read(&real) {
            Ok(b) if std::str::from_utf8(&b).is_err() || b.contains(&0) => return err("not text"),
            Ok(_) => {}
            Err(_) => return err("no file"),
        }
        let new = Open { path: real.clone(), at: now_ms(), term: term.into(), title: title.into(), from: None };
        let done = s.on_list(|l| {
            l.retain(|o| o.path != real);
            let fits = l.len() < MOST;
            if fits {
                l.push(new);
            }
            (fits, fits)
        });
        match done {
            Ok(true) => {
                s.changed_list();
                ok(json!({"path": real}))
            }
            Ok(false) => err("too many"),
            Err(_) => err("full"),
        }
    }

    /// `doc_close`: it need not be looked at any more. The file may be gone.
    pub(super) fn close_doc(&self, path: &Path) -> Value {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        let done = self.shared.on_list(|l| {
            let had = l.len();
            l.retain(|o| o.path != real);
            (l.len() < had, l.len() < had)
        });
        match done {
            Ok(true) => {
                self.shared.changed_list();
                ok(json!({}))
            }
            Ok(false) => err("not open"),
            Err(_) => err("full"),
        }
    }

    /// `doc_list`: `at` is when its last version came, or when it was opened if there is none.
    pub(super) fn list_docs(&self) -> Value {
        let s = &self.shared;
        let row = |o: &Open| {
            let last = s.store.rows(&o.path, now_ms()).pop();
            let (at, n, rev) = last.map_or((o.at, 0, String::new()), |r| (r.at, r.n, r.rev));
            json!({"path": o.path, "term": o.term, "title": o.title, "at": at, "n": n, "rev": rev})
        };
        ok(json!({"docs": s.opened().iter().map(row).collect::<Vec<_>>()}))
    }
}
