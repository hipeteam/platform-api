//! Admin endpoints for RBAC role definitions (`/api/ai-hub/roles`).

use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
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

fn is_valid_role_code(code: &str) -> bool {
    (2..=40).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}

pub async fn list_roles(State(state): State<AiHubAdminState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_admin(&state, &headers) {
        return err.into_response();
    }
    match repo::list_roles(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct RoleCreateRequest {
    code: String,
    name: String,
    description: Option<String>,
    #[serde(default)]
    permissions_json: Vec<String>,
    #[serde(default)]
    is_system: bool,
}

pub async fn create_role(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<RoleCreateRequest>,
) -> Response {
    let code = body.code.trim().to_ascii_lowercase();
    let name = body.name.trim();
    if !is_valid_role_code(&code) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Role code must be 2-40 lowercase letters, digits, underscores, or hyphens",
        );
    }
    if name.is_empty() || name.len() > 100 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Role name must be 1-100 characters",
        );
    }
    match repo::create_role(
        &state.pool,
        &code,
        name,
        body.description.as_deref().map(str::trim),
        &body.permissions_json,
        body.is_system,
    )
    .await
    {
        Ok(role) => {
            audit_global(
                &state.pool,
                &claims,
                "ROLE_CREATED",
                "role",
                Some(role.id.to_string()),
                json!({ "code": role.code }),
            )
            .await;
            (StatusCode::CREATED, Json(role)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Role code already exists")
        }
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct RoleUpdateRequest {
    code: Option<String>,
    name: Option<String>,
    description: Option<String>,
    permissions_json: Option<Vec<String>>,
}

pub async fn update_role(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(role_id): Path<i32>,
    Json(body): Json<RoleUpdateRequest>,
) -> Response {
    let existing = match repo::get_role(&state.pool, role_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Role not found"),
        Err(err) => return db_error(err),
    };
    let next_code = match body.code.as_deref().map(|s| s.trim().to_ascii_lowercase()) {
        Some(c) => {
            if !is_valid_role_code(&c) {
                return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid role code");
            }
            if existing.is_system && c != existing.code {
                return fail(
                    StatusCode::BAD_REQUEST,
                    "Cannot rename code of a system role",
                );
            }
            Some(c)
        }
        None => None,
    };
    let next_name = match body.name.as_deref().map(str::trim) {
        Some(n) if n.is_empty() || n.len() > 100 => {
            return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid role name")
        }
        other => other,
    };
    match repo::update_role(
        &state.pool,
        role_id,
        next_code.as_deref(),
        next_name,
        body.description.as_deref().map(str::trim),
        body.permissions_json.as_deref(),
    )
    .await
    {
        Ok(Some(role)) => {
            audit_global(
                &state.pool,
                &claims,
                "ROLE_UPDATED",
                "role",
                Some(role.id.to_string()),
                json!({ "code": role.code }),
            )
            .await;
            Json(role).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Role not found"),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Role code already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_role(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(role_id): Path<i32>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let existing = match repo::get_role(&state.pool, role_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Role not found"),
        Err(err) => return db_error(err),
    };
    if existing.is_system {
        return fail(StatusCode::BAD_REQUEST, "System roles cannot be deleted");
    }
    match repo::delete_role(&state.pool, role_id).await {
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "ROLE_DELETED",
                "role",
                Some(role_id.to_string()),
                json!({ "code": existing.code }),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Role not found"),
        Err(err) => db_error(err),
    }
}
