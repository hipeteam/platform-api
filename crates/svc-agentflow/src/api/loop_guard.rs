use super::llm_client::LlmTurn;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy)]
pub struct LoopLimits {
    pub max_iterations: u32,
    pub max_total_tokens: u32,
    pub repeat_threshold: u8,
}

impl Default for LoopLimits {
    fn default() -> Self {
        Self {
            max_iterations: 20,
            max_total_tokens: 200_000,
            repeat_threshold: 3,
        }
    }
}

pub(super) struct LoopGuard {
    limits: LoopLimits,
    total_tokens: u32,
    repeated_calls: HashMap<String, u8>,
    malformed_calls: HashMap<String, u8>,
}

impl LoopGuard {
    pub(super) fn new(limits: LoopLimits) -> Result<Self, String> {
        if limits.max_iterations == 0 || limits.repeat_threshold == 0 {
            return Err("Tool loop limits must be greater than zero".to_string());
        }
        Ok(Self {
            limits,
            total_tokens: 0,
            repeated_calls: HashMap::new(),
            malformed_calls: HashMap::new(),
        })
    }

    pub(super) fn max_iterations(&self) -> u32 {
        self.limits.max_iterations
    }

    pub(super) fn record_turn(&mut self, turn: &LlmTurn) -> Result<(), String> {
        let tokens = turn_tokens(&turn.usage, turn);
        self.total_tokens = self.total_tokens.saturating_add(tokens);
        if self.total_tokens > self.limits.max_total_tokens {
            return Err(format!(
                "Tool loop exceeded token budget ({} > {})",
                self.total_tokens, self.limits.max_total_tokens
            ));
        }
        Ok(())
    }

    pub(super) fn record_call(
        &mut self,
        signature: String,
        call_id: String,
        malformed: bool,
    ) -> Result<(), String> {
        let call_count = self.repeated_calls.entry(signature.clone()).or_default();
        *call_count = call_count.saturating_add(1);
        if malformed {
            let malformed_count = self.malformed_calls.entry(call_id).or_default();
            *malformed_count = malformed_count.saturating_add(1);
            if *malformed_count > 1 {
                return Err("Tool loop repeated malformed tool arguments".to_string());
            }
        } else if *call_count >= self.limits.repeat_threshold {
            return Err(format!(
                "Tool loop detected an identical call repeated {} times",
                call_count
            ));
        }
        Ok(())
    }
}

fn turn_tokens(usage: &Value, turn: &LlmTurn) -> u32 {
    usage
        .get("total_tokens")
        .and_then(Value::as_u64)
        .or_else(|| {
            usage
                .get("prompt_tokens")
                .and_then(Value::as_u64)
                .zip(usage.get("completion_tokens").and_then(Value::as_u64))
                .map(|(prompt, completion)| prompt.saturating_add(completion))
        })
        .map(|tokens| u32::try_from(tokens).unwrap_or(u32::MAX))
        .unwrap_or_else(|| {
            let bytes = serde_json::to_vec(turn).map_or(0, |encoded| encoded.len());
            u32::try_from(bytes.saturating_add(3) / 4).unwrap_or(u32::MAX)
        })
}

pub(super) fn redact_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(redact_text(text)),
        Value::Array(values) => Value::Array(values.iter().map(redact_value).collect()),
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| {
                    let upper = key.to_ascii_uppercase();
                    let value = if [
                        "KEY",
                        "TOKEN",
                        "SECRET",
                        "PASSWORD",
                        "AUTHORIZATION",
                        "CREDENTIAL",
                    ]
                    .iter()
                    .any(|marker| upper.contains(marker))
                    {
                        Value::String("[REDACTED]".to_string())
                    } else {
                        redact_value(value)
                    };
                    (key.clone(), value)
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn redact_text(text: &str) -> String {
    let mut redacted = text.to_string();
    let mut offset = 0;
    while let Some(relative) = redacted[offset..].to_ascii_lowercase().find("bearer ") {
        let start = offset + relative + "bearer ".len();
        if redacted[start..].starts_with("[REDACTED]") {
            offset = start + "[REDACTED]".len();
            continue;
        }
        let end = token_end(&redacted, start);
        redacted.replace_range(start..end, "[REDACTED]");
        offset = start + "[REDACTED]".len();
    }
    for prefix in ["sk-", "AIza", "ghp_", "gho_"] {
        let mut offset = 0;
        while let Some(relative) = redacted[offset..]
            .to_ascii_lowercase()
            .find(&prefix.to_ascii_lowercase())
        {
            let start = offset + relative;
            let end = token_end(&redacted, start);
            redacted.replace_range(start..end, "[REDACTED]");
            offset = start + "[REDACTED]".len();
        }
    }
    redact_assignments(&redacted)
}

fn redact_assignments(text: &str) -> String {
    let mut redacted = String::new();
    let mut copied_until = 0;
    let mut index = 0;
    while index < text.len() {
        let character = text[index..].chars().next().unwrap_or_default();
        let width = character.len_utf8();
        if matches!(character, '=' | ':') {
            let key_start = text[..index]
                .rfind(|value: char| value.is_whitespace() || matches!(value, '{' | '[' | ','))
                .map(|position| {
                    position
                        + text[position..]
                            .chars()
                            .next()
                            .unwrap_or_default()
                            .len_utf8()
                })
                .unwrap_or(0);
            let key = text[key_start..index]
                .trim_matches(|value: char| !value.is_ascii_alphanumeric() && value != '_')
                .to_ascii_uppercase();
            if [
                "KEY",
                "TOKEN",
                "SECRET",
                "PASSWORD",
                "AUTHORIZATION",
                "CREDENTIAL",
            ]
            .iter()
            .any(|marker| key.contains(marker))
            {
                let mut value_start = index + width;
                while value_start < text.len()
                    && text[value_start..]
                        .chars()
                        .next()
                        .map(char::is_whitespace)
                        .unwrap_or(false)
                {
                    value_start += text[value_start..]
                        .chars()
                        .next()
                        .unwrap_or_default()
                        .len_utf8();
                }
                let quote = text[value_start..]
                    .chars()
                    .next()
                    .filter(|value| matches!(value, '"' | '\''));
                let content_start = value_start + quote.map(char::len_utf8).unwrap_or(0);
                let content_end = if let Some(quote) = quote {
                    text[content_start..]
                        .find(quote)
                        .map(|offset| content_start + offset)
                        .unwrap_or(text.len())
                } else {
                    text[content_start..]
                        .find(|value: char| {
                            value.is_whitespace() || matches!(value, ',' | ';' | '}' | ']')
                        })
                        .map(|offset| content_start + offset)
                        .unwrap_or(text.len())
                };
                redacted.push_str(&text[copied_until..content_start]);
                redacted.push_str("[REDACTED]");
                copied_until = content_end;
                index = content_end;
                continue;
            }
        }
        index += width;
    }
    redacted.push_str(&text[copied_until..]);
    redacted
}

fn token_end(text: &str, start: usize) -> usize {
    text[start..]
        .find(|character: char| {
            character.is_whitespace() || matches!(character, '"' | '\'' | ',' | ']' | '}' | ';')
        })
        .map(|end| start + end)
        .unwrap_or(text.len())
}

#[cfg(test)]
mod tests {
    use super::{LoopGuard, LoopLimits};

    #[test]
    fn malformed_retries_are_keyed_by_call_id_not_signature() {
        let mut guard = LoopGuard::new(LoopLimits::default()).unwrap();

        guard
            .record_call("same_signature".to_string(), "call-1".to_string(), true)
            .unwrap();
        assert!(
            guard
                .record_call(
                    "different_signature".to_string(),
                    "call-1".to_string(),
                    true,
                )
                .is_err()
        );
    }
}
