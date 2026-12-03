//! The local admin socket (spec §6.5): `<data>/admin.sock`, mode 0600, one request line and one
//! reply line per connection. The server half runs inside the relay; `call` and `issue_key` are
//! the client half the subcommands use.
//!
//! A new key is made in the client process: only its join hash crosses the socket, so the root
//! of the key never reaches the relay process (§7.4).
//!
//! The admin socket exists only on unix. Elsewhere (Windows) this module keeps the same names with
//! nothing behind them: `Server::bind` opens nothing, `serve` serves nothing, and `call` /
//! `issue_key` fail saying the admin socket is not available on this system.

use std::collections::HashSet;
use std::fmt;
#[cfg(unix)]
use std::io;
use std::net::SocketAddr;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(unix)]
use std::sync::Mutex;
#[cfg(unix)]
use std::time::Duration;

use anyhow::Result;
#[cfg(unix)]
use anyhow::{bail, Context};
use rapp_net::log::Log;
#[cfg(unix)]
use rapp_net::log::Lvl;
#[cfg(unix)]
use rapp_wire::line::{err, ok, read_json, write_json};
#[cfg(unix)]
use rapp_wire::msg::is_valid_id;
#[cfg(unix)]
use rapp_wire::join_hash;
use rapp_wire::{Fp, Key};
#[cfg(unix)]
use serde::Deserialize;
#[cfg(unix)]
use serde_json::json;
use serde_json::Value;
#[cfg(unix)]
use tokio::io::BufReader;
#[cfg(unix)]
use tokio::net::{UnixListener, UnixStream};

use crate::audit::Audit;
use crate::config::Config;
#[cfg(unix)]
use crate::config::Enroll;
#[cfg(unix)]
use crate::store::{is_user_id, InviteError, DEFAULT};
use crate::store::{Registry, Revoked};

#[cfg(unix)]
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const SOCKET: &str = "admin.sock";

#[cfg(unix)]
/// A request line longer than this is refused.
const MAX_REQUEST: usize = 8192;
#[cfg(unix)]
/// The request line has to arrive within this.
const REQUEST_WAIT: Duration = Duration::from_secs(5);
#[cfg(unix)]
/// A reply line may be long (`devices` lists every device).
const MAX_REPLY: usize = 4 << 20;
#[cfg(unix)]
/// How long `call` waits for the whole exchange.
const CALL_WAIT: Duration = Duration::from_secs(10);

#[cfg(unix)]
const BAD_REQUEST: &str = "bad request";
/// The admin API's version in `info` (spec 2026-12-03 multi-user §8.5; 1 was the single-key relay).
#[cfg(unix)]
const API: u32 = 2;
/// The most audit records one `audit` reply carries (the newest ones).
#[cfg(unix)]
const MAX_AUDIT: usize = 10_000;
#[cfg(unix)]
const NOT_FOUND: &str = "not found";

pub fn socket_path(data: &Path) -> PathBuf {
    data.join(SOCKET)
}

/// Nothing answers on the admin socket: it is missing, or connecting to it failed.
#[derive(Debug)]
pub struct NotRunning(pub PathBuf);

impl fmt::Display for NotRunning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "relay 没在运行（{} 连不上）", self.0.display())
    }
}

impl std::error::Error for NotRunning {}

#[cfg(unix)]
/// One request to the relay serving `data`, and its reply. A relay that is not running is a
/// `NotRunning` error.
pub async fn call(data: &Path, req: Value) -> Result<Value> {
    let path = socket_path(data);
    // Only "no such socket" and "nobody listening" mean not running; a permission error (the wrong
    // uid under `docker exec -u`) must not read as "down".
    let st = match UnixStream::connect(&path).await {
        Ok(st) => st,
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
            return Err(NotRunning(path).into())
        }
        Err(e) => return Err(e).with_context(|| format!("connect {}", path.display())),
    };
    let exchange = async {
        let (r, mut w) = st.into_split();
        write_json(&mut w, &req).await?;
        read_json(&mut BufReader::new(r), MAX_REPLY).await
    };
    tokio::time::timeout(CALL_WAIT, exchange).await.context("no reply on the admin socket")?.context("admin reply")
}

#[cfg(unix)]
/// What `key` (`rotate: false`) and `rotate-key` (`rotate: true`) do: makes a new key for the relay
/// serving `data` and stores its join hash there. `None`: a key was set before and `rotate` is
/// false (a key is shown only once).
pub async fn issue_key(data: &Path, rotate: bool) -> Result<Option<Key>> {
    let info = call(data, json!({"cmd": "info"})).await?;
    if info["ok"] != true {
        bail!("info: {}", info["error"]);
    }
    if !rotate && info["has_key"] == true {
        return Ok(None);
    }
    let fp: Fp = info["fp"].as_str().context("info: no fp")?.parse()?;
    let key = Key::new_for_relay(&fp);
    let v = call(data, json!({"cmd": "set_join", "hash": join_hash(&key.join()), "rotate": rotate})).await?;
    match v["error"].as_str() {
        _ if v["ok"] == true => Ok(Some(key)),
        Some("key exists") => Ok(None),
        Some("multi-user") => bail!("已经是多用户模式，请用 rapprelay-admin 开通和重置用户"),
        _ => bail!("set_join: {}", v["error"]),
    }
}

#[cfg(unix)]
/// `rapp-relay api`: every line of `input` is one admin request, sent to the relay serving `data`;
/// its reply goes to `out` as one line. A line that is not a JSON object, or is too long, gets
/// `bad request` and the next line is read; a relay that cannot be reached gets the error as the reply.
pub async fn forward<R, W>(data: &Path, input: R, mut out: W) -> Result<()>
where
    R: tokio::io::AsyncBufRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let mut lines = input.split(b'\n');
    while let Some(line) = lines.next_segment().await? {
        let text = String::from_utf8_lossy(&line);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(text) {
            Ok(v) if v.is_object() && line.len() <= MAX_REQUEST => match call(data, v).await {
                Ok(r) => r,
                Err(e) => err(&format!("{e:#}")),
            },
            _ => err(BAD_REQUEST),
        };
        let mut b = serde_json::to_vec(&reply)?;
        b.push(b'\n');
        out.write_all(&b).await?;
        out.flush().await?;
    }
    Ok(())
}

#[cfg_attr(not(unix), allow(dead_code))]
/// What the admin commands need from the running relay.
pub(crate) trait Control: Send + Sync {
    fn registry(&self) -> &Registry;
    fn config(&self) -> &Config;
    /// Distinct devices of `tenant` with a live enrolled connection.
    fn online_of(&self, tenant: &str) -> usize;
    /// `tenant_reset`: the store's reset, then every connection of the tenant is closed (code 4).
    fn tenant_reset(&self, tenant: &str, id: &str, seal: &str) -> Result<(String, usize), crate::store::InviteError>;
    /// `tenant_remove`: revokes and cuts off every device; how many (None: no such tenant).
    fn tenant_remove(&self, tenant: &str) -> Result<Option<usize>>;
    fn audit(&self) -> &Audit;
    fn log(&self) -> &Log;
    /// Fingerprints with a live enrolled connection.
    fn online_fps(&self) -> HashSet<Fp>;
    fn enroll_open(&self) -> bool;
    fn set_enroll_open(&self, open: bool);
    /// Revokes and cuts off `fp` (audited there); `changed` is false when nothing changed.
    fn revoke(&self, fp: &Fp) -> Revoked;
    /// Frees `id` in the registry and in the live table; the device it belonged to, if any.
    fn unbind(&self, id: &str) -> Result<Option<Fp>>;
    /// `rotate-key`'s change: marks every device stale, then stores `hash`, as one step with every
    /// enrollment (none checks the old key and enrolls after the marking). How many it marked.
    fn rotate_join(&self, hash: &str) -> Result<usize>;
    /// Closes every enrolled connection of `tenant` (code 4, `key changed`) and takes it out of the
    /// live tables.
    fn key_changed(&self, tenant: &str);
}

#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) struct Ctx {
    pub data: PathBuf,
    pub fp: Fp,
    pub listen: SocketAddr,
    /// The TCP port actually bound (None: `tcp` is off).
    pub tcp: Option<SocketAddr>,
    pub enroll_from_env: bool,
    pub relay: Arc<dyn Control>,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum Cmd {
    Info {},
    SetJoin {
        hash: String,
        #[serde(default)]
        rotate: bool,
    },
    Devices {
        #[serde(default)]
        tenant: Option<String>,
    },
    Revoke {
        target: String,
    },
    Unbind {
        id: String,
    },
    Enroll {
        state: Enroll,
    },
    TenantGet {
        tenant: String,
    },
    TenantInvite {
        tenant: String,
        id: String,
        seal: String,
    },
    TenantReset {
        tenant: String,
        id: String,
        seal: String,
    },
    TenantRemove {
        tenant: String,
    },
    Tenants {},
    Audit {
        #[serde(default)]
        since: Option<String>,
        #[serde(default)]
        tenant: Option<String>,
        #[serde(default)]
        event: Option<String>,
        #[serde(default)]
        id: Option<String>,
    },
}

#[cfg(unix)]
/// A request: the command, and who sent it (`by`, optional on any command: recorded as given in the
/// audit of a change, never checked; the real identity is whoever could log in over SSH).
fn parse_request(v: Value) -> Option<(Cmd, Option<String>)> {
    let Value::Object(mut m) = v else { return None };
    let by = match m.remove("by") {
        None => None,
        Some(Value::String(s)) if s.len() <= 64 && !s.chars().any(char::is_control) => Some(s),
        Some(_) => return None,
    };
    let cmd = serde_json::from_value::<Cmd>(Value::Object(m)).ok()?;
    Some((cmd, by))
}

#[cfg(unix)]
/// The listening admin socket. Dropping it stops serving and removes the socket file.
pub(crate) struct Server {
    path: PathBuf,
    listener: Option<UnixListener>,
    task: Option<tokio::task::JoinHandle<()>>,
}

#[cfg(unix)]
impl Server {
    /// Binds `<data>/admin.sock` (0600). A socket another relay answers on is an error; a file
    /// left behind by one that is gone is replaced.
    pub(crate) async fn bind(data: &Path) -> Result<Server> {
        let path = socket_path(data);
        if path.symlink_metadata().is_ok() {
            if UnixStream::connect(&path).await.is_ok() {
                bail!("another relay is using {}", path.display());
            }
            std::fs::remove_file(&path).with_context(|| format!("remove stale {}", path.display()))?;
        }
        let listener = UnixListener::bind(&path).with_context(|| format!("bind {}", path.display()))?;
        let server = Server { path, listener: Some(listener), task: None };
        std::fs::set_permissions(&server.path, std::fs::Permissions::from_mode(0o600))
            .with_context(|| format!("chmod {}", server.path.display()))?;
        Ok(server)
    }

    pub(crate) fn serve(&mut self, ctx: Ctx) {
        let Some(listener) = self.listener.take() else { return };
        let ctx = Arc::new(Handler { ctx, lock: Mutex::new(()) });
        self.task = Some(tokio::spawn(async move {
            while let Ok((st, _)) = listener.accept().await {
                tokio::spawn(connection(ctx.clone(), st));
            }
        }));
    }
}

#[cfg(unix)]
impl Drop for Server {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
        self.listener = None;
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(unix)]
async fn connection(h: Arc<Handler>, st: UnixStream) {
    let (r, mut w) = st.into_split();
    let mut r = BufReader::new(r);
    let reply = match tokio::time::timeout(REQUEST_WAIT, read_json(&mut r, MAX_REQUEST)).await {
        Err(_) => return,
        Ok(Err(_)) => err(BAD_REQUEST),
        Ok(Ok(v)) => match parse_request(v) {
            Some((cmd, by)) => h.handle(cmd, by.as_deref()),
            None => err(BAD_REQUEST),
        },
    };
    let _ = write_json(&mut w, &reply).await;
}

#[cfg(unix)]
struct Handler {
    ctx: Ctx,
    /// One `set_join` or `enroll` at a time: each is a check-then-write.
    lock: Mutex<()>,
}

#[cfg(unix)]
impl Handler {
    fn relay(&self) -> &dyn Control {
        &*self.ctx.relay
    }

    fn handle(&self, cmd: Cmd, by: Option<&str>) -> Value {
        match cmd {
            Cmd::Info {} => self.info(),
            Cmd::SetJoin { hash, rotate } => self.set_join(&hash, rotate),
            Cmd::Devices { tenant } => self.devices(tenant.as_deref()),
            Cmd::Revoke { target } => self.revoke(&target),
            Cmd::Unbind { id } => self.unbind(&id),
            Cmd::Enroll { state } => self.enroll(state),
            Cmd::TenantGet { tenant } => self.tenant_get(&tenant),
            Cmd::TenantInvite { tenant, id, seal } => self.tenant_invite(&tenant, &id, &seal, by),
            Cmd::TenantReset { tenant, id, seal } => self.tenant_reset(&tenant, &id, &seal, by),
            Cmd::TenantRemove { tenant } => self.tenant_remove(&tenant, by),
            Cmd::Tenants {} => self.tenants(),
            Cmd::Audit { since, tenant, event, id } => self.audit(since.as_deref(), tenant.as_deref(), event.as_deref(), id.as_deref()),
        }
    }

    /// Checks the three 64-hex arguments of `tenant_invite` / `tenant_reset` (§8.5).
    fn check_invite(tenant: &str, id: &str, seal: &str) -> Option<Value> {
        if !is_user_id(tenant) {
            return Some(err("bad tenant"));
        }
        if !is_user_id(id) {
            return Some(err("bad id"));
        }
        if !is_user_id(seal) {
            return Some(err("bad seal"));
        }
        None
    }

    fn invite_error(&self, what: &str, e: InviteError) -> Value {
        match e {
            InviteError::NoTenant => err("no tenant"),
            InviteError::IdInUse => err("id in use"),
            InviteError::Active => err("tenant active"),
            InviteError::Limit => {
                self.relay().audit().event("limit", json!({"what": "max_tenants"}), false);
                err("limit")
            }
            InviteError::Io(e) => self.failed(what, anyhow::anyhow!(e)),
        }
    }

    fn tenant_get(&self, tenant: &str) -> Value {
        if !is_user_id(tenant) {
            return err("bad tenant");
        }
        let Some(info) = self.relay().registry().tenant_get(tenant) else { return ok(json!({"state": "none"})) };
        let online = self.relay().online_of(tenant);
        let mut v = json!({"state": info.state, "devices": info.devices, "online": online});
        if info.state == "pending" {
            v["expires"] = info.expires.into();
        }
        ok(v)
    }

    fn tenant_invite(&self, tenant: &str, id: &str, seal: &str, by: Option<&str>) -> Value {
        if let Some(e) = Self::check_invite(tenant, id, seal) {
            return e;
        }
        let cfg = self.relay().config();
        let ttl = Duration::from_secs(u64::from(cfg.activate.ttl_hours) * 3600);
        match self.relay().registry().invite(tenant, id, seal, ttl, cfg.limits.max_tenants) {
            Ok(expires) => {
                self.relay().audit().user(tenant, "tenant_invite", json!({"expires": expires, "by": by}), true);
                ok(json!({"expires": expires}))
            }
            Err(e) => self.invite_error("tenant_invite", e),
        }
    }

    fn tenant_reset(&self, tenant: &str, id: &str, seal: &str, by: Option<&str>) -> Value {
        if let Some(e) = Self::check_invite(tenant, id, seal) {
            return e;
        }
        match self.relay().tenant_reset(tenant, id, seal) {
            Ok((expires, stale)) => {
                self.relay().audit().user(tenant, "tenant_reset", json!({"expires": expires, "stale": stale, "by": by}), true);
                ok(json!({"expires": expires, "stale": stale}))
            }
            Err(e) => self.invite_error("tenant_reset", e),
        }
    }

    fn tenant_remove(&self, tenant: &str, by: Option<&str>) -> Value {
        if !is_user_id(tenant) {
            return err("bad tenant");
        }
        match self.relay().tenant_remove(tenant) {
            Ok(Some(n)) => {
                // The tenant's directory is gone by now: the line lands in the relay's audit, naming the tenant.
                self.relay().audit().user(tenant, "tenant_remove", json!({"revoked": n, "by": by}), true);
                ok(json!({"revoked": n}))
            }
            Ok(None) => err("no tenant"),
            Err(e) => self.failed("tenant_remove", e),
        }
    }

    fn tenants(&self) -> Value {
        let list: Vec<Value> = self
            .relay()
            .registry()
            .tenants()
            .into_iter()
            .map(|i| json!({"t": i.t, "state": i.state, "devices": i.devices, "online": self.relay().online_of(&i.t)}))
            .collect();
        ok(json!({"tenants": list}))
    }

    fn audit(&self, since: Option<&str>, tenant: Option<&str>, event: Option<&str>, id: Option<&str>) -> Value {
        if tenant.is_some_and(|t| t != "relay" && !crate::store::is_tenant(t)) {
            return err("bad tenant");
        }
        let since = match since.map(|s| crate::audit::parse_since(s, std::time::SystemTime::now())) {
            Some(Err(_)) => return err("bad since"),
            Some(Ok(t)) => Some(t),
            None => None,
        };
        // No tenant: every directory; "relay": the relay's own; a user id: that user's.
        let read = match tenant {
            None => crate::audit::read(&self.ctx.data, since, id, event),
            Some("relay") => crate::audit::read_in(&self.ctx.data, None, since, id, event),
            Some(t) => crate::audit::read_in(&self.ctx.data, Some(t), since, id, event),
        };
        match read {
            Ok(mut v) => {
                let truncated = v.len() > MAX_AUDIT;
                if truncated {
                    v.drain(..v.len() - MAX_AUDIT);
                }
                ok(json!({"records": v, "truncated": truncated}))
            }
            Err(e) => self.failed("audit", e),
        }
    }

    /// Logs a failed write and turns it into the reply.
    fn failed(&self, what: &str, e: anyhow::Error) -> Value {
        let error = format!("{e:#}");
        self.relay().log().event(Lvl::Error, "admin_failed", json!({"cmd": what, "error": error}));
        err(&error)
    }

    fn info(&self) -> Value {
        let r = self.relay();
        let cfg = r.config();
        ok(json!({
            "version": VERSION,
            "api": API,
            "fp": self.ctx.fp.to_string(),
            "listen": self.ctx.listen.to_string(),
            "tcp": self.ctx.tcp.map_or("off".to_string(), |a| a.to_string()),
            "tcp_relay": self.ctx.tcp.is_some() && cfg.tcp_relay,
            "ttl_hours": cfg.activate.ttl_hours,
            "has_key": r.registry().join_hash().is_some(),
            "tenants": r.registry().tenant_count(),
            "enroll": if r.enroll_open() { "open" } else { "closed" },
            "devices": r.registry().count(),
            "online": r.online_fps().len(),
        }))
    }

    fn set_join(&self, hash: &str, rotate: bool) -> Value {
        if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return err("bad hash");
        }
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let reg = self.relay().registry();
        // The single key lives in `users/default`; a relay of users (no default) has no single key.
        if !reg.has_tenant(DEFAULT) && reg.tenant_count() > 0 {
            return err("multi-user");
        }
        if rotate && reg.join_hash().is_none() {
            return err("no key");
        }
        if !rotate && reg.join_hash().is_some() {
            return err("key exists");
        }
        if !rotate {
            if let Err(e) = reg.set_join_hash(hash) {
                return self.failed("set_join", e);
            }
            self.relay().audit().user(DEFAULT, "key", json!({"hash": &hash[..8]}), true);
            return ok(json!({}));
        }
        // Every device has to enter the new key.
        let n = match self.relay().rotate_join(hash) {
            Ok(n) => n,
            Err(e) => return self.failed("set_join", e),
        };
        self.relay().key_changed(DEFAULT);
        self.relay().audit().user(DEFAULT, "rotate_key", json!({"hash": &hash[..8], "stale": n}), true);
        ok(json!({}))
    }

    fn devices(&self, tenant: Option<&str>) -> Value {
        if tenant.is_some_and(|t| !crate::store::is_tenant(t)) {
            return err("bad tenant");
        }
        let online = self.relay().online_fps();
        let reg = self.relay().registry();
        let all = match tenant {
            Some(t) => reg.list_tenant(t),
            None => reg.list(),
        };
        let list: Vec<Value> = all
            .into_iter()
            .map(|d| {
                json!({
                    "tenant": d.tenant,
                    "fp": d.fp.to_string(),
                    "id": d.id,
                    "enrolled_at": d.enrolled_at,
                    "last_seen": d.last_seen,
                    "revoked": d.revoked,
                    "stale": d.stale,
                    "online": online.contains(&d.fp),
                })
            })
            .collect();
        ok(json!({"devices": list}))
    }

    fn revoke(&self, target: &str) -> Value {
        let fp = match resolve(self.relay().registry(), target) {
            Ok(fp) => fp,
            Err(e) => return err(e),
        };
        // Already revoked (false) is fine: the device is out either way.
        // A failed save does not undo it: the device is out now, and the reply says it is not saved.
        match self.relay().revoke(&fp).save_error {
            None => ok(json!({"fp": fp.to_string()})),
            Some(e) => self.failed("revoke", anyhow::anyhow!(e).context("applied but not saved")),
        }
    }

    fn unbind(&self, id: &str) -> Value {
        if !is_valid_id(id) {
            return err(NOT_FOUND);
        }
        match self.relay().unbind(id) {
            Ok(Some(fp)) => {
                self.relay().audit().event("unbind", json!({"id": id, "fp": fp.to_string()}), true);
                ok(json!({}))
            }
            Ok(None) => err(NOT_FOUND),
            Err(e) => self.failed("unbind", e),
        }
    }

    /// Applies the state first, then saves it to `config.json`: closing enrollment must work even
    /// when the file cannot be written (a read-only volume, say). A failed save is reported, but
    /// the running relay keeps the new state.
    fn enroll(&self, state: Enroll) -> Value {
        let _one = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let open = state == Enroll::Open;
        self.relay().set_enroll_open(open);
        let ev = if open { "enroll_open" } else { "enroll_close" };
        self.relay().audit().event(ev, json!({}), true);
        if let Err(e) = persist_enroll(&self.ctx.data, state) {
            return self.failed("enroll", e.context("applied but not saved"));
        }
        ok(json!({"env_overrides": self.ctx.enroll_from_env}))
    }
}

#[cfg(unix)]
/// A `revoke` target: an ID (9 digits), or a fingerprint or a prefix of one (8 to 64 hex digits,
/// either case) that matches exactly one device. Anything else names no device: `not found`.
fn resolve(reg: &Registry, target: &str) -> Result<Fp, &'static str> {
    let t = target.trim();
    if is_valid_id(t) {
        return reg.by_id(t).map(|d| d.fp).ok_or(NOT_FOUND);
    }
    let prefix = t.to_ascii_lowercase();
    if !(8..=64).contains(&prefix.len()) || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(NOT_FOUND);
    }
    let mut found = reg.list().into_iter().map(|d| d.fp).filter(|fp| fp.to_string().starts_with(&prefix));
    match (found.next(), found.next()) {
        (Some(fp), None) => Ok(fp),
        (None, _) => Err(NOT_FOUND),
        (Some(_), Some(_)) => Err("ambiguous"),
    }
}

#[cfg(unix)]
/// Sets `enroll` in `<data>/config.json` and leaves every other item as it was. A missing file
/// is created (0600); an existing one keeps its mode.
fn persist_enroll(data: &Path, state: Enroll) -> Result<()> {
    let path = data.join("config.json");
    let (mut v, mode) = match std::fs::read(&path) {
        Ok(b) => {
            let v: Value = serde_json::from_slice(&b).with_context(|| format!("parse {}", path.display()))?;
            (v, Some(std::fs::metadata(&path)?.permissions().mode() & 0o777))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (json!({}), None),
        Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
    };
    let Value::Object(items) = &mut v else { bail!("{} is not a JSON object", path.display()) };
    items.insert("enroll".into(), serde_json::to_value(state)?);
    let mut bytes = serde_json::to_vec_pretty(&v)?;
    bytes.push(b'\n');
    rapp_net::config::write_private(&path, &bytes)?;
    if let Some(mode) = mode.filter(|m| *m != 0o600) {
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))
            .with_context(|| format!("chmod {}", path.display()))?;
    }
    Ok(())
}

// The stand-in on systems without unix sockets: the same names, nothing behind them.

#[cfg(not(unix))]
fn unavailable(data: &Path) -> anyhow::Error {
    anyhow::anyhow!("the admin socket is not available on this system ({})", socket_path(data).display())
}

/// One request to the relay serving `data`, and its reply. On this system there is no admin
/// socket: always an error.
#[cfg(not(unix))]
pub async fn call(data: &Path, _req: Value) -> Result<Value> {
    Err(unavailable(data))
}

/// What `key` and `rotate-key` do on unix. On this system there is no admin socket: always an
/// error.
#[cfg(not(unix))]
pub async fn issue_key(data: &Path, _rotate: bool) -> Result<Option<Key>> {
    Err(unavailable(data))
}

/// No admin socket on this system: binding opens nothing and serving serves nothing.
#[cfg(not(unix))]
pub(crate) struct Server;

#[cfg(not(unix))]
impl Server {
    pub(crate) async fn bind(_data: &Path) -> Result<Server> {
        Ok(Server)
    }

    pub(crate) fn serve(&mut self, _ctx: Ctx) {}
}

/// Nothing to stop or remove. The relay's stop drops the server the same way on every system, and
/// without this impl that `drop(admin)` would be a drop of a value with nothing to drop.
#[cfg(not(unix))]
impl Drop for Server {
    fn drop(&mut self) {}
}
