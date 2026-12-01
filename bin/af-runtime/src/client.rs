use af_protocol::{ClaimRequest, CommandOutcome, RuntimeCommand, WorktreeAction};
use core_auth::hash_token_sha256;
use reqwest::{
    header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE},
    Client,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use subtle::ConstantTimeEq;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientConfig {
    pub timeout_secs: u64,
    pub max_retries: u32,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            timeout_secs: 30,
            max_retries: 3,
        }
    }
}

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Server error: {status} - {message}")]
    Server { status: u16, message: String },
    #[error("Unauthorized: invalid or expired token")]
    Unauthorized,
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub struct AfClient {
    client: Client,
    base_url: String,
    runtime_id: Uuid,
    runtime_token: String,
    #[allow(dead_code)]
    config: ClientConfig,
}

impl AfClient {
    pub fn new(
        base_url: String,
        runtime_id: Uuid,
        runtime_token: String,
        config: ClientConfig,
    ) -> Result<Self, ClientError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(config.timeout_secs))
            .build()?;

        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            runtime_id,
            runtime_token,
            config,
        })
    }

    fn auth_header(&self) -> Result<HeaderValue, ClientError> {
        HeaderValue::from_str(&format!("Bearer {}", self.runtime_token)).map_err(|_| {
            ClientError::Server {
                status: 500,
                message: "Invalid runtime token for auth header".to_string(),
            }
        })
    }

    pub async fn heartbeat(&self, status: Option<&str>) -> Result<(), ClientError> {
        let url = format!("{}/api/admin/agentflow/runtime/heartbeat", self.base_url);
        let body = serde_json::json!({
            "runtime_id": self.runtime_id,
            "status": status.unwrap_or("connected")
        });

        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;

        if response.status().is_success() {
            Ok(())
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }

    pub async fn claim_commands(
        &self,
        max: u8,
        wait_secs: u8,
    ) -> Result<Vec<RuntimeCommand>, ClientError> {
        let url = format!(
            "{}/api/admin/agentflow/runtime/commands/claim",
            self.base_url
        );
        let request = ClaimRequest {
            runtime_id: self.runtime_id,
            max,
            wait_secs,
        };
        let body = serde_json::to_vec(&request)?;

        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .body(body)
            .send()
            .await?;

        if response.status().is_success() {
            let commands = response.json().await?;
            Ok(commands)
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }

    pub async fn claim_worktree_actions(
        &self,
        max: u8,
        wait_secs: u8,
    ) -> Result<Vec<WorktreeAction>, ClientError> {
        let url = format!(
            "{}/api/admin/agentflow/runtime/worktree-actions/claim",
            self.base_url
        );
        let request = ClaimRequest {
            runtime_id: self.runtime_id,
            max,
            wait_secs,
        };
        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .json(&request)
            .send()
            .await?;

        if response.status().is_success() {
            Ok(response.json().await?)
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }

    pub async fn complete_worktree_action(
        &self,
        action_id: Uuid,
        outcome: CommandOutcome,
    ) -> Result<(), ClientError> {
        let url = format!(
            "{}/api/admin/agentflow/runtime/worktree-actions/{}/complete",
            self.base_url, action_id
        );
        let body = serde_json::json!({
            "runtime_id": self.runtime_id,
            "outcome": outcome
        });
        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;
        if response.status().is_success() || response.status() == 204 {
            Ok(())
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else if response.status() == 404 {
            Err(ClientError::NotFound(format!(
                "worktree action {}",
                action_id
            )))
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }

    pub async fn complete_command(
        &self,
        command_id: Uuid,
        outcome: CommandOutcome,
    ) -> Result<(), ClientError> {
        let url = format!(
            "{}/api/admin/agentflow/runtime/commands/{}/complete",
            self.base_url, command_id
        );
        let body = serde_json::json!({
            "runtime_id": self.runtime_id,
            "outcome": outcome
        });

        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;

        if response.status().is_success() || response.status() == 204 {
            Ok(())
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else if response.status() == 404 {
            Err(ClientError::NotFound(format!("command {}", command_id)))
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }

    #[allow(dead_code)]
    pub async fn fail_command(
        &self,
        command_id: Uuid,
        code: &str,
        message: &str,
    ) -> Result<(), ClientError> {
        let url = format!(
            "{}/api/admin/agentflow/runtime/commands/{}/fail",
            self.base_url, command_id
        );
        let body = serde_json::json!({
            "runtime_id": self.runtime_id,
            "code": code,
            "message": message
        });

        let auth_header = self.auth_header()?;
        let response = self
            .client
            .post(&url)
            .header(AUTHORIZATION, auth_header)
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await?;

        if response.status().is_success() || response.status() == 204 {
            Ok(())
        } else if response.status() == 401 {
            Err(ClientError::Unauthorized)
        } else if response.status() == 404 {
            Err(ClientError::NotFound(format!("command {}", command_id)))
        } else {
            let status = response.status().as_u16();
            let message = response.text().await.unwrap_or_default();
            Err(ClientError::Server { status, message })
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Credentials {
    pub runtime_id: Uuid,
    pub runtime_token_hash: String,
    pub server_url: String,
}

impl Credentials {
    pub fn new(runtime_id: Uuid, runtime_token: &str, server_url: &str) -> Self {
        Self {
            runtime_id,
            runtime_token_hash: hash_token_sha256(runtime_token),
            server_url: server_url.to_string(),
        }
    }

    #[allow(dead_code)]
    pub fn verify_token(&self, token: &str) -> bool {
        let candidate_hash = hash_token_sha256(token);
        bool::from(
            candidate_hash
                .as_bytes()
                .ct_eq(self.runtime_token_hash.as_bytes()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn credentials_verify_token_works() {
        let runtime_id = Uuid::new_v4();
        let token = "test-runtime-token-123";
        let creds = Credentials::new(runtime_id, token, "http://localhost:3000");

        assert!(creds.verify_token(token));
        assert!(!creds.verify_token("wrong-token"));
    }

    #[test]
    fn credentials_token_hash_is_sha256() {
        let runtime_id = Uuid::new_v4();
        let token = "test-token";
        let creds = Credentials::new(runtime_id, token, "http://localhost:3000");

        let expected = hash_token_sha256(token);
        assert_eq!(creds.runtime_token_hash, expected);
        assert_eq!(creds.runtime_token_hash.len(), 64);
    }
}
