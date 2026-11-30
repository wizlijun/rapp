use std::collections::HashMap;
use rapp_host_windows::keymap::{
    is_secure_attention, mods_for, scan_for, Mods, Scan, FLAG_ALT, FLAG_CMD, FLAG_CTRL, FLAG_SHIFT,
};

#[test]
fn anchor_keys() {
    let expected = [
        (0x00u16, Scan::normal(0x1E)),   // A
        (0x01, Scan::normal(0x1F)),      // S
        (0x24, Scan::normal(0x1C)),      // Return
        (0x30, Scan::normal(0x0F)),      // Tab
        (0x31, Scan::normal(0x39)),      // Space
        (0x33, Scan::normal(0x0E)),      // Delete (Backspace)
        (0x35, Scan::normal(0x01)),      // Escape
        (0x37, Scan::normal(0x1D)),      // Left Command -> Left Ctrl
        (0x36, Scan::extended(0x1D)),    // Right Command -> Right Ctrl
        (0x38, Scan::normal(0x2A)),      // Left Shift
        (0x3C, Scan::normal(0x36)),      // Right Shift
        (0x39, Scan::normal(0x3A)),      // Caps Lock
        (0x3A, Scan::normal(0x38)),      // Left Option -> Left Alt
        (0x3D, Scan::extended(0x38)),    // Right Option -> Right Alt
        (0x3B, Scan::normal(0x1D)),      // Left Control -> Left Ctrl
        (0x7A, Scan::normal(0x3B)),      // F1
        (0x73, Scan::extended(0x47)),    // Home
        (0x77, Scan::extended(0x4F)),    // End
        (0x74, Scan::extended(0x49)),    // Page Up
        (0x79, Scan::extended(0x51)),    // Page Down
        (0x75, Scan::extended(0x53)),    // Forward Delete
        (0x7B, Scan::extended(0x4B)),    // Left Arrow
        (0x7C, Scan::extended(0x4D)),    // Right Arrow
        (0x7D, Scan::extended(0x50)),    // Down Arrow
        (0x7E, Scan::extended(0x48)),    // Up Arrow
    ];
    for (mac, want) in expected {
        assert_eq!(scan_for(mac), Some(want), "mac key code 0x{mac:02X}");
    }
}

#[test]
fn every_key_the_controller_can_send_is_mapped() {
    // Copied from `linuxMacKeyCode` in `gui/lib/embed/linux_session_port.dart`.
    let controller_codes: &[u16] = &[
        // Letters A..Z
        0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
        // Digits, control, punctuation, F1-F12, nav, keypad, modifiers
        18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 36, 53, 51, 48, 49, 27, 24, 33, 30, 42, 41, 39, 50,
        43, 47, 44, 122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 115, 116, 117, 119, 121,
        124, 123, 125, 126, 75, 67, 78, 69, 76, 83, 84, 85, 86, 87, 88, 89, 91, 92, 82, 65, 55, 56,
        58, 54, 60, 61,
    ];
    for &code in controller_codes {
        assert!(scan_for(code).is_some(), "unmapped controller key code {code} (0x{code:02X})");
    }
}

#[test]
fn no_two_keys_share_a_scan_code() {
    let mut seen: HashMap<Scan, Vec<u16>> = HashMap::new();
    for code in 0u16..=255 {
        if let Some(scan) = scan_for(code) {
            seen.entry(scan).or_default().push(code);
        }
    }
    for (scan, mut codes) in seen {
        codes.sort();
        if codes.len() > 1 {
            // Only Command/Control pairs are intentionally aliased to Left/Right Ctrl.
            let is_left_ctrl = scan == Scan::normal(0x1D) && codes == vec![0x37, 0x3B];
            let is_right_ctrl = scan == Scan::extended(0x1D) && codes == vec![0x36, 0x3E];
            assert!(
                is_left_ctrl || is_right_ctrl,
                "unexpected scan collision for {scan:?}: {codes:02X?}"
            );
        }
    }
}

#[test]
fn mods() {
    assert_eq!(mods_for(0), Mods { ctrl: false, alt: false, shift: false });
    assert_eq!(mods_for(FLAG_CMD), Mods { ctrl: true, alt: false, shift: false });
    assert_eq!(mods_for(FLAG_CTRL), Mods { ctrl: true, alt: false, shift: false });
    assert_eq!(mods_for(FLAG_ALT), Mods { ctrl: false, alt: true, shift: false });
    assert_eq!(mods_for(FLAG_SHIFT), Mods { ctrl: false, alt: false, shift: true });
    assert_eq!(
        mods_for(FLAG_CMD | FLAG_CTRL | FLAG_ALT | FLAG_SHIFT),
        Mods { ctrl: true, alt: true, shift: true }
    );
}

#[test]
fn secure_attention_only_for_ctrl_alt_forward_delete() {
    assert!(is_secure_attention(0x75, FLAG_CTRL | FLAG_ALT));
    assert!(!is_secure_attention(0x75, FLAG_CMD | FLAG_ALT));
    assert!(!is_secure_attention(0x75, FLAG_CTRL | FLAG_ALT | FLAG_SHIFT));
    assert!(!is_secure_attention(0x75, FLAG_CTRL));
    assert!(!is_secure_attention(0x75, FLAG_ALT));
    assert!(!is_secure_attention(0x33, FLAG_CTRL | FLAG_ALT)); // Backspace is not Forward Delete
}
