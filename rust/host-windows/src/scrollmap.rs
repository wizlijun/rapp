//! Scroll pixel deltas -> Windows wheel deltas with sub-notch remainder accumulation (spec §6.6).

/// Number of protocol scroll pixels equal to one Windows wheel notch (`WHEEL_DELTA = 120`).
pub const PIXELS_PER_NOTCH: f32 = 48.0;

/// Standard Windows mouse wheel delta per detent.
pub const WHEEL_DELTA: i32 = 120;

/// Accumulates fractional scroll pixels across events and emits Windows wheel deltas
/// in multiples of `WHEEL_DELTA` (120) per notch.
#[derive(Debug, Clone, Default)]
pub struct ScrollAcc {
    rem_x: f32,
    rem_y: f32,
}

impl ScrollAcc {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds `(dx, dy)` in protocol scroll pixels and returns `(hwheel_delta, wheel_delta)`.
    pub fn push(&mut self, dx: f32, dy: f32) -> (i32, i32) {
        (Self::step(&mut self.rem_x, dx), Self::step(&mut self.rem_y, dy))
    }

    fn step(rem: &mut f32, delta_px: f32) -> i32 {
        if !delta_px.is_finite() {
            return 0;
        }
        let clamped = delta_px.clamp(-10_000.0, 10_000.0);
        let total = *rem + clamped;
        let notches = (total / PIXELS_PER_NOTCH).trunc();
        *rem = total - notches * PIXELS_PER_NOTCH;
        (notches as i32).saturating_mul(WHEEL_DELTA)
    }
}
