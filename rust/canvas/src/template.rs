//! Templates (canvas spec §8): how records become a picture, written in YAML, no code. Two axes,
//! one structure, which fields go on a card, the colours and the limits. Seven come built in (A2);
//! a canvas directory's `templates/<id>.yaml` replaces the built-in one of the same id
//! (A3), and a container's `params` is merged over the template (A4).

use std::collections::BTreeMap;
use std::fmt;

use serde_json::{Map, Number, Value};
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::Marker;
use yaml_rust2::{Yaml, YamlLoader};

use crate::doc::Rec;
use crate::schema::{Ck, Ty};

/// The reserved template name of a container whose source is a text diagram (A5): no template
/// file is looked up for it.
pub const MERMAID: &str = "mermaid";

macro_rules! builtin {
    ($id:literal) => {
        ($id, include_str!(concat!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/templates/", $id, ".yaml")))
    };
}

/// The seven starter templates, compiled in from the schema directory (A2): `(id, YAML)`.
pub const BUILTIN: [(&str, &str); 7] = [
    builtin!("lanes"),
    builtin!("board"),
    builtin!("release"),
    builtin!("incident"),
    builtin!("risk"),
    builtin!("metrics"),
    builtin!("roundtable"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub id: String,
    pub title: Option<String>,
    pub unit: Unit,
    pub needs: Needs,
    pub x: Axis,
    pub y: Axis,
    /// `none`, `connected`, `nested`, `matrix`, `aggregate` or `ring`; the list form
    /// (`[nested, connected]`) is kept joined with commas.
    pub structure: String,
    pub card: Slots,
    pub tone: Option<Tone>,
    pub limits: Limits,
    pub edges: Option<EdgeRule>,
    pub export: Vec<String>,
}

/// What one card stands for: one record, or the latest record of one `key`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Unit {
    #[default]
    Record,
    Key,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Needs {
    pub kind: Vec<String>,
    pub class: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Axis {
    #[default]
    None,
    Category { field: String, values: Vec<Value>, labels: BTreeMap<String, String> },
    Time { field: String, until: Option<String>, scale: Scale },
    Order { field: String },
    Cards,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Scale {
    Day,
    Week,
    Month,
    Quarter,
    #[default]
    Auto,
}

/// Which field each of the five places on a card shows (a dotted path into the record).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slots {
    pub title: String,
    pub sub: Option<String>,
    pub badge: Option<String>,
    pub value: Option<String>,
    pub unit: Option<String>,
}

impl Default for Slots {
    fn default() -> Self {
        Slots { title: "title".into(), sub: None, badge: None, value: None, unit: None }
    }
}

/// The four tones (§8); the colour each one gets is the derivation's business.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneWord {
    Ok,
    Warn,
    Bad,
    Idle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    pub field: String,
    /// By the canonical string of the value (A12).
    pub map: BTreeMap<String, ToneWord>,
    pub steps: Vec<Step>,
    /// The YAML's `else`.
    pub otherwise: Option<ToneWord>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub below: Option<f64>,
    pub above: Option<f64>,
    pub tone: ToneWord,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most cards a container shows; 200 when not written.
    pub cards: usize,
    /// The most cards one lane should hold, by the lane's canonical value.
    pub per: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeRule {
    pub rel: Vec<String>,
    pub label: Option<String>,
}

/// A template that cannot be used: the file (relative to the canvas directory, or the built-in
/// one), the line when YAML gave one, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateErr {
    /// Empty when the fault is the container's `params`, not the file's, or when there is no
    /// such template (`missing`).
    pub file: String,
    pub line: Option<usize>,
    pub why: String,
    pub missing: bool,
}

impl TemplateErr {
    /// There is no template of that name: neither in the canvas directory nor built in.
    pub fn is_missing(&self) -> bool {
        self.missing
    }
}

impl fmt::Display for TemplateErr {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            _ if self.file.is_empty() => write!(f, "{}", self.why),
            Some(line) => write!(f, "{} 第 {line} 行：{}", self.file, self.why),
            None => write!(f, "{}：{}", self.file, self.why),
        }
    }
}

/// Reads YAML into JSON: exactly one document. A mapping key that is a number or true/false
/// becomes its canonical string (`risk`'s labels may be keyed by numbers); any other
/// key, an alias, and a number JSON cannot hold (`.nan`, `.inf`) are refused. The line is
/// the one yaml-rust2 gives, 1-based.
pub fn yaml_to_json(text: &str) -> Result<Value, (Option<usize>, String)> {
    // yaml-rust2's words are English: only where (its column is 0-based).
    let docs = YamlLoader::load_from_str(text).map_err(|e| (Some(e.marker().line()), format!("第 {} 列读不懂", e.marker().col() + 1)))?;
    // The loader quietly copies what an alias points to, so the aliases are looked for apart.
    let mut aliases = FirstAlias(None);
    if Parser::new_from_str(text).load(&mut aliases, true).is_ok() {
        if let Some(line) = aliases.0 {
            return Err((Some(line), "模板里不能用别名（*名字）".into()));
        }
    }
    match docs.as_slice() {
        [one] => json_of(one).map_err(|why| (None, why)),
        [] => Err((None, "模板是空的".into())),
        _ => Err((None, "一个模板文件只能写一份文档（不要用 ---）".into())),
    }
}

/// Remembers the line of the first alias.
struct FirstAlias(Option<usize>);

impl MarkedEventReceiver for FirstAlias {
    fn on_event(&mut self, ev: Event, mark: Marker) {
        if matches!(ev, Event::Alias(_)) && self.0.is_none() {
            self.0 = Some(mark.line());
        }
    }
}

fn json_of(y: &Yaml) -> Result<Value, String> {
    Ok(match y {
        Yaml::Null => Value::Null,
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Integer(i) => Value::from(*i),
        Yaml::Real(s) => match y.as_f64().and_then(Number::from_f64) {
            Some(n) => Value::Number(n),
            None => return Err(format!("{s} 不是能用的数")),
        },
        Yaml::String(s) => Value::String(s.clone()),
        Yaml::Array(items) => Value::Array(items.iter().map(json_of).collect::<Result<_, _>>()?),
        Yaml::Hash(h) => {
            let mut m = Map::new();
            for (k, v) in h {
                let key = match k {
                    Yaml::String(s) => s.clone(),
                    Yaml::Integer(_) | Yaml::Real(_) | Yaml::Boolean(_) => canon(&json_of(k)?),
                    _ => return Err("映射的键要是文字、数或 true/false".into()),
                };
                if m.insert(key.clone(), json_of(v)?).is_some() {
                    return Err(format!("键 {key} 写了两次"));
                }
            }
            Value::Object(m)
        }
        Yaml::Alias(_) | Yaml::BadValue => return Err("模板里有读不懂的值".into()),
    })
}

const ID_RULE: &str = "要以小写字母开头，只用小写字母、数字和 -，最长 32 个字";
const UNITS: &[&str] = &["record", "key"];
const STRUCTURES: &[&str] = &["none", "connected", "nested", "matrix", "aggregate", "ring"];
const SLOTS: &[&str] = &["title", "sub", "badge", "value", "unit"];
const TONES: &[&str] = &["ok", "warn", "bad", "idle"];
const SCALES: &[&str] = &["day", "week", "month", "quarter", "auto"];
const MARKS: &[&str] = &["line", "area", "bar", "point"];
/// The ways to write an axis as an object: the key that names it, and every key it may have.
const AXES: &[(&str, &[&str])] = &[
    ("category", &["category", "values", "labels"]),
    ("time", &["time", "until", "scale"]),
    ("order", &["order"]),
    ("cards", &["cards"]),
];

fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Every problem with a template, by `template.schema.json`; empty when there is none. Each
/// problem names the key it is about. Top-level keys the schema does not name are let through.
pub fn check_template(v: &Value) -> Vec<String> {
    let Some(t) = v.as_object() else { return vec!["模板要是一个映射（键: 值）".into()] };
    let mut out = Vec::new();
    let mut ck = Ck { who: String::new(), out: &mut out };
    if let Some(id) = ck.get(t, "", "id", Ty::Str, true).and_then(Value::as_str) {
        if !is_id(id) {
            ck.bad(format_args!("id 是 {id}，{ID_RULE}"));
        }
    }
    ck.get(t, "", "v", Ty::V1, true);
    ck.get(t, "", "title", Ty::Str, false);
    ck.get(t, "", "unit", Ty::One(UNITS), false);
    ck.get(t, "", "group", Ty::Str, false);
    if let Some(n) = ck.obj(t, "", "needs", false) {
        ck.list(n, "needs", "kind", Ty::Str);
        ck.list(n, "needs", "class", Ty::Str);
    }
    if let Some(l) = ck.obj(t, "", "layout", true) {
        for k in ["x", "y"] {
            if let Some(a) = l.get(k) {
                check_axis(&mut ck, &format!("layout.{k}"), a);
            }
        }
        if let Some(s) = ck.get(l, "layout", "structure", Ty::Any, true) {
            check_structure(&mut ck, s);
        }
    }
    if let Some(card) = ck.obj(t, "", "card", false) {
        for (k, v) in card {
            if !SLOTS.contains(&k.as_str()) {
                ck.bad(format_args!("card.{k} 不认识：card 只有 {}", SLOTS.join("、")));
            } else if !v.is_string() {
                ck.bad(format_args!("card.{k} 要是文字"));
            }
        }
    }
    if let Some(tone) = ck.obj(t, "", "tone", false) {
        ck.get(tone, "tone", "field", Ty::Str, true);
        if let Some(map) = ck.obj(tone, "tone", "map", false) {
            for k in map.keys() {
                ck.get(map, "tone.map", k, Ty::One(TONES), false);
            }
        }
        let steps = ck.get(tone, "tone", "steps", Ty::Arr, false).and_then(Value::as_array);
        for (i, s) in steps.map(Vec::as_slice).unwrap_or_default().iter().enumerate() {
            let path = format!("tone.steps 第 {} 项", i + 1);
            let Some(s) = s.as_object() else {
                ck.bad(format_args!("{path}要是对象"));
                continue;
            };
            ck.get(s, &path, "tone", Ty::One(TONES), true);
            ck.get(s, &path, "below", Ty::Num, false);
            ck.get(s, &path, "above", Ty::Num, false);
        }
        ck.get(tone, "tone", "else", Ty::One(TONES), false);
    }
    if let Some(limits) = ck.obj(t, "", "limits", false) {
        if let Some(n) = ck.get(limits, "limits", "cards", Ty::Int, false).and_then(Value::as_i64) {
            if n < 1 {
                ck.bad("limits.cards 不能小于 1");
            }
        }
        if let Some(per) = ck.obj(limits, "limits", "per", false) {
            for k in per.keys() {
                ck.get(per, "limits.per", k, Ty::Size, false);
            }
        }
    }
    if let Some(e) = ck.obj(t, "", "edges", false) {
        ck.list(e, "edges", "rel", Ty::Str);
        ck.get(e, "edges", "label", Ty::Str, false);
    }
    if let Some(c) = ck.obj(t, "", "cell", false) {
        ck.list(c, "cell", "rel", Ty::Str);
        ck.get(c, "cell", "show", Ty::Str, false);
    }
    ck.obj(t, "", "summary", false);
    if let Some(c) = ck.obj(t, "", "chart", false) {
        ck.list(c, "chart", "transform", Ty::Obj);
        ck.get(c, "chart", "mark", Ty::One(MARKS), true);
        ck.get(c, "chart", "encoding", Ty::Obj, true);
    }
    ck.list(t, "", "export", Ty::Str);
    out
}

/// One of the five ways to write an axis, with no other key.
fn check_axis(ck: &mut Ck, path: &str, v: &Value) {
    if v.as_str() == Some("none") {
        return;
    }
    let Some(a) = v.as_object() else {
        ck.bad(format_args!("{path} 要是 none，或者 category、time、order、cards 之一的写法"));
        return;
    };
    let named: Vec<_> = AXES.iter().filter(|(k, _)| a.contains_key(*k)).collect();
    let [(kind, keys)] = named.as_slice() else {
        ck.bad(format_args!("{path} 要写 category、time、order、cards 之中的一个"));
        return;
    };
    for k in a.keys() {
        if !keys.contains(&k.as_str()) {
            ck.bad(format_args!("{path}.{k} 不认识：{kind} 轴只能写 {}", keys.join("、")));
        }
    }
    match *kind {
        "category" => {
            ck.get(a, path, "category", Ty::Str, true);
            ck.get(a, path, "values", Ty::Arr, false);
            if let Some(labels) = ck.obj(a, path, "labels", false) {
                for k in labels.keys() {
                    ck.get(labels, &format!("{path}.labels"), k, Ty::Str, false);
                }
            }
        }
        "time" => {
            ck.get(a, path, "time", Ty::Str, true);
            ck.get(a, path, "until", Ty::Str, false);
            ck.get(a, path, "scale", Ty::One(SCALES), false);
        }
        "order" => {
            ck.get(a, path, "order", Ty::Str, true);
        }
        _ => {
            if let Some(c) = ck.obj(a, path, "cards", true) {
                ck.list(c, &format!("{path}.cards"), "kind", Ty::Str);
            }
        }
    }
}

fn check_structure(ck: &mut Ck, v: &Value) {
    if v.as_str().is_some_and(|s| STRUCTURES.contains(&s)) {
        return;
    }
    let list = v.as_array().filter(|items| {
        !items.is_empty()
            && items.iter().all(|i| matches!(i.as_str(), Some("nested" | "connected")))
            && items.iter().enumerate().all(|(n, i)| !items[..n].contains(i))
    });
    if list.is_none() {
        ck.bad(format_args!(
            "layout.structure 只能是 {}，或者 nested、connected 组成的不重复的列表",
            STRUCTURES.join("、")
        ));
    }
}

/// A template from its JSON, after `check_template`; the reasons joined when it fails.
pub fn from_value(v: &Value) -> Result<Template, String> {
    let problems = check_template(v);
    if !problems.is_empty() {
        return Err(problems.join("；"));
    }
    let t = v.as_object().expect("checked: an object");
    let empty = Map::new();
    let sub = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_object).unwrap_or(&empty).clone();
    let layout = sub(t, "layout");
    let card = sub(t, "card");
    let structure = match &layout["structure"] {
        Value::Array(items) => items.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(","),
        s => s.as_str().unwrap_or_default().to_string(),
    };
    Ok(Template {
        id: text(t, "id").unwrap_or_default(),
        title: text(t, "title"),
        unit: if text(t, "unit").as_deref() == Some("key") { Unit::Key } else { Unit::Record },
        needs: Needs { kind: texts(&sub(t, "needs"), "kind"), class: texts(&sub(t, "needs"), "class") },
        x: layout.get("x").map(axis_of).unwrap_or_default(),
        y: layout.get("y").map(axis_of).unwrap_or_default(),
        structure,
        card: Slots {
            title: text(&card, "title").unwrap_or_else(|| "title".into()),
            sub: text(&card, "sub"),
            badge: text(&card, "badge"),
            value: text(&card, "value"),
            unit: text(&card, "unit"),
        },
        tone: t.get("tone").and_then(Value::as_object).map(tone_of_value),
        limits: Limits {
            cards: sub(t, "limits").get("cards").and_then(Value::as_u64).map_or(200, |n| n as usize),
            per: sub(&sub(t, "limits"), "per").iter().filter_map(|(k, v)| Some((k.clone(), v.as_u64()?))).collect(),
        },
        edges: t.get("edges").and_then(Value::as_object).map(|e| EdgeRule { rel: texts(e, "rel"), label: text(e, "label") }),
        export: texts(t, "export"),
    })
}

fn text(m: &Map<String, Value>, k: &str) -> Option<String> {
    m.get(k).and_then(Value::as_str).map(String::from)
}

fn texts(m: &Map<String, Value>, k: &str) -> Vec<String> {
    let items = m.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    items.iter().filter_map(Value::as_str).map(String::from).collect()
}

fn axis_of(v: &Value) -> Axis {
    let Some(a) = v.as_object() else { return Axis::None };
    if let Some(field) = text(a, "category") {
        let labels = a.get("labels").and_then(Value::as_object);
        Axis::Category {
            field,
            values: a.get("values").and_then(Value::as_array).cloned().unwrap_or_default(),
            labels: labels.into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect(),
        }
    } else if let Some(field) = text(a, "time") {
        let scale = match text(a, "scale").as_deref() {
            Some("day") => Scale::Day,
            Some("week") => Scale::Week,
            Some("month") => Scale::Month,
            Some("quarter") => Scale::Quarter,
            _ => Scale::Auto,
        };
        Axis::Time { field, until: text(a, "until"), scale }
    } else if let Some(field) = text(a, "order") {
        Axis::Order { field }
    } else {
        Axis::Cards
    }
}

fn word(v: Option<&Value>) -> Option<ToneWord> {
    match v?.as_str()? {
        "ok" => Some(ToneWord::Ok),
        "warn" => Some(ToneWord::Warn),
        "bad" => Some(ToneWord::Bad),
        "idle" => Some(ToneWord::Idle),
        _ => None,
    }
}

fn tone_of_value(t: &Map<String, Value>) -> Tone {
    let map = t.get("map").and_then(Value::as_object);
    let steps = t.get("steps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    Tone {
        field: text(t, "field").unwrap_or_default(),
        map: map.into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), word(Some(v))?))).collect(),
        steps: steps
            .iter()
            .filter_map(|s| {
                let tone = word(s.get("tone"))?;
                Some(Step { below: s.get("below").and_then(Value::as_f64), above: s.get("above").and_then(Value::as_f64), tone })
            })
            .collect(),
        otherwise: word(t.get("else")),
    }
}

/// One template file: YAML, then the check. The line is there when YAML gave one.
pub fn parse(file: &str, text: &str) -> Result<Template, TemplateErr> {
    let v = yaml_to_json(text).map_err(|(line, why)| TemplateErr { file: file.into(), line, why, missing: false })?;
    from_value(&v).map_err(|why| TemplateErr { file: file.into(), line: None, why, missing: false })
}

/// Whether the derivation draws this template yet: lanes and cards (`none`) or a round table
/// (`ring`), with no `cards` axis.
pub fn drawable(t: &Template) -> bool {
    matches!(t.structure.as_str(), "none" | "ring") && !matches!(t.x, Axis::Cards) && !matches!(t.y, Axis::Cards)
}

/// A container's `params` over its template (A4): objects merge key by key, all the way down;
/// a list or a plain value replaces what was there.
pub fn merge(base: &Value, params: &Map<String, Value>) -> Value {
    if params.is_empty() {
        return base.clone();
    }
    let mut out = base.as_object().cloned().unwrap_or_default();
    for (k, p) in params {
        let next = match (out.get(k), p) {
            (Some(b @ Value::Object(_)), Value::Object(pm)) => merge(b, pm),
            _ => p.clone(),
        };
        out.insert(k.clone(), next);
    }
    Value::Object(out)
}

/// The template a container names, with its `params` merged in. `canvas_templates` holds the
/// canvas directory's template files by path relative to it (`templates/board.yaml`). A name with
/// a `/` or ending in `.yaml` is such a path (A6); any other name is an id, looked up as
/// `templates/<id>.yaml` first and among the built-in ones after. A canvas file that is broken is
/// an error, never a fall back to the built-in one (A3); so is one in `unreadable` (there but
/// not packed: too big, not text, past the limit), keyed like `canvas_templates`, with its reason.
pub fn resolve(
    name: &str,
    canvas_templates: &BTreeMap<String, String>,
    unreadable: &BTreeMap<String, String>,
    params: &Map<String, Value>,
) -> Result<Template, TemplateErr> {
    let err = |file: &str, line, why: String| TemplateErr { file: file.into(), line, why, missing: false };
    // No file is named: for an id, the person never wrote one.
    let missing = || TemplateErr { file: String::new(), line: None, why: format!("没有叫 {name} 的模板"), missing: true };
    let unread = |file: &str| unreadable.get(file).map(|why| err(file, None, why.clone()));
    let (file, text) = if name.contains('/') || name.ends_with(".yaml") {
        match canvas_templates.get(name) {
            Some(text) => (name.to_string(), text.as_str()),
            None => return Err(unread(name).unwrap_or_else(missing)),
        }
    } else {
        let path = format!("templates/{name}.yaml");
        match (canvas_templates.get(&path), unread(&path), BUILTIN.iter().find(|(id, _)| *id == name)) {
            (Some(text), _, _) => (path, text.as_str()),
            (None, Some(e), _) => return Err(e),
            (None, None, Some((_, text))) => (format!("内置的 {name}"), *text),
            (None, None, None) => return Err(missing()),
        }
    };
    let raw = yaml_to_json(text).map_err(|(line, why)| err(&file, line, why))?;
    let stem = file.strip_prefix("templates/").and_then(|f| f.strip_suffix(".yaml")).filter(|s| !s.contains('/'));
    if let (Some(stem), Some(id)) = (stem, raw.get("id").and_then(Value::as_str)) {
        if id != stem {
            return Err(err(&file, None, format!("模板的 id 要和文件名一样：文件是 {stem}.yaml，id 是 {id}")));
        }
    }
    // The template is checked as it is first, so a fault the params bring is laid at the
    // container's door, not the file's.
    let alone = from_value(&raw).map_err(|why| err(&file, None, why))?;
    if params.is_empty() {
        return Ok(alone);
    }
    from_value(&merge(&raw, params)).map_err(|why| err("", None, format!("这个容器的 params：{why}")))
}

/// A record's tone: `map` by the canonical string of the field (A12); for a number, the first
/// of `steps` it meets (`below`: less than; `above`: more than; both: both); else
/// `otherwise`.
pub fn tone_of(t: &Tone, rec: &Rec) -> Option<ToneWord> {
    if let Some(v) = path_value(rec, &t.field) {
        if let Some(w) = t.map.get(&canon(v)) {
            return Some(*w);
        }
        if let Some(n) = v.as_f64() {
            let hit = t.steps.iter().find(|s| s.below.is_none_or(|b| n < b) && s.above.is_none_or(|a| n > a));
            if let Some(s) = hit {
                return Some(s.tone);
            }
        }
    }
    t.otherwise
}

/// A field of a record by a dotted path: `fields.assignee`, `by.name`.
pub fn path_value<'a>(rec: &'a Rec, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let mut v = rec.get(parts.next()?)?;
    for p in parts {
        v = v.as_object()?.get(p)?;
    }
    Some(v)
}

/// The string a value is compared by (A12): a string as it is, a number in its shortest form
/// (`3.0` is `3`), `true`/`false`, anything else as compact JSON.
pub fn canon(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) if n.is_f64() => match n.as_f64() {
            // -0 too.
            Some(0.0) => "0".into(),
            Some(f) => f.to_string(),
            None => n.to_string(),
        },
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BURNDOWN: &str =
        include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/burndown.template.yaml");

    fn none() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().expect("an object")
    }

    fn builtin(id: &str) -> Template {
        resolve(id, &none(), &none(), &Map::new()).unwrap()
    }

    #[test]
    fn builtins_parse_and_pass() {
        assert_eq!(BUILTIN.len(), 7);
        for (id, text) in BUILTIN {
            let t = parse(id, text).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(t.id, id);
            assert_eq!(t.structure, if id == "roundtable" { "ring" } else { "none" }, "{id}");
            assert!(drawable(&t), "{id}");
            assert!(check_template(&yaml_to_json(text).unwrap()).is_empty(), "{id}");
        }

        let b = builtin("board");
        assert_eq!(b.title.as_deref(), Some("看板"));
        assert_eq!(b.unit, Unit::Key);
        assert_eq!(b.needs.kind, ["item"]);
        let Axis::Category { field, values, labels } = &b.x else { panic!("{:?}", b.x) };
        assert_eq!(field, "state");
        assert_eq!(values, &[json!("todo"), json!("doing"), json!("review"), json!("done")]);
        assert_eq!(labels["doing"], "进行中");
        assert_eq!(b.y, Axis::Order { field: "at".into() });
        assert_eq!(b.card.title, "title");
        assert_eq!(b.card.sub.as_deref(), Some("fields.assignee"));
        assert_eq!(b.card.badge.as_deref(), Some("fields.priority"));
        assert_eq!(b.card.value, None);
        assert_eq!(b.limits.cards, 200);
        assert_eq!(b.limits.per["doing"], 5);
        let edges = b.edges.as_ref().unwrap();
        assert_eq!(edges.rel, ["depends"]);
        assert_eq!(edges.label.as_deref(), Some("text"));
        assert_eq!(b.export, ["mermaid-kanban", "markdown"]);

        let l = builtin("lanes");
        assert_eq!(l.unit, Unit::Record);
        assert_eq!(l.x, Axis::Time { field: "at".into(), until: None, scale: Scale::Auto });
        assert_eq!(l.y, Axis::Category { field: "by.name".into(), values: vec![], labels: BTreeMap::new() });
        assert!(l.edges.is_none());

        let r = builtin("risk");
        let Axis::Category { values, .. } = &r.x else { panic!("{:?}", r.x) };
        assert_eq!(values, &[json!(1), json!(2), json!(3), json!(4), json!(5)]);
        assert_eq!(builtin("metrics").card.unit.as_deref(), Some("unit"));
        assert!(builtin("metrics").export.is_empty());

        let rt = builtin("roundtable");
        assert_eq!(rt.unit, Unit::Key);
        assert_eq!(rt.needs.kind, ["seat", "summary"]);
        assert_eq!(rt.x, Axis::Order { field: "fields.seat".into() });
        assert_eq!(rt.limits.cards, 64);
        assert_eq!(rt.edges.as_ref().unwrap().rel, ["says"]);
        assert_eq!(rt.edges.as_ref().unwrap().label, None);
    }

    #[test]
    fn burndown_example_passes_the_check() {
        let v = yaml_to_json(BURNDOWN).unwrap();
        assert_eq!(check_template(&v), Vec::<String>::new());
        let t = from_value(&v).unwrap();
        assert_eq!(t.structure, "aggregate");
        assert_eq!((t.x.clone(), t.y.clone()), (Axis::None, Axis::None));
    }

    #[test]
    fn template_refusals() {
        let cases = [
            ("id: Board\nv: 1\nlayout: {structure: none}\n", "id"),
            ("id: t\nv: 2\nlayout: {structure: none}\n", "v 是 2"),
            ("id: t\nv: 1\n", "layout"),
            ("id: t\nv: 1\nlayout: {x: {category: state, sort: asc}, structure: none}\n", "layout.x.sort"),
            ("id: t\nv: 1\nlayout: {x: {category: state, time: at}, structure: none}\n", "layout.x"),
            ("id: t\nv: 1\nlayout: {y: sideways, structure: none}\n", "layout.y"),
            ("id: t\nv: 1\nlayout: {structure: tree}\n", "layout.structure"),
            ("id: t\nv: 1\nlayout: {structure: none}\ncard: {title: title, color: red}\n", "card.color"),
            ("id: t\nv: 1\nlayout: {structure: none}\ntone: {map: {done: ok}}\n", "tone.field"),
            ("id: t\nv: 1\nlayout: {structure: none}\ntone: {field: state, map: {done: green}}\n", "tone.map.done"),
            ("id: t\nv: 1\nlayout: {structure: none}\nlimits: {cards: 0}\n", "limits.cards"),
            ("id: t\nv: 1\nlayout: {structure: none}\nlimits: {per: {doing: -1}}\n", "limits.per.doing"),
            ("id: t\nv: 1\nunit: card\nlayout: {structure: none}\n", "unit"),
            ("id: t\nv: 1\nlayout: {structure: none}\nchart: {mark: line}\n", "chart.encoding"),
        ];
        for (text, word) in cases {
            let e = parse("t.yaml", text).unwrap_err();
            assert_eq!(e.file, "t.yaml");
            assert!(e.why.contains(word), "{text:?}: {}", e.why);
        }
        // `ring` is a structure of its own, not one of the list form's.
        assert_eq!(parse("t.yaml", "id: t\nv: 1\nlayout: {structure: ring}\n").unwrap().structure, "ring");
        assert!(parse("t.yaml", "id: t\nv: 1\nlayout: {structure: [ring]}\n").unwrap_err().why.contains("layout.structure"));
        assert!(!drawable(&parse("t.yaml", "id: t\nv: 1\nlayout: {structure: matrix}\n").unwrap()));
        // Keys the template does not use at the top are let through.
        assert!(parse("t.yaml", "id: t\nv: 1\nlayout: {structure: none}\nx-note: hi\n").is_ok());

        let e = parse("t.yaml", "id: t\nv: 1\nlayout: {x: [\n").unwrap_err();
        assert!(e.line.is_some(), "{e:?}");
    }

    #[test]
    fn yaml_to_json_shapes() {
        let v = yaml_to_json("labels: {1: 低, true: 是, 2.0: 二}\nn: 3.0\nz: ~\n").unwrap();
        assert_eq!(v, json!({"labels": {"1": "低", "true": "是", "2": "二"}, "n": 3.0, "z": null}));
        let refused = [
            "a: &x 1\nb: *x\n",
            "a: .nan\n",
            "a: 1\n---\nb: 2\n",
            "",
            "{[1]: a}\n",
            "{1: a, \"1\": b}\n",
            "a: 1\na: 2\n",
        ];
        for text in refused {
            assert!(yaml_to_json(text).is_err(), "{text:?}");
        }
        assert_eq!(yaml_to_json("a: &x 1\nb: *x\n").unwrap_err().0, Some(2));
    }

    #[test]
    fn params_merge_deep() {
        let t = resolve("board", &none(), &none(), &obj(json!({"limits": {"per": {"doing": 3}}}))).unwrap();
        assert_eq!(t.limits.cards, 200);
        assert_eq!(t.limits.per["doing"], 3);

        let t = resolve("board", &none(), &none(), &obj(json!({"layout": {"x": {"category": "kind"}}}))).unwrap();
        let Axis::Category { field, values, labels } = &t.x else { panic!("{:?}", t.x) };
        assert_eq!(field, "kind");
        assert_eq!(values.len(), 4);
        assert_eq!(labels["done"], "完成");
        assert_eq!(t.y, Axis::Order { field: "at".into() });

        let t = resolve("board", &none(), &none(), &obj(json!({"export": ["markdown"]}))).unwrap();
        assert_eq!(t.export, ["markdown"]);

        let base = json!({"a": {"b": 1, "c": [1, 2]}, "d": 1});
        let merged = merge(&base, &obj(json!({"a": {"c": [3]}, "d": {"e": 2}})));
        assert_eq!(merged, json!({"a": {"b": 1, "c": [3]}, "d": {"e": 2}}));
        assert_eq!(merge(&base, &Map::new()), base);

        let e = resolve("board", &none(), &none(), &obj(json!({"limits": {"cards": 0}}))).unwrap_err();
        assert!(e.why.contains("limits.cards"), "{e}");
        // Only the params are wrong: they are the container's, not the template file's.
        assert_eq!(e.file, "");
        assert_eq!(e.to_string(), "这个容器的 params：limits.cards 不能小于 1");
        // A template that is wrong on its own is the file's fault, params or not.
        let mut dir = none();
        dir.insert("templates/board.yaml".into(), "id: board\nv: 1\nlayout: {structure: none}\nlimits: {cards: 0}\n".into());
        let e = resolve("board", &dir, &none(), &obj(json!({"title": "x"}))).unwrap_err();
        assert_eq!(e.file, "templates/board.yaml");
        assert!(!e.why.contains("params"), "{e}");
    }

    #[test]
    fn override_by_id() {
        let mut dir = none();
        dir.insert("templates/board.yaml".into(), "id: board\nv: 1\ntitle: 我的看板\nlayout: {structure: none}\n".into());
        dir.insert("mine/flow.yaml".into(), "id: flow\nv: 1\nlayout: {structure: none}\n".into());
        let t = resolve("board", &dir, &none(), &Map::new()).unwrap();
        assert_eq!(t.title.as_deref(), Some("我的看板"));
        assert_eq!(t.x, Axis::None);
        assert_eq!(resolve("lanes", &dir, &none(), &Map::new()).unwrap(), builtin("lanes"));
        assert_eq!(resolve("templates/board.yaml", &dir, &none(), &Map::new()).unwrap(), t);
        assert_eq!(resolve("mine/flow.yaml", &dir, &none(), &Map::new()).unwrap().id, "flow");

        // A template named by id is no file the person wrote: none is named.
        let e = resolve("nope", &dir, &none(), &Map::new()).unwrap_err();
        assert_eq!((e.to_string(), e.is_missing()), ("没有叫 nope 的模板".into(), true));
        let e = resolve("templates/nope.yaml", &dir, &none(), &Map::new()).unwrap_err();
        assert_eq!((e.to_string(), e.is_missing()), ("没有叫 templates/nope.yaml 的模板".into(), true));
        let mut broken = dir.clone();
        broken.insert("templates/board.yaml".into(), "id: [".into());
        assert!(!resolve("board", &broken, &none(), &Map::new()).unwrap_err().is_missing());
        assert!(resolve(MERMAID, &dir, &none(), &Map::new()).is_err());
    }

    /// A YAML fault is told by line and column, in Chinese only: yaml-rust2's words are English.
    #[test]
    fn yaml_fault_is_line_and_column_only() {
        let (line, why) = yaml_to_json("id: board\nlayout: {x: [}\n").unwrap_err();
        assert_eq!(line, Some(2));
        assert!(why.starts_with('第') && why.ends_with("列读不懂") && !why.chars().any(|c| c.is_ascii_alphabetic()), "{why}");
    }

    #[test]
    fn broken_override_is_an_error_not_the_builtin() {
        let mut dir = none();
        dir.insert("templates/board.yaml".into(), "id: board\nv: 1\nlayout: {x: [}\ncard: {title: title}\n".into());
        let e = resolve("board", &dir, &none(), &Map::new()).unwrap_err();
        assert_eq!(e.file, "templates/board.yaml");
        assert_eq!(e.line, Some(3), "{e}");
        // Other containers go on with the built-in ones.
        assert!(resolve("lanes", &dir, &none(), &Map::new()).is_ok());

        dir.insert("templates/board.yaml".into(), "id: other\nv: 1\nlayout: {structure: none}\n".into());
        let e = resolve("board", &dir, &none(), &Map::new()).unwrap_err();
        assert_eq!(e.file, "templates/board.yaml");
        assert!(e.why.contains("模板的 id 要和文件名一样"), "{e}");

        dir.insert("templates/board.yaml".into(), "id: board\nv: 1\nlayout: {structure: none}\nlimits: {cards: 0}\n".into());
        let e = resolve("board", &dir, &none(), &Map::new()).unwrap_err();
        assert!(e.why.contains("limits.cards"), "{e}");
    }

    #[test]
    fn unreadable_override_is_an_error_not_the_builtin() {
        let dir = none();
        let mut bad = none();
        bad.insert("templates/board.yaml".into(), "超过 256 KiB".into());
        bad.insert("mine/flow.yaml".into(), "不是文字".into());
        let e = resolve("board", &dir, &bad, &Map::new()).unwrap_err();
        assert_eq!(e.file, "templates/board.yaml");
        assert!(e.why.contains("超过 256 KiB"), "{e}");
        let e = resolve("mine/flow.yaml", &dir, &bad, &Map::new()).unwrap_err();
        assert_eq!(e.file, "mine/flow.yaml");
        assert!(e.why.contains("不是文字"), "{e}");
        assert!(resolve("lanes", &dir, &bad, &Map::new()).is_ok());
    }

    #[test]
    fn tone_map_and_steps() {
        let b = builtin("board");
        let tone = b.tone.as_ref().unwrap();
        let rec = |v: Value| obj(v);
        assert_eq!(tone_of(tone, &rec(json!({"state": "blocked"}))), Some(ToneWord::Bad));
        assert_eq!(tone_of(tone, &rec(json!({"state": "done"}))), Some(ToneWord::Ok));
        assert_eq!(tone_of(tone, &rec(json!({"state": "todo"}))), None);
        assert_eq!(tone_of(tone, &rec(json!({}))), None);

        let text = "id: m\nv: 1\nlayout: {structure: none}\n\
                    tone: {field: value, steps: [{below: 90, tone: bad}, {below: 99, tone: warn}], else: ok}\n";
        let m = parse("m.yaml", text).unwrap();
        let tone = m.tone.as_ref().unwrap();
        assert_eq!(tone_of(tone, &rec(json!({"value": 85}))), Some(ToneWord::Bad));
        assert_eq!(tone_of(tone, &rec(json!({"value": 97.5}))), Some(ToneWord::Warn));
        assert_eq!(tone_of(tone, &rec(json!({"value": 99.9}))), Some(ToneWord::Ok));
        assert_eq!(tone_of(tone, &rec(json!({}))), Some(ToneWord::Ok));

        let text = "id: m\nv: 1\nlayout: {structure: none}\n\
                    tone: {field: fields.n, map: {3: idle}, steps: [{above: 1, below: 5, tone: warn}]}\n";
        let tone = parse("m.yaml", text).unwrap().tone.unwrap();
        assert_eq!(tone_of(&tone, &rec(json!({"fields": {"n": 3.0}}))), Some(ToneWord::Idle));
        assert_eq!(tone_of(&tone, &rec(json!({"fields": {"n": "3"}}))), Some(ToneWord::Idle));
        assert_eq!(tone_of(&tone, &rec(json!({"fields": {"n": 4}}))), Some(ToneWord::Warn));
        assert_eq!(tone_of(&tone, &rec(json!({"fields": {"n": 5}}))), None);
        assert_eq!(tone_of(&tone, &rec(json!({"fields": {"n": 1}}))), None);
    }

    #[test]
    fn path_value_walks_dots() {
        let r = obj(json!({"title": "t", "by": {"name": "李"}, "fields": {"a": {"b": 2}, "s": "x"}}));
        assert_eq!(path_value(&r, "title"), Some(&json!("t")));
        assert_eq!(path_value(&r, "by.name"), Some(&json!("李")));
        assert_eq!(path_value(&r, "fields.a.b"), Some(&json!(2)));
        assert_eq!(path_value(&r, "fields.s.t"), None);
        assert_eq!(path_value(&r, "fields.nope"), None);
        assert_eq!(path_value(&r, ""), None);
    }

    #[test]
    fn canon_examples() {
        assert_eq!(canon(&json!(3)), "3");
        assert_eq!(canon(&json!(3.0)), "3");
        assert_eq!(canon(&json!("3")), "3");
        assert_eq!(canon(&json!(2.5)), "2.5");
        assert_eq!(canon(&json!(-0.0)), "0");
        assert_eq!(canon(&json!(true)), "true");
        assert_eq!(canon(&json!(null)), "null");
        assert_eq!(canon(&json!([1, "a"])), r#"[1,"a"]"#);
    }
}
