//! Portable table for `wants_helper`: which `rapp-host` routes privileged work through
//! `secure-helper` (spec §7.6). Every `Resident` value × SYSTEM / not SYSTEM.

use rapp_host_windows::helper::policy::{wants_helper, Resident};

#[test]
fn wants_helper_table() {
    let table = [
        // (supervisor, this rapp-host runs as SYSTEM, wants a helper)
        (Resident::System, false, true), // owner's rapp-host under the system service
        (Resident::System, true, true),  // prelogin rapp-host (SYSTEM): login screen is on Winlogon
        (Resident::User, false, false),  // "just for me" install: no SYSTEM service to ask
        (Resident::User, true, false),
        (Resident::None, false, false), // no supervisor at all
        (Resident::None, true, false),
    ];
    for (resident, is_system, want) in table {
        assert_eq!(
            wants_helper(resident, is_system),
            want,
            "wants_helper({resident:?}, is_system={is_system})"
        );
    }
}
