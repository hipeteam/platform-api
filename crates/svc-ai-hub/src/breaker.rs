//! Per-provider circuit breaker (closed -> open -> half-open -> closed).

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakerState {
    Closed,
    Open,
    HalfOpen,
}

#[derive(Debug)]
struct Entry {
    state: BreakerState,
    failures: u32,
    opened_at: Option<Instant>,
}

/// Tracks failures per provider and trips open after `threshold` consecutive
/// failures, staying open for `cooldown` before allowing a trial request.
#[derive(Debug)]
pub struct CircuitBreaker {
    threshold: u32,
    cooldown: Duration,
    entries: Mutex<HashMap<i32, Entry>>,
}

impl CircuitBreaker {
    pub fn new(threshold: u32, cooldown: Duration) -> Self {
        Self {
            threshold,
            cooldown,
            entries: Mutex::new(HashMap::new()),
        }
    }

    /// Whether a request to `provider_id` is currently permitted.
    pub fn allow(&self, provider_id: i32) -> bool {
        let mut entries = self.entries.lock();
        let entry = entries.entry(provider_id).or_insert(Entry {
            state: BreakerState::Closed,
            failures: 0,
            opened_at: None,
        });
        match entry.state {
            BreakerState::Closed => true,
            BreakerState::Open => {
                let cooled = entry
                    .opened_at
                    .map(|opened| opened.elapsed() >= self.cooldown)
                    .unwrap_or(true);
                if cooled {
                    entry.state = BreakerState::HalfOpen;
                    true
                } else {
                    false
                }
            }
            BreakerState::HalfOpen => true,
        }
    }

    /// Record a successful call: reset the breaker to closed.
    pub fn record_success(&self, provider_id: i32) {
        let mut entries = self.entries.lock();
        if let Some(entry) = entries.get_mut(&provider_id) {
            entry.state = BreakerState::Closed;
            entry.failures = 0;
            entry.opened_at = None;
        }
    }

    /// Record a failed call: increment failures and trip open past the threshold.
    pub fn record_failure(&self, provider_id: i32) {
        let mut entries = self.entries.lock();
        let entry = entries.entry(provider_id).or_insert(Entry {
            state: BreakerState::Closed,
            failures: 0,
            opened_at: None,
        });
        entry.failures += 1;
        if entry.failures >= self.threshold && entry.state != BreakerState::Open {
            entry.state = BreakerState::Open;
            entry.opened_at = Some(Instant::now());
        }
    }

    pub fn state(&self, provider_id: i32) -> BreakerState {
        self.entries
            .lock()
            .get(&provider_id)
            .map(|e| e.state)
            .unwrap_or(BreakerState::Closed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_after_threshold_and_blocks() {
        let breaker = CircuitBreaker::new(2, Duration::from_secs(60));
        assert!(breaker.allow(1));
        breaker.record_failure(1);
        assert!(breaker.allow(1));
        breaker.record_failure(1);
        assert_eq!(breaker.state(1), BreakerState::Open);
        assert!(!breaker.allow(1));
    }

    #[test]
    fn half_opens_after_cooldown() {
        let breaker = CircuitBreaker::new(1, Duration::from_secs(0));
        breaker.record_failure(1);
        assert_eq!(breaker.state(1), BreakerState::Open);
        // Cooldown is zero, so the next allow() transitions to HalfOpen.
        assert!(breaker.allow(1));
        assert_eq!(breaker.state(1), BreakerState::HalfOpen);
    }

    #[test]
    fn success_closes_breaker() {
        let breaker = CircuitBreaker::new(1, Duration::from_secs(60));
        breaker.record_failure(1);
        assert!(!breaker.allow(1));
        breaker.record_success(1);
        assert_eq!(breaker.state(1), BreakerState::Closed);
        assert!(breaker.allow(1));
    }

    #[test]
    fn failures_are_isolated_per_provider() {
        let breaker = CircuitBreaker::new(1, Duration::from_secs(60));
        breaker.record_failure(1);
        assert!(!breaker.allow(1));
        assert!(breaker.allow(2));
    }
}
