//! Login session facts and pure decision logic for what `rapp-svc` should supervise (Plan F Task 2).

/// Observed state of one Windows login session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFact {
    pub id: u32,
    /// User SID logged into this session, or `None` if nobody is logged in.
    pub user: Option<String>,
    /// True when the session state is `WTSActive` or `WTSConnected`.
    pub connected: bool,
    /// True when this session is attached to the physical console.
    pub console: bool,
    /// True when this session is connected over Remote Desktop / ICA.
    pub remote: bool,
}

/// What `rapp-svc` should be running right now (spec §7.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// No owner is recorded yet.
    Idle,
    /// Run `rapp-service` as the owner inside `session`.
    Owner { session: u32 },
    /// Owner is not logged in; run the SYSTEM prelogin instance.
    Prelogin { occupied: bool },
}

/// True if somebody other than `owner` is currently logged in at the physical console.
/// Remote Desktop logins of other users do not count (spec §7.2).
pub fn other_user_at_console(owner: &str, sessions: &[SessionFact]) -> bool {
    sessions.iter().any(|s| {
        s.console
            && !s.remote
            && s.user
                .as_deref()
                .is_some_and(|u| !u.eq_ignore_ascii_case(owner))
    })
}

/// Pure decision function: given the recorded `owner` SID and live `sessions`,
/// returns what `rapp-svc` should supervise (spec §7.2).
///
/// Rules:
/// - No owner -> `Idle`.
/// - Owner has one or more sessions (in any state) -> `Owner { session }`,
///   preferring the console session, then a connected session, then the lowest session id.
/// - Otherwise -> `Prelogin { occupied: other_user_at_console(owner, sessions) }`.
pub fn want(owner: Option<&str>, sessions: &[SessionFact]) -> Want {
    let Some(owner_sid) = owner else {
        return Want::Idle;
    };
    let mut best: Option<&SessionFact> = None;
    for s in sessions {
        let is_owner = s
            .user
            .as_deref()
            .is_some_and(|u| u.eq_ignore_ascii_case(owner_sid));
        if !is_owner {
            continue;
        }
        let better = match best {
            None => true,
            Some(cur) => {
                (s.console, s.connected, std::cmp::Reverse(s.id))
                    > (cur.console, cur.connected, std::cmp::Reverse(cur.id))
            }
        };
        if better {
            best = Some(s);
        }
    }
    if let Some(b) = best {
        Want::Owner { session: b.id }
    } else {
        Want::Prelogin { occupied: other_user_at_console(owner_sid, sessions) }
    }
}

#[cfg(windows)]
pub fn read() -> Vec<SessionFact> {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTSActive, WTSClientProtocolType, WTSConnected, WTSEnumerateSessionsW, WTSFreeMemory,
        WTSGetActiveConsoleSessionId, WTSQuerySessionInformationW, WTS_CURRENT_SERVER_HANDLE,
        WTS_SESSION_INFOW,
    };

    let console_id = unsafe { WTSGetActiveConsoleSessionId() };
    let mut ptr: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
    let mut count = 0u32;
    let ok = unsafe {
        WTSEnumerateSessionsW(WTS_CURRENT_SERVER_HANDLE, 0, 1, &mut ptr, &mut count)
    };
    if ok == 0 || ptr.is_null() {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(count as usize);
    // SAFETY: `ptr` points to `count` valid `WTS_SESSION_INFOW` structs until `WTSFreeMemory`.
    unsafe {
        let slice = std::slice::from_raw_parts(ptr, count as usize);
        for info in slice {
            let id = info.SessionId;
            if id == 0 {
                continue;
            }
            let connected = info.State == WTSActive || info.State == WTSConnected;
            let mut proto_ptr: *mut u16 = std::ptr::null_mut();
            let mut proto_bytes = 0u32;
            let mut remote = false;
            if WTSQuerySessionInformationW(
                WTS_CURRENT_SERVER_HANDLE,
                id,
                WTSClientProtocolType,
                &mut proto_ptr,
                &mut proto_bytes,
            ) != 0
                && !proto_ptr.is_null()
                && proto_bytes >= 2
            {
                let proto = *proto_ptr;
                remote = proto != 0;
                WTSFreeMemory(proto_ptr.cast());
            } else if !proto_ptr.is_null() {
                WTSFreeMemory(proto_ptr.cast());
            }
            let console = id == console_id && !remote;
            let user = crate::elevate::session_user_sid(id);
            out.push(SessionFact { id, user, connected, console, remote });
        }
        WTSFreeMemory(ptr.cast());
    }
    out
}
