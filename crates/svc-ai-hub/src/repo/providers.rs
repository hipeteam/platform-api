//! Repository operations for providers, model catalogs, and routing policies.

use crate::repo::decode_json_value;
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

#[derive(Debug, Clone)]
pub struct Provider {
    pub id: i32,
    pub key: String,
    pub display_name: String,
    pub enabled: bool,
    pub capabilities: Value,
}

impl Provider {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            key: row.get("key"),
            display_name: row.get("display_name"),
            enabled: row.get("enabled"),
            capabilities: decode_json_value(
                row,
                "capabilities_json",
                Value::Object(Default::default()),
            ),
        }
    }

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
pub struct RoutingPolicy {
    pub mode: String,
    pub allow_fallback: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoutingPolicyRow {
    pub id: i32,
    pub workspace_id: i32,
    pub provider_id: i32,
    pub mode: String,
    pub allow_fallback: bool,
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
    fn from_row(row: &PgRow) -> Self {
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

pub async fn list_enabled_providers(pool: &PgPool) -> Result<Vec<Provider>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, key, display_name, enabled, capabilities_json FROM ai_hub_providers WHERE enabled = TRUE ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(Provider::from_row).collect())
}

pub async fn list_all_providers(pool: &PgPool) -> Result<Vec<Provider>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, key, display_name, enabled, capabilities_json FROM ai_hub_providers ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(Provider::from_row).collect())
}

pub async fn get_provider(
    pool: &PgPool,
    provider_id: i32,
) -> Result<Option<Provider>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, key, display_name, enabled, capabilities_json FROM ai_hub_providers WHERE id = $1 LIMIT 1",
    )
    .bind(provider_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(Provider::from_row))
}

pub async fn provider_exists(pool: &PgPool, provider_id: i32) -> Result<bool, sqlx::Error> {
    let row: (bool,) =
        sqlx::query_as("SELECT EXISTS(SELECT 1 FROM ai_hub_providers WHERE id = $1)")
            .bind(provider_id)
            .fetch_one(pool)
            .await?;
    Ok(row.0)
}

pub async fn create_provider(
    pool: &PgPool,
    key: &str,
    display_name: &str,
    enabled: bool,
    capabilities_json: &Value,
) -> Result<Provider, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_providers (key, display_name, enabled, capabilities_json, created_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         RETURNING id, key, display_name, enabled, capabilities_json",
    )
    .bind(key)
    .bind(display_name)
    .bind(enabled)
    .bind(Json(capabilities_json))
    .fetch_one(pool)
    .await?;
    Ok(Provider::from_row(&row))
}

pub async fn update_provider(
    pool: &PgPool,
    provider_id: i32,
    display_name: Option<&str>,
    enabled: Option<bool>,
    capabilities_json: Option<&Value>,
) -> Result<Option<Provider>, sqlx::Error> {
    let row = sqlx::query(
        "UPDATE ai_hub_providers \
         SET display_name = COALESCE($2, display_name), \
             enabled = COALESCE($3, enabled), \
             capabilities_json = COALESCE($4, capabilities_json) \
         WHERE id = $1 \
         RETURNING id, key, display_name, enabled, capabilities_json",
    )
    .bind(provider_id)
    .bind(display_name)
    .bind(enabled)
    .bind(capabilities_json.map(Json))
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(Provider::from_row))
}

pub async fn delete_provider(pool: &PgPool, provider_id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM ai_hub_providers WHERE id = $1")
        .bind(provider_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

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

pub async fn catalog_models_by_provider(
    pool: &PgPool,
) -> Result<std::collections::HashMap<i32, Vec<String>>, sqlx::Error> {
    let rows: Vec<(i32, String, Option<String>)> = sqlx::query_as(
        "SELECT provider_id, model_key, alias FROM ai_hub_provider_models WHERE enabled = TRUE",
    )
    .fetch_all(pool)
    .await?;
    let mut map: std::collections::HashMap<i32, Vec<String>> = std::collections::HashMap::new();
    for (provider_id, model_key, alias) in rows {
        let entry = map.entry(provider_id).or_default();
        entry.push(model_key);
        if let Some(a) = alias.filter(|s| !s.is_empty()) {
            if !entry.contains(&a) {
                entry.push(a);
            }
        }
    }
    Ok(map)
}

pub async fn get_model_pricing(
    pool: &PgPool,
    provider_id: i32,
    model_key: &str,
) -> Option<(Option<f64>, Option<f64>)> {
    let row = sqlx::query(
        "SELECT input_price_per_1m::double precision AS in_p, output_price_per_1m::double precision AS out_p \
         FROM ai_hub_provider_models \
         WHERE provider_id = $1 AND (model_key = $2 OR alias = $2) AND enabled = TRUE LIMIT 1",
    )
    .bind(provider_id)
    .bind(model_key)
    .fetch_optional(pool)
    .await
    .ok()??;
    Some((row.get("in_p"), row.get("out_p")))
}

/// Retrieve only the `context_window` for a model (tokens). Returns `None` if
/// the model is not catalogued or no context window is recorded.
pub async fn get_model_context_window(
    pool: &PgPool,
    provider_id: i32,
    model_key: &str,
) -> Option<i32> {
    let row = sqlx::query(
        "SELECT context_window FROM ai_hub_provider_models \
         WHERE provider_id = $1 AND (model_key = $2 OR alias = $2) AND enabled = TRUE LIMIT 1",
    )
    .bind(provider_id)
    .bind(model_key)
    .fetch_optional(pool)
    .await
    .ok()??;
    row.get("context_window")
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
    Ok(row.map(|r| RoutingPolicy {
        mode: r.get("mode"),
        allow_fallback: r.get("allow_fallback"),
    }))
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
    Ok(rows
        .iter()
        .map(|row| RoutingPolicyRow {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            provider_id: row.get("provider_id"),
            mode: row.get("mode"),
            allow_fallback: row.get("allow_fallback"),
        })
        .collect())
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
    Ok(RoutingPolicyRow {
        id: row.get("id"),
        workspace_id: row.get("workspace_id"),
        provider_id: row.get("provider_id"),
        mode: row.get("mode"),
        allow_fallback: row.get("allow_fallback"),
    })
}
