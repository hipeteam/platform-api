use crate::redact::{cap, redact};
use crate::tools::{resolve_worktree, ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use serde_json::json;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

const MAX_DIFF_BYTES: usize = 200 * 1024;

pub async fn run_build_review_bundle(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let worktree = cmd
        .args
        .get("worktree")
        .and_then(|value| value.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'worktree' argument".to_string()))?;
    let safe_worktree = resolve_worktree(&ctx.root, worktree)?;
    let output = timeout(
        Duration::from_secs(u64::from(cmd.timeout_secs.max(1))),
        Command::new("git")
            .args(["diff", "--no-ext-diff", "HEAD", "--"])
            .current_dir(safe_worktree)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| ToolError::Execution("git diff timed out".to_string()))?
    .map_err(|error| ToolError::Execution(format!("git diff failed: {error}")))?;

    if !output.status.success() {
        return Ok(CommandOutcome::Err {
            code: "GIT_DIFF_FAILED".to_string(),
            message: "git diff could not read the worktree".to_string(),
        });
    }

    let diff = String::from_utf8_lossy(&output.stdout).to_string();
    let redacted = redact(&diff);
    let (capped, truncated) = cap(redacted, MAX_DIFF_BYTES);
    Ok(CommandOutcome::Ok {
        output: json!({"diff": capped}),
        truncated,
    })
}
