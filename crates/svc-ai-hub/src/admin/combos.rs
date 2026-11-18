//! Admin endpoints for Smart 3-Tier Fallback Combos (`/api/ai-hub/combos`).

use crate::admin::{
    audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role, fail,
    require_identity, AiHubAdminState, AuthenticatedIdentity,
};
use crate::repo;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct WorkspaceQuery {
    workspace_id: i32,
}

#[derive(Debug, Deserialize)]
pub struct ComboCreateRequest {
    workspace_id: i32,
    name: String,
    #[serde(default)]
    description: String,
    targets: Vec<String>,
    #[serde(default = "default_true")]
    enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct ComboUpdateRequest {
    name: Option<String>,
    description: Option<String>,
    targets: Option<Vec<String>>,
    enabled: Option<bool>,
}

fn default_true() -> bool {
    true
}

fn valid_combo_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 120
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn clean_targets(raw: &[String]) -> Vec<String> {
    raw.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub async fn list_combos(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = enforce_workspace_membership(&state.pool, &claims, query.workspace_id).await {
        return err.into_response();
    }
    match repo::list_combos(&state.pool, query.workspace_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

pub async fn create_combo(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Json(body): Json<ComboCreateRequest>,
) -> Response {
    let membership =
        match enforce_workspace_role(&state.pool, &claims, body.workspace_id, &["owner", "admin"])
            .await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let name = body.name.trim();
    if !valid_combo_name(name) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Combo name must contain only letters, digits, '.', '_', or '-'",
        );
    }
    let targets = clean_targets(&body.targets);
    if targets.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Combo must contain at least one target",
        );
    }
    let description = body.description.trim();
    if description.len() > 500 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Combo description exceeds 500 characters",
        );
    }
    match repo::create_combo(
        &state.pool,
        body.workspace_id,
        name,
        description,
        &targets,
        body.enabled,
    )
    .await
    {
        Ok(combo) => {
            audit_workspace(
                &state.pool,
                combo.workspace_id,
                Some(membership.user_identity_id),
                "COMBO_CREATED",
                "combo",
                Some(combo.id.to_string()),
                json!({ "name": combo.name, "targets": combo.targets }),
            )
            .await;
            (StatusCode::CREATED, Json(combo)).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Combo name already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn update_combo(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path(combo_id): Path<i32>,
    Json(body): Json<ComboUpdateRequest>,
) -> Response {
    let workspace_id = match repo::get_combo_workspace(&state.pool, combo_id).await {
        Ok(Some(ws)) => ws,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Combo not found"),
        Err(err) => return db_error(err),
    };
    let membership =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let name = match body.name.as_deref().map(str::trim) {
        Some(n) if !valid_combo_name(n) => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Combo name must contain only letters, digits, '.', '_', or '-'",
            )
        }
        other => other,
    };
    let cleaned_targets = body.targets.as_deref().map(clean_targets);
    if let Some(ref list) = cleaned_targets {
        if list.is_empty() {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Combo must contain at least one target",
            );
        }
    }
    let description = body.description.as_deref().map(str::trim);
    if description.map(|d| d.len() > 500).unwrap_or(false) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Combo description exceeds 500 characters",
        );
    }
    match repo::update_combo(
        &state.pool,
        combo_id,
        name,
        description,
        cleaned_targets.as_deref(),
        body.enabled,
    )
    .await
    {
        Ok(Some(combo)) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(membership.user_identity_id),
                "COMBO_UPDATED",
                "combo",
                Some(combo.id.to_string()),
                json!({ "name": combo.name, "targets": combo.targets, "enabled": combo.enabled }),
            )
            .await;
            Json(combo).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Combo not found"),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Combo name already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_combo(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path(combo_id): Path<i32>,
) -> Response {
    let workspace_id = match repo::get_combo_workspace(&state.pool, combo_id).await {
        Ok(Some(ws)) => ws,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Combo not found"),
        Err(err) => return db_error(err),
    };
    let membership =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    match repo::delete_combo(&state.pool, combo_id).await {
        Ok(true) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(membership.user_identity_id),
                "COMBO_DELETED",
                "combo",
                Some(combo_id.to_string()),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Combo not found"),
        Err(err) => db_error(err),
    }
}
