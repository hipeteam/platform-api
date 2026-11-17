//! Typed sqlx repository for the AI Hub tables.
//!
//! Table/column names mirror the Python/Alembic schema so both backends can run
//! against the same database during the Strangler-Fig transition.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgPool, Row};

#[derive(Debug, Clone)]
pub struct Provider {
    pub id: i32,
    pub key: String,
    pub display_name: String,
    pub enabled: bool,
    pub capabilities: Value,
}

impl Provider {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            key: row.get("key"),
            display_name: row.get("display_name"),
            enabled: row.get("enabled"),
            capabilities: row.get("capabilities_json"),
        }
    }

    /// Model ids advertised by this provider (from `capabilities_json.models`).
    pub fn advertised_models(&self) -> Vec<String> {
        self.capabilities
            .get("models")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn base_url(&self) -> Option<String> {
        self.capabilities
            .get("base_url")
            .and_then(|v| v.as_str())
            .map(str::to_string)
    }
}

#[derive(Debug, Clone)]
pub struct ProviderAccount {
    pub id: i32,
    pub workspace_id: i32,
    pub provider_id: i32,
    pub name: String,
    pub state: String,
    pub enabled: bool,
}

impl ProviderAccount {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            provider_id: row.get("provider_id"),
            name: row.get("name"),
            state: row.get("state"),
            enabled: row.get("enabled"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CredentialReference {
    pub account_id: i32,
    pub secret_ref: String,
    pub status: String,
}

impl CredentialReference {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            account_id: row.get("account_id"),
            secret_ref: row.get("secret_ref"),
            status: row.get("status"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RoutingPolicy {
    pub mode: String,
    pub allow_fallback: bool,
}

impl RoutingPolicy {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            mode: row.get("mode"),
            allow_fallback: row.get("allow_fallback"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GatewayApiKey {
    pub workspace_id: i32,
    pub scopes: Vec<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl GatewayApiKey {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        let scopes: Value = row.get("scopes_json");
        Self {
            workspace_id: row.get("workspace_id"),
            scopes: scopes
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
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

pub async fn list_enabled_providers(pool: &PgPool) -> Result<Vec<Provider>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, key, display_name, enabled, capabilities_json FROM ai_hub_providers WHERE enabled = TRUE ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(Provider::from_row).collect())
}

pub async fn list_accounts(
    pool: &PgPool,
    provider_id: i32,
    workspace_id: i32,
) -> Result<Vec<ProviderAccount>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, provider_id, name, state, enabled FROM ai_hub_provider_accounts \
         WHERE provider_id = $1 AND workspace_id = $2 AND enabled = TRUE ORDER BY id ASC",
    )
    .bind(provider_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(ProviderAccount::from_row).collect())
}

pub async fn get_credential(
    pool: &PgPool,
    account_id: i32,
) -> Result<Option<CredentialReference>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT account_id, secret_ref, status FROM ai_hub_credential_references WHERE account_id = $1 LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(CredentialReference::from_row))
}

pub async fn get_routing_policy(
    pool: &PgPool,
    workspace_id: i32,
    provider_id: i32,
) -> Result<Option<RoutingPolicy>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT mode, allow_fallback FROM ai_hub_routing_policies WHERE workspace_id = $1 AND provider_id = $2 LIMIT 1",
    )
    .bind(workspace_id)
    .bind(provider_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(RoutingPolicy::from_row))
}

pub async fn find_gateway_key(
    pool: &PgPool,
    key_hash: &str,
) -> Result<Option<GatewayApiKey>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT workspace_id, scopes_json, expires_at, revoked_at FROM ai_hub_gateway_api_keys WHERE key_hash = $1 LIMIT 1",
    )
    .bind(key_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(GatewayApiKey::from_row))
}

/// Enabled model keys from the per-provider catalog (`ai_hub_provider_models`).
pub async fn enabled_model_keys(
    pool: &PgPool,
    provider_id: i32,
) -> Result<Vec<String>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT model_key FROM ai_hub_provider_models WHERE provider_id = $1 AND enabled = TRUE ORDER BY model_key ASC",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|(k,)| k).collect())
}

/// Enabled catalog model keys grouped by provider id.
pub async fn catalog_models_by_provider(
    pool: &PgPool,
) -> Result<std::collections::HashMap<i32, Vec<String>>, sqlx::Error> {
    let rows: Vec<(i32, String)> = sqlx::query_as(
        "SELECT provider_id, model_key FROM ai_hub_provider_models WHERE enabled = TRUE",
    )
    .fetch_all(pool)
    .await?;
    let mut map: std::collections::HashMap<i32, Vec<String>> = std::collections::HashMap::new();
    for (provider_id, model_key) in rows {
        map.entry(provider_id).or_default().push(model_key);
    }
    Ok(map)
}

/// Per-account request counts for least-used routing.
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

/// Count usage events for a workspace created at/after `since` (DB-backed quota).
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

/// All providers (admin view), including disabled ones.
pub async fn list_all_providers(pool: &PgPool) -> Result<Vec<Provider>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, key, display_name, enabled, capabilities_json FROM ai_hub_providers ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(Provider::from_row).collect())
}

pub async fn provider_exists(pool: &PgPool, provider_id: i32) -> Result<bool, sqlx::Error> {
    let row: (bool,) =
        sqlx::query_as("SELECT EXISTS(SELECT 1 FROM ai_hub_providers WHERE id = $1)")
            .bind(provider_id)
            .fetch_one(pool)
            .await?;
    Ok(row.0)
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderModel {
    pub id: i32,
    pub provider_id: i32,
    pub model_key: String,
    pub display_name: Option<String>,
    pub alias: Option<String>,
    pub enabled: bool,
    pub input_price_per_1m: Option<f64>,
    pub output_price_per_1m: Option<f64>,
    pub context_window: Option<i32>,
}

impl ProviderModel {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            provider_id: row.get("provider_id"),
            model_key: row.get("model_key"),
            display_name: row.get("display_name"),
            alias: row.get("alias"),
            enabled: row.get("enabled"),
            input_price_per_1m: row.get("input_price_per_1m"),
            output_price_per_1m: row.get("output_price_per_1m"),
            context_window: row.get("context_window"),
        }
    }
}

pub async fn list_provider_models(
    pool: &PgPool,
    provider_id: i32,
) -> Result<Vec<ProviderModel>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, provider_id, model_key, display_name, alias, enabled, \
         input_price_per_1m::double precision AS input_price_per_1m, \
         output_price_per_1m::double precision AS output_price_per_1m, context_window \
         FROM ai_hub_provider_models WHERE provider_id = $1 ORDER BY model_key ASC",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(ProviderModel::from_row).collect())
}

/// Upsert a per-provider model catalog entry and return the persisted row.
#[allow(clippy::too_many_arguments)]
pub async fn upsert_provider_model(
    pool: &PgPool,
    provider_id: i32,
    model_key: &str,
    display_name: Option<&str>,
    alias: Option<&str>,
    enabled: bool,
    input_price_per_1m: Option<f64>,
    output_price_per_1m: Option<f64>,
    context_window: Option<i32>,
) -> Result<ProviderModel, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_provider_models \
         (provider_id, model_key, display_name, alias, enabled, input_price_per_1m, output_price_per_1m, context_window, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW()) \
         ON CONFLICT (provider_id, model_key) DO UPDATE SET \
         display_name = EXCLUDED.display_name, alias = EXCLUDED.alias, enabled = EXCLUDED.enabled, \
         input_price_per_1m = EXCLUDED.input_price_per_1m, output_price_per_1m = EXCLUDED.output_price_per_1m, \
         context_window = EXCLUDED.context_window, updated_at = NOW() \
         RETURNING id, provider_id, model_key, display_name, alias, enabled, \
         input_price_per_1m::double precision AS input_price_per_1m, \
         output_price_per_1m::double precision AS output_price_per_1m, context_window",
    )
    .bind(provider_id)
    .bind(model_key)
    .bind(display_name)
    .bind(alias)
    .bind(enabled)
    .bind(input_price_per_1m)
    .bind(output_price_per_1m)
    .bind(context_window)
    .fetch_one(pool)
    .await?;
    Ok(ProviderModel::from_row(&row))
}

/// Delete a catalog entry; returns `false` when it did not exist.
pub async fn delete_provider_model(
    pool: &PgPool,
    provider_id: i32,
    model_key: &str,
) -> Result<bool, sqlx::Error> {
    let result =
        sqlx::query("DELETE FROM ai_hub_provider_models WHERE provider_id = $1 AND model_key = $2")
            .bind(provider_id)
            .bind(model_key)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn list_accounts_by_workspace(
    pool: &PgPool,
    workspace_id: i32,
) -> Result<Vec<ProviderAccount>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, provider_id, name, state, enabled FROM ai_hub_provider_accounts \
         WHERE workspace_id = $1 ORDER BY id ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(ProviderAccount::from_row).collect())
}

/// Create a provider account plus its credential reference in one call.
pub async fn create_account_with_credential(
    pool: &PgPool,
    workspace_id: i32,
    provider_id: i32,
    name: &str,
    secret_ref: &str,
) -> Result<ProviderAccount, sqlx::Error> {
    let account = sqlx::query(
        "INSERT INTO ai_hub_provider_accounts (workspace_id, provider_id, name, state, enabled, created_at) \
         VALUES ($1, $2, $3, 'UNKNOWN', TRUE, NOW()) \
         RETURNING id, workspace_id, provider_id, name, state, enabled",
    )
    .bind(workspace_id)
    .bind(provider_id)
    .bind(name)
    .fetch_one(pool)
    .await?;
    let account = ProviderAccount::from_row(&account);
    sqlx::query(
        "INSERT INTO ai_hub_credential_references (account_id, secret_ref, status, created_at) \
         VALUES ($1, $2, 'UNKNOWN', NOW()) \
         ON CONFLICT (account_id) DO UPDATE SET secret_ref = EXCLUDED.secret_ref, status = 'UNKNOWN'",
    )
    .bind(account.id)
    .bind(secret_ref)
    .execute(pool)
    .await?;
    Ok(account)
}

/// Whether an account id has a credential reference configured.
pub async fn account_has_credential(pool: &PgPool, account_id: i32) -> Result<bool, sqlx::Error> {
    let row: (bool,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM ai_hub_credential_references WHERE account_id = $1)",
    )
    .bind(account_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

#[derive(Debug, Clone, Serialize)]
pub struct RoutingPolicyRow {
    pub id: i32,
    pub workspace_id: i32,
    pub provider_id: i32,
    pub mode: String,
    pub allow_fallback: bool,
}

impl RoutingPolicyRow {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            provider_id: row.get("provider_id"),
            mode: row.get("mode"),
            allow_fallback: row.get("allow_fallback"),
        }
    }
}

pub async fn list_routing_policies(
    pool: &PgPool,
    workspace_id: i32,
) -> Result<Vec<RoutingPolicyRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, provider_id, mode, allow_fallback FROM ai_hub_routing_policies \
         WHERE workspace_id = $1 ORDER BY id ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(RoutingPolicyRow::from_row).collect())
}

pub async fn upsert_routing_policy(
    pool: &PgPool,
    workspace_id: i32,
    provider_id: i32,
    mode: &str,
    allow_fallback: bool,
) -> Result<RoutingPolicyRow, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_routing_policies (workspace_id, provider_id, mode, allow_fallback, created_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (workspace_id, provider_id) DO UPDATE SET mode = EXCLUDED.mode, \
         allow_fallback = EXCLUDED.allow_fallback, updated_at = NOW() \
         RETURNING id, workspace_id, provider_id, mode, allow_fallback",
    )
    .bind(workspace_id)
    .bind(provider_id)
    .bind(mode)
    .bind(allow_fallback)
    .fetch_one(pool)
    .await?;
    Ok(RoutingPolicyRow::from_row(&row))
}

/// Create a gateway API key (only the hash is stored) and return its row id.
pub async fn create_gateway_key(
    pool: &PgPool,
    workspace_id: i32,
    name: &str,
    key_hash: &str,
    scopes: &[String],
    expires_at: Option<DateTime<Utc>>,
) -> Result<i64, sqlx::Error> {
    let scopes_json = serde_json::to_value(scopes).unwrap_or_else(|_| json_value_array());
    let row: (i32,) = sqlx::query_as(
        "INSERT INTO ai_hub_gateway_api_keys (workspace_id, name, key_hash, scopes_json, expires_at, created_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) RETURNING id",
    )
    .bind(workspace_id)
    .bind(name)
    .bind(key_hash)
    .bind(scopes_json)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;
    Ok(row.0 as i64)
}

fn json_value_array() -> Value {
    serde_json::Value::Array(Vec::new())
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

impl UsageEvent {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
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
        }
    }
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
    Ok(rows.iter().map(UsageEvent::from_row).collect())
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

impl ActivityEvent {
    fn from_row(row: &sqlx::postgres::PgRow) -> Self {
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            action: row.get("action"),
            resource_type: row.get("resource_type"),
            resource_id: row.get("resource_id"),
            request_id: row.get("request_id"),
            created_at: row.get("created_at"),
        }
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
    Ok(rows.iter().map(ActivityEvent::from_row).collect())
}

/// Whether a sqlx error is a PostgreSQL unique-violation (SQLSTATE 23505).
pub fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(err, sqlx::Error::Database(db) if db.code().as_deref() == Some("23505"))
}
