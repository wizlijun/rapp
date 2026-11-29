//! Portable tests for `favours.rs` (Plan F Task 3 Step 1, Review Focus 2)
//! plus `#[ignore]` SYSTEM test placeholders (Step 2).

use rapp_svc_windows::favours::{
    check_reattach, check_sas, check_spawn_host, helper_pipe_ok, PeerFacts,
};
use rapp_svc_windows::sessions::SessionFact;

const OWNER: &str = "S-1-5-21-100-200-300-1001";
const OTHER: &str = "S-1-5-21-100-200-300-1002";
const SYSTEM: &str = "S-1-5-18";

fn sess(id: u32, user: Option<&str>, connected: bool, console: bool, remote: bool) -> SessionFact {
    SessionFact { id, user: user.map(String::from), connected, console, remote }
}

fn peer(sid: &str, session: u32, pid: u32, is_system: bool) -> PeerFacts {
    PeerFacts { sid: sid.into(), session, pid, is_system }
}

#[test]
fn sas_table() {
    let console_owner = [sess(2, Some(OWNER), true, true, false)];
    let owner_peer = peer(OWNER, 2, 100, false);

    // Policy off (None, Some(0), Some(2)) -> "sas policy off".
    assert_eq!(check_sas(&owner_peer, OWNER, None, &console_owner, None), Err("sas policy off"));
    assert_eq!(check_sas(&owner_peer, OWNER, None, &console_owner, Some(0)), Err("sas policy off"));
    assert_eq!(check_sas(&owner_peer, OWNER, None, &console_owner, Some(2)), Err("sas policy off"));

    // Policy 1 or 3 at console -> ok.
    assert_eq!(check_sas(&owner_peer, OWNER, None, &console_owner, Some(1)), Ok(()));
    assert_eq!(check_sas(&owner_peer, OWNER, None, &console_owner, Some(3)), Ok(()));

    // Non-owner refused.
    let other_peer = peer(OTHER, 2, 101, false);
    assert_eq!(check_sas(&other_peer, OWNER, None, &console_owner, Some(1)), Err("access denied"));

    // Owner in a remote (RDP) session -> "sas not in this session".
    let rdp_owner = [
        sess(1, None, true, true, false),
        sess(4, Some(OWNER), true, false, true),
    ];
    let rdp_peer = peer(OWNER, 4, 102, false);
    assert_eq!(
        check_sas(&rdp_peer, OWNER, None, &rdp_owner, Some(1)),
        Err("sas not in this session")
    );

    // Prelogin SYSTEM instance with unoccupied console -> ok; wrong SYSTEM pid -> refused.
    let login_screen = [sess(1, None, true, true, false)];
    let pre_peer = peer(SYSTEM, 0, 500, true);
    assert_eq!(check_sas(&pre_peer, OWNER, Some(500), &login_screen, Some(1)), Ok(()));
    assert_eq!(check_sas(&pre_peer, OWNER, Some(999), &login_screen, Some(1)), Err("access denied"));

    // Prelogin SYSTEM instance when another user sits at the console -> "other user".
    let other_console = [sess(1, Some(OTHER), true, true, false)];
    assert_eq!(
        check_sas(&pre_peer, OWNER, Some(500), &other_console, Some(1)),
        Err("other user")
    );
}

#[test]
fn reattach_table() {
    let owner_disc = peer(OWNER, 3, 200, false);

    // Other user at console -> "other user" (Review Focus 3: never disturb them).
    let occupied = [
        sess(1, Some(OTHER), true, true, false),
        sess(3, Some(OWNER), false, false, false),
    ];
    assert_eq!(check_reattach(&owner_disc, OWNER, &occupied), Err("other user"));

    // Session not disconnected (already console or active remote) -> error.
    let already_console = [sess(3, Some(OWNER), true, true, false)];
    assert_eq!(
        check_reattach(&owner_disc, OWNER, &already_console),
        Err("session not disconnected")
    );
    let active_rdp = [
        sess(1, None, true, true, false),
        sess(3, Some(OWNER), true, false, true),
    ];
    assert_eq!(
        check_reattach(&owner_disc, OWNER, &active_rdp),
        Err("session not disconnected")
    );

    // Non-owner refused.
    let other_peer = peer(OTHER, 3, 201, false);
    let ok_sessions = [
        sess(1, None, true, true, false),
        sess(3, Some(OWNER), false, false, false),
    ];
    assert_eq!(check_reattach(&other_peer, OWNER, &ok_sessions), Err("access denied"));

    // Owner disconnected + free console session -> Ok(console_id = 1).
    assert_eq!(check_reattach(&owner_disc, OWNER, &ok_sessions), Ok(1));

    // Other user only over RDP does not block reattach to unoccupied console.
    let rdp_other_and_free_console = [
        sess(1, None, true, true, false),
        sess(3, Some(OWNER), false, false, false),
        sess(4, Some(OTHER), true, false, true),
    ];
    assert_eq!(check_reattach(&owner_disc, OWNER, &rdp_other_and_free_console), Ok(1));
}

#[test]
fn spawn_host_table() {
    let serve_args = vec!["serve".to_string(), "--app".to_string(), "desktop:".to_string()];
    let pre = peer(SYSTEM, 0, 777, true);

    // Owner (non-SYSTEM) asking spawn-host -> refused (Review Focus 1).
    let owner_peer = peer(OWNER, 2, 777, false);
    assert_eq!(check_spawn_host(&owner_peer, Some(777), false, &serve_args, 0), Err("access denied"));

    // SYSTEM process that is NOT the prelogin instance -> refused.
    let other_sys = peer(SYSTEM, 0, 888, true);
    assert_eq!(check_spawn_host(&other_sys, Some(777), false, &serve_args, 0), Err("access denied"));
    assert_eq!(check_spawn_host(&pre, None, false, &serve_args, 0), Err("access denied"));

    // Occupied console -> refused with "other user" (Review Focus 3).
    assert_eq!(check_spawn_host(&pre, Some(777), true, &serve_args, 0), Err("other user"));

    // `secure-helper` or empty args -> forbidden.
    assert_eq!(
        check_spawn_host(&pre, Some(777), false, &["secure-helper".into()], 0),
        Err("forbidden args")
    );
    assert_eq!(check_spawn_host(&pre, Some(777), false, &[], 0), Err("forbidden args"));

    // Cap at 4 live hosts.
    assert_eq!(check_spawn_host(&pre, Some(777), false, &serve_args, 3), Ok(()));
    assert_eq!(
        check_spawn_host(&pre, Some(777), false, &serve_args, 4),
        Err("too many prelogin hosts")
    );
}

#[test]
fn helper_pipe_name_table() {
    let hex32 = "0123456789abcdef0123456789abcdef";
    let ok_name = format!(r"\\.\pipe\rapp-helper.2.4321.{hex32}");
    assert!(helper_pipe_ok(&ok_name, 2, 4321));

    // Wrong session.
    assert!(!helper_pipe_ok(&ok_name, 3, 4321));
    // Wrong pid.
    assert!(!helper_pipe_ok(&ok_name, 2, 4322));
    // 31 hex chars (too short).
    assert!(!helper_pipe_ok(&format!(r"\\.\pipe\rapp-helper.2.4321.{}", &hex32[..31]), 2, 4321));
    // 33 hex chars (too long).
    assert!(!helper_pipe_ok(&format!(r"\\.\pipe\rapp-helper.2.4321.{hex32}0"), 2, 4321));
    // Upper-case hex refused.
    let upper = "0123456789ABCDEF0123456789abcdef";
    assert!(!helper_pipe_ok(&format!(r"\\.\pipe\rapp-helper.2.4321.{upper}"), 2, 4321));
    // Another prefix refused.
    assert!(!helper_pipe_ok(&format!(r"\\.\pipe\something-else.2.4321.{hex32}"), 2, 4321));
    // Traversal / slashes refused.
    assert!(!helper_pipe_ok(r"\\.\pipe\rapp-helper.2.4321.../../0123456789abcdef0123456789", 2, 4321));
    assert!(!helper_pipe_ok(r"\\.\pipe\rapp-helper.2.4321.0123456789abcdef/123456789abcdef", 2, 4321));
    assert!(!helper_pipe_ok(r"\\.\pipe\rapp-helper.2.4321.0123456789abcdef\123456789abcdef", 2, 4321));
    // Empty / non-pipe.
    assert!(!helper_pipe_ok("", 2, 4321));
}

#[cfg(windows)]
#[test]
#[ignore = "requires SYSTEM service via scripts/test-windows-system.ps1"]
fn helper_request_from_another_program_of_the_owner_is_refused() {
    use rapp_svc_windows::client;
    use rapp_svc_windows::proto::Request;
    use std::time::Duration;

    // This test binary is not `rapp-host.exe`, so `rapp-svc` must refuse `Request::Helper`.
    let pid = std::process::id();
    let pipe = format!(r"\\.\pipe\rapp-helper.1.{pid}.0123456789abcdef0123456789abcdef");
    let resp = client::request(r"\\.\pipe\rapp-svc", &Request::Helper { pipe }, Duration::from_secs(2))
        .expect("connected to rapp-svc");
    assert!(!resp.ok, "non-rapp-host caller must be refused");
}
