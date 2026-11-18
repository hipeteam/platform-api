use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use bm_realtime::{
    cors,
    server::{build_bm_router, build_bm_state},
};
use core_auth::AuthService;
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn match_result_returns_service_unavailable_without_database() {
    let state = build_bm_state(
        Arc::new(AuthService::from_env()),
        None,
        cors::parse_allowed_origins("https://hippo.vercel.app"),
    );
    let response = build_bm_router(state)
        .oneshot(
            Request::builder()
                .uri("/api/bonkimals/rooms/ABCD/match/result")
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
        .expect("request reaches the router");

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
