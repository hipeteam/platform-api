//! Repository operations for gateway API keys, usage events, summaries, and audit logs.

use crate::repo::decode_string_array;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

#[derive(Debug, Clone)]
pub struct GatewayApiKey {
    pub workspace_id: i32,
    pub scopes: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl GatewayApiKey {
    fn from_row(row: &PgRow) -> Self {
        Self {
            workspace_id: row.get("workspace_id"),
            scopes: decode_string_array(row, "scopes_json"),
            expires_at: row.get("expires_at"),
            revoked_at: row.get("revoked_at"),
        }
    }

    pub fn is_active(&self, required_scope: Option<&str>, now: DateTime<Utc>) -> bool {
        if self.revoked_at.is_some() {
            return false;
        }
        if let Some(expires) = self.expires_at {
            if expires <= now {
                return false;
            }
        }
        match required_scope {
            Some(scope) => self.scopes.iter().any(|s| s == scope),
            None => true,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GatewayKeySummary {
    pub id: i32,
    pub workspace_id: i32,
    pub name: String,
    pub scopes: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub is_active: bool,
}

impl GatewayKeySummary {
    fn from_row(row: &PgRow) -> Self {
        let expires_at: Option<DateTime<Utc>> = row.get("expires_at");
        let revoked_at: Option<DateTime<Utc>> = row.get("revoked_at");
        let now = Utc::now();
        let is_active = revoked_at.is_none() && expires_at.map(|e| e > now).unwrap_or(true);
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            name: row.get("name"),
            scopes: decode_string_array(row, "scopes_json"),
            expires_at,
            revoked_at,
            created_at: row.get("created_at"),
            is_active,
        }
    }
}

pub async fn find_gateway_key(
    pool: &PgPool,
    key_hash: &str,
) -> Result<Option<GatewayApiKey>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT k.workspace_id, k.scopes_json, k.expires_at, k.revoked_at \
         FROM ai_hub_gateway_api_keys k \
         INNER JOIN ai_hub_workspaces w ON w.id = k.workspace_id \
         WHERE k.key_hash = $1 AND w.is_active = TRUE LIMIT 1",
    )
    .bind(key_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(GatewayApiKey::from_row))
}

pub async fn list_gateway_keys(
    pool: &PgPool,
    workspace_id: Option<i32>,
) -> Result<Vec<GatewayKeySummary>, sqlx::Error> {
    let rows = match workspace_id {
        Some(ws_id) => {
            sqlx::query(
                "SELECT id, workspace_id, name, scopes_json, expires_at, revoked_at, created_at \
                 FROM ai_hub_gateway_api_keys WHERE workspace_id = $1 ORDER BY created_at DESC, id DESC",
            )
            .bind(ws_id)
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query(
                "SELECT id, workspace_id, name, scopes_json, expires_at, revoked_at, created_at \
                 FROM ai_hub_gateway_api_keys ORDER BY created_at DESC, id DESC",
            )
            .fetch_all(pool)
            .await?
        }
    };
    Ok(rows.iter().map(GatewayKeySummary::from_row).collect())
}

pub async fn create_gateway_key(
    pool: &PgPool,
    workspace_id: i32,
    name: &str,
    key_hash: &str,
    scopes: &[String],
    expires_at: Option<DateTime<Utc>>,
) -> Result<i64, sqlx::Error> {
    let scopes_json = serde_json::to_value(scopes).unwrap_or_else(|_| Value::Array(Vec::new()));
    let row: (i32,) = sqlx::query_as(
        "INSERT INTO ai_hub_gateway_api_keys (workspace_id, name, key_hash, scopes_json, expires_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) RETURNING id",
    )
    .bind(workspace_id)
    .bind(name)
    .bind(key_hash)
    .bind(Json(scopes_json))
    .bind(expires_at)
    .fetch_one(pool)
    .await?;
    Ok(row.0 as i64)
}

pub async fn get_gateway_key_workspace(
    pool: &PgPool,
    key_id: i32,
) -> Result<Option<i32>, sqlx::Error> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT workspace_id FROM ai_hub_gateway_api_keys WHERE id = $1 LIMIT 1")
            .bind(key_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(ws,)| ws))
}

pub async fn revoke_gateway_key(pool: &PgPool, key_id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE ai_hub_gateway_api_keys SET revoked_at = COALESCE(revoked_at, NOW()) WHERE id = $1",
    )
    .bind(key_id)
    .execute(pool)
    .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn count_active_gateway_keys(
    pool: &PgPool,
    workspace_id: i32,
) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM ai_hub_gateway_api_keys WHERE workspace_id = $1 AND revoked_at IS NULL",
    )
    .bind(workspace_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

pub async fn account_usage(
    pool: &PgPool,
    provider_id: i32,
) -> Result<std::collections::HashMap<i32, u64>, sqlx::Error> {
    let rows: Vec<(Option<i32>, i64)> = sqlx::query_as(
        "SELECT account_id, COUNT(*) AS c FROM ai_hub_usage_events WHERE provider_id = $1 AND account_id IS NOT NULL GROUP BY account_id",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(account, count)| account.map(|id| (id, count as u64)))
        .collect())
}

#[derive(Debug, Clone)]
pub struct UsageInput {
    pub workspace_id: i32,
    pub provider_id: Option<i32>,
    pub account_id: Option<i32>,
    pub model: String,
    pub source: String,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub estimated_cost: Option<f64>,
    pub status: String,
    pub request_id: Option<String>,
}

pub async fn record_usage(pool: &PgPool, input: &UsageInput) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ai_hub_usage_events \
         (workspace_id, provider_id, account_id, model, source, input_tokens, output_tokens, estimated_cost, status, request_id, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())",
    )
    .bind(input.workspace_id)
    .bind(input.provider_id)
    .bind(input.account_id)
    .bind(&input.model)
    .bind(&input.source)
    .bind(input.input_tokens)
    .bind(input.output_tokens)
    .bind(input.estimated_cost)
    .bind(&input.status)
    .bind(&input.request_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn usage_count_since(
    pool: &PgPool,
    workspace_id: i32,
    since: DateTime<Utc>,
) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM ai_hub_usage_events WHERE workspace_id = $1 AND created_at >= $2",
    )
    .bind(workspace_id)
    .bind(since)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

#[derive(Debug, Clone, Serialize)]
pub struct UsageEvent {
    pub id: i32,
    pub workspace_id: i32,
    pub provider_id: Option<i32>,
    pub account_id: Option<i32>,
    pub model: String,
    pub source: String,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub estimated_cost: Option<f64>,
    pub status: String,
    pub request_id: Option<String>,
}

pub async fn list_usage_events(
    pool: &PgPool,
    workspace_id: i32,
    limit: i64,
    offset: i64,
) -> Result<Vec<UsageEvent>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, provider_id, account_id, model, source, input_tokens, output_tokens, \
         estimated_cost::double precision AS estimated_cost, status, request_id \
         FROM ai_hub_usage_events WHERE workspace_id = $1 ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3",
    )
    .bind(workspace_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| UsageEvent {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            provider_id: row.get("provider_id"),
            account_id: row.get("account_id"),
            model: row.get("model"),
            source: row.get("source"),
            input_tokens: row.get("input_tokens"),
            output_tokens: row.get("output_tokens"),
            estimated_cost: row.get("estimated_cost"),
            status: row.get("status"),
            request_id: row.get("request_id"),
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UsageSummary {
    pub usage_event_count: i64,
    pub provider_count: i64,
    pub account_count: i64,
    pub active_gateway_key_count: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub estimated_cost: f64,
}

pub async fn usage_summary(pool: &PgPool, workspace_id: i32) -> Result<UsageSummary, sqlx::Error> {
    let row: (i64, i64, i64, f64) = sqlx::query_as(
        "SELECT COUNT(*) AS c, \
         COALESCE(SUM(input_tokens), 0) AS in_tokens, \
         COALESCE(SUM(output_tokens), 0) AS out_tokens, \
         COALESCE(SUM(estimated_cost), 0)::double precision AS cost \
         FROM ai_hub_usage_events WHERE workspace_id = $1",
    )
    .bind(workspace_id)
    .fetch_one(pool)
    .await?;
    let provider_row: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM ai_hub_providers WHERE enabled = TRUE")
            .fetch_one(pool)
            .await?;
    let account_row: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM ai_hub_provider_accounts WHERE workspace_id = $1")
            .bind(workspace_id)
            .fetch_one(pool)
            .await?;
    let key_count = count_active_gateway_keys(pool, workspace_id).await?;
    Ok(UsageSummary {
        usage_event_count: row.0,
        input_tokens: row.1,
        output_tokens: row.2,
        estimated_cost: row.3,
        provider_count: provider_row.0,
        account_count: account_row.0,
        active_gateway_key_count: key_count,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ActivityEvent {
    pub id: i32,
    pub workspace_id: i32,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub request_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ActivityInput {
    pub workspace_id: i32,
    pub actor_user_identity_id: Option<i32>,
    pub action: String,
    pub resource_type: String,
    pub resource_id: Option<String>,
    pub request_id: Option<String>,
    pub metadata: Value,
}

pub async fn record_activity(pool: &PgPool, input: &ActivityInput) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO ai_hub_activity_events \
         (workspace_id, actor_user_identity_id, action, resource_type, resource_id, request_id, metadata_json, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())",
    )
    .bind(input.workspace_id)
    .bind(input.actor_user_identity_id)
    .bind(&input.action)
    .bind(&input.resource_type)
    .bind(&input.resource_id)
    .bind(&input.request_id)
    .bind(Json(&input.metadata))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn record_activity_best_effort(pool: &PgPool, input: &ActivityInput) {
    if let Err(err) = record_activity(pool, input).await {
        tracing::warn!(
            action = %input.action,
            workspace_id = input.workspace_id,
            "ai_hub: failed to record activity event: {err}"
        );
    }
}

pub async fn list_activity(
    pool: &PgPool,
    workspace_id: i32,
    limit: i64,
    offset: i64,
) -> Result<Vec<ActivityEvent>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, action, resource_type, resource_id, request_id, created_at \
         FROM ai_hub_activity_events WHERE workspace_id = $1 ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3",
    )
    .bind(workspace_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| ActivityEvent {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            action: row.get("action"),
            resource_type: row.get("resource_type"),
            resource_id: row.get("resource_id"),
            request_id: row.get("request_id"),
            created_at: row.get("created_at"),
        })
        .collect())
}

/// Return the set of `ai_hub_provider_accounts.id` for a given provider that
/// are currently considered exhausted via `ai_hub_user_quotas`:
///   - status = 'EXHAUSTED', OR
///   - quota_remaining = 0, OR
///   - cooldown_until > NOW()
///
/// The gateway uses this to skip accounts that are known-exhausted without
/// waiting for a 429 round-trip.
pub async fn list_exhausted_quota_accounts(
    pool: &PgPool,
    provider_id: i32,
) -> Result<Vec<i32>, sqlx::Error> {
    // Join provider accounts against user_quotas on (platform_key, account_name).
    // platform_key in user_quotas matches the provider's `key` column.
    let rows: Vec<(i32,)> = sqlx::query_as(
        "SELECT pa.id
         FROM ai_hub_provider_accounts pa
         JOIN ai_hub_providers p ON p.id = pa.provider_id
         JOIN ai_hub_user_quotas uq
           ON uq.platform_key = p.key
          AND uq.account_name  = pa.name
         WHERE pa.provider_id = $1
           AND pa.enabled = TRUE
           AND (
                 uq.status = 'EXHAUSTED'
              OR uq.quota_remaining = 0
              OR (uq.cooldown_until IS NOT NULL AND uq.cooldown_until > NOW())
           )",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Usage analytics: per-day / per-provider / per-model aggregation over `days` days.
#[derive(Debug, Clone, serde::Serialize)]
pub struct UsageAnalyticsRow {
    pub day: chrono::NaiveDate,
    pub provider_id: Option<i32>,
    pub model: String,
    pub request_count: i64,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cost: f64,
}

pub async fn usage_analytics(
    pool: &PgPool,
    workspace_id: i32,
    days: i64,
) -> Result<Vec<UsageAnalyticsRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT
             DATE_TRUNC('day', created_at)::date AS day,
             provider_id,
             model,
             COUNT(*)                                            AS request_count,
             COALESCE(SUM(input_tokens),  0)                    AS total_input_tokens,
             COALESCE(SUM(output_tokens), 0)                    AS total_output_tokens,
             COALESCE(SUM(estimated_cost), 0)::double precision AS total_cost
         FROM ai_hub_usage_events
         WHERE workspace_id = $1
           AND created_at >= NOW() - ($2::bigint * INTERVAL '1 day')
         GROUP BY 1, 2, 3
         ORDER BY 1 DESC, 4 DESC",
    )
    .bind(workspace_id)
    .bind(days)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .iter()
        .map(|r| UsageAnalyticsRow {
            day: r.get("day"),
            provider_id: r.get("provider_id"),
            model: r.get("model"),
            request_count: r.get("request_count"),
            total_input_tokens: r.get("total_input_tokens"),
            total_output_tokens: r.get("total_output_tokens"),
            total_cost: r.get("total_cost"),
        })
        .collect())
}
