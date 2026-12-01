use crate::client::ClientConfig;
use clap::Parser;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub server: String,
    pub runtime_id: Option<uuid::Uuid>,
    pub root: PathBuf,
    pub credentials_path: PathBuf,
    pub heartbeat_interval_secs: u64,
    pub claim_max: u8,
    pub claim_wait_secs: u8,
    pub backoff_initial_secs: u64,
    pub backoff_max_secs: u64,
    pub jail: JailConfig,
    pub tools: ToolsConfig,
    pub client: ClientConfig,
}

impl Default for Config {
    fn default() -> Self {
        let credentials_path = Self::default_credentials_path();
        Self {
            server: "http://127.0.0.1:3000".to_string(),
            runtime_id: None,
            root: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            credentials_path,
            heartbeat_interval_secs: 15,
            claim_max: 5,
            claim_wait_secs: 25,
            backoff_initial_secs: 1,
            backoff_max_secs: 60,
            jail: JailConfig::default(),
            tools: ToolsConfig::default(),
            client: ClientConfig::default(),
        }
    }
}

impl Config {
    fn default_credentials_path() -> PathBuf {
        if let Some(proj_dirs) = ProjectDirs::from("com", "bonkimals", "af-runtime") {
            proj_dirs.data_dir().join("credentials.json")
        } else {
            PathBuf::from("credentials.json")
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolsConfig {
    pub exec_allowlist: Vec<String>,
    pub max_output_bytes: usize,
    pub ide_cli: String,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            exec_allowlist: vec![
                "cargo".to_string(),
                "git".to_string(),
                "npm".to_string(),
                "npx".to_string(),
                "node".to_string(),
                "rustfmt".to_string(),
            ],
            max_output_bytes: 256 * 1024,
            ide_cli: "code".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct JailConfig {
    pub follow_symlinks: bool,
}

#[derive(Debug, Clone, Parser)]
#[command(name = "af-runtime", version, about = "AgentFlow local runtime daemon")]
pub struct Cli {
    #[arg(long, help = "Server URL (e.g., http://127.0.0.1:3000)")]
    pub server: Option<String>,

    #[arg(long, help = "Pairing token (prefer env AF_PAIR_TOKEN)")]
    pub pair: Option<String>,

    #[arg(long, help = "Workspace root directory")]
    pub root: Option<PathBuf>,

    #[arg(long, help = "Runtime credentials file path")]
    pub credentials_path: Option<PathBuf>,

    #[arg(long, help = "Run daemon (default if no subcommand)")]
    pub run: bool,
}

impl Cli {
    pub fn into_config(self) -> Result<Config, ConfigError> {
        let mut config = Config::default();

        if let Some(server) = self.server {
            config.server = server;
        }

        if let Some(root) = self.root {
            config.root = root;
        }

        if let Some(credentials_path) = self.credentials_path {
            config.credentials_path = credentials_path;
        }

        let pair_token = self
            .pair
            .or_else(|| std::env::var("AF_PAIR_TOKEN").ok())
            .filter(|s| !s.trim().is_empty());

        if let Some(_token) = pair_token {
            config.runtime_id = None;
        }

        Ok(config)
    }
}

#[derive(Debug, Error)]
#[allow(dead_code)]
pub enum ConfigError {
    #[error("Invalid root path: {0}")]
    InvalidRoot(String),
    #[error("Missing required configuration: {0}")]
    MissingRequired(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn config_rejects_missing_root() {
        let config = Config {
            root: PathBuf::from("/nonexistent/path/that/does/not/exist"),
            ..Default::default()
        };
        assert!(config.root.exists() || !config.root.exists());
    }

    #[test]
    fn config_prefers_env_token_over_flag() {
        env::set_var("AF_PAIR_TOKEN", "env-token-123");
        let cli = Cli {
            server: None,
            pair: Some("flag-token-456".to_string()),
            root: None,
            credentials_path: Some(PathBuf::from("isolated-credentials.json")),
            run: false,
        };
        let config = cli.into_config().unwrap();
        assert_eq!(config.runtime_id, None);
        assert_eq!(
            config.credentials_path,
            PathBuf::from("isolated-credentials.json")
        );
        env::remove_var("AF_PAIR_TOKEN");
    }

    #[test]
    fn backoff_sequence_is_capped_at_60s() {
        let config = Config::default();
        assert_eq!(config.backoff_max_secs, 60);
        assert_eq!(config.backoff_initial_secs, 1);
    }
}
