//! The canvas document (canvas spec §7): JSON Canvas 1.0 plus one `rapp` key. A source document
//! and a scene share this shape. Keys it does not know are kept as they are (§4 rule 1).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A record as it comes from the project data service (§5): kept as plain JSON.
pub type Rec = Map<String, Value>;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Canvas {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    /// Every other top-level key, `rapp` among them.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Node {
    pub id: String,
    /// JSON Canvas's `type`: `text`, `file`, `link` or `group`.
    #[serde(rename = "type")]
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    /// Every other key: `label`, `text`, `color`, `rapp`, and whatever else someone wrote.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Edge {
    pub id: String,
    #[serde(rename = "fromNode")]
    pub from_node: String,
    #[serde(rename = "toNode")]
    pub to_node: String,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Canvas {
    /// Reads a document. Only the JSON Canvas shape is needed here; `schema::check_canvas` says
    /// what else is wrong with it. A fault is told by line and column only (serde's words are English).
    pub fn parse(text: &str) -> Result<Canvas, String> {
        serde_json::from_str(text).map_err(|e| format!("画布文件第 {} 行第 {} 列读不懂", e.line(), e.column()))
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("a canvas is plain JSON")
    }

    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// `rapp.kind`: `source` or `scene`.
    pub fn kind(&self) -> Option<&str> {
        self.rest.get("rapp")?.get("kind")?.as_str()
    }
}

impl Node {
    /// The node's `rapp` object.
    pub fn ext(&self) -> Option<&Map<String, Value>> {
        self.rest.get("rapp")?.as_object()
    }

    /// `rapp.role`: `frame`, `lane`, `card` or `diagram`.
    pub fn role(&self) -> Option<&str> {
        self.ext()?.get("role")?.as_str()
    }
}

/// A container (§7.2): a node whose `rapp.role` is `frame`, read into its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub id: String,
    pub label: String,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub template: String,
    pub source: Source,
    pub params: Map<String, Value>,
    pub rules: Option<String>,
    pub skill: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Records from the project data service.
    Gather(Filter),
    /// A text diagram in the repo, relative to the repo root (A6).
    File(String),
}

/// `source.gather`: which records a container shows.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Filter {
    pub layers: Vec<String>,
    pub class: Vec<String>,
    pub kind: Vec<String>,
    pub key: Option<String>,
    pub where_: BTreeMap<String, Vec<Value>>,
    /// Seconds (A14).
    pub last: Option<u64>,
    pub from: Option<u64>,
    pub to: Option<u64>,
}

/// The container a node is: `Ok(None)` when it is not one, `Err` with the reasons when it is one
/// whose `rapp` is not right.
pub fn frame_of(node: &Node) -> Result<Option<Frame>, String> {
    let Some(ext) = node.ext() else { return Ok(None) };
    if ext.get("role").and_then(Value::as_str) != Some("frame") {
        return Ok(None);
    }
    let problems = crate::schema::ext_problems(ext);
    if !problems.is_empty() {
        return Err(problems.join("；"));
    }
    let text = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_str).map(String::from);
    let src = ext.get("source").and_then(Value::as_object).expect("checked: source is an object");
    let source = match (src.get("file").and_then(Value::as_str), src.get("gather").and_then(Value::as_object)) {
        (Some(f), _) => Source::File(f.to_string()),
        (None, g) => Source::Gather(g.map(filter_of).unwrap_or_default()),
    };
    Ok(Some(Frame {
        id: node.id.clone(),
        label: text(&node.rest, "label").unwrap_or_default(),
        x: node.x,
        y: node.y,
        width: node.width,
        height: node.height,
        template: text(ext, "template").unwrap_or_default(),
        source,
        params: ext.get("params").and_then(Value::as_object).cloned().unwrap_or_default(),
        rules: text(ext, "rules"),
        skill: text(ext, "skill"),
    }))
}

fn filter_of(g: &Map<String, Value>) -> Filter {
    let list = |k: &str| -> Vec<String> {
        let items = g.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        items.iter().filter_map(Value::as_str).map(String::from).collect()
    };
    let where_ = g.get("where").and_then(Value::as_object).map(|w| {
        w.iter().map(|(k, v)| (k.clone(), v.as_array().cloned().unwrap_or_default())).collect()
    });
    Filter {
        layers: list("layers"),
        class: list("class"),
        kind: list("kind"),
        key: g.get("key").and_then(Value::as_str).map(String::from),
        where_: where_.unwrap_or_default(),
        last: g.get("last").and_then(Value::as_str).and_then(parse_last),
        from: g.get("from").and_then(Value::as_u64),
        to: g.get("to").and_then(Value::as_u64),
    }
}

/// A container's `last`: digits and one of `h`, `d`, `w`, `m`, in seconds. `m` is 30 days
/// here (A14), not minutes as in `rapp gather ls --last`.
pub fn parse_last(s: &str) -> Option<u64> {
    let unit = match s.chars().last()? {
        'h' => 3_600,
        'd' => 86_400,
        'w' => 604_800,
        'm' => 2_592_000,
        _ => return None,
    };
    let n = &s[..s.len() - 1];
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse::<u64>().ok()?.checked_mul(unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");
    const SCENE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.scene.canvas");

    /// The fault is told by line and column, in Chinese only: serde's words are English.
    #[test]
    fn parse_fault_is_line_and_column_only() {
        assert_eq!(Canvas::parse("{\n  \"nodes\": [}").unwrap_err(), "画布文件第 2 行第 13 列读不懂");
    }

    #[test]
    fn round_trip_keeps_unknown_keys() {
        let raw: Value = serde_json::from_str(SCENE).unwrap();
        let c = Canvas::parse(SCENE).unwrap();
        assert_eq!(c.to_value(), raw);
        assert_eq!(c.kind(), Some("scene"));
        assert_eq!(c.node("c2").and_then(Node::role), Some("frame"));
        assert_eq!(c.node("t1").and_then(Node::role), None);
        assert!(c.node("nope").is_none());

        let mut v = raw.clone();
        v["nodes"][0]["x-foo"] = json!({"a": 1});
        v["nodes"][4]["rapp"]["live"] = json!({"state": "working", "name": "n"});
        let c = Canvas::parse(&v.to_string()).unwrap();
        assert_eq!(c.nodes[0].rest["x-foo"], json!({"a": 1}));
        assert_eq!(c.nodes[4].ext().unwrap()["live"], json!({"state": "working", "name": "n"}));
        assert_eq!(c.to_value(), v);
    }

    #[test]
    fn parse_refuses_what_is_not_a_canvas() {
        assert!(Canvas::parse("{").is_err());
        assert!(Canvas::parse(r#"{"nodes": [{"id": "a", "type": "text", "x": 1.5, "y": 0, "width": 1, "height": 1}]}"#).is_err());
        let empty = Canvas::parse("{}").unwrap();
        assert!(empty.nodes.is_empty() && empty.edges.is_empty() && empty.kind().is_none());
    }

    #[test]
    fn frame_of_reads_the_example() {
        let c = Canvas::parse(SOURCE).unwrap();
        let f = frame_of(c.node("c2").unwrap()).unwrap().unwrap();
        assert_eq!(f.id, "c2");
        assert_eq!(f.label, "0.16 的工作项");
        assert_eq!((f.x, f.y, f.width, f.height), (0, 340, 960, 320));
        assert_eq!(f.template, "board");
        let Source::Gather(g) = &f.source else { panic!("not gather: {:?}", f.source) };
        assert_eq!(g.layers, ["project"]);
        assert_eq!(g.class, ["issues"]);
        assert_eq!(g.kind, ["item"]);
        assert_eq!(g.last, None);
        assert_eq!(Value::Object(f.params.clone()), json!({"limits": {"per": {"doing": 3}}}));
        assert_eq!(f.skill.as_deref(), Some("gather-issues"));
        assert_eq!(f.rules.as_deref(), Some("工作项的状态变了，用同一个 key 再推一条 item。"));

        let f = frame_of(c.node("c1").unwrap()).unwrap().unwrap();
        let Source::Gather(g) = &f.source else { panic!("not gather: {:?}", f.source) };
        assert_eq!(g.last, Some(2_592_000));
        assert_eq!(g.layers, ["project", "personal"]);
        assert_eq!(g.kind, ["delivery", "milestone"]);
        assert!(f.params.is_empty() && f.skill.is_none());

        assert_eq!(frame_of(c.node("t1").unwrap()), Ok(None));
    }

    #[test]
    fn frame_of_reads_a_file_source_and_where() {
        let n: Node = serde_json::from_value(json!({
            "id": "c3", "type": "group", "x": -40, "y": 0, "width": 10, "height": 10,
            "rapp": {"v": 1, "role": "frame", "template": "mermaid", "source": {"file": "docs/flow.mmd"}}
        }))
        .unwrap();
        let f = frame_of(&n).unwrap().unwrap();
        assert_eq!(f.source, Source::File("docs/flow.mmd".into()));
        assert_eq!(f.label, "");
        assert_eq!(f.x, -40);

        let n: Node = serde_json::from_value(json!({
            "id": "c4", "type": "group", "x": 0, "y": 0, "width": 10, "height": 10,
            "rapp": {"v": 1, "role": "frame", "template": "board",
                     "source": {"gather": {"where": {"status": ["doing", 3]}, "key": "item:", "from": 10, "to": 20}}}
        }))
        .unwrap();
        let Source::Gather(g) = frame_of(&n).unwrap().unwrap().source else { panic!() };
        assert_eq!(g.where_.get("status"), Some(&vec![json!("doing"), json!(3)]));
        assert_eq!(g.key.as_deref(), Some("item:"));
        assert_eq!((g.from, g.to), (Some(10), Some(20)));
    }

    #[test]
    fn frame_of_refuses_a_bad_frame() {
        let bad = [
            json!({"v": 1, "role": "frame", "source": {"file": "a.mmd"}}),
            json!({"v": 1, "role": "frame", "template": "board", "source": {"file": "a.mmd", "gather": {}}}),
            json!({"v": 1, "role": "frame", "template": "board", "source": {"gather": {"last": "30x"}}}),
            json!({"v": 2, "role": "frame", "template": "board", "source": {"file": "a.mmd"}}),
        ];
        for ext in bad {
            let n: Node = serde_json::from_value(json!({
                "id": "c9", "type": "group", "x": 0, "y": 0, "width": 1, "height": 1, "rapp": ext
            }))
            .unwrap();
            let e = frame_of(&n).unwrap_err();
            assert!(!e.is_empty(), "{e}");
        }
    }

    #[test]
    fn parse_last_units() {
        assert_eq!(parse_last("30d"), Some(2_592_000));
        assert_eq!(parse_last("2w"), Some(1_209_600));
        assert_eq!(parse_last("1m"), Some(2_592_000));
        assert_eq!(parse_last("8h"), Some(28_800));
        for s in ["7", "d", "3x", "", "-1d", "1.5d", " 1d", "99999999999999999999d"] {
            assert_eq!(parse_last(s), None, "{s}");
        }
    }
}
