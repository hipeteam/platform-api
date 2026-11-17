//! Fallback chain selection across providers.

/// Return the first provider in `chain` not yet tried.
pub fn next_candidate(chain: &[String], tried: &[String]) -> Option<String> {
    chain.iter().find(|key| !tried.contains(key)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_first_untried() {
        let chain = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(next_candidate(&chain, &[]), Some("a".to_string()));
        assert_eq!(
            next_candidate(&chain, &["a".to_string()]),
            Some("b".to_string())
        );
        assert_eq!(
            next_candidate(&chain, &["a".to_string(), "b".to_string()]),
            Some("c".to_string())
        );
    }

    #[test]
    fn returns_none_when_all_tried() {
        let chain = vec!["a".to_string(), "b".to_string()];
        let tried = vec!["a".to_string(), "b".to_string()];
        assert_eq!(next_candidate(&chain, &tried), None);
    }

    #[test]
    fn empty_chain() {
        assert_eq!(next_candidate(&[], &[]), None);
    }
}
