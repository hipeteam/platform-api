//! Integration tests for the AI Hub HTTP surface (Phase 7, Gate 7).
//!
//! Exercises router wiring and the auth boundary without requiring a live
//! database: a lazily-connected `PgPool` never actually connects, and every
//! assertion targets a code path that returns *before* touching the DB
//! (missing/invalid credentials, unknown route). Full DB-backed parity is
//! covered by the ignored `db_roundtrip` test.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use core_auth::AuthService;
use sqlx::postgres::PgPoolOptions;
use svc_ai_hub::{admin_router, gateway, AiHubAdminState};
use tower::ServiceExt;

/// A `PgPool` that never opens a connection. Handlers under test must reject the
/// request before issuing SQL, so no database is required.
fn lazy_pool() -> sqlx::PgPool {
    PgPoolOptions::new()
        .connect_lazy("postgresql://user:pass@127.0.0.1:1/devnexus")
        .expect("lazy pool options are valid")
}

fn test_auth() -> AuthService {
    AuthService::new("test-jwt-secret", "test-ticket-secret")
}

fn app() -> Router {
    let pool = lazy_pool();
    let gateway_state = gateway::AiHubState::from_env(pool.clone());
    let admin_state = AiHubAdminState::new(pool, std::sync::Arc::new(test_auth()));
    gateway::router(gateway_state).merge(admin_router(admin_state))
}

async fn send(app: Router, method: &str, uri: &str, body: &str) -> (StatusCode, String) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.oneshot(req).await.expect("router responds");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn gateway_models_requires_api_key() {
    for path in ["/v1/models", "/api/v1/models"] {
        let (status, _) = send(app(), "GET", path, "").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[tokio::test]
async fn gateway_chat_and_messages_require_api_key() {
    for (path, body) in [
        ("/v1/chat/completions", r#"{"model":"x","messages":[]}"#),
        ("/api/v1/chat/completions", r#"{"model":"x","messages":[]}"#),
        ("/v1/messages", r#"{"model":"x","messages":[]}"#),
        ("/api/v1/messages", r#"{"model":"x","messages":[]}"#),
    ] {
        let (status, _) = send(app(), "POST", path, body).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }

    let req = Request::builder()
        .method("POST")
        .uri("/v1/messages")
        .header("content-type", "application/json")
        .header("x-api-key", "invalid-key")
        .body(Body::from(r#"{"model":"x","messages":[]}"#))
        .unwrap();
    let resp = app().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn admin_me_requires_identity() {
    let (status, _) = send(app(), "GET", "/api/ai-hub/auth/me", "").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn admin_providers_requires_identity() {
    let (status, _) = send(app(), "GET", "/api/ai-hub/providers", "").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invalid_bearer_token_is_rejected() {
    let req = Request::builder()
        .method("GET")
        .uri("/api/ai-hub/auth/me")
        .header("authorization", "Bearer not-a-real-token")
        .body(Body::empty())
        .unwrap();
    let resp = app().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    let (status, _) = send(app(), "GET", "/api/ai-hub/does-not-exist", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
