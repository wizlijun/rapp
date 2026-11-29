//! Portable tests for `favours.rs` (Plan F Task 3 Step 1, Review Focus 2)
//! plus `#[ignore]` SYSTEM test placeholders (Step 2).

use rapp_svc_windows::favours::helper_pipe_ok;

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
