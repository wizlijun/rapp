//! Settings of version 1 (spec 2026-12-09 §6): `patrol_minutes` becomes `say`, with the line that was fixed then, and
//! `blocked_minutes` goes. The only place in the component that knows that line and the old reminders' key.

use super::plan::HostCfg;
use crate::components::Upgrade;
use serde_json::{json, Map, Value};
use std::path::Path;

/// The line version 1 sent; from now on one of the user's settings.
pub const OLD_LINE: &str = "巡检";
/// The key of version 1's reminders: taken back once after the upgrade.
pub const OLD_KEY: &str = "host-blocked";
/// Version 1's minutes between two lines when its settings named none.
const OLD_EVERY: u64 = 15;

/// What becomes of the settings `config` of version `from`, of a component that is `on` or not. One that is on with
/// none saved ran on version 1's defaults; one that is off with none gets none. The error repeats nothing of them.
pub fn upgrade(from: u32, config: &Value, on: bool) -> Upgrade {
    if from != 1 {
        return Upgrade::Fail(format!("no upgrade from version {from}"));
    }
    let mut fields = match config {
        Value::Null if on => Map::new(),
        Value::Null => return Upgrade::Keep,
        Value::Object(m) => m.clone(),
        _ => return Upgrade::Fail("settings must be an object".into()),
    };
    if fields.contains_key("say") {
        return Upgrade::Fail("say is not a setting of version 1".into());
    }
    let mut minutes = |k: &str| match fields.remove(k) {
        None => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or(format!("{k} must be a whole number, 0 or more")),
    };
    let every = match (minutes("patrol_minutes"), minutes("blocked_minutes")) {
        (Ok(every), Ok(_)) => every.unwrap_or(OLD_EVERY),
        (Err(e), _) | (_, Err(e)) => return Upgrade::Fail(e),
    };
    if every > 0 {
        fields.insert("say".into(), json!({"every_minutes": every, "text": OLD_LINE}));
    }
    let new = Value::Object(fields);
    // What is wrong with the rest stays as it was, and is said as ever.
    match HostCfg::parse(&new, Path::new(""), 60) {
        Ok(_) => Upgrade::Replace(new),
        Err(e) => Upgrade::Fail(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(every: u64) -> Value {
        json!({"every_minutes": every, "text": "巡检"})
    }

    #[test]
    fn the_five_cases_of_the_spec() {
        let dir = if cfg!(windows) { "C:\\h" } else { "/h" };
        let old = json!({"patrol_minutes": 5, "blocked_minutes": 2, "name": "n", "dir": dir, "start": ["claude"]});
        let want = json!({"name": "n", "dir": dir, "start": ["claude"], "say": line(5)});
        // 1. Saved: turned, on or off.
        for on in [true, false] {
            assert_eq!(upgrade(1, &old, on), Upgrade::Replace(want.clone()), "{on}");
        }
        assert_eq!(upgrade(1, &json!({"blocked_minutes": 0}), false), Upgrade::Replace(json!({"say": line(15)})));
        assert_eq!(upgrade(1, &json!({"patrol_minutes": 0}), true), Upgrade::Replace(json!({})));
        // 2. On, never saved: version 1's defaults.
        assert_eq!(upgrade(1, &Value::Null, true), Upgrade::Replace(json!({"say": line(15)})));
        // 3. Off, never saved: nothing.
        assert_eq!(upgrade(1, &Value::Null, false), Upgrade::Keep);
        // 5. What cannot be turned is left.
        for bad in [
            json!({"patrol_minutes": -1}),
            json!({"patrol_minutes": 1.5}),
            json!({"blocked_minutes": "2"}),
            json!({"say": line(1)}),
            json!([1]),
            json!({"start": []}),
            json!({"zq": 1}),
        ] {
            assert!(matches!(upgrade(1, &bad, true), Upgrade::Fail(e) if !e.contains("zq")), "{bad}");
        }
        assert!(matches!(upgrade(2, &old, true), Upgrade::Fail(_)));
    }

    #[test]
    fn what_it_makes_is_good_settings() {
        let dir = Path::new(if cfg!(windows) { "C:\\h" } else { "/h" });
        for old in [json!({}), json!({"patrol_minutes": 1}), json!({"patrol_minutes": 0}), Value::Null] {
            let Upgrade::Replace(new) = upgrade(1, &old, true) else { panic!("{old}") };
            assert!(HostCfg::parse(&new, dir, 60).is_ok(), "{new}");
        }
    }
}
