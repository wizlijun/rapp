//! Tests for session following (`sessions.rs`), sibling path validation (`elevate.rs`),
//! and install-directory ACL checks (`guard.rs`) — Plan F Task 2.

use rapp_svc_windows::sessions::{other_user_at_console, want, SessionFact, Want};

const OWNER: &str = "S-1-5-21-100-200-300-1001";
const OTHER: &str = "S-1-5-21-100-200-300-1002";

fn sess(id: u32, user: Option<&str>, connected: bool, console: bool, remote: bool) -> SessionFact {
    SessionFact { id, user: user.map(String::from), connected, console, remote }
}

#[test]
fn want_table() {
    // 1. No owner -> Idle.
    assert_eq!(want(None, &[sess(1, Some(OWNER), true, true, false)]), Want::Idle);

    // 2. Owner at the console -> Owner { session }.
    assert_eq!(
        want(Some(OWNER), &[sess(2, Some(OWNER), true, true, false)]),
        Want::Owner { session: 2 }
    );

    // 3. Owner only in a disconnected session, nobody at the console -> Owner (that session).
    let disc = [
        sess(1, None, true, true, false),
        sess(3, Some(OWNER), false, false, false),
    ];
    assert_eq!(want(Some(OWNER), &disc), Want::Owner { session: 3 });
    assert!(!other_user_at_console(OWNER, &disc));

    // 4. Owner disconnected and another user at the console -> Owner (and other_user_at_console true).
    let switched = [
        sess(1, Some(OTHER), true, true, false),
        sess(3, Some(OWNER), false, false, false),
    ];
    assert_eq!(want(Some(OWNER), &switched), Want::Owner { session: 3 });
    assert!(other_user_at_console(OWNER, &switched));

    // 5. Nobody logged in -> Prelogin { occupied: false }.
    let nobody = [sess(1, None, true, true, false)];
    assert_eq!(want(Some(OWNER), &nobody), Want::Prelogin { occupied: false });
    assert!(!other_user_at_console(OWNER, &nobody));

    // 6. Another user at the console, owner absent -> Prelogin { occupied: true }.
    let occupied = [sess(1, Some(OTHER), true, true, false)];
    assert_eq!(want(Some(OWNER), &occupied), Want::Prelogin { occupied: true });
    assert!(other_user_at_console(OWNER, &occupied));

    // 7. Another user only over Remote Desktop -> Prelogin { occupied: false }.
    let rdp_other = [
        sess(1, None, true, true, false),
        sess(4, Some(OTHER), true, false, true),
    ];
    assert_eq!(want(Some(OWNER), &rdp_other), Want::Prelogin { occupied: false });
    assert!(!other_user_at_console(OWNER, &rdp_other));

    // 8. Owner in two sessions -> prefer the console one over connected/lower id.
    let two_sessions = [
        sess(1, Some(OWNER), true, false, true),
        sess(5, Some(OWNER), true, true, false),
    ];
    assert_eq!(want(Some(OWNER), &two_sessions), Want::Owner { session: 5 });

    // 9. Owner in two non-console sessions -> prefer connected, then lowest id.
    let two_non_console = [
        sess(2, Some(OWNER), false, false, false),
        sess(6, Some(OWNER), true, false, true),
    ];
    assert_eq!(want(Some(OWNER), &two_non_console), Want::Owner { session: 6 });

    let two_disc = [
        sess(7, Some(OWNER), false, false, false),
        sess(4, Some(OWNER), false, false, false),
    ];
    assert_eq!(want(Some(OWNER), &two_disc), Want::Owner { session: 4 });
}

#[cfg(windows)]
#[test]
fn start_refuses_a_path_outside_the_version_directory() {
    use rapp_svc_windows::elevate::{start_as_system, start_as_user, validate_sibling_exe, Stdio};
    use std::path::Path;

    let cur = Path::new(r"C:\Program Files\rapp\app-1.0.0\rapp-svc.exe");
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\rapp-host.exe")).is_ok());
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\rapp-service.exe")).is_ok());
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\rapp-svc.exe")).is_ok());
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\rapp-term.exe")).is_ok());

    // Outside version dir, unknown binary name, or traversal must all be refused.
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Windows\System32\cmd.exe")).is_err());
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\other.exe")).is_err());
    assert!(validate_sibling_exe(cur, Path::new(r"C:\Program Files\rapp\app-1.0.0\..\app-1.0.0\rapp-host.exe")).is_err());

    // Actual entry points must refuse before touching tokens or creating any process.
    let err_user = start_as_user(1, OWNER, Path::new(r"C:\Windows\System32\cmd.exe"), &[], Stdio::None);
    assert!(err_user.is_err());
    assert_eq!(err_user.err().unwrap().kind(), std::io::ErrorKind::PermissionDenied);

    let err_sys = start_as_system(0, Path::new(r"C:\Windows\System32\cmd.exe"), &[], &[], Stdio::None);
    assert!(err_sys.is_err());
    assert_eq!(err_sys.err().unwrap().kind(), std::io::ErrorKind::PermissionDenied);
}

#[cfg(windows)]
#[test]
fn guard_detects_user_writable_temp_directory_as_unaligned() {
    let dir = tempfile::tempdir().unwrap();
    // A user-owned temp dir is writable by the ordinary user, so `is_aligned` must return false.
    assert!(!rapp_svc_windows::guard::is_aligned(dir.path()).unwrap());
}

#[cfg(windows)]
#[test]
#[ignore = "requires SYSTEM service via scripts/test-windows-system.ps1"]
fn guard_repairs_a_loosened_install_directory() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!rapp_svc_windows::guard::is_aligned(dir.path()).unwrap());
    assert!(rapp_svc_windows::guard::align(dir.path()).unwrap());
    assert!(rapp_svc_windows::guard::is_aligned(dir.path()).unwrap());
    assert!(!rapp_svc_windows::guard::align(dir.path()).unwrap());
}
