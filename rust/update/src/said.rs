//! Words for a person, carried as a code (i18n spec §2.3). The updater's failures travel as Chinese `String`s
//! (`Failure::reason`, `InstallError::Failed`, the `Switcher` replies, `rapp-daemon` / `rapp-svc` replies). Each
//! is made with [`say`], which keeps a code that never changes with the language, and the blanks (`args`) that fill
//! it, beside the text; whoever sends the text on looks its codes up with [`parts_of`] (the status's
//! `error_codes`), never by matching the Chinese against constants. A text that came from another process is
//! [`note`]d with the codes its reply carried. The Chinese itself stays as it was: old apps and the CLI show it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;

/// One part of a text: `{"code": …, "args": {…}}` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub code: String,
    #[serde(default)]
    pub args: Map<String, Value>,
}

/// How many texts are remembered; past it the memory starts again (a text is looked up right after it is made).
const KEEP: usize = 512;
static SAID: Mutex<Option<HashMap<String, Vec<Part>>>> = Mutex::new(None);

fn keep(text: &str, parts: Vec<Part>) {
    let mut g = SAID.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() >= KEEP && !m.contains_key(text) {
        m.clear();
    }
    m.insert(text.to_string(), parts);
}

/// `text` as it is, remembered as `code` filled with `args` (an object of strings and integers; anything else
/// counts as no blanks). The Chinese must come out of the code's zh words given `args`.
pub fn say(code: &str, args: Value, text: impl Into<String>) -> String {
    let text = text.into();
    let args = match args {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    keep(&text, vec![Part { code: code.to_string(), args }]);
    text
}

/// `texts` joined by `sep` (「；」); remembered as all their parts in order when every one has codes.
pub fn join(texts: &[&str], sep: &str) -> String {
    let text = texts.join(sep);
    let mut all = Vec::new();
    for t in texts {
        match parts_of(t) {
            Some(mut p) => all.append(&mut p),
            None => return text,
        }
    }
    keep(&text, all);
    text
}

/// The codes of a text made by [`say`] or [`join`] in this process, or [`note`]d; None for words without any.
pub fn parts_of(text: &str) -> Option<Vec<Part>> {
    SAID.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(text).cloned()
}

/// A text from another process remembered with the codes its reply carried; nothing when it carried none.
pub fn note(text: &str, parts: Option<Vec<Part>>) {
    if let Some(p) = parts.filter(|p| !p.is_empty()) {
        keep(text, p);
    }
}

/// `[{code, args}, …]` (a reply's `error_codes`) as parts; None when it is missing, empty or not that shape.
pub fn from_json(v: Option<&Value>) -> Option<Vec<Part>> {
    let p: Vec<Part> = serde_json::from_value(v?.clone()).ok()?;
    (!p.is_empty()).then_some(p)
}

/// The parts as `[{code, args}, …]`.
pub fn to_json(parts: &[Part]) -> Value {
    serde_json::to_value(parts).unwrap_or(Value::Null)
}

/// `text`'s codes as `[{code, args}, …]`, for a reply's `error_codes`; None for words without any.
pub fn codes_json(text: &str) -> Option<Value> {
    parts_of(text).map(|p| to_json(&p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn said_words_keep_their_code_beside_the_chinese() {
        let t = say("upd_test_said", json!({"exit": "7"}), "测试 退出码 7");
        assert_eq!(t, "测试 退出码 7");
        assert_eq!(codes_json(&t), Some(json!([{"code": "upd_test_said", "args": {"exit": "7"}}])));
        assert_eq!(parts_of("没人说过的话"), None);
        let a = say("upd_test_a", json!({}), "测试甲");
        let b = say("upd_test_b", json!({"name": "x"}), "测试乙 x");
        let j = join(&[&a, &b], "；");
        assert_eq!(j, "测试甲；测试乙 x");
        assert_eq!(codes_json(&j), Some(json!([{"code": "upd_test_a", "args": {}}, {"code": "upd_test_b", "args": {"name": "x"}}])));
        assert_eq!(parts_of(&join(&[&a, "没有 code 的一段"], "；")), None, "a part without a code leaves the whole uncoded");
    }

    #[test]
    fn codes_from_another_process() {
        let wire = json!([{"code": "upd_test_wire", "args": {"path": "/x"}}]);
        note("测试 来自管道", from_json(Some(&wire)));
        assert_eq!(codes_json("测试 来自管道"), Some(wire));
        assert_eq!(from_json(Some(&json!([]))), None);
        assert_eq!(from_json(Some(&json!("x"))), None);
        assert_eq!(from_json(None), None);
        assert_eq!(from_json(Some(&json!([{"code": "c"}]))).unwrap()[0].args, Map::new(), "args may be left out");
    }
}
