//! OpenAI-compatible gateway router (`/v1/*` and `/api/v1/*`, plus Anthropic `/v1/messages`).

use crate::breaker::{AccountCooldownTracker, CircuitBreaker};
use crate::combo_target;
use crate::error::ProviderError;
use crate::gateway_stream::{
    compute_estimated_cost, estimate_prompt_tokens, record_usage_and_activity,
    tracked_sse_response, GatewayAuditParams, PgPoolMetricsSink, StreamMetadata, StreamMetricsSink,
};
use crate::provider::{ChatRequest, ChatResponse, ModelInfo, ProviderStream};
use crate::registry;
use crate::repo::{self, Provider};
use crate::routing::{RoutingMode, RoutingState};
use crate::rpm_tracker::{parse_rpm_limit, RpmTracker};
use crate::token_saver;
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
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const REQUIRED_SCOPE: &str = "gateway:invoke";
const RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(60);
const AUTH_ERROR_COOLDOWN: Duration = Duration::from_secs(300);

/// Shared AI Gateway state.
#[derive(Clone)]
pub struct AiHubState {
    pub pool: PgPool,
    pub breakers: Arc<CircuitBreaker>,
    pub account_cooldowns: Arc<AccountCooldownTracker>,
    pub quotas: Arc<crate::quota::QuotaTracker>,
    pub routing: Arc<RoutingState>,
    /// Sliding-window RPM limiter per provider account.
    pub rpm_tracker: Arc<RpmTracker>,
    /// Max requests allowed per workspace within [`Self::quota_window`].
    pub quota_limit: u64,
    /// Rolling quota window.
    /// NOTE: Quota enforcement uses the DB table `ai_hub_usage_events` as the
    /// authoritative source (via `usage_count_since`) so it stays correct across
    /// process restarts and multiple instances. The in-memory `quotas` field is
    /// retained for future use as an L1 short-circuit cache.
    pub quota_window: Duration,
}

impl AiHubState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            breakers: Arc::new(CircuitBreaker::new(5, Duration::from_secs(60))),
            account_cooldowns: Arc::new(AccountCooldownTracker::new()),
            quotas: Arc::new(crate::quota::QuotaTracker::new(
                1_000,
                Duration::from_secs(86_400),
            )),
            routing: Arc::new(RoutingState::new()),
            rpm_tracker: Arc::new(RpmTracker::new(Duration::from_secs(60))),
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
            account_cooldowns: Arc::new(AccountCooldownTracker::new()),
            quotas: Arc::new(crate::quota::QuotaTracker::new(
                quota_limit,
                Duration::from_secs(quota_window_secs),
            )),
            routing: Arc::new(RoutingState::new()),
            rpm_tracker: Arc::new(RpmTracker::new(Duration::from_secs(60))),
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

pub struct ExecutionSuccess {
    pub response: ChatResponse,
    pub provider_key: String,
    pub account_id: i32,
    pub resolved_model: String,
}

pub fn router(state: AiHubState) -> Router {
    Router::new()
        .route("/v1/models", get(list_models))
        .route("/api/v1/models", get(list_models))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/api/v1/chat/completions", post(chat_completions))
        .route("/v1/messages", post(crate::anthropic::messages_handler))
        .route("/api/v1/messages", post(crate::anthropic::messages_handler))
        .with_state(state)
}

pub(crate) fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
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

fn x_api_key_header(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-api-key")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

pub(crate) fn extract_request_id(headers: &HeaderMap) -> String {
    headers
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 120)
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string())
}

/// Extract client metadata (IP address and user-agent) for audit logging.
pub(crate) fn extract_client_meta(headers: &HeaderMap) -> serde_json::Value {
    let ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        // Take only the first IP if there's a comma-separated list.
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty());
    json!({ "client_ip": ip, "user_agent": ua })
}

fn hash_key(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

pub(crate) async fn authenticate(
    state: &AiHubState,
    headers: &HeaderMap,
) -> Result<i32, (StatusCode, String)> {
    let raw = bearer_token(headers)
        .filter(|token| token.starts_with("aikh_"))
        .or_else(|| x_api_key_header(headers).filter(|token| token.starts_with("aikh_")))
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

fn provider_advertises_model(
    provider: &Provider,
    catalog: &HashMap<i32, Vec<String>>,
    model: &str,
) -> bool {
    provider.advertised_models().iter().any(|m| m == model)
        || catalog
            .get(&provider.id)
            .map(|keys| keys.iter().any(|m| m == model))
            .unwrap_or(false)
}

async fn resolve_execution_targets(
    state: &AiHubState,
    workspace_id: i32,
    requested_model: &str,
) -> Vec<(Provider, String)> {
    let providers = repo::list_enabled_providers(&state.pool)
        .await
        .unwrap_or_default();
    let catalog = repo::catalog_models_by_provider(&state.pool)
        .await
        .unwrap_or_default();

    if let Ok(Some(combo)) =
        repo::find_enabled_combo(&state.pool, workspace_id, requested_model).await
    {
        let mut resolved = Vec::new();
        // Parse targets (plain strings or weighted objects) and order by weight.
        let parsed = combo_target::parse_targets(&combo.targets);
        let ordered_targets = combo_target::weighted_order(&parsed);
        for target in ordered_targets {
            if let Some((prov_key, model_id)) = target.split_once(':') {
                let model_id = model_id.trim();
                if !model_id.is_empty() {
                    if let Some(p) = providers
                        .iter()
                        .find(|p| p.key.eq_ignore_ascii_case(prov_key.trim()))
                    {
                        resolved.push((p.clone(), model_id.to_string()));
                    }
                }
            } else {
                for p in &providers {
                    if provider_advertises_model(p, &catalog, &target) {
                        resolved.push((p.clone(), target.clone()));
                    }
                }
            }
        }
        return resolved;
    }

    let direct: Vec<(Provider, String)> = providers
        .iter()
        .filter(|p| provider_advertises_model(p, &catalog, requested_model))
        .cloned()
        .map(|p| (p, requested_model.to_string()))
        .collect();
    if !direct.is_empty() {
        return direct;
    }

    if let Some((prefix, rest)) = requested_model.split_once('/') {
        let rest = rest.trim();
        if !rest.is_empty() {
            if let Some(provider) = providers
                .into_iter()
                .find(|p| p.key.eq_ignore_ascii_case(prefix.trim()))
            {
                return vec![(provider, rest.to_string())];
            }
        }
    }

    Vec::new()
}

async fn list_models(State(state): State<AiHubState>, headers: HeaderMap) -> Response {
    let workspace_id = match authenticate(&state, &headers).await {
        Ok(ws) => ws,
        Err((status, message)) => return error_response(status, message),
    };
    let providers = repo::list_enabled_providers(&state.pool)
        .await
        .unwrap_or_default();
    let catalog = repo::catalog_models_by_provider(&state.pool)
        .await
        .unwrap_or_default();
    let combos = repo::list_combos(&state.pool, workspace_id)
        .await
        .unwrap_or_default();
    let mut data = Vec::new();
    for combo in combos.into_iter().filter(|c| c.enabled) {
        data.push(ModelInfo {
            id: combo.name,
            object: "model".to_string(),
            owned_by: "ai-gateway-combo".to_string(),
        });
    }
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

async fn prepare_execution(
    state: &AiHubState,
    workspace_id: i32,
    model: &str,
) -> Result<Vec<(Provider, String)>, (StatusCode, String)> {
    let since = Utc::now() - chrono::Duration::from_std(state.quota_window).unwrap_or_default();
    let used = repo::usage_count_since(&state.pool, workspace_id, since)
        .await
        .unwrap_or(0);
    if used as u64 >= state.quota_limit {
        return Err((StatusCode::TOO_MANY_REQUESTS, "Quota exceeded".to_string()));
    }
    let targets = resolve_execution_targets(state, workspace_id, model).await;
    if targets.is_empty() {
        return Err((StatusCode::NOT_FOUND, "Model not found".to_string()));
    }
    Ok(targets)
}

async fn select_account_candidates(
    state: &AiHubState,
    workspace_id: i32,
    provider: &Provider,
    multi_target: bool,
) -> Result<(Vec<i32>, bool), String> {
    if !state.breakers.allow(provider.id) {
        return Err("Provider circuit open".to_string());
    }
    let accounts = repo::list_accounts(&state.pool, provider.id, workspace_id)
        .await
        .unwrap_or_default();
    if accounts.is_empty() {
        return Err("No enabled account for provider".to_string());
    }
    let active_ids: Vec<i32> = accounts
        .iter()
        .map(|a| a.id)
        .filter(|id| state.account_cooldowns.allow(*id))
        .collect();
    if active_ids.is_empty() {
        return Err("All provider accounts in cooldown".to_string());
    }
    // Filter out accounts that are over their declared RPM limit (soft enforcement
    // based on capabilities_json.rpm_limit to avoid predictable 429s).
    let rpm_limit = parse_rpm_limit(&provider.capabilities);
    let active_ids: Vec<i32> = active_ids
        .into_iter()
        .filter(|id| state.rpm_tracker.record_and_check(*id, rpm_limit))
        .collect();
    if active_ids.is_empty() {
        return Err("All provider accounts at RPM limit".to_string());
    }
    // Filter out accounts whose user_quotas record shows exhausted/cooldown status.
    let exhausted = repo::list_exhausted_quota_accounts(&state.pool, provider.id)
        .await
        .unwrap_or_default();
    let active_ids: Vec<i32> = active_ids
        .into_iter()
        .filter(|id| !exhausted.contains(id))
        .collect();
    if active_ids.is_empty() {
        return Err("All provider accounts exhausted (quota)".to_string());
    }
    let policy = repo::get_routing_policy(&state.pool, workspace_id, provider.id)
        .await
        .ok()
        .flatten();
    let mode = policy
        .as_ref()
        .map(|p| RoutingMode::parse(&p.mode))
        .unwrap_or(RoutingMode::Manual);
    let policy_fallback = policy.as_ref().map(|p| p.allow_fallback).unwrap_or(false);
    let allow_failover = policy_fallback || multi_target;
    let usage = repo::account_usage(&state.pool, provider.id)
        .await
        .unwrap_or_default();
    let candidates = state.routing.ordered_candidates(
        mode,
        workspace_id,
        provider.id,
        &active_ids,
        None,
        &usage,
        allow_failover,
    );
    if candidates.is_empty() {
        return Err("No routable account".to_string());
    }
    Ok((candidates, allow_failover))
}

#[allow(clippy::too_many_arguments)]
async fn record_account_failure(
    state: &AiHubState,
    workspace_id: i32,
    provider_id: i32,
    account_id: i32,
    model: &str,
    request_id: &str,
    stream: bool,
    err: &ProviderError,
) -> (String, bool) {
    match err {
        ProviderError::RateLimited(_) => {
            state
                .account_cooldowns
                .cooldown_for(account_id, RATE_LIMIT_COOLDOWN);
            let _ = repo::update_account_health(&state.pool, account_id, "COOLDOWN", Some("VALID"))
                .await;
        }
        ProviderError::Authentication(_) => {
            state
                .account_cooldowns
                .cooldown_for(account_id, AUTH_ERROR_COOLDOWN);
            let _ =
                repo::update_account_health(&state.pool, account_id, "DISABLED", Some("INVALID"))
                    .await;
        }
        _ => {}
    }
    let msg = err.to_string();
    record_usage_and_activity(
        &state.pool,
        GatewayAuditParams {
            workspace_id,
            provider_id,
            account_id,
            model,
            request_id,
            status: "FAILED",
            input_tokens: None,
            output_tokens: None,
            estimated_cost: None,
            stream,
            error_detail: Some(&msg),
            client_meta: None,
        },
    )
    .await;
    let can_failover = err.is_retryable() || matches!(err, ProviderError::Authentication(_));
    (msg, can_failover)
}

pub async fn execute_non_streaming(
    state: &AiHubState,
    workspace_id: i32,
    request_id: &str,
    request: ChatRequest,
) -> Result<ExecutionSuccess, (StatusCode, String)> {
    execute_non_streaming_with_policy(state, workspace_id, request_id, request, false).await
}

fn terminal_provider_error_status(error: &ProviderError) -> StatusCode {
    if matches!(error, ProviderError::RateLimited(_)) {
        StatusCode::TOO_MANY_REQUESTS
    } else {
        StatusCode::BAD_GATEWAY
    }
}

pub async fn execute_non_streaming_with_policy(
    state: &AiHubState,
    workspace_id: i32,
    request_id: &str,
    request: ChatRequest,
    disable_failover: bool,
) -> Result<ExecutionSuccess, (StatusCode, String)> {
    let targets = prepare_execution(state, workspace_id, &request.model).await?;
    let multi_target = targets.len() > 1;
    let mut last_error = "All providers failed".to_string();

    for (provider, target_model) in &targets {
        let (candidates, candidates_allow_failover) =
            match select_account_candidates(state, workspace_id, provider, multi_target).await {
                Ok(v) => v,
                Err(msg) => {
                    last_error = msg;
                    continue;
                }
            };
        let allow_failover = candidates_allow_failover && !disable_failover;
        let pricing = repo::get_model_pricing(&state.pool, provider.id, target_model).await;
        // Context-window enforcement: skip this provider if the request likely
        // exceeds the catalogued context limit (prompt estimate + 500-token output buffer).
        if let Some(ctx_limit) =
            repo::get_model_context_window(&state.pool, provider.id, target_model).await
        {
            let estimated_prompt = estimate_prompt_tokens(&request.messages);
            if estimated_prompt > ctx_limit.saturating_sub(500) {
                last_error = format!(
                    "Estimated prompt ({estimated_prompt} tokens) exceeds context window ({ctx_limit}) for {target_model}"
                );
                tracing::debug!(
                    "ai_hub: context window exceeded for {target_model}, skipping provider {}",
                    provider.key
                );
                continue;
            }
        }
        let mut tried = false;
        let mut all_retryable = true;

        for account_id in candidates {
            let Some(client) = registry::build_provider(&state.pool, provider, account_id).await
            else {
                last_error = "Missing provider credentials".to_string();
                continue;
            };
            tried = true;
            let mut upstream_req = request.clone();
            upstream_req.model = target_model.clone();
            match client.complete(&upstream_req).await {
                Ok(response) => {
                    state.account_cooldowns.clear(account_id);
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
                            model: target_model,
                            request_id,
                            status: "COMPLETED",
                            input_tokens: Some(in_tok),
                            output_tokens: Some(out_tok),
                            estimated_cost: cost,
                            stream: false,
                            error_detail: None,
                            client_meta: None,
                        },
                    )
                    .await;
                    return Ok(ExecutionSuccess {
                        response,
                        provider_key: provider.key.clone(),
                        account_id,
                        resolved_model: target_model.clone(),
                    });
                }
                Err(err) => {
                    if !err.is_retryable() {
                        all_retryable = false;
                    }
                    // Brief backoff before trying the next candidate to avoid
                    // hammering the next account immediately after a rate limit.
                    if let Some(delay) = err.retry_delay() {
                        tokio::time::sleep(delay).await;
                    }
                    let (msg, can_failover) = record_account_failure(
                        state,
                        workspace_id,
                        provider.id,
                        account_id,
                        target_model,
                        request_id,
                        false,
                        &err,
                    )
                    .await;
                    last_error = msg;
                    if !can_failover || !allow_failover {
                        return Err((terminal_provider_error_status(&err), last_error));
                    }
                }
            }
        }
        if tried && all_retryable {
            state.breakers.record_failure(provider.id);
        }
    }

    Err((StatusCode::BAD_GATEWAY, last_error))
}

pub async fn execute_streaming_raw(
    state: &AiHubState,
    workspace_id: i32,
    request_id: &str,
    request: ChatRequest,
) -> Result<(ProviderStream, StreamMetadata), (StatusCode, String)> {
    let targets = prepare_execution(state, workspace_id, &request.model).await?;
    let multi_target = targets.len() > 1;
    let mut last_error = "All providers failed".to_string();

    for (provider, target_model) in &targets {
        let (candidates, allow_failover) =
            match select_account_candidates(state, workspace_id, provider, multi_target).await {
                Ok(v) => v,
                Err(msg) => {
                    last_error = msg;
                    continue;
                }
            };
        let pricing = repo::get_model_pricing(&state.pool, provider.id, target_model).await;
        // Context-window enforcement (streaming path).
        if let Some(ctx_limit) =
            repo::get_model_context_window(&state.pool, provider.id, target_model).await
        {
            let estimated_prompt = estimate_prompt_tokens(&request.messages);
            if estimated_prompt > ctx_limit.saturating_sub(500) {
                last_error = format!(
                    "Estimated prompt ({estimated_prompt} tokens) exceeds context window ({ctx_limit}) for {target_model}"
                );
                tracing::debug!(
                    "ai_hub: context window exceeded for {target_model}, skipping provider {}",
                    provider.key
                );
                continue;
            }
        }
        let mut tried = false;
        let mut all_retryable = true;

        for account_id in candidates {
            let Some(client) = registry::build_provider(&state.pool, provider, account_id).await
            else {
                last_error = "Missing provider credentials".to_string();
                continue;
            };
            tried = true;
            let mut upstream_req = request.clone();
            upstream_req.model = target_model.clone();
            match client.stream(&upstream_req).await {
                Ok(stream) => {
                    state.account_cooldowns.clear(account_id);
                    let meta = StreamMetadata {
                        workspace_id,
                        provider_id: provider.id,
                        account_id,
                        model: target_model.clone(),
                        request_id: request_id.to_string(),
                        prompt_tokens_fallback: estimate_prompt_tokens(&upstream_req.messages),
                        pricing,
                        client_meta: None, // set by the caller (chat_completions handler)
                    };
                    return Ok((stream, meta));
                }
                Err(err) => {
                    if !err.is_retryable() {
                        all_retryable = false;
                    }
                    if let Some(delay) = err.retry_delay() {
                        tokio::time::sleep(delay).await;
                    }
                    let (msg, can_failover) = record_account_failure(
                        state,
                        workspace_id,
                        provider.id,
                        account_id,
                        target_model,
                        request_id,
                        true,
                        &err,
                    )
                    .await;
                    last_error = msg;
                    if !can_failover || !allow_failover {
                        return Err((StatusCode::BAD_GATEWAY, last_error));
                    }
                }
            }
        }
        if tried && all_retryable {
            state.breakers.record_failure(provider.id);
        }
    }

    Err((StatusCode::BAD_GATEWAY, last_error))
}

async fn chat_completions(
    State(state): State<AiHubState>,
    headers: HeaderMap,
    Json(mut request): Json<ChatRequest>,
) -> Response {
    let workspace_id = match authenticate(&state, &headers).await {
        Ok(workspace_id) => workspace_id,
        Err((status, message)) => return error_response(status, message),
    };
    let request_id = extract_request_id(&headers);
    let client_meta = extract_client_meta(&headers);
    let disable_failover = headers
        .get("x-agentflow-no-failover")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    token_saver::apply_from_headers_and_request(&headers, &mut request);

    return if request.stream {
        match execute_streaming_raw(&state, workspace_id, &request_id, request).await {
            Ok((stream, mut meta)) => {
                meta.client_meta = Some(client_meta);
                let sink: Arc<dyn StreamMetricsSink> = Arc::new(PgPoolMetricsSink {
                    pool: state.pool.clone(),
                });
                tracked_sse_response(stream, state.breakers.clone(), sink, meta)
            }
            Err((status, msg)) => error_response(status, msg),
        }
    } else {
        match execute_non_streaming_with_policy(
            &state,
            workspace_id,
            &request_id,
            request,
            disable_failover,
        )
        .await
        {
            Ok(exec) => Json(exec.response).into_response(),
            Err((status, msg)) => error_response(status, msg),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_rate_limit_keeps_http_429() {
        assert_eq!(
            terminal_provider_error_status(&ProviderError::RateLimited(
                "provider quota exhausted".to_string()
            )),
            StatusCode::TOO_MANY_REQUESTS
        );
        assert_eq!(
            terminal_provider_error_status(&ProviderError::Server("upstream failure".to_string())),
            StatusCode::BAD_GATEWAY
        );
    }
}
