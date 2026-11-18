//! Integration tests for streaming + cross-provider fallback (Phase 9, Gate 9).
//!
//! Spins up two in-process OpenAI-compatible mock servers: one that always fails
//! (to exercise failover) and one that succeeds (streaming + non-streaming). No
//! database is required, so these run in CI without PostgreSQL.

use axum::{
    body::Body,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures::StreamExt;
use serde_json::{json, Value};
use svc_ai_hub::{
    fallback::next_candidate, ChatMessage, ChatRequest, LlmProvider, OpenAiCompatibleProvider,
    ProviderError,
};
use tokio::net::TcpListener;

#[derive(Clone, Copy)]
enum Behavior {
    Fail,
    Ok,
}

async fn list_models() -> Json<Value> {
    Json(json!({
        "object": "list",
        "data": [{"id": "mock-model", "object": "model", "owned_by": "mock"}]
    }))
}

async fn chat(State(behavior): State<Behavior>, Json(body): Json<Value>) -> Response {
    match behavior {
        Behavior::Fail => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "message": "upstream boom" } })),
        )
            .into_response(),
        Behavior::Ok => {
            if body.get("stream").and_then(Value::as_bool).unwrap_or(false) {
                let sse = "data: {\"id\":\"1\",\"model\":\"mock-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\"}}]}\n\n\
                           data: {\"id\":\"1\",\"model\":\"mock-model\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"hi\"}}]}\n\n\
                           data: [DONE]\n\n";
                Response::builder()
                    .header("content-type", "text/event-stream")
                    .body(Body::from(sse))
                    .unwrap()
            } else {
                Json(json!({
                    "id": "cmpl-1",
                    "model": "mock-model",
                    "choices": [{
                        "index": 0,
                        "message": {"role": "assistant", "content": "hello"},
                        "finish_reason": "stop"
                    }],
                    "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
                }))
                .into_response()
            }
        }
    }
}

/// Spawn a mock OpenAI-compatible server and return its base URL (`.../v1`).
async fn spawn(behavior: Behavior) -> String {
    let app = Router::new()
        .route("/v1/models", get(list_models))
        .route("/v1/chat/completions", post(chat))
        .with_state(behavior);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

fn request(stream: bool) -> ChatRequest {
    ChatRequest {
        model: "mock-model".to_string(),
        messages: vec![ChatMessage {
            role: "user".to_string(),
            content: "ping".to_string(),
        }],
        max_tokens: None,
        temperature: None,
        stream,
        stream_options: None,
    }
}

#[tokio::test]
async fn non_streaming_completion_succeeds() {
    let base = spawn(Behavior::Ok).await;
    let provider = OpenAiCompatibleProvider::new("mock-ok", base, "sk-test");
    let response = provider.complete(&request(false)).await.unwrap();
    assert_eq!(response.id, "cmpl-1");
    assert_eq!(response.choices[0].message.content, "hello");
    assert_eq!(response.usage.total_tokens, 5);
}

#[tokio::test]
async fn streaming_yields_chunks_then_completes() {
    let base = spawn(Behavior::Ok).await;
    let provider = OpenAiCompatibleProvider::new("mock-ok", base, "sk-test");
    let mut stream = provider.stream(&request(true)).await.unwrap();
    let mut chunks = 0;
    let mut saw_content = false;
    while let Some(item) = stream.next().await {
        let chunk = item.expect("stream item");
        chunks += 1;
        if chunk
            .choices
            .iter()
            .any(|c| c.delta.content.as_deref() == Some("hi"))
        {
            saw_content = true;
        }
    }
    assert_eq!(chunks, 2, "expected two data chunks before [DONE]");
    assert!(saw_content, "expected a content delta chunk");
}

#[tokio::test]
async fn failing_provider_is_retryable_and_falls_over() {
    let bad = spawn(Behavior::Fail).await;
    let provider = OpenAiCompatibleProvider::new("mock-bad", bad, "sk-test");
    let error = provider.complete(&request(false)).await.unwrap_err();
    assert!(error.is_retryable(), "server errors must be retryable");

    // Fallback chain picks the next untried provider.
    let chain = vec!["mock-bad".to_string(), "mock-ok".to_string()];
    let next = next_candidate(&chain, &["mock-bad".to_string()]).unwrap();
    assert_eq!(next, "mock-ok");
}

#[tokio::test]
async fn models_endpoint_lists_models() {
    let base = spawn(Behavior::Ok).await;
    let provider = OpenAiCompatibleProvider::new("mock-ok", base, "sk-test");
    let models = provider.list_models().await.unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "mock-model");
}

#[test]
fn provider_error_taxonomy_marks_auth_non_retryable() {
    // Guard against regressions in the retry/failover decision.
    let auth = ProviderError::Authentication("bad key".to_string());
    assert!(!auth.is_retryable());
}
