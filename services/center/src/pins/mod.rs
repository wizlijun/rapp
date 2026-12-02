//! The pinned texts every app shares (`pins`): each by `id` with its `at` and `text`; a later `at`
//! wins, and a removal is kept in `gone` for good, so an older copy cannot come back. Its API is
//! `api/pins.md`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{reply, Body, Ctx};
use crate::web::{bad, is_name, is_store, new_store, no_content, not_allowed, not_found, param_u64, path_name, read_object, MAX_BODY};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub at: u64,
    pub text: String,
}

/// Why a change is refused: the item there (its `at`), or its removal (when).
#[derive(Debug, PartialEq)]
pub enum Newer {
    At(u64),
    Gone(u64),
}

impl Newer {
    fn json(&self) -> Value {
        match self {
            Newer::At(n) => json!({ "at": n }),
            Newer::Gone(n) => json!({ "gone": n }),
        }
    }
}

/// Everything `pins` keeps, as it is saved in `pins.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pins {
    store: String,
    #[serde(default)]
    items: BTreeMap<String, Item>,
    #[serde(default)]
    gone: BTreeMap<String, u64>,
}

impl Default for Pins {
    fn default() -> Self {
        Pins::new()
    }
}

impl Pins {
    pub fn new() -> Pins {
        Pins { store: new_store(), items: BTreeMap::new(), gone: BTreeMap::new() }
    }

    /// Takes `text` when `at` is later than the item there and its removal.
    pub fn put(&mut self, id: &str, at: u64, text: String) -> Result<(), Newer> {
        if let Some(i) = self.items.get(id).filter(|i| i.at >= at) {
            return Err(Newer::At(i.at));
        }
        if let Some(&g) = self.gone.get(id).filter(|g| **g >= at) {
            return Err(Newer::Gone(g));
        }
        self.items.insert(id.to_string(), Item { at, text });
        Ok(())
    }

    /// Removes the item when `at` is later than it, and records `gone[id] = at`, also when there is
    /// no item (another device may still have it).
    pub fn remove(&mut self, id: &str, at: u64) -> Result<(), Newer> {
        if let Some(i) = self.items.get(id).filter(|i| i.at >= at) {
            return Err(Newer::At(i.at));
        }
        if let Some(&g) = self.gone.get(id).filter(|g| **g >= at) {
            return Err(Newer::Gone(g));
        }
        self.items.remove(id);
        self.gone.insert(id.to_string(), at);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }

    /// `GET /pins/v1/all`: no text.
    pub fn all(&self) -> Value {
        let items: Map<String, Value> = self.items.iter().map(|(id, i)| (id.clone(), json!({"at": i.at}))).collect();
        json!({"store": self.store, "items": items, "gone": self.gone})
    }
}

pub(crate) struct PinsBlock {
    pins: Mutex<Pins>,
}

impl PinsBlock {
    pub(crate) fn new() -> PinsBlock {
        PinsBlock { pins: Mutex::new(Pins::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Pins> {
        self.pins.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for PinsBlock {
    fn name(&self) -> &'static str {
        "pins"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::File("pins.json")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn save(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&*self.lock())
    }

    /// An id that is not a name is dropped.
    fn load(&self, bytes: &[u8]) -> Result<(), String> {
        let mut p = serde_json::from_slice::<Pins>(bytes).map_err(|_| "parse".to_string())?;
        if !is_store(&p.store) {
            return Err("parse".to_string());
        }
        p.items.retain(|id, _| is_name(id));
        p.gone.retain(|id, _| is_name(id));
        *self.lock() = p;
        Ok(())
    }
}

impl PinsBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        if path == "all" {
            if req.method() != Method::GET {
                return not_allowed();
            }
            return reply(StatusCode::OK, self.lock().all());
        }
        let Some(seg) = path.strip_prefix("item/").filter(|s| !s.contains('/')) else { return not_found() };
        if !matches!(*req.method(), Method::GET | Method::PUT | Method::DELETE) {
            return not_allowed();
        }
        let Some(id) = path_name(seg) else { return bad() };
        match *req.method() {
            Method::GET => match self.lock().get(&id) {
                Some(i) => reply(StatusCode::OK, json!(i)),
                None => not_found(),
            },
            Method::PUT => self.put(cx, &id, req).await,
            _ => self.remove(cx, &id, &req),
        }
    }

    async fn put(&self, cx: &Ctx, id: &str, req: Request<Incoming>) -> Response<Body> {
        let mut body = match read_object(req, MAX_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(at) = body.get("at").and_then(Value::as_u64) else { return bad() };
        let Some(Value::String(text)) = body.remove("text") else { return bad() };
        let r = {
            let mut p = self.lock();
            let r = p.put(id, at, text);
            if r.is_ok() {
                cx.publish([json!({"what": "pins.item", "id": id, "at": at})]);
            }
            r
        };
        self.answer(cx, r, "put")
    }

    fn remove(&self, cx: &Ctx, id: &str, req: &Request<Incoming>) -> Response<Body> {
        let Ok(Some(at)) = param_u64(req.uri().query(), "at") else { return bad() };
        let r = {
            let mut p = self.lock();
            let r = p.remove(id, at);
            if r.is_ok() {
                cx.publish([json!({"what": "pins.gone", "id": id, "at": at})]);
            }
            r
        };
        self.answer(cx, r, "gone")
    }

    /// 204 and a save, or 409 with what is newer. The log has no id: an id carries a title.
    fn answer(&self, cx: &Ctx, r: Result<(), Newer>, op: &str) -> Response<Body> {
        match r {
            Ok(()) => {
                cx.mark();
                cx.log.emit("pins", json!({ "op": op }));
                no_content()
            }
            Err(n) => reply(StatusCode::CONFLICT, n.json()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_wins_and_gone_holds() {
        let mut p = Pins::new();
        assert_eq!(p.put("a", 5, "x".into()), Ok(()));
        assert_eq!(p.put("a", 5, "y".into()), Err(Newer::At(5)));
        assert_eq!(p.put("a", 4, "y".into()), Err(Newer::At(5)));
        assert_eq!(p.remove("a", 5), Err(Newer::At(5)));
        assert_eq!(p.remove("a", 7), Ok(()));
        assert_eq!(p.get("a"), None);
        assert_eq!(p.put("a", 6, "old".into()), Err(Newer::Gone(7)));
        assert_eq!(p.put("a", 7, "old".into()), Err(Newer::Gone(7)));
        assert_eq!(p.remove("a", 7), Err(Newer::Gone(7)));
        // A later change brings it back; `gone` stays.
        assert_eq!(p.put("a", 8, "new".into()), Ok(()));
        assert_eq!(p.all()["gone"], json!({"a": 7}));
        assert_eq!(p.all()["items"], json!({"a": {"at": 8}}));
        // Removing what is not here is still recorded.
        assert_eq!(p.remove("b", 3), Ok(()));
        assert_eq!(p.put("b", 2, "x".into()), Err(Newer::Gone(3)));
    }

    #[test]
    fn saved_and_loaded_are_the_same() {
        let b = PinsBlock::new();
        b.lock().put("20261202-101010-标题", 3, "正文".into()).unwrap();
        b.lock().remove("x", 9).unwrap();
        let saved = b.save().unwrap();
        let c = PinsBlock::new();
        assert_eq!(c.load(&saved), Ok(()));
        assert_eq!(*c.lock(), *b.lock());
        for bad in [&b"{not json"[..], br#"{"store":"nope"}"#, br#"{"items":{}}"#] {
            assert_eq!(c.load(bad), Err("parse".to_string()));
        }
        assert_eq!(c.load(br#"{"store":"0123456789abcdef","items":{".x":{"at":1,"text":""},"ok":{"at":1,"text":"t"}},"gone":{"a/b":1}}"#), Ok(()));
        assert_eq!(c.lock().all(), json!({"store":"0123456789abcdef","items":{"ok":{"at":1}},"gone":{}}));
    }

    #[test]
    fn the_samples_are_what_the_service_gives() {
        let lines: Vec<Value> = include_str!("../../api/samples/pins.ndjson")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let mut p = Pins::new();
        p.store = lines[0]["store"].as_str().unwrap().to_string();
        // Line 0 has one item, and line 1 is its `GET /pins/v1/item/<id>`.
        let (id, _) = lines[0]["items"].as_object().unwrap().iter().next().unwrap();
        p.put(id, lines[1]["at"].as_u64().unwrap(), lines[1]["text"].as_str().unwrap().to_string()).unwrap();
        for (id, at) in lines[0]["gone"].as_object().unwrap() {
            p.remove(id, at.as_u64().unwrap()).unwrap();
        }
        assert_eq!(p.all(), lines[0]);
        assert_eq!(lines[1], json!(p.get(id).unwrap()));
        assert_eq!(lines[2], json!({"what": "pins.item", "id": id, "at": lines[1]["at"]}));
        let (gid, gat) = lines[0]["gone"].as_object().unwrap().iter().next().unwrap();
        assert_eq!(lines[3], json!({"what": "pins.gone", "id": gid, "at": gat}));
    }
}
