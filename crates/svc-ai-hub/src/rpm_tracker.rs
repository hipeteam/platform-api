//! Sliding-window RPM (requests per minute) tracker, per provider account.
//!
//! Used by the gateway to enforce per-free-tier rate limits declared in
//! `capabilities_json.rpm_limit` before sending a request upstream, avoiding
//! predictable 429s. When an account exceeds its limit the gateway skips it
//! and tries the next candidate instead of wasting a round-trip.
//!
//! Limits are soft-enforced: a fresh window starts as soon as the old one
//! elapses, so a brief burst after the window reset is allowed.

use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Sliding-window RPM counter per account ID.
#[derive(Debug)]
pub struct RpmTracker {
    window: Duration,
    /// account_id → ring-buffer of request timestamps within the window.
    timestamps: Mutex<HashMap<i32, VecDeque<Instant>>>,
}

impl RpmTracker {
    pub fn new(window: Duration) -> Self {
        Self {
            window,
            timestamps: Mutex::new(HashMap::new()),
        }
    }

    /// Return `true` and record the request if the account is under its `limit`.
    /// Return `false` without recording if the account is at or over the limit.
    pub fn record_and_check(&self, account_id: i32, limit: usize) -> bool {
        if limit == 0 {
            return true; // 0 means unlimited
        }
        let now = Instant::now();
        let mut map = self.timestamps.lock();
        let dq = map.entry(account_id).or_default();
        // Evict entries outside the sliding window.
        while dq
            .front()
            .map(|t| now.duration_since(*t) >= self.window)
            .unwrap_or(false)
        {
            dq.pop_front();
        }
        if dq.len() >= limit {
            return false;
        }
        dq.push_back(now);
        true
    }

    /// How many requests have been recorded for `account_id` in the current window.
    pub fn count(&self, account_id: i32) -> usize {
        let now = Instant::now();
        let mut map = self.timestamps.lock();
        let dq = map.entry(account_id).or_default();
        while dq
            .front()
            .map(|t| now.duration_since(*t) >= self.window)
            .unwrap_or(false)
        {
            dq.pop_front();
        }
        dq.len()
    }

    /// Remove the entry for `account_id` (e.g. after a window fully expires).
    pub fn reset(&self, account_id: i32) {
        self.timestamps.lock().remove(&account_id);
    }
}

/// Parse `capabilities_json.rpm_limit` from a provider's JSON blob, returning
/// `0` (unlimited) when the field is absent or non-positive.
pub fn parse_rpm_limit(capabilities: &serde_json::Value) -> usize {
    capabilities
        .get("rpm_limit")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_up_to_limit() {
        let tracker = RpmTracker::new(Duration::from_secs(60));
        assert!(tracker.record_and_check(1, 3));
        assert!(tracker.record_and_check(1, 3));
        assert!(tracker.record_and_check(1, 3));
        assert!(!tracker.record_and_check(1, 3));
    }

    #[test]
    fn zero_limit_means_unlimited() {
        let tracker = RpmTracker::new(Duration::from_secs(60));
        for _ in 0..1000 {
            assert!(tracker.record_and_check(1, 0));
        }
    }

    #[test]
    fn counts_correctly() {
        let tracker = RpmTracker::new(Duration::from_secs(60));
        assert_eq!(tracker.count(99), 0);
        tracker.record_and_check(99, 10);
        tracker.record_and_check(99, 10);
        assert_eq!(tracker.count(99), 2);
    }

    #[test]
    fn window_expiry_resets_count() {
        // Zero-duration window: every call starts a fresh window.
        let tracker = RpmTracker::new(Duration::from_secs(0));
        // Fill up to limit=1 …
        assert!(tracker.record_and_check(1, 1));
        // … next call: old entry has already expired, so it's allowed again.
        assert!(tracker.record_and_check(1, 1));
    }

    #[test]
    fn isolates_accounts() {
        let tracker = RpmTracker::new(Duration::from_secs(60));
        assert!(tracker.record_and_check(1, 1));
        assert!(!tracker.record_and_check(1, 1)); // account 1 full
        assert!(tracker.record_and_check(2, 1)); // account 2 unaffected
    }

    #[test]
    fn parses_rpm_limit_from_json() {
        let caps = serde_json::json!({ "rpm_limit": 30 });
        assert_eq!(parse_rpm_limit(&caps), 30);

        let no_caps = serde_json::json!({});
        assert_eq!(parse_rpm_limit(&no_caps), 0);
    }
}
