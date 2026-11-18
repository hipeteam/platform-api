//! Provider error taxonomy.
//!
//! Errors are classified so the gateway can decide whether to retry, fail over
//! to another provider in the chain, or surface a client error.

use reqwest::StatusCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClassification {
    /// Client sent an invalid request (do not retry, do not fail over).
    InvalidRequest,
    /// Credentials rejected (do not retry the same account).
    Authentication,
    /// Provider rate-limited us (retry after backoff / fail over).
    RateLimited,
    /// Provider-side failure (retry / fail over).
    Server,
    /// Transport failure (retry / fail over).
    Network,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("invalid request: {0}")]
    InvalidRequest(String),
    #[error("authentication failed: {0}")]
    Authentication(String),
    #[error("rate limited: {0}")]
    RateLimited(String),
    #[error("provider server error: {0}")]
    Server(String),
    #[error("network error: {0}")]
    Network(String),
}

impl ProviderError {
    pub fn classification(&self) -> ErrorClassification {
        match self {
            ProviderError::InvalidRequest(_) => ErrorClassification::InvalidRequest,
            ProviderError::Authentication(_) => ErrorClassification::Authentication,
            ProviderError::RateLimited(_) => ErrorClassification::RateLimited,
            ProviderError::Server(_) => ErrorClassification::Server,
            ProviderError::Network(_) => ErrorClassification::Network,
        }
    }

    /// Whether the request may be retried against another provider/account.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self.classification(),
            ErrorClassification::RateLimited
                | ErrorClassification::Server
                | ErrorClassification::Network
        )
    }

    /// Suggested delay before retrying this error type against the next candidate.
    /// Returns `None` for errors where an immediate failover (or no retry) is preferred.
    pub fn retry_delay(&self) -> Option<std::time::Duration> {
        match self {
            // Rate limits: wait a beat before hammering the next account.
            ProviderError::RateLimited(_) => Some(std::time::Duration::from_millis(300)),
            // Transient server errors: short pause.
            ProviderError::Server(_) => Some(std::time::Duration::from_millis(150)),
            // Network blips: minimal delay.
            ProviderError::Network(_) => Some(std::time::Duration::from_millis(100)),
            // Auth / bad request: no delay, escalate immediately.
            _ => None,
        }
    }
}

/// Map an HTTP status + error body into a classified [`ProviderError`].
pub fn classify_status(status: StatusCode, detail: impl std::fmt::Display) -> ProviderError {
    if status == StatusCode::TOO_MANY_REQUESTS {
        ProviderError::RateLimited(detail.to_string())
    } else if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        ProviderError::Authentication(detail.to_string())
    } else if status.is_client_error() {
        ProviderError::InvalidRequest(detail.to_string())
    } else {
        // 5xx and anything unexpected -> server-side (retryable / failover).
        ProviderError::Server(detail.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_http_statuses() {
        assert_eq!(
            classify_status(StatusCode::TOO_MANY_REQUESTS, "slow down").classification(),
            ErrorClassification::RateLimited
        );
        assert_eq!(
            classify_status(StatusCode::UNAUTHORIZED, "nope").classification(),
            ErrorClassification::Authentication
        );
        assert_eq!(
            classify_status(StatusCode::BAD_REQUEST, "bad").classification(),
            ErrorClassification::InvalidRequest
        );
        assert_eq!(
            classify_status(StatusCode::INTERNAL_SERVER_ERROR, "boom").classification(),
            ErrorClassification::Server
        );
    }

    #[test]
    fn retryable_classifications() {
        assert!(ProviderError::RateLimited("x".into()).is_retryable());
        assert!(ProviderError::Server("x".into()).is_retryable());
        assert!(ProviderError::Network("x".into()).is_retryable());
        assert!(!ProviderError::InvalidRequest("x".into()).is_retryable());
        assert!(!ProviderError::Authentication("x".into()).is_retryable());
    }
}
