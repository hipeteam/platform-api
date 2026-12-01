//! Axum router for the AgentFlow admin API (`/api/admin/agentflow/*`).

use super::command_queue;
use super::executor::{
    self, PgRunPersistence, RunControlRegistry, RunExecutionConfig, RunPersistence,
};
use super::model::*;
use super::repo;
use super::review_bundle;
use af_protocol::{ClaimRequest, CommandOutcome, WorktreeActionKind};
use axum::{
    async_trait,
    body::Bytes,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequestParts, Path, Query, RawQuery, State,
    },
    http::{request::Parts, HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use core_auth::{extract_session_token, AuthService, SessionClaims};
use futures::stream::{self, Stream, StreamExt};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::broadcast;
use uuid::Uuid;

const AGENTFLOW_EVENTS_SCOPE: &str = "agentflow:events";
const AGENTFLOW_RUN_SCOPE_PREFIX: &str = "run:";
const AGENTFLOW_TICKET_TTL_SECS: i64 = 120;

/// Shared state for the AgentFlow admin router.
#[derive(Clone)]
pub struct AgentFlowState {
    pub pool: PgPool,
    pub auth: Arc<AuthService>,
    pub events_tx: broadcast::Sender<RunEvent>,
    pub control: Arc<RunControlRegistry>,
    pub http: reqwest::Client,
}

impl AgentFlowState {
    pub fn new(pool: PgPool, auth: Arc<AuthService>) -> Self {
        let (events_tx, _) = broadcast::channel(512);
        Self {
            pool,
            auth,
            events_tx,
            control: Arc::new(RunControlRegistry::new()),
            http: reqwest::Client::new(),
        }
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<RunEvent> {
        self.events_tx.subscribe()
    }

    pub fn emit_event(&self, event: RunEvent) {
        executor::emit_event(&self.events_tx, event);
    }
}

fn fail(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({ "detail": message.into() }))).into_response()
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

#[allow(clippy::result_large_err)]
fn parse_optional_json<T: DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(T::default());
    }
    serde_json::from_slice(bytes).map_err(|e| {
        fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("Invalid JSON body: {e}"),
        )
    })
}

#[allow(clippy::result_large_err)]
fn require_identity(
    state: &AgentFlowState,
    headers: &HeaderMap,
) -> Result<SessionClaims, Response> {
    let token = extract_session_token(headers)
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Not authenticated"))?;
    state
        .auth
        .validate_session_token(&token)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired token"))
}

#[allow(clippy::result_large_err)]
fn require_admin(state: &AgentFlowState, headers: &HeaderMap) -> Result<SessionClaims, Response> {
    let claims = require_identity(state, headers)?;
    let is_admin = claims
        .roles
        .iter()
        .any(|role| role == "admin" || role == "owner");
    if !is_admin {
        return Err(fail(StatusCode::FORBIDDEN, "Admin role required"));
    }
    Ok(claims)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_realtime_query(raw_query: Option<&str>) -> (Option<String>, HashSet<String>) {
    let mut ticket: Option<String> = None;
    let mut run_ids = HashSet::new();
    let Some(raw) = raw_query else {
        return (ticket, run_ids);
    };

    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (percent_decode(k), percent_decode(v)),
            None => (percent_decode(pair), String::new()),
        };
        match k.as_str() {
            "ticket" => {
                let trimmed = v.trim();
                if !trimmed.is_empty() {
                    ticket = Some(trimmed.to_string());
                }
            }
            "run_ids" | "run_id" => {
                for item in v.split(',') {
                    let trimmed = item.trim();
                    if !trimmed.is_empty() {
                        run_ids.insert(trimmed.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    (ticket, run_ids)
}

#[allow(clippy::result_large_err)]
fn validate_realtime_ticket(
    state: &AgentFlowState,
    ticket: &str,
    requested_run_ids: &HashSet<String>,
) -> Result<HashSet<String>, Response> {
    let claims = state
        .auth
        .validate_session_token(ticket)
        .map_err(|_| fail(StatusCode::UNAUTHORIZED, "Invalid or expired ticket"))?;

    if !claims.scopes.iter().any(|s| s == AGENTFLOW_EVENTS_SCOPE) {
        return Err(fail(
            StatusCode::FORBIDDEN,
            "Ticket lacks agentflow:events scope",
        ));
    }

    let now = Utc::now().timestamp();
    let iat = claims.iat as i64;
    if iat > now + 5 || (now - iat) > AGENTFLOW_TICKET_TTL_SECS {
        return Err(fail(StatusCode::UNAUTHORIZED, "Ticket expired"));
    }

    let scoped_runs: HashSet<String> = claims
        .scopes
        .iter()
        .filter_map(|s| s.strip_prefix(AGENTFLOW_RUN_SCOPE_PREFIX))
        .map(ToString::to_string)
        .collect();

    if scoped_runs.is_empty() {
        return Ok(requested_run_ids.clone());
    }

    if requested_run_ids.is_empty() {
        return Ok(scoped_runs);
    }

    if !requested_run_ids.iter().all(|id| scoped_runs.contains(id)) {
        return Err(fail(
            StatusCode::FORBIDDEN,
            "Ticket is not authorized for one or more requested run_ids",
        ));
    }
    Ok(requested_run_ids.clone())
}

struct IdentityAuth(#[allow(dead_code)] SessionClaims);

#[async_trait]
impl FromRequestParts<AgentFlowState> for IdentityAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AgentFlowState,
    ) -> Result<Self, Self::Rejection> {
        require_identity(state, &parts.headers).map(Self)
    }
}

struct AdminAuth(SessionClaims);

#[async_trait]
impl FromRequestParts<AgentFlowState> for AdminAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AgentFlowState,
    ) -> Result<Self, Self::Rejection> {
        require_admin(state, &parts.headers).map(Self)
    }
}

struct RealtimeAuth {
    run_ids: HashSet<String>,
}

#[async_trait]
impl FromRequestParts<AgentFlowState> for RealtimeAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AgentFlowState,
    ) -> Result<Self, Self::Rejection> {
        let (ticket, requested_run_ids) = parse_realtime_query(parts.uri.query());
        let run_ids = if let Some(t) = ticket {
            validate_realtime_ticket(state, &t, &requested_run_ids)?
        } else {
            require_identity(state, &parts.headers)?;
            requested_run_ids
        };
        Ok(Self { run_ids })
    }
}

/// Generate the standard CRUD handlers supporting both PUT and PATCH with a
/// partial patch payload.
macro_rules! crud_handlers {
    (
        $list:ident, $create:ident, $get:ident, $update:ident, $delete:ident,
        $input:ty, $patch:ty,
        $repo_list:path, $repo_create:path, $repo_get:path, $repo_patch:path, $repo_delete:path
    ) => {
        async fn $list(_auth: IdentityAuth, State(state): State<AgentFlowState>) -> Response {
            match $repo_list(&state.pool).await {
                Ok(rows) => Json(rows).into_response(),
                Err(e) => db_error(e),
            }
        }

        async fn $create(
            _auth: AdminAuth,
            State(state): State<AgentFlowState>,
            Json(body): Json<$input>,
        ) -> Response {
            match $repo_create(&state.pool, &body).await {
                Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
                Err(e) => db_error(e),
            }
        }

        async fn $get(
            _auth: IdentityAuth,
            State(state): State<AgentFlowState>,
            Path(id): Path<Uuid>,
        ) -> Response {
            match $repo_get(&state.pool, id).await {
                Ok(Some(row)) => Json(row).into_response(),
                Ok(None) => not_found(),
                Err(e) => db_error(e),
            }
        }

        async fn $update(
            _auth: AdminAuth,
            State(state): State<AgentFlowState>,
            Path(id): Path<Uuid>,
            Json(body): Json<$patch>,
        ) -> Response {
            match $repo_patch(&state.pool, id, &body).await {
                Ok(Some(row)) => Json(row).into_response(),
                Ok(None) => not_found(),
                Err(e) => db_error(e),
            }
        }

        async fn $delete(
            _auth: AdminAuth,
            State(state): State<AgentFlowState>,
            Path(id): Path<Uuid>,
        ) -> Response {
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
    AgentInput,
    AgentPatch,
    repo::list_agents,
    repo::create_agent,
    repo::get_agent,
    repo::patch_agent,
    repo::delete_agent
);

crud_handlers!(
    list_workflows,
    create_workflow,
    get_workflow,
    update_workflow,
    delete_workflow,
    WorkflowInput,
    WorkflowPatch,
    repo::list_workflows,
    repo::create_workflow,
    repo::get_workflow,
    repo::patch_workflow,
    repo::delete_workflow
);

// Custom list_providers that ensures the default AI Hub provider exists first
async fn list_providers(_auth: IdentityAuth, State(state): State<AgentFlowState>) -> Response {
    if let Err(e) = repo::ensure_default_ai_hub_provider(&state.pool).await {
        return db_error(e);
    }
    match repo::list_providers(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

// Manual CRUD handlers for providers (create, get, update, delete)
async fn create_provider(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<AfProviderInput>,
) -> Response {
    match repo::create_provider(&state.pool, &body).await {
        Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_provider(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_provider(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn update_provider(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<AfProviderPatch>,
) -> Response {
    match repo::patch_provider(&state.pool, id, &body).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn delete_provider(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::delete_provider(&state.pool, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(e) => db_error(e),
    }
}

crud_handlers!(
    list_workspaces,
    create_workspace,
    get_workspace,
    update_workspace,
    delete_workspace,
    WorkspaceInput,
    WorkspacePatch,
    repo::list_workspaces,
    repo::create_workspace,
    repo::get_workspace,
    repo::patch_workspace,
    repo::delete_workspace
);

crud_handlers!(
    list_mcp,
    create_mcp,
    get_mcp,
    update_mcp,
    delete_mcp,
    McpServerInput,
    McpServerPatch,
    repo::list_mcp,
    repo::create_mcp,
    repo::get_mcp,
    repo::patch_mcp,
    repo::delete_mcp
);

crud_handlers!(
    list_skills,
    create_skill,
    get_skill,
    update_skill,
    delete_skill,
    SkillInput,
    SkillPatch,
    repo::list_skills,
    repo::create_skill,
    repo::get_skill,
    repo::patch_skill,
    repo::delete_skill
);

// ---------------------------------------------------------------------------
// Runtimes
// ---------------------------------------------------------------------------

async fn list_runtimes(_auth: IdentityAuth, State(state): State<AgentFlowState>) -> Response {
    match repo::list_runtimes(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn create_runtime(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<RuntimeInput>,
) -> Response {
    if body.name.trim().is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Runtime name is required");
    }
    match repo::create_runtime(&state.pool, &body).await {
        Ok((row, raw_token)) => (
            StatusCode::CREATED,
            Json(serde_json::json!({
                "runtime": row,
                "pairing_token": raw_token,
            })),
        )
            .into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_runtime(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_runtime(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn get_runtime_tools(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_runtime(&state.pool, id).await {
        Ok(Some(_)) => Json(serde_json::json!({
            "tools": [
                "fs_read",
                "fs_write",
                "fs_list",
                "exec",
                "worktree_create",
                "worktree_remove",
                "verify",
                "open_ide",
                "build_review_bundle",
                "mcp_call"
            ]
        }))
        .into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn update_runtime(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<RuntimePatch>,
) -> Response {
    match repo::update_runtime(&state.pool, id, &body).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn delete_runtime(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::delete_runtime(&state.pool, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn heartbeat_runtime_by_id(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Response {
    let input: RuntimeHeartbeatInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    match repo::heartbeat_runtime(&state.pool, id, input.status.as_deref()).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn pair_runtime_by_id(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Response {
    let input: RuntimePairInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let settings = repo::get_settings(&state.pool).await.unwrap_or_default();
    if !settings.runtime_pairing_enabled {
        return fail(
            StatusCode::FORBIDDEN,
            "Runtime pairing is disabled in AgentFlow settings",
        );
    }
    match repo::pair_runtime_by_id(&state.pool, id, input.pairing_token.as_deref()).await {
        Ok(Some((runtime, pairing_token))) => Json(RuntimePairResponse {
            runtime,
            pairing_token,
        })
        .into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn runtime_status(_auth: IdentityAuth, State(state): State<AgentFlowState>) -> Response {
    match repo::get_latest_runtime(&state.pool).await {
        Ok(Some(rt)) => Json(rt).into_response(),
        Ok(None) => {
            let now = Utc::now();
            Json(Runtime {
                id: Uuid::nil(),
                name: "local-windows".to_string(),
                status: "disconnected".to_string(),
                last_heartbeat: None,
                created_at: now,
                updated_at: now,
            })
            .into_response()
        }
        Err(e) => db_error(e),
    }
}

async fn runtime_pair(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    body: Bytes,
) -> Response {
    let input: RuntimePairInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let settings = repo::get_settings(&state.pool).await.unwrap_or_default();
    if !settings.runtime_pairing_enabled {
        return fail(
            StatusCode::FORBIDDEN,
            "Runtime pairing is disabled in AgentFlow settings",
        );
    }
    match repo::pair_or_create_runtime(&state.pool, &input.name, input.pairing_token.as_deref())
        .await
    {
        Ok((runtime, pairing_token)) => Json(RuntimePairResponse {
            runtime,
            pairing_token,
        })
        .into_response(),
        Err(e) => db_error(e),
    }
}

async fn runtime_heartbeat(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let input: RuntimeHeartbeatInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let is_admin = require_admin(&state, &headers).is_ok();
    let target_id = match input.runtime_id {
        Some(id) => id,
        None if is_admin => match repo::get_latest_runtime(&state.pool).await {
            Ok(Some(rt)) => rt.id,
            Ok(None) => return not_found(),
            Err(e) => return db_error(e),
        },
        None => return fail(StatusCode::UNAUTHORIZED, "Invalid runtime token"),
    };
    if !is_admin {
        if let Err(response) = authorize_runtime_command(&state, &headers, target_id).await {
            return response;
        }
    }
    match repo::heartbeat_runtime(&state.pool, target_id, input.status.as_deref()).await {
        Ok(Some(rt)) => Json(rt).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

// ---------------------------------------------------------------------------
// Worktrees (Phase 6)
// ---------------------------------------------------------------------------

async fn list_worktrees_handler(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
) -> Response {
    match repo::list_worktrees(&state.pool).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn create_worktree_handler(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<WorktreeInput>,
) -> Response {
    match repo::create_worktree(&state.pool, &body).await {
        Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_worktree_handler(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_worktree(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn update_worktree_handler(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<WorktreeInput>,
) -> Response {
    match repo::update_worktree(&state.pool, id, &body).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn delete_worktree_handler(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::delete_worktree(&state.pool, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn create_review_bundle_handler(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(worktree_id): Path<Uuid>,
    Json(body): Json<ReviewBundleRequest>,
) -> Response {
    match repo::get_worktree(&state.pool, worktree_id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    }

    let gates: Vec<review_bundle::GateResult> = body
        .gates
        .iter()
        .map(|g| review_bundle::GateResult {
            step: g.step.clone(),
            ok: g.ok,
            tail: g.tail.clone(),
        })
        .collect();

    let bundle = review_bundle::build(&body.diff, &gates, body.plan_path.as_deref());

    match repo::create_review_bundle(&state.pool, worktree_id, &bundle.markdown, bundle.bytes).await
    {
        Ok(_) => (StatusCode::CREATED, Json(bundle)).into_response(),
        Err(e) => db_error(e),
    }
}

async fn create_worktree_action_handler(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(worktree_id): Path<Uuid>,
    Json(mut body): Json<WorktreeActionInput>,
) -> Response {
    if !(1..=1200).contains(&body.timeout_secs) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "timeout_secs must be between 1 and 1200",
        );
    }
    let Some(args) = body.args.as_object_mut() else {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "args must be a JSON object",
        );
    };
    match body.kind {
        WorktreeActionKind::Verify => {
            let profile = args.entry("profile").or_insert_with(|| json!("rust"));
            if !matches!(profile.as_str(), Some("rust" | "web")) {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "profile must be 'rust' or 'web'",
                );
            }
        }
        WorktreeActionKind::OpenIde => {
            let ide = args.entry("ide").or_insert_with(|| json!("vscode"));
            if !matches!(ide.as_str(), Some("vscode" | "antigravity")) {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "ide must be 'vscode' or 'antigravity'",
                );
            }
        }
        WorktreeActionKind::BuildReviewBundle => {}
    }
    match repo::create_worktree_action(
        &state.pool,
        worktree_id,
        body.kind.as_str(),
        &body.args,
        body.timeout_secs,
    )
    .await
    {
        Ok(Some(action)) => (StatusCode::ACCEPTED, Json(action)).into_response(),
        Ok(None) => not_found(),
        Err(error) => db_error(error),
    }
}

async fn get_worktree_action_handler(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path((worktree_id, action_id)): Path<(Uuid, Uuid)>,
) -> Response {
    match repo::get_worktree_action(&state.pool, worktree_id, action_id).await {
        Ok(Some(action)) => Json(action).into_response(),
        Ok(None) => not_found(),
        Err(error) => db_error(error),
    }
}

async fn claim_worktree_actions(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Json(body): Json<ClaimRequest>,
) -> Response {
    if body.max == 0 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "max must be greater than zero",
        );
    }
    if let Err(response) = authorize_runtime_command(&state, &headers, body.runtime_id).await {
        return response;
    }
    let wait = std::time::Duration::from_secs(u64::from(body.wait_secs.min(25)));
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match repo::claim_worktree_actions(
            &state.pool,
            body.runtime_id,
            body.max,
            std::time::Duration::from_secs(30),
        )
        .await
        {
            Ok(actions) if !actions.is_empty() => return Json(actions).into_response(),
            Ok(_) if tokio::time::Instant::now() >= deadline => {
                return Json(Vec::<af_protocol::WorktreeAction>::new()).into_response()
            }
            Ok(_) => {}
            Err(error) => return db_error(error),
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        tokio::time::sleep(remaining.min(std::time::Duration::from_millis(500))).await;
    }
}

async fn complete_worktree_action(
    State(state): State<AgentFlowState>,
    Path(action_id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<WorktreeActionCompleteInput>,
) -> Response {
    if let Err(response) = authorize_runtime_command(&state, &headers, body.runtime_id).await {
        return response;
    }
    let action = match repo::get_worktree_action_by_id(&state.pool, action_id).await {
        Ok(Some(action)) if action.runtime_id == body.runtime_id && action.status == "running" => {
            action
        }
        Ok(_) => return not_found(),
        Err(error) => return db_error(error),
    };

    let (succeeded, result, error) = match body.outcome {
        CommandOutcome::Ok { output, .. } => match action.kind.as_str() {
            "verify" => {
                let passed = output
                    .get("ok")
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                let status = if passed { "passed" } else { "failed" };
                if let Err(error) = repo::set_worktree_verify_result(
                    &state.pool,
                    action.worktree_id,
                    status,
                    &output,
                )
                .await
                {
                    return db_error(error);
                }
                (
                    passed,
                    Some(output),
                    (!passed).then_some("Verification failed".to_string()),
                )
            }
            "build_review_bundle" => {
                if let Some(diff) = output.get("diff").and_then(|value| value.as_str()) {
                    let args: ReviewBundleActionArgs =
                        match serde_json::from_value(action.args_json.clone()) {
                            Ok(args) => args,
                            Err(error) => {
                                return fail(
                                    StatusCode::UNPROCESSABLE_ENTITY,
                                    format!("Invalid review bundle arguments: {error}"),
                                )
                            }
                        };
                    let mut gates = args.gates;
                    if gates.is_empty() {
                        match repo::get_worktree(&state.pool, action.worktree_id).await {
                            Ok(Some(worktree)) => {
                                if let Some(result) = worktree.verify_result_json {
                                    if let (Some(step), Some(ok)) = (
                                        result.get("step").and_then(|value| value.as_str()),
                                        result.get("ok").and_then(|value| value.as_bool()),
                                    ) {
                                        gates.push(review_bundle::GateResult {
                                            step: step.to_string(),
                                            ok,
                                            tail: result
                                                .get("tail")
                                                .and_then(|value| value.as_str())
                                                .unwrap_or_default()
                                                .to_string(),
                                        });
                                    }
                                }
                            }
                            Ok(None) => return not_found(),
                            Err(error) => return db_error(error),
                        }
                    }
                    let bundle = review_bundle::build(diff, &gates, args.plan_path.as_deref());
                    match repo::create_review_bundle(
                        &state.pool,
                        action.worktree_id,
                        &bundle.markdown,
                        bundle.bytes,
                    )
                    .await
                    {
                        Ok(_) => (
                            true,
                            Some(json!({
                                "markdown": bundle.markdown,
                                "bytes": bundle.bytes,
                            })),
                            None,
                        ),
                        Err(error) => return db_error(error),
                    }
                } else {
                    (
                        false,
                        None,
                        Some("Runtime did not return a diff".to_string()),
                    )
                }
            }
            _ => (true, Some(output), None),
        },
        CommandOutcome::Err { code, message } => (
            false,
            Some(json!({"code": code, "message": message})),
            Some(message),
        ),
        CommandOutcome::Cancelled => (false, None, Some("Action cancelled".to_string())),
    };
    match repo::complete_worktree_action(
        &state.pool,
        action_id,
        body.runtime_id,
        succeeded,
        result.as_ref(),
        error.as_deref(),
    )
    .await
    {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(error) => db_error(error),
    }
}

#[derive(Debug, Deserialize)]
struct ReviewBundleActionArgs {
    #[serde(default)]
    gates: Vec<review_bundle::GateResult>,
    plan_path: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RuntimeCommandCompleteInput {
    runtime_id: Uuid,
    outcome: CommandOutcome,
}

#[derive(Debug, Deserialize)]
struct RuntimeCommandFailInput {
    runtime_id: Uuid,
    code: String,
    message: String,
}

#[allow(clippy::result_large_err)]
async fn authorize_runtime_command(
    state: &AgentFlowState,
    headers: &HeaderMap,
    runtime_id: Uuid,
) -> Result<(), Response> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "Invalid runtime token"))?;

    match command_queue::validate_runtime_token(&state.pool, runtime_id, token).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(fail(StatusCode::UNAUTHORIZED, "Invalid runtime token")),
        Err(error) => Err(db_error(error)),
    }
}

async fn claim_runtime_commands(
    State(state): State<AgentFlowState>,
    headers: HeaderMap,
    Json(body): Json<ClaimRequest>,
) -> Response {
    if body.max == 0 {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "max must be greater than zero",
        );
    }
    if let Err(response) = authorize_runtime_command(&state, &headers, body.runtime_id).await {
        return response;
    }

    let wait = std::time::Duration::from_secs(u64::from(body.wait_secs.min(25)));
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match command_queue::claim(
            &state.pool,
            body.runtime_id,
            body.max,
            std::time::Duration::from_secs(30),
        )
        .await
        {
            Ok(commands) if !commands.is_empty() => return Json(commands).into_response(),
            Ok(_) if tokio::time::Instant::now() >= deadline => {
                return Json(Vec::<af_protocol::RuntimeCommand>::new()).into_response()
            }
            Ok(_) => {}
            Err(error) => return db_error(error),
        }
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        tokio::time::sleep(remaining.min(std::time::Duration::from_millis(500))).await;
    }
}

async fn complete_runtime_command(
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<RuntimeCommandCompleteInput>,
) -> Response {
    if let Err(response) = authorize_runtime_command(&state, &headers, body.runtime_id).await {
        return response;
    }
    match command_queue::complete(&state.pool, id, body.runtime_id, body.outcome).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(error) => db_error(error),
    }
}

async fn fail_runtime_command(
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<RuntimeCommandFailInput>,
) -> Response {
    if let Err(response) = authorize_runtime_command(&state, &headers, body.runtime_id).await {
        return response;
    }
    match command_queue::fail(&state.pool, id, body.runtime_id, &body.code, &body.message).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(error) => db_error(error),
    }
}

// ---------------------------------------------------------------------------
// Runtime commands
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RuntimeCommandListQuery {
    runtime_id: Option<Uuid>,
    step_id: Option<Uuid>,
    status: Option<String>,
}

async fn list_runtime_commands(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Query(query): Query<RuntimeCommandListQuery>,
) -> Response {
    let normalized_status = match query.status.as_deref() {
        Some(raw) => match repo::normalize_runtime_command_status(raw) {
            Some(norm) => Some(norm),
            None => {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Invalid runtime command status",
                )
            }
        },
        None => None,
    };
    match repo::list_runtime_commands(
        &state.pool,
        query.runtime_id,
        query.step_id,
        normalized_status,
    )
    .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn create_runtime_command(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<RuntimeCommandInput>,
) -> Response {
    let status = match body.status.as_deref() {
        Some(raw) => match repo::normalize_runtime_command_status(raw) {
            Some(norm) => norm,
            None => {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Invalid runtime command status",
                )
            }
        },
        None => "PENDING",
    };
    match repo::create_runtime_command(&state.pool, &body, status).await {
        Ok(row) => (StatusCode::CREATED, Json(row)).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_runtime_command(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_runtime_command(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn update_runtime_command(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<RuntimeCommandUpdate>,
) -> Response {
    let status = match body.status.as_deref() {
        Some(raw) => match repo::normalize_runtime_command_status(raw) {
            Some(norm) => Some(norm),
            None => {
                return fail(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Invalid runtime command status",
                )
            }
        },
        None => None,
    };
    match repo::update_runtime_command(
        &state.pool,
        id,
        status,
        body.result_json.as_ref(),
        body.error.as_deref(),
    )
    .await
    {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn delete_runtime_command(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::delete_runtime_command(&state.pool, id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => not_found(),
        Err(e) => db_error(e),
    }
}

// ---------------------------------------------------------------------------
// Approvals
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ApprovalListQuery {
    run_id: Option<Uuid>,
    #[serde(default)]
    pending_only: bool,
    status: Option<String>,
}

async fn list_approvals(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Query(query): Query<ApprovalListQuery>,
) -> Response {
    match repo::list_approvals(
        &state.pool,
        query.run_id,
        query.pending_only,
        query.status.as_deref(),
    )
    .await
    {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_approval(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::get_approval(&state.pool, id).await {
        Ok(Some(row)) => Json(row).into_response(),
        Ok(None) => not_found(),
        Err(e) => db_error(e),
    }
}

async fn apply_approval_decision(
    state: &AgentFlowState,
    claims: &SessionClaims,
    id: Uuid,
    approved: bool,
    resolution_note: Option<String>,
) -> Response {
    let existing = match repo::get_approval(&state.pool, id).await {
        Ok(Some(a)) => a,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };
    if existing.status != "pending" {
        return fail(
            StatusCode::CONFLICT,
            format!(
                "Approval already resolved with status '{}'",
                existing.status
            ),
        );
    }

    let status_str = if approved { "approved" } else { "rejected" };
    let resolved_by = Uuid::parse_str(&claims.sub).ok();
    let updated = match repo::resolve_approval(
        &state.pool,
        id,
        status_str,
        resolved_by,
        resolution_note.as_deref(),
    )
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return fail(StatusCode::CONFLICT, "Approval already resolved"),
        Err(e) => return db_error(e),
    };

    state.emit_event(executor::make_run_event(
        "approval.resolved",
        updated.run_id,
        json!({
            "step_id": updated.step_id,
            "approved": approved,
        }),
    ));

    let woke_waiter = state
        .control
        .resolve_approval_by_id(id, approved, resolution_note.clone());
    if !woke_waiter && !approved {
        let reason = resolution_note.unwrap_or_else(|| "Approval rejected".to_string());
        let _ =
            repo::mark_step_failed(&state.pool, updated.run_id, &updated.step_id, &reason).await;
        let _ = repo::set_run_status(&state.pool, updated.run_id, "failed").await;
    }

    Json(updated).into_response()
}

async fn approve_approval(
    AdminAuth(claims): AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Response {
    let input: ApprovalNoteInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    apply_approval_decision(&state, &claims, id, true, input.resolution_note).await
}

async fn reject_approval(
    AdminAuth(claims): AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Response {
    let input: ApprovalNoteInput = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };
    apply_approval_decision(&state, &claims, id, false, input.resolution_note).await
}

async fn resolve_approval(
    AdminAuth(claims): AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<ApprovalResolveInput>,
) -> Response {
    let approved = match body.status.trim().to_ascii_lowercase().as_str() {
        "approved" => true,
        "rejected" => false,
        _ => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Approval status must be 'approved' or 'rejected'",
            )
        }
    };
    apply_approval_decision(&state, &claims, id, approved, body.resolution_note).await
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

async fn get_settings(_auth: IdentityAuth, State(state): State<AgentFlowState>) -> Response {
    match repo::get_settings(&state.pool).await {
        Ok(settings) => Json(settings).into_response(),
        Err(e) => db_error(e),
    }
}

async fn update_settings(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<AgentFlowSettingsPatch>,
) -> Response {
    if let Some(t) = body.execution_timeout_default {
        if t < 1 {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "execution_timeout_default must be >= 1",
            );
        }
    }
    if let Some(m) = body.output_limit_mb_default {
        if m < 1 {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "output_limit_mb_default must be >= 1",
            );
        }
    }
    if let Some(s) = body.max_steps_per_workflow {
        if s < 1 {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "max_steps_per_workflow must be >= 1",
            );
        }
    }
    if let Some(r) = body.max_retries_default {
        if r < 0 {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "max_retries_default must be >= 0",
            );
        }
    }
    if let Some(d) = body.artifact_retention_days {
        if d < 1 {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "artifact_retention_days must be >= 1",
            );
        }
    }

    match repo::upsert_settings(&state.pool, &body).await {
        Ok(settings) => Json(settings).into_response(),
        Err(e) => db_error(e),
    }
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RunListQuery {
    workflow_id: Option<Uuid>,
}

async fn create_run(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<RunInput>,
) -> Response {
    let workflow = match repo::get_workflow(&state.pool, body.workflow_id).await {
        Ok(Some(wf)) => wf,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Workflow not found"),
        Err(e) => return db_error(e),
    };
    let parsed_steps = executor::parse_workflow_steps(&workflow.definition_json);
    let run = match repo::create_run(&state.pool, &body).await {
        Ok(row) => row,
        Err(e) => return db_error(e),
    };
    let step_refs: Vec<(String, Option<Uuid>)> = parsed_steps
        .iter()
        .map(|s| (s.id.clone(), s.agent_id))
        .collect();
    if let Err(e) = repo::ensure_run_steps(&state.pool, run.id, &step_refs).await {
        return db_error(e);
    }
    (StatusCode::CREATED, Json(run)).into_response()
}

async fn create_and_start_run(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Json(body): Json<RunInput>,
) -> Response {
    let workflow = match repo::get_workflow(&state.pool, body.workflow_id).await {
        Ok(Some(wf)) => wf,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Workflow not found"),
        Err(e) => return db_error(e),
    };
    let parsed_steps = executor::parse_workflow_steps(&workflow.definition_json);
    let settings = repo::get_settings(&state.pool).await.unwrap_or_default();
    if let Err(msg) =
        executor::validate_workflow_dag(&parsed_steps, Some(settings.max_steps_per_workflow))
    {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, msg);
    }

    let run = match repo::create_run(&state.pool, &body).await {
        Ok(row) => row,
        Err(e) => return db_error(e),
    };
    let step_refs: Vec<(String, Option<Uuid>)> = parsed_steps
        .iter()
        .map(|s| (s.id.clone(), s.agent_id))
        .collect();
    let step_rows = match repo::ensure_run_steps(&state.pool, run.id, &step_refs).await {
        Ok(rows) => rows,
        Err(e) => return db_error(e),
    };
    let updated_run = match repo::set_run_status(&state.pool, run.id, "running").await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };

    emit_step_created_events(&state, run.id, &step_rows);
    launch_run_dag(
        &state,
        updated_run.clone(),
        workflow,
        parsed_steps,
        step_rows,
        settings,
    );
    (StatusCode::CREATED, Json(updated_run)).into_response()
}

async fn list_runs(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Query(query): Query<RunListQuery>,
) -> Response {
    match repo::list_runs(&state.pool, query.workflow_id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn get_run(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    let run = match repo::get_run(&state.pool, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };
    let steps = match repo::list_run_steps(&state.pool, id).await {
        Ok(rows) => rows,
        Err(e) => return db_error(e),
    };
    let approvals = match repo::list_approvals(&state.pool, Some(id), false, None).await {
        Ok(rows) => rows,
        Err(e) => return db_error(e),
    };
    let workflow = match repo::get_workflow(&state.pool, run.workflow_id).await {
        Ok(wf) => wf,
        Err(e) => return db_error(e),
    };
    Json(RunWithDetails {
        run,
        steps,
        approvals,
        workflow,
    })
    .into_response()
}

async fn run_steps(
    _auth: IdentityAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    match repo::list_run_steps(&state.pool, id).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => db_error(e),
    }
}

async fn cancel_run(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    state.control.cancel_run(id);
    let updated = match repo::set_run_status(&state.pool, id, "cancelled").await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };
    if let Err(e) = repo::cancel_active_run_steps(&state.pool, id).await {
        return db_error(e);
    }
    state.emit_event(executor::make_run_event("run.cancelled", id, json!({})));
    state.emit_event(executor::make_run_event(
        "run.status_changed",
        id,
        json!({
            "old_status": "running",
            "new_status": "cancelled",
            "current_step_id": updated.current_step_id,
        }),
    ));
    Json(updated).into_response()
}

async fn start_run(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    let run = match repo::get_run(&state.pool, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };
    if run.status == "running" {
        return fail(StatusCode::CONFLICT, "Run is already running");
    }
    let workflow = match repo::get_workflow(&state.pool, run.workflow_id).await {
        Ok(Some(wf)) => wf,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Workflow not found"),
        Err(e) => return db_error(e),
    };
    let parsed_steps = executor::parse_workflow_steps(&workflow.definition_json);
    let settings = repo::get_settings(&state.pool).await.unwrap_or_default();
    if let Err(msg) =
        executor::validate_workflow_dag(&parsed_steps, Some(settings.max_steps_per_workflow))
    {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, msg);
    }

    let step_refs: Vec<(String, Option<Uuid>)> = parsed_steps
        .iter()
        .map(|s| (s.id.clone(), s.agent_id))
        .collect();
    let step_rows = match repo::ensure_run_steps(&state.pool, id, &step_refs).await {
        Ok(rows) => rows,
        Err(e) => return db_error(e),
    };
    let updated_run = match repo::set_run_status(&state.pool, id, "running").await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };

    emit_step_created_events(&state, id, &step_rows);
    launch_run_dag(
        &state,
        updated_run.clone(),
        workflow,
        parsed_steps,
        step_rows,
        settings,
    );
    Json(updated_run).into_response()
}

async fn retry_run(
    _auth: AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
) -> Response {
    let run = match repo::get_run(&state.pool, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };
    if run.status == "running" {
        return fail(StatusCode::CONFLICT, "Run is currently running");
    }
    let workflow = match repo::get_workflow(&state.pool, run.workflow_id).await {
        Ok(Some(wf)) => wf,
        Ok(None) => return fail(StatusCode::NOT_FOUND, "Workflow not found"),
        Err(e) => return db_error(e),
    };
    let parsed_steps = executor::parse_workflow_steps(&workflow.definition_json);
    let settings = repo::get_settings(&state.pool).await.unwrap_or_default();
    if let Err(msg) =
        executor::validate_workflow_dag(&parsed_steps, Some(settings.max_steps_per_workflow))
    {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, msg);
    }

    let step_refs: Vec<(String, Option<Uuid>)> = parsed_steps
        .iter()
        .map(|s| (s.id.clone(), s.agent_id))
        .collect();
    let step_rows = match repo::reset_run_steps_for_retry(&state.pool, id, &step_refs).await {
        Ok(rows) => rows,
        Err(e) => return db_error(e),
    };
    let updated_run = match repo::reopen_run_for_retry(&state.pool, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };

    launch_run_dag(
        &state,
        updated_run.clone(),
        workflow,
        parsed_steps,
        step_rows,
        settings,
    );
    Json(updated_run).into_response()
}

async fn resume_run(
    AdminAuth(claims): AdminAuth,
    State(state): State<AgentFlowState>,
    Path(id): Path<Uuid>,
    Json(body): Json<RunResumeInput>,
) -> Response {
    let run = match repo::get_run(&state.pool, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return db_error(e),
    };

    let status_str = if body.approved {
        "approved"
    } else {
        "rejected"
    };
    let resolved_by = Uuid::parse_str(&claims.sub).ok();
    let _ = repo::resolve_approval_for_step(
        &state.pool,
        id,
        &body.step_id,
        status_str,
        resolved_by,
        body.resolution_note.as_deref(),
    )
    .await;

    state.emit_event(executor::make_run_event(
        "approval.resolved",
        id,
        json!({
            "step_id": body.step_id,
            "approved": body.approved,
        }),
    ));

    let woke = state.control.resolve_approval_by_step(
        id,
        &body.step_id,
        body.approved,
        body.resolution_note.clone(),
    );

    if !woke {
        let next_run_status = if body.approved { "running" } else { "failed" };
        if !body.approved {
            let reason = body
                .resolution_note
                .unwrap_or_else(|| "Approval rejected".to_string());
            let _ = repo::mark_step_failed(&state.pool, id, &body.step_id, &reason).await;
        }
        if let Ok(Some(updated)) = repo::set_run_status(&state.pool, id, next_run_status).await {
            return Json(updated).into_response();
        }
    }

    match repo::get_run(&state.pool, id).await {
        Ok(Some(latest)) => Json(latest).into_response(),
        Ok(None) => Json(run).into_response(),
        Err(e) => db_error(e),
    }
}

fn emit_step_created_events(state: &AgentFlowState, run_id: Uuid, step_rows: &[RunStep]) {
    for step in step_rows {
        state.emit_event(executor::make_run_event(
            "step.created",
            run_id,
            json!({
                "step_id": step.step_id,
                "step_db_id": step.id.to_string(),
                "agent_id": step.agent_id.map(|id| id.to_string()),
            }),
        ));
    }
}

fn launch_run_dag(
    state: &AgentFlowState,
    run: Run,
    workflow: Workflow,
    steps: Vec<executor::ParsedStepDef>,
    step_rows: Vec<RunStep>,
    settings: AgentFlowSettings,
) {
    let step_db_ids: HashMap<String, Uuid> =
        step_rows.into_iter().map(|s| (s.step_id, s.id)).collect();
    let persistence: Arc<dyn RunPersistence> = Arc::new(PgRunPersistence::new(state.pool.clone()));
    executor::spawn_run_execution(RunExecutionConfig {
        run_id: run.id,
        workflow,
        steps,
        step_db_ids,
        run_input_ref: run.input_artifact_ref,
        settings,
        persistence,
        control: state.control.clone(),
        events_tx: state.events_tx.clone(),
        http: state.http.clone(),
        runtime_id: run.runtime_id,
        tool_runtime: Some(Arc::new(super::tool_loop::PgToolRuntime::new(
            state.pool.clone(),
            state.control.clone(),
        ))),
    });
}

// ---------------------------------------------------------------------------
// Run realtime ticket, SSE & WebSocket
// ---------------------------------------------------------------------------

async fn issue_run_events_ticket(
    IdentityAuth(claims): IdentityAuth,
    State(state): State<AgentFlowState>,
    RawQuery(raw_query): RawQuery,
    body: Bytes,
) -> Response {
    let req_body: RunEventsTicketRequest = match parse_optional_json(&body) {
        Ok(v) => v,
        Err(r) => return r,
    };

    let (_, query_run_ids) = parse_realtime_query(raw_query.as_deref());
    let mut scopes = vec![AGENTFLOW_EVENTS_SCOPE.to_string()];
    let mut seen_runs = HashSet::new();
    for id in req_body.run_ids {
        let s = id.to_string();
        if seen_runs.insert(s.clone()) {
            scopes.push(format!("{AGENTFLOW_RUN_SCOPE_PREFIX}{s}"));
        }
    }
    for s in query_run_ids {
        if seen_runs.insert(s.clone()) {
            scopes.push(format!("{AGENTFLOW_RUN_SCOPE_PREFIX}{s}"));
        }
    }

    let (ticket, _) = match state.auth.issue_session_token(
        &claims.sub,
        claims.email.as_deref(),
        claims.name.as_deref(),
        &claims.roles,
        &scopes,
    ) {
        Ok(res) => res,
        Err(err) => {
            return fail(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to issue realtime ticket: {err}"),
            )
        }
    };

    let expires_at = Utc::now() + Duration::seconds(AGENTFLOW_TICKET_TTL_SECS);
    Json(RunEventsTicketResponse {
        ticket,
        expires_in: AGENTFLOW_TICKET_TTL_SECS,
        expires_at,
        ws_url: "/api/admin/agentflow/runs/events".to_string(),
        sse_url: "/api/admin/agentflow/runs/events/stream".to_string(),
    })
    .into_response()
}

async fn runs_events_stream(
    State(state): State<AgentFlowState>,
    auth: RealtimeAuth,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let run_ids = auth.run_ids;
    let initial_run_ids: Vec<String> = run_ids.iter().cloned().collect();
    let first_run_id = initial_run_ids
        .first()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or_else(Uuid::nil);
    let mut connected_event = executor::make_run_event(
        "connected",
        first_run_id,
        json!({ "run_ids": initial_run_ids }),
    );
    if initial_run_ids.is_empty() {
        connected_event.run_id.clear();
    }

    let initial = stream::once(async move {
        Ok::<Event, Infallible>(
            Event::default()
                .json_data(&connected_event)
                .unwrap_or_else(|_| Event::default().data("{}")),
        )
    });

    let rx = state.subscribe_events();
    let live = stream::unfold((rx, run_ids), |(mut rx, run_ids)| async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    if executor::event_matches_filter(&event, &run_ids) {
                        let sse_ev = Event::default()
                            .json_data(&event)
                            .unwrap_or_else(|_| Event::default().data("{}"));
                        return Some((Ok::<Event, Infallible>(sse_ev), (rx, run_ids)));
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    Sse::new(initial.chain(live)).keep_alive(KeepAlive::default())
}

async fn runs_events_ws(
    State(state): State<AgentFlowState>,
    auth: RealtimeAuth,
    ws: WebSocketUpgrade,
) -> Response {
    let run_ids = auth.run_ids;
    ws.on_upgrade(move |socket| handle_runs_ws(socket, state, run_ids))
}

async fn handle_runs_ws(mut socket: WebSocket, state: AgentFlowState, run_ids: HashSet<String>) {
    let initial_run_ids: Vec<String> = run_ids.iter().cloned().collect();
    let first_run_id = initial_run_ids
        .first()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or_else(Uuid::nil);
    let mut connected_event = executor::make_run_event(
        "connected",
        first_run_id,
        json!({ "run_ids": initial_run_ids }),
    );
    if initial_run_ids.is_empty() {
        connected_event.run_id.clear();
    }
    if let Ok(json_text) = serde_json::to_string(&connected_event) {
        if socket.send(Message::Text(json_text)).await.is_err() {
            return;
        }
    }

    let mut rx = state.subscribe_events();
    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(event) => {
                        if executor::event_matches_filter(&event, &run_ids) {
                            if let Ok(text) = serde_json::to_string(&event) {
                                if socket.send(Message::Text(text)).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            ws_msg = socket.recv() => {
                match ws_msg {
                    Some(Ok(Message::Text(txt))) => {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) {
                            if val.get("type").and_then(|v| v.as_str()) == Some("PING") {
                                let ts = val.get("timestamp").cloned().unwrap_or_else(|| json!(0));
                                let pong = json!({ "type": "PONG", "timestamp": ts }).to_string();
                                if socket.send(Message::Text(pong)).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(_)) => {}
                    Some(Err(_)) => break,
                }
            }
        }
    }
}

/// Build the AgentFlow admin router (`/api/admin/agentflow/*`).
pub fn router(state: AgentFlowState) -> Router {
    executor::spawn_command_reaper(state.pool.clone());
    Router::new()
        .route(
            "/api/admin/agentflow/agents",
            get(list_agents).post(create_agent),
        )
        .route(
            "/api/admin/agentflow/agents/:id",
            get(get_agent)
                .put(update_agent)
                .patch(update_agent)
                .delete(delete_agent),
        )
        .route(
            "/api/admin/agentflow/workflows",
            get(list_workflows).post(create_workflow),
        )
        .route(
            "/api/admin/agentflow/workflows/:id",
            get(get_workflow)
                .put(update_workflow)
                .patch(update_workflow)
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
                .patch(update_provider)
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
                .patch(update_workspace)
                .delete(delete_workspace),
        )
        .route("/api/admin/agentflow/mcp", get(list_mcp).post(create_mcp))
        .route(
            "/api/admin/agentflow/mcp/:id",
            get(get_mcp)
                .put(update_mcp)
                .patch(update_mcp)
                .delete(delete_mcp),
        )
        .route(
            "/api/admin/agentflow/skills",
            get(list_skills).post(create_skill),
        )
        .route(
            "/api/admin/agentflow/skills/:id",
            get(get_skill)
                .put(update_skill)
                .patch(update_skill)
                .delete(delete_skill),
        )
        .route(
            "/api/admin/agentflow/runtimes",
            get(list_runtimes).post(create_runtime),
        )
        .route(
            "/api/admin/agentflow/runtimes/:id",
            get(get_runtime)
                .put(update_runtime)
                .patch(update_runtime)
                .delete(delete_runtime),
        )
        .route(
            "/api/admin/agentflow/runtimes/:id/tools",
            get(get_runtime_tools),
        )
        .route(
            "/api/admin/agentflow/runtimes/:id/heartbeat",
            post(heartbeat_runtime_by_id),
        )
        .route(
            "/api/admin/agentflow/runtimes/:id/pair",
            post(pair_runtime_by_id),
        )
        .route("/api/admin/agentflow/runtime/status", get(runtime_status))
        .route("/api/admin/agentflow/runtime/pair", post(runtime_pair))
        .route(
            "/api/admin/agentflow/runtime/heartbeat",
            post(runtime_heartbeat),
        )
        .route(
            "/api/admin/agentflow/worktrees",
            get(list_worktrees_handler).post(create_worktree_handler),
        )
        .route(
            "/api/admin/agentflow/worktrees/:id",
            get(get_worktree_handler)
                .put(update_worktree_handler)
                .patch(update_worktree_handler)
                .delete(delete_worktree_handler),
        )
        .route(
            "/api/admin/agentflow/worktrees/:id/review-bundle",
            post(create_review_bundle_handler),
        )
        .route(
            "/api/admin/agentflow/worktrees/:id/actions",
            post(create_worktree_action_handler),
        )
        .route(
            "/api/admin/agentflow/worktrees/:worktree_id/actions/:action_id",
            get(get_worktree_action_handler),
        )
        .route(
            "/api/admin/agentflow/runtime/worktree-actions/claim",
            post(claim_worktree_actions),
        )
        .route(
            "/api/admin/agentflow/runtime/worktree-actions/:id/complete",
            post(complete_worktree_action),
        )
        .route(
            "/api/admin/agentflow/runtime/commands/claim",
            post(claim_runtime_commands),
        )
        .route(
            "/api/admin/agentflow/runtime/commands/:id/complete",
            post(complete_runtime_command),
        )
        .route(
            "/api/admin/agentflow/runtime/commands/:id/fail",
            post(fail_runtime_command),
        )
        .route(
            "/api/admin/agentflow/runtime-commands",
            get(list_runtime_commands).post(create_runtime_command),
        )
        .route(
            "/api/admin/agentflow/runtime-commands/:id",
            get(get_runtime_command)
                .put(update_runtime_command)
                .patch(update_runtime_command)
                .delete(delete_runtime_command),
        )
        .route("/api/admin/agentflow/approvals", get(list_approvals))
        .route("/api/admin/agentflow/approvals/:id", get(get_approval))
        .route(
            "/api/admin/agentflow/approvals/:id/approve",
            post(approve_approval),
        )
        .route(
            "/api/admin/agentflow/approvals/:id/reject",
            post(reject_approval),
        )
        .route(
            "/api/admin/agentflow/approvals/:id/resolve",
            post(resolve_approval),
        )
        .route(
            "/api/admin/agentflow/approvals/runs/:run_id/steps",
            get(run_steps),
        )
        .route(
            "/api/admin/agentflow/settings",
            get(get_settings)
                .put(update_settings)
                .patch(update_settings),
        )
        .route("/api/admin/agentflow/runs", get(list_runs).post(create_run))
        .route(
            "/api/admin/agentflow/runs/start",
            post(create_and_start_run),
        )
        .route("/api/admin/agentflow/runs/events", get(runs_events_ws))
        .route(
            "/api/admin/agentflow/runs/events/ticket",
            post(issue_run_events_ticket),
        )
        .route(
            "/api/admin/agentflow/runs/events/stream",
            get(runs_events_stream),
        )
        .route("/api/admin/agentflow/runs/:id", get(get_run))
        .route("/api/admin/agentflow/runs/:id/steps", get(run_steps))
        .route("/api/admin/agentflow/runs/:id/cancel", post(cancel_run))
        .route("/api/admin/agentflow/runs/:id/start", post(start_run))
        .route("/api/admin/agentflow/runs/:id/retry", post(retry_run))
        .route("/api/admin/agentflow/runs/:id/resume", post(resume_run))
        .with_state(state)
}
