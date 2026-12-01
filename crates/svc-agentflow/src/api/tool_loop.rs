use super::{
    command_queue,
    executor::{emit_event, make_run_event, ApprovalDecision, RunControlRegistry},
    llm_client::{self, LlmTarget, ToolCall},
    loop_guard::{redact_value, LoopGuard},
    model::{AfProvider, Agent, RunEvent},
    repo,
    tool_catalog::{self, tool_name},
};
use af_protocol::{CommandOutcome, ToolKind};
use async_trait::async_trait;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::{broadcast, Notify};
use uuid::Uuid;

pub use super::loop_guard::LoopLimits;

const TOOL_TIMEOUT: Duration = Duration::from_secs(30);
const MODEL_REVIEW_TOKEN_CAP: usize = 16_000;

#[derive(Debug, Clone)]
pub struct QueuedToolCall {
    pub runtime_id: Uuid,
    pub run_id: Uuid,
    pub step_id: Uuid,
    pub kind: ToolKind,
    pub args: Value,
    pub idempotency_key: String,
    pub requires_approval: bool,
    pub timeout_secs: u32,
}

#[derive(Debug, Clone)]
pub struct ToolApprovalRequest {
    pub run_id: Uuid,
    pub step_key: String,
    pub approval_key: String,
    pub tool_name: String,
}

#[async_trait]
pub trait ToolRuntime: Send + Sync {
    async fn is_online(&self, runtime_id: Uuid) -> Result<bool, String>;
    async fn request_approval(
        &self,
        _request: ToolApprovalRequest,
        _events_tx: &broadcast::Sender<RunEvent>,
        _cancel_flag: Arc<AtomicBool>,
        _cancel_notify: Arc<Notify>,
    ) -> Result<ApprovalDecision, String> {
        Err("Tool approval is unavailable".to_string())
    }
    async fn enqueue(&self, call: QueuedToolCall) -> Result<Uuid, String>;
    async fn wait_outcome(
        &self,
        command_id: Uuid,
        run_id: Uuid,
        cancel_flag: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
        timeout: Duration,
    ) -> Result<CommandOutcome, String>;
    async fn cancel(&self, command_id: Uuid, run_id: Uuid) -> Result<(), String>;
}

pub struct PgToolRuntime {
    pool: PgPool,
    control: Arc<RunControlRegistry>,
}

impl PgToolRuntime {
    pub fn new(pool: PgPool, control: Arc<RunControlRegistry>) -> Self {
        Self { pool, control }
    }

    async fn close_approval(&self, run_id: Uuid, approval_id: Uuid, reason: &str) {
        self.control
            .resolve_approval_by_id(approval_id, false, Some(reason.to_string()));
        if let Err(error) =
            repo::resolve_approval(&self.pool, approval_id, "rejected", None, Some(reason)).await
        {
            tracing::warn!(%run_id, %approval_id, %error, "Failed to close tool approval");
        }
    }
}

#[async_trait]
impl ToolRuntime for PgToolRuntime {
    async fn is_online(&self, runtime_id: Uuid) -> Result<bool, String> {
        sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM agentflow_runtimes
                 WHERE id = $1 AND LOWER(status) = 'connected'
                   AND last_heartbeat >= NOW() - INTERVAL '30 seconds'
             )",
        )
        .bind(runtime_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn request_approval(
        &self,
        request: ToolApprovalRequest,
        events_tx: &broadcast::Sender<RunEvent>,
        cancel_flag: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
    ) -> Result<ApprovalDecision, String> {
        let ToolApprovalRequest {
            run_id,
            step_key,
            approval_key,
            tool_name,
        } = request;
        if cancel_flag.load(Ordering::SeqCst) {
            return Err("Run cancelled while waiting for tool approval".to_string());
        }

        let action = format!("Approve {tool_name} tool call");
        let approval = repo::create_approval(&self.pool, run_id, &step_key, &action, "high")
            .await
            .map_err(|error| error.to_string())?;
        let receiver = self
            .control
            .register_approval(run_id, &approval_key, approval.id);

        match repo::mark_step_waiting_approval(&self.pool, run_id, &step_key).await {
            Ok(Some(_)) => {}
            Ok(None) => {
                self.close_approval(run_id, approval.id, "Run step not found")
                    .await;
                return Err("Run step not found while requesting tool approval".to_string());
            }
            Err(error) => {
                self.close_approval(run_id, approval.id, "Approval persistence failed")
                    .await;
                return Err(error.to_string());
            }
        }
        match repo::set_run_status(&self.pool, run_id, "waiting_approval").await {
            Ok(Some(_)) => {}
            Ok(None) => {
                self.close_approval(run_id, approval.id, "Run not found")
                    .await;
                return Err("Run not found while requesting tool approval".to_string());
            }
            Err(error) => {
                self.close_approval(run_id, approval.id, "Approval persistence failed")
                    .await;
                return Err(error.to_string());
            }
        }

        emit_event(
            events_tx,
            make_run_event(
                "approval.requested",
                run_id,
                json!({
                    "approval_id": approval.id.to_string(),
                    "step_id": step_key,
                    "action": approval.action,
                    "risk_level": approval.risk_level,
                }),
            ),
        );

        let mut receiver = Box::pin(receiver);
        let decision = loop {
            if cancel_flag.load(Ordering::SeqCst) {
                self.close_approval(run_id, approval.id, "Run cancelled")
                    .await;
                return Err("Run cancelled while waiting for tool approval".to_string());
            }

            tokio::select! {
                result = &mut receiver => {
                    break result.unwrap_or_else(|_| ApprovalDecision {
                        approved: false,
                        note: Some("Approval channel closed".to_string()),
                    });
                }
                _ = cancel_notify.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
            }
        };

        if cancel_flag.load(Ordering::SeqCst) {
            return Err("Run cancelled while waiting for tool approval".to_string());
        }

        if repo::set_run_status(&self.pool, run_id, "running")
            .await
            .map_err(|error| error.to_string())?
            .is_none()
        {
            return Err("Run disappeared after tool approval".to_string());
        }
        if repo::mark_step_running(&self.pool, run_id, &step_key, None)
            .await
            .map_err(|error| error.to_string())?
            .is_none()
        {
            return Err("Run step disappeared after tool approval".to_string());
        }

        Ok(decision)
    }

    async fn enqueue(&self, call: QueuedToolCall) -> Result<Uuid, String> {
        let payload = json!({
            "args": call.args,
            "requires_approval": call.requires_approval,
            "timeout_secs": call.timeout_secs,
        });
        command_queue::enqueue(
            &self.pool,
            call.runtime_id,
            call.step_id,
            tool_name(call.kind),
            &payload,
            &call.idempotency_key,
        )
        .await
        .map_err(|error| error.to_string())
    }

    async fn wait_outcome(
        &self,
        command_id: Uuid,
        run_id: Uuid,
        cancel_flag: Arc<AtomicBool>,
        cancel_notify: Arc<Notify>,
        timeout: Duration,
    ) -> Result<CommandOutcome, String> {
        command_queue::wait_outcome(
            &self.pool,
            command_id,
            run_id,
            cancel_flag,
            cancel_notify,
            timeout,
        )
        .await
    }

    async fn cancel(&self, command_id: Uuid, run_id: Uuid) -> Result<(), String> {
        command_queue::cancel(&self.pool, command_id, run_id)
            .await
            .map_err(|error| error.to_string())
    }
}

pub struct LoopCtx<'a> {
    pub run_id: Uuid,
    pub step_id: Uuid,
    pub step_key: &'a str,
    pub runtime_id: Uuid,
    pub agent: &'a Agent,
    pub provider: &'a AfProvider,
    pub target: &'a LlmTarget,
    pub prompt: &'a str,
    pub http: &'a reqwest::Client,
    pub events_tx: &'a broadcast::Sender<RunEvent>,
    pub runtime: &'a dyn ToolRuntime,
    pub cancel_flag: Arc<AtomicBool>,
    pub cancel_notify: Arc<Notify>,
}

pub fn should_use_tool_loop(agent: &Agent, runtime_online: bool) -> bool {
    agent.supports_tools() && runtime_online
}

pub async fn run(ctx: &LoopCtx<'_>, limits: LoopLimits) -> Result<Value, String> {
    let mut guard = LoopGuard::new(limits)?;
    let policy = ctx.agent.tool_policy()?;
    let allowed = policy.allowed_tools;
    let tools = tool_catalog::definitions(&allowed)?;
    let mut messages = Vec::new();
    if let Some(system) = ctx
        .agent
        .system_instructions
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        messages.push(json!({"role": "system", "content": system}));
    }
    messages.push(json!({"role": "user", "content": ctx.prompt}));

    for iteration in 0..guard.max_iterations() {
        if ctx.cancel_flag.load(Ordering::SeqCst) {
            return Err("Run cancelled".to_string());
        }
        if ctx.step_key == "model_review" {
            let estimated_tokens = estimate_prompt_tokens(&messages)?;
            if estimated_tokens > MODEL_REVIEW_TOKEN_CAP {
                return Err(format!(
                    "Model review prompt estimate ({estimated_tokens} tokens) exceeds the {MODEL_REVIEW_TOKEN_CAP}-token cap"
                ));
            }
        }
        let turn = llm_client::chat_turn_with_policy(
            ctx.http,
            ctx.target,
            &messages,
            (!tools.is_empty()).then_some(tools.as_slice()),
            Duration::from_secs(ctx.agent.timeout_seconds.max(1) as u64),
            ctx.step_key == "model_review",
        )
        .await?;
        guard.record_turn(&turn)?;
        if turn.tool_calls.is_empty() {
            return Ok(json!({
                "content": turn.content,
                "usage": turn.usage,
            }));
        }

        fn estimate_prompt_tokens(messages: &[Value]) -> Result<usize, String> {
            let serialized = serde_json::to_string(messages)
                .map_err(|error| format!("Could not estimate model review prompt size: {error}"))?;
            Ok(serialized.chars().count().div_ceil(4))
        }

        messages.push(assistant_tool_message(
            &turn.tool_calls,
            turn.content.as_deref(),
        ));
        for (index, call) in turn.tool_calls.iter().enumerate() {
            let raw_args = call.function.arguments.clone();
            emit_tool_call(ctx, call, &raw_args);
            let parsed_args = tool_catalog::parse_arguments(&raw_args);
            let signature = parsed_args
                .as_ref()
                .map(|args| call_signature(call, args))
                .unwrap_or_else(|_| call_signature(call, &raw_args));
            guard.record_call(signature, call.id.clone(), parsed_args.is_err())?;
            if parsed_args.is_err() {
                append_tool_error(
                    ctx,
                    &mut messages,
                    call,
                    "Malformed tool arguments; provide valid JSON and retry once.",
                );
                continue;
            }
            let args = match parsed_args {
                Ok(args) => args,
                Err(()) => return Err("Tool loop could not decode tool arguments".to_string()),
            };
            let Some(kind) = tool_catalog::parse_kind(&call.function.name) else {
                append_tool_error(
                    ctx,
                    &mut messages,
                    call,
                    &format!("Unknown tool: {}", call.function.name),
                );
                continue;
            };
            if !allowed.iter().any(|name| name == &call.function.name) {
                append_tool_error(ctx, &mut messages, call, "Tool is not permitted by policy.");
                continue;
            }

            let idempotency_key =
                format!("{}:{}:{}:{}", ctx.run_id, ctx.step_key, iteration, index);
            let requires_approval = tool_catalog::requires_approval(kind, &args);
            if requires_approval {
                let approval_key = format!("{}::tool::{}", ctx.step_key, call.id);
                let decision = ctx
                    .runtime
                    .request_approval(
                        ToolApprovalRequest {
                            run_id: ctx.run_id,
                            step_key: ctx.step_key.to_string(),
                            approval_key,
                            tool_name: call.function.name.clone(),
                        },
                        ctx.events_tx,
                        ctx.cancel_flag.clone(),
                        ctx.cancel_notify.clone(),
                    )
                    .await?;
                if !decision.approved {
                    let reason = decision.note.as_deref().unwrap_or("Approval rejected");
                    append_tool_error(
                        ctx,
                        &mut messages,
                        call,
                        &format!("Approval rejected: {reason}"),
                    );
                    continue;
                }
            }
            if ctx.cancel_flag.load(Ordering::SeqCst) {
                return Err("Run cancelled before runtime tool dispatch".to_string());
            }
            let command_id = ctx
                .runtime
                .enqueue(QueuedToolCall {
                    runtime_id: ctx.runtime_id,
                    run_id: ctx.run_id,
                    step_id: ctx.step_id,
                    kind,
                    args,
                    idempotency_key,
                    requires_approval: false,
                    timeout_secs: TOOL_TIMEOUT.as_secs() as u32,
                })
                .await?;
            let outcome = ctx
                .runtime
                .wait_outcome(
                    command_id,
                    ctx.run_id,
                    ctx.cancel_flag.clone(),
                    ctx.cancel_notify.clone(),
                    TOOL_TIMEOUT,
                )
                .await?;
            if matches!(outcome, CommandOutcome::Cancelled) {
                return Err("Run cancelled while waiting for runtime tool".to_string());
            }
            if ctx.cancel_flag.load(Ordering::SeqCst) {
                ctx.runtime.cancel(command_id, ctx.run_id).await?;
                return Err("Run cancelled while waiting for runtime tool".to_string());
            }
            let tool_result = match outcome {
                CommandOutcome::Ok { output, .. } => json!({"output": output}),
                CommandOutcome::Err { code, message } => {
                    json!({"error": {"code": code, "message": message}})
                }
                CommandOutcome::Cancelled => return Err("Run cancelled".to_string()),
            };
            emit_tool_result(ctx, call, &tool_result);
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call.id,
                "content": redact_value(&tool_result).to_string(),
            }));
        }
    }
    Err(format!(
        "Tool loop reached maximum iterations ({})",
        limits.max_iterations
    ))
}

fn assistant_tool_message(calls: &[ToolCall], content: Option<&str>) -> Value {
    let calls: Vec<Value> = calls
        .iter()
        .map(|call| {
            json!({
                "id": call.id,
                "type": call.kind,
                "function": {
                    "name": call.function.name,
                    "arguments": match &call.function.arguments {
                        Value::String(raw) => raw.clone(),
                        arguments => arguments.to_string(),
                    },
                }
            })
        })
        .collect();
    json!({"role":"assistant","content":content,"tool_calls":calls})
}

fn call_signature(call: &ToolCall, args: &Value) -> String {
    json!({"name": call.function.name, "arguments": args}).to_string()
}

fn append_tool_error(ctx: &LoopCtx<'_>, messages: &mut Vec<Value>, call: &ToolCall, error: &str) {
    let result = json!({"error": error});
    emit_tool_result(ctx, call, &result);
    messages.push(json!({
        "role": "tool",
        "tool_call_id": call.id,
        "content": redact_value(&result).to_string(),
    }));
}

fn emit_tool_call(ctx: &LoopCtx<'_>, call: &ToolCall, args: &Value) {
    emit_event(
        ctx.events_tx,
        make_run_event(
            "tool_call",
            ctx.run_id,
            redact_value(&json!({
                "step_id": ctx.step_key,
                "tool_call_id": call.id,
                "name": call.function.name,
                "arguments": args,
            })),
        ),
    );
}

fn emit_tool_result(ctx: &LoopCtx<'_>, call: &ToolCall, result: &Value) {
    emit_event(
        ctx.events_tx,
        make_run_event(
            "tool_result",
            ctx.run_id,
            redact_value(&json!({
                "step_id": ctx.step_key,
                "tool_call_id": call.id,
                "name": call.function.name,
                "result": result,
            })),
        ),
    );
}
