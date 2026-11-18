//! Active provider-account health probe endpoint (`POST /api/ai-hub/accounts/:id/health`).

use crate::admin::accounts::authorize_account_admin;
use crate::admin::{audit_workspace, db_error, fail, AiHubAdminState};
use crate::error::ProviderError;
use crate::provider::LlmProvider;
use crate::registry;
use crate::repo;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use std::time::{Duration, Instant};

#[derive(Serialize)]
struct AccountHealthResponse {
    account_id: i32,
    provider_id: i32,
    provider_key: String,
    state: String,
    credential_status: String,
    healthy: bool,
    latency_ms: u128,
    detail: Option<String>,
    checked_at: DateTime<Utc>,
}

/// Execute an active `/models` probe against `client` and map to `(account_state, cred_status, healthy, detail)`.
pub async fn probe_provider_health(
    client: &dyn LlmProvider,
) -> (&'static str, &'static str, bool, Option<String>) {
    let probe = tokio::time::timeout(Duration::from_secs(10), client.list_models()).await;
    match probe {
        Ok(Ok(_)) => ("AVAILABLE", "VALID", true, None),
        Ok(Err(ProviderError::Authentication(msg))) => ("DISABLED", "INVALID", false, Some(msg)),
        Ok(Err(ProviderError::RateLimited(msg))) => ("COOLDOWN", "VALID", false, Some(msg)),
        Ok(Err(err)) => ("COOLDOWN", "UNKNOWN", false, Some(err.to_string())),
        Err(_) => (
            "COOLDOWN",
            "UNKNOWN",
            false,
            Some("Provider health probe timed out".to_string()),
        ),
    }
}

pub async fn health_check_account(
    State(state): State<AiHubAdminState>,
    headers: HeaderMap,
    Path(account_id): Path<i32>,
) -> Response {
    let (account, has_cred, membership) =
        match authorize_account_admin(&state, &headers, account_id).await {
            Ok(v) => v,
            Err(err) => return err.into_response(),
        };
    let provider = match repo::get_provider(&state.pool, account.provider_id).await {
        Ok(Some(p)) => p,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Provider not found"),
        Err(err) => return db_error(err),
    };

    let started = Instant::now();
    let Some(client) = registry::build_provider(&state.pool, &provider, account.id).await else {
        let _ =
            repo::update_account_health(&state.pool, account.id, "UNKNOWN", Some("MISSING")).await;
        return Json(AccountHealthResponse {
            account_id: account.id,
            provider_id: provider.id,
            provider_key: provider.key,
            state: "UNKNOWN".to_string(),
            credential_status: if has_cred {
                "UNRESOLVABLE".to_string()
            } else {
                "MISSING".to_string()
            },
            healthy: false,
            latency_ms: started.elapsed().as_millis(),
            detail: Some("Credential reference is missing or cannot be resolved".to_string()),
            checked_at: Utc::now(),
        })
        .into_response();
    };

    let (next_state, cred_status, healthy, detail) = probe_provider_health(client.as_ref()).await;
    let latency_ms = started.elapsed().as_millis();

    if let Err(err) =
        repo::update_account_health(&state.pool, account.id, next_state, Some(cred_status)).await
    {
        return db_error(err);
    }

    audit_workspace(
        &state.pool,
        account.workspace_id,
        Some(membership.user_identity_id),
        "ACCOUNT_HEALTH_CHECKED",
        "provider_account",
        Some(account.id.to_string()),
        json!({ "healthy": healthy, "state": next_state, "latency_ms": latency_ms }),
    )
    .await;

    Json(AccountHealthResponse {
        account_id: account.id,
        provider_id: provider.id,
        provider_key: provider.key,
        state: next_state.to_string(),
        credential_status: "CONFIGURED".to_string(),
        healthy,
        latency_ms,
        detail,
        checked_at: Utc::now(),
    })
    .into_response()
}
