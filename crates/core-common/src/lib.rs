//! Shared platform utilities for the Pure Rust backend.
//!
//! Provides environment-driven configuration, tracing initialization, and a
//! typed JSON error envelope reused across the unified `devnexus-server` binary
//! and its game/platform routers.

use serde::{Deserialize, Serialize};

/// Initialize the global `tracing` subscriber from `RUST_LOG` (default `info`).
///
/// Safe to call more than once: subsequent calls are ignored instead of panicking.
pub fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

/// Environment configuration shared by all services in the unified binary.
#[derive(Debug, Clone)]
pub struct EnvConfig {
    /// TCP port the HTTP/WebSocket server binds to (`PORT`, default `3000`).
    pub server_port: u16,
    /// Secret used to sign session and room JWTs (`JWT_SECRET`).
    pub jwt_secret: String,
    /// PostgreSQL connection string (`DATABASE_URL`). `None` disables DB-backed routes.
    pub database_url: Option<String>,
    /// Requested maximum pool size (`DB_MAX_CONNECTIONS`, default `10`).
    pub db_max_connections: u32,
}

impl EnvConfig {
    /// Build configuration from the process environment, applying safe defaults.
    pub fn from_env() -> Self {
        Self {
            server_port: std::env::var("PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(3000),
            jwt_secret: std::env::var("JWT_SECRET")
                .unwrap_or_else(|_| "dev-secret-change-in-production".to_string()),
            database_url: std::env::var("DATABASE_URL").ok().filter(|s| !s.is_empty()),
            db_max_connections: std::env::var("DB_MAX_CONNECTIONS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(10),
        }
    }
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
