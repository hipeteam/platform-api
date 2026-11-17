//! Quota-aware routing: per-workspace request budget over a rolling window.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// In-memory per-workspace request quota. When a workspace exceeds its limit the
/// gateway can reject or fail over; counters reset after the window elapses.
#[derive(Debug)]
pub struct QuotaTracker {
    limit: u64,
    window: Duration,
    usage: Mutex<HashMap<i32, (u64, Instant)>>,
}

impl QuotaTracker {
    pub fn new(limit: u64, window: Duration) -> Self {
        Self {
            limit,
            window,
            usage: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` if the request is allowed (and counts it), `false` if the
    /// workspace has exhausted its quota for the current window.
    pub fn check_and_increment(&self, workspace_id: i32) -> bool {
        let mut usage = self.usage.lock();
        let now = Instant::now();
        let entry = usage.entry(workspace_id).or_insert((0, now));
        if now.duration_since(entry.1) >= self.window {
            *entry = (0, now);
        }
        if entry.0 >= self.limit {
            return false;
        }
        entry.0 += 1;
        true
    }

    /// Current usage count for a workspace in the active window.
    pub fn usage(&self, workspace_id: i32) -> u64 {
        let mut usage = self.usage.lock();
        let now = Instant::now();
        if let Some(entry) = usage.get_mut(&workspace_id) {
            if now.duration_since(entry.1) >= self.window {
                *entry = (0, now);
            }
            entry.0
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_limit() {
        let quota = QuotaTracker::new(2, Duration::from_secs(60));
        assert!(quota.check_and_increment(1));
        assert!(quota.check_and_increment(1));
        assert!(!quota.check_and_increment(1));
        assert_eq!(quota.usage(1), 2);
    }

    #[test]
    fn windows_reset() {
        let quota = QuotaTracker::new(1, Duration::from_secs(0));
        assert!(quota.check_and_increment(1));
        // Zero-length window: next call starts a fresh window and is allowed.
        assert!(quota.check_and_increment(1));
    }

    #[test]
    fn isolates_workspaces() {
        let quota = QuotaTracker::new(1, Duration::from_secs(60));
        assert!(quota.check_and_increment(1));
        assert!(!quota.check_and_increment(1));
        assert!(quota.check_and_increment(2));
    }
}
