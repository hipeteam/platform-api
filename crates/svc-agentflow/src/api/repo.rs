//! sqlx repository functions for the AgentFlow tables.

use super::model::*;
use core_auth::hash_token_sha256;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const RUNTIME_COLS: &str = "id, name, status, last_heartbeat, created_at, updated_at";
const RUNTIME_CMD_COLS: &str =
    "id, runtime_id, step_id, command_type, payload_json, status::text AS status, result_json, error, created_at, started_at, completed_at";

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

pub async fn patch_agent(
    pool: &PgPool,
    id: Uuid,
    patch: &AgentPatch,
) -> Result<Option<Agent>, sqlx::Error> {
    let Some(existing) = get_agent(pool, id).await? else {
        return Ok(None);
    };
    let merged = AgentInput {
        name: patch.name.clone().unwrap_or(existing.name),
        description: patch.description.clone().unwrap_or(existing.description),
        role: patch.role.clone().unwrap_or(existing.role),
        engine: patch.engine.clone().unwrap_or(existing.engine),
        provider_id: patch.provider_id.unwrap_or(existing.provider_id),
        model: patch.model.clone().unwrap_or(existing.model),
        system_instructions: patch
            .system_instructions
            .clone()
            .unwrap_or(existing.system_instructions),
        capabilities: patch
            .capabilities
            .clone()
            .unwrap_or(existing.capabilities_json),
        permissions: patch
            .permissions
            .clone()
            .unwrap_or(existing.permissions_json),
        workspace_permissions: patch
            .workspace_permissions
            .clone()
            .unwrap_or(existing.workspace_permissions_json),
        timeout_seconds: patch.timeout_seconds.unwrap_or(existing.timeout_seconds),
        retry_policy: patch
            .retry_policy
            .clone()
            .unwrap_or(existing.retry_policy_json),
        enabled: patch.enabled.unwrap_or(existing.enabled),
    };
    update_agent(pool, id, &merged).await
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

pub async fn patch_workflow(
    pool: &PgPool,
    id: Uuid,
    patch: &WorkflowPatch,
) -> Result<Option<Workflow>, sqlx::Error> {
    let Some(existing) = get_workflow(pool, id).await? else {
        return Ok(None);
    };
    let merged = WorkflowInput {
        name: patch.name.clone().unwrap_or(existing.name),
        mode: patch.mode.clone().unwrap_or(existing.mode),
        definition: patch.definition.clone().unwrap_or(existing.definition_json),
    };
    update_workflow(pool, id, &merged).await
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

pub async fn patch_provider(
    pool: &PgPool,
    id: Uuid,
    patch: &AfProviderPatch,
) -> Result<Option<AfProvider>, sqlx::Error> {
    let Some(existing) = get_provider(pool, id).await? else {
        return Ok(None);
    };
    let merged = AfProviderInput {
        name: patch.name.clone().unwrap_or(existing.name),
        type_: patch.type_.clone().unwrap_or(existing.type_),
        config_schema: patch
            .config_schema
            .clone()
            .unwrap_or(existing.config_schema_json),
        enabled: patch.enabled.unwrap_or(existing.enabled),
    };
    update_provider(pool, id, &merged).await
}

pub async fn delete_provider(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_providers WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

/// Ensure the default "AI Hub" provider exists. Idempotent: calling multiple
/// times creates at most one record.
pub async fn ensure_default_ai_hub_provider(
    pool: &PgPool,
) -> Result<Option<AfProvider>, sqlx::Error> {
    sqlx::query(
        "INSERT INTO agentflow_providers (name, \"type\", config_schema_json, enabled) \
         VALUES ('AI Hub', 'ai-hub', '{}'::jsonb, TRUE) \
         ON CONFLICT (name) DO NOTHING",
    )
    .execute(pool)
    .await?;
    let provider = sqlx::query_as::<_, AfProvider>(
        "SELECT * FROM agentflow_providers WHERE \"type\" = 'ai-hub' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(provider)
}

// ---------------------------------------------------------------------------
// Runtimes
// ---------------------------------------------------------------------------

pub async fn create_runtime(
    pool: &PgPool,
    input: &RuntimeInput,
) -> Result<(Runtime, String), sqlx::Error> {
    let raw_token = input
        .pairing_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let token_hash = hash_token_sha256(&raw_token);
    let status = input
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("disconnected");
    let sql = format!(
        "INSERT INTO agentflow_runtimes \
         (name, pairing_token_hash, status, last_heartbeat, created_at, updated_at) \
         VALUES ($1,$2,$3,CASE WHEN $3 = 'connected' THEN NOW() ELSE NULL END,NOW(),NOW()) \
         RETURNING {RUNTIME_COLS}"
    );
    let runtime = sqlx::query_as::<_, Runtime>(&sql)
        .bind(input.name.trim())
        .bind(token_hash)
        .bind(status)
        .fetch_one(pool)
        .await?;
    Ok((runtime, raw_token))
}

pub async fn list_runtimes(pool: &PgPool) -> Result<Vec<Runtime>, sqlx::Error> {
    let sql = format!("SELECT {RUNTIME_COLS} FROM agentflow_runtimes ORDER BY updated_at DESC");
    sqlx::query_as::<_, Runtime>(&sql).fetch_all(pool).await
}

pub async fn get_runtime(pool: &PgPool, id: Uuid) -> Result<Option<Runtime>, sqlx::Error> {
    let sql = format!("SELECT {RUNTIME_COLS} FROM agentflow_runtimes WHERE id = $1");
    sqlx::query_as::<_, Runtime>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn get_latest_runtime(pool: &PgPool) -> Result<Option<Runtime>, sqlx::Error> {
    let sql =
        format!("SELECT {RUNTIME_COLS} FROM agentflow_runtimes ORDER BY updated_at DESC LIMIT 1");
    sqlx::query_as::<_, Runtime>(&sql)
        .fetch_optional(pool)
        .await
}

pub async fn ensure_default_runtime(pool: &PgPool) -> Result<Runtime, sqlx::Error> {
    if let Some(rt) = get_latest_runtime(pool).await? {
        return Ok(rt);
    }
    let (runtime, _raw_token) = create_runtime(
        pool,
        &RuntimeInput {
            name: "local-windows".to_string(),
            status: Some("disconnected".to_string()),
            pairing_token: None,
        },
    )
    .await?;
    Ok(runtime)
}

pub async fn update_runtime(
    pool: &PgPool,
    id: Uuid,
    patch: &RuntimePatch,
) -> Result<Option<Runtime>, sqlx::Error> {
    let Some(existing) = get_runtime(pool, id).await? else {
        return Ok(None);
    };
    let name = patch.name.clone().unwrap_or(existing.name);
    let status = patch.status.clone().unwrap_or(existing.status);
    let last_heartbeat = patch.last_heartbeat.or(existing.last_heartbeat);
    let sql = format!(
        "UPDATE agentflow_runtimes SET name=$2, status=$3, last_heartbeat=$4, updated_at=NOW() \
         WHERE id=$1 RETURNING {RUNTIME_COLS}"
    );
    sqlx::query_as::<_, Runtime>(&sql)
        .bind(id)
        .bind(name)
        .bind(status)
        .bind(last_heartbeat)
        .fetch_optional(pool)
        .await
}

pub async fn delete_runtime(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_runtimes WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Worktrees (Phase 6)
// ---------------------------------------------------------------------------

pub async fn create_worktree(
    pool: &PgPool,
    input: &WorktreeInput,
) -> Result<Worktree, sqlx::Error> {
    sqlx::query_as::<_, Worktree>(
        "INSERT INTO agentflow_worktrees \
         (runtime_id, repo_path, worktree_path, branch, slug, status, dirty, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,'active',FALSE,NOW(),NOW()) RETURNING *",
    )
    .bind(input.runtime_id)
    .bind(&input.repo_path)
    .bind(&input.worktree_path)
    .bind(&input.branch)
    .bind(&input.slug)
    .fetch_one(pool)
    .await
}

pub async fn list_worktrees(pool: &PgPool) -> Result<Vec<Worktree>, sqlx::Error> {
    sqlx::query_as::<_, Worktree>("SELECT * FROM agentflow_worktrees ORDER BY created_at DESC")
        .fetch_all(pool)
        .await
}

pub async fn get_worktree(pool: &PgPool, id: Uuid) -> Result<Option<Worktree>, sqlx::Error> {
    sqlx::query_as::<_, Worktree>("SELECT * FROM agentflow_worktrees WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_worktree(
    pool: &PgPool,
    id: Uuid,
    input: &WorktreeInput,
) -> Result<Option<Worktree>, sqlx::Error> {
    sqlx::query_as::<_, Worktree>(
        "UPDATE agentflow_worktrees SET \
         repo_path=$3, worktree_path=$4, branch=$5, slug=$6, updated_at=NOW() \
         WHERE id=$1 AND runtime_id=$2 RETURNING *",
    )
    .bind(id)
    .bind(input.runtime_id)
    .bind(&input.repo_path)
    .bind(&input.worktree_path)
    .bind(&input.branch)
    .bind(&input.slug)
    .fetch_optional(pool)
    .await
}

pub async fn delete_worktree(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_worktrees WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

pub async fn set_worktree_dirty(
    pool: &PgPool,
    id: Uuid,
    dirty: bool,
) -> Result<Option<Worktree>, sqlx::Error> {
    sqlx::query_as::<_, Worktree>(
        "UPDATE agentflow_worktrees SET dirty = $2, updated_at = NOW() WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(dirty)
    .fetch_optional(pool)
    .await
}

pub async fn create_review_bundle(
    pool: &PgPool,
    worktree_id: Uuid,
    markdown: &str,
    bytes: usize,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "INSERT INTO agentflow_review_bundles (worktree_id, markdown, bytes) \
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(worktree_id)
    .bind(markdown)
    .bind(bytes as i64)
    .fetch_one(pool)
    .await
}

pub async fn create_worktree_action(
    pool: &PgPool,
    worktree_id: Uuid,
    kind: &str,
    args: &Value,
    timeout_secs: u32,
) -> Result<Option<WorktreeAction>, sqlx::Error> {
    sqlx::query_as::<_, WorktreeAction>(
        "INSERT INTO agentflow_worktree_actions \
         (runtime_id, worktree_id, kind, worktree_path, args_json, timeout_secs) \
         SELECT runtime_id, id, $2, worktree_path, $3, $4 \
         FROM agentflow_worktrees WHERE id = $1 AND status = 'active' \
         RETURNING id, runtime_id, worktree_id, kind, status, args_json, result_json, error, \
                   created_at, started_at, completed_at",
    )
    .bind(worktree_id)
    .bind(kind)
    .bind(args)
    .bind(i32::try_from(timeout_secs).unwrap_or(300))
    .fetch_optional(pool)
    .await
}

pub async fn get_worktree_action(
    pool: &PgPool,
    worktree_id: Uuid,
    action_id: Uuid,
) -> Result<Option<WorktreeAction>, sqlx::Error> {
    sqlx::query_as::<_, WorktreeAction>(
        "SELECT id, runtime_id, worktree_id, kind, status, args_json, result_json, error, \
                created_at, started_at, completed_at \
         FROM agentflow_worktree_actions WHERE worktree_id = $1 AND id = $2",
    )
    .bind(worktree_id)
    .bind(action_id)
    .fetch_optional(pool)
    .await
}

pub async fn get_worktree_action_by_id(
    pool: &PgPool,
    action_id: Uuid,
) -> Result<Option<WorktreeAction>, sqlx::Error> {
    sqlx::query_as::<_, WorktreeAction>(
        "SELECT id, runtime_id, worktree_id, kind, status, args_json, result_json, error, \
                created_at, started_at, completed_at \
         FROM agentflow_worktree_actions WHERE id = $1",
    )
    .bind(action_id)
    .fetch_optional(pool)
    .await
}

pub async fn set_worktree_verify_result(
    pool: &PgPool,
    worktree_id: Uuid,
    status: &str,
    result: &Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE agentflow_worktrees SET verify_status = $2, verify_result_json = $3, \
                verify_updated_at = NOW(), updated_at = NOW() WHERE id = $1",
    )
    .bind(worktree_id)
    .bind(status)
    .bind(result)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn complete_worktree_action(
    pool: &PgPool,
    action_id: Uuid,
    runtime_id: Uuid,
    succeeded: bool,
    result: Option<&Value>,
    error: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let status = if succeeded { "succeeded" } else { "failed" };
    let update = sqlx::query(
        "UPDATE agentflow_worktree_actions SET status = $3, result_json = $4, error = $5, \
                completed_at = NOW(), lease_expires_at = NULL \
         WHERE id = $1 AND runtime_id = $2 AND claimed_by = $2 AND status = 'running'",
    )
    .bind(action_id)
    .bind(runtime_id)
    .bind(status)
    .bind(result)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(update.rows_affected() == 1)
}

pub async fn claim_worktree_actions(
    pool: &PgPool,
    runtime_id: Uuid,
    max: u8,
    lease: std::time::Duration,
) -> Result<Vec<af_protocol::WorktreeAction>, sqlx::Error> {
    #[derive(sqlx::FromRow)]
    struct ClaimedAction {
        id: Uuid,
        runtime_id: Uuid,
        worktree_id: Uuid,
        kind: String,
        worktree_path: String,
        args_json: Value,
        timeout_secs: i32,
    }

    let rows = sqlx::query_as::<_, ClaimedAction>(
        "WITH candidates AS ( \
             SELECT id FROM agentflow_worktree_actions \
             WHERE runtime_id = $1 AND (status = 'pending' OR \
                 (status = 'running' AND lease_expires_at < NOW())) \
             ORDER BY created_at FOR UPDATE SKIP LOCKED LIMIT $2 \
         ), claimed AS ( \
             UPDATE agentflow_worktree_actions AS action \
             SET status = 'running', claimed_by = $1, \
                 lease_expires_at = NOW() + ($3 * INTERVAL '1 second'), \
                 started_at = COALESCE(started_at, NOW()) \
             FROM candidates WHERE action.id = candidates.id \
             RETURNING action.id, action.runtime_id, action.worktree_id, action.kind, \
                       action.worktree_path, action.args_json, action.timeout_secs \
         ) \
         SELECT id, runtime_id, worktree_id, kind, worktree_path, args_json, timeout_secs \
         FROM claimed ORDER BY id",
    )
    .bind(runtime_id)
    .bind(i64::from(max))
    .bind(lease.as_secs() as i64)
    .fetch_all(pool)
    .await?;

    rows.into_iter()
        .map(|row| {
            let kind = match row.kind.as_str() {
                "verify" => af_protocol::WorktreeActionKind::Verify,
                "build_review_bundle" => af_protocol::WorktreeActionKind::BuildReviewBundle,
                "open_ide" => af_protocol::WorktreeActionKind::OpenIde,
                _ => return Err(sqlx::Error::Protocol("invalid worktree action kind".into())),
            };
            Ok(af_protocol::WorktreeAction {
                id: row.id,
                runtime_id: row.runtime_id,
                worktree_id: row.worktree_id,
                kind,
                worktree_path: row.worktree_path,
                args: row.args_json,
                timeout_secs: u32::try_from(row.timeout_secs).unwrap_or(300),
            })
        })
        .collect()
}

pub async fn heartbeat_runtime(
    pool: &PgPool,
    id: Uuid,
    status: Option<&str>,
) -> Result<Option<Runtime>, sqlx::Error> {
    let next_status = status.unwrap_or("connected");
    let sql = format!(
        "UPDATE agentflow_runtimes SET status=$2, last_heartbeat=NOW(), updated_at=NOW() \
         WHERE id=$1 RETURNING {RUNTIME_COLS}"
    );
    sqlx::query_as::<_, Runtime>(&sql)
        .bind(id)
        .bind(next_status)
        .fetch_optional(pool)
        .await
}

pub async fn pair_runtime_by_id(
    pool: &PgPool,
    id: Uuid,
    pairing_token: Option<&str>,
) -> Result<Option<(Runtime, String)>, sqlx::Error> {
    let raw_token = pairing_token
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let token_hash = hash_token_sha256(&raw_token);
    let sql = format!(
        "UPDATE agentflow_runtimes \
         SET pairing_token_hash=$2, status='connected', last_heartbeat=NOW(), updated_at=NOW() \
         WHERE id=$1 RETURNING {RUNTIME_COLS}"
    );
    let runtime = sqlx::query_as::<_, Runtime>(&sql)
        .bind(id)
        .bind(token_hash)
        .fetch_optional(pool)
        .await?;
    Ok(runtime.map(|runtime| (runtime, raw_token)))
}

pub async fn pair_or_create_runtime(
    pool: &PgPool,
    name: &str,
    pairing_token: Option<&str>,
) -> Result<(Runtime, String), sqlx::Error> {
    let trimmed = if name.trim().is_empty() {
        "local-windows"
    } else {
        name.trim()
    };
    let existing = sqlx::query_as::<_, Runtime>(&format!(
        "SELECT {RUNTIME_COLS} FROM agentflow_runtimes WHERE name = $1 ORDER BY updated_at DESC LIMIT 1"
    ))
    .bind(trimmed)
    .fetch_optional(pool)
    .await?;

    if let Some(rt) = existing {
        if let Some(updated) = pair_runtime_by_id(pool, rt.id, pairing_token).await? {
            return Ok(updated);
        }
    }

    create_runtime(
        pool,
        &RuntimeInput {
            name: trimmed.to_string(),
            status: Some("connected".to_string()),
            pairing_token: pairing_token.map(ToString::to_string),
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

pub async fn create_workspace(
    pool: &PgPool,
    input: &WorkspaceInput,
) -> Result<Workspace, sqlx::Error> {
    let runtime_id = match input.runtime_id {
        Some(id) => id,
        None => ensure_default_runtime(pool).await?.id,
    };
    sqlx::query_as::<_, Workspace>(
        "INSERT INTO agentflow_workspaces \
         (runtime_id, name, path, git_remote, default_branch, is_active, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,NOW(),NOW()) RETURNING *",
    )
    .bind(runtime_id)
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
    let Some(existing) = get_workspace(pool, id).await? else {
        return Ok(None);
    };
    let runtime_id = input.runtime_id.unwrap_or(existing.runtime_id);
    sqlx::query_as::<_, Workspace>(
        "UPDATE agentflow_workspaces SET \
         runtime_id=$2, name=$3, path=$4, git_remote=$5, default_branch=$6, is_active=$7, updated_at=NOW() \
         WHERE id=$1 RETURNING *",
    )
    .bind(id)
    .bind(runtime_id)
    .bind(&input.name)
    .bind(&input.path)
    .bind(&input.git_remote)
    .bind(&input.default_branch)
    .bind(input.is_active)
    .fetch_optional(pool)
    .await
}

pub async fn patch_workspace(
    pool: &PgPool,
    id: Uuid,
    patch: &WorkspacePatch,
) -> Result<Option<Workspace>, sqlx::Error> {
    let Some(existing) = get_workspace(pool, id).await? else {
        return Ok(None);
    };
    let merged = WorkspaceInput {
        runtime_id: Some(patch.runtime_id.unwrap_or(existing.runtime_id)),
        name: patch.name.clone().unwrap_or(existing.name),
        path: patch.path.clone().unwrap_or(existing.path),
        git_remote: patch.git_remote.clone().unwrap_or(existing.git_remote),
        default_branch: patch
            .default_branch
            .clone()
            .unwrap_or(existing.default_branch),
        is_active: patch.is_active.unwrap_or(existing.is_active),
    };
    update_workspace(pool, id, &merged).await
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

pub async fn patch_mcp(
    pool: &PgPool,
    id: Uuid,
    patch: &McpServerPatch,
) -> Result<Option<McpServer>, sqlx::Error> {
    let Some(existing) = get_mcp(pool, id).await? else {
        return Ok(None);
    };
    let merged = McpServerInput {
        name: patch.name.clone().unwrap_or(existing.name),
        transport: patch.transport.clone().unwrap_or(existing.transport),
        config: patch.config.clone().unwrap_or(existing.config_json),
        enabled: patch.enabled.unwrap_or(existing.enabled),
        allowed_tools: patch
            .allowed_tools
            .clone()
            .unwrap_or(existing.allowed_tools_json),
    };
    update_mcp(pool, id, &merged).await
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

pub async fn patch_skill(
    pool: &PgPool,
    id: Uuid,
    patch: &SkillPatch,
) -> Result<Option<Skill>, sqlx::Error> {
    let Some(existing) = get_skill(pool, id).await? else {
        return Ok(None);
    };
    let merged = SkillInput {
        name: patch.name.clone().unwrap_or(existing.name),
        description: patch.description.clone().unwrap_or(existing.description),
        version: patch.version.clone().unwrap_or(existing.version),
        config: patch.config.clone().unwrap_or(existing.config_json),
        permissions: patch
            .permissions
            .clone()
            .unwrap_or(existing.permissions_json),
        enabled: patch.enabled.unwrap_or(existing.enabled),
        source_path: patch.source_path.clone().unwrap_or(existing.source_path),
    };
    update_skill(pool, id, &merged).await
}

pub async fn delete_skill(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_skills WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Approvals
// ---------------------------------------------------------------------------

pub async fn create_approval(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    action: &str,
    risk_level: &str,
) -> Result<Approval, sqlx::Error> {
    sqlx::query_as::<_, Approval>(
        "INSERT INTO agentflow_approvals \
         (run_id, step_id, action, risk_level, status, requested_at) \
         VALUES ($1,$2,$3,$4,'pending',NOW()) RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(action)
    .bind(risk_level)
    .fetch_one(pool)
    .await
}

pub async fn list_approvals(
    pool: &PgPool,
    run_id: Option<Uuid>,
    pending_only: bool,
    status: Option<&str>,
) -> Result<Vec<Approval>, sqlx::Error> {
    let effective_status = if pending_only {
        Some("pending")
    } else {
        status
    };
    sqlx::query_as::<_, Approval>(
        "SELECT * FROM agentflow_approvals \
         WHERE ($1::uuid IS NULL OR run_id = $1) \
           AND ($2::text IS NULL OR status = $2) \
         ORDER BY requested_at DESC",
    )
    .bind(run_id)
    .bind(effective_status)
    .fetch_all(pool)
    .await
}

pub async fn get_approval(pool: &PgPool, id: Uuid) -> Result<Option<Approval>, sqlx::Error> {
    sqlx::query_as::<_, Approval>("SELECT * FROM agentflow_approvals WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn resolve_approval(
    pool: &PgPool,
    id: Uuid,
    status: &str,
    resolved_by: Option<Uuid>,
    resolution_note: Option<&str>,
) -> Result<Option<Approval>, sqlx::Error> {
    sqlx::query_as::<_, Approval>(
        "UPDATE agentflow_approvals \
         SET status = $2, resolved_at = NOW(), resolved_by = $3, resolution_note = $4 \
         WHERE id = $1 AND status = 'pending' RETURNING *",
    )
    .bind(id)
    .bind(status)
    .bind(resolved_by)
    .bind(resolution_note)
    .fetch_optional(pool)
    .await
}

pub async fn resolve_approval_for_step(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    status: &str,
    resolved_by: Option<Uuid>,
    resolution_note: Option<&str>,
) -> Result<Option<Approval>, sqlx::Error> {
    sqlx::query_as::<_, Approval>(
        "UPDATE agentflow_approvals \
         SET status = $3, resolved_at = NOW(), resolved_by = $4, resolution_note = $5 \
         WHERE run_id = $1 AND step_id = $2 AND status = 'pending' RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(status)
    .bind(resolved_by)
    .bind(resolution_note)
    .fetch_optional(pool)
    .await
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct SettingRow {
    key: String,
    value_json: Value,
}

fn unwrap_setting_value(v: &Value) -> &Value {
    v.get("value").unwrap_or(v)
}

fn as_bool(v: &Value) -> Option<bool> {
    unwrap_setting_value(v).as_bool()
}

fn as_i32(v: &Value) -> Option<i32> {
    unwrap_setting_value(v)
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
}

pub async fn get_settings(pool: &PgPool) -> Result<AgentFlowSettings, sqlx::Error> {
    let rows = sqlx::query_as::<_, SettingRow>("SELECT key, value_json FROM agentflow_settings")
        .fetch_all(pool)
        .await?;
    let mut settings = AgentFlowSettings::default();
    for row in rows {
        match row.key.as_str() {
            "runtime_pairing_enabled" => {
                if let Some(v) = as_bool(&row.value_json) {
                    settings.runtime_pairing_enabled = v;
                }
            }
            "execution_timeout_default" => {
                if let Some(v) = as_i32(&row.value_json) {
                    settings.execution_timeout_default = v;
                }
            }
            "output_limit_mb_default" => {
                if let Some(v) = as_i32(&row.value_json) {
                    settings.output_limit_mb_default = v;
                }
            }
            "max_steps_per_workflow" => {
                if let Some(v) = as_i32(&row.value_json) {
                    settings.max_steps_per_workflow = v;
                }
            }
            "max_retries_default" => {
                if let Some(v) = as_i32(&row.value_json) {
                    settings.max_retries_default = v;
                }
            }
            "artifact_retention_days" => {
                if let Some(v) = as_i32(&row.value_json) {
                    settings.artifact_retention_days = v;
                }
            }
            _ => {}
        }
    }
    Ok(settings)
}

async fn upsert_setting_key(pool: &PgPool, key: &str, value: Value) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO agentflow_settings (key, value_json, updated_at) \
         VALUES ($1, $2, NOW()) \
         ON CONFLICT (key) DO UPDATE SET value_json = EXCLUDED.value_json, updated_at = NOW()",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn upsert_settings(
    pool: &PgPool,
    patch: &AgentFlowSettingsPatch,
) -> Result<AgentFlowSettings, sqlx::Error> {
    let mut current = get_settings(pool).await?;
    if let Some(v) = patch.runtime_pairing_enabled {
        current.runtime_pairing_enabled = v;
    }
    if let Some(v) = patch.execution_timeout_default {
        current.execution_timeout_default = v;
    }
    if let Some(v) = patch.output_limit_mb_default {
        current.output_limit_mb_default = v;
    }
    if let Some(v) = patch.max_steps_per_workflow {
        current.max_steps_per_workflow = v;
    }
    if let Some(v) = patch.max_retries_default {
        current.max_retries_default = v;
    }
    if let Some(v) = patch.artifact_retention_days {
        current.artifact_retention_days = v;
    }

    let pairs: [(&str, Value); 6] = [
        (
            "runtime_pairing_enabled",
            Value::Bool(current.runtime_pairing_enabled),
        ),
        (
            "execution_timeout_default",
            Value::from(current.execution_timeout_default),
        ),
        (
            "output_limit_mb_default",
            Value::from(current.output_limit_mb_default),
        ),
        (
            "max_steps_per_workflow",
            Value::from(current.max_steps_per_workflow),
        ),
        (
            "max_retries_default",
            Value::from(current.max_retries_default),
        ),
        (
            "artifact_retention_days",
            Value::from(current.artifact_retention_days),
        ),
    ];
    for (k, v) in pairs {
        upsert_setting_key(pool, k, v).await?;
    }
    Ok(current)
}

// ---------------------------------------------------------------------------
// Runtime commands
// ---------------------------------------------------------------------------

pub fn normalize_runtime_command_status(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "PENDING" => Some("PENDING"),
        "PROCESSING" => Some("PROCESSING"),
        "COMPLETED" => Some("COMPLETED"),
        "FAILED" => Some("FAILED"),
        "CANCELLED" => Some("CANCELLED"),
        _ => None,
    }
}

pub async fn create_runtime_command(
    pool: &PgPool,
    input: &RuntimeCommandInput,
    normalized_status: &str,
) -> Result<RuntimeCommand, sqlx::Error> {
    let sql = format!(
        "INSERT INTO agentflow_runtime_commands \
         (runtime_id, step_id, command_type, payload_json, status, created_at) \
         VALUES ($1,$2,$3,$4,$5::text::runtimecommandstatus,NOW()) \
         RETURNING {RUNTIME_CMD_COLS}"
    );
    sqlx::query_as::<_, RuntimeCommand>(&sql)
        .bind(input.runtime_id)
        .bind(input.step_id)
        .bind(&input.command_type)
        .bind(&input.payload_json)
        .bind(normalized_status)
        .fetch_one(pool)
        .await
}

pub async fn list_runtime_commands(
    pool: &PgPool,
    runtime_id: Option<Uuid>,
    step_id: Option<Uuid>,
    status: Option<&str>,
) -> Result<Vec<RuntimeCommand>, sqlx::Error> {
    let sql = format!(
        "SELECT {RUNTIME_CMD_COLS} FROM agentflow_runtime_commands \
         WHERE ($1::uuid IS NULL OR runtime_id = $1) \
           AND ($2::uuid IS NULL OR step_id = $2) \
           AND ($3::text IS NULL OR UPPER(status::text) = $3::text) \
         ORDER BY created_at DESC"
    );
    sqlx::query_as::<_, RuntimeCommand>(&sql)
        .bind(runtime_id)
        .bind(step_id)
        .bind(status)
        .fetch_all(pool)
        .await
}

pub async fn get_runtime_command(
    pool: &PgPool,
    id: Uuid,
) -> Result<Option<RuntimeCommand>, sqlx::Error> {
    let sql = format!("SELECT {RUNTIME_CMD_COLS} FROM agentflow_runtime_commands WHERE id = $1");
    sqlx::query_as::<_, RuntimeCommand>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn update_runtime_command(
    pool: &PgPool,
    id: Uuid,
    normalized_status: Option<&str>,
    result_json: Option<&Value>,
    error: Option<&str>,
) -> Result<Option<RuntimeCommand>, sqlx::Error> {
    let sql = format!(
        "UPDATE agentflow_runtime_commands SET \
         status = CASE WHEN $2::text IS NOT NULL THEN $2::text::runtimecommandstatus ELSE status END, \
         result_json = COALESCE($3, result_json), \
         error = COALESCE($4, error), \
         started_at = CASE WHEN $2::text = 'PROCESSING' AND started_at IS NULL THEN NOW() ELSE started_at END, \
         completed_at = CASE WHEN $2::text IN ('COMPLETED','FAILED','CANCELLED') AND completed_at IS NULL THEN NOW() ELSE completed_at END \
         WHERE id = $1 \
         RETURNING {RUNTIME_CMD_COLS}"
    );
    sqlx::query_as::<_, RuntimeCommand>(&sql)
        .bind(id)
        .bind(normalized_status)
        .bind(result_json)
        .bind(error)
        .fetch_optional(pool)
        .await
}

pub async fn delete_runtime_command(pool: &PgPool, id: Uuid) -> Result<bool, sqlx::Error> {
    let r = sqlx::query("DELETE FROM agentflow_runtime_commands WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// Runs & run steps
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

/// Transition a run to a new status (used by start/cancel/retry/executor).
pub async fn set_run_status(
    pool: &PgPool,
    id: Uuid,
    status: &str,
) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as::<_, Run>(
        "UPDATE agentflow_runs SET status = $2, \
         completed_at = CASE WHEN $2 IN ('succeeded','completed','failed','cancelled') THEN NOW() ELSE completed_at END, \
         updated_at = NOW() WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .bind(status)
    .fetch_optional(pool)
    .await
}

pub async fn reopen_run_for_retry(pool: &PgPool, id: Uuid) -> Result<Option<Run>, sqlx::Error> {
    sqlx::query_as::<_, Run>(
        "UPDATE agentflow_runs SET status = 'running', current_step_id = NULL, \
         output_artifact_ref = NULL, completed_at = NULL, updated_at = NOW() \
         WHERE id = $1 RETURNING *",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

pub async fn set_run_current_step(
    pool: &PgPool,
    id: Uuid,
    step_id: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE agentflow_runs SET current_step_id = $2, updated_at = NOW() WHERE id = $1")
        .bind(id)
        .bind(step_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn set_run_output(
    pool: &PgPool,
    id: Uuid,
    output_artifact_ref: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE agentflow_runs SET output_artifact_ref = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .bind(output_artifact_ref)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn ensure_run_steps(
    pool: &PgPool,
    run_id: Uuid,
    steps: &[(String, Option<Uuid>)],
) -> Result<Vec<RunStep>, sqlx::Error> {
    let existing = list_run_steps(pool, run_id).await?;
    for (step_id, agent_id) in steps {
        if !existing.iter().any(|s| s.step_id == *step_id) {
            sqlx::query(
                "INSERT INTO agentflow_run_steps (run_id, step_id, agent_id, status, retry_count) \
                 VALUES ($1, $2, $3, 'pending', 0)",
            )
            .bind(run_id)
            .bind(step_id)
            .bind(agent_id)
            .execute(pool)
            .await?;
        }
    }
    list_run_steps(pool, run_id).await
}

pub async fn reset_run_steps_for_retry(
    pool: &PgPool,
    run_id: Uuid,
    steps: &[(String, Option<Uuid>)],
) -> Result<Vec<RunStep>, sqlx::Error> {
    ensure_run_steps(pool, run_id, steps).await?;
    sqlx::query(
        "UPDATE agentflow_run_steps SET status = 'pending', error_summary = NULL, \
         output_artifact_ref = NULL, started_at = NULL, completed_at = NULL, \
         retry_count = retry_count + 1 \
         WHERE run_id = $1",
    )
    .bind(run_id)
    .execute(pool)
    .await?;
    list_run_steps(pool, run_id).await
}

pub async fn mark_step_running(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    input_artifact_ref: Option<&str>,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET status = 'running', started_at = COALESCE(started_at, NOW()), \
             input_artifact_ref = COALESCE($3, input_artifact_ref), error_summary = NULL \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(input_artifact_ref)
    .fetch_optional(pool)
    .await
}

pub async fn mark_step_waiting_approval(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps SET status = 'waiting_approval' \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .fetch_optional(pool)
    .await
}

pub async fn mark_step_succeeded(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    output_artifact_ref: Option<&str>,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET status = 'succeeded', output_artifact_ref = $3, completed_at = NOW(), error_summary = NULL \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(output_artifact_ref)
    .fetch_optional(pool)
    .await
}

pub async fn mark_step_failed(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    error_summary: &str,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET status = 'failed', error_summary = $3, completed_at = NOW() \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(error_summary)
    .fetch_optional(pool)
    .await
}

pub async fn mark_step_skipped(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    reason: &str,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET status = 'skipped', error_summary = $3, completed_at = NOW() \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(reason)
    .fetch_optional(pool)
    .await
}

pub async fn mark_step_cancelled(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET status = 'cancelled', completed_at = NOW() \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .fetch_optional(pool)
    .await
}

pub async fn increment_step_retry(
    pool: &PgPool,
    run_id: Uuid,
    step_id: &str,
    error_summary: &str,
) -> Result<Option<RunStep>, sqlx::Error> {
    sqlx::query_as::<_, RunStep>(
        "UPDATE agentflow_run_steps \
         SET retry_count = retry_count + 1, error_summary = $3 \
         WHERE run_id = $1 AND step_id = $2 RETURNING *",
    )
    .bind(run_id)
    .bind(step_id)
    .bind(error_summary)
    .fetch_optional(pool)
    .await
}

pub async fn cancel_active_run_steps(pool: &PgPool, run_id: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE agentflow_run_steps \
         SET status = 'cancelled', completed_at = NOW() \
         WHERE run_id = $1 AND status IN ('pending', 'running', 'waiting_approval')",
    )
    .bind(run_id)
    .execute(pool)
    .await?;
    Ok(())
}
