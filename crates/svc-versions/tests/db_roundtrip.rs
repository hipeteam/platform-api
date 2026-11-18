//! DB-backed round-trip integration test for the Versions service (Phase 7, Gate 7).
//!
//! Marked `#[ignore]` because it needs a real PostgreSQL instance. When a
//! disposable database is available, run it with:
//!
//! ```text
//! TEST_DATABASE_URL=postgres://user:pass@host/db cargo test -p svc-versions -- --ignored
//! ```
//!
//! Safety: the test runs entirely inside a freshly created, randomly-named
//! schema which is dropped on completion, so the target database's `public`
//! schema and data are never touched.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use svc_versions::{router, VersionsState};
use tower::ServiceExt;

fn test_db_url() -> Option<String> {
    std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
}

fn schema_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("test_versions_{nanos}")
}

async fn send(app: axum::Router, method: &str, uri: &str, body: &str) -> (StatusCode, Value) {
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
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn versions_crud_roundtrip() {
    let Some(url) = test_db_url() else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    // Admin connection used only to create/drop the isolated schema.
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect admin");

    let schema = schema_name();
    sqlx::query(&format!("CREATE SCHEMA \"{schema}\""))
        .execute(&admin)
        .await
        .expect("create schema");

    // Pool pinned to the temp schema via search_path.
    let opts: PgConnectOptions = url.parse().expect("valid url");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(opts.options([("search_path", schema.as_str())]))
        .await
        .expect("connect scoped pool");

    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrations apply in temp schema");

    let app = router(VersionsState::new(pool.clone()));

    // Create a version.
    let (status, created) = send(
        app.clone(),
        "POST",
        "/api/versions",
        r#"{"product_slug":"b2r","name":"Backlog2Redmine","version_number":"1.2.3","is_latest":true,"changelog":[{"type":"Feature","text":"first"}]}"#,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "create: {created}");
    let id = created["id"].as_i64().expect("created id");

    // List returns the created version.
    let (status, list) = send(app.clone(), "GET", "/api/versions?product=b2r", "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        list.as_array().map(|a| a.len()).unwrap_or(0),
        1,
        "list: {list}"
    );

    // Latest resolves to 1.2.3.
    let (status, latest) = send(app.clone(), "GET", "/api/versions/latest?product=b2r", "").await;
    assert_eq!(status, StatusCode::OK, "latest: {latest}");
    assert_eq!(latest["version_number"], "1.2.3");

    // Compare: same version is up to date.
    let (status, cmp) = send(
        app.clone(),
        "POST",
        "/api/versions/compare",
        r#"{"product_slug":"b2r","current_version":"1.2.3"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "compare: {cmp}");
    assert_eq!(cmp["is_up_to_date"], true);

    // Fetch by id + download info.
    let (status, got) = send(app.clone(), "GET", &format!("/api/versions/{id}"), "").await;
    assert_eq!(status, StatusCode::OK, "get: {got}");
    assert_eq!(got["version_number"], "1.2.3");

    let (status, dl) = send(
        app.clone(),
        "GET",
        &format!("/api/versions/{id}/download"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "download: {dl}");
    assert!(
        dl["download_url"]
            .as_str()
            .is_some_and(|u| u.contains("Backlog2Redmine-v1.2.3.zip")),
        "download_url: {dl}"
    );

    // Unknown id is 404.
    let (status, _) = send(app, "GET", "/api/versions/999999", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Cleanup.
    let _ = sqlx::query(&format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE"))
        .execute(&admin)
        .await;
    pool.close().await;
    admin.close().await;
}
