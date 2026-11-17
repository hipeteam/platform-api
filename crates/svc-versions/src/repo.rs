//! sqlx repository for the versions & changelog tables.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct VersionRow {
    pub id: i32,
    pub product_slug: String,
    pub name: String,
    pub description: Option<String>,
    pub version_number: String,
    pub is_latest: bool,
    pub release_date: Option<DateTime<Utc>>,
    pub download_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChangelogRow {
    pub id: i32,
    pub version_id: i32,
    #[sqlx(rename = "type")]
    pub type_: Option<String>,
    pub text: String,
    pub level: i32,
    pub order_index: i32,
}

/// Fields for inserting a version.
pub struct NewVersion<'a> {
    pub product_slug: &'a str,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub version_number: &'a str,
    pub is_latest: bool,
    pub release_date: Option<DateTime<Utc>>,
    pub download_url: &'a str,
}

/// Fields for inserting a changelog item.
pub struct NewChangelogItem<'a> {
    pub type_: Option<&'a str>,
    pub text: &'a str,
    pub level: i32,
    pub order_index: i32,
}

/// Partial update payload (None = leave unchanged).
#[derive(Default)]
pub struct VersionPatch {
    pub product_slug: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub version_number: Option<String>,
    pub is_latest: Option<bool>,
    pub release_date: Option<DateTime<Utc>>,
    pub download_url: Option<String>,
}

pub async fn list(
    pool: &PgPool,
    product_slug: Option<&str>,
) -> Result<Vec<VersionRow>, sqlx::Error> {
    match product_slug {
        Some(slug) => {
            sqlx::query_as::<_, VersionRow>("SELECT * FROM versions WHERE product_slug = $1")
                .bind(slug)
                .fetch_all(pool)
                .await
        }
        None => {
            sqlx::query_as::<_, VersionRow>("SELECT * FROM versions")
                .fetch_all(pool)
                .await
        }
    }
}

pub async fn get(pool: &PgPool, id: i32) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>("SELECT * FROM versions WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn get_by_product_and_number(
    pool: &PgPool,
    product_slug: &str,
    version_number: &str,
) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT * FROM versions WHERE product_slug = $1 AND version_number = $2",
    )
    .bind(product_slug)
    .bind(version_number)
    .fetch_optional(pool)
    .await
}

pub async fn latest(pool: &PgPool, product_slug: &str) -> Result<Option<VersionRow>, sqlx::Error> {
    sqlx::query_as::<_, VersionRow>(
        "SELECT * FROM versions WHERE product_slug = $1 AND is_latest = TRUE \
         ORDER BY release_date DESC NULLS LAST, created_at DESC, id DESC LIMIT 1",
    )
    .bind(product_slug)
    .fetch_optional(pool)
    .await
}

pub async fn changelog(pool: &PgPool, version_id: i32) -> Result<Vec<ChangelogRow>, sqlx::Error> {
    sqlx::query_as::<_, ChangelogRow>(
        "SELECT * FROM version_changelog_items WHERE version_id = $1 ORDER BY order_index ASC, id ASC",
    )
    .bind(version_id)
    .fetch_all(pool)
    .await
}

pub async fn clear_latest(
    pool: &PgPool,
    product_slug: &str,
    exclude_id: Option<i32>,
) -> Result<(), sqlx::Error> {
    match exclude_id {
        Some(id) => sqlx::query(
            "UPDATE versions SET is_latest = FALSE \
                 WHERE product_slug = $1 AND is_latest = TRUE AND id <> $2",
        )
        .bind(product_slug)
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ()),
        None => sqlx::query(
            "UPDATE versions SET is_latest = FALSE \
                 WHERE product_slug = $1 AND is_latest = TRUE",
        )
        .bind(product_slug)
        .execute(pool)
        .await
        .map(|_| ()),
    }
}

/// Insert a version + its changelog items atomically.
pub async fn insert_with_changelog(
    pool: &PgPool,
    version: &NewVersion<'_>,
    items: &[NewChangelogItem<'_>],
) -> Result<VersionRow, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query_as::<_, VersionRow>(
        "INSERT INTO versions \
         (product_slug, name, description, version_number, is_latest, release_date, download_url) \
         VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING *",
    )
    .bind(version.product_slug)
    .bind(version.name)
    .bind(version.description)
    .bind(version.version_number)
    .bind(version.is_latest)
    .bind(version.release_date)
    .bind(version.download_url)
    .fetch_one(&mut *tx)
    .await?;

    for item in items {
        sqlx::query(
            "INSERT INTO version_changelog_items (version_id, \"type\", text, level, order_index) \
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(row.id)
        .bind(item.type_)
        .bind(item.text)
        .bind(item.level)
        .bind(item.order_index)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(row)
}

/// Apply a partial update and replace changelog items when supplied.
pub async fn update(
    pool: &PgPool,
    id: i32,
    patch: &VersionPatch,
    changelog: Option<&[NewChangelogItem<'_>]>,
) -> Result<Option<VersionRow>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    if let Some(is_latest) = patch.is_latest {
        if is_latest {
            // Fetch current product_slug to clear other latest rows.
            let current = sqlx::query_as::<_, VersionRow>("SELECT * FROM versions WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
            if let Some(cur) = &current {
                sqlx::query(
                    "UPDATE versions SET is_latest = FALSE \
                     WHERE product_slug = $1 AND is_latest = TRUE AND id <> $2",
                )
                .bind(&cur.product_slug)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    let row = sqlx::query_as::<_, VersionRow>(
        "UPDATE versions SET \
         product_slug = COALESCE($2, product_slug), \
         name = COALESCE($3, name), \
         description = COALESCE($4, description), \
         version_number = COALESCE($5, version_number), \
         is_latest = COALESCE($6, is_latest), \
         release_date = COALESCE($7, release_date), \
         download_url = COALESCE($8, download_url), \
         updated_at = NOW() \
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(&patch.product_slug)
    .bind(&patch.name)
    .bind(&patch.description)
    .bind(&patch.version_number)
    .bind(patch.is_latest)
    .bind(patch.release_date)
    .bind(&patch.download_url)
    .fetch_optional(&mut *tx)
    .await?;

    let row = match row {
        Some(r) => r,
        None => {
            tx.rollback().await?;
            return Ok(None);
        }
    };

    if let Some(items) = changelog {
        sqlx::query("DELETE FROM version_changelog_items WHERE version_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for item in items {
            sqlx::query(
                "INSERT INTO version_changelog_items (version_id, \"type\", text, level, order_index) \
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(id)
            .bind(item.type_)
            .bind(item.text)
            .bind(item.level)
            .bind(item.order_index)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Some(row))
}
