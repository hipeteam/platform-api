//! Repository operations for RBAC roles.

use crate::repo::decode_string_array;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

#[derive(Debug, Clone, Serialize)]
pub struct RoleRow {
    pub id: i32,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub permissions_json: Vec<String>,
    pub is_system: bool,
    pub created_at: DateTime<Utc>,
}

impl RoleRow {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            code: row.get("code"),
            name: row.get("name"),
            description: row.get("description"),
            permissions_json: decode_string_array(row, "permissions_json"),
            is_system: row.get("is_system"),
            created_at: row.get("created_at"),
        }
    }
}

pub async fn list_roles(pool: &PgPool) -> Result<Vec<RoleRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, code, name, description, permissions_json, is_system, created_at \
         FROM roles ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(RoleRow::from_row).collect())
}

pub async fn get_role(pool: &PgPool, id: i32) -> Result<Option<RoleRow>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, code, name, description, permissions_json, is_system, created_at \
         FROM roles WHERE id = $1 LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(RoleRow::from_row))
}

pub async fn role_code_exists(pool: &PgPool, code: &str) -> Result<bool, sqlx::Error> {
    if matches!(code, "admin" | "owner" | "developer" | "member") {
        return Ok(true);
    }
    let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM roles WHERE code = $1)")
        .bind(code)
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

pub async fn create_role(
    pool: &PgPool,
    code: &str,
    name: &str,
    description: Option<&str>,
    permissions: &[String],
    is_system: bool,
) -> Result<RoleRow, sqlx::Error> {
    let perms_val = serde_json::to_value(permissions).unwrap_or_else(|_| Value::Array(Vec::new()));
    let row = sqlx::query(
        "INSERT INTO roles (code, name, description, permissions_json, is_system, created_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) \
         RETURNING id, code, name, description, permissions_json, is_system, created_at",
    )
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(Json(perms_val))
    .bind(is_system)
    .fetch_one(pool)
    .await?;
    Ok(RoleRow::from_row(&row))
}

pub async fn update_role(
    pool: &PgPool,
    id: i32,
    code: Option<&str>,
    name: Option<&str>,
    description: Option<&str>,
    permissions: Option<&[String]>,
) -> Result<Option<RoleRow>, sqlx::Error> {
    let perms_json = permissions
        .map(|p| Json(serde_json::to_value(p).unwrap_or_else(|_| Value::Array(Vec::new()))));
    let row = sqlx::query(
        "UPDATE roles \
         SET code = COALESCE($2, code), \
             name = COALESCE($3, name), \
             description = COALESCE($4, description), \
             permissions_json = COALESCE($5, permissions_json) \
         WHERE id = $1 \
         RETURNING id, code, name, description, permissions_json, is_system, created_at",
    )
    .bind(id)
    .bind(code)
    .bind(name)
    .bind(description)
    .bind(perms_json)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(RoleRow::from_row))
}

pub async fn delete_role(pool: &PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM roles WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}
