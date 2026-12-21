//! 「实时文档」 as a component: off by default, no settings (live documents spec §4).

use super::store::Trouble;
use crate::components::{Component, Ctx, Run, RunAs, Spec, Why};
use crate::state::State;
use serde_json::json;
use std::sync::Arc;

pub static SPEC: Spec = Spec {
    id: super::ID,
    name: "实时文档",
    desc: "手机上开着的文档，电脑上一改就自己更新",
    default_on: false,
    run_as: RunAs::User,
    config_version: 0,
};

pub struct DocsComponent;

impl Component<State> for DocsComponent {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn run(&self, state: Arc<State>, ctx: Ctx) -> Run {
        Box::pin(async move {
            let says = |t| match why(t) {
                None => ctx.running(),
                Some(why) => ctx.degraded(why),
            };
            state.docs.run(ctx.stopped(), says).await
        })
    }
}

/// What the component's page says while versions cannot be kept.
fn why(t: Option<Trouble>) -> Option<Why> {
    Some(match t? {
        Trouble::Full => Why::coded("comp_docs_full", json!({}), "磁盘满了，更新照推，但不留旧版本"),
        Trouble::Unwritable => Why::coded("comp_docs_unwritable", json!({}), "旧版本存不下来，更新照推"),
    })
}
