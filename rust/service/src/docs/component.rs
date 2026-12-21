//! 「实时文档」 as a component: off by default, no settings (live documents spec §4).

use crate::components::{Component, Ctx, Run, RunAs, Spec};
use crate::state::State;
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

    fn run(&self, _state: Arc<State>, ctx: Ctx) -> Run {
        Box::pin(async move {
            ctx.running();
            ctx.stopped().await;
            Ok(())
        })
    }
}
