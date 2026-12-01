pub mod exec;
pub mod fs;
pub mod open_ide;
pub mod review_bundle;
pub mod verify;
pub mod worktree;

use crate::jail::JailError;
use crate::redact::{cap, redact};
use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct ToolCtx {
    pub root: PathBuf,
    #[allow(dead_code)]
    pub runtime_id: uuid::Uuid,
    pub exec_allowlist: Vec<String>,
    pub max_output_bytes: usize,
    pub ide_cli: String,
}

impl ToolCtx {
    pub fn from_config(config: &crate::config::Config) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            root: config.root.clone(),
            runtime_id: config.runtime_id.ok_or("runtime_id not set in config")?,
            exec_allowlist: config.tools.exec_allowlist.clone(),
            max_output_bytes: config.tools.max_output_bytes,
            ide_cli: config.tools.ide_cli.clone(),
        })
    }
}

pub fn resolve_worktree(root: &Path, worktree: &str) -> Result<PathBuf, ToolError> {
    let safe_path = crate::jail::resolve(root, worktree)?;
    let worktree_root = root.join(".wt");
    let canonical_root = if worktree_root.exists() {
        std::fs::canonicalize(worktree_root)?
    } else {
        worktree_root
    };
    if safe_path.starts_with(&canonical_root) {
        Ok(safe_path)
    } else {
        Err(ToolError::NotAllowed(
            "Worktree path must be inside .wt/".to_string(),
        ))
    }
}

#[derive(Debug, Error)]
pub enum ToolError {
    #[error("Jail error: {0}")]
    Jail(#[from] JailError),
    #[error("Tool not allowed: {0}")]
    NotAllowed(String),
    #[error("Approval required but not granted: {0}")]
    ApprovalRequired(String),
    #[error("Invalid arguments: {0}")]
    InvalidArgs(String),
    #[error("Execution error: {0}")]
    Execution(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type ToolResult = Result<CommandOutcome, ToolError>;

pub async fn run(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    if cmd.requires_approval {
        return Err(ToolError::ApprovalRequired(format!(
            "Command {} requires approval but has not been granted",
            cmd.id
        )));
    }

    match cmd.kind {
        ToolKind::FsRead => fs::run_read(cmd, ctx).await,
        ToolKind::FsWrite => fs::run_write(cmd, ctx).await,
        ToolKind::FsList => fs::run_list(cmd, ctx).await,
        ToolKind::Exec => exec::run_exec(cmd, ctx).await,
        ToolKind::Git => Err(ToolError::NotAllowed(
            "Git tool not yet implemented".to_string(),
        )),
        ToolKind::WorktreeCreate => worktree::run_worktree_create(cmd, ctx).await,
        ToolKind::WorktreeRemove => worktree::run_worktree_remove(cmd, ctx).await,
        ToolKind::Verify => verify::run_verify(cmd, ctx).await,
        ToolKind::OpenIde => open_ide::run_open_ide(cmd, ctx).await,
        ToolKind::BuildReviewBundle => review_bundle::run_build_review_bundle(cmd, ctx).await,
        ToolKind::McpCall => crate::mcp::run_mcp_call(cmd, ctx).await,
    }
}

#[allow(dead_code)]
fn redact_and_cap(output: Value, max_bytes: usize) -> (Value, bool) {
    let json_str = serde_json::to_string(&output).unwrap_or_default();
    let redacted = redact(&json_str);
    let (capped, was_truncated) = cap(redacted, max_bytes);
    let value: Value = serde_json::from_str(&capped).unwrap_or(Value::String(capped));
    (value, was_truncated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{RuntimeCommand, ToolKind};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn test_ctx() -> ToolCtx {
        ToolCtx {
            root: PathBuf::from("."),
            runtime_id: Uuid::new_v4(),
            exec_allowlist: vec!["cargo".to_string(), "git".to_string()],
            max_output_bytes: 256 * 1024,
            ide_cli: "code".to_string(),
        }
    }

    #[test]
    fn worktree_paths_must_be_inside_worktree_directory() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        std::fs::create_dir_all(temp.path().join("repo")).unwrap();

        assert!(resolve_worktree(temp.path(), ".wt").is_ok());
        assert!(matches!(
            resolve_worktree(temp.path(), "repo"),
            Err(ToolError::NotAllowed(_))
        ));
    }

    #[tokio::test]
    async fn unapproved_write_command_not_delivered_to_claim() {
        let ctx = test_ctx();
        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::FsWrite,
            args: serde_json::json!({"path": "test.txt", "content": "hello"}),
            idempotency_key: "test-key".to_string(),
            requires_approval: true,
            timeout_secs: 30,
        };

        let result = run(&cmd, &ctx).await;
        assert!(matches!(result, Err(ToolError::ApprovalRequired(_))));
    }

    #[tokio::test]
    async fn readonly_git_status_needs_no_approval() {
        let ctx = test_ctx();
        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Git,
            args: serde_json::json!({"args": ["status"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run(&cmd, &ctx).await;
        assert!(matches!(result, Err(ToolError::NotAllowed(_))));
    }
}
