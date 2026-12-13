//! Writing back to a source document by editing its text (plan A23, canvas spec §10): only the
//! bytes of the one node that changes are touched, so a hand-formatted file keeps its layout,
//! key order and line ends, and git diff shows just the change. The workspace's serde_json sorts
//! keys, so a whole rewrite would reorder every object.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum EditErr {
    /// The text is not JSON, has no `nodes` array, or the edit would change more than it should.
    BadJson(String),
    NotFound,
    NotFrame,
    /// This key of the frame is missing or not a number.
    NotInteger(&'static str),
    BadSize,
}

/// Moves or resizes one frame: only the text of its first-level `x`, `y`, `width` and
/// `height` changes (§10 `place`).
pub fn place(
    text: &str,
    frame: &str,
    x: i64,
    y: i64,
    width: i64,
    height: i64,
) -> Result<String, EditErr> {
    if width < 0 || height < 0 {
        return Err(EditErr::BadSize);
    }
    let old = parse(text)?;
    let list = nodes(text)?;
    let (at, item) = list.find(frame).ok_or(EditErr::NotFound)?;
    let node: Value = serde_json::from_str(&text[item.start..item.end]).map_err(bad)?;
    if node.pointer("/rapp/role").and_then(Value::as_str) != Some("frame") {
        return Err(EditErr::NotFrame);
    }
    let mut spots = Vec::new();
    for (key, n) in [("x", x), ("y", y), ("width", width), ("height", height)] {
        match item.key(key) {
            Some(v) if v.number => spots.push((v.start, v.end, n)),
            _ => return Err(EditErr::NotInteger(key)),
        }
    }
    spots.sort_by_key(|s| s.0);
    let mut out = text.to_string();
    for (start, end, n) in spots.into_iter().rev() {
        out.replace_range(start..end, &n.to_string());
    }
    let mut want = old;
    let slot = &mut want["nodes"][at];
    for (key, n) in [("x", x), ("y", y), ("width", width), ("height", height)] {
        slot[key] = Value::from(n);
    }
    if parse(&out)? != want {
        return Err(EditErr::BadJson("改位置时动到了别的地方".into()));
    }
    Ok(out)
}

/// Appends one node, written as one line of compact JSON, at the end of `nodes`.
pub fn add_node(text: &str, node: &Value) -> Result<String, EditErr> {
    let mut want = parse(text)?;
    let list = nodes(text)?;
    let line = compact(node);
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = text.to_string();
    match list.items.last() {
        None => out.replace_range(
            list.open..list.close + 1,
            &format!("[{nl}    {line}{nl}  ]"),
        ),
        Some(last) => {
            let line_start = text[..last.start].rfind('\n').map_or(0, |i| i + 1);
            let indent: String = text[line_start..last.start]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .collect();
            out.insert_str(last.end, &format!(",{nl}{indent}{line}"));
        }
    }
    want["nodes"]
        .as_array_mut()
        .expect("nodes() found an array")
        .push(node.clone());
    if parse(&out)? != want {
        return Err(EditErr::BadJson("加节点时动到了别的地方".into()));
    }
    Ok(out)
}

/// Replaces the text of the node with this `id` by one line of compact JSON.
pub fn replace_node(text: &str, id: &str, node: &Value) -> Result<String, EditErr> {
    let mut want = parse(text)?;
    let list = nodes(text)?;
    let (at, item) = list.find(id).ok_or(EditErr::NotFound)?;
    let mut out = text.to_string();
    out.replace_range(item.start..item.end, &compact(node));
    want["nodes"][at] = node.clone();
    if parse(&out)? != want {
        return Err(EditErr::BadJson("换节点时动到了别的地方".into()));
    }
    Ok(out)
}

fn parse(text: &str) -> Result<Value, EditErr> {
    serde_json::from_str(text).map_err(bad)
}

fn bad(e: serde_json::Error) -> EditErr {
    EditErr::BadJson(format!("第 {} 行第 {} 列读不懂", e.line(), e.column()))
}

fn compact(node: &Value) -> String {
    serde_json::to_string(node).expect("a JSON value always serializes")
}

/// One JSON token and its byte range.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Str,
    Num,
    Lit,
    Punct(u8),
}

#[derive(Clone, Copy, Debug)]
struct Tok {
    kind: Kind,
    start: usize,
    end: usize,
}

fn lex(text: &str) -> Result<Vec<Tok>, EditErr> {
    let b = text.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let start = i;
        let kind = match b[i] {
            b' ' | b'\t' | b'\n' | b'\r' => {
                i += 1;
                continue;
            }
            b'"' => {
                i += 1;
                loop {
                    match b.get(i) {
                        None => return Err(EditErr::BadJson("字符串没有结尾".into())),
                        Some(b'\\') => i += 2,
                        Some(b'"') => break,
                        Some(_) => i += 1,
                    }
                }
                i += 1;
                Kind::Str
            }
            b'{' | b'}' | b'[' | b']' | b':' | b',' => {
                i += 1;
                Kind::Punct(b[start])
            }
            b'-' | b'0'..=b'9' => {
                while i < b.len() && matches!(b[i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    i += 1;
                }
                Kind::Num
            }
            b'a'..=b'z' => {
                while i < b.len() && b[i].is_ascii_lowercase() {
                    i += 1;
                }
                Kind::Lit
            }
            _ => return Err(EditErr::BadJson("有认不出的字符".into())),
        };
        toks.push(Tok {
            kind,
            start,
            end: i,
        });
    }
    Ok(toks)
}

/// A value's byte range, and whether it is a single number token.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
    number: bool,
}

/// One element of `nodes`: its byte range and the values of its first-level keys.
struct Item {
    start: usize,
    end: usize,
    /// The decoded first-level `id`, when it is a string.
    id: Option<String>,
    keys: Vec<(String, Span)>,
}

impl Item {
    /// The last one wins, as when serde_json reads a duplicated key.
    fn key(&self, name: &str) -> Option<Span> {
        self.keys
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, s)| *s)
    }
}

/// The `nodes` array: the bytes of its `[` and `]` and its elements.
struct Nodes {
    open: usize,
    close: usize,
    items: Vec<Item>,
}

impl Nodes {
    fn find(&self, id: &str) -> Option<(usize, &Item)> {
        self.items
            .iter()
            .enumerate()
            .find(|(_, item)| item.id.as_deref() == Some(id))
    }
}

/// Scans the tokens of a document that already parsed as JSON, so the structure is well formed.
struct Scan<'a> {
    text: &'a str,
    toks: Vec<Tok>,
}

impl Scan<'_> {
    fn decode(&self, t: Tok) -> String {
        serde_json::from_str(&self.text[t.start..t.end]).unwrap_or_default()
    }

    /// Steps over the value starting at token `i`; returns the index after it.
    fn skip(&self, i: usize) -> usize {
        match self.toks[i].kind {
            Kind::Punct(b'{') | Kind::Punct(b'[') => {
                let mut depth = 0usize;
                let mut j = i;
                loop {
                    match self.toks[j].kind {
                        Kind::Punct(b'{') | Kind::Punct(b'[') => depth += 1,
                        Kind::Punct(b'}') | Kind::Punct(b']') => {
                            depth -= 1;
                            if depth == 0 {
                                return j + 1;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
            }
            _ => i + 1,
        }
    }

    fn span(&self, i: usize, next: usize) -> Span {
        Span {
            start: self.toks[i].start,
            end: self.toks[next - 1].end,
            number: next == i + 1 && self.toks[i].kind == Kind::Num,
        }
    }

    /// The first-level keys of the object at token `i` (`{`), with their values' token ranges.
    fn members(&self, i: usize) -> Vec<(String, usize, usize)> {
        let mut out = Vec::new();
        let mut j = i + 1;
        while self.toks[j].kind == Kind::Str {
            let key = self.decode(self.toks[j]);
            let next = self.skip(j + 2);
            out.push((key, j + 2, next));
            j = next;
            if self.toks[j].kind == Kind::Punct(b',') {
                j += 1;
            }
        }
        out
    }

    fn item(&self, i: usize, next: usize) -> Item {
        let whole = self.span(i, next);
        let keys = if self.toks[i].kind == Kind::Punct(b'{') {
            self.members(i)
                .into_iter()
                .map(|(k, a, b)| (k, self.span(a, b)))
                .collect()
        } else {
            Vec::new()
        };
        let mut item = Item {
            start: whole.start,
            end: whole.end,
            id: None,
            keys,
        };
        item.id = item
            .key("id")
            .and_then(|s| serde_json::from_str::<Value>(&self.text[s.start..s.end]).ok())
            .and_then(|v| v.as_str().map(str::to_string));
        item
    }
}

/// Finds the top-level `nodes` array and its elements.
fn nodes(text: &str) -> Result<Nodes, EditErr> {
    let scan = Scan {
        text,
        toks: lex(text)?,
    };
    let missing = || EditErr::BadJson("没有 nodes 数组".into());
    if scan.toks.first().map(|t| t.kind) != Some(Kind::Punct(b'{')) {
        return Err(missing());
    }
    let (_, at, _) = scan
        .members(0)
        .into_iter()
        .rev()
        .find(|(k, _, _)| k == "nodes")
        .ok_or_else(missing)?;
    if scan.toks[at].kind != Kind::Punct(b'[') {
        return Err(missing());
    }
    let end = scan.skip(at);
    let mut items = Vec::new();
    let mut j = at + 1;
    while j < end - 1 {
        let next = scan.skip(j);
        items.push(scan.item(j, next));
        j = next;
        if scan.toks[j].kind == Kind::Punct(b',') {
            j += 1;
        }
    }
    Ok(Nodes {
        open: scan.toks[at].start,
        close: scan.toks[end - 1].start,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SOURCE: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/progress.canvas");

    /// A hand-formatted source: CRLF line ends, c1 on one line, c2 spread over lines with
    /// `rapp` before `x` and its own `x` inside `rapp.data`, a text node that writes "x": 5.
    fn hand() -> String {
        r#"{
  "rapp": {"v": 1, "kind": "source"},
  "nodes": [
    {"id":"c1","type":"group","x":0,"y":0,"width":960,"height":300,"label":"谁在何时交付","rapp":{"v":1,"role":"frame","template":"lanes","source":{"gather":{"kind":["delivery"]}},"data":{"x":{"axis":"time"}}}},
    {
      "id": "c2",
      "type": "group",
      "rapp": { "v": 1, "role": "frame", "template": "board", "source": { "gather": {} }, "data": { "x": 7, "width": 1 } },
      "x": 0,
      "y": 340,
      "width": 960,
      "height": 320,
      "label": "0.16 的工作项"
    },
    { "id": "t1", "type": "text", "x": 1000, "y": 0, "width": 280, "height": 120, "text": "坐标写成 \"x\": 5" }
  ],
  "edges": []
}
"#
        .replace('\n', "\r\n")
    }

    /// Replaces the number on the one line that reads `line` (indent included) with `new`.
    fn swap(s: &mut String, line: &str, new: &str) {
        assert_eq!(s.matches(line).count(), 1, "{line} must be unique");
        let at = s.find(line).unwrap();
        let from = at + line.find(": ").unwrap() + 2;
        let to = at + line.len() - usize::from(line.ends_with(','));
        s.replace_range(from..to, new);
    }

    #[test]
    fn place_touches_only_the_frame_numbers() {
        let t = hand();
        let got = place(&t, "c2", 40, 360, 1000, 330).unwrap();
        let mut want = t.clone();
        swap(&mut want, "      \"x\": 0,", "40");
        swap(&mut want, "      \"y\": 340,", "360");
        swap(&mut want, "      \"width\": 960,", "1000");
        swap(&mut want, "      \"height\": 320,", "330");
        assert_eq!(got, want);
    }

    #[test]
    fn place_refusals() {
        let t = hand();
        assert_eq!(place(&t, "t1", 0, 0, 10, 10), Err(EditErr::NotFrame));
        assert_eq!(place(&t, "c9", 0, 0, 10, 10), Err(EditErr::NotFound));
        let quoted = t.replace("      \"x\": 0,", "      \"x\": \"0\",");
        assert_eq!(
            place(&quoted, "c2", 0, 0, 10, 10),
            Err(EditErr::NotInteger("x"))
        );
        assert_eq!(place(&t, "c2", 0, 0, -1, 10), Err(EditErr::BadSize));
        assert_eq!(place(&t, "c2", 0, 0, 10, -1), Err(EditErr::BadSize));
        assert!(matches!(
            place("not json", "c2", 0, 0, 10, 10),
            Err(EditErr::BadJson(_))
        ));
        assert!(matches!(
            place(&t[..t.len() - 4], "c2", 0, 0, 10, 10),
            Err(EditErr::BadJson(_))
        ));
    }

    #[test]
    fn place_on_the_example() {
        let got = place(SOURCE, "c1", 0, 0, 1200, 300).unwrap();
        let old: Vec<&str> = SOURCE.lines().collect();
        let new: Vec<&str> = got.lines().collect();
        assert_eq!(old.len(), new.len());
        let differ: Vec<usize> = (0..old.len()).filter(|&i| old[i] != new[i]).collect();
        assert_eq!(differ.len(), 1);
        let i = differ[0];
        assert_eq!(new[i], old[i].replace("\"width\": 960", "\"width\": 1200"));
        assert_eq!(got.len(), SOURCE.len() + 1);
    }

    #[test]
    fn add_node_appends() {
        let node = json!({"id": "c3", "type": "group", "x": 0, "y": 700, "width": 960, "height": 320,
                          "label": "新容器", "rapp": {"v": 1, "role": "frame", "template": "board"}});
        let got = add_node(SOURCE, &node).unwrap();
        let v: Value = serde_json::from_str(&got).unwrap();
        let nodes = v["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 4);
        assert_eq!(nodes[3], node);
        // Everything up to the end of t1 is untouched, byte for byte.
        let t1_end =
            SOURCE.find("先做汇聚，再做画布。\" }").unwrap() + "先做汇聚，再做画布。\" }".len();
        assert!(got.starts_with(&SOURCE[..t1_end]));
        assert_eq!(&got[t1_end..t1_end + 6], ",\n    ");
        assert!(got.ends_with(&SOURCE[t1_end..]));
        assert_eq!(got.lines().count(), SOURCE.lines().count() + 1);

        let got = add_node(r#"{"nodes":[],"edges":[]}"#, &node).unwrap();
        let v: Value = serde_json::from_str(&got).unwrap();
        assert_eq!(v["nodes"], json!([node]));
        assert_eq!(v["edges"], json!([]));
        assert!(got.starts_with("{\"nodes\":[\n    {"));
    }

    #[test]
    fn add_node_keeps_crlf() {
        let t = hand();
        let got = add_node(
            &t,
            &json!({"id": "t2", "type": "text", "x": 0, "y": 0, "width": 1, "height": 1}),
        )
        .unwrap();
        assert!(!got.replace("\r\n", "").contains('\n'));
        let v: Value = serde_json::from_str(&got).unwrap();
        assert_eq!(v["nodes"][3]["id"], "t2");
    }

    #[test]
    fn replace_node_rewrites_one() {
        let lines: Vec<&str> = SOURCE.lines().collect();
        let c1 = lines[3..=6].join("\n");
        let t1 = lines[12];
        assert!(c1.contains("\"c1\"") && t1.contains("\"t1\""));
        let node = json!({"id": "c2", "type": "group", "x": 0, "y": 340, "width": 960, "height": 320,
                          "label": "改过的名字", "rapp": {"v": 1, "role": "frame", "template": "board"}});
        let got = replace_node(SOURCE, "c2", &node).unwrap();
        assert!(got.contains(&c1));
        assert!(got.contains(t1));
        let v: Value = serde_json::from_str(&got).unwrap();
        let old: Value = serde_json::from_str(SOURCE).unwrap();
        assert_eq!(v["nodes"][1], node);
        assert_eq!(v["nodes"][0], old["nodes"][0]);
        assert_eq!(v["nodes"][2], old["nodes"][2]);
        assert_eq!(v["edges"], old["edges"]);
        assert_eq!(v["rapp"], old["rapp"]);
        assert_eq!(replace_node(SOURCE, "c9", &node), Err(EditErr::NotFound));
    }
}
