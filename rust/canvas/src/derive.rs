//! The derivation's second half (canvas spec §9, A11): where the lanes and cards of each
//! container go, and the scene that holds them. On a time axis a card's place along the axis
//! depends only on its own time and the container's axis range; its sub-row across is first-fit
//! among the cards of its cell in arrival order `(seq, id)`, so a record that arrives later never
//! moves the ones before it, even when its `at` is earlier. On an order axis a card's place is
//! its rank, so a late record moves the cards after it down one place each and nothing else.
//! Containers stay exactly where the source has them.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::bundle::Bundle;
use crate::doc::{frame_of, Canvas, Edge, Filter, Frame, Node, Rec, Source};
use crate::select::{lane_of, lanes, select, Lane, Pick, Selected, When};
use crate::template::{canon, drawable, path_value, resolve, tone_of, Axis, Scale, Template, ToneWord};

pub mod ring;

/// What a scene is derived from.
pub struct Input<'a> {
    pub bundle: &'a Bundle,
    pub records: &'a [Rec],
    /// The project's id; empty when the repo is bound to none, and then there are no cards.
    pub scope: &'a str,
    pub now: u64,
    /// The moment to show the records as of (`--at`).
    pub at: Option<u64>,
}

/// Something the derivation could not draw: a container's template or text diagram, or a node
/// that does not belong in a source. `node` is none when the source itself could not be read.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub node: Option<String>,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Derived {
    pub scene: Canvas,
    pub problems: Vec<Problem>,
}

pub(crate) const PAD: i64 = 20;
pub(crate) const LABEL: i64 = 40;
const HEAD_H: i64 = 32;
const HEAD_W: i64 = 140;
pub(crate) const GAP: i64 = 12;
const CARD_W: i64 = 200;
pub(crate) const CARD_H: i64 = 56;
const BAR_MIN: i64 = 40;
const MORE_W: i64 = 80;
const MORE_H: i64 = 28;
const DAY: i64 = 86_400;

const LATER: &str = "这种图第 3 段才支持";

/// The scene of a bundle and the records (A15–A17): the source's nodes in their order, each
/// container followed by what is drawn in it, then the source's edges and the derived ones.
pub fn derive(input: &Input) -> Derived {
    let at = input.at.unwrap_or(input.now);
    let seq = input.records.iter().filter_map(|r| r.get("seq").and_then(Value::as_u64)).max().unwrap_or(0);
    let mut rest = Map::new();
    rest.insert("rapp".into(), json!({"v": 1, "kind": "scene", "from": input.bundle.source.path, "at": at, "seq": seq}));
    let mut scene = Canvas { nodes: Vec::new(), edges: Vec::new(), rest };
    let source = match Canvas::parse(&input.bundle.source.text) {
        Ok(c) => c,
        Err(why) => return Derived { scene, problems: vec![Problem { node: None, why }] },
    };
    let mut problems = Vec::new();
    let mut edges = Vec::new();
    for node in &source.nodes {
        if let Some(role @ ("lane" | "card" | "diagram")) = node.role() {
            let why = format!("源文件里不该有推导出来的节点（{role}），推导时丢掉了");
            problems.push(Problem { node: Some(node.id.clone()), why });
            continue;
        }
        let drawn = match frame_of(node) {
            Ok(None) => {
                scene.nodes.push(node.clone());
                continue;
            }
            Err(why) => Drawn { error: Some(why), ..Drawn::default() },
            Ok(Some(frame)) => match &frame.source {
                Source::File(path) => diagram(&frame, path, input.bundle),
                Source::Gather(filter) => cards(&frame, filter, input),
            },
        };
        let mut data = drawn.data;
        if let Some(why) = &drawn.error {
            data.insert("error".into(), json!(why));
            problems.push(Problem { node: Some(node.id.clone()), why: why.clone() });
        }
        let mut container = with_data(node, data);
        if let Some(p) = drawn.frame {
            (container.x, container.y, container.width, container.height) = (p.x, p.y, p.w, p.h);
        }
        scene.nodes.push(container);
        scene.nodes.extend(drawn.nodes);
        edges.extend(drawn.edges);
    }
    scene.edges = source.edges;
    scene.edges.extend(edges);
    Derived { scene, problems }
}

/// What one container adds: keys for its `rapp.data`, its nodes and edges, or why it has none.
#[derive(Default)]
struct Drawn {
    data: Map<String, Value>,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    error: Option<String>,
    /// The container's new box when what is drawn in it does not fit in the one the source gives it (a round table of
    /// more rings): it grows round its own middle.
    frame: Option<Place>,
}

/// The container as the source has it, its `rapp.data` with the derived keys added.
fn with_data(node: &Node, data: Map<String, Value>) -> Node {
    let mut node = node.clone();
    if data.is_empty() {
        return node;
    }
    if let Some(Value::Object(ext)) = node.rest.get_mut("rapp") {
        let slot = ext.entry("data").or_insert_with(|| json!({}));
        if !slot.is_object() {
            *slot = json!({});
        }
        if let Value::Object(m) = slot {
            m.extend(data);
        }
    }
    node
}

/// The inner box: left, top, right, bottom.
fn inner(f: &Frame) -> (i64, i64, i64, i64) {
    (f.x + PAD, f.y + LABEL, f.x + f.width - PAD, f.y + f.height - PAD)
}

fn text_node(id: String, place: Place, text: String, color: Option<&str>, ext: Value) -> Node {
    let mut rest = Map::new();
    rest.insert("text".into(), Value::String(text));
    if let Some(c) = color {
        rest.insert("color".into(), json!(c));
    }
    rest.insert("rapp".into(), ext);
    Node { id, kind: "text".into(), x: place.x, y: place.y, width: place.w, height: place.h, rest }
}

/// A container whose source is a text diagram (A5, A10): one node filling the inner box.
fn diagram(f: &Frame, path: &str, b: &Bundle) -> Drawn {
    let Some(Some(source)) = b.files.get(path) else {
        return Drawn { error: Some(format!("找不到 {path}")), ..Drawn::default() };
    };
    let (l, t, r, bottom) = inner(f);
    let mut data = json!({"format": "mermaid", "path": path, "source": source});
    if let Some(m) = b.modified.get(path) {
        data["modified"] = json!(m);
    }
    let place = Place { x: l, y: t, w: (r - l).max(0), h: (bottom - t).max(0) };
    let text = format!("```mermaid\n{source}\n```");
    let ext = json!({"v": 1, "role": "diagram", "frame": f.id, "data": data});
    Drawn { nodes: vec![text_node(format!("{}/d", f.id), place, text, None, ext)], ..Drawn::default() }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

/// One stretch of an axis: `[lo, hi)`.
#[derive(Clone, Copy)]
struct Span {
    lo: i64,
    hi: i64,
}

impl Span {
    fn len(self) -> i64 {
        self.hi - self.lo
    }
}

/// A time axis's range: from `t0` to `t1`, both on the scale's boundaries.
#[derive(Clone, Copy)]
struct Range {
    t0: i64,
    t1: i64,
    scale: Scale,
}

impl Range {
    /// Where a moment falls on a stretch of the axis.
    fn pos(self, t: i64, s: Span) -> i64 {
        let t = t.clamp(self.t0, self.t1);
        s.lo + ((t - self.t0) as i128 * s.len() as i128 / (self.t1 - self.t0) as i128) as i64
    }

    fn data(self) -> Value {
        let scale = match self.scale {
            Scale::Day => "day",
            Scale::Week => "week",
            Scale::Month => "month",
            _ => "quarter",
        };
        json!({"axis": "time", "from": self.t0, "to": self.t1, "scale": scale})
    }
}

/// The axis a card is laid along; the other one only picks its lane or cell.
enum Main<'t> {
    Time(TimeAxis<'t>),
    Rank { across: bool, field: &'t str },
}

/// A time axis cards are laid along: across (x) or down (y).
#[derive(Clone, Copy)]
struct TimeAxis<'t> {
    across: bool,
    field: &'t str,
    until: Option<&'t str>,
    range: Range,
}

impl TimeAxis<'_> {
    /// A card's length along the axis, and its thickness across it.
    fn sizes(self) -> (i64, i64) {
        if self.across {
            (CARD_W, CARD_H)
        } else {
            (CARD_H, CARD_W)
        }
    }

    /// Where a card starts along the axis and how long it is (A11, as ruled in review): a card's
    /// time maps onto `[lo, hi - length]`, so the latest time lands flush with the edge and
    /// recent cards do not all clamp onto one spot. A bar runs from its time to its `until`, at
    /// least `BAR_MIN` long and never past `hi`.
    fn stretch(self, rec: &Rec, along: Span) -> (i64, i64) {
        let t = time_of(rec, self.field);
        let size = self.sizes().0;
        match until_of(rec, self.until).filter(|u| *u > t) {
            Some(u) => {
                let start = self.range.pos(t, along);
                let len = BAR_MIN.max(self.range.pos(u, along) - start);
                let a = start.min(along.hi - len).max(along.lo);
                (a, len.min(along.hi - a))
            }
            None => (self.range.pos(t, Span { lo: along.lo, hi: (along.hi - size).max(along.lo) }), size),
        }
    }
}

fn at(r: &Rec) -> u64 {
    r.get("at").and_then(Value::as_u64).unwrap_or(0)
}

fn seq(r: &Rec) -> u64 {
    r.get("seq").and_then(Value::as_u64).unwrap_or(0)
}

fn id(r: &Rec) -> &str {
    r.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// The moment a record has on a time axis: its field, else its `at`.
fn time_of(r: &Rec, field: &str) -> i64 {
    path_value(r, field).and_then(Value::as_u64).unwrap_or_else(|| at(r)) as i64
}

fn until_of(r: &Rec, field: Option<&str>) -> Option<i64> {
    field.and_then(|f| path_value(r, f)).and_then(Value::as_u64).map(|u| u as i64)
}

/// A field as card text: a string as it is, anything else canonical; none when missing or null.
fn shown(r: &Rec, path: Option<&str>) -> Option<String> {
    let v = path_value(r, path?).filter(|v| !v.is_null())?;
    Some(v.as_str().map_or_else(|| canon(v), String::from))
}

/// A container drawn from records: lanes, cards, `+N` and the edges among the cards.
fn cards(f: &Frame, filter: &Filter, input: &Input) -> Drawn {
    let b = input.bundle;
    let t = match resolve(&f.template, &b.templates, &b.unreadable, &f.params) {
        Ok(t) => t,
        // The whole text, so a fault of the params says so (「这个容器的 params：…」).
        Err(e) => return Drawn { error: Some(e.to_string()), ..Drawn::default() },
    };
    if !drawable(&t) {
        return Drawn { error: Some(LATER.into()), ..Drawn::default() };
    }
    let when = When { now: input.now, at: input.at };
    let sel = if input.scope.is_empty() {
        Selected { cards: Vec::new(), links: Vec::new() }
    } else {
        select(f, filter, &t, input.records, input.scope, &when)
    };
    let all = &sel.cards;
    let asof = input.at.unwrap_or(input.now) as i64;

    let mut data = Map::new();
    data.insert("count".into(), json!(all.len()));
    if let Some(latest) = all.iter().map(|p| at(p.rec)).max() {
        data.insert("latest".into(), json!(latest));
    }
    if t.structure == "ring" {
        return ring::draw(f, &t, all, &sel.links, data);
    }
    let range_of = |axis: &Axis| match axis {
        Axis::Time { field, until, scale } => Some(range(field, until.as_deref(), *scale, all, filter, asof)),
        _ => None,
    };
    let (xr, yr) = (range_of(&t.x), range_of(&t.y));
    for (k, r) in [("x", xr), ("y", yr)] {
        if let Some(r) = r {
            data.insert(k.into(), r.data());
        }
    }

    // Lanes come from every card, folded or not. A category value only the new records have goes
    // after the lanes there are, unless its first record is earlier than theirs (A12): that is
    // the one way a new card moves the others.
    let (xl, yl) = (lanes(&t.x, all), lanes(&t.y, all));
    let (l, top, r, bottom) = inner(f);
    let x_cat = matches!(t.x, Axis::Category { .. });
    let y_cat = matches!(t.y, Axis::Category { .. });
    let top2 = if x_cat { top + HEAD_H + GAP } else { top };
    let left2 = if y_cat { l + HEAD_W + GAP } else { l };
    let col_w = ((r - left2) / xl.len().max(1) as i64).max(1);
    let row_h = ((bottom - top2) / yl.len().max(1) as i64).max(1);
    let col = |i: usize| Span { lo: left2 + i as i64 * col_w, hi: left2 + (i as i64 + 1) * col_w };
    let row = |j: usize| Span { lo: top2 + j as i64 * row_h, hi: top2 + (j as i64 + 1) * row_h };

    // `limits.per` is for the lanes across when they are categories, else for the rows.
    let limit = |lane: &Lane, across: bool| (across == x_cat).then(|| t.limits.per.get(&lane.id_part).copied()).flatten();
    let mut nodes = Vec::new();
    for (i, lane) in xl.iter().enumerate() {
        let place = Place { x: col(i).lo, y: top, w: col_w, h: HEAD_H };
        nodes.push(lane_node(f, "x", lane, limit(lane, true), place));
    }
    for (j, lane) in yl.iter().enumerate() {
        let place = Place { x: l, y: row(j).lo, w: HEAD_W, h: row_h };
        nodes.push(lane_node(f, "y", lane, limit(lane, false), place));
    }

    // Which lane or cell each card is in.
    let index = |ls: &[Lane], axis: &Axis, rec: &Rec| {
        let part = lane_of(axis, rec);
        ls.iter().position(|l| l.id_part == part).unwrap_or(0)
    };
    let cells: Vec<(usize, usize)> = all.iter().map(|p| (index(&xl, &t.x, p.rec), index(&yl, &t.y, p.rec))).collect();

    let main = match (&t.x, &t.y, xr, yr) {
        (Axis::Time { field, until, .. }, _, Some(range), _) => {
            Main::Time(TimeAxis { across: true, field, until: until.as_deref(), range })
        }
        (_, Axis::Time { field, until, .. }, _, Some(range)) => {
            Main::Time(TimeAxis { across: false, field, until: until.as_deref(), range })
        }
        (_, Axis::Order { field }, ..) => Main::Rank { across: false, field },
        (Axis::Order { field }, ..) => Main::Rank { across: true, field },
        // Two categories, or none: down by `at`.
        _ => Main::Rank { across: false, field: "at" },
    };
    // A card's slot: its rank on an order axis, its sub-row across a time axis.
    let slots = match &main {
        Main::Rank { field, .. } => ranks(all, &cells, field),
        Main::Time(axis) => sub_rows(*axis, all, &cells, &|(i, j)| (col(i), row(j))),
    };

    // The newest `limits.cards` are shown; the rest fold into one 「+N」 (A10). Slots were
    // taken over all of them, so folding moves nothing.
    let hidden = all.len().saturating_sub(t.limits.cards);
    for (k, p) in all.iter().enumerate().skip(hidden) {
        let (i, j) = cells[k];
        let place = place(&main, p, slots[k], col(i), row(j));
        // The card's lanes by value, so an export need not guess them from where it sits: a full
        // cell's cards run past its bottom.
        let mut lane = Map::new();
        for (axis, cat, ls, n) in [("x", x_cat, &xl, i), ("y", y_cat, &yl, j)] {
            if let Some(l) = ls.get(n).filter(|_| cat) {
                lane.insert(axis.into(), head_value(l));
            }
        }
        nodes.push(card_node(f, &t, p, lane, place));
    }
    if hidden > 0 {
        let place = Place { x: f.x + f.width - PAD - MORE_W, y: f.y + 6, w: MORE_W, h: MORE_H };
        let text = format!("+{hidden}");
        let ext = json!({"v": 1, "role": "card", "frame": f.id, "record": "", "data": {"title": text, "more": hidden}});
        nodes.push(text_node(format!("{}/more", f.id), place, text, None, ext));
    }

    let edges = match &t.edges {
        Some(rule) => links(f, rule.label.as_deref(), &all[hidden..], &sel.links),
        // Only a template with `edges` draws them (A7).
        None => Vec::new(),
    };
    Drawn { data, nodes, edges, error: None, frame: None }
}

/// A time axis's range (A11, A24), over all the cards, folded or not.
fn range(field: &str, until: Option<&str>, scale: Scale, cards: &[Pick], filter: &Filter, asof: i64) -> Range {
    let earliest = cards.iter().map(|p| time_of(p.rec, field)).min();
    let latest = cards.iter().map(|p| time_of(p.rec, field).max(until_of(p.rec, until).unwrap_or(i64::MIN))).max();
    let last = filter.last.map(|l| asof - l as i64);
    let start = filter.from.map(|f| f as i64).or(last).or(earliest).unwrap_or(asof);
    // With a window the axis follows the time; without one it ends at the latest card, so the
    // places do not change from one day to the next while the data does not.
    let end = filter.to.map(|t| t as i64).or(last.map(|_| asof)).or(latest).unwrap_or(start);
    let scale = if scale == Scale::Auto { auto_scale(end - start) } else { scale };
    Range { t0: floor_to(start, scale), t1: ceil_to(end.max(start + 1), scale), scale }
}

fn auto_scale(span: i64) -> Scale {
    match span {
        s if s <= 14 * DAY => Scale::Day,
        s if s <= 120 * DAY => Scale::Week,
        s if s <= 730 * DAY => Scale::Month,
        _ => Scale::Quarter,
    }
}

/// Each card's rank in its cell by `(field, at, id)`. Numbers compare as numbers and come
/// first; any other value by its canonical string (a missing one is `""`).
fn ranks(cards: &[Pick], cells: &[(usize, usize)], field: &str) -> Vec<i64> {
    let mut by_cell: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (k, cell) in cells.iter().enumerate() {
        by_cell.entry(*cell).or_default().push(k);
    }
    let key = |r: &Rec| path_value(r, field).filter(|v| !v.is_null()).cloned();
    let mut out = vec![0; cards.len()];
    for mut ks in by_cell.into_values() {
        ks.sort_by(|&a, &b| {
            let (ra, rb) = (cards[a].rec, cards[b].rec);
            order(key(ra).as_ref(), key(rb).as_ref()).then_with(|| (at(ra), id(ra)).cmp(&(at(rb), id(rb))))
        });
        for (r, k) in ks.into_iter().enumerate() {
            out[k] = r as i64;
        }
    }
    out
}

fn order(a: Option<&Value>, b: Option<&Value>) -> Ordering {
    let num = |v: Option<&Value>| v.and_then(Value::as_f64);
    let text = |v: Option<&Value>| v.map(canon).unwrap_or_default();
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => text(a).cmp(&text(b)),
    }
}

/// Each card's sub-row across a time axis (A11, as ruled in review). Within one cell, the cards
/// are taken in arrival order `(seq, id)`; each takes the lowest of the cell's `k` sub-rows
/// where no card placed before it overlaps it along the axis, or, when every sub-row does, the
/// one with the fewest overlapping cards (the lower on a tie). The same records give the same
/// rows, and a record that arrives later is placed after the others, so it never moves them.
fn sub_rows(axis: TimeAxis, cards: &[Pick], cells: &[(usize, usize)], spans: &dyn Fn((usize, usize)) -> (Span, Span)) -> Vec<i64> {
    let mut by_cell: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (k, cell) in cells.iter().enumerate() {
        by_cell.entry(*cell).or_default().push(k);
    }
    let thick = axis.sizes().1;
    let mut out = vec![0; cards.len()];
    for (cell, mut ks) in by_cell {
        let (xs, ys) = spans(cell);
        let (along, other) = if axis.across { (xs, ys) } else { (ys, xs) };
        let n = ((other.len() + GAP) / (thick + GAP)).max(1) as usize;
        ks.sort_by(|&a, &b| (seq(cards[a].rec), id(cards[a].rec)).cmp(&(seq(cards[b].rec), id(cards[b].rec))));
        let mut rows: Vec<Vec<(i64, i64)>> = vec![Vec::new(); n];
        for k in ks {
            let (a, len) = axis.stretch(cards[k].rec, along);
            let hits = |row: &Vec<(i64, i64)>| row.iter().filter(|(b, l)| a < b + l && *b < a + len).count();
            let r = rows.iter().position(|row| hits(row) == 0).unwrap_or_else(|| {
                (0..n).min_by_key(|&r| (hits(&rows[r]), r)).expect("at least one sub-row")
            });
            rows[r].push((a, len));
            out[k] = r as i64;
        }
    }
    out
}

/// Where one card goes in its cell (A11): `slot` is its sub-row across a time axis, its rank
/// along an order axis.
fn place(main: &Main, p: &Pick, slot: i64, xs: Span, ys: Span) -> Place {
    match *main {
        Main::Time(axis) => {
            let (along, other) = if axis.across { (xs, ys) } else { (ys, xs) };
            let (a, len) = axis.stretch(p.rec, along);
            let b = other.lo + slot * (axis.sizes().1 + GAP);
            if axis.across {
                Place { x: a, y: b, w: len, h: CARD_H }
            } else {
                Place { x: b, y: a, w: CARD_W, h: len }
            }
        }
        Main::Rank { across: false, .. } => {
            let w = CARD_W.min(xs.len());
            Place { x: xs.lo + ((xs.len() - w) / 2).max(0), y: ys.lo + slot * (CARD_H + GAP), w, h: CARD_H }
        }
        Main::Rank { across: true, .. } => {
            let h = CARD_H.min(ys.len());
            Place { x: xs.lo + slot * (CARD_W + GAP), y: ys.lo + ((ys.len() - h) / 2).max(0), w: CARD_W, h }
        }
    }
}

fn lane_node(f: &Frame, axis: &str, lane: &Lane, limit: Option<u64>, place: Place) -> Node {
    let mut text = format!("{} {}", lane.label, lane.count);
    let mut data = json!({"label": lane.label, "count": lane.count});
    if let Some(n) = limit {
        text.push_str(&format!(" / {n}"));
        data["limit"] = json!(n);
    }
    let mut ext = json!({"v": 1, "role": "lane", "frame": f.id, "axis": axis, "value": head_value(lane), "data": data});
    let over = limit.is_some_and(|n| lane.count as u64 > n);
    if over {
        ext["style"] = json!({"tone": "bad"});
    }
    text_node(format!("{}/{axis}/{}", f.id, lane.id_part), place, text, over.then_some("1"), ext)
}

/// A lane head's `rapp.value`, and a card's `data.lane` value for it: the schema takes a string or
/// a number.
fn head_value(lane: &Lane) -> Value {
    match &lane.value {
        v @ (Value::String(_) | Value::Number(_)) => v.clone(),
        v => Value::String(canon(v)),
    }
}

/// Markdown's own characters in a title, escaped.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn card_node(f: &Frame, t: &Template, p: &Pick, lane: Map<String, Value>, place: Place) -> Node {
    let r = p.rec;
    let c = &t.card;
    let title = shown(r, Some(&c.title)).unwrap_or_default();
    let (sub, badge, unit) = (shown(r, c.sub.as_deref()), shown(r, c.badge.as_deref()), shown(r, c.unit.as_deref()));
    let value = c.value.as_deref().and_then(|v| path_value(r, v)).filter(|v| !v.is_null());

    let amount: Vec<String> = value.map(canon).into_iter().chain(unit.clone()).collect();
    let amount = (!amount.is_empty()).then(|| amount.join(" "));
    let second: Vec<String> = amount.into_iter().chain(sub.clone()).chain(badge.clone()).collect();
    let mut text = format!("**{}**", escape(&title));
    if !second.is_empty() {
        text.push('\n');
        text.push_str(&second.join(" · "));
    }

    let mut data = Map::new();
    data.insert("title".into(), json!(title));
    for (k, v) in [("sub", sub), ("badge", badge)] {
        if let Some(v) = v {
            data.insert(k.into(), json!(v));
        }
    }
    if let Some(v) = value {
        data.insert("value".into(), v.clone());
    }
    if let Some(u) = unit {
        data.insert("unit".into(), json!(u));
    }
    data.insert("at".into(), json!(at(r)));
    let until = [&t.x, &t.y].into_iter().find_map(|a| match a {
        Axis::Time { field, until: Some(u), .. } => until_of(r, Some(u)).filter(|u| *u > time_of(r, field)),
        _ => None,
    });
    if let Some(u) = until {
        data.insert("until".into(), json!(u));
    }
    if !lane.is_empty() {
        data.insert("lane".into(), Value::Object(lane));
    }

    let tone = t.tone.as_ref().and_then(|tn| tone_of(tn, r));
    let (word, color) = match tone {
        Some(ToneWord::Ok) => (Some("ok"), Some("4")),
        Some(ToneWord::Warn) => (Some("warn"), Some("3")),
        Some(ToneWord::Bad) => (Some("bad"), Some("1")),
        Some(ToneWord::Idle) => (Some("idle"), None),
        None => (None, None),
    };
    let mut style = Map::new();
    if let Some(w) = word {
        style.insert("tone".into(), json!(w));
    }
    if r.get("layer").and_then(Value::as_str) == Some("personal") {
        style.insert("personal".into(), json!(true));
    }

    let mut ext = json!({"v": 1, "role": "card", "frame": f.id, "record": id(r)});
    if let Some(k) = p.key {
        ext["key"] = json!(k);
    }
    ext["data"] = Value::Object(data);
    if !style.is_empty() {
        ext["style"] = Value::Object(style);
    }
    if let Some(rf) = r.get("ref") {
        ext["ref"] = rf.clone();
    }
    text_node(p.node.clone(), place, text, color, ext)
}

/// The edges among the shown cards (A7): a relation whose two keys are both cards here, the
/// latest card of a key when there are several.
fn links(f: &Frame, label: Option<&str>, shown: &[Pick], rels: &[&Rec]) -> Vec<Edge> {
    let card = |key: Option<&str>| key.and_then(|k| shown.iter().rev().find(|p| p.key == Some(k)));
    let mut out = Vec::new();
    for l in rels {
        let link = l.get("link");
        let end = |k: &str| link.and_then(|m| m.get(k)).and_then(Value::as_str);
        let (Some(from), Some(to)) = (card(end("from")), card(end("to"))) else { continue };
        let rel = end("rel").unwrap_or_default();
        let text = l.get("text").and_then(Value::as_str).filter(|_| label == Some("text"));
        let mut rest = Map::new();
        rest.insert("fromSide".into(), json!("right"));
        rest.insert("toSide".into(), json!("left"));
        rest.insert("toEnd".into(), json!("arrow"));
        rest.insert("label".into(), json!(text.unwrap_or(rel)));
        rest.insert("rapp".into(), json!({"v": 1, "role": "link", "record": id(l), "rel": rel}));
        out.push(Edge { id: format!("{}/l/{}", f.id, id(l)), from_node: from.node.clone(), to_node: to.node.clone(), rest });
    }
    out
}

/// A moment rounded down to the start of its day, week (from Monday), month or quarter, in UTC
/// (A24).
fn floor_to(t: i64, scale: Scale) -> i64 {
    match scale {
        Scale::Day => t - t.rem_euclid(DAY),
        // 1970-01-05, four days after the epoch, was a Monday.
        Scale::Week => t - (t - 4 * DAY).rem_euclid(7 * DAY),
        Scale::Month | Scale::Quarter | Scale::Auto => {
            let (y, m, _) = civil(t.div_euclid(DAY));
            let m = if scale == Scale::Month { m } else { (m - 1) / 3 * 3 + 1 };
            days_from_civil(y, m, 1) * DAY
        }
    }
}

/// A moment rounded up to the start of the next day, week, month or quarter, unless it is one.
fn ceil_to(t: i64, scale: Scale) -> i64 {
    let f = floor_to(t, scale);
    if f == t {
        return t;
    }
    match scale {
        Scale::Day => f + DAY,
        Scale::Week => f + 7 * DAY,
        Scale::Month | Scale::Quarter | Scale::Auto => {
            let (y, m, _) = civil(f.div_euclid(DAY));
            let m = m + if scale == Scale::Month { 1 } else { 3 };
            let (y, m) = if m > 12 { (y + 1, m - 12) } else { (y, m) };
            days_from_civil(y, m, 1) * DAY
        }
    }
}

/// The date of a day number (days since 1970-01-01): Howard Hinnant's `civil_from_days`.
pub(crate) fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The day number of a date: Howard Hinnant's `days_from_civil`.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::SourceFile;
    use std::collections::BTreeMap;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const RECORDS: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
    const NOW: u64 = 1_797_164_000;

    /// The example records, with seq 1–9 by line.
    fn records() -> Vec<Rec> {
        RECORDS
            .lines()
            .enumerate()
            .map(|(i, l)| {
                let mut r: Rec = serde_json::from_str(l).unwrap();
                r.insert("seq".into(), json!(i + 1));
                r
            })
            .collect()
    }

    fn rec(v: Value) -> Rec {
        v.as_object().cloned().unwrap()
    }

    fn bundle(source: &str) -> Bundle {
        Bundle {
            source: SourceFile { path: "canvas/progress.canvas".into(), text: source.into() },
            templates: BTreeMap::new(),
            files: BTreeMap::new(),
            modified: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        }
    }

    /// The example source with more nodes after its own.
    fn source_with(extra: Vec<Value>) -> String {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"].as_array_mut().unwrap().extend(extra);
        doc.to_string()
    }

    fn frame(id: &str, template: &str, source: Value) -> Value {
        json!({"id": id, "type": "group", "x": 0, "y": 800, "width": 960, "height": 320, "label": id,
               "rapp": {"v": 1, "role": "frame", "template": template, "source": source}})
    }

    fn run_at(b: &Bundle, rs: &[Rec], at: Option<u64>) -> Derived {
        derive(&Input { bundle: b, records: rs, scope: "rapp", now: NOW, at })
    }

    fn run(b: &Bundle, rs: &[Rec]) -> Derived {
        run_at(b, rs, None)
    }

    fn node<'a>(d: &'a Derived, id: &str) -> &'a Node {
        d.scene.node(id).unwrap_or_else(|| panic!("no node {id}: {:?}", ids(d)))
    }

    fn ids(d: &Derived) -> Vec<String> {
        d.scene.nodes.iter().map(|n| n.id.clone()).collect()
    }

    fn xywh(n: &Node) -> (i64, i64, i64, i64) {
        (n.x, n.y, n.width, n.height)
    }

    fn ext(n: &Node) -> &Map<String, Value> {
        n.ext().unwrap_or_else(|| panic!("{} has no rapp", n.id))
    }

    fn cards_of<'a>(d: &'a Derived, frame: &str) -> Vec<&'a Node> {
        d.scene.nodes.iter().filter(|n| n.role() == Some("card") && ext(n)["frame"] == frame && !n.id.ends_with("/more")).collect()
    }

    fn children(d: &Derived, frame: &str) -> usize {
        d.scene.nodes.iter().filter(|n| n.ext().and_then(|e| e.get("frame")).and_then(Value::as_str) == Some(frame)).count()
    }

    fn item(id: &str, at: u64, key: &str, state: &str) -> Rec {
        rec(json!({"v": 1, "id": id, "at": at, "scope": "rapp", "layer": "project", "kind": "item", "src": "issues",
                   "title": id, "key": key, "state": state}))
    }

    fn delivery(id: &str, at: u64, name: &str) -> Rec {
        rec(json!({"v": 1, "id": id, "at": at, "scope": "rapp", "layer": "project", "kind": "delivery",
                   "title": id, "state": "done", "by": {"name": name}}))
    }

    #[test]
    fn same_input_same_scene() {
        let b = bundle(SOURCE);
        let rs = records();
        let mut back = rs.clone();
        back.reverse();
        assert_eq!(run(&b, &rs).scene.to_value(), run(&b, &back).scene.to_value());
    }

    #[test]
    fn frames_never_move() {
        let b = bundle(SOURCE);
        let src = Canvas::parse(SOURCE).unwrap();
        let mut many = records();
        for i in 0..291u64 {
            many.push(delivery(&format!("d-{i}"), NOW - 1_000 * i, if i % 2 == 0 { "甲" } else { "乙" }));
        }
        assert_eq!(many.len(), 300);
        for rs in [vec![], records(), many] {
            let d = run(&b, &rs);
            for id in ["c1", "c2", "t1"] {
                assert_eq!(xywh(node(&d, id)), xywh(src.node(id).unwrap()), "{id} with {} records", rs.len());
            }
        }
    }

    #[test]
    fn new_record_appends_without_moving() {
        let b = bundle(SOURCE);
        let before = run(&b, &records());
        let mut rs = records();
        rs.push(item("n-1797163900-01", 1_797_163_900, "item:new", "todo"));
        let after = run(&b, &rs);
        for id in ["c2/k/item:RAPP-261213-02", "c2/k/item:RAPP-261213-01"] {
            assert_eq!((node(&before, id).x, node(&before, id).y), (node(&after, id).x, node(&after, id).y), "{id}");
        }
        let old = node(&after, "c2/k/item:RAPP-261213-02");
        let new = node(&after, "c2/k/item:new");
        let todo = node(&after, "c2/x/todo");
        assert!(new.x >= todo.x && new.x + new.width <= todo.x + todo.width);
        assert_eq!(new.x, old.x);
        assert!(new.y > old.y);
    }

    #[test]
    fn late_record_moves_nothing_on_time_axis() {
        let b = bundle(SOURCE);
        let before = run(&b, &records());
        let mut rs = records();
        rs.push(delivery("late-1797151000-01", 1_797_151_000, "Mac 上的 Host"));
        let after = run(&b, &rs);
        assert_eq!(cards_of(&after, "c1").len(), 4);
        for n in cards_of(&before, "c1") {
            assert_eq!(xywh(n), xywh(node(&after, &n.id)), "{}", n.id);
        }
    }

    #[test]
    fn late_record_keeps_order_on_order_axis() {
        let b = bundle(SOURCE);
        let before = run(&b, &records());
        let mut rs = records();
        rs.push(item("e-1797160050-01", 1_797_160_050, "item:early", "todo"));
        let after = run(&b, &rs);
        let id = "c2/k/item:RAPP-261213-02";
        let (was, now) = (node(&before, id), node(&after, id));
        let new = node(&after, "c2/k/item:early");
        assert!(new.y < now.y);
        assert_eq!(now.y - was.y, CARD_H + GAP);
        assert_eq!(now.y - was.y, 68);
        assert_eq!(now.x, was.x);
        // The other lane does not move.
        let id = "c2/k/item:RAPP-261213-01";
        assert_eq!(xywh(node(&before, id)), xywh(node(&after, id)));
    }

    #[test]
    fn two_hundred_and_one_cards_fold_one() {
        let rs: Vec<Rec> = (0..201u64).map(|i| delivery(&format!("d-{i:03}"), NOW - 201 * 1_000 + i * 1_000, "你")).collect();
        let d = run(&bundle(SOURCE), &rs);
        let shown = cards_of(&d, "c1");
        assert_eq!(shown.len(), 200);
        assert!(d.scene.node("c1/r/d-000").is_none(), "the earliest is folded");
        let more = node(&d, "c1/more");
        assert_eq!(more.rest["text"], "+1");
        assert_eq!(ext(more)["data"], json!({"title": "+1", "more": 1}));
        assert_eq!(ext(more)["role"], "card");
        assert_eq!(ext(more)["record"], "");
        assert_eq!(ext(node(&d, "c1"))["data"]["count"], 201);
        let c1 = node(&d, "c1");
        assert_eq!(xywh(more), (c1.x + c1.width - PAD - 80, c1.y + 6, 80, 28));

        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"][0]["rapp"]["params"] = json!({"limits": {"cards": 1000}});
        let all = run(&bundle(&doc.to_string()), &rs);
        assert_eq!(cards_of(&all, "c1").len(), 201);
        assert!(all.scene.node("c1/more").is_none());
        for n in shown {
            assert_eq!(xywh(n), xywh(node(&all, &n.id)), "{}", n.id);
        }
    }

    #[test]
    fn per_limit_lane_turns_bad() {
        let b = bundle(SOURCE);
        let four: Vec<Rec> = (0..4u64).map(|i| item(&format!("i-{i}"), NOW - 100 + i, &format!("item:{i}"), "doing")).collect();
        let d = run(&b, &four);
        let lane = node(&d, "c2/x/doing");
        assert_eq!(lane.rest["text"], "进行中 4 / 3");
        assert_eq!(ext(lane)["style"]["tone"], "bad");
        assert_eq!(lane.rest["color"], "1");
        assert_eq!(ext(lane)["data"], json!({"label": "进行中", "count": 4, "limit": 3}));

        let d = run(&b, &four[..3]);
        let lane = node(&d, "c2/x/doing");
        assert_eq!(lane.rest["text"], "进行中 3 / 3");
        assert!(!ext(lane).contains_key("style"));
        assert!(!lane.rest.contains_key("color"));
        assert_eq!(node(&d, "c2/x/todo").rest["text"], "待办 0");
    }

    #[test]
    fn text_and_preset_colors() {
        let src = source_with(vec![
            frame("m1", "metrics", json!({"gather": {"layers": ["personal"]}})),
            frame("r1", "risk", json!({"gather": {}})),
        ]);
        let mut rs = records();
        let risk = |id: &str, state: &str| {
            rec(json!({"v": 1, "id": id, "at": NOW - 10, "scope": "rapp", "layer": "project", "kind": "risk",
                       "title": id, "key": format!("risk:{id}"), "state": state, "fields": {"prob": 2, "impact": 3}}))
        };
        rs.push(risk("calm", "mitigating"));
        rs.push(risk("loud", "open"));
        let mut missed = delivery("m-1797163000-01", 1_797_163_000, "你");
        missed.insert("state".into(), json!("missed"));
        rs.push(missed);
        let d = run(&bundle(&src), &rs);

        assert_eq!(node(&d, "c2/k/item:RAPP-261213-01").rest["text"], "**中心服务加 gather**\nMac 上的 Host · High");

        let t = node(&d, "m1/k/testrun:main");
        assert_eq!(t.rest["text"], "**主干的测试**\n97.5 %");
        assert_eq!(ext(t)["data"]["value"], json!(97.5));
        assert_eq!(ext(t)["data"]["unit"], "%");
        assert_eq!(t.rest["color"], "4");
        assert_eq!(ext(t)["style"], json!({"tone": "ok", "personal": true}));

        let calm = node(&d, "r1/k/risk:calm");
        assert_eq!(ext(calm)["style"], json!({"tone": "idle"}));
        assert!(!calm.rest.contains_key("color"));
        let loud = node(&d, "r1/k/risk:loud");
        assert_eq!((ext(loud)["style"]["tone"].clone(), loud.rest["color"].clone()), (json!("warn"), json!("3")));
        let bad = node(&d, "c1/r/m-1797163000-01");
        assert_eq!((ext(bad)["style"]["tone"].clone(), bad.rest["color"].clone()), (json!("bad"), json!("1")));
        // A card with no tone has neither style nor colour.
        let plain = node(&d, "c2/k/item:RAPP-261213-01");
        assert!(!ext(plain).contains_key("style") && !plain.rest.contains_key("color"));
        assert_eq!(ext(plain)["data"]["at"], 1_797_163_600);
    }

    #[test]
    fn markdown_is_escaped_in_text() {
        let mut rs = records();
        let mut r = delivery("x-1797163000-01", 1_797_163_000, "你");
        r.insert("title".into(), json!("a*b_[c]"));
        rs.push(r);
        let d = run(&bundle(SOURCE), &rs);
        let n = node(&d, "c1/r/x-1797163000-01");
        assert!(n.rest["text"].as_str().unwrap().starts_with(r"**a\*b\_\[c\]**"), "{}", n.rest["text"]);
        assert_eq!(ext(n)["data"]["title"], "a*b_[c]");
        assert_eq!(escape(r"\ * _ ` [ ]"), r"\\ \* \_ \` \[ \]");
    }

    #[test]
    fn diagram_frame_carries_the_source() {
        let src = source_with(vec![frame("d1", "mermaid", json!({"file": "docs/arch.mmd"}))]);
        let text = "graph TD\n  a-->b";
        let mut b = bundle(&src);
        b.files.insert("docs/arch.mmd".into(), Some(text.into()));
        b.modified.insert("docs/arch.mmd".into(), 1_765_000_000);
        let d = run(&b, &records());
        let n = node(&d, "d1/d");
        assert_eq!(n.kind, "text");
        assert_eq!(n.rest["text"], format!("```mermaid\n{text}\n```"));
        assert_eq!(ext(n)["role"], "diagram");
        assert_eq!(ext(n)["frame"], "d1");
        assert_eq!(ext(n)["data"], json!({"format": "mermaid", "path": "docs/arch.mmd", "source": text, "modified": 1_765_000_000}));
        // It fills the inner box.
        assert_eq!(xywh(n), (PAD, 800 + LABEL, 960 - 2 * PAD, 320 - LABEL - PAD));
        assert!(!ext(node(&d, "d1")).contains_key("data"));
        assert!(d.problems.is_empty(), "{:?}", d.problems);

        b.modified.clear();
        let d = run(&b, &records());
        assert!(!ext(node(&d, "d1/d"))["data"].as_object().unwrap().contains_key("modified"));

        for files in [[("docs/arch.mmd".to_string(), None)].into(), BTreeMap::new()] {
            b.files = files;
            let d = run(&b, &records());
            assert!(d.scene.node("d1/d").is_none());
            assert_eq!(ext(node(&d, "d1"))["data"]["error"], "找不到 docs/arch.mmd");
            assert_eq!(d.problems, [Problem { node: Some("d1".into()), why: "找不到 docs/arch.mmd".into() }]);
        }
    }

    #[test]
    fn frame_problems_do_not_stop_the_rest() {
        let mut bad_params = frame("e3", "board", json!({"gather": {}}));
        bad_params["rapp"]["params"] = json!({"limits": {"cards": 0}});
        let src = source_with(vec![frame("e1", "nope", json!({"gather": {}})), frame("e2", "grid", json!({"gather": {}})), bad_params]);
        let mut b = bundle(&src);
        b.templates.insert("templates/grid.yaml".into(), "id: grid\nv: 1\nlayout: { structure: matrix }\n".into());
        let d = run(&b, &records());
        for id in ["e1", "e2", "e3"] {
            assert!(ext(node(&d, id))["data"]["error"].is_string(), "{id}");
            assert_eq!(children(&d, id), 0, "{id}");
        }
        assert_eq!(ext(node(&d, "e2"))["data"]["error"], "这种图第 3 段才支持");
        assert!(ext(node(&d, "e1"))["data"]["error"].as_str().unwrap().contains("nope"));
        // The whole text of the template's fault, so the params are named.
        assert!(ext(node(&d, "e3"))["data"]["error"].as_str().unwrap().starts_with("这个容器的 params："));
        let named: Vec<_> = d.problems.iter().map(|p| p.node.clone().unwrap()).collect();
        assert_eq!(named, ["e1", "e2", "e3"]);
        assert_eq!(cards_of(&d, "c1").len(), 3);
        assert_eq!(cards_of(&d, "c2").len(), 2);
    }

    #[test]
    fn links_only_when_the_template_draws_edges() {
        let mut rs = records();
        rs.push(rec(json!({"v": 1, "type": "link", "id": "l-1797163000-01", "at": 1_797_163_000, "scope": "rapp",
                           "layer": "project", "link": {"from": "task:session-park", "to": "milestone:0.16", "rel": "depends"}})));
        let d = run(&bundle(SOURCE), &rs);
        let edges: Vec<_> = d.scene.edges.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(edges, ["c2/l/250068177-1797160200-01"]);
        let e = &d.scene.edges[0];
        assert_eq!((e.from_node.as_str(), e.to_node.as_str()), ("c2/k/item:RAPP-261213-02", "c2/k/item:RAPP-261213-01"));
        assert_eq!(e.rest["label"], "depends");
        assert_eq!(e.rest["rapp"], json!({"v": 1, "role": "link", "record": "250068177-1797160200-01", "rel": "depends"}));

        // With a text, the board labels the edge with it; with an end missing there is no edge.
        let mut rs = records();
        rs[6].insert("text".into(), json!("先有服务"));
        let d = run(&bundle(SOURCE), &rs);
        assert_eq!(d.scene.edges[0].rest["label"], "先有服务");
        let rs: Vec<Rec> = records().into_iter().filter(|r| r["id"] != "250068177-1797160100-01").collect();
        assert!(run(&bundle(SOURCE), &rs).scene.edges.is_empty());
    }

    #[test]
    fn cards_do_not_pile() {
        // Five deliveries in one lane, all within the last 2 days of c1's 30-day window; the lane
        // is 240 high, so it has 3 sub-rows.
        let rs: Vec<Rec> = (0..5u64)
            .map(|i| {
                let mut r = delivery(&format!("p-{i}"), NOW - 2 * 86_400 + i * 36_000, "你");
                r.insert("seq".into(), json!(i + 1));
                r
            })
            .collect();
        let d = run(&bundle(SOURCE), &rs);
        let cards = cards_of(&d, "c1");
        assert_eq!(cards.len(), 5);
        let c1 = node(&d, "c1");
        let edge = c1.x + c1.width - PAD - CARD_W;
        for (i, a) in cards.iter().enumerate() {
            assert!(a.x <= edge, "{} at {} is past {edge}", a.id, a.x);
            for b in &cards[i + 1..] {
                assert_ne!((a.x, a.y), (b.x, b.y), "{} and {} share a spot", a.id, b.id);
            }
        }
        let rows: std::collections::BTreeSet<i64> = cards.iter().map(|n| n.y).collect();
        assert_eq!(rows.len(), 3, "all three sub-rows are used");
        // The end of the axis lands flush with the edge, not past it.
        let to = ext(c1)["data"]["x"]["to"].as_u64().unwrap();
        let mut last = delivery("p-end", to, "你");
        last.insert("seq".into(), json!(9));
        let d = run(&bundle(SOURCE), &[last]);
        assert_eq!(node(&d, "c1/r/p-end").x, edge);
    }

    #[test]
    fn first_fit_keeps_old_cards() {
        let mk = |i: u64, at: u64| {
            let mut r = delivery(&format!("f-{i}"), at, "你");
            r.insert("seq".into(), json!(i));
            r
        };
        let three = vec![mk(1, NOW - 50_000), mk(2, NOW - 40_000), mk(3, NOW - 30_000)];
        let before = run(&bundle(SOURCE), &three);
        let mut four = three.clone();
        four.push(mk(4, NOW - 60_000));
        let after = run(&bundle(SOURCE), &four);
        for n in cards_of(&before, "c1") {
            assert_eq!(xywh(n), xywh(node(&after, &n.id)), "{}", n.id);
        }
        // The late one still sits at its own time: left of the others.
        let late = node(&after, "c1/r/f-4");
        assert!(cards_of(&before, "c1").iter().all(|n| late.x <= n.x));
        // Given in another order, the same records land in the same places.
        let mut back = four.clone();
        back.reverse();
        assert_eq!(run(&bundle(SOURCE), &back).scene.to_value(), after.scene.to_value());
    }

    #[test]
    fn until_only_after_at() {
        let src = source_with(vec![frame("s1", "spans", json!({"gather": {}}))]);
        let mut b = bundle(&src);
        b.templates.insert(
            "templates/spans.yaml".into(),
            "id: spans\nv: 1\nneeds: { kind: [task] }\nlayout: { x: { time: at, until: fields.due, scale: day }, structure: none }\n".into(),
        );
        let task = |id: &str, due: u64| {
            rec(json!({"v": 1, "id": id, "at": NOW - 86_400, "scope": "rapp", "layer": "project", "kind": "task",
                       "title": id, "fields": {"due": due}}))
        };
        let d = run(&b, &[task("bar", NOW), task("back", NOW - 2 * 86_400)]);
        let bar = node(&d, "s1/r/bar");
        assert_eq!(ext(bar)["data"]["until"], NOW);
        assert!(bar.width >= BAR_MIN && bar.x + bar.width <= 960 - PAD, "{:?}", xywh(bar));
        let back = node(&d, "s1/r/back");
        assert!(!ext(back)["data"].as_object().unwrap().contains_key("until"));
        assert_eq!(back.width, CARD_W);
    }

    #[test]
    fn live_is_never_derived() {
        let d = run(&bundle(SOURCE), &records());
        let n = node(&d, "c1/r/250068177-1797150000-01");
        assert_eq!(ext(n)["ref"]["session"], "250068177/1796734500T00");
        assert!(d.scene.nodes.iter().all(|n| n.ext().is_none_or(|e| !e.contains_key("live"))));
    }

    #[test]
    fn source_scene_nodes_are_dropped() {
        let stray = json!({"id": "c1/r/zzz", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1, "text": "x",
                           "rapp": {"v": 1, "role": "card", "frame": "c1", "record": "zzz", "data": {}}});
        let d = run(&bundle(&source_with(vec![stray])), &records());
        assert!(d.scene.node("c1/r/zzz").is_none());
        assert_eq!(d.problems.len(), 1);
        assert_eq!(d.problems[0].node.as_deref(), Some("c1/r/zzz"));
    }

    #[test]
    fn unreadable_source_is_an_empty_scene() {
        let d = run(&bundle("{"), &records());
        assert!(d.scene.nodes.is_empty() && d.scene.edges.is_empty());
        assert_eq!(d.scene.rest["rapp"]["kind"], "scene");
        assert_eq!(d.problems.len(), 1);
        assert_eq!(d.problems[0].node, None);
    }

    #[test]
    fn no_project_no_cards() {
        let b = bundle(SOURCE);
        let rs = records();
        let d = derive(&Input { bundle: &b, records: &rs, scope: "", now: NOW, at: None });
        assert!(cards_of(&d, "c1").is_empty() && cards_of(&d, "c2").is_empty());
        assert_eq!(ext(node(&d, "c2"))["data"]["count"], 0);
        assert!(!ext(node(&d, "c2"))["data"].as_object().unwrap().contains_key("latest"));
        assert_eq!(node(&d, "c2/x/todo").rest["text"], "待办 0");
    }

    #[test]
    fn as_of() {
        let d = run_at(&bundle(SOURCE), &records(), Some(1_797_155_000));
        assert_eq!(d.scene.rest["rapp"]["at"], 1_797_155_000);
        assert_eq!(cards_of(&d, "c1").len(), 2);
    }

    #[test]
    fn coordinates_are_integers() {
        let d = run(&bundle(SOURCE), &records());
        let v = d.scene.to_value();
        for n in v["nodes"].as_array().unwrap() {
            for k in ["x", "y", "width", "height"] {
                assert!(n[k].as_i64().is_some(), "{} {k}", n["id"]);
            }
        }
    }

    #[test]
    fn time_axis_range() {
        let d = run(&bundle(SOURCE), &records());
        // 30 days back from now: weeks, from a Monday to a Monday.
        let x = &ext(node(&d, "c1"))["data"]["x"];
        assert_eq!(x["axis"], "time");
        assert_eq!(x["scale"], "week");
        let (from, to) = (x["from"].as_i64().unwrap(), x["to"].as_i64().unwrap());
        assert_eq!(floor_to(from, Scale::Week), from);
        assert_eq!(floor_to(to, Scale::Week), to);
        assert!(from <= (NOW - 2_592_000) as i64 && to >= NOW as i64);
        // Without a window: from the earliest card to the latest, in days.
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        doc["nodes"][0]["rapp"]["source"]["gather"].as_object_mut().unwrap().remove("last");
        let d = run(&bundle(&doc.to_string()), &records());
        let x = &ext(node(&d, "c1"))["data"]["x"];
        assert_eq!(x["scale"], "day");
        assert_eq!(x["from"], floor_to(1_797_150_000, Scale::Day));
        assert_eq!(x["to"], ceil_to(1_797_157_200, Scale::Day));
    }

    #[test]
    fn calendar() {
        const Y2000: i64 = 946_684_800; // 2000-01-01
        assert_eq!(days_from_civil(2000, 1, 1) * DAY, Y2000);
        assert_eq!(civil(Y2000 / DAY), (2000, 1, 1));
        assert_eq!(civil(days_from_civil(2024, 2, 29)), (2024, 2, 29));
        let monday = days_from_civil(2026, 12, 14) * DAY;
        let t = monday + 3_600;
        assert_eq!(floor_to(t, Scale::Day), monday);
        assert_eq!(floor_to(t, Scale::Week), monday);
        assert_eq!(floor_to(t + 6 * DAY, Scale::Week), monday);
        assert_eq!(floor_to(t, Scale::Month), days_from_civil(2026, 12, 1) * DAY);
        assert_eq!(floor_to(t, Scale::Quarter), days_from_civil(2026, 10, 1) * DAY);
        assert_eq!(ceil_to(t, Scale::Month), days_from_civil(2027, 1, 1) * DAY);
        assert_eq!(ceil_to(t, Scale::Quarter), days_from_civil(2027, 1, 1) * DAY);
        assert_eq!(ceil_to(t, Scale::Week), monday + 7 * DAY);
        assert_eq!(ceil_to(monday, Scale::Day), monday);
        assert_eq!(floor_to(0, Scale::Week), -3 * DAY, "1970-01-01 was a Thursday");
        assert_eq!(auto_scale(14 * DAY), Scale::Day);
        assert_eq!(auto_scale(14 * DAY + 1), Scale::Week);
        assert_eq!(auto_scale(120 * DAY + 1), Scale::Month);
        assert_eq!(auto_scale(730 * DAY + 1), Scale::Quarter);
    }
}
