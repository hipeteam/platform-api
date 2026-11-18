//! Endpoints for pairing tokens and passive quota sync ingestion (`/agent-token`, `/agent-sync`).

use crate::admin::user_quotas::{is_valid_platform_key, normalize_windows, UserQuotaWindowInput};
use crate::admin::{
    audit_global, db_error, fail, require_admin, AiHubAdminState, AuthenticatedAdmin,
    QuotaAgentToken,
};
use crate::repo::{self, AgentSyncOutcome, AgentSyncUpdate};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Duration, Utc};
use core_auth::hash_token_sha256;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub async fn create_agent_token(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(quota_id): Path<i32>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    let record = match repo::get_user_quota(&state.pool, quota_id).await {
        Ok(Some(r)) => r,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "User quota record not found."),
        Err(err) => return db_error(err),
    };
    if !matches!(record.platform_key.as_str(), "codex" | "copilot") {
        return fail(
            StatusCode::CONFLICT,
            "Automatic collection is currently available for Codex and Copilot only.",
        );
    }
    let raw_token = format!(
        "qsync_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let token_hash = hash_token_sha256(&raw_token);
    if let Err(err) = repo::upsert_quota_agent_token(&state.pool, quota_id, &token_hash).await {
        return db_error(err);
    }
    audit_global(
        &state.pool,
        &claims,
        "USER_QUOTA_AGENT_TOKEN_CREATED",
        "user_quota_agent",
        Some(quota_id.to_string()),
        json!({ "platform_key": record.platform_key }),
    )
    .await;
    Json(json!({ "pairing_token": raw_token, "quota_id": quota_id })).into_response()
}

pub async fn revoke_agent_token(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(quota_id): Path<i32>,
) -> Response {
    let claims = match require_admin(&state, &headers) {
        Ok(c) => c,
        Err(err) => return err.into_response(),
    };
    if let Err(err) = repo::revoke_quota_agent_token(&state.pool, quota_id).await {
        return db_error(err);
    }
    audit_global(
        &state.pool,
        &claims,
        "USER_QUOTA_AGENT_TOKEN_REVOKED",
        "user_quota_agent",
        Some(quota_id.to_string()),
        json!({}),
    )
    .await;
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Debug, Deserialize)]
pub struct AgentSyncPayload {
    #[serde(alias = "platform_key")]
    provider: String,
    account_email: Option<String>,
    plan_tier: Option<String>,
    #[serde(alias = "quota_windows")]
    windows: Vec<UserQuotaWindowInput>,
    #[serde(default = "default_collector_version")]
    collector_version: String,
}

fn default_collector_version() -> String {
    "unknown".to_string()
}

pub async fn ingest_agent_sync(
    State(state): State<AiHubAdminState>,
    QuotaAgentToken(raw_token): QuotaAgentToken,
    Json(body): Json<AgentSyncPayload>,
) -> Response {
    let provider = body.provider.trim().to_ascii_lowercase();
    if !is_valid_platform_key(&provider) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Invalid provider");
    }
    if body.windows.is_empty() || body.windows.len() > 32 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "windows must contain 1 to 32 entries",
        );
    }
    let norm = match normalize_windows(&body.windows) {
        Ok(n) => n,
        Err(msg) => return fail(StatusCode::UNPROCESSABLE_ENTITY, msg),
    };

    let status = norm
        .min_remaining
        .map(|rem| if rem == 0 { "EXHAUSTED" } else { "ACTIVE" });
    let plan_tier_title = body.plan_tier.as_deref().map(|s| {
        let t = s.trim();
        let mut chars = t.chars();
        match chars.next() {
            Some(first) => {
                first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
            }
            None => String::new(),
        }
    });
    let telemetry = json!({
        "provider": provider,
        "account_email": body.account_email,
        "collector_version": body.collector_version,
        "observed_at": Utc::now().to_rfc3339(),
        "windows": norm.windows_json,
    });

    let token_hash = hash_token_sha256(&raw_token);
    let update = AgentSyncUpdate {
        token_hash: &token_hash,
        provider: &provider,
        account_email: body.account_email.as_deref().map(str::trim),
        plan_tier: plan_tier_title.as_deref().filter(|s| !s.is_empty()),
        quota_remaining: norm.min_remaining,
        reset_at: norm.earliest_reset,
        status,
        windows_json: norm.windows_json,
        telemetry_json: telemetry,
    };
    match repo::apply_agent_sync(&state.pool, &update).await {
        Ok(AgentSyncOutcome::Ok {
            quota_id,
            observed_at,
        }) => Json(json!({
            "ok": true,
            "quota_id": quota_id,
            "observed_at": observed_at.to_rfc3339(),
        }))
        .into_response(),
        Ok(AgentSyncOutcome::Unauthorized) => fail(
            StatusCode::UNAUTHORIZED,
            "Quota agent pairing token is invalid or revoked.",
        ),
        Ok(AgentSyncOutcome::PlatformMismatch) => fail(
            StatusCode::CONFLICT,
            "Quota agent does not match the linked platform.",
        ),
        Err(err) => db_error(err),
    }
}

#[derive(Debug, Deserialize)]
pub struct PassiveSyncPayload {
    platform_key: String,
    account_name: String,
    remaining_requests: Option<i32>,
    remaining_tokens: Option<i32>,
    reset_seconds: Option<i64>,
    #[serde(default = "default_active_status")]
    status: String,
}

fn default_active_status() -> String {
    "ACTIVE".to_string()
}

pub async fn passive_sync_user_quota(
    State(state): State<AiHubAdminState>,
    _admin: AuthenticatedAdmin,
    Json(body): Json<PassiveSyncPayload>,
) -> Response {
    let platform_key = body.platform_key.trim().to_ascii_lowercase();
    let account_name = body.account_name.trim();
    if !is_valid_platform_key(&platform_key) || account_name.is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid platform_key or account_name",
        );
    }
    let (quota_remaining, quota_unit) = if let Some(req) = body.remaining_requests {
        (Some(req), "requests")
    } else if let Some(tok) = body.remaining_tokens {
        (Some(tok), "tokens")
    } else {
        (None, "requests")
    };
    let reset_at = body
        .reset_seconds
        .map(|secs| Utc::now() + Duration::seconds(secs.max(0)));

    match repo::passive_sync_user_quota(
        &state.pool,
        &platform_key,
        account_name,
        quota_remaining,
        quota_unit,
        reset_at,
        body.status.trim(),
    )
    .await
    {
        Ok(row) => Json(row).into_response(),
        Err(err) => db_error(err),
    }
}
