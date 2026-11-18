//! Combo target parsing and weighted-random selection.
//!
//! A combo `targets_json` array accepts two formats (backward-compatible):
//!
//! **Legacy / simple string:**
//! ```json
//! ["groq:llama-3.3-70b-versatile", "gemini:gemini-2.5-flash"]
//! ```
//!
//! **Weighted object (new):**
//! ```json
//! [
//!   { "target": "groq:llama-3.3-70b-versatile", "weight": 70 },
//!   { "target": "gemini:gemini-2.5-flash",       "weight": 30 }
//! ]
//! ```
//!
//! When weights are present, `weighted_order` returns targets in a randomly
//! sampled order proportional to their weights — the highest-weighted target
//! is most likely to be first (and therefore tried first). Targets without
//! an explicit weight default to `1`.
//!
//! When no weights are supplied, the original list order is preserved.

use serde_json::Value;

/// A parsed combo target with its resolved weight.
#[derive(Debug, Clone)]
pub struct ComboTarget {
    pub target: String,
    pub weight: u32,
}

/// Parse a JSON array of combo targets into `Vec<ComboTarget>`.
/// Accepts both plain strings and `{"target": "...", "weight": N}` objects.
pub fn parse_targets(raw: &[String]) -> Vec<ComboTarget> {
    raw.iter()
        .map(|s| {
            // Try to parse as JSON object first; fall back to treating the
            // whole string as a plain target.
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(s.as_str()) {
                let target = map
                    .get("target")
                    .and_then(Value::as_str)
                    .unwrap_or(s.as_str())
                    .trim()
                    .to_string();
                let weight = map
                    .get("weight")
                    .and_then(Value::as_u64)
                    .map(|w| w.max(1) as u32)
                    .unwrap_or(1);
                ComboTarget { target, weight }
            } else {
                ComboTarget {
                    target: s.trim().to_string(),
                    weight: 1,
                }
            }
        })
        .filter(|t| !t.target.is_empty())
        .collect()
}

/// Return the target strings in a weighted-random order.
///
/// When all weights are equal (the common case), this degenerates to a
/// deterministic Fisher-Yates shuffle seeded from the current timestamp,
/// which preserves the "rotate across targets" behaviour of the original
/// plain-list combos while keeping it fair.
///
/// A weighted pick is done by assigning each target a random key
/// `r ^ (1/w)` and sorting descending — this is Efraimidis–Spirakis
/// reservoir sampling with k=N, giving a weighted permutation in one pass.
pub fn weighted_order(targets: &[ComboTarget]) -> Vec<String> {
    if targets.is_empty() {
        return Vec::new();
    }

    // Fast path: all equal weights — use a simple position shuffle.
    let all_equal = targets.iter().all(|t| t.weight == targets[0].weight);
    if all_equal {
        let mut indices: Vec<usize> = (0..targets.len()).collect();
        // Simple deterministic rotation using nanos as entropy.
        let shift = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() as usize)
            .unwrap_or(0)
            % targets.len();
        indices.rotate_left(shift);
        return indices.iter().map(|&i| targets[i].target.clone()).collect();
    }

    // Weighted path: Efraimidis-Spirakis weighted random permutation.
    // key_i = random ^ (1 / weight_i) — higher key → earlier in sorted order.
    // We approximate random with a hash of (index, nanos) for a no-dep solution.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(42);

    let mut keyed: Vec<(f64, &str)> = targets
        .iter()
        .enumerate()
        .map(|(i, t)| {
            // Cheap pseudo-random: mix index and time with multiply-shift.
            let bits = nanos.wrapping_add((i as u64).wrapping_mul(0x9e3779b97f4a7c15));
            let bits = bits ^ (bits >> 30);
            let bits = bits.wrapping_mul(0xbf58476d1ce4e5b9);
            let bits = bits ^ (bits >> 27);
            let r_unit =
                (bits & 0x000f_ffff_ffff_ffffu64) as f64 / (0x000f_ffff_ffff_ffffu64 as f64);
            // Clamp away from 0 to avoid log(0).
            let r = r_unit.max(1e-15);
            let key = r.powf(1.0 / t.weight as f64);
            (key, t.target.as_str())
        })
        .collect();

    // Sort descending by key: higher key = tried first.
    keyed.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    keyed.iter().map(|(_, t)| t.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_strings() {
        let raw = vec![
            "groq:llama-3.3-70b".to_string(),
            "gemini:gemini-2.5-flash".to_string(),
        ];
        let targets = parse_targets(&raw);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].target, "groq:llama-3.3-70b");
        assert_eq!(targets[0].weight, 1);
        assert_eq!(targets[1].weight, 1);
    }

    #[test]
    fn parses_weighted_objects() {
        let raw = vec![
            r#"{"target":"groq:llama-3.3-70b","weight":70}"#.to_string(),
            r#"{"target":"gemini:gemini-2.5-flash","weight":30}"#.to_string(),
        ];
        let targets = parse_targets(&raw);
        assert_eq!(targets[0].weight, 70);
        assert_eq!(targets[1].weight, 30);
    }

    #[test]
    fn weighted_order_returns_all_targets() {
        let targets = vec![
            ComboTarget {
                target: "a".to_string(),
                weight: 80,
            },
            ComboTarget {
                target: "b".to_string(),
                weight: 15,
            },
            ComboTarget {
                target: "c".to_string(),
                weight: 5,
            },
        ];
        let order = weighted_order(&targets);
        assert_eq!(order.len(), 3);
        assert!(order.contains(&"a".to_string()));
        assert!(order.contains(&"b".to_string()));
        assert!(order.contains(&"c".to_string()));
    }

    #[test]
    fn equal_weight_order_contains_all() {
        let targets: Vec<ComboTarget> = ["x", "y", "z"]
            .iter()
            .map(|s| ComboTarget {
                target: s.to_string(),
                weight: 1,
            })
            .collect();
        let order = weighted_order(&targets);
        assert_eq!(order.len(), 3);
    }

    #[test]
    fn filters_empty_targets() {
        let raw = vec!["".to_string(), "  ".to_string(), "groq:m".to_string()];
        let targets = parse_targets(&raw);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].target, "groq:m");
    }
}
