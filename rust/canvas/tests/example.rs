//! The derivation against the hand-written example scene (canvas spec §7.3): the same nodes,
//! edges, roles, texts and tones. The example only shows the format, so positions are checked
//! by their properties, not their numbers.

use std::collections::{BTreeMap, BTreeSet};

use rapp_canvas::bundle::{Bundle, SourceFile};
use rapp_canvas::schema::check_canvas;
use rapp_canvas::{derive, Canvas, Input, Node, Rec};
use serde_json::{json, Value};

const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
const SCENE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas");
const RECORDS: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");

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

fn at(v: &Value, path: &[&str]) -> Value {
    let mut v = v;
    for p in path {
        match v.get(*p) {
            Some(next) => v = next,
            None => return Value::Null,
        }
    }
    v.clone()
}

fn inside(n: &Node, f: &Node) -> bool {
    n.x >= f.x && n.y >= f.y && n.x + n.width <= f.x + f.width && n.y + n.height <= f.y + f.height
}

#[test]
fn progress_example_matches_in_shape() {
    let bundle = Bundle {
        source: SourceFile { path: "canvas/progress.canvas".into(), text: SOURCE.into() },
        templates: BTreeMap::new(),
        files: BTreeMap::new(),
        modified: BTreeMap::new(),
        unreadable: BTreeMap::new(),
    };
    let rs = records();
    let d = derive(&Input { bundle: &bundle, records: &rs, scope: "rapp", now: 1_797_164_000, at: None });
    assert!(d.problems.is_empty(), "{:?}", d.problems);
    let scene = &d.scene;
    let want = Canvas::parse(SCENE).unwrap();
    let source = Canvas::parse(SOURCE).unwrap();

    // The same nodes and edges.
    let ids = |c: &Canvas| c.nodes.iter().map(|n| n.id.clone()).collect::<BTreeSet<_>>();
    assert_eq!(ids(scene), ids(&want));
    assert_eq!(scene.nodes.len(), want.nodes.len());
    let edges: Vec<_> = scene.edges.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(edges, ["c2/l/250068177-1797160200-01"]);
    let (e, w) = (&scene.edges[0], &want.edges[0]);
    assert_eq!((&e.from_node, &e.to_node, &e.rest["label"]), (&w.from_node, &w.to_node, &w.rest["label"]));

    // Roles, ids, texts and tones, node by node.
    for w in &want.nodes {
        let n = scene.node(&w.id).unwrap();
        let (nv, wv) = (serde_json::to_value(n).unwrap(), serde_json::to_value(w).unwrap());
        assert_eq!(nv["type"], wv["type"], "{}", w.id);
        for k in ["role", "frame", "record", "key", "axis", "value"] {
            assert_eq!(at(&nv, &["rapp", k]), at(&wv, &["rapp", k]), "{} rapp.{k}", w.id);
        }
        match w.role() {
            Some("card") => {
                for k in ["title", "sub", "badge"] {
                    assert_eq!(at(&nv, &["rapp", "data", k]), at(&wv, &["rapp", "data", k]), "{} data.{k}", w.id);
                }
                assert_eq!(at(&nv, &["rapp", "style", "tone"]), at(&wv, &["rapp", "style", "tone"]), "{} tone", w.id);
                assert_eq!(nv.get("color"), wv.get("color"), "{} color", w.id);
                assert!(at(&nv, &["rapp", "style", "fresh"]).is_null(), "no fresh in segment 2 (A8)");
            }
            Some("lane") => {
                for k in ["label", "count", "limit"] {
                    assert_eq!(at(&nv, &["rapp", "data", k]), at(&wv, &["rapp", "data", k]), "{} data.{k}", w.id);
                }
            }
            _ => {}
        }
    }
    assert_eq!(at(&scene.node("c2/x/doing").unwrap().rest["rapp"], &["data", "limit"]), json!(3));

    // Frames and the text stay where the source has them.
    for id in ["c1", "c2", "t1"] {
        let (n, s) = (scene.node(id).unwrap(), source.node(id).unwrap());
        assert_eq!((n.x, n.y, n.width, n.height), (s.x, s.y, s.width, s.height), "{id}");
    }
    assert_eq!(scene.node("t1"), source.node("t1"));
    let data = |id: &str| scene.node(id).unwrap().ext().unwrap()["data"].clone();
    assert_eq!(data("c1")["count"], 3);
    assert_eq!(data("c1")["latest"], 1_797_157_200);
    assert_eq!(data("c1")["x"]["axis"], "time");
    assert_eq!(data("c2")["count"], 2);
    assert_eq!(data("c2")["latest"], 1_797_163_600);

    // Every lane and card sits in its frame.
    for n in &scene.nodes {
        if let Some(f) = n.ext().and_then(|e| e.get("frame")).and_then(Value::as_str) {
            assert!(inside(n, scene.node(f).unwrap()), "{} is outside {f}", n.id);
        }
    }
    // c1: cards left to right by at; lanes top to bottom in the order they first came.
    let c1 = ["c1/r/250068177-1797150000-01", "c1/r/462920235-1797153600-01", "c1/r/250068177-1797157200-01"];
    let xs: Vec<i64> = c1.iter().map(|id| scene.node(id).unwrap().x).collect();
    // Not one spot any more (review fix): in time order, the first left of the last. Cards 1 h
    // apart on a 5-week axis are under a pixel apart, so neighbours may still share an x.
    assert!(xs.windows(2).all(|p| p[0] <= p[1]) && xs[0] < xs[2], "{xs:?}");
    let ys: Vec<i64> = ["c1/y/Mac 上的 Host", "c1/y/Windows 上的 Host", "c1/y/你"].iter().map(|id| scene.node(id).unwrap().y).collect();
    assert!(ys.windows(2).all(|p| p[0] < p[1]), "{ys:?}");
    // c2: lanes left to right as the template lists them; each card in its lane.
    let lane = |v: &str| scene.node(&format!("c2/x/{v}")).unwrap();
    let lx: Vec<i64> = ["todo", "doing", "review", "done"].iter().map(|v| lane(v).x).collect();
    assert!(lx.windows(2).all(|p| p[0] < p[1]), "{lx:?}");
    for (card, v) in [("c2/k/item:RAPP-261213-02", "todo"), ("c2/k/item:RAPP-261213-01", "doing")] {
        let (c, l) = (scene.node(card).unwrap(), lane(v));
        assert!(c.x >= l.x && c.x + c.width <= l.x + l.width, "{card} is not in {v}");
    }
    // Each card names its lanes by value, on the category axes only (not in the hand-written
    // example: exports read it).
    let lanes = [
        ("c1/r/250068177-1797150000-01", json!({"y": "Mac 上的 Host"})),
        ("c1/r/462920235-1797153600-01", json!({"y": "Windows 上的 Host"})),
        ("c1/r/250068177-1797157200-01", json!({"y": "你"})),
        ("c2/k/item:RAPP-261213-02", json!({"x": "todo"})),
        ("c2/k/item:RAPP-261213-01", json!({"x": "doing"})),
    ];
    for (card, want) in lanes {
        assert_eq!(scene.node(card).unwrap().ext().unwrap()["data"]["lane"], want, "{card}");
    }

    // The scene's own header, its shape, and no live anywhere.
    assert_eq!(scene.rest["rapp"], json!({"v": 1, "kind": "scene", "from": "canvas/progress.canvas", "at": 1797164000, "seq": 9}));
    let v = scene.to_value();
    assert_eq!(check_canvas(&v), Vec::<String>::new());
    assert!(scene.nodes.iter().all(|n| n.ext().is_none_or(|e| !e.contains_key("live"))));

    // For the gate's real JSON Schema check (Task 15).
    std::fs::write(concat!(env!("CARGO_TARGET_TMPDIR"), "/progress.scene.canvas"), serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
