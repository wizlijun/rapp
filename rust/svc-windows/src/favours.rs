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

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH,
    };
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSConnectSessionW, WTSDisconnectSession, WTSFreeMemory, WTSQuerySessionInformationW,
        WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SERVER_HANDLE, WTS_SESSIONSTATE_LOCK,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    use crate::elevate::{self, Stdio};
    use crate::layout;
    use crate::peer::Peer;
    use crate::proto::Response;
    use crate::supervise::JobObject;

    static HELPERS: OnceLock<Mutex<HashMap<u32, JobObject>>> = OnceLock::new();

    fn helper_jobs() -> &'static Mutex<HashMap<u32, JobObject>> {
        HELPERS.get_or_init(|| Mutex::new(HashMap::new()))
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
}

#[cfg(windows)]
pub use win_impl::{helper, reattach, sas, sas_with_prelogin, stop_all_helpers};
