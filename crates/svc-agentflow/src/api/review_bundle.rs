use serde::{Deserialize, Serialize};

const DENYLIST_SUFFIXES: &[&str] = &[".env", ".pem", ".key"];
const DENYLIST_PREFIXES: &[&str] = &[".env"];
const MAX_DIFF_BYTES: usize = 200 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateResult {
    pub step: String,
    pub ok: bool,
    pub tail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewBundle {
    pub markdown: String,
    pub bytes: usize,
}

#[derive(Debug, Clone)]
struct FileSection {
    path: String,
    diff: String,
}

pub fn build(diff: &str, gates: &[GateResult], plan_path: Option<&str>) -> ReviewBundle {
    let mut markdown = String::new();

    markdown.push_str("# Review Bundle\n\n");

    if let Some(plan) = plan_path {
        markdown.push_str(&format!("## Plan\n\n{}\n\n", plan));
    }

    let sections = parse_diff_sections(diff);
    let included: Vec<&FileSection> = sections
        .iter()
        .filter(|s| !is_denylisted(&s.path))
        .collect();

    markdown.push_str("## Changed Files\n\n");
    if included.is_empty() {
        markdown.push_str("No changes to review.\n\n");
    } else {
        for s in &included {
            markdown.push_str(&format!("- {}\n", s.path));
        }
        markdown.push('\n');
    }

    markdown.push_str("## Diff\n\n");

    let mut total_bytes = 0usize;
    let mut truncated = false;

    for s in &included {
        if total_bytes >= MAX_DIFF_BYTES {
            truncated = true;
            break;
        }
        let redacted = redact_diff(&s.diff);
        let remaining = MAX_DIFF_BYTES.saturating_sub(total_bytes);
        if redacted.len() > remaining {
            let capped = cap_utf8(redacted, remaining);
            markdown.push_str(&format!(
                "### {}\n\n```diff\n{}\n```\n\n[... truncated at 200 KiB limit ...]\n\n",
                s.path, capped
            ));
            total_bytes = MAX_DIFF_BYTES;
            truncated = true;
            break;
        }
        markdown.push_str(&format!("### {}\n\n```diff\n{}\n```\n\n", s.path, redacted));
        total_bytes += redacted.len();
    }

    if truncated && total_bytes < MAX_DIFF_BYTES {
        markdown.push_str("[Diff truncated due to 200 KiB limit]\n\n");
    }

    markdown.push_str("## Gate Results\n\n");
    if gates.is_empty() {
        markdown.push_str("No gate results.\n\n");
    } else {
        for gate in gates {
            let status = if gate.ok { "PASS" } else { "FAIL" };
            markdown.push_str(&format!("- **{}**: {}\n", gate.step, status));
            if !gate.tail.is_empty() {
                markdown.push_str("  ```\n");
                markdown.push_str(&redact_diff(&gate.tail));
                markdown.push_str("\n  ```\n");
            }
        }
        markdown.push('\n');
    }

    let bytes = markdown.len();
    ReviewBundle { markdown, bytes }
}

fn is_denylisted(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or(&normalized);
    for suffix in DENYLIST_SUFFIXES {
        if base.ends_with(suffix) {
            return true;
        }
    }
    for prefix in DENYLIST_PREFIXES {
        if base == ".env" || base.starts_with(prefix) {
            return true;
        }
    }
    false
}

fn parse_diff_sections(diff: &str) -> Vec<FileSection> {
    let mut sections = Vec::new();
    let mut current_path: Option<String> = None;
    let mut current_diff = String::new();

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(path) = current_path.take() {
                if !current_diff.is_empty() {
                    sections.push(FileSection {
                        path,
                        diff: current_diff,
                    });
                }
            }
            current_diff = String::new();
            let mut a_path: Option<&str> = None;
            let mut b_path: Option<&str> = None;
            for part in rest.split_whitespace() {
                if let Some(p) = part.strip_prefix("a/") {
                    a_path = Some(p);
                }
                if let Some(p) = part.strip_prefix("b/") {
                    b_path = Some(p);
                }
            }
            current_path = b_path.or(a_path).map(|p| p.to_string());
            if current_path.is_some() {
                current_diff.push_str(line);
                current_diff.push('\n');
            }
        } else if current_path.is_some() {
            current_diff.push_str(line);
            current_diff.push('\n');
        }
    }

    if let Some(path) = current_path {
        if !current_diff.is_empty() {
            sections.push(FileSection {
                path,
                diff: current_diff,
            });
        }
    }

    sections
}

fn redact_diff(s: &str) -> String {
    let mut result = s.to_string();
    result = redact_bearer(&result);
    result = redact_api_keys(&result);
    result = redact_env_assignments(&result);
    result
}

fn redact_bearer(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 7 <= bytes.len() && bytes[i..i + 7] == *b"Bearer " {
            out.push_str("Bearer ");
            i += 7;
            while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push_str("***REDACTED***");
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

fn redact_api_keys(s: &str) -> String {
    let mut result = s.to_string();
    for prefix in ["sk-", "AIza", "ghp_", "gho_", "ghu_", "ghs_", "glpat-"] {
        result = redact_prefix_value(&result, prefix);
    }
    result
}

fn redact_prefix_value(s: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let pbytes = prefix.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + pbytes.len() <= bytes.len() && bytes[i..i + pbytes.len()] == *pbytes {
            out.push_str(prefix);
            i += pbytes.len();
            while i < bytes.len() {
                let c = bytes[i] as char;
                if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    i += 1;
                } else {
                    break;
                }
            }
            out.push_str("***REDACTED***");
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
    out
}

fn redact_env_assignments(s: &str) -> String {
    let mut out = String::new();
    for line in s.lines() {
        if let Some(eq) = line.find('=') {
            let var = &line[..eq];
            let upper = var.to_uppercase();
            let is_secret = upper.contains("KEY")
                || upper.contains("TOKEN")
                || upper.contains("SECRET")
                || upper.contains("PASSWORD");
            if is_secret && !var.trim().is_empty() {
                out.push_str(var);
                out.push('=');
                out.push_str("***REDACTED***");
                out.push('\n');
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    if !s.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    out
}

fn cap_utf8(s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let mut out = String::with_capacity(max_bytes);
    let mut written = 0;
    for ch in s.chars() {
        let len = ch.len_utf8();
        if written + len > max_bytes {
            break;
        }
        out.push(ch);
        written += len;
    }
    out.push_str("\n... [TRUNCATED] ...\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(step: &str, ok: bool, tail: &str) -> GateResult {
        GateResult {
            step: step.to_string(),
            ok,
            tail: tail.to_string(),
        }
    }

    fn diff_for_file(path: &str, content: &str) -> String {
        format!(
            "diff --git a/{} b/{}\n--- a/{}\n+++ b/{}\n@@ -0,0 +1,1 @@\n+{}\n",
            path, path, path, path, content
        )
    }

    #[test]
    fn bundle_excludes_denylisted_files() {
        let diff = diff_for_file(".env", "SECRET=abc\n")
            + &diff_for_file("id_rsa.pem", "-----BEGIN KEY-----\n")
            + &diff_for_file("key.key", "mykey\n")
            + &diff_for_file("src/main.rs", "fn main() {}\n");
        let bundle = build(&diff, &[], None);
        assert!(!bundle.markdown.contains(".env"));
        assert!(!bundle.markdown.contains(".pem"));
        assert!(!bundle.markdown.contains(".key"));
        assert!(bundle.markdown.contains("src/main.rs"));
    }

    #[test]
    fn bundle_redacts_secret_in_diff() {
        let diff = diff_for_file(
            "src/config.rs",
            "let key = sk-abcdef1234567890;\nlet token = Bearer mytoken123;\n",
        );
        let bundle = build(&diff, &[], None);
        assert!(!bundle.markdown.contains("sk-abcdef1234567890"));
        assert!(!bundle.markdown.contains("mytoken123"));
        assert!(bundle.markdown.contains("***REDACTED***"));
    }

    #[test]
    fn bundle_truncates_per_file_with_notice() {
        let long = "x".repeat(300_000);
        let diff = diff_for_file("src/big.rs", &long);
        let bundle = build(&diff, &[], None);
        assert!(bundle
            .markdown
            .contains("[... truncated at 200 KiB limit ...]"));
        assert!(bundle.bytes <= MAX_DIFF_BYTES + 5000);
    }

    #[test]
    fn bundle_includes_gate_results() {
        let diff = diff_for_file("src/main.rs", "fn main() {}\n");
        let gates = vec![
            gate("fmt", true, ""),
            gate("clippy", false, "warning: unused"),
        ];
        let bundle = build(&diff, &gates, None);
        assert!(bundle.markdown.contains("fmt"));
        assert!(bundle.markdown.contains("clippy"));
        assert!(bundle.markdown.contains("PASS"));
        assert!(bundle.markdown.contains("FAIL"));
    }

    #[test]
    fn bundle_stable_for_same_input() {
        let diff = diff_for_file("src/main.rs", "fn main() {}\n");
        let gates = vec![gate("test", true, "")];
        let b1 = build(&diff, &gates, Some("PLAN.md"));
        let b2 = build(&diff, &gates, Some("PLAN.md"));
        assert_eq!(b1.markdown, b2.markdown);
        assert_eq!(b1.bytes, b2.bytes);
        assert!(b1.markdown.contains("PLAN.md"));
    }

    #[test]
    fn bundle_empty_diff_reports_no_changes() {
        let bundle = build("", &[], None);
        assert!(bundle.markdown.contains("No changes to review"));
    }
}
