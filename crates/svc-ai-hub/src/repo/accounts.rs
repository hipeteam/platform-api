//! Repository operations for provider accounts and credential references.

use sqlx::{postgres::PgRow, PgPool, Row};

#[derive(Debug, Clone)]
pub struct ProviderAccount {
    pub id: i32,
    pub workspace_id: i32,
    pub provider_id: i32,
    pub name: String,
    pub state: String,
    pub enabled: bool,
}

impl ProviderAccount {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            provider_id: row.get("provider_id"),
            name: row.get("name"),
            state: row.get("state"),
            enabled: row.get("enabled"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CredentialReference {
    pub account_id: i32,
    pub secret_ref: String,
    pub status: String,
}

impl CredentialReference {
    fn from_row(row: &PgRow) -> Self {
        Self {
            account_id: row.get("account_id"),
            secret_ref: row.get("secret_ref"),
            status: row.get("status"),
        }
    }
}

pub async fn list_accounts(
    pool: &PgPool,
    provider_id: i32,
    workspace_id: i32,
) -> Result<Vec<ProviderAccount>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, workspace_id, provider_id, name, state, enabled FROM ai_hub_provider_accounts \
         WHERE provider_id = $1 AND workspace_id = $2 AND enabled = TRUE AND UPPER(state) <> 'DISABLED' \
         ORDER BY CASE WHEN UPPER(state) = 'AVAILABLE' THEN 0 WHEN UPPER(state) = 'UNKNOWN' THEN 1 ELSE 2 END, id ASC",
    )
    .bind(provider_id)
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(ProviderAccount::from_row).collect())
}

pub async fn list_accounts_by_workspace(
    pool: &PgPool,
    workspace_id: i32,
) -> Result<Vec<(ProviderAccount, bool)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT a.id, a.workspace_id, a.provider_id, a.name, a.state, a.enabled, \
         (c.id IS NOT NULL) AS has_credential \
         FROM ai_hub_provider_accounts a \
         LEFT JOIN ai_hub_credential_references c ON c.account_id = a.id \
         WHERE a.workspace_id = $1 ORDER BY a.id ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|row| (ProviderAccount::from_row(row), row.get("has_credential")))
        .collect())
}

pub async fn get_account(
    pool: &PgPool,
    account_id: i32,
) -> Result<Option<(ProviderAccount, bool)>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT a.id, a.workspace_id, a.provider_id, a.name, a.state, a.enabled, \
         (c.id IS NOT NULL) AS has_credential \
         FROM ai_hub_provider_accounts a \
         LEFT JOIN ai_hub_credential_references c ON c.account_id = a.id \
         WHERE a.id = $1 LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| (ProviderAccount::from_row(&r), r.get("has_credential"))))
}

pub async fn create_account_with_credential(
    pool: &PgPool,
    workspace_id: i32,
    provider_id: i32,
    name: &str,
    secret_ref: &str,
    enabled: bool,
) -> Result<ProviderAccount, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "INSERT INTO ai_hub_provider_accounts (workspace_id, provider_id, name, state, enabled, created_at) \
         VALUES ($1, $2, $3, 'UNKNOWN', $4, NOW()) \
         RETURNING id, workspace_id, provider_id, name, state, enabled",
    )
    .bind(workspace_id)
    .bind(provider_id)
    .bind(name)
    .bind(enabled)
    .fetch_one(&mut *tx)
    .await?;
    let account = ProviderAccount::from_row(&row);
    sqlx::query(
        "INSERT INTO ai_hub_credential_references (account_id, secret_ref, status, created_at) \
         VALUES ($1, $2, 'UNKNOWN', NOW()) \
         ON CONFLICT (account_id) DO UPDATE SET secret_ref = EXCLUDED.secret_ref, status = 'UNKNOWN', rotated_at = NOW()",
    )
    .bind(account.id)
    .bind(secret_ref)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(account)
}

pub async fn update_account(
    pool: &PgPool,
    account_id: i32,
    name: Option<&str>,
    state: Option<&str>,
    enabled: Option<bool>,
    secret_ref: Option<&str>,
) -> Result<Option<(ProviderAccount, bool)>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "UPDATE ai_hub_provider_accounts \
         SET name = COALESCE($2, name), \
             state = COALESCE($3, state), \
             enabled = COALESCE($4, enabled), \
             updated_at = NOW() \
         WHERE id = $1 \
         RETURNING id, workspace_id, provider_id, name, state, enabled",
    )
    .bind(account_id)
    .bind(name)
    .bind(state)
    .bind(enabled)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let account = ProviderAccount::from_row(&row);
    if let Some(sref) = secret_ref {
        sqlx::query(
            "INSERT INTO ai_hub_credential_references (account_id, secret_ref, status, created_at, rotated_at) \
             VALUES ($1, $2, 'UNKNOWN', NOW(), NOW()) \
             ON CONFLICT (account_id) DO UPDATE SET secret_ref = EXCLUDED.secret_ref, status = 'UNKNOWN', rotated_at = NOW()",
        )
        .bind(account_id)
        .bind(sref)
        .execute(&mut *tx)
        .await?;
    }
    let has_cred: (bool,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM ai_hub_credential_references WHERE account_id = $1)",
    )
    .bind(account_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((account, has_cred.0)))
}

pub async fn delete_account(pool: &PgPool, account_id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM ai_hub_provider_accounts WHERE id = $1")
        .bind(account_id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn update_account_health(
    pool: &PgPool,
    account_id: i32,
    account_state: &str,
    credential_status: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE ai_hub_provider_accounts SET state = $2, updated_at = NOW() WHERE id = $1")
        .bind(account_id)
        .bind(account_state)
        .execute(pool)
        .await?;
    if let Some(status) = credential_status {
        sqlx::query("UPDATE ai_hub_credential_references SET status = $2 WHERE account_id = $1")
            .bind(account_id)
            .bind(status)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn get_credential(
    pool: &PgPool,
    account_id: i32,
) -> Result<Option<CredentialReference>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT account_id, secret_ref, status FROM ai_hub_credential_references WHERE account_id = $1 LIMIT 1",
    )
    .bind(account_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(CredentialReference::from_row))
}
