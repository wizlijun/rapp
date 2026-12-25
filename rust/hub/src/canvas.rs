//! The canvas on the phone (canvas spec §9, D27, D30): `canvas_derive` and `canvas_diff` run the derivation here, on
//! this device, with the same `rapp-canvas` the commands link; `canvas_list`, `canvas_files`, `project_file` and
//! `canvas_place` ask device `id`, which has the repo, for its canvases and their files, or to move a container.
//!
//! `{"cmd":"canvas_derive","bundle","records","scope","now","at"?}` answers `{"event":"canvas_derive","scene","problems"}`;
//! `{"cmd":"canvas_diff","prev","next"}` answers `{"event":"canvas_diff","patch"}`. The four that ask a device answer an
//! event of the same name with its reply, `ok` left out, or `unsupported` from a device older than the canvas.

use crate::host_profile::failure;
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_canvas::bundle::Bundle;
use rapp_canvas::{derive, Canvas, Input, Rec};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) async fn command(hub: &Arc<Hub>, cmd: &str, v: &Value) -> Result<Value> {
    match cmd {
        // The derivation may take a while on a large canvas: off the event loop.
        "canvas_derive" | "canvas_diff" => {
            let (cmd, v) = (cmd.to_string(), v.clone());
            let work = move || if cmd == "canvas_derive" { derive_event(&v) } else { diff_event(&v) };
            tokio::task::spawn_blocking(work).await.context("canvas")?
        }
        _ => {
            let id = v.get("id").and_then(Value::as_str).context("missing id")?;
            let op = op_of(cmd, v)?;
            let host = hub.host(id)?;
            answer(cmd, id, hub.request(&host, &op).await.map(|(_, r, _)| r))
        }
    }
}

/// `canvas_derive`: the scene of the bundle and the records, and what could not be drawn.
pub(crate) fn derive_event(v: &Value) -> Result<Value> {
    let bundle: Bundle = v.get("bundle").and_then(|b| serde_json::from_value(b.clone()).ok()).context("bad bundle")?;
    let now = secs(v, "now")?.context("missing now")?;
    let records: Vec<Rec> = match v.get("records") {
        None | Some(Value::Null) => Vec::new(),
        Some(r) => serde_json::from_value(r.clone()).ok().context("bad records")?,
    };
    let scope = v.get("scope").and_then(Value::as_str).unwrap_or("");
    let at = secs(v, "at")?;
    let d = derive(&Input { bundle: &bundle, records: &records, scope, now, at });
    let problems: Vec<Value> = d
        .problems
        .iter()
        .map(|p| match &p.node {
            Some(node) => json!({"node": node, "why": p.why}),
            None => json!({"why": p.why}),
        })
        .collect();
    Ok(json!({"event": "canvas_derive", "scene": d.scene.to_value(), "problems": problems}))
}

/// Seconds `k` of `v`, none when it is missing or null. Dart sends doubles: a fraction is cut off (toward zero); a negative
/// number or anything else is "bad <k>".
fn secs(v: &Value, k: &str) -> Result<Option<u64>> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => {
            let float = || n.as_f64().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f.trunc() as u64);
            n.as_u64().or_else(float).map(Some).with_context(|| format!("bad {k}"))
        }
    }
}

/// `canvas_diff`: what changes from scene `prev` to scene `next`.
pub(crate) fn diff_event(v: &Value) -> Result<Value> {
    let doc = |k: &str| -> Result<Canvas> {
        v.get(k).filter(|d| d.is_object()).and_then(|d| serde_json::from_value(d.clone()).ok()).with_context(|| format!("bad {k}"))
    };
    let (prev, next) = (doc("prev")?, doc("next")?);
    Ok(json!({"event": "canvas_diff", "patch": rapp_canvas::diff::diff(&prev, &next)}))
}

/// The request `cmd` sends to the device, from the command's fields.
pub(crate) fn op_of(cmd: &str, v: &Value) -> Result<Op> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from).with_context(|| format!("missing {k}"));
    let n = |k: &str| v.get(k).and_then(Value::as_i64).with_context(|| format!("missing {k}"));
    Ok(match cmd {
        "canvas_list" => Op::CanvasList { project: s("project")? },
        "canvas_files" => Op::CanvasFiles { project: s("project")?, file: s("file")?, digest: s("digest").ok() },
        "project_file" => Op::ProjectFile { project: s("project")?, path: s("path")? },
        "canvas_place" => Op::CanvasPlace {
            project: s("project")?,
            file: s("file")?,
            node: s("node")?,
            x: n("x")?,
            y: n("y")?,
            width: n("width")?,
            height: n("height")?,
        },
        _ => bail!("unknown cmd"),
    })
}

/// The device's reply to `cmd` as an event of the same name; a device that does not know the request is `unsupported`,
/// and any other failure is an error in `failure`'s words (`offline`…).
fn answer(cmd: &str, id: &str, r: Result<Value>) -> Result<Value> {
    match r {
        Ok(mut r) => {
            if let Some(o) = r.as_object_mut() {
                o.remove("ok");
                o.insert("event".into(), json!(cmd));
                o.insert("id".into(), json!(id));
            }
            Ok(r)
        }
        Err(e) if crate::res::why(&e) == "unknown op" => Ok(json!({"event": cmd, "id": id, "unsupported": true})),
        Err(e) => Err(anyhow::anyhow!(failure(&e))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_canvas::bundle::SourceFile;
    use std::collections::{BTreeMap, BTreeSet};

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const SCENE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas");
    const PATCH: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/patch.json");
    const RECORDS: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");

    fn bundle() -> Bundle {
        Bundle {
            source: SourceFile { path: "canvas/progress.canvas".into(), text: SOURCE.into() },
            templates: BTreeMap::new(),
            files: BTreeMap::new(),
            modified: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        }
    }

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

    #[test]
    fn derive_event_on_the_example() {
        let rs = records();
        assert_eq!(rs.last().unwrap()["seq"], json!(9));
        let cmd = json!({"cmd": "canvas_derive", "bundle": bundle(), "records": rs, "scope": "rapp", "now": 1_797_164_000u64});
        let ev = derive_event(&cmd).unwrap();
        assert_eq!(ev["event"], "canvas_derive");
        assert_eq!(ev["problems"], json!([]));
        let b = bundle();
        let direct = derive(&Input { bundle: &b, records: &rs, scope: "rapp", now: 1_797_164_000, at: None });
        let got: BTreeSet<&str> = ev["scene"]["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
        let want: BTreeSet<&str> = direct.scene.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(got.len() > 3, "{got:?}");
        assert_eq!(got, want);
        assert_eq!(ev["scene"], direct.scene.to_value());
    }

    /// The round table's default source, with the records the app feeds it, draws a seat for each Host, the owner, the
    /// summary and the lines between them.
    #[test]
    fn derive_event_on_the_round_table() {
        let b = Bundle {
            source: SourceFile { path: "canvas/roundtable.canvas".into(), text: rapp_canvas::ROUNDTABLE_SOURCE.into() },
            ..bundle()
        };
        let by = json!({"device": "250068177", "who": "program"});
        let mut rs = vec![
            json!({"id": "me", "kind": "seat", "key": "me", "title": "你", "fields": {"seat": -1}}),
            json!({"id": "summary", "kind": "summary", "key": "summary", "title": "都没事"}),
            json!({"id": "seat:a", "kind": "seat", "key": "seat:a", "title": "阿树", "text": "", "fields": {"seat": 0}}),
            json!({"id": "seat:b", "kind": "seat", "key": "seat:b", "title": "小布", "text": "理好了。", "fields": {"seat": 1}}),
            json!({"type": "link", "id": "line:a:b", "link": {"from": "seat:a", "to": "seat:b", "rel": "says"}}),
        ];
        for r in &mut rs {
            for (k, v) in [("v", json!(1)), ("at", json!(1_797_163_000u64)), ("scope", json!("~roundtable")), ("layer", json!("personal")), ("by", by.clone())] {
                r[k] = v;
            }
        }
        let cmd = json!({"cmd": "canvas_derive", "bundle": b, "records": rs, "scope": "~roundtable", "now": 1_797_164_000u64});
        let ev = derive_event(&cmd).unwrap();
        assert_eq!(ev["problems"], json!([]));
        let ids: Vec<&str> = ev["scene"]["nodes"].as_array().unwrap().iter().map(|n| n["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["rt", "rt/k/seat:a", "rt/k/seat:b", "rt/k/me", "rt/k/summary"]);
        let edges: Vec<&str> = ev["scene"]["edges"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
        assert_eq!(edges, ["rt/l/line:a:b"]);
    }

    #[test]
    fn derive_event_refusals() {
        let e = derive_event(&json!({"cmd": "canvas_derive", "bundle": bundle(), "records": []})).unwrap_err();
        assert_eq!(e.to_string(), "missing now");
        let e = derive_event(&json!({"cmd": "canvas_derive", "bundle": 1, "now": 1})).unwrap_err();
        assert_eq!(e.to_string(), "bad bundle");
        let e = derive_event(&json!({"cmd": "canvas_derive", "now": 1})).unwrap_err();
        assert_eq!(e.to_string(), "bad bundle");
        let e = derive_event(&json!({"cmd": "canvas_derive", "bundle": bundle(), "records": [1], "now": 1})).unwrap_err();
        assert_eq!(e.to_string(), "bad records");
    }

    /// Dart sends its numbers as doubles: `now` and `at` are cut to whole seconds; a negative one is refused.
    #[test]
    fn derive_event_takes_float_seconds() {
        let rs = records();
        let ev = |now: Value, at: Value| derive_event(&json!({"bundle": bundle(), "records": rs, "scope": "rapp", "now": now, "at": at}));
        let whole = ev(json!(1_797_164_000u64), json!(1_797_163_000u64)).unwrap();
        assert_eq!(ev(json!(1_797_164_000.9), json!(1_797_163_000.5)).unwrap(), whole);
        assert_eq!(ev(json!(1_797_164_000.0), json!(1_797_163_000.0)).unwrap(), whole);
        assert_eq!(ev(json!(-1.5), Value::Null).unwrap_err().to_string(), "bad now");
        assert_eq!(ev(json!(-1), Value::Null).unwrap_err().to_string(), "bad now");
        assert_eq!(ev(json!("1"), Value::Null).unwrap_err().to_string(), "bad now");
        assert_eq!(ev(json!(1), json!(-0.5)).unwrap_err().to_string(), "bad at");
        assert_eq!(ev(json!(1), json!(-2)).unwrap_err().to_string(), "bad at");
    }

    /// A source that cannot be read is a problem without a node, and the problem has no `node` key.
    #[test]
    fn a_problem_without_a_node_has_no_node_key() {
        let mut b = bundle();
        b.source.text = "{".into();
        let ev = derive_event(&json!({"bundle": b, "now": 1})).unwrap();
        let p = &ev["problems"].as_array().unwrap()[0];
        assert!(p.get("node").is_none() && p["why"].is_string(), "{p}");
    }

    #[test]
    fn diff_event_round_trip() {
        let prev = Canvas::parse(SCENE).unwrap();
        let patch: Value = serde_json::from_str(PATCH).unwrap();
        let mut next = prev.clone();
        for n in patch["upsert"]["nodes"].as_array().unwrap() {
            let slot = next.nodes.iter_mut().find(|m| m.id == n["id"]).unwrap();
            *slot = serde_json::from_value(n.clone()).unwrap();
        }
        next.rest.get_mut("rapp").unwrap()["seq"] = json!(10);
        let ev = diff_event(&json!({"cmd": "canvas_diff", "prev": prev.to_value(), "next": next.to_value()})).unwrap();
        assert_eq!(ev["event"], "canvas_diff");
        assert_eq!(ev["patch"], rapp_canvas::diff::diff(&prev, &next));
        assert!(!ev["patch"]["upsert"]["nodes"].as_array().unwrap().is_empty());
        let e = diff_event(&json!({"prev": 1, "next": next.to_value()})).unwrap_err();
        assert_eq!(e.to_string(), "bad prev");
        let e = diff_event(&json!({"prev": prev.to_value()})).unwrap_err();
        assert_eq!(e.to_string(), "bad next");
    }

    #[test]
    fn ops_from_commands() {
        let files = op_of("canvas_files", &json!({"id": "d", "project": "p", "file": "canvas/a.canvas", "digest": "ab"})).unwrap();
        assert_eq!(files, Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: Some("ab".into()) });
        let first = op_of("canvas_files", &json!({"id": "d", "project": "p", "file": "canvas/a.canvas"})).unwrap();
        assert_eq!(first, Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: None });
        assert_eq!(op_of("canvas_list", &json!({"id": "d", "project": "p"})).unwrap(), Op::CanvasList { project: "p".into() });
        let place = json!({"id": "d", "project": "p", "file": "canvas/a.canvas", "node": "c1", "x": -40, "y": 0, "width": 960, "height": 300});
        assert_eq!(
            op_of("canvas_place", &place).unwrap(),
            Op::CanvasPlace { project: "p".into(), file: "canvas/a.canvas".into(), node: "c1".into(), x: -40, y: 0, width: 960, height: 300 }
        );
        let mut no_width = place.clone();
        no_width.as_object_mut().unwrap().remove("width");
        assert_eq!(op_of("canvas_place", &no_width).unwrap_err().to_string(), "missing width");
        assert_eq!(op_of("project_file", &json!({"id": "d", "project": "p"})).unwrap_err().to_string(), "missing path");
        assert_eq!(
            op_of("project_file", &json!({"id": "d", "project": "p", "path": "docs/a.md"})).unwrap(),
            Op::ProjectFile { project: "p".into(), path: "docs/a.md".into() }
        );
    }

    #[test]
    fn old_device_is_unsupported() {
        let refused = |e: &str| crate::link::accepted(rapp_net::line::err(e)).unwrap_err();
        assert_eq!(answer("canvas_files", "d", Err(refused("unknown op"))).unwrap(), json!({"event": "canvas_files", "id": "d", "unsupported": true}));
        assert_eq!(answer("canvas_list", "d", Err(refused("not trusted"))).unwrap_err().to_string(), "not trusted");
        assert_eq!(answer("canvas_list", "d", Err(anyhow::anyhow!("no reply"))).unwrap_err().to_string(), "offline");
        let r = json!({"ok": true, "digest": "ab", "unchanged": true});
        assert_eq!(answer("canvas_files", "d", Ok(r)).unwrap(), json!({"event": "canvas_files", "id": "d", "digest": "ab", "unchanged": true}));
    }
}
