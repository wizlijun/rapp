//! For a while (host-rename-fix, 2026-12-29): what a new window sends by itself in its first seconds, by kind, never the
//! bytes. A new PowerShell window on Windows sent something at once that kept its prompt from being empty, and nobody
//! could tell what: the status carries this, and the Host component logs it once (`host_first_input`). Take it out once
//! that is known.

use super::reports::{only_reports, win32_of, Win32};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How long after the window opened its reads are counted.
pub const WINDOW_MS: u64 = 2000;

/// What the window sent in its first [`WINDOW_MS`], by kind ([`kinds`]): before the shell's hook drew its first prompt,
/// and after.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Told {
    #[serde(default)]
    pub before: BTreeMap<String, u32>,
    #[serde(default)]
    pub after: BTreeMap<String, u32>,
}

/// Counts as the reads come; the Unix millisecond the window opened, 0 where nothing is counted (a test's terminal).
#[derive(Debug, Default)]
pub struct FirstIn {
    opened_ms: u64,
    told: Told,
}

impl FirstIn {
    pub fn new(opened_ms: u64) -> FirstIn {
        FirstIn { opened_ms, told: Told::default() }
    }

    /// One read `b` from the window at `now_ms`; `prompted`: the hook drew a prompt already.
    pub fn note(&mut self, b: &[u8], now_ms: u64, prompted: bool) {
        if self.opened_ms == 0 || now_ms >= self.opened_ms.saturating_add(WINDOW_MS) {
            return;
        }
        let into = if prompted { &mut self.told.after } else { &mut self.told.before };
        for k in kinds(b) {
            *into.entry(k).or_default() += 1;
        }
    }

    /// What was counted, once the first [`WINDOW_MS`] are over; none before, and where nothing is counted.
    pub fn told(&self, now_ms: u64) -> Option<Told> {
        (self.opened_ms != 0 && now_ms >= self.opened_ms.saturating_add(WINDOW_MS)).then(|| self.told.clone())
    }
}

/// The kinds of what `b` holds, one for each sequence or run of characters: `report` (what [`only_reports`] takes),
/// `cursor_1_1` (`ESC[1;1R`), `w32_up`, `w32_mod`, `w32_key` (win32-input-mode), `csi …` (another `ESC [`, by its
/// shape: [`csi_shape`]), `esc` (another escape), `cut` (one the read cut off), `enter`, `ctrl` and `text`.
pub fn kinds(b: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = b;
    while !rest.is_empty() {
        let (n, k) = token(rest);
        out.push(match k {
            "csi" => csi_shape(&rest[..n]),
            k => k.to_string(),
        });
        rest = &rest[n.clamp(1, rest.len())..];
    }
    out
}

/// The first sequence of `b` (not empty): its length and kind.
fn token(b: &[u8]) -> (usize, &'static str) {
    match b[0] {
        0x1b => escape(b),
        b'\r' | b'\n' => (1, "enter"),
        0..=0x1f | 0x7f => (1, "ctrl"),
        _ => (b.iter().take_while(|c| **c >= 0x20 && **c != 0x7f).count(), "text"),
    }
}

/// `csi` with the shape of the whole `ESC [ … X` `seq`, never its numbers (win-host-launch: WinMan's new window sent one
/// after the first prompt, and nobody could tell which): its private mark, an `n` for each number (a `1` for a first
/// one of 1 before `R`, the first row, which F3 with Shift and the like has too), what comes between and the letter.
/// `ESC[1;43R` is `csi 1;nR`, `ESC[?1;2c` is `csi ?n;nc`.
fn csi_shape(seq: &[u8]) -> String {
    let body = &seq[2..];
    let (last, body) = body.split_last().map_or((b'?', body), |(l, b)| (*l, b));
    let private: String = body.iter().take_while(|c| (b'<'..=b'?').contains(*c)).map(|c| *c as char).collect();
    let body = &body[private.len()..];
    let params = body.iter().take_while(|c| c.is_ascii_digit() || **c == b';' || **c == b':').count();
    let between: String = body[params..].iter().map(|c| if c.is_ascii_graphic() { *c as char } else { '.' }).collect();
    let mut shape = String::new();
    if params > 0 {
        let marks: Vec<String> = body[..params]
            .split(|c| *c == b';')
            .enumerate()
            .map(|(i, p)| match p {
                b"1" if i == 0 && last == b'R' => "1".to_string(),
                // Sub-parameters (`38:2:255:0:0`): each its own mark.
                p => p.split(|c| *c == b':').map(|s| if s.is_empty() { "" } else { "n" }).collect::<Vec<_>>().join(":"),
            })
            .collect();
        shape = marks.join(";");
    }
    let last = if last.is_ascii_graphic() { last as char } else { '.' };
    format!("csi {private}{shape}{between}{last}")
}

fn escape(b: &[u8]) -> (usize, &'static str) {
    match b.get(1) {
        None => (1, "cut"),
        Some(b'[') => match b[2..].iter().position(|c| (0x40..=0x7e).contains(c)) {
            None => (b.len(), "cut"),
            Some(end) => {
                let seq = &b[..end + 3];
                let kind = match win32_of(seq) {
                    _ if seq == b"\x1b[1;1R" => "cursor_1_1",
                    Some(Win32::Up) => "w32_up",
                    Some(Win32::Modifier) => "w32_mod",
                    Some(Win32::Key) => "w32_key",
                    None if only_reports(seq) => "report",
                    None => "csi",
                };
                (seq.len(), kind)
            }
        },
        Some(b']' | b'P' | b'_') => {
            let end = (2..b.len()).find(|&i| b[i] == 0x07 || (b[i] == 0x1b && b.get(i + 1) == Some(&b'\\')));
            match end {
                None => (b.len(), "cut"),
                Some(i) => {
                    let n = if b[i] == 0x07 { i + 1 } else { i + 2 };
                    (n, if only_reports(&b[..n]) { "report" } else { "esc" })
                }
            }
        }
        Some(_) => (2, "esc"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kinds_of_a_read_and_never_its_bytes() {
        let b = b"\x1b[I\x1b[1;1R\x1b[13;28;13;0;0;1_\x1b[16;42;0;1;16;1_\x1b[65;30;97;1;0;1_abc\r\x03\x1b[A\x1bO\x1b]11;rgb:0/0/0\x07\x1b[12";
        assert_eq!(kinds(b), ["report", "cursor_1_1", "w32_up", "w32_mod", "w32_key", "text", "enter", "ctrl", "csi A", "esc", "report", "cut"]);
        // Never the numbers: only their shape.
        assert_eq!(kinds(b"\x1b[1;43R\x1b[24;2R\x1b[;5H\x1b[?25h\x1b[0;0;0;1;0_"), ["csi 1;nR", "report", "csi ;nH", "csi ?nh", "csi n;n;n;n;n_"]);
        assert_eq!(kinds(b"\x1b[38:2:255:0:0m"), ["csi n:n:n:n:nm"]);
        assert_eq!(kinds(b"\x1b"), ["cut"]);
        assert!(kinds(b"").is_empty());
    }

    #[test]
    fn only_the_first_two_seconds_are_counted_and_told_after_them() {
        let mut f = FirstIn::new(1000);
        f.note(b"\x1b[I", 1100, false);
        f.note(b"\x1b[1;1R\x1b[1;1R", 1500, true);
        f.note(b"x", 3000, true);
        assert_eq!(f.told(2999), None);
        let t = f.told(3000).unwrap();
        assert_eq!(t.before, BTreeMap::from([("report".to_string(), 1)]));
        assert_eq!(t.after, BTreeMap::from([("cursor_1_1".to_string(), 2)]));
        // A test's terminal counts nothing.
        let mut none = FirstIn::default();
        none.note(b"x", 1, true);
        assert_eq!(none.told(u64::MAX), None);
    }
}
