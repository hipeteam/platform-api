//! Typed entities and request payloads for the AgentFlow admin API.
//!
//! Struct fields map 1:1 to the `agentflow_*` tables (see
//! `migrations/0004_create_agentflow_tables.sql`). JSON columns are exposed to
//! clients under clean names (`capabilities`, `definition`, ...) via serde
//! renames, matching the Python `AgentFlow*` response models.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

fn empty_array() -> Value {
    Value::Array(Vec::new())
}

fn empty_object() -> Value {
    Value::Object(Default::default())
}

fn default_true() -> bool {
    true
}

fn default_timeout() -> i32 {
    300
}

fn default_workflow_mode() -> String {
    "dag".to_string()
}

// ---------------------------------------------------------------------------
// Agents
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Agent {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub role: String,
    pub engine: String,
    pub provider_id: Option<Uuid>,
    pub model: Option<String>,
    pub system_instructions: Option<String>,
    #[serde(rename = "capabilities")]
    pub capabilities_json: Value,
    #[serde(rename = "permissions")]
    pub permissions_json: Value,
    #[serde(rename = "workspace_permissions")]
    pub workspace_permissions_json: Value,
    pub timeout_seconds: i32,
    #[serde(rename = "retry_policy")]
    pub retry_policy_json: Value,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AgentInput {
    pub name: String,
    pub description: Option<String>,
    pub role: String,
    pub engine: String,
    pub provider_id: Option<Uuid>,
    pub model: Option<String>,
    pub system_instructions: Option<String>,
    #[serde(default = "empty_array")]
    pub capabilities: Value,
    #[serde(default = "empty_object")]
    pub permissions: Value,
    #[serde(default = "empty_object")]
    pub workspace_permissions: Value,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: i32,
    #[serde(default = "empty_object")]
    pub retry_policy: Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

// ---------------------------------------------------------------------------
// Workflows
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Workflow {
    pub id: Uuid,
    pub name: String,
    pub mode: String,
    #[serde(rename = "definition")]
    pub definition_json: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkflowInput {
    pub name: String,
    #[serde(default = "default_workflow_mode")]
    pub mode: String,
    pub definition: Value,
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct AfProvider {
    pub id: Uuid,
    pub name: String,
    #[sqlx(rename = "type")]
    #[serde(rename = "type")]
    pub type_: String,
    #[serde(rename = "config_schema")]
    pub config_schema_json: Value,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AfProviderInput {
    pub name: String,
    #[serde(rename = "type", alias = "type_")]
    pub type_: String,
    #[serde(default = "empty_object")]
    pub config_schema: Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Workspace {
    pub id: Uuid,
    pub runtime_id: Uuid,
    pub name: String,
    pub path: String,
    pub git_remote: Option<String>,
    pub default_branch: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorkspaceInput {
    pub runtime_id: Uuid,
    pub name: String,
    pub path: String,
    pub git_remote: Option<String>,
    pub default_branch: Option<String>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

// ---------------------------------------------------------------------------
// MCP servers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct McpServer {
    pub id: Uuid,
    pub name: String,
    pub transport: String,
    #[serde(rename = "config")]
    pub config_json: Value,
    pub enabled: bool,
    #[serde(rename = "allowed_tools")]
    pub allowed_tools_json: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct McpServerInput {
    pub name: String,
    pub transport: String,
    #[serde(default = "empty_object")]
    pub config: Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "empty_array")]
    pub allowed_tools: Value,
}

// ---------------------------------------------------------------------------
// Skills
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Skill {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    #[serde(rename = "config")]
    pub config_json: Value,
    #[serde(rename = "permissions")]
    pub permissions_json: Value,
    pub enabled: bool,
    pub source_path: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SkillInput {
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    #[serde(default = "empty_object")]
    pub config: Value,
    #[serde(default = "empty_object")]
    pub permissions: Value,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub source_path: Option<String>,
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Run {
    pub id: Uuid,
    pub workflow_id: Uuid,
    pub runtime_id: Option<Uuid>,
    pub workspace_id: Option<Uuid>,
    pub status: String,
    pub current_step_id: Option<String>,
    pub input_artifact_ref: Option<String>,
    pub output_artifact_ref: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RunInput {
    pub workflow_id: Uuid,
    pub runtime_id: Option<Uuid>,
    pub workspace_id: Option<Uuid>,
    pub input_artifact_ref: Option<String>,
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct RunStep {
    pub id: Uuid,
    pub run_id: Uuid,
    pub step_id: String,
    pub agent_id: Option<Uuid>,
    pub status: String,
    pub input_artifact_ref: Option<String>,
    pub output_artifact_ref: Option<String>,
    pub error_summary: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub retry_count: i32,
}
