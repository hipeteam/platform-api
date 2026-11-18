//! Shared platform utilities for the Pure Rust backend.
//!
//! Provides unified environment configuration, production secret validation,
//! constant-time byte comparison, trusted-proxy client IP extraction, tracing
//! initialization, and the FastAPI-compatible JSON error envelope.

use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use subtle::ConstantTimeEq;

/// Consistent development fallback for `JWT_SECRET`.
pub const DEV_DEFAULT_JWT_SECRET: &str = "dev-jwt-secret-change-in-production";

/// Legacy development fallback that must also be rejected in production.
pub const LEGACY_DEV_JWT_SECRET: &str = "dev-secret-change-in-production";

/// Consistent development fallback for `BONKIMALS_TICKET_SECRET`.
pub const DEV_DEFAULT_TICKET_SECRET: &str = "dev-bonkimals-ticket-secret-change-me-32chars";

/// Default CORS allowlist for local development and Vercel preview domains.
pub const DEFAULT_CORS_ORIGINS: &str =
    "http://localhost:3000,http://127.0.0.1:3000,https://*.vercel.app";

/// Initialize the global `tracing` subscriber from `RUST_LOG` (default `info`).
///
/// Safe to call more than once: subsequent calls are ignored instead of panicking.
pub fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

/// Constant-time comparison of two byte slices to prevent timing side channels.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    bool::from(a.ct_eq(b))
}

/// Environment configuration shared by all services in the unified binary.
#[derive(Debug, Clone)]
pub struct EnvConfig {
    /// TCP port the HTTP/WebSocket server binds to (`PORT`, default `3000`).
    pub server_port: u16,
    /// Secret used to sign session and room JWTs (`JWT_SECRET`).
    pub jwt_secret: String,
    /// Secret used to sign single-use Bonkimals WebSocket tickets (`BONKIMALS_TICKET_SECRET`).
    pub ticket_secret: String,
    /// PostgreSQL connection string (`DATABASE_URL`). `None` runs without a database.
    pub database_url: Option<String>,
    /// Requested maximum pool size (`DB_MAX_CONNECTIONS`, default `8`, clamped in `core-db`).
    pub db_max_connections: u32,
    /// Deployment environment (`ENVIRONMENT`, fallback `APP_ENV`, default `"development"`).
    pub environment: String,
    /// Normalized CORS origin allowlist (`CORS_ORIGINS`).
    pub cors_origins: Vec<String>,
    /// Trusted reverse-proxy IPs or CIDRs (`TRUSTED_PROXIES`).
    pub trusted_proxies: Vec<String>,
}

impl EnvConfig {
    /// Build configuration from the process environment, applying consistent dev defaults.
    pub fn from_env() -> Self {
        let environment = std::env::var("ENVIRONMENT")
            .or_else(|_| std::env::var("APP_ENV"))
            .unwrap_or_else(|_| "development".to_string())
            .trim()
            .to_ascii_lowercase();
        let is_prod = environment == "production";

        let jwt_secret = match std::env::var("JWT_SECRET") {
            Ok(v) if is_prod || !v.trim().is_empty() => v,
            _ => DEV_DEFAULT_JWT_SECRET.to_string(),
        };

        let ticket_secret = match std::env::var("BONKIMALS_TICKET_SECRET") {
            Ok(v) if is_prod || !v.trim().is_empty() => v,
            _ => DEV_DEFAULT_TICKET_SECRET.to_string(),
        };

        let cors_raw = std::env::var("CORS_ORIGINS").unwrap_or_default();
        let mut cors_origins = parse_origin_list(&cors_raw);
        if cors_origins.is_empty() {
            cors_origins = parse_origin_list(DEFAULT_CORS_ORIGINS);
        }

        let trusted_raw = std::env::var("TRUSTED_PROXIES").unwrap_or_default();
        let trusted_proxies = parse_csv_list(&trusted_raw);

        Self {
            server_port: std::env::var("PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3000),
            jwt_secret,
            ticket_secret,
            database_url: std::env::var("DATABASE_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            db_max_connections: std::env::var("DB_MAX_CONNECTIONS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8),
            environment,
            cors_origins,
            trusted_proxies,
        }
    }

    /// Returns `true` when running in the `production` environment.
    pub fn is_production(&self) -> bool {
        self.environment.eq_ignore_ascii_case("production")
    }

    /// Fail-fast validation for production deployments.
    ///
    /// Rejects empty, short (`< 32` chars), or development-default secrets when
    /// `environment == "production"`.
    pub fn validate_for_production(&self) -> Result<(), String> {
        if !self.is_production() {
            return Ok(());
        }

        validate_secret(
            "JWT_SECRET",
            &self.jwt_secret,
            &[DEV_DEFAULT_JWT_SECRET, LEGACY_DEV_JWT_SECRET],
        )?;
        validate_secret(
            "BONKIMALS_TICKET_SECRET",
            &self.ticket_secret,
            &[DEV_DEFAULT_TICKET_SECRET],
        )?;

        Ok(())
    }
}

fn validate_secret(name: &str, value: &str, dev_defaults: &[&str]) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{name} must be configured in production"));
    }
    if trimmed.len() < 32 {
        return Err(format!(
            "{name} must be at least 32 characters in production"
        ));
    }
    if dev_defaults.contains(&trimmed) {
        return Err(format!(
            "{name} must not use a development default in production"
        ));
    }
    Ok(())
}

fn parse_csv_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn parse_origin_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|entry| entry.trim().trim_end_matches('/').to_ascii_lowercase())
        .filter(|entry| !entry.is_empty())
        .collect()
}

fn ipv4_mask(prefix: u8) -> Option<u32> {
    if prefix > 32 {
        None
    } else if prefix == 0 {
        Some(0)
    } else {
        Some(u32::MAX << (32 - prefix))
    }
}

fn ipv6_mask(prefix: u8) -> Option<u128> {
    if prefix > 128 {
        None
    } else if prefix == 0 {
        Some(0)
    } else {
        Some(u128::MAX << (128 - prefix))
    }
}

fn ip_matches_cidr(addr: IpAddr, cidr: &str) -> bool {
    let Some((net_str, prefix_str)) = cidr.split_once('/') else {
        return false;
    };
    let Ok(net_addr) = net_str.trim().parse::<IpAddr>() else {
        return false;
    };
    let Ok(prefix) = prefix_str.trim().parse::<u8>() else {
        return false;
    };
    match (addr, net_addr) {
        (IpAddr::V4(a), IpAddr::V4(b)) => {
            let Some(mask) = ipv4_mask(prefix) else {
                return false;
            };
            (u32::from(a) & mask) == (u32::from(b) & mask)
        }
        (IpAddr::V6(a), IpAddr::V6(b)) => {
            let Some(mask) = ipv6_mask(prefix) else {
                return false;
            };
            (u128::from(a) & mask) == (u128::from(b) & mask)
        }
        _ => false,
    }
}

/// Returns `true` when `ip` matches an entry in `trusted_proxies` (exact IP, CIDR, or `*`).
pub fn is_trusted_proxy(ip: &str, trusted_proxies: &[String]) -> bool {
    let candidate = ip.trim();
    if candidate.is_empty() {
        return false;
    }
    let parsed = candidate.parse::<IpAddr>().ok();
    trusted_proxies.iter().any(|entry| {
        let pattern = entry.trim();
        if pattern.is_empty() {
            return false;
        }
        if pattern == "*" || pattern.eq_ignore_ascii_case(candidate) {
            return true;
        }
        match parsed {
            Some(addr) => ip_matches_cidr(addr, pattern),
            None => false,
        }
    })
}

/// Extract the real client IP using trusted proxy rules.
///
/// - When `trusted_proxies` is empty, proxy forwarding headers are ignored and
///   `peer_ip` (or `"unknown"`) is returned.
/// - When `peer_ip` is provided and is not a trusted proxy, `peer_ip` is returned
///   directly so clients cannot spoof `X-Forwarded-For`.
/// - When the immediate peer is trusted (or `peer_ip` is `None` while
///   `trusted_proxies` is configured), `X-Forwarded-For` is walked right-to-left
///   and the first untrusted hop is returned, falling back to `X-Real-IP`.
pub fn extract_client_ip(
    x_forwarded_for: Option<&str>,
    x_real_ip: Option<&str>,
    peer_ip: Option<&str>,
    trusted_proxies: &[String],
) -> String {
    let peer = peer_ip.map(str::trim).filter(|s| !s.is_empty());

    if trusted_proxies.is_empty() {
        return peer.unwrap_or("unknown").to_string();
    }

    if let Some(p) = peer {
        if !is_trusted_proxy(p, trusted_proxies) {
            return p.to_string();
        }
    }

    let xff_hops: Vec<&str> = x_forwarded_for
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    let trust_all = trusted_proxies.iter().any(|entry| entry.trim() == "*");
    if trust_all {
        if let Some(first) = xff_hops.first() {
            return (*first).to_string();
        }
        if let Some(real_ip) = x_real_ip.map(str::trim).filter(|s| !s.is_empty()) {
            return real_ip.to_string();
        }
        return peer.unwrap_or("unknown").to_string();
    }

    for hop in xff_hops.iter().rev() {
        if !is_trusted_proxy(hop, trusted_proxies) {
            return (*hop).to_string();
        }
    }

    if let Some(real_ip) = x_real_ip.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_trusted_proxy(real_ip, trusted_proxies) {
            return real_ip.to_string();
        }
    }

    if let Some(first) = xff_hops.first() {
        return (*first).to_string();
    }

    peer.unwrap_or("unknown").to_string()
}

/// Typed JSON error envelope: `{ "detail": "..." }`.
///
/// Matches the error shape already returned by the HTTP handlers so clients see a
/// single consistent contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub detail: String,
}

impl ErrorResponse {
    pub fn new(detail: impl Into<String>) -> Self {
        Self {
            detail: detail.into(),
        }
    }
}

impl From<String> for ErrorResponse {
    fn from(value: String) -> Self {
        Self::new(value)
    }
}

impl From<&str> for ErrorResponse {
    fn from(value: &str) -> Self {
        Self::new(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prod_config(jwt: &str, ticket: &str) -> EnvConfig {
        EnvConfig {
            server_port: 3000,
            jwt_secret: jwt.to_string(),
            ticket_secret: ticket.to_string(),
            database_url: None,
            db_max_connections: 8,
            environment: "production".to_string(),
            cors_origins: vec!["https://app.example.com".to_string()],
            trusted_proxies: vec![],
        }
    }

    #[test]
    fn production_rejects_default_or_short_secrets() {
        assert!(prod_config(
            DEV_DEFAULT_JWT_SECRET,
            "valid-production-ticket-secret-32c!"
        )
        .validate_for_production()
        .is_err());
        assert!(
            prod_config(LEGACY_DEV_JWT_SECRET, "valid-production-ticket-secret-32c!")
                .validate_for_production()
                .is_err()
        );
        assert!(
            prod_config("too-short", "valid-production-ticket-secret-32c!")
                .validate_for_production()
                .is_err()
        );
        assert!(prod_config("", "valid-production-ticket-secret-32c!")
            .validate_for_production()
            .is_err());
        assert!(prod_config(
            "valid-production-jwt-secret-32chars!",
            DEV_DEFAULT_TICKET_SECRET
        )
        .validate_for_production()
        .is_err());
        assert!(prod_config("valid-production-jwt-secret-32chars!", "short")
            .validate_for_production()
            .is_err());
    }

    #[test]
    fn production_accepts_strong_secrets_and_dev_allows_defaults() {
        let prod = prod_config(
            "super-strong-prod-jwt-secret-32bytes!",
            "super-strong-prod-ticket-secret-32b!",
        );
        assert!(prod.validate_for_production().is_ok());

        let mut dev = prod_config(DEV_DEFAULT_JWT_SECRET, DEV_DEFAULT_TICKET_SECRET);
        dev.environment = "development".to_string();
        assert!(dev.validate_for_production().is_ok());
    }

    #[test]
    fn extract_client_ip_ignores_spoofed_headers_without_trusted_proxy() {
        let no_proxies: Vec<String> = vec![];
        assert_eq!(
            extract_client_ip(
                Some("1.2.3.4"),
                Some("5.6.7.8"),
                Some("203.0.113.9"),
                &no_proxies
            ),
            "203.0.113.9"
        );
        assert_eq!(
            extract_client_ip(Some("1.2.3.4"), None, None, &no_proxies),
            "unknown"
        );

        let proxies = vec!["10.0.0.0/8".to_string(), "127.0.0.1".to_string()];
        assert_eq!(
            extract_client_ip(Some("1.2.3.4"), None, Some("198.51.100.77"), &proxies),
            "198.51.100.77"
        );
    }

    #[test]
    fn extract_client_ip_walks_right_to_left_through_trusted_cidrs() {
        let proxies = vec!["10.0.0.0/8".to_string(), "127.0.0.1".to_string()];
        assert_eq!(
            extract_client_ip(
                Some("9.9.9.9, 198.51.100.42, 10.1.2.3"),
                None,
                Some("10.0.0.5"),
                &proxies
            ),
            "198.51.100.42"
        );
        assert_eq!(
            extract_client_ip(None, Some("198.51.100.88"), Some("127.0.0.1"), &proxies),
            "198.51.100.88"
        );
    }

    #[test]
    fn constant_time_eq_and_error_envelope_work() {
        assert!(constant_time_eq(b"123456", b"123456"));
        assert!(!constant_time_eq(b"123456", b"123457"));
        assert!(!constant_time_eq(b"123456", b"12345"));

        let err = ErrorResponse::from("Not authenticated");
        let json = serde_json::to_value(&err).unwrap();
        assert_eq!(json, serde_json::json!({"detail": "Not authenticated"}));
    }
}
