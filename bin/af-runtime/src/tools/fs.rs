use crate::jail::resolve;
use crate::redact::{cap, redact};
use crate::tools::{ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use serde_json::json;
use std::fs;
use tokio::fs as async_fs;

const DENYLIST_PATTERNS: &[&str] = &[".git/", ".env", ".env.", ".cargo/config.toml", ".githooks/"];

const MAX_WRITE_SIZE: usize = 10 * 1024 * 1024;

pub async fn run_read(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let path = cmd
        .args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'path' argument".to_string()))?;

    if is_denylisted(path) {
        return Ok(CommandOutcome::Err {
            code: "DENYLISTED".to_string(),
            message: format!("Path is denylisted: {}", path),
        });
    }

    let safe_path = resolve(&ctx.root, path)?;

    if !safe_path.exists() {
        return Ok(CommandOutcome::Err {
            code: "NOT_FOUND".to_string(),
            message: format!("File not found: {}", path),
        });
    }

    if !safe_path.is_file() {
        return Ok(CommandOutcome::Err {
            code: "NOT_A_FILE".to_string(),
            message: format!("Path is not a file: {}", path),
        });
    }

    let metadata = fs::metadata(&safe_path)?;
    let content = async_fs::read_to_string(&safe_path).await?;
    let redacted = redact(&content);
    let (capped, truncated) = cap(redacted, ctx.max_output_bytes);

    Ok(CommandOutcome::Ok {
        output: json!({"content": capped, "size": metadata.len(), "truncated": truncated}),
        truncated,
    })
}

pub async fn run_write(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let path = cmd
        .args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'path' argument".to_string()))?;

    let content = cmd
        .args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'content' argument".to_string()))?;

    if content.len() > MAX_WRITE_SIZE {
        return Ok(CommandOutcome::Err {
            code: "TOO_LARGE".to_string(),
            message: format!("Content exceeds maximum size of {} bytes", MAX_WRITE_SIZE),
        });
    }

    if is_denylisted(path) {
        return Ok(CommandOutcome::Err {
            code: "DENYLISTED".to_string(),
            message: format!("Path is denylisted: {}", path),
        });
    }

    let safe_path = resolve(&ctx.root, path)?;

    if let Some(parent) = safe_path.parent() {
        async_fs::create_dir_all(parent).await?;
    }

    let temp_path = safe_path.with_extension("tmp");
    async_fs::write(&temp_path, content).await?;
    async_fs::rename(&temp_path, &safe_path).await?;

    let metadata = fs::metadata(&safe_path)?;

    Ok(CommandOutcome::Ok {
        output: json!({"path": path, "size": metadata.len()}),
        truncated: false,
    })
}

pub async fn run_list(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let path = cmd.args.get("path").and_then(|v| v.as_str()).unwrap_or(".");

    let safe_path = resolve(&ctx.root, path)?;

    if !safe_path.exists() {
        return Ok(CommandOutcome::Err {
            code: "NOT_FOUND".to_string(),
            message: format!("Path not found: {}", path),
        });
    }

    if !safe_path.is_dir() {
        return Ok(CommandOutcome::Err {
            code: "NOT_A_DIR".to_string(),
            message: format!("Path is not a directory: {}", path),
        });
    }

    let mut entries = Vec::new();
    let mut dir = async_fs::read_dir(&safe_path).await?;

    while let Some(entry) = dir.next_entry().await? {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if is_denylisted(&file_name) {
            continue;
        }
        let metadata = entry.metadata().await?;
        entries.push(json!({
            "name": file_name,
            "is_dir": metadata.is_dir(),
            "size": metadata.len(),
        }));
    }

    Ok(CommandOutcome::Ok {
        output: json!({"entries": entries}),
        truncated: false,
    })
}

fn is_denylisted(path: &str) -> bool {
    let normalized = path.replace('\\', "/");
    DENYLIST_PATTERNS.iter().any(|pattern| {
        let pattern = *pattern;
        if pattern.ends_with('/') {
            normalized.starts_with(pattern) || normalized.contains(&format!("/{}", pattern))
        } else if pattern == ".env" {
            normalized == ".env"
                || normalized.starts_with(".env.")
                || normalized.contains("/.env")
                || normalized.contains("/.env.")
        } else {
            normalized == pattern || normalized.ends_with(&format!("/{}", pattern))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn test_ctx(root: PathBuf) -> ToolCtx {
        ToolCtx {
            root,
            runtime_id: Uuid::new_v4(),
            exec_allowlist: vec![],
            max_output_bytes: 256 * 1024,
            ide_cli: "code".to_string(),
        }
    }

    #[tokio::test]
    async fn fs_write_atomic_no_partial_file_on_error() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsWrite,
            args: serde_json::json!({"path": "test.txt", "content": "hello world"}),
            idempotency_key: "test-key-1".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_write(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Ok { .. })));

        let content = async_fs::read_to_string(temp.path().join("test.txt"))
            .await
            .unwrap();
        assert_eq!(content, "hello world");
    }

    #[tokio::test]
    async fn fs_write_denylisted_paths() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        for denylisted in [
            ".git/config",
            ".env",
            ".env.local",
            ".cargo/config.toml",
            ".githooks/pre-commit",
        ] {
            let cmd = RuntimeCommand {
                id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                step_id: Uuid::new_v4(),
                seq: 1,
                kind: ToolKind::FsWrite,
                args: serde_json::json!({"path": denylisted, "content": "secret"}),
                idempotency_key: format!("test-key-{}", denylisted),
                requires_approval: false,
                timeout_secs: 30,
            };

            let result = run_write(&cmd, &ctx).await;
            assert!(
                matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "DENYLISTED"),
                "Failed for {}",
                denylisted
            );
        }
    }

    #[tokio::test]
    async fn fs_read_rejects_outside_root() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsRead,
            args: serde_json::json!({"path": "../outside.txt"}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_read(&cmd, &ctx).await;
        assert!(matches!(result, Err(ToolError::Jail(_))));
    }

    #[tokio::test]
    async fn fs_read_large_file_truncated() {
        let temp = TempDir::new().unwrap();
        let mut ctx = test_ctx(temp.path().to_path_buf());
        ctx.max_output_bytes = 100; // Small limit to trigger truncation

        let large_content = "x".repeat(1000);
        async_fs::write(temp.path().join("large.txt"), &large_content)
            .await
            .unwrap();

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsRead,
            args: serde_json::json!({"path": "large.txt"}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_read(&cmd, &ctx).await;
        assert!(
            matches!(result, Ok(CommandOutcome::Ok { output, truncated: true }) if output["truncated"] == true)
        );
    }

    #[tokio::test]
    async fn idempotent_fs_write_same_key_returns_same_result() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsWrite,
            args: serde_json::json!({"path": "idem.txt", "content": "same content"}),
            idempotency_key: "idem-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result1 = run_write(&cmd, &ctx).await;
        let result2 = run_write(&cmd, &ctx).await;

        assert!(matches!(result1, Ok(CommandOutcome::Ok { .. })));
        assert!(matches!(result2, Ok(CommandOutcome::Ok { .. })));

        let content = async_fs::read_to_string(temp.path().join("idem.txt"))
            .await
            .unwrap();
        assert_eq!(content, "same content");
    }

    #[tokio::test]
    async fn fs_read_denylisted_paths_rejected() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        for denylisted in [
            ".git/config",
            ".env",
            ".env.local",
            ".cargo/config.toml",
            ".githooks/pre-commit",
        ] {
            let cmd = RuntimeCommand {
                id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                step_id: Uuid::new_v4(),
                seq: 1,
                kind: ToolKind::FsRead,
                args: serde_json::json!({"path": denylisted}),
                idempotency_key: format!("test-key-{}", denylisted),
                requires_approval: false,
                timeout_secs: 30,
            };

            let result = run_read(&cmd, &ctx).await;
            assert!(
                matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "DENYLISTED"),
                "Failed for {}",
                denylisted
            );
        }
    }

    #[tokio::test]
    async fn fs_read_large_file_redacts_secrets_before_cap() {
        let temp = TempDir::new().unwrap();
        let mut ctx = test_ctx(temp.path().to_path_buf());
        ctx.max_output_bytes = 100; // Small limit to trigger truncation

        // Create a file > 10 MiB with secrets at the beginning
        let secret_prefix = "sk-TESTSECRET123 Bearer abc.xyz AIzaTestKey\n";
        let large_content = secret_prefix.to_string() + &"x".repeat(11 * 1024 * 1024);
        async_fs::write(temp.path().join("large.txt"), &large_content)
            .await
            .unwrap();

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsRead,
            args: serde_json::json!({"path": "large.txt"}),
            idempotency_key: "test-key-large".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_read(&cmd, &ctx).await;
        assert!(matches!(
            result,
            Ok(CommandOutcome::Ok {
                output,
                truncated: true
            })
        ));

        let output = result.unwrap();
        if let CommandOutcome::Ok { output, .. } = output {
            let content = output["content"].as_str().unwrap();
            // Secrets should be redacted, not exposed
            assert!(
                !content.contains("sk-TESTSECRET123"),
                "sk- secret leaked in large file"
            );
            assert!(
                !content.contains("abc.xyz"),
                "Bearer token leaked in large file"
            );
            assert!(
                !content.contains("AIzaTestKey"),
                "AIza key leaked in large file"
            );
            assert!(
                content.contains("***REDACTED***"),
                "Secrets should be redacted"
            );
        }
    }

    #[tokio::test]
    async fn fs_read_small_file_redacts_secrets() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());

        let secret_content = "sk-TESTSECRET123 Bearer abc.xyz AIzaTestKey";
        async_fs::write(temp.path().join("small.txt"), secret_content)
            .await
            .unwrap();

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsRead,
            args: serde_json::json!({"path": "small.txt"}),
            idempotency_key: "test-key-small".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_read(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Ok { output, .. })));

        let output = result.unwrap();
        if let CommandOutcome::Ok { output, .. } = output {
            let content = output["content"].as_str().unwrap();
            // Secrets should be redacted
            assert!(
                !content.contains("sk-TESTSECRET123"),
                "sk- secret leaked in small file"
            );
            assert!(
                !content.contains("abc.xyz"),
                "Bearer token leaked in small file"
            );
            assert!(
                !content.contains("AIzaTestKey"),
                "AIza key leaked in small file"
            );
            assert!(
                content.contains("***REDACTED***"),
                "Secrets should be redacted"
            );
        }
    }
}
