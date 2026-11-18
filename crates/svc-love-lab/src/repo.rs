//! sqlx repository for Love Lab experiences.

use async_trait::async_trait;
use chrono::NaiveDateTime;
use core_db::{DbError, DbPool, User};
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
    pub recipient_passcode_hash: Option<&'a str>,
}

/// Owned payload for creating a new experience through [`LoveLabStore`].
#[derive(Debug, Clone)]
pub struct OwnedNewExperience {
    pub id: String,
    pub owner_id: Option<String>,
    pub type_: String,
    pub title: String,
    pub slug: String,
    pub recipient_name: String,
    pub theme_config: Value,
    pub content_config: Value,
    pub recipient_passcode_hash: Option<String>,
}

/// Partial update payload (None = leave unchanged).
///
/// For `recipient_passcode_hash`:
/// - `None` leaves the stored hash unchanged
/// - `Some(None)` clears the passcode (`NULL`)
/// - `Some(Some(hash))` replaces the stored hash
#[derive(Debug, Clone, Default)]
pub struct ExperiencePatch {
    pub title: Option<String>,
    pub recipient_name: Option<String>,
    pub theme_config: Option<Value>,
    pub content_config: Option<Value>,
    pub status: Option<String>,
    pub recipient_passcode_hash: Option<Option<String>>,
}

/// Repository abstraction over `DbPool` so HTTP handlers can be tested
/// end-to-end without requiring a live PostgreSQL instance.
#[async_trait]
pub trait LoveLabStore: Send + Sync {
    async fn find_user_by_identifier(&self, identifier: &str) -> Result<Option<User>, DbError>;
    async fn list_experiences(&self, limit: i64) -> Result<Vec<ExperienceRow>, sqlx::Error>;
    async fn get_experience_by_id(&self, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error>;
    async fn create_experience(
        &self,
        input: &OwnedNewExperience,
    ) -> Result<ExperienceRow, sqlx::Error>;
    async fn update_experience(
        &self,
        id: &str,
        patch: &ExperiencePatch,
    ) -> Result<Option<ExperienceRow>, sqlx::Error>;
    async fn delete_experience(&self, id: &str) -> Result<bool, sqlx::Error>;
    async fn get_experience_by_slug(
        &self,
        slug: &str,
    ) -> Result<Option<ExperienceRow>, sqlx::Error>;
    async fn increment_views(&self, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error>;
    async fn accept(&self, slug: &str) -> Result<Option<ExperienceRow>, sqlx::Error>;
}

#[async_trait]
impl LoveLabStore for DbPool {
    async fn find_user_by_identifier(&self, identifier: &str) -> Result<Option<User>, DbError> {
        DbPool::find_user_by_identifier(self, identifier).await
    }

    async fn list_experiences(&self, limit: i64) -> Result<Vec<ExperienceRow>, sqlx::Error> {
        list(self.pool(), limit).await
    }

    async fn get_experience_by_id(&self, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
        get_by_id(self.pool(), id).await
    }

    async fn create_experience(
        &self,
        input: &OwnedNewExperience,
    ) -> Result<ExperienceRow, sqlx::Error> {
        let borrowed = NewExperience {
            id: &input.id,
            owner_id: input.owner_id.as_deref(),
            type_: &input.type_,
            title: &input.title,
            slug: &input.slug,
            recipient_name: &input.recipient_name,
            theme_config: &input.theme_config,
            content_config: &input.content_config,
            recipient_passcode_hash: input.recipient_passcode_hash.as_deref(),
        };
        create(self.pool(), &borrowed).await
    }

    async fn update_experience(
        &self,
        id: &str,
        patch: &ExperiencePatch,
    ) -> Result<Option<ExperienceRow>, sqlx::Error> {
        update(self.pool(), id, patch).await
    }

    async fn delete_experience(&self, id: &str) -> Result<bool, sqlx::Error> {
        delete(self.pool(), id).await
    }

    async fn get_experience_by_slug(
        &self,
        slug: &str,
    ) -> Result<Option<ExperienceRow>, sqlx::Error> {
        get_by_slug(self.pool(), slug).await
    }

    async fn increment_views(&self, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
        increment_views(self.pool(), id).await
    }

    async fn accept(&self, slug: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
        accept(self.pool(), slug).await
    }
}

pub async fn list(pool: &PgPool, limit: i64) -> Result<Vec<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>(
        "SELECT * FROM love_experiences ORDER BY created_at DESC LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get_by_id(pool: &PgPool, id: &str) -> Result<Option<ExperienceRow>, sqlx::Error> {
    sqlx::query_as::<_, ExperienceRow>("SELECT * FROM love_experiences WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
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
         VALUES ($1,$2,$3,$4,$5,$6,'draft',$7,$8,$9,0,NOW(),NOW()) RETURNING *",
    )
    .bind(input.id)
    .bind(input.owner_id)
    .bind(input.type_)
    .bind(input.title)
    .bind(input.slug)
    .bind(input.recipient_name)
    .bind(input.theme_config)
    .bind(input.content_config)
    .bind(input.recipient_passcode_hash)
    .fetch_one(pool)
    .await
}

pub async fn update(
    pool: &PgPool,
    id: &str,
    patch: &ExperiencePatch,
) -> Result<Option<ExperienceRow>, sqlx::Error> {
    let update_passcode = patch.recipient_passcode_hash.is_some();
    let passcode_hash = patch
        .recipient_passcode_hash
        .as_ref()
        .and_then(|inner| inner.as_deref());

    sqlx::query_as::<_, ExperienceRow>(
        "UPDATE love_experiences SET \
         title = COALESCE($2, title), \
         recipient_name = COALESCE($3, recipient_name), \
         theme_config = COALESCE($4, theme_config), \
         content_config = COALESCE($5, content_config), \
         status = COALESCE($6, status), \
         recipient_passcode_hash = CASE WHEN $7 THEN $8 ELSE recipient_passcode_hash END, \
         updated_at = NOW() \
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(&patch.title)
    .bind(&patch.recipient_name)
    .bind(&patch.theme_config)
    .bind(&patch.content_config)
    .bind(&patch.status)
    .bind(update_passcode)
    .bind(passcode_hash)
    .fetch_optional(pool)
    .await
}

pub async fn delete(pool: &PgPool, id: &str) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM love_experience_assets WHERE experience_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let res = sqlx::query("DELETE FROM love_experiences WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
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
