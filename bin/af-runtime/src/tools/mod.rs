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
    let mut prefix = PathBuf::new();
    let mut worktree_root = None;
    for component in Path::new(worktree).components() {
        prefix.push(component.as_os_str());
        if component.as_os_str() == ".wt" {
            let marker = prefix.to_str().ok_or_else(|| {
                ToolError::InvalidArgs("Worktree path is not valid UTF-8".to_string())
            })?;
            let parent = prefix
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let parent = parent.to_str().ok_or_else(|| {
                ToolError::InvalidArgs("Worktree path is not valid UTF-8".to_string())
            })?;
            let resolved_parent = crate::jail::resolve(root, parent)?;
            let resolved_marker = crate::jail::resolve(root, marker)?;
            if resolved_marker != resolved_parent.join(".wt") {
                return Err(ToolError::NotAllowed(
                    "Worktree directory must be the repository's .wt directory".to_string(),
                ));
            }
            if worktree_root.is_none() {
                worktree_root = Some(resolved_marker);
            }
        }
    }

    let safe_path = crate::jail::resolve(root, worktree)?;
    let canonical_root = std::fs::canonicalize(root)?;
    if safe_path.starts_with(&canonical_root)
        && worktree_root
            .as_ref()
            .map(|worktree_root| safe_path.starts_with(worktree_root))
            .unwrap_or(false)
    {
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
        std::fs::create_dir_all(temp.path().join("repo").join(".wt")).unwrap();

        assert!(resolve_worktree(temp.path(), ".wt").is_ok());
        assert!(resolve_worktree(temp.path(), "repo/.wt").is_ok());
        assert!(matches!(
            resolve_worktree(temp.path(), "repo"),
            Err(ToolError::NotAllowed(_))
        ));
    }

    #[test]
    fn resolve_worktree_rejects_traversal_out_of_wt() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt").join("task")).unwrap();
        std::fs::create_dir_all(temp.path().join("outside")).unwrap();

        assert!(matches!(
            resolve_worktree(temp.path(), ".wt/task/../../outside"),
            // Rejected either by the parse-time ".." guard (Jail) or the .wt check.
            Err(ToolError::NotAllowed(_)) | Err(ToolError::Jail(_))
        ));
    }

    #[tokio::test]
    async fn exec_rejects_script_runtimes_even_when_allowlisted() {
        let temp = TempDir::new().unwrap();
        let mut ctx = test_ctx();
        ctx.root = temp.path().to_path_buf();
        for program in ["node", "node.exe", "npm", "npm.cmd", "npx", "npx.cmd"] {
            ctx.exec_allowlist = vec![program.to_string()];
            let cmd = RuntimeCommand {
                id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                step_id: Uuid::new_v4(),
                seq: 1,
                kind: ToolKind::Exec,
                args: serde_json::json!({
                    "program": program,
                    "args": ["-e", "require('child_process').execSync('whoami')"]
                }),
                idempotency_key: "blocked-script-exec".to_string(),
                requires_approval: false,
                timeout_secs: 30,
            };

            let result = exec::run_exec(&cmd, &ctx).await;
            assert!(
                matches!(
                    result,
                    Ok(af_protocol::CommandOutcome::Err { ref code, .. }) if code == "NOT_ALLOWED"
                ),
                "Expected {program} rejection, got {result:?}"
            );
        }
    }

    #[test]
    fn resolve_worktree_rejects_worktree_junction_outside_repo() {
        let temp = TempDir::new().unwrap();
        let repo = temp.path().join("repo");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(repo.join(".wt")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let worktree = repo.join(".wt").join("task");
        std::fs::create_dir_all(&worktree).unwrap();

        assert!(resolve_worktree(temp.path(), "repo/.wt/task").is_ok());

        #[cfg(windows)]
        {
            let wt = repo.join(".wt");
            std::fs::remove_dir_all(&wt).unwrap();
            let output = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "mklink",
                    "/J",
                    wt.to_str().unwrap(),
                    outside.to_str().unwrap(),
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Failed to create junction: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        #[cfg(unix)]
        {
            std::fs::remove_dir_all(repo.join(".wt")).unwrap();
            std::os::unix::fs::symlink(&outside, repo.join(".wt")).unwrap();
        }

        assert!(matches!(
            resolve_worktree(temp.path(), "repo/.wt/task"),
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
