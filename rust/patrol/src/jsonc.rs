//! JSON with comments and trailing commas, as OpenCode reads its config (review I2): read with where each part is,
//! and an item put into an array in place, the rest of the text (comments, order, spacing) as it was (review M2).

use serde_json::Value;

/// A value as read, with where it is: \`start\` is its first byte, \`end\` one past its last (for an object or an array,
/// one past its closing bracket).
#[derive(Debug)]
pub enum Node {
    Obj { start: usize, end: usize, entries: Vec<(String, usize, Node)> },
    Arr { start: usize, end: usize, items: Vec<Node> },
    Leaf { start: usize, end: usize, value: Value },
}

impl Node {
    fn start(&self) -> usize {
        match self {
            Node::Obj { start, .. } | Node::Arr { start, .. } | Node::Leaf { start, .. } => *start,
        }
    }

    fn end(&self) -> usize {
        match self {
            Node::Obj { end, .. } | Node::Arr { end, .. } | Node::Leaf { end, .. } => *end,
        }
    }
}

struct P<'a> {
    s: &'a [u8],
    t: &'a str,
    i: usize,
    /// How many objects and arrays deep it is now.
    depth: usize,
}

/// How deep objects and arrays may nest, as serde_json allows: a deeper file is refused, not read down until the
/// stack runs out (review N1).
const MAX_DEPTH: usize = 128;

impl P<'_> {
    /// Past spaces and comments.
    fn space(&mut self) -> Result<(), String> {
        loop {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
                self.i += 1;
            }
            if self.t[self.i..].starts_with("//") {
                self.i = self.t[self.i..].find('\n').map_or(self.s.len(), |n| self.i + n);
            } else if self.t[self.i..].starts_with("/*") {
                let n = self.t[self.i + 2..].find("*/").ok_or("注释没有结尾")?;
                self.i += n + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn string(&mut self) -> Result<(String, usize), String> {
        let start = self.i;
        self.i += 1;
        loop {
            match self.s.get(self.i) {
                None => return Err("字符串没有结尾".into()),
                Some(b'\\') => self.i += 2,
                Some(b'"') => break,
                _ => self.i += 1,
            }
        }
        self.i += 1;
        let v = serde_json::from_str::<String>(&self.t[start..self.i]).map_err(|e| e.to_string())?;
        Ok((v, start))
    }

    fn value(&mut self) -> Result<Node, String> {
        self.space()?;
        if matches!(self.s.get(self.i), Some(b'{' | b'[')) {
            if self.depth >= MAX_DEPTH {
                return Err(format!("嵌套超过 {MAX_DEPTH} 层"));
            }
            self.depth += 1;
            let n = self.nested();
            self.depth -= 1;
            return n;
        }
        self.leaf()
    }

    /// An object or an array, at `self.i`.
    fn nested(&mut self) -> Result<Node, String> {
        let start = self.i;
        match self.s.get(self.i) {
            None => Err("内容没写完".into()),
            Some(b'{') => {
                self.i += 1;
                let mut entries = Vec::new();
                loop {
                    self.space()?;
                    match self.s.get(self.i) {
                        Some(b'}') => break,
                        Some(b'"') => {}
                        _ => return Err(format!("第 {} 个字节该是键", self.i)),
                    }
                    let (k, at) = self.string()?;
                    self.space()?;
                    if self.s.get(self.i) != Some(&b':') {
                        return Err(format!("第 {} 个字节该是冒号", self.i));
                    }
                    self.i += 1;
                    let v = self.value()?;
                    entries.push((k, at, v));
                    self.space()?;
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => break,
                        _ => return Err(format!("第 {} 个字节该是逗号", self.i)),
                    }
                }
                self.i += 1;
                Ok(Node::Obj { start, end: self.i, entries })
            }
            Some(b'[') => {
                self.i += 1;
                let mut items = Vec::new();
                loop {
                    self.space()?;
                    if self.s.get(self.i) == Some(&b']') {
                        break;
                    }
                    items.push(self.value()?);
                    self.space()?;
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => break,
                        _ => return Err(format!("第 {} 个字节该是逗号", self.i)),
                    }
                }
                self.i += 1;
                Ok(Node::Arr { start, end: self.i, items })
            }
            _ => unreachable!("nested is called at a bracket"),
        }
    }

    /// A string, a number, true, false or null, at `self.i`.
    fn leaf(&mut self) -> Result<Node, String> {
        let start = self.i;
        match self.s.get(self.i) {
            None => Err("内容没写完".into()),
            Some(b'"') => {
                let (v, _) = self.string()?;
                Ok(Node::Leaf { start, end: self.i, value: Value::String(v) })
            }
            Some(_) => {
                while self.s.get(self.i).is_some_and(|c| !(c.is_ascii_whitespace() || b",]}/".contains(c))) {
                    self.i += 1;
                }
                let value = serde_json::from_str::<Value>(&self.t[start..self.i]).map_err(|_| format!("第 {start} 个字节读不懂"))?;
                Ok(Node::Leaf { start, end: self.i, value })
            }
        }
    }
}

/// \`text\` read: JSON, with \`//\` and \`/* */\` comments and trailing commas allowed; a byte order mark is passed over.
pub fn parse(text: &str) -> Result<Node, String> {
    let mut p = P { s: text.as_bytes(), t: text, i: if text.starts_with('\u{feff}') { 3 } else { 0 }, depth: 0 };
    let n = p.value()?;
    p.space()?;
    if p.i != text.len() {
        return Err(format!("第 {} 个字节后面还有东西", p.i));
    }
    Ok(n)
}

/// What \`n\` holds.
pub fn value(n: &Node) -> Value {
    match n {
        Node::Leaf { value, .. } => value.clone(),
        Node::Arr { items, .. } => Value::Array(items.iter().map(value).collect()),
        Node::Obj { entries, .. } => Value::Object(entries.iter().map(|(k, _, v)| (k.clone(), value(v))).collect()),
    }
}

/// The spaces the line holding byte \`at\` starts with.
fn indent(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let rest = &text[line..];
    &rest[..rest.len() - rest.trim_start_matches([' ', '\t']).len()]
}

/// \`text\` with \`piece\` put last in the object or array \`n\` (\`last\`: where its last member starts, none when empty).
fn put_last(text: &str, n: &Node, last: Option<(usize, usize)>, piece: &str) -> String {
    let outer = indent(text, n.start()).to_string();
    match last {
        Some((first, end)) => {
            let inner = if text[n.start()..first].contains('\n') { indent(text, first).to_string() } else { format!("{outer}  ") };
            let piece = piece.replace('\n', &format!("\n{inner}"));
            // A trailing comma after the last member: the new one goes after it and keeps one of its own.
            let close = n.end() - 1;
            let mut p = P { s: text.as_bytes(), t: text, i: end, depth: 0 };
            let comma = p.space().is_ok() && p.i < close && text.as_bytes()[p.i] == b',';
            if comma {
                let at = p.i + 1;
                format!("{}\n{inner}{piece},{}", &text[..at], &text[at..])
            } else {
                format!("{},\n{inner}{piece}{}", &text[..end], &text[end..])
            }
        }
        None => {
            let inner = format!("{outer}  ");
            let piece = piece.replace('\n', &format!("\n{inner}"));
            let at = n.start() + 1;
            format!("{}\n{inner}{piece}\n{outer}{}", &text[..at], &text[at..])
        }
    }
}

/// \`text\` with \`item\` put at the end of the array at \`path\` (objects and the array made where missing), the rest as it
/// was; none when it is there already. A value of another type on the way, or a text that cannot be read: why.
pub fn add_item(text: &str, path: &[&str], item: &Value) -> Result<Option<String>, String> {
    let fresh = text.trim().is_empty();
    let src = if fresh { "{}" } else { text };
    let root = parse(src)?;
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let mut node = &root;
    for (depth, key) in path.iter().enumerate() {
        let Node::Obj { entries, .. } = node else { return Err(format!("{} 不是对象", path[..depth].join("."))) };
        match entries.iter().rev().find(|(k, _, _)| k == key) {
            Some((_, _, v)) => node = v,
            None => {
                let mut rest = Value::Array(vec![item.clone()]);
                for k in path[depth + 1..].iter().rev() {
                    rest = serde_json::json!({ *k: rest });
                }
                let piece = format!("{}: {}", Value::String(key.to_string()), pretty(&rest));
                let last = entries.last().map(|(_, at, v)| (*at, v.end()));
                let out = put_last(src, node, last, &piece);
                return Ok(Some(if fresh { out + "\n" } else { out }));
            }
        }
    }
    let Node::Arr { items, .. } = node else { return Err(format!("{} 不是列表", path.join("."))) };
    if items.iter().any(|n| value(n) == *item) {
        return Ok(None);
    }
    let last = items.last().map(|n| (n.start(), n.end()));
    Ok(Some(put_last(src, node, last, &pretty(item))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comments_and_trailing_commas_are_read() {
        let t = "// mine\n{\n  /* a */ \"a\": [1, 2,], // b\n  \"b\": {\"c\": \"x//y\",},\n}\n";
        assert_eq!(value(&parse(t).unwrap()), json!({"a": [1, 2], "b": {"c": "x//y"}}));
        for bad in ["{", "{\"a\" 1}", "{} x", "/* open", "[1,,2]"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(value(&parse("\u{feff}{}").unwrap()), json!({}));
    }

    /// Review N1: nesting past 128 levels is refused, not followed down until the stack runs out.
    #[test]
    fn deep_nesting_is_refused() {
        let deep = |n: usize| format!("{{\"a\": {}{}}}", "[".repeat(n), "]".repeat(n));
        assert!(parse(&deep(126)).is_ok());
        for n in [200, 10_000] {
            assert!(parse(&deep(n)).is_err(), "{n}");
            assert!(add_item(&deep(n), &["b"], &json!(1)).is_err(), "{n}");
        }
    }

    #[test]
    fn an_item_goes_in_place() {
        let t = "{\n  // keep me\n  \"permissions\": {\n    \"deny\": [\"Read(./.env)\"],\n    \"allow\": []\n  },\n  \"z\": 1\n}\n";
        let got = add_item(t, &["permissions", "deny"], &json!("Read(//l/**)")).unwrap().unwrap();
        assert_eq!(got, "{\n  // keep me\n  \"permissions\": {\n    \"deny\": [\"Read(./.env)\",\n      \"Read(//l/**)\"],\n    \"allow\": []\n  },\n  \"z\": 1\n}\n");
        assert_eq!(add_item(&got, &["permissions", "deny"], &json!("Read(//l/**)")).unwrap(), None, "there already");
        // Missing on the way: made, after what is there.
        let got = add_item(t, &["sandbox", "filesystem", "denyRead"], &json!("/l")).unwrap().unwrap();
        assert_eq!(value(&parse(&got).unwrap())["sandbox"], json!({"filesystem": {"denyRead": ["/l"]}}));
        assert!(got.starts_with("{\n  // keep me\n  \"permissions\"") && got.contains("\"z\": 1,\n  \"sandbox\": {"), "{got}");
        // Into an empty one, a trailing comma kept, a new file.
        let got = add_item("{\"a\": []}", &["a"], &json!(1)).unwrap().unwrap();
        assert_eq!(value(&parse(&got).unwrap()), json!({"a": [1]}));
        let got = add_item("[\n  {\"x\": 1},\n]", &[], &json!({"x": 2})).unwrap().unwrap();
        assert_eq!(value(&parse(&got).unwrap()), json!([{"x": 1}, {"x": 2}]));
        assert!(got.starts_with("[\n  {\"x\": 1},\n  {"), "{got}");
        let got = add_item("", &["a", "b"], &json!("x")).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&got).unwrap(), json!({"a": {"b": ["x"]}}), "plain JSON when there was none");
        // What a strict file was, it stays.
        let got = add_item("{\"p\": {\"deny\": [\"a\"]}}", &["p", "deny"], &json!("b")).unwrap().unwrap();
        assert_eq!(serde_json::from_str::<Value>(&got).unwrap(), json!({"p": {"deny": ["a", "b"]}}));
        // Of another type on the way: not added, said.
        assert!(add_item("{\"a\": \"x\"}", &["a"], &json!(1)).is_err());
        assert!(add_item("{\"a\": 1}", &["a", "b"], &json!(1)).is_err());
    }
}
