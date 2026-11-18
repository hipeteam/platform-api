//! Repository operations for Smart Fallback Combos (`ai_hub_combos`).

use crate::repo::decode_string_array;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

#[derive(Debug, Clone, Serialize)]
pub struct ComboRow {
    pub id: i32,
    pub workspace_id: i32,
    pub name: String,
    pub description: String,
    pub targets: Vec<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl ComboRow {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            name: row.get("name"),
            description: row.get("description"),
            targets: decode_string_array(row, "targets_json"),
            enabled: row.get("enabled"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}

pub async fn list_combos(pool: &PgPool, workspace_id: i32) -> Result<Vec<ComboRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, name, description, targets_json, enabled, created_at, updated_at \
         FROM ai_hub_combos WHERE workspace_id = $1 ORDER BY id ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(ComboRow::from_row).collect())
}

pub async fn find_enabled_combo(
    pool: &PgPool,
    workspace_id: i32,
    name: &str,
) -> Result<Option<ComboRow>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, workspace_id, name, description, targets_json, enabled, created_at, updated_at \
         FROM ai_hub_combos WHERE workspace_id = $1 AND name = $2 AND enabled = TRUE LIMIT 1",
    )
    .bind(workspace_id)
    .bind(name)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(ComboRow::from_row))
}

pub async fn get_combo_workspace(pool: &PgPool, combo_id: i32) -> Result<Option<i32>, sqlx::Error> {
    let row: Option<(i32,)> =
        sqlx::query_as("SELECT workspace_id FROM ai_hub_combos WHERE id = $1 LIMIT 1")
            .bind(combo_id)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(|(ws,)| ws))
}

pub async fn create_combo(
    pool: &PgPool,
    workspace_id: i32,
    name: &str,
    description: &str,
    targets: &[String],
    enabled: bool,
) -> Result<ComboRow, sqlx::Error> {
    let targets_val = serde_json::to_value(targets).unwrap_or_else(|_| Value::Array(Vec::new()));
    let row = sqlx::query(
        "INSERT INTO ai_hub_combos (workspace_id, name, description, targets_json, enabled, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, NOW(), NOW()) \
         RETURNING id, workspace_id, name, description, targets_json, enabled, created_at, updated_at",
    )
    .bind(workspace_id)
    .bind(name)
    .bind(description)
    .bind(Json(targets_val))
    .bind(enabled)
    .fetch_one(pool)
    .await?;
    Ok(ComboRow::from_row(&row))
}

pub async fn update_combo(
    pool: &PgPool,
    combo_id: i32,
    name: Option<&str>,
    description: Option<&str>,
    targets: Option<&[String]>,
    enabled: Option<bool>,
) -> Result<Option<ComboRow>, sqlx::Error> {
    let targets_val = targets
        .map(|list| Json(serde_json::to_value(list).unwrap_or_else(|_| Value::Array(Vec::new()))));
    let row = sqlx::query(
        "UPDATE ai_hub_combos \
         SET name = COALESCE($2, name), \
             description = COALESCE($3, description), \
             targets_json = COALESCE($4, targets_json), \
             enabled = COALESCE($5, enabled), \
             updated_at = NOW() \
         WHERE id = $1 \
         RETURNING id, workspace_id, name, description, targets_json, enabled, created_at, updated_at",
    )
    .bind(combo_id)
    .bind(name)
    .bind(description)
    .bind(targets_val)
    .bind(enabled)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(ComboRow::from_row))
}

pub async fn delete_combo(pool: &PgPool, combo_id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM ai_hub_combos WHERE id = $1")
        .bind(combo_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}
