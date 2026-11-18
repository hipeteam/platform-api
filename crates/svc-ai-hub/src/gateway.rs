//! OpenAI-compatible gateway router (`/v1/models`, `/v1/chat/completions`).

use crate::breaker::CircuitBreaker;
use crate::gateway_stream::{
    compute_estimated_cost, estimate_prompt_tokens, record_usage_and_activity,
    tracked_sse_response, GatewayAuditParams, PgPoolMetricsSink, StreamMetadata, StreamMetricsSink,
};
use crate::provider::{ChatRequest, ModelInfo};
use crate::quota::QuotaTracker;
use crate::registry;
use crate::repo::{self, Provider};
use crate::routing::{RoutingMode, RoutingState};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const REQUIRED_SCOPE: &str = "gateway:invoke";

/// Shared AI Hub gateway state.
#[derive(Clone)]
pub struct AiHubState {
    pub pool: PgPool,
    pub breakers: Arc<CircuitBreaker>,
    pub quotas: Arc<QuotaTracker>,
    pub routing: Arc<RoutingState>,
    /// Max requests allowed per workspace within [`Self::quota_window`].
    pub quota_limit: u64,
    /// Rolling quota window.
    pub quota_window: Duration,
}

impl AiHubState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            breakers: Arc::new(CircuitBreaker::new(5, Duration::from_secs(60))),
            quotas: Arc::new(QuotaTracker::new(1_000, Duration::from_secs(86_400))),
            routing: Arc::new(RoutingState::new()),
            quota_limit: 1_000,
            quota_window: Duration::from_secs(86_400),
        }
    }

    /// Build state reading quota overrides from the environment
    /// (`AI_HUB_QUOTA_PER_DAY`, `AI_HUB_QUOTA_WINDOW_SECS`).
    pub fn from_env(pool: PgPool) -> Self {
        let quota_limit = std::env::var("AI_HUB_QUOTA_PER_DAY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1_000);
        let quota_window_secs = std::env::var("AI_HUB_QUOTA_WINDOW_SECS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(86_400);
        Self {
            pool,
            breakers: Arc::new(CircuitBreaker::new(5, Duration::from_secs(60))),
            quotas: Arc::new(QuotaTracker::new(
                quota_limit,
                Duration::from_secs(quota_window_secs),
            )),
            routing: Arc::new(RoutingState::new()),
            quota_limit,
            quota_window: Duration::from_secs(quota_window_secs.max(1)),
        }
    }
}

#[derive(Serialize)]
struct ModelsResponse {
    object: String,
    data: Vec<ModelInfo>,
}

pub fn router(state: AiHubState) -> Router {
    Router::new()
        .route("/v1/models", get(list_models))
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(state)
}

fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(json!({ "error": { "message": message.into(), "type": status.canonical_reason().unwrap_or("error") } })),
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

fn extract_request_id(headers: &HeaderMap) -> String {
    headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 120)
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string())
}

fn hash_key(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

async fn authenticate(
    state: &AiHubState,
    headers: &HeaderMap,
) -> Result<i32, (StatusCode, String)> {
    let raw = bearer_token(headers)
        .filter(|token| token.starts_with("aikh_"))
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "Gateway authentication required".to_string(),
            )
        })?;
    let record = repo::find_gateway_key(&state.pool, &hash_key(raw))
        .await
        .map_err(|err| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("auth store error: {err}"),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "Invalid or inactive gateway key".to_string(),
            )
        })?;
    if !record.is_active(Some(REQUIRED_SCOPE), Utc::now()) {
        return Err((
            StatusCode::UNAUTHORIZED,
            "Invalid or inactive gateway key".to_string(),
        ));
    }
    Ok(record.workspace_id)
}

async fn providers_for_model(state: &AiHubState, model: &str) -> Vec<Provider> {
    let providers = repo::list_enabled_providers(&state.pool)
        .await
        .unwrap_or_default();
    let catalog = repo::catalog_models_by_provider(&state.pool)
        .await
        .unwrap_or_default();
    providers
        .into_iter()
        .filter(|provider| {
            provider.advertised_models().iter().any(|m| m == model)
                || catalog
                    .get(&provider.id)
                    .map(|keys| keys.iter().any(|m| m == model))
                    .unwrap_or(false)
        })
        .collect()
}

async fn list_models(State(state): State<AiHubState>, headers: HeaderMap) -> Response {
    if let Err((status, message)) = authenticate(&state, &headers).await {
        return error_response(status, message);
    }
    let providers = repo::list_enabled_providers(&state.pool)
        .await
        .unwrap_or_default();
    let catalog = repo::catalog_models_by_provider(&state.pool)
        .await
        .unwrap_or_default();
    let mut data = Vec::new();
    for provider in &providers {
        let advertised = provider.advertised_models();
        for id in &advertised {
            data.push(ModelInfo {
                id: id.clone(),
                object: "model".to_string(),
                owned_by: provider.key.clone(),
            });
        }
        if let Some(keys) = catalog.get(&provider.id) {
            for id in keys {
                if !advertised.contains(id) {
                    data.push(ModelInfo {
                        id: id.clone(),
                        object: "model".to_string(),
                        owned_by: provider.key.clone(),
                    });
                }
            }
        }
    }
    Json(ModelsResponse {
        object: "list".to_string(),
        data,
    })
    .into_response()
}

async fn chat_completions(
    State(state): State<AiHubState>,
    headers: HeaderMap,
    Json(request): Json<ChatRequest>,
) -> Response {
    let workspace_id = match authenticate(&state, &headers).await {
        Ok(workspace_id) => workspace_id,
        Err((status, message)) => return error_response(status, message),
    };
    let request_id = extract_request_id(&headers);

    let since = Utc::now() - chrono::Duration::from_std(state.quota_window).unwrap_or_default();
    let used = repo::usage_count_since(&state.pool, workspace_id, since)
        .await
        .unwrap_or(0);
    if used as u64 >= state.quota_limit {
        return error_response(StatusCode::TOO_MANY_REQUESTS, "Quota exceeded");
    }

    let chain = providers_for_model(&state, &request.model).await;
    if chain.is_empty() {
        return error_response(StatusCode::NOT_FOUND, "Model not found");
    }

    let mut last_error = "All providers failed".to_string();

    for provider in &chain {
        if !state.breakers.allow(provider.id) {
            last_error = "Provider circuit open".to_string();
            continue;
        }
        let accounts = repo::list_accounts(&state.pool, provider.id, workspace_id)
            .await
            .unwrap_or_default();
        if accounts.is_empty() {
            last_error = "No enabled account for provider".to_string();
            continue;
        }
        let policy = repo::get_routing_policy(&state.pool, workspace_id, provider.id)
            .await
            .ok()
            .flatten();
        let mode = policy
            .as_ref()
            .map(|p| RoutingMode::parse(&p.mode))
            .unwrap_or(RoutingMode::Manual);
        let allow_fallback = policy.as_ref().map(|p| p.allow_fallback).unwrap_or(false);
        let usage = repo::account_usage(&state.pool, provider.id)
            .await
            .unwrap_or_default();
        let account_ids: Vec<i32> = accounts.iter().map(|a| a.id).collect();
        let account_id =
            match state
                .routing
                .select(mode, workspace_id, provider.id, &account_ids, None, &usage)
            {
                Some(id) => id,
                None => {
                    last_error = "No routable account".to_string();
                    continue;
                }
            };
        let client = match registry::build_provider(&state.pool, provider, account_id).await {
            Some(client) => client,
            None => {
                last_error = "Missing provider credentials".to_string();
                continue;
            }
        };
        let pricing = repo::get_model_pricing(&state.pool, provider.id, &request.model).await;

        if request.stream {
            match client.stream(&request).await {
                Ok(stream) => {
                    let sink: Arc<dyn StreamMetricsSink> = Arc::new(PgPoolMetricsSink {
                        pool: state.pool.clone(),
                    });
                    let meta = StreamMetadata {
                        workspace_id,
                        provider_id: provider.id,
                        account_id,
                        model: request.model.clone(),
                        request_id,
                        prompt_tokens_fallback: estimate_prompt_tokens(&request.messages),
                        pricing,
                    };
                    return tracked_sse_response(stream, state.breakers.clone(), sink, meta);
                }
                Err(err) => {
                    state.breakers.record_failure(provider.id);
                    let msg = err.to_string();
                    record_usage_and_activity(
                        &state.pool,
                        GatewayAuditParams {
                            workspace_id,
                            provider_id: provider.id,
                            account_id,
                            model: &request.model,
                            request_id: &request_id,
                            status: "FAILED",
                            input_tokens: None,
                            output_tokens: None,
                            estimated_cost: None,
                            stream: true,
                            error_detail: Some(&msg),
                        },
                    )
                    .await;
                    last_error = msg;
                    if !err.is_retryable() || !allow_fallback {
                        return error_response(StatusCode::BAD_GATEWAY, last_error);
                    }
                }
            }
        } else {
            match client.complete(&request).await {
                Ok(response) => {
                    state.breakers.record_success(provider.id);
                    let in_tok = response.usage.prompt_tokens as i32;
                    let out_tok = response.usage.completion_tokens as i32;
                    let cost = compute_estimated_cost(in_tok, out_tok, pricing);
                    record_usage_and_activity(
                        &state.pool,
                        GatewayAuditParams {
                            workspace_id,
                            provider_id: provider.id,
                            account_id,
                            model: &request.model,
                            request_id: &request_id,
                            status: "COMPLETED",
                            input_tokens: Some(in_tok),
                            output_tokens: Some(out_tok),
                            estimated_cost: cost,
                            stream: false,
                            error_detail: None,
                        },
                    )
                    .await;
                    return Json(response).into_response();
                }
                Err(err) => {
                    state.breakers.record_failure(provider.id);
                    let msg = err.to_string();
                    record_usage_and_activity(
                        &state.pool,
                        GatewayAuditParams {
                            workspace_id,
                            provider_id: provider.id,
                            account_id,
                            model: &request.model,
                            request_id: &request_id,
                            status: "FAILED",
                            input_tokens: None,
                            output_tokens: None,
                            estimated_cost: None,
                            stream: false,
                            error_detail: Some(&msg),
                        },
                    )
                    .await;
                    last_error = msg;
                    if !err.is_retryable() || !allow_fallback {
                        return error_response(StatusCode::BAD_GATEWAY, last_error);
                    }
                }
            }
        }
    }

    error_response(StatusCode::BAD_GATEWAY, last_error)
}
