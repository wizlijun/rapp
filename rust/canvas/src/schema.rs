//! Checks a canvas document against `canvas.schema.json` and a scene patch against
//! `patch.schema.json` (canvas spec §7, A25). It reads the JSON as it is, without the model, so
//! a broken file still lists every problem. Each problem is one sentence that names the node or
//! edge.
//!
//! One rule is stricter than JSON Schema: an integer has to be written as one (`3`, not `3.0`),
//! because the model reads coordinates as integers.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::doc::parse_last;

/// Collects problems, each prefixed with what it is about. The template check uses it too.
pub(crate) struct Ck<'a> {
    pub(crate) who: String,
    pub(crate) out: &'a mut Vec<String>,
}

impl Ck<'_> {
    pub(crate) fn bad(&mut self, what: impl std::fmt::Display) {
        if self.who.is_empty() {
            self.out.push(what.to_string());
        } else {
            self.out.push(format!("{}：{what}", self.who));
        }
    }

    /// `m[key]`, when it is there and of type `ty`. Says what is wrong otherwise; `need` makes a
    /// missing key a problem. `path` is what the message calls the object, empty for none.
    pub(crate) fn get<'v>(&mut self, m: &'v Map<String, Value>, path: &str, key: &str, ty: Ty, need: bool) -> Option<&'v Value> {
        let name = if path.is_empty() { key.to_string() } else { format!("{path}.{key}") };
        let Some(v) = m.get(key) else {
            if need {
                self.bad(format_args!("缺 {name}"));
            }
            return None;
        };
        match ty.why_not(v) {
            None => Some(v),
            Some(why) => {
                self.bad(format_args!("{name} {why}"));
                None
            }
        }
    }

    pub(crate) fn obj<'v>(&mut self, m: &'v Map<String, Value>, path: &str, key: &str, need: bool) -> Option<&'v Map<String, Value>> {
        self.get(m, path, key, Ty::Obj, need).and_then(Value::as_object)
    }

    /// Each item of the list `m[key]` is of type `ty`.
    pub(crate) fn list(&mut self, m: &Map<String, Value>, path: &str, key: &str, ty: Ty) {
        let Some(items) = self.get(m, path, key, Ty::Arr, false).and_then(Value::as_array) else { return };
        for (i, v) in items.iter().enumerate() {
            if let Some(why) = ty.why_not(v) {
                self.bad(format_args!("{path}.{key} 第 {} 项{why}", i + 1));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Ty {
    Str,
    /// A string that is not empty.
    Name,
    Int,
    /// An integer not below 0.
    Size,
    Obj,
    Arr,
    Bool,
    Num,
    /// Anything: only that the key is there.
    Any,
    StrOrNum,
    Color,
    /// The number 1: the version.
    V1,
    One(&'static [&'static str]),
}

impl Ty {
    fn why_not(self, v: &Value) -> Option<String> {
        let is_int = v.as_i64().is_some();
        let fail = |s: &str| Some(s.to_string());
        match self {
            Ty::Str if !v.is_string() => fail("要是文字"),
            Ty::Name => match v.as_str() {
                None => fail("要是文字"),
                Some("") => fail("不能是空的"),
                Some(_) => None,
            },
            Ty::Int if !is_int => fail("要是整数"),
            Ty::Size if !is_int => fail("要是整数"),
            Ty::Size if v.as_i64() < Some(0) => fail("不能小于 0"),
            Ty::Obj if !v.is_object() => fail("要是对象"),
            Ty::Arr if !v.is_array() => fail("要是列表"),
            Ty::Bool if !v.is_boolean() => fail("要是 true 或 false"),
            Ty::Num if !v.is_number() => fail("要是数"),
            Ty::StrOrNum if !v.is_string() && !v.is_number() => fail("要是文字或数"),
            Ty::Color if !v.as_str().is_some_and(is_color) => fail("要是 1 到 6，或者 #rrggbb 这样的颜色"),
            Ty::V1 if v.as_i64() != Some(1) => Some(format!("是 {v}，这一版只认 1")),
            Ty::One(allowed) if !v.as_str().is_some_and(|s| allowed.contains(&s)) => {
                Some(format!("只能是 {}", allowed.join("、")))
            }
            _ => None,
        }
    }
}

fn is_color(s: &str) -> bool {
    matches!(s, "1" | "2" | "3" | "4" | "5" | "6")
        || s.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

const NODE_TYPES: &[&str] = &["text", "file", "link", "group"];
const ROLES: &[&str] = &["frame", "lane", "card", "diagram"];
const SIDES: &[&str] = &["top", "right", "bottom", "left"];
const ENDS: &[&str] = &["none", "arrow"];

/// Every problem with a canvas document; empty when there is none. Besides the schema: node ids
/// are unique, both ends of an edge are nodes that are there, and a lane, card or diagram belongs
/// to a container that is there.
pub fn check_canvas(v: &Value) -> Vec<String> {
    let Some(top) = v.as_object() else { return vec!["画布文件要是一个 JSON 对象".into()] };
    let mut out = Vec::new();
    let mut ck = Ck { who: "画布".into(), out: &mut out };
    if let Some(r) = ck.obj(top, "", "rapp", false) {
        ck.get(r, "rapp", "v", Ty::V1, true);
        ck.get(r, "rapp", "kind", Ty::One(&["source", "scene"]), true);
        ck.get(r, "rapp", "from", Ty::Str, false);
        ck.get(r, "rapp", "at", Ty::Int, false);
        ck.get(r, "rapp", "seq", Ty::Int, false);
    }
    let nodes = ck.get(top, "", "nodes", Ty::Arr, false).and_then(Value::as_array).cloned().unwrap_or_default();
    let edges = ck.get(top, "", "edges", Ty::Arr, false).and_then(Value::as_array).cloned().unwrap_or_default();

    let mut ids = BTreeSet::new();
    let mut frames = BTreeSet::new();
    for (i, n) in nodes.iter().enumerate() {
        let id = n.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
        let who = id.map_or_else(|| format!("第 {} 个节点", i + 1), |id| format!("节点 {id}"));
        let mut ck = Ck { who, out: &mut out };
        let Some(n) = n.as_object() else {
            ck.bad("要是对象");
            continue;
        };
        check_node(&mut ck, n);
        if let Some(id) = id {
            if !ids.insert(id) {
                ck.bad("编号和前面的节点重复");
            }
            if n.get("rapp").and_then(|r| r.get("role")).and_then(Value::as_str) == Some("frame") {
                frames.insert(id);
            }
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let Some(f) = n.get("rapp").and_then(|r| r.get("frame")).and_then(Value::as_str) else { continue };
        let role = n.get("rapp").and_then(|r| r.get("role")).and_then(Value::as_str);
        if matches!(role, Some("lane" | "card" | "diagram")) && !frames.contains(f) {
            let id = n.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
            let who = id.map_or_else(|| format!("第 {} 个节点", i + 1), |id| format!("节点 {id}"));
            Ck { who, out: &mut out }.bad(format_args!("rapp.frame 指向不存在的容器 {f}"));
        }
    }
    for (i, e) in edges.iter().enumerate() {
        let id = e.get("id").and_then(Value::as_str).filter(|s| !s.is_empty());
        let who = id.map_or_else(|| format!("第 {} 条边", i + 1), |id| format!("边 {id}"));
        let mut ck = Ck { who, out: &mut out };
        let Some(e) = e.as_object() else {
            ck.bad("要是对象");
            continue;
        };
        check_edge(&mut ck, e);
        for end in ["fromNode", "toNode"] {
            if let Some(to) = e.get(end).and_then(Value::as_str) {
                if !ids.contains(to) {
                    ck.bad(format_args!("{end} 指向不存在的节点 {to}"));
                }
            }
        }
    }
    out
}

fn check_node(ck: &mut Ck, n: &Map<String, Value>) {
    ck.get(n, "", "id", Ty::Name, true);
    let kind = ck.get(n, "", "type", Ty::One(NODE_TYPES), true).and_then(Value::as_str);
    for k in ["x", "y"] {
        ck.get(n, "", k, Ty::Int, true);
    }
    for k in ["width", "height"] {
        ck.get(n, "", k, Ty::Size, true);
    }
    ck.get(n, "", "color", Ty::Color, false);
    for k in ["subpath", "label", "background"] {
        ck.get(n, "", k, Ty::Str, false);
    }
    // `text`, `file`, `url` are needed by the type of the same name.
    for (k, by) in [("text", "text"), ("file", "file"), ("url", "link")] {
        ck.get(n, "", k, Ty::Str, kind == Some(by));
    }
    ck.get(n, "", "backgroundStyle", Ty::One(&["cover", "ratio", "repeat"]), false);
    if let Some(ext) = ck.obj(n, "", "rapp", false) {
        check_ext(ck, ext);
    }
}

/// A node's `rapp`. Its own keys are named without the `rapp.` in front, except `v` and `role`.
fn check_ext(ck: &mut Ck, ext: &Map<String, Value>) {
    ck.get(ext, "rapp", "v", Ty::V1, true);
    let role = ck.get(ext, "rapp", "role", Ty::One(ROLES), true).and_then(Value::as_str);
    ck.get(ext, "rapp", "frame", Ty::Str, matches!(role, Some("lane" | "card" | "diagram")));
    ck.get(ext, "", "data", Ty::Obj, matches!(role, Some("card" | "diagram")));
    if let Some(s) = ck.obj(ext, "", "style", false) {
        ck.get(s, "style", "tone", Ty::One(&["ok", "warn", "bad", "idle"]), false);
        ck.get(s, "style", "personal", Ty::Bool, false);
        ck.get(s, "style", "fresh", Ty::Bool, false);
    }
    if let Some(l) = ck.obj(ext, "", "live", false) {
        ck.get(l, "live", "state", Ty::One(&["working", "blocked", "done", "error", "idle"]), true);
        for k in ["kind", "name", "msg"] {
            ck.get(l, "live", k, Ty::Str, false);
        }
    }
    match role {
        Some("frame") => {
            ck.get(ext, "", "template", Ty::Name, true);
            if let Some(src) = ck.obj(ext, "", "source", true) {
                check_source(ck, src);
            }
            ck.get(ext, "", "params", Ty::Obj, false);
            if let Some(rules) = ck.get(ext, "", "rules", Ty::Str, false).and_then(Value::as_str) {
                if rules.chars().count() > 300 {
                    ck.bad("rules 超过 300 个字");
                }
            }
            ck.get(ext, "", "skill", Ty::Str, false);
        }
        Some("lane") => {
            ck.get(ext, "", "axis", Ty::One(&["x", "y"]), true);
            ck.get(ext, "", "value", Ty::StrOrNum, true);
        }
        Some("card") => {
            ck.get(ext, "", "record", Ty::Str, true);
            ck.get(ext, "", "key", Ty::Str, false);
            ck.get(ext, "", "ref", Ty::Obj, false);
        }
        _ => {}
    }
}

fn check_source(ck: &mut Ck, src: &Map<String, Value>) {
    match (src.contains_key("gather"), src.contains_key("file")) {
        (true, true) => ck.bad("source 只能有 gather 或 file 中的一个"),
        (false, false) => ck.bad("source 要有 gather 或 file"),
        _ => {}
    }
    ck.get(src, "source", "file", Ty::Name, false);
    let Some(g) = ck.obj(src, "source", "gather", false) else { return };
    let path = "source.gather";
    ck.list(g, path, "layers", Ty::One(&["project", "personal"]));
    ck.list(g, path, "class", Ty::Str);
    ck.list(g, path, "kind", Ty::Str);
    ck.get(g, path, "key", Ty::Str, false);
    if let Some(w) = ck.obj(g, path, "where", false) {
        for k in w.keys() {
            ck.get(w, "source.gather.where", k, Ty::Arr, false);
        }
    }
    if let Some(last) = ck.get(g, path, "last", Ty::Str, false).and_then(Value::as_str) {
        if parse_last(last).is_none() {
            ck.bad(format_args!("source.gather.last 是 {last}，要写成数字加 h、d、w、m，比如 30d"));
        }
    }
    ck.get(g, path, "from", Ty::Size, false);
    ck.get(g, path, "to", Ty::Size, false);
}

fn check_edge(ck: &mut Ck, e: &Map<String, Value>) {
    ck.get(e, "", "id", Ty::Name, true);
    ck.get(e, "", "fromNode", Ty::Str, true);
    ck.get(e, "", "toNode", Ty::Str, true);
    for k in ["fromSide", "toSide"] {
        ck.get(e, "", k, Ty::One(SIDES), false);
    }
    for k in ["fromEnd", "toEnd"] {
        ck.get(e, "", k, Ty::One(ENDS), false);
    }
    ck.get(e, "", "color", Ty::Color, false);
    ck.get(e, "", "label", Ty::Str, false);
    if let Some(r) = ck.obj(e, "", "rapp", false) {
        ck.get(r, "rapp", "v", Ty::V1, true);
        ck.get(r, "rapp", "role", Ty::One(&["link"]), true);
        ck.get(r, "", "record", Ty::Str, false);
        ck.get(r, "", "rel", Ty::Str, false);
    }
}

/// What is wrong with a container's `rapp`, unprefixed: for `doc::frame_of`.
pub(crate) fn ext_problems(ext: &Map<String, Value>) -> Vec<String> {
    let mut out = Vec::new();
    check_ext(&mut Ck { who: String::new(), out: &mut out }, ext);
    out
}

/// Every problem with a scene patch; empty when there is none.
pub fn check_patch(v: &Value) -> Vec<String> {
    let Some(p) = v.as_object() else { return vec!["补丁要是一个 JSON 对象".into()] };
    let mut out = Vec::new();
    let mut ck = Ck { who: "补丁".into(), out: &mut out };
    for k in p.keys().filter(|k| !["v", "seq", "upsert", "remove"].contains(&k.as_str())) {
        ck.bad(format_args!("不认识 {k}"));
    }
    ck.get(p, "", "v", Ty::V1, true);
    ck.get(p, "", "seq", Ty::Int, true);
    for part in ["upsert", "remove"] {
        let Some(m) = ck.obj(p, "", part, false) else { continue };
        for k in m.keys().filter(|k| !["nodes", "edges"].contains(&k.as_str())) {
            ck.bad(format_args!("{part} 里不认识 {k}"));
        }
        for k in ["nodes", "edges"] {
            if part == "remove" {
                ck.list(m, part, k, Ty::Str);
                continue;
            }
            let Some(items) = ck.get(m, part, k, Ty::Arr, false).and_then(Value::as_array) else { continue };
            for (i, item) in items.iter().enumerate() {
                match item.as_object() {
                    None => ck.bad(format_args!("{part}.{k} 第 {} 项要是对象", i + 1)),
                    Some(o) if !o.contains_key("id") => ck.bad(format_args!("{part}.{k} 第 {} 项缺 id", i + 1)),
                    Some(_) => {}
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const SCENE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas");
    const PATCH: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/patch.json");

    fn scene() -> Value {
        serde_json::from_str(SCENE).unwrap()
    }

    #[test]
    fn examples_pass() {
        assert_eq!(check_canvas(&serde_json::from_str(SOURCE).unwrap()), Vec::<String>::new());
        assert_eq!(check_canvas(&scene()), Vec::<String>::new());
        assert_eq!(check_patch(&serde_json::from_str(PATCH).unwrap()), Vec::<String>::new());
        // A plain JSON Canvas file without the rapp key is fine too.
        assert_eq!(check_canvas(&json!({"nodes": [], "edges": []})), Vec::<String>::new());
    }

    /// Breaks the scene one way and wants a problem naming `who` and `word`.
    fn refused(who: &str, word: &str, f: impl FnOnce(&mut Value)) {
        let mut v = scene();
        f(&mut v);
        let out = check_canvas(&v);
        assert!(out.iter().any(|m| m.contains(who) && m.contains(word)), "want {who} / {word}, got {out:?}");
    }

    #[test]
    fn refusals() {
        // Scene nodes: 0 c1, 1–3 its lanes, 4–6 its cards, 7 c2, 8–11 its lanes, 12–13 its cards, 14 t1.
        refused("节点 c1", "x", |v| v["nodes"][0]["x"] = json!(1.5));
        refused("节点 c1", "width", |v| v["nodes"][0]["width"] = json!(-1));
        refused("节点 c1/r/250068177-1797150000-01", "color", |v| v["nodes"][4]["color"] = json!("7"));
        refused("节点 t1", "text", |v| {
            v["nodes"][14].as_object_mut().unwrap().remove("text");
        });
        refused("节点 c1", "template", |v| {
            v["nodes"][0]["rapp"].as_object_mut().unwrap().remove("template");
        });
        refused("节点 c1", "gather", |v| v["nodes"][0]["rapp"]["source"]["file"] = json!("a.mmd"));
        refused("节点 c1", "last", |v| v["nodes"][0]["rapp"]["source"]["gather"]["last"] = json!("30x"));
        refused("节点 c2", "rules", |v| v["nodes"][7]["rapp"]["rules"] = json!("字".repeat(301)));
        refused("节点 c1/r/250068177-1797150000-01", "c9", |v| v["nodes"][4]["rapp"]["frame"] = json!("c9"));
        refused("节点 t1", "重复", |v| v["nodes"][1]["id"] = json!("t1"));
        refused("边 c2/l/250068177-1797160200-01", "toNode", |v| v["edges"][0]["toNode"] = json!("nope"));
        refused("节点 c2", "rapp.v", |v| v["nodes"][7]["rapp"]["v"] = json!(2));
        refused("画布", "rapp.v", |v| v["rapp"]["v"] = json!(2));
        refused("节点 c2/x/todo", "axis", |v| v["nodes"][8]["rapp"]["axis"] = json!("z"));
        refused("边 c2/l/250068177-1797160200-01", "role", |v| v["edges"][0]["rapp"]["role"] = json!("card"));
        refused("第 15 个节点", "id", |v| {
            v["nodes"][14].as_object_mut().unwrap().remove("id");
        });

        let mut v = scene();
        v["nodes"][7]["rapp"]["rules"] = json!("字".repeat(300));
        assert_eq!(check_canvas(&v), Vec::<String>::new());

        // A broken file lists every problem, not just the first.
        let mut v = scene();
        v["nodes"][0]["x"] = json!(1.5);
        v["nodes"][7]["width"] = json!(-1);
        v["edges"][0]["toNode"] = json!("nope");
        assert_eq!(check_canvas(&v).len(), 3, "{:?}", check_canvas(&v));

        assert!(!check_canvas(&json!([])).is_empty());
    }

    #[test]
    fn patch_refusals() {
        let p: Value = serde_json::from_str(PATCH).unwrap();
        for f in [
            (|v: &mut Value| v["v"] = json!(2)) as fn(&mut Value),
            |v| {
                v.as_object_mut().unwrap().remove("seq");
            },
            |v| v["extra"] = json!(1),
            |v| v["upsert"]["links"] = json!([]),
            |v| {
                v["upsert"]["nodes"][0].as_object_mut().unwrap().remove("id");
            },
            |v| v["remove"]["nodes"] = json!([1]),
        ] {
            let mut v = p.clone();
            f(&mut v);
            assert!(!check_patch(&v).is_empty(), "{v}");
        }
        assert!(!check_patch(&json!("x")).is_empty());
    }
}
