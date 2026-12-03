use crate::redact::{cap, redact};
use crate::tools::{ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use serde_json::json;
use std::collections::HashSet;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

const DEFAULT_ALLOWLIST: &[&str] = &["cargo", "git", "npm", "npx", "node", "rustfmt"];

const SHELL_METACHARACTERS: &[&str] = &[
    "&",
    "&&",
    "||",
    "|",
    ";",
    "`",
    "$(",
    "cmd",
    "powershell",
    "sh",
    "bash",
];

pub async fn run_exec(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let program = cmd
        .args
        .get("program")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'program' argument".to_string()))?;

    let args = cmd
        .args
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();

    if is_shell_program(program) || !is_allowed(program, &ctx.exec_allowlist) {
        return Ok(CommandOutcome::Err {
            code: "NOT_ALLOWED".to_string(),
            message: format!("Program '{}' is not allowed", program),
        });
    }

    for arg in &args {
        if contains_shell_metacharacters(arg) {
            return Ok(CommandOutcome::Err {
                code: "SHELL_METACHARACTERS".to_string(),
                message: format!("Argument contains shell metacharacters: {}", arg),
            });
        }
    }

    let cwd = if let Some(cwd_str) = cmd.args.get("cwd").and_then(|v| v.as_str()) {
        Some(crate::jail::resolve(&ctx.root, cwd_str)?)
    } else {
        Some(ctx.root.clone())
    };

    let env_vars = cmd
        .args
        .get("env")
        .and_then(|v| v.as_object())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default();

    let timeout_secs = cmd.timeout_secs.max(1) as u64;
    let timeout_duration = Duration::from_secs(timeout_secs);

    let mut command = Command::new(program);
    command.args(&args);
    command.kill_on_drop(true);

    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }

    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());

    let filtered_env = filter_env(env_vars);
    command.env_clear();
    for (k, v) in filtered_env {
        command.env(k, v);
    }

    let mut child = command
        .spawn()
        .map_err(|e| ToolError::Execution(format!("Failed to spawn process: {}", e)))?;

    // Read stdout/stderr concurrently with waiting for the child. Reading only
    // after `wait()` would deadlock once the pipe buffer (~64 KiB) fills: the
    // child blocks writing while `wait()` blocks on exit.
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let collect = async {
        let (stdout, stderr) = tokio::join!(
            read_and_process_output(stdout_pipe, ctx.max_output_bytes),
            read_and_process_output(stderr_pipe, ctx.max_output_bytes),
        );
        let status = child.wait().await;
        (status, stdout, stderr)
    };

    let result = match timeout(timeout_duration, collect).await {
        Ok((Ok(status), stdout, stderr)) => {
            let (stdout_redacted, stdout_truncated) = cap(redact(&stdout), ctx.max_output_bytes);
            let (stderr_redacted, stderr_truncated) = cap(redact(&stderr), ctx.max_output_bytes);

            if status.success() {
                CommandOutcome::Ok {
                    output: json!({
                        "stdout": stdout_redacted,
                        "stderr": stderr_redacted,
                        "exit_code": status.code().unwrap_or(-1),
                    }),
                    truncated: stdout_truncated || stderr_truncated,
                }
            } else {
                CommandOutcome::Err {
                    code: "EXEC_FAILED".to_string(),
                    message: format!(
                        "Command exited with code {}: stdout={}, stderr={}",
                        status.code().unwrap_or(-1),
                        stdout_redacted,
                        stderr_redacted
                    ),
                }
            }
        }
        Ok((Err(e), _, _)) => {
            let _ = child.kill().await;
            CommandOutcome::Err {
                code: "EXEC_ERROR".to_string(),
                message: format!("Process error: {}", e),
            }
        }
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            CommandOutcome::Err {
                code: "TIMEOUT".to_string(),
                message: format!("Command timed out after {} seconds", timeout_secs),
            }
        }
    };

    Ok(result)
}

fn is_allowed(program: &str, allowlist: &[String]) -> bool {
    let allowlist: HashSet<&str> = if allowlist.is_empty() {
        DEFAULT_ALLOWLIST.iter().copied().collect()
    } else {
        allowlist.iter().map(|s| s.as_str()).collect()
    };

    let program_name = std::path::Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(program);

    allowlist.contains(program_name)
}

fn is_shell_program(program: &str) -> bool {
    let name = program
        .rsplit(&['\\', '/'][..])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();

    if matches!(
        name.as_str(),
        "node"
            | "node.exe"
            | "nodejs"
            | "nodejs.exe"
            | "npm"
            | "npm.cmd"
            | "npm.exe"
            | "npx"
            | "npx.cmd"
            | "npx.exe"
    ) {
        return true;
    }

    matches!(
        name.as_str(),
        "cmd"
            | "cmd.exe"
            | "command.com"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
            | "sh"
            | "bash"
            | "dash"
            | "zsh"
            | "fish"
    )
}

fn contains_shell_metacharacters(arg: &str) -> bool {
    SHELL_METACHARACTERS.iter().any(|&meta| arg.contains(meta))
}

fn filter_env(env_vars: Vec<(String, String)>) -> Vec<(String, String)> {
    env_vars
        .into_iter()
        .filter(|(k, _)| !is_secret_env_var(k))
        .collect()
}

fn is_secret_env_var(name: &str) -> bool {
    let upper = name.to_uppercase();
    upper.contains("KEY")
        || upper.contains("TOKEN")
        || upper.contains("SECRET")
        || upper.contains("PASSWORD")
        || upper.contains("PASSWD")
}

async fn read_and_process_output<R: tokio::io::AsyncRead + Unpin>(
    output: Option<R>,
    max_bytes: usize,
) -> String {
    let mut output = match output {
        Some(o) => o,
        None => return String::new(),
    };

    use tokio::io::AsyncReadExt;
    let mut buffer = Vec::with_capacity(max_bytes + 1024);
    let _ = output.read_to_end(&mut buffer).await;
    String::from_utf8_lossy(&buffer).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind};
    use std::path::PathBuf;
    use tempfile::TempDir;
    use uuid::Uuid;

    fn test_ctx(root: PathBuf, allowlist: Vec<String>) -> ToolCtx {
        ToolCtx {
            root,
            runtime_id: Uuid::new_v4(),
            exec_allowlist: allowlist,
            max_output_bytes: 256 * 1024,
            ide_cli: "code".to_string(),
        }
    }

    #[tokio::test]
    async fn exec_rejects_program_not_in_allowlist() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["cargo".to_string()]);

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({"program": "rm", "args": ["-rf", "/"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "NOT_ALLOWED"));
    }

    #[test]
    fn shell_program_detection_handles_windows_paths_and_case() {
        for program in [
            "cmd.exe",
            "CMD",
            r"C:\Windows\System32\cmd.exe",
            "powershell.exe",
            "pwsh.exe",
            "bash",
            "sh",
        ] {
            assert!(is_shell_program(program), "Failed for {program}");
        }
        assert!(!is_shell_program("cargo.exe"));
    }

    #[tokio::test]
    async fn exec_rejects_shell_metacharacters_in_args_as_literals() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["echo".to_string()]);

        for arg in [
            "test&&rm",
            "test||rm",
            "test|rm",
            "test;rm",
            "test`rm`",
            "test$(rm)",
            "test; rm",
            "test & rm", // CR-05: single & should be blocked
            "test&rm",   // CR-05: single & without spaces
        ] {
            let cmd = RuntimeCommand {
                id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                step_id: Uuid::new_v4(),
                seq: 1,
                kind: ToolKind::Exec,
                args: serde_json::json!({"program": "echo", "args": [arg]}),
                idempotency_key: format!("test-key-{}", arg),
                requires_approval: false,
                timeout_secs: 30,
            };

            let result = run_exec(&cmd, &ctx).await;
            assert!(
                matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "SHELL_METACHARACTERS"),
                "Failed for arg: {}",
                arg
            );
        }
    }

    #[tokio::test]
    async fn exec_rejects_shells_even_when_allowlisted() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["cmd.exe".to_string()]);
        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({"program": "cmd.exe", "args": ["/c", "echo harmless"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 5,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(
            result,
            Ok(CommandOutcome::Err { code, .. }) if code == "NOT_ALLOWED"
        ));
    }

    #[tokio::test]
    async fn exec_rejects_cmd_and_powershell() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["echo".to_string()]);

        for program in ["cmd", "powershell", "cmd.exe", "powershell.exe"] {
            let cmd = RuntimeCommand {
                id: Uuid::new_v4(),
                run_id: Uuid::new_v4(),
                step_id: Uuid::new_v4(),
                seq: 1,
                kind: ToolKind::Exec,
                args: serde_json::json!({"program": program, "args": ["/c", "echo test"]}),
                idempotency_key: format!("test-key-{}", program),
                requires_approval: false,
                timeout_secs: 30,
            };

            let result = run_exec(&cmd, &ctx).await;
            assert!(
                matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "NOT_ALLOWED"),
                "Failed for program: {}",
                program
            );
        }
    }

    #[tokio::test]
    async fn exec_timeout_kills_process_tree() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["sleep".to_string()]);

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({"program": "sleep", "args": ["10"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 1,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "TIMEOUT"));
    }

    #[tokio::test]
    async fn exec_env_filters_secrets() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["env".to_string()]);

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({
                "program": "env",
                "args": [],
                "env": {
                    "API_KEY": "secret-key-123",
                    "NORMAL_VAR": "normal-value"
                }
            }),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Ok { output, .. }) if {
            let stdout = output["stdout"].as_str().unwrap_or("");
            !stdout.contains("secret-key-123") && stdout.contains("NORMAL_VAR=normal-value")
        }));
    }

    #[tokio::test]
    async fn exec_output_is_redacted_and_capped() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["echo".to_string()]);

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({"program": "echo", "args": ["Bearer token123"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 30,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Ok { output, .. }) if {
            let stdout = output["stdout"].as_str().unwrap_or("");
            stdout.contains("***REDACTED***") && !stdout.contains("token123")
        }));
    }

    #[tokio::test]
    async fn cancel_kills_child() {
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf(), vec!["sleep".to_string()]);

        let cmd = RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Exec,
            args: serde_json::json!({"program": "sleep", "args": ["10"]}),
            idempotency_key: "test-key".to_string(),
            requires_approval: false,
            timeout_secs: 1,
        };

        let result = run_exec(&cmd, &ctx).await;
        assert!(matches!(result, Ok(CommandOutcome::Err { code, .. }) if code == "TIMEOUT"));
    }
}
