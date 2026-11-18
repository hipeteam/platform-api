//! CORS policy and browser `Origin` checks for the unified `platform-api`.
//!
//! Deployment targets (migration plan §1.2): API on **Render Free**, SPA on
//! **Vercel Free**. The SPA calls the API cross-origin with
//! `withCredentials: true`, so every response must echo the exact request
//! origin next to `Access-Control-Allow-Credentials: true` — a wildcard `*`
//! is rejected by browsers for credentialed requests, which is why the old
//! `CorsLayer::permissive()` could not serve the deployed frontend.
//!
//! `CORS_ORIGINS` is a comma-separated allowlist of exact origins
//! (`https://hippo.vercel.app`) and/or wildcard patterns
//! (`https://*.vercel.app`). Requests without an `Origin` header (Render
//! health checks, server-to-server clients) are never subject to CORS.

use axum::{
    http::{header, HeaderValue, Method},
    Router,
};
use std::time::Duration;
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Allowlist used when `CORS_ORIGINS` is unset or empty: the local dev
/// origins plus every `*.vercel.app` deployment, which is what §1.2 requires
/// for Vercel previews. Production narrows this with an explicit value.
pub const DEFAULT_CORS_ORIGINS: &str =
    "http://localhost:3000,http://127.0.0.1:3000,https://*.vercel.app";

/// Trim, lowercase and drop a trailing slash so `https://App.example.com/`
/// and `https://app.example.com` compare equal.
pub fn normalize_origin(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Split `CORS_ORIGINS` into normalized patterns, dropping empty entries.
pub fn parse_allowed_origins(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(normalize_origin)
        .filter(|entry| !entry.is_empty())
        .collect()
}

/// Split `pattern` at its first `*` into `(prefix, suffix)`.
fn wildcard_parts(pattern: &str) -> Option<(&str, &str)> {
    let index = pattern.find('*')?;
    Some((&pattern[..index], &pattern[index + 1..]))
}

/// Whether `origin` matches an allowlist entry.
///
/// Entries without a `*` must match exactly. A single `*` wildcard is allowed
/// and, when it sits inside a URL authority (`https://*.vercel.app`), only
/// host labels are substituted — never a path, query or fragment. A bare `*`
/// allows every origin (discouraged: it is equivalent to permissive CORS with
/// credentials enabled).
pub fn is_origin_allowed(origin: &str, allowed: &[String]) -> bool {
    let origin = normalize_origin(origin);
    allowed.iter().any(|entry| {
        let pattern = normalize_origin(entry);
        let Some((prefix, suffix)) = wildcard_parts(&pattern) else {
            return pattern == origin;
        };
        if !origin.starts_with(prefix) || !origin.ends_with(suffix) {
            return false;
        }
        if origin.len() < prefix.len() + suffix.len() {
            return false;
        }
        let substituted = &origin[prefix.len()..origin.len() - suffix.len()];
        if prefix.ends_with("://") {
            return !substituted.is_empty()
                && !substituted.contains('/')
                && !substituted.contains('?')
                && !substituted.contains('#');
        }
        true
    })
}

/// Read `CORS_ORIGINS`, falling back to [`DEFAULT_CORS_ORIGINS`] when the
/// variable is unset or contains no usable entry.
pub fn cors_origins_from_env() -> Vec<String> {
    let raw = std::env::var("CORS_ORIGINS").unwrap_or_default();
    let origins = parse_allowed_origins(&raw);
    if origins.is_empty() {
        parse_allowed_origins(DEFAULT_CORS_ORIGINS)
    } else {
        origins
    }
}

/// Build the CORS layer: exact-origin echo + credentials, never `*`.
pub fn build_cors_layer(allowed: &[String]) -> CorsLayer {
    let allowed = allowed.to_vec();
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(
            move |origin: &HeaderValue, _parts: &axum::http::request::Parts| {
                origin
                    .to_str()
                    .is_ok_and(|value| is_origin_allowed(value, &allowed))
            },
        ))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::HEAD,
            Method::OPTIONS,
        ])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE, header::ACCEPT])
        .max_age(Duration::from_secs(1200))
}

/// Wrap a **fully composed** router (every `.merge()` already applied) with
/// the CORS layer. Applying it last is what makes merged routers — AI Hub,
/// AgentFlow, Versions, games — receive the headers too.
pub fn apply<S>(app: Router<S>, allowed: &[String]) -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    app.layer(build_cors_layer(allowed))
}

/// WebSocket upgrade gate: browsers always send `Origin`, non-browser
/// clients (native, tests, load generators) do not and are let through.
pub fn ws_origin_allowed(origin: Option<&HeaderValue>, allowed: &[String]) -> bool {
    match origin {
        None => true,
        Some(value) => value
            .to_str()
            .is_ok_and(|value| is_origin_allowed(value, allowed)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowlist(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|entry| entry.to_string()).collect()
    }

    #[test]
    fn parses_comma_separated_origins() {
        let parsed =
            parse_allowed_origins(" https://hippo.vercel.app/ , http://localhost:3000 ,, ");
        assert_eq!(
            parsed,
            vec!["https://hippo.vercel.app", "http://localhost:3000"]
        );
    }

    #[test]
    fn empty_env_falls_back_to_default_allowlist() {
        assert_eq!(parse_allowed_origins(" , "), Vec::<String>::new());
        assert!(is_origin_allowed(
            "http://localhost:3000",
            &parse_allowed_origins(DEFAULT_CORS_ORIGINS)
        ));
        assert!(is_origin_allowed(
            "https://anything.vercel.app",
            &parse_allowed_origins(DEFAULT_CORS_ORIGINS)
        ));
        assert!(!is_origin_allowed(
            "https://evil.example.com",
            &parse_allowed_origins(DEFAULT_CORS_ORIGINS)
        ));
    }

    #[test]
    fn exact_entries_match_case_insensitively() {
        let allowed = allowlist(&["https://Hippo.vercel.app"]);
        assert!(is_origin_allowed("https://hippo.vercel.app", &allowed));
        assert!(is_origin_allowed("https://HIPPO.vercel.app/", &allowed));
        assert!(!is_origin_allowed(
            "https://hippo.vercel.app.evil.com",
            &allowed
        ));
        assert!(!is_origin_allowed("http://hippo.vercel.app", &allowed));
        assert!(!is_origin_allowed("https://evil.example.com", &allowed));
    }

    #[test]
    fn wildcard_only_substitutes_host_labels() {
        let allowed = allowlist(&["https://*.vercel.app"]);
        assert!(is_origin_allowed("https://hippo.vercel.app", &allowed));
        assert!(is_origin_allowed("https://preview-42.vercel.app", &allowed));
        assert!(is_origin_allowed("https://a.b.vercel.app", &allowed));
        assert!(!is_origin_allowed("https://vercel.app", &allowed));
        assert!(!is_origin_allowed("https://evil.com", &allowed));
        assert!(!is_origin_allowed("https://vercel.app.evil.com", &allowed));
        assert!(!is_origin_allowed("https://evil.com/.vercel.app", &allowed));
        assert!(!is_origin_allowed("https://evil.com#.vercel.app", &allowed));
    }

    #[test]
    fn bare_wildcard_allows_every_origin() {
        let allowed = allowlist(&["*"]);
        assert!(is_origin_allowed("https://anything.example.com", &allowed));
        assert!(is_origin_allowed("http://localhost:3000", &allowed));
    }

    #[test]
    fn websocket_gate_ignores_missing_origin_and_rejects_others() {
        let allowed = allowlist(&["https://hippo.vercel.app", "https://*.vercel.app"]);
        assert!(ws_origin_allowed(None, &allowed));
        assert!(ws_origin_allowed(
            Some(&HeaderValue::from_static("https://hippo.vercel.app")),
            &allowed
        ));
        assert!(ws_origin_allowed(
            Some(&HeaderValue::from_static("https://preview-7.vercel.app")),
            &allowed
        ));
        assert!(!ws_origin_allowed(
            Some(&HeaderValue::from_static("https://evil.example.com")),
            &allowlist(&["https://hippo.vercel.app"])
        ));
    }
}
