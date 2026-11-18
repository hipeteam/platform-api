//! AI Hub admin API (`/api/ai-hub/*`).
//!
//! Authentication accepts both `Authorization: Bearer <jwt>` and the
//! `devnexus_session` HTTP-only cookie via [`core_auth::extract_session_token`].
//! Workspace-scoped operations enforce membership and workspace roles against
//! `ai_hub_workspace_memberships`.

pub mod account_health;
pub mod accounts;
pub mod combos;
pub mod gateway_ops;
pub mod identities;
pub mod playground;
pub mod providers;
pub mod quota_agents;
pub mod quota_resets;
pub mod roles;
pub mod user_quotas;
pub mod users;
pub mod workspace_members;
pub mod workspaces;

use crate::gateway::AiHubState;
use crate::repo::{self, ActivityInput, WorkspaceAuthError, WorkspaceMembershipRow};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
    Json, Router,
};
use core_auth::{extract_session_token, AuthService, SessionClaims};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use std::sync::Arc;

/// Shared state for the AI Gateway admin router.
#[derive(Clone)]
pub struct AiHubAdminState {
    pub pool: PgPool,
    pub auth: Arc<AuthService>,
    pub gateway: AiHubState,
}

impl AiHubAdminState {
    pub fn new(pool: PgPool, auth: Arc<AuthService>) -> Self {
        let gateway = AiHubState::from_env(pool.clone());
        Self {
            pool,
            auth,
            gateway,
        }
    }

    pub fn with_gateway(pool: PgPool, auth: Arc<AuthService>, gateway: AiHubState) -> Self {
        Self {
            pool,
            auth,
            gateway,
        }
    }
}

/// Compact HTTP error wrapper (smaller than `axum::response::Response`).
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        fail(self.0, self.1)
    }
}

/// Build the admin router (`/api/ai-hub/*`).
pub fn router(state: AiHubAdminState) -> Router {
    Router::new()
        .route("/api/ai-hub/auth/me", get(auth_me))
        .route(
            "/api/ai-hub/providers",
            get(providers::list_providers).post(providers::create_provider),
        )
        .route(
            "/api/ai-hub/providers/seed-presets",
            post(providers::seed_presets),
        )
        .route(
            "/api/ai-hub/providers/:provider_id",
            put(providers::update_provider)
                .patch(providers::update_provider)
                .delete(providers::delete_provider),
        )
        .route(
            "/api/ai-hub/providers/:provider_id/models",
            get(providers::list_provider_models),
        )
        .route(
            "/api/ai-hub/providers/:provider_id/models/:model_key",
            put(providers::upsert_provider_model).delete(providers::delete_provider_model),
        )
        .route(
            "/api/ai-hub/combos",
            get(combos::list_combos).post(combos::create_combo),
        )
        .route(
            "/api/ai-hub/combos/:id",
            put(combos::update_combo)
                .patch(combos::update_combo)
                .delete(combos::delete_combo),
        )
        .route(
            "/api/ai-hub/playground/chat",
            post(playground::playground_chat),
        )
        .route(
            "/api/ai-hub/accounts",
            get(accounts::list_accounts).post(accounts::create_account),
        )
        .route(
            "/api/ai-hub/accounts/:id",
            put(accounts::update_account)
                .patch(accounts::update_account)
                .delete(accounts::delete_account),
        )
        .route(
            "/api/ai-hub/accounts/:id/health",
            post(account_health::health_check_account),
        )
        .route(
            "/api/ai-hub/routing",
            get(providers::list_routing).put(providers::set_routing),
        )
        .route(
            "/api/ai-hub/gateway-keys",
            get(gateway_ops::list_gateway_keys).post(gateway_ops::create_gateway_key),
        )
        .route(
            "/api/ai-hub/gateway-keys/:id",
            delete(gateway_ops::revoke_gateway_key),
        )
        .route(
            "/api/ai-hub/gateway-keys/:id/revoke",
            post(gateway_ops::revoke_gateway_key),
        )
        .route("/api/ai-hub/usage", get(gateway_ops::list_usage))
        .route(
            "/api/ai-hub/usage/analytics",
            get(gateway_ops::usage_analytics),
        )
        .route("/api/ai-hub/summary", get(gateway_ops::summary))
        .route("/api/ai-hub/quota", get(gateway_ops::quota))
        .route("/api/ai-hub/activity", get(gateway_ops::activity))
        .route(
            "/api/ai-hub/roles",
            get(roles::list_roles).post(roles::create_role),
        )
        .route(
            "/api/ai-hub/roles/:id",
            put(roles::update_role)
                .patch(roles::update_role)
                .delete(roles::delete_role),
        )
        .route(
            "/api/ai-hub/users",
            get(users::list_users).post(users::create_user),
        )
        .route("/api/ai-hub/users/:id", patch_put_delete_user())
        .route(
            "/api/ai-hub/users/:id/reset-game",
            post(users::reset_user_game),
        )
        .route(
            "/api/ai-hub/user-identities",
            get(identities::list_user_identities).post(identities::create_user_identity),
        )
        .route(
            "/api/ai-hub/workspaces",
            get(workspaces::list_workspaces).post(workspaces::create_workspace),
        )
        .route(
            "/api/ai-hub/workspaces/:id",
            get(workspaces::get_workspace)
                .put(workspaces::update_workspace)
                .patch(workspaces::update_workspace)
                .delete(workspaces::delete_workspace),
        )
        .route(
            "/api/ai-hub/workspaces/:id/members",
            get(workspace_members::list_workspace_members)
                .post(workspace_members::add_workspace_member),
        )
        .route(
            "/api/ai-hub/workspaces/:id/members/:member_id",
            put(workspace_members::update_workspace_member)
                .patch(workspace_members::update_workspace_member)
                .delete(workspace_members::delete_workspace_member),
        )
        .route(
            "/api/ai-hub/platform-quota-resets",
            get(quota_resets::list_quota_resets).post(quota_resets::create_quota_reset),
        )
        .route(
            "/api/ai-hub/platform-quota-resets/:platform_key",
            put(quota_resets::upsert_quota_reset).delete(quota_resets::delete_quota_reset),
        )
        .route(
            "/api/ai-hub/quota-resets",
            get(quota_resets::list_quota_resets).post(quota_resets::create_quota_reset),
        )
        .route(
            "/api/ai-hub/quota-resets/:platform_key",
            put(quota_resets::upsert_quota_reset).delete(quota_resets::delete_quota_reset),
        )
        .route(
            "/api/ai-hub/user-quotas",
            get(user_quotas::list_user_quotas).post(user_quotas::create_user_quota),
        )
        .route(
            "/api/ai-hub/user-quotas/rollover-resets",
            post(user_quotas::rollover_user_quotas),
        )
        .route(
            "/api/ai-hub/user-quotas/passive-sync",
            post(quota_agents::passive_sync_user_quota),
        )
        .route(
            "/api/ai-hub/user-quotas/agent-sync",
            post(quota_agents::ingest_agent_sync),
        )
        .route(
            "/api/ai-hub/quota-agent/sync",
            post(quota_agents::ingest_agent_sync),
        )
        .route(
            "/api/ai-hub/user-quotas/:id",
            put(user_quotas::update_user_quota)
                .patch(user_quotas::update_user_quota)
                .delete(user_quotas::delete_user_quota),
        )
        .route(
            "/api/ai-hub/user-quotas/:id/agent-token",
            post(quota_agents::create_agent_token).delete(quota_agents::revoke_agent_token),
        )
        .with_state(state)
}

fn patch_put_delete_user() -> axum::routing::MethodRouter<AiHubAdminState> {
    axum::routing::patch(users::update_user)
        .put(users::update_user)
        .delete(users::delete_user)
}

pub(crate) fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(serde_json::json!({ "detail": message.into() })),
    )
        .into_response()
}

pub(crate) fn db_error(err: sqlx::Error) -> Response {
    fail(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("db error: {err}"),
    )
}

pub(crate) fn db_api_error(err: sqlx::Error) -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("db error: {err}"),
    )
}

/// Any valid session via `Authorization: Bearer` or `devnexus_session` cookie.
pub(crate) fn require_identity(
    state: &AiHubAdminState,
    headers: &HeaderMap,
) -> Result<SessionClaims, ApiError> {
    let token = extract_session_token(headers)
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Not authenticated".to_string()))?;
    state.auth.validate_session_token(&token).map_err(|_| {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "Invalid or expired token".to_string(),
        )
    })
}

/// Global admin/owner session (`admin`, `owner`, or `ai_hub:admin` scope).
pub(crate) fn require_admin(
    state: &AiHubAdminState,
    headers: &HeaderMap,
) -> Result<SessionClaims, ApiError> {
    let claims = require_identity(state, headers)?;
    if !repo::is_global_admin(&claims) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Admin role required".to_string(),
        ));
    }
    Ok(claims)
}

pub struct AuthenticatedIdentity(pub SessionClaims);
pub struct AuthenticatedAdmin(pub SessionClaims);
pub struct QuotaAgentToken(pub String);

#[axum::async_trait]
impl axum::extract::FromRequestParts<AiHubAdminState> for AuthenticatedIdentity {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &AiHubAdminState,
    ) -> Result<Self, Self::Rejection> {
        require_identity(state, &parts.headers).map(Self)
    }
}

#[axum::async_trait]
impl axum::extract::FromRequestParts<AiHubAdminState> for AuthenticatedAdmin {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &AiHubAdminState,
    ) -> Result<Self, Self::Rejection> {
        require_admin(state, &parts.headers).map(Self)
    }
}

#[axum::async_trait]
impl axum::extract::FromRequestParts<AiHubAdminState> for QuotaAgentToken {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        _state: &AiHubAdminState,
    ) -> Result<Self, Self::Rejection> {
        let raw_token = extract_session_token(&parts.headers).ok_or_else(|| {
            ApiError(
                StatusCode::UNAUTHORIZED,
                "Quota agent pairing token required.".to_string(),
            )
        })?;
        if !raw_token.starts_with("qsync_") {
            return Err(ApiError(
                StatusCode::UNAUTHORIZED,
                "Quota agent pairing token is invalid.".to_string(),
            ));
        }
        Ok(Self(raw_token))
    }
}

fn map_workspace_auth_error(err: WorkspaceAuthError) -> ApiError {
    match err {
        WorkspaceAuthError::NotFound => {
            ApiError(StatusCode::NOT_FOUND, "Workspace not found".to_string())
        }
        WorkspaceAuthError::Forbidden => {
            ApiError(StatusCode::FORBIDDEN, "Workspace access denied".to_string())
        }
        WorkspaceAuthError::InsufficientRole => ApiError(
            StatusCode::FORBIDDEN,
            "Insufficient workspace role".to_string(),
        ),
        WorkspaceAuthError::Db(e) => db_api_error(e),
    }
}

pub(crate) async fn enforce_workspace_membership(
    pool: &PgPool,
    claims: &SessionClaims,
    workspace_id: i32,
) -> Result<WorkspaceMembershipRow, ApiError> {
    repo::check_workspace_membership(pool, claims, workspace_id)
        .await
        .map_err(map_workspace_auth_error)
}

pub(crate) async fn enforce_workspace_role(
    pool: &PgPool,
    claims: &SessionClaims,
    workspace_id: i32,
    allowed_roles: &[&str],
) -> Result<WorkspaceMembershipRow, ApiError> {
    repo::require_workspace_role(pool, claims, workspace_id, allowed_roles)
        .await
        .map_err(map_workspace_auth_error)
}

pub(crate) async fn audit_workspace(
    pool: &PgPool,
    workspace_id: i32,
    actor_user_identity_id: Option<i32>,
    action: &str,
    resource_type: &str,
    resource_id: Option<String>,
    metadata: Value,
) {
    repo::record_activity_best_effort(
        pool,
        &ActivityInput {
            workspace_id,
            actor_user_identity_id,
            action: action.to_string(),
            resource_type: resource_type.to_string(),
            resource_id,
            request_id: None,
            metadata,
        },
    )
    .await;
}

pub(crate) async fn audit_global(
    pool: &PgPool,
    claims: &SessionClaims,
    action: &str,
    resource_type: &str,
    resource_id: Option<String>,
    metadata: Value,
) {
    let Some(ws_id) = repo::first_active_workspace_id(pool).await else {
        return;
    };
    let mut meta = metadata;
    if let Value::Object(ref mut map) = meta {
        map.insert("actor_sub".to_string(), Value::String(claims.sub.clone()));
    }
    audit_workspace(pool, ws_id, None, action, resource_type, resource_id, meta).await;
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
        Err(err) => return err.into_response(),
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
