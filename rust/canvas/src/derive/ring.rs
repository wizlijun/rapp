//! The `ring` structure: a round table (round-table spec §5, rt-s4 contract §2, rt-ring 12-25). The order axis
//! (`layout.x: {order: …}`, `fields.seat` when there is none) is each card's seat number. A card without one sits in
//! the middle (the summary); one below 0 sits at the bottom of the first ring (the owner); the rest go round from near to
//! far: 0 at the owner's left hand, nearest (on the screen, to the left), 1 at the right hand, nearest, 2 left second, 3
//! right second… In a ring of an odd number the last sits at the top.
//!
//! The first ring holds `F` seats: the owner's record says how many (`fields.first`, [`RING_FIRST_MIN`]…
//! [`RING_FIRST_MAX`], [`RING_FIRST`] when it says none). The rings behind it hold 8, 10, 12… (two more each,
//! [`back_ring`]), each one further out, with the same rule of left and right and a gap at the bottom where the owner
//! sits. There is no count of rings: `limits.cards` is the only limit. Each ring's places are fixed by how many it holds,
//! not by how many sit in it, so a new seat moves nobody; a new ring moves the table's centre only. When the rings do not
//! fit in the container it grows round its own centre (its middle stays where it is).
//!
//! Every place comes from the seat numbers, the keys, the owner's `first` and the container's box only: a record's state,
//! text or time never moves a card. The angles go through a sine of plain sums and products and every place is rounded to
//! a whole number, so every platform draws the same scene.

use serde_json::{json, Map, Value};

use super::{card_node, inner, Drawn, Place};
use crate::doc::{Edge, Frame, Rec};
use crate::select::Pick;
use crate::template::{path_value, Axis, Template};

/// Every seat's card, the owner's too: one size (spec §5.1 U8, "all avatars one size").
pub const SEAT_W: i64 = 220;
pub const SEAT_H: i64 = 216;
/// The summary in the middle of the table.
pub const SUMMARY_W: i64 = 400;
pub const SUMMARY_H: i64 = 60;
/// How many seats the first ring holds when the owner's record says none (东家 12-25: 第一圈默认 6 位，含上位).
pub const RING_FIRST: usize = 6;
/// The fewest and the most the first ring can be set to (全局设置: 3–8).
pub const RING_FIRST_MIN: usize = 3;
pub const RING_FIRST_MAX: usize = 8;

/// How many seats ring `k` holds, 1 the first behind the first ring: 8, 10, 12…
pub const fn back_ring(k: usize) -> usize {
    6 + 2 * k
}

/// The first ring's size as the owner's record gives it: within [`RING_FIRST_MIN`]…[`RING_FIRST_MAX`].
pub fn first_of(v: Option<f64>) -> usize {
    match v {
        Some(n) if n.is_finite() => (n.floor().clamp(RING_FIRST_MIN as f64, RING_FIRST_MAX as f64)) as usize,
        _ => RING_FIRST,
    }
}

/// The round table's default source (`canvas/roundtable.canvas`): one container `rt` of the
/// `roundtable` template, 1480×1140: one ring and more fit in it; more rings grow it.
pub const ROUNDTABLE_SOURCE: &str =
    include_str!("../../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/roundtable.canvas");

/// The first ring's ellipse when nothing has to make it bigger (as the one ring of 6 always was): 480×320.
const FIRST_A: i64 = 480;
const FIRST_B: i64 = 320;
/// How far a ring behind starts from the one before it (a seat and a gap), and the step it grows by until no seat
/// touches another.
const BACK_GAP: i64 = 24;
const GROW: i64 = 12;
/// The least room between two cards.
const APART: i64 = 16;
/// The room kept round the table inside the container.
const MARGIN: i64 = 24;
/// More steps than any table needs: a bound, not a size.
const STEPS: usize = 400;

/// Where a card sits at the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Middle,
    Head,
    /// The seat number's slot, 0 nearest the owner.
    Seat(usize),
}

/// The ring a slot is in (0 the first) and its place in that ring.
fn ring_of(slot: usize, first: usize) -> (usize, usize) {
    if slot < first {
        return (0, slot);
    }
    let (mut k, mut j) = (1, slot - first);
    while j >= back_ring(k) {
        j -= back_ring(k);
        k += 1;
    }
    (k, j)
}

/// Sine and cosine of `t` (0…π) by sums and products only (no library call whose last digit may differ by platform).
fn sin_cos(t: f64) -> (f64, f64) {
    let x = t - std::f64::consts::FRAC_PI_2;
    let x2 = x * x;
    let (mut s, mut c, mut ts, mut tc) = (0.0, 0.0, x, 1.0);
    for n in 0..12 {
        s += ts;
        c += tc;
        let k = (2 * n + 1) as f64;
        ts *= -x2 / ((k + 1.0) * (k + 2.0));
        tc *= -x2 / (k * (k + 1.0));
    }
    // sin(x + π/2) = cos x, cos(x + π/2) = −sin x.
    (c, -s)
}

/// The centres of a ring of `n` from the table's centre, by place (0 nearest the owner), on an ellipse `a`×`b`: with the
/// owner's place at the bottom they are `n + 1` even steps round; left and right in turn, the last at the top when `n`
/// is odd. Whether each is on the left (`Some(true)`), the right, or at the top (`None`).
fn ring_places(n: usize, a: i64, b: i64) -> Vec<SeatAt> {
    let step = 2.0 * std::f64::consts::PI / (n + 1) as f64;
    (0..n)
        .map(|j| {
            let top = n % 2 == 1 && j == n - 1;
            let rank = if top { (n - 1) / 2 } else { j / 2 };
            let (s, c) = sin_cos((rank + 1) as f64 * step);
            let dx = (a as f64 * s).round() as i64;
            let dy = (b as f64 * c).round() as i64;
            match (top, j % 2 == 0) {
                (true, _) => ((0, dy), None),
                (false, true) => ((-dx, dy), Some(true)),
                (false, false) => ((dx, dy), Some(false)),
            }
        })
        .collect()
}

/// A box round a centre: left, top, right, bottom.
type Box4 = (i64, i64, i64, i64);

/// A seat's centre from the table's centre, and whether it is on the left (`Some(true)`), the right, or at the top.
type SeatAt = ((i64, i64), Option<bool>);

fn box_at((x, y): (i64, i64), w: i64, h: i64) -> Box4 {
    (x - w / 2, y - h / 2, x - w / 2 + w, y - h / 2 + h)
}

fn apart(a: &Box4, b: &Box4) -> bool {
    a.2 + APART <= b.0 || b.2 + APART <= a.0 || a.3 + APART <= b.1 || b.3 + APART <= a.1
}

fn all_apart(new: &[Box4], old: &[Box4]) -> bool {
    new.iter().enumerate().all(|(i, a)| new[i + 1..].iter().all(|b| apart(a, b)) && old.iter().all(|b| apart(a, b)))
}

/// The table's places from its centre: each ring's centres (with their side), the owner's, and the box round all of
/// them, for the rings 0…`rings` − 1 with the first holding `first`.
struct Layout {
    rings: Vec<Vec<SeatAt>>,
    head: (i64, i64),
    /// Left, top, right, bottom of every place of every ring drawn (taken or not), the owner's and the summary's.
    bounds: Box4,
}

fn layout(first: usize, rings: usize) -> Layout {
    let summary = box_at((0, 0), SUMMARY_W, SUMMARY_H);
    // The first ring: 480×320, wider (3:2) until its seats, the owner and the summary are apart.
    let (mut a, mut b) = (FIRST_A, FIRST_B);
    let mut ring = ring_places(first, a, b);
    for _ in 0..STEPS {
        let mut boxes: Vec<Box4> = ring.iter().map(|(c, _)| box_at(*c, SEAT_W, SEAT_H)).collect();
        boxes.push(box_at((0, b), SEAT_W, SEAT_H));
        if all_apart(&boxes, &[summary]) {
            break;
        }
        a += GROW;
        b += GROW * 2 / 3;
        ring = ring_places(first, a, b);
    }
    let head = (0, b);
    let mut placed: Vec<Box4> = ring.iter().map(|(c, _)| box_at(*c, SEAT_W, SEAT_H)).collect();
    placed.push(box_at(head, SEAT_W, SEAT_H));
    placed.push(summary);
    let mut out = vec![ring];
    // Each ring behind: a seat and a gap further out, then further until none of its seats touches another.
    for k in 1..rings.max(1) {
        let (mut ra, mut rb) = (a + SEAT_W + BACK_GAP, b + SEAT_H + BACK_GAP);
        let mut ring = ring_places(back_ring(k), ra, rb);
        for _ in 0..STEPS {
            let boxes: Vec<Box4> = ring.iter().map(|(c, _)| box_at(*c, SEAT_W, SEAT_H)).collect();
            if all_apart(&boxes, &placed) {
                break;
            }
            ra += GROW;
            rb += GROW;
            ring = ring_places(back_ring(k), ra, rb);
        }
        placed.extend(ring.iter().map(|(c, _)| box_at(*c, SEAT_W, SEAT_H)));
        out.push(ring);
        (a, b) = (ra, rb);
    }
    let bounds = placed.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.2), m.3.max(p.3)));
    Layout { rings: out, head, bounds }
}

/// The seat number of a record: the order axis's field as a number.
fn seat_of(rec: &Rec, field: &str) -> Option<f64> {
    path_value(rec, field).and_then(Value::as_f64)
}

fn key<'a>(p: &Pick<'a>) -> &'a str {
    p.key.unwrap_or_default()
}

/// Each card's spot, in the order the cards are given; `None` for one that is not drawn. Seats go
/// by `(seat, key)`; each takes its number as its slot, or the slot after the one before it when
/// that is taken (two cards with one number), so given seats 0…n−1 slot k is seat k.
fn spots(cards: &[Pick], field: &str, cap: usize) -> Vec<Option<Spot>> {
    let mut out = vec![None; cards.len()];
    let first = |want: &dyn Fn(Option<f64>) -> bool| {
        (0..cards.len()).filter(|&k| want(seat_of(cards[k].rec, field))).min_by_key(|&k| key(&cards[k]))
    };
    if let Some(k) = first(&|s| s.is_none()) {
        out[k] = Some(Spot::Middle);
    }
    if let Some(k) = first(&|s| s.is_some_and(|s| s < 0.0)) {
        out[k] = Some(Spot::Head);
    }
    let mut seats: Vec<(f64, usize)> =
        (0..cards.len()).filter_map(|k| seat_of(cards[k].rec, field).filter(|s| *s >= 0.0).map(|s| (s, k))).collect();
    seats.sort_by(|(a, ka), (b, kb)| a.total_cmp(b).then_with(|| key(&cards[*ka]).cmp(key(&cards[*kb]))));
    let mut next = 0usize;
    for (s, k) in seats {
        let slot = (s.floor().min(cap as f64) as usize).max(next);
        if slot >= cap {
            break;
        }
        out[k] = Some(Spot::Seat(slot));
        next = slot + 1;
    }
    out
}

/// A card's box: its spot at a table centred on `(cx, cy)`.
fn place_of(spot: Spot, (cx, cy): (i64, i64), l: &Layout, first: usize) -> Place {
    let at = |(x, y): (i64, i64)| Place { x: cx + x - SEAT_W / 2, y: cy + y - SEAT_H / 2, w: SEAT_W, h: SEAT_H };
    match spot {
        Spot::Middle => Place { x: cx - SUMMARY_W / 2, y: cy - SUMMARY_H / 2, w: SUMMARY_W, h: SUMMARY_H },
        Spot::Head => at(l.head),
        Spot::Seat(slot) => {
            let (k, j) = ring_of(slot, first);
            at(l.rings[k][j].0)
        }
    }
}

/// What a card's `rapp.data.ring` says of its spot, so the app need not work it out from where it
/// sits: `{"spot": "middle"}`, `{"spot": "head"}`, or `{"spot": "seat", "slot", "ring", "side"}`
/// (`ring` 0 the first, 1 the one behind it…; `side` `left` or `right` as seen on the screen, none for the one at the
/// top of a ring of an odd number).
fn spot_data(spot: Spot, l: &Layout, first: usize) -> Value {
    match spot {
        Spot::Middle => json!({"spot": "middle"}),
        Spot::Head => json!({"spot": "head"}),
        Spot::Seat(slot) => {
            let (k, j) = ring_of(slot, first);
            let mut v = json!({"spot": "seat", "slot": slot, "ring": k});
            if let Some(left) = l.rings[k][j].1 {
                v["side"] = json!(if left { "left" } else { "right" });
            }
            v
        }
    }
}

/// The container's box once the table fits in it with [`MARGIN`] round it: as it is when it does, else wider and taller
/// by the same on both sides (its middle stays).
fn grown(f: &Frame, l: &Layout) -> Frame {
    let (l0, t0, r0, b0) = inner(f);
    let (bl, bt, br, bb) = l.bounds;
    let more = |have: i64, need: i64| {
        let d = (need - have).max(0);
        d + d % 2
    };
    let dw = more(r0 - l0, br - bl + 2 * MARGIN);
    let dh = more(b0 - t0, bb - bt + 2 * MARGIN);
    let mut g = f.clone();
    g.x -= dw / 2;
    g.y -= dh / 2;
    g.width += dw;
    g.height += dh;
    g
}

/// The cards round the table, and the lines between the seats.
pub(super) fn draw(f: &Frame, t: &Template, cards: &[Pick], links: &[&Rec], mut data: Map<String, Value>) -> Drawn {
    let field = match &t.x {
        Axis::Order { field } => field.as_str(),
        _ => "fields.seat",
    };
    let cap = t.limits.cards;
    let spots = spots(cards, field, cap);
    let first = first_of(
        cards.iter().zip(&spots).find(|(_, s)| matches!(s, Some(Spot::Head))).and_then(|(p, _)| path_value(p.rec, "fields.first")).and_then(Value::as_f64),
    );
    let rings = spots.iter().filter_map(|s| match s {
        Some(Spot::Seat(slot)) => Some(ring_of(*slot, first).0 + 1),
        _ => None,
    });
    let rings = rings.max().unwrap_or(1);
    let l = layout(first, rings);
    let g = grown(f, &l);
    let (il, it, ir, ib) = inner(&g);
    // The table's centre: the middle of the inner box less half of (top + bottom) of its places, so that they are centred.
    let centre = ((il + ir) / 2, (it + ib) / 2 - (l.bounds.1 + l.bounds.3) / 2);

    // The seats by slot, then the owner, then the summary.
    let mut order: Vec<(Spot, usize)> = spots.iter().enumerate().filter_map(|(k, s)| s.map(|s| (s, k))).collect();
    order.sort_by_key(|(s, _)| match s {
        Spot::Seat(slot) => (0, *slot),
        Spot::Head => (1, 0),
        Spot::Middle => (2, 0),
    });
    let seated = order.iter().filter(|(s, _)| matches!(s, Spot::Seat(_))).count();
    let hidden = cards.iter().zip(&spots).filter(|(p, s)| s.is_none() && seat_of(p.rec, field).is_some_and(|v| v >= 0.0)).count();
    data.insert("rings".into(), json!(rings));
    data.insert("first".into(), json!(first));
    data.insert("seats".into(), json!(seated));
    if hidden > 0 {
        data.insert("hidden".into(), json!(hidden));
    }

    let mut nodes = Vec::new();
    let mut drawn: Vec<(&str, &Pick, Place)> = Vec::new();
    for (spot, k) in order {
        let p = &cards[k];
        let place = place_of(spot, centre, &l, first);
        let mut node = card_node(&g, t, p, Map::new(), place);
        if let Some(Value::Object(ext)) = node.rest.get_mut("rapp") {
            if let Some(Value::Object(d)) = ext.get_mut("data") {
                d.insert("ring".into(), spot_data(spot, &l, first));
            }
        }
        nodes.push(node);
        if let Some(k) = p.key {
            drawn.push((k, p, place));
        }
    }

    let edges = match &t.edges {
        Some(rule) => lines(&g, rule.label.as_deref(), &drawn, links),
        // Only a template with `edges` draws them (A7).
        None => Vec::new(),
    };
    let frame = (g.width != f.width || g.height != f.height).then_some(Place { x: g.x, y: g.y, w: g.width, h: g.height });
    Drawn { data, nodes, edges, error: None, frame }
}

/// The lines between two cards at the table: no arrow, no label but the record's text when the
/// template asks for it, from the sides that face each other.
fn lines(f: &Frame, label: Option<&str>, drawn: &[(&str, &Pick, Place)], rels: &[&Rec]) -> Vec<Edge> {
    let find = |k: Option<&str>| k.and_then(|k| drawn.iter().find(|(key, ..)| *key == k));
    let mut out = Vec::new();
    for l in rels {
        let link = l.get("link");
        let end = |k: &str| link.and_then(|m| m.get(k)).and_then(Value::as_str);
        let (Some((_, from, a)), Some((_, to, b))) = (find(end("from")), find(end("to"))) else { continue };
        if from.node == to.node {
            continue;
        }
        let (dx, dy) = ((b.x + b.w / 2) - (a.x + a.w / 2), (b.y + b.h / 2) - (a.y + a.h / 2));
        let (from_side, to_side) = if dx.abs() >= dy.abs() {
            if dx >= 0 { ("right", "left") } else { ("left", "right") }
        } else if dy >= 0 {
            ("bottom", "top")
        } else {
            ("top", "bottom")
        };
        let id = l.get("id").and_then(Value::as_str).unwrap_or_default();
        let rel = end("rel").unwrap_or_default();
        let mut rest = Map::new();
        rest.insert("fromSide".into(), json!(from_side));
        rest.insert("toSide".into(), json!(to_side));
        rest.insert("toEnd".into(), json!("none"));
        if let Some(text) = l.get("text").and_then(Value::as_str).filter(|_| label == Some("text")) {
            rest.insert("label".into(), json!(text));
        }
        rest.insert("rapp".into(), json!({"v": 1, "role": "link", "record": id, "rel": rel}));
        out.push(Edge { id: format!("{}/l/{id}", f.id), from_node: from.node.clone(), to_node: to.node.clone(), rest });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::{Bundle, SourceFile};
    use crate::derive::{derive, Derived, Input};
    use crate::doc::Node;
    use std::collections::BTreeMap;

    const NOW: u64 = 1_797_164_000;
    const SCOPE: &str = "~roundtable";

    fn rec(v: Value) -> Rec {
        let mut r = v.as_object().cloned().unwrap();
        for (k, v) in [("v", json!(1)), ("scope", json!(SCOPE)), ("layer", json!("personal")), ("by", json!({"device": "250068177", "who": "program"}))] {
            r.entry(k).or_insert(v);
        }
        r.entry("at").or_insert(json!(NOW - 60));
        r
    }

    fn seat(dev: &str, n: i64) -> Rec {
        let key = format!("seat:{dev}");
        rec(json!({"id": key, "kind": "seat", "key": key, "title": format!("Host {dev}"), "text": "在改登录页。", "fields": {"seat": n}}))
    }

    fn me() -> Rec {
        rec(json!({"id": "me", "kind": "seat", "key": "me", "title": "峻哥", "fields": {"seat": -1}}))
    }

    fn summary() -> Rec {
        rec(json!({"id": "summary", "kind": "summary", "key": "summary", "title": "1 件等你 · 2 位有话说"}))
    }

    fn line(a: &str, b: &str) -> Rec {
        rec(json!({"type": "link", "id": format!("line:{a}:{b}"), "link": {"from": format!("seat:{a}"), "to": format!("seat:{b}"), "rel": "says"}}))
    }

    /// The owner, the summary and seats 0…n−1 (devices d0, d1, …).
    fn table(n: i64) -> Vec<Rec> {
        let mut rs = vec![me(), summary()];
        rs.extend((0..n).map(|i| seat(&format!("d{i}"), i)));
        rs
    }

    fn bundle(source: &str) -> Bundle {
        Bundle {
            source: SourceFile { path: "canvas/roundtable.canvas".into(), text: source.into() },
            templates: BTreeMap::new(),
            files: BTreeMap::new(),
            modified: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        }
    }

    fn run(rs: &[Rec]) -> Derived {
        let b = bundle(ROUNDTABLE_SOURCE);
        let d = derive(&Input { bundle: &b, records: rs, scope: SCOPE, now: NOW, at: None });
        assert!(d.problems.is_empty(), "{:?}", d.problems);
        d
    }

    fn node<'a>(d: &'a Derived, id: &str) -> &'a Node {
        d.scene.node(id).unwrap_or_else(|| panic!("no node {id}: {:?}", d.scene.nodes.iter().map(|n| &n.id).collect::<Vec<_>>()))
    }

    fn centre(n: &Node) -> (i64, i64) {
        (n.x + n.width / 2, n.y + n.height / 2)
    }

    fn dist2(a: (i64, i64), b: (i64, i64)) -> i64 {
        (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2)
    }

    fn seat_node(d: &Derived, i: i64) -> &Node {
        node(d, &format!("rt/k/seat:d{i}"))
    }

    fn frame(d: &Derived) -> &Node {
        node(d, "rt")
    }

    #[test]
    fn roundtable_places_honor_left_of_me() {
        let d = run(&table(6));
        let me = centre(node(&d, "rt/k/me"));
        let at = |i: i64| centre(seat_node(&d, i));
        // 0 on the owner's left (the screen's left), 1 on the right.
        assert!(at(0).0 < me.0 && at(1).0 > me.0, "{:?} {:?} {me:?}", at(0), at(1));
        // Each is the nearest to the owner on its side; then 2, 3; the farthest at the top.
        let (left, right): (Vec<i64>, Vec<i64>) = (0..6).partition(|i| at(*i).0 < me.0);
        assert_eq!((left.clone(), right.clone()), (vec![0, 2, 4], vec![1, 3, 5]));
        for side in [&left, &right] {
            for w in side.windows(2) {
                assert!(dist2(at(w[0]), me) < dist2(at(w[1]), me), "seat {} is not nearer than {}", w[0], w[1]);
                assert!(at(w[0]).1 > at(w[1]).1, "seat {} is not below {}", w[0], w[1]);
            }
        }
        // Left and right mirror each other about the owner.
        for i in [0, 2, 4] {
            assert_eq!((me.0 - at(i).0, at(i).1), (at(i + 1).0 - me.0, at(i + 1).1), "seat {i}");
        }
        let top = (0..6).map(|i| at(i).1).min().unwrap();
        assert_eq!((at(4).1, at(5).1), (top, top));
        let ring = |i: i64| ext(seat_node(&d, i))["data"]["ring"].clone();
        assert_eq!(ring(0), json!({"spot": "seat", "slot": 0, "ring": 0, "side": "left"}));
        assert_eq!(ring(3), json!({"spot": "seat", "slot": 3, "ring": 0, "side": "right"}));
        assert_eq!(ext(node(&d, "rt/k/me"))["data"]["ring"], json!({"spot": "head"}));
        assert_eq!(ext(node(&d, "rt/k/summary"))["data"]["ring"], json!({"spot": "middle"}));
        assert_eq!(ext(frame(&d))["data"]["rings"], 1);
    }

    /// The owner, the summary and seats 0…n−1, the first ring holding `first`.
    fn table_of(n: i64, first: i64) -> Vec<Rec> {
        let mut rs = table(n);
        rs[0]["fields"]["first"] = json!(first);
        rs
    }

    #[test]
    fn six_sit_as_the_one_ring_always_did() {
        // The places of the one ring of 6 before rt-ring (480×320, the owner 320 below the centre, the table 16 above the
        // middle of the 1480×1140 container's inner box).
        let d = run(&table(6));
        let want = [(375, 200), (468, -71), (208, -288)];
        for i in 0..6 {
            let (dx, dy) = want[i as usize / 2];
            let x = if i % 2 == 0 { 740 - dx } else { 740 + dx };
            assert_eq!(centre(seat_node(&d, i)), (x, 564 + dy), "seat {i}");
        }
        assert_eq!(centre(node(&d, "rt/k/me")), (740, 884));
        let f = frame(&d);
        assert_eq!((f.x, f.y, f.width, f.height), (0, 0, 1480, 1140));
        assert_eq!(ext(f)["data"]["first"], 6);
    }

    #[test]
    fn sine_by_sums_is_the_sine() {
        for i in 0..=1000 {
            let t = std::f64::consts::PI * i as f64 / 1000.0;
            let (s, c) = sin_cos(t);
            assert!((s - t.sin()).abs() < 1e-12 && (c - t.cos()).abs() < 1e-12, "{t}");
        }
    }

    #[test]
    fn rings_behind_hold_two_more_each() {
        assert_eq!((back_ring(1), back_ring(2), back_ring(3)), (8, 10, 12));
        assert_eq!(ring_of(5, 6), (0, 5));
        assert_eq!(ring_of(6, 6), (1, 0));
        assert_eq!(ring_of(13, 6), (1, 7));
        assert_eq!(ring_of(14, 6), (2, 0));
        assert_eq!(ring_of(24, 6), (3, 0));
        assert_eq!(ring_of(3, 3), (1, 0));
        assert_eq!((first_of(None), first_of(Some(2.0)), first_of(Some(5.7)), first_of(Some(9.0)), first_of(Some(f64::NAN))), (6, 3, 5, 8, 6));
    }

    #[test]
    fn seven_hosts_make_two_rings() {
        let d = run(&table(7));
        let mid = centre(node(&d, "rt/k/summary"));
        let far = dist2(centre(seat_node(&d, 6)), mid);
        for i in 0..6 {
            assert!(dist2(centre(seat_node(&d, i)), mid) < far, "seat {i}");
        }
        assert_eq!(ext(frame(&d))["data"]["rings"], 2);
        assert_eq!(ext(seat_node(&d, 6))["data"]["ring"], json!({"spot": "seat", "slot": 6, "ring": 1, "side": "left"}));
        // 0 and 1 are still the owner's left and right hand, nearest of their ring.
        let me = centre(node(&d, "rt/k/me"));
        assert!(centre(seat_node(&d, 0)).0 < me.0 && centre(seat_node(&d, 1)).0 > me.0);
        // The first ring sits as it did with 6, about the owner.
        let six = run(&table(6));
        let me6 = centre(node(&six, "rt/k/me"));
        for i in 0..6 {
            let (a, b) = (centre(seat_node(&d, i)), centre(seat_node(&six, i)));
            assert_eq!((a.0 - me.0, a.1 - me.1), (b.0 - me6.0, b.1 - me6.1), "seat {i}");
        }
        // The container grew round its middle.
        let (f, f6) = (frame(&d), frame(&six));
        assert!(f.width > f6.width && f.height > f6.height);
        assert_eq!((f.x + f.width / 2, f.y + f.height / 2), (f6.x + f6.width / 2, f6.y + f6.height / 2));

        // Thirteen: all of them, six in the first ring and seven behind; twenty: a third ring.
        let d = run(&table(13));
        for i in 0..13 {
            assert_eq!((seat_node(&d, i).width, seat_node(&d, i).height), (SEAT_W, SEAT_H), "seat {i}");
        }
        let data = &ext(frame(&d))["data"];
        assert_eq!((data["seats"].clone(), data["hidden"].clone(), data["count"].clone(), data["rings"].clone()), (json!(13), Value::Null, json!(15), json!(2)));
        let d = run(&table(20));
        assert_eq!(ext(frame(&d))["data"]["rings"], 3);
        assert_eq!(ext(seat_node(&d, 14))["data"]["ring"], json!({"spot": "seat", "slot": 14, "ring": 2, "side": "left"}));
        assert_eq!(ext(seat_node(&d, 19))["data"]["ring"]["ring"], 2);
        // A smaller limits.cards draws fewer.
        let mut doc: Value = serde_json::from_str(ROUNDTABLE_SOURCE).unwrap();
        doc["nodes"][0]["rapp"]["params"] = json!({"limits": {"cards": 4}});
        let b = bundle(&doc.to_string());
        let rs = table(6);
        let d = derive(&Input { bundle: &b, records: &rs, scope: SCOPE, now: NOW, at: None });
        assert!(d.scene.node("rt/k/seat:d3").is_some() && d.scene.node("rt/k/seat:d4").is_none());
    }

    #[test]
    fn owner_sits_at_the_bottom_in_the_middle() {
        for n in [0, 1, 6, 7, 12, 20] {
            let d = run(&table(n));
            let f = frame(&d);
            let me = node(&d, "rt/k/me");
            assert_eq!(centre(me).0, f.x + f.width / 2, "{n} seats");
            assert_eq!((me.width, me.height), (SEAT_W, SEAT_H));
            // The first ring is above the owner; the rings behind leave the owner a way through at the bottom.
            for i in 0..n.min(6) {
                assert!(seat_node(&d, i).y < me.y, "{n} seats: seat {i} is not above the owner");
            }
            for i in 6..n {
                let s = seat_node(&d, i);
                assert!(s.x + s.width <= me.x || me.x + me.width <= s.x || s.y + s.height <= me.y, "{n} seats: seat {i} in the owner's way");
            }
        }
    }

    #[test]
    fn summary_sits_in_the_middle() {
        for n in [1, 6, 7, 12, 20] {
            let d = run(&table(n));
            let f = frame(&d);
            let s = node(&d, "rt/k/summary");
            assert_eq!((s.width, s.height), (SUMMARY_W, SUMMARY_H));
            assert_eq!(centre(s).0, f.x + f.width / 2);
            let seats: Vec<(i64, i64)> = (0..n).map(|i| centre(seat_node(&d, i))).collect();
            let me = centre(node(&d, "rt/k/me"));
            // It is the table's centre: every pair of seats mirrors about it, and the owner is below it.
            for p in seats.chunks(2).filter(|p| p.len() == 2) {
                assert_eq!(p[0].0 + p[1].0, 2 * centre(s).0);
            }
            assert!(me.1 > centre(s).1);
            assert!(n < 3 || seats.iter().any(|c| c.1 < centre(s).1));
        }
    }

    #[test]
    fn the_first_ring_holds_what_the_owner_says() {
        for first in 3..=8i64 {
            let d = run(&table_of(first + 1, first));
            for i in 0..first {
                assert_eq!(ext(seat_node(&d, i))["data"]["ring"]["ring"], 0, "first {first}: seat {i}");
            }
            assert_eq!(ext(seat_node(&d, first))["data"]["ring"]["ring"], 1, "first {first}");
            assert_eq!(ext(frame(&d))["data"]["first"], first);
        }
        // An odd ring: its last at the top, in the middle, with no side.
        let d = run(&table_of(5, 5));
        let (top, me) = (centre(seat_node(&d, 4)), centre(node(&d, "rt/k/me")));
        assert_eq!(top.0, me.0);
        assert!((0..4).all(|i| centre(seat_node(&d, i)).1 > top.1));
        assert_eq!(ext(seat_node(&d, 4))["data"]["ring"], json!({"spot": "seat", "slot": 4, "ring": 0}));
        // Out of 3…8: the nearest of them.
        assert_eq!(ext(frame(&run(&table_of(4, 1))))["data"]["first"], 3);
        assert_eq!(ext(frame(&run(&table_of(4, 12))))["data"]["first"], 8);
    }

    #[test]
    fn a_new_seat_moves_nobody_in_its_ring() {
        // 7 to 13 all sit in the second ring: nobody moves while it fills.
        let base = run(&table(7));
        for n in 8..=13 {
            let d = run(&table(n));
            for i in 0..7 {
                let (a, b) = (seat_node(&d, i), seat_node(&base, i));
                assert_eq!((a.x, a.y), (b.x, b.y), "{n} seats: seat {i}");
            }
            let f = frame(&d);
            assert_eq!((f.x, f.y, f.width, f.height), (frame(&base).x, frame(&base).y, frame(&base).width, frame(&base).height));
        }
        // The rings behind: the nearest of each on the owner's left, the next on the right, outwards.
        let d = run(&table(20));
        let me = centre(node(&d, "rt/k/me"));
        let at = |i: i64| centre(seat_node(&d, i));
        assert!(at(6).0 < me.0 && at(7).0 > me.0 && at(14).0 < me.0 && at(15).0 > me.0);
        assert_eq!(me.0 - at(6).0, at(7).0 - me.0);
        assert!(dist2(at(6), me) < dist2(at(8), me));
        let mid = centre(node(&d, "rt/k/summary"));
        assert!(dist2(at(5), mid) < dist2(at(6), mid) && dist2(at(13), mid) < dist2(at(14), mid));
    }

    #[test]
    fn says_lines_become_edges() {
        let mut rs = table(3);
        rs.push(line("d0", "d2"));
        let mut other = line("d1", "d2");
        other["link"]["rel"] = json!("depends");
        rs.push(other);
        rs.push(line("d0", "d9"));
        let d = run(&rs);
        assert_eq!(d.scene.edges.len(), 1, "{:?}", d.scene.edges);
        let e = &d.scene.edges[0];
        assert_eq!(e.id, "rt/l/line:d0:d2");
        assert_eq!((e.from_node.as_str(), e.to_node.as_str()), ("rt/k/seat:d0", "rt/k/seat:d2"));
        assert_eq!(e.rest["toEnd"], "none");
        assert!(!e.rest.contains_key("label"));
        assert_eq!(e.rest["rapp"], json!({"v": 1, "role": "link", "record": "line:d0:d2", "rel": "says"}));
        // d0 is below d2, on the same side: the line goes up.
        assert_eq!((e.rest["fromSide"].clone(), e.rest["toSide"].clone()), (json!("top"), json!("bottom")));
        // Gone, it is gone.
        let mut gone = line("d0", "d2");
        gone.insert("gone".into(), json!(true));
        gone.insert("seq".into(), json!(9));
        rs.push(gone);
        assert!(run(&rs).scene.edges.is_empty());
    }

    #[test]
    fn places_do_not_follow_state() {
        let calm = table(8);
        let mut busy = calm.clone();
        for (i, r) in busy.iter_mut().enumerate() {
            r.insert("text".into(), json!(format!("等你：发版？{i}")));
            r.insert("state".into(), json!(if i % 2 == 0 { "needs_you" } else { "offline" }));
            r.insert("at".into(), json!(NOW - 1_000 * i as u64));
            r.insert("seq".into(), json!(100 - i));
        }
        busy.push(line("d0", "d1"));
        let (a, b) = (run(&calm), run(&busy));
        assert_eq!(a.scene.nodes.len(), b.scene.nodes.len());
        for n in &a.scene.nodes {
            let m = node(&b, &n.id);
            assert_eq!((n.x, n.y, n.width, n.height), (m.x, m.y, m.width, m.height), "{}", n.id);
        }
        // The same records in another order: the same scene.
        let mut back = busy.clone();
        back.reverse();
        assert_eq!(run(&back).scene.to_value(), b.scene.to_value());
    }

    #[test]
    fn every_table_fits_its_frame_without_overlap() {
        for (n, first) in (0..=30).map(|n| (n, 6)).chain((3..=8).flat_map(|f| [(f, f), (f + 1, f), (20, f), (40, f)])) {
            let d = run(&table_of(n, first));
            let f = frame(&d);
            let (l, t, r, b) = inner(&frame_of_node(f));
            let cards: Vec<&Node> = d.scene.nodes.iter().filter(|n| n.role() == Some("card")).collect();
            assert_eq!(cards.len() as i64, 2 + n, "{n} seats, first {first}");
            for (i, a) in cards.iter().enumerate() {
                assert!(a.x >= l && a.y >= t && a.x + a.width <= r && a.y + a.height <= b, "{n}/{first}: {} {:?}", a.id, (a.x, a.y));
                for c in &cards[i + 1..] {
                    let apart = a.x + a.width + 16 <= c.x || c.x + c.width + 16 <= a.x || a.y + a.height + 16 <= c.y || c.y + c.height + 16 <= a.y;
                    assert!(apart, "{n}/{first}: {} and {} overlap", a.id, c.id);
                }
            }
        }
    }

    #[test]
    fn seats_without_their_numbers_in_order() {
        // Two with one number, and a gap: 0, 0, 3 sit at 0, 1, 3.
        let rs = vec![me(), seat("b", 0), seat("a", 0), seat("c", 3)];
        let d = run(&rs);
        let slot = |dev: &str| ext(node(&d, &format!("rt/k/seat:{dev}")))["data"]["ring"]["slot"].clone();
        assert_eq!((slot("a"), slot("b"), slot("c")), (json!(0), json!(1), json!(3)));
        // No summary: the middle is empty, nothing else moves there.
        assert!(d.scene.node("rt/k/summary").is_none());
    }

    /// Not a check: with `RAPP_RING_SCENES=<dir>`, the scenes of 6, 7, 13 and 20 seats (devices d0…, a faint line from d2
    /// to d3), as the default source derives them, for crew/rt-ring-shots (gui/test/roundtable/rt_ring_shots_test.dart).
    #[test]
    fn ring_shot_scenes() {
        let Ok(dir) = std::env::var("RAPP_RING_SCENES") else { return };
        std::fs::create_dir_all(&dir).unwrap();
        for n in [6, 7, 13, 20] {
            let mut rs = table(n);
            rs.push(line("d2", "d3"));
            let d = run(&rs);
            std::fs::write(format!("{dir}/scene-{n}.json"), d.scene.to_value().to_string()).unwrap();
        }
    }

    #[test]
    fn default_source_passes_the_check() {
        let doc: Value = serde_json::from_str(ROUNDTABLE_SOURCE).unwrap();
        assert_eq!(crate::schema::check_canvas(&doc), Vec::<String>::new());
        let d = run(&table(2));
        let v = d.scene.to_value();
        assert_eq!(crate::schema::check_canvas(&v), Vec::<String>::new());
    }

    fn ext(n: &Node) -> &Map<String, Value> {
        n.ext().unwrap()
    }

    fn frame_of_node(n: &Node) -> Frame {
        crate::doc::frame_of(n).unwrap().unwrap()
    }
}
