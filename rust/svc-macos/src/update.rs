//! Updates in system mode (design §8): `rapp-daemon` downloads, checks and swaps `rapp.app`.
//!
//! Everything here is blocking; the daemon calls it from `spawn_blocking`. Every external program
//! goes through the injected [`Runner`], so tests never run the real `curl`/`codesign`/`launchctl`.

use crate::proto::Response;
use crate::secure::trusted_dir;
use rapp_update::runner::Runner;
use rapp_update::said::{self, Part};
use rapp_update::{apply, canonical_version, fetch, is_newer, Manifest, MACOS_PLATFORM};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const OFFICIAL_URL: &str = rapp_update::DEFAULT_URL;
pub const LAUNCHCTL: &str = "/bin/launchctl";
/// `code` on a refusal because the new version is signed by someone else: install it by hand.
pub const MANUAL_INSTALL: &str = "manual_install";
pub const SIGNER_CHANGED: &str = "signer changed";
pub const BUSY: &str = "正在忙，请稍后再试";
/// Code of [`BUSY`] (i18n spec §2.3), the same as the service's.
pub const BUSY_CODE: &str = "busy";
pub const NO_PREVIOUS: &str = "没有上一版";
/// Code of [`NO_PREVIOUS`], the same as the service's.
pub const NO_PREVIOUS_CODE: &str = "no_previous";
pub const NOT_READY: &str = "新版还没下载好";
/// Code of [`NOT_READY`] (not `not_ready`: that one is kept unknown to the app).
pub const NOT_READY_CODE: &str = "upd_not_downloaded";
/// The owner's `service.json` is read only this far (it is the owner's file; root reads it).
const MAX_SERVICE_JSON: u64 = 64 * 1024;
const MAX_URL_FILE: u64 = 4096;

/// Same rule as `url_ok` in `rust/service/src/update.rs`; duplicated because `rapp-service`
/// depends on this crate. Keep the two in step.
fn url_ok(url: &str) -> bool {
    url.starts_with("https://")
        || url.starts_with("http://127.0.0.1:")
        || url.starts_with("http://127.0.0.1/")
}

/// A regular file, not followed if it is a symlink, read up to `max` bytes; `None` past that.
fn read_capped(p: &Path, max: u64) -> Option<String> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut s = String::new();
    f.take(max + 1).read_to_string(&mut s).ok()?;
    (s.len() as u64 <= max).then_some(s)
}

/// The manifest URL: the first line of `file` when it passes `url_ok`, else the official one.
pub fn update_url(file: &Path) -> String {
    read_capped(file, MAX_URL_FILE)
        .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
        .filter(|u| url_ok(u))
        .unwrap_or_else(|| OFFICIAL_URL.to_string())
}

/// The new version may replace the current one only if both carry the same signer; see
/// [`rapp_update::same_signer`] for the one bundle id switch it lets through.
pub fn same_signer(current_dr: &str, new_dr: &str) -> bool {
    rapp_update::same_signer(current_dr, new_dr)
}

/// The owner's `auto_update` switch; anything missing or unreadable counts as on.
pub fn auto_update_on(service_json: &Path) -> bool {
    read_capped(service_json, MAX_SERVICE_JSON)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("auto_update").and_then(Value::as_bool))
        .unwrap_or(true)
}

/// The update cache `support/cache/update`. `support` must already be a [`trusted_dir`]; the
/// daemon makes `cache` and `update` itself (`mkdir` 0700) and checks each the same way, so a
/// symlink, a foreign owner or a writable level is refused, never followed. `uid` is the owner
/// every level must have (root in production, the test's uid in tests).
pub fn secure_cache(support: &Path, uid: u32) -> Result<PathBuf, String> {
    trusted_dir(support, uid)?;
    let mut dir = support.to_path_buf();
    for part in ["cache", "update"] {
        dir.push(part);
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => {
                let path = dir.display().to_string();
                return Err(said::say(
                    "upd_cannot_make_dir",
                    json!({"path": &path, "error": e.to_string()}),
                    format!("建不了 {path}: {e}"),
                ));
            }
        }
        trusted_dir(&dir, uid)?;
    }
    Ok(dir)
}

fn signer_changed() -> Response {
    Response::err(SIGNER_CHANGED).with("code", Value::from(MANUAL_INSTALL))
}

/// Fixed words with their code (i18n spec §2.3).
fn say(code: &str, zh: &str) -> String {
    said::say(code, json!({}), zh)
}

/// A refusal with `text`'s codes beside it (`error_codes`), for the owner's service to send on to the app.
fn refuse(text: &str) -> Response {
    let r = Response::err(text);
    match said::codes_json(text) {
        Some(c) => r.with("error_codes", c),
        None => r,
    }
}

#[derive(Debug, Clone)]
struct Progress {
    version: String,
    /// fetching | ready | switching | failed
    phase: &'static str,
    size: u64,
    error: Option<String>,
    /// `error`'s codes for the app, sent as `error_codes`.
    error_codes: Option<Vec<Part>>,
    code: Option<&'static str>,
}

#[derive(Default)]
struct UpState {
    /// A fetch, apply or rollback is running (or an apply succeeded and the daemon is restarting).
    busy: bool,
    current: Option<Progress>,
    /// The verified, unpacked new app.
    ready: Option<(String, PathBuf)>,
    /// Versions refused for a different signer; neither a manual fetch nor the hourly check
    /// downloads them again.
    refused: HashSet<String>,
    /// The version in `previous/`, read once (`plutil`) and dropped after every swap.
    previous: Option<Option<String>>,
}

pub struct Updater {
    pub app: PathBuf,
    pub support_dir: PathBuf,
    /// `support_dir/cache/update`, checked by [`secure_cache`] before every use.
    pub cache_dir: PathBuf,
    /// Who must own `support_dir` and the cache levels (production root).
    pub dir_uid: u32,
    runner: Arc<dyn Runner>,
    st: Mutex<UpState>,
}

/// What the hourly check did.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    Busy,
    UpToDate,
    /// The newer version was refused for its signer before; not downloaded again.
    Refused(String),
    /// Downloaded and verified, but `may_swap` said no (someone logged in or a host is live);
    /// it stays ready for the owner's service.
    Deferred(String),
    /// Swapped in; the daemon should restart.
    Applied(String),
}

impl Updater {
    pub fn new(
        app: PathBuf,
        support_dir: PathBuf,
        dir_uid: u32,
        runner: Arc<dyn Runner>,
    ) -> Updater {
        Updater {
            app,
            cache_dir: support_dir.join("cache").join("update"),
            support_dir,
            dir_uid,
            runner,
            st: Mutex::new(UpState::default()),
        }
    }

    fn st(&self) -> MutexGuard<'_, UpState> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn r(&self) -> &dyn Runner {
        &*self.runner
    }

    fn previous_dir(&self) -> PathBuf {
        self.support_dir.join("previous")
    }

    pub fn url(&self) -> String {
        update_url(&self.support_dir.join("update-url"))
    }

    /// `update`, `previous` and `update_url` for the status reply.
    pub fn status_fields(&self) -> Map<String, Value> {
        let update = match self.st().current.clone() {
            None => Value::Null,
            Some(p) => {
                let progress = match p.phase {
                    "fetching" if p.size > 0 => {
                        let have = std::fs::metadata(fetch::part_path(&self.cache_dir, &p.version))
                            .map(|m| m.len())
                            .unwrap_or(0);
                        (have.saturating_mul(100) / p.size).min(99)
                    }
                    "ready" | "switching" => 100,
                    _ => 0,
                };
                let mut u = json!({"version": p.version, "phase": p.phase, "progress": progress});
                if let Some(e) = p.error {
                    u["error"] = Value::from(e);
                }
                if let Some(c) = &p.error_codes {
                    u["error_codes"] = said::to_json(c);
                }
                if let Some(c) = p.code {
                    u["code"] = Value::from(c);
                }
                u
            }
        };
        let cached = self.st().previous.clone();
        let previous = cached.unwrap_or_else(|| {
            let prev = apply::previous_app(&self.previous_dir());
            let v = prev
                .is_dir()
                .then(|| apply::bundle_version(self.r(), &prev))
                .flatten();
            self.st().previous = Some(v.clone());
            v
        });
        let previous = previous.map_or(Value::Null, Value::from);
        let mut m = Map::new();
        m.insert("update".into(), update);
        m.insert("previous".into(), previous);
        m.insert("update_url".into(), Value::from(self.url()));
        m
    }

    fn fail(&self, version: &str, error: &str, code: Option<&'static str>) {
        let mut st = self.st();
        st.busy = false;
        if code == Some(MANUAL_INSTALL) {
            st.refused.insert(version.to_string());
        }
        st.current = Some(Progress {
            version: version.to_string(),
            phase: "failed",
            size: 0,
            error: Some(error.to_string()),
            error_codes: said::parts_of(error),
            code,
        });
    }

    fn refused_before(st: &UpState, version: &str) -> bool {
        st.refused.contains(version)
    }

    /// `Ok(true)`: the caller runs [`Updater::run_fetch`]; `Ok(false)`: already downloaded.
    pub fn start_fetch(&self, version: &str) -> Result<bool, Response> {
        let mut st = self.st();
        if Self::refused_before(&st, version) {
            return Err(signer_changed());
        }
        if st.busy {
            return Err(refuse(&say(BUSY_CODE, BUSY)));
        }
        if st.ready.as_ref().is_some_and(|(v, _)| v == version) {
            return Ok(false);
        }
        st.busy = true;
        st.ready = None;
        st.current = Some(Progress {
            version: version.to_string(),
            phase: "fetching",
            size: 0,
            error: None,
            error_codes: None,
            code: None,
        });
        Ok(true)
    }

    /// Checks (and makes) `support/cache/update` before anything is written there.
    fn cache(&self) -> Result<(), String> {
        secure_cache(&self.support_dir, self.dir_uid).map(|_| ())
    }

    fn manifest(&self) -> Result<Option<Manifest>, String> {
        self.manifest_with_proxy(None)
    }

    fn manifest_with_proxy(&self, proxy: Option<&str>) -> Result<Option<Manifest>, String> {
        self.cache()?;
        fetch::fetch_manifest_for_with_proxy(self.r(), &self.url(), &self.cache_dir, MACOS_PLATFORM, proxy)
    }

    /// Download, sha256 and signature checks for `version` (after [`Updater::start_fetch`]).
    pub fn run_fetch(&self, version: &str) -> Result<(), String> {
        self.run_fetch_with_proxy(version, None)
    }

    /// Like [`Updater::run_fetch`], optionally routing curl through `proxy`.
    pub fn run_fetch_with_proxy(&self, version: &str, proxy: Option<&str>) -> Result<(), String> {
        let m = match self
            .manifest_with_proxy(proxy)
            .and_then(|m| m.ok_or_else(|| say("upd_no_mac_pkg", "升级源里没有这台 Mac 的安装包")))
        {
            Ok(m) => m,
            Err(e) => {
                self.fail(version, &e, None);
                return Err(e);
            }
        };
        self.fetch_verify_with_proxy(version, &m, proxy)
    }

    fn fetch_verify(&self, version: &str, m: &Manifest) -> Result<(), String> {
        self.fetch_verify_with_proxy(version, m, None)
    }

    fn fetch_verify_with_proxy(
        &self,
        version: &str,
        m: &Manifest,
        proxy: Option<&str>,
    ) -> Result<(), String> {
        let r = self.fetch_verify_inner(version, m, proxy);
        match &r {
            Ok(app) => {
                let mut st = self.st();
                st.busy = false;
                st.ready = Some((version.to_string(), app.clone()));
                if let Some(p) = st.current.as_mut() {
                    p.phase = "ready";
                }
            }
            Err((e, code)) => self.fail(version, e, *code),
        }
        r.map(|_| ()).map_err(|(e, _)| e)
    }

    fn fetch_verify_inner(
        &self,
        version: &str,
        m: &Manifest,
        proxy: Option<&str>,
    ) -> Result<PathBuf, (String, Option<&'static str>)> {
        let plain = |e: String| (e, None);
        if canonical_version(&m.version).as_deref() != Some(version) {
            let got: String = m.version.chars().take(32).collect();
            return Err(plain(said::say(
                "upd_feed_version",
                json!({"got": &got, "want": version}),
                format!("升级源现在给的是 {got}，不是 {version}"),
            )));
        }
        if let Some(p) = self.st().current.as_mut() {
            p.size = m.asset.size;
        }
        let (zip, _) = fetch::download_with_proxy(self.r(), &self.cache_dir, m, proxy)
            .map_err(|f| plain(f.reason))?;
        let current = apply::designated(self.r(), &self.app).unwrap_or_default();
        let v = apply::verify(self.r(), &zip, &self.cache_dir, version, &current)
            .map_err(|f| plain(f.reason))?;
        // sf-clock: codesign says this computer's clock is behind the signature. Not a new signer: nothing goes in, and
        // the next fetch looks again (the service holds it and tells the owner).
        if v.clock {
            return Err(plain(rapp_update::clock::clock_reason(None)));
        }
        let new = apply::designated(self.r(), &v.app).unwrap_or_default();
        if !same_signer(&current, &new) {
            let _ = std::fs::remove_dir_all(self.cache_dir.join(version));
            return Err((SIGNER_CHANGED.to_string(), Some(MANUAL_INSTALL)));
        }
        Ok(v.app)
    }

    /// Swap in the downloaded `version`. `Ok`: swapped; the caller restarts the service and daemon.
    pub fn apply(&self, version: &str) -> Result<(), Response> {
        let new_app = {
            let mut st = self.st();
            if Self::refused_before(&st, version) {
                return Err(signer_changed());
            }
            if st.busy {
                return Err(refuse(&say(BUSY_CODE, BUSY)));
            }
            let Some(app) = st
                .ready
                .as_ref()
                .filter(|(v, _)| v == version)
                .map(|(_, a)| a.clone())
            else {
                return Err(refuse(&say(NOT_READY_CODE, NOT_READY)));
            };
            st.busy = true;
            if let Some(p) = st.current.as_mut() {
                p.phase = "switching";
            }
            app
        };
        let r = self.apply_inner(version, &new_app);
        match &r {
            Ok(()) => {
                let mut st = self.st();
                st.ready = None;
                st.previous = None;
                drop(st);
                let _ = std::fs::remove_file(fetch::zip_path(&self.cache_dir, version));
                let _ = std::fs::remove_dir_all(self.cache_dir.join(version));
            }
            Err((e, code)) => {
                // A failed swap may have moved the unpacked app or `previous/`: neither the ready
                // version nor the cached previous version can be trusted. Fetch again to retry.
                let mut st = self.st();
                st.ready = None;
                st.previous = None;
                drop(st);
                let _ = std::fs::remove_dir_all(self.cache_dir.join(version));
                self.fail(version, e, *code);
            }
        }
        r.map_err(|(e, code)| match code {
            Some(_) => signer_changed(),
            None => refuse(&e),
        })
    }

    fn apply_inner(
        &self,
        version: &str,
        new_app: &Path,
    ) -> Result<(), (String, Option<&'static str>)> {
        let plain = |e: String| (e, None);
        self.cache().map_err(plain)?;
        apply::verify_local(self.r(), new_app).map_err(|f| plain(f.reason))?;
        if apply::bundle_version(self.r(), new_app).as_deref() != Some(version) {
            return Err(plain(say("upd_new_version_mismatch", "新版的版本号对不上")));
        }
        let current = apply::designated(self.r(), &self.app).unwrap_or_default();
        let (new, clock) = apply::designated_and_clock(self.r(), new_app);
        // sf-clock: the clock went wrong since the fetch; not a new signer.
        if clock {
            return Err(plain(rapp_update::clock::clock_reason(None)));
        }
        if !same_signer(&current, new.as_deref().unwrap_or_default()) {
            return Err((SIGNER_CHANGED.to_string(), Some(MANUAL_INSTALL)));
        }
        install(self.r(), new_app, &self.app, &self.previous_dir()).map_err(plain)
    }

    /// Swap back to `previous/`. `Ok`: swapped; the caller restarts the service and daemon.
    pub fn rollback(&self) -> Result<(), Response> {
        {
            let mut st = self.st();
            if st.busy {
                return Err(refuse(&say(BUSY_CODE, BUSY)));
            }
            st.busy = true;
        }
        let prev_dir = self.previous_dir();
        let prev = apply::previous_app(&prev_dir);
        let r = if !prev.is_dir() {
            Err(say(NO_PREVIOUS_CODE, NO_PREVIOUS))
        } else if let Err(e) = trusted_dir(&self.support_dir, self.dir_uid) {
            Err(e)
        } else {
            apply::verify_local(self.r(), &prev)
                .map_err(|f| f.reason)
                .and_then(|()| install(self.r(), &prev, &self.app, &prev_dir))
        };
        if r.is_err() {
            let mut st = self.st();
            st.busy = false;
            st.previous = None; // read `previous/` again: a failed swap may have touched it
        } else {
            let mut st = self.st();
            st.ready = None;
            st.current = None;
            st.previous = None;
        }
        r.map_err(|e| refuse(&e))
    }

    /// `launchctl kickstart -k gui/<uid>/com.rapp.service`: the owner's service restarts from the new app.
    pub fn kickstart(&self, uid: u32) -> Result<(), String> {
        let target = format!("gui/{uid}/{}", crate::paths::AGENT_LABEL);
        let args = ["kickstart".to_string(), "-k".to_string(), target];
        match self.runner.run(LAUNCHCTL, &args) {
            Ok(o) if o.code == 0 => Ok(()),
            Ok(o) => Err(format!("launchctl exit {}", o.code)),
            Err(e) => Err(format!("launchctl: {e}")),
        }
    }

    /// The hourly check: a version newer than `own` is fetched, verified and swapped in.
    /// `may_swap` is asked right before the swap (the daemon re-checks that nobody logged in
    /// and no host is live meanwhile); `false` leaves the version ready, unswapped.
    pub fn check_once(&self, own: &str, may_swap: impl Fn() -> bool) -> Result<Checked, String> {
        if self.st().busy {
            return Ok(Checked::Busy);
        }
        let Some(m) = self.manifest()? else {
            return Ok(Checked::UpToDate);
        };
        if !is_newer(&m.version, own) {
            return Ok(Checked::UpToDate);
        }
        let v = canonical_version(&m.version).ok_or_else(|| say("upd_bad_version", "版本号无法解析"))?;
        if Self::refused_before(&self.st(), &v) {
            return Ok(Checked::Refused(v));
        }
        match self.start_fetch(&v) {
            Ok(true) => self.fetch_verify(&v, &m)?,
            Ok(false) => {}
            Err(resp) => return Err(resp.error.unwrap_or_default()),
        }
        if !may_swap() {
            return Ok(Checked::Deferred(v));
        }
        self.apply(&v)
            .map_err(|resp| resp.error.unwrap_or_default())?;
        Ok(Checked::Applied(v))
    }
}

fn install(
    r: &dyn Runner,
    new_app: &Path,
    bundle: &Path,
    previous_dir: &Path,
) -> Result<(), String> {
    apply::install(r, new_app, bundle, previous_dir).map_err(|e| match e {
        apply::InstallError::NeedsAdmin => say("upd_no_permission_apps", "没有权限换掉 /Applications 里的 rapp.app"),
        apply::InstallError::Failed(m) => m,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn update_url_file() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("update-url");
        assert_eq!(update_url(&f), OFFICIAL_URL);
        std::fs::write(&f, "  https://x/latest.json  \nsecond line\n").unwrap();
        assert_eq!(update_url(&f), "https://x/latest.json");
        std::fs::write(&f, "http://evil/\n").unwrap();
        assert_eq!(update_url(&f), OFFICIAL_URL);
        std::fs::write(&f, "http://127.0.0.1:8080/latest.json\n").unwrap();
        assert_eq!(update_url(&f), "http://127.0.0.1:8080/latest.json");
        std::fs::write(&f, "-K/etc/passwd\n").unwrap();
        assert_eq!(update_url(&f), OFFICIAL_URL);
        std::fs::write(&f, "").unwrap();
        assert_eq!(update_url(&f), OFFICIAL_URL);
    }

    #[test]
    fn same_signer_table() {
        let a = r#"identifier "com.rapp.rapp" and anchor apple generic and certificate leaf[subject.OU] = "TEAM""#;
        assert!(same_signer(a, a));
        assert!(!same_signer(a, &a.replace("TEAM", "OTHER")));
        assert!(!same_signer(a, ""));
        assert!(!same_signer("", a));
        assert!(!same_signer("", ""));
        assert!(!same_signer(a, &format!("{a} ")));
        // The one bundle id switch: only old → new, and only with the rest unchanged.
        let b = a.replace("com.rapp.rapp", "com.rapphub.rapp");
        assert!(same_signer(a, &b));
        assert!(same_signer(&b, &b));
        assert!(!same_signer(&b, a), "never back to the old id");
        assert!(!same_signer(a, &b.replace("TEAM", "OTHER")));
        assert!(!same_signer(a, &a.replace("com.rapp.rapp", "com.evil.rapp")));
        assert!(!same_signer(a, &format!("{b} or anchor apple")));
        assert!(!same_signer(r#"identifier "com.rapp.rapp" and "#, r#"identifier "com.rapphub.rapp" and "#));
        assert!(!same_signer(r#"cdhash H"aa""#, r#"cdhash H"bb""#));
    }

    #[test]
    fn auto_update_reads_only_the_flag() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("service.json");
        assert!(auto_update_on(&f), "missing file means on");
        std::fs::write(&f, r#"{"id":"x","auto_update":false}"#).unwrap();
        assert!(!auto_update_on(&f));
        std::fs::write(&f, r#"{"auto_update":true}"#).unwrap();
        assert!(auto_update_on(&f));
        std::fs::write(&f, r#"{"id":"x"}"#).unwrap();
        assert!(auto_update_on(&f));
        std::fs::write(&f, "not json").unwrap();
        assert!(auto_update_on(&f));
        let mut big = String::from(r#"{"auto_update":false,"pad":""#);
        big.push_str(&"x".repeat(70 * 1024));
        big.push_str("\"}");
        std::fs::write(&f, big).unwrap();
        assert!(auto_update_on(&f), "over 64 KiB is unreadable, so on");
        let link = d.path().join("link.json");
        let target = d.path().join("off.json");
        std::fs::write(&target, r#"{"auto_update":false}"#).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(auto_update_on(&link), "a symlink is not followed");
    }

    fn me() -> u32 {
        // SAFETY: getuid has no preconditions.
        unsafe { libc::getuid() }
    }

    /// A support dir like the installer's (0755) and a directory a planted link points to.
    fn support_and_target() -> (tempfile::TempDir, PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let support = d.path().join("support");
        let target = d.path().join("elsewhere");
        std::fs::create_dir(&support).unwrap();
        std::fs::set_permissions(&support, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir(&target).unwrap();
        (d, support, target)
    }

    fn empty(dir: &Path) -> bool {
        std::fs::read_dir(dir).unwrap().next().is_none()
    }

    #[test]
    fn cache_made_private() {
        let (_d, support, _) = support_and_target();
        let c = secure_cache(&support, me()).unwrap();
        assert_eq!(c, support.join("cache/update"));
        for p in [support.join("cache"), c.clone()] {
            assert_eq!(std::fs::symlink_metadata(&p).unwrap().mode() & 0o777, 0o700);
        }
        assert_eq!(
            secure_cache(&support, me()),
            Ok(c),
            "a second call accepts its own dirs"
        );
        assert!(
            secure_cache(&support, me() + 1).is_err(),
            "owned by someone else"
        );
    }

    #[test]
    fn cache_refuses_symlinked_component() {
        let (_d, support, target) = support_and_target();
        std::os::unix::fs::symlink(&target, support.join("cache")).unwrap();
        assert!(secure_cache(&support, me()).is_err());
        assert!(empty(&target), "nothing made through the link");

        std::fs::remove_file(support.join("cache")).unwrap();
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(support.join("cache"))
            .unwrap();
        std::os::unix::fs::symlink(&target, support.join("cache/update")).unwrap();
        assert!(secure_cache(&support, me()).is_err());
        assert!(empty(&target), "nothing made through the link");

        // The whole support dir as a link.
        let link = support.with_file_name("support-link");
        std::os::unix::fs::symlink(&support, &link).unwrap();
        assert!(secure_cache(&link, me()).is_err());
    }

    #[test]
    fn cache_refuses_writable_support_dir() {
        use std::os::unix::fs::PermissionsExt;
        let (_d, support, _) = support_and_target();
        for mode in [0o777, 0o775, 0o757] {
            std::fs::set_permissions(&support, std::fs::Permissions::from_mode(mode)).unwrap();
            assert!(secure_cache(&support, me()).is_err(), "{mode:o}");
            assert!(
                !support.join("cache").exists(),
                "nothing made in a writable dir"
            );
        }
        // A writable level below is refused too.
        std::fs::set_permissions(&support, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::DirBuilder::new()
            .mode(0o777)
            .create(support.join("cache"))
            .unwrap();
        std::fs::set_permissions(
            support.join("cache"),
            std::fs::Permissions::from_mode(0o777),
        )
        .unwrap();
        assert!(secure_cache(&support, me()).is_err());
        assert!(!support.join("cache/update").exists());
    }

    /// An updater whose swap fails part-way (the first rename), with a version ready and the
    /// previous version cached.
    fn failing_swap(rollback: bool) -> (tempfile::TempDir, Updater) {
        use rapp_update::fake::FakeRunner;
        use rapp_update::runner::{Out, CODESIGN, PLUTIL};
        let (d, support, _) = support_and_target();
        let app = d.path().join("Applications/rapp.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        let new_app = d.path().join("new/rapp.app");
        std::fs::create_dir_all(new_app.join("Contents")).unwrap();
        if rollback {
            std::fs::create_dir_all(support.join("previous/rapp.backup/Contents")).unwrap();
        }
        let r = FakeRunner::new()
            .on(CODESIGN, |a| {
                if a[0] == "--verify" {
                    return Out::ok("");
                }
                Out { code: 0, stdout: String::new(), stderr: "designated => dr\n".into() }
            })
            .on(PLUTIL, |_| Out::ok("1.2.3\n"))
            .rename_fails(1, std::io::Error::other("boom"));
        let up = Updater::new(app, support, me(), Arc::new(r));
        {
            let mut st = up.st();
            st.ready = Some(("1.2.3".into(), new_app));
            st.previous = Some(Some("0.0.1".into()));
        }
        (d, up)
    }

    #[test]
    fn failed_apply_drops_ready_and_previous() {
        let (_d, up) = failing_swap(false);
        let resp = up.apply("1.2.3").unwrap_err();
        let e = resp.error.clone().unwrap_or_default();
        assert!(e.contains("搬不动"), "failed before the swap: {e}");
        // The refusal and the status both carry the words' codes for the app (i18n spec §2.3).
        let codes = said::codes_json(&e).expect("coded");
        assert!(codes[0]["code"].as_str().unwrap().starts_with("upd_cannot_move"), "{codes}");
        assert_eq!(resp.extra.get("error_codes"), Some(&codes));
        {
            let st = up.st();
            assert!(st.ready.is_none(), "the half-swapped version stayed ready");
            assert!(st.previous.is_none(), "the cached previous version survived a failed swap");
            assert!(!st.busy);
        }
        assert!(up.app.is_dir());
        let u = up.status_fields()["update"].clone();
        assert_eq!((&u["error"], &u["error_codes"]), (&json!(e), &codes), "{u}");
    }

    #[test]
    fn failed_rollback_drops_previous() {
        let (_d, up) = failing_swap(true);
        let resp = up.rollback().unwrap_err();
        let e = resp.error.clone().unwrap_or_default();
        assert!(e.contains("搬不动"), "failed before the swap: {e}");
        assert_eq!(resp.extra.get("error_codes"), said::codes_json(&e).as_ref());
        let st = up.st();
        assert!(st.previous.is_none(), "the cached previous version survived a failed swap");
        assert!(!st.busy);
        assert!(up.app.is_dir());
    }
}
