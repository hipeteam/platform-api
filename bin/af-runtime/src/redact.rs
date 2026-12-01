use once_cell::sync::Lazy;
use regex::Regex;

static BEARER_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(Bearer\s+)([^\s]+)").expect("valid bearer regex"));

static API_KEY_PATTERNS: Lazy<Vec<(Regex, &'static str)>> = Lazy::new(|| {
    vec![
        (
            Regex::new(r"(sk-[a-zA-Z0-9]{32,})").expect("valid sk regex"),
            "sk-***REDACTED***",
        ),
        (
            Regex::new(r"(AIza[a-zA-Z0-9_\-]{34,})").expect("valid AIza regex"),
            "AIza***REDACTED***",
        ),
        (
            Regex::new(r"(ghp_[a-zA-Z0-9]{36,})").expect("valid ghp regex"),
            "ghp_***REDACTED***",
        ),
        (
            Regex::new(r"(gho_[a-zA-Z0-9]{36,})").expect("valid gho regex"),
            "gho_***REDACTED***",
        ),
        (
            Regex::new(r"(ghu_[a-zA-Z0-9]{36,})").expect("valid ghu regex"),
            "ghu_***REDACTED***",
        ),
        (
            Regex::new(r"(ghs_[a-zA-Z0-9]{36,})").expect("valid ghs regex"),
            "ghs_***REDACTED***",
        ),
        (
            Regex::new(r"(glpat-[a-zA-Z0-9_\-]{20,})").expect("valid glpat regex"),
            "glpat-***REDACTED***",
        ),
        // Short token patterns (CR-02): redact identifiable prefixes regardless of length
        (
            Regex::new(r"(sk-[a-zA-Z0-9_\-]+)").expect("valid short sk regex"),
            "sk-***REDACTED***",
        ),
        (
            Regex::new(r"(AIza[a-zA-Z0-9_\-]+)").expect("valid short AIza regex"),
            "AIza***REDACTED***",
        ),
    ]
});

static ENV_ASSIGNMENT_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?m)^(\s*)([A-Za-z_][A-Za-z0-9_]*=(?:"[^"]*"|'[^']*'|[^\s#]*))"#)
        .expect("valid env assignment regex")
});

static SECRET_ENV_PATTERNS: Lazy<Vec<Regex>> = Lazy::new(|| {
    let secret_patterns = [
        "KEY",
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "PWD",
        "ACCESS_KEY",
        "SECRET_KEY",
        "API_KEY",
        "AUTH_TOKEN",
        "PRIVATE_KEY",
        "CLIENT_SECRET",
        "WEBHOOK_SECRET",
    ];
    secret_patterns
        .iter()
        .map(|pattern| {
            Regex::new(&format!(r"(?i)({}=)([^\s#]+)", regex::escape(pattern)))
                .expect("valid secret env regex")
        })
        .collect()
});

pub fn redact(s: &str) -> String {
    let mut result = s.to_string();

    result = redact_bearer_tokens(&result);
    result = redact_api_keys(&result);
    result = redact_env_assignments(&result);
    result = redact_secret_env_vars(&result);

    result
}

fn redact_bearer_tokens(s: &str) -> String {
    BEARER_RE
        .replace_all(s, |caps: &regex::Captures| {
            format!("{}***REDACTED***", &caps[1])
        })
        .to_string()
}

fn redact_api_keys(s: &str) -> String {
    let mut result = s.to_string();
    for (re, replacement) in API_KEY_PATTERNS.iter() {
        result = re.replace_all(&result, *replacement).to_string();
    }
    result
}

fn redact_env_assignments(s: &str) -> String {
    ENV_ASSIGNMENT_RE
        .replace_all(s, |caps: &regex::Captures| {
            let var_part = &caps[2];
            if is_secret_var_name(var_part.split('=').next().unwrap_or("")) {
                format!("{}***REDACTED***", &caps[1])
            } else {
                caps[0].to_string()
            }
        })
        .to_string()
}

fn redact_secret_env_vars(s: &str) -> String {
    let mut result = s.to_string();
    for re in SECRET_ENV_PATTERNS.iter() {
        result = re
            .replace_all(&result, |caps: &regex::Captures| {
                format!("{}***REDACTED***", &caps[1])
            })
            .to_string();
    }
    result
}

fn is_secret_var_name(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper.contains("KEY")
        || upper.contains("TOKEN")
        || upper.contains("SECRET")
        || upper.contains("PASSWORD")
        || upper.contains("PASSWD")
}

pub fn cap(s: String, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }

    let mut truncated = String::with_capacity(max_bytes + 50);
    let mut bytes_written = 0;
    let chars = s.chars();

    for ch in chars {
        let char_len = ch.len_utf8();
        if bytes_written + char_len > max_bytes {
            break;
        }
        truncated.push(ch);
        bytes_written += char_len;
    }

    truncated.push_str("\n... [TRUNCATED] ...\n");
    (truncated, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_bearer() {
        let input = "Authorization: Bearer sk-abcdef1234567890";
        let output = redact(input);
        assert!(output.contains("***REDACTED***"));
        assert!(!output.contains("sk-abcdef1234567890"));
    }

    #[test]
    fn redacts_env_assignment() {
        let input = "export API_KEY=sk-abcdef1234567890";
        let output = redact(input);
        assert!(output.contains("***REDACTED***"));
        assert!(!output.contains("sk-abcdef1234567890"));
    }

    #[test]
    fn redacts_common_key_prefixes() {
        let inputs = vec![
            "sk-abcdef1234567890abcdef1234567890abcd",
            "AIzaSyAbcdefghijklmnopqrstuvwxyz123456",
            "ghp_abcdefghijklmnopqrstuvwxyz1234567890",
        ];
        for input in inputs {
            let output = redact(input);
            assert!(
                output.contains("***REDACTED***"),
                "Failed to redact: {}",
                input
            );
            assert!(
                !output.contains(input),
                "Original key still present: {}",
                input
            );
        }
    }

    #[test]
    fn cap_never_splits_utf8() {
        let input = "hello 🌍 world";
        let (output, truncated) = cap(input.to_string(), 10);
        assert!(truncated);
        assert!(std::str::from_utf8(output.as_bytes()).is_ok());
    }

    #[test]
    fn cap_reports_truncated() {
        let input = "a".repeat(1000);
        let (output, truncated) = cap(input, 100);
        assert!(truncated);
        assert!(output.len() > 100);
        assert!(output.contains("[TRUNCATED]"));
    }

    #[test]
    fn redact_is_idempotent() {
        let input = "Bearer token123";
        let once = redact(input);
        let twice = redact(&once);
        assert_eq!(once, twice);
    }

    #[test]
    fn redact_short_sk_tokens() {
        let inputs = vec![
            "sk-TESTSECRET123",
            "sk-short",
            "sk-a1b2c3",
        ];
        for input in inputs {
            let output = redact(input);
            assert!(
                output.contains("***REDACTED***"),
                "Failed to redact short sk-: {}",
                input
            );
            assert!(
                !output.contains(input),
                "Original short sk- token still present: {}",
                input
            );
        }
    }

    #[test]
    fn redact_short_aiza_tokens() {
        let inputs = vec![
            "AIzaTestKey",
            "AIzashort",
            "AIzaAbc123",
        ];
        for input in inputs {
            let output = redact(input);
            assert!(
                output.contains("***REDACTED***"),
                "Failed to redact short AIza: {}",
                input
            );
            assert!(
                !output.contains(input),
                "Original short AIza token still present: {}",
                input
            );
        }
    }

    #[test]
    fn redact_preserves_long_tokens() {
        // Long tokens should still be redacted (by the longer patterns first)
        let long_sk = "sk-abcdef1234567890abcdef1234567890abcd";
        let long_aiza = "AIzaSyAbcdefghijklmnopqrstuvwxyz123456";
        
        let output_sk = redact(long_sk);
        assert!(output_sk.contains("***REDACTED***"));
        assert!(!output_sk.contains(long_sk));
        
        let output_aiza = redact(long_aiza);
        assert!(output_aiza.contains("***REDACTED***"));
        assert!(!output_aiza.contains(long_aiza));
    }

    #[test]
    fn redact_mixed_short_and_long() {
        let input = "sk-TESTSECRET123 sk-abcdef1234567890abcdef1234567890abcd AIzaTestKey AIzaSyAbcdefghijklmnopqrstuvwxyz123456";
        let output = redact(input);
        // All should be redacted
        assert_eq!(output.matches("***REDACTED***").count(), 4);
        assert!(!output.contains("sk-TESTSECRET123"));
        assert!(!output.contains("sk-abcdef1234567890abcdef1234567890abcd"));
        assert!(!output.contains("AIzaTestKey"));
        assert!(!output.contains("AIzaSyAbcdefghijklmnopqrstuvwxyz123456"));
    }
}
