//! Admin endpoints for provider accounts and credential references.

use crate::admin::{
    audit_workspace, db_error, enforce_workspace_membership, enforce_workspace_role, fail,
    require_identity, AiHubAdminState, ApiError, AuthenticatedIdentity,
};
use crate::credentials;
use crate::repo::{self, ProviderAccount};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct WorkspaceQuery {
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

pub async fn list_accounts(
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
    match repo::list_accounts_by_workspace(&state.pool, query.workspace_id).await {
        Ok(rows) => Json(
            rows.into_iter()
                .map(|(account, has_cred)| AccountResponse::from(account, has_cred))
                .collect::<Vec<_>>(),
        )
        .into_response(),
        Err(err) => db_error(err),
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Deserialize)]
pub struct AccountCreateRequest {
    workspace_id: i32,
    provider_id: i32,
    name: String,
    secret_ref: Option<String>,
    #[serde(alias = "secret_value")]
    api_key: Option<String>,
    #[serde(default = "default_true")]
    enabled: bool,
}

async fn resolve_incoming_secret_ref(
    pool: &sqlx::PgPool,
    secret_ref: Option<&str>,
    api_key: Option<&str>,
) -> Result<String, ApiError> {
    if let Some(raw_secret) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(sref) = secret_ref.map(str::trim).filter(|s| !s.is_empty()) {
            match credentials::validate_secret_ref(sref) {
                Ok(credentials::CredentialScheme::NamedSecret(name)) => {
                    return credentials::store_encrypted_secret(pool, name, raw_secret)
                        .await
                        .map_err(|msg| ApiError(StatusCode::INTERNAL_SERVER_ERROR, msg));
                }
                Ok(_) => {
                    return credentials::encrypt_secret(raw_secret).map_err(|msg| {
                        ApiError(StatusCode::UNPROCESSABLE_ENTITY, msg.to_string())
                    });
                }
                Err(msg) => {
                    return Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, msg.to_string()))
                }
            }
        }
        return credentials::encrypt_secret(raw_secret)
            .map_err(|msg| ApiError(StatusCode::UNPROCESSABLE_ENTITY, msg.to_string()));
    }

    let sref = secret_ref
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "secret_ref must be a reference (env:// or secret://)".to_string(),
            )
        })?;
    if let Err(msg) = credentials::validate_secret_ref(sref) {
        return Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, msg.to_string()));
    }
    Ok(sref.to_string())
}

pub async fn create_account(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Json(body): Json<AccountCreateRequest>,
) -> Response {
    let membership =
        match enforce_workspace_role(&state.pool, &claims, body.workspace_id, &["owner", "admin"])
            .await
        {
            Ok(m) => m,
            Err(err) => return err.into_response(),
        };
    let name = body.name.trim();
    if name.is_empty() || name.len() > 255 {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Account name is invalid");
    }
    let resolved_ref = match resolve_incoming_secret_ref(
        &state.pool,
        body.secret_ref.as_deref(),
        body.api_key.as_deref(),
    )
    .await
    {
        Ok(s) => s,
        Err(err) => return err.into_response(),
    };
    match repo::provider_exists(&state.pool, body.provider_id).await {
        Ok(false) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => return db_error(err),
        Ok(true) => {}
    }
    match repo::create_account_with_credential(
        &state.pool,
        body.workspace_id,
        body.provider_id,
        name,
        &resolved_ref,
        body.enabled,
    )
    .await
    {
        Ok(account) => {
            audit_workspace(
                &state.pool,
                account.workspace_id,
                Some(membership.user_identity_id),
                "ACCOUNT_CREATED",
                "provider_account",
                Some(account.id.to_string()),
                json!({ "provider_id": account.provider_id, "name": account.name }),
            )
            .await;
            (
                StatusCode::CREATED,
                Json(AccountResponse::from(account, true)),
            )
                .into_response()
        }
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Account name already exists")
        }
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct AccountUpdateRequest {
    name: Option<String>,
    state: Option<String>,
    enabled: Option<bool>,
    secret_ref: Option<String>,
    #[serde(alias = "secret_value")]
    api_key: Option<String>,
}

fn valid_account_state(state: &str) -> bool {
    matches!(
        state,
        "AVAILABLE" | "BUSY" | "COOLDOWN" | "DISABLED" | "UNKNOWN"
    )
}

pub(crate) async fn authorize_account_admin_claims(
    state: &AiHubAdminState,
    claims: &core_auth::SessionClaims,
    account_id: i32,
) -> Result<(ProviderAccount, bool, repo::WorkspaceMembershipRow), ApiError> {
    let (account, has_cred) = repo::get_account(&state.pool, account_id)
        .await
        .map_err(crate::admin::db_api_error)?
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Account not found".to_string()))?;
    let membership = enforce_workspace_role(
        &state.pool,
        claims,
        account.workspace_id,
        &["owner", "admin"],
    )
    .await?;
    Ok((account, has_cred, membership))
}

pub(crate) async fn authorize_account_admin(
    state: &AiHubAdminState,
    headers: &HeaderMap,
    account_id: i32,
) -> Result<(ProviderAccount, bool, repo::WorkspaceMembershipRow), ApiError> {
    let claims = require_identity(state, headers)?;
    authorize_account_admin_claims(state, &claims, account_id).await
}

pub async fn update_account(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Path(account_id): Path<i32>,
    Json(body): Json<AccountUpdateRequest>,
) -> Response {
    let (_, _, membership) = match authorize_account_admin_claims(&state, &claims, account_id).await
    {
        Ok(v) => v,
        Err(err) => return err.into_response(),
    };

    let next_name = match body.name.as_deref().map(str::trim) {
        Some(n) if n.is_empty() || n.len() > 255 => {
            return fail(StatusCode::UNPROCESSABLE_ENTITY, "Account name is invalid")
        }
        other => other,
    };
    let next_state = match body.state.as_deref().map(|s| s.trim().to_ascii_uppercase()) {
        Some(s) if !valid_account_state(&s) => {
            return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid account state")
        }
        other => other,
    };
    let has_cred_update = body
        .api_key
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        || body
            .secret_ref
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
    let next_secret_ref = if has_cred_update {
        match resolve_incoming_secret_ref(
            &state.pool,
            body.secret_ref.as_deref(),
            body.api_key.as_deref(),
        )
        .await
        {
            Ok(s) => Some(s),
            Err(err) => return err.into_response(),
        }
    } else {
        None
    };

    match repo::update_account(
        &state.pool,
        account_id,
        next_name,
        next_state.as_deref(),
        body.enabled,
        next_secret_ref.as_deref(),
    )
    .await
    {
        Ok(Some((account, has_cred))) => {
            audit_workspace(
                &state.pool,
                account.workspace_id,
                Some(membership.user_identity_id),
                "ACCOUNT_UPDATED",
                "provider_account",
                Some(account.id.to_string()),
                json!({ "name": account.name, "state": account.state, "enabled": account.enabled }),
            )
            .await;
            Json(AccountResponse::from(account, has_cred)).into_response()
        }
        Ok(None) => fail(StatusCode::NOT_FOUND, "Account not found"),
        Err(err) if repo::is_unique_violation(&err) => {
            fail(StatusCode::CONFLICT, "Account name already exists")
        }
        Err(err) => db_error(err),
    }
}

pub async fn delete_account(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(account_id): Path<i32>,
) -> Response {
    let (existing, _, membership) =
        match authorize_account_admin(&state, &headers, account_id).await {
            Ok(v) => v,
            Err(err) => return err.into_response(),
        };
    match repo::delete_account(&state.pool, account_id).await {
        Ok(true) => {
            audit_workspace(
                &state.pool,
                existing.workspace_id,
                Some(membership.user_identity_id),
                "ACCOUNT_DELETED",
                "provider_account",
                Some(account_id.to_string()),
                json!({ "name": existing.name }),
            )
            .await;
            StatusCode::NO_CONTENT.into_response()
        }
        Ok(false) => fail(StatusCode::NOT_FOUND, "Account not found"),
        Err(err) => db_error(err),
    }
}
