//! The scene patch (canvas spec §10.1): what changed between two scenes, node by node and edge by
//! edge. Whole nodes are compared, so a card whose only change is its `rapp.live` is in the
//! patch too: the app adds `live` to both scenes before it compares them (D24).

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{json, Value};

use crate::doc::Canvas;

/// The patch from `prev` to `next`: `upsert` has what `next` has new or different, in its
/// order; `remove` the ids `prev` has and `next` does not, in `prev`'s order. The four lists
/// are always there; `seq` is `next`'s `rapp.seq`, 0 when it has none.
pub fn diff(prev: &Canvas, next: &Canvas) -> Value {
    let seq = next.rest.get("rapp").and_then(|r| r.get("seq")).and_then(Value::as_u64).unwrap_or(0);
    let (up_nodes, gone_nodes) = changes(&prev.nodes, &next.nodes, |n| &n.id);
    let (up_edges, gone_edges) = changes(&prev.edges, &next.edges, |e| &e.id);
    json!({
        "v": 1,
        "seq": seq,
        "upsert": {"nodes": up_nodes, "edges": up_edges},
        "remove": {"nodes": gone_nodes, "edges": gone_edges},
    })
}

fn changes<T: Serialize>(prev: &[T], next: &[T], id: impl Fn(&T) -> &String) -> (Vec<Value>, Vec<String>) {
    let json = |t: &T| serde_json::to_value(t).expect("a canvas is plain JSON");
    let before: BTreeMap<&String, Value> = prev.iter().map(|t| (id(t), json(t))).collect();
    let upsert = next.iter().map(|t| (id(t), json(t))).filter(|(k, v)| before.get(k) != Some(v)).map(|(_, v)| v).collect();
    let now: BTreeSet<&String> = next.iter().map(&id).collect();
    let remove = prev.iter().map(&id).filter(|k| !now.contains(k)).cloned().collect();
    (upsert, remove)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::check_patch;

    const SCENE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas");
    const PATCH: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/patch.json");

    fn scene() -> Canvas {
        Canvas::parse(SCENE).unwrap()
    }

    fn ids(v: &Value) -> Vec<&str> {
        v.as_array().unwrap().iter().map(|n| n["id"].as_str().or(n.as_str()).unwrap()).collect()
    }

    fn empty(p: &Value, part: &str, k: &str) -> bool {
        p[part][k].as_array().unwrap().is_empty()
    }

    #[test]
    fn diff_of_the_example_patch() {
        let prev = scene();
        let patch: Value = serde_json::from_str(PATCH).unwrap();
        let mut next = prev.clone();
        for n in patch["upsert"]["nodes"].as_array().unwrap() {
            let slot = next.nodes.iter_mut().find(|m| m.id == n["id"]).unwrap();
            *slot = serde_json::from_value(n.clone()).unwrap();
        }
        next.rest.get_mut("rapp").unwrap()["seq"] = json!(10);

        let p = diff(&prev, &next);
        let mut got = ids(&p["upsert"]["nodes"]);
        let mut want = ids(&patch["upsert"]["nodes"]);
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want);
        for n in p["upsert"]["nodes"].as_array().unwrap() {
            let w = patch["upsert"]["nodes"].as_array().unwrap().iter().find(|m| m["id"] == n["id"]).unwrap();
            assert_eq!(n, w);
        }
        assert!(empty(&p, "upsert", "edges") && empty(&p, "remove", "nodes") && empty(&p, "remove", "edges"));
        assert_eq!(p["seq"], json!(10));
        assert_eq!(p["v"], json!(1));
        assert_eq!(check_patch(&p), Vec::<String>::new());
    }

    #[test]
    fn diff_lists_removed() {
        let prev = scene();
        let mut next = prev.clone();
        next.nodes.retain(|n| n.id != "c2/k/item:RAPP-261213-02");
        next.edges.clear();
        let p = diff(&prev, &next);
        assert_eq!(p["remove"]["nodes"], json!(["c2/k/item:RAPP-261213-02"]));
        assert_eq!(p["remove"]["edges"], json!(["c2/l/250068177-1797160200-01"]));
        assert!(empty(&p, "upsert", "nodes") && empty(&p, "upsert", "edges"));
        assert_eq!(p["seq"], json!(9));
        assert_eq!(check_patch(&p), Vec::<String>::new());
    }

    #[test]
    fn diff_sees_live_change_only() {
        let id = "c2/k/item:RAPP-261213-01";
        let with_live = |state: Option<&str>| {
            let mut c = scene();
            let n = c.nodes.iter_mut().find(|n| n.id == id).unwrap();
            if let Some(s) = state {
                n.rest.get_mut("rapp").unwrap()["live"] = json!({"state": s, "name": "Mac 上的 Host"});
            }
            c
        };
        let (working, blocked, none) = (with_live(Some("working")), with_live(Some("blocked")), with_live(None));
        let old = working.node(id).unwrap();
        for next in [&blocked, &none] {
            let p = diff(&working, next);
            assert_eq!(ids(&p["upsert"]["nodes"]), [id]);
            let n = &p["upsert"]["nodes"][0];
            assert_eq!((n["x"].as_i64(), n["y"].as_i64()), (Some(old.x), Some(old.y)));
            assert!(empty(&p, "upsert", "edges") && empty(&p, "remove", "nodes") && empty(&p, "remove", "edges"));
        }
        assert_eq!(diff(&working, &blocked)["upsert"]["nodes"][0]["rapp"]["live"]["state"], json!("blocked"));
        assert!(diff(&working, &none)["upsert"]["nodes"][0]["rapp"].get("live").is_none());
    }

    #[test]
    fn same_scene_empty_patch() {
        let a = scene();
        let p = diff(&a, &a);
        for part in ["upsert", "remove"] {
            for k in ["nodes", "edges"] {
                assert!(empty(&p, part, k), "{part}.{k}");
            }
        }
        let mut bare = a.clone();
        bare.rest.clear();
        assert_eq!(diff(&a, &bare)["seq"], json!(0));
    }
}
