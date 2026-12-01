use af_protocol::{ClaimRequest, CommandOutcome};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use core_auth::{hash_token_sha256, AuthService};
use serde_json::json;
use sqlx::{postgres::PgPoolOptions, PgPool};
use std::{sync::Arc, time::Duration};
use svc_agentflow::api::command_queue::{claim, complete, reap_expired};
use svc_agentflow::{router, AgentFlowState};
use tower::ServiceExt;
use uuid::Uuid;

static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn pool() -> PgPool {
    let url = std::env::var("TEST_DATABASE_URL")
        .expect("TEST_DATABASE_URL must point to a disposable PostgreSQL database");
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&url)
        .await
        .expect("connect to disposable PostgreSQL");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("apply database migrations");
    pool
}

struct RuntimeFixture {
    runtime_id: Uuid,
    runtime_token: String,
    step_id: Uuid,
}

async fn runtime_fixture(pool: &PgPool) -> RuntimeFixture {
    let runtime_id = Uuid::new_v4();
    let runtime_token = Uuid::new_v4().to_string();
    let token_hash = hash_token_sha256(&runtime_token);
    sqlx::query(
        "INSERT INTO agentflow_runtimes (id, name, pairing_token_hash, status)
         VALUES ($1, $2, $3, 'connected')",
    )
    .bind(runtime_id)
    .bind(format!("queue-test-{runtime_id}"))
    .bind(token_hash)
    .execute(pool)
    .await
    .expect("insert test runtime");

    let workflow_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO agentflow_workflows (id, name, mode, definition_json)
         VALUES ($1, $2, 'dag', '{}'::jsonb)",
    )
    .bind(workflow_id)
    .bind(format!("queue-test-{workflow_id}"))
    .execute(pool)
    .await
    .expect("insert test workflow");

    let run_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO agentflow_runs (id, workflow_id, runtime_id, status)
         VALUES ($1, $2, $3, 'pending')",
    )
    .bind(run_id)
    .bind(workflow_id)
    .bind(runtime_id)
    .execute(pool)
    .await
    .expect("insert test run");

    let step_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO agentflow_run_steps (id, run_id, step_id, status)
         VALUES ($1, $2, $3, 'pending')",
    )
    .bind(step_id)
    .bind(run_id)
    .bind(format!("queue-step-{step_id}"))
    .execute(pool)
    .await
    .expect("insert test step");

    RuntimeFixture {
        runtime_id,
        runtime_token,
        step_id,
    }
}

async fn insert_command(
    pool: &PgPool,
    runtime: &RuntimeFixture,
    idempotency_key: &str,
    max_attempts: i32,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO agentflow_runtime_commands
            (runtime_id, step_id, command_type, payload_json, status, idempotency_key, max_attempts)
         VALUES ($1, $2, 'fs_read', $3, 'PENDING', $4, $5)
         RETURNING id",
    )
    .bind(runtime.runtime_id)
    .bind(runtime.step_id)
    .bind(json!({"args": {"path": "README.md"}, "timeout_secs": 15}))
    .bind(idempotency_key)
    .bind(max_attempts)
    .fetch_one(pool)
    .await
    .expect("insert test command")
}

async fn command_status(pool: &PgPool, command_id: Uuid) -> String {
    sqlx::query_scalar("SELECT status::text FROM agentflow_runtime_commands WHERE id = $1")
        .bind(command_id)
        .fetch_one(pool)
        .await
        .expect("read test command status")
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn migration_0015_applies_twice() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let mut tx = pool
        .begin()
        .await
        .expect("begin migration test transaction");

    sqlx::raw_sql(
        "CREATE TEMP TABLE agentflow_runtime_commands (
            runtime_id UUID NOT NULL,
            step_id UUID NOT NULL,
            status TEXT NOT NULL
        )",
    )
    .execute(&mut *tx)
    .await
    .expect("create pre-migration table");

    let migration = include_str!("../../../migrations/0015_agentflow_command_lease.sql");
    sqlx::raw_sql(migration)
        .execute(&mut *tx)
        .await
        .expect("first migration application");
    sqlx::raw_sql(migration)
        .execute(&mut *tx)
        .await
        .expect("second migration application");

    let column_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_attribute
         WHERE attrelid = 'agentflow_runtime_commands'::regclass
           AND attname = ANY($1)
           AND NOT attisdropped",
    )
    .bind([
        "seq",
        "attempts",
        "max_attempts",
        "lease_expires_at",
        "claimed_by",
        "idempotency_key",
    ])
    .fetch_one(&mut *tx)
    .await
    .expect("read migrated columns");
    assert_eq!(column_count, 6);
    tx.rollback()
        .await
        .expect("rollback migration test transaction");
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn two_claimers_get_disjoint_commands() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    for index in 0..8 {
        insert_command(&pool, &runtime, &format!("pair-{index}"), 1).await;
    }

    let (left, right) = tokio::join!(
        claim(&pool, runtime.runtime_id, 4, Duration::from_secs(30)),
        claim(&pool, runtime.runtime_id, 4, Duration::from_secs(30))
    );
    let left = left.expect("first claim succeeds");
    let right = right.expect("second claim succeeds");
    let left_ids: Vec<_> = left.iter().map(|command| command.id).collect();
    assert!(right.iter().all(|command| !left_ids.contains(&command.id)));
    assert_eq!(left.len() + right.len(), 8);
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn claim_respects_seq_order() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    for index in 0..4 {
        insert_command(&pool, &runtime, &format!("ordered-{index}"), 1).await;
    }

    let commands = claim(&pool, runtime.runtime_id, 4, Duration::from_secs(30))
        .await
        .expect("claim succeeds");
    assert!(commands.windows(2).all(|pair| pair[0].seq < pair[1].seq));
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn claim_sets_lease_and_attempts() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let command_id = insert_command(&pool, &runtime, "lease-attempts", 2).await;

    let commands = claim(&pool, runtime.runtime_id, 1, Duration::from_secs(30))
        .await
        .expect("claim succeeds");
    assert_eq!(commands[0].id, command_id);

    let row: (i32, Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>) = sqlx::query_as(
        "SELECT attempts, claimed_by, lease_expires_at
         FROM agentflow_runtime_commands WHERE id = $1",
    )
    .bind(command_id)
    .fetch_one(&pool)
    .await
    .expect("read claimed command");
    assert_eq!(row.0, 1);
    assert_eq!(row.1, Some(runtime.runtime_id));
    assert!(row.2.is_some());
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn reap_returns_expired_to_pending_once() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let command_id = insert_command(&pool, &runtime, "expired-retry", 2).await;
    sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = 'PROCESSING', attempts = 1, claimed_by = $2,
             lease_expires_at = NOW() - INTERVAL '1 second'
         WHERE id = $1",
    )
    .bind(command_id)
    .bind(runtime.runtime_id)
    .execute(&pool)
    .await
    .expect("expire command lease");

    assert!(reap_expired(&pool).await.expect("first reap succeeds") >= 1);
    assert_eq!(command_status(&pool, command_id).await, "PENDING");
    assert_eq!(reap_expired(&pool).await.expect("second reap succeeds"), 0);
    assert_eq!(command_status(&pool, command_id).await, "PENDING");
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn reap_marks_failed_when_attempts_exhausted() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let command_id = insert_command(&pool, &runtime, "expired-final", 1).await;
    sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = 'PROCESSING', attempts = 1, claimed_by = $2,
             lease_expires_at = NOW() - INTERVAL '1 second'
         WHERE id = $1",
    )
    .bind(command_id)
    .bind(runtime.runtime_id)
    .execute(&pool)
    .await
    .expect("expire exhausted command lease");

    assert!(reap_expired(&pool).await.expect("reap succeeds") >= 1);
    assert_eq!(command_status(&pool, command_id).await, "FAILED");
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn complete_by_wrong_runtime_rejected() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let command_id = insert_command(&pool, &runtime, "wrong-runtime", 1).await;
    claim(&pool, runtime.runtime_id, 1, Duration::from_secs(30))
        .await
        .expect("claim succeeds");

    let completed = complete(
        &pool,
        command_id,
        Uuid::new_v4(),
        CommandOutcome::Ok {
            output: json!({"done": true}),
            truncated: false,
        },
    )
    .await
    .expect("complete query succeeds");
    assert!(!completed);
    assert_eq!(command_status(&pool, command_id).await, "PROCESSING");
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn duplicate_idempotency_key_returns_existing() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let first_id = insert_command(&pool, &runtime, "same-key", 1).await;
    let second_id: Uuid = sqlx::query_scalar(
        "INSERT INTO agentflow_runtime_commands
            (runtime_id, step_id, command_type, payload_json, status, idempotency_key)
         VALUES ($1, $2, 'fs_read', '{}'::jsonb, 'PENDING', 'same-key')
         ON CONFLICT (step_id, idempotency_key)
         DO UPDATE SET idempotency_key = EXCLUDED.idempotency_key
         RETURNING id",
    )
    .bind(runtime.runtime_id)
    .bind(runtime.step_id)
    .fetch_one(&pool)
    .await
    .expect("idempotent command insert returns existing command");
    assert_eq!(first_id, second_id);
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn claim_requires_valid_runtime_token() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let state = AgentFlowState::new(
        pool,
        Arc::new(AuthService::new("test-jwt-secret", "test-ticket-secret")),
    );
    let app = router(state);
    let body = serde_json::to_vec(&ClaimRequest {
        runtime_id: runtime.runtime_id,
        max: 1,
        wait_secs: 0,
    })
    .expect("serialize claim request");
    let response = app
        .oneshot(
            Request::post("/api/admin/agentflow/runtime/commands/claim")
                .header(
                    "authorization",
                    format!("Bearer {}-invalid", runtime.runtime_token),
                )
                .header("content-type", "application/json")
                .body(Body::from(body))
                .expect("build claim request"),
        )
        .await
        .expect("router responds");
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn twenty_concurrent_claimers_get_disjoint_commands() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    for index in 0..20 {
        insert_command(&pool, &runtime, &format!("stress-{index}"), 1).await;
    }

    let mut claim_tasks = Vec::new();
    for _ in 0..20 {
        let pool = pool.clone();
        let runtime_id = runtime.runtime_id;
        claim_tasks.push(tokio::spawn(async move {
            claim(&pool, runtime_id, 1, Duration::from_secs(30))
                .await
                .expect("concurrent claim succeeds")
        }));
    }

    let mut claimed_ids = Vec::new();
    for task in claim_tasks {
        claimed_ids.extend(
            task.await
                .expect("claim task joins")
                .into_iter()
                .map(|command| command.id),
        );
    }
    let unique_ids: std::collections::HashSet<_> = claimed_ids.iter().copied().collect();
    assert_eq!(claimed_ids.len(), 20);
    assert_eq!(unique_ids.len(), 20);
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn command_failure_marks_command_failed() {
    let _guard = TEST_LOCK.lock().await;
    let pool = pool().await;
    let runtime = runtime_fixture(&pool).await;
    let command_id = insert_command(&pool, &runtime, "explicit-fail", 1).await;
    claim(&pool, runtime.runtime_id, 1, Duration::from_secs(30))
        .await
        .expect("claim succeeds");

    let failed = svc_agentflow::api::command_queue::fail(
        &pool,
        command_id,
        runtime.runtime_id,
        "tool_failed",
        "local tool failed",
    )
    .await
    .expect("fail query succeeds");
    assert!(failed);
    assert_eq!(command_status(&pool, command_id).await, "FAILED");
}
