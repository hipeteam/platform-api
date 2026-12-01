use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn migration_0015_applies_twice() {
    let url = std::env::var("TEST_DATABASE_URL").expect("TEST_DATABASE_URL must be set");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("connect to disposable PostgreSQL");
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
