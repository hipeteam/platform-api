//! Admin endpoints for gateway API keys, usage events, summaries, quota, and audit activity.

use crate::admin::{
    audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role, fail,
    require_admin, require_identity, AiHubAdminState, AuthenticatedIdentity,
};
use crate::repo;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::time::Duration;
use uuid::Uuid;

const QUOTA_DEFAULT_LIMIT: u64 = 1_000;
const QUOTA_DEFAULT_WINDOW_SECS: i64 = 86_400;

fn quota_limit() -> u64 {
    std::env::var("AI_HUB_QUOTA_PER_DAY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(QUOTA_DEFAULT_LIMIT)
}

fn quota_window() -> Duration {
    let secs = std::env::var("AI_HUB_QUOTA_WINDOW_SECS")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(QUOTA_DEFAULT_WINDOW_SECS);
    Duration::from_secs(secs.max(1) as u64)
}

fn hash_key(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

fn generate_raw_key() -> String {
    format!(
        "aikh_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

#[derive(Debug, Deserialize)]
pub struct OptionalWorkspaceQuery {
    workspace_id: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceQuery {
    workspace_id: i32,
}

#[derive(Debug, Deserialize)]
pub struct GatewayKeyCreateRequest {
    workspace_id: i32,
    name: String,
    scopes: Vec<String>,
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
struct GatewayKeyCreateResponse {
    id: i64,
    name: String,
    key: String,
    scopes: Vec<String>,
}

pub async fn list_gateway_keys(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<OptionalWorkspaceQuery>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    match query.workspace_id {
        Some(ws_id) => {
            if let Err(err) = enforce_workspace_membership(&state.pool, &claims, ws_id).await {
                return err.into_response();
            }
        }
        None => {
            if !repo::is_global_admin(&claims) {
                return fail(StatusCode::FORBIDDEN, "Admin role required");
            }
        }
    }
    match repo::list_gateway_keys(&state.pool, query.workspace_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

pub async fn create_gateway_key(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Json(body): Json<GatewayKeyCreateRequest>,
) -> Response {
    let membership =
        match enforce_workspace_role(&state.pool, &claims, body.workspace_id, &["owner", "admin"])
            .await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    if body.name.trim().is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "name is required");
    }
    if body.scopes.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "at least one scope is required",
        );
    }
    let raw = generate_raw_key();
    let key_hash = hash_key(&raw);
    match repo::create_gateway_key(
        &state.pool,
        body.workspace_id,
        body.name.trim(),
        &key_hash,
        &body.scopes,
        body.expires_at,
    )
    .await
    {
        Ok(id) => {
            audit_workspace(
                &state.pool,
                body.workspace_id,
                Some(membership.user_identity_id),
                "GATEWAY_KEY_CREATED",
                "gateway_api_key",
                Some(id.to_string()),
                json!({ "name": body.name.trim(), "scopes": body.scopes }),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(GatewayKeyCreateResponse {
                    id,
                    name: body.name,
                    key: raw,
                    scopes: body.scopes,
                }),
            )
                .into_response()
        }
        Err(err) => db_error(err),
    }
}

pub async fn revoke_gateway_key(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(key_id): Path<i32>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let workspace_id = match repo::get_gateway_key_workspace(&state.pool, key_id).await {
        Ok(Some(ws_id)) => ws_id,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Gateway key not found"),
        Err(err) => return db_error(err),
    };
    let membership =
        match enforce_workspace_role(&state.pool, &claims, workspace_id, &["owner", "admin"]).await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    match repo::revoke_gateway_key(&state.pool, key_id).await {
        Ok(true) => {
            audit_workspace(
                &state.pool,
                workspace_id,
                Some(membership.user_identity_id),
                "GATEWAY_KEY_REVOKED",
                "gateway_api_key",
                Some(key_id.to_string()),
                json!({}),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Gateway key not found"),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct PaginatedWorkspaceQuery {
    workspace_id: i32,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

fn default_limit() -> i64 {
    50
}

pub async fn list_usage(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<PaginatedWorkspaceQuery>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = enforce_workspace_membership(&state.pool, &claims, query.workspace_id).await {
        return err.into_response();
    }
    let limit = query.limit.clamp(1, 100);
    let offset = query.offset.max(0);
    match repo::list_usage_events(&state.pool, query.workspace_id, limit, offset).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Serialize)]
struct DashboardSummaryResponse {
    provider_count: i64,
    account_count: i64,
    usage_event_count: i64,
    active_gateway_key_count: i64,
    input_tokens: i64,
    output_tokens: i64,
    estimated_cost: f64,
}

pub async fn summary(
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
    match repo::usage_summary(&state.pool, query.workspace_id).await {
        Ok(s) => Json(DashboardSummaryResponse {
            provider_count: s.provider_count,
            account_count: s.account_count,
            usage_event_count: s.usage_event_count,
            active_gateway_key_count: s.active_gateway_key_count,
            input_tokens: s.input_tokens,
            output_tokens: s.output_tokens,
            estimated_cost: s.estimated_cost,
        })
        .into_response(),
        Err(err) => db_error(err),
    }
}

#[derive(Serialize)]
struct QuotaResponse {
    source: String,
    status: String,
    quota: f64,
    used: i64,
    limit: u64,
    reset_at: DateTime<Utc>,
}

pub async fn quota(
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
    let window = quota_window();
    let limit = quota_limit();
    let since = Utc::now() - chrono::Duration::from_std(window).unwrap_or_default();
    let used = repo::usage_count_since(&state.pool, query.workspace_id, since)
        .await
        .unwrap_or(0);
    let remaining = (limit as i64 - used).max(0);
    Json(QuotaResponse {
        source: "RUST_GATEWAY".to_string(),
        status: if remaining > 0 { "ACTIVE" } else { "EXHAUSTED" }.to_string(),
        quota: remaining as f64,
        used,
        limit,
        reset_at: Utc::now() + chrono::Duration::from_std(window).unwrap_or_default(),
    })
    .into_response()
}

pub async fn activity(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<PaginatedWorkspaceQuery>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = enforce_workspace_role(
        &state.pool,
        &claims,
        query.workspace_id,
        &["owner", "admin", "auditor"],
    )
    .await
    {
        return err.into_response();
    }
    let limit = query.limit.clamp(1, 100);
    let offset = query.offset.max(0);
    match repo::list_activity(&state.pool, query.workspace_id, limit, offset).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}

// ── Usage Analytics endpoint ─────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct UsageAnalyticsQuery {
    workspace_id: i32,
    /// Number of trailing calendar days to include (default 7, max 90).
    #[serde(default = "default_analytics_days")]
    days: i64,
}

fn default_analytics_days() -> i64 {
    7
}

/// `GET /api/ai-hub/usage/analytics?workspace_id=&days=`
///
/// Returns per-day × per-provider × per-model aggregates: request count,
/// input/output tokens, and estimated cost. Useful for dashboard charts.
pub async fn usage_analytics(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<UsageAnalyticsQuery>,
) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = enforce_workspace_membership(&state.pool, &claims, query.workspace_id).await {
        return err.into_response();
    }
    let days = query.days.clamp(1, 90);
    match repo::usage_analytics(&state.pool, query.workspace_id, days).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => db_error(err),
    }
}
