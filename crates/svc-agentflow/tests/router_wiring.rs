//! Integration tests for the AgentFlow admin HTTP surface (Phase 8, Gate 8).
//!
//! Router wiring + auth boundary only: a lazily-connected `PgPool` never opens a
//! connection and every assertion targets a request rejected before any SQL runs.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use core_auth::AuthService;
use sqlx::postgres::PgPoolOptions;
use svc_agentflow::{router, AgentFlowState};
use tower::ServiceExt;

fn lazy_pool() -> sqlx::PgPool {
    PgPoolOptions::new()
        .connect_lazy("postgresql://user:pass@127.0.0.1:1/devnexus")
        .expect("lazy pool options are valid")
}

fn app() -> Router {
    let auth = std::sync::Arc::new(AuthService::new("test-jwt", "test-ticket"));
    router(AgentFlowState::new(lazy_pool(), auth))
}

async fn send(method: &str, uri: &str) -> StatusCode {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    app().oneshot(req).await.expect("router responds").status()
}

#[tokio::test]
async fn list_runs_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/runs").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_providers_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/providers").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_workspaces_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/workspaces").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_mcp_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/mcp").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn invalid_bearer_token_is_rejected() {
    let req = Request::builder()
        .method("GET")
        .uri("/api/admin/agentflow/runs")
        .header("authorization", "Bearer garbage")
        .body(Body::empty())
        .unwrap();
    let resp = app().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/nope").await,
        StatusCode::NOT_FOUND
    );
}
