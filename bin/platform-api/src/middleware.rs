//! Shared HTTP middleware, security headers, DB readiness guard, and Prometheus metrics.

use api_contracts::ErrorDetailDto;
use axum::{
    extract::{Request, State},
    http::{header, HeaderName, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Lightweight process-local Prometheus counters for `/metrics`.
#[derive(Default)]
pub struct PlatformMetrics {
    pub requests_total: AtomicU64,
    pub responses_2xx: AtomicU64,
    pub responses_4xx: AtomicU64,
    pub responses_5xx: AtomicU64,
    pub in_flight: AtomicU64,
}

impl PlatformMetrics {
    pub fn render_prometheus(&self, migrations_applied: bool, active_rooms: usize) -> String {
        let total = self.requests_total.load(Ordering::Relaxed);
        let r2 = self.responses_2xx.load(Ordering::Relaxed);
        let r4 = self.responses_4xx.load(Ordering::Relaxed);
        let r5 = self.responses_5xx.load(Ordering::Relaxed);
        let inflight = self.in_flight.load(Ordering::Relaxed);
        let mig = u8::from(migrations_applied);

        format!(
            "# HELP platform_api_http_requests_total Total HTTP requests handled.\n\
             # TYPE platform_api_http_requests_total counter\n\
             platform_api_http_requests_total {total}\n\
             # HELP platform_api_http_requests_in_flight Current in-flight HTTP requests.\n\
             # TYPE platform_api_http_requests_in_flight gauge\n\
             platform_api_http_requests_in_flight {inflight}\n\
             # HELP platform_api_http_responses_total HTTP responses grouped by status class.\n\
             # TYPE platform_api_http_responses_total counter\n\
             platform_api_http_responses_total{{status_class=\"2xx\"}} {r2}\n\
             platform_api_http_responses_total{{status_class=\"4xx\"}} {r4}\n\
             platform_api_http_responses_total{{status_class=\"5xx\"}} {r5}\n\
             # HELP platform_api_db_migrations_applied Whether background SQLx migrations have applied (1=yes, 0=no).\n\
             # TYPE platform_api_db_migrations_applied gauge\n\
             platform_api_db_migrations_applied {mig}\n\
             # HELP platform_api_bonkimals_rooms_active Active Bonkimals rooms in memory.\n\
             # TYPE platform_api_bonkimals_rooms_active gauge\n\
             platform_api_bonkimals_rooms_active {active_rooms}\n"
        )
    }
}

struct InFlightGuard(Arc<PlatformMetrics>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Record request/response metrics around every HTTP request.
pub async fn metrics_middleware(
    State(metrics): State<Arc<PlatformMetrics>>,
    request: Request,
    next: Next,
) -> Response {
    metrics.requests_total.fetch_add(1, Ordering::Relaxed);
    metrics.in_flight.fetch_add(1, Ordering::Relaxed);
    let _guard = InFlightGuard(metrics.clone());

    let response = next.run(request).await;
    let status = response.status().as_u16();
    if (200..300).contains(&status) {
        metrics.responses_2xx.fetch_add(1, Ordering::Relaxed);
    } else if (400..500).contains(&status) {
        metrics.responses_4xx.fetch_add(1, Ordering::Relaxed);
    } else if status >= 500 {
        metrics.responses_5xx.fetch_add(1, Ordering::Relaxed);
    }
    response
}

/// Apply standard defense-in-depth security headers to every HTTP response.
pub async fn security_headers_middleware(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    response
}

/// Reject matched DB-backed routes with `503 Service Unavailable` when no
/// `DATABASE_URL` is configured (so routes stay mounted and never 404).
pub async fn require_configured_db(
    State(db_configured): State<bool>,
    request: Request,
    next: Next,
) -> Response {
    if !db_configured {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ErrorDetailDto::message("Database not configured")),
        )
            .into_response();
    }
    next.run(request).await
}
