//! Repository operations for user quotas and passive sync agents.

use crate::repo::decode_json_value;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{postgres::PgRow, types::Json, PgPool, Row};

#[derive(Debug, Clone, Serialize)]
pub struct UserQuotaRow {
    pub id: i32,
    pub platform_key: String,
    pub account_name: String,
    pub user_email: Option<String>,
    pub plan_tier: String,
    pub quota_remaining: Option<i32>,
    pub quota_limit: Option<i32>,
    pub quota_unit: String,
    pub reset_at: Option<DateTime<Utc>>,
    pub timezone: String,
    pub cooldown_until: Option<DateTime<Utc>>,
    pub status: String,
    pub source: String,
    pub sync_policy_note: String,
    pub note: String,
    pub telemetry_json: Option<Value>,
    pub quota_windows: Vec<Value>,
    pub agent_paired: bool,
    pub agent_last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl UserQuotaRow {
    fn from_row(row: &PgRow) -> Self {
        let telemetry = row
            .try_get::<Option<Json<Value>>, _>("telemetry_json")
            .ok()
            .flatten()
            .map(|j| j.0);
        let windows_raw = row
            .try_get::<Option<Json<Value>>, _>("quota_windows_json")
            .ok()
            .flatten()
            .map(|j| j.0);
        let quota_windows = match windows_raw {
            Some(Value::Array(arr)) => arr,
            _ => telemetry
                .as_ref()
                .and_then(|t| t.get("windows"))
                .and_then(|w| w.as_array())
                .cloned()
                .unwrap_or_default(),
        };
        let agent_id: Option<i32> = row.try_get("agent_id").ok().flatten();
        Self {
            id: row.get("id"),
            platform_key: row.get("platform_key"),
            account_name: row.get("account_name"),
            user_email: row.get("user_email"),
            plan_tier: row.get("plan_tier"),
            quota_remaining: row.get("quota_remaining"),
            quota_limit: row.get("quota_limit"),
            quota_unit: row.get("quota_unit"),
            reset_at: row.get("reset_at"),
            timezone: row.get("timezone"),
            cooldown_until: row.get("cooldown_until"),
            status: row.get("status"),
            source: row.get("source"),
            sync_policy_note: row.get("sync_policy_note"),
            note: row.get("note"),
            telemetry_json: telemetry,
            quota_windows,
            agent_paired: agent_id.is_some(),
            agent_last_seen_at: row.try_get("agent_last_seen_at").ok().flatten(),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}

const USER_QUOTA_SELECT: &str =
    "SELECT q.id, q.platform_key, q.account_name, q.user_email, q.plan_tier, \
    q.quota_remaining, q.quota_limit, q.quota_unit, q.reset_at, q.timezone, q.cooldown_until, \
    q.status, q.source, q.sync_policy_note, q.note, q.telemetry_json, q.quota_windows_json, \
    q.created_at, q.updated_at, a.id AS agent_id, a.last_seen_at AS agent_last_seen_at \
    FROM ai_hub_user_quotas q \
    LEFT JOIN ai_hub_user_quota_agents a ON a.quota_id = q.id";

pub async fn list_user_quotas(
    pool: &PgPool,
    platform_key: Option<&str>,
) -> Result<Vec<UserQuotaRow>, sqlx::Error> {
    let rows = match platform_key.filter(|s| !s.trim().is_empty()) {
        Some(pk) => {
            let sql = format!(
                "{USER_QUOTA_SELECT} WHERE q.platform_key = $1 ORDER BY q.platform_key ASC, q.account_name ASC"
            );
            sqlx::query(&sql).bind(pk).fetch_all(pool).await?
        }
        None => {
            let sql =
                format!("{USER_QUOTA_SELECT} ORDER BY q.platform_key ASC, q.account_name ASC");
            sqlx::query(&sql).fetch_all(pool).await?
        }
    };
    Ok(rows.iter().map(UserQuotaRow::from_row).collect())
}

pub async fn get_user_quota(
    pool: &PgPool,
    quota_id: i32,
) -> Result<Option<UserQuotaRow>, sqlx::Error> {
    let sql = format!("{USER_QUOTA_SELECT} WHERE q.id = $1 LIMIT 1");
    let row = sqlx::query(&sql)
        .bind(quota_id)
        .fetch_optional(pool)
        .await?;
    Ok(row.as_ref().map(UserQuotaRow::from_row))
}

pub struct UserQuotaWriteInput<'a> {
    pub platform_key: &'a str,
    pub account_name: &'a str,
    pub user_email: Option<&'a str>,
    pub plan_tier: &'a str,
    pub quota_remaining: Option<i32>,
    pub quota_limit: Option<i32>,
    pub quota_unit: &'a str,
    pub reset_at: Option<DateTime<Utc>>,
    pub timezone: &'a str,
    pub status: &'a str,
    pub note: &'a str,
    pub quota_windows_json: Option<Value>,
}

pub async fn create_user_quota(
    pool: &PgPool,
    input: &UserQuotaWriteInput<'_>,
) -> Result<UserQuotaRow, sqlx::Error> {
    let windows_bind = input.quota_windows_json.as_ref().map(Json);
    let row: (i32,) = sqlx::query_as(
        "INSERT INTO ai_hub_user_quotas \
         (platform_key, account_name, user_email, plan_tier, quota_remaining, quota_limit, quota_unit, \
          reset_at, timezone, status, source, note, quota_windows_json, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'MANUAL', $11, $12, NOW(), NOW()) \
         RETURNING id",
    )
    .bind(input.platform_key)
    .bind(input.account_name)
    .bind(input.user_email)
    .bind(input.plan_tier)
    .bind(input.quota_remaining)
    .bind(input.quota_limit)
    .bind(input.quota_unit)
    .bind(input.reset_at)
    .bind(input.timezone)
    .bind(input.status)
    .bind(input.note)
    .bind(windows_bind)
    .fetch_one(pool)
    .await?;
    get_user_quota(pool, row.0)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn update_user_quota(
    pool: &PgPool,
    quota_id: i32,
    input: &UserQuotaWriteInput<'_>,
) -> Result<Option<UserQuotaRow>, sqlx::Error> {
    let windows_bind = input.quota_windows_json.as_ref().map(Json);
    let res = sqlx::query(
        "UPDATE ai_hub_user_quotas SET \
         platform_key = $2, account_name = $3, user_email = $4, plan_tier = $5, \
         quota_remaining = $6, quota_limit = $7, quota_unit = $8, reset_at = $9, \
         timezone = $10, status = $11, note = $12, source = 'MANUAL', \
         telemetry_json = NULL, quota_windows_json = $13, updated_at = NOW() \
         WHERE id = $1",
    )
    .bind(quota_id)
    .bind(input.platform_key)
    .bind(input.account_name)
    .bind(input.user_email)
    .bind(input.plan_tier)
    .bind(input.quota_remaining)
    .bind(input.quota_limit)
    .bind(input.quota_unit)
    .bind(input.reset_at)
    .bind(input.timezone)
    .bind(input.status)
    .bind(input.note)
    .bind(windows_bind)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_user_quota(pool, quota_id).await
}

pub async fn delete_user_quota(pool: &PgPool, quota_id: i32) -> Result<bool, sqlx::Error> {
    let _ = sqlx::query("DELETE FROM ai_hub_user_quota_agents WHERE quota_id = $1")
        .bind(quota_id)
        .execute(pool)
        .await;
    let res = sqlx::query("DELETE FROM ai_hub_user_quotas WHERE id = $1")
        .bind(quota_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub fn default_reset_step_days(platform_key: &str, plan_tier: &str) -> i64 {
    let key = platform_key.trim().to_ascii_lowercase();
    let tier = plan_tier.trim().to_ascii_lowercase();
    let is_pro = ["pro", "ultra", "plus", "paid", "team"]
        .iter()
        .any(|tag| tier.contains(tag));
    if key == "antigravity" || is_pro {
        7
    } else if matches!(key.as_str(), "codex" | "cursor" | "copilot") {
        30
    } else {
        7
    }
}

pub async fn rollover_user_quota_resets(
    pool: &PgPool,
) -> Result<(usize, DateTime<Utc>), sqlx::Error> {
    let now = Utc::now();
    let rows = sqlx::query(
        "SELECT id, platform_key, plan_tier, reset_at, quota_windows_json FROM ai_hub_user_quotas",
    )
    .fetch_all(pool)
    .await?;
    let mut updated = 0usize;

    for row in rows {
        let id: i32 = row.get("id");
        let platform_key: String = row.get("platform_key");
        let plan_tier: String = row.get("plan_tier");
        let reset_at: Option<DateTime<Utc>> = row.get("reset_at");
        let step_days = default_reset_step_days(&platform_key, &plan_tier);

        let next_reset = match reset_at {
            None => now + Duration::days(step_days),
            Some(dt) if dt < now => {
                let mut next = dt;
                while next < now {
                    next += Duration::days(step_days);
                }
                next
            }
            Some(_) => continue,
        };

        let mut windows_val = decode_json_value(&row, "quota_windows_json", Value::Null);
        if let Value::Array(ref mut items) = windows_val {
            let iso = next_reset.to_rfc3339();
            for item in items.iter_mut() {
                if let Value::Object(map) = item {
                    map.insert("resets_at".to_string(), Value::String(iso.clone()));
                }
            }
        }
        let windows_bind = if windows_val.is_null() {
            None
        } else {
            Some(Json(windows_val))
        };

        sqlx::query(
            "UPDATE ai_hub_user_quotas SET reset_at = $2, quota_windows_json = $3, updated_at = NOW() WHERE id = $1",
        )
        .bind(id)
        .bind(next_reset)
        .bind(windows_bind)
        .execute(pool)
        .await?;
        updated += 1;
    }
    Ok((updated, now))
}

pub async fn passive_sync_user_quota(
    pool: &PgPool,
    platform_key: &str,
    account_name: &str,
    quota_remaining: Option<i32>,
    quota_unit: &str,
    reset_at: Option<DateTime<Utc>>,
    status: &str,
) -> Result<UserQuotaRow, sqlx::Error> {
    let row: (i32,) = sqlx::query_as(
        "INSERT INTO ai_hub_user_quotas \
         (platform_key, account_name, quota_remaining, quota_unit, reset_at, status, source, note, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, 'PASSIVE_SYNC', 'Auto-synced from passive rate-limit headers (policy-compliant).', NOW(), NOW()) \
         ON CONFLICT (platform_key, account_name) DO UPDATE SET \
         quota_remaining = COALESCE(EXCLUDED.quota_remaining, ai_hub_user_quotas.quota_remaining), \
         quota_unit = CASE WHEN EXCLUDED.quota_remaining IS NOT NULL THEN EXCLUDED.quota_unit ELSE ai_hub_user_quotas.quota_unit END, \
         reset_at = COALESCE(EXCLUDED.reset_at, ai_hub_user_quotas.reset_at), \
         status = EXCLUDED.status, \
         source = 'PASSIVE_SYNC', \
         telemetry_json = NULL, \
         quota_windows_json = NULL, \
         updated_at = NOW() \
         RETURNING id",
    )
    .bind(platform_key)
    .bind(account_name)
    .bind(quota_remaining)
    .bind(quota_unit)
    .bind(reset_at)
    .bind(status)
    .fetch_one(pool)
    .await?;
    get_user_quota(pool, row.0)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}
