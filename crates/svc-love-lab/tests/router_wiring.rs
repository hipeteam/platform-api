//! Integration tests for the Love Lab HTTP surface (Phase 9, Gate 9).
//!
//! Router wiring + auth boundary without a live database: the shared `DbPool` is
//! created lazily (`from_url`) so no connection is opened, and every assertion
//! targets a DB-free code path (session check, stateless lock, admin guard).

use axum::{
    body::Body,
    http::{Request, StatusCode},
    Router,
};
use core_auth::AuthService;
use core_db::DbPool;
use std::sync::Arc;
use svc_love_lab::{router, LoveLabState};
use tower::ServiceExt;

fn app() -> Router {
    let db = Arc::new(DbPool::from_url("postgresql://user:pass@127.0.0.1:1/devnexus").unwrap());
    let auth = Arc::new(AuthService::new("test-jwt", "test-ticket"));
    router(LoveLabState::new(db, auth))
}

async fn send(method: &str, uri: &str) -> (StatusCode, String) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let resp = app().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

#[tokio::test]
async fn session_reports_locked_without_token() {
    let (status, body) = send("GET", "/api/love-lab/session").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"authenticated\":false"), "body: {body}");
}

#[tokio::test]
async fn lock_is_stateless_ok() {
    let (status, body) = send("POST", "/api/love-lab/lock").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"authenticated\":false"), "body: {body}");
}

#[tokio::test]
async fn list_experiences_requires_admin() {
    let (status, _) = send("GET", "/api/love-lab/experiences").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    let (status, _) = send("GET", "/api/love-lab/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
