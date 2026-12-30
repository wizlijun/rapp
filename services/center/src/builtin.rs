//! A builtin: one service inside `rapp-center`, under its own prefix (`/<name>/v1/…`), with its own
//! file or directory in the data directory. Adding one is a line in [`table`].

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use hyper::body::Incoming;
use hyper::{Request, Response};
use serde_json::{json, Map, Value};
use tokio::task::JoinHandle;

use crate::devices::DevicesBlock;
use crate::entry::{Body, Ctx};
use crate::gather::GatherBlock;
use crate::inputs::InputsBlock;
use crate::pins::PinsBlock;
use crate::pos::PosBlock;
use crate::prefs::PrefsBlock;
use crate::rules::RulesBlock;
use crate::state::StateBlock;
use crate::web::{is_store, new_store};
use crate::who::WhoBlock;
use crate::{disk, Config, Log};

pub(crate) type Fut<'a> = Pin<Box<dyn Future<Output = Response<Body>> + Send + 'a>>;

/// Where a builtin keeps its data in the data directory.
pub(crate) enum Disk {
    /// One file, such as `"state.json"`, saved whole by the entry about a second after a change
    /// ([`Builtin::save`]) and read back at start ([`Builtin::load`]).
    File(&'static str),
    /// A directory of its own, such as `"inputs"`, which the builtin reads in [`Builtin::open`]
    /// and writes itself (atomic or append-only writes).
    Dir(&'static str),
    /// Both: a file as [`Disk::File`], and a directory opened before the file is loaded.
    FileAndDir(&'static str, &'static str),
}

impl Disk {
    /// Its names in the data directory.
    pub(crate) fn paths(&self) -> Vec<&'static str> {
        match *self {
            Disk::File(p) | Disk::Dir(p) => vec![p],
            Disk::FileAndDir(f, d) => vec![f, d],
        }
    }
}

pub(crate) trait Builtin: Send + Sync + 'static {
    /// Its prefix, and its `name` in `/v1/routes`.
    fn name(&self) -> &'static str;
    /// The version of its API, in `/v1/routes`.
    fn version(&self) -> u32;
    /// More fields of its entry in `/v1/routes`, besides `name`, `kind` and `v`. None by default.
    fn route_extra(&self) -> Map<String, Value> {
        Map::new()
    }
    /// Its file or directory in the data directory.
    fn disk(&self) -> Disk;
    /// `rest` starts with `/v1/`: `/state/v1/queue` comes as `/v1/queue`, the old paths at the
    /// root as they are.
    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a>;
    /// [`Disk::File`]: all of it, serialized for its file (under its own lock).
    fn save(&self) -> serde_json::Result<Vec<u8>> {
        Ok(Vec::new())
    }
    /// [`Disk::File`]: takes back what [`Builtin::save`] wrote. Err: why (a kind, never the contents).
    fn load(&self, _bytes: &[u8]) -> Result<(), String> {
        Ok(())
    }
    /// [`Disk::Dir`]: takes back its directory once, before anything is served; None without a
    /// data directory (it then keeps everything in memory).
    fn open(&self, _dir: Option<PathBuf>, _log: &Log) {}
    /// What it keeps, in bytes, when there is no data directory: its serialized size.
    fn mem_size(&self) -> u64 {
        self.save().map_or(0, |b| b.len() as u64)
    }
    /// The store the service is known by (only `prefs` gives one): backups and apps go by it.
    fn store(&self) -> Option<String> {
        None
    }
    /// Its own background work, ended with the service. None by default.
    fn spawn(self: Arc<Self>, _cx: Ctx) -> Option<JoinHandle<()>> {
        None
    }
}

/// Every builtin, in the order `/v1/routes` lists them.
pub(crate) fn table(cfg: &Config) -> Vec<Arc<dyn Builtin>> {
    vec![
        Arc::new(StateBlock::new(cfg.keep_days, cfg.keep_events)),
        Arc::new(PrefsBlock::new()),
        Arc::new(DevicesBlock::new()),
        Arc::new(InputsBlock::new()),
        Arc::new(GatherBlock::new()),
        Arc::new(PinsBlock::new()),
        Arc::new(RulesBlock::new()),
        Arc::new(PosBlock::new()),
        Arc::new(WhoBlock::new()),
    ]
}

/// The `meta.json` of a builtin's directory: its fields, with a valid `store`. Made (with a new
/// store) when there is none; one that cannot be read or parsed is moved aside first.
pub(crate) fn open_meta(dir: &Path, log: &Log, block: &str) -> Map<String, Value> {
    const META: &str = "meta.json";
    let why = match disk::read(dir, META) {
        Ok(None) => None,
        Ok(Some(bytes)) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(m)) if m.get("store").and_then(Value::as_str).is_some_and(is_store) => return m,
            _ => Some("parse".to_string()),
        },
        Err(why) => Some(why),
    };
    if let Some(why) = why {
        disk::move_aside(dir, META);
        log.emit("load_failed", json!({"block": block, "kind": why}));
    }
    let mut m = Map::new();
    m.insert("store".into(), json!(new_store()));
    write_meta(dir, &m, log, block);
    m
}

/// Writes `meta.json`; a failure is logged only (the store then changes at the next start).
pub(crate) fn write_meta(dir: &Path, meta: &Map<String, Value>, log: &Log, block: &str) -> bool {
    let bytes = serde_json::to_vec(meta).unwrap_or_default();
    match disk::write(dir, "meta.json", &bytes) {
        Ok(_) => true,
        Err(e) => {
            log.emit("save_failed", json!({"block": block, "kind": format!("{:?}", e.kind())}));
            false
        }
    }
}
