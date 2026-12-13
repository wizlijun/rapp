//! Which records a container shows (canvas spec §9), the first step of the derivation: the
//! cards, the relations among them, and the lanes of a category axis. Positions are the next
//! step's business (A11).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::doc::{Filter, Frame, Rec};
use crate::template::{canon, path_value, Axis, Template, Unit};

/// One card: the record it shows, its node id (§7.3) and the record's `key`, if it has one.
pub(crate) struct Pick<'a> {
    pub rec: &'a Rec,
    /// `<container>/r/<record id>`, or `<container>/k/<key>` when the unit is `key`.
    pub node: String,
    pub key: Option<&'a str>,
}

pub(crate) struct Selected<'a> {
    /// From the earliest to the latest, by `(at, id)`.
    pub cards: Vec<Pick<'a>>,
    /// The relation records the container may draw, by `(at, id)`; whether both ends are
    /// cards is for the caller to see.
    pub links: Vec<&'a Rec>,
}

/// The time it is, and the moment to show the records as of (`--at`), if one was asked for.
pub(crate) struct When {
    pub now: u64,
    pub at: Option<u64>,
}

/// One lane of a category axis.
pub(crate) struct Lane {
    /// As the template or the first card wrote it; `""` for the lane of cards without the field.
    pub value: Value,
    /// The canonical string (A12): the lane's part of the node id.
    pub id_part: String,
    pub label: String,
    pub count: usize,
}

/// The label of the lane of cards that do not have the field.
const NONE_LABEL: &str = "（无）";

fn at(r: &Rec) -> u64 {
    r.get("at").and_then(Value::as_u64).unwrap_or(0)
}

fn seq(r: &Rec) -> u64 {
    r.get("seq").and_then(Value::as_u64).unwrap_or(0)
}

fn str_of<'a>(r: &'a Rec, k: &str) -> Option<&'a str> {
    r.get(k).and_then(Value::as_str)
}

fn id(r: &Rec) -> &str {
    str_of(r, "id").unwrap_or_default()
}

/// Which of two records of one key is the latest: by `at`, then `seq`, then `id`.
fn newness(r: &Rec) -> (u64, u64, &str) {
    (at(r), seq(r), id(r))
}

fn gone(r: &Rec) -> bool {
    r.get("gone").and_then(Value::as_bool) == Some(true)
}

/// `list` holds `v`, an empty list holding everything.
fn allows(list: &[String], v: Option<&str>) -> bool {
    list.is_empty() || v.is_some_and(|v| list.iter().any(|l| l == v))
}

/// The cards and relations of one container (the order of the steps is §9's, as the plan
/// numbers them).
pub(crate) fn select<'a>(frame: &Frame, filter: &Filter, t: &Template, records: &'a [Rec], scope: &str, when: &When) -> Selected<'a> {
    // 0. As of `when.at`; of the records sharing an id, the one with the larger seq.
    let mut by_id: BTreeMap<&str, &'a Rec> = BTreeMap::new();
    for r in records.iter().filter(|r| when.at.is_none_or(|w| at(r) <= w)) {
        match by_id.get(id(r)) {
            Some(had) if seq(had) >= seq(r) => {}
            _ => {
                by_id.insert(id(r), r);
            }
        }
    }
    let ours = |r: &Rec| str_of(r, "scope") == Some(scope) && allows(&filter.layers, str_of(r, "layer"));
    let (links, cards): (Vec<&'a Rec>, Vec<&'a Rec>) = by_id.into_values().filter(|r| ours(r)).partition(|r| r.contains_key("link"));

    // 1. The card records the container asks for.
    let kinds = if filter.kind.is_empty() { &t.needs.kind } else { &filter.kind };
    let classes = if filter.class.is_empty() { &t.needs.class } else { &filter.class };
    let cards = cards.into_iter().filter(|r| {
        allows(kinds, str_of(r, "kind"))
            && allows(classes, str_of(r, "src"))
            && filter.key.as_deref().is_none_or(|p| str_of(r, "key").is_some_and(|k| k.starts_with(p)))
    });

    // 2. One card per key: its latest record. A record with no key is a card of its own.
    let mut picks: Vec<Pick<'a>> = Vec::new();
    match t.unit {
        Unit::Record => picks.extend(cards.map(|r| Pick { rec: r, node: format!("{}/r/{}", frame.id, id(r)), key: str_of(r, "key") })),
        Unit::Key => {
            let mut latest: BTreeMap<&str, &'a Rec> = BTreeMap::new();
            for r in cards {
                let Some(k) = str_of(r, "key") else {
                    picks.push(Pick { rec: r, node: format!("{}/r/{}", frame.id, id(r)), key: None });
                    continue;
                };
                if latest.get(k).is_none_or(|had| newness(r) > newness(had)) {
                    latest.insert(k, r);
                }
            }
            picks.extend(latest.into_iter().map(|(k, r)| Pick { rec: r, node: format!("{}/k/{k}", frame.id), key: Some(k) }));
        }
    }

    // 3. Gone. 4. where. 5. The time window.
    let base = when.at.unwrap_or(when.now);
    let wanted = |r: &Rec| {
        !gone(r)
            && filter.where_.iter().all(|(k, vs)| {
                let v = r.get("fields").and_then(|f| f.get(k)).map(canon);
                v.is_some_and(|v| vs.iter().any(|w| canon(w) == v))
            })
            && filter.from.is_none_or(|f| at(r) >= f)
            && filter.to.is_none_or(|t| at(r) <= t)
            && filter.last.is_none_or(|l| at(r) >= base.saturating_sub(l))
    };
    picks.retain(|p| wanted(p.rec));
    picks.sort_by(|a, b| (at(a.rec), id(a.rec)).cmp(&(at(b.rec), id(b.rec))));

    // 6. The relations.
    let rels = t.edges.as_ref().map(|e| e.rel.as_slice()).unwrap_or_default();
    let mut links: Vec<&'a Rec> = links
        .into_iter()
        .filter(|r| !gone(r) && allows(rels, r.get("link").and_then(|l| l.get("rel")).and_then(Value::as_str)))
        .collect();
    links.sort_by(|a, b| (at(a), id(a)).cmp(&(at(b), id(b))));

    Selected { cards: picks, links }
}

/// The value a card has on a category axis's field; none when it is missing, null or `""`
/// (A12: those cards share the lane 「（无）」).
fn value_on<'a>(field: &str, rec: &'a Rec) -> Option<&'a Value> {
    path_value(rec, field).filter(|v| !v.is_null() && v.as_str() != Some(""))
}

/// The lane a record falls in: the `id_part` of its lane, `""` when it lacks the field or the
/// axis is not a category one.
pub(crate) fn lane_of(axis: &Axis, rec: &Rec) -> String {
    match axis {
        Axis::Category { field, .. } => value_on(field, rec).map(canon).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The lanes of a category axis (A12): every listed value in its order, cards or not; then the
/// values the cards have that are not listed, by first appearance (earliest `at`, then the
/// value); last the lane of the cards without the field. Other axes have no lanes.
pub(crate) fn lanes(axis: &Axis, cards: &[Pick]) -> Vec<Lane> {
    let Axis::Category { field, values, labels } = axis else { return Vec::new() };
    let label = |part: &str| labels.get(part).cloned().unwrap_or_else(|| part.to_string());
    let mut out: Vec<Lane> = Vec::new();
    for v in values {
        let part = canon(v);
        // A listed `""` is the lane of the cards without the field, and that one comes last.
        if !part.is_empty() && !out.iter().any(|l| l.id_part == part) {
            out.push(Lane { value: v.clone(), label: label(&part), id_part: part, count: 0 });
        }
    }
    let listed = out.len();
    // Unlisted values by their canonical string: (first at, the value as it came then, count).
    let mut more: BTreeMap<String, (u64, Value, usize)> = BTreeMap::new();
    let mut missing = 0;
    for p in cards {
        let Some(v) = value_on(field, p.rec) else {
            missing += 1;
            continue;
        };
        let part = canon(v);
        if let Some(l) = out[..listed].iter_mut().find(|l| l.id_part == part) {
            l.count += 1;
            continue;
        }
        let e = more.entry(part).or_insert_with(|| (at(p.rec), v.clone(), 0));
        if at(p.rec) < e.0 {
            (e.0, e.1) = (at(p.rec), v.clone());
        }
        e.2 += 1;
    }
    let mut more: Vec<_> = more.into_iter().collect();
    more.sort_by(|(pa, (aa, ..)), (pb, (ab, ..))| (aa, pa).cmp(&(ab, pb)));
    for (part, (_, value, count)) in more {
        out.push(Lane { value, label: label(&part), id_part: part, count });
    }
    if missing > 0 {
        match out.iter_mut().find(|l| l.id_part.is_empty()) {
            Some(l) => l.count += missing,
            None => out.push(Lane { value: Value::String(String::new()), id_part: String::new(), label: NONE_LABEL.into(), count: missing }),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::{frame_of, Canvas, Source};
    use crate::template::resolve;
    use serde_json::{json, Map};

    const RECORDS: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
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

    fn frame(id: &str) -> (Frame, Filter) {
        let c = Canvas::parse(SOURCE).unwrap();
        let f = frame_of(c.node(id).unwrap()).unwrap().unwrap();
        let Source::Gather(g) = f.source.clone() else { panic!("not gather") };
        (f, g)
    }

    fn template(name: &str) -> Template {
        resolve(name, &BTreeMap::new(), &BTreeMap::new(), &Map::new()).unwrap()
    }

    fn now() -> When {
        When { now: NOW, at: None }
    }

    fn rec(v: Value) -> Rec {
        v.as_object().cloned().unwrap()
    }

    fn nodes(s: &Selected) -> Vec<String> {
        s.cards.iter().map(|p| p.node.clone()).collect()
    }

    fn ids(s: &Selected) -> Vec<String> {
        s.cards.iter().map(|p| p.rec["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn example_c1_and_c2() {
        let rs = records();
        let (f1, g1) = frame("c1");
        let s = select(&f1, &g1, &template("lanes"), &rs, "rapp", &now());
        assert_eq!(nodes(&s), ["c1/r/250068177-1797150000-01", "c1/r/462920235-1797153600-01", "c1/r/250068177-1797157200-01"]);

        let (f2, g2) = frame("c2");
        let t2 = resolve("board", &BTreeMap::new(), &BTreeMap::new(), &f2.params).unwrap();
        let s = select(&f2, &g2, &t2, &rs, "rapp", &now());
        assert_eq!(nodes(&s), ["c2/k/item:RAPP-261213-02", "c2/k/item:RAPP-261213-01"]);
        assert_eq!(ids(&s), ["250068177-1797160100-01", "250068177-1797163600-01"]);
        assert_eq!(s.cards[0].key, Some("item:RAPP-261213-02"));
        assert_eq!(s.cards[1].rec["state"], "doing");
        assert_eq!(s.links.len(), 1);
        assert_eq!(s.links[0]["link"]["rel"], "depends");

        // Neither the free item nor the test run lands anywhere.
        for (f, g, t) in [(&f1, &g1, template("lanes")), (&f2, &g2, t2.clone())] {
            let s = select(f, g, &t, &rs, "rapp", &now());
            for id in ["250068177-1797164000-01", "250068177-1797100000-09"] {
                assert!(!ids(&s).iter().any(|i| i == id), "{} took {id}", f.id);
            }
        }
        // Even asked for by its own project, the free item is gone.
        let s = select(&f2, &Filter::default(), &t2, &rs, "free", &now());
        assert!(s.cards.is_empty());
    }

    #[test]
    fn unit_key_latest_and_gone() {
        let t = template("board");
        let (f, _) = frame("c2");
        let mk = |at: u64, state: &str, gone: bool| {
            let mut r = rec(json!({"id": format!("d-{at}-01"), "at": at, "scope": "p", "layer": "project",
                                   "kind": "item", "title": "t", "key": "item:a", "state": state}));
            if gone {
                r.insert("gone".into(), json!(true));
            }
            r
        };
        let rs = vec![mk(20, "doing", false), mk(30, "done", true), mk(10, "todo", false)];
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        assert!(s.cards.is_empty(), "{:?}", nodes(&s));

        let rs = vec![mk(20, "doing", false), mk(30, "done", false), mk(10, "todo", false)];
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        assert_eq!(nodes(&s), ["c2/k/item:a"]);
        assert_eq!(s.cards[0].rec["at"], 30);

        // Same at: the larger seq wins, then the larger id.
        let mut a = mk(30, "doing", false);
        a.insert("seq".into(), json!(5));
        let mut b = mk(30, "done", false);
        b.insert("id".into(), json!("d-30-02"));
        b.insert("seq".into(), json!(4));
        let both = [b.clone(), a.clone()];
        let s = select(&f, &Filter::default(), &t, &both, "p", &now());
        assert_eq!(s.cards[0].rec["state"], "doing");
        a.insert("seq".into(), json!(4));
        let both = [a, b];
        let s = select(&f, &Filter::default(), &t, &both, "p", &now());
        assert_eq!(s.cards[0].rec["id"], "d-30-02");

        // A record with no key is a card of its own, numbered by id.
        let rs = vec![rec(json!({"id": "d-5-01", "at": 5, "scope": "p", "layer": "project", "kind": "item", "title": "t"}))];
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        assert_eq!(nodes(&s), ["c2/r/d-5-01"]);
        assert_eq!(s.cards[0].key, None);
    }

    #[test]
    fn unit_record_skips_gone() {
        let (f, g) = frame("c1");
        let rs = vec![
            rec(json!({"id": "d-1797160000-01", "at": 1797160000u64, "scope": "rapp", "layer": "project",
                       "kind": "delivery", "title": "a", "gone": true})),
            rec(json!({"id": "d-1797160001-01", "at": 1797160001u64, "scope": "rapp", "layer": "project",
                       "kind": "delivery", "title": "b"})),
        ];
        let s = select(&f, &g, &template("lanes"), &rs, "rapp", &now());
        assert_eq!(nodes(&s), ["c1/r/d-1797160001-01"]);
    }

    #[test]
    fn filters_and_window() {
        let rs = records();
        let lanes = template("lanes");
        let (f1, g1) = frame("c1");
        let base = Filter { layers: vec![], kind: vec![], ..Filter::default() };

        // layers: personal records drop out.
        let mut extra = rs.clone();
        extra.push(rec(json!({"id": "p-1797162000-01", "at": 1797162000u64, "scope": "rapp", "layer": "personal",
                              "kind": "delivery", "title": "mine", "src": "code"})));
        let s = select(&f1, &base, &lanes, &extra, "rapp", &now());
        assert_eq!(s.cards.len(), 4);
        let s = select(&f1, &Filter { layers: vec!["project".into()], ..base.clone() }, &lanes, &extra, "rapp", &now());
        assert_eq!(s.cards.len(), 3);

        // kind on the container overrides the template's needs.kind.
        let s = select(&f1, &Filter { kind: vec!["milestone".into()], ..base.clone() }, &lanes, &rs, "rapp", &now());
        assert_eq!(ids(&s), ["250068177-1797157200-01"]);

        // class: only src == code; a record with no src is out.
        let s = select(&f1, &Filter { class: vec!["code".into()], ..base.clone() }, &lanes, &rs, "rapp", &now());
        assert_eq!(ids(&s), ["250068177-1797150000-01", "462920235-1797153600-01"]);

        // key prefix: a record with no key is out.
        let s = select(&f1, &Filter { key: Some("task:".into()), ..base.clone() }, &lanes, &rs, "rapp", &now());
        assert_eq!(ids(&s), ["250068177-1797150000-01"]);

        // where, canonically: only the item with priority High.
        let board = template("board");
        let (f2, _) = frame("c2");
        let mut w = BTreeMap::new();
        w.insert("priority".to_string(), vec![json!("High")]);
        let s = select(&f2, &Filter { where_: w, ..base.clone() }, &board, &rs, "rapp", &now());
        assert_eq!(nodes(&s), ["c2/k/item:RAPP-261213-01"]);
        let mut w = BTreeMap::new();
        w.insert("tests".to_string(), vec![json!("400"), json!(1)]);
        let kinds = Filter { kind: vec!["testrun".into()], ..base.clone() };
        let s = select(&f2, &Filter { where_: w, ..kinds.clone() }, &board, &rs, "rapp", &now());
        assert_eq!(nodes(&s), ["c2/k/testrun:main"]);

        // last: within the hour before now.
        let s = select(&f1, &Filter { last: Some(3_600), ..base.clone() }, &lanes, &rs, "rapp", &When { now: 1_797_158_000, at: None });
        assert_eq!(ids(&s), ["250068177-1797157200-01"]);

        // from and to are both inclusive.
        let s = select(&f1, &Filter { from: Some(1_797_153_600), to: Some(1_797_157_200), ..base.clone() }, &lanes, &rs, "rapp", &now());
        assert_eq!(ids(&s), ["462920235-1797153600-01", "250068177-1797157200-01"]);

        // As of a moment: what came after is not there yet, last counts back from it.
        let s = select(&f1, &g1, &lanes, &rs, "rapp", &When { now: NOW, at: Some(1_797_155_000) });
        assert_eq!(ids(&s), ["250068177-1797150000-01", "462920235-1797153600-01"]);
        let s = select(&f2, &Filter::default(), &board, &rs, "rapp", &When { now: NOW, at: Some(1_797_161_000) });
        assert_eq!(nodes(&s), ["c2/k/item:RAPP-261213-01", "c2/k/item:RAPP-261213-02"]);
        assert_eq!(s.cards[0].rec["state"], "todo", "as of then, item 01 was still to do");
        assert_eq!(s.links.len(), 1);
        let s = select(&f2, &Filter::default(), &board, &rs, "rapp", &When { now: NOW, at: Some(1_797_160_100) });
        assert!(s.links.is_empty());

        // The same id twice: the larger seq wins.
        let mut twice = rs.clone();
        let mut newer = rs[0].clone();
        newer.insert("title".into(), json!("改过的"));
        newer.insert("seq".into(), json!(20));
        twice.push(newer);
        let s = select(&f1, &g1, &lanes, &twice, "rapp", &now());
        assert_eq!(s.cards.len(), 3);
        assert_eq!(s.cards[0].rec["title"], "改过的");
    }

    #[test]
    fn links_follow_the_edge_rule() {
        let rs = records();
        let (f2, g2) = frame("c2");
        let mut t = template("board");
        t.edges.as_mut().unwrap().rel = vec!["blocks".into()];
        assert!(select(&f2, &g2, &t, &rs, "rapp", &now()).links.is_empty());
        t.edges.as_mut().unwrap().rel.clear();
        assert_eq!(select(&f2, &g2, &t, &rs, "rapp", &now()).links.len(), 1);
        let personal = Filter { layers: vec!["personal".into()], ..g2.clone() };
        assert!(select(&f2, &personal, &t, &rs, "rapp", &now()).links.is_empty());
        let mut gone = rs.clone();
        gone[6].insert("gone".into(), json!(true));
        assert!(select(&f2, &g2, &t, &gone, "rapp", &now()).links.is_empty());
    }

    fn risk(id: &str, at: u64, prob: Option<Value>) -> Rec {
        let mut r = rec(json!({"id": id, "at": at, "scope": "p", "layer": "project", "kind": "risk", "title": id, "key": format!("risk:{id}")}));
        if let Some(p) = prob {
            r.insert("fields".into(), json!({"prob": p}));
        }
        r
    }

    fn lane_parts(ls: &[Lane]) -> Vec<(String, String, usize)> {
        ls.iter().map(|l| (l.id_part.clone(), l.label.clone(), l.count)).collect()
    }

    #[test]
    fn category_values_compare_canonically() {
        let t = template("risk");
        let (f, _) = frame("c2");
        let mut rs = vec![risk("a", 10, Some(json!(3))), risk("b", 20, Some(json!("3"))), risk("c", 30, None)];
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        assert_eq!(s.cards.len(), 3);
        let ls = lanes(&t.x, &s.cards);
        let parts: Vec<_> = ls.iter().map(|l| l.id_part.as_str()).collect();
        assert_eq!(parts, ["1", "2", "3", "4", "5", ""]);
        assert_eq!(ls[2].count, 2);
        assert_eq!(ls[2].value, json!(3));
        assert_eq!(ls[0].count, 0);
        assert_eq!((ls[5].label.as_str(), ls[5].count, &ls[5].value), ("（无）", 1, &json!("")));
        assert_eq!(lane_of(&t.x, s.cards[1].rec), "3");
        assert_eq!(lane_of(&t.x, s.cards[2].rec), "");

        rs.push(risk("d", 5, Some(json!(7))));
        rs.push(risk("e", 6, Some(json!(3.0))));
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        let ls = lanes(&t.x, &s.cards);
        let parts: Vec<_> = ls.iter().map(|l| l.id_part.as_str()).collect();
        assert_eq!(parts, ["1", "2", "3", "4", "5", "7", ""]);
        assert_eq!((ls[2].count, ls[5].count, ls[5].label.as_str()), (3, 1, "7"));
        assert_eq!(ls[5].value, json!(7));

        // No values: the lanes come in the order their first card came.
        let lanes_t = template("lanes");
        let (f1, _) = frame("c1");
        let by = |id: &str, at: u64, name: &str| {
            rec(json!({"id": id, "at": at, "scope": "p", "layer": "project", "kind": "delivery", "title": id, "by": {"name": name}}))
        };
        let rs = vec![by("a", 30, "乙"), by("b", 10, "丙"), by("c", 20, "甲"), by("d", 40, "丙"), by("e", 10, "乙")];
        let s = select(&f1, &Filter::default(), &lanes_t, &rs, "p", &now());
        assert_eq!(
            lane_parts(&lanes(&lanes_t.y, &s.cards)),
            [("丙".into(), "丙".into(), 2), ("乙".into(), "乙".into(), 2), ("甲".into(), "甲".into(), 1)]
        );
        // Labels apply to listed and unlisted values alike; other axes have no lanes.
        let ax = Axis::Category {
            field: "by.name".into(),
            values: vec![json!("甲")],
            labels: [("甲".to_string(), "老甲".to_string()), ("乙".to_string(), "老乙".to_string())].into(),
        };
        assert_eq!(
            lane_parts(&lanes(&ax, &s.cards)),
            [("甲".into(), "老甲".into(), 1), ("丙".into(), "丙".into(), 2), ("乙".into(), "老乙".into(), 2)]
        );
        assert!(lanes(&lanes_t.x, &s.cards).is_empty());
        assert!(lanes(&Axis::None, &s.cards).is_empty());
    }

    #[test]
    fn empty_value_is_the_none_lane() {
        let t = template("risk");
        let (f, _) = frame("c2");
        let rs = vec![risk("a", 10, Some(json!(""))), risk("b", 20, Some(json!(2))), risk("c", 30, None), risk("d", 40, Some(json!(9)))];
        let s = select(&f, &Filter::default(), &t, &rs, "p", &now());
        let ls = lanes(&t.x, &s.cards);
        // "" is not a lane of its own: it joins the cards without the field, last.
        assert_eq!(
            lane_parts(&ls),
            [
                ("1".into(), "1".into(), 0),
                ("2".into(), "2".into(), 1),
                ("3".into(), "3".into(), 0),
                ("4".into(), "4".into(), 0),
                ("5".into(), "5".into(), 0),
                ("9".into(), "9".into(), 1),
                ("".into(), "（无）".into(), 2)
            ]
        );
        assert_eq!(lane_of(&t.x, s.cards[0].rec), "");
        // A listed "" does not put the lane anywhere but last either.
        let ax = Axis::Category { field: "fields.prob".into(), values: vec![json!(""), json!(2)], labels: BTreeMap::new() };
        let parts: Vec<_> = lanes(&ax, &s.cards).iter().map(|l| (l.id_part.clone(), l.label.clone())).collect();
        assert_eq!(parts, [("2".into(), "2".into()), ("9".into(), "9".into()), ("".into(), "（无）".into())]);
    }
}
