//! The emulator behind `rapp-term run`: pty output goes in, `Screen` / `HistoryRows` come out, with rows
//! written with their colour escapes, as the reader (`sgr.dart`) understands them.

use crate::screen::Screen;
use crate::wire::{HistoryRows, MAX_HISTORY};
use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Processor};

/// Rows of scrollback the emulator keeps.
const HISTORY: usize = 10_000;
/// The rows of scrollback that [`Emu::plain`] has before the screen: enough for a token of 4 KB in 80 columns.
const ABOVE: usize = 50;

/// How many rows above the cursor's [`Emu::asks`] looks at, when its line wrapped.
const ASKED_ABOVE: usize = 3;

/// What the program asked of the keyboard.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Modes {
    pub app_cursor: bool,
    pub bracketed_paste: bool,
}

/// Whether `before`, the text before the cursor, ends as a question does whose answer is not shown: with a colon that has two
/// characters before it. Blanks and the stars shown for an answer may follow. It is not asked for words: they are in any
/// language, and may have wrapped.
pub fn asks(before: &str) -> bool {
    asks_back(before.chars().rev())
}

/// [`asks`] for the characters from the cursor back, of which it takes no more than it needs.
fn asks_back(chars: impl Iterator<Item = char>) -> bool {
    let mut chars = chars.skip_while(|&c| c == '*' || c.is_whitespace());
    matches!(chars.next(), Some(':' | '：')) && chars.nth(1).is_some()
}

/// The screen as plain text, for who reads it once.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub cols: u16,
    pub rows: u16,
    /// The cursor's cell on the screen (rows of history not counted).
    pub cx: u16,
    pub cy: u16,
    pub text: String,
    /// The dim text from the cursor on, which is not in `text`: a suggestion nobody typed.
    pub cut: String,
}

struct Size {
    cols: usize,
    rows: usize,
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// A terminal emulator holding the program's screen and scrollback. Events the program provokes (queries, title
/// changes, bell) are dropped; whoever shows the program's output answers them.
pub struct Emu {
    term: Term<VoidListener>,
    parser: Processor,
    /// The history generation: moves on whenever rows the peer may hold stop being where it read them (scrollback
    /// cleared, the screen resized, the emulator rebuilt), so it drops what it cached.
    hgen: u32,
    /// A `CSI 3 J` or `ESC c` with scrollback to clear came, not yet applied (a synchronized update holds it back).
    clear_seen: bool,
    /// How many bytes of `ESC [ 3 J` the last feed ended on, so one split across feeds is still seen; 1 is also a
    /// lone `ESC`, the start of `ESC c`.
    tail: u8,
    /// How many bytes were fed, over every rebuild: what moves only with output, not with a size.
    fed: u64,
}

/// Erase the scrollback: `CSI 3 J`. `ESC c` (RIS, full reset) erases it too, on both screens.
const CLEAR_HISTORY: &[u8] = b"\x1b[3J";

impl Emu {
    pub fn new(cols: u16, rows: u16) -> Emu {
        let size = Size { cols: cols.max(1) as usize, rows: rows.max(1) as usize };
        let config = Config { scrolling_history: HISTORY, ..Config::default() };
        Emu {
            term: Term::new(config, &size, VoidListener),
            parser: Processor::new(),
            hgen: 0,
            clear_seen: false,
            tail: 0,
            fed: 0,
        }
    }

    /// A blank emulator of `cols` × `rows` in the next history generation, to replace this one.
    pub fn reborn(&self, cols: u16, rows: u16) -> Emu {
        Emu { hgen: self.hgen.wrapping_add(1), fed: self.fed, ..Emu::new(cols, rows) }
    }

    /// How many bytes of output it was fed (see the field).
    pub fn fed(&self) -> u64 {
        self.fed
    }

    /// The history generation (see the field).
    pub fn hgen(&self) -> u32 {
        self.hgen
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.fed = self.fed.wrapping_add(bytes.len() as u64);
        // `CSI 3 J` clears the shown screen's scrollback; RIS clears both, and the main screen's may be hidden
        // behind the alt screen (which has none of its own).
        let had = self.term.grid().history_size() > 0;
        let had_any = had || self.term.mode().contains(TermMode::ALT_SCREEN);
        for &b in bytes {
            if self.tail == 1 && b == b'c' {
                self.tail = 0;
                self.clear_seen |= had_any;
            } else if b == CLEAR_HISTORY[self.tail as usize] {
                self.tail += 1;
                if self.tail as usize == CLEAR_HISTORY.len() {
                    self.tail = 0;
                    self.clear_seen |= had;
                }
            } else {
                self.tail = u8::from(b == CLEAR_HISTORY[0]);
            }
        }
        self.parser.advance(&mut self.term, bytes);
        self.settle_clear();
    }

    /// Move to the next generation once a seen clear has reached the screen.
    fn settle_clear(&mut self) {
        if self.clear_seen && !self.sync_pending() {
            self.clear_seen = false;
            self.hgen = self.hgen.wrapping_add(1);
        }
    }

    /// Is a synchronized update (`CSI ? 2026 h`) open, its bytes held back until the matching end?
    pub fn sync_pending(&self) -> bool {
        self.parser.sync_timeout().sync_timeout().is_some()
    }

    /// Apply a synchronized update whose end never came, once its 150 ms timeout has passed. The `run` loop calls
    /// this on its own timer (about every 50 ms); nothing happens when no update is open or it has time left.
    pub fn tick(&mut self) {
        if self.parser.sync_timeout().sync_timeout().is_some_and(|t| std::time::Instant::now() >= t) {
            self.parser.stop_sync(&mut self.term);
        }
        self.settle_clear();
    }

    /// Columns and rows.
    pub fn size(&self) -> (u16, u16) {
        (self.term.columns() as u16, self.term.screen_lines() as u16)
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(1), rows.max(1));
        let changed = self.size() != (cols, rows);
        self.term.resize(Size { cols: cols as usize, rows: rows as usize });
        // A same-size resize (a repeated SIGWINCH) changes nothing, so it must not detach readers.
        if changed {
            self.hgen = self.hgen.wrapping_add(1);
        }
    }

    pub fn screen(&self) -> Screen {
        let g = self.term.grid();
        let (cols, rows) = (g.columns(), g.screen_lines());
        let mut lines = Vec::with_capacity(rows);
        let mut wrapped = Vec::new();
        for r in 0..rows {
            let line = Line(r as i32);
            lines.push(row_text(g, line, cols));
            if r + 1 < rows && g[line][Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                wrapped.push(r as u16);
            }
        }
        let cursor = g.cursor.point;
        let style = self.term.cursor_style();
        let shape = if style == Default::default() {
            ""
        } else {
            match style.shape {
                CursorShape::Block => "block",
                CursorShape::Underline => "underline",
                CursorShape::Beam => "bar",
                CursorShape::HollowBlock | CursorShape::Hidden => "",
            }
        };
        Screen {
            cols: cols as u16,
            rows: rows as u16,
            cx: cursor.column.0 as u16,
            cy: cursor.line.0.max(0) as u16,
            cursor: self.term.mode().contains(TermMode::SHOW_CURSOR),
            alt: self.term.mode().contains(TermMode::ALT_SCREEN),
            hist: g.history_size() as u32,
            limit: HISTORY as u32,
            hgen: self.hgen,
            shape: shape.to_string(),
            wrapped,
            lines,
        }
    }

    /// `lines` rows of scrollback (at most `MAX_HISTORY`) ending `before` rows above the screen, top to bottom;
    /// `size` is how many rows of scrollback there are.
    pub fn history(&self, before: u32, lines: u32) -> HistoryRows {
        let g = self.term.grid();
        let size = g.history_size() as u32;
        if lines == 0 || before >= size {
            return HistoryRows { size, hgen: self.hgen, ..HistoryRows::default() };
        }
        let lines = lines.min(MAX_HISTORY).min(size - before);
        let cols = g.columns();
        let first = -((before + lines) as i32);
        let mut out = Vec::with_capacity(lines as usize);
        let mut wrapped = Vec::new();
        for k in 0..lines {
            let line = Line(first + k as i32);
            out.push(row_text(g, line, cols));
            if k + 1 < lines && g[line][Column(cols - 1)].flags.contains(Flags::WRAPLINE) {
                wrapped.push(k);
            }
        }
        HistoryRows { lines: out, wrapped, size, hgen: self.hgen }
    }

    /// The screen as plain text, with up to `lines` rows of scrollback (at most `MAX_HISTORY`) before it and no blank
    /// rows at its end.
    pub fn page(&self, lines: u32) -> Page {
        let g = self.term.grid();
        let at = g.cursor.point;
        let (rows, cut) = self.plain_rows(lines.min(MAX_HISTORY).min(g.history_size() as u32) as i32, at.line.0);
        let mut out: Vec<&str> = rows.iter().map(|r| r.trim_end()).collect();
        while out.last().is_some_and(|r| r.is_empty()) {
            out.pop();
        }
        Page {
            cols: g.columns() as u16,
            rows: g.screen_lines() as u16,
            cx: at.column.0 as u16,
            cy: at.line.0.max(0) as u16,
            text: out.join("\n"),
            cut,
        }
    }

    /// The rows of [`page(0)`](Emu::page), each with whether the next one goes on with its line. One that does keeps the blanks
    /// at its end, so that joined rows are the text as it was written. Before them are rows of scrollback, and how many is told:
    /// the screen may begin with the rest of a secret. The alternate screen has none.
    pub fn plain(&self) -> (Vec<(String, bool)>, usize) {
        let g = self.term.grid();
        let goes_on = |r: i32| g[Line(r)][Column(g.columns() - 1)].flags.contains(Flags::WRAPLINE);
        let above = g.history_size().min(ABOVE);
        // A suggestion is left out to its end: that could be the rest of a secret too.
        let (at, bottom) = (g.cursor.point.line.0, g.screen_lines() as i32 - 1);
        let (mut rows, _) = self.plain_rows(above as i32, (at..bottom).find(|&r| !goes_on(r)).unwrap_or(bottom));
        while rows.len() > above && rows.last().is_some_and(|r| r.trim_end().is_empty()) {
            rows.pop();
        }
        let first = -(above as i32);
        let last = first + rows.len() as i32 - 1;
        let with = |(r, text): (i32, String)| match r < last && goes_on(r) {
            true => (text, true),
            false => (text.trim_end().to_string(), false),
        };
        ((first..).zip(rows).map(with).collect(), above)
    }

    /// The screen's rows and `above` rows of scrollback before them as plain text, and the dim text that is not in it
    /// ([`Page::cut`]): from the cursor to the end of the row `to`.
    fn plain_rows(&self, above: i32, to: i32) -> (Vec<String>, String) {
        let g = self.term.grid();
        let (cols, cursor) = (g.columns(), &g.cursor);
        let at = cursor.point.line.0;
        let from = |r| match r {
            // Behind the last cell when the line is full.
            _ if r == at && !cursor.input_needs_wrap => cursor.point.column.0,
            _ if r > at && r <= to => 0,
            _ => cols,
        };
        let row = |r| plain_row(g, Line(r), cols, from(r));
        (-above..g.screen_lines() as i32).map(row).unzip()
    }

    /// [`asks`] for the line the cursor is in. Cheap enough to be asked after each piece of output.
    pub fn asks(&self) -> bool {
        let g = self.term.grid();
        let (at, cols) = (g.cursor.point, g.columns());
        let cells = |r: i32, end: usize| (0..end).rev().map(move |i| &g[Line(r)][Column(i)]);
        // The rows its line began in, when it wrapped: all that is in this one may be the colon, or stars.
        let goes_on = |r: &i32| g[Line(*r)][Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        // Not many: a screen of blanks that wrapped would be read on each piece of output.
        let above = (0..at.line.0).rev().take(ASKED_ABOVE).take_while(goes_on).flat_map(|r| cells(r, cols));
        // The cursor is on the last cell, not behind it, when the row is full.
        let row = cells(at.line.0, at.column.0 + usize::from(g.cursor.input_needs_wrap));
        let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
        asks_back(row.chain(above).filter(|c| !c.flags.intersects(spacer)).map(|c| c.c))
    }

    /// The text of the cursor's line before the cursor, with the rows it began in when it wrapped (a few at most): what a
    /// program that waits there for an answer asked. None when something is drawn behind the cursor on its row: then nobody
    /// waits there.
    pub fn before_cursor(&self) -> Option<String> {
        let g = self.term.grid();
        let (at, cols) = (g.cursor.point, g.columns());
        let row = at.line.0;
        // The cursor is on the last cell, not behind it, when the row is full.
        let end = (at.column.0 + usize::from(g.cursor.input_needs_wrap)).min(cols);
        if (end..cols).any(|i| !matches!(g[Line(row)][Column(i)].c, ' ' | '\0')) {
            return None;
        }
        let goes_on = |r: &i32| g[Line(*r)][Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        let first = (0..row).rev().take(ASKED_ABOVE).take_while(goes_on).last().unwrap_or(row);
        let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
        let mut s = String::new();
        for r in first..=row {
            let n = if r == row { end } else { cols };
            s.extend((0..n).map(|i| &g[Line(r)][Column(i)]).filter(|c| !c.flags.intersects(spacer)).map(|c| c.c));
        }
        Some(s)
    }

    pub fn modes(&self) -> Modes {
        let m = self.term.mode();
        Modes { app_cursor: m.contains(TermMode::APP_CURSOR), bracketed_paste: m.contains(TermMode::BRACKETED_PASTE) }
    }

    /// The bytes that switch off what only a full-screen program should have on: the alt screen and mouse reports.
    /// Empty when neither is on. A program killed before it cleaned up leaves them behind.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn leftovers(&self) -> Vec<u8> {
        let m = self.term.mode();
        let mut off = Vec::new();
        if m.intersects(TermMode::MOUSE_MODE | TermMode::SGR_MOUSE | TermMode::UTF8_MOUSE) {
            off.extend_from_slice(b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l");
        }
        if m.contains(TermMode::ALT_SCREEN) {
            off.extend_from_slice(b"\x1b[?1049l");
        }
        off
    }

    /// Wheel steps at cell `(x, y)` as the program asked for them: positive is up (older), negative is down.
    /// Mouse reports when it reports the mouse, arrow keys under alternate-scroll, else nothing.
    pub fn wheel(&self, x: u16, y: u16, lines: i32) -> Vec<u8> {
        let n = lines.clamp(-50, 50);
        let m = self.term.mode();
        let up = n > 0;
        let count = n.unsigned_abs() as usize;
        if m.intersects(TermMode::MOUSE_REPORT_CLICK | TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
            let button: u8 = if up { 64 } else { 65 };
            let one = if m.contains(TermMode::SGR_MOUSE) {
                format!("\x1b[<{button};{};{}M", u32::from(x) + 1, u32::from(y) + 1).into_bytes()
            } else {
                let (cx, cy) = (u32::from(x) + 1, u32::from(y) + 1);
                if cx > 223 || cy > 223 {
                    return Vec::new();
                }
                vec![0x1b, b'[', b'M', 32 + button, (32 + cx) as u8, (32 + cy) as u8]
            };
            return one.repeat(count);
        }
        if m.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            let one: &[u8] = match (m.contains(TermMode::APP_CURSOR), up) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            return one.repeat(count);
        }
        Vec::new()
    }
}

const SHOWN: Flags = Flags::BOLD
    .union(Flags::DIM)
    .union(Flags::ITALIC)
    .union(Flags::ALL_UNDERLINES)
    .union(Flags::INVERSE)
    .union(Flags::HIDDEN)
    .union(Flags::STRIKEOUT);

fn is_default(c: Color) -> bool {
    matches!(c, Color::Named(NamedColor::Foreground | NamedColor::Background))
}

/// Can the cell be dropped at the end of a row: a plain space.
fn is_blank(c: &Cell) -> bool {
    c.c == ' ' && is_default(c.fg) && is_default(c.bg) && !c.flags.intersects(SHOWN) && c.hyperlink().is_none()
}

/// The SGR parameters (without `0`) that draw a cell's colours and attributes.
fn sgr_params(c: &Cell) -> Vec<String> {
    let f = c.flags;
    let (mut fg, fd) = color_params(c.fg, 30);
    let (mut bg, bd) = color_params(c.bg, 40);
    let mut p = Vec::new();
    for (flag, n) in [(Flags::BOLD, "1"), (Flags::DIM, "2")] {
        if f.contains(flag) {
            p.push(n.to_string());
        }
    }
    if (fd || bd) && !f.contains(Flags::DIM) {
        p.push("2".into());
    }
    if f.contains(Flags::ITALIC) {
        p.push("3".into());
    }
    // The kind as a colon sub-parameter and the colour in the colon form only: a console that reads only `4` still
    // reads `4:3` as an underline, and skips a whole `58:…` parameter (`58;2;r;g;b` would read as dim, bold…).
    let ul = [
        (Flags::UNDERLINE, "4"),
        (Flags::DOUBLE_UNDERLINE, "4:2"),
        (Flags::UNDERCURL, "4:3"),
        (Flags::DOTTED_UNDERLINE, "4:4"),
        (Flags::DASHED_UNDERLINE, "4:5"),
    ]
    .into_iter()
    .find(|(flag, _)| f.contains(*flag));
    if let Some((_, n)) = ul {
        p.push(n.into());
        if let Some(u) = c.underline_color().and_then(underline_color_param) {
            p.push(u);
        }
    }
    for (flag, n) in [(Flags::INVERSE, "7"), (Flags::HIDDEN, "8"), (Flags::STRIKEOUT, "9")] {
        if f.contains(flag) {
            p.push(n.to_string());
        }
    }
    p.append(&mut fg);
    p.append(&mut bg);
    p
}

/// An underline colour as one colon-form `58` parameter; none for the default colours.
fn underline_color_param(c: Color) -> Option<String> {
    match c {
        Color::Named(n) if (n as usize) < 16 => Some(format!("58:5:{}", n as usize)),
        Color::Named(_) => None,
        Color::Indexed(i) => Some(format!("58:5:{i}")),
        Color::Spec(r) => Some(format!("58:2::{}:{}:{}", r.r, r.g, r.b)),
    }
}

/// A colour as SGR parameters (empty for the default colour), and whether it is a "dim" named colour.
fn color_params(c: Color, base: u8) -> (Vec<String>, bool) {
    match c {
        Color::Named(n) => {
            let i = n as usize;
            match i {
                0..=7 => (vec![(base as usize + i).to_string()], false),
                8..=15 => (vec![(base as usize + 60 + i - 8).to_string()], false),
                _ => match n {
                    NamedColor::DimBlack => (vec![base.to_string()], true),
                    NamedColor::DimRed => (vec![(base + 1).to_string()], true),
                    NamedColor::DimGreen => (vec![(base + 2).to_string()], true),
                    NamedColor::DimYellow => (vec![(base + 3).to_string()], true),
                    NamedColor::DimBlue => (vec![(base + 4).to_string()], true),
                    NamedColor::DimMagenta => (vec![(base + 5).to_string()], true),
                    NamedColor::DimCyan => (vec![(base + 6).to_string()], true),
                    NamedColor::DimWhite => (vec![(base + 7).to_string()], true),
                    NamedColor::DimForeground => (Vec::new(), true),
                    _ => (Vec::new(), false),
                },
            }
        }
        Color::Indexed(i) => (vec![(base + 8).to_string(), "5".into(), i.to_string()], false),
        Color::Spec(r) => {
            (vec![(base + 8).to_string(), "2".into(), r.r.to_string(), r.g.to_string(), r.b.to_string()], false)
        }
    }
}

/// One row as an SGR line: styles start from the default, trailing plain blanks are dropped.
fn row_text(g: &alacritty_terminal::grid::Grid<Cell>, line: Line, cols: usize) -> String {
    let row = &g[line];
    let skip = |c: &Cell| c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER);
    let end = (0..cols).rev().find(|&i| !skip(&row[Column(i)]) && !is_blank(&row[Column(i)])).map_or(0, |i| i + 1);
    let mut out = String::new();
    let mut style: Vec<String> = Vec::new();
    let mut link: Option<String> = None;
    for i in 0..end {
        let c = &row[Column(i)];
        if skip(c) {
            continue;
        }
        let want_link = c.hyperlink().map(|h| h.uri().to_string());
        if want_link != link {
            if link.is_some() {
                out.push_str("\x1b]8;;\x1b\\");
            }
            if let Some(u) = &want_link {
                out.push_str(&format!("\x1b]8;;{u}\x1b\\"));
            }
            link = want_link;
        }
        let want = sgr_params(c);
        if want != style {
            if want.is_empty() {
                out.push_str("\x1b[0m");
            } else {
                out.push_str(&format!("\x1b[0;{}m", want.join(";")));
            }
            style = want;
        }
        out.push(c.c);
        if let Some(z) = c.zerowidth() {
            out.extend(z.iter());
        }
    }
    if !style.is_empty() {
        out.push_str("\x1b[0m");
    }
    if link.is_some() {
        out.push_str("\x1b]8;;\x1b\\");
    }
    out
}

/// Is the cell drawn dim: SGR 2 (Claude Code's suggestions), or colour 8 (those of zsh and fish).
fn is_dim(c: &Cell) -> bool {
    c.flags.contains(Flags::DIM) || matches!(c.fg, Color::Named(NamedColor::BrightBlack) | Color::Indexed(8))
}

/// One row as plain text with its trailing blanks, and the dim text from column `from` on, which is left out of it:
/// blanks are in its place, so what is behind it keeps its column.
fn plain_row(g: &alacritty_terminal::grid::Grid<Cell>, line: Line, cols: usize, from: usize) -> (String, String) {
    let row = &g[line];
    let (mut text, mut cut) = (String::new(), String::new());
    let mut dim = false;
    for i in 0..cols {
        let c = &row[Column(i)];
        // The second cell of a wide character goes the way of the first.
        if c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
            if dim {
                text.push(' ');
            }
            continue;
        }
        dim = i >= from && is_dim(c);
        let (to, other) = if dim { (&mut cut, &mut text) } else { (&mut text, &mut cut) };
        // The emulator keeps a tab in the first of the cells it skipped.
        to.push(if c.c == '\t' { ' ' } else { c.c });
        to.extend(c.zerowidth().into_iter().flatten());
        other.push(' ');
    }
    (text, cut.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(bytes: &[u8]) -> Vec<String> {
        let mut e = Emu::new(20, 3);
        e.feed(bytes);
        e.screen().lines
    }

    #[test]
    fn plain_text_drops_trailing_blanks() {
        assert_eq!(lines(b"hi   ")[0], "hi");
    }

    #[test]
    fn colors_and_attributes_are_written_as_sgr() {
        assert_eq!(lines(b"\x1b[1;31mA\x1b[0mB")[0], "\x1b[0;1;31mA\x1b[0mB");
        assert_eq!(lines(b"\x1b[38;5;200mC")[0], "\x1b[0;38;5;200mC\x1b[0m");
        assert_eq!(lines(b"\x1b[48;2;1;2;3mD")[0], "\x1b[0;48;2;1;2;3mD\x1b[0m");
        assert_eq!(lines(b"\x1b[94mE")[0], "\x1b[0;94mE\x1b[0m");
    }

    #[test]
    fn underline_kinds_and_colours_are_written_in_the_colon_form() {
        assert_eq!(lines(b"\x1b[4mA")[0], "\x1b[0;4mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:2mA")[0], "\x1b[0;4:2mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:3mA")[0], "\x1b[0;4:3mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:4mA")[0], "\x1b[0;4:4mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:5mA")[0], "\x1b[0;4:5mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:3;58:2::255:0:9mA")[0], "\x1b[0;4:3;58:2::255:0:9mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4;58;2;1;2;3mA")[0], "\x1b[0;4;58:2::1:2:3mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4;58;5;33mA")[0], "\x1b[0;4;58:5:33mA\x1b[0m");
        assert_eq!(lines(b"\x1b[4:3;58:5:200mA\x1b[59mB\x1b[24mC")[0], "\x1b[0;4:3;58:5:200mA\x1b[0;4:3mB\x1b[0mC");
        // A colour with no underline draws nothing, so it is not written.
        assert_eq!(lines(b"\x1b[58:5:1mA")[0], "A");
    }

    #[test]
    fn wide_and_combining_chars_keep_their_columns() {
        let mut e = Emu::new(20, 3);
        e.feed("中文😀e\u{301}x".as_bytes());
        let s = e.screen();
        assert_eq!(s.lines[0], "中文😀e\u{301}x");
        assert_eq!((s.cx, s.cy), (8, 0));
    }

    #[test]
    fn a_space_with_a_background_is_kept() {
        assert_eq!(lines(b"a\x1b[41m  \x1b[0m")[0], "a\x1b[0;41m  \x1b[0m");
    }

    #[test]
    fn hyperlinks_are_osc_8() {
        assert_eq!(lines(b"\x1b]8;;http://x\x1b\\L\x1b]8;;\x1b\\")[0], "\x1b]8;;http://x\x1b\\L\x1b]8;;\x1b\\");
    }

    #[test]
    fn a_wrapped_row_is_listed() {
        let mut e = Emu::new(4, 3);
        e.feed(b"abcdef");
        assert_eq!(e.screen().wrapped, vec![0]);
    }

    #[test]
    fn history_ends_before_rows_above_the_screen() {
        let mut e = Emu::new(10, 2);
        for i in 0..10 {
            e.feed(format!("{i}\r\n").as_bytes());
        }
        let h = e.history(0, 3);
        assert_eq!((h.lines, h.size), (vec!["6".to_string(), "7".into(), "8".into()], 9));
        assert_eq!(e.history(2, 100).lines.len(), 7);
        assert!(e.history(50, 3).lines.is_empty());
    }

    #[test]
    fn a_complete_synchronized_update_shows_at_once() {
        let mut e = Emu::new(20, 3);
        e.feed(b"\x1b[?2026hhello\x1b[?2026l");
        assert!(!e.sync_pending());
        assert_eq!(e.screen().lines[0], "hello");
    }

    #[test]
    fn an_unfinished_synchronized_update_shows_after_tick() {
        let mut e = Emu::new(20, 3);
        e.feed(b"\x1b[?2026hhello");
        assert!(e.sync_pending());
        e.tick();
        assert_eq!(e.screen().lines[0], "", "the timeout has not passed yet");
        std::thread::sleep(std::time::Duration::from_millis(200));
        e.tick();
        assert!(!e.sync_pending());
        assert_eq!(e.screen().lines[0], "hello");
    }

    #[test]
    fn tick_with_nothing_pending_changes_nothing() {
        let mut e = Emu::new(20, 3);
        e.feed(b"abc");
        let before = e.screen();
        e.tick();
        assert!(!e.sync_pending());
        assert_eq!(e.screen(), before);
    }

    fn ten(prefix: &str) -> String {
        (1..=10).map(|i| format!("{prefix}{i}\r\n")).collect()
    }

    #[test]
    fn clear_and_reprint_keeps_history_size_but_changes_rows() {
        let mut e = Emu::new(20, 3);
        e.feed(ten("l").as_bytes());
        let h0 = e.screen().hist;
        let top0 = e.history(0, 1).lines;
        e.feed(format!("\x1b[2J\x1b[3J\x1b[H{}", ten("m")).as_bytes());
        let h1 = e.screen().hist;
        assert!(h0.abs_diff(h1) <= 3, "hist {h0} -> {h1}");
        assert_ne!(e.history(0, 1).lines, top0);
    }

    /// An emulator with rows of scrollback.
    fn with_history() -> Emu {
        let mut e = Emu::new(20, 3);
        e.feed(ten("l").as_bytes());
        assert!(e.screen().hist > 0);
        e
    }

    #[test]
    fn a_clear_of_history_bumps_hgen() {
        let mut e = with_history();
        assert_eq!(e.hgen(), 0);
        e.feed(b"\x1b[3J");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_clear_split_across_feeds_bumps_hgen() {
        let mut e = with_history();
        e.feed(b"\x1b[");
        e.feed(b"3J");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn clear_and_reprint_in_one_feed_bumps_hgen() {
        let mut e = with_history();
        e.feed(format!("\x1b[2J\x1b[3J\x1b[H{}", ten("m")).as_bytes());
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_reset_bumps_hgen() {
        let mut e = with_history();
        e.feed(b"\x1bc");
        assert_eq!(e.screen().hist, 0, "RIS wipes the scrollback");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_reset_split_across_feeds_bumps_hgen() {
        let mut e = with_history();
        e.feed(b"\x1b");
        e.feed(b"c");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn reset_and_reprint_in_one_feed_bumps_hgen() {
        let mut e = with_history();
        let h0 = e.screen().hist;
        e.feed(format!("\x1bc{}", ten("m")).as_bytes());
        assert_eq!(e.screen().hist, h0, "the reprint fills the same number of rows");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_reset_on_the_alt_screen_bumps_hgen() {
        let mut e = with_history();
        e.feed(b"\x1b[?1049h");
        assert_eq!(e.screen().hist, 0, "the alt screen has no scrollback of its own");
        e.feed(b"\x1bc");
        let s = e.screen();
        assert!(!s.alt);
        assert_eq!(s.hist, 0, "RIS wiped the main screen's scrollback too");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_reset_inside_a_sync_update_bumps_when_applied() {
        let mut e = with_history();
        e.feed(b"\x1b[?2026h\x1bc");
        assert!(e.sync_pending());
        assert_eq!(e.hgen(), 0);
        e.feed(b"\x1b[?2026l");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_reset_of_empty_history_keeps_hgen() {
        let mut e = Emu::new(20, 3);
        e.feed(b"\x1bc");
        assert_eq!(e.hgen(), 0);
    }

    #[test]
    fn a_clear_of_empty_history_keeps_hgen() {
        let mut e = Emu::new(20, 3);
        e.feed(b"\x1b[3J");
        assert_eq!(e.hgen(), 0);
    }

    #[test]
    fn clear_inside_a_sync_update_bumps_when_applied() {
        let mut e = with_history();
        e.feed(b"\x1b[?2026h\x1b[3J");
        assert!(e.sync_pending());
        assert_eq!(e.hgen(), 0);
        e.feed(b"\x1b[?2026l");
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn resize_bumps_hgen() {
        let mut e = Emu::new(20, 3);
        e.resize(30, 3);
        assert_eq!(e.hgen(), 1);
    }

    #[test]
    fn a_same_size_resize_keeps_hgen() {
        let mut e = Emu::new(20, 3);
        e.resize(20, 3);
        assert_eq!(e.hgen(), 0);
    }

    #[test]
    fn reborn_continues_hgen() {
        let mut e = Emu::new(20, 3);
        e.resize(30, 3);
        e.resize(20, 3);
        assert_eq!(e.hgen(), 2);
        let r = e.reborn(20, 3);
        assert_eq!(r.hgen(), 3);
        assert_eq!(r.size(), (20, 3));
    }

    #[test]
    fn screen_and_history_carry_hgen() {
        let mut e = with_history();
        e.feed(b"\x1b[3J");
        assert_eq!(e.screen().hgen, 1);
        assert_eq!(e.history(0, 5).hgen, 1);
    }

    #[test]
    fn modes_follow_the_program() {
        let mut e = Emu::new(10, 2);
        e.feed(b"\x1b[?1h\x1b[?2004h");
        assert_eq!(e.modes(), Modes { app_cursor: true, bracketed_paste: true });
    }

    #[test]
    fn alt_screen_cursor_and_shape() {
        let mut e = Emu::new(10, 2);
        e.feed(b"\x1b[?1049h\x1b[?25l\x1b[6 q");
        let s = e.screen();
        assert!(s.alt && !s.cursor);
        assert_eq!(s.shape, "bar");
        assert_eq!(Emu::new(10, 2).screen().shape, "");
    }

    #[test]
    fn wheel_sgr() {
        let mut e = Emu::new(10, 5);
        e.feed(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(e.wheel(4, 2, 2), b"\x1b[<64;5;3M\x1b[<64;5;3M");
    }

    #[test]
    fn wheel_x10() {
        let mut e = Emu::new(10, 5);
        e.feed(b"\x1b[?1000h");
        assert_eq!(e.wheel(0, 0, -1), b"\x1b[M\x61\x21\x21");
        assert!(e.wheel(223, 0, 1).is_empty());
    }

    #[test]
    fn wheel_alt_scroll_arrows() {
        let mut e = Emu::new(10, 5);
        e.feed(b"\x1b[?1049h");
        assert_eq!(e.wheel(0, 0, 3), b"\x1b[A\x1b[A\x1b[A");
        e.feed(b"\x1b[?1h");
        assert_eq!(e.wheel(0, 0, -1), b"\x1bOB");
    }

    #[test]
    fn wheel_main_screen_without_mouse_is_nothing() {
        assert!(Emu::new(10, 5).wheel(0, 0, 5).is_empty());
    }

    #[test]
    fn leftovers_are_the_alt_screen_and_mouse_reports() {
        let mut e = Emu::new(10, 5);
        assert!(e.leftovers().is_empty(), "a fresh screen has none");
        e.feed(b"\x1b[?1049h\x1b[?1002h\x1b[?1006h");
        let off = e.leftovers();
        assert!(!off.is_empty());
        e.feed(&off);
        assert!(!e.screen().alt);
        assert!(e.wheel(0, 0, 1).is_empty(), "no mouse report and no alt-scroll arrows are left");
        assert!(e.leftovers().is_empty());
        // Mouse reports alone on the main screen are leftovers too.
        e.feed(b"\x1b[?1000h");
        assert!(!e.leftovers().is_empty());
    }

    fn page(bytes: &str) -> Page {
        let mut e = Emu::new(20, 4);
        e.feed(bytes.as_bytes());
        e.page(0)
    }

    #[test]
    fn a_page_drops_trailing_blank_lines() {
        let p = page("\x1b[31mone\x1b[0m  \r\n\r\n  two\r\n");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("one\n\n  two", ""));
        assert_eq!((p.cols, p.rows, p.cx, p.cy), (20, 4, 0, 3));
        assert_eq!(page("").text, "");
        assert_eq!(page("a\tb").text, "a       b", "a tab is the blanks it left");
    }

    #[test]
    fn a_page_has_history_before_it() {
        let mut e = Emu::new(10, 2);
        for i in 0..5 {
            e.feed(format!("{i}\r\n").as_bytes());
        }
        assert_eq!(e.page(0).text, "4");
        let p = e.page(2);
        assert_eq!((p.text.as_str(), p.rows, p.cy), ("2\n3\n4", 2, 1));
        assert_eq!(e.page(100).text, "0\n1\n2\n3\n4");
        assert_eq!(e.page(u32::MAX).text, "0\n1\n2\n3\n4");
    }

    #[test]
    fn dim_text_from_the_cursor_on_is_cut() {
        let p = page("❯ \x1b[2mTry \"x\"\x1b[22m\x1b[3G");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("❯", "Try \"x\""));
        assert_eq!((p.cx, p.cy), (2, 0));
        // What was typed stays.
        let p = page("❯ ls\x1b[2m -la\x1b[22m\x1b[5G");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("❯ ls", "-la"));
    }

    #[test]
    fn dim_text_elsewhere_stays() {
        // On other lines, and before the cursor.
        let p = page("\x1b[2mabove\r\nhint \x1b[22m> \x1b[2mghost\r\nbelow\x1b[22m\x1b[2;8H");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("above\nhint >\nbelow", "ghost"));
        // Bright text behind the cursor keeps its column.
        let p = page("> \x1b[2mghost\x1b[22m  |\x1b[3G");
        assert_eq!((p.text.as_str(), p.cut.as_str()), (">        |", "ghost"));
        // A full line with the cursor waiting behind its last cell.
        let p = page(&format!("\x1b[2m{}", "-".repeat(20)));
        assert_eq!((p.text, p.cut.as_str()), ("-".repeat(20), ""));
    }

    #[test]
    fn bright_black_counts_as_dim() {
        for color in ["90", "38;5;8"] {
            let p = page(&format!("$ gi\x1b[{color}mt status\x1b[0m\x1b[5G"));
            assert_eq!((p.text.as_str(), p.cut.as_str()), ("$ gi", "t status"), "{color}");
        }
        let p = page("$ gi\x1b[34mt status\x1b[0m\x1b[5G");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("$ git status", ""));
    }

    #[test]
    fn wide_characters_are_not_doubled() {
        assert_eq!(page("中文😀e\u{301}x").text, "中文😀e\u{301}x");
        let p = page("中 \x1b[2m试试\x1b[22m|\x1b[4G");
        assert_eq!((p.text.as_str(), p.cut.as_str()), ("中     |", "试试"));
    }

    /// The rows of the screen. Those above it are looked at in `plain_rows_have_some_above_them`.
    fn plain(cols: u16, rows: u16, bytes: &str) -> Vec<(String, bool)> {
        let mut e = Emu::new(cols, rows);
        e.feed(bytes.as_bytes());
        let (rows, above) = e.plain();
        rows[above..].to_vec()
    }

    fn rows(want: &[(&str, bool)]) -> Vec<(String, bool)> {
        want.iter().map(|&(s, on)| (s.to_string(), on)).collect()
    }

    #[test]
    fn plain_rows_are_those_of_a_page() {
        let text = "\x1b[31mone\x1b[0m  \r\n\r\n  two\r\n❯ \x1b[2mTry \"x\"\x1b[22m\x1b[3G";
        assert_eq!(plain(20, 8, text), rows(&[("one", false), ("", false), ("  two", false), ("❯", false)]));
        assert_eq!(plain(20, 8, text).into_iter().map(|r| r.0).collect::<Vec<_>>().join("\n"), page(text).text);
        assert!(plain(20, 8, "").is_empty());
        // Nothing of the scrollback.
        assert_eq!(plain(20, 2, "a\r\nb\r\nc"), rows(&[("b", false), ("c", false)]));
    }

    #[test]
    fn before_the_cursor_is_what_its_line_asks() {
        let at = |cols: u16, text: &str| {
            let mut e = Emu::new(cols, 6);
            e.feed(text.as_bytes());
            e.before_cursor()
        };
        assert_eq!(at(40, "one\r\n[oh-my-zsh] Update? [Y/n] ").as_deref(), Some("[oh-my-zsh] Update? [Y/n] "));
        // Its line began two rows up.
        assert_eq!(at(10, "abcdefghijklmnopqrstu [y/N]").as_deref(), Some("abcdefghijklmnopqrstu [y/N]"));
        assert_eq!(at(10, "中文中文中文 [y/N]").as_deref(), Some("中文中文中文 [y/N]"));
        // Text behind the cursor: nobody waits there.
        assert_eq!(at(40, "Update? [Y/n] later\x1b[6D"), None);
        assert_eq!(at(40, "").as_deref(), Some(""));
    }

    #[test]
    fn plain_rows_say_which_go_on() {
        assert_eq!(plain(4, 5, "abcdef\r\ngh"), rows(&[("abcd", true), ("ef", false), ("gh", false)]));
        // The blank between two words is in the first row.
        assert_eq!(plain(4, 5, "abc def"), rows(&[("abc ", true), ("def", false)]));
        // No blank where a wide character did not fit.
        assert_eq!(plain(4, 5, "abc中"), rows(&[("abc", true), ("中", false)]));
        // What it went on to was erased.
        assert_eq!(plain(4, 5, "abc def\r\x1b[2K"), rows(&[("abc", false)]));
    }

    #[test]
    fn plain_rows_have_some_above_them() {
        let mut e = Emu::new(4, 2);
        e.feed(b"one\r\n\r\nabcdefghij\r\nk");
        let want = [("one", false), ("", false), ("abcd", true), ("efgh", true), ("ij", false), ("k", false)];
        assert_eq!(e.plain(), (rows(&want), 4));
        // Nothing on the screen: its rows went into the scrollback.
        e.feed(b"\x1b[2J");
        assert_eq!(e.plain(), (rows(&want), 6));
        // Not at any price, and the alternate screen has none.
        e.feed("x".repeat(4000).as_bytes());
        assert_eq!((e.plain().0.len(), e.plain().1), (2 + ABOVE, ABOVE));
        e.feed(b"\x1b[?1049h\x1b[Ha");
        assert_eq!(e.plain(), (rows(&[("a", false)]), 0));
    }

    /// The text before the cursor, as seen in real programs (measurements of 2026-12-09, 3.3), and whether it asks for a secret.
    const BEFORE: &[(&str, bool)] = &[
        ("Password:", true),
        ("(bruce@127.0.0.1) Password:", true),
        ("[sudo] password for bruce: ", true),
        ("Password for bruce:", true),
        ("Enter PIN: ", true),
        ("Enter passphrase for \"k\": ", true),
        ("…/k\": ", true),
        ("Enter pass phrase:", true),
        ("Password:****", true),
        ("[sudo] password for bruce: ****", true),
        ("[sudo] bruce 的密码：", true),
        ("[sudo] bruce のパスワード: ", true),
        ("[sudo] Passwort für bruce: ", true),
        ("[sudo] Mot de passe de bruce : ", true),
        ("[sudo] пароль для bruce: ", true),
        ("Token: ", true),
        // Missed: `read -s` without words.
        ("", false),
        // No secret is asked for.
        ("➜  p7 ", false),
        ("bash-3.2$ ", false),
        ("host% ", false),
        ("$ ", false),
        ("❯ ", false),
        ("❯", false),
        ("›", false),
        ("┃", false),
        ("/etc/services", false),
        // `man`.
        (":", false),
        // vim with the cursor on the last character of `password:`.
        ("password", false),
        // Taken for one, at the price of a line less: vim's insert mode, a command line, a draft.
        ("password:", true),
        ("hi http:", true),
        ("bash-3.2$ echo http:", true),
        ("❯ reset the password:", true),
    ];

    #[test]
    fn a_question_for_a_secret_ends_with_a_colon() {
        for (before, want) in BEFORE {
            assert_eq!(asks(before), *want, "{before:?}");
        }
        for (before, want) in [("a:", false), ("ab:", true), ("ab: * * ", true), ("ab:c", false), ("***", false)] {
            assert_eq!(asks(before), want, "{before:?}");
        }
    }

    #[test]
    fn only_what_is_before_the_cursor_asks() {
        let asks = |cols: u16, text: &str| {
            let mut e = Emu::new(cols, 6);
            e.feed(text.as_bytes());
            e.asks()
        };
        for (before, want) in BEFORE {
            assert_eq!(asks(80, &format!("first: \r\n{before}")), *want, "{before:?}");
            // Wherever the line wraps.
            for cols in 10..40 {
                assert_eq!(asks(cols, before), *want, "{before:?} {cols}");
            }
        }
        assert!(asks(80, "Password: \x1b[2mhidden\x1b[22m\x1b[11G"));
        assert!(!asks(80, "Password: \r"));
        // Only so far back.
        assert!(asks(10, &format!("Password:{}", "*".repeat(30))));
        assert!(!asks(10, &format!("Password:{}", "*".repeat(32))));
        // Another line, which the one before did not go on to.
        assert!(!asks(80, "Password:\r\n"));
        assert!(!asks(80, "Password:\r\n***"));
    }

    #[test]
    fn wheel_clamps_to_fifty() {
        let mut e = Emu::new(10, 5);
        e.feed(b"\x1b[?1049h");
        assert_eq!(e.wheel(0, 0, 80), b"\x1b[A".repeat(50));
    }
}
