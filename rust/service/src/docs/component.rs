//! 「实时文档」 as a component: off by default, and on it only reads until its one setting, `{"write":true}`, lets the user's
//! other devices change documents too (live documents spec §4, step 2 spec §4.1).

use super::store::Trouble;
use crate::components::{Component, Ctx, Run, RunAs, Spec, Why};
use crate::state::State;
use serde_json::{json, Value};
use std::sync::Arc;

pub static SPEC: Spec = Spec {
    id: super::ID,
    name: "实时文档",
    desc: "手机上开着的文档，电脑上一改就自己更新",
    default_on: false,
    run_as: RunAs::User,
    config_version: 1,
};

pub struct DocsComponent;

impl Component<State> for DocsComponent {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn check(&self, config: &Value) -> Result<(), String> {
        match config {
            Value::Null => Ok(()),
            Value::Object(o) if o.iter().all(|(k, v)| k == "write" && v.is_boolean()) => Ok(()),
            _ => Err("only write, true or false".into()),
        }
    }

    fn run(&self, state: Arc<State>, ctx: Ctx) -> Run {
        Box::pin(async move {
            state.docs.set_write(ctx.config["write"] == true);
            let says = |t| match why(t) {
                None => ctx.running(),
                Some(why) => ctx.degraded(why),
            };
            // Stopped only to be set up anew: those who watch hear what is new, and go on.
            let stays = || state.components.is_on(super::ID).then(|| state.components.config(super::ID)["write"] == true);
            tokio::select! {
                r = state.docs.run_on(ctx.stopped(), says, stays) => r,
                never = state.docs.tell_notes(&state) => match never {},
                never = state.docs.redo_all() => match never {},
            }
        })
    }
}

/// What the component's page says while versions cannot be kept.
fn why(t: Option<Trouble>) -> Option<Why> {
    Some(match t? {
        Trouble::KeptFull => Why::coded("comp_docs_kept_full", json!({}), "旧版本占满了 500 MB，先不收新的修改"),
        Trouble::Full => Why::coded("comp_docs_full", json!({}), "磁盘满了，更新照推，但不留旧版本"),
        Trouble::Unwritable => Why::coded("comp_docs_unwritable", json!({}), "旧版本存不下来，更新照推"),
    })
}
