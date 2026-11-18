//! In-memory failed-login and auth-action throttling.
//!
//! Tracks failed attempts inside a sliding window per client key
//! (`DEFAULT_MAX_FAILURES = 10`, `DEFAULT_WINDOW_SECONDS = 300`).

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const DEFAULT_MAX_FAILURES: usize = 10;
const DEFAULT_WINDOW_SECONDS: u64 = 300;

pub struct LoginRateLimiter {
    window: Duration,
    max_failures: usize,
    attempts: Mutex<HashMap<String, Vec<Instant>>>,
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::new(
            DEFAULT_MAX_FAILURES,
            Duration::from_secs(DEFAULT_WINDOW_SECONDS),
        )
    }
}

impl LoginRateLimiter {
    pub fn new(max_failures: usize, window: Duration) -> Self {
        Self {
            window,
            max_failures,
            attempts: Mutex::new(HashMap::new()),
        }
    }

    fn prune(&self, list: &mut Vec<Instant>, now: Instant) {
        if let Some(cutoff) = now.checked_sub(self.window) {
            list.retain(|at| *at > cutoff);
        } else {
            list.clear();
        }
    }

    /// Returns `Some(retry_after_secs)` when `key` is currently blocked.
    pub fn check(&self, key: &str) -> Option<u64> {
        let now = Instant::now();
        let mut guard = self.attempts.lock();
        let list = guard.entry(key.to_string()).or_default();
        self.prune(list, now);
        if list.len() >= self.max_failures {
            let oldest = *list.first()?;
            let retry = self
                .window
                .saturating_sub(now.duration_since(oldest))
                .as_secs()
                .max(1);
            Some(retry)
        } else {
            None
        }
    }

    /// Record a failed attempt for `key` (prunes expired entries first).
    pub fn record_failure(&self, key: &str) {
        let now = Instant::now();
        let mut guard = self.attempts.lock();
        let list = guard.entry(key.to_string()).or_default();
        self.prune(list, now);
        list.push(now);
    }

    /// Clear the failure history for `key` (called after a successful attempt).
    pub fn reset(&self, key: &str) {
        self.attempts.lock().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max_failures() {
        let limiter = LoginRateLimiter::new(3, Duration::from_secs(300));
        assert!(limiter.check("1.2.3.4").is_none());
        limiter.record_failure("1.2.3.4");
        limiter.record_failure("1.2.3.4");
        assert!(limiter.check("1.2.3.4").is_none());
        limiter.record_failure("1.2.3.4");
        let retry = limiter.check("1.2.3.4");
        assert!(retry.is_some(), "third failure should block");
        assert!(retry.unwrap() >= 1);
    }

    #[test]
    fn reset_clears_block() {
        let limiter = LoginRateLimiter::new(2, Duration::from_secs(300));
        limiter.record_failure("ip");
        limiter.record_failure("ip");
        assert!(limiter.check("ip").is_some());
        limiter.reset("ip");
        assert!(limiter.check("ip").is_none());
    }

    #[test]
    fn keys_are_isolated() {
        let limiter = LoginRateLimiter::new(1, Duration::from_secs(300));
        limiter.record_failure("a");
        assert!(limiter.check("a").is_some());
        assert!(limiter.check("b").is_none());
    }

    #[test]
    fn expired_failures_do_not_block() {
        let limiter = LoginRateLimiter::new(1, Duration::from_secs(0));
        limiter.record_failure("ip");
        assert!(limiter.check("ip").is_none());
    }
}
