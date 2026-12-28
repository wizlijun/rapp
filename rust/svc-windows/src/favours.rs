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

/// `S-1-5-18`, compared as text here so the pure rules compile on every OS.
const SYSTEM_SID_TEXT: &str = "S-1-5-18";

/// What `rapp-svc` knows about one `rapp-host` it started through `spawn-host`.
///
/// `rapp-svc` holds the process handle of every such host, so while an entry is in its list the
/// pid cannot be reused by another process; `created` (the creation `FILETIME` read from that
/// handle) and `session` are checked as well so a stale entry never matches a newcomer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnedHostFact {
    pub pid: u32,
    /// Login session the host was started in (the console session at that moment).
    pub session: u32,
    /// Process creation time (`FILETIME` as `u64`).
    pub created: u64,
    /// Pid of the prelogin `rapp-service` that asked for it.
    pub requester: u32,
    /// The host process has not exited.
    pub alive: bool,
}

/// Whose `rapp-host` a secure-desktop helper serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HelperFor {
    /// The owner's own `rapp-host` (system-service mode, owner logged in).
    Owner,
    /// A SYSTEM `rapp-host` the current prelogin instance asked `rapp-svc` to start.
    PreloginHost,
}

/// Live helpers allowed for each `HelperFor` kind.
///
/// Prelogin hosts: 4, the same cap as `check_spawn_host`, so every prelogin host can have one.
/// Owner: one `rapp-host` per open desktop or app session, and nothing else limits how many
/// sessions are open, so this is only a guard against runaway processes, not a limit people hit.
pub const fn max_helpers(kind: HelperFor) -> usize {
    match kind {
        HelperFor::Owner => 16,
        HelperFor::PreloginHost => 4,
    }
}

/// Pure decision for `Request::Helper` (spec §7.6): who may have `rapp-svc` start
/// `rapp-host secure-helper` for it.
///
/// - The owner (by SID, never a SYSTEM peer) -> `Owner`.
/// - A SYSTEM peer only when it is a `rapp-host` that **this** prelogin instance had `rapp-svc`
///   start and that is still running: its pid is in `hosts`, the entry is alive, the entry's
///   requester is the current `prelogin_pid`, the peer's login session equals the session the host
///   was started in, and the peer's process creation time equals the one recorded at start.
///   The session alone never decides. Every other SYSTEM process is refused.
///
/// `peer_created` is the creation time of the peer process as read by `rapp-svc` (None when it
/// could not be read). The caller still checks the image path and the pipe name.
pub fn check_helper(
    peer: &PeerFacts,
    peer_created: Option<u64>,
    owner: &str,
    prelogin_pid: Option<u32>,
    hosts: &[SpawnedHostFact],
) -> Result<HelperFor, &'static str> {
    if !peer.is_system {
        if peer.sid.eq_ignore_ascii_case(owner) {
            return Ok(HelperFor::Owner);
        }
        return Err("access denied: not owner");
    }
    const DENY: &str = "access denied: not a prelogin host";
    if !peer.sid.eq_ignore_ascii_case(SYSTEM_SID_TEXT) {
        return Err(DENY);
    }
    let Some(prelogin) = prelogin_pid else {
        return Err(DENY);
    };
    let Some(created) = peer_created else {
        return Err(DENY);
    };
    let ours = hosts.iter().any(|h| {
        h.pid == peer.pid
            && h.alive
            && h.requester == prelogin
            && h.session == peer.session
            && h.created == created
    });
    if ours {
        Ok(HelperFor::PreloginHost)
    } else {
        Err(DENY)
    }
}

/// Live secure-desktop helpers, one per requesting `rapp-host` process (not per login session),
/// so two controllers watching the same session never close each other's helper.
///
/// `J` is whatever the caller needs to close a helper and tell whether its requester still runs
/// (on Windows: the requester's process handle plus the helper's job object).
pub struct HelperBook<J> {
    entries: Vec<(u32, HelperFor, J)>,
}

impl<J> Default for HelperBook<J> {
    fn default() -> Self {
        Self::new()
    }
}

impl<J> HelperBook<J> {
    pub const fn new() -> Self {
        Self { entries: Vec::new() }
    }

    /// Makes room for `requester`'s new helper: takes out its own previous helper (the caller
    /// closes it) and leaves everyone else's alone. Refuses with `"too many helpers"` when
    /// `kind` already has `max_helpers(kind)` helpers of other requesters.
    pub fn make_room(&mut self, requester: u32, kind: HelperFor) -> Result<Option<J>, &'static str> {
        if let Some(i) = self.entries.iter().position(|e| e.0 == requester) {
            return Ok(Some(self.entries.remove(i).2));
        }
        if self.entries.iter().filter(|e| e.1 == kind).count() >= max_helpers(kind) {
            return Err("too many helpers");
        }
        Ok(None)
    }

    /// Records `requester`'s helper. Returns a previous one of the same requester, if any.
    pub fn insert(&mut self, requester: u32, kind: HelperFor, job: J) -> Option<J> {
        let old = self
            .entries
            .iter()
            .position(|e| e.0 == requester)
            .map(|i| self.entries.remove(i).2);
        self.entries.push((requester, kind, job));
        old
    }

    /// Takes out the helpers whose requester has stopped (`alive` false), for the caller to close.
    pub fn take_dead(&mut self, mut alive: impl FnMut(&J) -> bool) -> Vec<J> {
        let mut gone = Vec::new();
        let mut i = 0;
        while i < self.entries.len() {
            if alive(&self.entries[i].2) {
                i += 1;
            } else {
                gone.push(self.entries.remove(i).2);
            }
        }
        gone
    }

    /// Takes out every helper of `kind` (e.g. all prelogin hosts were stopped).
    pub fn take_kind(&mut self, kind: HelperFor) -> Vec<J> {
        let mut gone = Vec::new();
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].1 == kind {
                gone.push(self.entries.remove(i).2);
            } else {
                i += 1;
            }
        }
        gone
    }

    /// Takes out every helper (service stop).
    pub fn take_all(&mut self) -> Vec<J> {
        self.entries.drain(..).map(|e| e.2).collect()
    }

    /// `(requester pid, kind)` of every recorded helper, in insertion order.
    pub fn requesters(&self) -> Vec<(u32, HelperFor)> {
        self.entries.iter().map(|e| (e.0, e.1)).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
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
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{
        CloseHandle, DuplicateHandle, FreeLibrary, DUPLICATE_SAME_ACCESS, FILETIME, HANDLE,
        WAIT_OBJECT_0,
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
        GetCurrentProcess, GetProcessTimes, OpenProcess, WaitForSingleObject, PROCESS_DUP_HANDLE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    };

    use crate::elevate::{self, Stdio};
    use crate::layout;
    use crate::peer::Peer;
    use crate::proto::{Response, Spawned};
    use crate::supervise::JobObject;

    struct SpawnedEntry {
        pid: u32,
        /// Console session the host was started in.
        session: u32,
        /// Creation time read from `process` right after start (0 if unreadable: never matches).
        created: u64,
        /// Pid of the prelogin `rapp-service` that asked for it.
        requester: u32,
        job: JobObject,
        process: OwnedHandle,
    }

    /// One recorded secure-desktop helper. `requester` is a handle to the `rapp-host` it serves:
    /// it tells when that process stops (then `rapp-svc` closes the helper itself) and keeps the
    /// pid from being reused while the entry exists. Dropping `job` kills the helper
    /// (`KILL_ON_JOB_CLOSE`); `close_helpers` also terminates it explicitly.
    struct HelperJob {
        requester: OwnedHandle,
        job: JobObject,
    }

    static HELPERS: OnceLock<Mutex<HelperBook<HelperJob>>> = OnceLock::new();
    static SPAWNED_HOSTS: OnceLock<Mutex<Vec<SpawnedEntry>>> = OnceLock::new();

    fn helper_book() -> &'static Mutex<HelperBook<HelperJob>> {
        HELPERS.get_or_init(|| Mutex::new(HelperBook::new()))
    }

    fn close_helpers(jobs: Vec<HelperJob>) {
        for h in jobs {
            let _ = h.job.terminate(0);
        }
    }

    /// True while the process behind `h` has not exited.
    pub(super) fn process_running(h: HANDLE) -> bool {
        // SAFETY: non-blocking check whether the process handle has signaled.
        unsafe { WaitForSingleObject(h, 0) != WAIT_OBJECT_0 }
    }

    /// Creation time of the process behind `h` as a 64-bit `FILETIME`.
    pub(super) fn process_created(h: HANDLE) -> Option<u64> {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        // SAFETY: `h` is a live process handle with query rights; all out-params are valid.
        let ok = unsafe { GetProcessTimes(h, &mut created, &mut exited, &mut kernel, &mut user) };
        if ok == 0 {
            return None;
        }
        Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }

    /// Closes the helpers whose `rapp-host` has stopped (called every service tick).
    pub fn reap_helpers() {
        let dead = helper_book()
            .lock()
            .unwrap()
            .take_dead(|h| process_running(h.requester.as_raw_handle() as HANDLE));
        close_helpers(dead);
    }

    fn spawned_host_facts() -> Vec<SpawnedHostFact> {
        let list = spawned_hosts().lock().unwrap();
        list.iter()
            .map(|e| SpawnedHostFact {
                pid: e.pid,
                session: e.session,
                created: e.created,
                requester: e.requester,
                alive: process_running(e.process.as_raw_handle() as HANDLE),
            })
            .collect()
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

    /// Terminates every active prelogin `rapp-host` job and their helpers (called on prelogin
    /// exit or service stop).
    pub fn stop_all_spawned_hosts() {
        let drained: Vec<SpawnedEntry> = spawned_hosts().lock().unwrap().drain(..).collect();
        for entry in drained {
            let _ = entry.job.terminate(0);
        }
        let helpers = helper_book().lock().unwrap().take_kind(HelperFor::PreloginHost);
        close_helpers(helpers);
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
        let all = helper_book().lock().unwrap().take_all();
        close_helpers(all);
    }

    /// Starts `rapp-host.exe secure-helper --pipe <pipe>` as SYSTEM in `peer.session` for the
    /// owner's `rapp-host` or for a live `rapp-host` the current prelogin instance (`prelogin_pid`)
    /// had started (`check_helper`). One helper per requesting process: asking again replaces only
    /// its own; when the requester stops, `reap_helpers` closes its helper.
    pub fn helper(peer: &Peer, owner: &str, prelogin_pid: Option<u32>, pipe: &str) -> Response {
        reap_helpers();
        // SAFETY: opens the connected requester for wait + query; the handle is owned below.
        let raw = unsafe {
            OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, peer.pid)
        };
        if raw.is_null() {
            return Response::err("open requester process failed");
        }
        // SAFETY: `raw` is a freshly opened, valid handle owned by nobody else.
        let requester = unsafe { OwnedHandle::from_raw_handle(raw as RawHandle) };
        let created = process_created(raw);
        let kind = match check_helper(
            &peer_facts(peer),
            created,
            owner,
            prelogin_pid,
            &spawned_host_facts(),
        ) {
            Ok(k) => k,
            Err(why) => return Response::err(why),
        };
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

        // Held while starting so two requests cannot both pass the cap.
        let mut book = helper_book().lock().unwrap();
        match book.make_room(peer.pid, kind) {
            Ok(Some(prev)) => close_helpers(vec![prev]),
            Ok(None) => {}
            Err(why) => return Response::err(why),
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

        if let Some(prev) = book.insert(peer.pid, kind, HelperJob { requester, job }) {
            close_helpers(vec![prev]);
        }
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
                let created = process_created(started.process.as_raw_handle() as HANDLE).unwrap_or(0);
                spawned_hosts().lock().unwrap().push(SpawnedEntry {
                    pid: started.pid,
                    session: console_session,
                    created,
                    requester: peer.pid,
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
    helper, is_spawned_host_pid, live_spawned_host_count, reap_helpers, reattach, sas,
    sas_with_prelogin, spawn_host, spawn_term, stop_all_helpers, stop_all_spawned_hosts,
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

#[cfg(test)]
#[cfg(windows)]
mod win_tests {
    //! Windows-only: the real handle checks behind `check_helper` and `reap_helpers`.
    use super::win_impl::{process_created, process_running};
    use super::{HelperBook, HelperFor};
    use std::os::windows::io::AsRawHandle;
    use std::process::{Child, Command, Stdio};

    fn exits_at_once() -> Child {
        Command::new("cmd")
            .args(["/c", "exit", "0"])
            .stdout(Stdio::null())
            .spawn()
            .expect("spawn cmd")
    }

    fn waits_on_stdin() -> Child {
        Command::new("cmd")
            .arg("/q")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("spawn cmd")
    }

    #[test]
    fn creation_time_and_running_follow_a_real_process() {
        let mut child = exits_at_once();
        let h = child.as_raw_handle() as _;
        let created = process_created(h).expect("creation time readable");
        assert!(created > 0);
        child.wait().expect("wait");
        assert!(!process_running(h), "exited process must not count as running");
        // Still readable and unchanged after exit: a recorded host keeps its identity.
        assert_eq!(process_created(h), Some(created));

        let mut live = waits_on_stdin();
        let lh = live.as_raw_handle() as _;
        assert!(process_running(lh));
        assert_ne!(process_created(lh), None);
        let _ = live.kill();
        let _ = live.wait();
    }

    #[test]
    fn helper_book_with_real_handles_closes_only_the_stopped_requester() {
        let mut done = exits_at_once();
        done.wait().expect("wait");
        let mut live = waits_on_stdin();
        for kind in [HelperFor::Owner, HelperFor::PreloginHost] {
            let mut book: HelperBook<&Child> = HelperBook::new();
            book.insert(done.id(), kind, &done);
            book.insert(live.id(), kind, &live);
            let gone = book.take_dead(|c| process_running(c.as_raw_handle() as _));
            assert_eq!(gone.len(), 1);
            assert_eq!(gone[0].id(), done.id());
            assert_eq!(book.requesters(), vec![(live.id(), kind)]);
        }
        let _ = live.kill();
        let _ = live.wait();
    }
}
