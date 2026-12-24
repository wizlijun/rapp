//! The owner's metrics and the picks (roundtable spec §10, plan Task 17): one document, kept in `<home>/metrics.json` and,
//! with a center service, in its prefs document `metrics`. Pure: validating a push, changing the document, listing it.
//!
//! `{"v":1,"items":[<metric>…],"pick":{"me":[name,name],"<device id>":[…]}}`; a metric is
//! `{"who":"me"|"<device id>","name","abbr","value":0-100,"level":"ok"|"warn"|"danger","note"?,"at":<s>,"ttl":<s>,"from":"put"}`.
//! Items keep the order they were first pushed in: a new push of the same `who` and `name` replaces it where it is.

use serde_json::{json, Map, Value};

pub const DOC: &str = "metrics";
pub const FILE: &str = "metrics.json";
/// How long a pushed metric counts as current when the push names no `ttl` (plan Task 17, 【我定的】): 6 hours.
pub const DEFAULT_TTL: u64 = 6 * 3600;
/// The longest `ttl` taken: 30 days.
pub const MAX_TTL: u64 = 30 * 24 * 3600;
/// The two rApp works out itself; nobody pushes or removes them.
pub const BUILTIN: [&str; 2] = ["load", "quota"];
/// The most metrics one `who` keeps.
pub const MAX_PER_WHO: usize = 20;
const MAX_NAME: usize = 32;
const MAX_NOTE: usize = 200;

/// Why a push, a removal or a pick was refused: the IPC `error`.
pub type Refusal = &'static str;

fn name_ok(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= MAX_NAME && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The metric `cmd` pushes (`who` already resolved to `me` or a device id), measured `now`.
pub fn metric_of(cmd: &Value, who: &str, now: u64) -> Result<Value, Refusal> {
    let name = cmd["name"].as_str().unwrap_or("");
    if !name_ok(name) {
        return Err("bad name");
    }
    if BUILTIN.contains(&name) {
        return Err("builtin");
    }
    let abbr = cmd["abbr"].as_str().unwrap_or("");
    if abbr.chars().count() != 2 || abbr.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("bad abbr");
    }
    let value = cmd["value"].as_f64().filter(|v| (0.0..=100.0).contains(v)).ok_or("bad value")?;
    let level = match cmd.get("level").and_then(Value::as_str) {
        None => "ok",
        Some(l @ ("ok" | "warn" | "danger")) => l,
        Some(_) => return Err("bad level"),
    };
    let ttl = match cmd.get("ttl") {
        None | Some(Value::Null) => DEFAULT_TTL,
        Some(t) => t.as_u64().filter(|t| (1..=MAX_TTL).contains(t)).ok_or("bad ttl")?,
    };
    let mut m = json!({"who": who, "name": name, "abbr": abbr, "value": value, "level": level, "at": now, "ttl": ttl, "from": "put"});
    if let Some(note) = cmd.get("note").and_then(Value::as_str) {
        let note: String = note.chars().filter(|c| !c.is_control()).take(MAX_NOTE).collect();
        let note = note.trim();
        if !note.is_empty() {
            m["note"] = json!(note);
        }
    }
    Ok(m)
}

/// `doc` as an object with `v`, `items` and `pick`; anything else starts empty.
pub fn tidy(doc: Value) -> Map<String, Value> {
    let mut m = match doc {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    if !m.get("items").is_some_and(Value::is_array) {
        m.insert("items".into(), json!([]));
    }
    if !m.get("pick").is_some_and(Value::is_object) {
        m.insert("pick".into(), json!({}));
    }
    m.insert("v".into(), json!(1));
    m
}

fn items(doc: &Map<String, Value>) -> &[Value] {
    doc.get("items").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn same(a: &Value, who: &str, name: &str) -> bool {
    a["who"] == who && a["name"] == name
}

/// Whether pushing `m` into `doc` would pass the `MAX_PER_WHO` of its `who` (a push that replaces one never does).
pub fn too_many(doc: &Value, m: &Value) -> bool {
    let d = tidy(doc.clone());
    let (who, name) = (m["who"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or(""));
    let list = items(&d);
    !list.iter().any(|x| same(x, who, name)) && list.iter().filter(|x| x["who"] == who).count() >= MAX_PER_WHO
}

/// `doc` with `m` in it: in place of the one with the same `who` and `name`, else last. Past `MAX_PER_WHO` it is left out.
pub fn put(doc: Value, m: &Value) -> Value {
    if too_many(&doc, m) {
        return Value::Object(tidy(doc));
    }
    let mut d = tidy(doc);
    let (who, name) = (m["who"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or(""));
    let list = d.get_mut("items").and_then(Value::as_array_mut).expect("tidy");
    match list.iter_mut().find(|x| same(x, who, name)) {
        Some(x) => *x = m.clone(),
        None => list.push(m.clone()),
    }
    Value::Object(d)
}

/// Whether `doc` has the metric `who`/`name`.
pub fn has(doc: &Value, who: &str, name: &str) -> bool {
    items(&tidy(doc.clone())).iter().any(|x| same(x, who, name))
}

/// `doc` without the metric `who`/`name`, and without it in `who`'s pick.
pub fn rm(doc: Value, who: &str, name: &str) -> Value {
    let mut d = tidy(doc);
    if let Some(list) = d.get_mut("items").and_then(Value::as_array_mut) {
        list.retain(|x| !same(x, who, name));
    }
    if let Some(p) = d.get_mut("pick").and_then(|p| p.get_mut(who)).and_then(Value::as_array_mut) {
        p.retain(|n| n != name);
    }
    Value::Object(d)
}

/// The names a pick takes: one or two, each a good name, not the same twice.
pub fn pick_names(names: &Value) -> Result<Vec<String>, Refusal> {
    let names: Vec<String> = names.as_array().ok_or("bad names")?.iter().map(|n| n.as_str().map(String::from).ok_or("bad names")).collect::<Result<_, _>>()?;
    if names.is_empty() || names.len() > 2 || names.iter().any(|n| !name_ok(n)) || (names.len() == 2 && names[0] == names[1]) {
        return Err("bad names");
    }
    Ok(names)
}

/// `doc` with `who`'s pick set to `names`.
pub fn set_pick(doc: Value, who: &str, names: &[String]) -> Value {
    let mut d = tidy(doc);
    d.get_mut("pick").and_then(Value::as_object_mut).expect("tidy").insert(who.into(), json!(names));
    Value::Object(d)
}

/// Whether metric `m` is past its `ttl` at `now`.
pub fn is_stale(m: &Value, now: u64) -> bool {
    let (at, ttl) = (m["at"].as_u64().unwrap_or(0), m["ttl"].as_u64().unwrap_or(0));
    now > at.saturating_add(ttl)
}

/// `m` with `stale: true` when it is past its `ttl` at `now`.
pub fn marked(mut m: Value, now: u64) -> Value {
    if is_stale(&m, now) {
        m["stale"] = json!(true);
    }
    m
}

/// The metrics `doc` keeps, of `who` when given, in the order first pushed, each marked stale or not.
pub fn listed(doc: &Value, who: Option<&str>, now: u64) -> Vec<Value> {
    items(&tidy(doc.clone())).iter().filter(|m| who.is_none_or(|w| m["who"] == w)).map(|m| marked(m.clone(), now)).collect()
}

/// The two names shown over `who`'s avatar: the ones picked; without a pick, `load` and `quota` for a Host and the
/// first two pushed for the owner (roundtable spec §10.3, 【我定的】).
pub fn pick_of(doc: &Value, who: &str) -> Vec<String> {
    let d = tidy(doc.clone());
    if let Some(p) = d["pick"].get(who).and_then(Value::as_array).filter(|p| !p.is_empty()) {
        return p.iter().filter_map(Value::as_str).map(String::from).collect();
    }
    if who != "me" {
        return BUILTIN.iter().map(|s| s.to_string()).collect();
    }
    items(&d).iter().filter(|m| m["who"] == "me").filter_map(|m| m["name"].as_str()).take(2).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(abbr: &str, value: Value) -> Result<Value, Refusal> {
        metric_of(&json!({"name": "sleep", "abbr": abbr, "value": value}), "me", 1000)
    }

    #[test]
    fn put_rejects_abbr_not_two_chars() {
        assert_eq!(push("S", json!(50)), Err("bad abbr"));
        assert_eq!(push("SLP", json!(50)), Err("bad abbr"));
        assert_eq!(push("", json!(50)), Err("bad abbr"));
        assert_eq!(push("S ", json!(50)), Err("bad abbr"));
        assert!(push("SL", json!(50)).is_ok());
        // Two characters, not two bytes.
        assert_eq!(push("睡眠", json!(50)).unwrap()["abbr"], "睡眠");
    }

    #[test]
    fn put_rejects_value_over_100() {
        assert_eq!(push("SL", json!(101)), Err("bad value"));
        assert_eq!(push("SL", json!(100.5)), Err("bad value"));
        assert_eq!(push("SL", json!(-1)), Err("bad value"));
        assert_eq!(push("SL", json!("50")), Err("bad value"));
        assert_eq!(push("SL", json!(100)).unwrap()["value"], 100.0);
        assert_eq!(push("SL", json!(0)).unwrap()["value"], 0.0);
    }

    #[test]
    fn put_takes_the_defaults_and_refuses_the_rest() {
        let m = push("SL", json!(62)).unwrap();
        assert_eq!(m, json!({"who":"me","name":"sleep","abbr":"SL","value":62.0,"level":"ok","at":1000,"ttl":DEFAULT_TTL,"from":"put"}));
        let p = |c: Value| metric_of(&c, "me", 1);
        assert_eq!(p(json!({"name":"load","abbr":"LD","value":1})), Err("builtin"));
        assert_eq!(p(json!({"name":"a b","abbr":"AB","value":1})), Err("bad name"));
        assert_eq!(p(json!({"name":"x","abbr":"AB","value":1,"level":"hot"})), Err("bad level"));
        assert_eq!(p(json!({"name":"x","abbr":"AB","value":1,"ttl":0})), Err("bad ttl"));
        let m = p(json!({"name":"x","abbr":"AB","value":1,"level":"danger","ttl":60,"note":" 睡得少\u{1b}[31m "})).unwrap();
        assert_eq!((&m["level"], &m["ttl"], &m["note"]), (&json!("danger"), &json!(60), &json!("睡得少[31m")));
    }

    #[test]
    fn stale_after_ttl() {
        let m = metric_of(&json!({"name":"x","abbr":"AB","value":1,"ttl":60}), "me", 1000).unwrap();
        assert!(!is_stale(&m, 1060));
        assert!(is_stale(&m, 1061));
        let doc = put(Value::Null, &m);
        assert_eq!(listed(&doc, None, 1060)[0].get("stale"), None);
        assert_eq!(listed(&doc, None, 1061)[0]["stale"], true);
    }

    #[test]
    fn a_push_replaces_in_place_and_rm_takes_it_from_the_pick() {
        let m = |name: &str, v: u64, at: u64| metric_of(&json!({"name":name,"abbr":"AB","value":v}), "me", at).unwrap();
        let doc = put(put(put(Value::Null, &m("a", 1, 1)), &m("b", 2, 1)), &m("a", 9, 5));
        let names: Vec<_> = listed(&doc, Some("me"), 5).iter().map(|x| (x["name"].clone(), x["value"].clone())).collect();
        assert_eq!(names, [(json!("a"), json!(9.0)), (json!("b"), json!(2.0))]);
        let doc = set_pick(doc, "me", &["b".into(), "a".into()]);
        let doc = rm(doc, "me", "a");
        assert!(!has(&doc, "me", "a"));
        assert_eq!(doc["pick"]["me"], json!(["b"]));
        assert!(listed(&doc, Some("dev1"), 5).is_empty());
    }

    #[test]
    fn one_who_keeps_at_most_twenty() {
        let mut doc = Value::Null;
        for i in 0..MAX_PER_WHO {
            doc = put(doc, &metric_of(&json!({"name":format!("m{i}"),"abbr":"AB","value":1}), "me", 1).unwrap());
        }
        let more = metric_of(&json!({"name":"more","abbr":"AB","value":1}), "me", 1).unwrap();
        assert!(too_many(&doc, &more));
        assert_eq!(listed(&put(doc.clone(), &more), None, 1).len(), MAX_PER_WHO);
        // Replacing one is fine; another who has its own twenty.
        assert!(!too_many(&doc, &metric_of(&json!({"name":"m0","abbr":"AB","value":5}), "me", 1).unwrap()));
        assert!(!too_many(&doc, &metric_of(&json!({"name":"more","abbr":"AB","value":5}), "dev", 1).unwrap()));
    }

    #[test]
    fn pick_defaults() {
        let m = |name: &str| metric_of(&json!({"name":name,"abbr":"AB","value":1}), "me", 1).unwrap();
        assert_eq!(pick_of(&Value::Null, "me"), Vec::<String>::new());
        assert_eq!(pick_of(&Value::Null, "dev1"), ["load", "quota"]);
        let doc = put(put(put(Value::Null, &m("sleep")), &m("mood")), &m("steps"));
        assert_eq!(pick_of(&doc, "me"), ["sleep", "mood"]);
        let doc = set_pick(doc, "me", &["steps".into()]);
        assert_eq!(pick_of(&doc, "me"), ["steps"]);
        let doc = set_pick(doc, "dev1", &["quota".into(), "load".into()]);
        assert_eq!(pick_of(&doc, "dev1"), ["quota", "load"]);
        // A pick emptied by removals falls back to the default.
        let doc = rm(doc, "me", "steps");
        assert_eq!(pick_of(&doc, "me"), ["sleep", "mood"]);
    }

    #[test]
    fn pick_names_takes_one_or_two() {
        assert_eq!(pick_names(&json!(["a", "b"])), Ok(vec!["a".to_string(), "b".to_string()]));
        assert_eq!(pick_names(&json!(["a"])), Ok(vec!["a".to_string()]));
        assert_eq!(pick_names(&json!([])), Err("bad names"));
        assert_eq!(pick_names(&json!(["a", "b", "c"])), Err("bad names"));
        assert_eq!(pick_names(&json!(["a", "a"])), Err("bad names"));
        assert_eq!(pick_names(&json!("a")), Err("bad names"));
    }

    #[test]
    fn a_document_that_is_not_one_starts_empty() {
        assert_eq!(Value::Object(tidy(json!([1, 2]))), json!({"v":1,"items":[],"pick":{}}));
        assert!(listed(&json!({"items": "x"}), None, 0).is_empty());
    }
}
