//! The project manager (项目经理) in the center service's `context` document: `projects.<id>.pm` is the device id of the
//! project's responsible Host. Shared by `rapp ctx pm` and the hub (the app's 项目经理 row), so both read the field,
//! change it and check who may be one the same way. Reading and writing the document itself is each side's own.

use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The project manager's device id in the `context` document, by project id. Only well-formed ids count.
pub fn pms_from(data: &Value) -> BTreeMap<String, String> {
    let Some(projects) = data.get("projects").and_then(Value::as_object) else { return BTreeMap::new() };
    projects
        .iter()
        .filter_map(|(id, e)| {
            let d = e.get("pm")?.as_str()?;
            rapp_net::crypto::is_valid_id(d).then(|| (id.clone(), d.to_string()))
        })
        .collect()
}

/// `doc` with the project's `pm` set to `device`, or removed for None; every other project and field stays. A null or
/// non-object document starts as `{"v":1,"projects":{}}`; removing from a project that has nothing else leaves it empty.
pub fn change_pm(doc: Value, id: &str, device: Option<&str>) -> Value {
    let mut doc = if doc.is_object() { doc } else { json!({"v": 1, "projects": {}}) };
    if !doc.get("projects").is_some_and(Value::is_object) {
        doc["projects"] = json!({});
    }
    match device {
        Some(d) => {
            let slot = &mut doc["projects"][id];
            if !slot.is_object() {
                *slot = json!({});
            }
            slot["pm"] = json!(d);
        }
        None => {
            if let Some(o) = doc["projects"].get_mut(id).and_then(Value::as_object_mut) {
                o.remove("pm");
            }
        }
    }
    doc
}

/// Whether `device` may be made a project manager: this device (`own`), or one the center service of the key knows.
pub fn of_the_key<'a>(device: &str, own: Option<&str>, mut known: impl Iterator<Item = &'a str>) -> bool {
    own == Some(device) || known.any(|k| k == device)
}

/// Why a project manager was not set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not a device id (9 digits, the first not 0).
    BadId,
    /// Not this device, nor one of the key.
    NotSameKey,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Refused::BadId => "bad_id",
            Refused::NotSameKey => "not_same_key",
        }
    }
}

/// `doc` with project `id`'s manager set to `device` after the checks `rapp ctx pm` makes (a well-formed id, this
/// device or one of the key), or removed for None, which needs no check.
pub fn set_pm<'a>(
    doc: Value,
    id: &str,
    device: Option<&str>,
    own: Option<&str>,
    known: impl Iterator<Item = &'a str>,
) -> Result<Value, Refused> {
    if let Some(d) = device {
        if !rapp_net::crypto::is_valid_id(d) {
            return Err(Refused::BadId);
        }
        if !of_the_key(d, own, known) {
            return Err(Refused::NotSameKey);
        }
    }
    Ok(change_pm(doc, id, device))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_well_formed_pms() {
        let data = json!({"v":1,"projects":{
            "a":{"repo":"r","pm":"250068177"},
            "b":{"pm":"12345"},
            "c":{"pm":250068177},
            "d":{"repo":"r2"},
            "e":"not an object"}});
        assert_eq!(pms_from(&data), BTreeMap::from([("a".to_string(), "250068177".to_string())]));
        assert!(pms_from(&json!(null)).is_empty());
        assert!(pms_from(&json!({"projects":[]})).is_empty());
    }

    #[test]
    fn setting_and_clearing_keep_everything_else() {
        let doc = json!({"v":1,"x":true,"projects":{"a":{"repo":"r","devices":["1"]},"b":{"repo":"s"}}});
        let set = change_pm(doc.clone(), "a", Some("250068177"));
        assert_eq!(set, json!({"v":1,"x":true,"projects":{"a":{"repo":"r","devices":["1"],"pm":"250068177"},"b":{"repo":"s"}}}));
        let again = change_pm(set.clone(), "a", Some("537063009"));
        assert_eq!(again["projects"]["a"]["pm"], "537063009");
        assert_eq!(change_pm(set, "a", None), doc);
        // Clearing what is not there changes nothing.
        assert_eq!(change_pm(doc.clone(), "zz", None)["projects"], doc["projects"]);
        // A project with nothing yet, in a document with nothing yet.
        assert_eq!(change_pm(Value::Null, "n", Some("250068177")), json!({"v":1,"projects":{"n":{"pm":"250068177"}}}));
        assert_eq!(change_pm(json!({"projects":"bad"}), "n", Some("250068177"))["projects"], json!({"n":{"pm":"250068177"}}));
    }

    #[test]
    fn only_this_device_or_one_of_the_key() {
        let known = ["537063009"];
        assert!(of_the_key("250068177", Some("250068177"), known.into_iter()));
        assert!(of_the_key("537063009", Some("250068177"), known.into_iter()));
        assert!(of_the_key("537063009", None, known.into_iter()));
        assert!(!of_the_key("999999999", Some("250068177"), known.into_iter()));
        assert!(!of_the_key("999999999", None, std::iter::empty()));
    }

    #[test]
    fn set_checks_before_it_changes() {
        let doc = json!({"v":1,"projects":{"a":{"repo":"r"}}});
        let known = ["537063009"];
        let set = set_pm(doc.clone(), "a", Some("537063009"), Some("250068177"), known.into_iter()).unwrap();
        assert_eq!(set["projects"]["a"], json!({"repo":"r","pm":"537063009"}));
        assert_eq!(set_pm(doc.clone(), "a", Some("250068177"), Some("250068177"), std::iter::empty()).unwrap()["projects"]["a"]["pm"], "250068177");
        assert_eq!(set_pm(doc.clone(), "a", Some("999999999"), Some("250068177"), known.into_iter()), Err(Refused::NotSameKey));
        assert_eq!(set_pm(doc.clone(), "a", Some("12345"), Some("12345"), ["12345"].into_iter()), Err(Refused::BadId));
        assert_eq!(set_pm(doc.clone(), "a", Some("012345678"), None, ["012345678"].into_iter()), Err(Refused::BadId));
        // Clearing needs no check, not even a center service that knows any device.
        assert_eq!(set_pm(set, "a", None, None, std::iter::empty()).unwrap(), doc);
        assert_eq!(Refused::BadId.code(), "bad_id");
        assert_eq!(Refused::NotSameKey.code(), "not_same_key");
    }
}
