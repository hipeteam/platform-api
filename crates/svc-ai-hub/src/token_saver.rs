//! Opt-in Token Saver modes (`rtk` and `caveman`) inspired by 9Router / OmniRoute.
//!
//! Compresses oversized `role: "tool"` outputs and optionally injects terse-output
//! system instructions while leaving default requests completely untouched.

use crate::provider::{ChatMessage, ChatRequest};
use axum::http::HeaderMap;
use serde_json::{json, Value};

const TOOL_CONTENT_LIMIT_CHARS: usize = 6_000;
const HEAD_KEEP_CHARS: usize = 2_800;
const TAIL_KEEP_CHARS: usize = 2_000;
const CAVEMAN_DIRECTIVE: &str = "Be concise; omit filler and repetition.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenSaverMode {
    Off,
    Rtk,
    Caveman,
}

impl TokenSaverMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rtk" | "auto" => Self::Rtk,
            "caveman" => Self::Caveman,
            _ => Self::Off,
        }
    }
}

fn trim_tool_text(text: &str) -> Option<String> {
    let total_chars = text.chars().count();
    if total_chars <= TOOL_CONTENT_LIMIT_CHARS {
        return None;
    }
    let head_end = text
        .char_indices()
        .nth(HEAD_KEEP_CHARS)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len());
    let tail_start = text
        .char_indices()
        .rev()
        .nth(TAIL_KEEP_CHARS - 1)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len());
    let trimmed = total_chars.saturating_sub(HEAD_KEEP_CHARS + TAIL_KEEP_CHARS);
    Some(format!(
        "{}\n\n[... trimmed {} chars by AI Gateway Token Saver ...]\n\n{}",
        &text[..head_end],
        trimmed,
        &text[tail_start..]
    ))
}

/// Apply `mode` in-place to `request`.
pub fn apply_token_saver(mode: TokenSaverMode, request: &mut ChatRequest) {
    if mode == TokenSaverMode::Off {
        return;
    }
    for msg in &mut request.messages {
        if msg.role == "tool" {
            if let Some(s) = msg.content.as_str() {
                if let Some(compressed) = trim_tool_text(s) {
                    msg.content = Value::String(compressed);
                }
            }
        }
    }
    if mode == TokenSaverMode::Caveman {
        if let Some(sys) = request.messages.iter_mut().find(|m| m.role == "system") {
            match &mut sys.content {
                Value::String(text) if !text.contains(CAVEMAN_DIRECTIVE) => {
                    if !text.is_empty() && !text.ends_with(' ') {
                        text.push(' ');
                    }
                    text.push_str(CAVEMAN_DIRECTIVE);
                }
                Value::Array(parts) => {
                    parts.push(json!({ "type": "text", "text": CAVEMAN_DIRECTIVE }));
                }
                Value::Null => {
                    sys.content = Value::String(CAVEMAN_DIRECTIVE.to_string());
                }
                _ => {}
            }
        } else {
            request
                .messages
                .insert(0, ChatMessage::text("system", CAVEMAN_DIRECTIVE));
        }
    }
}

/// Extract `x-token-saver` from headers or `request.extra["x_token_saver"]`, strip
/// the custom field before upstream dispatch, and apply compression if enabled.
pub fn apply_from_headers_and_request(
    headers: &HeaderMap,
    request: &mut ChatRequest,
) -> TokenSaverMode {
    let body_mode = request.extra.remove("x_token_saver");
    let header_raw = headers
        .get("x-token-saver")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mode = header_raw
        .or_else(|| body_mode.as_ref().and_then(Value::as_str))
        .map(TokenSaverMode::parse)
        .unwrap_or(TokenSaverMode::Off);
    apply_token_saver(mode, request);
    mode
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtk_trims_oversized_utf8_tool_output_without_panicking() {
        let vietnamese_chunk = "Xin chào thế giới tiếng Việt! ";
        let long_tool = vietnamese_chunk.repeat(300); // > 6,000 chars with multi-byte UTF-8
        let mut req = ChatRequest {
            model: "gpt-4o-mini".to_string(),
            messages: vec![
                ChatMessage::text("user", "Inspect logs"),
                ChatMessage::text("tool", long_tool),
            ],
            ..Default::default()
        };

        apply_token_saver(TokenSaverMode::Rtk, &mut req);
        let compressed = req.messages[1].content.as_str().expect("string content");
        assert!(compressed.contains("trimmed"));
        assert!(compressed.chars().count() < 5_000);
        // Short user message stays unchanged, and no system message is injected in Rtk mode.
        assert_eq!(req.messages.len(), 2);
    }

    #[test]
    fn caveman_injects_or_appends_terse_directive_and_strips_extra_field() {
        let mut req = ChatRequest {
            model: "gpt-4o-mini".to_string(),
            messages: vec![ChatMessage::text("user", "Explain Rust lifetimes")],
            ..Default::default()
        };
        req.extra
            .insert("x_token_saver".to_string(), json!("caveman"));

        let mode = apply_from_headers_and_request(&HeaderMap::new(), &mut req);
        assert_eq!(mode, TokenSaverMode::Caveman);
        assert!(!req.extra.contains_key("x_token_saver"));
        assert_eq!(req.messages[0].role, "system");
        assert_eq!(
            req.messages[0].content.as_str(),
            Some("Be concise; omit filler and repetition.")
        );

        // Calling again appends gracefully only once when system message already has directive.
        apply_token_saver(TokenSaverMode::Caveman, &mut req);
        assert_eq!(
            req.messages[0].content.as_str(),
            Some("Be concise; omit filler and repetition.")
        );
    }
}
