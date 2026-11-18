//! Admin endpoints for providers, per-provider model catalogs, and routing policies.

use crate::admin::{
    audit_global, audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role,
    fail, require_admin, require_identity, AiHubAdminState, AuthenticatedAdmin,
    AuthenticatedIdentity,
};
use crate::repo::{self, Provider};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize)]
struct ProviderResponse {
    id: i32,
    key: String,
    display_name: String,
    enabled: bool,
    capabilities_json: Value,
}

impl From<Provider> for ProviderResponse {
    fn from(p: Provider) -> Self {
        Self {
            id: p.id,
            key: p.key,
            display_name: p.display_name,
            enabled: p.enabled,
            capabilities_json: p.capabilities,
        }
    }
}

pub async fn list_providers(State(state): State<AiHubAdminState>, headers: HeaderMap) -> Response {
    if let Err(err) = require_identity(&state, &headers) {
        return err.into_response();
    }
    match repo::list_enabled_providers(&state.pool).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(ProviderResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

pub async fn list_provider_models(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(provider_id): Path<i32>,
) -> Response {
    if let Err(err) = require_identity(&state, &headers) {
        return err.into_response();
    }
    match repo::provider_exists(&state.pool, provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => return db_error(err),
        Ok(true) => {}
    }
    match repo::list_provider_models(&state.pool, provider_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct ProviderModelUpsertRequest {
    display_name: Option<String>,
    alias: Option<String>,
    #[serde(default = "default_true")]
    enabled: bool,
    input_price_per_1m: Option<f64>,
    output_price_per_1m: Option<f64>,
    context_window: Option<i32>,
}

fn default_true() -> bool {
    true
}

pub async fn upsert_provider_model(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path((provider_id, model_key)): Path<(i32, String)>,
    Json(body): Json<ProviderModelUpsertRequest>,
) -> Response {
    match repo::provider_exists(&state.pool, provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => return db_error(err),
        Ok(true) => {}
    }
    match repo::upsert_provider_model(
        &state.pool,
        provider_id,
        &model_key,
        body.display_name.as_deref(),
        body.alias.as_deref(),
        body.enabled,
        body.input_price_per_1m,
        body.output_price_per_1m,
        body.context_window,
    )
    .await
    {
        Ok(row) => {
            audit_global(
                &state.pool,
                &claims,
                "PROVIDER_MODEL_UPSERTED",
                "provider_model",
                Some(format!("{provider_id}:{model_key}")),
                json!({ "provider_id": provider_id, "model_key": model_key, "enabled": body.enabled }),
            )
            .await;
            Json(row).into_response()
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_provider_model(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path((provider_id, model_key)): Path<(i32, String)>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match repo::delete_provider_model(&state.pool, provider_id, &model_key).await {
        Ok(false) => fail(StatusCode::NOT_FOUND, "Provider model not found"),
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "PROVIDER_MODEL_DELETED",
                "provider_model",
                Some(format!("{provider_id}:{model_key}")),
                json!({ "provider_id": provider_id, "model_key": model_key }),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceQuery {
    workspace_id: i32,
}

pub async fn list_routing(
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
    match repo::list_routing_policies(&state.pool, query.workspace_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct RoutingPolicyRequest {
    workspace_id: i32,
    provider_id: i32,
    mode: String,
    #[serde(default)]
    allow_fallback: bool,
}

pub async fn set_routing(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Json(body): Json<RoutingPolicyRequest>,
) -> Response {
    let membership =
        match enforce_workspace_role(&state.pool, &claims, body.workspace_id, &["owner", "admin"])
            .await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let mode = body.mode.trim().to_uppercase();
    if !matches!(
        mode.as_str(),
        "MANUAL" | "STICKY" | "HEALTH_AWARE" | "POLICY_AWARE" | "ROUND_ROBIN" | "LEAST_USED"
    ) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid routing mode");
    }
    match repo::upsert_routing_policy(
        &state.pool,
        body.workspace_id,
        body.provider_id,
        &mode,
        body.allow_fallback,
    )
    .await
    {
        Ok(row) => {
            audit_workspace(
                &state.pool,
                body.workspace_id,
                Some(membership.user_identity_id),
                "ROUTING_POLICY_UPDATED",
                "routing_policy",
                Some(row.id.to_string()),
                json!({ "provider_id": body.provider_id, "mode": mode, "allow_fallback": body.allow_fallback }),
            )
            .await;
            Json(row).into_response()
        }
        Err(err) => db_error(err),
    }
}
