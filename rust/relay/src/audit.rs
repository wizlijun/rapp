//! Audit log (spec §11): one JSON line per admission/identity/connection action, appended to
//! `YYYY-MM-DD.jsonl` (UTC day, mode 0600) in `<data>/audit/` for the relay's own events, or in
//! `<data>/users/<tenant>/audit/` for a tenant's (spec 2026-12-03 multi-user §8.7). Retention and the
//! size cap cover every directory together. Also mirrored to the run log (tenant ids cut to 8).
use crate::config::AuditCfg;
use anyhow::{Context, Result};
use rapp_net::log::{timestamp, Log, Lvl};
use rapp_wire::fp::Fp;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use rapp_sec::digest::{Digest, Tally, KEEP_SECS};

const TICK: Duration = Duration::from_millis(250);

/// Non-urgent lines kept per minute for one event name: in the relay's own audit, and in each
/// tenant's. Past that they are only counted, and the count is written as one `suppressed` line
/// when the minute ends. Anyone who can reach the ports can cause non-urgent lines (`limit`,
/// `activate`, failed `enroll`), and an enrolled device can cause its tenant's (`register`,
/// `connect`, `relayed`); without this they could fill the disk within a day, and through `max_mb`
/// push every earlier day out at the next prune. Urgent lines are never held back.
pub const PER_MIN_RELAY: u32 = 120;
pub const PER_MIN_TENANT: u32 = 600;

struct Inner {
    /// (tenant, day, line) waiting for the next write.
    buf: Vec<(Option<String>, String, String)>,
    probes: BTreeMap<(String, Fp, String), u64>,
    healthy: bool,
    hour: u64,
    /// The minute `kept` counts in.
    minute: u64,
    /// (tenant, event) -> (lines kept this minute, lines held back and not yet reported).
    kept: HashMap<(Option<String>, String), (u32, u64)>,
}

struct Shared {
    data: PathBuf,
    dir: PathBuf,
    cfg: AuditCfg,
    mirror: Log,
    inner: Mutex<Inner>,
    /// Each tenant's counts of the last 48 hours, what `audit_digest` answers from (security check spec §7.1): fed
    /// every line of the tenant, also one held back by the per-minute budget, and rebuilt from the files at start.
    tally: Mutex<HashMap<String, Tally>>,
}

#[derive(Clone)]
pub struct Audit(Arc<Shared>);

fn hour_of(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 3600
}

fn minute_of(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 60
}

/// `2026-11-13` for a time.
fn day_of(t: SystemTime) -> String {
    timestamp(t)[..10].to_string()
}

/// `Some("2026-11-13")` for `2026-11-13.jsonl`.
fn day_name(name: &str) -> Option<&str> {
    let d = name.strip_suffix(".jsonl")?;
    let ok = d.len() == 10
        && d.bytes().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == b'-' } else { c.is_ascii_digit() });
    ok.then_some(d)
}

/// Day files in `dir`, oldest first: (date, path, size).
fn day_files(dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let mut v = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(d) = day_name(&name) {
                v.push((d.to_string(), e.path(), e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    v.sort();
    v
}

impl Audit {
    pub fn open(data: &Path, cfg: &AuditCfg, mirror: Log) -> Result<Audit> {
        let dir = data.join("audit");
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        builder.mode(0o700);
        builder.create(&dir).with_context(|| format!("create {}", dir.display()))?;
        let now = SystemTime::now();
        let inner = Inner {
            buf: Vec::new(),
            probes: BTreeMap::new(),
            healthy: true,
            hour: hour_of(now),
            minute: minute_of(now),
            kept: HashMap::new(),
        };
        let tally = Mutex::new(rebuild(data, now));
        let a = Audit(Arc::new(Shared { data: data.to_path_buf(), dir, cfg: cfg.clone(), mirror, inner: Mutex::new(inner), tally }));
        a.prune(SystemTime::now());
        let weak: Weak<Shared> = Arc::downgrade(&a.0);
        let mut day = day_of(SystemTime::now());
        std::thread::Builder::new().name("audit-flush".into()).spawn(move || loop {
            std::thread::sleep(TICK);
            let Some(s) = weak.upgrade() else { return };
            let a = Audit(s);
            let today = day_of(SystemTime::now());
            if today != day {
                day = today;
                a.prune(SystemTime::now());
            }
            let h = hour_of(SystemTime::now());
            let rolled = std::mem::replace(&mut a.lock().hour, h) != h;
            if rolled {
                a.flush_probes();
                a.prune_tally(SystemTime::now());
            }
            let mut g = a.lock();
            Self::roll_locked(&mut g, SystemTime::now());
            a.write_locked(&mut g);
        })?;
        Ok(a)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the buffer; on failure drops it, marks unhealthy and reports to the run log.
    fn write_locked(&self, g: &mut Inner) -> bool {
        if g.buf.is_empty() {
            return g.healthy;
        }
        let mut by_day: BTreeMap<(PathBuf, String), String> = BTreeMap::new();
        for (tenant, day, line) in g.buf.drain(..) {
            let s = by_day.entry((self.dir_for(tenant.as_deref()), day)).or_default();
            s.push_str(&line);
            s.push('\n');
        }
        let mut res = Ok(());
        for ((dir, day), text) in by_day {
            let mut r = Self::append(&dir, &day, &text, dir != self.0.dir);
            // A tenant directory that cannot take it: the relay's own keeps the line (it names the tenant).
            if r.is_err() && dir != self.0.dir {
                r = Self::append(&self.0.dir, &day, &text, false);
            }
            if let Err(e) = r {
                res = Err(e);
            }
        }
        g.healthy = res.is_ok();
        if let Err(e) = res {
            self.0.mirror.event(Lvl::Error, "audit_write_failed", json!({"error": e.to_string()}));
        }
        g.healthy
    }

    fn append(dir: &Path, day: &str, text: &str, create: bool) -> std::io::Result<()> {
        if create {
            #[cfg_attr(not(unix), allow(unused_mut))]
            let mut builder = fs::DirBuilder::new();
            #[cfg(unix)]
            builder.mode(0o700);
            match builder.create(dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        let mut options = OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        options.mode(0o600);
        options.open(dir.join(format!("{day}.jsonl"))).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.flush()))
    }

    /// Where a tenant's lines go: its own `audit/` while its directory exists (a removed tenant's
    /// late lines go to the relay's, with the tenant named).
    fn dir_for(&self, tenant: Option<&str>) -> PathBuf {
        match tenant {
            Some(t) if crate::store::is_tenant(t) => {
                let home = self.0.data.join(crate::store::USERS).join(t);
                if home.is_dir() {
                    home.join("audit")
                } else {
                    self.0.dir.clone()
                }
            }
            _ => self.0.dir.clone(),
        }
    }

    fn line(ev: &str, fields: &Value, tenant: Option<&str>, now: SystemTime) -> Value {
        let mut m = match fields {
            Value::Object(m) => m.clone(),
            _ => Map::new(),
        };
        m.remove("tenant");
        m.insert("t".into(), timestamp(now).into());
        m.insert("ev".into(), ev.into());
        if let Some(t) = tenant {
            m.insert("tenant".into(), t.into());
        }
        Value::Object(m)
    }

    /// Records one of the relay's own events (no tenant). `urgent` writes it at once; otherwise it
    /// waits for the next flush (<= ~1 s). Returns false when it could not be written.
    pub fn event(&self, ev: &str, fields: Value, urgent: bool) -> bool {
        self.record(None, ev, fields, urgent)
    }

    /// Records an event of tenant `tenant`, in its directory.
    pub fn user(&self, tenant: &str, ev: &str, fields: Value, urgent: bool) -> bool {
        self.record(Some(tenant), ev, fields, urgent)
    }

    fn record(&self, tenant: Option<&str>, ev: &str, fields: Value, urgent: bool) -> bool {
        let now = SystemTime::now();
        if let Some(t) = tenant {
            let rec = Self::line(ev, &fields, tenant, now);
            self.0.tally.lock().unwrap_or_else(|e| e.into_inner()).entry(t.to_string()).or_default().add(&rec);
        }
        if !urgent {
            let mut g = self.lock();
            if !Self::keep_locked(&mut g, tenant, ev, now) {
                return g.healthy;
            }
        }
        let rec = Self::line(ev, &fields, tenant, now);
        let mut mirror = match fields {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        if let Some(t) = tenant {
            mirror.insert("tenant".into(), crate::store::short(t).into());
        }
        mirror.insert("audit".into(), true.into());
        self.0.mirror.event(Lvl::Info, ev, Value::Object(mirror));
        let mut g = self.lock();
        g.buf.push((tenant.map(String::from), day_of(now), rec.to_string()));
        if urgent {
            self.write_locked(&mut g)
        } else {
            g.healthy
        }
    }

    /// Whether a non-urgent line for (`tenant`, `ev`) is kept; one past the minute's budget is
    /// counted instead.
    fn keep_locked(g: &mut Inner, tenant: Option<&str>, ev: &str, now: SystemTime) -> bool {
        Self::roll_locked(g, now);
        let cap = if tenant.is_some() { PER_MIN_TENANT } else { PER_MIN_RELAY };
        let e = g.kept.entry((tenant.map(String::from), ev.to_string())).or_insert((0, 0));
        if e.0 < cap {
            e.0 += 1;
            true
        } else {
            e.1 += 1;
            false
        }
    }

    /// At a new minute: reports what the last one held back and starts counting afresh.
    fn roll_locked(g: &mut Inner, now: SystemTime) {
        let m = minute_of(now);
        if m != g.minute {
            g.minute = m;
            Self::report_suppressed_locked(g, now);
            g.kept.clear();
        }
    }

    /// One `suppressed` line per (tenant, event) that had lines held back since the last report.
    fn report_suppressed_locked(g: &mut Inner, now: SystemTime) {
        let mut held: Vec<_> = g.kept.iter_mut().filter(|(_, v)| v.1 > 0).map(|(k, v)| (k.clone(), std::mem::take(&mut v.1))).collect();
        held.sort();
        for ((tenant, ev), n) in held {
            let rec = Self::line("suppressed", &json!({"what": ev, "n": n}), tenant.as_deref(), now);
            g.buf.push((tenant, day_of(now), rec.to_string()));
        }
    }

    /// What `tenant`'s devices did from `since` on (security check spec §7.1), `page` groups from `cursor`; the
    /// caller adds the tenant's devices.
    pub fn digest(&self, tenant: &str, since: SystemTime, cursor: Option<&str>, page: usize) -> Digest {
        let secs = since.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let g = self.0.tally.lock().unwrap_or_else(|e| e.into_inner());
        g.get(tenant).map(|t| t.digest(secs, cursor, page)).unwrap_or_else(|| Tally::default().digest(secs, cursor, page))
    }

    /// Forgets counts older than 48 hours, and tenants left with none.
    fn prune_tally(&self, now: SystemTime) {
        let secs = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut g = self.0.tally.lock().unwrap_or_else(|e| e.into_inner());
        for t in g.values_mut() {
            t.prune(secs);
        }
        g.retain(|_, t| !t.is_empty());
    }

    /// Counts one online probe from `from` to target ID `to`, in `tenant`.
    pub fn probe(&self, tenant: &str, from: &Fp, to: &str) {
        *self.lock().probes.entry((tenant.to_string(), *from, to.to_string())).or_insert(0) += 1;
    }

    /// Writes the pending probe counts as `probes` lines and resets them.
    #[doc(hidden)]
    pub fn flush_probes(&self) {
        let now = SystemTime::now();
        let mut g = self.lock();
        let probes = std::mem::take(&mut g.probes);
        for ((tenant, from, to), n) in probes {
            let rec = Self::line("probes", &json!({"from": from.to_string(), "to": to, "n": n}), Some(&tenant), now);
            g.buf.push((Some(tenant), day_of(now), rec.to_string()));
        }
        self.write_locked(&mut g);
    }

    /// Writes everything pending now (the server calls this at shutdown), the counts of lines held
    /// back included.
    pub fn flush(&self) {
        Self::report_suppressed_locked(&mut self.lock(), SystemTime::now());
        self.flush_probes();
    }

    /// Whether the most recent write succeeded.
    pub fn healthy(&self) -> bool {
        self.lock().healthy
    }

    /// Deletes whole-day files older than `keep_days`, then the oldest ones while the total exceeds
    /// `max_mb`, across the relay's directory and every tenant's. Today's files are never deleted.
    /// Records one `audit_prune` if anything went.
    pub fn prune(&self, now: SystemTime) {
        let today = day_of(now);
        let cutoff = day_of(now - Duration::from_secs(u64::from(self.0.cfg.keep_days) * 86_400));
        let mut files = Vec::new();
        for dir in audit_dirs(&self.0.data) {
            files.extend(day_files(&dir.1));
        }
        files.sort();
        let mut total: u64 = files.iter().map(|f| f.2).sum();
        let limit = self.0.cfg.max_mb.saturating_mul(1024 * 1024);
        let mut gone = Vec::new();
        for (day, path, size) in files {
            if day >= today {
                continue;
            }
            if (day < cutoff || total > limit) && fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
                if gone.last() != Some(&day) {
                    gone.push(day);
                }
            }
        }
        gone.dedup();
        if !gone.is_empty() {
            self.event("audit_prune", json!({"days": gone}), true);
        }
    }
}

/// `7d` / `12h`: that long before `now`.
pub fn parse_since(s: &str, now: SystemTime) -> Result<SystemTime> {
    let bad = || anyhow::anyhow!("--since: bad value {s:?}, expected <N>d or <N>h");
    let (n, mult) = if let Some(n) = s.strip_suffix('d') {
        (n, 86_400)
    } else if let Some(n) = s.strip_suffix('h') {
        (n, 3_600)
    } else {
        return Err(bad());
    };
    let n: u64 = n.parse().map_err(|_| bad())?;
    let secs = n.checked_mul(mult).ok_or_else(bad)?;
    Ok(now.checked_sub(Duration::from_secs(secs)).unwrap_or(SystemTime::UNIX_EPOCH))
}

/// The relay's audit directory (tenant None) and every tenant's.
/// Every tenant's tally from its files of the last 48 hours, read a line at a time (a busy tenant's two days can be
/// hundreds of MB: never held whole).
fn rebuild(data: &Path, now: SystemTime) -> HashMap<String, Tally> {
    use std::io::BufRead;
    let since = now - Duration::from_secs(KEEP_SECS);
    let (first_day, from) = (day_of(since), timestamp(since));
    let mut out = HashMap::new();
    for (tenant, dir) in audit_dirs(data) {
        let Some(t) = tenant else { continue };
        let mut tally = Tally::default();
        for (day, path, _) in day_files(&dir) {
            if day < first_day {
                continue;
            }
            let Ok(f) = fs::File::open(&path) else { continue };
            for line in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if v["t"].as_str().is_some_and(|at| at >= from.as_str()) {
                    tally.add(&v);
                }
            }
        }
        if !tally.is_empty() {
            out.insert(t, tally);
        }
    }
    out
}

fn audit_dirs(data: &Path) -> Vec<(Option<String>, PathBuf)> {
    let mut v = vec![(None, data.join("audit"))];
    if let Ok(rd) = fs::read_dir(data.join(crate::store::USERS)) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if crate::store::is_tenant(&name) {
                v.push((Some(name), e.path().join("audit")));
            }
        }
    }
    v
}

/// Reads every audit record, the relay's and every tenant's, in time order. `since` keeps records
/// at or after that time; `id` matches the `id` or `to` field; `event` matches `ev`. Malformed lines
/// are skipped.
pub fn read(data: &Path, since: Option<SystemTime>, id: Option<&str>, event: Option<&str>) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for (_, dir) in audit_dirs(data) {
        out.extend(read_dir(&dir, since, id, event)?);
    }
    out.sort_by(|a, b| a["t"].as_str().cmp(&b["t"].as_str()));
    Ok(out)
}

/// `read` for one directory: the relay's own (`tenant` None) or one tenant's.
pub fn read_in(data: &Path, tenant: Option<&str>, since: Option<SystemTime>, id: Option<&str>, event: Option<&str>) -> Result<Vec<Value>> {
    let dir = match tenant {
        Some(t) => data.join(crate::store::USERS).join(t).join("audit"),
        None => data.join("audit"),
    };
    read_dir(&dir, since, id, event)
}

fn read_dir(dir: &Path, since: Option<SystemTime>, id: Option<&str>, event: Option<&str>) -> Result<Vec<Value>> {
    let since = since.map(|s| (day_of(s), timestamp(s)));
    let mut out = Vec::new();
    for (day, path, _) in day_files(dir) {
        if since.as_ref().is_some_and(|(d, _)| day < *d) {
            continue;
        }
        let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        for l in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(l) else { continue };
            if !v.is_object() {
                continue;
            }
            if let Some((_, ts)) = &since {
                if v["t"].as_str().is_none_or(|t| t < ts.as_str()) {
                    continue;
                }
            }
            if let Some(id) = id {
                if v["id"].as_str() != Some(id) && v["to"].as_str() != Some(id) {
                    continue;
                }
            }
            if event.is_some_and(|e| v["ev"].as_str() != Some(e)) {
                continue;
            }
            out.push(v);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn fp(c: char) -> Fp {
        c.to_string().repeat(64).parse().unwrap()
    }
    fn cfg() -> AuditCfg {
        AuditCfg { keep_days: 180, max_mb: 256, required: false }
    }
    fn today() -> String {
        day_of(SystemTime::now())
    }
    fn lines(dir: &Path, day: &str) -> Vec<Value> {
        let t = fs::read_to_string(dir.join("audit").join(format!("{day}.jsonl"))).unwrap();
        t.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }
    fn old_file(dir: &Path, day: &str, size: usize) {
        fs::write(dir.join("audit").join(format!("{day}.jsonl")), "x".repeat(size)).unwrap();
    }

    #[test]
    fn event_lands_in_todays_file_with_time_tenant_and_fields() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        assert!(a.event("enroll", json!({"fp":"ab","result":"ok","ev":"evil","tenant":"x","t":"y"}), true));
        let v = lines(d.path(), &today()).pop().unwrap();
        assert_eq!(v["ev"], "enroll");
        assert!(v.get("tenant").is_none());
        assert!(v["t"].as_str().unwrap().ends_with('Z'));
        assert_eq!((v["fp"].as_str(), v["result"].as_str()), (Some("ab"), Some("ok")));
        assert!(a.healthy());
    }

    #[test]
    fn non_urgent_lines_past_the_minutes_budget_are_counted_and_reported_once() {
        let mut g = Inner {
            buf: Vec::new(),
            probes: BTreeMap::new(),
            healthy: true,
            hour: 0,
            minute: 0,
            kept: HashMap::new(),
        };
        let t0 = UNIX_EPOCH + Duration::from_secs(600 * 60);
        let kept = (0..PER_MIN_RELAY + 5).filter(|_| Audit::keep_locked(&mut g, None, "limit", t0)).count();
        assert_eq!(kept, PER_MIN_RELAY as usize);
        // Another event, and each tenant, has a budget of its own.
        assert!(Audit::keep_locked(&mut g, None, "activate", t0));
        let kept = (0..PER_MIN_TENANT + 1).filter(|_| Audit::keep_locked(&mut g, Some("t1"), "limit", t0)).count();
        assert_eq!(kept, PER_MIN_TENANT as usize);
        assert!(g.buf.is_empty());
        // The next minute: what was held back is reported, and the budget starts afresh.
        assert!(Audit::keep_locked(&mut g, None, "limit", t0 + Duration::from_secs(60)));
        let lines: Vec<Value> = g.buf.iter().map(|(_, _, l)| serde_json::from_str(l).unwrap()).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!((&lines[0]["ev"], &lines[0]["what"], &lines[0]["n"]), (&json!("suppressed"), &json!("limit"), &json!(5)));
        assert!(lines[0].get("tenant").is_none());
        assert_eq!((&lines[1]["tenant"], &lines[1]["what"], &lines[1]["n"]), (&json!("t1"), &json!("limit"), &json!(1)));
        assert_eq!(g.buf[1].0.as_deref(), Some("t1"));
    }

    #[test]
    fn urgent_lines_are_never_held_back_and_flush_reports_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        let n = PER_MIN_RELAY as u64 + 7;
        for _ in 0..n {
            a.event("limit", json!({}), false);
            a.event("revoke", json!({}), true);
        }
        a.flush();
        let all = lines(d.path(), &today());
        let count = |ev: &str| all.iter().filter(|v| v["ev"] == ev).count() as u64;
        assert_eq!(count("revoke"), n);
        // A minute may roll over mid-test: whatever was not written is in a `suppressed` count.
        let held: u64 = all.iter().filter(|v| v["ev"] == "suppressed").map(|v| v["n"].as_u64().unwrap()).sum();
        assert!(held >= 1, "{all:?}");
        assert_eq!(count("limit") + held, n);
    }

    #[test]
    fn non_urgent_is_written_within_a_second() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        assert!(a.event("connect", json!({"to":"x"}), false));
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(lines(d.path(), &today()).len(), 1);
    }

    #[test]
    fn file_is_private_and_append_only_across_reopen() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        a.event("one", json!({}), true);
        drop(a);
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        a.event("two", json!({}), true);
        let v = lines(d.path(), &today());
        assert_eq!((v[0]["ev"].as_str(), v[1]["ev"].as_str()), (Some("one"), Some("two")));
        let p = d.path().join("audit").join(format!("{}.jsonl", today()));
        assert_eq!(fs::metadata(p).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::metadata(d.path().join("audit")).unwrap().permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn probes_are_merged_per_pair_per_hour() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        for _ in 0..5 {
            a.probe("default", &fp('a'), "id1");
        }
        for _ in 0..2 {
            a.probe("default", &fp('b'), "id1");
        }
        a.flush_probes();
        a.flush_probes();
        let v = read(d.path(), None, None, Some("probes")).unwrap();
        assert_eq!(v.len(), 2);
        let n = |c: char| v.iter().find(|v| v["from"] == fp(c).to_string()).unwrap()["n"].as_u64().unwrap();
        assert_eq!((n('a'), n('b')), (5, 2));
        assert!(v.iter().all(|v| v["to"] == "id1" && v["tenant"] == "default" && v["t"].is_string()));
    }

    #[test]
    fn prune_removes_old_days_and_records_it() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &AuditCfg { keep_days: 1, ..cfg() }, Log::none()).unwrap();
        for day in ["2020-01-01", "2020-01-02", "2020-01-03"] {
            old_file(d.path(), day, 10);
        }
        old_file(d.path(), "notes", 1);
        a.prune(SystemTime::now());
        for day in ["2020-01-01", "2020-01-02", "2020-01-03"] {
            assert!(!d.path().join("audit").join(format!("{day}.jsonl")).exists());
        }
        assert!(d.path().join("audit/notes.jsonl").exists());
        let v = lines(d.path(), &today()).pop().unwrap();
        assert_eq!(v["ev"], "audit_prune");
        assert_eq!(v["days"], json!(["2020-01-01", "2020-01-02", "2020-01-03"]));
    }

    #[test]
    fn open_prunes_old_days_without_a_direct_call() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join("audit")).unwrap();
        old_file(d.path(), "2020-01-01", 10);
        old_file(d.path(), "2020-01-02", 10);
        let a = Audit::open(d.path(), &AuditCfg { keep_days: 1, ..cfg() }, Log::none()).unwrap();
        assert!(!d.path().join("audit/2020-01-01.jsonl").exists());
        assert!(!d.path().join("audit/2020-01-02.jsonl").exists());
        let v = lines(d.path(), &today()).pop().unwrap();
        assert_eq!(v["ev"], "audit_prune");
        drop(a);
    }

    #[test]
    fn prune_by_size_keeps_today() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &AuditCfg { max_mb: 0, ..cfg() }, Log::none()).unwrap();
        a.event("x", json!({}), true);
        old_file(d.path(), &day_of(SystemTime::now() - Duration::from_secs(86_400 * 2)), 10);
        old_file(d.path(), &day_of(SystemTime::now() - Duration::from_secs(86_400 * 3)), 10);
        a.prune(SystemTime::now());
        let names: Vec<_> = day_files(&d.path().join("audit")).into_iter().map(|f| f.0).collect();
        assert_eq!(names, vec![today()]);
        // Today's own record survived (a deleted file would be recreated holding only audit_prune).
        let v = lines(d.path(), &today());
        assert_eq!((v[0]["ev"].as_str(), v[1]["ev"].as_str()), (Some("x"), Some("audit_prune")));
        assert_eq!(v[1]["days"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn unwritable_dir_reports_unhealthy_instead_of_panicking() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        let dir = d.path().join("audit");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
        if fs::write(dir.join("probe"), "x").is_ok() {
            eprintln!("skip: directory permissions do not block writes (root?)");
        } else {
            assert!(!a.event("enroll", json!({}), true));
            assert!(!a.healthy());
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(a.event("enroll", json!({}), true));
            assert!(a.healthy());
        }
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn read_filters_by_since_id_and_event() {
        let d = tempfile::tempdir().unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        fs::write(
            d.path().join("audit/2020-01-01.jsonl"),
            "{\"t\":\"2020-01-01T00:00:00.000Z\",\"ev\":\"enroll\",\"id\":\"A\"}\nnot json\n",
        )
        .unwrap();
        a.event("register", json!({"id":"A"}), true);
        a.event("connect", json!({"to":"A"}), true);
        a.event("connect", json!({"to":"B"}), true);
        let all = read(d.path(), None, None, None).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0]["ev"], "enroll");
        assert_eq!(read(d.path(), None, Some("A"), None).unwrap().len(), 3);
        assert_eq!(read(d.path(), None, None, Some("connect")).unwrap().len(), 2);
        assert_eq!(read(d.path(), None, Some("B"), Some("connect")).unwrap().len(), 1);
        let since = SystemTime::now() - Duration::from_secs(3600);
        assert_eq!(read(d.path(), Some(since), None, None).unwrap().len(), 3);
        assert!(read(d.path(), Some(SystemTime::now() + Duration::from_secs(3600)), None, None).unwrap().is_empty());
        assert!(read(&d.path().join("nope"), None, None, None).unwrap().is_empty());
    }

    #[test]
    fn tenant_lines_go_to_the_tenants_directory_while_it_exists() {
        let d = tempfile::tempdir().unwrap();
        let t = "e".repeat(64);
        fs::create_dir_all(d.path().join("users").join(&t)).unwrap();
        let a = Audit::open(d.path(), &cfg(), Log::none()).unwrap();
        a.user(&t, "enroll", json!({"fp": "ab"}), true);
        a.event("relay_start", json!({}), true);
        let mine = read_in(d.path(), Some(&t), None, None, None).unwrap();
        assert_eq!((mine.len(), mine[0]["tenant"].as_str()), (1, Some(t.as_str())));
        let relay = read_in(d.path(), None, None, None, None).unwrap();
        assert_eq!((relay.len(), relay[0]["ev"].as_str()), (1, Some("relay_start")));
        assert_eq!(read(d.path(), None, None, None).unwrap().len(), 2);
        let p = d.path().join("users").join(&t).join("audit");
        assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o700);
        // Removed: later lines go to the relay's directory, naming the tenant.
        fs::remove_dir_all(d.path().join("users").join(&t)).unwrap();
        a.user(&t, "connect", json!({}), true);
        let relay = read_in(d.path(), None, None, None, Some("connect")).unwrap();
        assert_eq!(relay[0]["tenant"].as_str(), Some(t.as_str()));
        assert!(!d.path().join("users").join(&t).exists());
    }

    #[test]
    fn the_size_cap_covers_every_directory() {
        let d = tempfile::tempdir().unwrap();
        let t = "e".repeat(64);
        fs::create_dir_all(d.path().join("users").join(&t).join("audit")).unwrap();
        let a = Audit::open(d.path(), &AuditCfg { max_mb: 0, ..cfg() }, Log::none()).unwrap();
        let old = day_of(SystemTime::now() - Duration::from_secs(86_400 * 2));
        fs::write(d.path().join("users").join(&t).join(format!("audit/{old}.jsonl")), "x").unwrap();
        a.prune(SystemTime::now());
        assert!(!d.path().join("users").join(&t).join(format!("audit/{old}.jsonl")).exists());
    }
}
