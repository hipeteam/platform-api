//! sqlx repository functions for the AgentFlow tables.

use super::model::*;
use sqlx::PgPool;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Agents
// ---------------------------------------------------------------------------

pub async fn create_agent(pool: &PgPool, input: &AgentInput) -> Result<Agent, sqlx::Error> {
    sqlx::query_as::<_, Agent>(
        "INSERT INTO agentflow_agents \
         (name, description, role, engine, provider_id, model, system_instructions, \
          capabilities_json, permissions_json, workspace_permissions_json, timeout_seconds, retry_policy_json, enabled, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,NOW(),NOW()) RETURNING *",
    )
    .bind(&input.name)
    .bind(&input.description)
    .bind(&input.role)
    .bind(&input.engine)
    .bind(input.provider_id)
    .bind(&input.model)
    .bind(&input.system_instructions)
    .bind(&input.capabilities)
    .bind(&input.permissions)
    .bind(&input.workspace_permissions)
    .bind(input.timeout_seconds)
    .bind(&input.retry_policy)
    .bind(input.enabled)
    .fetch_one(pool)
    .await
}

pub async fn list_agents(pool: &PgPool) -> Result<Vec<Agent>, sqlx::Error> {
    sqlx::query_as::<_, Agent>("SELECT * FROM agentflow_agents ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_agent(pool: &PgPool, id: Uuid) -> Result<Option<Agent>, sqlx::Error> {
    sqlx::query_as::<_, Agent>("SELECT * FROM agentflow_agents WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_agent(
    pool: &PgPool,
    id: Uuid,
    input: &AgentInput,
) -> Result<Option<Agent>, sqlx::Error> {
    sqlx::query_as::<_, Agent>(
        "UPDATE agentflow_agents SET \
         name=$2, description=$3, role=$4, engine=$5, provider_id=$6, model=$7, system_instructions=$8, \
         capabilities_json=$9, permissions_json=$10, workspace_permissions_json=$11, timeout_seconds=$12, \
         retry_policy_json=$13, enabled=$14, updated_at=NOW() WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.description)
    .bind(&input.role)
    .bind(&input.engine)
    .bind(input.provider_id)
    .bind(&input.model)
    .bind(&input.system_instructions)
    .bind(&input.capabilities)
    .bind(&input.permissions)
    .bind(&input.workspace_permissions)
    .bind(input.timeout_seconds)
    .bind(&input.retry_policy)
    .bind(input.enabled)
    .fetch_optional(pool)
    .await
}

pub async fn delete_agent(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_agents WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Workflows
// ---------------------------------------------------------------------------

pub async fn create_workflow(
    pool: &PgPool,
    input: &WorkflowInput,
) -> Result<Workflow, sqlx::Error> {
    sqlx::query_as::<_, Workflow>(
        "INSERT INTO agentflow_workflows (name, mode, definition_json, created_at, updated_at) \
         VALUES ($1,$2,$3,NOW(),NOW()) RETURNING *",
    )
    .bind(&input.name)
    .bind(&input.mode)
    .bind(&input.definition)
    .fetch_one(pool)
    .await
}

pub async fn list_workflows(pool: &PgPool) -> Result<Vec<Workflow>, sqlx::Error> {
    sqlx::query_as::<_, Workflow>("SELECT * FROM agentflow_workflows ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_workflow(pool: &PgPool, id: Uuid) -> Result<Option<Workflow>, sqlx::Error> {
    sqlx::query_as::<_, Workflow>("SELECT * FROM agentflow_workflows WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_workflow(
    pool: &PgPool,
    id: Uuid,
    input: &WorkflowInput,
) -> Result<Option<Workflow>, sqlx::Error> {
    sqlx::query_as::<_, Workflow>(
        "UPDATE agentflow_workflows SET name=$2, mode=$3, definition_json=$4, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.mode)
    .bind(&input.definition)
    .fetch_optional(pool)
    .await
}

pub async fn delete_workflow(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_workflows WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Providers
// ---------------------------------------------------------------------------

pub async fn create_provider(
    pool: &PgPool,
    input: &AfProviderInput,
) -> Result<AfProvider, sqlx::Error> {
    sqlx::query_as::<_, AfProvider>(
        "INSERT INTO agentflow_providers (name, \"type\", config_schema_json, enabled, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,NOW(),NOW()) RETURNING *",
    )
    .bind(&input.name)
    .bind(&input.type_)
    .bind(&input.config_schema)
    .bind(input.enabled)
    .fetch_one(pool)
    .await
}

pub async fn list_providers(pool: &PgPool) -> Result<Vec<AfProvider>, sqlx::Error> {
    sqlx::query_as::<_, AfProvider>("SELECT * FROM agentflow_providers ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_provider(pool: &PgPool, id: Uuid) -> Result<Option<AfProvider>, sqlx::Error> {
    sqlx::query_as::<_, AfProvider>("SELECT * FROM agentflow_providers WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_provider(
    pool: &PgPool,
    id: Uuid,
    input: &AfProviderInput,
) -> Result<Option<AfProvider>, sqlx::Error> {
    sqlx::query_as::<_, AfProvider>(
        "UPDATE agentflow_providers SET name=$2, \"type\"=$3, config_schema_json=$4, enabled=$5, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.type_)
    .bind(&input.config_schema)
    .bind(input.enabled)
    .fetch_optional(pool)
    .await
}

pub async fn delete_provider(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_providers WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

pub async fn create_workspace(
    pool: &PgPool,
    input: &WorkspaceInput,
) -> Result<Workspace, sqlx::Error> {
    sqlx::query_as::<_, Workspace>(
        "INSERT INTO agentflow_workspaces \
         (runtime_id, name, path, git_remote, default_branch, is_active, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,NOW(),NOW()) RETURNING *",
    )
    .bind(input.runtime_id)
    .bind(&input.name)
    .bind(&input.path)
    .bind(&input.git_remote)
    .bind(&input.default_branch)
    .bind(input.is_active)
    .fetch_one(pool)
    .await
}

pub async fn list_workspaces(pool: &PgPool) -> Result<Vec<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>("SELECT * FROM agentflow_workspaces ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_workspace(pool: &PgPool, id: Uuid) -> Result<Option<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>("SELECT * FROM agentflow_workspaces WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_workspace(
    pool: &PgPool,
    id: Uuid,
    input: &WorkspaceInput,
) -> Result<Option<Workspace>, sqlx::Error> {
    sqlx::query_as::<_, Workspace>(
        "UPDATE agentflow_workspaces SET \
         runtime_id=$2, name=$3, path=$4, git_remote=$5, default_branch=$6, is_active=$7, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(input.runtime_id)
    .bind(&input.name)
    .bind(&input.path)
    .bind(&input.git_remote)
    .bind(&input.default_branch)
    .bind(input.is_active)
    .fetch_optional(pool)
    .await
}

pub async fn delete_workspace(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_workspaces WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// MCP servers
// ---------------------------------------------------------------------------

pub async fn create_mcp(pool: &PgPool, input: &McpServerInput) -> Result<McpServer, sqlx::Error> {
    sqlx::query_as::<_, McpServer>(
        "INSERT INTO agentflow_mcp_servers \
         (name, transport, config_json, enabled, allowed_tools_json, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,NOW(),NOW()) RETURNING *",
    )
    .bind(&input.name)
    .bind(&input.transport)
    .bind(&input.config)
    .bind(input.enabled)
    .bind(&input.allowed_tools)
    .fetch_one(pool)
    .await
}

pub async fn list_mcp(pool: &PgPool) -> Result<Vec<McpServer>, sqlx::Error> {
    sqlx::query_as::<_, McpServer>("SELECT * FROM agentflow_mcp_servers ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_mcp(pool: &PgPool, id: Uuid) -> Result<Option<McpServer>, sqlx::Error> {
    sqlx::query_as::<_, McpServer>("SELECT * FROM agentflow_mcp_servers WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_mcp(
    pool: &PgPool,
    id: Uuid,
    input: &McpServerInput,
) -> Result<Option<McpServer>, sqlx::Error> {
    sqlx::query_as::<_, McpServer>(
        "UPDATE agentflow_mcp_servers SET \
         name=$2, transport=$3, config_json=$4, enabled=$5, allowed_tools_json=$6, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.transport)
    .bind(&input.config)
    .bind(input.enabled)
    .bind(&input.allowed_tools)
    .fetch_optional(pool)
    .await
}

pub async fn delete_mcp(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_mcp_servers WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Skills
// ---------------------------------------------------------------------------

pub async fn create_skill(pool: &PgPool, input: &SkillInput) -> Result<Skill, sqlx::Error> {
    sqlx::query_as::<_, Skill>(
        "INSERT INTO agentflow_skills \
         (name, description, version, config_json, permissions_json, enabled, source_path, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,NOW(),NOW()) RETURNING *",
    )
    .bind(&input.name)
    .bind(&input.description)
    .bind(&input.version)
    .bind(&input.config)
    .bind(&input.permissions)
    .bind(input.enabled)
    .bind(&input.source_path)
    .fetch_one(pool)
    .await
}

pub async fn list_skills(pool: &PgPool) -> Result<Vec<Skill>, sqlx::Error> {
    sqlx::query_as::<_, Skill>("SELECT * FROM agentflow_skills ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_skill(pool: &PgPool, id: Uuid) -> Result<Option<Skill>, sqlx::Error> {
    sqlx::query_as::<_, Skill>("SELECT * FROM agentflow_skills WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_skill(
    pool: &PgPool,
    id: Uuid,
    input: &SkillInput,
) -> Result<Option<Skill>, sqlx::Error> {
    sqlx::query_as::<_, Skill>(
        "UPDATE agentflow_skills SET \
         name=$2, description=$3, version=$4, config_json=$5, permissions_json=$6, enabled=$7, source_path=$8, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.description)
    .bind(&input.version)
    .bind(&input.config)
    .bind(&input.permissions)
    .bind(input.enabled)
    .bind(&input.source_path)
    .fetch_optional(pool)
    .await
}

pub async fn delete_skill(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_skills WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

pub async fn create_run(pool: &PgPool, input: &RunInput) -> Result<Run, sqlx::Error> {
    sqlx::query_as::<_, Run>(
        "INSERT INTO agentflow_runs \
         (workflow_id, runtime_id, workspace_id, status, input_artifact_ref, created_at, updated_at) \
         VALUES ($1,$2,$3,'pending',$4,NOW(),NOW()) RETURNING *",
    )
    .bind(input.workflow_id)
    .bind(input.runtime_id)
    .bind(input.workspace_id)
    .bind(&input.input_artifact_ref)
    .fetch_one(pool)
    .await
}

pub async fn list_runs(pool: &PgPool, workflow_id: Option<Uuid>) -> Result<Vec<Run>, sqlx::Error> {
    match workflow_id {
        Some(wf) => {
            sqlx::query_as::<_, Run>(
                "SELECT * FROM agentflow_runs WHERE workflow_id = $1 ORDER BY created_at DESC",
            )
            .bind(wf)
            .fetch_all(pool)
            .await
        }
        None => {
            sqlx::query_as::<_, Run>("SELECT * FROM agentflow_runs ORDER BY created_at DESC")
                .fetch_all(pool)
                .await
        }
    }
}

pub async fn get_run(pool: &PgPool, id: Uuid) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as::<_, Run>("SELECT * FROM agentflow_runs WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn list_run_steps(pool: &PgPool, run_id: Uuid) -> Result<Vec<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "SELECT * FROM agentflow_run_steps WHERE run_id = $1 ORDER BY retry_count ASC, step_id ASC",
    )
    .bind(run_id)
    .fetch_all(pool)
    .await
}

/// Transition a run to a new status (used by start/cancel/retry).
pub async fn set_run_status(
    pool: &PgPool,
    id: Uuid,
    status: &str,
) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as::<_, Run>(
        "UPDATE agentflow_runs SET status = $2, \
         completed_at = CASE WHEN $2 IN ('succeeded','failed','cancelled') THEN NOW() ELSE completed_at END, \
         updated_at = NOW() WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(status)
    .fetch_optional(pool)
    .await
}
