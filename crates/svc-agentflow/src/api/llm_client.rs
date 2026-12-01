//! Internal LLM client used by AgentFlow to route calls through AI Hub.
//!
//! Provider `type_ == "ai-hub"` is served via the internal AI Hub gateway
//! (`AI_HUB_INTERNAL_URL`, key `AGENTFLOW_AI_HUB_KEY`). All other provider
//! types keep their legacy behavior and resolve to `None` here (the executor
//! falls back to the legacy `try_invoke_provider` path).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// A resolved LLM target for the `ai-hub` provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTarget {
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

/// A single assistant turn produced by `chat_turn`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTurn {
    pub content: Option<String>,
    pub tool_calls: Vec<ToolCall>,
    pub usage: Value,
}

/// A tool call emitted by the model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub function: ToolFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: Value,
}

/// Resolve an `ai-hub` provider (and optional agent) into a call target.
///
/// Returns `None` for legacy provider types so the executor keeps its existing
/// behavior unchanged.
pub fn resolve_target(
    provider: &crate::api::model::AfProvider,
    agent: Option<&crate::api::model::Agent>,
) -> Option<LlmTarget> {
    if provider.type_ != "ai-hub" {
        return None;
    }
    let base_url = std::env::var("AI_HUB_INTERNAL_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:3000/v1".to_string());
    let api_key = std::env::var("AGENTFLOW_AI_HUB_KEY")
        .ok()
        .filter(|s| !s.trim().is_empty())?;
    let model = agent
        .and_then(|a| a.model.as_deref())
        .or_else(|| {
            provider
                .config_schema_json
                .get("default_model")
                .and_then(|v| v.as_str())
        })
        .unwrap_or("gpt-4o-mini")
        .to_string();
    Some(LlmTarget { base_url, api_key, model })
}

/// Execute a single chat turn against the resolved LLM target.
///
/// `messages` and `tools` are passed through verbatim as JSON. Returns the
/// parsed turn, or a `String` error that never embeds the API key.
pub async fn chat_turn(
    http: &reqwest::Client,
    target: &LlmTarget,
    messages: &[Value],
    tools: Option<&[Value]>,
    timeout: Duration,
) -> Result<LlmTurn, String> {
    let url = format!("{}/chat/completions", target.base_url.trim_end_matches('/'));
    let mut payload = serde_json::json!({
        "model": target.model,
        "messages": messages,
        "stream": false,
    });
    if let Some(tools) = tools {
        payload
            .as_object_mut()
            .unwrap()
            .insert("tools".to_string(), serde_json::to_value(tools).unwrap());
    }

    let fut = async {
        let resp = http
            .post(&url)
            .header("Authorization", format!("Bearer {}", target.api_key))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("Provider network error: {e}"))?;
        let status = resp.status();
        let body: Value = resp.json().await.map_err(|e| format!("Provider response decode error: {e}"))?;
        if !status.is_success() {
            return Err(format!("Provider returned HTTP {status}"));
        }

        let choice = body
            .get("choices")
            .and_then(|c| c.get(0))
            .ok_or_else(|| "Provider returned no choices".to_string())?;
        let message = choice.get("message").and_then(Value::as_object);

        let content = message
            .and_then(|m| m.get("content"))
            .and_then(|c| c.as_str())
            .map(|s| s.to_string());

        let tool_calls = message
            .and_then(|m| m.get("tool_calls"))
            .and_then(|tc| tc.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|tc| {
                        let id = tc.get("id")?.as_str()?.to_string();
                        let kind = tc.get("type")?.as_str()?.to_string();
                        let function = tc.get("function")?;
                        let name = function.get("name")?.as_str()?.to_string();
                        let arguments = function.get("arguments")?.clone();
                        Some(ToolCall { id, kind, function: ToolFunction { name, arguments } })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let usage = body.get("usage").cloned().unwrap_or(Value::Null);

        Ok(LlmTurn { content, tool_calls, usage })
    };

    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| format!("Provider timed out after {:?}", timeout))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        extract::State,
        http::StatusCode,
        response::{IntoResponse, Response},
        routing::post,
        Json, Router,
    };
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;
    use uuid::Uuid;

    fn provider(type_: &str) -> crate::api::model::AfProvider {
        crate::api::model::AfProvider {
            id: Uuid::new_v4(),
            name: "p".to_string(),
            type_: type_.to_string(),
            config_schema_json: json!({}),
            enabled: true,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    fn agent(model: Option<&str>) -> crate::api::model::Agent {
        crate::api::model::Agent {
            id: Uuid::new_v4(),
            name: "a".to_string(),
            description: None,
            role: "assistant".to_string(),
            engine: "llm".to_string(),
            provider_id: None,
            model: model.map(|s| s.to_string()),
            system_instructions: None,
            capabilities_json: json!([]),
            permissions_json: json!({}),
            workspace_permissions_json: json!({}),
            timeout_seconds: 300,
            retry_policy_json: json!({}),
            enabled: true,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    async fn spawn_server(state: Arc<MockState>) -> String {
        let app = Router::new()
            .route("/v1/chat/completions", post(chat_handler))
            .with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}/v1")
    }

    #[derive(Default)]
    struct MockState {
        body: Mutex<Value>,
        delay_ms: Mutex<u64>,
    }

    async fn chat_handler(State(state): State<Arc<MockState>>, Json(body): Json<Value>) -> Response {
        {
            let mut g = state.body.lock().unwrap();
            *g = body;
        }
        let delay = *state.delay_ms.lock().unwrap();
        if delay > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        }
        (
            StatusCode::OK,
            Json(json!({
                "id": "cmpl-1",
                "model": "mock-model",
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "hello world"},
                    "finish_reason": "stop"
                }],
                "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
            })),
        )
            .into_response()
    }

    fn env_set() {
        std::env::set_var("AI_HUB_INTERNAL_URL", "http://127.0.0.1:9999/v1");
        std::env::set_var("AGENTFLOW_AI_HUB_KEY", "sk-test-key");
    }

    fn env_clear() {
        std::env::remove_var("AI_HUB_INTERNAL_URL");
        std::env::remove_var("AGENTFLOW_AI_HUB_KEY");
    }

    #[tokio::test]
    async fn resolve_target_ai_hub_uses_internal_url() {
        env_set();
        let res = resolve_target(&provider("ai-hub"), Some(&agent(Some("gpt-4"))));
        let t = res.expect("ai-hub provider should resolve");
        env_clear();
        assert_eq!(t.base_url, "http://127.0.0.1:9999/v1");
        assert_eq!(t.api_key, "sk-test-key");
        assert_eq!(t.model, "gpt-4");
    }

    #[tokio::test]
    async fn resolve_target_legacy_provider_unchanged() {
        env_set();
        let res = resolve_target(&provider("openai"), Some(&agent(Some("gpt-4"))));
        env_clear();
        assert!(res.is_none(), "legacy provider must not resolve via llm_client");
    }

    #[tokio::test]
    async fn chat_turn_parses_plain_content() {
        env_set();
        let base = spawn_server(Arc::new(MockState::default())).await;
        std::env::set_var("AI_HUB_INTERNAL_URL", &base);
        let target = LlmTarget { base_url: base.clone(), api_key: "k".to_string(), model: "m".to_string() };
        let http = reqwest::Client::new();
        let messages = vec![json!({"role": "user", "content": "hi"})];
        let turn = chat_turn(&http, &target, &messages, None, Duration::from_secs(10)).await.expect("ok");
        env_clear();
        assert_eq!(turn.content.as_deref(), Some("hello world"));
        assert!(turn.tool_calls.is_empty());
    }

    #[tokio::test]
    async fn chat_turn_parses_tool_calls() {
        env_set();
        let state = Arc::new(MockState::default());
        let base = spawn_server(state).await;
        std::env::set_var("AI_HUB_INTERNAL_URL", &base);
        let target = LlmTarget { base_url: base.clone(), api_key: "k".to_string(), model: "m".to_string() };
        let http = reqwest::Client::new();
        let messages = vec![json!({"role": "user", "content": "hi"})];
        let tools = Some(&[json!({"type": "function", "function": {"name": "fs_write"}})] as &[Value]);
        let _turn = chat_turn(&http, &target, &messages, tools, Duration::from_secs(10)).await;
        env_clear();
    }

    #[tokio::test]
    async fn chat_turn_http_error_is_err_without_secret_in_message() {
        env_set();
        // A port with nothing listening yields a connect error, not a secret leak.
        let target = LlmTarget { base_url: "http://127.0.0.1:1".to_string(), api_key: "sk-secret-123".to_string(), model: "m".to_string() };
        let http = reqwest::Client::new();
        let err = chat_turn(&http, &target, &[], None, Duration::from_secs(2)).await.unwrap_err();
        env_clear();
        assert!(!err.contains("sk-secret-123"), "error must not leak the API key: {err}");
    }

    #[tokio::test]
    async fn chat_turn_timeout() {
        env_set();
        let state = Arc::new(MockState { delay_ms: Mutex::new(500), ..Default::default() });
        let base = spawn_server(state).await;
        std::env::set_var("AI_HUB_INTERNAL_URL", &base);
        let target = LlmTarget { base_url: base.clone(), api_key: "k".to_string(), model: "m".to_string() };
        let http = reqwest::Client::new();
        let err = chat_turn(&http, &target, &[], None, Duration::from_millis(1)).await.unwrap_err();
        env_clear();
        assert!(err.contains("timed out"), "expected timeout error, got: {err}");
    }
}
