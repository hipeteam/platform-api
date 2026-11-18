//! Repository operations for platform-level quota reset schedules.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{postgres::PgRow, PgPool, Row};

#[derive(Debug, Clone, Serialize)]
pub struct PlatformQuotaResetRow {
    pub id: i32,
    pub platform_key: String,
    pub platform_name: String,
    pub reset_at: Option<DateTime<Utc>>,
    pub timezone: String,
    pub note: String,
    pub source: String,
    pub updated_at: DateTime<Utc>,
}

impl PlatformQuotaResetRow {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            platform_key: row.get("platform_key"),
            platform_name: row.get("platform_name"),
            reset_at: row.get("reset_at"),
            timezone: row.get("timezone"),
            note: row.get("note"),
            source: row.get("source"),
            updated_at: row.get("updated_at"),
        }
    }
}

pub async fn list_platform_quota_resets(
    pool: &PgPool,
) -> Result<Vec<PlatformQuotaResetRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, platform_key, platform_name, reset_at, timezone, note, source, updated_at \
         FROM ai_hub_platform_quota_resets ORDER BY platform_name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(PlatformQuotaResetRow::from_row).collect())
}

pub async fn create_platform_quota_reset(
    pool: &PgPool,
    platform_key: &str,
    platform_name: &str,
    reset_at: Option<DateTime<Utc>>,
    timezone: &str,
    note: &str,
) -> Result<PlatformQuotaResetRow, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_platform_quota_resets \
         (platform_key, platform_name, reset_at, timezone, note, source, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'MANUAL', NOW()) \
         RETURNING id, platform_key, platform_name, reset_at, timezone, note, source, updated_at",
    )
    .bind(platform_key)
    .bind(platform_name)
    .bind(reset_at)
    .bind(timezone)
    .bind(note)
    .fetch_one(pool)
    .await?;
    Ok(PlatformQuotaResetRow::from_row(&row))
}

pub async fn upsert_platform_quota_reset(
    pool: &PgPool,
    platform_key: &str,
    platform_name: &str,
    reset_at: Option<DateTime<Utc>>,
    timezone: &str,
    note: &str,
) -> Result<PlatformQuotaResetRow, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_platform_quota_resets \
         (platform_key, platform_name, reset_at, timezone, note, source, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'MANUAL', NOW()) \
         ON CONFLICT (platform_key) DO UPDATE SET \
         platform_name = EXCLUDED.platform_name, \
         reset_at = EXCLUDED.reset_at, \
         timezone = EXCLUDED.timezone, \
         note = EXCLUDED.note, \
         source = 'MANUAL', \
         updated_at = NOW() \
         RETURNING id, platform_key, platform_name, reset_at, timezone, note, source, updated_at",
    )
    .bind(platform_key)
    .bind(platform_name)
    .bind(reset_at)
    .bind(timezone)
    .bind(note)
    .fetch_one(pool)
    .await?;
    Ok(PlatformQuotaResetRow::from_row(&row))
}

pub async fn delete_platform_quota_reset(
    pool: &PgPool,
    key_or_id: &str,
) -> Result<bool, sqlx::Error> {
    let res = if let Ok(id) = key_or_id.parse::<i32>() {
        sqlx::query("DELETE FROM ai_hub_platform_quota_resets WHERE id = $1 OR platform_key = $2")
            .bind(id)
            .bind(key_or_id)
            .execute(pool)
            .await?
    } else {
        sqlx::query("DELETE FROM ai_hub_platform_quota_resets WHERE platform_key = $1")
            .bind(key_or_id)
            .execute(pool)
            .await?
    };
    Ok(res.rows_affected() > 0)
}
