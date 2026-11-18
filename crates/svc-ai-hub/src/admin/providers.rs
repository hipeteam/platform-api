//! Admin endpoints for providers, per-provider model catalogs, and routing policies.

use crate::admin::{
    audit_global, audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role,
    fail, require_admin, require_identity, AiHubAdminState, AuthenticatedAdmin,
    AuthenticatedIdentity,
};
use crate::presets;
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
    match repo::list_all_providers(&state.pool).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(ProviderResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct ProviderCreateRequest {
    key: String,
    display_name: String,
    #[serde(default = "default_true")]
    enabled: bool,
    #[serde(default)]
    capabilities_json: Value,
}

#[derive(Debug, Deserialize)]
pub struct ProviderUpdateRequest {
    display_name: Option<String>,
    enabled: Option<bool>,
    capabilities_json: Option<Value>,
}

fn valid_provider_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 120
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub async fn create_provider(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Json(body): Json<ProviderCreateRequest>,
) -> Response {
    let key = body.key.trim().to_ascii_lowercase();
    if !valid_provider_key(&key) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Provider key must use lowercase letters, digits, '-' or '_'",
        );
    }
    let display_name = body.display_name.trim();
    if display_name.is_empty() || display_name.len() > 255 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Provider display_name is invalid",
        );
    }
    let caps = if body.capabilities_json.is_object() {
        body.capabilities_json
    } else {
        json!({})
    };
    match repo::create_provider(&state.pool, &key, display_name, body.enabled, &caps).await {
        Ok(provider) => {
            audit_global(
                &state.pool,
                &claims,
                "PROVIDER_CREATED",
                "provider",
                Some(provider.id.to_string()),
                json!({ "key": provider.key, "enabled": provider.enabled }),
            )
            .await;
            (StatusCode::CREATED, Json(ProviderResponse::from(provider))).into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Provider key already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn update_provider(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(provider_id): Path<i32>,
    Json(body): Json<ProviderUpdateRequest>,
) -> Response {
    let display_name = match body.display_name.as_deref().map(str::trim) {
        Some("") => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Provider display_name cannot be empty",
            )
        }
        Some(v) if v.len() > 255 => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Provider display_name is too long",
            )
        }
        other => other,
    };
    if let Some(ref caps) = body.capabilities_json {
        if !caps.is_object() {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "capabilities_json must be an object",
            );
        }
    }
    match repo::update_provider(
        &state.pool,
        provider_id,
        display_name,
        body.enabled,
        body.capabilities_json.as_ref(),
    )
    .await
    {
        Ok(Some(provider)) => {
            audit_global(
                &state.pool,
                &claims,
                "PROVIDER_UPDATED",
                "provider",
                Some(provider.id.to_string()),
                json!({ "key": provider.key, "enabled": provider.enabled }),
            )
            .await;
            Json(ProviderResponse::from(provider)).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => db_error(err),
    }
}

pub async fn delete_provider(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
    Path(provider_id): Path<i32>,
) -> Response {
    match repo::delete_provider(&state.pool, provider_id).await {
        Ok(true) => {
            audit_global(
                &state.pool,
                &claims,
                "PROVIDER_DELETED",
                "provider",
                Some(provider_id.to_string()),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) if repo::is_foreign_key_violation(&err) => fail(
            StatusCode::CONFLICT,
            "Provider has connected accounts or usage records and cannot be deleted",
        ),
        Err(err) => db_error(err),
    }
}

#[derive(Serialize)]
struct SeedPresetsResponse {
    seeded_count: u64,
    providers: Vec<ProviderResponse>,
}

pub async fn seed_presets(
    State(state): State<AiHubAdminState>,
    AuthenticatedAdmin(claims): AuthenticatedAdmin,
) -> Response {
    let seeded_count = match presets::seed_preset_providers(&state.pool).await {
        Ok(count) => count,
        Err(err) => return db_error(err),
    };
    let providers = match repo::list_all_providers(&state.pool).await {
        Ok(rows) => rows.into_iter().map(ProviderResponse::from).collect(),
        Err(err) => return db_error(err),
    };
    audit_global(
        &state.pool,
        &claims,
        "PROVIDER_PRESETS_SEEDED",
        "provider",
        None,
        json!({ "seeded_count": seeded_count }),
    )
    .await;
    Json(SeedPresetsResponse {
        seeded_count,
        providers,
    })
    .into_response()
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
