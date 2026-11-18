//! End-to-end CORS behaviour of the unified router (migration plan §1.2).
//!
//! The deployed SPA runs on Vercel and calls the Render API with
//! `withCredentials: true`, so the router must echo an allowlisted origin
//! together with `Access-Control-Allow-Credentials: true` — and must stay
//! silent for anything else.

use axum::{
    body::Body,
    http::{header, HeaderValue, Request, StatusCode},
    response::Response,
    routing::get,
    Router,
};
use bm_realtime::{
    cors,
    server::{build_router, AppState},
    LoginRateLimiter, RoomManager, RoomManagerConfig,
};
use core_auth::AuthService;
use std::sync::Arc;
use tower::ServiceExt;

const ALLOWED_ORIGIN: &str = "https://hippo.vercel.app";
const WILDCARD_ORIGIN: &str = "https://preview-42.vercel.app";
const DENIED_ORIGIN: &str = "https://evil.example.com";

fn test_state() -> Arc<AppState> {
    Arc::new(AppState {
        room_manager: RoomManager::new(RoomManagerConfig::default()),
        jwt_secret: "test-jwt-secret".to_string(),
        auth_service: Arc::new(AuthService::from_env()),
        db: None,
        db_migrations_applied: false,
        login_limiter: Arc::new(LoginRateLimiter::default()),
        cors_origins: cors::parse_allowed_origins("https://hippo.vercel.app,https://*.vercel.app"),
    })
}

fn app() -> Router {
    let state = test_state();
    let origins = state.cors_origins.clone();
    cors::apply(build_router(state), &origins)
}

fn get_with_origin(path: &str, origin: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(path)
        .header(header::ORIGIN, origin)
        .body(Body::empty())
        .expect("valid request")
}

fn header_str(response: &Response, name: header::HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

#[tokio::test]
async fn allowlisted_origin_gets_credentialed_cors_headers() {
    let response = app()
        .oneshot(get_with_origin("/api/health", ALLOWED_ORIGIN))
        .await
        .expect("request reaches the router");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).as_deref(),
        Some(ALLOWED_ORIGIN)
    );
    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_CREDENTIALS).as_deref(),
        Some("true")
    );
}

#[tokio::test]
async fn wildcard_origin_is_echoed_back() {
    let response = app()
        .oneshot(get_with_origin("/api/health", WILDCARD_ORIGIN))
        .await
        .expect("request reaches the router");

    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).as_deref(),
        Some(WILDCARD_ORIGIN)
    );
}

#[tokio::test]
async fn unknown_origin_gets_no_cors_headers() {
    let response = app()
        .oneshot(get_with_origin("/api/health", DENIED_ORIGIN))
        .await
        .expect("request reaches the router");

    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none(),
        "a foreign origin must not receive an allow-origin header"
    );
}

#[tokio::test]
async fn requests_without_origin_are_untouched() {
    let response = app()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/api/health")
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
        .expect("request reaches the router");

    assert_eq!(response.status(), StatusCode::OK);
    assert!(header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none());
}

#[tokio::test]
async fn preflight_is_answered_from_the_allowlist() {
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/api/bonkimals/rooms")
        .header(header::ORIGIN, ALLOWED_ORIGIN)
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "content-type")
        .body(Body::empty())
        .expect("valid request");

    let response = app().oneshot(request).await.expect("preflight answered");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).as_deref(),
        Some(ALLOWED_ORIGIN)
    );
    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_CREDENTIALS).as_deref(),
        Some("true")
    );
    assert!(header_str(&response, header::ACCESS_CONTROL_ALLOW_METHODS)
        .expect("methods are advertised")
        .contains("POST"));
    assert!(header_str(&response, header::ACCESS_CONTROL_ALLOW_HEADERS)
        .expect("headers are advertised")
        .to_lowercase()
        .contains("content-type"));
}

#[tokio::test]
async fn preflight_from_unknown_origin_is_not_granted() {
    let request = Request::builder()
        .method("OPTIONS")
        .uri("/api/bonkimals/rooms")
        .header(header::ORIGIN, DENIED_ORIGIN)
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
        .body(Body::empty())
        .expect("valid request");

    let response = app().oneshot(request).await.expect("preflight answered");

    assert!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).is_none(),
        "a foreign preflight must not be granted"
    );
}

#[tokio::test]
async fn merged_router_routes_also_get_cors_headers() {
    let state = test_state();
    let origins = state.cors_origins.clone();
    // Mirrors `server::run`, where platform/game routers are merged into the
    // Bonkimals router *before* the CORS layer is applied.
    let app = cors::apply(
        build_router(state)
            .merge(Router::new().route("/api/cors-merged-probe", get(|| async { "ok" }))),
        &origins,
    );

    let response = app
        .oneshot(get_with_origin("/api/cors-merged-probe", ALLOWED_ORIGIN))
        .await
        .expect("request reaches the merged router");

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        header_str(&response, header::ACCESS_CONTROL_ALLOW_ORIGIN).as_deref(),
        Some(ALLOWED_ORIGIN)
    );
}

#[tokio::test]
async fn websocket_upgrade_from_foreign_origin_is_refused() {
    let response = app()
        .oneshot(ws_handshake(DENIED_ORIGIN))
        .await
        .expect("request reaches the router");

    assert_eq!(
        response.status(),
        StatusCode::FORBIDDEN,
        "the WS Origin gate must reject foreign origins"
    );
}

#[tokio::test]
async fn websocket_upgrade_from_allowlisted_origin_passes_the_gate() {
    let response = app()
        .oneshot(ws_handshake(WILDCARD_ORIGIN))
        .await
        .expect("request reaches the router");

    // The guard passed: a bare `oneshot` request carries no hyper upgrade
    // state, so `WebSocketUpgrade` stops at 426 rather than upgrading.
    assert_eq!(response.status(), StatusCode::UPGRADE_REQUIRED);
}

fn ws_handshake(origin: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri("/api/bonkimals/ws/v2?room_code=ABCD")
        .header(header::ORIGIN, origin)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(
            header::SEC_WEBSOCKET_KEY,
            HeaderValue::from_static("dGhlIHNhbXBsZSBub25jZQ=="),
        )
        .body(Body::empty())
        .expect("valid request")
}
