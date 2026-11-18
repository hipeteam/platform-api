//! Integration tests for streaming SSE usage/cost tracking, error frame
//! propagation, credential resolution, and active account health probing.

use async_trait::async_trait;
use axum::{
    body::Body,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use futures::StreamExt;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use svc_ai_hub::{
    admin::account_health::probe_provider_health,
    credentials::{
        decrypt_secret_with_key, encrypt_secret_with_key, resolve_secret, validate_secret_ref,
        CredentialScheme,
    },
    gateway_stream::{
        build_tracked_sse_stream, compute_estimated_cost, estimate_prompt_tokens,
        tracked_sse_response, StreamMetadata, StreamMetricsSink,
    },
    registry,
    repo::{ActivityInput, UsageInput},
    BreakerState, ChatMessage, ChatRequest, CircuitBreaker, Delta, LlmProvider,
    OpenAiCompatibleProvider, ProviderError, ProviderStream, StreamChoice, StreamChunk, Usage,
};
use tokio::net::TcpListener;

#[derive(Default)]
struct MemorySink {
    recorded: Mutex<Vec<(UsageInput, ActivityInput)>>,
}

#[async_trait]
impl StreamMetricsSink for MemorySink {
    async fn record(&self, usage: UsageInput, activity: ActivityInput) {
        self.recorded.lock().push((usage, activity));
    }
}

#[derive(Clone, Copy)]
enum MockMode {
    OkWithUsage,
    NoUsageNoDone,
    MidStreamError,
    AuthError,
    RateLimited,
    ServerError,
}

async fn mock_models(State(mode): State<MockMode>) -> Response {
    match mode {
        MockMode::AuthError => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": { "message": "invalid api key" } })),
        )
            .into_response(),
        MockMode::RateLimited => (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": { "message": "rate limit" } })),
        )
            .into_response(),
        MockMode::ServerError => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": { "message": "boom" } })),
        )
            .into_response(),
        _ => Json(json!({
            "object": "list",
            "data": [{ "id": "gpt-4o-mini", "object": "model", "owned_by": "mock" }]
        }))
        .into_response(),
    }
}

async fn mock_chat(State(mode): State<MockMode>, Json(body): Json<Value>) -> Response {
    match mode {
        MockMode::OkWithUsage => {
            // Confirm OpenAiCompatibleProvider sends stream_options: {"include_usage": true}.
            let include_usage = body
                .get("stream_options")
                .and_then(|v| v.get("include_usage"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            assert!(include_usage, "expected stream_options.include_usage=true");
            let sse = "data: {\"id\":\"c1\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello \"}}]}\n\n\
                       data: {\"id\":\"c1\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"world\"}}]}\n\n\
                       data: {\"id\":\"c1\",\"model\":\"gpt-4o-mini\",\"choices\":[],\"usage\":{\"prompt_tokens\":14,\"completion_tokens\":9,\"total_tokens\":23}}\n\n\
                       data: [DONE]\n\n";
            Response::builder()
                .header("content-type", "text/event-stream")
                .body(Body::from(sse))
                .unwrap()
        }
        MockMode::NoUsageNoDone => {
            let sse = "data: {\"id\":\"c2\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"12345678\"}}]}\n\n";
            Response::builder()
                .header("content-type", "text/event-stream")
                .body(Body::from(sse))
                .unwrap()
        }
        MockMode::MidStreamError => {
            let sse = "data: {\"id\":\"c3\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"partial\"}}]}\n\n\
                       event: error\n\
                       data: {\"error\":{\"message\":\"upstream stream aborted\"}}\n\n";
            Response::builder()
                .header("content-type", "text/event-stream")
                .body(Body::from(sse))
                .unwrap()
        }
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn spawn_mock(mode: MockMode) -> String {
    let app = Router::new()
        .route("/v1/models", get(mock_models))
        .route("/v1/chat/completions", post(mock_chat))
        .with_state(mode);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

fn chat_request() -> ChatRequest {
    ChatRequest {
        model: "gpt-4o-mini".to_string(),
        messages: vec![ChatMessage::text("user", "Hello AI Hub!")],
        max_tokens: None,
        temperature: None,
        stream: true,
        stream_options: None,
        ..Default::default()
    }
}

fn stream_meta(req: &ChatRequest) -> StreamMetadata {
    StreamMetadata {
        workspace_id: 7,
        provider_id: 11,
        account_id: 22,
        model: req.model.clone(),
        request_id: "req-stream-1".to_string(),
        prompt_tokens_fallback: estimate_prompt_tokens(&req.messages),
        pricing: Some((Some(1.5), Some(2.0))),
        client_meta: None,
    }
}

#[tokio::test]
async fn streaming_parses_usage_and_persists_after_completion() {
    let base = spawn_mock(MockMode::OkWithUsage).await;
    let provider = OpenAiCompatibleProvider::new("mock", base, "sk-test");
    let req = chat_request();
    let upstream = provider.stream(&req).await.unwrap();

    let breakers = Arc::new(CircuitBreaker::new(2, Duration::from_secs(60)));
    let sink = Arc::new(MemorySink::default());
    let mut tracked =
        build_tracked_sse_stream(upstream, breakers.clone(), sink.clone(), stream_meta(&req));

    // Usage must NOT be persisted before the stream completes.
    assert!(sink.recorded.lock().is_empty());

    let mut frames = Vec::new();
    while let Some(item) = tracked.next().await {
        frames.push(item.unwrap());
    }
    assert!(frames.last().unwrap().contains("[DONE]"));

    let records = sink.recorded.lock();
    assert_eq!(records.len(), 1);
    let (usage, activity) = &records[0];
    assert_eq!(usage.workspace_id, 7);
    assert_eq!(usage.provider_id, Some(11));
    assert_eq!(usage.account_id, Some(22));
    assert_eq!(usage.status, "COMPLETED");
    assert_eq!(usage.input_tokens, Some(14));
    assert_eq!(usage.output_tokens, Some(9));
    assert_eq!(
        usage.estimated_cost,
        compute_estimated_cost(14, 9, Some((Some(1.5), Some(2.0))))
    );
    assert_eq!(usage.request_id.as_deref(), Some("req-stream-1"));
    assert_eq!(activity.action, "GATEWAY_REQUEST");
    assert_eq!(activity.metadata["status"], "COMPLETED");
    assert_eq!(breakers.state(11), BreakerState::Closed);
}

#[tokio::test]
async fn streaming_falls_back_to_token_estimates_and_terminates_without_done() {
    let base = spawn_mock(MockMode::NoUsageNoDone).await;
    let provider = OpenAiCompatibleProvider::new("mock", base, "sk-test");
    let req = chat_request();
    let upstream = provider.stream(&req).await.unwrap();

    let breakers = Arc::new(CircuitBreaker::new(2, Duration::from_secs(60)));
    let sink = Arc::new(MemorySink::default());
    let response = tracked_sse_response(upstream, breakers, sink.clone(), stream_meta(&req));

    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&body_bytes);
    assert!(text.contains("12345678"));
    assert!(text.contains("data: [DONE]"));

    let records = sink.recorded.lock();
    assert_eq!(records.len(), 1);
    let (usage, _) = &records[0];
    assert_eq!(usage.status, "COMPLETED");
    assert!(usage.input_tokens.unwrap() > 0);
    assert_eq!(usage.output_tokens, Some(2));
    assert!(usage.estimated_cost.unwrap() > 0.0);
}

#[tokio::test]
async fn streaming_propagates_error_frame_and_records_failed_status() {
    let base = spawn_mock(MockMode::MidStreamError).await;
    let provider = OpenAiCompatibleProvider::new("mock", base, "sk-test");
    let req = chat_request();
    let upstream = provider.stream(&req).await.unwrap();

    let breakers = Arc::new(CircuitBreaker::new(1, Duration::from_secs(60)));
    let sink = Arc::new(MemorySink::default());
    let response =
        tracked_sse_response(upstream, breakers.clone(), sink.clone(), stream_meta(&req));

    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let text = String::from_utf8_lossy(&body_bytes);
    assert!(text.contains("partial"));
    assert!(text.contains("event: error"));
    assert!(text.contains("upstream stream aborted"));
    assert!(!text.contains("[DONE]"));
    assert_eq!(breakers.state(11), BreakerState::Open);

    let records = sink.recorded.lock();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].0.status, "FAILED");
    assert_eq!(records[0].1.metadata["status"], "FAILED");
}

#[tokio::test]
async fn early_client_disconnect_records_cancelled_status() {
    let req = chat_request();
    let chunk = StreamChunk {
        id: "1".to_string(),
        model: "gpt-4o-mini".to_string(),
        choices: vec![StreamChoice {
            index: 0,
            delta: Delta {
                role: None,
                content: Some("abcd".to_string()),
                ..Default::default()
            },
            finish_reason: None,
            ..Default::default()
        }],
        usage: None,
        extra: Default::default(),
    };
    let mock_stream: ProviderStream = Box::pin(futures::stream::iter(vec![
        Ok(chunk),
        Err(ProviderError::Server("never polled".to_string())),
    ]));

    let breakers = Arc::new(CircuitBreaker::new(2, Duration::from_secs(60)));
    let sink = Arc::new(MemorySink::default());
    let mut tracked =
        build_tracked_sse_stream(mock_stream, breakers, sink.clone(), stream_meta(&req));

    let first = tracked.next().await.unwrap().unwrap();
    assert!(first.contains("abcd"));
    drop(tracked);
    tokio::time::sleep(Duration::from_millis(20)).await;

    let records = sink.recorded.lock();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].0.status, "CANCELLED");
    assert_eq!(records[0].0.output_tokens, Some(1));
}

#[tokio::test]
async fn account_health_probe_maps_provider_statuses() {
    let ok_base = spawn_mock(MockMode::OkWithUsage).await;
    let ok_client = OpenAiCompatibleProvider::new("mock", ok_base, "k");
    assert_eq!(
        probe_provider_health(&ok_client).await,
        ("AVAILABLE", "VALID", true, None)
    );

    let auth_base = spawn_mock(MockMode::AuthError).await;
    let auth_client = OpenAiCompatibleProvider::new("mock", auth_base, "k");
    let (state, cred, healthy, detail) = probe_provider_health(&auth_client).await;
    assert_eq!((state, cred, healthy), ("DISABLED", "INVALID", false));
    assert!(detail.is_some());

    let rl_base = spawn_mock(MockMode::RateLimited).await;
    let rl_client = OpenAiCompatibleProvider::new("mock", rl_base, "k");
    let (state, cred, healthy, _) = probe_provider_health(&rl_client).await;
    assert_eq!((state, cred, healthy), ("COOLDOWN", "VALID", false));

    let err_base = spawn_mock(MockMode::ServerError).await;
    let err_client = OpenAiCompatibleProvider::new("mock", err_base, "k");
    let (state, cred, healthy, _) = probe_provider_health(&err_client).await;
    assert_eq!((state, cred, healthy), ("COOLDOWN", "UNKNOWN", false));
}

#[test]
fn registry_and_credentials_unify_schemes_and_encryption() {
    std::env::set_var("AI_HUB_TEST_REG_ENV", "sk-from-env");
    std::env::set_var("AI_HUB_SECRET_ANTHROPIC_PROD", "sk-ant-secret");

    assert_eq!(
        validate_secret_ref("env://AI_HUB_TEST_REG_ENV"),
        Ok(CredentialScheme::Env("AI_HUB_TEST_REG_ENV"))
    );
    assert_eq!(
        registry::resolve_secret("env://AI_HUB_TEST_REG_ENV").as_deref(),
        Some("sk-from-env")
    );
    assert_eq!(
        registry::resolve_secret("secret://anthropic-prod").as_deref(),
        Some("sk-ant-secret")
    );
    assert_eq!(
        resolve_secret("secret://anthropic-prod").as_deref(),
        Some("sk-ant-secret")
    );

    let key = b"super-secret-master-key-32-bytes";
    let enc = encrypt_secret_with_key("sk-encrypted-value", key).unwrap();
    assert_eq!(
        decrypt_secret_with_key(&enc, key).as_deref(),
        Some("sk-encrypted-value")
    );
    assert_eq!(decrypt_secret_with_key(&enc, b"wrong-key"), None);
    assert!(validate_secret_ref("plaintext-api-key").is_err());
}

#[test]
fn usage_usage_struct_equality_and_cost_rounding() {
    let u = Usage {
        prompt_tokens: 1_000_000,
        completion_tokens: 500_000,
        total_tokens: 1_500_000,
    };
    let cost = compute_estimated_cost(
        u.prompt_tokens as i32,
        u.completion_tokens as i32,
        Some((Some(0.15), Some(0.60))),
    );
    assert_eq!(cost, Some(0.45));
}
