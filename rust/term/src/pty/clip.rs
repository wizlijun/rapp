//! OSC 52: a program in the terminal setting the clipboard. Only setting is followed: a query (`?`) is never answered,
//! and what was set is handed on as it happens, never kept for a viewer that comes later.

use base64::alphabet::STANDARD as ALPHABET;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, Engine as _};

/// Programs leave the padding off as often as not.
const BASE64: GeneralPurpose =
    GeneralPurpose::new(&ALPHABET, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));
/// The longest body kept: `52;<selection>;` and the base64 of the largest paste.
const MAX_BODY: usize = crate::wire::MAX_PASTE.div_ceil(3) * 4 + 16;

#[derive(Default, Clone, Copy)]
enum Mode {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
    /// A DCS string, whatever is in it: tmux hands an inner program's sequences on as OSC of its own.
    Dcs,
    DcsEsc,
}

#[derive(Default)]
pub struct Clips {
    mode: Mode,
    /// The OSC so far is not one to keep.
    skip: bool,
    buf: Vec<u8>,
}

impl Clips {
    /// `emit` gets each text set, once its sequence has ended.
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(String)) {
        for &c in bytes {
            match self.mode {
                Mode::Ground => {
                    if c == 0x1b {
                        self.mode = Mode::Esc;
                    }
                }
                Mode::Esc => self.escape(c),
                Mode::Osc => match c {
                    0x07 => self.finish(&mut emit),
                    0x1b => self.mode = Mode::OscEsc,
                    0x18 | 0x1a => self.mode = Mode::Ground,
                    _ => self.keep(c),
                },
                Mode::OscEsc => {
                    if c == b'\\' {
                        self.finish(&mut emit);
                    } else {
                        self.escape(c);
                    }
                }
                Mode::Dcs => {
                    if c == 0x1b {
                        self.mode = Mode::DcsEsc;
                    }
                }
                Mode::DcsEsc => self.mode = if c == b'\\' { Mode::Ground } else { Mode::Dcs },
            }
        }
    }

    fn escape(&mut self, c: u8) {
        self.mode = match c {
            b']' => {
                self.skip = false;
                self.buf.clear();
                Mode::Osc
            }
            b'P' => Mode::Dcs,
            0x1b => Mode::Esc,
            _ => Mode::Ground,
        };
    }

    fn keep(&mut self, c: u8) {
        if self.skip {
            return;
        }
        self.buf.push(c);
        let head = self.buf.len().min(3);
        if self.buf[..head] != b"52;"[..head] || self.buf.len() > MAX_BODY {
            self.skip = true;
            self.buf = Vec::new();
        }
    }

    fn finish(&mut self, emit: &mut impl FnMut(String)) {
        self.mode = Mode::Ground;
        let body = std::mem::take(&mut self.buf);
        if let Some(text) = text_set(&body) {
            emit(text);
        }
    }
}

/// The text `52;<selection>;<base64>` puts on the clipboard: not a query, not an emptying, not another selection.
fn text_set(body: &[u8]) -> Option<String> {
    let rest = body.strip_prefix(b"52;")?;
    let at = rest.iter().position(|&c| c == b';')?;
    let (selection, data) = (&rest[..at], &rest[at + 1..]);
    if !(selection.is_empty() || selection.contains(&b'c')) {
        return None;
    }
    let text = String::from_utf8(BASE64.decode(data).ok()?).ok()?;
    (!text.is_empty() && text.len() <= crate::wire::MAX_PASTE).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(chunks: &[&[u8]]) -> Vec<String> {
        let (mut c, mut got) = (Clips::default(), Vec::new());
        for b in chunks {
            c.feed(b, |t| got.push(t));
        }
        got
    }

    #[test]
    fn a_set_is_read_with_either_end_and_in_pieces() {
        assert_eq!(fed(&[b"a\x1b]52;c;aGk=\x07b"]), ["hi"]);
        assert_eq!(fed(&[b"\x1b]52;;aGk\x1b\\"]), ["hi"]);
        assert_eq!(fed(&[b"\x1b]5", b"2;c;", b"aGk=", b"\x07"]), ["hi"]);
    }

    #[test]
    fn a_query_an_emptying_another_selection_and_junk_are_not_sets() {
        for b in [&b"\x1b]52;c;?\x07"[..], b"\x1b]52;c;\x07", b"\x1b]52;p;aGk=\x07", b"\x1b]52;c;!!\x07",
                  b"\x1b]52;c;/w==\x07", b"\x1b]0;52;c;aGk=\x07", b"\x1bPtmux;\x1b\x1b]52;c;aGk=\x07\x1b\\",
                  b"\x1b]52;c;aGk=\x18"] {
            assert!(fed(&[b]).is_empty(), "{:?}", String::from_utf8_lossy(b));
        }
    }

    #[test]
    fn over_the_paste_limit_is_dropped_and_the_next_one_still_read() {
        let mut big = b"\x1b]52;c;".to_vec();
        big.extend(BASE64.encode(vec![b'a'; crate::wire::MAX_PASTE + 1]).bytes());
        big.extend(b"\x07\x1b]52;c;aGk=\x07");
        assert_eq!(fed(&[&big]), ["hi"]);
    }
}
