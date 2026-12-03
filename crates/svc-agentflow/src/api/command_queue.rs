use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use subtle::ConstantTimeEq;
use tokio::sync::Notify;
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

pub async fn enqueue(
    pool: &PgPool,
    runtime_id: Uuid,
    step_id: Uuid,
    command_type: &str,
    payload: &Value,
    idempotency_key: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO agentflow_runtime_commands
            (runtime_id, step_id, command_type, payload_json, status, idempotency_key)
         VALUES ($1, $2, $3, $4, 'PENDING', $5)
         ON CONFLICT (step_id, idempotency_key)
         DO UPDATE SET idempotency_key = EXCLUDED.idempotency_key
         RETURNING id",
    )
    .bind(runtime_id)
    .bind(step_id)
    .bind(command_type)
    .bind(payload)
    .bind(idempotency_key)
    .fetch_one(pool)
    .await
}

pub async fn cancel(pool: &PgPool, command_id: Uuid, run_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE agentflow_runtime_commands AS command
         SET status = 'CANCELLED',
             result_json = $3,
             completed_at = NOW(),
             lease_expires_at = NULL
         FROM agentflow_run_steps AS step
         WHERE command.id = $1 AND command.step_id = step.id
           AND step.run_id = $2
           AND UPPER(command.status::text) IN ('PENDING', 'PROCESSING')",
    )
    .bind(command_id)
    .bind(run_id)
    .bind(json!({"cancelled": true}))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn wait_outcome(
    pool: &PgPool,
    command_id: Uuid,
    run_id: Uuid,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    timeout: Duration,
) -> Result<CommandOutcome, String> {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            cancel(pool, command_id, run_id)
                .await
                .map_err(|error| error.to_string())?;
            return Ok(CommandOutcome::Cancelled);
        }

        let row: Option<(String, Option<Value>, Option<String>)> = sqlx::query_as(
            "SELECT command.status::text, command.result_json, command.error
                 FROM agentflow_runtime_commands AS command
                 JOIN agentflow_run_steps AS step ON step.id = command.step_id
                 WHERE command.id = $1 AND step.run_id = $2",
        )
        .bind(command_id)
        .bind(run_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some((status, result, error)) = row else {
            return Err("Runtime command disappeared while waiting for its outcome".to_string());
        };
        match status.to_ascii_uppercase().as_str() {
            "COMPLETED" => {
                let result = result.unwrap_or(Value::Null);
                let output = result
                    .get("output")
                    .cloned()
                    .unwrap_or_else(|| result.clone());
                let truncated = result
                    .get("truncated")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                return Ok(CommandOutcome::Ok { output, truncated });
            }
            "FAILED" => {
                let result = result.unwrap_or(Value::Null);
                return Ok(CommandOutcome::Err {
                    code: result
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("tool_failed")
                        .to_string(),
                    message: result
                        .get("message")
                        .and_then(Value::as_str)
                        .or(error.as_deref())
                        .unwrap_or("Runtime command failed")
                        .to_string(),
                });
            }
            "CANCELLED" => return Ok(CommandOutcome::Cancelled),
            "PENDING" | "PROCESSING" => {}
            _ => return Err(format!("Runtime command has unexpected status: {status}")),
        }

        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            sqlx::query(
                "UPDATE agentflow_runtime_commands AS command
                 SET status = 'FAILED',
                     error = 'tool command timed out',
                     completed_at = NOW(),
                     lease_expires_at = NULL
                 FROM agentflow_run_steps AS step
                 WHERE command.id = $1 AND command.step_id = step.id
                   AND step.run_id = $2
                   AND UPPER(command.status::text) IN ('PENDING', 'PROCESSING')",
            )
            .bind(command_id)
            .bind(run_id)
            .execute(pool)
            .await
            .map_err(|error| error.to_string())?;
            return Err("Runtime tool command timed out".to_string());
        }

        tokio::select! {
            _ = cancel_notify.notified() => {},
            _ = tokio::time::sleep(remaining.min(Duration::from_millis(100))) => {},
        }
    }
}

fn runtime_token_matches_hash(token: &str, stored_hash: &str) -> bool {
    let candidate_hash = core_auth::hash_token_sha256(token);
    bool::from(candidate_hash.as_bytes().ct_eq(stored_hash.as_bytes()))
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

    let matches = |stored: Option<&str>| {
        stored
            .map(|hash| runtime_token_matches_hash(runtime_token, hash))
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
    let lease_millis = i64::try_from(lease.as_millis())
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
                 lease_expires_at = NOW() + ($3::BIGINT * INTERVAL '1 millisecond'),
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
    .bind(lease_millis)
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
    // A lease expiring on a mutating / non-idempotent tool must NOT re-queue the
    // command: another daemon could re-execute it and duplicate side effects. Such
    // commands fail terminally. Only read-only / idempotent kinds may be retried,
    // and only while attempts remain. This holds even if max_attempts is raised.
    let result = sqlx::query(
        "UPDATE agentflow_runtime_commands
         SET status = CASE
                 WHEN attempts >= max_attempts
                      OR command_type IN ('fs_write', 'exec', 'mcp_call', 'worktree_remove')
                     THEN 'FAILED'
                 ELSE 'PENDING'
             END,
             error = CASE
                 WHEN attempts >= max_attempts
                     THEN COALESCE(error, 'lease expired after final attempt')
                 WHEN command_type IN ('fs_write', 'exec', 'mcp_call', 'worktree_remove')
                     THEN COALESCE(error, 'lease expired; mutating tool not re-queued to avoid duplicate execution')
                 ELSE error
             END,
             completed_at = CASE
                 WHEN attempts >= max_attempts
                      OR command_type IN ('fs_write', 'exec', 'mcp_call', 'worktree_remove')
                     THEN NOW()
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

#[cfg(test)]
mod tests {
    use super::runtime_token_matches_hash;
    use core_auth::hash_token_sha256;

    #[test]
    fn accepts_the_hashed_credential_saved_by_af_runtime() {
        let token = "pairing-token";
        let stored_hash = hash_token_sha256(token);
        assert!(runtime_token_matches_hash(token, &stored_hash));
    }

    #[test]
    fn rejects_raw_pairing_tokens_instead_of_accepting_hash_fallback() {
        let token = "pairing-token";
        assert!(!runtime_token_matches_hash(token, token));
    }

    #[test]
    fn rejects_a_nonmatching_runtime_token() {
        let stored_hash = hash_token_sha256("pairing-token");
        assert!(!runtime_token_matches_hash("wrong-token", &stored_hash));
    }
}
