//! 系统资源 as a component (components spec §9): on by default, no settings. While on it is exactly the device load of
//! spec 2026-11-26; switched off, sampling stops, the hour of history is dropped and `load` / `watch_load` answer
//! `component_off`.

use super::LoadOpts;
use crate::components::{Component, Ctx, Run, RunAs, Spec};
use crate::state::State;
use std::sync::Arc;

pub const ID: &str = "load";

pub static SPEC: Spec = Spec {
    id: ID,
    name: "系统资源",
    desc: "CPU、内存、磁盘、温度，快到边界时提醒",
    default_on: true,
    run_as: RunAs::Service,
    config_version: 0,
};

/// The sampler's settings (a fake one in the testkit).
pub struct LoadComponent(pub LoadOpts);

impl Component<State> for LoadComponent {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn run(&self, state: Arc<State>, ctx: Ctx) -> Run {
        let opts = self.0.clone();
        Box::pin(async move {
            let Some(load) = state.load.clone() else { anyhow::bail!("no load history") };
            let mut tick = load.tick.subscribe();
            tick.mark_unchanged();
            let first = {
                let ctx = ctx.clone();
                async move {
                    if tick.changed().await.is_ok() {
                        ctx.running();
                    }
                    std::future::pending::<()>().await
                }
            };
            tokio::select! {
                _ = super::task::run(state.clone(), opts) => {}
                _ = first => {}
                _ = ctx.stopped() => {}
            }
            Ok(())
        })
    }

    fn off(&self, state: &State) {
        if let Some(load) = &state.load {
            *load.hist.lock().unwrap() = Default::default();
        }
    }
}
