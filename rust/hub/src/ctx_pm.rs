//! 项目经理 for the app (ctx-project-pm): the app reads and writes the center service's `context` document itself, as it
//! reads it for the canvases; what the project manager field says, how it changes and who may be one are `rapp-ctx`'s,
//! the same code `rapp ctx pm` runs. Nothing here asks a device or the network.
//!
//! `{"cmd":"ctx_pm_read","data"}` answers `{"event":"ctx_pm_read","pms":{"<project id>":"<device id>"}}`.
//! `{"cmd":"ctx_pm_change","data","project","device"|null,"own"?,"known":[ids]}` answers `{"event":"ctx_pm_change","data"}`,
//! the document to write back, or `{"event":"ctx_pm_change","refused":"bad_id"|"not_same_key"}`. `own` is this
//! computer's device id (a phone has none); `known` the ids the center service lists for the key.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

pub(crate) fn command(cmd: &str, v: &Value) -> Result<Value> {
    let data = v.get("data").cloned().unwrap_or(Value::Null);
    match cmd {
        "ctx_pm_read" => Ok(json!({"event": cmd, "pms": rapp_ctx::pm::pms_from(&data)})),
        "ctx_pm_change" => {
            let project = v.get("project").and_then(Value::as_str).filter(|p| !p.is_empty()).context("missing project")?;
            let device = match v.get("device") {
                None | Some(Value::Null) => None,
                Some(Value::String(d)) => Some(d.as_str()),
                Some(_) => bail!("bad device"),
            };
            let own = v.get("own").and_then(Value::as_str);
            let known = v.get("known").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
            let known = known.iter().filter_map(Value::as_str);
            Ok(match rapp_ctx::pm::set_pm(data, project, device, own, known) {
                Ok(next) => json!({"event": cmd, "data": next}),
                Err(why) => json!({"event": cmd, "refused": why.code()}),
            })
        }
        _ => bail!("unknown command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Value {
        json!({"v":1,"projects":{"p1":{"repo":"git@x:r","devices":["250068177"],"pm":"250068177"},"p2":{"repo":"s"},"p3":{"pm":"bad"}}})
    }

    #[test]
    fn read_lists_each_projects_manager() {
        let ev = command("ctx_pm_read", &json!({"cmd":"ctx_pm_read","data":doc()})).unwrap();
        assert_eq!(ev, json!({"event":"ctx_pm_read","pms":{"p1":"250068177"}}));
        // No document yet: none.
        assert_eq!(command("ctx_pm_read", &json!({"cmd":"ctx_pm_read"})).unwrap()["pms"], json!({}));
    }

    #[test]
    fn change_sets_clears_and_keeps_the_rest() {
        let set = command(
            "ctx_pm_change",
            &json!({"data":doc(),"project":"p2","device":"537063009","own":"250068177","known":["537063009"]}),
        )
        .unwrap();
        assert_eq!(set["event"], "ctx_pm_change");
        assert_eq!(set["data"]["projects"]["p2"], json!({"repo":"s","pm":"537063009"}));
        assert_eq!(set["data"]["projects"]["p1"], doc()["projects"]["p1"]);
        let cleared = command("ctx_pm_change", &json!({"data":doc(),"project":"p1","device":null})).unwrap();
        assert_eq!(cleared["data"]["projects"]["p1"], json!({"repo":"git@x:r","devices":["250068177"]}));
        // A phone (no own id) may set a device of the key.
        let phone = command("ctx_pm_change", &json!({"data":null,"project":"p9","device":"537063009","known":["537063009"]})).unwrap();
        assert_eq!(phone["data"], json!({"v":1,"projects":{"p9":{"pm":"537063009"}}}));
    }

    #[test]
    fn change_refuses_as_the_command_does() {
        let other = command("ctx_pm_change", &json!({"data":doc(),"project":"p2","device":"999999999","own":"250068177","known":["537063009"]})).unwrap();
        assert_eq!(other, json!({"event":"ctx_pm_change","refused":"not_same_key"}));
        let bad = command("ctx_pm_change", &json!({"data":doc(),"project":"p2","device":"12","known":["12"]})).unwrap();
        assert_eq!(bad["refused"], "bad_id");
        assert!(command("ctx_pm_change", &json!({"data":doc(),"device":null})).is_err());
        assert!(command("ctx_pm_change", &json!({"data":doc(),"project":"p1","device":5})).is_err());
    }
}
