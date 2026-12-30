//! Onboarding a Host (onboard spec §5, §8.4). For now only the hook after the owner picks; the rest comes with the
//! onboarding commands.

use crate::state::State;
use std::sync::Arc;

/// After the owner picked a face or a voice for the Host on `device` (spec R8.4).
pub(crate) async fn after_pick(_state: &Arc<State>, _device: &str) {}
