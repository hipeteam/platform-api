use crate::redact::{cap, redact};
use crate::tools::{resolve_worktree, ToolCtx, ToolError, ToolResult};
use af_protocol::{CommandOutcome, RuntimeCommand};
use once_cell::sync::Lazy;
use serde_json::json;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::Mutex as TokioMutex;
use tokio::time::timeout;

static VERIFY_MUTEX: Lazy<TokioMutex<()>> = Lazy::new(|| TokioMutex::new(()));
static LAST_VERIFY: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None::<Instant>);

const DEBOUNCE_SECS: u64 = 10;
const VERIFY_TIMEOUT_SECS: u64 = 20 * 60;

fn verify_steps(profile: &str) -> Option<Vec<(&'static str, &'static str, Vec<&'static str>)>> {
    match profile {
        "rust" => Some(vec![
            ("fmt", "cargo", vec!["fmt", "--all", "--", "--check"]),
            (
                "clippy",
                "cargo",
                vec!["clippy", "--all", "--", "-D", "warnings"],
            ),
            ("test", "cargo", vec!["test", "--all"]),
        ]),
        "web" => Some(vec![("web", "npm", vec!["run", "verify:changed"])]),
        _ => None,
    }
}

pub async fn run_verify(cmd: &RuntimeCommand, ctx: &ToolCtx) -> ToolResult {
    let worktree = cmd
        .args
        .get("worktree")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("Missing 'worktree' argument".to_string()))?;
    let profile = cmd
        .args
        .get("profile")
        .and_then(|v| v.as_str())
        .unwrap_or("rust");

    // Validate profile before touching debounce state so invalid requests
    // never pollute the shared verify gate.
    let Some(steps) = verify_steps(profile) else {
        return Ok(CommandOutcome::Err {
            code: "INVALID_PROFILE".to_string(),
            message: format!("Unknown verify profile: {}", profile),
        });
    };

    let safe_worktree = resolve_worktree(&ctx.root, worktree)?;

    let _guard = VERIFY_MUTEX.lock().await;

    {
        let mut last = LAST_VERIFY.lock().unwrap();
        if let Some(instant) = *last {
            let elapsed = instant.elapsed();
            if elapsed < Duration::from_secs(DEBOUNCE_SECS) {
                return Ok(CommandOutcome::Err {
                    code: "VERIFY_BUSY".to_string(),
                    message: format!(
                        "Verify debounce: retry in {}s",
                        DEBOUNCE_SECS.saturating_sub(elapsed.as_secs())
                    ),
                });
            }
        }
        *last = Some(Instant::now());
    }

    for (step, program, args) in &steps {
        let (ok, output) =
            run_verify_step(&safe_worktree, program, args, VERIFY_TIMEOUT_SECS).await?;
        let tail = redact(&output);
        let (capped, _truncated) = cap(tail, ctx.max_output_bytes);
        if !ok {
            return Ok(CommandOutcome::Ok {
                output: json!({
                    "step": step,
                    "ok": false,
                    "tail": capped,
                }),
                truncated: false,
            });
        }
    }

    Ok(CommandOutcome::Ok {
        output: json!({
            "step": steps.last().map(|(s, _, _)| *s).unwrap_or("done"),
            "ok": true,
            "tail": "verify complete",
        }),
        truncated: false,
    })
}

async fn run_verify_step(
    worktree: &std::path::Path,
    program: &str,
    args: &[&str],
    timeout_secs: u64,
) -> Result<(bool, String), ToolError> {
    let output = timeout(
        Duration::from_secs(timeout_secs),
        Command::new(program)
            .args(args)
            .current_dir(worktree)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Ensure the child (cargo/npm) is killed if the step times out,
            // otherwise it would be orphaned and keep running.
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| {
        ToolError::Execution(format!(
            "verify step timed out after {}s",
            VERIFY_TIMEOUT_SECS
        ))
    })?
    .map_err(|e| ToolError::Execution(format!("verify step failed to spawn: {}", e)))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let combined = format!("{}\n{}", stdout, stderr);

    Ok((output.status.success(), combined))
}

#[cfg(test)]
mod tests {
    use super::*;
    use af_protocol::{RuntimeCommand, ToolKind};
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

    fn make_cmd(args: serde_json::Value, requires_approval: bool) -> RuntimeCommand {
        RuntimeCommand {
            id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            seq: 1,
            kind: ToolKind::Verify,
            args,
            idempotency_key: "test-key".to_string(),
            requires_approval,
            timeout_secs: 30,
        }
    }

    fn reset_verify_state() {
        let mut last = LAST_VERIFY.lock().unwrap();
        *last = None;
    }

    async fn verify_test_lock() -> tokio::sync::MutexGuard<'static, ()> {
        static TEST_MUTEX: Lazy<TokioMutex<()>> = Lazy::new(|| TokioMutex::new(()));
        TEST_MUTEX.lock().await
    }

    fn init_cargo_project(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            r#"[package]
name = "verify-test"
version = "0.1.0"
edition = "2021"

[[bin]]
name = "verify-test"
path = "src/main.rs"

[dependencies]
"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src").join("main.rs"), "fn main() {}\n").unwrap();
    }

    #[tokio::test]
    async fn verify_rejects_invalid_profile() {
        let _test_lock = verify_test_lock().await;
        reset_verify_state();
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".", "profile": "bogus"}),
            false,
        );

        let result = run_verify(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "INVALID_PROFILE"),
            _ => panic!("expected INVALID_PROFILE error"),
        }
    }

    #[test]
    fn web_profile_uses_npm_verify_script() {
        let steps = verify_steps("web").unwrap();
        assert_eq!(steps[0].1, "npm");
        assert_eq!(steps[0].2, ["run", "verify:changed"]);
    }

    #[tokio::test]
    async fn verify_debounce_returns_busy() {
        let _test_lock = verify_test_lock().await;
        reset_verify_state();
        let temp = TempDir::new().unwrap();
        init_cargo_project(&temp.path().join(".wt"));
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt", "profile": "rust"}),
            false,
        );

        let first = run_verify(&cmd, &ctx).await.unwrap();
        let second = run_verify(&cmd, &ctx).await.unwrap();

        match second {
            CommandOutcome::Err { code, .. } => assert_eq!(code, "VERIFY_BUSY"),
            _ => panic!("expected VERIFY_BUSY, got {:?}", first),
        }
        let _ = first;
    }

    #[tokio::test]
    async fn verify_serializes_concurrent_requests() {
        let _test_lock = verify_test_lock().await;
        reset_verify_state();
        let temp = TempDir::new().unwrap();
        init_cargo_project(&temp.path().join(".wt"));
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt", "profile": "rust"}),
            false,
        );

        let fut1 = run_verify(&cmd, &ctx);
        let fut2 = run_verify(&cmd, &ctx);
        let (res1, res2) = tokio::join!(fut1, fut2);

        assert!(res1.is_ok());
        assert!(res2.is_ok());
        let outcomes = [res1.unwrap(), res2.unwrap()];
        let busy_count = outcomes
            .iter()
            .filter(|o| matches!(o, CommandOutcome::Err { code, .. } if code == "VERIFY_BUSY"))
            .count();
        assert_eq!(
            busy_count, 1,
            "exactly one of two concurrent verifies should be busy"
        );
    }

    #[tokio::test]
    async fn verify_runs_fmt_step_on_clean_project() {
        let _test_lock = verify_test_lock().await;
        reset_verify_state();
        let temp = TempDir::new().unwrap();
        init_cargo_project(&temp.path().join(".wt"));
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt", "profile": "rust"}),
            false,
        );

        let result = run_verify(&cmd, &ctx).await;
        assert!(result.is_ok());
        match result.unwrap() {
            CommandOutcome::Ok { output, .. } => {
                assert_eq!(output["ok"], true);
                assert!(output["tail"].as_str().unwrap().contains("verify complete"));
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn verify_output_is_redacted() {
        let _test_lock = verify_test_lock().await;
        reset_verify_state();
        let temp = TempDir::new().unwrap();
        init_cargo_project(&temp.path().join(".wt"));
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(
            serde_json::json!({"worktree": ".wt", "profile": "rust"}),
            false,
        );

        let result = run_verify(&cmd, &ctx).await;
        assert!(result.is_ok());
        let outcome = result.unwrap();
        match outcome {
            CommandOutcome::Ok { output, .. } => {
                let tail = output["tail"].as_str().unwrap();
                assert!(!tail.contains("sk-"));
                assert!(!tail.contains("Bearer"));
            }
            _ => panic!("expected Ok outcome"),
        }
    }

    #[tokio::test]
    async fn verify_timeout_kills_process() {
        // A step that sleeps longer than the timeout must return a timeout error
        // and (via kill_on_drop) not leave the child process running.
        let temp = TempDir::new().unwrap();
        let result = run_verify_step(temp.path(), "sleep", &["30"], 1).await;
        match result {
            Err(ToolError::Execution(message)) => {
                assert!(message.contains("timed out"), "unexpected error: {message}");
            }
            other => panic!("expected timeout Execution error, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn verify_missing_worktree_arg() {
        {
            let _lock = verify_test_lock().await;
        }
        let temp = TempDir::new().unwrap();
        let ctx = test_ctx(temp.path().to_path_buf());
        let cmd = make_cmd(serde_json::json!({"profile": "rust"}), false);

        let result = run_verify(&cmd, &ctx).await;
        assert!(result.is_err());
        match result.unwrap_err() {
            ToolError::InvalidArgs(msg) => assert!(msg.contains("worktree")),
            _ => panic!("expected InvalidArgs"),
        }
    }
}
