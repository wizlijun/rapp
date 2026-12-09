//! Where the text of a row goes on. A terminal only has rows: the emulator marks those it wrapped itself, but many programs
//! break long words on their own, inside a box, behind a gutter or beside other text. A [`Flow`] is the text of one such place,
//! put together again from its rows without what is drawn around it. How sure it is that a row goes on with the one before is
//! in the [`Joint`] between them.

use super::super::saved::SECRET_PREFIXES;
use super::quote;
use crate::paths::cell_width;

/// A row that ends at most this many columns before the widest one is full.
const NEARLY: usize = 4;
/// A word that has a digit, or capitals and small letters, may be a piece of a secret when it is at least this long.
const MIN_PIECE: usize = 8;

/// What can go on from one row to the next.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub enum Joint {
    /// Only what is known by its looks once it is put together: a name, a URL with a password.
    Known,
    /// That, and the next row may begin with the value of a name that ends the row.
    Value,
    /// Any word.
    Word,
    /// Everything: the emulator wrapped the row.
    Same,
}

pub struct Flow {
    pub text: String,
    pieces: Vec<Piece>,
}

/// What is in a [`Flow`] of one row.
struct Piece {
    /// Where it begins in the flow, and in the whole text.
    at: usize,
    from: usize,
    /// The column it ends at.
    end: usize,
    /// With the piece before.
    joint: Joint,
}

impl Flow {
    /// The end of what begins at `from`: where `stop` takes the rest of the text, or a row that does not go on with at least `least`.
    pub fn end(&self, from: usize, least: Joint, stop: impl Fn(&str) -> bool) -> usize {
        self.end_if(from, stop, |joint, _, _| joint >= least)
    }

    /// The same, with `goes_on` to decide: it gets the joint, where the row before it begins (or `from`) and where it ends.
    pub fn end_if(&self, from: usize, stop: impl Fn(&str) -> bool, mut goes_on: impl FnMut(Joint, usize, usize) -> bool) -> usize {
        let mut at = from;
        for next in &self.pieces[self.after(from)..] {
            match self.find(at, next.at, &stop) {
                Some(end) => return end,
                None if !goes_on(next.joint, at, next.at) => return next.at,
                None => at = next.at,
            }
        }
        self.find(at, self.text.len(), stop).unwrap_or(self.text.len())
    }

    fn find(&self, from: usize, to: usize, stop: impl Fn(&str) -> bool) -> Option<usize> {
        self.text[from..to].char_indices().map(|(n, _)| from + n).find(|&n| stop(&self.text[n..]))
    }

    /// The first piece that begins behind `at`.
    fn after(&self, at: usize) -> usize {
        self.pieces.partition_point(|p| p.at <= at)
    }

    /// Whether a row begins at `at`.
    pub fn breaks(&self, at: usize) -> bool {
        self.pieces.binary_search_by_key(&at, |p| p.at).is_ok()
    }

    /// The weakest joint behind `from` and up to `to`.
    pub fn weakest(&self, from: usize, to: usize) -> Joint {
        let joints = self.pieces[self.after(from)..].iter().take_while(|p| p.at <= to).map(|p| p.joint);
        joints.fold(Joint::Same, |a, b| if b < a { b } else { a })
    }

    /// Whether the word that the next row begins with would have had place in the row that `at` is in.
    pub fn has_place(&self, at: usize) -> bool {
        let n = self.after(at);
        let Some(next) = self.pieces.get(n).filter(|_| n > 1) else { return false };
        let to = self.pieces.get(n + 1).map_or(self.text.len(), |p| p.at);
        had_place(self.pieces[n - 2].end, self.pieces[n - 1].end, &self.text[next.at..to])
    }

    /// Where `spans` of the flow, in order, are in the whole text.
    pub fn back(&self, spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (mut from, to) in spans {
            while from < to {
                let n = self.after(from);
                let end = self.pieces.get(n).map_or(to, |next| next.at.min(to));
                let p = &self.pieces[n - 1];
                out.push((p.from + from - p.at, p.from + end - p.at));
                from = end;
            }
        }
        out
    }
}

struct Row {
    from: usize,
    to: usize,
    /// By the emulator, so that the next row goes on with it.
    wrapped: bool,
}

/// Text of one row, without the blanks and borders around it.
struct Cell {
    row: usize,
    from: usize,
    to: usize,
    /// Its columns.
    col: usize,
    end: usize,
    /// There is nothing behind it in its row.
    last: bool,
    /// The cell below it, which may go on with its text.
    next: Option<usize>,
    /// It is the next of another.
    follows: bool,
}

/// What parts the cells of a row.
#[derive(Clone, Copy, PartialEq)]
enum Parted {
    Never,
    ByBorders,
    ByBlanks,
}

/// The flows of `s`, in which the emulator's wrapped rows were joined at `seams`. Rows are taken whole, and then as panes and
/// columns beside each other, so a place can be in up to three of them. Only a `screen` has full rows.
pub fn flows(s: &str, seams: &[usize], screen: bool) -> Vec<Flow> {
    let rows = rows(s, seams);
    let (mut flows, mut count) = (Vec::new(), 0);
    for parted in [Parted::Never, Parted::ByBorders, Parted::ByBlanks] {
        let mut cells: Vec<Cell> = rows.iter().enumerate().flat_map(|(n, row)| cells(s, n, row, parted)).collect();
        if cells.len() == count {
            continue;
        }
        count = cells.len();
        link(&mut cells);
        let widest = cells.iter().map(|c| c.end).max().filter(|_| screen);
        for first in cells.iter().filter(|c| !c.follows) {
            let chain: Vec<&Cell> = std::iter::successors(Some(first), |c| c.next.map(|n| &cells[n])).collect();
            // One cell alone was in the flow of the whole row.
            if parted == Parted::Never || chain.len() > 1 {
                flows.push(flow(s, &rows, &chain, widest));
            }
        }
    }
    flows
}

fn rows(s: &str, seams: &[usize]) -> Vec<Row> {
    let mut seams = seams.iter().copied().peekable();
    let (mut rows, mut from) = (Vec::new(), 0);
    for line in s.split('\n') {
        let to = from + line.len();
        while let Some(seam) = seams.next_if(|&seam| seam <= to) {
            rows.push(Row { from, to: seam, wrapped: true });
            from = seam;
        }
        rows.push(Row { from, to, wrapped: false });
        from = to + 1;
    }
    rows
}

fn cells(s: &str, n: usize, row: &Row, parted: Parted) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let (mut col, mut border) = (0, false);
    for (i, c) in s[row.from..row.to].char_indices() {
        let (from, start) = (row.from + i, col);
        col += cell_width(c);
        if edge(c) {
            border |= !c.is_whitespace();
            continue;
        }
        let apart = |cell: &Cell| match parted {
            Parted::Never => false,
            Parted::ByBorders => border,
            Parted::ByBlanks => border || start >= cell.end + 2,
        };
        if cells.last().is_none_or(apart) {
            cells.push(Cell { row: n, from, to: from, col: start, end: start, last: false, next: None, follows: false });
        }
        if let Some(cell) = cells.last_mut() {
            (cell.to, cell.end) = (from + c.len_utf8(), col);
        }
        border = false;
    }
    if let Some(cell) = cells.last_mut() {
        cell.last = true;
    }
    cells
}

/// Finds the cell below each: the first that begins behind the cell to the left and before its own end.
fn link(cells: &mut [Cell]) {
    for n in 0..cells.len() {
        let cell = &cells[n];
        let left = n.checked_sub(1).map(|n| &cells[n]).filter(|c| c.row == cell.row).map_or(0, |c| c.end);
        let below = cells.partition_point(|c| (c.row, c.col) < (cell.row + 1, left));
        if cells.get(below).is_some_and(|c| c.row == cell.row + 1 && (cell.last || c.col < cell.end)) {
            cells[n].next = Some(below);
            cells[below].follows = true;
        }
    }
}

fn flow(s: &str, rows: &[Row], chain: &[&Cell], widest: Option<usize>) -> Flow {
    let mut flow = Flow { text: String::new(), pieces: Vec::new() };
    let wrapped = |n: usize| {
        let (a, b) = (chain[n - 1], chain[n]);
        a.last && rows[a.row].wrapped && b.from == rows[b.row].from
    };
    // A few characters alone in a row, as they end with a mark to break behind and the next piece had no place.
    let is_short = |n: usize, text: &str| {
        let below = chain.get(n + 1).map(|below| &s[below.from + gutter(s, chain[n], below)..below.to]);
        let had_no_place = |below: &&str| !had_place(chain[n - 1].end, chain[n].end, below);
        key_len(text) == text.len() && text.ends_with(['-', '.']) && below.filter(had_no_place).is_some_and(is_piece)
    };
    let mut above = "";
    for (n, cell) in chain.iter().enumerate() {
        let (mut from, mut joint) = (cell.from, Joint::Same);
        if n > 0 && !wrapped(n) {
            let last = chain[n - 1];
            from += gutter(s, last, cell);
            let text = &s[from..cell.to];
            let full = widest.is_some_and(|widest| match rows[last.row].wrapped {
                // One blank is that between two words.
                true => &s[rows[cell.row].from..cell.from] != " ",
                false => last.end + NEARLY >= widest,
            });
            // Only the last row of a secret has place for the word below it.
            let ended = n > 1 && had_place(chain[n - 2].end, last.end, text) && is_rest(above);
            joint = match setting(text) {
                true => Joint::Known,
                false if !ended && (is_piece(text) || is_short(n, text) || full && last.last && key_len(text) > 0) => Joint::Word,
                false if last.last => Joint::Value,
                false => Joint::Known,
            };
        }
        above = &s[from..cell.to];
        flow.pieces.push(Piece { at: flow.text.len(), from, end: cell.end, joint });
        // The blanks at the end of a wrapped row are those between two words.
        let to = if n + 1 < chain.len() && wrapped(n + 1) { rows[cell.row].to } else { cell.to };
        flow.text.push_str(&s[from..to]);
    }
    flow
}

/// Whether a row that ends at the column `end` had place for a blank and the first word of `text`, by the end of the row `above`
/// it. Programs may break a long word behind a hyphen or a dot, and then leave more of the row empty than others do.
fn had_place(above: usize, end: usize, text: &str) -> bool {
    let word: usize = text.chars().take_while(|c| !c.is_whitespace()).map(cell_width).sum();
    end + NEARLY < above && end + word < above
}

/// The bytes `cell` begins with that are not its text: the number of the line, when the cell `above` has one too, and the marker of
/// a diff or a quote.
fn gutter(s: &str, above: &Cell, cell: &Cell) -> usize {
    let number = |c: &Cell| {
        let text = &s[c.from..c.to];
        let len = text.bytes().take_while(u8::is_ascii_digit).count();
        (1..=6).contains(&len).then_some(len).filter(|&len| text[len..].starts_with(edge))
    };
    let text = &s[cell.from..cell.to];
    let mut rest = text;
    if let (Some(a), Some(b)) = (number(above), number(cell)) {
        if above.col + a == cell.col + b {
            rest = text[b..].trim_start_matches(edge);
        }
    }
    if let Some(marked) = rest.strip_prefix(['+', '-', '>']).filter(|r| r.starts_with(char::is_whitespace)) {
        rest = marked.trim_start_matches(edge);
    }
    text.len() - rest.len()
}

/// A blank, or a piece of the border that a program draws around text.
pub fn edge(c: char) -> bool {
    c.is_whitespace() || matches!(c, '|' | '\u{2500}'..='\u{259f}')
}

pub fn key_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || b"_.+/=-".contains(&c)
}

/// How many characters that can be in a key `s` begins with.
fn key_len(s: &str) -> usize {
    s.bytes().take_while(|&c| key_char(c)).count()
}

/// Whether `text` begins with a word that looks like a piece of a secret, perhaps in quotes.
fn is_piece(text: &str) -> bool {
    let text = text.trim_start_matches(quote);
    let (word, behind) = text.split_at(key_len(text));
    let has = |f: fn(&u8) -> bool| word.as_bytes().iter().any(f);
    let mixed = has(u8::is_ascii_digit) || has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase);
    word.len() >= MIN_PIECE && mixed && !behind.starts_with(':')
}

/// Whether `text`, all there is in a row, can only be in a secret that began before it.
fn is_rest(text: &str) -> bool {
    key_len(text) == text.len() && !setting(text) && !SECRET_PREFIXES.iter().any(|p| text.contains(p))
}

/// Whether `text` begins with a name, `=` and a value. A `=` with no value behind it ends many a secret.
fn setting(text: &str) -> bool {
    let Some((name, value)) = text.split_once('=') else { return false };
    let value = value.trim_start_matches(quote);
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key_len(name) == name.len()
        && value.starts_with(|c: char| c.is_alphanumeric() || "/~.$<*-".contains(c))
}
