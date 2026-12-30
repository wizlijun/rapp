//! The entry: one listener, the paths every builtin shares (`/v1/health`, `/v1/routes`,
//! `/v1/watch`), each builtin under its prefix (`/<name>/v1/…`), and each
//! builtin's loading, saving and background work.

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc, Notify};

use crate::backup::{self, tier_of, Held, Want, TIERS};
use crate::builtin::{self, Builtin, Disk};
use crate::disk;
use crate::web::{bad, no_content, not_allowed, param, read_object};
use crate::{Config, Log};

pub(crate) type Body = BoxBody<Bytes, Infallible>;

pub(crate) fn reply(status: StatusCode, body: Value) -> Response<Body> {
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Full::new(Bytes::from(body.to_string())).boxed())
        .expect("static response parts are valid")
}

pub(crate) fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

const SAVE_AFTER: Duration = Duration::from_secs(1);
/// After a failed accept, the next one is tried this much later.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);
/// A watcher further behind than this many changes is hung up on; it refetches on reconnect.
const WATCH_BACKLOG: usize = 256;
const PING_EVERY: Duration = Duration::from_secs(15);
const HELLO: &[u8] = b"data: {\"what\":\"hello\"}\n\n";
const PING: &[u8] = b": ping\n\n";

/// Wakes a builtin's saver; `None` in memory mode.
type Dirty = Option<Arc<Notify>>;

/// What a builtin gets: the log, the changes and the watcher count are shared by all of them;
/// `dirty` is its own.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub log: Log,
    /// Each change, as one line of JSON.
    changes: broadcast::Sender<String>,
    watching: Arc<AtomicUsize>,
    dirty: Dirty,
}

impl Ctx {
    /// Sends changes to every watcher. Callers call it under their own lock on purpose: published
    /// under the lock, changes reach watchers in the order they were made (a `session` row or the
    /// `need` list is whole and unordered, so a late older one would overwrite a newer one).
    /// `send` never waits, so the lock is held only briefly.
    pub fn publish(&self, changes: impl IntoIterator<Item = Value>) {
        for c in changes {
            // No watcher is fine: the change is kept by the builtin anyway.
            let _ = self.changes.send(c.to_string());
        }
    }

    /// Something changed that should be saved.
    pub fn mark(&self) {
        if let Some(n) = &self.dirty {
            n.notify_one();
        }
    }
}

/// After a change, wait 1 s (batching further changes), then save a snapshot of the builtin.
async fn saver(b: Arc<dyn Builtin>, dir: PathBuf, file: &'static str, notify: Arc<Notify>, log: Log) {
    loop {
        notify.notified().await;
        tokio::time::sleep(SAVE_AFTER).await;
        let written = match b.save() {
            Ok(j) => disk::write(&dir, file, &j),
            Err(e) => Err(std::io::Error::other(e)),
        };
        match written {
            Ok(bytes) => log.emit("saved", json!({"bytes": bytes})),
            Err(e) => log.emit("save_failed", json!({"kind": format!("{:?}", e.kind())})),
        }
    }
}

/// Takes back the builtin's file; one that cannot be read or loaded is moved aside.
fn load(b: &dyn Builtin, dir: &Path, file: &str, log: &Log) {
    let why = match disk::read(dir, file) {
        Ok(None) => return,
        Ok(Some(bytes)) => match b.load(&bytes) {
            Ok(()) => return,
            Err(why) => why,
        },
        Err(why) => why,
    };
    disk::move_aside(dir, file);
    log.emit("load_failed", json!({"kind": why}));
}

/// A spawned task that is aborted when this is dropped.
struct Ends(tokio::task::JoinHandle<()>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The body of a `GET /v1/watch` or `GET /v1/backup` reply: whatever its task sends, until that task ends.
struct SseBody(mpsc::Receiver<Bytes>);

impl hyper::body::Body for SseBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.poll_recv(cx).map(|b| b.map(|b| Ok(Frame::data(b))))
    }
}

fn get_watch(cx: &Ctx) -> Response<Body> {
    // Subscribed before the reply goes out, so no change between the two is missed.
    let changes = cx.changes.subscribe();
    let (out, body) = mpsc::channel(16);
    let n = cx.watching.fetch_add(1, Ordering::SeqCst) + 1;
    cx.log.emit("watch_open", json!({"watching": n}));
    tokio::spawn(watcher(changes, out, cx.watching.clone(), cx.log.clone()));
    Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(SseBody(body).boxed())
        .expect("static response parts are valid")
}

/// Feeds one watch reply: hello, then each change and a ping every 15 s. It ends when the
/// client is gone (the reply body dropped), when it falls behind, or when the service stops.
async fn watcher(mut changes: broadcast::Receiver<String>, out: mpsc::Sender<Bytes>, watching: Arc<AtomicUsize>, log: Log) {
    let mut lagged = false;
    if out.send(Bytes::from_static(HELLO)).await.is_ok() {
        let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + PING_EVERY, PING_EVERY);
        ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let frame = tokio::select! {
                c = changes.recv() => match c {
                    Ok(c) => Bytes::from(format!("data: {c}\n\n")),
                    Err(RecvError::Lagged(_)) => {
                        lagged = true;
                        break;
                    }
                    Err(RecvError::Closed) => break,
                },
                _ = ping.tick() => Bytes::from_static(PING),
                _ = out.closed() => break,
            };
            if out.send(frame).await.is_err() {
                break;
            }
        }
    }
    let n = watching.fetch_sub(1, Ordering::SeqCst) - 1;
    log.emit("watch_closed", json!({"watching": n, "lagged": lagged}));
}

/// A builtin with its own context.
struct Mounted {
    b: Arc<dyn Builtin>,
    cx: Ctx,
}

/// Every builtin and the entry's own context (shared log, changes and watchers; no `dirty`).
struct Entry {
    cx: Ctx,
    blocks: Vec<Mounted>,
    /// The data directory; None in memory mode.
    data: Option<PathBuf>,
    /// The backup copies devices hold.
    held: Held,
}

async fn route(e: &Entry, req: Request<Incoming>) -> Response<Body> {
    let path = req.uri().path().to_string();
    if matches!(path.as_str(), "/v1/health" | "/v1/routes" | "/v1/watch") {
        if req.method() != Method::GET {
            return reply(StatusCode::METHOD_NOT_ALLOWED, json!({"error": "method not allowed"}));
        }
        return match path.as_str() {
            "/v1/health" => reply(StatusCode::OK, e.health()),
            "/v1/routes" => reply(StatusCode::OK, e.routes()),
            _ => get_watch(&e.cx),
        };
    }
    match path.as_str() {
        "/v1/backup" if req.method() == Method::GET => return e.get_backup(req.uri().query()),
        "/v1/backup/held" if req.method() == Method::POST => {
            return match read_object(req, 4096).await {
                Ok(body) if e.held.take(&body, &e.cx.log).is_some() => no_content(),
                Ok(_) => bad(),
                Err(r) => r.reply(),
            };
        }
        "/v1/backup" | "/v1/backup/held" => return not_allowed(),
        _ => {}
    }
    // The old paths at the root stay the state block's for good.
    let (name, rest) = if path.starts_with("/v1/") { ("state", path.as_str()) } else { prefixed(&path) };
    match e.blocks.iter().find(|m| m.b.name() == name) {
        Some(m) if rest.starts_with("/v1/") => m.b.handle(&m.cx, req, rest).await,
        _ => reply(StatusCode::NOT_FOUND, json!({"error": "not found"})),
    }
}

/// `/<name>/<rest>` → `(name, "/<rest>")`, the first segment as it is (no case folding, no
/// normalising). Anything else gives a name no builtin has.
fn prefixed(path: &str) -> (&str, &str) {
    match path.strip_prefix('/').and_then(|p| p.find('/').map(|i| (&p[..i], &p[i..]))) {
        Some((name, rest)) if !name.is_empty() => (name, rest),
        _ => ("", ""),
    }
}

impl Entry {
    /// `name` stays `rapp-state` for what checks it today (the outbox, the app). `size`: each
    /// builtin's bytes on disk, or serialized in memory without a data directory.
    /// `backup`: the store backups are known by, each tier's bytes now (the same sums as `size`) and
    /// the copies devices said they hold (`api/backup.md`).
    fn health(&self) -> Value {
        let sizes: Vec<(&Mounted, u64)> = self.blocks.iter().map(|m| (m, self.size_of(m))).collect();
        let size: serde_json::Map<String, Value> = sizes.iter().map(|(m, n)| (m.b.name().to_string(), json!(n))).collect();
        let tier = |w: Want| -> u64 { sizes.iter().filter(|(m, _)| w.has(tier_of(m.b.name()))).map(|(_, n)| n).sum() };
        let backup = json!({
            "store": self.store(),
            "tiers": {"light": tier(Want::Light), "full": tier(Want::Full)},
            "held": self.held.rows(),
        });
        json!({"name": "rapp-state", "service": "rapp-center", "v": 2, "routes": true, "size": size, "backup": backup})
    }

    /// A builtin's bytes on disk, or serialized in memory without a data directory.
    fn size_of(&self, m: &Mounted) -> u64 {
        match &self.data {
            Some(d) => m.b.disk().paths().iter().map(|p| disk::size(&d.join(p))).sum(),
            None => m.b.mem_size(),
        }
    }

    /// The store backups and apps know this service by: the `prefs` builtin's.
    fn store(&self) -> Option<String> {
        self.blocks.iter().find_map(|m| m.b.store())
    }

    /// `GET /v1/backup?tier=light|full`: the tier's files as one stream, the builtins in the order of
    /// [`TIERS`] (any not in it last), each one's files by path.
    fn get_backup(&self, query: Option<&str>) -> Response<Body> {
        let Some(want) = param(query, "tier").flatten().as_deref().and_then(Want::parse) else {
            return reply(StatusCode::BAD_REQUEST, json!({"error": "bad tier"}));
        };
        let Some(data) = &self.data else {
            return reply(StatusCode::CONFLICT, json!({"error": "no data directory"}));
        };
        let rank = |m: &&Mounted| TIERS.iter().position(|(n, _)| *n == m.b.name()).unwrap_or(TIERS.len());
        let mut blocks: Vec<&Mounted> = self.blocks.iter().filter(|m| want.has(tier_of(m.b.name()))).collect();
        blocks.sort_by_key(rank);
        let paths: Vec<String> = blocks
            .iter()
            .flat_map(|m| m.b.disk().paths())
            .flat_map(|p| backup::files_of(data, p))
            .collect();
        let head = json!({"backup": 1, "tier": want.as_str(), "store": self.store()});
        let (out, body) = mpsc::channel(4);
        tokio::spawn(backup::feed(data.clone(), paths, head, out, self.cx.log.clone()));
        Response::builder()
            .header("content-type", "application/x-rapp-backup")
            .header("cache-control", "no-store")
            .body(SseBody(body).boxed())
            .expect("static response parts are valid")
    }

    fn routes(&self) -> Value {
        let routes: Vec<Value> = self
            .blocks
            .iter()
            .map(|m| {
                let mut r = json!({"name": m.b.name(), "kind": "builtin", "v": m.b.version()});
                if let Value::Object(o) = &mut r {
                    o.extend(m.b.route_extra());
                }
                r
            })
            .collect();
        json!({ "routes": routes })
    }
}

pub async fn serve(cfg: Config, listener: TcpListener) -> anyhow::Result<()> {
    serve_with_log(cfg, listener, Log::stderr()).await
}

pub async fn serve_with_log(cfg: Config, listener: TcpListener, log: Log) -> anyhow::Result<()> {
    let (changes, _) = broadcast::channel(WATCH_BACKLOG);
    let base = Ctx { log: log.clone(), changes, watching: Arc::default(), dirty: None };
    // Every task this spawns ends with it, also when the caller drops (aborts) it: a stopped
    // service must not go on answering, sweeping or saving its old data over a newer one's.
    let mut tasks = Vec::new();
    let mut blocks = Vec::new();
    for b in builtin::table(&cfg) {
        let mut cx = base.clone();
        if let Disk::FileAndDir(_, sub) = b.disk() {
            b.open(cfg.data.as_ref().map(|d| d.join(sub)), &log);
        }
        match (b.disk(), &cfg.data) {
            (Disk::File(file) | Disk::FileAndDir(file, _), Some(dir)) => {
                load(&*b, dir, file, &log);
                let n = Arc::new(Notify::new());
                cx.dirty = Some(n.clone());
                tasks.push(Ends(tokio::spawn(saver(b.clone(), dir.clone(), file, n, log.clone()))));
                cx.mark(); // the load may have expired rows
            }
            (Disk::File(_) | Disk::FileAndDir(..), None) => {}
            (Disk::Dir(sub), data) => b.open(data.as_ref().map(|d| d.join(sub)), &log),
        }
        if let Some(t) = b.clone().spawn(cx.clone()) {
            tasks.push(Ends(t));
        }
        blocks.push(Mounted { b, cx });
    }
    let _tasks = tasks;
    let held = Held::open(cfg.data.clone());
    accept_loop(Arc::new(Entry { cx: base, blocks, data: cfg.data.clone(), held }), listener).await
}

async fn accept_loop(e: Arc<Entry>, listener: TcpListener) -> anyhow::Result<()> {
    // Dropped with the loop: every open connection is then aborted.
    let mut conns = tokio::task::JoinSet::new();
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            // Reap the finished ones so the set does not grow.
            Some(_) = conns.join_next(), if !conns.is_empty() => continue,
        };
        // A failed accept (out of file descriptors, a connection reset before it was taken) is
        // for now only: the service keeps listening. Only an abort or a drop ends it.
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(err) => {
                e.cx.log.emit("accept_failed", json!({"kind": format!("{:?}", err.kind())}));
                tokio::time::sleep(ACCEPT_PAUSE).await;
                continue;
            }
        };
        let e = e.clone();
        conns.spawn(async move {
            let svc = service_fn(move |req| {
                let e = e.clone();
                async move { Ok::<_, Infallible>(route(&e, req).await) }
            });
            let _ = http1::Builder::new().serve_connection(TokioIo::new(stream), svc).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[tokio::test]
    async fn a_watcher_that_falls_behind_is_hung_up_on() {
        let (tx, sub) = broadcast::channel(WATCH_BACKLOG);
        for i in 0..=WATCH_BACKLOG {
            tx.send(i.to_string()).unwrap();
        }
        drop(tx);
        let lines: Arc<Mutex<Vec<Value>>> = Arc::default();
        let sink = lines.clone();
        let log = Log::new(move |v| sink.lock().unwrap().push(v.clone()));
        let (out, mut body) = mpsc::channel(16);
        let task = tokio::spawn(watcher(sub, out, Arc::new(AtomicUsize::new(1)), log));
        let mut frames = vec![];
        while let Ok(Some(f)) = tokio::time::timeout(Duration::from_secs(2), body.recv()).await {
            frames.push(f);
        }
        assert_eq!(frames, [Bytes::from_static(HELLO)]);
        task.await.unwrap();
        let last = lines.lock().unwrap().last().cloned().unwrap();
        assert_eq!((last["event"].as_str(), last["watching"].as_u64(), last["lagged"].as_bool()), (Some("watch_closed"), Some(0), Some(true)));
    }
}
