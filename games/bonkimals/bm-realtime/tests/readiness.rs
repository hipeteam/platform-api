use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bm_realtime::{
    cors,
    server::{build_router, AppState},
    LoginRateLimiter, RoomManager, RoomManagerConfig,
};
use core_auth::AuthService;
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn readiness_returns_service_unavailable_without_database() {
    let state = Arc::new(AppState {
        room_manager: RoomManager::new(RoomManagerConfig::default()),
        jwt_secret: "test-jwt-secret".to_string(),
        auth_service: Arc::new(AuthService::from_env()),
        db: None,
        db_migrations_applied: false,
        login_limiter: Arc::new(LoginRateLimiter::default()),
        cors_origins: cors::parse_allowed_origins("https://hippo.vercel.app"),
    });
    let response = build_router(state)
        .oneshot(
            Request::builder()
                .uri("/api/ready")
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
        .expect("request reaches the router");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
