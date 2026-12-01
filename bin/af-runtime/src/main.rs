mod client;
mod config;
mod jail;
mod mcp;
mod redact;
mod tools;

use af_protocol::{CommandOutcome, RuntimeCommand, ToolKind, WorktreeAction, WorktreeActionKind};
use clap::Parser;
use client::{AfClient, Credentials};
use config::{Cli, Config};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::sleep;
use tracing::{error, info, warn};
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();
    let mut config = cli.into_config()?;

    if let Some(runtime_id) = load_credentials(&config.credentials_path)? {
        config.runtime_id = Some(runtime_id);
        info!("Loaded existing credentials for runtime {}", runtime_id);
    }

    if config.runtime_id.is_none() {
        info!("No runtime ID found, pairing with server...");
        pair_with_server(&mut config).await?;
    }

    let runtime_id = config
        .runtime_id
        .ok_or("runtime_id should be set after pairing")?;
    let runtime_token = load_runtime_token(&config.credentials_path)?;

    let client = AfClient::new(
        config.server.clone(),
        runtime_id,
        runtime_token,
        config.client.clone(),
    )?;

    info!("Starting daemon loop for runtime {}", runtime_id);
    run_daemon_loop(client, &config).await?;

    Ok(())
}

async fn pair_with_server(config: &mut Config) -> Result<(), Box<dyn std::error::Error>> {
    let pairing_token = std::env::var("AF_PAIR_TOKEN").ok();

    let client = reqwest::Client::new();
    let url = format!(
        "{}/api/admin/agentflow/runtimes/pair",
        config.server.trim_end_matches('/')
    );

    let body = serde_json::json!({
        "name": "local-windows",
        "pairing_token": pairing_token,
    });

    let response = client.post(&url).json(&body).send().await?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await?;
        return Err(format!("Pairing failed: {} - {}", status, text).into());
    }

    let runtime: serde_json::Value = response.json().await?;
    let runtime_id = runtime["id"]
        .as_str()
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or("Invalid runtime ID in response")?;

    let runtime_token = runtime["pairing_token"]
        .as_str()
        .ok_or("Missing pairing token in response")?
        .to_string();

    config.runtime_id = Some(runtime_id);
    save_credentials(
        &config.credentials_path,
        runtime_id,
        &runtime_token,
        &config.server,
    )?;

    info!("Paired successfully with runtime {}", runtime_id);
    Ok(())
}

fn load_credentials(path: &PathBuf) -> Result<Option<Uuid>, Box<dyn std::error::Error>> {
    if !path.exists() {
        return Ok(None);
    }

    let content = std::fs::read_to_string(path)?;
    let creds: Credentials = serde_json::from_str(&content)?;
    Ok(Some(creds.runtime_id))
}

fn load_runtime_token(path: &PathBuf) -> Result<String, Box<dyn std::error::Error>> {
    let content = std::fs::read_to_string(path)?;
    let creds: Credentials = serde_json::from_str(&content)?;
    Ok(creds.runtime_token_hash)
}

fn save_credentials(
    path: &PathBuf,
    runtime_id: Uuid,
    runtime_token: &str,
    server_url: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let creds = Credentials::new(runtime_id, runtime_token, server_url);
    let content = serde_json::to_string_pretty(&creds)?;
    std::fs::write(path, content)?;

    #[cfg(windows)]
    {
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(path, perms)?;
    }

    Ok(())
}

async fn run_daemon_loop(
    client: AfClient,
    config: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut backoff = Duration::from_secs(config.backoff_initial_secs);
    let max_backoff = Duration::from_secs(config.backoff_max_secs);

    loop {
        if let Err(e) = heartbeat_and_claim(&client, config).await {
            warn!("Daemon loop error: {}", e);
            backoff = std::cmp::min(backoff * 2, max_backoff);
            let jitter = rand::random::<u64>() % 1000;
            sleep(backoff + Duration::from_millis(jitter)).await;
        } else {
            backoff = Duration::from_secs(config.backoff_initial_secs);
            sleep(Duration::from_secs(config.heartbeat_interval_secs)).await;
        }
    }
}

async fn heartbeat_and_claim(
    client: &AfClient,
    config: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    client.heartbeat(Some("connected")).await?;

    let commands = client
        .claim_commands(config.claim_max, config.claim_wait_secs)
        .await?;

    for cmd in commands {
        info!("Claimed command {} ({:?})", cmd.id, cmd.kind);
        let tool_ctx = tools::ToolCtx::from_config(config)?;
        let outcome = match crate::tools::run(&cmd, &tool_ctx).await {
            Ok(outcome) => outcome,
            Err(e) => {
                error!("Tool execution failed: {}", e);
                CommandOutcome::Err {
                    code: "TOOL_ERROR".to_string(),
                    message: e.to_string(),
                }
            }
        };

        if let Err(e) = client.complete_command(cmd.id, outcome).await {
            error!("Failed to complete command {}: {}", cmd.id, e);
        }
    }

    let actions = client.claim_worktree_actions(config.claim_max, 0).await?;
    for action in actions {
        info!("Claimed worktree action {} ({:?})", action.id, action.kind);
        let tool_ctx = tools::ToolCtx::from_config(config)?;
        let command = worktree_action_command(&action, Path::new("C:\\runtime"));
        let outcome = match tools::run(&command, &tool_ctx).await {
            Ok(outcome) => outcome,
            Err(error) => {
                error!("Worktree action failed: {}", error);
                CommandOutcome::Err {
                    code: "WORKTREE_ACTION_ERROR".to_string(),
                    message: error.to_string(),
                }
            }
        };
        if let Err(error) = client.complete_worktree_action(action.id, outcome).await {
            error!(
                "Failed to complete worktree action {}: {}",
                action.id, error
            );
        }
    }

    Ok(())
}

fn relative_worktree_path(root: &Path, worktree_path: &str) -> String {
    let path = Path::new(worktree_path);
    if !path.is_absolute() {
        return worktree_path.to_string();
    }

    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&root)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| worktree_path.to_string())
}

fn worktree_action_command(action: &WorktreeAction, root: &Path) -> RuntimeCommand {
    let kind = match action.kind {
        WorktreeActionKind::Verify => ToolKind::Verify,
        WorktreeActionKind::BuildReviewBundle => ToolKind::BuildReviewBundle,
        WorktreeActionKind::OpenIde => ToolKind::OpenIde,
    };
    let mut args = action.args.clone();
    if !args.is_object() {
        args = serde_json::json!({});
    }
    if let Some(args) = args.as_object_mut() {
        args.insert(
            "worktree".to_string(),
            serde_json::Value::String(relative_worktree_path(root, &action.worktree_path)),
        );
    }
    RuntimeCommand {
        id: action.id,
        run_id: action.id,
        step_id: action.worktree_id,
        seq: 0,
        kind,
        args,
        idempotency_key: action.id.to_string(),
        requires_approval: false,
        timeout_secs: action.timeout_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn credentials_roundtrip() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("credentials.json");
        let runtime_id = Uuid::new_v4();
        let token = "test-token-123";
        let server = "http://localhost:3000";

        save_credentials(&path, runtime_id, token, server).unwrap();
        let loaded_id = load_credentials(&path).unwrap().unwrap();
        assert_eq!(loaded_id, runtime_id);
    }

    #[test]
    fn worktree_action_is_mapped_to_scoped_runtime_command() {
        let temp = TempDir::new().unwrap();
        let worktree = temp.path().join(".wt").join("task");
        std::fs::create_dir_all(&worktree).unwrap();
        let action = WorktreeAction {
            id: Uuid::new_v4(),
            runtime_id: Uuid::new_v4(),
            worktree_id: Uuid::new_v4(),
            kind: WorktreeActionKind::OpenIde,
            worktree_path: worktree.to_string_lossy().to_string(),
            args: serde_json::json!({"ide": "vscode"}),
            timeout_secs: 30,
        };
        let command = worktree_action_command(&action, temp.path());
        assert_eq!(command.kind, ToolKind::OpenIde);
        assert_eq!(command.args["worktree"], ".wt/task");
        assert_eq!(command.args["ide"], "vscode");
        assert_eq!(command.id, action.id);
        assert!(!command.requires_approval);
    }
}
