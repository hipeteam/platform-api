//! Repository operations for user identities, workspaces, and membership ACL checks.

use crate::repo::workspace_members::upsert_workspace_member;
use chrono::{DateTime, Utc};
use core_auth::SessionClaims;
use serde::Serialize;
use sqlx::{postgres::PgRow, PgPool, Row};

#[derive(Debug, Clone, Serialize)]
pub struct UserIdentity {
    pub id: i32,
    pub issuer: String,
    pub subject: String,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
}

impl UserIdentity {
    fn from_row(row: &PgRow) -> Self {
        Self {
            id: row.get("id"),
            issuer: row.get("issuer"),
            subject: row.get("subject"),
            email: row.get("email"),
            display_name: row.get("display_name"),
            is_active: row.get("is_active"),
            created_at: row.get("created_at"),
            last_seen_at: row.get("last_seen_at"),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceRow {
    pub id: i32,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceMembershipRow {
    pub id: i32,
    pub workspace_id: i32,
    pub user_identity_id: i32,
    pub subject: String,
    pub issuer: String,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub role: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug)]
pub enum WorkspaceAuthError {
    NotFound,
    Forbidden,
    InsufficientRole,
    Db(sqlx::Error),
}

impl From<sqlx::Error> for WorkspaceAuthError {
    fn from(err: sqlx::Error) -> Self {
        Self::Db(err)
    }
}

pub fn is_global_admin(claims: &SessionClaims) -> bool {
    claims
        .roles
        .iter()
        .any(|r| r.eq_ignore_ascii_case("admin") || r.eq_ignore_ascii_case("owner"))
        || claims.scopes.iter().any(|s| s == "ai_hub:admin")
}

pub async fn list_user_identities(pool: &PgPool) -> Result<Vec<UserIdentity>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, issuer, subject, email, display_name, is_active, created_at, last_seen_at \
         FROM user_identities ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().map(UserIdentity::from_row).collect())
}

pub async fn upsert_user_identity(
    pool: &PgPool,
    issuer: &str,
    subject: &str,
    email: Option<&str>,
    display_name: Option<&str>,
    is_active: bool,
) -> Result<UserIdentity, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO user_identities (issuer, subject, email, display_name, is_active, created_at, last_seen_at) \
         VALUES ($1, $2, $3, $4, $5, NOW(), NOW()) \
         ON CONFLICT (issuer, subject) DO UPDATE SET \
         email = COALESCE(EXCLUDED.email, user_identities.email), \
         display_name = COALESCE(EXCLUDED.display_name, user_identities.display_name), \
         is_active = EXCLUDED.is_active, \
         last_seen_at = NOW() \
         RETURNING id, issuer, subject, email, display_name, is_active, created_at, last_seen_at",
    )
    .bind(issuer)
    .bind(subject)
    .bind(email)
    .bind(display_name)
    .bind(is_active)
    .fetch_one(pool)
    .await?;
    Ok(UserIdentity::from_row(&row))
}

async fn find_identity_by_subject(
    pool: &PgPool,
    subject: &str,
) -> Result<Option<UserIdentity>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, issuer, subject, email, display_name, is_active, created_at, last_seen_at \
         FROM user_identities WHERE subject = $1 \
         ORDER BY is_active DESC, (issuer = 'devnexus-rust') DESC, id ASC LIMIT 1",
    )
    .bind(subject)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(UserIdentity::from_row))
}

/// Verify that `claims` holds an active membership on `workspace_id`.
pub async fn check_workspace_membership(
    pool: &PgPool,
    claims: &SessionClaims,
    workspace_id: i32,
) -> Result<WorkspaceMembershipRow, WorkspaceAuthError> {
    let ws: Option<(i32, bool)> =
        sqlx::query_as("SELECT id, is_active FROM ai_hub_workspaces WHERE id = $1 LIMIT 1")
            .bind(workspace_id)
            .fetch_optional(pool)
            .await?;
    let Some((_, ws_active)) = ws else {
        return Err(WorkspaceAuthError::NotFound);
    };
    if !ws_active {
        return Err(WorkspaceAuthError::Forbidden);
    }

    let admin = is_global_admin(claims);
    let identity = match find_identity_by_subject(pool, &claims.sub).await? {
        Some(id) => {
            if !id.is_active {
                return Err(WorkspaceAuthError::Forbidden);
            }
            id
        }
        None if admin => {
            upsert_user_identity(
                pool,
                "devnexus-rust",
                &claims.sub,
                claims.email.as_deref(),
                claims.name.as_deref(),
                true,
            )
            .await?
        }
        None => return Err(WorkspaceAuthError::Forbidden),
    };

    let row = sqlx::query(
        "SELECT id, workspace_id, user_identity_id, role, is_active, created_at \
         FROM ai_hub_workspace_memberships \
         WHERE workspace_id = $1 AND user_identity_id = $2 LIMIT 1",
    )
    .bind(workspace_id)
    .bind(identity.id)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = row {
        let active: bool = r.get("is_active");
        if !active {
            return Err(WorkspaceAuthError::Forbidden);
        }
        return Ok(WorkspaceMembershipRow {
            id: r.get("id"),
            workspace_id: r.get("workspace_id"),
            user_identity_id: r.get("user_identity_id"),
            subject: identity.subject,
            issuer: identity.issuer,
            email: identity.email,
            display_name: identity.display_name,
            role: r.get("role"),
            is_active: active,
            created_at: r.get("created_at"),
        });
    }

    if !admin {
        return Err(WorkspaceAuthError::Forbidden);
    }

    let inserted = sqlx::query(
        "INSERT INTO ai_hub_workspace_memberships (workspace_id, user_identity_id, role, is_active, created_at) \
         VALUES ($1, $2, 'owner', TRUE, NOW()) \
         ON CONFLICT (workspace_id, user_identity_id) DO UPDATE SET is_active = ai_hub_workspace_memberships.is_active \
         RETURNING id, workspace_id, user_identity_id, role, is_active, created_at",
    )
    .bind(workspace_id)
    .bind(identity.id)
    .fetch_one(pool)
    .await?;

    let active: bool = inserted.get("is_active");
    if !active {
        return Err(WorkspaceAuthError::Forbidden);
    }
    Ok(WorkspaceMembershipRow {
        id: inserted.get("id"),
        workspace_id: inserted.get("workspace_id"),
        user_identity_id: inserted.get("user_identity_id"),
        subject: identity.subject,
        issuer: identity.issuer,
        email: identity.email,
        display_name: identity.display_name,
        role: inserted.get("role"),
        is_active: active,
        created_at: inserted.get("created_at"),
    })
}

pub async fn require_workspace_role(
    pool: &PgPool,
    claims: &SessionClaims,
    workspace_id: i32,
    allowed_roles: &[&str],
) -> Result<WorkspaceMembershipRow, WorkspaceAuthError> {
    let membership = check_workspace_membership(pool, claims, workspace_id).await?;
    let permitted = allowed_roles
        .iter()
        .any(|r| r.eq_ignore_ascii_case(&membership.role));
    if !permitted {
        return Err(WorkspaceAuthError::InsufficientRole);
    }
    Ok(membership)
}

pub async fn list_workspaces_for_claims(
    pool: &PgPool,
    claims: &SessionClaims,
) -> Result<Vec<WorkspaceRow>, sqlx::Error> {
    let rows = if is_global_admin(claims) {
        sqlx::query(
            "SELECT w.id, w.name, w.slug, w.is_active, w.created_at, \
             (SELECT m.role FROM ai_hub_workspace_memberships m \
              INNER JOIN user_identities ui ON ui.id = m.user_identity_id \
              WHERE m.workspace_id = w.id AND ui.subject = $1 AND m.is_active = TRUE \
              ORDER BY m.id ASC LIMIT 1) AS role \
             FROM ai_hub_workspaces w ORDER BY w.id ASC",
        )
        .bind(&claims.sub)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query(
            "SELECT w.id, w.name, w.slug, w.is_active, w.created_at, m.role \
             FROM ai_hub_workspaces w \
             INNER JOIN ai_hub_workspace_memberships m ON m.workspace_id = w.id \
             INNER JOIN user_identities ui ON ui.id = m.user_identity_id \
             WHERE ui.subject = $1 AND ui.is_active = TRUE AND m.is_active = TRUE AND w.is_active = TRUE \
             ORDER BY w.id ASC",
        )
        .bind(&claims.sub)
        .fetch_all(pool)
        .await?
    };

    Ok(rows
        .iter()
        .map(|r| WorkspaceRow {
            id: r.get("id"),
            name: r.get("name"),
            slug: r.get("slug"),
            is_active: r.get("is_active"),
            created_at: r.get("created_at"),
            role: r.try_get("role").ok().flatten(),
        })
        .collect())
}

pub async fn get_workspace(pool: &PgPool, id: i32) -> Result<Option<WorkspaceRow>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT id, name, slug, is_active, created_at FROM ai_hub_workspaces WHERE id = $1 LIMIT 1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| WorkspaceRow {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        is_active: r.get("is_active"),
        created_at: r.get("created_at"),
        role: None,
    }))
}

pub async fn create_workspace(
    pool: &PgPool,
    name: &str,
    slug: &str,
    is_active: bool,
    creator: &SessionClaims,
) -> Result<WorkspaceRow, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_workspaces (name, slug, is_active, created_at) \
         VALUES ($1, $2, $3, NOW()) \
         RETURNING id, name, slug, is_active, created_at",
    )
    .bind(name)
    .bind(slug)
    .bind(is_active)
    .fetch_one(pool)
    .await?;
    let ws = WorkspaceRow {
        id: row.get("id"),
        name: row.get("name"),
        slug: row.get("slug"),
        is_active: row.get("is_active"),
        created_at: row.get("created_at"),
        role: Some("owner".to_string()),
    };

    let identity = upsert_user_identity(
        pool,
        "devnexus-rust",
        &creator.sub,
        creator.email.as_deref(),
        creator.name.as_deref(),
        true,
    )
    .await?;
    let _ = upsert_workspace_member(pool, ws.id, identity.id, "owner", true).await;
    Ok(ws)
}

pub async fn update_workspace(
    pool: &PgPool,
    id: i32,
    name: Option<&str>,
    is_active: Option<bool>,
) -> Result<Option<WorkspaceRow>, sqlx::Error> {
    let row = sqlx::query(
        "UPDATE ai_hub_workspaces \
         SET name = COALESCE($2, name), is_active = COALESCE($3, is_active) \
         WHERE id = $1 \
         RETURNING id, name, slug, is_active, created_at",
    )
    .bind(id)
    .bind(name)
    .bind(is_active)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| WorkspaceRow {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        is_active: r.get("is_active"),
        created_at: r.get("created_at"),
        role: None,
    }))
}

pub async fn delete_workspace(pool: &PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let res = sqlx::query("DELETE FROM ai_hub_workspaces WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(res.rows_affected() > 0)
}

pub async fn first_active_workspace_id(pool: &PgPool) -> Option<i32> {
    sqlx::query_scalar::<_, i32>(
        "SELECT id FROM ai_hub_workspaces WHERE is_active = TRUE ORDER BY id ASC LIMIT 1",
    )
    .fetch_optional(pool)
    .await
    .ok()
    .flatten()
}
