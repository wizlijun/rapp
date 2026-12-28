//! Portable tests for `favours.rs` (Plan F Task 3 Step 1, Review Focus 2)
//! plus `#[ignore]` SYSTEM test placeholders (Step 2).

use rapp_svc_windows::favours::{
    check_helper, check_reattach, check_sas, check_spawn_host, helper_pipe_ok, HelperBook,
    HelperFor, PeerFacts, SpawnedHostFact, max_helpers,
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

// ---- secure-desktop helper: who may ask (check_helper) ----

const PRELOGIN: u32 = 500; // pid of the current prelogin `rapp-service` (session 0)
const HOST: u32 = 600; // pid of a `rapp-host` that PRELOGIN asked rapp-svc to start
const HOST_CREATED: u64 = 133_000_000_000_000_000; // its creation FILETIME

fn host(pid: u32, session: u32, created: u64, requester: u32, alive: bool) -> SpawnedHostFact {
    SpawnedHostFact { pid, session, created, requester, alive }
}

#[test]
fn check_helper_owner_table() {
    let hosts = [host(HOST, 1, HOST_CREATED, PRELOGIN, true)];
    // The owner's own rapp-host (any session, prelogin running or not) -> Owner.
    for pre in [None, Some(PRELOGIN)] {
        assert_eq!(
            check_helper(&peer(OWNER, 1, 4000, false), Some(1), OWNER, pre, &hosts),
            Ok(HelperFor::Owner)
        );
        assert_eq!(
            check_helper(&peer(OWNER, 3, 4001, false), None, OWNER, pre, &[]),
            Ok(HelperFor::Owner)
        );
    }
    // SID compared case-insensitively, as everywhere else in favours.
    assert_eq!(
        check_helper(&peer(&OWNER.to_lowercase(), 1, 4000, false), None, OWNER, None, &[]),
        Ok(HelperFor::Owner)
    );
    // Another user -> refused, also when its pid/session/created match a live prelogin host.
    assert_eq!(
        check_helper(&peer(OTHER, 1, 4002, false), None, OWNER, None, &[]),
        Err("access denied: not owner")
    );
    assert_eq!(
        check_helper(&peer(OTHER, 1, HOST, false), Some(HOST_CREATED), OWNER, Some(PRELOGIN), &hosts),
        Err("access denied: not owner")
    );
}

#[test]
fn check_helper_prelogin_host_table() {
    let live = host(HOST, 1, HOST_CREATED, PRELOGIN, true);
    let sys = peer(SYSTEM, 1, HOST, true);
    let one = [live.clone()];

    // SYSTEM, live, started for THIS prelogin instance, same session, same creation time -> ok.
    assert_eq!(
        check_helper(&sys, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &one),
        Ok(HelperFor::PreloginHost)
    );
    // Found among several hosts.
    let many = [
        host(601, 1, 1, PRELOGIN, true),
        live.clone(),
        host(602, 1, 2, PRELOGIN, false),
    ];
    assert_eq!(
        check_helper(&sys, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &many),
        Ok(HelperFor::PreloginHost)
    );

    const DENY: Result<HelperFor, &str> = Err("access denied: not a prelogin host");
    // No prelogin instance running (owner logged in / service idle) -> refused.
    assert_eq!(check_helper(&sys, Some(HOST_CREATED), OWNER, None, &one), DENY);
    // Started by an earlier prelogin instance (a different requester pid) -> refused.
    assert_eq!(check_helper(&sys, Some(HOST_CREATED), OWNER, Some(501), &one), DENY);
    // The host has exited -> refused.
    let dead = host(HOST, 1, HOST_CREATED, PRELOGIN, false);
    assert_eq!(check_helper(&sys, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &[dead]), DENY);
    // Pid not one rapp-svc started -> refused (any other SYSTEM process).
    let stranger = peer(SYSTEM, 1, 9999, true);
    assert_eq!(check_helper(&stranger, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &one), DENY);
    // The prelogin rapp-service itself (SYSTEM, session 0, not a spawned host) -> refused.
    let pre_itself = peer(SYSTEM, 0, PRELOGIN, true);
    assert_eq!(check_helper(&pre_itself, Some(7), OWNER, Some(PRELOGIN), &one), DENY);
    // Same pid, other session -> refused (session alone never decides, and must match).
    let other_session = peer(SYSTEM, 2, HOST, true);
    assert_eq!(check_helper(&other_session, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &one), DENY);
    // Same pid, different creation time (pid reused) -> refused; unknown creation time -> refused.
    assert_eq!(check_helper(&sys, Some(HOST_CREATED + 1), OWNER, Some(PRELOGIN), &one), DENY);
    assert_eq!(check_helper(&sys, None, OWNER, Some(PRELOGIN), &one), DENY);
    // No spawned hosts at all -> refused.
    assert_eq!(check_helper(&sys, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &[]), DENY);
    // Inconsistent identity: flag says SYSTEM but SID is a user, or the reverse -> refused.
    let fake_flag = peer(OTHER, 1, HOST, true);
    assert_eq!(check_helper(&fake_flag, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &one), DENY);
    let no_flag = peer(SYSTEM, 1, HOST, false);
    assert_eq!(
        check_helper(&no_flag, Some(HOST_CREATED), OWNER, Some(PRELOGIN), &one),
        Err("access denied: not owner")
    );
    // A SYSTEM peer is never treated as the owner, even if the owner setting were S-1-5-18.
    assert_eq!(check_helper(&sys, Some(HOST_CREATED), SYSTEM, None, &[]), DENY);
}

// ---- secure-desktop helper: bookkeeping (HelperBook) ----

#[test]
fn helper_book_two_requesters_in_one_session_keep_their_own_helpers() {
    // Two controllers watch the login screen: two prelogin hosts in session 1, pids 601 and 602.
    let mut book: HelperBook<&str> = HelperBook::new();
    assert_eq!(book.make_room(601, HelperFor::PreloginHost), Ok(None));
    book.insert(601, HelperFor::PreloginHost, "h601");
    assert_eq!(book.make_room(602, HelperFor::PreloginHost), Ok(None));
    book.insert(602, HelperFor::PreloginHost, "h602");
    assert_eq!(book.len(), 2);
    // Same for the owner's hosts after login.
    assert_eq!(book.make_room(4000, HelperFor::Owner), Ok(None));
    book.insert(4000, HelperFor::Owner, "h4000");
    assert_eq!(book.make_room(4001, HelperFor::Owner), Ok(None));
    book.insert(4001, HelperFor::Owner, "h4001");
    assert_eq!(book.len(), 4);
    assert!(!book.is_empty());
}

#[test]
fn helper_book_same_requester_only_replaces_its_own() {
    for kind in [HelperFor::Owner, HelperFor::PreloginHost] {
        let mut book: HelperBook<&str> = HelperBook::new();
        book.insert(601, kind, "old601");
        book.insert(602, kind, "h602");
        // 601 asks again: only its own old helper comes back to be closed.
        assert_eq!(book.make_room(601, kind), Ok(Some("old601")));
        book.insert(601, kind, "new601");
        let mut left = book.requesters();
        left.sort();
        assert_eq!(left, vec![(601, kind), (602, kind)]);
        assert_eq!(book.take_all().len(), 2);
        assert!(book.is_empty());
    }
}

#[test]
fn helper_book_caps_each_kind() {
    // Prelogin hosts: same cap as spawn-host (4). Owner: a runaway guard only (16).
    assert_eq!(max_helpers(HelperFor::PreloginHost), 4);
    assert_eq!(max_helpers(HelperFor::Owner), 16);
    for (kind, other) in [
        (HelperFor::Owner, HelperFor::PreloginHost),
        (HelperFor::PreloginHost, HelperFor::Owner),
    ] {
        let cap = max_helpers(kind) as u32;
        let mut book: HelperBook<u32> = HelperBook::new();
        for pid in 1..=cap {
            assert_eq!(book.make_room(pid, kind), Ok(None));
            book.insert(pid, kind, pid);
        }
        // One more requester of this kind refused; nobody is kicked.
        assert_eq!(book.make_room(cap + 1, kind), Err("too many helpers"));
        assert_eq!(book.len(), cap as usize);
        // A requester already in the book may still renew its own.
        assert_eq!(book.make_room(3, kind), Ok(Some(3)));
        book.insert(3, kind, 33);
        // The other kind has its own room.
        assert_eq!(book.make_room(1000, other), Ok(None));
    }
}

#[test]
fn helper_book_closes_helpers_of_requesters_that_stopped() {
    for kind in [HelperFor::Owner, HelperFor::PreloginHost] {
        let mut book: HelperBook<(u32, bool)> = HelperBook::new();
        book.insert(601, kind, (601, true));
        book.insert(602, kind, (602, false)); // its rapp-host has exited
        let dead = book.take_dead(|j| j.1);
        assert_eq!(dead, vec![(602, false)]);
        assert_eq!(book.requesters(), vec![(601, kind)]);
        // Nothing more to take on a second pass.
        assert!(book.take_dead(|j| j.1).is_empty());
    }
}

#[test]
fn helper_book_stopping_prelogin_hosts_closes_only_their_helpers() {
    let mut book: HelperBook<&str> = HelperBook::new();
    book.insert(601, HelperFor::PreloginHost, "p601");
    book.insert(4000, HelperFor::Owner, "o4000");
    book.insert(602, HelperFor::PreloginHost, "p602");
    let mut gone = book.take_kind(HelperFor::PreloginHost);
    gone.sort();
    assert_eq!(gone, vec!["p601", "p602"]);
    assert_eq!(book.requesters(), vec![(4000, HelperFor::Owner)]);
    assert_eq!(book.take_kind(HelperFor::Owner), vec!["o4000"]);
    assert!(book.is_empty());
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
