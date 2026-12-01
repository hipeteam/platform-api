//! Integration tests for the AgentFlow admin HTTP, SSE, and WebSocket surface.
//!
//! Router wiring, auth boundary (`Bearer` + `devnexus_session` cookie + WS/SSE
//! scoped tickets), validation guards, and live SSE/WS event streaming backed
//! by `DagExecutor` + `AgentFlowState::events_tx` without requiring a live
//! PostgreSQL instance.

use async_trait::async_trait;
use axum::{
    body::Body,
    http::{header, Request, StatusCode},
    Router,
};
use chrono::Utc;
use core_auth::AuthService;
use serde_json::{json, Value};
use sqlx::postgres::PgPoolOptions;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use svc_agentflow::api::executor::{
    execute_run, parse_workflow_steps, RunControlRegistry, RunExecutionConfig, RunPersistence,
};
use svc_agentflow::api::model::{
    AfProvider, Agent, AgentFlowSettings, Approval, RunStep, Workflow,
};
use svc_agentflow::{router, AgentFlowState, RunEvent, RunState};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tower::ServiceExt;
use uuid::Uuid;

fn lazy_pool() -> sqlx::PgPool {
    PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(150))
        .connect_lazy("postgresql://user:pass@127.0.0.1:1/devnexus")
        .expect("lazy pool options are valid")
}

fn test_auth() -> Arc<AuthService> {
    Arc::new(AuthService::new("test-jwt", "test-ticket"))
}

fn app_with_state() -> (Router, AgentFlowState, Arc<AuthService>) {
    let auth = test_auth();
    let state = AgentFlowState::new(lazy_pool(), auth.clone());
    (router(state.clone()), state, auth)
}

fn app() -> Router {
    app_with_state().0
}

fn issue_token(auth: &AuthService, role: &str, scopes: &[&str]) -> String {
    let roles = vec![role.to_string()];
    let scopes: Vec<String> = scopes.iter().map(|s| (*s).to_string()).collect();
    auth.issue_session_token(
        &Uuid::new_v4().to_string(),
        Some("user@example.com"),
        Some("Test User"),
        &roles,
        &scopes,
    )
    .expect("token issues")
    .0
}

async fn send(method: &str, uri: &str) -> StatusCode {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    app().oneshot(req).await.expect("router responds").status()
}

async fn send_with_headers(
    router: &Router,
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        builder = builder.header(*k, *v);
    }
    let body = match body {
        Some(v) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let req = builder.body(body).unwrap();
    let resp = router.clone().oneshot(req).await.expect("router responds");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

// ---------------------------------------------------------------------------
// Existing router wiring & auth boundary tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn list_runs_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/runs").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_providers_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/providers").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_workspaces_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/workspaces").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn list_mcp_requires_identity() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/mcp").await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn invalid_bearer_token_is_rejected() {
    let req = Request::builder()
        .method("GET")
        .uri("/api/admin/agentflow/runs")
        .header("authorization", "Bearer garbage")
        .body(Body::empty())
        .unwrap();
    let resp = app().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    assert_eq!(
        send("GET", "/api/admin/agentflow/nope").await,
        StatusCode::NOT_FOUND
    );
}

// ---------------------------------------------------------------------------
// Wave 2 auth guards: runtimes, approvals, settings, runtime-commands, runs
// ---------------------------------------------------------------------------

#[tokio::test]
async fn wave2_endpoints_require_authentication() {
    let id = Uuid::new_v4();
    let cases = [
        ("GET", "/api/admin/agentflow/runtimes".to_string()),
        ("POST", "/api/admin/agentflow/runtimes".to_string()),
        ("GET", format!("/api/admin/agentflow/runtimes/{id}")),
        ("PATCH", format!("/api/admin/agentflow/runtimes/{id}")),
        ("DELETE", format!("/api/admin/agentflow/runtimes/{id}")),
        (
            "POST",
            format!("/api/admin/agentflow/runtimes/{id}/heartbeat"),
        ),
        ("POST", format!("/api/admin/agentflow/runtimes/{id}/pair")),
        ("GET", "/api/admin/agentflow/runtime/status".to_string()),
        ("POST", "/api/admin/agentflow/runtime/pair".to_string()),
        ("GET", "/api/admin/agentflow/worktrees".to_string()),
        (
            "POST",
            format!("/api/admin/agentflow/worktrees/{id}/actions"),
        ),
        (
            "GET",
            format!("/api/admin/agentflow/worktrees/{id}/actions/{id}"),
        ),
        ("GET", "/api/admin/agentflow/approvals".to_string()),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/approve"),
        ),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/reject"),
        ),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/resolve"),
        ),
        (
            "GET",
            format!("/api/admin/agentflow/approvals/runs/{id}/steps"),
        ),
        ("GET", "/api/admin/agentflow/settings".to_string()),
        ("PUT", "/api/admin/agentflow/settings".to_string()),
        ("PATCH", "/api/admin/agentflow/settings".to_string()),
        ("GET", "/api/admin/agentflow/runtime-commands".to_string()),
        ("POST", "/api/admin/agentflow/runtime-commands".to_string()),
        ("POST", "/api/admin/agentflow/runs/start".to_string()),
        ("POST", format!("/api/admin/agentflow/runs/{id}/start")),
        ("POST", format!("/api/admin/agentflow/runs/{id}/retry")),
        ("POST", format!("/api/admin/agentflow/runs/{id}/resume")),
        (
            "POST",
            "/api/admin/agentflow/runs/events/ticket".to_string(),
        ),
        ("GET", "/api/admin/agentflow/runs/events/stream".to_string()),
        ("GET", "/api/admin/agentflow/runs/events".to_string()),
    ];

    let router = app();
    for (method, path) in cases {
        let (status, _) = send_with_headers(&router, method, &path, &[], None).await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "{method} {path} must reject unauthenticated requests"
        );
    }
}

#[tokio::test]
async fn wave2_mutating_endpoints_reject_non_admin_cookie_and_bearer() {
    let (router, _state, auth) = app_with_state();
    let member_token = issue_token(&auth, "member", &[]);
    let bearer = format!("Bearer {member_token}");
    let cookie = format!("devnexus_session={member_token}");
    let id = Uuid::new_v4();

    let mutations = [
        (
            "POST",
            "/api/admin/agentflow/runtimes".to_string(),
            Some(json!({ "name": "local" })),
        ),
        (
            "POST",
            "/api/admin/agentflow/runtime/pair".to_string(),
            Some(json!({ "name": "local" })),
        ),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/approve"),
            None,
        ),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/reject"),
            None,
        ),
        (
            "POST",
            format!("/api/admin/agentflow/approvals/{id}/resolve"),
            Some(json!({ "status": "approved" })),
        ),
        (
            "PUT",
            "/api/admin/agentflow/settings".to_string(),
            Some(json!({ "runtime_pairing_enabled": false })),
        ),
        (
            "PATCH",
            "/api/admin/agentflow/settings".to_string(),
            Some(json!({ "max_retries_default": 2 })),
        ),
        (
            "POST",
            "/api/admin/agentflow/runtime-commands".to_string(),
            Some(json!({
                "runtime_id": id,
                "step_id": id,
                "command_type": "execute_step",
                "payload_json": {}
            })),
        ),
        (
            "POST",
            format!("/api/admin/agentflow/runs/{id}/retry"),
            None,
        ),
        (
            "POST",
            format!("/api/admin/agentflow/runs/{id}/resume"),
            Some(json!({ "step_id": "s1", "approved": true })),
        ),
    ];

    for (method, path, body) in mutations {
        let (st_bearer, _) = send_with_headers(
            &router,
            method,
            &path,
            &[("authorization", &bearer)],
            body.clone(),
        )
        .await;
        assert_eq!(st_bearer, StatusCode::FORBIDDEN, "bearer {method} {path}");

        let (st_cookie, _) =
            send_with_headers(&router, method, &path, &[("cookie", &cookie)], body).await;
        assert_eq!(st_cookie, StatusCode::FORBIDDEN, "cookie {method} {path}");
    }
}

#[tokio::test]
async fn admin_cookie_auth_and_payload_validation_work_before_db() {
    let (router, _state, auth) = app_with_state();
    let admin_token = issue_token(&auth, "admin", &["ai_hub:admin"]);
    let cookie = format!("devnexus_session={admin_token}");
    let id = Uuid::new_v4();

    // Invalid settings bounds return 422 (proving devnexus_session cookie authenticated admin)
    let (st, body) = send_with_headers(
        &router,
        "PUT",
        "/api/admin/agentflow/settings",
        &[("cookie", &cookie)],
        Some(json!({ "execution_timeout_default": 0 })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "body={body}");

    // Invalid approval resolve status returns 422
    let (st, _) = send_with_headers(
        &router,
        "POST",
        &format!("/api/admin/agentflow/approvals/{id}/resolve"),
        &[("cookie", &cookie)],
        Some(json!({ "status": "maybe" })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // Invalid runtime-command status returns 422
    let (st, _) = send_with_headers(
        &router,
        "POST",
        "/api/admin/agentflow/runtime-commands",
        &[("cookie", &cookie)],
        Some(json!({
            "runtime_id": id,
            "step_id": id,
            "status": "BOGUS_ENUM"
        })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // Empty runtime name returns 422
    let (st, _) = send_with_headers(
        &router,
        "POST",
        "/api/admin/agentflow/runtimes",
        &[("cookie", &cookie)],
        Some(json!({ "name": "   " })),
    )
    .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);

    // Partial PATCH payload for agent & workspace without runtime_id pass JSON deserialization (not 422/405/404)
    let (st, _) = send_with_headers(
        &router,
        "PATCH",
        &format!("/api/admin/agentflow/agents/{id}"),
        &[("cookie", &cookie)],
        Some(json!({ "enabled": false })),
    )
    .await;
    assert_ne!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_ne!(st, StatusCode::METHOD_NOT_ALLOWED);
    assert_ne!(st, StatusCode::UNAUTHORIZED);
    assert_ne!(st, StatusCode::FORBIDDEN);

    let (st, _) = send_with_headers(
        &router,
        "POST",
        "/api/admin/agentflow/workspaces",
        &[("cookie", &cookie)],
        Some(json!({ "name": "Repo", "path": "/repos/app" })),
    )
    .await;
    assert_ne!(st, StatusCode::UNPROCESSABLE_ENTITY);
    assert_ne!(st, StatusCode::UNAUTHORIZED);
    assert_ne!(st, StatusCode::FORBIDDEN);
}

// ---------------------------------------------------------------------------
// SSE & WebSocket ticket + auth guards
// ---------------------------------------------------------------------------

#[tokio::test]
async fn realtime_ticket_and_stream_guards_enforce_scope_and_run_filter() {
    let (router, _state, auth) = app_with_state();
    let user_token = issue_token(&auth, "member", &[]);
    let cookie = format!("devnexus_session={user_token}");
    let run_a = Uuid::new_v4();
    let run_b = Uuid::new_v4();

    // Issue ticket scoped to run_a via cookie
    let (st, body) = send_with_headers(
        &router,
        "POST",
        "/api/admin/agentflow/runs/events/ticket",
        &[("cookie", &cookie)],
        Some(json!({ "run_ids": [run_a] })),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "ticket body: {body}");
    let ticket_json: Value = serde_json::from_str(&body).unwrap();
    let ticket = ticket_json["ticket"].as_str().unwrap().to_string();
    assert_eq!(ticket_json["expires_in"].as_i64(), Some(120));

    // Using a regular session JWT as a ticket (no `agentflow:events` scope) is forbidden
    let (st, _) = send_with_headers(
        &router,
        "GET",
        &format!("/api/admin/agentflow/runs/events/stream?ticket={user_token}"),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Using ticket scoped to run_a to request run_b is forbidden (SSE and WS)
    let (st, _) = send_with_headers(
        &router,
        "GET",
        &format!("/api/admin/agentflow/runs/events/stream?ticket={ticket}&run_ids={run_b}"),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let (st, _) = send_with_headers(
        &router,
        "GET",
        &format!("/api/admin/agentflow/runs/events?ticket={ticket}&run_ids={run_b}"),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Valid ticket passes SSE auth and returns text/event-stream
    let req = Request::builder()
        .method("GET")
        .uri(format!(
            "/api/admin/agentflow/runs/events/stream?ticket={ticket}&run_ids={run_a}"
        ))
        .body(Body::empty())
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ct = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(ct.starts_with("text/event-stream"), "content-type={ct}");

    // Valid ticket on WS endpoint in bare oneshot passes auth and reaches WebSocketUpgrade (426)
    let req = Request::builder()
        .method("GET")
        .uri(format!(
            "/api/admin/agentflow/runs/events?ticket={ticket}&run_ids={run_a}"
        ))
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, "dGhlIHNhbXBsZSBub25jZQ==")
        .body(Body::empty())
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UPGRADE_REQUIRED);
}

// ---------------------------------------------------------------------------
// Live TCP SSE + WebSocket + DagExecutor::run end-to-end streaming test
// ---------------------------------------------------------------------------

#[derive(Default)]
struct TestRunStore {
    steps: Mutex<HashMap<(Uuid, String), RunStep>>,
    run_status: Mutex<HashMap<Uuid, String>>,
}

#[async_trait]
impl RunPersistence for TestRunStore {
    async fn load_agent(&self, _agent_id: Uuid) -> Result<Option<Agent>, String> {
        Ok(None)
    }

    async fn load_provider(&self, _provider_id: Uuid) -> Result<Option<AfProvider>, String> {
        Ok(None)
    }

    async fn set_run_current_step(
        &self,
        _run_id: Uuid,
        _step_id: Option<&str>,
    ) -> Result<(), String> {
        Ok(())
    }

    async fn set_run_status(
        &self,
        run_id: Uuid,
        status: &str,
        _output_ref: Option<&str>,
    ) -> Result<(), String> {
        self.run_status
            .lock()
            .expect("lock")
            .insert(run_id, status.to_string());
        Ok(())
    }

    async fn mark_step_running(
        &self,
        run_id: Uuid,
        step_id: &str,
        _input_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String> {
        let mut g = self.steps.lock().expect("lock");
        let entry = g
            .entry((run_id, step_id.to_string()))
            .or_insert_with(|| RunStep {
                id: Uuid::new_v4(),
                run_id,
                step_id: step_id.to_string(),
                agent_id: None,
                status: "running".to_string(),
                input_artifact_ref: None,
                output_artifact_ref: None,
                error_summary: None,
                started_at: Some(Utc::now()),
                completed_at: None,
                retry_count: 0,
            });
        entry.status = "running".to_string();
        Ok(Some(entry.clone()))
    }

    async fn mark_step_waiting_approval(
        &self,
        _run_id: Uuid,
        _step_id: &str,
    ) -> Result<Option<RunStep>, String> {
        Ok(None)
    }

    async fn mark_step_succeeded(
        &self,
        run_id: Uuid,
        step_id: &str,
        output_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String> {
        let mut g = self.steps.lock().expect("lock");
        if let Some(s) = g.get_mut(&(run_id, step_id.to_string())) {
            s.status = "succeeded".to_string();
            s.output_artifact_ref = output_ref.map(ToString::to_string);
            s.completed_at = Some(Utc::now());
            return Ok(Some(s.clone()));
        }
        Ok(None)
    }

    async fn mark_step_failed(
        &self,
        _run_id: Uuid,
        _step_id: &str,
        _error_summary: &str,
    ) -> Result<Option<RunStep>, String> {
        Ok(None)
    }

    async fn mark_step_skipped(
        &self,
        _run_id: Uuid,
        _step_id: &str,
        _reason: &str,
    ) -> Result<Option<RunStep>, String> {
        Ok(None)
    }

    async fn mark_step_cancelled(
        &self,
        _run_id: Uuid,
        _step_id: &str,
    ) -> Result<Option<RunStep>, String> {
        Ok(None)
    }

    async fn increment_step_retry(
        &self,
        _run_id: Uuid,
        _step_id: &str,
        _error_summary: &str,
    ) -> Result<Option<RunStep>, String> {
        Ok(None)
    }

    async fn create_approval(
        &self,
        _run_id: Uuid,
        _step_id: &str,
        _action: &str,
        _risk_level: &str,
    ) -> Result<Approval, String> {
        Err("unused".to_string())
    }
}

async fn read_ws_text_frame(stream: &mut TcpStream) -> String {
    let mut hdr = [0u8; 2];
    stream.read_exact(&mut hdr).await.expect("ws header");
    let len_byte = hdr[1] & 0x7f;
    let payload_len = match len_byte {
        126 => {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).await.expect("ws ext16");
            u16::from_be_bytes(ext) as usize
        }
        127 => {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).await.expect("ws ext64");
            u64::from_be_bytes(ext) as usize
        }
        n => n as usize,
    };
    let mut payload = vec![0u8; payload_len];
    stream.read_exact(&mut payload).await.expect("ws payload");
    String::from_utf8(payload).expect("utf8 ws frame")
}

#[tokio::test]
async fn live_sse_and_websocket_stream_filtered_dag_events_in_dependency_order() {
    let (router, state, auth) = app_with_state();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let admin_token = issue_token(&auth, "admin", &["ai_hub:admin"]);
    let target_run_id = Uuid::new_v4();
    let ignored_run_id = Uuid::new_v4();
    let base_url = format!("http://{addr}");
    let client = reqwest::Client::new();

    // 1. Obtain short-lived scoped ticket using devnexus_session cookie
    let ticket_resp = client
        .post(format!("{base_url}/api/admin/agentflow/runs/events/ticket"))
        .header("Cookie", format!("devnexus_session={admin_token}"))
        .json(&json!({ "run_ids": [target_run_id] }))
        .send()
        .await
        .unwrap();
    assert_eq!(ticket_resp.status(), reqwest::StatusCode::OK);
    let ticket_body: Value = ticket_resp.json().await.unwrap();
    let ticket = ticket_body["ticket"].as_str().unwrap().to_string();

    // 2. Connect live SSE stream
    let mut sse_resp = client
        .get(format!(
            "{base_url}/api/admin/agentflow/runs/events/stream?ticket={ticket}&run_ids={target_run_id}"
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), reqwest::StatusCode::OK);
    let first_sse_chunk = sse_resp.chunk().await.unwrap().unwrap();
    let first_sse_text = String::from_utf8_lossy(&first_sse_chunk);
    assert!(
        first_sse_text.contains("\"type\":\"connected\""),
        "expected initial SSE connected event, got: {first_sse_text}"
    );

    // 3. Connect live WebSocket via raw HTTP/1.1 Upgrade handshake (using %2C-encoded run_ids)
    let mut ws_stream = TcpStream::connect(addr).await.unwrap();
    let ws_req = format!(
        "GET /api/admin/agentflow/runs/events?ticket={ticket}&run_ids={target_run_id}%2C{target_run_id} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    ws_stream.write_all(ws_req.as_bytes()).await.unwrap();
    let mut resp_buf = Vec::new();
    let mut byte = [0u8; 1];
    while !resp_buf.windows(4).any(|w| w == b"\r\n\r\n") {
        ws_stream.read_exact(&mut byte).await.unwrap();
        resp_buf.push(byte[0]);
    }
    let handshake_resp = String::from_utf8_lossy(&resp_buf);
    assert!(
        handshake_resp.starts_with("HTTP/1.1 101 Switching Protocols"),
        "expected 101 upgrade, got: {handshake_resp}"
    );
    let ws_connected: RunEvent =
        serde_json::from_str(&read_ws_text_frame(&mut ws_stream).await).unwrap();
    assert_eq!(ws_connected.event_type, "connected");

    // 4. Emit an event for an unrelated run (must be filtered out) + execute a real DAG run
    state.emit_event(RunEvent {
        event_type: "run.started".to_string(),
        run_id: ignored_run_id.to_string(),
        timestamp: Utc::now(),
        data: json!({}),
    });

    let wf = Workflow {
        id: Uuid::new_v4(),
        name: "live-stream-wf".to_string(),
        mode: "automated".to_string(),
        definition_json: json!({
            "steps": [
                { "id": "step_1", "name": "Step 1", "depends_on": [] },
                { "id": "step_2", "name": "Step 2", "depends_on": ["step_1"] }
            ]
        }),
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };
    let steps = parse_workflow_steps(&wf.definition_json);
    let report = execute_run(RunExecutionConfig {
        run_id: target_run_id,
        workflow: wf,
        steps,
        step_db_ids: HashMap::new(),
        run_input_ref: None,
        settings: AgentFlowSettings::default(),
        persistence: Arc::new(TestRunStore::default()),
        control: Arc::new(RunControlRegistry::new()),
        events_tx: state.events_tx.clone(),
        http: reqwest::Client::new(),
        runtime_id: None,
        tool_runtime: None,
    })
    .await
    .unwrap();
    assert_eq!(report.state, RunState::Succeeded);

    // 5. Read live WebSocket frames until `workflow.completed`
    let mut ws_events = Vec::new();
    for _ in 0..20 {
        let ev: RunEvent = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            read_ws_text_frame(&mut ws_stream),
        )
        .await
        .expect("ws frame timeout")
        .pipe(|s| serde_json::from_str(&s).unwrap());
        assert_eq!(ev.run_id, target_run_id.to_string());
        let done = ev.event_type == "workflow.completed";
        ws_events.push(ev);
        if done {
            break;
        }
    }
    assert!(
        ws_events
            .iter()
            .any(|e| e.event_type == "workflow.completed"),
        "expected workflow.completed over WS"
    );

    // Verify dependency order on WS events
    let step1_ok = ws_events
        .iter()
        .position(|e| {
            e.event_type == "step.status_changed"
                && e.data.get("step_id").and_then(|v| v.as_str()) == Some("step_1")
                && e.data.get("new_status").and_then(|v| v.as_str()) == Some("succeeded")
        })
        .unwrap();
    let step2_run = ws_events
        .iter()
        .position(|e| {
            e.event_type == "step.status_changed"
                && e.data.get("step_id").and_then(|v| v.as_str()) == Some("step_2")
                && e.data.get("new_status").and_then(|v| v.as_str()) == Some("running")
        })
        .unwrap();
    assert!(step1_ok < step2_run);

    // 6. Read SSE stream chunks and verify filtered target_run_id events arrived (and ignored_run_id did NOT)
    let mut sse_buf = String::new();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
    while tokio::time::Instant::now() < deadline && !sse_buf.contains("\"workflow.completed\"") {
        if let Ok(Ok(Some(chunk))) =
            tokio::time::timeout(std::time::Duration::from_millis(500), sse_resp.chunk()).await
        {
            sse_buf.push_str(&String::from_utf8_lossy(&chunk));
        }
    }
    assert!(sse_buf.contains("\"workflow.completed\""), "sse={sse_buf}");
    assert!(
        !sse_buf.contains(&ignored_run_id.to_string()),
        "SSE should filter out unsubscribed run_ids"
    );

    let _unused: HashSet<String> = HashSet::new();
    server.abort();
}

/// Test that `ensure_default_ai_hub_provider` is idempotent - calling it
/// multiple times creates at most one provider record.
/// Requires TEST_DATABASE_URL to be set.
#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL pointing at a disposable PostgreSQL database"]
async fn ensure_default_ai_hub_provider_is_idempotent() {
    use sqlx::postgres::PgPoolOptions;
    use svc_agentflow::api::repo::{ensure_default_ai_hub_provider, list_providers};

    let Some(url) = std::env::var("TEST_DATABASE_URL")
        .ok()
        .filter(|u| !u.trim().is_empty())
    else {
        eprintln!("skipping: TEST_DATABASE_URL not set");
        return;
    };

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("connect to test database");

    // First call - should create the provider
    let p1 = ensure_default_ai_hub_provider(&pool)
        .await
        .expect("first call succeeds");
    assert!(p1.is_some(), "first call should create provider");
    let id1 = p1.unwrap().id;

    // Second call - should return the same provider (idempotent)
    let p2 = ensure_default_ai_hub_provider(&pool)
        .await
        .expect("second call succeeds");
    assert!(p2.is_some(), "second call should return provider");
    let id2 = p2.unwrap().id;

    assert_eq!(id1, id2, "both calls should return the same provider id");

    // Verify only one provider exists with type=ai-hub
    let all = list_providers(&pool).await.expect("list providers");
    let ai_hub_count = all.iter().filter(|p| p.type_ == "ai-hub").count();
    assert_eq!(ai_hub_count, 1, "exactly one ai-hub provider should exist");
}

trait PipeExt: Sized {
    fn pipe<U>(self, f: impl FnOnce(Self) -> U) -> U {
        f(self)
    }
}
impl<T> PipeExt for T {}
