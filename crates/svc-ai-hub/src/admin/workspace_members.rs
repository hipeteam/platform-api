//! Admin endpoints for workspace membership CRUD (`/api/ai-hub/workspaces/:id/members`).

use crate::admin::{
    audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role, fail,
    require_identity, AiHubAdminState, AuthenticatedIdentity,
};
use crate::repo;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

fn is_valid_workspace_role(role: &str) -> bool {
    matches!(
        role,
        "owner" | "admin" | "auditor" | "developer" | "member" | "viewer"
    )
}

pub async fn list_workspace_members(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(workspace_id): Path<i32>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = enforce_workspace_membership(&state.pool, &claims, workspace_id).await {
        return err.into_response();
    }
    match repo::list_workspace_members(&state.pool, workspace_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceMemberCreateRequest {
    user_identity_id: Option<i32>,
    #[serde(alias = "user_id")]
    subject: Option<String>,
    #[serde(default = "default_issuer")]
    issuer: String,
    email: Option<String>,
    display_name: Option<String>,
    #[serde(default = "default_member_role")]
    role: String,
    #[serde(default = "default_true")]
    is_active: bool,
}

fn default_issuer() -> String {
    "devnexus-rust".to_string()
}

fn default_member_role() -> String {
    "member".to_string()
}

fn default_true() -> bool {
    true
}

pub async fn add_workspace_member(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path(workspace_id): Path<i32>,
    Json(body): Json<WorkspaceMemberCreateRequest>,
) -> Response {
    let actor =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let role = body.role.trim().to_ascii_lowercase();
    if !is_valid_workspace_role(&role) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid workspace role");
    }

    let target_identity_id = match body.user_identity_id {
        Some(id) => id,
        None => {
            let Some(subject) = body
                .subject
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "user_identity_id or subject is required",
                );
            };
            match repo::upsert_user_identity(
                &state.pool,
                body.issuer.trim(),
                subject,
                body.email.as_deref().map(str::trim),
                body.display_name.as_deref().map(str::trim),
                true,
            )
            .await
            {
                Ok(ident) => ident.id,
                Err(err) => return db_error(err),
            }
        }
    };

    match repo::upsert_workspace_member(
        &state.pool,
        workspace_id,
        target_identity_id,
        &role,
        body.is_active,
    )
    .await
    {
        Ok(member) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(actor.user_identity_id),
                "WORKSPACE_MEMBER_ADDED",
                "workspace_membership",
                Some(member.id.to_string()),
                json!({ "user_identity_id": member.user_identity_id, "role": member.role, "is_active": member.is_active }),
            )
            .await;
            (StatusCode::CREATED, Json(member)).into_response()
        }
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceMemberUpdateRequest {
    role: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_workspace_member(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path((workspace_id, member_id)): Path<(i32, i32)>,
    Json(body): Json<WorkspaceMemberUpdateRequest>,
) -> Response {
    let actor =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let next_role = match body.role.as_deref().map(|r| r.trim().to_ascii_lowercase()) {
        Some(r) => {
            if !is_valid_workspace_role(&r) {
                return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid workspace role");
            }
            Some(r)
        }
        None => None,
    };
    match repo::update_workspace_member(
        &state.pool,
        workspace_id,
        member_id,
        next_role.as_deref(),
        body.is_active,
    )
    .await
    {
        Ok(Some(member)) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(actor.user_identity_id),
                "WORKSPACE_MEMBER_UPDATED",
                "workspace_membership",
                Some(member.id.to_string()),
                json!({ "role": member.role, "is_active": member.is_active }),
            )
            .await;
            Json(member).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Workspace member not found"),
        Err(err) => db_error(err),
    }
}

pub async fn delete_workspace_member(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path((workspace_id, member_id)): Path<(i32, i32)>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let actor =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    match repo::delete_workspace_member(&state.pool, workspace_id, member_id).await {
        Ok(true) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(actor.user_identity_id),
                "WORKSPACE_MEMBER_REMOVED",
                "workspace_membership",
                Some(member_id.to_string()),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Workspace member not found"),
        Err(err) => db_error(err),
    }
}
