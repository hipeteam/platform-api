//! Incremental Server-Sent Events decoder for OpenAI-style streaming.
//!
//! Handles arbitrary chunk boundaries: bytes are buffered until a full line is
//! available, `data:` lines are parsed into [`StreamChunk`]s (including final
//! `usage` blocks) or upstream [`SseEvent::Error`] payloads, and `data: [DONE]`
//! terminates the stream.

use crate::provider::StreamChunk;
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum SseEvent {
    Chunk(StreamChunk),
    Error(String),
    Done,
}

#[derive(Debug, Default)]
pub struct SseDecoder {
    buffer: String,
    current_event: Option<String>,
}

impl SseDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed raw bytes and return any complete events decoded so far.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.buffer.push_str(&String::from_utf8_lossy(bytes));
        let mut events = Vec::new();
        while let Some(pos) = self.buffer.find('\n') {
            let line = self.buffer[..pos].trim_end_matches('\r').to_string();
            self.buffer.drain(..=pos);
            if let Some(event) = self.process_line(&line) {
                events.push(event);
            }
        }
        events
    }

    /// Flush any trailing buffered line (stream end without a final newline).
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let line = self.buffer.trim().to_string();
        self.buffer.clear();
        self.process_line(&line).into_iter().collect()
    }

    fn process_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            self.current_event = None;
            return None;
        }
        if let Some(ev) = line.strip_prefix("event:") {
            let name = ev.trim();
            self.current_event = if name.is_empty() {
                None
            } else {
                Some(name.to_ascii_lowercase())
            };
            return None;
        }
        let is_error_event = self.current_event.as_deref() == Some("error");
        let payload = line.strip_prefix("data:")?.trim();
        self.current_event = None;
        parse_payload(payload, is_error_event)
    }
}

fn extract_error_message(val: &Value) -> Option<String> {
    let err = val.get("error")?;
    if err.is_null() {
        return None;
    }
    if let Some(msg) = err.get("message").and_then(Value::as_str) {
        return Some(msg.to_string());
    }
    if let Some(msg) = err.as_str() {
        return Some(msg.to_string());
    }
    Some(err.to_string())
}

fn parse_payload(payload: &str, is_error_event: bool) -> Option<SseEvent> {
    if payload.is_empty() {
        return None;
    }
    if payload == "[DONE]" {
        return Some(SseEvent::Done);
    }
    if let Ok(val) = serde_json::from_str::<Value>(payload) {
        if let Some(err_msg) = extract_error_message(&val) {
            return Some(SseEvent::Error(err_msg));
        }
        if is_error_event {
            let msg = val
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| val.to_string());
            return Some(SseEvent::Error(msg));
        }
        return serde_json::from_value::<StreamChunk>(val)
            .ok()
            .map(SseEvent::Chunk);
    }
    if is_error_event {
        return Some(SseEvent::Error(payload.to_string()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chunk_usage_and_done() {
        let mut decoder = SseDecoder::new();
        let raw = b"data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5,\"total_tokens\":15}}\n\ndata: [DONE]\n\n";
        let events = decoder.feed(raw);
        assert_eq!(events.len(), 2);
        match &events[0] {
            SseEvent::Chunk(chunk) => {
                let usage = chunk.usage.as_ref().expect("usage parsed");
                assert_eq!(usage.prompt_tokens, 10);
                assert_eq!(usage.completion_tokens, 5);
                assert_eq!(usage.total_tokens, 15);
            }
            _ => panic!("expected chunk"),
        }
        assert!(matches!(events[1], SseEvent::Done));
    }

    #[test]
    fn parses_error_event_and_error_json_payload() {
        let mut decoder = SseDecoder::new();
        let raw = b"event: error\ndata: {\"error\":{\"message\":\"upstream overloaded\"}}\n\n";
        let events = decoder.feed(raw);
        assert_eq!(events.len(), 1);
        match &events[0] {
            SseEvent::Error(msg) => assert_eq!(msg, "upstream overloaded"),
            _ => panic!("expected error"),
        }
    }

    #[test]
    fn handles_split_across_chunks() {
        let mut decoder = SseDecoder::new();
        assert!(decoder.feed(b"data: {\"id\":\"1\"").is_empty());
        let events = decoder.feed(b",\"model\":\"m\",\"choices\":[]}\n");
        assert_eq!(events.len(), 1);
        match &events[0] {
            SseEvent::Chunk(chunk) => {
                assert_eq!(chunk.id, "1");
                assert_eq!(chunk.model, "m");
            }
            _ => panic!("expected chunk"),
        }
    }

    #[test]
    fn finish_flushes_trailing_line() {
        let mut decoder = SseDecoder::new();
        assert!(decoder
            .feed(b"data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[]}")
            .is_empty());
        let events = decoder.finish();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], SseEvent::Chunk(_)));
    }

    #[test]
    fn ignores_comments_and_blank_lines() {
        let mut decoder = SseDecoder::new();
        let events =
            decoder.feed(b": keep-alive\n\ndata: {\"id\":\"1\",\"model\":\"m\",\"choices\":[]}\n");
        assert_eq!(events.len(), 1);
    }
}
