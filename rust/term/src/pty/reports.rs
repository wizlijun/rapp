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
        // The cursor. F3 with Shift, Alt or Ctrl is `1;<which>R`, the same as a cursor in the first row.
        (None, b"", b'R') => n.len() == 2 && !n[0].is_empty() && n[0] != b"1",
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

    const REPORTS: [&str; 27] = [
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
    fn keys_are_typing() {
        for k in [
            "", "a", "中", "\r", "\x03", "\x1b", "\x1b\x1b", "\x1b[", "\x1b]", "\x1bP", "\x1b_", "\x1bO", "\x1bI",
            // Arrows, Home and End, the function keys, in both forms and with Shift and Ctrl.
            "\x1b[A", "\x1bOA", "\x1b[1;5C", "\x1b[H", "\x1bOF", "\x1bOP", "\x1bOR", "\x1bOM", "\x1b[R", "\x1b[1;2R",
            "\x1b[1;5R", "\x1b[1;2P", "\x1b[3~", "\x1b[15;5~", "\x1b[13;2~", "\x1b[Z",
            // The keyboard modes of kitty, xterm and Windows.
            "\x1b[97u", "\x1b[97;5u", "\x1b[13;2u", "\x1b[97;1:3u", "\x1b[1;1:1R", "\x1b[27;5;13~", "\x1b[65;30;97;1;0;1_",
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
