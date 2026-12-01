use af_protocol::{CommandOutcome, ToolKind};
use async_trait::async_trait;
use axum::{extract::State, routing::post, Json, Router};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use svc_agentflow::api::{
    executor::ApprovalDecision,
    llm_client::LlmTarget,
    model::{AfProvider, Agent, RunEvent},
    tool_loop::{self, LoopCtx, LoopLimits, QueuedToolCall, ToolApprovalRequest, ToolRuntime},
};
use tokio::{
    net::TcpListener,
    sync::{broadcast, oneshot, Mutex, Notify},
};
use uuid::Uuid;

#[derive(Clone)]
struct MockTurn {
    message: Value,
    usage: Value,
}

impl MockTurn {
    fn final_answer(content: &str, tokens: u32) -> Self {
        Self {
            message: json!({"role": "assistant", "content": content}),
            usage: json!({"total_tokens": tokens}),
        }
    }

    fn tool_call(name: &str, arguments: Value, tokens: u32) -> Self {
        Self {
            message: json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": format!("call-{name}"),
                    "type": "function",
                    "function": {"name": name, "arguments": arguments}
                }]
            }),
            usage: json!({"total_tokens": tokens}),
        }
    }
}

#[derive(Default)]
struct MockLlmState {
    turns: Mutex<VecDeque<MockTurn>>,
    requests: Mutex<Vec<Value>>,
}

async fn mock_chat(
    State(state): State<Arc<MockLlmState>>,
    Json(request): Json<Value>,
) -> Json<Value> {
    state.requests.lock().await.push(request);
    let turn = state
        .turns
        .lock()
        .await
        .pop_front()
        .unwrap_or_else(|| MockTurn::final_answer("done", 1));
    Json(json!({
        "choices": [{"message": turn.message, "finish_reason": "stop"}],
        "usage": turn.usage
    }))
}

struct MockLlm {
    target: LlmTarget,
    state: Arc<MockLlmState>,
    task: tokio::task::JoinHandle<()>,
}

impl MockLlm {
    async fn start(turns: Vec<MockTurn>) -> Self {
        let state = Arc::new(MockLlmState::default());
        *state.turns.lock().await = turns.into();
        let app = Router::new()
            .route("/v1/chat/completions", post(mock_chat))
            .with_state(state.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            target: LlmTarget {
                base_url: format!("http://{address}/v1"),
                api_key: "test-key".to_string(),
                model: "mock-model".to_string(),
            },
            state,
            task,
        }
    }

    async fn requests(&self) -> Vec<Value> {
        self.state.requests.lock().await.clone()
    }
}

impl Drop for MockLlm {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
struct FakeRuntime {
    online: bool,
    outcomes: Mutex<VecDeque<CommandOutcome>>,
    queued: Mutex<Vec<QueuedToolCall>>,
    cancelled: Mutex<Vec<Uuid>>,
    wait_for_cancel: AtomicBool,
    approval_approved: bool,
    approval_receiver: Mutex<Option<oneshot::Receiver<bool>>>,
    approval_started: Notify,
}

impl FakeRuntime {
    fn with_outcomes(online: bool, outcomes: Vec<CommandOutcome>) -> Self {
        Self {
            online,
            outcomes: Mutex::new(outcomes.into()),
            ..Self::default()
        }
    }

    fn with_approval(approved: bool) -> Self {
        Self {
            online: true,
            approval_approved: approved,
            ..Self::default()
        }
    }
}

#[async_trait]
impl ToolRuntime for FakeRuntime {
    async fn is_online(&self, _runtime_id: Uuid) -> Result<bool, String> {
        Ok(self.online)
    }

    async fn request_approval(
        &self,
        _request: ToolApprovalRequest,
        _events_tx: &broadcast::Sender<RunEvent>,
        cancel_flag: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
    ) -> Result<ApprovalDecision, String> {
        self.approval_started.notify_one();
        let receiver = self.approval_receiver.lock().await.take();
        let approved = match receiver {
            Some(receiver) => {
                let mut receiver = Box::pin(receiver);
                loop {
                    if cancel_flag.load(Ordering::SeqCst) {
                        return Err("Run cancelled during mock approval".to_string());
                    }
                    tokio::select! {
                        result = &mut receiver => break result.map_err(|error| error.to_string())?,
                        _ = cancel_notify.notified() => {}
                        _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                    }
                }
            }
            None => self.approval_approved,
        };
        Ok(ApprovalDecision {
            approved,
            note: Some("rejected by test".to_string()),
        })
    }

    async fn enqueue(&self, call: QueuedToolCall) -> Result<Uuid, String> {
        self.queued.lock().await.push(call);
        Ok(Uuid::new_v4())
    }

    async fn wait_outcome(
        &self,
        command_id: Uuid,
        run_id: Uuid,
        cancel_flag: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
        timeout: Duration,
    ) -> Result<CommandOutcome, String> {
        if self.wait_for_cancel.load(Ordering::SeqCst) {
            if cancel_flag.load(Ordering::SeqCst) {
                self.cancel(command_id, run_id).await?;
                return Ok(CommandOutcome::Cancelled);
            }
            tokio::select! {
                _ = cancel_notify.notified() => {
                    self.cancel(command_id, run_id).await?;
                    Ok(CommandOutcome::Cancelled)
                }
                _ = tokio::time::sleep(timeout) => Err("mock wait timed out".to_string()),
            }
        } else {
            Ok(self
                .outcomes
                .lock()
                .await
                .pop_front()
                .unwrap_or_else(|| CommandOutcome::Ok {
                    output: json!({"ok": true}),
                    truncated: false,
                }))
        }
    }

    async fn cancel(&self, command_id: Uuid, _run_id: Uuid) -> Result<(), String> {
        self.cancelled.lock().await.push(command_id);
        Ok(())
    }
}

fn agent(allowed_tools: &[&str]) -> Agent {
    Agent {
        id: Uuid::new_v4(),
        name: "test-agent".to_string(),
        description: None,
        role: "assistant".to_string(),
        engine: "llm".to_string(),
        provider_id: None,
        model: Some("mock-model".to_string()),
        system_instructions: None,
        capabilities_json: json!(["tools"]),
        permissions_json: json!({
            "tool_policy": {"allowed_tools": allowed_tools}
        }),
        workspace_permissions_json: json!({}),
        timeout_seconds: 30,
        retry_policy_json: json!({}),
        enabled: true,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

fn provider(target: &LlmTarget) -> AfProvider {
    AfProvider {
        id: Uuid::new_v4(),
        name: "mock-provider".to_string(),
        type_: "ai-hub".to_string(),
        config_schema_json: json!({
            "default_model": target.model.clone(),
        }),
        enabled: true,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

struct LoopHarness {
    run_id: Uuid,
    step_id: Uuid,
    runtime_id: Uuid,
    cancel_flag: Arc<AtomicBool>,
    cancel_notify: Arc<Notify>,
    http: reqwest::Client,
    events: broadcast::Sender<RunEvent>,
    event_rx: broadcast::Receiver<RunEvent>,
}

impl LoopHarness {
    fn new() -> Self {
        let (events, event_rx) = broadcast::channel(64);
        Self {
            run_id: Uuid::new_v4(),
            step_id: Uuid::new_v4(),
            runtime_id: Uuid::new_v4(),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            http: reqwest::Client::new(),
            events,
            event_rx,
        }
    }
}

fn loop_ctx<'a>(
    harness: &'a LoopHarness,
    llm: &'a MockLlm,
    runtime: &'a dyn ToolRuntime,
    agent: &'a Agent,
    provider: &'a AfProvider,
) -> LoopCtx<'a> {
    LoopCtx {
        run_id: harness.run_id,
        step_id: harness.step_id,
        step_key: "test-step",
        runtime_id: harness.runtime_id,
        agent,
        provider,
        target: &llm.target,
        prompt: "run the step",
        http: &harness.http,
        events_tx: &harness.events,
        runtime,
        cancel_flag: harness.cancel_flag.clone(),
        cancel_notify: harness.cancel_notify.clone(),
    }
}

fn limits() -> LoopLimits {
    LoopLimits {
        max_iterations: 20,
        max_total_tokens: 200_000,
        repeat_threshold: 3,
    }
}

#[tokio::test]
async fn loop_ends_when_no_tool_calls() {
    let llm = MockLlm::start(vec![MockTurn::final_answer("finished", 5)]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let result = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    assert_eq!(result["content"], "finished");
    assert!(runtime.queued.lock().await.is_empty());
}

#[tokio::test]
async fn model_review_rejects_prompts_over_token_cap_before_http_request() {
    let llm = MockLlm::start(vec![MockTurn::final_answer("should not run", 1)]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();
    let prompt = "x".repeat(70_000);
    let mut ctx = loop_ctx(&harness, &llm, &runtime, &agent, &provider);
    ctx.step_key = "model_review";
    ctx.prompt = &prompt;

    let error = tool_loop::run(&ctx, limits()).await.unwrap_err();

    assert!(error.contains("16000"));
    assert!(llm.requests().await.is_empty());
}

#[tokio::test]
async fn tool_policy_only_exposes_allowlisted_tools() {
    let llm = MockLlm::start(vec![MockTurn::final_answer("finished", 1)]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    let requests = llm.requests().await;
    let tools = requests[0]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0]["function"]["name"], "fs_read");
}

#[tokio::test]
async fn loop_stops_at_max_iterations_with_failed_state() {
    let turns = (0..21)
        .map(|n| MockTurn::tool_call("fs_read", json!({"path": format!("file-{n}")}), 1))
        .collect();
    let llm = MockLlm::start(turns).await;
    let outcomes = (0..20)
        .map(|_| CommandOutcome::Ok {
            output: json!({"contents": "ok"}),
            truncated: false,
        })
        .collect();
    let runtime = FakeRuntime::with_outcomes(true, outcomes);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let error = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap_err();

    assert!(error.contains("iteration"));
    assert_eq!(runtime.queued.lock().await.len(), 20);
    assert_eq!(llm.requests().await.len(), 20);
}

#[tokio::test]
async fn loop_stops_when_token_budget_exceeded() {
    let llm = MockLlm::start(vec![MockTurn::final_answer("too much", 200_001)]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let error = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap_err();

    assert!(error.contains("token"));
}

#[tokio::test]
async fn loop_detects_identical_call_repeated_3_times() {
    let repeated = || MockTurn::tool_call("fs_read", json!("{ \"path\" : \"same.txt\" }"), 1);
    let llm = MockLlm::start(vec![repeated(), repeated(), repeated()]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let error = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap_err();

    assert!(error.contains("repeated"));
    assert_eq!(runtime.queued.lock().await.len(), 2);
}

#[tokio::test]
async fn loop_handles_malformed_tool_arguments_json() {
    let malformed = || MockTurn::tool_call("fs_read", json!("{not-json"), 1);
    let llm = MockLlm::start(vec![malformed(), malformed()]).await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let error = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap_err();

    assert!(error.contains("malformed"));
    assert!(runtime.queued.lock().await.is_empty());
    let requests = llm.requests().await;
    assert!(requests[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|message| message["role"] == "tool"));
}

#[tokio::test]
async fn loop_unknown_tool_name_returns_error_to_model() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call("delete_everything", json!({}), 1),
        MockTurn::final_answer("recovered", 1),
    ])
    .await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let result = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    assert_eq!(result["content"], "recovered");
    let requests = llm.requests().await;
    assert!(requests[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|message| message["role"] == "tool"
            && message["content"]
                .as_str()
                .unwrap()
                .to_ascii_lowercase()
                .contains("unknown tool")));
    assert!(runtime.queued.lock().await.is_empty());
}

#[tokio::test]
async fn cancel_during_tool_wait_cancels_command() {
    let llm = MockLlm::start(vec![MockTurn::tool_call(
        "fs_read",
        json!({"path": "slow.txt"}),
        1,
    )])
    .await;
    let runtime = Arc::new(FakeRuntime::with_outcomes(true, vec![]));
    runtime.wait_for_cancel.store(true, Ordering::SeqCst);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = Arc::new(LoopHarness::new());
    let ctx = loop_ctx(&harness, &llm, runtime.as_ref(), &agent, &provider);
    let cancel_flag = harness.cancel_flag.clone();
    let cancel_notify = harness.cancel_notify.clone();
    let cancel_task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(10)).await;
        cancel_flag.store(true, Ordering::SeqCst);
        cancel_notify.notify_waiters();
    });

    let result = tokio::time::timeout(Duration::from_secs(1), tool_loop::run(&ctx, limits()))
        .await
        .expect("tool wait must not hang");
    cancel_task.await.unwrap();

    assert!(result.unwrap_err().contains("cancel"));
    assert_eq!(runtime.cancelled.lock().await.len(), 1);
}

#[tokio::test]
async fn approval_rejected_returns_tool_error_to_model() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call("fs_write", json!({"path": "out.txt", "content": "x"}), 1),
        MockTurn::final_answer("handled rejection", 1),
    ])
    .await;
    let runtime = FakeRuntime::with_approval(false);
    let agent = agent(&["fs_write"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    let result = tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    assert_eq!(result["content"], "handled rejection");
    assert!(runtime.queued.lock().await.is_empty());
    let requests = llm.requests().await;
    assert!(requests[1]["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|message| message["role"] == "tool"
            && message["content"]
                .as_str()
                .unwrap()
                .contains("Approval rejected")));
}

#[tokio::test]
async fn write_is_not_queued_until_approval_is_granted() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call("fs_write", json!({"path": "out.txt", "content": "x"}), 1),
        MockTurn::final_answer("written", 1),
    ])
    .await;
    let runtime = Arc::new(FakeRuntime::with_approval(false));
    let (approval_tx, approval_rx) = oneshot::channel();
    *runtime.approval_receiver.lock().await = Some(approval_rx);
    let agent = agent(&["fs_write"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();
    let ctx = loop_ctx(&harness, &llm, runtime.as_ref(), &agent, &provider);
    let mut run = Box::pin(tool_loop::run(&ctx, limits()));

    tokio::select! {
        _ = runtime.approval_started.notified() => {}
        result = &mut run => panic!("run ended before approval: {result:?}"),
    }
    assert!(runtime.queued.lock().await.is_empty());

    approval_tx.send(true).expect("approval waiter is active");
    let result = run.await.unwrap();
    assert_eq!(result["content"], "written");
    let queued = runtime.queued.lock().await;
    assert_eq!(queued.len(), 1);
    assert!(!queued[0].requires_approval);
}

#[tokio::test]
async fn cancelling_during_approval_does_not_enqueue_write() {
    let llm = MockLlm::start(vec![MockTurn::tool_call(
        "fs_write",
        json!({"path": "out.txt", "content": "x"}),
        1,
    )])
    .await;
    let runtime = Arc::new(FakeRuntime::with_approval(true));
    let (_approval_tx, approval_rx) = oneshot::channel();
    *runtime.approval_receiver.lock().await = Some(approval_rx);
    let agent = agent(&["fs_write"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();
    let ctx = loop_ctx(&harness, &llm, runtime.as_ref(), &agent, &provider);
    let mut run = Box::pin(tool_loop::run(&ctx, limits()));

    tokio::select! {
        _ = runtime.approval_started.notified() => {}
        result = &mut run => panic!("run ended before approval: {result:?}"),
    }
    harness.cancel_flag.store(true, Ordering::SeqCst);
    harness.cancel_notify.notify_waiters();

    let result = tokio::time::timeout(Duration::from_secs(1), &mut run)
        .await
        .expect("cancelled approval must not hang");
    assert!(result.unwrap_err().contains("cancel"));
    assert!(runtime.queued.lock().await.is_empty());
}

#[tokio::test]
async fn readonly_exec_command_does_not_require_approval() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call("exec", json!({"program": "git", "args": ["status"]}), 1),
        MockTurn::final_answer("done", 1),
    ])
    .await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["exec"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    assert!(!runtime.queued.lock().await[0].requires_approval);
}

#[tokio::test]
async fn no_online_runtime_falls_back_to_legacy_single_call() {
    let llm = MockLlm::start(vec![MockTurn::final_answer("legacy", 1)]).await;
    let runtime = FakeRuntime::with_outcomes(false, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);

    assert!(!tool_loop::should_use_tool_loop(&agent, false));
    let response = svc_agentflow::api::llm_client::chat_turn(
        &reqwest::Client::new(),
        &llm.target,
        &[json!({"role": "user", "content": "run the step"})],
        None,
        Duration::from_secs(5),
    )
    .await
    .unwrap();

    assert_eq!(response.content.as_deref(), Some("legacy"));
    assert!(runtime.queued.lock().await.is_empty());
    assert_eq!(llm.requests().await.len(), 1);
    assert!(llm.requests().await[0].get("tools").is_none());
    assert_eq!(provider.type_, "ai-hub");
}

#[tokio::test]
async fn tool_output_in_events_is_redacted() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call(
            "fs_read",
            json!({"path": "secret.txt", "API_KEY": "call-secret"}),
            1,
        ),
        MockTurn::final_answer("done", 1),
    ])
    .await;
    let runtime = FakeRuntime::with_outcomes(
        true,
        vec![CommandOutcome::Ok {
            output: json!({"text": "sk-test-secret Authorization: Bearer abc123 API_KEY=\"top secret\""}),
            truncated: false,
        }],
    );
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let mut harness = LoopHarness::new();

    tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    let events: Vec<_> = std::iter::from_fn(|| harness.event_rx.try_recv().ok()).collect();
    let result_event = events
        .iter()
        .find(|event| event.event_type == "tool_result")
        .expect("tool_result event emitted");
    let serialized = result_event.data.to_string();
    assert!(!serialized.contains("sk-test-secret"));
    assert!(!serialized.contains("abc123"));
    assert!(!serialized.contains("top secret"));
    let call_event = events
        .iter()
        .find(|event| event.event_type == "tool_call")
        .expect("tool_call event emitted");
    assert!(!call_event.data.to_string().contains("call-secret"));
}

#[tokio::test]
async fn tool_calls_use_run_step_iteration_index_idempotency_key() {
    let llm = MockLlm::start(vec![
        MockTurn::tool_call("fs_read", json!({"path": "one"}), 1),
        MockTurn::tool_call("fs_read", json!({"path": "two"}), 1),
        MockTurn::final_answer("done", 1),
    ])
    .await;
    let runtime = FakeRuntime::with_outcomes(true, vec![]);
    let agent = agent(&["fs_read"]);
    let provider = provider(&llm.target);
    let harness = LoopHarness::new();

    tool_loop::run(
        &loop_ctx(&harness, &llm, &runtime, &agent, &provider),
        limits(),
    )
    .await
    .unwrap();

    let queued = runtime.queued.lock().await;
    assert_eq!(queued.len(), 2);
    assert_eq!(
        queued[0].idempotency_key,
        format!("{}:test-step:0:0", harness.run_id)
    );
    assert_eq!(
        queued[1].idempotency_key,
        format!("{}:test-step:1:0", harness.run_id)
    );
    assert_eq!(queued[0].kind, ToolKind::FsRead);
}
