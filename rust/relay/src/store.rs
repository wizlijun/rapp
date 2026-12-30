//! The registry (spec 2026-12-03 relay multi-user §8.1): one directory per user (tenant) under
//! `<data>/users/<id>/` with the user's key hash (`join`), a pending activation
//! (`activation`) and the user's devices (`devices.json`); one global `revoked.json`. The files
//! are the truth; four in-memory indexes (key hash, activation id, device fingerprint, device ID →
//! tenant) are rebuilt from them. Every change reaches the disk before memory, except `seen`
//! (persisted by `flush`) and a revocation (in effect even when its write fails).
//!
//! The relay knows no account: a tenant is a 64-hex user id (or `default`, the single key of
//! a relay that was never given an admin id), and holds only hashes.
use anyhow::{bail, Context, Result};
use rapp_net::config::{read_json, write_json, write_private};
use rapp_net::log::timestamp;
use rapp_wire::fp::Fp;
use rapp_wire::msg::{is_valid_id, DeviceKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The tenant of a relay set up with one key and no admin id (`rapp-relay key`).
pub const DEFAULT: &str = "default";

pub const USERS: &str = "users";
pub const REMOVED: &str = "removed";
pub const REVOKED: &str = "revoked.json";

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Device {
    pub fp: Fp,
    /// The directory the record is in; not written (older files have it, and it is ignored).
    #[serde(default, skip_serializing)]
    pub tenant: String,
    pub id: Option<String>,
    /// RFC 3339 UTC.
    pub enrolled_at: String,
    pub revoked: bool,
    /// RFC 3339 UTC; shown as "last online" by `rapp-relay devices`.
    #[serde(default)]
    pub last_seen: Option<String>,
    /// The tenant's key changed after it enrolled: it has to enroll again with the new one, and keeps
    /// its ID meanwhile. Never set on a revoked device.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stale: bool,
    /// The device enrolled with another tenant's key and lives there now; this record (always
    /// `revoked`) only keeps it in this tenant's revocation list. Not a global revocation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub moved: bool,
    /// What the device said it is in its first `register` that said (`set_kind`); never changed after. Moves with the device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<DeviceKind>,
    /// RFC 3339 UTC: when `kind` was written (P4 plan design 1: a computer may `revoke` 72 hours after). Moves with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind_at: Option<String>,
}

/// Why `Registry::find_in` found no one device.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Find {
    /// No such device in the tenant (also: another tenant's, or not an ID or fingerprint at all).
    Unknown,
    /// The prefix fits more than one.
    Ambiguous,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Bind {
    New,
    Same,
    Taken,
}

/// The outcome of `Registry::revoke`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revoked {
    /// False when `fp` was unknown or already revoked.
    pub changed: bool,
    /// Why the change could not be saved; it is in effect in memory anyway.
    pub save_error: Option<String>,
}

/// What `enroll` did.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Enrolled {
    New,
    /// Already enrolled here, not stale.
    Same,
    /// Was stale here: enrolled again with the ID it had.
    Again,
    /// Was enrolled in `from` (not revoked): now it is here, with its ID.
    Moved { from: String },
}

/// A pending activation (§8.1). `used` is the key hash it was used for: kept until it expires,
/// so the same request sent again gets the same answer (§8.6).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Activation {
    pub id: String,
    pub seal: String,
    /// RFC 3339 UTC.
    pub expires: String,
    pub used: Option<String>,
}

/// A tenant as the admin API shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TenantInfo {
    pub t: String,
    /// `active` (has a key hash) or `pending` (none: not activated yet, or reset).
    pub state: &'static str,
    /// The pending activation's expiry; None when there is none (or it was used).
    pub expires: Option<String>,
    /// Devices that are not revoked.
    pub devices: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InviteError {
    NoTenant,
    IdInUse,
    Active,
    Limit,
    Io(String),
}

#[derive(Serialize, Deserialize)]
struct Disk {
    version: u32,
    devices: Vec<Device>,
}

#[derive(Serialize, Deserialize, Default)]
struct RevokedDisk {
    version: u32,
    revoked: Vec<RevokedEntry>,
}

#[derive(Serialize, Deserialize, Clone)]
struct RevokedEntry {
    fp: Fp,
    at: String,
}

type Table = BTreeMap<Fp, Device>;

#[derive(Default, Clone)]
struct Tenant {
    join: Option<String>,
    activation: Option<Activation>,
    devices: Table,
    /// `last_seen` changed since the last write.
    dirty: bool,
}

#[derive(Default)]
struct Index {
    join: HashMap<String, String>,
    activation: HashMap<String, String>,
    /// Live records only (not revoked-here tombstones of moved devices, which stay in the old tenant).
    fp: HashMap<Fp, String>,
    /// IDs of devices that are not revoked, to their fingerprint.
    id: HashMap<String, Fp>,
}

struct Inner {
    tenants: BTreeMap<String, Tenant>,
    revoked: BTreeMap<Fp, String>,
    revoked_dirty: bool,
    index: Index,
}

pub struct Registry {
    data: PathBuf,
    inner: Mutex<Inner>,
    /// Tenant directories that could not be read at startup and were set aside as `<id>.bad`.
    bad: Vec<(String, String)>,
}

/// True for a user id the admin API accepts: 64 lowercase hex digits.
pub fn is_user_id(t: &str) -> bool {
    t.len() == 64 && t.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A tenant directory name: a user id or `default`.
pub fn is_tenant(t: &str) -> bool {
    t == DEFAULT || is_user_id(t)
}

pub(crate) fn create_private_dir(dir: &Path) -> Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(dir).with_context(|| format!("create {}", dir.display()))?;
    if !dir.is_dir() {
        bail!("{} is not a directory", dir.display());
    }
    Ok(())
}

/// Makes the renames and creations in `dir` durable.
pub(crate) fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(f) = std::fs::File::open(dir) {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn read_join(path: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("read {}", path.display())),
    }
}

fn load_tenant(dir: &Path, name: &str) -> Result<Tenant> {
    let devices_path = dir.join("devices.json");
    let devices = match read_json::<Disk>(&devices_path)? {
        None => Table::new(),
        Some(d) if d.version == 1 => d
            .devices
            .into_iter()
            .map(|mut x| {
                x.tenant = name.to_string();
                (x.fp, x)
            })
            .collect(),
        Some(d) => bail!("{}: unknown version {}", devices_path.display(), d.version),
    };
    let join = read_join(&dir.join("join"))?;
    if let Some(j) = &join {
        if !is_user_id(j) {
            bail!("{}: not a key hash", dir.join("join").display());
        }
    }
    let activation: Option<Activation> = read_json(&dir.join("activation"))?;
    Ok(Tenant { join, activation, devices, dirty: false })
}

impl Inner {
    fn reindex(&mut self) {
        let mut ix = Index::default();
        for (name, t) in &self.tenants {
            if let Some(j) = &t.join {
                ix.join.insert(j.clone(), name.clone());
            }
            if let Some(a) = &t.activation {
                ix.activation.insert(a.id.clone(), name.clone());
            }
            for d in t.devices.values() {
                if d.moved {
                    continue;
                }
                ix.fp.insert(d.fp, name.clone());
                if let (false, Some(id)) = (d.revoked, &d.id) {
                    ix.id.insert(id.clone(), d.fp);
                }
            }
        }
        self.index = ix;
    }

    fn device(&self, fp: &Fp) -> Option<&Device> {
        let t = self.index.fp.get(fp)?;
        self.tenants.get(t)?.devices.get(fp)
    }
}

fn now_ts() -> String {
    timestamp(SystemTime::now())
}

impl Registry {
    /// Opens `<data>/users/` (created if missing) and `<data>/revoked.json`. A tenant directory that
    /// cannot be read is renamed `<name>.bad` (see `bad`); the others are served.
    pub fn open(data: &Path) -> Result<Registry> {
        create_private_dir(data)?;
        let users = data.join(USERS);
        create_private_dir(&users)?;
        let mut tenants = BTreeMap::new();
        let mut bad = Vec::new();
        let mut names: Vec<String> = std::fs::read_dir(&users)
            .with_context(|| format!("read {}", users.display()))?
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| is_tenant(n))
            .collect();
        names.sort();
        for name in names {
            let dir = users.join(&name);
            match load_tenant(&dir, &name) {
                Ok(t) => {
                    tenants.insert(name, t);
                }
                Err(e) => {
                    let mut to = users.join(format!("{name}.bad"));
                    if to.exists() {
                        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                        to = users.join(format!("{name}.{secs}.bad"));
                    }
                    let _ = std::fs::rename(&dir, &to);
                    sync_dir(&users);
                    bad.push((name, format!("{e:#}")));
                }
            }
        }
        let revoked = match read_json::<RevokedDisk>(&data.join(REVOKED))? {
            None => BTreeMap::new(),
            Some(r) if r.version == 1 => r.revoked.into_iter().map(|e| (e.fp, e.at)).collect(),
            Some(r) => bail!("{}: unknown version {}", data.join(REVOKED).display(), r.version),
        };
        let mut inner = Inner { tenants, revoked, revoked_dirty: false, index: Index::default() };
        // A device found live in two tenants (a move whose second write was lost): the newer
        // enrollment wins; the other record becomes the tombstone it was about to be.
        let mut live: HashMap<Fp, (String, String)> = HashMap::new();
        let mut losers = Vec::new();
        for (name, t) in &inner.tenants {
            for d in t.devices.values().filter(|d| !d.moved) {
                match live.get(&d.fp) {
                    Some((_, at)) if *at >= d.enrolled_at => losers.push((name.clone(), d.fp)),
                    Some((other, _)) => {
                        losers.push((other.clone(), d.fp));
                        live.insert(d.fp, (name.clone(), d.enrolled_at.clone()));
                    }
                    None => {
                        live.insert(d.fp, (name.clone(), d.enrolled_at.clone()));
                    }
                }
            }
        }
        for (name, fp) in losers {
            if let Some(d) = inner.tenants.get_mut(&name).and_then(|t| t.devices.get_mut(&fp)) {
                d.moved = true;
                d.revoked = true;
                d.id = None;
                d.stale = false;
            }
            if let Some(t) = inner.tenants.get_mut(&name) {
                t.dirty = true;
            }
        }
        inner.reindex();
        Ok(Registry { data: data.to_path_buf(), inner: Mutex::new(inner), bad })
    }

    /// Tenant directories set aside at startup, with why.
    pub fn bad(&self) -> &[(String, String)] {
        &self.bad
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn dir(&self, t: &str) -> PathBuf {
        self.data.join(USERS).join(t)
    }

    fn write_devices(&self, t: &str, devices: &Table) -> Result<()> {
        let disk = Disk { version: 1, devices: devices.values().cloned().collect() };
        write_json(&self.dir(t).join("devices.json"), &disk)
    }

    fn write_revoked(&self, revoked: &BTreeMap<Fp, String>) -> Result<()> {
        let disk = RevokedDisk {
            version: 1,
            revoked: revoked.iter().map(|(fp, at)| RevokedEntry { fp: *fp, at: at.clone() }).collect(),
        };
        write_json(&self.data.join(REVOKED), &disk)
    }

    /// Applies `f` to a copy of tenant `t`'s devices, writes that copy, and only then makes it the live
    /// one. `f` returns whether it changed anything (no write when not) plus the result.
    fn change<T>(&self, t: &str, f: impl FnOnce(&mut Table) -> Result<(bool, T)>) -> Result<T> {
        let mut g = self.lock();
        let Some(tenant) = g.tenants.get(t) else { bail!("no tenant {}", short(t)) };
        let mut next = tenant.devices.clone();
        let (changed, out) = f(&mut next)?;
        if changed {
            self.write_devices(t, &next)?;
            let tenant = g.tenants.get_mut(t).expect("checked above");
            tenant.devices = next;
            tenant.dirty = false;
            g.reindex();
        }
        Ok(out)
    }

    // ------------------------------------------------------------ devices

    /// The device's live record (in the tenant it belongs to now).
    pub fn get(&self, fp: &Fp) -> Option<Device> {
        self.lock().device(fp).cloned()
    }

    /// The device holding `id` (not revoked), whichever tenant it is in.
    pub fn by_id(&self, id: &str) -> Option<Device> {
        let g = self.lock();
        let fp = g.index.id.get(id)?;
        g.device(fp).cloned()
    }

    /// Every live record of every tenant (revoked ones too; not the tombstones of moved devices).
    pub fn list(&self) -> Vec<Device> {
        let g = self.lock();
        g.tenants.values().flat_map(|t| t.devices.values().filter(|d| !d.moved).cloned()).collect()
    }

    pub fn list_tenant(&self, t: &str) -> Vec<Device> {
        let g = self.lock();
        g.tenants.get(t).map(|t| t.devices.values().filter(|d| !d.moved).cloned().collect()).unwrap_or_default()
    }

    /// Devices that are not revoked, all tenants together.
    pub fn count(&self) -> usize {
        self.lock().tenants.values().map(|t| t.devices.values().filter(|d| !d.revoked).count()).sum()
    }

    pub fn count_tenant(&self, t: &str) -> usize {
        self.lock().tenants.get(t).map_or(0, |t| t.devices.values().filter(|d| !d.revoked).count())
    }

    /// Whether `fp` is in the global revocation list (refused at the handshake whatever key it has).
    pub fn is_revoked(&self, fp: &Fp) -> bool {
        self.lock().revoked.contains_key(fp)
    }

    /// The revocation list tenant `t`'s devices are sent: its own revoked devices, and the ones that
    /// moved to another tenant.
    pub fn revoked_of(&self, t: &str) -> Vec<Fp> {
        let g = self.lock();
        g.tenants.get(t).map(|t| t.devices.values().filter(|d| d.revoked).map(|d| d.fp).collect()).unwrap_or_default()
    }

    /// Every globally revoked fingerprint.
    pub fn revoked(&self) -> Vec<Fp> {
        self.lock().revoked.keys().copied().collect()
    }

    /// Enrolls `fp` in tenant `t`. An error for a revoked fingerprint. A stale device is enrolled
    /// again: no longer stale, with the ID it had. A device that is enrolled in another tenant moves
    /// here with its ID, leaving a tombstone there (§8.2). The new tenant is written first, so a crash
    /// in between leaves the device in both, which `open` settles for the newer record.
    pub fn enroll(&self, fp: Fp, t: &str) -> Result<Enrolled> {
        let mut g = self.lock();
        if g.revoked.contains_key(&fp) {
            bail!("device {fp} is revoked");
        }
        if !g.tenants.contains_key(t) {
            bail!("no tenant {}", short(t));
        }
        let from = g.index.fp.get(&fp).cloned();
        match from.as_deref() {
            Some(f) if f == t => {
                let tenant = g.tenants.get(t).expect("checked");
                let d = tenant.devices.get(&fp).expect("indexed");
                if d.revoked {
                    bail!("device {fp} is revoked");
                }
                if !d.stale {
                    return Ok(Enrolled::Same);
                }
                let mut next = tenant.devices.clone();
                next.get_mut(&fp).expect("indexed").stale = false;
                self.write_devices(t, &next)?;
                let tenant = g.tenants.get_mut(t).expect("checked");
                tenant.devices = next;
                tenant.dirty = false;
                g.reindex();
                Ok(Enrolled::Again)
            }
            other => {
                let old = other.and_then(|f| g.tenants.get(f).and_then(|x| x.devices.get(&fp)).cloned());
                if old.as_ref().is_some_and(|d| d.revoked) {
                    bail!("device {fp} is revoked");
                }
                let d = Device {
                    fp,
                    tenant: t.to_string(),
                    id: old.as_ref().and_then(|d| d.id.clone()),
                    enrolled_at: now_ts(),
                    revoked: false,
                    last_seen: old.as_ref().and_then(|d| d.last_seen.clone()),
                    stale: false,
                    moved: false,
                    kind: old.as_ref().and_then(|d| d.kind),
                    kind_at: old.as_ref().and_then(|d| d.kind_at.clone()),
                };
                let mut next = g.tenants.get(t).expect("checked").devices.clone();
                next.insert(fp, d);
                self.write_devices(t, &next)?;
                {
                    let tenant = g.tenants.get_mut(t).expect("checked");
                    tenant.devices = next;
                    tenant.dirty = false;
                }
                let res = match other {
                    Some(f) => {
                        let f = f.to_string();
                        let mut prev = g.tenants.get(&f).expect("indexed").devices.clone();
                        if let Some(o) = prev.get_mut(&fp) {
                            o.moved = true;
                            o.revoked = true;
                            o.id = None;
                            o.stale = false;
                        }
                        // A failure here is settled at the next start (the newer record wins).
                        let _ = self.write_devices(&f, &prev);
                        g.tenants.get_mut(&f).expect("indexed").devices = prev;
                        Enrolled::Moved { from: f }
                    }
                    None => Enrolled::New,
                };
                g.reindex();
                Ok(res)
            }
        }
    }

    /// Marks every device of `t` that is neither revoked nor stale yet as stale (its key changed);
    /// how many it marked.
    pub fn mark_stale(&self, t: &str) -> Result<usize> {
        self.change(t, |tab| {
            let mut n = 0;
            for d in tab.values_mut().filter(|d| !d.revoked && !d.stale) {
                d.stale = true;
                n += 1;
            }
            Ok((n > 0, n))
        })
    }

    /// Binds `id` to `fp` (enrolled, not revoked). IDs are global: one held in any tenant is taken.
    pub fn bind_id(&self, fp: &Fp, id: &str) -> Result<Bind> {
        let mut g = self.lock();
        let t = match g.device(fp) {
            Some(d) if !d.revoked => d.tenant.clone(),
            Some(_) => bail!("device {fp} is revoked"),
            None => bail!("device {fp} is not enrolled"),
        };
        if let Some(h) = g.index.id.get(id) {
            return Ok(if h == fp { Bind::Same } else { Bind::Taken });
        }
        let mut next = g.tenants[&t].devices.clone();
        if let Some(d) = next.get_mut(fp) {
            d.id = Some(id.to_string());
        }
        self.write_devices(&t, &next)?;
        let tenant = g.tenants.get_mut(&t).expect("indexed");
        tenant.devices = next;
        tenant.dirty = false;
        g.reindex();
        Ok(Bind::New)
    }

    pub fn unbind(&self, id: &str) -> Result<bool> {
        let (fp, t) = {
            let g = self.lock();
            let Some(fp) = g.index.id.get(id).copied() else { return Ok(false) };
            (fp, g.index.fp.get(&fp).cloned().expect("indexed"))
        };
        self.change(&t, |tab| match tab.get_mut(&fp) {
            Some(d) if d.id.as_deref() == Some(id) => {
                d.id = None;
                Ok((true, true))
            }
            _ => Ok((false, false)),
        })
    }

    /// Revokes `fp` everywhere (§8.1: the global list, which the handshake checks) and in its tenant.
    /// Unlike the other mutations this one is applied in memory even when a write fails.
    pub fn revoke(&self, fp: &Fp) -> Revoked {
        let mut g = self.lock();
        let Some(t) = g.index.fp.get(fp).cloned() else { return Revoked { changed: false, save_error: None } };
        let mut next = g.tenants.get(&t).expect("indexed").devices.clone();
        match next.get_mut(fp) {
            Some(d) if !d.revoked => {
                d.revoked = true;
                d.stale = false;
                d.id = None;
            }
            _ => return Revoked { changed: false, save_error: None },
        }
        let mut errors = Vec::new();
        if let Err(e) = self.write_devices(&t, &next) {
            errors.push(format!("{e:#}"));
        }
        let mut revoked = g.revoked.clone();
        revoked.insert(*fp, now_ts());
        if let Err(e) = self.write_revoked(&revoked) {
            errors.push(format!("{e:#}"));
        }
        let save_error = (!errors.is_empty()).then(|| errors.join("; "));
        let tenant = g.tenants.get_mut(&t).expect("indexed");
        tenant.devices = next;
        tenant.dirty |= save_error.is_some();
        g.revoked = revoked;
        g.revoked_dirty = save_error.is_some();
        g.reindex();
        Revoked { changed: true, save_error }
    }

    /// Records `kind` for `fp` (enrolled, live), and `kind_at` now, unless its record has one already: the first one
    /// stays. True when it wrote it.
    pub fn set_kind(&self, fp: &Fp, kind: DeviceKind) -> Result<bool> {
        let t = {
            let g = self.lock();
            match g.device(fp) {
                Some(d) if d.kind.is_some() => return Ok(false),
                Some(d) => d.tenant.clone(),
                None => bail!("device {fp} is not enrolled"),
            }
        };
        self.change(&t, |tab| match tab.get_mut(fp) {
            Some(d) if d.kind.is_none() && !d.moved => {
                d.kind = Some(kind);
                d.kind_at = Some(now_ts());
                Ok((true, true))
            }
            _ => Ok((false, false)),
        })
    }

    /// The one device of tenant `t` that `target` names: its ID (not revoked), or its fingerprint or a prefix of
    /// one (8 to 64 hex digits, either case; revoked ones too). The tombstones of devices that moved away are not
    /// there.
    pub fn find_in(&self, t: &str, target: &str) -> Result<Device, Find> {
        let target = target.trim();
        let g = self.lock();
        let Some(tenant) = g.tenants.get(t) else { return Err(Find::Unknown) };
        if is_valid_id(target) {
            let fp = g.index.id.get(target).ok_or(Find::Unknown)?;
            return tenant.devices.get(fp).filter(|d| !d.moved).cloned().ok_or(Find::Unknown);
        }
        let prefix = target.to_ascii_lowercase();
        if !(8..=64).contains(&prefix.len()) || !prefix.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Find::Unknown);
        }
        let mut found = tenant.devices.values().filter(|d| !d.moved && d.fp.to_string().starts_with(&prefix));
        match (found.next(), found.next()) {
            (Some(d), None) => Ok(d.clone()),
            (None, _) => Err(Find::Unknown),
            (Some(_), Some(_)) => Err(Find::Ambiguous),
        }
    }

    /// Memory only; `flush` persists it.
    pub fn seen(&self, fp: &Fp, at: &str) {
        let mut g = self.lock();
        let Some(t) = g.index.fp.get(fp).cloned() else { return };
        if let Some(tenant) = g.tenants.get_mut(&t) {
            if let Some(d) = tenant.devices.get_mut(fp) {
                d.last_seen = Some(at.to_string());
                tenant.dirty = true;
            }
        }
    }

    pub fn flush(&self) -> Result<()> {
        let mut g = self.lock();
        let mut first_error = None;
        let names: Vec<String> = g.tenants.iter().filter(|(_, t)| t.dirty).map(|(n, _)| n.clone()).collect();
        for n in names {
            let devices = g.tenants[&n].devices.clone();
            match self.write_devices(&n, &devices) {
                Ok(()) => g.tenants.get_mut(&n).expect("listed").dirty = false,
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        if g.revoked_dirty {
            match self.write_revoked(&g.revoked) {
                Ok(()) => g.revoked_dirty = false,
                Err(e) => {
                    first_error.get_or_insert(e);
                }
            }
        }
        first_error.map_or(Ok(()), Err)
    }

    // ------------------------------------------------------------ keys

    /// The tenant whose key hash is `hash`.
    pub fn tenant_of_join(&self, hash: &str) -> Option<String> {
        self.lock().index.join.get(hash).cloned()
    }

    /// Whether any tenant has a key.
    pub fn has_any_join(&self) -> bool {
        !self.lock().index.join.is_empty()
    }

    /// The `default` tenant's key hash (the single-key mode of `rapp-relay key`).
    pub fn join_hash(&self) -> Option<String> {
        self.lock().tenants.get(DEFAULT).and_then(|t| t.join.clone())
    }

    /// Sets the `default` tenant's key hash, creating the tenant if needed.
    pub fn set_join_hash(&self, hash: &str) -> Result<()> {
        self.set_join(DEFAULT, hash)
    }

    fn set_join(&self, t: &str, hash: &str) -> Result<()> {
        let hash = hash.trim();
        let mut g = self.lock();
        if g.index.join.get(hash).is_some_and(|o| o != t) {
            bail!("key hash in use");
        }
        let dir = self.dir(t);
        create_private_dir(&dir)?;
        write_private(&dir.join("join"), format!("{hash}\n").as_bytes())?;
        sync_dir(&dir);
        g.tenants.entry(t.to_string()).or_default().join = Some(hash.to_string());
        g.reindex();
        Ok(())
    }

    // ------------------------------------------------------------ tenants

    pub fn has_tenant(&self, t: &str) -> bool {
        self.lock().tenants.contains_key(t)
    }

    pub fn tenant_count(&self) -> usize {
        self.lock().tenants.len()
    }

    fn info_of(name: &str, t: &Tenant, now: &str) -> TenantInfo {
        let expires = t.activation.as_ref().filter(|a| a.used.is_none() && a.expires.as_str() > now).map(|a| a.expires.clone());
        TenantInfo {
            t: name.to_string(),
            state: if t.join.is_some() { "active" } else { "pending" },
            expires,
            devices: t.devices.values().filter(|d| !d.revoked).count(),
        }
    }

    pub fn tenant_get(&self, t: &str) -> Option<TenantInfo> {
        let g = self.lock();
        let now = now_ts();
        g.tenants.get(t).map(|x| Self::info_of(t, x, &now))
    }

    pub fn tenants(&self) -> Vec<TenantInfo> {
        let g = self.lock();
        let now = now_ts();
        g.tenants.iter().map(|(n, t)| Self::info_of(n, t, &now)).collect()
    }

    fn write_activation(&self, t: &str, a: &Activation) -> Result<()> {
        write_json(&self.dir(t).join("activation"), a)
    }

    /// `tenant_invite` (§8.5): a new tenant (directory) with a pending activation, or a new activation
    /// for one that is not active (the old link stops working). Returns the expiry.
    pub fn invite(&self, t: &str, id: &str, seal: &str, ttl: Duration, max_tenants: usize) -> Result<String, InviteError> {
        let mut g = self.lock();
        if g.index.activation.contains_key(id) {
            return Err(InviteError::IdInUse);
        }
        let exists = g.tenants.contains_key(t);
        if exists && g.tenants[t].join.is_some() {
            return Err(InviteError::Active);
        }
        if !exists && g.tenants.len() >= max_tenants {
            return Err(InviteError::Limit);
        }
        let a = Activation { id: id.into(), seal: seal.into(), expires: timestamp(SystemTime::now() + ttl), used: None };
        let io = |e: anyhow::Error| InviteError::Io(format!("{e:#}"));
        let dir = self.dir(t);
        create_private_dir(&dir).map_err(io)?;
        self.write_activation(t, &a).map_err(io)?;
        sync_dir(&dir);
        sync_dir(&self.data.join(USERS));
        g.tenants.entry(t.to_string()).or_default().activation = Some(a.clone());
        g.reindex();
        Ok(a.expires)
    }

    /// `tenant_reset` (§8.5, §7.6): the key hash goes, every device is marked stale, and a new
    /// activation is recorded. Returns the expiry and how many devices were marked. Devices are not revoked.
    pub fn reset(&self, t: &str, id: &str, seal: &str, ttl: Duration) -> Result<(String, usize), InviteError> {
        let mut g = self.lock();
        let Some(tenant) = g.tenants.get(t) else { return Err(InviteError::NoTenant) };
        if g.index.activation.contains_key(id) {
            return Err(InviteError::IdInUse);
        }
        let io = |e: anyhow::Error| InviteError::Io(format!("{e:#}"));
        let mut next = tenant.devices.clone();
        let mut n = 0;
        for d in next.values_mut().filter(|d| !d.revoked && !d.stale) {
            d.stale = true;
            n += 1;
        }
        // Stale first: a crash after it leaves the old key working for devices that re-enroll, never
        // a device that is not stale under a key that is gone.
        if n > 0 {
            self.write_devices(t, &next).map_err(io)?;
        }
        let dir = self.dir(t);
        match std::fs::remove_file(dir.join("join")) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(InviteError::Io(format!("remove join: {e}"))),
        }
        let a = Activation { id: id.into(), seal: seal.into(), expires: timestamp(SystemTime::now() + ttl), used: None };
        let saved = self.write_activation(t, &a);
        sync_dir(&dir);
        let tenant = g.tenants.get_mut(t).expect("checked");
        tenant.devices = next;
        tenant.dirty = false;
        tenant.join = None;
        // The key is gone either way; a failed activation write leaves the tenant pending without one.
        tenant.activation = saved.is_ok().then_some(a.clone());
        g.reindex();
        saved.map_err(io)?;
        Ok((a.expires, n))
    }

    /// `tenant_remove` (§8.5): revokes every device of `t` globally, frees their IDs, and moves the
    /// directory to `removed/<t>.<unix secs>`. Returns the fingerprints it revoked.
    pub fn remove(&self, t: &str) -> Result<Option<Vec<Fp>>> {
        let mut g = self.lock();
        let Some(tenant) = g.tenants.get(t) else { return Ok(None) };
        let gone: Vec<Fp> = tenant.devices.values().filter(|d| !d.revoked).map(|d| d.fp).collect();
        let mut next = tenant.devices.clone();
        for d in next.values_mut().filter(|d| !d.revoked) {
            d.revoked = true;
            d.stale = false;
            d.id = None;
        }
        let mut revoked = g.revoked.clone();
        let now = now_ts();
        for fp in &gone {
            revoked.insert(*fp, now.clone());
        }
        // The global list first: once it is written, these devices are out whatever happens next.
        self.write_revoked(&revoked)?;
        g.revoked = revoked;
        self.write_devices(t, &next)?;
        let removed = self.data.join(REMOVED);
        create_private_dir(&removed)?;
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        std::fs::rename(self.dir(t), removed.join(format!("{t}.{secs}"))).with_context(|| format!("move tenant {}", short(t)))?;
        sync_dir(&self.data.join(USERS));
        sync_dir(&removed);
        g.tenants.remove(t);
        g.reindex();
        Ok(Some(gone))
    }

    /// Deletes `removed/<t>.<secs>` directories older than `keep`; how many went.
    pub fn prune_removed(&self, keep: Duration) -> usize {
        let dir = self.data.join(REMOVED);
        let Ok(rd) = std::fs::read_dir(&dir) else { return 0 };
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut n = 0;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(secs) = name.rsplit_once('.').and_then(|(_, s)| s.parse::<u64>().ok()) else { continue };
            if now.saturating_sub(secs) > keep.as_secs() && std::fs::remove_dir_all(e.path()).is_ok() {
                n += 1;
            }
        }
        n
    }

    // ------------------------------------------------------------ activation

    /// The pending activation with id `id`: its tenant and record. An expired one is dropped (and None).
    pub fn activation(&self, id: &str) -> Option<(String, Activation)> {
        let t = self.lock().index.activation.get(id).cloned()?;
        self.prune_activation(&t, SystemTime::now());
        let g = self.lock();
        let a = g.tenants.get(&t)?.activation.clone()?;
        (a.id == id).then_some((t, a))
    }

    /// Records `hash` as tenant `t`'s key hash through its activation `id` (§8.6). Ok(false): the
    /// activation is gone, was used for another hash, or the hash belongs to another tenant (all one
    /// `invalid` to the caller). The same hash a second time is Ok(true) and changes nothing.
    pub fn activate(&self, t: &str, id: &str, hash: &str) -> Result<bool> {
        let mut g = self.lock();
        let Some(tenant) = g.tenants.get(t) else { return Ok(false) };
        let Some(a) = tenant.activation.clone().filter(|a| a.id == id) else { return Ok(false) };
        if a.expires.as_str() <= now_ts().as_str() {
            return Ok(false);
        }
        match a.used.as_deref() {
            Some(u) => return Ok(u == hash),
            None if tenant.join.as_deref() == Some(hash) => {}
            None if tenant.join.is_some() => return Ok(false),
            None => {}
        }
        if g.index.join.get(hash).is_some_and(|o| o != t) {
            return Ok(false);
        }
        let dir = self.dir(t);
        write_private(&dir.join("join"), format!("{hash}\n").as_bytes())?;
        let used = Activation { used: Some(hash.to_string()), ..a };
        // If this write is lost, the key hash in `join` still makes the same request succeed again.
        let _ = self.write_activation(t, &used);
        sync_dir(&dir);
        let tenant = g.tenants.get_mut(t).expect("checked");
        tenant.join = Some(hash.to_string());
        tenant.activation = Some(used);
        g.reindex();
        Ok(true)
    }

    /// Drops tenant `t`'s activation if it has expired at `now`.
    fn prune_activation(&self, t: &str, now: SystemTime) -> bool {
        let now = timestamp(now);
        let mut g = self.lock();
        let Some(tenant) = g.tenants.get_mut(t) else { return false };
        if !tenant.activation.as_ref().is_some_and(|a| a.expires <= now) {
            return false;
        }
        let path = self.dir(t).join("activation");
        if std::fs::remove_file(&path).is_err() && path.exists() {
            return false;
        }
        tenant.activation = None;
        g.reindex();
        true
    }

    /// Drops every expired activation; how many.
    pub fn prune_activations(&self, now: SystemTime) -> usize {
        let names: Vec<String> = self.lock().tenants.keys().cloned().collect();
        names.iter().filter(|t| self.prune_activation(t, now)).count()
    }

    /// Tenant `t`'s directory, if it exists (for its audit).
    pub fn tenant_dir(&self, t: &str) -> PathBuf {
        self.dir(t)
    }

    /// Fingerprints of live, not revoked devices per tenant (for the admin's online counts).
    pub fn fps_of(&self, t: &str) -> HashSet<Fp> {
        let g = self.lock();
        g.tenants.get(t).map(|t| t.devices.values().filter(|d| !d.revoked).map(|d| d.fp).collect()).unwrap_or_default()
    }
}

/// The first 8 characters of a tenant name, for logs.
pub fn short(t: &str) -> &str {
    t.get(..8).unwrap_or(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn fp(n: u8) -> Fp {
        Fp([n; 32])
    }
    fn hx(c: char) -> String {
        c.to_string().repeat(64)
    }
    fn open(d: &tempfile::TempDir) -> Registry {
        Registry::open(&d.path().join("data")).unwrap()
    }
    const DAY: Duration = Duration::from_secs(86_400);

    #[test]
    fn enroll_bind_revoke_persist_across_reopen() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.set_join_hash(&hx('a')).unwrap();
        assert_eq!(r.enroll(fp(1), DEFAULT).unwrap(), Enrolled::New);
        assert_eq!(r.bind_id(&fp(1), "123456789").unwrap(), Bind::New);
        drop(r);
        let r = open(&d);
        assert_eq!(r.by_id("123456789").unwrap().fp, fp(1));
        assert_eq!(r.get(&fp(1)).unwrap().tenant, DEFAULT);
        assert_eq!(r.count(), 1);
        assert!(r.revoke(&fp(1)).changed);
        assert_eq!(r.revoked(), vec![fp(1)]);
        assert_eq!(r.revoked_of(DEFAULT), vec![fp(1)]);
        assert_eq!(r.count(), 0);
        drop(r);
        let r = open(&d);
        assert!(r.is_revoked(&fp(1)));
        assert!(r.by_id("123456789").is_none());
        assert!(r.enroll(fp(1), DEFAULT).is_err());
        assert!(!r.revoke(&fp(1)).changed);
        assert!(!r.revoke(&fp(9)).changed);
        assert!(d.path().join("data/users/default/devices.json").exists());
        assert!(d.path().join("data/revoked.json").exists());
    }

    #[test]
    fn the_first_kind_is_kept() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.set_join_hash(&hx('a')).unwrap();
        r.enroll(fp(1), DEFAULT).unwrap();
        assert_eq!(r.get(&fp(1)).unwrap().kind, None);
        assert_eq!(r.get(&fp(1)).unwrap().kind_at, None);
        let before = now_ts();
        assert!(r.set_kind(&fp(1), DeviceKind::Phone).unwrap());
        let at = r.get(&fp(1)).unwrap().kind_at.expect("written with the kind");
        assert!(at >= before && at <= now_ts() && at.len() == before.len(), "{at}");
        std::thread::sleep(Duration::from_millis(1100));
        assert!(!r.set_kind(&fp(1), DeviceKind::Computer).unwrap());
        assert!(!r.set_kind(&fp(1), DeviceKind::Phone).unwrap());
        assert!(r.set_kind(&fp(9), DeviceKind::Computer).is_err());
        drop(r);
        let r = open(&d);
        assert_eq!(r.get(&fp(1)).unwrap().kind, Some(DeviceKind::Phone));
        assert_eq!(r.get(&fp(1)).unwrap().kind_at.as_deref(), Some(at.as_str()), "the first time stays too");
        let text = std::fs::read_to_string(d.path().join("data/users/default/devices.json")).unwrap();
        assert!(text.contains("\"kind\": \"phone\""), "{text}");
        // A record without one writes none.
        r.enroll(fp(2), DEFAULT).unwrap();
        let text = std::fs::read_to_string(d.path().join("data/users/default/devices.json")).unwrap();
        assert_eq!(text.matches("\"kind\"").count(), 1, "{text}");
        assert_eq!(text.matches("\"kind_at\"").count(), 1, "{text}");
    }

    #[test]
    fn a_moved_device_keeps_its_kind() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let (a, b) = (hx('1'), hx('2'));
        r.invite(&a, &hx('3'), &hx('4'), DAY, 10).unwrap();
        r.invite(&b, &hx('5'), &hx('6'), DAY, 10).unwrap();
        r.enroll(fp(1), &a).unwrap();
        r.set_kind(&fp(1), DeviceKind::Phone).unwrap();
        let at = r.get(&fp(1)).unwrap().kind_at;
        assert!(at.is_some());
        r.enroll(fp(1), &b).unwrap();
        assert_eq!(r.get(&fp(1)).unwrap().kind, Some(DeviceKind::Phone));
        assert_eq!(r.get(&fp(1)).unwrap().kind_at, at, "the time moves with the kind");
        assert!(!r.set_kind(&fp(1), DeviceKind::Computer).unwrap());
    }

    #[test]
    fn a_device_is_found_in_its_own_tenant_only() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let (a, b) = (hx('1'), hx('2'));
        r.invite(&a, &hx('3'), &hx('4'), DAY, 10).unwrap();
        r.invite(&b, &hx('5'), &hx('6'), DAY, 10).unwrap();
        let mut twin = [0xabu8; 32];
        r.enroll(Fp(twin), &a).unwrap();
        twin[31] = 0xcd;
        r.enroll(Fp(twin), &a).unwrap();
        r.enroll(fp(7), &a).unwrap();
        r.bind_id(&fp(7), "777777777").unwrap();
        r.enroll(fp(8), &b).unwrap();
        r.bind_id(&fp(8), "888888888").unwrap();
        assert_eq!(r.find_in(&a, "777777777").unwrap().fp, fp(7));
        assert_eq!(r.find_in(&a, &fp(7).to_string()[..8].to_uppercase()).unwrap().fp, fp(7));
        assert_eq!(r.find_in(&a, &fp(7).to_string()).unwrap().fp, fp(7));
        assert_eq!(r.find_in(&a, "abababab"), Err(Find::Ambiguous));
        assert_eq!(r.find_in(&a, &Fp(twin).to_string()).unwrap().fp, Fp(twin));
        // Another tenant's, by ID or by fingerprint: not there.
        assert_eq!(r.find_in(&a, "888888888"), Err(Find::Unknown));
        assert_eq!(r.find_in(&a, &fp(8).to_string()), Err(Find::Unknown));
        assert_eq!(r.find_in(&a, "0707070"), Err(Find::Unknown));
        assert_eq!(r.find_in(&a, "zzzzzzzzz"), Err(Find::Unknown));
        assert_eq!(r.find_in(&a, ""), Err(Find::Unknown));
        // A device that moved away leaves only a tombstone: not found there.
        r.enroll(fp(7), &b).unwrap();
        assert_eq!(r.find_in(&a, &fp(7).to_string()), Err(Find::Unknown));
        assert_eq!(r.find_in(&b, "777777777").unwrap().fp, fp(7));
        // A revoked one is found (by fingerprint: its ID is gone).
        r.revoke(&fp(8));
        assert!(r.find_in(&b, &fp(8).to_string()).unwrap().revoked);
        assert_eq!(r.find_in(&b, "888888888"), Err(Find::Unknown));
    }

    #[test]
    fn an_id_belongs_to_the_first_device_that_registers_it_in_any_tenant() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.set_join_hash(&hx('a')).unwrap();
        r.invite(&hx('1'), &hx('2'), &hx('3'), DAY, 10).unwrap();
        r.enroll(fp(1), DEFAULT).unwrap();
        r.enroll(fp(2), &hx('1')).unwrap();
        assert_eq!(r.bind_id(&fp(1), "123456789").unwrap(), Bind::New);
        assert_eq!(r.bind_id(&fp(2), "123456789").unwrap(), Bind::Taken);
        assert_eq!(r.bind_id(&fp(1), "123456789").unwrap(), Bind::Same);
        assert!(r.unbind("123456789").unwrap());
        assert!(!r.unbind("123456789").unwrap());
        assert_eq!(r.bind_id(&fp(2), "123456789").unwrap(), Bind::New);
        assert_eq!(r.by_id("123456789").unwrap().tenant, hx('1'));
        assert!(r.bind_id(&fp(7), "555555555").is_err());
    }

    #[test]
    fn concurrent_bind_of_one_new_id_has_exactly_one_winner() {
        let d = tempfile::tempdir().unwrap();
        let r = Arc::new(open(&d));
        r.set_join_hash(&hx('a')).unwrap();
        let hs: Vec<_> = (1..=2u8)
            .map(|n| {
                let r = r.clone();
                std::thread::spawn(move || {
                    r.enroll(fp(n), DEFAULT).unwrap();
                    r.bind_id(&fp(n), "123456789").unwrap()
                })
            })
            .collect();
        let mut res: Vec<Bind> = hs.into_iter().map(|h| h.join().unwrap()).collect();
        res.sort_by_key(|b| *b == Bind::Taken);
        assert_eq!(res, vec![Bind::New, Bind::Taken]);
        assert_eq!(r.list().iter().filter(|x| x.id.as_deref() == Some("123456789")).count(), 1);
    }

    #[test]
    fn stale_devices_enroll_again_with_their_id() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.set_join_hash(&hx('a')).unwrap();
        r.enroll(fp(1), DEFAULT).unwrap();
        r.bind_id(&fp(1), "111111111").unwrap();
        assert_eq!(r.mark_stale(DEFAULT).unwrap(), 1);
        assert_eq!(r.mark_stale(DEFAULT).unwrap(), 0);
        assert!(r.get(&fp(1)).unwrap().stale);
        assert_eq!(r.enroll(fp(1), DEFAULT).unwrap(), Enrolled::Again);
        assert_eq!(r.enroll(fp(1), DEFAULT).unwrap(), Enrolled::Same);
        assert_eq!(r.get(&fp(1)).unwrap().id.as_deref(), Some("111111111"));
    }

    #[test]
    fn a_device_moves_to_the_tenant_whose_key_it_brings_and_the_old_one_lists_it_revoked() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let (a, b) = (hx('1'), hx('2'));
        r.invite(&a, &hx('3'), &hx('4'), DAY, 10).unwrap();
        r.invite(&b, &hx('5'), &hx('6'), DAY, 10).unwrap();
        r.enroll(fp(1), &a).unwrap();
        r.bind_id(&fp(1), "111111111").unwrap();
        assert_eq!(r.enroll(fp(1), &b).unwrap(), Enrolled::Moved { from: a.clone() });
        let dev = r.get(&fp(1)).unwrap();
        assert_eq!((dev.tenant.as_str(), dev.id.as_deref()), (b.as_str(), Some("111111111")));
        assert_eq!(r.revoked_of(&a), vec![fp(1)]);
        assert!(r.revoked_of(&b).is_empty());
        assert!(!r.is_revoked(&fp(1)));
        assert_eq!((r.count_tenant(&a), r.count_tenant(&b)), (0, 1));
        drop(r);
        let r = open(&d);
        assert_eq!(r.get(&fp(1)).unwrap().tenant, b);
        // And back: the tombstone becomes a live record again.
        assert_eq!(r.enroll(fp(1), &a).unwrap(), Enrolled::Moved { from: b.clone() });
        assert!(r.revoked_of(&a).is_empty());
        assert_eq!(r.revoked_of(&b), vec![fp(1)]);
        assert_eq!(r.by_id("111111111").unwrap().tenant, a);
    }

    #[test]
    fn a_device_left_live_in_two_tenants_is_settled_for_the_newer_record() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let (a, b) = (hx('1'), hx('2'));
        r.invite(&a, &hx('3'), &hx('4'), DAY, 10).unwrap();
        r.invite(&b, &hx('5'), &hx('6'), DAY, 10).unwrap();
        r.enroll(fp(1), &a).unwrap();
        let old = std::fs::read(d.path().join(format!("data/users/{a}/devices.json"))).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        r.enroll(fp(1), &b).unwrap();
        drop(r);
        // The tombstone write was lost.
        std::fs::write(d.path().join(format!("data/users/{a}/devices.json")), old).unwrap();
        let r = open(&d);
        assert_eq!(r.get(&fp(1)).unwrap().tenant, b);
        assert_eq!(r.revoked_of(&a), vec![fp(1)]);
    }

    #[test]
    fn revocation_is_global_and_survives_removing_the_tenant() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let (a, b) = (hx('1'), hx('2'));
        r.invite(&a, &hx('3'), &hx('4'), DAY, 10).unwrap();
        r.invite(&b, &hx('5'), &hx('6'), DAY, 10).unwrap();
        r.enroll(fp(1), &a).unwrap();
        r.enroll(fp(2), &a).unwrap();
        r.bind_id(&fp(2), "222222222").unwrap();
        assert!(r.revoke(&fp(1)).changed);
        assert!(r.enroll(fp(1), &b).is_err());
        let gone = r.remove(&a).unwrap().unwrap();
        assert_eq!(gone, vec![fp(2)]);
        assert!(!r.has_tenant(&a));
        assert!(r.enroll(fp(2), &b).is_err());
        assert!(r.by_id("222222222").is_none());
        assert!(r.remove(&a).unwrap().is_none());
        let removed: Vec<_> = std::fs::read_dir(d.path().join("data/removed")).unwrap().flatten().collect();
        assert_eq!(removed.len(), 1);
        assert!(removed[0].file_name().to_string_lossy().starts_with(&a));
        drop(r);
        let r = open(&d);
        assert!(r.is_revoked(&fp(1)) && r.is_revoked(&fp(2)));
        assert_eq!(r.prune_removed(DAY), 0);
    }

    #[test]
    fn invite_reset_and_activate() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let t = hx('1');
        assert_eq!(r.invite(&t, &hx('2'), &hx('3'), DAY, 1).unwrap().len(), 24);
        assert_eq!(r.invite(&hx('9'), &hx('8'), &hx('3'), DAY, 1), Err(InviteError::Limit));
        assert_eq!(r.invite(&t, &hx('2'), &hx('3'), DAY, 1), Err(InviteError::IdInUse));
        let info = r.tenant_get(&t).unwrap();
        assert_eq!((info.state, info.devices), ("pending", 0));
        assert!(info.expires.is_some());
        // A new invite replaces the old activation.
        r.invite(&t, &hx('4'), &hx('5'), DAY, 1).unwrap();
        assert!(r.activation(&hx('2')).is_none());
        let (tt, a) = r.activation(&hx('4')).unwrap();
        assert_eq!((tt.as_str(), a.seal.as_str()), (t.as_str(), hx('5').as_str()));
        assert!(r.activate(&t, &hx('4'), &hx('a')).unwrap());
        assert!(r.activate(&t, &hx('4'), &hx('a')).unwrap(), "the same request again");
        assert!(!r.activate(&t, &hx('4'), &hx('b')).unwrap(), "another key hash");
        assert_eq!(r.tenant_of_join(&hx('a')), Some(t.clone()));
        assert_eq!(r.tenant_get(&t).unwrap().state, "active");
        assert_eq!(r.invite(&t, &hx('6'), &hx('7'), DAY, 1), Err(InviteError::Active));
        r.enroll(fp(1), &t).unwrap();
        let (_, n) = r.reset(&t, &hx('6'), &hx('7'), DAY).unwrap();
        assert_eq!(n, 1);
        assert!(r.get(&fp(1)).unwrap().stale);
        assert_eq!(r.tenant_of_join(&hx('a')), None);
        assert!(!d.path().join(format!("data/users/{t}/join")).exists());
        assert_eq!(r.tenant_get(&t).unwrap().state, "pending");
        assert_eq!(r.reset(&hx('e'), &hx('c'), &hx('d'), DAY), Err(InviteError::NoTenant));
        drop(r);
        let r = open(&d);
        assert_eq!(r.activation(&hx('6')).unwrap().0, t);
        assert!(r.activate(&t, &hx('6'), &hx('c')).unwrap());
        assert_eq!(r.enroll(fp(1), &t).unwrap(), Enrolled::Again);
        let files: HashSet<String> = std::fs::read_dir(d.path().join(format!("data/users/{t}")))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, ["join", "activation", "devices.json"].into_iter().map(String::from).collect());
    }

    #[test]
    fn a_key_hash_belongs_to_one_tenant_only() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.invite(&hx('1'), &hx('2'), &hx('3'), DAY, 9).unwrap();
        r.invite(&hx('4'), &hx('5'), &hx('6'), DAY, 9).unwrap();
        assert!(r.activate(&hx('1'), &hx('2'), &hx('a')).unwrap());
        assert!(!r.activate(&hx('4'), &hx('5'), &hx('a')).unwrap());
        assert_eq!(r.tenant_get(&hx('4')).unwrap().state, "pending");
    }

    #[test]
    fn expired_activations_are_gone() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        let t = hx('1');
        r.invite(&t, &hx('2'), &hx('3'), Duration::ZERO, 9).unwrap();
        assert!(!r.activate(&t, &hx('2'), &hx('a')).unwrap());
        assert!(r.activation(&hx('2')).is_none());
        assert!(!d.path().join(format!("data/users/{t}/activation")).exists());
        r.invite(&t, &hx('4'), &hx('3'), Duration::ZERO, 9).unwrap();
        assert_eq!(r.prune_activations(SystemTime::now()), 1);
        assert_eq!(r.tenant_get(&t).unwrap().expires, None);
    }

    #[test]
    fn an_unreadable_tenant_is_set_aside_and_the_others_are_served() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.invite(&hx('1'), &hx('2'), &hx('3'), DAY, 9).unwrap();
        r.invite(&hx('4'), &hx('5'), &hx('6'), DAY, 9).unwrap();
        r.enroll(fp(1), &hx('1')).unwrap();
        r.enroll(fp(2), &hx('4')).unwrap();
        drop(r);
        std::fs::write(d.path().join(format!("data/users/{}/devices.json", hx('1'))), "{oops").unwrap();
        let r = open(&d);
        assert_eq!(r.bad().len(), 1);
        assert!(!r.has_tenant(&hx('1')));
        assert!(d.path().join(format!("data/users/{}.bad", hx('1'))).is_dir());
        assert_eq!(r.get(&fp(2)).unwrap().tenant, hx('4'));
    }

    #[test]
    fn last_seen_waits_for_flush() {
        let d = tempfile::tempdir().unwrap();
        let r = open(&d);
        r.set_join_hash(&hx('a')).unwrap();
        r.enroll(fp(1), DEFAULT).unwrap();
        r.seen(&fp(1), "2026-12-03T00:00:00.000Z");
        drop(r);
        assert!(open(&d).get(&fp(1)).unwrap().last_seen.is_none());
        let r = open(&d);
        r.seen(&fp(1), "2026-12-03T00:00:00.000Z");
        r.flush().unwrap();
        drop(r);
        assert_eq!(open(&d).get(&fp(1)).unwrap().last_seen.as_deref(), Some("2026-12-03T00:00:00.000Z"));
    }
}
