//! Anthropic Messages API adapter (`/v1/messages`, `/api/v1/messages`) for Claude Code compatibility.

use crate::gateway::{
    authenticate, error_response, execute_non_streaming, execute_streaming_raw, extract_request_id,
    AiHubState,
};
use crate::gateway_stream::{
    compute_estimated_cost, estimate_completion_tokens, PgPoolMetricsSink, StreamMetricsSink,
};
use crate::provider::{ChatMessage, ChatRequest, ChatResponse, ProviderStream, Usage};
use crate::repo::{ActivityInput, UsageInput};
use crate::token_saver;
use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures::{Stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::pin::Pin;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct AnthropicMessagesRequest {
    pub model: String,
    #[serde(default)]
    pub system: Option<Value>,
    pub messages: Vec<Value>,
    #[serde(default)]
    pub max_tokens: Option<u32>,
    #[serde(default)]
    pub temperature: Option<f32>,
    #[serde(default)]
    pub stream: bool,
    #[serde(default)]
    pub tools: Option<Vec<Value>>,
    #[serde(default)]
    pub tool_choice: Option<Value>,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct AnthropicUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
}

#[derive(Debug, Serialize)]
pub struct AnthropicMessagesResponse {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub role: &'static str,
    pub model: String,
    pub content: Vec<Value>,
    pub stop_reason: String,
    pub stop_sequence: Option<String>,
    pub usage: AnthropicUsage,
}

fn flatten_text_blocks(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                if item.get("type").and_then(Value::as_str) == Some("text") {
                    item.get("text").and_then(Value::as_str).map(str::to_string)
                } else {
                    item.as_str().map(str::to_string)
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn convert_anthropic_message(msg: &Value, out: &mut Vec<ChatMessage>) {
    let role = msg.get("role").and_then(Value::as_str).unwrap_or("user");
    let content = msg.get("content").cloned().unwrap_or(Value::Null);
    let Some(blocks) = content.as_array() else {
        out.push(ChatMessage {
            role: role.to_string(),
            content,
            extra: Map::new(),
        });
        return;
    };

    if role == "assistant" {
        let mut text_parts = Vec::new();
        let mut tool_calls = Vec::new();
        for block in blocks {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(t) = block.get("text").and_then(Value::as_str) {
                        text_parts.push(t.to_string());
                    }
                }
                Some("tool_use") => {
                    let id = block.get("id").and_then(Value::as_str).unwrap_or("call_1");
                    let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    tool_calls.push(json!({
                        "id": id,
                        "type": "function",
                        "function": {
                            "name": name,
                            "arguments": input.to_string(),
                        }
                    }));
                }
                _ => {}
            }
        }
        let mut extra = Map::new();
        if !tool_calls.is_empty() {
            extra.insert("tool_calls".to_string(), Value::Array(tool_calls));
        }
        let content_val = if text_parts.is_empty() && extra.contains_key("tool_calls") {
            Value::Null
        } else {
            Value::String(text_parts.join("\n"))
        };
        out.push(ChatMessage {
            role: "assistant".to_string(),
            content: content_val,
            extra,
        });
        return;
    }

    let mut non_tool_parts = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("tool_result") => {
                let tool_call_id = block
                    .get("tool_use_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let result_text = match block.get("content") {
                    Some(v) if v.is_string() => v.as_str().unwrap_or("").to_string(),
                    Some(v) => flatten_text_blocks(v),
                    None => String::new(),
                };
                let mut extra = Map::new();
                extra.insert(
                    "tool_call_id".to_string(),
                    Value::String(tool_call_id.to_string()),
                );
                out.push(ChatMessage {
                    role: "tool".to_string(),
                    content: Value::String(result_text),
                    extra,
                });
            }
            Some("text") => {
                if let Some(t) = block.get("text").and_then(Value::as_str) {
                    non_tool_parts.push(json!({ "type": "text", "text": t }));
                }
            }
            _ => non_tool_parts.push(block.clone()),
        }
    }
    if !non_tool_parts.is_empty() {
        let content_val = if non_tool_parts.len() == 1
            && non_tool_parts[0].get("type").and_then(Value::as_str) == Some("text")
        {
            non_tool_parts[0]
                .get("text")
                .cloned()
                .unwrap_or(Value::String(String::new()))
        } else {
            Value::Array(non_tool_parts)
        };
        out.push(ChatMessage {
            role: role.to_string(),
            content: content_val,
            extra: Map::new(),
        });
    }
}

/// Convert an Anthropic `/v1/messages` payload into an OpenAI [`ChatRequest`].
pub fn to_openai_request(req: AnthropicMessagesRequest) -> ChatRequest {
    let mut messages = Vec::new();
    if let Some(sys) = req.system.as_ref() {
        let sys_text = flatten_text_blocks(sys);
        if !sys_text.is_empty() {
            messages.push(ChatMessage::text("system", sys_text));
        }
    }
    for msg in &req.messages {
        convert_anthropic_message(msg, &mut messages);
    }

    let mut extra = Map::new();
    if let Some(tools) = req.tools {
        let converted: Vec<Value> = tools
            .into_iter()
            .filter_map(|tool| {
                let name = tool.get("name")?.as_str()?.to_string();
                let description = tool
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let parameters = tool
                    .get("input_schema")
                    .cloned()
                    .unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
                Some(json!({
                    "type": "function",
                    "function": {
                        "name": name,
                        "description": description,
                        "parameters": parameters,
                    }
                }))
            })
            .collect();
        if !converted.is_empty() {
            extra.insert("tools".to_string(), Value::Array(converted));
        }
    }
    if let Some(tc) = req.tool_choice {
        let choice_type = tc.get("type").and_then(Value::as_str).map(str::to_owned);
        let mapped = match choice_type.as_deref() {
            Some("auto") => json!("auto"),
            Some("any") => json!("required"),
            Some("none") => json!("none"),
            Some("tool") => tc
                .get("name")
                .and_then(Value::as_str)
                .map(|name| {
                    json!({
                        "type": "function",
                        "function": { "name": name }
                    })
                })
                .unwrap_or(tc),
            _ => tc,
        };
        extra.insert("tool_choice".to_string(), mapped);
    }

    ChatRequest {
        model: req.model,
        messages,
        max_tokens: req.max_tokens,
        temperature: req.temperature,
        stream: req.stream,
        stream_options: None,
        extra,
    }
}

/// Convert an OpenAI [`ChatResponse`] into an [`AnthropicMessagesResponse`].
pub fn from_openai_response(
    resp: ChatResponse,
    requested_model: &str,
) -> AnthropicMessagesResponse {
    let mut blocks = Vec::new();
    let mut has_tool_use = false;
    let mut raw_finish = None;

    if let Some(choice) = resp.choices.into_iter().next() {
        raw_finish = choice.finish_reason;
        if let Some(text) = choice.message.content_as_str() {
            if !text.is_empty() {
                blocks.push(json!({ "type": "text", "text": text }));
            }
        }
        if let Some(calls) = choice
            .message
            .extra
            .get("tool_calls")
            .and_then(Value::as_array)
        {
            for call in calls {
                has_tool_use = true;
                let id = call.get("id").and_then(Value::as_str).unwrap_or("call_1");
                let func = call.get("function");
                let name = func
                    .and_then(|f| f.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let args_str = func
                    .and_then(|f| f.get("arguments"))
                    .and_then(Value::as_str)
                    .unwrap_or("{}");
                let input: Value = serde_json::from_str(args_str).unwrap_or_else(|_| json!({}));
                blocks.push(json!({
                    "type": "tool_use",
                    "id": id,
                    "name": name,
                    "input": input,
                }));
            }
        }
    }

    if blocks.is_empty() {
        blocks.push(json!({ "type": "text", "text": "" }));
    }

    let stop_reason = if has_tool_use || raw_finish.as_deref() == Some("tool_calls") {
        "tool_use"
    } else if raw_finish.as_deref() == Some("length") {
        "max_tokens"
    } else {
        "end_turn"
    }
    .to_string();

    AnthropicMessagesResponse {
        id: format!("msg_{}", Uuid::new_v4().simple()),
        kind: "message",
        role: "assistant",
        model: requested_model.to_string(),
        content: blocks,
        stop_reason,
        stop_sequence: None,
        usage: AnthropicUsage {
            input_tokens: resp.usage.prompt_tokens,
            output_tokens: resp.usage.completion_tokens,
        },
    }
}

fn format_sse(event: &str, payload: &Value) -> String {
    format!("event: {event}\ndata: {payload}\n\n")
}

pub fn build_anthropic_sse_stream(
    inner: ProviderStream,
    breakers: Arc<crate::breaker::CircuitBreaker>,
    sink: Arc<dyn StreamMetricsSink>,
    meta: crate::gateway_stream::StreamMetadata,
    requested_model: String,
) -> Pin<Box<dyn Stream<Item = Result<String, std::io::Error>> + Send>> {
    let msg_id = format!("msg_{}", Uuid::new_v4().simple());
    let start_event = format_sse(
        "message_start",
        &json!({
            "type": "message_start",
            "message": {
                "id": msg_id,
                "type": "message",
                "role": "assistant",
                "model": requested_model,
                "content": [],
                "stop_reason": null,
                "stop_sequence": null,
                "usage": { "input_tokens": meta.prompt_tokens_fallback, "output_tokens": 0 }
            }
        }),
    );
    let block_start = format_sse(
        "content_block_start",
        &json!({
            "type": "content_block_start",
            "index": 0,
            "content_block": { "type": "text", "text": "" }
        }),
    );

    let mut queue = std::collections::VecDeque::new();
    queue.push_back(start_event);
    queue.push_back(block_start);

    struct StateBox {
        inner: ProviderStream,
        breakers: Arc<crate::breaker::CircuitBreaker>,
        sink: Arc<dyn StreamMetricsSink>,
        meta: crate::gateway_stream::StreamMetadata,
        queue: std::collections::VecDeque<String>,
        observed_usage: Option<Usage>,
        output_chars: usize,
        next_block_index: usize,
        text_block_index: Option<usize>,
        tool_blocks: Vec<(u64, usize)>,
        has_tool_calls: bool,
        done: bool,
    }

    let init = StateBox {
        inner,
        breakers,
        sink,
        meta,
        queue,
        observed_usage: None,
        output_chars: 0,
        next_block_index: 1,
        text_block_index: Some(0),
        tool_blocks: Vec::new(),
        has_tool_calls: false,
        done: false,
    };

    Box::pin(futures::stream::unfold(init, |mut st| async move {
        loop {
            if let Some(frame) = st.queue.pop_front() {
                return Some((Ok(frame), st));
            }
            if st.done {
                return None;
            }
            match st.inner.next().await {
                Some(Ok(chunk)) => {
                    if let Some(u) = chunk.usage {
                        st.observed_usage = Some(u);
                    }
                    for choice in chunk.choices {
                        if let Some(text) = choice.delta.content {
                            if !text.is_empty() {
                                let block_index = match st.text_block_index {
                                    Some(index) => index,
                                    None => {
                                        let index = st.next_block_index;
                                        st.next_block_index += 1;
                                        st.text_block_index = Some(index);
                                        st.queue.push_back(format_sse(
                                            "content_block_start",
                                            &json!({
                                                "type": "content_block_start",
                                                "index": index,
                                                "content_block": { "type": "text", "text": "" }
                                            }),
                                        ));
                                        index
                                    }
                                };
                                st.output_chars = st.output_chars.saturating_add(text.len());
                                st.queue.push_back(format_sse(
                                    "content_block_delta",
                                    &json!({
                                        "type": "content_block_delta",
                                        "index": block_index,
                                        "delta": { "type": "text_delta", "text": text }
                                    }),
                                ));
                            }
                        }
                        if let Some(calls) = choice
                            .delta
                            .extra
                            .get("tool_calls")
                            .and_then(Value::as_array)
                        {
                            for call in calls {
                                let Some(tool_index) = call.get("index").and_then(Value::as_u64)
                                else {
                                    continue;
                                };
                                let block_index = match st
                                    .tool_blocks
                                    .iter()
                                    .find(|(index, _)| *index == tool_index)
                                    .map(|(_, block_index)| *block_index)
                                {
                                    Some(index) => index,
                                    None => {
                                        if let Some(text_index) = st.text_block_index.take() {
                                            st.queue.push_back(format_sse(
                                                "content_block_stop",
                                                &json!({
                                                    "type": "content_block_stop",
                                                    "index": text_index
                                                }),
                                            ));
                                        }
                                        let index = st.next_block_index;
                                        st.next_block_index += 1;
                                        let id = call
                                            .get("id")
                                            .and_then(Value::as_str)
                                            .map(str::to_owned)
                                            .unwrap_or_else(|| format!("call_{tool_index}"));
                                        let name = call
                                            .get("function")
                                            .and_then(|function| function.get("name"))
                                            .and_then(Value::as_str)
                                            .unwrap_or("");
                                        st.queue.push_back(format_sse(
                                            "content_block_start",
                                            &json!({
                                                "type": "content_block_start",
                                                "index": index,
                                                "content_block": {
                                                    "type": "tool_use",
                                                    "id": id,
                                                    "name": name,
                                                    "input": {}
                                                }
                                            }),
                                        ));
                                        st.tool_blocks.push((tool_index, index));
                                        st.has_tool_calls = true;
                                        index
                                    }
                                };
                                if let Some(arguments) = call
                                    .get("function")
                                    .and_then(|function| function.get("arguments"))
                                    .and_then(Value::as_str)
                                {
                                    st.output_chars =
                                        st.output_chars.saturating_add(arguments.len());
                                    st.queue.push_back(format_sse(
                                        "content_block_delta",
                                        &json!({
                                            "type": "content_block_delta",
                                            "index": block_index,
                                            "delta": {
                                                "type": "input_json_delta",
                                                "partial_json": arguments
                                            }
                                        }),
                                    ));
                                }
                            }
                        }
                    }
                }
                Some(Err(err)) => {
                    st.breakers.record_failure(st.meta.provider_id);
                    st.done = true;
                    let msg = err.to_string();
                    let in_tok = st.meta.prompt_tokens_fallback;
                    let out_tok = estimate_completion_tokens(st.output_chars);
                    let cost = compute_estimated_cost(in_tok, out_tok, st.meta.pricing);
                    st.sink
                        .record(
                            UsageInput {
                                workspace_id: st.meta.workspace_id,
                                provider_id: Some(st.meta.provider_id),
                                account_id: Some(st.meta.account_id),
                                model: st.meta.model.clone(),
                                source: "GATEWAY".to_string(),
                                input_tokens: Some(in_tok),
                                output_tokens: Some(out_tok),
                                estimated_cost: cost,
                                status: "FAILED".to_string(),
                                request_id: Some(st.meta.request_id.clone()),
                            },
                            ActivityInput {
                                workspace_id: st.meta.workspace_id,
                                actor_user_identity_id: None,
                                action: "GATEWAY_REQUEST".to_string(),
                                resource_type: "model".to_string(),
                                resource_id: Some(st.meta.model.clone()),
                                request_id: Some(st.meta.request_id.clone()),
                                metadata: json!({ "status": "FAILED", "protocol": "anthropic", "error": msg }),
                            },
                        )
                        .await;
                    st.queue.push_back(format_sse(
                        "error",
                        &json!({ "type": "error", "error": { "type": "api_error", "message": msg } }),
                    ));
                }
                None => {
                    st.breakers.record_success(st.meta.provider_id);
                    st.done = true;
                    let (in_tok, out_tok) = match st.observed_usage {
                        Some(ref u) => (
                            if u.prompt_tokens > 0 {
                                u.prompt_tokens as i32
                            } else {
                                st.meta.prompt_tokens_fallback
                            },
                            if u.completion_tokens > 0 {
                                u.completion_tokens as i32
                            } else {
                                estimate_completion_tokens(st.output_chars)
                            },
                        ),
                        None => (
                            st.meta.prompt_tokens_fallback,
                            estimate_completion_tokens(st.output_chars),
                        ),
                    };
                    let cost = compute_estimated_cost(in_tok, out_tok, st.meta.pricing);
                    st.sink
                        .record(
                            UsageInput {
                                workspace_id: st.meta.workspace_id,
                                provider_id: Some(st.meta.provider_id),
                                account_id: Some(st.meta.account_id),
                                model: st.meta.model.clone(),
                                source: "GATEWAY".to_string(),
                                input_tokens: Some(in_tok),
                                output_tokens: Some(out_tok),
                                estimated_cost: cost,
                                status: "COMPLETED".to_string(),
                                request_id: Some(st.meta.request_id.clone()),
                            },
                            ActivityInput {
                                workspace_id: st.meta.workspace_id,
                                actor_user_identity_id: None,
                                action: "GATEWAY_REQUEST".to_string(),
                                resource_type: "model".to_string(),
                                resource_id: Some(st.meta.model.clone()),
                                request_id: Some(st.meta.request_id.clone()),
                                metadata: json!({
                                    "status": "COMPLETED",
                                    "protocol": "anthropic",
                                    "input_tokens": in_tok,
                                    "output_tokens": out_tok
                                }),
                            },
                        )
                        .await;
                    if let Some(block_index) = st.text_block_index.take() {
                        st.queue.push_back(format_sse(
                            "content_block_stop",
                            &json!({ "type": "content_block_stop", "index": block_index }),
                        ));
                    }
                    for (_, block_index) in &st.tool_blocks {
                        st.queue.push_back(format_sse(
                            "content_block_stop",
                            &json!({ "type": "content_block_stop", "index": block_index }),
                        ));
                    }
                    st.queue.push_back(format_sse(
                        "message_delta",
                        &json!({
                            "type": "message_delta",
                            "delta": {
                                "stop_reason": if st.has_tool_calls { "tool_use" } else { "end_turn" },
                                "stop_sequence": null
                            },
                            "usage": { "output_tokens": out_tok }
                        }),
                    ));
                    st.queue.push_back(format_sse(
                        "message_stop",
                        &json!({ "type": "message_stop" }),
                    ));
                    // Emit a final `data: [DONE]` frame so OpenAI-protocol clients
                    // that also speak the Anthropic endpoint (e.g. Cursor, Claude Code)
                    // detect the end-of-stream correctly.
                    st.queue.push_back("data: [DONE]\n\n".to_string());
                }
            }
        }
    }))
}

pub async fn messages_handler(
    State(state): State<AiHubState>,
    headers: HeaderMap,
    Json(req): Json<AnthropicMessagesRequest>,
) -> Response {
    let workspace_id = match authenticate(&state, &headers).await {
        Ok(ws) => ws,
        Err((status, msg)) => return error_response(status, msg),
    };
    let request_id = extract_request_id(&headers);
    let requested_model = req.model.clone();
    let is_stream = req.stream;
    let mut chat_req = to_openai_request(req);
    token_saver::apply_from_headers_and_request(&headers, &mut chat_req);

    if is_stream {
        match execute_streaming_raw(&state, workspace_id, &request_id, chat_req).await {
            Ok((stream, mut meta)) => {
                meta.client_meta = Some(crate::gateway::extract_client_meta(&headers));
                let sink: Arc<dyn StreamMetricsSink> = Arc::new(PgPoolMetricsSink {
                    pool: state.pool.clone(),
                });
                let sse = build_anthropic_sse_stream(
                    stream,
                    state.breakers.clone(),
                    sink,
                    meta,
                    requested_model,
                );
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .header("cache-control", "no-cache")
                    .body(Body::from_stream(sse))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
            }
            Err((status, msg)) => error_response(status, msg),
        }
    } else {
        match execute_non_streaming(&state, workspace_id, &request_id, chat_req).await {
            Ok(exec) => Json(from_openai_response(exec.response, &requested_model)).into_response(),
            Err((status, msg)) => error_response(status, msg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ChatChoice;

    #[test]
    fn converts_anthropic_request_with_system_and_tools() {
        let req = AnthropicMessagesRequest {
            model: "auto-free".to_string(),
            system: Some(json!([{ "type": "text", "text": "You are helpful." }])),
            messages: vec![
                json!({ "role": "user", "content": "Run ls" }),
                json!({
                    "role": "assistant",
                    "content": [{ "type": "tool_use", "id": "tu_1", "name": "bash", "input": { "cmd": "ls" } }]
                }),
                json!({
                    "role": "user",
                    "content": [{ "type": "tool_result", "tool_use_id": "tu_1", "content": "Cargo.toml" }]
                }),
            ],
            max_tokens: Some(1024),
            temperature: Some(0.2),
            stream: false,
            tools: Some(vec![json!({
                "name": "bash",
                "description": "Execute shell",
                "input_schema": { "type": "object", "properties": { "cmd": { "type": "string" } } }
            })]),
            tool_choice: Some(json!({ "type": "auto" })),
        };

        let openai = to_openai_request(req);
        assert_eq!(openai.messages.len(), 4);
        assert_eq!(openai.messages[0].role, "system");
        assert_eq!(openai.messages[2].role, "assistant");
        assert!(openai.messages[2].extra.contains_key("tool_calls"));
        assert_eq!(openai.messages[3].role, "tool");
        assert_eq!(
            openai.messages[3]
                .extra
                .get("tool_call_id")
                .and_then(Value::as_str),
            Some("tu_1")
        );
        assert!(openai.extra.contains_key("tools"));
    }

    #[test]
    fn converts_openai_tool_call_response_to_anthropic() {
        let mut msg_extra = Map::new();
        msg_extra.insert(
            "tool_calls".to_string(),
            json!([{ "id": "call_9", "type": "function", "function": { "name": "read_file", "arguments": "{\"path\":\"README.md\"}" } }]),
        );
        let resp = ChatResponse {
            id: "cmpl-1".to_string(),
            model: "gemini-2.5-flash".to_string(),
            choices: vec![ChatChoice {
                index: 0,
                message: ChatMessage {
                    role: "assistant".to_string(),
                    content: Value::Null,
                    extra: msg_extra,
                },
                finish_reason: Some("tool_calls".to_string()),
                extra: Map::new(),
            }],
            usage: Usage {
                prompt_tokens: 15,
                completion_tokens: 8,
                total_tokens: 23,
            },
            extra: Map::new(),
        };

        let out = from_openai_response(resp, "claude-3-7-sonnet");
        assert_eq!(out.stop_reason, "tool_use");
        assert_eq!(out.content[0]["type"], "tool_use");
        assert_eq!(out.content[0]["name"], "read_file");
        assert_eq!(out.content[0]["input"]["path"], "README.md");
        assert_eq!(
            out.usage,
            AnthropicUsage {
                input_tokens: 15,
                output_tokens: 8
            }
        );
    }
}
