//! Privileged favours served over `\\.\pipe\rapp-svc` (Plan F Tasks 3, 6, 7).
//!
//! Pure validation and decision helpers compile on every OS; Windows-only execution
//! lives behind `#[cfg(windows)]`.

use crate::sessions::{other_user_at_console, SessionFact};

/// Minimal peer identity facts for pure policy decisions (`sas`, `reattach`, `spawn-host`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerFacts {
    pub sid: String,
    pub session: u32,
    pub pid: u32,
    pub is_system: bool,
}

/// Validates the exact helper pipe name required by spec §7.4 / Plan F Task 3:
/// `\\.\pipe\rapp-helper.<session>.<pid>.<32 lowercase hex>` using the requester's
/// own session and pid (never another session's or another pid's).
pub fn helper_pipe_ok(name: &str, peer_session: u32, peer_pid: u32) -> bool {
    let expected_prefix = format!(r"\\.\pipe\rapp-helper.{peer_session}.{peer_pid}.");
    let Some(hex) = name.strip_prefix(&expected_prefix) else {
        return false;
    };
    hex.len() == 32 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Pure decision for `Request::Sas` (Plan F Task 6).
///
/// Allowed when:
/// - peer is the owner OR the prelogin instance (or its console host) started by `rapp-svc`,
/// - `SoftwareSASGeneration` policy is `Some(1)` or `Some(3)` (services allowed),
/// - peer's session is the active physical console session (or prelogin session 0 while console is unoccupied).
pub fn check_sas(
    peer: &PeerFacts,
    owner: &str,
    prelogin_pid: Option<u32>,
    sessions: &[SessionFact],
    policy: Option<u32>,
) -> Result<(), &'static str> {
    let is_owner = peer.sid.eq_ignore_ascii_case(owner);
    let is_prelogin = peer.is_system && prelogin_pid == Some(peer.pid);
    if !is_owner && !is_prelogin {
        return Err("access denied");
    }
    match policy {
        Some(1) | Some(3) => {}
        _ => return Err("sas policy off"),
    }
    if is_prelogin {
        if other_user_at_console(owner, sessions) {
            return Err("other user");
        }
        let has_console = sessions.iter().any(|s| s.console && !s.remote);
        if !has_console {
            return Err("sas not in this session");
        }
        return Ok(());
    }
    let peer_is_console = sessions
        .iter()
        .any(|s| s.id == peer.session && s.console && !s.remote);
    if !peer_is_console {
        return Err("sas not in this session");
    }
    Ok(())
}

/// Pure decision for `Request::Reattach` (Plan F Task 6, Review Focus 3).
/// Returns the target console session id to connect `peer.session` into.
pub fn check_reattach(
    peer: &PeerFacts,
    owner: &str,
    sessions: &[SessionFact],
) -> Result<u32, &'static str> {
    if !peer.sid.eq_ignore_ascii_case(owner) {
        return Err("access denied");
    }
    // Never disturb another user logged in at the physical console.
    if other_user_at_console(owner, sessions) {
        return Err("other user");
    }
    let Some(mine) = sessions.iter().find(|s| s.id == peer.session) else {
        return Err("session not disconnected");
    };
    if mine.connected || mine.console {
        return Err("session not disconnected");
    }
    let Some(console) = sessions
        .iter()
        .find(|s| s.console && !s.remote && s.user.is_none())
    else {
        return Err("no free console session");
    };
    Ok(console.id)
}

/// Pure decision for `Request::SpawnHost` (Plan F Task 7, Review Focus 1 & 3).
pub fn check_spawn_host(
    peer: &PeerFacts,
    prelogin_pid: Option<u32>,
    occupied: bool,
    args: &[String],
    live_count: usize,
) -> Result<(), &'static str> {
    if !peer.is_system || prelogin_pid != Some(peer.pid) {
        return Err("access denied");
    }
    if occupied {
        return Err("other user");
    }
    if args.is_empty()
        || args
            .first()
            .is_some_and(|a| a.eq_ignore_ascii_case("secure-helper"))
    {
        return Err("forbidden args");
    }
    if live_count >= 4 {
        return Err("too many prelogin hosts");
    }
    Ok(())
}

/// Pure decision for `Request::SpawnTerm`: only the verified owner's `rapp-term` may ask `rapp-svc`
/// to start a detached elevated `rapp-term.exe run ...` session.
pub fn check_spawn_term(peer: &PeerFacts, owner: &str, args: &[String]) -> Result<(), &'static str> {
    if !peer.sid.eq_ignore_ascii_case(owner) {
        return Err("access denied");
    }
    if args.first().map(String::as_str) != Some("run") {
        return Err("forbidden args");
    }
    if args.iter().any(|a| a.contains('\0')) {
        return Err("forbidden args");
    }
    Ok(())
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, OwnedHandle};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        CloseHandle, DuplicateHandle, FreeLibrary, DUPLICATE_SAME_ACCESS, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
    };
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSConnectSessionW, WTSDisconnectSession, WTSFreeMemory, WTSGetActiveConsoleSessionId,
        WTSQuerySessionInformationW, WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE,
        WTS_SESSIONSTATE_LOCK,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, WaitForSingleObject, PROCESS_DUP_HANDLE,
    };

    use crate::elevate::{self, Stdio};
    use crate::layout;
    use crate::peer::Peer;
    use crate::proto::{Response, Spawned};
    use crate::supervise::JobObject;

    struct SpawnedEntry {
        pid: u32,
        job: JobObject,
        process: OwnedHandle,
    }

    static HELPERS: OnceLock<Mutex<HashMap<u32, JobObject>>> = OnceLock::new();
    static SPAWNED_HOSTS: OnceLock<Mutex<Vec<SpawnedEntry>>> = OnceLock::new();

    fn helper_jobs() -> &'static Mutex<HashMap<u32, JobObject>> {
        HELPERS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn spawned_hosts() -> &'static Mutex<Vec<SpawnedEntry>> {
        SPAWNED_HOSTS.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn reap_dead_hosts(list: &mut Vec<SpawnedEntry>) {
        list.retain(|entry| {
            let h = entry.process.as_raw_handle() as HANDLE;
            // SAFETY: non-blocking check whether the spawned process handle has signaled.
            unsafe { WaitForSingleObject(h, 0) != WAIT_OBJECT_0 }
        });
    }

    /// Terminates every active prelogin `rapp-host` job (called on prelogin exit or service stop).
    pub fn stop_all_spawned_hosts() {
        let mut list = spawned_hosts().lock().unwrap();
        for entry in list.drain(..) {
            let _ = entry.job.terminate(0);
        }
    }

    /// True if `pid` is a currently live prelogin `rapp-host` started by `spawn_host`.
    pub fn is_spawned_host_pid(pid: u32) -> bool {
        let mut list = spawned_hosts().lock().unwrap();
        reap_dead_hosts(&mut list);
        list.iter().any(|e| e.pid == pid)
    }

    /// Number of currently live prelogin `rapp-host` processes started by `spawn_host`.
    pub fn live_spawned_host_count() -> usize {
        let mut list = spawned_hosts().lock().unwrap();
        reap_dead_hosts(&mut list);
        list.len()
    }

    fn peer_facts(peer: &Peer) -> PeerFacts {
        PeerFacts {
            sid: peer.sid.clone(),
            session: peer.session,
            pid: peer.pid,
            is_system: peer.is_system,
        }
    }

    /// Terminates every active secure-desktop helper job (called on service stop/shutdown).
    pub fn stop_all_helpers() {
        let mut map = helper_jobs().lock().unwrap();
        for (_, job) in map.drain() {
            let _ = job.terminate(0);
        }
    }

    /// Starts `rapp-host.exe secure-helper --pipe <pipe>` as SYSTEM in `peer.session`.
    pub fn helper(peer: &Peer, owner: &str, pipe: &str) -> Response {
        if !peer.sid.eq_ignore_ascii_case(owner) {
            return Response::err("access denied: not owner");
        }
        let cur_exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => return Response::err(&format!("current_exe: {e}")),
        };
        let host_exe = layout::sibling(&cur_exe, "rapp-host");
        if !peer
            .image
            .to_string_lossy()
            .eq_ignore_ascii_case(&host_exe.to_string_lossy())
        {
            return Response::err("access denied: caller must be rapp-host");
        }
        if !helper_pipe_ok(pipe, peer.session, peer.pid) {
            return Response::err("invalid helper pipe name");
        }

        {
            let mut map = helper_jobs().lock().unwrap();
            if let Some(prev) = map.remove(&peer.session) {
                let _ = prev.terminate(0);
            }
        }

        let job = match JobObject::new() {
            Ok(j) => j,
            Err(e) => return Response::err(&format!("job object: {e}")),
        };
        let args = vec![
            "secure-helper".to_string(),
            "--pipe".to_string(),
            pipe.to_string(),
        ];
        if let Err(e) = elevate::start_as_system_in_job(
            peer.session,
            &host_exe,
            &args,
            &[],
            Stdio::None,
            Some(&job),
        ) {
            return Response::err(&format!("start helper: {e}"));
        }

        helper_jobs().lock().unwrap().insert(peer.session, job);
        Response::ok()
    }

    /// Starts a detached elevated `rapp-term.exe run ...` in `peer.session` for the verified owner.
    pub fn spawn_term(
        peer: &Peer,
        owner: &str,
        args: &[String],
        cwd: Option<&str>,
        background: bool,
    ) -> Response {
        let facts = peer_facts(peer);
        if let Err(why) = check_spawn_term(&facts, owner, args) {
            return Response::err(why);
        }
        let cur_exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => return Response::err(&format!("current_exe: {e}")),
        };
        let term_exe = layout::sibling(&cur_exe, "rapp-term");
        if !peer
            .image
            .to_string_lossy()
            .eq_ignore_ascii_case(&term_exe.to_string_lossy())
        {
            return Response::err("access denied: caller must be rapp-term");
        }
        let cwd_path = cwd
            .filter(|s| !s.is_empty() && !s.contains('\0'))
            .map(std::path::Path::new);
        match elevate::start_as_elevated_user(peer.session, owner, &term_exe, args, cwd_path, background) {
            Ok(_) => Response::ok(),
            Err(e) => Response::err(&format!("spawn term: {e}")),
        }
    }

    fn send_sas_dll() -> Result<(), &'static str> {
        let mut dir = [0u16; 260];
        // SAFETY: queries `%SystemRoot%\System32` into `dir`.
        let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
        if n == 0 || n >= dir.len() {
            return Err("system directory unavailable");
        }
        let mut path = String::from_utf16_lossy(&dir[..n]);
        path.push_str(r"\sas.dll");
        let path_w: Vec<u16> = OsStr::new(&path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: loads `%SystemRoot%\System32\sas.dll` by full path and invokes `SendSAS(FALSE)`.
        unsafe {
            let module =
                LoadLibraryExW(path_w.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
            if module.is_null() {
                return Err("sas.dll load failed");
            }
            let sym = GetProcAddress(module, c"SendSAS".as_ptr().cast());
            let Some(proc_fn) = sym else {
                FreeLibrary(module);
                return Err("SendSAS symbol missing");
            };
            let send_sas: unsafe extern "system" fn(i32) = std::mem::transmute(proc_fn);
            send_sas(0);
            FreeLibrary(module);
        }
        Ok(())
    }

    /// Sends Ctrl+Alt+Del (`SendSAS(FALSE)`) when permitted by peer identity, policy, and session.
    pub fn sas(
        peer: &Peer,
        owner: &str,
        sessions: &[SessionFact],
        policy: Option<u32>,
    ) -> Response {
        sas_with_prelogin(peer, owner, None, sessions, policy)
    }

    /// Same as `sas`, additionally allowing the prelogin instance / its spawned console host.
    pub fn sas_with_prelogin(
        peer: &Peer,
        owner: &str,
        prelogin_pid: Option<u32>,
        sessions: &[SessionFact],
        policy: Option<u32>,
    ) -> Response {
        let facts = peer_facts(peer);
        if let Err(why) = check_sas(&facts, owner, prelogin_pid, sessions, policy) {
            return Response::err(why);
        }
        match send_sas_dll() {
            Ok(()) => Response::ok(),
            Err(why) => Response::err(why),
        }
    }

    fn session_is_locked(session_id: u32) -> bool {
        let mut ptr: *mut u16 = std::ptr::null_mut();
        let mut bytes = 0u32;
        // SAFETY: queries `WTSSessionInfoEx` for `session_id` and frees with `WTSFreeMemory`.
        let ok = unsafe {
            WTSQuerySessionInformationW(
                WTS_CURRENT_SERVER_HANDLE,
                session_id,
                WTSSessionInfoEx,
                &mut ptr,
                &mut bytes,
            )
        };
        if ok == 0 || ptr.is_null() {
            return false;
        }
        let locked = if (bytes as usize) >= std::mem::size_of::<WTSINFOEXW>() {
            unsafe {
                let info = &*(ptr as *const WTSINFOEXW);
                info.Level == 1
                    && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
            }
        } else {
            false
        };
        unsafe {
            WTSFreeMemory(ptr.cast());
        }
        locked
    }

    /// Connects the owner's disconnected session to the free console and verifies it is locked
    /// within 2 s (disconnecting it again with `error: "lock failed"` if not).
    pub fn reattach(peer: &Peer, owner: &str, sessions: &[SessionFact]) -> Response {
        let facts = peer_facts(peer);
        let console_id = match check_reattach(&facts, owner, sessions) {
            Ok(id) => id,
            Err(why) => return Response::err(why),
        };

        let empty_pw: [u16; 1] = [0];
        // SAFETY: attaches `peer.session` to unoccupied `console_id` synchronously (`bWait = 1`).
        let ok = unsafe {
            WTSConnectSessionW(peer.session, console_id, empty_pw.as_ptr(), 1)
        };
        if ok == 0 {
            return Response::err("reattach failed");
        }

        // Poll up to 2 s to verify the reattached session is locked (Plan F Decision 3 / Task 6).
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            if session_is_locked(peer.session) {
                return Response::ok();
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        // Not locked after 2 s -> disconnect it again and answer an error.
        unsafe {
            let _ = WTSDisconnectSession(WTS_CURRENT_SERVER_HANDLE, peer.session, 0);
        }
        Response::err("lock failed")
    }

    fn dup_into(src: HANDLE, target_proc: HANDLE) -> Result<u64, std::io::Error> {
        let mut dup: HANDLE = std::ptr::null_mut();
        // SAFETY: duplicates `src` into `target_proc` with identical access rights.
        let ok = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                src,
                target_proc,
                &mut dup,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            )
        };
        if ok == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(dup as u64)
        }
    }

    /// Starts `rapp-host.exe <args>` as SYSTEM in the active console session for the prelogin
    /// `rapp-service` instance, duplicating process + stdio pipe handles into `peer.pid` (max 4 live).
    pub fn spawn_host(
        peer: &Peer,
        prelogin_pid: Option<u32>,
        occupied: bool,
        args: &[String],
    ) -> Response {
        let live_count = {
            let mut list = spawned_hosts().lock().unwrap();
            reap_dead_hosts(&mut list);
            list.len()
        };
        let facts = peer_facts(peer);
        if let Err(why) = check_spawn_host(&facts, prelogin_pid, occupied, args, live_count) {
            return Response::err(why);
        }

        let cur_exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => return Response::err(&format!("current_exe: {e}")),
        };
        let host_exe = layout::sibling(&cur_exe, "rapp-host");
        let console_session = unsafe { WTSGetActiveConsoleSessionId() };
        if console_session == 0xFFFF_FFFF {
            return Response::err("no console session");
        }

        let job = match JobObject::new() {
            Ok(j) => j,
            Err(e) => return Response::err(&format!("job object: {e}")),
        };
        let started = match elevate::start_as_system_in_job(
            console_session,
            &host_exe,
            args,
            &[],
            Stdio::All,
            Some(&job),
        ) {
            Ok(s) => s,
            Err(e) => return Response::err(&format!("spawn host: {e}")),
        };

        // Duplicate process + stdio handles into the requesting prelogin `rapp-service` process.
        let req_proc = unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, peer.pid) };
        if req_proc.is_null() {
            let _ = job.terminate(1);
            return Response::err("open requester process failed");
        }
        let dup_res = (|| -> Result<Spawned, std::io::Error> {
            let proc_h = dup_into(started.process.as_raw_handle() as HANDLE, req_proc)?;
            let stdin_h = dup_into(
                started.stdin.as_ref().expect("stdin pipe").as_raw_handle() as HANDLE,
                req_proc,
            )?;
            let stdout_h = dup_into(
                started.stdout.as_ref().expect("stdout pipe").as_raw_handle() as HANDLE,
                req_proc,
            )?;
            let stderr_h = dup_into(
                started.stderr.as_ref().expect("stderr pipe").as_raw_handle() as HANDLE,
                req_proc,
            )?;
            Ok(Spawned {
                pid: started.pid,
                process: proc_h,
                stdin: stdin_h,
                stdout: stdout_h,
                stderr: stderr_h,
            })
        })();
        unsafe {
            CloseHandle(req_proc);
        }

        match dup_res {
            Ok(spawned) => {
                spawned_hosts().lock().unwrap().push(SpawnedEntry {
                    pid: started.pid,
                    job,
                    process: started.process,
                });
                // Drop parent's own stdio ends so only the requester owns them.
                drop(started.stdin);
                drop(started.stdout);
                drop(started.stderr);
                Response { ok: true, spawned: Some(spawned), ..Default::default() }
            }
            Err(e) => {
                let _ = job.terminate(1);
                Response::err(&format!("duplicate handles: {e}"))
            }
        }
    }
}

#[cfg(windows)]
pub use win_impl::{
    helper, is_spawned_host_pid, live_spawned_host_count, reattach, sas, sas_with_prelogin,
    spawn_host, spawn_term, stop_all_helpers, stop_all_spawned_hosts,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_spawn_term_allows_owner_run_only() {
        let owner = "S-1-5-21-100";
        let owner_peer = PeerFacts {
            sid: owner.into(),
            session: 1,
            pid: 42,
            is_system: false,
        };
        let other_peer = PeerFacts {
            sid: "S-1-5-21-999".into(),
            session: 1,
            pid: 43,
            is_system: false,
        };
        assert_eq!(check_spawn_term(&owner_peer, owner, &["run".into(), "--ticket".into(), "t".into()]), Ok(()));
        assert_eq!(check_spawn_term(&other_peer, owner, &["run".into()]), Err("access denied"));
        assert_eq!(check_spawn_term(&owner_peer, owner, &[]), Err("forbidden args"));
        assert_eq!(check_spawn_term(&owner_peer, owner, &["serve".into()]), Err("forbidden args"));
        assert_eq!(check_spawn_term(&owner_peer, owner, &["run".into(), "a\0b".into()]), Err("forbidden args"));
    }
}
