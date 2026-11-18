//! Repository operations for quota pairing tokens and passive agent sync.

use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{types::Json, PgPool};

pub enum AgentSyncOutcome {
    Ok {
        quota_id: i32,
        observed_at: DateTime<Utc>,
    },
    Unauthorized,
    PlatformMismatch,
}

pub struct AgentSyncUpdate<'a> {
    pub token_hash: &'a str,
    pub provider: &'a str,
    pub account_email: Option<&'a str>,
    pub plan_tier: Option<&'a str>,
    pub quota_remaining: Option<i32>,
    pub reset_at: Option<DateTime<Utc>>,
    pub status: Option<&'a str>,
    pub windows_json: Value,
    pub telemetry_json: Value,
}

pub async fn upsert_quota_agent_token(
    pool: &PgPool,
    quota_id: i32,
    token_hash: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ai_hub_user_quota_agents (quota_id, token_hash, created_at, last_seen_at) \
         VALUES ($1, $2, NOW(), NULL) \
         ON CONFLICT (quota_id) DO UPDATE SET token_hash = EXCLUDED.token_hash, created_at = NOW(), last_seen_at = NULL",
    )
    .bind(quota_id)
    .bind(token_hash)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn revoke_quota_agent_token(pool: &PgPool, quota_id: i32) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM ai_hub_user_quota_agents WHERE quota_id = $1")
        .bind(quota_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn apply_agent_sync(
    pool: &PgPool,
    input: &AgentSyncUpdate<'_>,
) -> Result<AgentSyncOutcome, sqlx::Error> {
    let agent: Option<(i32, i32)> = sqlx::query_as(
        "SELECT id, quota_id FROM ai_hub_user_quota_agents WHERE token_hash = $1 LIMIT 1",
    )
    .bind(input.token_hash)
    .fetch_optional(pool)
    .await?;
    let Some((agent_id, quota_id)) = agent else {
        return Ok(AgentSyncOutcome::Unauthorized);
    };

    let quota_pk: Option<(String,)> =
        sqlx::query_as("SELECT platform_key FROM ai_hub_user_quotas WHERE id = $1 LIMIT 1")
            .bind(quota_id)
            .fetch_optional(pool)
            .await?;
    let Some((platform_key,)) = quota_pk else {
        return Ok(AgentSyncOutcome::PlatformMismatch);
    };
    if platform_key != input.provider {
        return Ok(AgentSyncOutcome::PlatformMismatch);
    }

    let now = Utc::now();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE ai_hub_user_quotas SET \
         quota_remaining = $2, quota_limit = 100, quota_unit = '%', reset_at = $3, \
         status = COALESCE($4, status), source = 'PASSIVE_SYNC', \
         quota_windows_json = $5, telemetry_json = $6, \
         user_email = COALESCE($7, user_email), plan_tier = COALESCE($8, plan_tier), \
         updated_at = $9 WHERE id = $1",
    )
    .bind(quota_id)
    .bind(input.quota_remaining)
    .bind(input.reset_at)
    .bind(input.status)
    .bind(Json(&input.windows_json))
    .bind(Json(&input.telemetry_json))
    .bind(input.account_email)
    .bind(input.plan_tier)
    .bind(now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE ai_hub_user_quota_agents SET last_seen_at = $2 WHERE id = $1")
        .bind(agent_id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok(AgentSyncOutcome::Ok {
        quota_id,
        observed_at: now,
    })
}
