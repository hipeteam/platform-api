use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::time::Duration;
use subtle::ConstantTimeEq;
use uuid::Uuid;

#[derive(FromRow)]
struct ClaimedCommand {
    id: Uuid,
    run_id: Uuid,
    step_id: Uuid,
    seq: i64,
    command_type: String,
    payload_json: Value,
    idempotency_key: String,
}

fn decode_error(message: &'static str) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message,
    )))
}

fn decode_command(row: ClaimedCommand) -> Result<RuntimeCommand, sqlx::Error> {
    let kind = serde_json::from_value::<ToolKind>(Value::String(row.command_type))
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    let args = row
        .payload_json
        .get("args")
        .cloned()
        .unwrap_or_else(|| row.payload_json.clone());
    let requires_approval = match row.payload_json.get("requires_approval") {
        None => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err(decode_error("requires_approval must be a boolean")),
    };
    let timeout_secs = match row.payload_json.get("timeout_secs") {
        None => 30,
        Some(value) => value
            .as_u64()
            .and_then(|seconds| u32::try_from(seconds).ok())
            .ok_or_else(|| decode_error("timeout_secs must be an unsigned 32-bit integer"))?,
    };

    Ok(RuntimeCommand {
        id: row.id,
        run_id: row.run_id,
        step_id: row.step_id,
        seq: row.seq,
        kind,
        args,
        idempotency_key: row.idempotency_key,
        requires_approval,
        timeout_secs,
    })
}

pub async fn validate_runtime_token(
    pool: &PgPool,
    runtime_id: Uuid,
    runtime_token: &str,
) -> Result<bool, sqlx::Error> {
    let stored_hashes = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT jwt_token_hash, pairing_token_hash
         FROM agentflow_runtimes WHERE id = $1",
    )
    .bind(runtime_id)
    .fetch_optional(pool)
    .await?;
    let Some((jwt_hash, pairing_hash)) = stored_hashes else {
        return Ok(false);
    };

    let candidate = core_auth::hash_token_sha256(runtime_token);
    let matches = |stored: Option<&str>| {
        stored
            .map(|hash| bool::from(candidate.as_bytes().ct_eq(hash.as_bytes())))
            .unwrap_or(false)
    };
    let jwt_matches = matches(jwt_hash.as_deref());
    let pairing_matches = matches(pairing_hash.as_deref());
    Ok(jwt_matches | pairing_matches)
}

pub async fn claim(
    pool: &PgPool,
    runtime_id: Uuid,
    max: u8,
    lease: Duration,
) -> Result<Vec<RuntimeCommand>, sqlx::Error> {
    if max == 0 {
        return Ok(Vec::new());
    }
    if lease.is_zero() {
        return Err(sqlx::Error::Protocol(
            "command lease must be greater than zero".to_string(),
        ));
    }
    let lease_secs = i64::try_from(lease.as_secs())
        .map_err(|_| sqlx::Error::Protocol("command lease is too large".to_string()))?;
    let rows = sqlx::query_as::<_, ClaimedCommand>(
        "WITH candidates AS (
             SELECT id
             FROM agentflow_runtime_commands
             WHERE runtime_id = $1 AND UPPER(status::text) = 'PENDING'
             ORDER BY seq
             LIMIT $2
             FOR UPDATE SKIP LOCKED
         ),
         claimed AS (
             UPDATE agentflow_runtime_commands AS command
             SET status = 'PROCESSING',
                 attempts = command.attempts + 1,
                 lease_expires_at = NOW() + ($3::BIGINT * INTERVAL '1 second'),
                 claimed_by = $1,
                 started_at = COALESCE(command.started_at, NOW())
             FROM candidates
             WHERE command.id = candidates.id
             RETURNING command.id, command.step_id, command.seq,
                       command.command_type, command.payload_json,
                       COALESCE(command.idempotency_key, command.id::text) AS idempotency_key
         )
         SELECT claimed.id, step.run_id, claimed.step_id, claimed.seq,
                claimed.command_type, claimed.payload_json, claimed.idempotency_key
         FROM claimed
         JOIN agentflow_run_steps AS step ON step.id = claimed.step_id
         ORDER BY claimed.seq",
    )
    .bind(runtime_id)
    .bind(i64::from(max))
    .bind(lease_secs)
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(decode_command).collect()
}

pub async fn complete(
    pool: &PgPool,
    id: Uuid,
    runtime_id: Uuid,
    outcome: CommandOutcome,
) -> Result<bool, sqlx::Error> {
    let (status, result, error) = match outcome {
        CommandOutcome::Ok { output, truncated } => (
            "COMPLETED",
            json!({"output": output, "truncated": truncated}),
            None,
        ),
        CommandOutcome::Err { code, message } => (
            "FAILED",
            json!({"code": code, "message": message}),
            Some(message),
        ),
        CommandOutcome::Cancelled => ("CANCELLED", json!({"cancelled": true}), None),
    };
    let result = sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = $3,
             result_json = $4,
             error = $5,
             completed_at = NOW(),
             lease_expires_at = NULL
         WHERE id = $1 AND runtime_id = $2 AND claimed_by = $2
           AND UPPER(status::text) = 'PROCESSING'",
    )
    .bind(id)
    .bind(runtime_id)
    .bind(status)
    .bind(result)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn fail(
    pool: &PgPool,
    id: Uuid,
    runtime_id: Uuid,
    code: &str,
    message: &str,
) -> Result<bool, sqlx::Error> {
    let error = format!("{code}: {message}");
    let result = sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = 'FAILED',
             error = $3,
             completed_at = NOW(),
             lease_expires_at = NULL
         WHERE id = $1 AND runtime_id = $2 AND claimed_by = $2
           AND UPPER(status::text) = 'PROCESSING'",
    )
    .bind(id)
    .bind(runtime_id)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn reap_expired(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = CASE WHEN attempts >= max_attempts THEN 'FAILED' ELSE 'PENDING' END,
             error = CASE
                 WHEN attempts >= max_attempts THEN COALESCE(error, 'lease expired after final attempt')
                 ELSE error
             END,
             completed_at = CASE
                 WHEN attempts >= max_attempts THEN NOW()
                 ELSE completed_at
             END,
             lease_expires_at = NULL,
             claimed_by = NULL
         WHERE UPPER(status::text) = 'PROCESSING'
           AND lease_expires_at <= NOW()",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
