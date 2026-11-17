//! Incremental Server-Sent Events decoder for OpenAI-style streaming.
//!
//! Handles arbitrary chunk boundaries: bytes are buffered until a full line is
//! available, `data:` lines are parsed into [`StreamChunk`]s, and `data: [DONE]`
//! terminates the stream.

use crate::provider::StreamChunk;

#[derive(Debug, Clone)]
pub enum SseEvent {
    Chunk(StreamChunk),
    Done,
}

#[derive(Debug, Default)]
pub struct SseDecoder {
    buffer: String,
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
            if let Some(event) = parse_line(&line) {
                events.push(event);
            }
        }
        events
    }

    /// Flush any trailing buffered line (stream end without a final newline).
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let line = self.buffer.trim().to_string();
        self.buffer.clear();
        parse_line(&line).into_iter().collect()
    }
}

fn parse_line(line: &str) -> Option<SseEvent> {
    let payload = line.strip_prefix("data:")?.trim();
    if payload.is_empty() {
        return None;
    }
    if payload == "[DONE]" {
        return Some(SseEvent::Done);
    }
    serde_json::from_str::<StreamChunk>(payload)
        .ok()
        .map(SseEvent::Chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chunk_and_done() {
        let mut decoder = SseDecoder::new();
        let raw = b"data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[]}\n\ndata: [DONE]\n\n";
        let events = decoder.feed(raw);
        assert_eq!(events.len(), 2);
        assert!(matches!(events[0], SseEvent::Chunk(_)));
        assert!(matches!(events[1], SseEvent::Done));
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
            SseEvent::Done => panic!("expected chunk"),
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
