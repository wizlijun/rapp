//! Updates in system mode (design §8): `rapp-daemon` downloads, checks and swaps `rapp.app`.
//!
//! Everything here is blocking; the daemon calls it from `spawn_blocking`. Every external program
//! goes through the injected [`Runner`], so tests never run the real `curl`/`codesign`/`launchctl`.

use crate::proto::Response;
use rapp_update::runner::Runner;
use rapp_update::{apply, canonical_version, fetch, is_newer, Manifest, MACOS_PLATFORM};
use serde_json::{json, Map, Value};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

pub const OFFICIAL_URL: &str = rapp_update::DEFAULT_URL;
pub const LAUNCHCTL: &str = "/bin/launchctl";
/// `code` on a refusal because the new version is signed by someone else: install it by hand.
pub const MANUAL_INSTALL: &str = "manual_install";
pub const SIGNER_CHANGED: &str = "signer changed";
pub const BUSY: &str = "正在忙，请稍后再试";
pub const NO_PREVIOUS: &str = "没有上一版";
pub const NOT_READY: &str = "新版还没下载好";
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

/// The new version may replace the current one only if both carry the same designated requirement.
pub fn same_signer(current_dr: &str, new_dr: &str) -> bool {
    !current_dr.is_empty() && current_dr == new_dr
}

/// The owner's `auto_update` switch; anything missing or unreadable counts as on.
pub fn auto_update_on(service_json: &Path) -> bool {
    read_capped(service_json, MAX_SERVICE_JSON)
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("auto_update").and_then(Value::as_bool))
        .unwrap_or(true)
}

fn signer_changed() -> Response {
    Response::err(SIGNER_CHANGED).with("code", Value::from(MANUAL_INSTALL))
}

#[derive(Debug, Clone)]
struct Progress {
    version: String,
    /// fetching | ready | switching | failed
    phase: &'static str,
    size: u64,
    error: Option<String>,
    code: Option<&'static str>,
}

#[derive(Default)]
struct UpState {
    /// A fetch, apply or rollback is running (or an apply succeeded and the daemon is restarting).
    busy: bool,
    current: Option<Progress>,
    /// The verified, unpacked new app.
    ready: Option<(String, PathBuf)>,
}

pub struct Updater {
    pub app: PathBuf,
    pub support_dir: PathBuf,
    pub cache_dir: PathBuf,
    runner: Arc<dyn Runner>,
    st: Mutex<UpState>,
}

/// What the hourly check did.
#[derive(Debug, PartialEq, Eq)]
pub enum Checked {
    Busy,
    UpToDate,
    /// Swapped in; the daemon should restart.
    Applied(String),
}

impl Updater {
    pub fn new(
        app: PathBuf,
        support_dir: PathBuf,
        cache_dir: PathBuf,
        runner: Arc<dyn Runner>,
    ) -> Updater {
        Updater {
            app,
            support_dir,
            cache_dir,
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
                if let Some(c) = p.code {
                    u["code"] = Value::from(c);
                }
                u
            }
        };
        let prev = apply::previous_app(&self.previous_dir());
        let previous = if prev.is_dir() {
            apply::bundle_version(self.r(), &prev).map_or(Value::Null, Value::from)
        } else {
            Value::Null
        };
        let mut m = Map::new();
        m.insert("update".into(), update);
        m.insert("previous".into(), previous);
        m.insert("update_url".into(), Value::from(self.url()));
        m
    }

    fn fail(&self, version: &str, error: &str, code: Option<&'static str>) {
        let mut st = self.st();
        st.busy = false;
        st.current = Some(Progress {
            version: version.to_string(),
            phase: "failed",
            size: 0,
            error: Some(error.to_string()),
            code,
        });
    }

    fn refused_before(st: &UpState, version: &str) -> bool {
        st.current
            .as_ref()
            .is_some_and(|p| p.version == version && p.code == Some(MANUAL_INSTALL))
    }

    /// `Ok(true)`: the caller runs [`Updater::run_fetch`]; `Ok(false)`: already downloaded.
    pub fn start_fetch(&self, version: &str) -> Result<bool, Response> {
        let mut st = self.st();
        if Self::refused_before(&st, version) {
            return Err(signer_changed());
        }
        if st.busy {
            return Err(Response::err(BUSY));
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
            code: None,
        });
        Ok(true)
    }

    fn cache(&self) -> Result<(), String> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(&self.cache_dir).map_err(|_| "建不了缓存目录".to_string())?;
        // SAFETY: geteuid has no preconditions.
        if unsafe { libc::geteuid() } == 0 {
            std::os::unix::fs::chown(&self.cache_dir, Some(0), Some(0))
                .map_err(|_| "缓存目录改不了属主".to_string())?;
        }
        std::fs::set_permissions(&self.cache_dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| "缓存目录改不了权限".to_string())
    }

    fn manifest(&self) -> Result<Option<Manifest>, String> {
        self.cache()?;
        fetch::fetch_manifest_for(self.r(), &self.url(), &self.cache_dir, MACOS_PLATFORM)
    }

    /// Download, sha256 and signature checks for `version` (after [`Updater::start_fetch`]).
    pub fn run_fetch(&self, version: &str) -> Result<(), String> {
        let m = match self
            .manifest()
            .and_then(|m| m.ok_or_else(|| "升级源里没有这台 Mac 的安装包".to_string()))
        {
            Ok(m) => m,
            Err(e) => {
                self.fail(version, &e, None);
                return Err(e);
            }
        };
        self.fetch_verify(version, &m)
    }

    fn fetch_verify(&self, version: &str, m: &Manifest) -> Result<(), String> {
        let r = self.fetch_verify_inner(version, m);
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
    ) -> Result<PathBuf, (String, Option<&'static str>)> {
        let plain = |e: String| (e, None);
        if canonical_version(&m.version).as_deref() != Some(version) {
            return Err(plain(format!(
                "升级源现在给的是 {}，不是 {version}",
                m.version.chars().take(32).collect::<String>()
            )));
        }
        if let Some(p) = self.st().current.as_mut() {
            p.size = m.asset.size;
        }
        let (zip, _) =
            fetch::download(self.r(), &self.cache_dir, m).map_err(|f| plain(f.reason))?;
        let current = apply::designated(self.r(), &self.app).unwrap_or_default();
        let v = apply::verify(self.r(), &zip, &self.cache_dir, version, &current)
            .map_err(|f| plain(f.reason))?;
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
                return Err(Response::err(BUSY));
            }
            let Some(app) = st
                .ready
                .as_ref()
                .filter(|(v, _)| v == version)
                .map(|(_, a)| a.clone())
            else {
                return Err(Response::err(NOT_READY));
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
                self.st().ready = None;
                let _ = std::fs::remove_file(fetch::zip_path(&self.cache_dir, version));
                let _ = std::fs::remove_dir_all(self.cache_dir.join(version));
            }
            Err((e, code)) => {
                if code.is_some() {
                    self.st().ready = None;
                    let _ = std::fs::remove_dir_all(self.cache_dir.join(version));
                }
                self.fail(version, e, *code);
            }
        }
        r.map_err(|(e, code)| match code {
            Some(_) => signer_changed(),
            None => Response::err(e),
        })
    }

    fn apply_inner(
        &self,
        version: &str,
        new_app: &Path,
    ) -> Result<(), (String, Option<&'static str>)> {
        let plain = |e: String| (e, None);
        apply::verify_local(self.r(), new_app).map_err(|f| plain(f.reason))?;
        if apply::bundle_version(self.r(), new_app).as_deref() != Some(version) {
            return Err(plain("新版的版本号对不上".to_string()));
        }
        let current = apply::designated(self.r(), &self.app).unwrap_or_default();
        let new = apply::designated(self.r(), new_app).unwrap_or_default();
        if !same_signer(&current, &new) {
            return Err((SIGNER_CHANGED.to_string(), Some(MANUAL_INSTALL)));
        }
        install(self.r(), new_app, &self.app, &self.previous_dir()).map_err(plain)
    }

    /// Swap back to `previous/`. `Ok`: swapped; the caller restarts the service and daemon.
    pub fn rollback(&self) -> Result<(), Response> {
        {
            let mut st = self.st();
            if st.busy {
                return Err(Response::err(BUSY));
            }
            st.busy = true;
        }
        let prev_dir = self.previous_dir();
        let prev = apply::previous_app(&prev_dir);
        let r = if !prev.is_dir() {
            Err(NO_PREVIOUS.to_string())
        } else {
            apply::verify_local(self.r(), &prev)
                .map_err(|f| f.reason)
                .and_then(|()| install(self.r(), &prev, &self.app, &prev_dir))
        };
        if r.is_err() {
            self.st().busy = false;
        } else {
            let mut st = self.st();
            st.ready = None;
            st.current = None;
        }
        r.map_err(|e| Response::err(&e))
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
    pub fn check_once(&self, own: &str) -> Result<Checked, String> {
        if self.st().busy {
            return Ok(Checked::Busy);
        }
        let Some(m) = self.manifest()? else {
            return Ok(Checked::UpToDate);
        };
        if !is_newer(&m.version, own) {
            return Ok(Checked::UpToDate);
        }
        let v = canonical_version(&m.version).ok_or("版本号无法解析")?;
        match self.start_fetch(&v) {
            Ok(true) => self.fetch_verify(&v, &m)?,
            Ok(false) => {}
            Err(resp) => return Err(resp.error.unwrap_or_default()),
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
        apply::InstallError::NeedsAdmin => "没有权限换掉 /Applications 里的 rapp.app".to_string(),
        apply::InstallError::Failed(m) => m,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
