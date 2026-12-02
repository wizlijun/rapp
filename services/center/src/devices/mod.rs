//! Each device's name, by its id: what `devices` keeps so every app shows the same name. Its API
//! is `api/devices.md`.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Method, Request, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::task::JoinHandle;

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{now, reply, Body, Ctx};

/// A name not written again for this long (seconds, by the service's clock) is dropped.
pub const NAME_KEEP: u64 = 90 * 86_400;
const EXPIRE_EVERY: Duration = Duration::from_secs(600);
/// The most a body may take.
const MAX_BODY: usize = 4096;
const NAME_MAX: usize = 64;

/// The name as it is kept (trimmed), or None when it is not a name: 1 to 64 characters after
/// trimming, none a control character (a newline, a tab).
pub fn clean_name(s: &str) -> Option<String> {
    let t = s.trim();
    let n = t.chars().count();
    (1..=NAME_MAX).contains(&n).then_some(())?;
    (!t.chars().any(char::is_control)).then(|| t.to_string())
}

/// 9 digits, the first not 0.
fn is_id(s: &str) -> bool {
    s.len() == 9 && s.bytes().all(|b| b.is_ascii_digit()) && !s.starts_with('0')
}

/// One device's name as the apps see it. `at` is the writer's, in milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    name: String,
    at: u64,
    /// When the service received it (Unix seconds): what expiry goes by.
    put_at: u64,
}

/// Everything `devices` keeps, as it is saved in `devices.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Devices {
    #[serde(default)]
    devices: BTreeMap<String, Entry>,
}

impl Devices {
    pub fn new() -> Devices {
        Devices::default()
    }

    /// Takes the name of `id` whatever its `at`, and when it was received. True when the name
    /// differs from the one kept (what is pushed).
    pub fn put(&mut self, id: &str, name: String, at: u64, now_secs: u64) -> bool {
        let changed = self.devices.get(id).is_none_or(|e| e.name != name);
        self.devices.insert(id.to_string(), Entry { name, at, put_at: now_secs });
        changed
    }

    pub fn get(&self, id: &str) -> Option<Named> {
        self.devices.get(id).map(|e| Named { name: e.name.clone(), at: e.at })
    }

    /// Drops every name not received for more than [`NAME_KEEP`]. True when something went.
    pub fn expire(&mut self, now_secs: u64) -> bool {
        let before = self.devices.len();
        self.devices.retain(|_, e| now_secs.saturating_sub(e.put_at) <= NAME_KEEP);
        self.devices.len() != before
    }

    /// `GET /devices/v1/all`.
    pub fn all(&self) -> Value {
        let devices: Map<String, Value> =
            self.devices.iter().map(|(id, e)| (id.clone(), json!({"name": e.name, "at": e.at}))).collect();
        json!({"devices": devices})
    }
}

pub(crate) struct DevicesBlock {
    devices: Mutex<Devices>,
}

impl DevicesBlock {
    pub(crate) fn new() -> DevicesBlock {
        DevicesBlock { devices: Mutex::new(Devices::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Devices> {
        self.devices.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for DevicesBlock {
    fn name(&self) -> &'static str {
        "devices"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::File("devices.json")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn save(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&*self.lock())
    }

    /// With what has expired since the save dropped.
    fn load(&self, bytes: &[u8]) -> Result<(), String> {
        let mut d = serde_json::from_slice::<Devices>(bytes).map_err(|_| "parse".to_string())?;
        if d.devices.iter().any(|(id, e)| !is_id(id) || clean_name(&e.name).as_deref() != Some(e.name.as_str())) {
            return Err("parse".to_string());
        }
        d.expire(now());
        *self.lock() = d;
        Ok(())
    }

    /// Expires old names every 10 minutes.
    fn spawn(self: Arc<Self>, cx: Ctx) -> Option<JoinHandle<()>> {
        Some(tokio::spawn(async move {
            let mut tick = tokio::time::interval(EXPIRE_EVERY);
            loop {
                tick.tick().await;
                if self.lock().expire(now()) {
                    cx.mark();
                }
            }
        }))
    }
}

fn not_found() -> Response<Body> {
    reply(StatusCode::NOT_FOUND, json!({"error": "not found"}))
}

fn not_allowed() -> Response<Body> {
    reply(StatusCode::METHOD_NOT_ALLOWED, json!({"error": "method not allowed"}))
}

fn bad() -> Response<Body> {
    reply(StatusCode::BAD_REQUEST, json!({"error": "bad request"}))
}

fn too_large() -> Response<Body> {
    reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error": "too large"}))
}

fn no_content() -> Response<Body> {
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Full::new(Bytes::new()).boxed())
        .expect("static response parts are valid")
}

impl DevicesBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        if path == "all" {
            if req.method() != Method::GET {
                return not_allowed();
            }
            return reply(StatusCode::OK, self.lock().all());
        }
        let Some(id) = path.strip_prefix("name/") else { return not_found() };
        if req.method() != Method::PUT {
            return not_allowed();
        }
        self.put_name(cx, id, req).await
    }

    async fn put_name(&self, cx: &Ctx, id: &str, req: Request<Incoming>) -> Response<Body> {
        if !is_id(id) {
            return bad();
        }
        let body = match Limited::new(req.into_body(), MAX_BODY).collect().await {
            Ok(b) => b.to_bytes(),
            Err(_) => return too_large(),
        };
        let Ok(Value::Object(v)) = serde_json::from_slice::<Value>(&body) else { return bad() };
        let Some(at) = v.get("at").and_then(Value::as_u64) else { return bad() };
        let Some(name) = v.get("name").and_then(Value::as_str).and_then(clean_name) else { return bad() };
        {
            let mut d = self.lock();
            let changed = d.put(id, name.clone(), at, now());
            if changed {
                cx.publish([json!({"what": "devices.name", "id": id, "doc": {"name": name, "at": at}})]);
            }
        }
        cx.mark();
        cx.log.emit("devices", json!({"id": id}));
        no_content()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_loaded_are_the_same() {
        let b = DevicesBlock::new();
        b.lock().put("123456789", "书房".into(), 3, now());
        let saved = b.save().unwrap();
        let v: Value = serde_json::from_slice(&saved).unwrap();
        assert_eq!((v["devices"]["123456789"]["name"].clone(), v["devices"]["123456789"]["at"].as_u64()), (json!("书房"), Some(3)));
        assert!(v["devices"]["123456789"]["put_at"].is_u64());
        let c = DevicesBlock::new();
        assert_eq!(c.load(&saved), Ok(()));
        assert_eq!(*c.lock(), *b.lock());
    }

    #[test]
    fn a_broken_file_does_not_load() {
        let b = DevicesBlock::new();
        for bad in [
            &b"{not json"[..],
            br#"{"devices":{"012345678":{"name":"a","at":1,"put_at":1}}}"#,
            br#"{"devices":{"123456789":{"name":" ","at":1,"put_at":1}}}"#,
            br#"{"devices":{"123456789":{"name":"a","at":1}}}"#,
        ] {
            assert_eq!(b.load(bad), Err("parse".to_string()));
        }
        assert_eq!(b.lock().all(), json!({"devices":{}}));
    }

    #[test]
    fn the_samples_are_what_the_service_gives() {
        let lines: Vec<Value> = include_str!("../../api/samples/devices.ndjson")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let mut d = Devices::new();
        for (id, e) in lines[0]["devices"].as_object().unwrap() {
            d.put(id, e["name"].as_str().unwrap().to_string(), e["at"].as_u64().unwrap(), now());
        }
        assert_eq!(d.all(), lines[0]);
        assert_eq!(lines[1]["what"], "devices.name");
        let id = lines[1]["id"].as_str().unwrap();
        assert_eq!(lines[1]["doc"], json!(d.get(id).unwrap()));
    }
}
