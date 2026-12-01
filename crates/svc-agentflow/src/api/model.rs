//! Typed entities and request payloads for the AgentFlow admin API.
//!
//! Struct fields map 1:1 to the `agentflow_*` tables (see
//! `migrations/0004_create_agentflow_tables.sql`). JSON columns are exposed to
//! clients under clean names (`capabilities`, `definition`, ...) via serde
//! renames, matching the Python `AgentFlow*` response models.

use af_protocol::{CommandOutcome, WorktreeActionKind};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::review_bundle::GateResult;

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

fn default_runtime_name() -> String {
    "local-windows".to_string()
}

fn default_command_type() -> String {
    "execute_step".to_string()
}

/// Deserialize a field that distinguishes between omitted (`None`), JSON `null`
/// (`Some(None)`), and a value (`Some(Some(T))`) for PATCH semantics.
fn deserialize_nullable<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentPermissions {
    #[serde(default)]
    pub tool_policy: Option<ToolPolicy>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ToolPolicy {
    #[serde(default)]
    pub allowed_tools: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentRetryPolicy {
    pub max_retries: Option<i32>,
}

impl Agent {
    pub fn supports_tools(&self) -> bool {
        self.capabilities_json
            .as_array()
            .map(|capabilities| capabilities.iter().any(|value| value == "tools"))
            .unwrap_or(false)
    }

    pub fn tool_policy(&self) -> Result<ToolPolicy, String> {
        let permissions: AgentPermissions =
            serde_json::from_value(self.permissions_json.clone())
                .map_err(|error| format!("Invalid agent permissions: {error}"))?;
        Ok(permissions.tool_policy.unwrap_or_default())
    }

    pub fn retry_policy(&self) -> Result<AgentRetryPolicy, String> {
        serde_json::from_value(self.retry_policy_json.clone())
            .map_err(|error| format!("Invalid agent retry policy: {error}"))
    }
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentPatch {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub description: Option<Option<String>>,
    pub role: Option<String>,
    pub engine: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub provider_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub model: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub system_instructions: Option<Option<String>>,
    pub capabilities: Option<Value>,
    pub permissions: Option<Value>,
    pub workspace_permissions: Option<Value>,
    pub timeout_seconds: Option<i32>,
    pub retry_policy: Option<Value>,
    pub enabled: Option<bool>,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkflowPatch {
    pub name: Option<String>,
    pub mode: Option<String>,
    pub definition: Option<Value>,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AfProviderPatch {
    pub name: Option<String>,
    #[serde(rename = "type", alias = "type_")]
    pub type_: Option<String>,
    pub config_schema: Option<Value>,
    pub enabled: Option<bool>,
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
    pub runtime_id: Option<Uuid>,
    pub name: String,
    pub path: String,
    pub git_remote: Option<String>,
    pub default_branch: Option<String>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkspacePatch {
    pub runtime_id: Option<Uuid>,
    pub name: Option<String>,
    pub path: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub git_remote: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub default_branch: Option<Option<String>>,
    pub is_active: Option<bool>,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct McpServerPatch {
    pub name: Option<String>,
    pub transport: Option<String>,
    pub config: Option<Value>,
    pub enabled: Option<bool>,
    pub allowed_tools: Option<Value>,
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

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SkillPatch {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub description: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub version: Option<Option<String>>,
    pub config: Option<Value>,
    pub permissions: Option<Value>,
    pub enabled: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub source_path: Option<Option<String>>,
}

// ---------------------------------------------------------------------------
// Runtimes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Runtime {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub last_heartbeat: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimePairResponse {
    #[serde(flatten)]
    pub runtime: Runtime,
    pub pairing_token: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeInput {
    #[serde(default = "default_runtime_name")]
    pub name: String,
    pub status: Option<String>,
    pub pairing_token: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuntimePatch {
    pub name: Option<String>,
    pub status: Option<String>,
    pub last_heartbeat: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuntimePairInput {
    #[serde(default = "default_runtime_name")]
    pub name: String,
    pub pairing_token: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuntimeHeartbeatInput {
    pub runtime_id: Option<Uuid>,
    pub status: Option<String>,
}

// ---------------------------------------------------------------------------
// Worktrees (Phase 6)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Worktree {
    pub id: Uuid,
    pub runtime_id: Uuid,
    pub repo_path: String,
    pub worktree_path: String,
    pub branch: String,
    pub slug: String,
    pub status: String,
    pub dirty: bool,
    pub verify_status: String,
    #[serde(rename = "verify_result")]
    pub verify_result_json: Option<Value>,
    pub verify_updated_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorktreeInput {
    pub runtime_id: Uuid,
    pub repo_path: String,
    pub worktree_path: String,
    pub branch: String,
    pub slug: String,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorktreePatch {
    pub repo_path: Option<String>,
    pub worktree_path: Option<String>,
    pub branch: Option<String>,
    pub slug: Option<String>,
    pub status: Option<String>,
    #[serde(default, deserialize_with = "deserialize_nullable")]
    pub dirty: Option<Option<bool>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReviewBundleRequest {
    pub diff: String,
    #[serde(default)]
    pub gates: Vec<GateResult>,
    pub plan_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorktreeActionInput {
    pub kind: WorktreeActionKind,
    #[serde(default = "empty_object")]
    pub args: Value,
    #[serde(default = "default_worktree_action_timeout")]
    pub timeout_secs: u32,
}

fn default_worktree_action_timeout() -> u32 {
    300
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct WorktreeAction {
    pub id: Uuid,
    pub runtime_id: Uuid,
    pub worktree_id: Uuid,
    pub kind: String,
    pub status: String,
    #[serde(rename = "args")]
    pub args_json: Value,
    #[serde(rename = "result")]
    pub result_json: Option<Value>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorktreeActionCompleteInput {
    pub runtime_id: Uuid,
    pub outcome: CommandOutcome,
}

// ---------------------------------------------------------------------------
// Approvals
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Approval {
    pub id: Uuid,
    pub run_id: Uuid,
    pub step_id: String,
    pub action: String,
    pub risk_level: String,
    pub status: String,
    pub requested_at: DateTime<Utc>,
    pub resolved_at: Option<DateTime<Utc>>,
    pub resolved_by: Option<Uuid>,
    pub resolution_note: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ApprovalNoteInput {
    #[serde(alias = "note")]
    pub resolution_note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApprovalResolveInput {
    pub status: String,
    #[serde(alias = "note")]
    pub resolution_note: Option<String>,
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentFlowSettings {
    #[serde(default = "default_true")]
    pub runtime_pairing_enabled: bool,
    #[serde(default = "default_timeout")]
    pub execution_timeout_default: i32,
    #[serde(default = "default_output_limit_mb")]
    pub output_limit_mb_default: i32,
    #[serde(default = "default_max_steps")]
    pub max_steps_per_workflow: i32,
    #[serde(default = "default_max_retries")]
    pub max_retries_default: i32,
    #[serde(default = "default_retention_days")]
    pub artifact_retention_days: i32,
}

fn default_output_limit_mb() -> i32 {
    10
}

fn default_max_steps() -> i32 {
    50
}

fn default_max_retries() -> i32 {
    3
}

fn default_retention_days() -> i32 {
    30
}

impl Default for AgentFlowSettings {
    fn default() -> Self {
        Self {
            runtime_pairing_enabled: true,
            execution_timeout_default: 300,
            output_limit_mb_default: 10,
            max_steps_per_workflow: 50,
            max_retries_default: 3,
            artifact_retention_days: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentFlowSettingsPatch {
    pub runtime_pairing_enabled: Option<bool>,
    pub execution_timeout_default: Option<i32>,
    pub output_limit_mb_default: Option<i32>,
    pub max_steps_per_workflow: Option<i32>,
    pub max_retries_default: Option<i32>,
    pub artifact_retention_days: Option<i32>,
}

// ---------------------------------------------------------------------------
// Runtime commands
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct RuntimeCommand {
    pub id: Uuid,
    pub runtime_id: Uuid,
    pub step_id: Uuid,
    pub command_type: String,
    pub payload_json: Value,
    pub status: String,
    pub result_json: Option<Value>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuntimeCommandInput {
    pub runtime_id: Uuid,
    pub step_id: Uuid,
    #[serde(default = "default_command_type")]
    pub command_type: String,
    #[serde(default = "empty_object", alias = "payload")]
    pub payload_json: Value,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RuntimeCommandUpdate {
    pub status: Option<String>,
    #[serde(alias = "result")]
    pub result_json: Option<Value>,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// Runs & Realtime Events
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

#[derive(Debug, Clone, Serialize)]
pub struct RunWithDetails {
    #[serde(flatten)]
    pub run: Run,
    pub steps: Vec<RunStep>,
    pub approvals: Vec<Approval>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workflow: Option<Workflow>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RunResumeInput {
    pub step_id: String,
    pub approved: bool,
    #[serde(alias = "note")]
    pub resolution_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub run_id: String,
    pub timestamp: DateTime<Utc>,
    pub data: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct RunEventsTicketRequest {
    #[serde(default)]
    pub run_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunEventsTicketResponse {
    pub ticket: String,
    pub expires_in: i64,
    pub expires_at: DateTime<Utc>,
    pub ws_url: String,
    pub sse_url: String,
}
