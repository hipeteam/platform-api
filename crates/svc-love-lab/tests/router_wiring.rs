//! Integration tests for the Love Lab HTTP surface (Phase 9, Gate 9).
//!
//! Router wiring + auth boundary without a live database: the shared `DbPool` is
//! created lazily (`from_url`) so no connection is opened, and every assertion
//! targets a DB-free code path (session check, stateless lock, admin guard).

use axum::{
    body::Body,
    http::{header, HeaderMap, Request, StatusCode},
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
    router(LoveLabState::new(db, auth).with_secure_cookies(false))
}

async fn send(
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let req = builder.body(Body::empty()).unwrap();
    let resp = app().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let resp_headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body bytes");
    (
        status,
        resp_headers,
        String::from_utf8_lossy(&bytes).to_string(),
    )
}

#[tokio::test]
async fn session_reports_locked_without_token_and_ignores_devnexus_session() {
    let (status, _, body) = send("GET", "/api/love-lab/session", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"authenticated\":false"), "body: {body}");

    let auth = AuthService::new("test-jwt", "test-ticket");
    let (admin_tok, _) = auth
        .issue_session_token("admin-1", None, Some("Admin"), &["admin".into()], &[])
        .unwrap();
    let cookie = format!("devnexus_session={admin_tok}");
    let (status, _, body) = send("GET", "/api/love-lab/session", &[("cookie", &cookie)]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"authenticated\":false"), "body: {body}");
}

#[tokio::test]
async fn lock_clears_love_lab_session_cookie() {
    let (status, headers, body) = send("POST", "/api/love-lab/lock", &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("\"authenticated\":false"), "body: {body}");
    let set_cookie = headers
        .get(header::SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(set_cookie.contains("devnexus_love_lab_session=;"));
    assert!(set_cookie.contains("Max-Age=0"));
    assert!(set_cookie.contains("Path=/api/love-lab"));
    assert!(set_cookie.contains("HttpOnly"));
}

#[tokio::test]
async fn studio_endpoints_require_admin() {
    for (method, uri) in [
        ("GET", "/api/love-lab/experiences"),
        ("GET", "/api/love-lab/experiences/exp-1"),
        ("DELETE", "/api/love-lab/experiences/exp-1"),
    ] {
        let (status, _, _) = send(method, uri, &[]).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    let (status, _, _) = send("GET", "/api/love-lab/nope", &[]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
