//! Axum router for the AgentFlow admin API (`/api/admin/agentflow/*`).

use super::model::*;
use super::repo;
use core_auth::AuthService;
use serde::Deserialize;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};

/// Shared state for the AgentFlow admin router.
#[derive(Clone)]
pub struct AgentFlowState {
    pub pool: PgPool,
    pub auth: Arc<AuthService>,
}

impl AgentFlowState {
    pub fn new(pool: PgPool, auth: Arc<AuthService>) -> Self {
        Self { pool, auth }
    }
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(serde_json::json!({ "detail": message.into() })),
    )
        .into_response()
}

fn db_error(err: sqlx::Error) -> Response {
    fail(
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("db error: {err}"),
    )
}

fn not_found() -> Response {
    fail(StatusCode::NOT_FOUND, "Not found")
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get("authorization")?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    if scheme.eq_ignore_ascii_case("bearer") {
        Some(token.trim())
    } else {
        None
    }
}

#[allow(clippy::result_large_err)]
fn require_identity(state: &AgentFlowState, headers: &HeaderMap) -> Result<(), Response> {
    let token =
        bearer_token(headers).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    state
        .auth
        .validate_session_token(token)
        .map(|_| ())
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))
}

#[allow(clippy::result_large_err)]
fn require_admin(state: &AgentFlowState, headers: &HeaderMap) -> Result<(), Response> {
    let token =
        bearer_token(headers).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    let claims = state
        .auth
        .validate_session_token(token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?;
    let is_admin = claims
        .roles
        .iter()
        .any(|role| role == "admin" || role == "owner");
    if !is_admin {
        return Err(fail(StatusCode::FORBIDDEN, "Admin role required"));
    }
    Ok(())
}

/// Generate the standard five CRUD handlers for a resource.
macro_rules! crud_handlers {
    (
        $list:ident, $create:ident, $get:ident, $update:ident, $delete:ident,
        $entity:ty, $input:ty,
        $repo_list:path, $repo_create:path, $repo_get:path, $repo_update:path, $repo_delete:path
    ) => {
        async fn $list(State(state): State<AgentFlowState>, headers: HeaderMap) -> Response {
            if let Err(r) = require_identity(&state, &headers) {
                return r;
            }
            match $repo_list(&state.pool).await {
                Ok(rows) => Json(rows).into_response(),
                Err(e) => db_error(e),
            }
        }

        async fn $create(
            State(state): State<AgentFlowState>,
            headers: HeaderMap,
            Json(body): Json<$input>,
        ) -> Response {
            if let Err(r) = require_admin(&state, &headers) {
                return r;
            }
            match $repo_create(&state.pool, &body).await {
                Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
                Err(e) => db_error(e),
            }
        }

        async fn $get(
            State(state): State<AgentFlowState>,
            headers: HeaderMap,
            Path(id): Path<Uuid>,
        ) -> Response {
            if let Err(r) = require_identity(&state, &headers) {
                return r;
            }
            match $repo_get(&state.pool, id).await {
                Ok(Some(row)) => Json(row).into_response(),
                Ok(None) => not_found(),
                Err(e) => db_error(e),
            }
        }

        async fn $update(
            State(state): State<AgentFlowState>,
            headers: HeaderMap,
            Path(id): Path<Uuid>,
            Json(body): Json<$input>,
        ) -> Response {
            if let Err(r) = require_admin(&state, &headers) {
                return r;
            }
            match $repo_update(&state.pool, id, &body).await {
                Ok(Some(row)) => Json(row).into_response(),
                Ok(None) => not_found(),
                Err(e) => db_error(e),
            }
        }

        async fn $delete(
            State(state): State<AgentFlowState>,
            headers: HeaderMap,
            Path(id): Path<Uuid>,
        ) -> Response {
            if let Err(r) = require_admin(&state, &headers) {
                return r;
            }
            match $repo_delete(&state.pool, id).await {
                Ok(true) => StatusCode::NO_CONTENT.into_response(),
                Ok(false) => not_found(),
                Err(e) => db_error(e),
            }
        }
    };
}

crud_handlers!(
    list_agents,
    create_agent,
    get_agent,
    update_agent,
    delete_agent,
    Agent,
    AgentInput,
    repo::list_agents,
    repo::create_agent,
    repo::get_agent,
    repo::update_agent,
    repo::delete_agent
);

crud_handlers!(
    list_workflows,
    create_workflow,
    get_workflow,
    update_workflow,
    delete_workflow,
    Workflow,
    WorkflowInput,
    repo::list_workflows,
    repo::create_workflow,
    repo::get_workflow,
    repo::update_workflow,
    repo::delete_workflow
);

crud_handlers!(
    list_providers,
    create_provider,
    get_provider,
    update_provider,
    delete_provider,
    AfProvider,
    AfProviderInput,
    repo::list_providers,
    repo::create_provider,
    repo::get_provider,
    repo::update_provider,
    repo::delete_provider
);

crud_handlers!(
    list_workspaces,
    create_workspace,
    get_workspace,
    update_workspace,
    delete_workspace,
    Workspace,
    WorkspaceInput,
    repo::list_workspaces,
    repo::create_workspace,
    repo::get_workspace,
    repo::update_workspace,
    repo::delete_workspace
);

crud_handlers!(
    list_mcp,
    create_mcp,
    get_mcp,
    update_mcp,
    delete_mcp,
    McpServer,
    McpServerInput,
    repo::list_mcp,
    repo::create_mcp,
    repo::get_mcp,
    repo::update_mcp,
    repo::delete_mcp
);

crud_handlers!(
    list_skills,
    create_skill,
    get_skill,
    update_skill,
    delete_skill,
    Skill,
    SkillInput,
    repo::list_skills,
    repo::create_skill,
    repo::get_skill,
    repo::update_skill,
    repo::delete_skill
);

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RunListQuery {
    workflow_id: Option<Uuid>,
}

async fn create_run(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Json(body): Json<RunInput>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers) {
        return r;
    }
    match repo::create_run(&state.pool, &body).await {
        Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
        Err(e) => db_error(e),
    }
}

async fn list_runs(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Query(query): Query<RunListQuery>,
) -> Response {
    if let Err(r) = require_identity(&state, &headers) {
        return r;
    }
    match repo::list_runs(&state.pool, query.workflow_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_run(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    if let Err(r) = require_identity(&state, &headers) {
        return r;
    }
    match repo::get_run(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn run_steps(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    if let Err(r) = require_identity(&state, &headers) {
        return r;
    }
    match repo::list_run_steps(&state.pool, id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn cancel_run(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers) {
        return r;
    }
    match repo::set_run_status(&state.pool, id, "cancelled").await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn start_run(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Response {
    if let Err(r) = require_admin(&state, &headers) {
        return r;
    }
    match repo::set_run_status(&state.pool, id, "running").await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

/// Build the AgentFlow admin router (`/api/admin/agentflow/*`).
pub fn router(state: AgentFlowState) -> Router {
    Router::new()
        .route(
            "/api/admin/agentflow/agents",
            get(list_agents).post(create_agent),
        )
        .route(
            "/api/admin/agentflow/agents/:id",
            get(get_agent).put(update_agent).delete(delete_agent),
        )
        .route(
            "/api/admin/agentflow/workflows",
            get(list_workflows).post(create_workflow),
        )
        .route(
            "/api/admin/agentflow/workflows/:id",
            get(get_workflow)
                .put(update_workflow)
                .delete(delete_workflow),
        )
        .route(
            "/api/admin/agentflow/providers",
            get(list_providers).post(create_provider),
        )
        .route(
            "/api/admin/agentflow/providers/:id",
            get(get_provider)
                .put(update_provider)
                .delete(delete_provider),
        )
        .route(
            "/api/admin/agentflow/workspaces",
            get(list_workspaces).post(create_workspace),
        )
        .route(
            "/api/admin/agentflow/workspaces/:id",
            get(get_workspace)
                .put(update_workspace)
                .delete(delete_workspace),
        )
        .route("/api/admin/agentflow/mcp", get(list_mcp).post(create_mcp))
        .route(
            "/api/admin/agentflow/mcp/:id",
            get(get_mcp).put(update_mcp).delete(delete_mcp),
        )
        .route(
            "/api/admin/agentflow/skills",
            get(list_skills).post(create_skill),
        )
        .route(
            "/api/admin/agentflow/skills/:id",
            get(get_skill).put(update_skill).delete(delete_skill),
        )
        .route("/api/admin/agentflow/runs", get(list_runs).post(create_run))
        .route("/api/admin/agentflow/runs/:id", get(get_run))
        .route("/api/admin/agentflow/runs/:id/steps", get(run_steps))
        .route("/api/admin/agentflow/runs/:id/cancel", post(cancel_run))
        .route("/api/admin/agentflow/runs/:id/start", post(start_run))
        .with_state(state)
}
