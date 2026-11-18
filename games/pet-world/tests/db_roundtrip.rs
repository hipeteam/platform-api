//! DB-backed round-trip integration test for the Pet World game (Phase 9, Gate 9).
//!
//! Marked `#[ignore]` because it needs a real PostgreSQL instance. Run it against
//! a disposable database with:
//!
//! ```text
//! TEST_DATABASE_URL=postgres://user:pass@host/db cargo test -p pet-world -- --ignored
//! ```
//!
//! Safety: all work happens inside a freshly created, randomly-named schema that
//! is dropped on completion, so the target database's `public` schema and data
//! are never touched.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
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
    format!("test_petworld_{nanos}")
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
async fn pet_world_adopt_and_care_roundtrip() {
    let Some(url) = test_db_url() else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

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

    let app = pet_world::router(pet_world::PetWorldState::new(pool.clone()));
    let user = format!("caretaker_{}", uuid::Uuid::new_v4().simple());

    // Species catalog is seeded on first read.
    let (status, species) = send(app.clone(), "GET", "/api/pet-world/species", "").await;
    assert_eq!(status, StatusCode::OK, "species: {species}");
    assert!(
        species.as_array().is_some_and(|a| !a.is_empty()),
        "species catalog seeded: {species}"
    );

    // Adopt a cat.
    let (status, adopted) = send(
        app.clone(),
        "POST",
        &format!("/api/pet-world/adopt?user_id={user}"),
        r#"{"species_id":"cat_tuxedo","name":"Miu"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "adopt: {adopted}");
    assert_eq!(adopted["species_id"], "cat_tuxedo");
    assert_eq!(adopted["stage"], "baby");

    // Active pet resolves.
    let (status, my) = send(
        app.clone(),
        "GET",
        &format!("/api/pet-world/my-pet?user_id={user}"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "my-pet: {my}");
    assert_eq!(my["name"], "Miu");

    // Feed succeeds (hunger starts at 85 < 98).
    let (status, fed) = send(
        app.clone(),
        "POST",
        &format!("/api/pet-world/action?user_id={user}"),
        r#"{"action":"feed"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "feed: {fed}");
    assert_eq!(fed["success"], true);

    // Collection has exactly one pet.
    let (status, coll) = send(
        app.clone(),
        "GET",
        &format!("/api/pet-world/collection?user_id={user}"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK, "collection: {coll}");
    assert_eq!(coll.as_array().map(|a| a.len()).unwrap_or(0), 1);

    // Action without a pet is 404 for an unknown caretaker.
    let (status, _) = send(
        app,
        "POST",
        &format!(
            "/api/pet-world/action?user_id=nobody_{}",
            uuid::Uuid::new_v4().simple()
        ),
        r#"{"action":"feed"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let _ = sqlx::query(&format!("DROP SCHEMA IF EXISTS \"{schema}\" CASCADE"))
        .execute(&admin)
        .await;
    pool.close().await;
    admin.close().await;
}
