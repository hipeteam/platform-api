//! Repository operations for platform users and game progress reset.

use crate::repo::{decode_json_value, decode_string_array};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize)]
pub struct AdminUserItem {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub role: String,
    pub permissions_json: Vec<String>,
    pub is_active: bool,
    pub starter_claimed: bool,
    pub pet_count: i64,
    pub source: &'static str,
    pub created_at: Option<String>,
    pub last_login_at: Option<String>,
}

struct UserRecord {
    id: String,
    username: String,
    email: String,
    display_name: String,
    role: String,
    permissions_json: Vec<String>,
    is_active: bool,
    starter_claimed: bool,
    created_at: DateTime<Utc>,
    last_login_at: Option<DateTime<Utc>>,
}

impl UserRecord {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            username: row.get("username"),
            email: row.get("email"),
            display_name: row.get("display_name"),
            role: row.get("role"),
            permissions_json: decode_string_array(row, "permissions_json"),
            is_active: row.get("is_active"),
            starter_claimed: row.get("starter_claimed"),
            created_at: row.get("created_at"),
            last_login_at: row.get("last_login_at"),
        }
    }

    fn into_item(self, pet_count: i64) -> AdminUserItem {
        let source = if self.role == "member" {
            "player"
        } else {
            "system"
        };
        AdminUserItem {
            id: self.id,
            username: self.username,
            email: Some(self.email),
            display_name: Some(self.display_name),
            role: self.role,
            permissions_json: self.permissions_json,
            is_active: self.is_active,
            starter_claimed: self.starter_claimed,
            pet_count,
            source,
            created_at: Some(self.created_at.to_rfc3339()),
            last_login_at: self.last_login_at.map(|dt| dt.to_rfc3339()),
        }
    }
}

async fn batch_pet_counts(pool: &PgPool, user_ids: &[String]) -> HashMap<String, i64> {
    let mut counts = HashMap::new();
    if user_ids.is_empty() {
        return counts;
    }
    if let Ok(rows) =
        sqlx::query("SELECT user_id, snapshot FROM anima_cloud_saves WHERE user_id = ANY($1)")
            .bind(user_ids)
            .fetch_all(pool)
            .await
    {
        for row in rows {
            let user_id: String = row.get("user_id");
            let snapshot = decode_json_value(&row, "snapshot", Value::Null);
            let len = snapshot
                .get("beasts")
                .and_then(|v| v.as_array())
                .map(|arr| arr.len() as i64)
                .unwrap_or(0);
            counts.insert(user_id, len);
        }
    }
    if let Ok(rows) = sqlx::query_as::<_, (String, i64)>(
        "SELECT guest_id, COUNT(*)::BIGINT FROM player_creatures WHERE guest_id = ANY($1) GROUP BY guest_id",
    )
    .bind(user_ids)
    .fetch_all(pool)
    .await
    {
        for (user_id, c) in rows {
            counts
                .entry(user_id)
                .and_modify(|existing| *existing = (*existing).max(c))
                .or_insert(c);
        }
    }
    counts
}

pub async fn list_users(
    pool: &PgPool,
    limit: i64,
    offset: i64,
) -> Result<Vec<AdminUserItem>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, username, email, display_name, role, permissions_json, is_active, \
         starter_claimed, created_at, last_login_at \
         FROM users ORDER BY created_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;
    let records: Vec<UserRecord> = rows.iter().map(UserRecord::from_row).collect();
    let ids: Vec<String> = records.iter().map(|r| r.id.clone()).collect();
    let counts = batch_pet_counts(pool, &ids).await;
    Ok(records
        .into_iter()
        .map(|r| {
            let pets = counts.get(&r.id).copied().unwrap_or(0);
            r.into_item(pets)
        })
        .collect())
}

pub async fn get_user_raw(
    pool: &PgPool,
    user_id: &str,
) -> Result<Option<(String, String, String, bool)>, sqlx::Error> {
    let row: Option<(String, String, String, bool)> =
        sqlx::query_as("SELECT id, username, role, is_active FROM users WHERE id = $1 LIMIT 1")
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    Ok(row)
}

pub async fn username_exists(pool: &PgPool, username: &str) -> Result<bool, sqlx::Error> {
    let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM users WHERE username = $1)")
        .bind(username)
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

pub async fn email_exists_other(
    pool: &PgPool,
    email: &str,
    exclude_id: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let row: (bool,) = match exclude_id {
        Some(id) => {
            sqlx::query_as("SELECT EXISTS(SELECT 1 FROM users WHERE email = $1 AND id <> $2)")
                .bind(email)
                .bind(id)
                .fetch_one(pool)
                .await?
        }
        None => {
            sqlx::query_as("SELECT EXISTS(SELECT 1 FROM users WHERE email = $1)")
                .bind(email)
                .fetch_one(pool)
                .await?
        }
    };
    Ok(row.0)
}

pub async fn count_other_active_admins(
    pool: &PgPool,
    exclude_user_id: &str,
) -> Result<i64, sqlx::Error> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM users \
         WHERE LOWER(role) IN ('admin', 'owner') AND is_active = TRUE AND id <> $1",
    )
    .bind(exclude_user_id)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

pub struct CreateUserInput<'a> {
    pub id: &'a str,
    pub username: &'a str,
    pub email: &'a str,
    pub display_name: &'a str,
    pub password_hash: &'a str,
    pub role: &'a str,
    pub permissions: &'a [String],
}

pub async fn create_user(
    pool: &PgPool,
    input: &CreateUserInput<'_>,
) -> Result<AdminUserItem, sqlx::Error> {
    let perms_val =
        serde_json::to_value(input.permissions).unwrap_or_else(|_| Value::Array(Vec::new()));
    let row = sqlx::query(
        "INSERT INTO users \
         (id, username, email, display_name, password_hash, role, permissions_json, is_active, starter_claimed, password_must_change, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, TRUE, FALSE, FALSE, NOW(), NOW()) \
         RETURNING id, username, email, display_name, role, permissions_json, is_active, starter_claimed, created_at, last_login_at",
    )
    .bind(input.id)
    .bind(input.username)
    .bind(input.email)
    .bind(input.display_name)
    .bind(input.password_hash)
    .bind(input.role)
    .bind(Json(perms_val))
    .fetch_one(pool)
    .await?;
    Ok(UserRecord::from_row(&row).into_item(0))
}

#[allow(clippy::too_many_arguments)]
pub async fn update_user(
    pool: &PgPool,
    user_id: &str,
    email: Option<&str>,
    display_name: Option<&str>,
    password_hash: Option<&str>,
    role: Option<&str>,
    permissions: Option<&[String]>,
    is_active: Option<bool>,
) -> Result<Option<AdminUserItem>, sqlx::Error> {
    let perms_json = permissions
        .map(|p| Json(serde_json::to_value(p).unwrap_or_else(|_| Value::Array(Vec::new()))));
    let row = sqlx::query(
        "UPDATE users SET \
         email = COALESCE($2, email), \
         display_name = COALESCE($3, display_name), \
         password_hash = COALESCE($4, password_hash), \
         role = COALESCE($5, role), \
         permissions_json = COALESCE($6, permissions_json), \
         is_active = COALESCE($7, is_active), \
         updated_at = NOW() \
         WHERE id = $1 \
         RETURNING id, username, email, display_name, role, permissions_json, is_active, starter_claimed, created_at, last_login_at",
    )
    .bind(user_id)
    .bind(email)
    .bind(display_name)
    .bind(password_hash)
    .bind(role)
    .bind(perms_json)
    .bind(is_active)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let counts = batch_pet_counts(pool, &[user_id.to_string()]).await;
    let pets = counts.get(user_id).copied().unwrap_or(0);
    Ok(Some(UserRecord::from_row(&row).into_item(pets)))
}

pub async fn revoke_user_sessions(pool: &PgPool, subject: &str) {
    let _ = sqlx::query(
        "UPDATE ai_hub_admin_sessions SET revoked = TRUE WHERE subject = $1 AND revoked = FALSE",
    )
    .bind(subject)
    .execute(pool)
    .await;
}

pub async fn delete_user(pool: &PgPool, user_id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let _ = sqlx::query("DELETE FROM anima_cloud_saves WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await;
    let _ = sqlx::query("DELETE FROM ai_hub_admin_sessions WHERE subject = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await;
    let res = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}

pub async fn reset_user_game(pool: &PgPool, user_id: &str) -> Result<Option<String>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let username: Option<(String,)> =
        sqlx::query_as("SELECT username FROM users WHERE id = $1 LIMIT 1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((username,)) = username else {
        return Ok(None);
    };
    sqlx::query("DELETE FROM anima_cloud_saves WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET starter_claimed = FALSE, updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(username))
}
