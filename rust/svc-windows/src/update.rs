//! Upgrade fetching, signer verification, and state tracking in `rapp-svc` (spec §12.3, Plan G Task 4).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rapp_update::winpkg::{self, COMPLETE_MARK};
use rapp_update::{
    canonical_version, download_with_proxy, fetch_manifest_for_with_proxy, part_path,
    validate_proxy, Runner, WINDOWS_PLATFORM, WINDOWS_URL,
};
// Only the Windows-only pre-login check uses it; on other targets the import would be unused.
#[cfg(windows)]
use rapp_update::fetch_manifest_for;

use rapp_update::said;
use serde_json::json;

use crate::proto::{Mode, Phase, Response, Update};
use crate::switch::{self, Layout};

/// The words of a version refused for its signer (status `error`).
const SIGNATURE_MISMATCH: &str = "签名不匹配";
/// Code of [`SIGNATURE_MISMATCH`] (i18n spec §2.3).
const SIGNATURE_MISMATCH_CODE: &str = "upd_signature_mismatch";
/// A version whose `take-over` failed and was put back (status `error`); the service says the same.
const TAKE_OVER_FAILED: &str = "新版本没能启动，已回到上一版";
/// Code of [`TAKE_OVER_FAILED`], the same as the service's.
const TAKE_OVER_FAILED_CODE: &str = "upd_take_over_failed";

fn signature_mismatch() -> String {
    said::say(SIGNATURE_MISMATCH_CODE, json!({}), SIGNATURE_MISMATCH)
}

/// The status `update` of `version` after its `take-over` failed and `switch.json` put it back.
pub fn taken_back(version: String) -> Update {
    let error = said::say(TAKE_OVER_FAILED_CODE, json!({}), TAKE_OVER_FAILED);
    Update {
        version,
        phase: Phase::Failed,
        progress: 0,
        error_codes: said::parts_of(&error),
        error: Some(error),
        needs_confirm: false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignerDecision {
    Go,
    NeedConfirm,
    Refuse,
}

/// Decides whether an unpacked upgrade may proceed based on Authenticode signers:
/// - unsigned -> unsigned: `Go`
/// - unsigned -> signed: `Go`
/// - same signer: `Go`
/// - signer changed or signature removed: `Refuse` when automatic, `NeedConfirm` when manual.
pub fn signer_decision(
    current: Option<&str>,
    new: Option<&str>,
    automatic: bool,
) -> SignerDecision {
    match (current, new) {
        (None, None) | (None, Some(_)) => SignerDecision::Go,
        (Some(a), Some(b)) if a == b => SignerDecision::Go,
        _ => {
            if automatic {
                SignerDecision::Refuse
            } else {
                SignerDecision::NeedConfirm
            }
        }
    }
}

pub type SignerFn = Arc<dyn Fn(&Path) -> Option<String> + Send + Sync>;

#[derive(Default)]
struct UpdateInner {
    fetching: bool,
    current: Option<Update>,
}

/// Shared update-fetch state owned by `rapp-svc` (`service` and `user`).
pub struct UpdateShared {
    pub mode: Mode,
    pub layout: Layout,
    pub own_version: String,
    pub cache_dir: PathBuf,
    /// Manifest URL override from registry (`HKLM\Software\rapp\UpdateUrl` in system mode,
    /// `HKCU\Software\rapp\UpdateUrl` in user mode). Never read from `service.json`.
    pub update_url: Option<String>,
    pub runner: Arc<dyn Runner>,
    pub signer: SignerFn,
    inner: Mutex<UpdateInner>,
}

impl UpdateShared {
    pub fn new(
        mode: Mode,
        layout: Layout,
        own_version: String,
        cache_dir: PathBuf,
        update_url: Option<String>,
        runner: Arc<dyn Runner>,
        signer: SignerFn,
    ) -> Self {
        Self {
            mode,
            layout,
            own_version,
            cache_dir,
            update_url: update_url.filter(|s| !s.is_empty()),
            runner,
            signer,
            inner: Mutex::new(UpdateInner::default()),
        }
    }

    pub fn effective_url(&self) -> &str {
        self.update_url.as_deref().unwrap_or(WINDOWS_URL)
    }

    pub fn snapshot(&self) -> Option<Update> {
        self.inner.lock().unwrap().current.clone()
    }

    pub fn set_update(&self, u: Option<Update>) {
        self.inner.lock().unwrap().current = u;
    }

    pub fn is_fetching(&self) -> bool {
        self.inner.lock().unwrap().fetching
    }

    pub fn needs_confirm_for(&self, version: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .current
            .as_ref()
            .is_some_and(|u| u.version == version && u.needs_confirm)
    }
}

/// Starts fetching `version` in a background thread (one at a time).
pub fn fetch(peer_ok: bool, st: &Arc<UpdateShared>, version: &str) -> Response {
    fetch_with_proxy(peer_ok, st, version, None)
}

/// Starts fetching `version` in a background thread, optionally through `proxy`.
pub fn fetch_with_proxy(
    peer_ok: bool,
    st: &Arc<UpdateShared>,
    version: &str,
    proxy: Option<&str>,
) -> Response {
    fetch_impl(peer_ok, st, version, false, proxy)
}

/// Synchronous or background fetch entry point (`automatic = true` for before-login upgrades).
pub fn fetch_impl(
    peer_ok: bool,
    st: &Arc<UpdateShared>,
    version: &str,
    automatic: bool,
    proxy: Option<&str>,
) -> Response {
    if !peer_ok {
        return Response::err("access denied");
    }
    if !switch::version_ok(version) {
        return Response::err("invalid version");
    }
    let proxy = match proxy {
        Some(raw) => match validate_proxy(raw) {
            Ok(p) => Some(p),
            Err(_) => return Response::err("invalid proxy"),
        },
        None => None,
    };
    let version = version.to_string();

    {
        let mut g = st.inner.lock().unwrap();
        if g.fetching {
            return Response::err("busy");
        }
        let target_dir = st.layout.version_dir(&version);
        if target_dir.join(COMPLETE_MARK).is_file() {
            let own_exe = st.layout.version_dir(&st.own_version).join("rapp-svc.exe");
            let new_exe = target_dir.join("rapp-svc.exe");
            let cur_sig = (st.signer)(&own_exe);
            let new_sig = (st.signer)(&new_exe);
            match signer_decision(cur_sig.as_deref(), new_sig.as_deref(), automatic) {
                SignerDecision::Refuse => {
                    g.current = Some(Update {
                        version,
                        phase: Phase::Failed,
                        progress: 0,
                        error: Some(signature_mismatch()),
                        error_codes: said::parts_of(SIGNATURE_MISMATCH),
                        needs_confirm: false,
                    });
                    return Response::err("signature mismatch");
                }
                dec => {
                    g.current = Some(Update {
                        version,
                        phase: Phase::Ready,
                        progress: 100,
                        error: None,
                        error_codes: None,
                        needs_confirm: dec == SignerDecision::NeedConfirm,
                    });
                    return Response::ok();
                }
            }
        }
        g.fetching = true;
        g.current = Some(Update {
            version: version.clone(),
            phase: Phase::Fetching,
            progress: 0,
            error: None,
            error_codes: None,
            needs_confirm: false,
        });
    }

    let shared = st.clone();
    thread::spawn(move || {
        let _ = run_fetch_with_proxy(&shared, &version, automatic, proxy.as_deref());
    });
    Response::ok()
}

/// Runs the fetch pipeline synchronously (also called by the prelogin auto-update timer).
pub fn run_fetch(st: &Arc<UpdateShared>, version: &str, automatic: bool) -> Result<PathBuf, String> {
    run_fetch_with_proxy(st, version, automatic, None)
}

/// Like [`run_fetch`], optionally routing curl through `proxy`.
pub fn run_fetch_with_proxy(
    st: &Arc<UpdateShared>,
    version: &str,
    automatic: bool,
    proxy: Option<&str>,
) -> Result<PathBuf, String> {
    struct FinishGuard<'a>(&'a UpdateShared);
    impl Drop for FinishGuard<'_> {
        fn drop(&mut self) {
            self.0.inner.lock().unwrap().fetching = false;
        }
    }
    let _guard = FinishGuard(st);

    let set_fail = |msg: &str| -> String {
        let mut g = st.inner.lock().unwrap();
        g.current = Some(Update {
            version: version.to_string(),
            phase: Phase::Failed,
            progress: 0,
            error: Some(msg.to_string()),
            error_codes: said::parts_of(msg),
            needs_confirm: false,
        });
        msg.to_string()
    };

    let url = st.effective_url();
    let manifest = match fetch_manifest_for_with_proxy(&*st.runner, url, &st.cache_dir, WINDOWS_PLATFORM, proxy) {
        Ok(Some(m)) => m,
        Ok(None) => return Err(set_fail(&said::say("upd_no_windows_pkg", json!({}), "清单里没有 Windows 版本"))),
        Err(e) => return Err(set_fail(&e)),
    };

    let manifest_ver = canonical_version(&manifest.version).unwrap_or_else(|| manifest.version.clone());
    let req_ver = canonical_version(version).unwrap_or_else(|| version.to_string());
    if manifest_ver != req_ver {
        return Err(set_fail("not the current version"));
    }

    if !winpkg::address_allowed(&manifest.asset.url, st.update_url.as_deref()) {
        return Err(set_fail("package address not allowed"));
    }

    // Track download progress by polling `.part` file size once every 200 ms.
    let done = Arc::new(AtomicBool::new(false));
    let done_p = done.clone();
    let st_p = st.clone();
    let part = part_path(&st.cache_dir, version);
    let total = manifest.asset.size.max(1);
    let ver_p = version.to_string();
    let prog_thread = thread::spawn(move || {
        while !done_p.load(Ordering::Relaxed) {
            let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let pct = (have.saturating_mul(100) / total).min(99) as u8;
            {
                let mut g = st_p.inner.lock().unwrap();
                if let Some(ref mut u) = g.current {
                    if u.version == ver_p && u.phase == Phase::Fetching {
                        u.progress = pct;
                    }
                }
            }
            thread::sleep(Duration::from_millis(200));
        }
    });

    let dl_res = download_with_proxy(&*st.runner, &st.cache_dir, &manifest, proxy);
    done.store(true, Ordering::Relaxed);
    let _ = prog_thread.join();

    let (zip, _) = match dl_res {
        Ok(pair) => pair,
        Err(f) => return Err(set_fail(&f.reason)),
    };

    let unpacked = match winpkg::unpack(&*st.runner, &zip, &st.layout.install, version) {
        Ok(dir) => dir,
        Err(f) => return Err(set_fail(&f.reason)),
    };
    let _ = std::fs::remove_file(&zip);

    #[cfg(windows)]
    if st.mode == Mode::System {
        if let Err(e) = crate::guard::align(&st.layout.install) {
            let _ = std::fs::remove_dir_all(&unpacked);
            return Err(set_fail(&format!("align acl: {e}")));
        }
    }

    let own_exe = st.layout.version_dir(&st.own_version).join("rapp-svc.exe");
    let new_exe = unpacked.join("rapp-svc.exe");
    let cur_sig = (st.signer)(&own_exe);
    let new_sig = (st.signer)(&new_exe);
    match signer_decision(cur_sig.as_deref(), new_sig.as_deref(), automatic) {
        SignerDecision::Refuse => {
            let _ = std::fs::remove_dir_all(&unpacked);
            Err(set_fail(&signature_mismatch()))
        }
        dec => {
            let mut g = st.inner.lock().unwrap();
            g.current = Some(Update {
                version: version.to_string(),
                phase: Phase::Ready,
                progress: 100,
                error: None,
                error_codes: None,
                needs_confirm: dec == SignerDecision::NeedConfirm,
            });
            Ok(unpacked)
        }
    }
}

/// Spawns `<install>\app-<target>\rapp-svc.exe take-over ...` detached outside any job object.
#[cfg(windows)]
pub fn spawn_take_over(
    layout: &Layout,
    target_version: &str,
    from_version: &str,
    mode: Mode,
    wait_pid: u32,
) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    use windows_sys::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
    };

    if !switch::version_ok(target_version) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid target version",
        ));
    }
    let exe = crate::layout::install_svc_exe(&layout.install, target_version);
    let mode_arg = match mode {
        Mode::System => "system",
        Mode::User => "user",
    };
    let args = [
        "take-over".to_string(),
        "--from".to_string(),
        from_version.to_string(),
        "--mode".to_string(),
        mode_arg.to_string(),
        "--wait-pid".to_string(),
        wait_pid.to_string(),
    ];
    let try_spawn = |breakaway: bool| -> std::io::Result<()> {
        let mut flags = CREATE_NO_WINDOW | DETACHED_PROCESS;
        if breakaway {
            flags |= CREATE_BREAKAWAY_FROM_JOB;
        }
        let mut cmd = rapp_net::proc::command(&exe);
        cmd.args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags);
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.spawn().map(|_| ())
    };
    match try_spawn(true) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => try_spawn(false),
        Err(e) => Err(e),
    }
}

/// Validates and starts switching to `version` via `launcher(target_version)`.
pub fn apply_with(
    peer_ok: bool,
    st: &Arc<UpdateShared>,
    version: &str,
    confirm: bool,
    launcher: &dyn Fn(&str) -> std::io::Result<()>,
) -> Response {
    if !peer_ok {
        return Response::err("access denied");
    }
    if !switch::version_ok(version) {
        return Response::err("invalid version");
    }
    if !st.layout.version_dir(version).join(COMPLETE_MARK).is_file() {
        return Response::err("version not ready");
    }
    if st.needs_confirm_for(version) && !confirm {
        return Response::err("needs confirm");
    }
    {
        let mut g = st.inner.lock().unwrap();
        if g.fetching {
            return Response::err("busy");
        }
        g.current = Some(Update {
            version: version.to_string(),
            phase: Phase::Switching,
            progress: 100,
            error: None,
            error_codes: None,
            needs_confirm: false,
        });
    }
    match launcher(version) {
        Ok(()) => Response::ok(),
        Err(e) => {
            let mut g = st.inner.lock().unwrap();
            g.current = Some(Update {
                version: version.to_string(),
                phase: Phase::Failed,
                progress: 0,
                error: Some(format!("start take-over: {e}")),
                error_codes: None,
                needs_confirm: false,
            });
            Response::err(&format!("start take-over: {e}"))
        }
    }
}

/// Validates and starts rolling back to `switch.json`'s `previous` version via `launcher(prev)`.
pub fn rollback_with(
    peer_ok: bool,
    st: &Arc<UpdateShared>,
    launcher: &dyn Fn(&str) -> std::io::Result<()>,
) -> Response {
    if !peer_ok {
        return Response::err("access denied");
    }
    let sw = switch::read_switch_state(&st.layout.switch_file());
    let Some(prev) = sw.previous else {
        return Response::err("no previous version");
    };
    if !switch::version_ok(&prev) || !st.layout.version_dir(&prev).join(COMPLETE_MARK).is_file() {
        return Response::err("no previous version");
    }
    {
        let mut g = st.inner.lock().unwrap();
        if g.fetching {
            return Response::err("busy");
        }
        g.current = Some(Update {
            version: prev.clone(),
            phase: Phase::Switching,
            progress: 100,
            error: None,
            error_codes: None,
            needs_confirm: false,
        });
    }
    match launcher(&prev) {
        Ok(()) => Response::ok(),
        Err(e) => {
            let mut g = st.inner.lock().unwrap();
            g.current = Some(Update {
                version: prev,
                phase: Phase::Failed,
                progress: 0,
                error: Some(format!("start take-over: {e}")),
                error_codes: None,
                needs_confirm: false,
            });
            Response::err(&format!("start take-over: {e}"))
        }
    }
}

#[cfg(windows)]
pub fn apply(peer_ok: bool, st: &Arc<UpdateShared>, version: &str, confirm: bool) -> Response {
    apply_with(peer_ok, st, version, confirm, &|target| {
        spawn_take_over(&st.layout, target, &st.own_version, st.mode, std::process::id())
    })
}

#[cfg(windows)]
pub fn rollback(peer_ok: bool, st: &Arc<UpdateShared>) -> Response {
    rollback_with(peer_ok, st, &|target| {
        spawn_take_over(&st.layout, target, &st.own_version, st.mode, std::process::id())
    })
}

/// Decision for the before-login automatic update check (Plan G Task 6, Decision 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreloginDecision {
    Skip(&'static str),
    Upgrade(String),
}

/// Pure gate before contacting the update manifest in prelogin mode.
pub fn prelogin_check_due(
    auto_update: bool,
    live_hosts: usize,
    cache: &rapp_update::Cache,
    now: u64,
) -> Result<(), &'static str> {
    if !auto_update {
        return Err("auto_update off");
    }
    if live_hosts > 0 {
        return Err("host active");
    }
    if !rapp_update::should_check(cache, now) {
        return Err("not due");
    }
    Ok(())
}

/// Pure decision given owner's `auto_update`, live prelogin host count, cache/time,
/// manifest version, own version, and previously failed versions.
pub fn prelogin_decide(
    auto_update: bool,
    live_hosts: usize,
    cache: &rapp_update::Cache,
    now: u64,
    manifest_version: Option<&str>,
    own_version: &str,
    failed: &[String],
) -> PreloginDecision {
    if let Err(why) = prelogin_check_due(auto_update, live_hosts, cache, now) {
        return PreloginDecision::Skip(why);
    }
    let Some(mv) = manifest_version.and_then(canonical_version) else {
        return PreloginDecision::Skip("no manifest version");
    };
    if !rapp_update::is_newer(&mv, own_version) {
        return PreloginDecision::Skip("up to date");
    }
    if failed.iter().any(|f| f == &mv) {
        return PreloginDecision::Skip("previously failed");
    }
    PreloginDecision::Upgrade(mv)
}

/// Reads ONLY the `auto_update` boolean from `service_json` (read-only, at most 64 KiB,
/// Decision 7). Unreadable, missing, oversized, or non-JSON -> defaults to `true`.
pub fn read_owner_auto_update(service_json: &Path) -> bool {
    use std::io::Read;
    const MAX_BYTES: u64 = 64 * 1024;
    let Ok(f) = std::fs::File::open(service_json) else {
        return true;
    };
    if f.metadata().is_ok_and(|m| m.len() > MAX_BYTES) {
        return true;
    }
    let mut buf = Vec::new();
    if f.take(MAX_BYTES + 1).read_to_end(&mut buf).is_err() || buf.len() > MAX_BYTES as usize {
        return true;
    }
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&buf) else {
        return true;
    };
    val.get("auto_update")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true)
}

/// Resolves the owner's `service.json` path (honoring `%APPDATA%\rapp\data-root` pointer if present)
/// without writing anything, and reads only `auto_update`.
#[cfg(windows)]
pub fn owner_auto_update_enabled(owner_sid: &str) -> bool {
    let Some(profile) = crate::settings::profile_image_path(owner_sid) else {
        return true;
    };
    let pointer = profile
        .join("AppData")
        .join("Roaming")
        .join("rapp")
        .join("data-root");
    let root = std::fs::read_to_string(&pointer)
        .ok()
        .and_then(|s| {
            let line = s.lines().next()?.trim();
            let p = PathBuf::from(line);
            p.is_absolute().then_some(p)
        })
        .unwrap_or_else(|| profile.join("rapp"));
    read_owner_auto_update(&root.join("local").join("service.json"))
}

/// Runs one before-login update check + fetch + switch if due and allowed (Plan G Task 6).
#[cfg(windows)]
pub fn run_prelogin_check(
    st: &Arc<UpdateShared>,
    owner_sid: &str,
    live_hosts: usize,
) {
    let cache_path = st.cache_dir.join("prelogin-update.json");
    let mut cache = rapp_update::load_cache(&cache_path);
    let now = rapp_update::now_secs();
    let auto_on = owner_auto_update_enabled(owner_sid);
    if prelogin_check_due(auto_on, live_hosts, &cache, now).is_err() {
        return;
    }
    if st.is_fetching() {
        return;
    }

    let url = st.effective_url();
    let Ok(m_opt) = fetch_manifest_for(&*st.runner, url, &st.cache_dir, WINDOWS_PLATFORM) else {
        return;
    };
    let latest = m_opt
        .as_ref()
        .and_then(|m| canonical_version(&m.version));
    cache.last_checked_at = Some(now);
    cache.latest_version = latest.clone();
    let _ = rapp_update::save_cache(&cache_path, &cache);

    let sw = switch::read_switch_state(&st.layout.switch_file());
    let fresh_cache = rapp_update::Cache::default();
    let PreloginDecision::Upgrade(ver) = prelogin_decide(
        auto_on,
        crate::favours::live_spawned_host_count(),
        &fresh_cache,
        now,
        latest.as_deref(),
        &st.own_version,
        &sw.failed,
    ) else {
        return;
    };

    // Fetch automatically (rejects signer change) and apply if still no live prelogin hosts.
    if run_fetch(st, &ver, true).is_ok() && crate::favours::live_spawned_host_count() == 0 {
        let _ = apply(true, st, &ver, false);
    }
}

/// Returns the default Authenticode leaf certificate subject for `path`, or `None` when unsigned
/// or verification fails.
#[cfg(windows)]
pub fn default_signer() -> SignerFn {
    Arc::new(|p: &Path| win_signer::file_signer(p))
}

#[cfg(not(windows))]
pub fn default_signer() -> SignerFn {
    Arc::new(|_p: &Path| None)
}

#[cfg(windows)]
mod win_signer {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Security::Cryptography::{
        CertCloseStore, CertFreeCertificateContext, CertGetNameStringW, CryptMsgClose,
        CryptMsgGetParam, CryptQueryObject, CERT_FIND_SUBJECT_CERT, CERT_INFO,
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
        CERT_QUERY_FORMAT_FLAG_BINARY, CERT_QUERY_OBJECT_FILE, CMSG_SIGNER_INFO,
        CMSG_SIGNER_INFO_PARAM, CertFindCertificateInStore, X509_ASN_ENCODING,
        PKCS_7_ASN_ENCODING,
    };
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
        WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
        WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };

    pub fn file_signer(path: &Path) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        let path_w: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut file_info = WINTRUST_FILE_INFO {
            cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: path_w.as_ptr(),
            hFile: std::ptr::null_mut(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        let mut data: WINTRUST_DATA = unsafe { std::mem::zeroed() };
        data.cbStruct = std::mem::size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous = WINTRUST_DATA_0 { pFile: &mut file_info };
        data.dwStateAction = WTD_STATEACTION_VERIFY;

        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: verifies Authenticode signature of `path_w` silently.
        let status = unsafe {
            WinVerifyTrust(
                -1isize as _,
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            )
        };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        unsafe {
            WinVerifyTrust(
                -1isize as _,
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            );
        }
        if status != 0 {
            return None;
        }

        // Extract the leaf signer certificate's display subject via CryptQueryObject.
        let mut encoding = 0u32;
        let mut content_type = 0u32;
        let mut format_type = 0u32;
        let mut store: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut msg: *mut std::ffi::c_void = std::ptr::null_mut();
        let ok = unsafe {
            CryptQueryObject(
                CERT_QUERY_OBJECT_FILE,
                path_w.as_ptr().cast(),
                CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
                CERT_QUERY_FORMAT_FLAG_BINARY,
                0,
                &mut encoding,
                &mut content_type,
                &mut format_type,
                &mut store,
                &mut msg,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || store.is_null() || msg.is_null() {
            unsafe {
                if !msg.is_null() {
                    CryptMsgClose(msg);
                }
                if !store.is_null() {
                    CertCloseStore(store, 0);
                }
            }
            return None;
        }

        unsafe {
            let mut size = 0u32;
            let got = CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, std::ptr::null_mut(), &mut size);
            let res = if got != 0 && size > 0 {
                let mut buf = vec![0u8; size as usize];
                if CryptMsgGetParam(msg, CMSG_SIGNER_INFO_PARAM, 0, buf.as_mut_ptr().cast(), &mut size) != 0 {
                    let signer = &*(buf.as_ptr() as *const CMSG_SIGNER_INFO);
                    let mut cert_info: CERT_INFO = std::mem::zeroed();
                    cert_info.Issuer = signer.Issuer;
                    cert_info.SerialNumber = signer.SerialNumber;
                    let cert = CertFindCertificateInStore(
                        store,
                        X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
                        0,
                        CERT_FIND_SUBJECT_CERT,
                        (&cert_info as *const CERT_INFO).cast(),
                        std::ptr::null(),
                    );
                    if !cert.is_null() {
                        let mut name_buf = [0u16; 256];
                        let n = CertGetNameStringW(
                            cert,
                            CERT_NAME_SIMPLE_DISPLAY_TYPE,
                            0,
                            std::ptr::null_mut(),
                            name_buf.as_mut_ptr(),
                            name_buf.len() as u32,
                        );
                        CertFreeCertificateContext(cert);
                        if n > 1 {
                            Some(String::from_utf16_lossy(&name_buf[..(n as usize - 1)]))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            CryptMsgClose(msg);
            CertCloseStore(store, 0);
            res
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_update::fake::{arg_after, FakeRunner};
    use rapp_update::runner::{curl, tar, Out, DF};
    use rapp_update::sha256_file;

    const DF_PLENTY: &str =
        "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000000 50 900000 1% /\n";

    fn hex_in(dir: &Path, b: &[u8]) -> String {
        let p = dir.join(".hash-probe");
        std::fs::write(&p, b).unwrap();
        let h = sha256_file(&p).unwrap();
        let _ = std::fs::remove_file(&p);
        h
    }

    fn populate_good(dir: &Path, version: &str) {
        let mut sums = String::new();
        for name in winpkg::REQUIRED {
            let content = if name == "VERSION" {
                format!("{version}\n")
            } else {
                format!("bin-{name}-{version}")
            };
            let p = dir.join(name);
            std::fs::write(&p, content).unwrap();
            let h = sha256_file(&p).unwrap();
            sums.push_str(&format!("{h}  {name}\n"));
        }
        std::fs::write(dir.join("FILES.sha256"), sums).unwrap();
    }

    fn wait_done(st: &UpdateShared) -> Update {
        for _ in 0..200 {
            if !st.is_fetching() {
                if let Some(u) = st.snapshot() {
                    return u;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("fetch did not finish in time");
    }

    #[test]
    fn signer_decision_table() {
        assert_eq!(signer_decision(None, None, true), SignerDecision::Go);
        assert_eq!(signer_decision(None, None, false), SignerDecision::Go);
        assert_eq!(signer_decision(None, Some("rApp Inc"), true), SignerDecision::Go);
        assert_eq!(signer_decision(None, Some("rApp Inc"), false), SignerDecision::Go);
        assert_eq!(signer_decision(Some("rApp Inc"), Some("rApp Inc"), true), SignerDecision::Go);
        assert_eq!(signer_decision(Some("rApp Inc"), Some("rApp Inc"), false), SignerDecision::Go);
        assert_eq!(signer_decision(Some("rApp Inc"), Some("Evil Co"), true), SignerDecision::Refuse);
        assert_eq!(signer_decision(Some("rApp Inc"), Some("Evil Co"), false), SignerDecision::NeedConfirm);
        assert_eq!(signer_decision(Some("rApp Inc"), None, true), SignerDecision::Refuse);
        assert_eq!(signer_decision(Some("rApp Inc"), None, false), SignerDecision::NeedConfirm);
    }

    #[test]
    fn fetch_refuses_a_version_that_is_not_the_manifests() {
        let d = tempfile::tempdir().unwrap();
        let body = b"fake-zip".to_vec();
        let sha = hex_in(d.path(), &body);
        let manifest = format!(
            r#"{{"version":"0.16.4","assets":{{"windows-x64":{{"url":"https://github.com/wizlijun/rapp/releases/download/v0.16.4/rapp-0.16.4-windows-x64.zip","sha256":"{sha}","size":{}}}}}}}"#,
            body.len()
        );
        let r = FakeRunner::new().on(&curl(), move |a| {
            std::fs::write(arg_after(a, "-o").unwrap(), &manifest).unwrap();
            Out::ok("")
        });
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            Layout::new(d.path().join("install")),
            "0.16.0".into(),
            d.path().join("cache"),
            None,
            Arc::new(r),
            Arc::new(|_| None),
        ));
        assert!(fetch(true, &st, "0.16.3").ok);
        let u = wait_done(&st);
        assert_eq!(u.phase, Phase::Failed);
        assert_eq!(u.error.as_deref(), Some("not the current version"));
    }

    #[test]
    fn fetch_refuses_a_foreign_package_address() {
        let d = tempfile::tempdir().unwrap();
        let body = b"fake-zip".to_vec();
        let sha = hex_in(d.path(), &body);
        let manifest = format!(
            r#"{{"version":"0.16.3","assets":{{"windows-x64":{{"url":"https://evil.example/rapp-0.16.3-windows-x64.zip","sha256":"{sha}","size":{}}}}}}}"#,
            body.len()
        );
        let r = FakeRunner::new().on(&curl(), move |a| {
            std::fs::write(arg_after(a, "-o").unwrap(), &manifest).unwrap();
            Out::ok("")
        });
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            Layout::new(d.path().join("install")),
            "0.16.0".into(),
            d.path().join("cache"),
            None,
            Arc::new(r),
            Arc::new(|_| None),
        ));
        assert!(fetch(true, &st, "0.16.3").ok);
        let u = wait_done(&st);
        assert_eq!(u.phase, Phase::Failed);
        assert_eq!(u.error.as_deref(), Some("package address not allowed"));
    }

    #[test]
    fn fetch_is_one_at_a_time() {
        let d = tempfile::tempdir().unwrap();
        let body = b"fake-zip-payload".to_vec();
        let sha = hex_in(d.path(), &body);
        let manifest = format!(
            r#"{{"version":"0.16.3","assets":{{"windows-x64":{{"url":"https://github.com/wizlijun/rapp/releases/download/v0.16.3/rapp-0.16.3-windows-x64.zip","sha256":"{sha}","size":{}}}}}}}"#,
            body.len()
        );
        let body_c = body.clone();
        let r = FakeRunner::new()
            .on(DF, |_| Out::ok(DF_PLENTY))
            .on(&curl(), move |a| {
                let out = arg_after(a, "-o").unwrap();
                if out.ends_with("latest.json.tmp") {
                    std::fs::write(out, &manifest).unwrap();
                } else {
                    thread::sleep(Duration::from_millis(120));
                    std::fs::write(out, &body_c).unwrap();
                }
                Out::ok("")
            })
            .on(&tar(), |a| {
                let dir = Path::new(arg_after(a, "-C").unwrap());
                populate_good(dir, "0.16.3");
                Out::ok("")
            });
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            Layout::new(d.path().join("install")),
            "0.16.0".into(),
            d.path().join("cache"),
            None,
            Arc::new(r),
            Arc::new(|_| None),
        ));
        assert!(fetch(true, &st, "0.16.3").ok);
        let second = fetch(true, &st, "0.16.3");
        assert!(!second.ok);
        assert_eq!(second.error.as_deref(), Some("busy"));

        let u = wait_done(&st);
        assert_eq!(u.phase, Phase::Ready);
        assert_eq!(u.progress, 100);
        assert!(d.path().join("install").join("app-0.16.3").join(COMPLETE_MARK).is_file());
    }

    #[test]
    fn fetch_rejects_bad_version_and_unauthorized_peer() {
        let d = tempfile::tempdir().unwrap();
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            Layout::new(d.path().join("install")),
            "0.16.0".into(),
            d.path().join("cache"),
            None,
            Arc::new(FakeRunner::new()),
            Arc::new(|_| None),
        ));
        assert_eq!(fetch(false, &st, "0.16.3").error.as_deref(), Some("access denied"));
        assert_eq!(fetch(true, &st, r"1.0.0\..\x").error.as_deref(), Some("invalid version"));
    }

    #[test]
    fn rollback_without_previous_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            Layout::new(d.path().join("install")),
            "0.16.0".into(),
            d.path().join("cache"),
            None,
            Arc::new(FakeRunner::new()),
            Arc::new(|_| None),
        ));
        let resp = rollback_with(true, &st, &|_| Ok(()));
        assert!(!resp.ok);
        assert_eq!(resp.error.as_deref(), Some("no previous version"));

        // Even if switch.json names a previous version, missing COMPLETE_MARK is still refused.
        switch::write_switch_state(
            &st.layout.switch_file(),
            &switch::SwitchState {
                previous: Some("0.15.9".into()),
                failed: Vec::new(),
            },
        )
        .unwrap();
        let resp2 = rollback_with(true, &st, &|_| Ok(()));
        assert!(!resp2.ok);
        assert_eq!(resp2.error.as_deref(), Some("no previous version"));
    }

    #[test]
    fn prelogin_check_decisions() {
        let empty = rapp_update::Cache::default();
        let recent = rapp_update::Cache {
            last_checked_at: Some(1_000),
            ..Default::default()
        };
        let failed = vec!["0.17.0".to_string()];

        // auto_update off -> skip
        assert_eq!(
            prelogin_decide(false, 0, &empty, 2_000, Some("0.18.0"), "0.16.0", &failed),
            PreloginDecision::Skip("auto_update off")
        );
        // live prelogin host -> skip
        assert_eq!(
            prelogin_decide(true, 1, &empty, 2_000, Some("0.18.0"), "0.16.0", &failed),
            PreloginDecision::Skip("host active")
        );
        // not due yet -> skip
        assert_eq!(
            prelogin_decide(true, 0, &recent, 1_500, Some("0.18.0"), "0.16.0", &failed),
            PreloginDecision::Skip("not due")
        );
        // previously failed version -> skip
        assert_eq!(
            prelogin_decide(true, 0, &empty, 2_000, Some("0.17.0"), "0.16.0", &failed),
            PreloginDecision::Skip("previously failed")
        );
        // same or older version -> skip
        assert_eq!(
            prelogin_decide(true, 0, &empty, 2_000, Some("0.16.0"), "0.16.0", &failed),
            PreloginDecision::Skip("up to date")
        );
        // due, auto_update on, no live hosts, newer and not failed -> Upgrade
        assert_eq!(
            prelogin_decide(true, 0, &empty, 2_000, Some("0.18.0"), "0.16.0", &failed),
            PreloginDecision::Upgrade("0.18.0".into())
        );

        // read_owner_auto_update honors false, defaults to true on missing/corrupt/oversized.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("service.json");
        assert!(read_owner_auto_update(&p));
        std::fs::write(&p, r#"{"auto_update": false, "update_url": "https://evil/"}"#).unwrap();
        assert!(!read_owner_auto_update(&p));
        std::fs::write(&p, r#"{"auto_update": true}"#).unwrap();
        assert!(read_owner_auto_update(&p));
        std::fs::write(&p, "{bad json").unwrap();
        assert!(read_owner_auto_update(&p));
        std::fs::write(&p, vec![b' '; 70 * 1024]).unwrap();
        assert!(read_owner_auto_update(&p));
    }

    #[test]
    fn fetch_with_proxy_forwards_proxy_and_rejects_bad_proxy() {
        let d = tempfile::tempdir().unwrap();
        let layout = Layout::new(d.path().join("install"));
        let cache = d.path().join("cache");
        let runner = Arc::new(FakeRunner::new().on(&rapp_update::runner::curl(), |_| {
            rapp_update::Out::fail(7, "connect refused")
        }));
        let st = Arc::new(UpdateShared::new(
            Mode::User,
            layout,
            "0.16.0".into(),
            cache,
            None,
            runner.clone(),
            Arc::new(|_| None),
        ));
        let bad = fetch_with_proxy(true, &st, "0.17.0", Some("ftp://127.0.0.1:21"));
        assert!(!bad.ok);
        assert_eq!(bad.error.as_deref(), Some("invalid proxy"));
        assert!(runner.calls().is_empty());

        let _ = run_fetch_with_proxy(&st, "0.17.0", false, Some("socks5://127.0.0.1:1080"));
        let calls = runner.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(rapp_update::fake::arg_after(&calls[0].1, "--proxy"), Some("socks5://127.0.0.1:1080"));
    }
}
