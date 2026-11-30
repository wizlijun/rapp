//! Mac virtual key codes -> Windows AT Set 1 scan codes and modifier flags (spec §6.3, §6.6).

/// A Windows hardware scan code (AT Set 1) plus whether `KEYEVENTF_EXTENDEDKEY` (0xE0 prefix) is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scan {
    pub code: u16,
    pub extended: bool,
}

impl Scan {
    pub const fn normal(code: u16) -> Self {
        Self { code, extended: false }
    }

    pub const fn extended(code: u16) -> Self {
        Self { code, extended: true }
    }
}

/// Modifier flags carried in protocol `Key` events (macOS `CGEventFlags` bitmask).
pub const FLAG_SHIFT: u64 = 0x0002_0000;
pub const FLAG_CTRL: u64 = 0x0004_0000;
pub const FLAG_ALT: u64 = 0x0008_0000;
pub const FLAG_CMD: u64 = 0x0010_0000;

/// Windows modifier state derived from protocol `CGEventFlags`.
///
/// Spec §6.3: ⌘ → Ctrl, ⌃ → Ctrl, ⌥ → Alt, ⇧ → Shift; no Win key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Maps macOS `CGEventFlags` onto Windows Ctrl/Alt/Shift modifiers.
pub fn mods_for(cg_event_flags: u64) -> Mods {
    Mods {
        ctrl: (cg_event_flags & (FLAG_CMD | FLAG_CTRL)) != 0,
        alt: (cg_event_flags & FLAG_ALT) != 0,
        shift: (cg_event_flags & FLAG_SHIFT) != 0,
    }
}

/// True only for ⌃ + ⌥ + Forward Delete (`0x75`) — the protocol signal for Ctrl+Alt+Del (spec §6.3, §7.5).
pub fn is_secure_attention(mac_key_code: u16, flags: u64) -> bool {
    mac_key_code == 0x75
        && (flags & FLAG_CTRL) != 0
        && (flags & FLAG_ALT) != 0
        && (flags & (FLAG_SHIFT | FLAG_CMD)) == 0
}

/// Maps a macOS virtual key code (physical position) to its Windows AT Set 1 scan code.
pub fn scan_for(mac_key_code: u16) -> Option<Scan> {
    Some(match mac_key_code {
        // Letters (ANSI physical positions)
        0x00 => Scan::normal(0x1E), // A
        0x01 => Scan::normal(0x1F), // S
        0x02 => Scan::normal(0x20), // D
        0x03 => Scan::normal(0x21), // F
        0x04 => Scan::normal(0x23), // H
        0x05 => Scan::normal(0x22), // G
        0x06 => Scan::normal(0x2C), // Z
        0x07 => Scan::normal(0x2D), // X
        0x08 => Scan::normal(0x2E), // C
        0x09 => Scan::normal(0x2F), // V
        0x0B => Scan::normal(0x30), // B
        0x0C => Scan::normal(0x10), // Q
        0x0D => Scan::normal(0x11), // W
        0x0E => Scan::normal(0x12), // E
        0x0F => Scan::normal(0x13), // R
        0x10 => Scan::normal(0x15), // Y
        0x11 => Scan::normal(0x14), // T
        0x1F => Scan::normal(0x18), // O
        0x20 => Scan::normal(0x16), // U
        0x22 => Scan::normal(0x17), // I
        0x23 => Scan::normal(0x19), // P
        0x25 => Scan::normal(0x26), // L
        0x26 => Scan::normal(0x24), // J
        0x28 => Scan::normal(0x25), // K
        0x2D => Scan::normal(0x31), // N
        0x2E => Scan::normal(0x32), // M

        // Top-row digits
        0x12 => Scan::normal(0x02), // 1
        0x13 => Scan::normal(0x03), // 2
        0x14 => Scan::normal(0x04), // 3
        0x15 => Scan::normal(0x05), // 4
        0x17 => Scan::normal(0x06), // 5
        0x16 => Scan::normal(0x07), // 6
        0x1A => Scan::normal(0x08), // 7
        0x1C => Scan::normal(0x09), // 8
        0x19 => Scan::normal(0x0A), // 9
        0x1D => Scan::normal(0x0B), // 0

        // Punctuation and editing
        0x18 => Scan::normal(0x0D), // Equal
        0x1B => Scan::normal(0x0C), // Minus
        0x1E => Scan::normal(0x1B), // RightBracket
        0x21 => Scan::normal(0x1A), // LeftBracket
        0x24 => Scan::normal(0x1C), // Return
        0x27 => Scan::normal(0x28), // Quote
        0x29 => Scan::normal(0x27), // Semicolon
        0x2A => Scan::normal(0x2B), // Backslash
        0x2B => Scan::normal(0x33), // Comma
        0x2C => Scan::normal(0x35), // Slash
        0x2F => Scan::normal(0x34), // Period
        0x30 => Scan::normal(0x0F), // Tab
        0x31 => Scan::normal(0x39), // Space
        0x32 => Scan::normal(0x29), // Grave
        0x33 => Scan::normal(0x0E), // Delete (Backspace)
        0x35 => Scan::normal(0x01), // Escape

        // Modifiers (⌘ / ⌃ → Ctrl, ⌥ → Alt, ⇧ → Shift)
        0x36 => Scan::extended(0x1D), // Right Command → Right Ctrl
        0x37 => Scan::normal(0x1D),   // Left Command → Left Ctrl
        0x38 => Scan::normal(0x2A),   // Left Shift
        0x39 => Scan::normal(0x3A),   // Caps Lock
        0x3A => Scan::normal(0x38),   // Left Option → Left Alt
        0x3B => Scan::normal(0x1D),   // Left Control → Left Ctrl
        0x3C => Scan::normal(0x36),   // Right Shift
        0x3D => Scan::extended(0x38), // Right Option → Right Alt
        0x3E => Scan::extended(0x1D), // Right Control → Right Ctrl

        // Keypad
        0x41 => Scan::normal(0x53),   // Keypad Decimal
        0x43 => Scan::normal(0x37),   // Keypad Multiply
        0x45 => Scan::normal(0x4E),   // Keypad Plus
        0x47 => Scan::normal(0x45),   // Keypad Clear / NumLock
        0x4B => Scan::extended(0x35), // Keypad Divide
        0x4C => Scan::extended(0x1C), // Keypad Enter
        0x4E => Scan::normal(0x4A),   // Keypad Minus
        0x51 => Scan::normal(0x59),   // Keypad Equals
        0x52 => Scan::normal(0x52),   // Keypad 0
        0x53 => Scan::normal(0x4F),   // Keypad 1
        0x54 => Scan::normal(0x50),   // Keypad 2
        0x55 => Scan::normal(0x51),   // Keypad 3
        0x56 => Scan::normal(0x4B),   // Keypad 4
        0x57 => Scan::normal(0x4C),   // Keypad 5
        0x58 => Scan::normal(0x4D),   // Keypad 6
        0x59 => Scan::normal(0x47),   // Keypad 7
        0x5B => Scan::normal(0x48),   // Keypad 8
        0x5C => Scan::normal(0x49),   // Keypad 9

        // Function keys
        0x7A => Scan::normal(0x3B), // F1
        0x78 => Scan::normal(0x3C), // F2
        0x63 => Scan::normal(0x3D), // F3
        0x76 => Scan::normal(0x3E), // F4
        0x60 => Scan::normal(0x3F), // F5
        0x61 => Scan::normal(0x40), // F6
        0x62 => Scan::normal(0x41), // F7
        0x64 => Scan::normal(0x42), // F8
        0x65 => Scan::normal(0x43), // F9
        0x6D => Scan::normal(0x44), // F10
        0x67 => Scan::normal(0x57), // F11
        0x6F => Scan::normal(0x58), // F12
        0x69 => Scan::normal(0x64), // F13
        0x6B => Scan::normal(0x65), // F14
        0x71 => Scan::normal(0x66), // F15

        // Navigation & editing (all extended)
        0x72 => Scan::extended(0x52), // Help / Insert
        0x73 => Scan::extended(0x47), // Home
        0x74 => Scan::extended(0x49), // Page Up
        0x75 => Scan::extended(0x53), // Forward Delete
        0x77 => Scan::extended(0x4F), // End
        0x79 => Scan::extended(0x51), // Page Down
        0x7B => Scan::extended(0x4B), // Left Arrow
        0x7C => Scan::extended(0x4D), // Right Arrow
        0x7D => Scan::extended(0x50), // Down Arrow
        0x7E => Scan::extended(0x48), // Up Arrow

        _ => return None,
    })
}
