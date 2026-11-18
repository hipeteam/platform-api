//! Smoke tests for the `bin/platform-api` sole composition root.
//!
//! Verifies that ALL routers are mounted unconditionally at boot (even when
//! `DATABASE_URL` is unset), health/metrics/readiness respond as specified,
//! security headers + CORS headers are applied globally, and no route drops to 404.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    Router,
};
use core_common::EnvConfig;
use platform_api::app::{build_app, build_platform_state};
use std::sync::Arc;
use tower::ServiceExt;

fn test_config(database_url: Option<String>) -> EnvConfig {
    EnvConfig {
        server_port: 3000,
        jwt_secret: "test-jwt-secret-min-32-bytes!!".to_string(),
        ticket_secret: "test-ticket-secret-32-bytes!!".to_string(),
        database_url,
        db_max_connections: 5,
        environment: "development".to_string(),
        cors_origins: vec!["https://hippo.vercel.app".to_string()],
        trusted_proxies: vec!["127.0.0.1".to_string()],
    }
}

fn smoke_app() -> Router {
    let state = build_platform_state(test_config(None)).expect("lazy state builds without DB");
    build_app(Arc::new(state))
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, "https://hippo.vercel.app")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn smoke_endpoints_resolve_without_404_and_include_security_headers() {
    let app = smoke_app();

    let (health_status, health_headers, health_body) = send(&app, "GET", "/api/health").await;
    assert_eq!(health_status, StatusCode::OK);
    assert!(health_body.contains("\"status\":\"ok\""));
    assert_eq!(
        health_headers
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(
        health_headers
            .get(header::X_FRAME_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("DENY")
    );
    assert_eq!(
        health_headers
            .get("referrer-policy")
            .and_then(|v| v.to_str().ok()),
        Some("strict-origin-when-cross-origin")
    );
    assert_eq!(
        health_headers
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("https://hippo.vercel.app")
    );

    let (ready_status, _, ready_body) = send(&app, "GET", "/api/ready").await;
    assert_eq!(ready_status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(ready_body.contains("\"not_ready\""));

    let (auth_me_status, _, _) = send(&app, "GET", "/api/auth/me").await;
    assert_ne!(auth_me_status, StatusCode::NOT_FOUND);
    assert_eq!(auth_me_status, StatusCode::UNAUTHORIZED);

    let (ai_auth_me_status, _, _) = send(&app, "GET", "/api/ai-hub/auth/me").await;
    assert_ne!(ai_auth_me_status, StatusCode::NOT_FOUND);
    assert_eq!(ai_auth_me_status, StatusCode::UNAUTHORIZED);

    let (versions_status, _, _) = send(&app, "GET", "/api/versions").await;
    assert_ne!(versions_status, StatusCode::NOT_FOUND);
    assert_eq!(versions_status, StatusCode::SERVICE_UNAVAILABLE);

    let (rooms_status, _, rooms_body) = send(&app, "GET", "/api/bonkimals/rooms").await;
    assert_eq!(rooms_status, StatusCode::OK);
    assert_eq!(rooms_body, "[]");

    // Verify other mounted routers also do not drop to 404 when DB is None
    for path in [
        "/v1/models",
        "/api/v1/models",
        "/api/ai-hub/providers",
        "/api/ai-hub/combos",
        "/api/admin/agentflow/runs",
        "/api/love-lab/experiences",
        "/api/battle-pets/starters",
        "/api/slither/leaderboard",
    ] {
        let (status, _, _) = send(&app, "GET", path).await;
        assert_ne!(status, StatusCode::NOT_FOUND, "route {path} returned 404");
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    // Metrics endpoint records the requests made above
    let (metrics_status, metrics_headers, metrics_body) = send(&app, "GET", "/metrics").await;
    assert_eq!(metrics_status, StatusCode::OK);
    assert!(metrics_headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .starts_with("text/plain"));
    assert!(metrics_body.contains("platform_api_http_requests_total"));
    assert!(metrics_body.contains("platform_api_db_migrations_applied 0"));

    // Unknown route still returns 404
    let (unknown_status, _, _) = send(&app, "GET", "/api/definitely-unknown-route").await;
    assert_eq!(unknown_status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn lazy_database_url_still_mounts_all_routers_without_connecting_at_boot() {
    let cfg = test_config(Some(
        "postgres://user:pass@db.example.supabase.com:6543/postgres?sslmode=require".to_string(),
    ));
    let state = Arc::new(build_platform_state(cfg).expect("lazy pool builds without network"));
    let app = build_app(state);

    let (health_status, _, _) = send(&app, "GET", "/api/health").await;
    assert_eq!(health_status, StatusCode::OK);

    let (auth_status, _, _) = send(&app, "GET", "/api/auth/me").await;
    assert_eq!(auth_status, StatusCode::UNAUTHORIZED);

    let (ai_status, _, _) = send(&app, "GET", "/api/ai-hub/providers").await;
    assert_eq!(ai_status, StatusCode::UNAUTHORIZED);

    let (af_status, _, _) = send(&app, "GET", "/api/admin/agentflow/runs").await;
    assert_eq!(af_status, StatusCode::UNAUTHORIZED);

    let (ll_status, _, _) = send(&app, "GET", "/api/love-lab/session").await;
    assert_eq!(ll_status, StatusCode::OK);
}
