//! Privileged favours served over `\\.\pipe\rapp-svc` (Plan F Tasks 3, 6, 7).
//!
//! Pure validation and decision helpers compile on every OS; Windows-only execution
//! lives behind `#[cfg(windows)]`.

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

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};

    use crate::elevate::{self, Stdio};
    use crate::layout;
    use crate::peer::Peer;
    use crate::proto::Response;
    use crate::supervise::JobObject;

    static HELPERS: OnceLock<Mutex<HashMap<u32, JobObject>>> = OnceLock::new();

    fn helper_jobs() -> &'static Mutex<HashMap<u32, JobObject>> {
        HELPERS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    /// Terminates every active secure-desktop helper job (called on service stop/shutdown).
    pub fn stop_all_helpers() {
        let mut map = helper_jobs().lock().unwrap();
        for (_, job) in map.drain() {
            let _ = job.terminate(0);
        }
    }

    /// Starts `rapp-host.exe secure-helper --pipe <pipe>` as SYSTEM in `peer.session`.
    ///
    /// Checks in exact order and refuses on the first failure:
    /// 1. `peer.sid` matches `owner`
    /// 2. `peer.image` is `layout::sibling(current_exe, "rapp-host")`
    /// 3. `helper_pipe_ok(pipe, peer.session, peer.pid)`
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

        // End any previous helper for this login session before starting a replacement.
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
}

#[cfg(windows)]
pub use win_impl::{helper, stop_all_helpers};
