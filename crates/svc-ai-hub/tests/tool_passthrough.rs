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
use svc_ai_hub::{
    anthropic::{from_openai_response, to_openai_request, AnthropicMessagesRequest},
    ChatRequest, LlmProvider, OpenAiCompatibleProvider,
};
use tokio::net::TcpListener;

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
