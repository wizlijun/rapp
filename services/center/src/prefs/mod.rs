//! The settings every app shares: documents by name (`phrases`, `layout`, `stars`, `panes`, …,
//! any name of the right shape), each replaced only from the version the writer last saw, and each
//! device's own usage counts. Kept for good: nothing expires. Its API is `api/prefs.md`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{reply, Body, Ctx};
use crate::web::{bad, is_store, new_store, no_content, not_allowed, not_found, read_object, Refused};
use crate::Log;

mod pieces;
use pieces::Pieces;

/// The names that are not documents: `all` is every document, `usage` each device's counts, and
/// `store` would clash with the key of that name in `all`.
pub const RESERVED: [&str; 3] = ["all", "usage", "store"];
/// The most a document's `data` (or a device's usage) may take, serialized: a limit per request.
/// The number of documents and their total are not limited.
pub const MAX_DATA: usize = 256 * 1024;
/// A body may be this much bigger than its `data` (`at`, `base`, the keys).
const MAX_BODY: usize = MAX_DATA + 4096;
const DEVICE_MAX: usize = 128;

/// The projects' document, and the name apps from before 2026-12 use for it: one document under both
/// (projects spec §4.1). Versions released from 2027-01-08 drop the old name (§5).
const PROJECTS: &str = "projects";
const PROJECTS_BEFORE: &str = "workspace";

/// The documents that are only read by name: the pieces of the Hosts' pictures (host-face spec, `hfb-<sha>-<k>`), 240 KB
/// each. `GET /prefs/v1/all` leaves them out and the watch pushes nothing for them, so an app syncing its settings does not
/// pull every Host's pictures; `GET /prefs/v1/<name>` gives each as any other. Each is a file of its own ([`pieces`]).
pub const BY_NAME_ONLY: &str = "hfb-";

/// Whether document `name` is only read by name ([`BY_NAME_ONLY`]).
pub fn by_name_only(name: &str) -> bool {
    name.starts_with(BY_NAME_ONLY)
}

/// A document name: `[a-z][a-z0-9-]{0,31}`, and not one of [`RESERVED`].
pub fn is_doc_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        && !RESERVED.contains(&s)
}

/// The name a document is kept under.
fn kept_as(name: &str) -> &str {
    if name == PROJECTS_BEFORE { PROJECTS } else { name }
}

/// One document, or one device's usage, as the apps see it. `at` is the writer's, in
/// milliseconds; the service never compares it with its own clock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub at: u64,
    pub data: Value,
}

impl Doc {
    /// What a missing document reads as.
    fn none() -> Doc {
        Doc { at: 0, data: Value::Null }
    }
}

/// Everything `prefs` keeps, as it is saved in `prefs.json`. (Files from before kept a `put_at`
/// with each usage; it is ignored.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    /// The service's identity: 16 lowercase hex characters, made once.
    store: String,
    #[serde(default)]
    docs: BTreeMap<String, Doc>,
    #[serde(default)]
    usage: BTreeMap<String, Doc>,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs::new()
    }
}

impl Prefs {
    pub fn new() -> Prefs {
        Prefs { store: new_store(), docs: BTreeMap::new(), usage: BTreeMap::new() }
    }

    /// Takes `data` when the stored `at` (0 when there is none) is `base`. Err: the stored one,
    /// as it reads.
    pub fn put(&mut self, name: &str, at: u64, base: u64, data: Value) -> Result<(), Doc> {
        let name = kept_as(name);
        let current = self.get(name);
        if current.at != base {
            return Err(current);
        }
        self.docs.insert(name.to_string(), Doc { at, data });
        Ok(())
    }

    /// Replaces `device`'s usage whatever its `at`.
    pub fn put_usage(&mut self, device: &str, at: u64, data: Value) {
        self.usage.insert(device.to_string(), Doc { at, data });
    }

    /// One document; a missing one is `{"at":0,"data":null}`.
    pub fn get(&self, name: &str) -> Doc {
        self.docs.get(kept_as(name)).cloned().unwrap_or_else(Doc::none)
    }

    /// `GET /prefs/v1/all`: the store, each document there is but those read by name only ([`by_name_only`]), and `usage`
    /// when any device has one.
    pub fn all(&self) -> Value {
        let mut all = Map::new();
        all.insert("store".into(), json!(self.store));
        for (name, d) in self.with_before().docs.iter().filter(|(n, _)| !by_name_only(n)) {
            all.insert(name.clone(), json!(d));
        }
        if !self.usage.is_empty() {
            all.insert("usage".into(), json!(self.usage));
        }
        Value::Object(all)
    }

    /// With the projects under their old name too: what is sent and saved.
    fn with_before(&self) -> Prefs {
        let mut p = self.clone();
        if let Some(d) = p.docs.get(PROJECTS).cloned() {
            p.docs.insert(PROJECTS_BEFORE.into(), d);
        }
        p
    }

    /// Takes a saved file: its store must be valid; a document whose name is not one is dropped. Of the
    /// projects' two names the later `at` counts (a version before this one only changed the old one).
    fn from_file(bytes: &[u8]) -> Result<Prefs, String> {
        let mut p = serde_json::from_slice::<Prefs>(bytes).map_err(|_| "parse".to_string())?;
        if !is_store(&p.store) {
            return Err("parse".to_string());
        }
        p.docs.retain(|n, _| is_doc_name(n));
        if let Some(before) = p.docs.remove(PROJECTS_BEFORE) {
            if p.docs.get(PROJECTS).is_none_or(|d| d.at < before.at) {
                p.docs.insert(PROJECTS.into(), before);
            }
        }
        Ok(p)
    }
}

pub(crate) struct PrefsBlock {
    prefs: Mutex<Prefs>,
    /// The documents read by name only. Locked after `prefs` where both are.
    pieces: Mutex<Pieces>,
}

impl PrefsBlock {
    pub(crate) fn new() -> PrefsBlock {
        PrefsBlock { prefs: Mutex::new(Prefs::new()), pieces: Mutex::default() }
    }

    fn lock(&self) -> MutexGuard<'_, Prefs> {
        self.prefs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn pieces(&self) -> MutexGuard<'_, Pieces> {
        self.pieces.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// One piece as it reads. One an old `prefs.json` had that could not be moved out is still in `prefs`.
    fn piece(&self, p: &Prefs, pieces: &Pieces, name: &str) -> Result<Doc, String> {
        Ok(pieces.get(name)?.unwrap_or_else(|| p.get(name)))
    }

    /// Writes one piece, on disk when this comes back. Ok(Err): the stored one, `base` is stale. Err: why it cannot be
    /// read or written; nothing changed.
    fn put_piece(&self, name: &str, at: u64, base: u64, data: Value) -> Result<Result<(), Doc>, String> {
        let mut p = self.lock();
        let mut pieces = self.pieces();
        let current = self.piece(&p, &pieces, name)?;
        if current.at != base {
            return Ok(Err(current));
        }
        pieces.put(name, &Doc { at, data }).map_err(|e| format!("{:?}", e.kind()))?;
        p.docs.remove(name);
        Ok(Ok(()))
    }
}

impl Builtin for PrefsBlock {
    fn name(&self) -> &'static str {
        "prefs"
    }

    fn store(&self) -> Option<String> {
        Some(self.lock().store.clone())
    }

    /// Stays 1: the apps of before only sync when it is 1. `open` says any name is taken, `projects`
    /// that `projects` and `workspace` are one document, `by_name` the start of the names `all` leaves out.
    fn version(&self) -> u32 {
        1
    }

    fn route_extra(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("open".into(), json!(true));
        m.insert("projects".into(), json!(true));
        // The documents `all` leaves out (read by name only): a service that says so has it.
        m.insert("by_name".into(), json!(BY_NAME_ONLY));
        m
    }

    fn disk(&self) -> Disk {
        Disk::FileAndDir("prefs.json", "prefs-pieces")
    }

    fn open(&self, dir: Option<PathBuf>, _log: &Log) {
        *self.pieces() = Pieces::open(dir);
    }

    fn mem_size(&self) -> u64 {
        self.save().map_or(0, |b| b.len() as u64) + self.pieces().mem_size()
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn save(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&self.lock().with_before())
    }

    fn load(&self, bytes: &[u8]) -> Result<(), String> {
        let mut p = Prefs::from_file(bytes)?;
        // A file from before the pieces had files of their own has them in it: each moves to its own file. One that is there already and not older
        // stays as it is (stopped half way the last time); one that cannot be written stays in `docs`.
        let mut pieces = self.pieces();
        let names: Vec<String> = p.docs.keys().filter(|n| by_name_only(n)).cloned().collect();
        for n in names {
            let there = matches!(pieces.get(&n), Ok(Some(d)) if d.at >= p.docs[&n].at);
            if there || pieces.put(&n, &p.docs[&n]).is_ok() {
                p.docs.remove(&n);
            }
        }
        drop(pieces);
        *self.lock() = p;
        Ok(())
    }
}

/// A body's `at`, `base` (when `with_base`, else 0) and `data`.
async fn read_body(req: Request<Incoming>, with_base: bool) -> Result<(u64, u64, Value), Refused> {
    let mut v = read_object(req, MAX_BODY).await?;
    let at = v.get("at").and_then(Value::as_u64).ok_or(Refused::Bad)?;
    let base = if with_base { v.get("base").and_then(Value::as_u64).ok_or(Refused::Bad)? } else { 0 };
    let data = v.remove("data").ok_or(Refused::Bad)?;
    let size = serde_json::to_vec(&data).map_or(usize::MAX, |b| b.len());
    if size > MAX_DATA {
        return Err(Refused::TooLarge);
    }
    Ok((at, base, data))
}

/// 500: a piece's file cannot be read or written.
fn failed(cx: &Ctx, event: &str, error: &str, kind: &str) -> Response<Body> {
    cx.log.emit(event, json!({"block": "prefs", "kind": kind}));
    reply(StatusCode::INTERNAL_SERVER_ERROR, json!({"error": error}))
}

impl PrefsBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        if let Some(device) = path.strip_prefix("usage/") {
            if req.method() != Method::PUT {
                return not_allowed();
            }
            return self.put_usage(cx, device, req).await;
        }
        if path == "all" {
            if req.method() != Method::GET {
                return not_allowed();
            }
            return reply(StatusCode::OK, self.lock().all());
        }
        if !is_doc_name(path) {
            return not_found();
        }
        match *req.method() {
            Method::GET if by_name_only(path) => {
                let doc = self.piece(&self.lock(), &self.pieces(), path);
                match doc {
                    Ok(d) => reply(StatusCode::OK, json!(d)),
                    Err(kind) => failed(cx, "load_failed", "read failed", &kind),
                }
            }
            Method::GET => reply(StatusCode::OK, json!(self.lock().get(path))),
            Method::PUT => self.put_doc(cx, path, req).await,
            _ => not_allowed(),
        }
    }

    async fn put_doc(&self, cx: &Ctx, name: &str, req: Request<Incoming>) -> Response<Body> {
        let (at, base, data) = match read_body(req, true).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        if by_name_only(name) {
            // Read by name only: no app is sent it.
            return match self.put_piece(name, at, base, data) {
                Ok(Ok(())) => {
                    cx.log.emit("prefs", json!({"doc": name}));
                    no_content()
                }
                Ok(Err(current)) => reply(StatusCode::CONFLICT, json!(current)),
                Err(kind) => failed(cx, "save_failed", "save failed", &kind),
            };
        }
        let result = {
            let mut p = self.lock();
            let r = p.put(name, at, base, data);
            if r.is_ok() {
                let doc = p.get(name);
                let push = |n: &str| json!({"what": format!("prefs.{n}"), "doc": doc});
                if kept_as(name) == PROJECTS {
                    cx.publish([push(PROJECTS), push(PROJECTS_BEFORE)]);
                } else {
                    cx.publish([push(name)]);
                }
            }
            r
        };
        match result {
            Ok(()) => {
                cx.mark();
                cx.log.emit("prefs", json!({"doc": name}));
                no_content()
            }
            Err(current) => reply(StatusCode::CONFLICT, json!(current)),
        }
    }

    async fn put_usage(&self, cx: &Ctx, device: &str, req: Request<Incoming>) -> Response<Body> {
        if device.is_empty() || device.contains('/') || device.chars().count() > DEVICE_MAX {
            return bad();
        }
        let (at, _, data) = match read_body(req, false).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        {
            let mut p = self.lock();
            let doc = Doc { at, data: data.clone() };
            p.put_usage(device, at, data);
            cx.publish([json!({"what": "prefs.usage", "device": device, "doc": doc})]);
        }
        cx.mark();
        cx.log.emit("prefs", json!({"doc": "usage"}));
        no_content()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_loaded_are_the_same() {
        let b = PrefsBlock::new();
        {
            let mut p = b.lock();
            p.put("phrases", 3, 0, json!(["a"])).unwrap();
            p.put("panes", 4, 0, json!({"x":1})).unwrap();
            p.put_usage("dev1", 9, json!({"a":{}}));
        }
        let saved = b.save().unwrap();
        let v: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!(v["docs"], json!({"panes":{"at":4,"data":{"x":1}},"phrases":{"at":3,"data":["a"]}}));
        assert_eq!(v["usage"], json!({"dev1":{"at":9,"data":{"a":{}}}}));
        let c = PrefsBlock::new();
        assert_ne!(c.lock().store, b.lock().store);
        assert_eq!(c.load(&saved), Ok(()));
        assert_eq!(*c.lock(), *b.lock());
    }

    #[test]
    fn doc_names() {
        for ok in ["phrases", "keys", "layout", "stars", "panes", "titles", "workspace", "apps", "a", "a-1", &format!("a{}", "b".repeat(31))] {
            assert!(is_doc_name(ok), "{ok}");
        }
        for no in ["", "all", "usage", "store", "Phrases", "1a", "-a", "a_b", "a.b", "a/b", "中", &format!("a{}", "b".repeat(32))] {
            assert!(!is_doc_name(no), "{no:?}");
        }
    }

    #[test]
    fn a_file_from_before_loads_with_put_at_and_unknown_names() {
        let b = PrefsBlock::new();
        let old = br#"{"store":"0123456789abcdef","docs":{"phrases":{"at":1,"data":[]},"panes":{"at":2,"data":{}},"Bad":{"at":3,"data":1},"all":{"at":4,"data":1}},"usage":{"d":{"at":5,"data":{},"put_at":1}}}"#;
        assert_eq!(b.load(old), Ok(()));
        assert_eq!(
            b.lock().all(),
            json!({"store":"0123456789abcdef","phrases":{"at":1,"data":[]},"panes":{"at":2,"data":{}},"usage":{"d":{"at":5,"data":{}}}})
        );
    }

    /// For a service put back to the version before, which only knows `workspace`.
    #[test]
    fn both_names_are_saved_and_the_later_one_is_loaded() {
        let b = PrefsBlock::new();
        b.lock().put(PROJECTS_BEFORE, 3, 0, json!("a")).unwrap();
        let v: Value = serde_json::from_slice(&b.save().unwrap()).unwrap();
        assert_eq!(v["docs"], json!({"projects":{"at":3,"data":"a"},"workspace":{"at":3,"data":"a"}}));
        for (docs, want) in [
            (json!({"workspace":{"at":9,"data":"w"},"projects":{"at":5,"data":"p"}}), json!({"at":9,"data":"w"})),
            (json!({"workspace":{"at":5,"data":"w"},"projects":{"at":9,"data":"p"}}), json!({"at":9,"data":"p"})),
            (json!({"workspace":{"at":5,"data":"w"}}), json!({"at":5,"data":"w"})),
            (json!({"projects":{"at":5,"data":"p"}}), json!({"at":5,"data":"p"})),
        ] {
            b.load(json!({"store":"0123456789abcdef","docs":docs}).to_string().as_bytes()).unwrap();
            assert_eq!(b.lock().all(), json!({"store":"0123456789abcdef","projects":want,"workspace":want}), "{docs}");
        }
    }

    #[test]
    fn a_broken_file_does_not_load() {
        let b = PrefsBlock::new();
        let before = b.lock().clone();
        for bad in [&b"{not json"[..], br#"{"store":"XYZ","docs":{},"usage":{}}"#, br#"{"docs":{},"usage":{}}"#] {
            assert_eq!(b.load(bad), Err("parse".to_string()));
        }
        assert_eq!(*b.lock(), before);
        assert_eq!(b.load(br#"{"store":"0123456789abcdef","docs":{},"usage":{}}"#), Ok(()));
        assert_eq!(b.lock().all(), json!({"store":"0123456789abcdef"}));
    }

    #[test]
    fn the_samples_are_what_the_service_gives() {
        let lines: Vec<Value> = include_str!("../../api/samples/prefs.ndjson")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let mut p = Prefs::new();
        p.store = lines[0]["store"].as_str().unwrap().to_string();
        for (name, d) in lines[0].as_object().unwrap() {
            if is_doc_name(name) && name != PROJECTS_BEFORE {
                p.put(name, d["at"].as_u64().unwrap(), 0, d["data"].clone()).unwrap();
            }
        }
        for (dev, u) in lines[0]["usage"].as_object().unwrap() {
            p.put_usage(dev, u["at"].as_u64().unwrap(), u["data"].clone());
        }
        assert!(lines[0].get("panes").is_some() && lines[0].get("projects").is_some());
        assert_eq!(p.all(), lines[0]);
        assert!(lines[1..].iter().all(|l| l["what"].as_str().is_some_and(|w| w.starts_with("prefs."))));
        assert_eq!(lines[1], json!({"what":"prefs.phrases","doc": p.get("phrases")}));
    }
}
