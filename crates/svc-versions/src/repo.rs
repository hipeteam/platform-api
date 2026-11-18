//! sqlx repository for the versions & changelog tables.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("db error: {0}")]
    Db(#[from] sqlx::Error),
    #[error("conflict: {0}")]
    Conflict(String),
}

fn map_sqlx_err(err: sqlx::Error) -> StoreError {
    if let sqlx::Error::Database(ref db_err) = err {
        if db_err.code().as_deref() == Some("23505") {
            return StoreError::Conflict(db_err.message().to_string());
        }
    }
    StoreError::Db(err)
}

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

/// Owned input for inserting a version through [`VersionsStore`].
#[derive(Debug, Clone)]
pub struct OwnedVersionInput {
    pub product_slug: String,
    pub name: String,
    pub description: Option<String>,
    pub version_number: String,
    pub is_latest: bool,
    pub release_date: Option<DateTime<Utc>>,
    pub download_url: String,
}

/// Owned input for inserting a changelog item through [`VersionsStore`].
#[derive(Debug, Clone)]
pub struct OwnedChangelogInput {
    pub type_: Option<String>,
    pub text: String,
    pub level: i32,
    pub order_index: i32,
}

/// Partial update payload (None = leave unchanged).
#[derive(Debug, Clone, Default)]
pub struct VersionPatch {
    pub product_slug: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub version_number: Option<String>,
    pub is_latest: Option<bool>,
    pub release_date: Option<DateTime<Utc>>,
    pub download_url: Option<String>,
}

/// Repository abstraction over `PgPool` so HTTP handlers can be tested
/// end-to-end without requiring a live PostgreSQL instance.
#[async_trait]
pub trait VersionsStore: Send + Sync {
    async fn list(&self, product_slug: Option<&str>) -> Result<Vec<VersionRow>, StoreError>;
    async fn get(&self, id: i32) -> Result<Option<VersionRow>, StoreError>;
    async fn get_by_product_and_number(
        &self,
        product_slug: &str,
        version_number: &str,
    ) -> Result<Option<VersionRow>, StoreError>;
    async fn latest(&self, product_slug: &str) -> Result<Option<VersionRow>, StoreError>;
    async fn changelog(&self, version_id: i32) -> Result<Vec<ChangelogRow>, StoreError>;
    async fn clear_latest(
        &self,
        product_slug: &str,
        exclude_id: Option<i32>,
    ) -> Result<(), StoreError>;
    async fn insert_with_changelog(
        &self,
        version: &OwnedVersionInput,
        items: &[OwnedChangelogInput],
    ) -> Result<VersionRow, StoreError>;
    async fn update(
        &self,
        id: i32,
        patch: &VersionPatch,
        changelog: Option<&[OwnedChangelogInput]>,
    ) -> Result<Option<VersionRow>, StoreError>;
    async fn delete(&self, id: i32) -> Result<bool, StoreError>;
}

#[async_trait]
impl VersionsStore for PgPool {
    async fn list(&self, product_slug: Option<&str>) -> Result<Vec<VersionRow>, StoreError> {
        list(self, product_slug).await.map_err(map_sqlx_err)
    }

    async fn get(&self, id: i32) -> Result<Option<VersionRow>, StoreError> {
        get(self, id).await.map_err(map_sqlx_err)
    }

    async fn get_by_product_and_number(
        &self,
        product_slug: &str,
        version_number: &str,
    ) -> Result<Option<VersionRow>, StoreError> {
        get_by_product_and_number(self, product_slug, version_number)
            .await
            .map_err(map_sqlx_err)
    }

    async fn latest(&self, product_slug: &str) -> Result<Option<VersionRow>, StoreError> {
        latest(self, product_slug).await.map_err(map_sqlx_err)
    }

    async fn changelog(&self, version_id: i32) -> Result<Vec<ChangelogRow>, StoreError> {
        changelog(self, version_id).await.map_err(map_sqlx_err)
    }

    async fn clear_latest(
        &self,
        product_slug: &str,
        exclude_id: Option<i32>,
    ) -> Result<(), StoreError> {
        clear_latest(self, product_slug, exclude_id)
            .await
            .map_err(map_sqlx_err)
    }

    async fn insert_with_changelog(
        &self,
        version: &OwnedVersionInput,
        items: &[OwnedChangelogInput],
    ) -> Result<VersionRow, StoreError> {
        let nv = NewVersion {
            product_slug: &version.product_slug,
            name: &version.name,
            description: version.description.as_deref(),
            version_number: &version.version_number,
            is_latest: version.is_latest,
            release_date: version.release_date,
            download_url: &version.download_url,
        };
        let borrowed: Vec<NewChangelogItem<'_>> = items
            .iter()
            .map(|it| NewChangelogItem {
                type_: it.type_.as_deref(),
                text: &it.text,
                level: it.level,
                order_index: it.order_index,
            })
            .collect();
        insert_with_changelog(self, &nv, &borrowed)
            .await
            .map_err(map_sqlx_err)
    }

    async fn update(
        &self,
        id: i32,
        patch: &VersionPatch,
        changelog: Option<&[OwnedChangelogInput]>,
    ) -> Result<Option<VersionRow>, StoreError> {
        let borrowed = changelog.map(|items| {
            items
                .iter()
                .map(|it| NewChangelogItem {
                    type_: it.type_.as_deref(),
                    text: &it.text,
                    level: it.level,
                    order_index: it.order_index,
                })
                .collect::<Vec<_>>()
        });
        update(self, id, patch, borrowed.as_deref())
            .await
            .map_err(map_sqlx_err)
    }

    async fn delete(&self, id: i32) -> Result<bool, StoreError> {
        delete(self, id).await.map_err(map_sqlx_err)
    }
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

    if patch.is_latest == Some(true) {
        let current = sqlx::query_as::<_, VersionRow>("SELECT * FROM versions WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(cur) = current else {
            tx.rollback().await?;
            return Ok(None);
        };
        let target_slug = patch.product_slug.as_deref().unwrap_or(&cur.product_slug);
        sqlx::query(
            "UPDATE versions SET is_latest = FALSE \
             WHERE product_slug = $1 AND is_latest = TRUE AND id <> $2",
        )
        .bind(target_slug)
        .bind(id)
        .execute(&mut *tx)
        .await?;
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

/// Delete a version and its changelog items atomically. Returns `true` if a row existed.
pub async fn delete(pool: &PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM version_changelog_items WHERE version_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let res = sqlx::query("DELETE FROM versions WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(res.rows_affected() > 0)
}
