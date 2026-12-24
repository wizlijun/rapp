//! The `ring` structure: a round table (round-table spec §5, rt-s4 contract §2). The order axis
//! (`layout.x: {order: …}`, `fields.seat` when there is none) is each card's seat number. A card
//! without one sits in the middle (the summary); one below 0 sits at the bottom, in the middle (the
//! owner); the rest go round from near to far: 0 at the owner's left hand, nearest (on the screen,
//! to the left), 1 at the right hand, nearest, 2 left second, 3 right second… the last at the top.
//! Up to 6 seats make one ring; with more, the first 6 make an inner ring and the rest an outer one.
//! At most `min(limits.cards, 12)` seats are drawn; the others are not.
//!
//! Every place comes from the seat numbers, the keys and the container's box only: a record's
//! state, text or time never moves a card. The offsets are whole numbers worked out once (no
//! floating point here), so every platform draws the same scene.

use serde_json::{json, Map, Value};

use super::{card_node, inner, Drawn, Place};
use crate::doc::{Edge, Frame, Rec};
use crate::select::Pick;
use crate::template::{path_value, Axis, Template};

/// Every seat's card, the owner's too: one size (spec §5.1, "all avatars one size").
pub const SEAT_W: i64 = 220;
pub const SEAT_H: i64 = 216;
/// The summary in the middle of the table.
pub const SUMMARY_W: i64 = 400;
pub const SUMMARY_H: i64 = 60;
/// The most seats a round table draws (two rings of 6).
pub const SEATS_MAX: usize = 12;
/// Seats in one ring.
pub const RING: usize = 6;

/// The round table's default source (`canvas/roundtable.canvas`): one container `rt` of the
/// `roundtable` template, 1480×1140, big enough for two rings.
pub const ROUNDTABLE_SOURCE: &str =
    include_str!("../../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/roundtable.canvas");

/// The centres of the seats from the table's centre, by rank (0 nearest the owner) on the left
/// side; the right side is the mirror. One ring: an ellipse 480×320 at 1/7, 2/7, 3/7 of a turn
/// from the bottom, the owner at the bottom of it.
const ONE: [(i64, i64); 3] = [(375, 200), (468, -71), (208, -288)];
/// Two rings: the inner one 350×360 at the same angles, the outer one 610×520 half way between
/// them (1/14, 3/14, 5/14 of a turn), the owner at the bottom of the outer one.
const INNER: [(i64, i64); 3] = [(274, 224), (341, -80), (152, -324)];
const OUTER: [(i64, i64); 3] = [(265, 469), (595, 116), (477, -324)];
/// The owner's centre below the table's centre.
const ONE_HEAD: i64 = 320;
const TWO_HEAD: i64 = 520;
/// How far the table's centre sits above the middle of the container's inner box, so the whole
/// table (top seat to the owner) is centred in it: half of (bottom − top) of the cards.
const ONE_LIFT: i64 = 16;
const TWO_LIFT: i64 = 98;

/// Where a card sits at the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Middle,
    Head,
    /// The slot, 0 nearest the owner.
    Seat(usize),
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
        let slot = (s.floor().min(SEATS_MAX as f64) as usize).max(next);
        if slot >= cap {
            break;
        }
        out[k] = Some(Spot::Seat(slot));
        next = slot + 1;
    }
    out
}

/// A card's box: its spot at a table centred on `(cx, cy)`, of one ring or two.
fn place_of(spot: Spot, (cx, cy): (i64, i64), two: bool) -> Place {
    let at = |x: i64, y: i64| Place { x: x - SEAT_W / 2, y: y - SEAT_H / 2, w: SEAT_W, h: SEAT_H };
    match spot {
        Spot::Middle => Place { x: cx - SUMMARY_W / 2, y: cy - SUMMARY_H / 2, w: SUMMARY_W, h: SUMMARY_H },
        Spot::Head => at(cx, cy + if two { TWO_HEAD } else { ONE_HEAD }),
        Spot::Seat(slot) => {
            let outer = two && slot >= RING;
            let j = if outer { slot - RING } else { slot };
            let table = match (two, outer) {
                (false, _) => &ONE,
                (true, false) => &INNER,
                (true, true) => &OUTER,
            };
            let (dx, dy) = table[j / 2];
            let side = if j % 2 == 0 { -1 } else { 1 };
            at(cx + side * dx, cy + dy)
        }
    }
}

/// What a card's `rapp.data.ring` says of its spot, so the app need not work it out from where it
/// sits: `{"spot": "middle"}`, `{"spot": "head"}`, or `{"spot": "seat", "slot", "ring", "side"}`
/// (`ring` 0 inner or only, 1 outer; `side` `left` or `right` as seen on the screen).
fn spot_data(spot: Spot, two: bool) -> Value {
    match spot {
        Spot::Middle => json!({"spot": "middle"}),
        Spot::Head => json!({"spot": "head"}),
        Spot::Seat(slot) => {
            let outer = two && slot >= RING;
            let j = if outer { slot - RING } else { slot };
            let side = if j % 2 == 0 { "left" } else { "right" };
            json!({"spot": "seat", "slot": slot, "ring": u8::from(outer), "side": side})
        }
    }
}

/// The cards round the table, and the lines between the seats.
pub(super) fn draw(f: &Frame, t: &Template, cards: &[Pick], links: &[&Rec], mut data: Map<String, Value>) -> Drawn {
    let field = match &t.x {
        Axis::Order { field } => field.as_str(),
        _ => "fields.seat",
    };
    let cap = t.limits.cards.min(SEATS_MAX);
    let spots = spots(cards, field, cap);
    let two = spots.iter().any(|s| matches!(s, Some(Spot::Seat(slot)) if *slot >= RING));
    let (l, top, r, bottom) = inner(f);
    let centre = ((l + r) / 2, (top + bottom) / 2 - if two { TWO_LIFT } else { ONE_LIFT });

    // The seats by slot, then the owner, then the summary.
    let mut order: Vec<(Spot, usize)> = spots.iter().enumerate().filter_map(|(k, s)| s.map(|s| (s, k))).collect();
    order.sort_by_key(|(s, _)| match s {
        Spot::Seat(slot) => (0, *slot),
        Spot::Head => (1, 0),
        Spot::Middle => (2, 0),
    });
    let seated = order.iter().filter(|(s, _)| matches!(s, Spot::Seat(_))).count();
    let hidden = cards.iter().zip(&spots).filter(|(p, s)| s.is_none() && seat_of(p.rec, field).is_some_and(|v| v >= 0.0)).count();
    data.insert("rings".into(), json!(if two { 2 } else { 1 }));
    data.insert("seats".into(), json!(seated));
    if hidden > 0 {
        data.insert("hidden".into(), json!(hidden));
    }

    let mut nodes = Vec::new();
    let mut drawn: Vec<(&str, &Pick, Place)> = Vec::new();
    for (spot, k) in order {
        let p = &cards[k];
        let place = place_of(spot, centre, two);
        let mut node = card_node(f, t, p, Map::new(), place);
        if let Some(Value::Object(ext)) = node.rest.get_mut("rapp") {
            if let Some(Value::Object(d)) = ext.get_mut("data") {
                d.insert("ring".into(), spot_data(spot, two));
            }
        }
        nodes.push(node);
        if let Some(k) = p.key {
            drawn.push((k, p, place));
        }
    }

    let edges = match &t.edges {
        Some(rule) => lines(f, rule.label.as_deref(), &drawn, links),
        // Only a template with `edges` draws them (A7).
        None => Vec::new(),
    };
    Drawn { data, nodes, edges, error: None }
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

        // Thirteen: twelve are drawn, the thirteenth is not.
        let d = run(&table(13));
        for i in 0..12 {
            assert_eq!((seat_node(&d, i).width, seat_node(&d, i).height), (SEAT_W, SEAT_H), "seat {i}");
        }
        assert!(d.scene.node("rt/k/seat:d12").is_none());
        let data = &ext(frame(&d))["data"];
        assert_eq!((data["seats"].clone(), data["hidden"].clone(), data["count"].clone()), (json!(12), json!(1), json!(15)));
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
        for n in [0, 1, 6, 7, 12] {
            let d = run(&table(n));
            let f = frame(&d);
            let me = node(&d, "rt/k/me");
            assert_eq!(centre(me).0, f.x + f.width / 2, "{n} seats");
            assert_eq!((me.width, me.height), (SEAT_W, SEAT_H));
            for i in 0..n.min(12) {
                assert!(seat_node(&d, i).y < me.y, "{n} seats: seat {i} is not above the owner");
            }
        }
    }

    #[test]
    fn summary_sits_in_the_middle() {
        for n in [1, 6, 7, 12] {
            let d = run(&table(n));
            let f = frame(&d);
            let s = node(&d, "rt/k/summary");
            assert_eq!((s.width, s.height), (SUMMARY_W, SUMMARY_H));
            assert_eq!(centre(s).0, f.x + f.width / 2);
            let seats: Vec<(i64, i64)> = (0..n.min(12)).map(|i| centre(seat_node(&d, i))).collect();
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
        for n in 0..=13 {
            let d = run(&table(n));
            let f = frame(&d);
            let (l, t, r, b) = inner(&frame_of_node(f));
            let cards: Vec<&Node> = d.scene.nodes.iter().filter(|n| n.role() == Some("card")).collect();
            assert_eq!(cards.len() as i64, 2 + n.min(12));
            for (i, a) in cards.iter().enumerate() {
                assert!(a.x >= l && a.y >= t && a.x + a.width <= r && a.y + a.height <= b, "{n}: {} {:?}", a.id, (a.x, a.y));
                for c in &cards[i + 1..] {
                    let apart = a.x + a.width + 16 <= c.x || c.x + c.width + 16 <= a.x || a.y + a.height + 16 <= c.y || c.y + c.height + 16 <= a.y;
                    assert!(apart, "{n}: {} and {} overlap", a.id, c.id);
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
