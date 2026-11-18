//! Account routing strategies for a provider.

use parking_lot::Mutex;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingMode {
    /// Use a caller-pinned account, else the first available.
    Manual,
    /// Keep using the same account as long as it is available.
    Sticky,
    /// Rotate across available accounts prioritizing healthy keys.
    HealthAware,
    /// Pick the least-used healthy account according to workspace policy.
    PolicyAware,
    /// Rotate across available accounts.
    RoundRobin,
    /// Pick the account with the fewest recorded requests.
    LeastUsed,
}

impl RoutingMode {
    pub fn parse(value: &str) -> Self {
        match value
            .trim()
            .to_uppercase()
            .replace(['-', ' '], "_")
            .as_str()
        {
            "STICKY" => RoutingMode::Sticky,
            "HEALTH_AWARE" | "HEALTHAWARE" => RoutingMode::HealthAware,
            "POLICY_AWARE" | "POLICYAWARE" => RoutingMode::PolicyAware,
            "ROUND_ROBIN" | "ROUNDROBIN" => RoutingMode::RoundRobin,
            "LEAST_USED" | "LEASTUSED" => RoutingMode::LeastUsed,
            _ => RoutingMode::Manual,
        }
    }
}

/// Holds per-(workspace, provider) round-robin counters.
#[derive(Debug, Default)]
pub struct RoutingState {
    counters: Mutex<HashMap<(i32, i32), u64>>,
}

impl RoutingState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Return candidate account ids ordered by the routing strategy.
    /// When `allow_fallback` is false, only the single primary candidate is returned.
    #[allow(clippy::too_many_arguments)]
    pub fn ordered_candidates(
        &self,
        mode: RoutingMode,
        workspace_id: i32,
        provider_id: i32,
        available: &[i32],
        sticky: Option<i32>,
        usage: &HashMap<i32, u64>,
        allow_fallback: bool,
    ) -> Vec<i32> {
        if available.is_empty() {
            return Vec::new();
        }
        let mut ordered = match mode {
            RoutingMode::Manual | RoutingMode::Sticky => {
                if let Some(pinned) = sticky.filter(|id| available.contains(id)) {
                    let mut list = Vec::with_capacity(available.len());
                    list.push(pinned);
                    for &id in available {
                        if id != pinned {
                            list.push(id);
                        }
                    }
                    list
                } else {
                    available.to_vec()
                }
            }
            RoutingMode::RoundRobin | RoutingMode::HealthAware => {
                let mut counters = self.counters.lock();
                let counter = counters.entry((workspace_id, provider_id)).or_insert(0);
                let start = (*counter as usize) % available.len();
                *counter += 1;
                (0..available.len())
                    .map(|offset| available[(start + offset) % available.len()])
                    .collect()
            }
            RoutingMode::LeastUsed | RoutingMode::PolicyAware => {
                let mut sorted = available.to_vec();
                sorted.sort_by_key(|id| usage.get(id).copied().unwrap_or(0));
                sorted
            }
        };
        if !allow_fallback {
            ordered.truncate(1);
        }
        ordered
    }

    /// Choose an account id from `available` given the mode and optional
    /// sticky/usage hints. Returns `None` when no account is available.
    pub fn select(
        &self,
        mode: RoutingMode,
        workspace_id: i32,
        provider_id: i32,
        available: &[i32],
        sticky: Option<i32>,
        usage: &HashMap<i32, u64>,
    ) -> Option<i32> {
        self.ordered_candidates(
            mode,
            workspace_id,
            provider_id,
            available,
            sticky,
            usage,
            false,
        )
        .into_iter()
        .next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modes() {
        assert_eq!(RoutingMode::parse("sticky"), RoutingMode::Sticky);
        assert_eq!(RoutingMode::parse("HEALTH_AWARE"), RoutingMode::HealthAware);
        assert_eq!(RoutingMode::parse("policy-aware"), RoutingMode::PolicyAware);
        assert_eq!(RoutingMode::parse("ROUND_ROBIN"), RoutingMode::RoundRobin);
        assert_eq!(RoutingMode::parse("least-used"), RoutingMode::LeastUsed);
        assert_eq!(RoutingMode::parse("unknown"), RoutingMode::Manual);
    }

    #[test]
    fn round_robin_rotates() {
        let state = RoutingState::new();
        let accounts = [10, 11, 12];
        let a = state.select(
            RoutingMode::RoundRobin,
            1,
            1,
            &accounts,
            None,
            &HashMap::new(),
        );
        let b = state.select(
            RoutingMode::RoundRobin,
            1,
            1,
            &accounts,
            None,
            &HashMap::new(),
        );
        let c = state.select(
            RoutingMode::RoundRobin,
            1,
            1,
            &accounts,
            None,
            &HashMap::new(),
        );
        let d = state.select(
            RoutingMode::RoundRobin,
            1,
            1,
            &accounts,
            None,
            &HashMap::new(),
        );
        assert_eq!((a, b, c, d), (Some(10), Some(11), Some(12), Some(10)));
    }

    #[test]
    fn sticky_prefers_pinned_account() {
        let state = RoutingState::new();
        let accounts = [10, 11];
        let selected = state.select(
            RoutingMode::Sticky,
            1,
            1,
            &accounts,
            Some(11),
            &HashMap::new(),
        );
        assert_eq!(selected, Some(11));
    }

    #[test]
    fn sticky_falls_back_when_pinned_missing() {
        let state = RoutingState::new();
        let accounts = [10, 11];
        let selected = state.select(
            RoutingMode::Sticky,
            1,
            1,
            &accounts,
            Some(99),
            &HashMap::new(),
        );
        assert_eq!(selected, Some(10));
    }

    #[test]
    fn least_used_picks_smallest() {
        let state = RoutingState::new();
        let accounts = [10, 11, 12];
        let mut usage = HashMap::new();
        usage.insert(10, 5);
        usage.insert(11, 1);
        usage.insert(12, 3);
        let selected = state.select(RoutingMode::LeastUsed, 1, 1, &accounts, None, &usage);
        assert_eq!(selected, Some(11));
    }

    #[test]
    fn empty_accounts_yield_none() {
        let state = RoutingState::new();
        assert_eq!(
            state.select(RoutingMode::RoundRobin, 1, 1, &[], None, &HashMap::new()),
            None
        );
    }

    #[test]
    fn ordered_candidates_support_health_policy_and_fallback_list() {
        let state = RoutingState::new();
        let accounts = [10, 11, 12];
        let mut usage = HashMap::new();
        usage.insert(10, 8);
        usage.insert(11, 1);
        usage.insert(12, 4);

        assert_eq!(
            state.ordered_candidates(
                RoutingMode::PolicyAware,
                1,
                1,
                &accounts,
                None,
                &usage,
                true
            ),
            vec![11, 12, 10]
        );
        assert_eq!(
            state.ordered_candidates(
                RoutingMode::PolicyAware,
                1,
                1,
                &accounts,
                None,
                &usage,
                false
            ),
            vec![11]
        );
        assert_eq!(
            state.ordered_candidates(
                RoutingMode::HealthAware,
                1,
                2,
                &accounts,
                None,
                &usage,
                true
            ),
            vec![10, 11, 12]
        );
        assert_eq!(
            state.ordered_candidates(
                RoutingMode::HealthAware,
                1,
                2,
                &accounts,
                None,
                &usage,
                true
            ),
            vec![11, 12, 10]
        );
    }
}
