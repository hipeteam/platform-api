//! Repository operations for workspace membership CRUD.

use crate::repo::workspaces::WorkspaceMembershipRow;
use sqlx::{PgPool, Row};

pub async fn list_workspace_members(
    pool: &PgPool,
    workspace_id: i32,
) -> Result<Vec<WorkspaceMembershipRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT m.id, m.workspace_id, m.user_identity_id, ui.subject, ui.issuer, \
         ui.email, ui.display_name, m.role, m.is_active, m.created_at \
         FROM ai_hub_workspace_memberships m \
         INNER JOIN user_identities ui ON ui.id = m.user_identity_id \
         WHERE m.workspace_id = $1 ORDER BY m.id ASC",
    )
    .bind(workspace_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| WorkspaceMembershipRow {
            id: r.get("id"),
            workspace_id: r.get("workspace_id"),
            user_identity_id: r.get("user_identity_id"),
            subject: r.get("subject"),
            issuer: r.get("issuer"),
            email: r.get("email"),
            display_name: r.get("display_name"),
            role: r.get("role"),
            is_active: r.get("is_active"),
            created_at: r.get("created_at"),
        })
        .collect())
}

pub async fn get_workspace_member(
    pool: &PgPool,
    workspace_id: i32,
    member_id: i32,
) -> Result<Option<WorkspaceMembershipRow>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT m.id, m.workspace_id, m.user_identity_id, ui.subject, ui.issuer, \
         ui.email, ui.display_name, m.role, m.is_active, m.created_at \
         FROM ai_hub_workspace_memberships m \
         INNER JOIN user_identities ui ON ui.id = m.user_identity_id \
         WHERE m.workspace_id = $1 AND m.id = $2 LIMIT 1",
    )
    .bind(workspace_id)
    .bind(member_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| WorkspaceMembershipRow {
        id: r.get("id"),
        workspace_id: r.get("workspace_id"),
        user_identity_id: r.get("user_identity_id"),
        subject: r.get("subject"),
        issuer: r.get("issuer"),
        email: r.get("email"),
        display_name: r.get("display_name"),
        role: r.get("role"),
        is_active: r.get("is_active"),
        created_at: r.get("created_at"),
    }))
}

pub async fn upsert_workspace_member(
    pool: &PgPool,
    workspace_id: i32,
    user_identity_id: i32,
    role: &str,
    is_active: bool,
) -> Result<WorkspaceMembershipRow, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO ai_hub_workspace_memberships (workspace_id, user_identity_id, role, is_active, created_at) \
         VALUES ($1, $2, $3, $4, NOW()) \
         ON CONFLICT (workspace_id, user_identity_id) DO UPDATE SET \
         role = EXCLUDED.role, is_active = EXCLUDED.is_active \
         RETURNING id",
    )
    .bind(workspace_id)
    .bind(user_identity_id)
    .bind(role)
    .bind(is_active)
    .fetch_one(pool)
    .await?;
    let id: i32 = row.get("id");
    get_workspace_member(pool, workspace_id, id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

pub async fn update_workspace_member(
    pool: &PgPool,
    workspace_id: i32,
    member_id: i32,
    role: Option<&str>,
    is_active: Option<bool>,
) -> Result<Option<WorkspaceMembershipRow>, sqlx::Error> {
    let res = sqlx::query(
        "UPDATE ai_hub_workspace_memberships \
         SET role = COALESCE($3, role), is_active = COALESCE($4, is_active) \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(member_id)
    .bind(role)
    .bind(is_active)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(None);
    }
    get_workspace_member(pool, workspace_id, member_id).await
}

pub async fn delete_workspace_member(
    pool: &PgPool,
    workspace_id: i32,
    member_id: i32,
) -> Result<bool, sqlx::Error> {
    let res =
        sqlx::query("DELETE FROM ai_hub_workspace_memberships WHERE workspace_id = $1 AND id = $2")
            .bind(workspace_id)
            .bind(member_id)
            .execute(pool)
            .await?;
    Ok(res.rows_affected() > 0)
}
