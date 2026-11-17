//! sqlx repository for Love Lab experiences.

use chrono::NaiveDateTime;
use serde_json::Value;
use sqlx::PgPool;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ExperienceRow {
    pub id: String,
    pub owner_id: Option<String>,
    #[sqlx(rename = "type")]
    pub type_: String,
    pub title: String,
    pub slug: String,
    pub recipient_name: String,
    pub status: String,
    pub theme_config: Value,
    pub content_config: Value,
    pub recipient_passcode_hash: Option<String>,
    pub view_count: i32,
    pub accepted_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// Fields accepted when creating a new experience.
pub struct NewExperience<'a> {
    pub id: &'a str,
    pub owner_id: Option<&'a str>,
    pub type_: &'a str,
    pub title: &'a str,
    pub slug: &'a str,
    pub recipient_name: &'a str,
    pub theme_config: &'a Value,
    pub content_config: &'a Value,
}

/// Partial update payload (None = leave unchanged).
#[derive(Default)]
pub struct ExperiencePatch {
    pub title: Option<String>,
    pub recipient_name: Option<String>,
    pub theme_config: Option<Value>,
    pub content_config: Option<Value>,
    pub status: Option<String>,
}

pub async fn list(pool: &PgPool, limit: i64) -> Result<Vec<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "SELECT * FROM love_experiences ORDER BY created_at DESC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &PgPool,
    input: &NewExperience<'_>,
) -> Result<ExperienceRow, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "INSERT INTO love_experiences \
         (id, owner_id, \"type\", title, slug, recipient_name, status, theme_config, content_config, \
          recipient_passcode_hash, view_count, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,'draft',$7,$8,NULL,0,NOW(),NOW()) RETURNING *",
    )
    .bind(input.id)
    .bind(input.owner_id)
    .bind(input.type_)
    .bind(input.title)
    .bind(input.slug)
    .bind(input.recipient_name)
    .bind(input.theme_config)
    .bind(input.content_config)
    .fetch_one(pool)
    .await
}

pub async fn update(
    pool: &PgPool,
    id: &str,
    patch: &ExperiencePatch,
) -> Result<Option<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "UPDATE love_experiences SET \
         title = COALESCE($2, title), \
         recipient_name = COALESCE($3, recipient_name), \
         theme_config = COALESCE($4, theme_config), \
         content_config = COALESCE($5, content_config), \
         status = COALESCE($6, status), \
         updated_at = NOW() \
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(&patch.title)
    .bind(&patch.recipient_name)
    .bind(&patch.theme_config)
    .bind(&patch.content_config)
    .bind(&patch.status)
    .fetch_optional(pool)
    .await
}

pub async fn get_by_slug(pool: &PgPool, slug: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>("SELECT * FROM love_experiences WHERE slug = $1")
        .bind(slug)
        .fetch_optional(pool)
        .await
}

/// Increment the view counter and return the refreshed row.
pub async fn increment_views(
    pool: &PgPool,
    id: &str,
) -> Result<Option<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "UPDATE love_experiences SET view_count = view_count + 1 WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Record recipient acceptance (idempotent) and return the refreshed row.
pub async fn accept(pool: &PgPool, slug: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "UPDATE love_experiences SET accepted_at = COALESCE(accepted_at, NOW()) \
         WHERE slug = $1 RETURNING *",
    )
    .bind(slug)
    .fetch_optional(pool)
    .await
}
