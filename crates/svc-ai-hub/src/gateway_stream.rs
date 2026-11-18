//! Tracked SSE streaming adapter for `/v1/chat/completions`.
//!
//! Accumulates token usage from `stream_options: {"include_usage": true}` final
//! SSE chunks (or estimates prompt/completion tokens when upstream omits usage),
//! computes estimated cost from model pricing, propagates clean SSE error frames
//! when an upstream stream fails mid-flight, and persists usage + activity rows
//! after the stream terminates.

use crate::breaker::CircuitBreaker;
use crate::provider::{ChatMessage, ProviderStream, StreamChunk, Usage};
use crate::repo::{self, ActivityInput, UsageInput};
use async_trait::async_trait;
use axum::{
    body::Body,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use futures::{Stream, StreamExt};
use serde_json::json;
use sqlx::PgPool;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

/// Estimate prompt tokens from chat messages (~4 bytes/token + per-message overhead).
pub fn estimate_prompt_tokens(messages: &[ChatMessage]) -> i32 {
    if messages.is_empty() {
        return 0;
    }
    let chars: usize = messages
        .iter()
        .map(|m| m.role.len() + m.content_char_len() + 12)
        .sum();
    chars.div_ceil(4).max(1) as i32
}

/// Estimate completion tokens from accumulated streamed content character length.
pub fn estimate_completion_tokens(output_chars: usize) -> i32 {
    if output_chars == 0 {
        0
    } else {
        output_chars.div_ceil(4).max(1) as i32
    }
}

/// Compute estimated USD cost from `(input_price_per_1m, output_price_per_1m)`.
pub fn compute_estimated_cost(
    input_tokens: i32,
    output_tokens: i32,
    pricing: Option<(Option<f64>, Option<f64>)>,
) -> Option<f64> {
    let (in_price, out_price) = pricing?;
    if in_price.is_none() && out_price.is_none() {
        return None;
    }
    let in_cost = (input_tokens.max(0) as f64 / 1_000_000.0) * in_price.unwrap_or(0.0);
    let out_cost = (output_tokens.max(0) as f64 / 1_000_000.0) * out_price.unwrap_or(0.0);
    let total = in_cost + out_cost;
    Some((total * 100_000_000.0).round() / 100_000_000.0)
}

#[async_trait]
pub trait StreamMetricsSink: Send + Sync {
    async fn record(&self, usage: UsageInput, activity: ActivityInput);
}

pub struct PgPoolMetricsSink {
    pub pool: PgPool,
}

#[async_trait]
impl StreamMetricsSink for PgPoolMetricsSink {
    async fn record(&self, usage: UsageInput, activity: ActivityInput) {
        if let Err(err) = repo::record_usage(&self.pool, &usage).await {
            tracing::warn!("ai_hub: failed to record stream usage: {err}");
        }
        repo::record_activity_best_effort(&self.pool, &activity).await;
    }
}

pub struct GatewayAuditParams<'a> {
    pub workspace_id: i32,
    pub provider_id: i32,
    pub account_id: i32,
    pub model: &'a str,
    pub request_id: &'a str,
    pub status: &'a str,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
    pub estimated_cost: Option<f64>,
    pub stream: bool,
    pub error_detail: Option<&'a str>,
    /// Optional client metadata (ip, user_agent) for the audit log.
    pub client_meta: Option<serde_json::Value>,
}

pub async fn record_usage_and_activity(pool: &PgPool, params: GatewayAuditParams<'_>) {
    let usage = UsageInput {
        workspace_id: params.workspace_id,
        provider_id: Some(params.provider_id),
        account_id: Some(params.account_id),
        model: params.model.to_string(),
        source: "GATEWAY".to_string(),
        input_tokens: params.input_tokens,
        output_tokens: params.output_tokens,
        estimated_cost: params.estimated_cost,
        status: params.status.to_string(),
        request_id: Some(params.request_id.to_string()),
    };
    if let Err(err) = repo::record_usage(pool, &usage).await {
        tracing::warn!("ai_hub: failed to record usage: {err}");
    }
    let mut meta = serde_json::json!({
        "provider_id": params.provider_id,
        "account_id": params.account_id,
        "stream": params.stream,
        "status": params.status,
        "input_tokens": params.input_tokens,
        "output_tokens": params.output_tokens,
        "estimated_cost": params.estimated_cost,
        "error": params.error_detail,
    });
    // Merge client_meta fields (client_ip, user_agent) into the metadata object.
    if let Some(client) = params.client_meta {
        if let (Some(obj), Some(src)) = (meta.as_object_mut(), client.as_object()) {
            for (k, v) in src {
                obj.insert(k.clone(), v.clone());
            }
        }
    }
    repo::record_activity_best_effort(
        pool,
        &ActivityInput {
            workspace_id: params.workspace_id,
            actor_user_identity_id: None,
            action: "GATEWAY_REQUEST".to_string(),
            resource_type: "model".to_string(),
            resource_id: Some(params.model.to_string()),
            request_id: Some(params.request_id.to_string()),
            metadata: meta,
        },
    )
    .await;
}

#[derive(Clone)]
pub struct StreamMetadata {
    pub workspace_id: i32,
    pub provider_id: i32,
    pub account_id: i32,
    pub model: String,
    pub request_id: String,
    pub prompt_tokens_fallback: i32,
    pub pricing: Option<(Option<f64>, Option<f64>)>,
    /// Client IP and user-agent for audit logging (extracted from request headers).
    pub client_meta: Option<serde_json::Value>,
}

struct TrackedState {
    inner: ProviderStream,
    breakers: Arc<CircuitBreaker>,
    sink: Arc<dyn StreamMetricsSink>,
    meta: StreamMetadata,
    observed_usage: Option<Usage>,
    output_chars: usize,
    done: bool,
    finalized: bool,
}

impl TrackedState {
    fn resolve_tokens(&self) -> (i32, i32) {
        if let Some(ref u) = self.observed_usage {
            if u.prompt_tokens > 0 || u.completion_tokens > 0 || u.total_tokens > 0 {
                let prompt = if u.prompt_tokens > 0 {
                    u.prompt_tokens as i32
                } else {
                    self.meta.prompt_tokens_fallback
                };
                let completion = if u.completion_tokens > 0 {
                    u.completion_tokens as i32
                } else {
                    estimate_completion_tokens(self.output_chars)
                };
                return (prompt, completion);
            }
        }
        (
            self.meta.prompt_tokens_fallback,
            estimate_completion_tokens(self.output_chars),
        )
    }

    fn build_records(
        &self,
        status: &str,
        error_detail: Option<&str>,
    ) -> (UsageInput, ActivityInput) {
        let (in_tok, out_tok) = self.resolve_tokens();
        let cost = compute_estimated_cost(in_tok, out_tok, self.meta.pricing);
        let usage = UsageInput {
            workspace_id: self.meta.workspace_id,
            provider_id: Some(self.meta.provider_id),
            account_id: Some(self.meta.account_id),
            model: self.meta.model.clone(),
            source: "GATEWAY".to_string(),
            input_tokens: Some(in_tok),
            output_tokens: Some(out_tok),
            estimated_cost: cost,
            status: status.to_string(),
            request_id: Some(self.meta.request_id.clone()),
        };
        let mut meta_obj = serde_json::json!({
            "provider_id": self.meta.provider_id,
            "account_id": self.meta.account_id,
            "stream": true,
            "status": status,
            "input_tokens": in_tok,
            "output_tokens": out_tok,
            "estimated_cost": cost,
            "error": error_detail,
        });
        if let Some(ref client) = self.meta.client_meta {
            if let (Some(obj), Some(src)) = (meta_obj.as_object_mut(), client.as_object()) {
                for (k, v) in src {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
        let activity = ActivityInput {
            workspace_id: self.meta.workspace_id,
            actor_user_identity_id: None,
            action: "GATEWAY_REQUEST".to_string(),
            resource_type: "model".to_string(),
            resource_id: Some(self.meta.model.clone()),
            request_id: Some(self.meta.request_id.clone()),
            metadata: meta_obj,
        };
        (usage, activity)
    }

    fn observe_chunk(&mut self, chunk: &StreamChunk) {
        for choice in &chunk.choices {
            if let Some(ref content) = choice.delta.content {
                self.output_chars = self.output_chars.saturating_add(content.len());
            }
        }
        if let Some(ref usage) = chunk.usage {
            self.observed_usage = Some(usage.clone());
        }
    }
}

/// Wrapper ensuring early client cancellation still persists `"CANCELLED"` usage.
struct TrackedSseStream {
    inner: Pin<Box<dyn Stream<Item = Result<String, std::io::Error>> + Send>>,
    guard: Arc<parking_lot::Mutex<Option<TrackedCleanup>>>,
}

struct TrackedCleanup {
    sink: Arc<dyn StreamMetricsSink>,
    usage: UsageInput,
    activity: ActivityInput,
    finalized: bool,
}

impl Stream for TrackedSseStream {
    type Item = Result<String, std::io::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.inner.as_mut().poll_next(cx)
    }
}

impl Drop for TrackedSseStream {
    fn drop(&mut self) {
        if let Some(mut cleanup) = self.guard.lock().take() {
            if !cleanup.finalized {
                cleanup.finalized = true;
                cleanup.usage.status = "CANCELLED".to_string();
                let sink = cleanup.sink;
                let usage = cleanup.usage;
                let activity = cleanup.activity;
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        sink.record(usage, activity).await;
                    });
                }
            }
        }
    }
}

/// Build an SSE byte stream that tracks usage/cost/errors and records metrics upon termination.
pub fn build_tracked_sse_stream(
    stream: ProviderStream,
    breakers: Arc<CircuitBreaker>,
    sink: Arc<dyn StreamMetricsSink>,
    meta: StreamMetadata,
) -> Pin<Box<dyn Stream<Item = Result<String, std::io::Error>> + Send>> {
    let state = TrackedState {
        inner: stream,
        breakers,
        sink: sink.clone(),
        meta: meta.clone(),
        observed_usage: None,
        output_chars: 0,
        done: false,
        finalized: false,
    };

    let (init_usage, init_activity) = state.build_records("CANCELLED", Some("Client disconnected"));
    let guard = Arc::new(parking_lot::Mutex::new(Some(TrackedCleanup {
        sink,
        usage: init_usage,
        activity: init_activity,
        finalized: false,
    })));
    let guard_for_unfold = guard.clone();

    let unfolded = futures::stream::unfold(state, move |mut st| {
        let guard = guard_for_unfold.clone();
        async move {
            if st.done {
                return None;
            }
            match st.inner.next().await {
                Some(Ok(chunk)) => {
                    st.observe_chunk(&chunk);
                    if let Some(ref mut g) = *guard.lock() {
                        let (u, a) = st.build_records("CANCELLED", Some("Client disconnected"));
                        g.usage = u;
                        g.activity = a;
                    }
                    let frame = format!(
                        "data: {}\n\n",
                        serde_json::to_string(&chunk).unwrap_or_default()
                    );
                    Some((Ok(frame), st))
                }
                Some(Err(err)) => {
                    let msg = err.to_string();
                    st.breakers.record_failure(st.meta.provider_id);
                    st.done = true;
                    st.finalized = true;
                    if let Some(ref mut g) = *guard.lock() {
                        g.finalized = true;
                    }
                    let (usage, activity) = st.build_records("FAILED", Some(&msg));
                    st.sink.record(usage, activity).await;
                    let frame = format!(
                        "event: error\ndata: {}\n\n",
                        json!({
                            "error": {
                                "message": msg,
                                "type": "upstream_error"
                            }
                        })
                    );
                    Some((Ok(frame), st))
                }
                None => {
                    st.breakers.record_success(st.meta.provider_id);
                    st.done = true;
                    st.finalized = true;
                    if let Some(ref mut g) = *guard.lock() {
                        g.finalized = true;
                    }
                    let (usage, activity) = st.build_records("COMPLETED", None);
                    st.sink.record(usage, activity).await;
                    Some((Ok("data: [DONE]\n\n".to_string()), st))
                }
            }
        }
    });

    Box::pin(TrackedSseStream {
        inner: Box::pin(unfolded),
        guard,
    })
}

/// Convert a tracked SSE stream into an Axum `Response`.
pub fn tracked_sse_response(
    stream: ProviderStream,
    breakers: Arc<CircuitBreaker>,
    sink: Arc<dyn StreamMetricsSink>,
    meta: StreamMetadata,
) -> Response {
    let tracked = build_tracked_sse_stream(stream, breakers, sink, meta);
    let body = Body::from_stream(tracked);
    Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
