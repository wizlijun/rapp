//! What a terminal window sends by itself, on the same stream as the keys: that it came to the front, what the mouse
//! does, its answers to a program's questions. None of it is someone typing.

/// Whether `b`, one read from the window, is nothing but such reports. In doubt it is typing: a report cut by the read,
/// one with a key beside it, one that can be a key as well.
pub fn only_reports(b: &[u8]) -> bool {
    let mut rest = b;
    while !rest.is_empty() {
        match report_len(rest) {
            Some(n) => rest = &rest[n..],
            None => return false,
        }
    }
    !b.is_empty()
}

/// The length of the report `b` starts with.
fn report_len(b: &[u8]) -> Option<usize> {
    if *b.first()? != 0x1b {
        return None;
    }
    match b.get(1)? {
        b'[' => csi(&b[2..]).map(|n| n + 2),
        // OSC (a colour, the clipboard), DCS (the version, a setting) and APC (graphics) answers. Alt with the same
        // character starts alike, but has no end.
        b']' if b.get(2)?.is_ascii_digit() => string(&b[2..], true).map(|n| n + 2),
        b'P' => string(&b[2..], false).map(|n| n + 2),
        b'_' if *b.get(2)? == b'G' => string(&b[2..], false).map(|n| n + 2),
        _ => None,
    }
}

/// The length of a text up to and with its `ESC \` (or BEL, where that ends one too).
fn string(b: &[u8], bel: bool) -> Option<usize> {
    let end = b.iter().position(|c| *c < 0x20)?;
    match b[end] {
        0x07 if bel => Some(end + 1),
        0x1b if b.get(end + 1) == Some(&b'\\') => Some(end + 2),
        _ => None,
    }
}

/// A key event of Windows' win32-input-mode (`ESC [ Vk ; Sc ; Uc ; Kd ; Cs ; Rc _`), as [`win32`] tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Win32 {
    /// A key let go (`Kd` 0).
    Up,
    /// Shift, Ctrl, Alt, the Windows key or a lock key pressed alone: no character.
    Modifier,
    /// Any other key pressed: typing.
    Key,
}

/// The virtual keys that type nothing by themselves: Shift, Ctrl, Alt, Caps Lock, the Windows keys, Num Lock, Scroll Lock,
/// and the left and right Shift, Ctrl and Alt.
const MODIFIERS: [u32; 14] = [0x10, 0x11, 0x12, 0x14, 0x5b, 0x5c, 0x90, 0x91, 0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5];

/// Which win32-input-mode key event the parameters `n` of a CSI ending in `_` are; none when they are not one (all six
/// numbers are written).
fn win32(n: &[&[u8]]) -> Option<Win32> {
    if n.len() != 6 || n.iter().any(|p| p.is_empty()) {
        return None;
    }
    let num = |p: &[u8]| std::str::from_utf8(p).ok()?.parse::<u32>().ok();
    let (vk, uc, down) = (num(n[0])?, num(n[2])?, num(n[3])?);
    Some(match down {
        0 => Win32::Up,
        _ if uc == 0 && MODIFIERS.contains(&vk) => Win32::Modifier,
        _ => Win32::Key,
    })
}

/// [`Win32`] of the whole `ESC [ … _` in `b`; none when `b` is not one.
pub fn win32_of(b: &[u8]) -> Option<Win32> {
    let body = b.strip_prefix(b"\x1b[")?.strip_suffix(b"_")?;
    if !body.iter().all(|c| c.is_ascii_digit() || *c == b';') {
        return None;
    }
    win32(&body.split(|c| *c == b';').collect::<Vec<_>>())
}

/// The length of the report after `ESC [`.
fn csi(b: &[u8]) -> Option<usize> {
    // The oldest mouse report: the button, the column and the row, a byte each.
    if b.first() == Some(&b'M') {
        return (b.len() >= 4 && b[1..4].iter().all(|c| *c >= 0x20)).then_some(4);
    }
    let private = b.first().copied().filter(|c| (b'<'..=b'?').contains(c));
    let from = usize::from(private.is_some());
    let params = b[from..].iter().take_while(|c| c.is_ascii_digit() || **c == b';').count();
    let end = from + params + b[from + params..].iter().take_while(|c| (0x20..0x30).contains(*c)).count();
    let last = *b.get(end)?;
    let (params, between) = (&b[from..from + params], &b[from + params..end]);
    let n: Vec<&[u8]> = if params.is_empty() { Vec::new() } else { params.split(|c| *c == b';').collect() };
    let report = match (private, between, last) {
        // The mouse (SGR).
        (Some(b'<'), b"", b'M' | b'm') => n.len() == 3,
        // What the terminal is (c), the cursor (R), light or dark (n), the keyboard mode (u), a mode (y).
        (Some(b'?'), b"", b'c' | b'R' | b'n' | b'u') | (Some(b'?'), b"$", b'y') => !n.is_empty(),
        // Which terminal, which version. xterm can send keys with this mark too (modifyCursorKeys 3 and the like).
        (Some(b'>'), b"", b'c') => n.len() == 3,
        // The window came to the front, or left it.
        (None, b"", b'I' | b'O') => n.is_empty(),
        // The mouse (urxvt).
        (None, b"", b'M') => n.len() == 3,
        // The cursor. F3 with Shift, Alt or Ctrl is `1;<which>R`, the same as a cursor in the first row; F3 alone is never
        // `1;1R`, so the first column of the first row is the cursor (a new Windows window answers so, host-rename-fix).
        (None, b"", b'R') => n.len() == 2 && !n[0].is_empty() && (n[0] != b"1" || n[1] == b"1"),
        // Windows' win32-input-mode: a key let go, or Shift, Ctrl, Alt and the like pressed alone, is nobody typing.
        (None, b"", b'_') => win32(&n).is_some_and(|k| k != Win32::Key),
        // "All is well", and the size of the window.
        (None, b"", b'n') => n.len() == 1,
        (None, b"", b't') => n.len() >= 2,
        // A mode (ANSI).
        (None, b"$", b'y') => n.len() == 2,
        _ => false,
    };
    report.then_some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::only_reports;

    const REPORTS: [&str; 31] = [
        "\x1b[I",
        "\x1b[O",
        "\x1b[<0;12;3M",
        "\x1b[<35;120;40m",
        "\x1b[M !!",
        "\x1b[32;12;3M",
        "\x1b[?62;22c",
        "\x1b[?6c",
        "\x1b[>1;10;0c",
        "\x1b[24;80R",
        "\x1b[12;1R",
        "\x1b[?1;2R",
        // A new window's cursor; win32-input-mode: Enter let go, Shift and Ctrl pressed alone.
        "\x1b[1;1R",
        "\x1b[13;28;13;0;0;1_",
        "\x1b[16;42;0;1;16;1_",
        "\x1b[17;29;0;1;8;1_",
        "\x1b[0n",
        "\x1b[?997;1n",
        "\x1b[?2026;2$y",
        "\x1b[4;2$y",
        "\x1b[?1u",
        "\x1b[8;24;80t",
        "\x1b[48;24;80;480;640t",
        "\x1b]11;rgb:1e1e/1e1e/1e1e\x07",
        "\x1b]10;rgb:ffff/ffff/ffff\x1b\\",
        "\x1b]52;c;5Lit5paH\x07",
        "\x1bP>|ghostty 1.2\x1b\\",
        "\x1bP1+r544e=78\x1b\\",
        "\x1bP!|00000000\x1b\\",
        "\x1bP1$r2 q\x1b\\",
        "\x1b_Gi=31;OK\x1b\\",
    ];

    #[test]
    fn what_the_window_sends_itself_is_no_typing() {
        for r in REPORTS {
            assert!(only_reports(r.as_bytes()), "{r:?}");
        }
        assert!(only_reports(REPORTS.concat().as_bytes()));
    }

    #[test]
    fn a_report_beside_a_key_or_cut_is_typing() {
        for r in REPORTS {
            for s in [format!("{r}a"), format!("a{r}"), format!("{r}\x1b"), format!("{r}\r"), format!("{r}\x1b[A{r}")] {
                assert!(!only_reports(s.as_bytes()), "{s:?}");
            }
            for cut in 1..r.len() {
                let (a, b) = r.as_bytes().split_at(cut);
                assert!(!only_reports(a) && !only_reports(b), "{r:?} at {cut}");
            }
        }
    }

    #[test]
    fn win32_input_mode_events_are_told_apart() {
        use super::{win32_of, Win32};
        assert_eq!(win32_of(b"\x1b[13;28;13;0;0;1_"), Some(Win32::Up));
        assert_eq!(win32_of(b"\x1b[65;30;97;0;0;1_"), Some(Win32::Up));
        assert_eq!(win32_of(b"\x1b[16;42;0;1;16;1_"), Some(Win32::Modifier));
        assert_eq!(win32_of(b"\x1b[164;56;0;1;2;1_"), Some(Win32::Modifier));
        assert_eq!(win32_of(b"\x1b[65;30;97;1;0;1_"), Some(Win32::Key));
        // Shift with a character is a capital.
        assert_eq!(win32_of(b"\x1b[16;42;65;1;16;1_"), Some(Win32::Key));
        assert_eq!(win32_of(b"\x1b[38;72;0;1;0;1_"), Some(Win32::Key));
        assert_eq!(win32_of(b"\x1b[1;2_"), None);
        assert_eq!(win32_of(b"\x1b[?1;2;3;4;5;6_"), None);
        assert_eq!(win32_of(b"\x1b[1;1R"), None);
    }

    #[test]
    fn keys_are_typing() {
        for k in [
            "", "a", "中", "\r", "\x03", "\x1b", "\x1b\x1b", "\x1b[", "\x1b]", "\x1bP", "\x1b_", "\x1bO", "\x1bI",
            // Arrows, Home and End, the function keys, in both forms and with Shift and Ctrl.
            "\x1b[A", "\x1bOA", "\x1b[1;5C", "\x1b[H", "\x1bOF", "\x1bOP", "\x1bOR", "\x1bOM", "\x1b[R", "\x1b[1;2R",
            "\x1b[1;5R", "\x1b[1;2P", "\x1b[3~", "\x1b[15;5~", "\x1b[13;2~", "\x1b[Z",
            // The keyboard modes of kitty, xterm and Windows.
            "\x1b[97u", "\x1b[97;5u", "\x1b[13;2u", "\x1b[97;1:3u", "\x1b[1;1:1R", "\x1b[27;5;13~", "\x1b[65;30;97;1;0;1_",
            // win32-input-mode: a capital, Enter and an arrow pressed; one with numbers left out.
            "\x1b[65;30;65;1;16;1_", "\x1b[13;28;13;1;0;1_", "\x1b[38;72;0;1;0;1_", "\x1b[16;;0;0;16;1_", "\x1b[1;2_",
            // xterm's modified keys with modifyCursorKeys, modifyFunctionKeys or modifyOtherKeys 3.
            "\x1b[>1;2C", "\x1b[>1;5A", "\x1b[>1;2R", "\x1b[>1;2m", "\x1b[>15;5~", "\x1b[>27;5;13~", "\x1b[>97;5u",
            // A paste.
            "\x1b[200~hi\x1b[201~", "\x1b[200~\x1b[I\x1b[201~",
            // Alt with a character and more typed after it.
            "\x1b]11", "\x1bPabc", "\x1b]a\x07", "\x1bPab\x07", "\x1b]1a\rb\x07",
        ] {
            assert!(!only_reports(k.as_bytes()), "{k:?}");
        }
    }
}
