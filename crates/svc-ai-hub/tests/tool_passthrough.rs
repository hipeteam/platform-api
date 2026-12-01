use async_trait::async_trait;
use axum::{
    body::Body,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use futures::StreamExt;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use svc_ai_hub::{
    anthropic::{
        build_anthropic_sse_stream, from_openai_response, to_openai_request,
        AnthropicMessagesRequest,
    },
    breaker::CircuitBreaker,
    gateway_stream::{build_tracked_sse_stream, StreamMetadata, StreamMetricsSink},
    repo::{ActivityInput, UsageInput},
    ChatRequest, LlmProvider, OpenAiCompatibleProvider, ProviderStream, StreamChunk,
};
use tokio::net::TcpListener;

#[derive(Default)]
struct NoopMetricsSink;

#[async_trait]
impl StreamMetricsSink for NoopMetricsSink {
    async fn record(&self, _usage: UsageInput, _activity: ActivityInput) {}
}

fn tool_call_chunks() -> Vec<StreamChunk> {
    [
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_weather",
                        "type": "function",
                        "function": {
                            "name": "get_weather",
                            "arguments": "{\"city\":"
                        }
                    }]
                }
            }]
        }),
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "function": {"arguments": "\"Hanoi\""}
                    }]
                }
            }]
        }),
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "function": {"arguments": "}"}
                    }]
                }
            }]
        }),
    ]
    .into_iter()
    .map(|chunk| serde_json::from_value(chunk).expect("tool call chunk deserializes"))
    .collect()
}

fn provider_stream(chunks: Vec<StreamChunk>) -> ProviderStream {
    Box::pin(futures::stream::iter(chunks.into_iter().map(Ok)))
}

fn stream_metadata() -> StreamMetadata {
    StreamMetadata {
        workspace_id: 1,
        provider_id: 2,
        account_id: 3,
        model: "mock-model".to_string(),
        request_id: "tool-passthrough-test".to_string(),
        prompt_tokens_fallback: 4,
        pricing: None,
        client_meta: None,
    }
}

fn sse_data_payloads(frames: &[String]) -> Vec<Value> {
    frames
        .iter()
        .filter_map(|frame| frame.lines().find_map(|line| line.strip_prefix("data: ")))
        .filter(|data| *data != "[DONE]")
        .map(|data| serde_json::from_str(data).expect("SSE data payload is valid JSON"))
        .collect()
}

#[derive(Clone)]
struct MockState {
    response: Value,
    stream_body: Option<String>,
    requests: Arc<Mutex<Vec<Value>>>,
}

async fn chat(State(state): State<MockState>, Json(body): Json<Value>) -> Response {
    state
        .requests
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(body);

    if let Some(stream_body) = state.stream_body {
        return Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "text/event-stream")
            .body(Body::from(stream_body))
            .expect("mock SSE response is valid");
    }

    Json(state.response).into_response()
}

async fn spawn_mock(
    response: Value,
    stream_body: Option<String>,
) -> (String, Arc<Mutex<Vec<Value>>>) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let app = Router::new()
        .route("/v1/chat/completions", post(chat))
        .with_state(MockState {
            response,
            stream_body,
            requests: requests.clone(),
        });
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock server");
    let addr = listener.local_addr().expect("mock server address");
    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("serve mock server");
    });
    (format!("http://{addr}/v1"), requests)
}

fn completion_response(message: Value, finish_reason: &str) -> Value {
    json!({
        "id": "cmpl-tool-test",
        "model": "mock-model",
        "choices": [{
            "index": 0,
            "message": message,
            "finish_reason": finish_reason
        }],
        "usage": {
            "prompt_tokens": 4,
            "completion_tokens": 3,
            "total_tokens": 7
        }
    })
}

fn captured_request(requests: &Arc<Mutex<Vec<Value>>>) -> Value {
    requests
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .first()
        .cloned()
        .expect("mock received one request")
}

#[tokio::test]
async fn chat_completions_forwards_tools_field() {
    let (base, requests) = spawn_mock(
        completion_response(json!({"role": "assistant", "content": "ready"}), "stop"),
        None,
    )
    .await;
    let request: ChatRequest = serde_json::from_value(json!({
        "model": "mock-model",
        "messages": [{"role": "user", "content": "Weather in Hanoi?"}],
        "tools": [{
            "type": "function",
            "function": {
                "name": "get_weather",
                "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
            }
        }],
        "tool_choice": {"type": "function", "function": {"name": "get_weather"}}
    }))
    .expect("request deserializes");

    OpenAiCompatibleProvider::new("mock", base, "test-key")
        .complete(&request)
        .await
        .expect("completion succeeds");

    let body = captured_request(&requests);
    assert_eq!(body["tools"][0]["function"]["name"], "get_weather");
    assert_eq!(body["tool_choice"]["function"]["name"], "get_weather");
}

#[tokio::test]
async fn response_tool_calls_roundtrip_non_stream() {
    let response = completion_response(
        json!({
            "role": "assistant",
            "content": null,
            "tool_calls": [{
                "id": "call_weather",
                "type": "function",
                "function": {
                    "name": "get_weather",
                    "arguments": "{\"city\":\"Hanoi\"}"
                }
            }]
        }),
        "tool_calls",
    );
    let (base, _) = spawn_mock(response, None).await;
    let request = ChatRequest {
        model: "mock-model".to_string(),
        ..Default::default()
    };

    let completion = OpenAiCompatibleProvider::new("mock", base, "test-key")
        .complete(&request)
        .await
        .expect("completion succeeds");
    let output = serde_json::to_value(completion).expect("response serializes");

    assert_eq!(
        output["choices"][0]["message"]["tool_calls"][0]["id"],
        "call_weather"
    );
    assert_eq!(
        output["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
        "{\"city\":\"Hanoi\"}"
    );
    assert_eq!(output["choices"][0]["finish_reason"], "tool_calls");
}

#[tokio::test]
async fn sse_tool_call_deltas_reassemble_in_order() {
    let chunks = [
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_weather",
                        "type": "function",
                        "function": {"name": "get_weather", "arguments": "{\"city\""}
                    }]
                }
            }]
        }),
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "function": {"arguments": ":\"Hanoi\""}
                    }]
                }
            }]
        }),
        json!({
            "id": "stream-1",
            "model": "mock-model",
            "choices": [{
                "index": 0,
                "delta": {
                    "tool_calls": [{
                        "index": 0,
                        "function": {"arguments": "}"}
                    }]
                }
            }]
        }),
    ];
    let stream_body = chunks
        .iter()
        .map(|chunk| format!("data: {}\n\n", serde_json::to_string(chunk).unwrap()))
        .collect::<String>()
        + "data: [DONE]\n\n";
    let (base, _) = spawn_mock(Value::Null, Some(stream_body)).await;
    let request = ChatRequest {
        model: "mock-model".to_string(),
        ..Default::default()
    };
    let mut stream = OpenAiCompatibleProvider::new("mock", base, "test-key")
        .stream(&request)
        .await
        .expect("stream starts");
    let mut fragments = Vec::new();

    while let Some(item) = stream.next().await {
        let chunk = item.expect("stream chunk is valid");
        for choice in chunk.choices {
            if let Some(calls) = choice.delta.extra["tool_calls"].as_array() {
                for call in calls {
                    if let Some(arguments) = call
                        .get("function")
                        .and_then(|function| function.get("arguments"))
                        .and_then(Value::as_str)
                    {
                        fragments.push(arguments.to_string());
                    }
                }
            }
        }
    }

    assert_eq!(fragments.len(), 3);
    assert_eq!(fragments.concat(), "{\"city\":\"Hanoi\"}");
}

#[tokio::test]
async fn tracked_sse_frames_preserve_fragmented_tool_call_deltas() {
    let breakers = Arc::new(CircuitBreaker::new(2, Duration::from_secs(60)));
    let sink = Arc::new(NoopMetricsSink);
    let mut stream = build_tracked_sse_stream(
        provider_stream(tool_call_chunks()),
        breakers,
        sink,
        stream_metadata(),
    );
    let mut frames = Vec::new();
    while let Some(frame) = stream.next().await {
        frames.push(frame.expect("tracked SSE frame is valid"));
    }

    let payloads = sse_data_payloads(&frames);
    let argument_fragments: Vec<&str> = payloads
        .iter()
        .filter_map(|payload| {
            payload
                .pointer("/choices/0/delta/tool_calls/0/function/arguments")
                .and_then(Value::as_str)
        })
        .collect();
    assert_eq!(argument_fragments, vec!["{\"city\":", "\"Hanoi\"", "}"]);
    assert!(frames.iter().any(|frame| frame == "data: [DONE]\n\n"));
}

#[tokio::test]
async fn role_tool_message_with_tool_call_id_forwarded() {
    let (base, requests) = spawn_mock(
        completion_response(json!({"role": "assistant", "content": "done"}), "stop"),
        None,
    )
    .await;
    let request: ChatRequest = serde_json::from_value(json!({
        "model": "mock-model",
        "messages": [
            {"role": "assistant", "content": null, "tool_calls": [{
                "id": "call_weather",
                "type": "function",
                "function": {"name": "get_weather", "arguments": "{\"city\":\"Hanoi\"}"}
            }]},
            {"role": "tool", "tool_call_id": "call_weather", "content": "Sunny"}
        ]
    }))
    .expect("request deserializes");

    OpenAiCompatibleProvider::new("mock", base, "test-key")
        .complete(&request)
        .await
        .expect("completion succeeds");

    let body = captured_request(&requests);
    assert_eq!(body["messages"][1]["role"], "tool");
    assert_eq!(body["messages"][1]["tool_call_id"], "call_weather");
    assert_eq!(body["messages"][1]["content"], "Sunny");
}

#[test]
fn anthropic_messages_tool_use_maps_to_tool_calls() {
    let request: AnthropicMessagesRequest = serde_json::from_value(json!({
        "model": "mock-model",
        "messages": [
            {"role": "assistant", "content": [{
                "type": "tool_use",
                "id": "toolu_1",
                "name": "get_weather",
                "input": {"city": "Hanoi"}
            }]},
            {"role": "user", "content": [{
                "type": "tool_result",
                "tool_use_id": "toolu_1",
                "content": "Sunny"
            }]}
        ],
        "tools": [{
            "name": "get_weather",
            "description": "Get current weather",
            "input_schema": {"type": "object", "properties": {"city": {"type": "string"}}}
        }],
        "tool_choice": {"type": "auto"},
        "max_tokens": 512
    }))
    .expect("Anthropic request deserializes");
    let openai_request = to_openai_request(request);

    assert_eq!(
        openai_request.extra["tools"][0]["function"]["name"],
        "get_weather"
    );
    assert_eq!(openai_request.extra["tool_choice"], "auto");
    assert_eq!(
        openai_request.messages[0].extra["tool_calls"][0]["id"],
        "toolu_1"
    );
    assert_eq!(openai_request.messages[1].role, "tool");
    assert_eq!(openai_request.messages[1].extra["tool_call_id"], "toolu_1");

    let response = serde_json::from_value(completion_response(
        json!({
            "role": "assistant",
            "content": null,
            "tool_calls": [{
                "id": "call_weather",
                "type": "function",
                "function": {
                    "name": "get_weather",
                    "arguments": "{\"city\":\"Hanoi\"}"
                }
            }]
        }),
        "tool_calls",
    ))
    .expect("OpenAI response deserializes");
    let anthropic_response = from_openai_response(response, "mock-model");

    assert_eq!(anthropic_response.stop_reason, "tool_use");
    assert_eq!(anthropic_response.content[0]["type"], "tool_use");
    assert_eq!(anthropic_response.content[0]["id"], "call_weather");
    assert_eq!(anthropic_response.content[0]["input"]["city"], "Hanoi");
}

#[test]
fn anthropic_tool_choice_maps_to_openai_format() {
    let cases = [
        (json!({"type": "auto"}), json!("auto")),
        (json!({"type": "any"}), json!("required")),
        (json!({"type": "none"}), json!("none")),
        (
            json!({"type": "tool", "name": "get_weather"}),
            json!({
                "type": "function",
                "function": {"name": "get_weather"}
            }),
        ),
        (json!("required"), json!("required")),
    ];

    for (tool_choice, expected) in cases {
        let request: AnthropicMessagesRequest = serde_json::from_value(json!({
            "model": "mock-model",
            "messages": [],
            "tool_choice": tool_choice
        }))
        .expect("Anthropic request deserializes");

        assert_eq!(
            to_openai_request(request).extra["tool_choice"],
            expected,
            "tool_choice {tool_choice} maps to the expected OpenAI value"
        );
    }
}

#[tokio::test]
async fn anthropic_sse_stream_forwards_fragmented_tool_call_arguments() {
    let mut chunks = vec![serde_json::from_value(json!({
        "id": "stream-1",
        "model": "mock-model",
        "choices": [{
            "index": 0,
            "delta": { "content": "Checking the weather." }
        }]
    }))
    .expect("text chunk deserializes")];
    chunks.extend(tool_call_chunks());
    let mut stream = build_anthropic_sse_stream(
        provider_stream(chunks),
        Arc::new(CircuitBreaker::new(2, Duration::from_secs(60))),
        Arc::new(NoopMetricsSink),
        stream_metadata(),
        "mock-model".to_string(),
    );
    let mut frames = Vec::new();
    while let Some(frame) = stream.next().await {
        frames.push(frame.expect("Anthropic SSE frame is valid"));
    }

    let payloads = sse_data_payloads(&frames);
    let block_starts: Vec<&Value> = payloads
        .iter()
        .filter(|payload| payload["type"] == "content_block_start")
        .collect();
    assert_eq!(block_starts.len(), 2);
    assert_eq!(block_starts[0]["index"], 0);
    assert_eq!(block_starts[0]["content_block"]["type"], "text");
    assert_eq!(block_starts[1]["index"], 1);

    let tool_start = payloads
        .iter()
        .find(|payload| {
            payload["type"] == "content_block_start"
                && payload["content_block"]["type"] == "tool_use"
        })
        .expect("tool content block starts");
    assert_eq!(tool_start["index"], 1);
    assert_eq!(tool_start["content_block"]["id"], "call_weather");
    assert_eq!(tool_start["content_block"]["name"], "get_weather");
    assert_eq!(tool_start["content_block"]["input"], json!({}));

    let text_stop_position = payloads
        .iter()
        .position(|payload| payload["type"] == "content_block_stop" && payload["index"] == 0)
        .expect("text block stops");
    let tool_start_position = payloads
        .iter()
        .position(|payload| {
            payload["type"] == "content_block_start"
                && payload["content_block"]["type"] == "tool_use"
        })
        .expect("tool content block starts");
    assert!(text_stop_position < tool_start_position);

    let argument_fragments: Vec<&str> = payloads
        .iter()
        .filter_map(|payload| {
            (payload["type"] == "content_block_delta")
                .then(|| payload["delta"]["partial_json"].as_str())
                .flatten()
        })
        .collect();
    assert_eq!(argument_fragments, vec!["{\"city\":", "\"Hanoi\"", "}"]);
    assert_eq!(
        payloads
            .iter()
            .filter(|payload| payload["type"] == "content_block_delta"
                && payload["delta"]["type"] == "input_json_delta")
            .count(),
        3
    );
    assert!(payloads.iter().all(|payload| {
        payload["type"] != "content_block_delta"
            || payload["delta"]["type"] != "input_json_delta"
            || payload["index"] == 1
    }));
    assert!(payloads.iter().any(|payload| {
        payload["type"] == "content_block_delta"
            && payload["delta"]["type"] == "text_delta"
            && payload["delta"]["text"] == "Checking the weather."
            && payload["index"] == 0
    }));
    assert!(payloads
        .iter()
        .any(|payload| { payload["type"] == "content_block_stop" && payload["index"] == 1 }));
    assert_eq!(
        payloads
            .iter()
            .filter(|payload| payload["type"] == "content_block_stop")
            .count(),
        2
    );
    assert!(payloads.iter().any(|payload| {
        payload["type"] == "message_delta" && payload["delta"]["stop_reason"] == "tool_use"
    }));
}

#[tokio::test]
async fn anthropic_sse_text_only_stream_keeps_end_turn_events() {
    let chunk = serde_json::from_value(json!({
        "id": "stream-1",
        "model": "mock-model",
        "choices": [{
            "index": 0,
            "delta": { "content": "Hello." }
        }]
    }))
    .expect("text chunk deserializes");
    let mut stream = build_anthropic_sse_stream(
        provider_stream(vec![chunk]),
        Arc::new(CircuitBreaker::new(2, Duration::from_secs(60))),
        Arc::new(NoopMetricsSink),
        stream_metadata(),
        "mock-model".to_string(),
    );
    let mut frames = Vec::new();
    while let Some(frame) = stream.next().await {
        frames.push(frame.expect("Anthropic SSE frame is valid"));
    }

    let payloads = sse_data_payloads(&frames);
    let event_types: Vec<&str> = payloads
        .iter()
        .filter_map(|payload| payload["type"].as_str())
        .collect();
    assert_eq!(
        event_types,
        vec![
            "message_start",
            "content_block_start",
            "content_block_delta",
            "content_block_stop",
            "message_delta",
            "message_stop"
        ]
    );
    assert_eq!(payloads[1]["content_block"]["type"], "text");
    assert_eq!(payloads[2]["delta"]["text"], "Hello.");
    assert_eq!(payloads[2]["index"], 0);
    assert_eq!(payloads[4]["delta"]["stop_reason"], "end_turn");
    assert!(frames.iter().any(|frame| frame == "data: [DONE]\n\n"));
}
