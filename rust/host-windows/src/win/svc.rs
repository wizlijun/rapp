//! Client interface from `rapp-host` to `rapp-svc` (Plan F Task 3, Decision 6).

use std::sync::OnceLock;
use std::time::Duration;

use rapp_svc_windows::client::{self, ClientError};
use rapp_svc_windows::layout::pipe_name;
use rapp_svc_windows::proto::{Mode, Request, Response};

/// Resident supervisor mode discovered by querying `\\.\pipe\rapp-svc` (cached for worker's life).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resident {
    System,
    User,
    None,
}

const SYSTEM_PIPE: &str = r"\\.\pipe\rapp-svc";

fn probe_resident() -> Resident {
    // `client::request` verifies that the server on `\\.\pipe\rapp-svc` is SYSTEM (`S-1-5-18`)
    // and its executable image is `rapp-svc.exe`.
    if let Ok(resp) = client::request(SYSTEM_PIPE, &Request::Status, Duration::from_secs(2)) {
        if resp.ok && resp.status.as_ref().is_some_and(|s| s.mode == Mode::System) {
            return Resident::System;
        }
    }
    if let Ok(sid) = rapp_net::win::current_user_sid() {
        let user_pipe = pipe_name(Mode::User, &sid);
        if let Ok(resp) = client::request(&user_pipe, &Request::Status, Duration::from_secs(1)) {
            if resp.ok && resp.status.as_ref().is_some_and(|s| s.mode == Mode::User) {
                return Resident::User;
            }
        }
    }
    Resident::None
}

/// Discovers and caches how `rapp-svc` is supervising this machine (Plan F Decision 6).
pub fn resident() -> Resident {
    static MODE: OnceLock<Resident> = OnceLock::new();
    *MODE.get_or_init(probe_resident)
}

/// Sends a privileged favour request to the system service pipe `\\.\pipe\rapp-svc`.
pub fn ask(req: &Request) -> Result<Response, ClientError> {
    client::request(SYSTEM_PIPE, req, Duration::from_secs(10))
}
