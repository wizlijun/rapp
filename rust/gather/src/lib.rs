//! A gather record (spec §5–§6, `record.schema.json`): checking it, shared by the center
//! service, the local service and the `rapp gather` commands.
//!
//! Lengths count Unicode characters, not bytes. Keys this crate does not know are kept as
//! they came and are not checked; `seq` is the service's and a client's is dropped, not refused.

use serde_json::{Map, Value};

/// The most records one `add` takes.
pub const MAX_RECORDS: usize = 2000;
/// The largest `add` body, in bytes.
pub const MAX_ADD_BODY: usize = 4 * 1024 * 1024;

/// Why a record was refused: its `id` when it has a string one, and one sentence for people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bad {
    pub id: Option<String>,
    pub why: String,
}

/// A record is a link when it has `link`, or says `type: "link"`; any other is a card.
pub fn is_link(rec: &Map<String, Value>) -> bool {
    rec.contains_key("link") || rec.get("type").and_then(Value::as_str) == Some("link")
}

/// Checks one record against `record.schema.json`: first its shape (required keys and their
/// types), then values and lengths. Stops at the first fault.
pub fn check(rec: &Map<String, Value>) -> Result<(), Bad> {
    shape(rec).and_then(|()| values(rec)).map_err(|why| Bad {
        id: rec.get("id").and_then(Value::as_str).map(str::to_string),
        why,
    })
}

/// Required keys and the types of every key the schema names.
fn shape(rec: &Map<String, Value>) -> Result<(), String> {
    for k in ["id", "scope", "layer"] {
        need_str(rec, k)?;
    }
    match rec.get("at") {
        None => return Err("缺 at".into()),
        Some(v) if v.as_u64().is_none() => return Err("at 要写成 Unix 秒：0 或正整数".into()),
        Some(_) => {}
    }
    let by = match rec.get("by") {
        None => return Err("缺 by".into()),
        Some(Value::Object(by)) => by,
        Some(_) => return Err(r#"by 写错了，要写成 {"device":…,"who":…}"#.into()),
    };
    need_str_in(by, "by.", "device")?;
    need_str_in(by, "by.", "who")?;
    opt_str_in(by, "by.", "name")?;

    if let Some(v) = rec.get("v") {
        if v.as_u64() != Some(1) {
            return Err("v 只能是 1".into());
        }
    }
    let ty = match rec.get("type") {
        None => None,
        Some(Value::String(t)) if t == "card" || t == "link" => Some(t.as_str()),
        Some(_) => return Err("type 只能是 card、link".into()),
    };
    if is_link(rec) {
        let link = match rec.get("link") {
            None => return Err("缺 link".into()),
            Some(Value::Object(l)) => l,
            Some(_) => return Err(r#"link 写错了，要写成 {"from":…,"to":…,"rel":…}"#.into()),
        };
        if ty == Some("card") {
            return Err("卡片不能带 link".into());
        }
        for k in ["from", "to", "rel"] {
            need_str_in(link, "link.", k)?;
        }
        for k in ["kind", "title"] {
            opt_str(rec, k)?;
        }
    } else {
        need_str(rec, "kind")?;
        need_str(rec, "title")?;
    }
    for k in ["key", "state", "unit", "text", "src"] {
        opt_str(rec, k)?;
    }
    if let Some(v) = rec.get("until") {
        if v.as_u64().is_none() {
            return Err("until 要写成 Unix 秒：0 或正整数".into());
        }
    }
    if let Some(v) = rec.get("value") {
        if !v.is_number() {
            return Err("value 要写成一个数".into());
        }
    }
    if let Some(v) = rec.get("ref") {
        let Value::Object(r) = v else {
            return Err(r#"ref 写错了，要写成 {"url":…} 这样"#.into());
        };
        for k in ["session", "url", "file", "commit"] {
            opt_str_in(r, "ref.", k)?;
        }
    }
    if let Some(v) = rec.get("fields") {
        if !v.is_object() {
            return Err(r#"fields 写错了，要写成 {"名字":…} 这样"#.into());
        }
    }
    if let Some(v) = rec.get("gone") {
        if !v.is_boolean() {
            return Err("gone 只能是 true 或 false".into());
        }
    }
    Ok(())
}

/// Allowed values and lengths, on a record whose shape is already right.
fn values(rec: &Map<String, Value>) -> Result<(), String> {
    len(rec, "", "id", 1, 128)?;
    len(rec, "", "scope", 1, 64)?;
    let layer = str_of(rec, "layer");
    if layer != "project" && layer != "personal" {
        return Err("layer 只能是 project、personal".into());
    }
    let by = rec["by"].as_object().expect("checked by shape");
    if str_of(by, "device").is_empty() {
        return Err("by.device 不能是空的".into());
    }
    if !matches!(str_of(by, "who"), "host" | "person" | "program") {
        return Err("who 只能是 host、person、program".into());
    }
    len(by, "by.", "name", 0, 64)?;
    if str_of(rec, "scope") == "free" && layer != "personal" {
        return Err("scope 是 free 时 layer 只能是 personal".into());
    }
    len(rec, "", "kind", 1, 32)?;
    len(rec, "", "title", 1, 80)?;
    if let Some(Value::Object(link)) = rec.get("link") {
        len(link, "link.", "from", 1, usize::MAX)?;
        len(link, "link.", "to", 1, usize::MAX)?;
        len(link, "link.", "rel", 1, 32)?;
    }
    len(rec, "", "key", 1, 256)?;
    len(rec, "", "state", 0, 32)?;
    len(rec, "", "unit", 0, 16)?;
    len(rec, "", "text", 0, 500)?;
    len(rec, "", "src", 0, 32)?;
    Ok(())
}

fn need_str(m: &Map<String, Value>, k: &str) -> Result<(), String> {
    need_str_in(m, "", k)
}

fn need_str_in(m: &Map<String, Value>, at: &str, k: &str) -> Result<(), String> {
    match m.get(k) {
        None => Err(format!("缺 {at}{k}")),
        Some(_) => opt_str_in(m, at, k),
    }
}

fn opt_str(m: &Map<String, Value>, k: &str) -> Result<(), String> {
    opt_str_in(m, "", k)
}

fn opt_str_in(m: &Map<String, Value>, at: &str, k: &str) -> Result<(), String> {
    match m.get(k) {
        Some(v) if !v.is_string() => Err(format!("{at}{k} 要写成一段字")),
        _ => Ok(()),
    }
}

/// A string the shape check has already seen, or "" when absent.
fn str_of<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(Value::as_str).unwrap_or("")
}

/// When `k` is present, its length in characters is within `min..=max`.
fn len(m: &Map<String, Value>, at: &str, k: &str, min: usize, max: usize) -> Result<(), String> {
    let Some(s) = m.get(k).and_then(Value::as_str) else {
        return Ok(());
    };
    let n = s.chars().count();
    if n < min {
        Err(format!("{at}{k} 不能是空的"))
    } else if n > max {
        Err(format!("{at}{k} 超过 {max} 个字"))
    } else {
        Ok(())
    }
}

/// The month of Unix seconds `secs`, in UTC, as `YYYY-MM`.
pub fn utc_month(secs: u64) -> String {
    // Days to a civil date (Howard Hinnant's days_from_civil, inverted).
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
    const BAD: &str =
        include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/bad-records.ndjson");

    fn obj(s: &str) -> Map<String, Value> {
        match serde_json::from_str(s).unwrap() {
            Value::Object(m) => m,
            other => panic!("not an object: {other}"),
        }
    }

    fn card() -> Map<String, Value> {
        obj(r#"{"id":"c1","at":1797150000,"scope":"rapp","layer":"project","by":{"device":"250068177","who":"host"},"kind":"item","title":"t"}"#)
    }

    #[test]
    fn samples_all_pass() {
        let lines: Vec<&str> = GOOD.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 9);
        for l in lines {
            assert_eq!(check(&obj(l)).map_err(|b| b.why), Ok(()), "{l}");
        }
    }

    #[test]
    fn bad_samples_each_fail() {
        let lines: Vec<&str> = BAD.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 4);
        let want = [("x1", "title"), ("x2", "free"), ("x3", "who"), ("x4", "rel")];
        for (l, (id, word)) in lines.iter().zip(want) {
            let bad = check(&obj(l)).expect_err(l);
            assert_eq!(bad.id.as_deref(), Some(id));
            assert!(bad.why.contains(word), "{id}: {}", bad.why);
        }
    }

    #[test]
    fn lengths_count_chars_not_bytes() {
        let mut r = card();
        r.insert("title".into(), Value::from("字".repeat(80)));
        assert_eq!(check(&r).map_err(|b| b.why), Ok(()));
        r.insert("title".into(), Value::from("字".repeat(81)));
        let bad = check(&r).unwrap_err();
        assert!(bad.why.contains("title"), "{}", bad.why);
        assert!(bad.why.contains("80"), "{}", bad.why);

        let mut r = card();
        r.insert("id".into(), Value::from("汉".repeat(128)));
        assert_eq!(check(&r).map_err(|b| b.why), Ok(()));
        r.insert("id".into(), Value::from("汉".repeat(129)));
        assert!(check(&r).is_err());
    }

    #[test]
    fn card_with_link_is_bad() {
        let mut r = card();
        r.insert("type".into(), Value::from("card"));
        r.insert("link".into(), serde_json::json!({"from": "a", "to": "b", "rel": "depends"}));
        assert!(check(&r).is_err());
        // `link` alone makes it a link, whatever else it has.
        r.remove("type");
        assert!(is_link(&r));
        assert_eq!(check(&r).map_err(|b| b.why), Ok(()));
        // A link without `link` is not a link at all.
        let mut r = card();
        r.insert("type".into(), Value::from("link"));
        assert!(is_link(&r));
        assert!(check(&r).is_err());
    }

    #[test]
    fn at_must_be_non_negative_integer() {
        for at in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!("1")] {
            let mut r = card();
            r.insert("at".into(), at.clone());
            let bad = check(&r).expect_err(&at.to_string());
            assert!(bad.why.contains("at"), "{}", bad.why);
        }
        let mut r = card();
        r.insert("at".into(), Value::from(0));
        assert_eq!(check(&r).map_err(|b| b.why), Ok(()));
        r.remove("at");
        assert!(check(&r).is_err());
    }

    #[test]
    fn unknown_keys_pass() {
        let mut r = card();
        r.insert("fields".into(), serde_json::json!({"x-acme": 1, "tests": 3}));
        r.insert("x-foo".into(), serde_json::json!([1, {"a": null}]));
        assert_eq!(check(&r).map_err(|b| b.why), Ok(()));
    }

    #[test]
    fn is_link_by_key_or_type() {
        assert!(!is_link(&card()));
        let mut r = card();
        r.insert("type".into(), Value::from("card"));
        assert!(!is_link(&r));
    }

    #[test]
    fn utc_month_examples() {
        assert_eq!(utc_month(0), "1970-01");
        assert_eq!(utc_month(1_797_150_000), "2026-12");
        assert_eq!(utc_month(1_772_323_199), "2026-02"); // 2026-02-28 23:59:59 UTC
        assert_eq!(utc_month(1_772_323_200), "2026-03");
    }
}
