//! AI Hub admin API (`/api/ai-hub/*`).
//!
//! Admin surface for managing providers, per-provider model catalogs, provider
//! accounts (+ credential references), routing policies, gateway API keys, and
//! for inspecting usage / quota / activity. Authentication reuses the shared
//! [`core_auth::AuthService`] session JWT; read endpoints require any valid
//! session, mutating endpoints require an `admin`/`owner` role.

use crate::repo::{self, Provider, ProviderAccount};
use core_auth::{AuthService, SessionClaims};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Utc};

const QUOTA_DEFAULT_LIMIT: u64 = 1_000;
const QUOTA_DEFAULT_WINDOW_SECS: i64 = 86_400;

/// Shared state for the AI Hub admin router.
#[derive(Clone)]
pub struct AiHubAdminState {
    pub pool: PgPool,
    pub auth: Arc<AuthService>,
}

impl AiHubAdminState {
    pub fn new(pool: PgPool, auth: Arc<AuthService>) -> Self {
        Self { pool, auth }
    }
}

/// Build the admin router (`/api/ai-hub/*`).
pub fn router(state: AiHubAdminState) -> Router {
    Router::new()
        .route("/api/ai-hub/auth/me", get(auth_me))
        .route("/api/ai-hub/providers", get(list_providers))
        .route(
            "/api/ai-hub/providers/:provider_id/models",
            get(list_provider_models),
        )
        .route(
            "/api/ai-hub/providers/:provider_id/models/:model_key",
            put(upsert_provider_model).delete(delete_provider_model),
        )
        .route(
            "/api/ai-hub/accounts",
            get(list_accounts).post(create_account),
        )
        .route("/api/ai-hub/routing", get(list_routing).put(set_routing))
        .route("/api/ai-hub/gateway-keys", post(create_gateway_key))
        .route("/api/ai-hub/usage", get(list_usage))
        .route("/api/ai-hub/summary", get(summary))
        .route("/api/ai-hub/quota", get(quota))
        .route("/api/ai-hub/activity", get(activity))
        .with_state(state)
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(serde_json::json!({ "detail": message.into() })),
    )
        .into_response()
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get("authorization")?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") {
        Some(token.trim())
    } else {
        None
    }
}

/// Any valid session (read endpoints).
#[allow(clippy::result_large_err)]
fn require_identity(
    state: &AiHubAdminState,
    headers: &HeaderMap,
) -> Result<SessionClaims, Response> {
    let token =
        bearer_token(headers).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    state
        .auth
        .validate_session_token(token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))
}

/// Admin/owner session (mutating endpoints).
#[allow(clippy::result_large_err)]
fn require_admin(state: &AiHubAdminState, headers: &HeaderMap) -> Result<SessionClaims, Response> {
    let claims = require_identity(state, headers)?;
    let is_admin = claims
        .roles
        .iter()
        .any(|role| role == "admin" || role == "owner");
    if !is_admin {
        return Err(fail(StatusCode::FORBIDDEN, "Admin role required"));
    }
    Ok(claims)
}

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

#[derive(Serialize)]
struct CurrentIdentityResponse {
    issuer: String,
    subject: String,
    email: Option<String>,
    display_name: Option<String>,
    roles: Vec<String>,
    scopes: Vec<String>,
}

async fn auth_me(State(state): State<AiHubAdminState>, headers: HeaderMap) -> Response {
    let claims = match require_identity(&state, &headers) {
        Ok(c) => c,
        Err(resp) => return resp,
    };
    Json(CurrentIdentityResponse {
        issuer: "devnexus-rust".to_string(),
        subject: claims.sub,
        email: claims.email,
        display_name: claims.name,
        roles: claims.roles,
        scopes: claims.scopes,
    })
    .into_response()
}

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

async fn list_providers(State(state): State<AiHubAdminState>, headers: HeaderMap) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
    }
    match repo::list_enabled_providers(&state.pool).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(ProviderResponse::from)
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn list_provider_models(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(provider_id): Path<i32>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
    }
    match repo::provider_exists(&state.pool, provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
        Ok(true) => {}
    }
    match repo::list_provider_models(&state.pool, provider_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct ProviderModelUpsertRequest {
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

async fn upsert_provider_model(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path((provider_id, model_key)): Path<(i32, String)>,
    Json(body): Json<ProviderModelUpsertRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    match repo::provider_exists(&state.pool, provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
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
        Ok(row) => Json(row).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

async fn delete_provider_model(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path((provider_id, model_key)): Path<(i32, String)>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    match repo::delete_provider_model(&state.pool, provider_id, &model_key).await {
        Ok(false) => fail(StatusCode::NOT_FOUND, "Provider model not found"),
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct AccountListQuery {
    workspace_id: i32,
}

#[derive(Serialize)]
struct AccountResponse {
    id: i32,
    workspace_id: i32,
    provider_id: i32,
    name: String,
    state: String,
    enabled: bool,
    credential_status: String,
}

impl AccountResponse {
    fn from(account: ProviderAccount, has_credential: bool) -> Self {
        Self {
            id: account.id,
            workspace_id: account.workspace_id,
            provider_id: account.provider_id,
            name: account.name,
            state: account.state,
            enabled: account.enabled,
            credential_status: if has_credential {
                "CONFIGURED".to_string()
            } else {
                "MISSING".to_string()
            },
        }
    }
}

async fn list_accounts(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<AccountListQuery>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
    }
    let accounts = match repo::list_accounts_by_workspace(&state.pool, query.workspace_id).await {
        Ok(a) => a,
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
    };
    let mut out = Vec::with_capacity(accounts.len());
    for account in accounts {
        let has_credential = repo::account_has_credential(&state.pool, account.id)
            .await
            .unwrap_or(false);
        out.push(AccountResponse::from(account, has_credential));
    }
    Json(out).into_response()
}

#[derive(Debug, Deserialize)]
struct AccountCreateRequest {
    workspace_id: i32,
    provider_id: i32,
    name: String,
    secret_ref: String,
}

async fn create_account(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Json(body): Json<AccountCreateRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    if !(body.secret_ref.starts_with("secret://") || body.secret_ref.starts_with("env://")) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "secret_ref must be a reference (env:// or secret://)",
        );
    }
    match repo::provider_exists(&state.pool, body.provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("db error: {err}"),
            )
        }
        Ok(true) => {}
    }
    match repo::create_account_with_credential(
        &state.pool,
        body.workspace_id,
        body.provider_id,
        &body.name,
        &body.secret_ref,
    )
    .await
    {
        Ok(account) => (
            StatusCode::CREATED,
            Json(AccountResponse::from(account, true)),
        )
            .into_response(),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Account name already exists")
        }
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct WorkspaceQuery {
    workspace_id: i32,
}

async fn list_routing(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
    }
    match repo::list_routing_policies(&state.pool, query.workspace_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct RoutingPolicyRequest {
    workspace_id: i32,
    provider_id: i32,
    mode: String,
    #[serde(default)]
    allow_fallback: bool,
}

async fn set_routing(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Json(body): Json<RoutingPolicyRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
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
        Ok(row) => Json(row).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct GatewayKeyCreateRequest {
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

async fn create_gateway_key(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Json(body): Json<GatewayKeyCreateRequest>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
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
        &body.name,
        &key_hash,
        &body.scopes,
        body.expires_at,
    )
    .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(GatewayKeyCreateResponse {
                id,
                name: body.name,
                key: raw,
                scopes: body.scopes,
            }),
        )
            .into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}

#[derive(Debug, Deserialize)]
struct UsageQuery {
    workspace_id: i32,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

fn default_limit() -> i64 {
    50
}

async fn list_usage(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<UsageQuery>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
    }
    let limit = query.limit.clamp(1, 100);
    let offset = query.offset.max(0);
    match repo::list_usage_events(&state.pool, query.workspace_id, limit, offset).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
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

async fn summary(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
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
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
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

async fn quota(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<WorkspaceQuery>,
) -> Response {
    if let Err(resp) = require_identity(&state, &headers) {
        return resp;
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

#[derive(Debug, Deserialize)]
struct ActivityQuery {
    workspace_id: i32,
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    offset: i64,
}

async fn activity(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Query(query): Query<ActivityQuery>,
) -> Response {
    if let Err(resp) = require_admin(&state, &headers) {
        return resp;
    }
    let limit = query.limit.clamp(1, 100);
    let offset = query.offset.max(0);
    match repo::list_activity(&state.pool, query.workspace_id, limit, offset).await {
        Ok(rows) => Json(rows).into_response(),
        Err(err) => fail(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("db error: {err}"),
        ),
    }
}
