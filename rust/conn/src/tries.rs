//! Rate limit for password guesses: too many misses in a window lock the door for a while.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rapp_net::crypto::ct_eq;

pub const TRY_WINDOW: Duration = Duration::from_secs(10 * 60);
pub const TRY_MAX: usize = 10;
pub const TRY_LOCK: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Pass {
    Ok,
    Wrong,
}

#[derive(Default)]
pub struct Tries {
    /// Times of recent misses, and until when the door is locked.
    state: Mutex<(VecDeque<Instant>, Option<Instant>)>,
}

impl Tries {
    pub fn new() -> Tries {
        Tries::default()
    }

    /// Compares `given` with `want`. While locked it answers `Wrong` without comparing.
    /// Only misses are recorded; the `TRY_MAX`th miss within `TRY_WINDOW` starts the lock.
    pub fn judge(&self, given: &str, want: &str, now: Instant) -> Pass {
        let mut st = self.state.lock().unwrap();
        let (misses, locked) = &mut *st;
        match *locked {
            Some(until) if now < until => return Pass::Wrong,
            Some(_) => *locked = None,
            None => {}
        }
        if ct_eq(given, want) {
            return Pass::Ok;
        }
        while misses.front().is_some_and(|t| now.saturating_duration_since(*t) > TRY_WINDOW) {
            misses.pop_front();
        }
        misses.push_back(now);
        if misses.len() >= TRY_MAX {
            misses.clear();
            *locked = Some(now + TRY_LOCK);
        }
        Pass::Wrong
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_lock_and_release() {
        let t = Tries::new();
        let t0 = Instant::now();
        assert_eq!(t.judge("pw", "pw", t0), Pass::Ok);
        for i in 0..TRY_MAX {
            assert_eq!(t.judge("x", "pw", t0 + Duration::from_secs(i as u64)), Pass::Wrong);
        }
        // locked: even the right password is Wrong
        assert_eq!(t.judge("pw", "pw", t0 + Duration::from_secs(60)), Pass::Wrong);
        assert_eq!(t.judge("pw", "pw", t0 + TRY_LOCK + Duration::from_secs(10)), Pass::Ok);
    }

    #[test]
    fn old_misses_fall_out_of_the_window() {
        let t = Tries::new();
        let t0 = Instant::now();
        for _ in 0..TRY_MAX - 1 {
            t.judge("x", "pw", t0);
        }
        assert_eq!(t.judge("x", "pw", t0 + TRY_WINDOW + Duration::from_secs(1)), Pass::Wrong);
        assert_eq!(t.judge("pw", "pw", t0 + TRY_WINDOW + Duration::from_secs(2)), Pass::Ok);
    }
}
