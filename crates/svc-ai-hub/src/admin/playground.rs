//! Admin playground endpoint (`POST /api/ai-hub/playground/chat`).
//!
//! Supports both non-streaming (default) and streaming (SSE) modes via the
//! `stream` field in the request body. Streaming returns `text/event-stream`
//! using the same tracked SSE adapter as the gateway.

use crate::admin::{enforce_workspace_membership, fail, AiHubAdminState, AuthenticatedIdentity};
use crate::gateway::{execute_non_streaming, execute_streaming_raw};
use crate::gateway_stream::{tracked_sse_response, PgPoolMetricsSink, StreamMetricsSink};
use crate::provider::{ChatMessage, ChatRequest};
use crate::token_saver::{apply_token_saver, TokenSaverMode};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Instant;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct PlaygroundChatRequest {
    workspace_id: i32,
    model: String,
    prompt: String,
    #[serde(default)]
    system_prompt: Option<String>,
    #[serde(default)]
    token_saver: Option<String>,
    /// When true the response is a `text/event-stream` SSE stream (OpenAI format).
    #[serde(default)]
    stream: bool,
}

#[derive(Debug, Serialize)]
pub struct PlaygroundChatResponse {
    reply: String,
    requested_model: String,
    resolved_model: String,
    provider_key: String,
    account_id: i32,
    latency_ms: u128,
    input_tokens: u32,
    output_tokens: u32,
}

fn build_chat_request(body: &PlaygroundChatRequest) -> ChatRequest {
    let mut messages = Vec::new();
    if let Some(sys) = body
        .system_prompt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        messages.push(ChatMessage::text("system", sys));
    }
    messages.push(ChatMessage::text("user", body.prompt.trim()));

    let mut req = ChatRequest {
        model: body.model.trim().to_string(),
        messages,
        stream: body.stream,
        ..Default::default()
    };
    if let Some(ref mode_raw) = body.token_saver {
        apply_token_saver(TokenSaverMode::parse(mode_raw), &mut req);
    }
    req
}

pub async fn playground_chat(
    State(state): State<AiHubAdminState>,
    AuthenticatedIdentity(claims): AuthenticatedIdentity,
    Json(body): Json<PlaygroundChatRequest>,
) -> Response {
    if let Err(err) = enforce_workspace_membership(&state.pool, &claims, body.workspace_id).await {
        return err.into_response();
    }
    if body.model.trim().is_empty() || body.prompt.trim().is_empty() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "model and prompt are required",
        );
    }

    let chat_req = build_chat_request(&body);
    let request_id = format!("pg-{}", Uuid::new_v4().simple());

    if body.stream {
        // ── Streaming path ────────────────────────────────────────────────
        match execute_streaming_raw(&state.gateway, body.workspace_id, &request_id, chat_req).await
        {
            Ok((stream, meta)) => {
                let sink: Arc<dyn StreamMetricsSink> = Arc::new(PgPoolMetricsSink {
                    pool: state.pool.clone(),
                });
                tracked_sse_response(stream, state.gateway.breakers.clone(), sink, meta)
            }
            Err((status, msg)) => fail(status, msg),
        }
    } else {
        // ── Non-streaming path ────────────────────────────────────────────
        let started = Instant::now();
        match execute_non_streaming(&state.gateway, body.workspace_id, &request_id, chat_req).await
        {
            Ok(exec) => {
                let reply = exec
                    .response
                    .choices
                    .first()
                    .and_then(|c| c.message.content_as_str())
                    .unwrap_or_default()
                    .to_string();
                Json(PlaygroundChatResponse {
                    reply,
                    requested_model: body.model.trim().to_string(),
                    resolved_model: exec.resolved_model,
                    provider_key: exec.provider_key,
                    account_id: exec.account_id,
                    latency_ms: started.elapsed().as_millis(),
                    input_tokens: exec.response.usage.prompt_tokens,
                    output_tokens: exec.response.usage.completion_tokens,
                })
                .into_response()
            }
            Err((status, msg)) => fail(status, msg),
        }
    }
}
