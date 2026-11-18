//! OpenAI-compatible provider implementation.

use crate::error::{classify_status, ProviderError};
use crate::provider::{
    ChatRequest, ChatResponse, LlmProvider, ModelInfo, ProviderStream, StreamChunk, StreamOptions,
};
use crate::sse::{SseDecoder, SseEvent};
use async_trait::async_trait;
use futures::StreamExt;
use std::collections::VecDeque;
use std::time::Duration;

/// A provider that speaks the OpenAI `/v1` protocol against any compatible base
/// URL (OpenAI, OpenRouter, Groq, Together, vLLM, ...).
pub struct OpenAiCompatibleProvider {
    name: String,
    base_url: String,
    api_key: String,
    http: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        name: impl Into<String>,
        base_url: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            name: name.into(),
            base_url: base_url.into(),
            api_key: api_key.into(),
            http,
        }
    }

    fn endpoint(&self, path: &str) -> String {
        join_url(&self.base_url, path)
    }

    fn auth_header(&self) -> String {
        format!("Bearer {}", self.api_key)
    }
}

/// Join a base URL and a path without duplicating slashes.
pub fn join_url(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    let path = path.trim_start_matches('/');
    if path.is_empty() {
        base.to_string()
    } else {
        format!("{}/{}", base, path)
    }
}

fn push_sse_events(
    queue: &mut VecDeque<Result<StreamChunk, ProviderError>>,
    done: &mut bool,
    events: Vec<SseEvent>,
) {
    for event in events {
        match event {
            SseEvent::Chunk(chunk) => queue.push_back(Ok(chunk)),
            SseEvent::Error(msg) => {
                queue.push_back(Err(ProviderError::Server(msg)));
                *done = true;
                break;
            }
            SseEvent::Done => {
                *done = true;
                break;
            }
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiCompatibleProvider {
    fn name(&self) -> &str {
        &self.name
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let response = self
            .http
            .get(self.endpoint("/models"))
            .header("Authorization", self.auth_header())
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        let status = response.status();
        let body = response
            .json::<serde_json::Value>()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if !status.is_success() {
            return Err(classify_status(status, body));
        }
        let data = body
            .get("data")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(data
            .into_iter()
            .filter_map(|model| serde_json::from_value(model).ok())
            .collect())
    }

    async fn complete(&self, request: &ChatRequest) -> Result<ChatResponse, ProviderError> {
        let mut payload = request.clone();
        payload.stream = false;
        payload.stream_options = None;
        let response = self
            .http
            .post(self.endpoint("/chat/completions"))
            .header("Authorization", self.auth_header())
            .json(&payload)
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        let status = response.status();
        let body = response
            .json::<serde_json::Value>()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        if !status.is_success() {
            return Err(classify_status(status, body));
        }
        serde_json::from_value(body)
            .map_err(|e| ProviderError::Server(format!("invalid response: {e}")))
    }

    async fn stream(&self, request: &ChatRequest) -> Result<ProviderStream, ProviderError> {
        let mut payload = request.clone();
        payload.stream = true;
        if payload.stream_options.is_none() {
            payload.stream_options = Some(StreamOptions {
                include_usage: true,
            });
        }
        let response = self
            .http
            .post(self.endpoint("/chat/completions"))
            .header("Authorization", self.auth_header())
            .json(&payload)
            .send()
            .await
            .map_err(|e| ProviderError::Network(e.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            let text = response.text().await.unwrap_or_default();
            return Err(classify_status(status, text));
        }

        let inner = response.bytes_stream();
        let state = (
            inner,
            SseDecoder::new(),
            VecDeque::<Result<StreamChunk, ProviderError>>::new(),
            false,
        );
        let stream = futures::stream::unfold(state, |state| async move {
            let (mut inner, mut decoder, mut queue, mut done) = state;
            loop {
                if let Some(item) = queue.pop_front() {
                    return Some((item, (inner, decoder, queue, done)));
                }
                if done {
                    return None;
                }
                match inner.next().await {
                    Some(Ok(bytes)) => {
                        let events = decoder.feed(&bytes);
                        push_sse_events(&mut queue, &mut done, events);
                    }
                    Some(Err(e)) => {
                        done = true;
                        return Some((
                            Err(ProviderError::Network(e.to_string())),
                            (inner, decoder, queue, done),
                        ));
                    }
                    None => {
                        let events = decoder.finish();
                        push_sse_events(&mut queue, &mut done, events);
                        done = true;
                    }
                }
            }
        });
        Ok(Box::pin(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_urls_without_double_slashes() {
        assert_eq!(join_url("http://x/v1/", "/chat"), "http://x/v1/chat");
        assert_eq!(join_url("http://x/v1", "chat"), "http://x/v1/chat");
        assert_eq!(join_url("http://x/v1/", "models"), "http://x/v1/models");
        assert_eq!(join_url("http://x", ""), "http://x");
    }

    #[test]
    fn provider_name_is_exposed() {
        let provider = OpenAiCompatibleProvider::new("fake", "http://localhost:1234/v1", "k");
        assert_eq!(provider.name(), "fake");
    }
}
