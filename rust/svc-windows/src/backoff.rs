//! Restart backoff: 1, 2, 4, … capped at 60 s; resets after a child runs at least 60 s.

use std::time::Duration;

const MIN_SECS: u64 = 1;
const MAX_SECS: u64 = 60;
const HEALTHY_RESET: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub struct Backoff {
    next_secs: u64,
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

impl Backoff {
    pub fn new() -> Self {
        Self { next_secs: MIN_SECS }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Duration {
        let d = Duration::from_secs(self.next_secs);
        self.next_secs = (self.next_secs.saturating_mul(2)).min(MAX_SECS);
        d
    }

    pub fn ran_for(&mut self, d: Duration) {
        if d >= HEALTHY_RESET {
            self.next_secs = MIN_SECS;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_sequence() {
        let mut b = Backoff::new();
        let got: Vec<u64> = (0..8).map(|_| b.next().as_secs()).collect();
        assert_eq!(got, vec![1, 2, 4, 8, 16, 32, 60, 60]);

        b.ran_for(Duration::from_secs(59));
        assert_eq!(b.next(), Duration::from_secs(60));

        b.ran_for(Duration::from_secs(61));
        assert_eq!(b.next(), Duration::from_secs(1));
        assert_eq!(b.next(), Duration::from_secs(2));
    }
}
