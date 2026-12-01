use crate::tools::{resolve_worktree, ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use serde_json::json;
use std::process::Stdio;
use tokio::process::Command;

pub async fn run_open_ide(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let worktree = cmd
        .args
        .get("worktree")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'worktree' argument".to_string()))?;
    let ide = cmd
        .args
        .get("ide")
        .and_then(|v| v.as_str())
        .unwrap_or("vscode");

    if ide != "vscode" && ide != "antigravity" {
        return Ok(CommandOutcome::Err {
            code: "INVALID_IDE".to_string(),
            message: format!(
                "IDE '{}' is not supported; use 'vscode' or 'antigravity'",
                ide
            ),
        });
    }

    let safe_worktree = match resolve_worktree(&ctx.root, worktree) {
        Ok(path) => path,
        Err(ToolError::NotAllowed(_)) => {
            return Ok(CommandOutcome::Err {
                code: "OUTSIDE_WT".to_string(),
                message: format!("Worktree path must be inside .wt/ directory: {}", worktree),
            });
        }
        Err(error) => return Err(error),
    };

    if let Some(task) = cmd.args.get("task_md").and_then(|v| v.as_str()) {
        let task_md_path = safe_worktree.join("TASK.md");
        if let Some(parent) = task_md_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&task_md_path, task);
    }

    let cli = &ctx.ide_cli;
    let _ = Command::new(cli)
        .arg(safe_worktree.to_str().unwrap())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();

    Ok(CommandOutcome::Ok {
        output: json!({
            "ide": ide,
            "cli": cli,
            "worktree_path": safe_worktree.to_string_lossy(),
            "opened": true,
        }),
        truncated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{RuntimeCommand, ToolKind};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn test_ctx(root: PathBuf, ide_cli: &str) -> ToolCtx {
        ToolCtx {
            root,
            runtime_id: Uuid::new_v4(),
            exec_allowlist: vec![],
            max_output_bytes: 256 * 1024,
            ide_cli: ide_cli.to_string(),
        }
    }

    fn make_cmd(args: serde_json::Value, requires_approval: bool) -> RuntimeCommand {
        RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::OpenIde,
            args,
            idempotency_key: "test-key".to_string(),
            requires_approval,
            timeout_secs: 30,
        }
    }

    #[tokio::test]
    async fn open_ide_only_accepts_wt_paths() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        let wt = temp.path().join(".wt").join("my-slug");
        std::fs::create_dir_all(&wt).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt/my-slug", "ide": "vscode"}),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Ok { output, .. } => {
                assert_eq!(output["opened"], true);
                assert_eq!(output["ide"], "vscode");
                assert_eq!(output["cli"], "code");
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn open_ide_accepts_repo_scoped_worktree() {
        let temp = TempDir::new().unwrap();
        let wt = temp.path().join("repo").join(".wt").join("task");
        std::fs::create_dir_all(&wt).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(
            serde_json::json!({"worktree": "repo/.wt/task", "ide": "vscode"}),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(matches!(
            result,
            Ok(CommandOutcome::Ok { .. })
        ));
    }

    #[tokio::test]
    async fn open_ide_rejects_outside_wt() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        std::fs::create_dir_all(temp.path().join("outside")).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(
            serde_json::json!({"worktree": "outside/file", "ide": "vscode"}),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "OUTSIDE_WT"),
            _ => panic!("expected OUTSIDE_WT error"),
        }
    }

    #[tokio::test]
    async fn open_ide_unknown_ide_rejected() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        let wt = temp.path().join(".wt").join("my-slug");
        std::fs::create_dir_all(&wt).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt/my-slug", "ide": "notepad"}),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "INVALID_IDE"),
            _ => panic!("expected INVALID_IDE error"),
        }
    }

    #[tokio::test]
    async fn open_ide_writes_task_md_inside_worktree() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        let wt = temp.path().join(".wt").join("my-slug");
        std::fs::create_dir_all(&wt).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(
            serde_json::json!({
                "worktree": ".wt/my-slug",
                "ide": "antigravity",
                "task_md": "# Task\nImplement feature X"
            }),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_ok());
        let task_md = wt.join("TASK.md");
        assert!(task_md.exists());
        let content = std::fs::read_to_string(&task_md).unwrap();
        assert_eq!(content, "# Task\nImplement feature X");
    }

    #[tokio::test]
    async fn open_ide_uses_configured_cli() {
        let temp = TempDir::new().unwrap();
        std::fs::create_dir_all(temp.path().join(".wt")).unwrap();
        let wt = temp.path().join(".wt").join("my-slug");
        std::fs::create_dir_all(&wt).unwrap();

        let ctx = test_ctx(temp.path().to_path_buf(), "antigravity.exe");
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt/my-slug", "ide": "antigravity"}),
            false,
        );

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Ok { output, .. } => {
                assert_eq!(output["cli"], "antigravity.exe");
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn open_ide_missing_worktree_arg() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), "code");
        let cmd = make_cmd(serde_json::json!({"ide": "vscode"}), false);

        let result = run_open_ide(&cmd, &ctx).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            ToolError::InvalidArgs(msg) => assert!(msg.contains("worktree")),
            _ => panic!("expected InvalidArgs"),
        }
    }
}
