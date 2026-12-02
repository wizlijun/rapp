//! The state rules every app shares (`rules`), with every version kept: a pack by name, each
//! version `{at, device, text}` or a removal. The current version is the one with the highest
//! `at` (then the larger `device`), not the last received. One file per version; only a user's
//! history cleanup deletes old versions, never the current one. Its API is `api/rules.md`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::builtin::{open_meta, Builtin, Disk, Fut};
use crate::entry::{reply, Body, Ctx};
use crate::web::{bad, decode, is_name, new_store, not_allowed, not_found, param, param_u64, read_object, save_failed, MAX_BODY};
use crate::{disk, Log};

/// The most bytes a pack name may take: its directory is the name in hex, which must fit a file name.
pub const NAME_BYTES_MAX: usize = 120;
/// The most bytes a device may take: it is part of a version's file name.
pub const DEVICE_BYTES_MAX: usize = 128;

/// A version: `(at, device)`, ordered as "which is current" goes.
type Key = (u64, String);
/// A version's text; None for a removal.
type Text = Option<String>;

/// A pack name as `rules` takes it.
pub fn is_pack(name: &str) -> bool {
    is_name(name) && name.len() <= NAME_BYTES_MAX
}

/// A device as `rules` takes it.
pub fn is_device(d: &str) -> bool {
    is_name(d) && d.len() <= DEVICE_BYTES_MAX
}

/// The directory of a pack: its name's bytes in lowercase hex.
pub fn hex(name: &str) -> String {
    name.bytes().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<String> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}

fn file_of(at: u64, device: &str) -> String {
    format!("{at}-{device}.json")
}

/// A version as its file holds it and `v/<at>` gives it.
fn version_json(at: u64, device: &str, text: &Text) -> Value {
    match text {
        Some(t) => json!({"at": at, "device": device, "text": t}),
        None => json!({"at": at, "device": device, "deleted": true}),
    }
}

struct Rules {
    store: String,
    packs: BTreeMap<String, BTreeMap<Key, Text>>,
    /// `<data>/rules`; None in memory mode.
    dir: Option<PathBuf>,
}

impl Rules {
    fn new() -> Rules {
        Rules { store: new_store(), packs: BTreeMap::new(), dir: None }
    }

    fn current(&self, name: &str) -> Option<(&Key, &Text)> {
        self.packs.get(name).and_then(|v| v.last_key_value())
    }

    /// Keeps a version (its file written first); the same `at` and `device` again replaces that
    /// version. Ok: whether the current version changed, and its `at`.
    fn put(&mut self, name: &str, at: u64, device: &str, text: Text) -> std::io::Result<(bool, u64)> {
        let before = self.current(name).map(|(k, t)| (k.clone(), t.clone()));
        if let Some(dir) = &self.dir {
            let body = version_json(at, device, &text).to_string();
            disk::write(&dir.join(hex(name)), &file_of(at, device), body.as_bytes())?;
        }
        self.packs.entry(name.to_string()).or_default().insert((at, device.to_string()), text);
        let after = self.current(name).map(|(k, t)| (k.clone(), t.clone()));
        let current_at = after.as_ref().map_or(at, |((a, _), _)| *a);
        Ok((before != after, current_at))
    }

    /// `GET /rules/v1/all`.
    fn all(&self) -> Value {
        let (mut packs, mut gone) = (Map::new(), Map::new());
        for name in self.packs.keys() {
            let Some(((at, device), text)) = self.current(name) else { continue };
            match text {
                Some(t) => packs.insert(name.clone(), json!({"at": at, "device": device, "text": t})),
                None => gone.insert(name.clone(), json!({"at": at, "device": device})),
            };
        }
        json!({"store": self.store, "packs": packs, "gone": gone})
    }

    /// Every version of a pack, the newest first; None when there is no such pack.
    fn history(&self, name: &str) -> Option<Value> {
        let versions: Vec<Value> = self
            .packs
            .get(name)?
            .iter()
            .rev()
            .map(|((at, device), t)| {
                json!({"at": at, "device": device, "size": t.as_ref().map_or(0, String::len), "deleted": t.is_none()})
            })
            .collect();
        Some(json!({ "versions": versions }))
    }

    fn version(&self, name: &str, at: u64, device: &str) -> Option<Value> {
        let t = self.packs.get(name)?.get(&(at, device.to_string()))?;
        Some(version_json(at, device, t))
    }

    /// Deletes the versions of a pack older than `before`, never the current one. None when there
    /// is no such pack; Ok: how many went.
    fn drop_history(&mut self, name: &str, before: u64) -> Option<std::io::Result<u64>> {
        let current = self.current(name)?.0.clone();
        let old: Vec<Key> = self.packs[name].keys().filter(|k| k.0 < before && **k != current).cloned().collect();
        let mut n = 0;
        for k in old {
            if let Some(dir) = &self.dir {
                if let Err(e) = disk::remove(&dir.join(hex(name)), &file_of(k.0, &k.1)) {
                    return Some(Err(e));
                }
            }
            if let Some(v) = self.packs.get_mut(name) {
                v.remove(&k);
            }
            n += 1;
        }
        Some(Ok(n))
    }

    /// Takes back `dir`: `meta.json` for the store, then each pack's directory. A file that is not
    /// a version, or whose name does not match what it holds, is skipped.
    fn open(&mut self, dir: PathBuf, log: &Log) {
        let meta = open_meta(&dir, log, "rules");
        self.store = meta["store"].as_str().unwrap_or_default().to_string();
        let mut skipped = 0u64;
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(name) = e.file_name().to_str().and_then(unhex).filter(|n| is_pack(n)) else {
                skipped += 1;
                continue;
            };
            for f in fs::read_dir(e.path()).into_iter().flatten().flatten() {
                let file = f.file_name().to_string_lossy().into_owned();
                if !file.ends_with(".json") {
                    continue;
                }
                let v: Option<Value> = fs::read(f.path()).ok().and_then(|b| serde_json::from_slice(&b).ok());
                let parsed = v.as_ref().and_then(|v| {
                    let at = v["at"].as_u64()?;
                    let device = v["device"].as_str().filter(|d| is_device(d))?;
                    let text = match (&v["text"], &v["deleted"]) {
                        (Value::String(t), Value::Null) => Some(t.clone()),
                        (Value::Null, Value::Bool(true)) => None,
                        _ => return None,
                    };
                    (file == file_of(at, device)).then(|| ((at, device.to_string()), text))
                });
                match parsed {
                    Some((k, t)) => {
                        self.packs.entry(name.clone()).or_default().insert(k, t);
                    }
                    None => skipped += 1,
                }
            }
        }
        self.dir = Some(dir);
        if skipped > 0 {
            log.emit("load_skipped", json!({"block": "rules", "files": skipped}));
        }
    }

    fn mem_size(&self) -> u64 {
        let versions = self.packs.values().flat_map(|v| v.iter());
        versions.map(|((at, d), t)| version_json(*at, d, t).to_string().len() as u64).sum()
    }
}

pub(crate) struct RulesBlock {
    rules: Mutex<Rules>,
}

impl RulesBlock {
    pub(crate) fn new() -> RulesBlock {
        RulesBlock { rules: Mutex::new(Rules::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Rules> {
        self.rules.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for RulesBlock {
    fn name(&self) -> &'static str {
        "rules"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("rules")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn open(&self, dir: Option<PathBuf>, log: &Log) {
        if let Some(dir) = dir {
            self.lock().open(dir, log);
        }
    }

    fn mem_size(&self) -> u64 {
        self.lock().mem_size()
    }
}

fn save_error(cx: &Ctx, e: &std::io::Error) -> Response<Body> {
    cx.log.emit("save_failed", json!({"block": "rules", "kind": format!("{:?}", e.kind())}));
    save_failed()
}

impl RulesBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        let parts: Vec<&str> = path.split('/').collect();
        let m = req.method().clone();
        let allowed: &[Method] = match parts.as_slice() {
            ["all"] => &[Method::GET],
            ["pack", _] => &[Method::PUT, Method::DELETE],
            ["pack", _, "history"] => &[Method::GET, Method::DELETE],
            ["pack", _, "v", _] => &[Method::GET],
            _ => return not_found(),
        };
        if !allowed.contains(&m) {
            return not_allowed();
        }
        if parts == ["all"] {
            return reply(StatusCode::OK, self.lock().all());
        }
        let Some(name) = decode(parts[1], false).filter(|n| is_pack(n)) else { return bad() };
        let q = req.uri().query().map(str::to_string);
        let q = q.as_deref();
        match (parts.as_slice(), m) {
            ([_, _], Method::PUT) => self.put(cx, &name, req).await,
            ([_, _], _) => {
                let (Ok(Some(at)), Some(Some(device))) = (param_u64(q, "at"), param(q, "device")) else { return bad() };
                if !is_device(&device) {
                    return bad();
                }
                self.keep(cx, &name, at, &device, None, "delete")
            }
            ([_, _, _], Method::GET) => self.lock().history(&name).map_or_else(not_found, |v| reply(StatusCode::OK, v)),
            ([_, _, _], _) => {
                let Ok(Some(before)) = param_u64(q, "before") else { return bad() };
                let r = self.lock().drop_history(&name, before);
                match r {
                    None => not_found(),
                    Some(Ok(n)) => {
                        cx.log.emit("rules", json!({"op": "drop_history", "dropped": n}));
                        reply(StatusCode::OK, json!({ "dropped": n }))
                    }
                    Some(Err(e)) => save_error(cx, &e),
                }
            }
            (p, _) => {
                let at = Some(p[3]).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).and_then(|s| s.parse().ok());
                let (Some(at), Some(Some(device))) = (at, param(q, "device")) else { return bad() };
                self.lock().version(&name, at, &device).map_or_else(not_found, |v| reply(StatusCode::OK, v))
            }
        }
    }

    async fn put(&self, cx: &Ctx, name: &str, req: Request<Incoming>) -> Response<Body> {
        let mut body = match read_object(req, MAX_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(at) = body.get("at").and_then(Value::as_u64) else { return bad() };
        let Some(device) = body.get("device").and_then(Value::as_str).filter(|d| is_device(d)).map(str::to_string) else {
            return bad();
        };
        let Some(Value::String(text)) = body.remove("text") else { return bad() };
        self.keep(cx, name, at, &device, Some(text), "put")
    }

    /// Keeps a version; pushes when the current one changed. The log has no name and no text.
    fn keep(&self, cx: &Ctx, name: &str, at: u64, device: &str, text: Text, op: &str) -> Response<Body> {
        let r = {
            let mut r = self.lock();
            let kept = r.put(name, at, device, text);
            if let Ok((true, _)) = kept {
                cx.publish([json!({"what": "rules.pack", "name": name})]);
            }
            kept
        };
        match r {
            Ok((changed, current)) => {
                cx.log.emit("rules", json!({"op": op, "current_changed": changed}));
                reply(StatusCode::OK, json!({ "current": current }))
            }
            Err(e) => save_error(cx, &e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_names_go_both_ways() {
        for n in ["claude", "a b.json", "规则"] {
            assert_eq!(unhex(&hex(n)).as_deref(), Some(n));
        }
        assert_eq!(hex("ab"), "6162");
        assert_eq!(unhex("616"), None);
        assert_eq!(unhex("6G"), None);
        assert_eq!(unhex("ff"), None);
        assert!(is_pack(&"x".repeat(NAME_BYTES_MAX)) && !is_pack(&"x".repeat(NAME_BYTES_MAX + 1)));
        assert!(!is_pack(&"规".repeat(41)));
    }

    #[test]
    fn current_is_highest_at_then_larger_device() {
        let mut r = Rules::new();
        assert_eq!(r.put("p", 5, "200000000", Some("a".into())).unwrap(), (true, 5));
        // An older version received later only goes into the history.
        assert_eq!(r.put("p", 3, "300000000", Some("old".into())).unwrap(), (false, 5));
        // Same at: the larger device wins.
        assert_eq!(r.put("p", 5, "100000000", Some("b".into())).unwrap(), (false, 5));
        assert_eq!(r.put("p", 5, "300000000", Some("c".into())).unwrap(), (true, 5));
        assert_eq!(r.all()["packs"]["p"], json!({"at":5,"device":"300000000","text":"c"}));
        // The same at and device replaces that version; still a change of the current one.
        assert_eq!(r.put("p", 5, "300000000", Some("d".into())).unwrap(), (true, 5));
        assert_eq!(r.put("p", 5, "300000000", Some("d".into())).unwrap(), (false, 5));
        assert_eq!(r.history("p").unwrap()["versions"].as_array().unwrap().len(), 4);
        // A removal that is newest makes it gone.
        assert_eq!(r.put("p", 9, "100000000", None).unwrap(), (true, 9));
        assert_eq!(r.all()["gone"], json!({"p":{"at":9,"device":"100000000"}}));
        assert_eq!(r.all()["packs"], json!({}));
    }

    #[test]
    fn history_cleanup_never_takes_the_current_version() {
        let mut r = Rules::new();
        r.put("p", 1, "1", Some("a".into())).unwrap();
        r.put("p", 2, "1", Some("b".into())).unwrap();
        r.put("p", 10, "1", Some("c".into())).unwrap();
        r.put("p", 4, "1", Some("late".into())).unwrap();
        assert!(r.drop_history("none", 100).is_none());
        assert_eq!(r.drop_history("p", 3).unwrap().unwrap(), 2);
        assert_eq!(r.drop_history("p", u64::MAX).unwrap().unwrap(), 1);
        assert_eq!(r.history("p").unwrap(), json!({"versions":[{"at":10,"device":"1","size":1,"deleted":false}]}));
    }

    #[test]
    fn the_samples_are_what_the_service_gives() {
        let lines: Vec<Value> = include_str!("../../api/samples/rules.ndjson")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        // 0: `all`; 1: the history of its one pack; then each version of that pack (`v/<at>`), the
        // newest first; last a push.
        let (all, history) = (&lines[0], &lines[1]);
        let (name, _) = all["packs"].as_object().unwrap().iter().next().unwrap();
        let n = history["versions"].as_array().unwrap().len();
        let mut r = Rules::new();
        r.store = all["store"].as_str().unwrap().to_string();
        for v in lines[2..2 + n].iter().rev() {
            let text = v["text"].as_str().map(str::to_string);
            r.put(name, v["at"].as_u64().unwrap(), v["device"].as_str().unwrap(), text).unwrap();
        }
        for (gone, v) in all["gone"].as_object().unwrap() {
            r.put(gone, v["at"].as_u64().unwrap(), v["device"].as_str().unwrap(), None).unwrap();
        }
        assert_eq!(r.all(), *all);
        assert_eq!(r.history(name).unwrap(), *history);
        for v in &lines[2..2 + n] {
            assert_eq!(r.version(name, v["at"].as_u64().unwrap(), v["device"].as_str().unwrap()).unwrap(), *v);
        }
        assert_eq!(lines[2 + n], json!({"what": "rules.pack", "name": name}));
    }
}
