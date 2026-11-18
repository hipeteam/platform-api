//! Admin endpoints for AI Hub workspaces (`/api/ai-hub/workspaces`).

use crate::admin::{
    audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role, fail,
    require_admin, require_identity, AiHubAdminState, AuthenticatedAdmin, AuthenticatedIdentity,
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

fn normalize_slug(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_dash = false;
    for ch in raw.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub async fn list_workspaces(State(state): State<AiHubAdminState>, headers: HeaderMap) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match repo::list_workspaces_for_claims(&state.pool, &claims).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceCreateRequest {
    name: String,
    slug: Option<String>,
    #[serde(default = "default_true")]
    is_active: bool,
}

fn default_true() -> bool {
    true
}

pub async fn create_workspace(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<WorkspaceCreateRequest>,
) -> Response {
    let name = body.name.trim();
    if name.is_empty() || name.len() > 255 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Workspace name must be 1-255 characters",
        );
    }
    let slug = match body
        .slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(s) => s.to_ascii_lowercase(),
        None => normalize_slug(name),
    };
    if slug.is_empty()
        || slug.len() > 120
        || !slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Workspace slug must contain lowercase letters, digits, or hyphens",
        );
    }
    match repo::create_workspace(&state.pool, name, &slug, body.is_active, &claims).await {
        Ok(ws) => {
            audit_workspace(
                &state.pool,
                ws.id,
                None,
                "WORKSPACE_CREATED",
                "workspace",
                Some(ws.id.to_string()),
                json!({ "name": ws.name, "slug": ws.slug }),
            )
            .await;
            (StatusCode::CREATED, Json(ws)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Workspace slug already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn get_workspace(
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
    match repo::get_workspace(&state.pool, workspace_id).await {
        Ok(Some(ws)) => Json(ws).into_response(),
        Ok(None) => fail(StatusCode::NOT_FOUND, "Workspace not found"),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceUpdateRequest {
    name: Option<String>,
    is_active: Option<bool>,
}

pub async fn update_workspace(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path(workspace_id): Path<i32>,
    Json(body): Json<WorkspaceUpdateRequest>,
) -> Response {
    let membership =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let next_name = match body.name.as_deref().map(str::trim) {
        Some(n) if n.is_empty() || n.len() > 255 => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Workspace name must be 1-255 characters",
            )
        }
        other => other,
    };
    match repo::update_workspace(&state.pool, workspace_id, next_name, body.is_active).await {
        Ok(Some(ws)) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(membership.user_identity_id),
                "WORKSPACE_UPDATED",
                "workspace",
                Some(workspace_id.to_string()),
                json!({ "name": ws.name, "is_active": ws.is_active }),
            )
            .await;
            Json(ws).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Workspace not found"),
        Err(err) => db_error(err),
    }
}

pub async fn delete_workspace(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(workspace_id): Path<i32>,
) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::delete_workspace(&state.pool, workspace_id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => fail(StatusCode::NOT_FOUND, "Workspace not found"),
        Err(err) => db_error(err),
    }
}
