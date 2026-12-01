//! Background DAG execution engine, DB persistence adapter, and realtime
//! `RunEvent` broadcasting for AgentFlow runs.

use super::command_queue;
use super::llm_client;
use super::model::{AfProvider, Agent, AgentFlowSettings, Approval, RunEvent, RunStep, Workflow};
use super::repo;
use super::tool_loop::{self, LoopCtx, LoopLimits, ToolRuntime};
use crate::{DagError, DagExecutor, DagNode, ExecutionContext, NodeError, RunReport, RunState};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};
use sqlx::PgPool;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, oneshot, Notify};
use uuid::Uuid;

fn should_retry_step(error: &str, attempt: i32, max_retries: i32) -> bool {
    attempt < max_retries && !llm_client::is_rate_limited_error(error)
}

// ---------------------------------------------------------------------------
// Event construction helper
// ---------------------------------------------------------------------------

pub fn make_run_event(event_type: &str, run_id: Uuid, data: Value) -> RunEvent {
    RunEvent {
        event_type: event_type.to_string(),
        run_id: run_id.to_string(),
        timestamp: Utc::now(),
        data,
    }
}

pub fn emit_event(tx: &broadcast::Sender<RunEvent>, event: RunEvent) {
    let _ = tx.send(event);
}

// ---------------------------------------------------------------------------
// Active run cancellation & approval waiter registry
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ApprovalDecision {
    pub approved: bool,
    pub note: Option<String>,
}

#[derive(Default)]
struct RunControlInner {
    cancellations: HashMap<Uuid, Arc<AtomicBool>>,
    cancel_notifiers: HashMap<Uuid, Arc<Notify>>,
    approval_waiters: HashMap<Uuid, oneshot::Sender<ApprovalDecision>>,
    step_approval_index: HashMap<(Uuid, String), Uuid>,
}

/// In-memory coordination registry for active runs (cancellation & approval gates).
#[derive(Default)]
pub struct RunControlRegistry {
    inner: Mutex<RunControlInner>,
}

impl RunControlRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_run(&self, run_id: Uuid) -> (Arc<AtomicBool>, Arc<Notify>) {
        let flag = Arc::new(AtomicBool::new(false));
        let notify = Arc::new(Notify::new());
        let mut guard = self.inner.lock().expect("run control lock");
        guard.cancellations.insert(run_id, flag.clone());
        guard.cancel_notifiers.insert(run_id, notify.clone());
        (flag, notify)
    }

    pub fn finish_run(&self, run_id: Uuid) {
        let mut guard = self.inner.lock().expect("run control lock");
        guard.cancellations.remove(&run_id);
        guard.cancel_notifiers.remove(&run_id);
        let keys_to_remove: Vec<(Uuid, String)> = guard
            .step_approval_index
            .keys()
            .filter(|(rid, _)| *rid == run_id)
            .cloned()
            .collect();
        for key in keys_to_remove {
            if let Some(approval_id) = guard.step_approval_index.remove(&key) {
                guard.approval_waiters.remove(&approval_id);
            }
        }
    }

    pub fn cancel_run(&self, run_id: Uuid) {
        let notify = {
            let guard = self.inner.lock().expect("run control lock");
            if let Some(flag) = guard.cancellations.get(&run_id) {
                flag.store(true, Ordering::SeqCst);
            }
            guard.cancel_notifiers.get(&run_id).cloned()
        };
        if let Some(n) = notify {
            n.notify_waiters();
        }
    }

    pub fn register_approval(
        &self,
        run_id: Uuid,
        step_id: &str,
        approval_id: Uuid,
    ) -> oneshot::Receiver<ApprovalDecision> {
        let (tx, rx) = oneshot::channel();
        let mut guard = self.inner.lock().expect("run control lock");
        guard.approval_waiters.insert(approval_id, tx);
        guard
            .step_approval_index
            .insert((run_id, step_id.to_string()), approval_id);
        rx
    }

    pub fn resolve_approval_by_id(
        &self,
        approval_id: Uuid,
        approved: bool,
        note: Option<String>,
    ) -> bool {
        let tx = {
            let mut guard = self.inner.lock().expect("run control lock");
            guard
                .step_approval_index
                .retain(|_, aid| *aid != approval_id);
            guard.approval_waiters.remove(&approval_id)
        };
        if let Some(sender) = tx {
            let _ = sender.send(ApprovalDecision { approved, note });
            true
        } else {
            false
        }
    }

    pub fn resolve_approval_by_step(
        &self,
        run_id: Uuid,
        step_id: &str,
        approved: bool,
        note: Option<String>,
    ) -> bool {
        let tx = {
            let mut guard = self.inner.lock().expect("run control lock");
            if let Some(approval_id) = guard
                .step_approval_index
                .remove(&(run_id, step_id.to_string()))
            {
                guard.approval_waiters.remove(&approval_id)
            } else {
                None
            }
        };
        if let Some(sender) = tx {
            let _ = sender.send(ApprovalDecision { approved, note });
            true
        } else {
            false
        }
    }
}

// ---------------------------------------------------------------------------
// Workflow definition parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ParsedStepDef {
    pub id: String,
    pub name: String,
    pub agent_id: Option<Uuid>,
    pub provider_id: Option<Uuid>,
    pub prompt_template: Option<String>,
    pub requires_approval: bool,
    pub action: String,
    pub risk_level: String,
    pub condition: Option<String>,
    pub depends_on: Vec<String>,
    pub simulate_fail: bool,
    pub mock_output: Option<Value>,
}

fn str_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(|v| v.as_str()) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn uuid_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<Uuid> {
    str_field(obj, keys).and_then(|s| Uuid::parse_str(&s).ok())
}

/// Parse workflow `definition_json` into ordered [`ParsedStepDef`]s with resolved
/// `depends_on` edges.
///
/// Honors explicit `depends_on` / `dependsOn` arrays or top-level `edges` when
/// present; otherwise converts ordered FE steps (including `parallel_group`)
/// into stage-by-stage DAG dependencies.
pub fn parse_workflow_steps(definition: &Value) -> Vec<ParsedStepDef> {
    let raw_steps = definition
        .get("steps")
        .or_else(|| definition.get("nodes"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut edge_deps: HashMap<String, Vec<String>> = HashMap::new();
    if let Some(edges) = definition.get("edges").and_then(|v| v.as_array()) {
        for edge in edges {
            if let Some(obj) = edge.as_object() {
                let from = str_field(obj, &["from", "source"]);
                let to = str_field(obj, &["to", "target"]);
                if let (Some(f), Some(t)) = (from, to) {
                    edge_deps.entry(t).or_default().push(f);
                }
            }
        }
    }

    let mut parsed = Vec::with_capacity(raw_steps.len());
    let mut prev_stage_ids: Vec<String> = Vec::new();
    let mut current_group: Option<String> = None;
    let mut current_stage_ids: Vec<String> = Vec::new();

    for (idx, item) in raw_steps.iter().enumerate() {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let id = str_field(obj, &["id", "step_id"]).unwrap_or_else(|| format!("step_{}", idx + 1));
        let name = str_field(obj, &["name"]).unwrap_or_else(|| id.clone());
        let agent_id = uuid_field(obj, &["agent_id"]);
        let provider_id = uuid_field(obj, &["provider_id"]);
        let prompt_template = str_field(obj, &["prompt_template", "prompt", "input"]);
        let requires_approval = obj
            .get("requires_approval")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let action = str_field(obj, &["action"]).unwrap_or_else(|| format!("Approve step: {name}"));
        let risk_level = str_field(obj, &["risk_level"]).unwrap_or_else(|| "medium".to_string());
        let condition = str_field(obj, &["condition"]);
        let simulate_fail = obj
            .get("simulate_fail")
            .or_else(|| obj.get("fail"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let mock_output = obj
            .get("mock_output")
            .or_else(|| obj.get("static_output"))
            .cloned();

        let explicit_deps = obj
            .get("depends_on")
            .or_else(|| obj.get("dependsOn"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            });

        let parallel_group = str_field(obj, &["parallel_group"]);
        let same_group = match (&parallel_group, &current_group) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        if !same_group && !current_stage_ids.is_empty() {
            prev_stage_ids = std::mem::take(&mut current_stage_ids);
        }
        current_group = parallel_group;
        current_stage_ids.push(id.clone());

        let depends_on = if let Some(deps) = explicit_deps {
            deps
        } else if let Some(edges_for_node) = edge_deps.get(&id) {
            edges_for_node.clone()
        } else {
            prev_stage_ids.clone()
        };

        parsed.push(ParsedStepDef {
            id,
            name,
            agent_id,
            provider_id,
            prompt_template,
            requires_approval,
            action,
            risk_level,
            condition,
            depends_on,
            simulate_fail,
            mock_output,
        });
    }

    parsed
}

fn compute_downstream_map(steps: &[ParsedStepDef]) -> HashMap<String, Vec<String>> {
    let mut downstream: HashMap<String, Vec<String>> = HashMap::new();
    for step in steps {
        downstream.entry(step.id.clone()).or_default();
        for dep in &step.depends_on {
            downstream
                .entry(dep.clone())
                .or_default()
                .push(step.id.clone());
        }
    }
    downstream
}

// ---------------------------------------------------------------------------
// Persistence abstraction (Postgres + in-memory test support)
// ---------------------------------------------------------------------------

#[async_trait]
pub trait RunPersistence: Send + Sync {
    async fn load_agent(&self, agent_id: Uuid) -> Result<Option<Agent>, String>;
    async fn load_provider(&self, provider_id: Uuid) -> Result<Option<AfProvider>, String>;
    async fn set_run_current_step(&self, run_id: Uuid, step_id: Option<&str>)
        -> Result<(), String>;
    async fn set_run_status(
        &self,
        run_id: Uuid,
        status: &str,
        output_ref: Option<&str>,
    ) -> Result<(), String>;
    async fn mark_step_running(
        &self,
        run_id: Uuid,
        step_id: &str,
        input_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String>;
    async fn mark_step_waiting_approval(
        &self,
        run_id: Uuid,
        step_id: &str,
    ) -> Result<Option<RunStep>, String>;
    async fn mark_step_succeeded(
        &self,
        run_id: Uuid,
        step_id: &str,
        output_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String>;
    async fn mark_step_failed(
        &self,
        run_id: Uuid,
        step_id: &str,
        error_summary: &str,
    ) -> Result<Option<RunStep>, String>;
    async fn mark_step_skipped(
        &self,
        run_id: Uuid,
        step_id: &str,
        reason: &str,
    ) -> Result<Option<RunStep>, String>;
    async fn mark_step_cancelled(
        &self,
        run_id: Uuid,
        step_id: &str,
    ) -> Result<Option<RunStep>, String>;
    async fn increment_step_retry(
        &self,
        run_id: Uuid,
        step_id: &str,
        error_summary: &str,
    ) -> Result<Option<RunStep>, String>;
    async fn create_approval(
        &self,
        run_id: Uuid,
        step_id: &str,
        action: &str,
        risk_level: &str,
    ) -> Result<Approval, String>;
}

pub struct PgRunPersistence {
    pool: PgPool,
}

impl PgRunPersistence {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RunPersistence for PgRunPersistence {
    async fn load_agent(&self, agent_id: Uuid) -> Result<Option<Agent>, String> {
        repo::get_agent(&self.pool, agent_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn load_provider(&self, provider_id: Uuid) -> Result<Option<AfProvider>, String> {
        repo::get_provider(&self.pool, provider_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn set_run_current_step(
        &self,
        run_id: Uuid,
        step_id: Option<&str>,
    ) -> Result<(), String> {
        repo::set_run_current_step(&self.pool, run_id, step_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn set_run_status(
        &self,
        run_id: Uuid,
        status: &str,
        output_ref: Option<&str>,
    ) -> Result<(), String> {
        if let Some(out) = output_ref {
            repo::set_run_output(&self.pool, run_id, Some(out))
                .await
                .map_err(|e| e.to_string())?;
        }
        repo::set_run_status(&self.pool, run_id, status)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn mark_step_running(
        &self,
        run_id: Uuid,
        step_id: &str,
        input_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_running(&self.pool, run_id, step_id, input_ref)
            .await
            .map_err(|e| e.to_string())
    }

    async fn mark_step_waiting_approval(
        &self,
        run_id: Uuid,
        step_id: &str,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_waiting_approval(&self.pool, run_id, step_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn mark_step_succeeded(
        &self,
        run_id: Uuid,
        step_id: &str,
        output_ref: Option<&str>,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_succeeded(&self.pool, run_id, step_id, output_ref)
            .await
            .map_err(|e| e.to_string())
    }

    async fn mark_step_failed(
        &self,
        run_id: Uuid,
        step_id: &str,
        error_summary: &str,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_failed(&self.pool, run_id, step_id, error_summary)
            .await
            .map_err(|e| e.to_string())
    }

    async fn mark_step_skipped(
        &self,
        run_id: Uuid,
        step_id: &str,
        reason: &str,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_skipped(&self.pool, run_id, step_id, reason)
            .await
            .map_err(|e| e.to_string())
    }

    async fn mark_step_cancelled(
        &self,
        run_id: Uuid,
        step_id: &str,
    ) -> Result<Option<RunStep>, String> {
        repo::mark_step_cancelled(&self.pool, run_id, step_id)
            .await
            .map_err(|e| e.to_string())
    }

    async fn increment_step_retry(
        &self,
        run_id: Uuid,
        step_id: &str,
        error_summary: &str,
    ) -> Result<Option<RunStep>, String> {
        repo::increment_step_retry(&self.pool, run_id, step_id, error_summary)
            .await
            .map_err(|e| e.to_string())
    }

    async fn create_approval(
        &self,
        run_id: Uuid,
        step_id: &str,
        action: &str,
        risk_level: &str,
    ) -> Result<Approval, String> {
        repo::create_approval(&self.pool, run_id, step_id, action, risk_level)
            .await
            .map_err(|e| e.to_string())
    }
}

// ---------------------------------------------------------------------------
// Concrete DagNode backed by persistence + provider/executor + RunEvent bus
// ---------------------------------------------------------------------------

pub struct AgentFlowDagNode {
    pub run_id: Uuid,
    pub step: ParsedStepDef,
    pub step_db_id: Option<Uuid>,
    pub next_step_ids: Vec<String>,
    pub run_input_ref: Option<String>,
    pub default_timeout_secs: u64,
    pub default_max_retries: i32,
    pub persistence: Arc<dyn RunPersistence>,
    pub control: Arc<RunControlRegistry>,
    pub events_tx: broadcast::Sender<RunEvent>,
    pub http: reqwest::Client,
    pub runtime_id: Option<Uuid>,
    pub tool_runtime: Option<Arc<dyn ToolRuntime>>,
    pub cancel_flag: Arc<AtomicBool>,
    pub cancel_notify: Arc<Notify>,
}

impl AgentFlowDagNode {
    fn step_db_id_str(&self) -> String {
        self.step_db_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| self.step.id.clone())
    }

    fn emit_step_status(
        &self,
        step_db_id: &str,
        old_status: &str,
        new_status: &str,
        error_summary: Option<&str>,
        retry_count: i32,
    ) {
        emit_event(
            &self.events_tx,
            make_run_event(
                "step.status_changed",
                self.run_id,
                json!({
                    "step_id": self.step.id,
                    "step_db_id": step_db_id,
                    "old_status": old_status,
                    "new_status": new_status,
                    "error_summary": error_summary,
                    "retry_count": retry_count,
                }),
            ),
        );
    }

    fn emit_run_status(&self, old_status: &str, new_status: &str, current_step_id: Option<&str>) {
        emit_event(
            &self.events_tx,
            make_run_event(
                "run.status_changed",
                self.run_id,
                json!({
                    "old_status": old_status,
                    "new_status": new_status,
                    "current_step_id": current_step_id,
                }),
            ),
        );
    }

    fn render_prompt(&self, ctx: &ExecutionContext) -> String {
        let mut rendered = self
            .step
            .prompt_template
            .clone()
            .unwrap_or_else(|| format!("Execute step '{}'", self.step.name));

        if let Some(input_ref) = &self.run_input_ref {
            rendered = rendered.replace("{{run.input}}", input_ref);
        }

        for (dep_id, val) in &ctx.upstream {
            let text = match val {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            rendered = rendered.replace(&format!("{{{{steps.{dep_id}.output}}}}"), &text);
            rendered = rendered.replace(&format!("{{{{ steps.{dep_id}.output }}}}"), &text);
        }

        rendered
    }

    fn condition_satisfied(&self, ctx: &ExecutionContext) -> bool {
        let Some(raw_cond) = self.step.condition.as_deref() else {
            return true;
        };
        let cond = raw_cond.trim();
        if cond.is_empty() {
            return true;
        }
        // Support simple `steps.<id>.status == '<val>'` and `!= '<val>'` expressions.
        let (lhs, op, rhs) = if let Some((l, r)) = cond.split_once("==") {
            (l.trim(), "==", r.trim())
        } else if let Some((l, r)) = cond.split_once("!=") {
            (l.trim(), "!=", r.trim())
        } else {
            return true;
        };
        let expected = rhs.trim_matches(|c| c == '\'' || c == '"');
        let Some(rest) = lhs.strip_prefix("steps.") else {
            return true;
        };
        let Some((target_id, field)) = rest.split_once('.') else {
            return true;
        };
        if field.trim() != "status" {
            return true;
        }
        let actual_status = match ctx.upstream.get(target_id.trim()) {
            Some(v) => v
                .get("status")
                .and_then(|s| s.as_str())
                .unwrap_or("succeeded"),
            None => "pending",
        };
        let normalized_actual = if actual_status == "completed" {
            "succeeded"
        } else {
            actual_status
        };
        let normalized_expected = if expected == "completed" {
            "succeeded"
        } else {
            expected
        };
        match op {
            "==" => normalized_actual == normalized_expected,
            "!=" => normalized_actual != normalized_expected,
            _ => true,
        }
    }

    async fn wait_for_approval(&self, step_db_id: &str, retry_count: i32) -> Result<(), NodeError> {
        let approval = self
            .persistence
            .create_approval(
                self.run_id,
                &self.step.id,
                &self.step.action,
                &self.step.risk_level,
            )
            .await
            .map_err(NodeError::Failed)?;

        let _ = self
            .persistence
            .mark_step_waiting_approval(self.run_id, &self.step.id)
            .await;
        let _ = self
            .persistence
            .set_run_status(self.run_id, "waiting_approval", None)
            .await;

        self.emit_step_status(step_db_id, "running", "waiting_approval", None, retry_count);
        self.emit_run_status("running", "waiting_approval", Some(&self.step.id));
        emit_event(
            &self.events_tx,
            make_run_event(
                "approval.requested",
                self.run_id,
                json!({
                    "approval_id": approval.id.to_string(),
                    "step_id": self.step.id,
                    "action": approval.action,
                    "risk_level": approval.risk_level,
                }),
            ),
        );

        let rx = self
            .control
            .register_approval(self.run_id, &self.step.id, approval.id);

        let decision = tokio::select! {
            res = rx => match res {
                Ok(d) => d,
                Err(_) => ApprovalDecision {
                    approved: false,
                    note: Some("Approval channel closed".to_string()),
                },
            },
            _ = self.cancel_notify.notified() => {
                let _ = self
                    .persistence
                    .mark_step_cancelled(self.run_id, &self.step.id)
                    .await;
                self.emit_step_status(step_db_id, "waiting_approval", "cancelled", Some("Run cancelled"), retry_count);
                return Err(NodeError::Failed("Run cancelled".to_string()));
            }
        };

        if !decision.approved {
            let reason = decision
                .note
                .unwrap_or_else(|| "Approval rejected".to_string());
            let _ = self
                .persistence
                .mark_step_failed(self.run_id, &self.step.id, &reason)
                .await;
            self.emit_step_status(
                step_db_id,
                "waiting_approval",
                "failed",
                Some(&reason),
                retry_count,
            );
            return Err(NodeError::Failed(reason));
        }

        let _ = self
            .persistence
            .set_run_status(self.run_id, "running", None)
            .await;
        let _ = self
            .persistence
            .mark_step_running(self.run_id, &self.step.id, None)
            .await;
        self.emit_run_status("waiting_approval", "running", Some(&self.step.id));
        self.emit_step_status(step_db_id, "waiting_approval", "running", None, retry_count);
        Ok(())
    }

    async fn execute_once(
        &self,
        rendered_prompt: &str,
        ctx: &ExecutionContext,
        agent: Option<&Agent>,
        provider: Option<&AfProvider>,
        timeout_secs: u64,
    ) -> Result<Value, String> {
        if self.cancel_flag.load(Ordering::SeqCst) {
            return Err("Run cancelled".to_string());
        }

        if self.step.simulate_fail {
            return Err(format!("Step '{}' failed as configured", self.step.id));
        }

        if let Some(mock_val) = &self.step.mock_output {
            return Ok(mock_val.clone());
        }

        if let (Some(agent), Some(provider), Some(runtime), Some(runtime_id)) =
            (agent, provider, self.tool_runtime.as_ref(), self.runtime_id)
        {
            if provider.enabled && agent.supports_tools() && runtime.is_online(runtime_id).await? {
                let target =
                    llm_client::resolve_target(provider, Some(agent)).ok_or_else(|| {
                        "Tool-enabled agent requires a resolvable AI Hub provider".to_string()
                    })?;
                let step_id = self
                    .step_db_id
                    .ok_or_else(|| "Tool execution requires a persisted run step".to_string())?;
                return tool_loop::run(
                    &LoopCtx {
                        run_id: self.run_id,
                        step_id,
                        step_key: &self.step.id,
                        runtime_id,
                        agent,
                        provider,
                        target: &target,
                        prompt: rendered_prompt,
                        http: &self.http,
                        events_tx: &self.events_tx,
                        runtime: runtime.as_ref(),
                        cancel_flag: self.cancel_flag.clone(),
                        cancel_notify: self.cancel_notify.clone(),
                    },
                    LoopLimits::default(),
                )
                .await;
            }
        }

        if let Some(prov) = provider {
            if prov.enabled {
                if let Some(live_result) = self
                    .try_invoke_provider(prov, agent, rendered_prompt, timeout_secs)
                    .await?
                {
                    return Ok(live_result);
                }
            }
        }

        let upstream_keys: Vec<&String> = ctx.upstream.keys().collect();
        Ok(json!({
            "mode": "executor",
            "status": "succeeded",
            "step_id": self.step.id,
            "step_name": self.step.name,
            "agent_id": agent.map(|a| a.id.to_string()).or_else(|| self.step.agent_id.map(|id| id.to_string())),
            "agent_name": agent.map(|a| a.name.as_str()),
            "role": agent.map(|a| a.role.as_str()),
            "engine": agent.map(|a| a.engine.as_str()),
            "model": agent.and_then(|a| a.model.as_deref()),
            "prompt": rendered_prompt,
            "upstream_keys": upstream_keys,
            "summary": format!("Step '{}' executed successfully", self.step.name),
        }))
    }

    async fn try_invoke_provider(
        &self,
        provider: &AfProvider,
        agent: Option<&Agent>,
        prompt: &str,
        timeout_secs: u64,
    ) -> Result<Option<Value>, String> {
        let cfg = &provider.config_schema_json;

        // Route `ai-hub` provider through the internal AI Hub gateway client.
        if provider.type_.eq_ignore_ascii_case("ai-hub") {
            if let Some(target) = llm_client::resolve_target(provider, agent) {
                let system = agent.and_then(|a| a.system_instructions.as_deref());
                let mut messages = Vec::new();
                if let Some(sys) = system.filter(|s| !s.trim().is_empty()) {
                    messages.push(json!({ "role": "system", "content": sys }));
                }
                messages.push(json!({ "role": "user", "content": prompt }));
                let turn = llm_client::chat_turn(
                    &self.http,
                    &target,
                    &messages,
                    None,
                    Duration::from_secs(timeout_secs.max(1)),
                )
                .await?;
                let output = turn.content.map(Value::String).unwrap_or(Value::Null);
                return Ok(Some(json!({
                    "mode": "provider",
                    "status": "succeeded",
                    "provider": provider.name,
                    "provider_type": provider.type_,
                    "model": target.model,
                    "output": output,
                    "usage": turn.usage,
                })));
            }
            // Target could not be resolved (no key): fall through to legacy,
            // which will resolve to Ok(None) when base_url/key are missing.
        }

        let base_url = cfg
            .get("base_url")
            .or_else(|| cfg.get("endpoint"))
            .or_else(|| cfg.get("api_base"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let api_key = resolve_provider_api_key(cfg);
        let (Some(base_url), Some(api_key)) = (base_url, api_key) else {
            return Ok(None);
        };

        let model = agent
            .and_then(|a| a.model.as_deref())
            .or_else(|| cfg.get("default_model").and_then(|v| v.as_str()))
            .unwrap_or("gpt-4o-mini");

        let mut messages = Vec::new();
        if let Some(sys) = agent.and_then(|a| a.system_instructions.as_deref()) {
            if !sys.trim().is_empty() {
                messages.push(json!({ "role": "system", "content": sys }));
            }
        }
        messages.push(json!({ "role": "user", "content": prompt }));

        let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
        let payload = json!({
            "model": model,
            "messages": messages,
            "stream": false,
        });

        let fut = async {
            let resp = self
                .http
                .post(&url)
                .header("Authorization", format!("Bearer {api_key}"))
                .json(&payload)
                .send()
                .await
                .map_err(|e| format!("Provider network error: {e}"))?;
            let status = resp.status();
            let body: Value = resp
                .json()
                .await
                .map_err(|e| format!("Provider response decode error: {e}"))?;
            if !status.is_success() {
                return Err(format!("Provider returned HTTP {status}: {body}"));
            }
            let content = body
                .get("choices")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("message"))
                .and_then(|m| m.get("content"))
                .cloned()
                .unwrap_or(Value::Null);
            Ok(json!({
                "mode": "provider",
                "status": "succeeded",
                "provider": provider.name,
                "provider_type": provider.type_,
                "model": model,
                "output": content,
                "usage": body.get("usage").cloned().unwrap_or(Value::Null),
            }))
        };

        tokio::time::timeout(Duration::from_secs(timeout_secs.max(1)), fut)
            .await
            .map_err(|_| format!("Provider timed out after {timeout_secs}s"))?
            .map(Some)
    }
}

fn resolve_provider_api_key(config_schema: &Value) -> Option<String> {
    if let Some(secret_ref) = config_schema.get("secret_ref").and_then(|v| v.as_str()) {
        if let Some(env_name) = secret_ref.strip_prefix("env://") {
            return std::env::var(env_name.trim())
                .ok()
                .filter(|v| !v.is_empty());
        }
    }
    if let Some(env_name) = config_schema.get("api_key_env").and_then(|v| v.as_str()) {
        return std::env::var(env_name.trim())
            .ok()
            .filter(|v| !v.is_empty());
    }
    None
}

#[async_trait]
impl DagNode for AgentFlowDagNode {
    fn id(&self) -> &str {
        &self.step.id
    }

    fn depends_on(&self) -> Vec<String> {
        self.step.depends_on.clone()
    }

    async fn on_skipped(&self, reason: &str) {
        let step_db_id = self.step_db_id_str();
        if self.cancel_flag.load(Ordering::SeqCst) {
            let _ = self
                .persistence
                .mark_step_cancelled(self.run_id, &self.step.id)
                .await;
            self.emit_step_status(
                &step_db_id,
                "pending",
                "cancelled",
                Some("Run cancelled"),
                0,
            );
        } else {
            let _ = self
                .persistence
                .mark_step_skipped(self.run_id, &self.step.id, reason)
                .await;
            self.emit_step_status(&step_db_id, "pending", "skipped", Some(reason), 0);
        }
    }

    async fn execute(&self, ctx: &ExecutionContext) -> Result<Value, NodeError> {
        let step_db_id = self.step_db_id_str();

        if self.cancel_flag.load(Ordering::SeqCst) {
            let _ = self
                .persistence
                .mark_step_cancelled(self.run_id, &self.step.id)
                .await;
            self.emit_step_status(
                &step_db_id,
                "pending",
                "cancelled",
                Some("Run cancelled"),
                0,
            );
            return Err(NodeError::Failed("Run cancelled".to_string()));
        }

        if !self.condition_satisfied(ctx) {
            let reason = format!(
                "Condition not met: {}",
                self.step.condition.as_deref().unwrap_or("")
            );
            let _ = self
                .persistence
                .mark_step_skipped(self.run_id, &self.step.id, &reason)
                .await;
            self.emit_step_status(&step_db_id, "pending", "skipped", Some(&reason), 0);
            return Ok(json!({ "status": "skipped", "reason": reason }));
        }

        let rendered_prompt = self.render_prompt(ctx);
        let input_artifact = json!({
            "prompt": rendered_prompt,
            "upstream": ctx.upstream,
        })
        .to_string();

        let _ = self
            .persistence
            .set_run_current_step(self.run_id, Some(&self.step.id))
            .await;
        let updated_step = self
            .persistence
            .mark_step_running(self.run_id, &self.step.id, Some(&input_artifact))
            .await
            .map_err(NodeError::Failed)?;
        let mut retry_count = updated_step.as_ref().map(|s| s.retry_count).unwrap_or(0);
        let resolved_db_id = updated_step
            .as_ref()
            .map(|s| s.id.to_string())
            .unwrap_or_else(|| step_db_id.clone());

        self.emit_step_status(&resolved_db_id, "pending", "running", None, retry_count);

        if self.step.requires_approval {
            self.wait_for_approval(&resolved_db_id, retry_count).await?;
        }

        let agent = match self.step.agent_id {
            Some(aid) => self
                .persistence
                .load_agent(aid)
                .await
                .map_err(NodeError::Failed)?,
            None => None,
        };
        if let Some(a) = &agent {
            if !a.enabled {
                let err_msg = format!("Agent '{}' is disabled", a.name);
                let _ = self
                    .persistence
                    .mark_step_failed(self.run_id, &self.step.id, &err_msg)
                    .await;
                self.emit_step_status(
                    &resolved_db_id,
                    "running",
                    "failed",
                    Some(&err_msg),
                    retry_count,
                );
                return Err(NodeError::Failed(err_msg));
            }
        }

        let provider_id = agent
            .as_ref()
            .and_then(|a| a.provider_id)
            .or(self.step.provider_id);
        let provider = match provider_id {
            Some(pid) => self
                .persistence
                .load_provider(pid)
                .await
                .map_err(NodeError::Failed)?,
            None => None,
        };

        let timeout_secs = agent
            .as_ref()
            .map(|a| a.timeout_seconds.max(1) as u64)
            .unwrap_or(self.default_timeout_secs.max(1));

        let agent_max_retries = agent
            .as_ref()
            .map(|agent| agent.retry_policy())
            .transpose()
            .map_err(NodeError::Failed)?
            .and_then(|policy| policy.max_retries);
        let max_retries = agent_max_retries
            .unwrap_or(self.default_max_retries)
            .clamp(0, 5);

        let mut attempt = 0;
        loop {
            match self
                .execute_once(
                    &rendered_prompt,
                    ctx,
                    agent.as_ref(),
                    provider.as_ref(),
                    timeout_secs,
                )
                .await
            {
                Ok(output_val) => {
                    let output_str = serde_json::to_string(&output_val)
                        .unwrap_or_else(|_| output_val.to_string());
                    let _ = self
                        .persistence
                        .mark_step_succeeded(self.run_id, &self.step.id, Some(&output_str))
                        .await;
                    self.emit_step_status(
                        &resolved_db_id,
                        "running",
                        "succeeded",
                        None,
                        retry_count,
                    );
                    emit_event(
                        &self.events_tx,
                        make_run_event(
                            "workflow.advanced",
                            self.run_id,
                            json!({
                                "completed_step_id": self.step.id,
                                "next_step_ids": self.next_step_ids,
                            }),
                        ),
                    );
                    return Ok(output_val);
                }
                Err(err_msg) => {
                    if self.cancel_flag.load(Ordering::SeqCst) {
                        let _ = self
                            .persistence
                            .mark_step_cancelled(self.run_id, &self.step.id)
                            .await;
                        self.emit_step_status(
                            &resolved_db_id,
                            "running",
                            "cancelled",
                            Some("Run cancelled"),
                            retry_count,
                        );
                        return Err(NodeError::Failed("Run cancelled".to_string()));
                    }
                    if should_retry_step(&err_msg, attempt, max_retries) {
                        attempt += 1;
                        retry_count += 1;
                        let _ = self
                            .persistence
                            .increment_step_retry(self.run_id, &self.step.id, &err_msg)
                            .await;
                        self.emit_step_status(
                            &resolved_db_id,
                            "running",
                            "running",
                            Some(&err_msg),
                            retry_count,
                        );
                        continue;
                    }
                    let _ = self
                        .persistence
                        .mark_step_failed(self.run_id, &self.step.id, &err_msg)
                        .await;
                    self.emit_step_status(
                        &resolved_db_id,
                        "running",
                        "failed",
                        Some(&err_msg),
                        retry_count,
                    );
                    return Err(NodeError::Failed(err_msg));
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Execution orchestrator
// ---------------------------------------------------------------------------

pub struct RunExecutionConfig {
    pub run_id: Uuid,
    pub workflow: Workflow,
    pub steps: Vec<ParsedStepDef>,
    pub step_db_ids: HashMap<String, Uuid>,
    pub run_input_ref: Option<String>,
    pub settings: AgentFlowSettings,
    pub persistence: Arc<dyn RunPersistence>,
    pub control: Arc<RunControlRegistry>,
    pub events_tx: broadcast::Sender<RunEvent>,
    pub http: reqwest::Client,
    pub runtime_id: Option<Uuid>,
    pub tool_runtime: Option<Arc<dyn ToolRuntime>>,
}

/// Validate that parsed steps form an acyclic, non-empty DAG.
pub fn validate_workflow_dag(
    steps: &[ParsedStepDef],
    max_steps: Option<i32>,
) -> Result<(), String> {
    if steps.is_empty() {
        return Err("Workflow definition contains no steps".to_string());
    }
    if let Some(limit) = max_steps {
        if limit > 0 && steps.len() > limit as usize {
            return Err(format!(
                "Workflow exceeds max_steps_per_workflow limit ({} > {limit})",
                steps.len()
            ));
        }
    }
    // Validate via DagExecutor::validate() using lightweight validation nodes.
    struct ValidationNode {
        id: String,
        deps: Vec<String>,
    }
    #[async_trait]
    impl DagNode for ValidationNode {
        fn id(&self) -> &str {
            &self.id
        }
        fn depends_on(&self) -> Vec<String> {
            self.deps.clone()
        }
        async fn execute(&self, _ctx: &ExecutionContext) -> Result<Value, NodeError> {
            Ok(Value::Null)
        }
    }
    let nodes: Vec<Arc<dyn DagNode>> = steps
        .iter()
        .map(|s| {
            Arc::new(ValidationNode {
                id: s.id.clone(),
                deps: s.depends_on.clone(),
            }) as Arc<dyn DagNode>
        })
        .collect();
    DagExecutor::new(nodes)
        .validate()
        .map(|_| ())
        .map_err(|e: DagError| e.to_string())
}

/// Execute a validated run through [`DagExecutor::run`] and emit lifecycle [`RunEvent`]s.
pub async fn execute_run(cfg: RunExecutionConfig) -> Result<RunReport, DagError> {
    let run_id = cfg.run_id;
    let initial_step_id = cfg.steps.first().map(|s| s.id.clone()).unwrap_or_default();

    let (cancel_flag, cancel_notify) = cfg.control.register_run(run_id);

    emit_event(
        &cfg.events_tx,
        make_run_event(
            "run.started",
            run_id,
            json!({
                "workflow_id": cfg.workflow.id.to_string(),
                "initial_step_id": initial_step_id,
            }),
        ),
    );
    emit_event(
        &cfg.events_tx,
        make_run_event(
            "run.status_changed",
            run_id,
            json!({
                "old_status": "pending",
                "new_status": "running",
                "current_step_id": initial_step_id,
            }),
        ),
    );

    let downstream_map = compute_downstream_map(&cfg.steps);
    let nodes: Vec<Arc<dyn DagNode>> = cfg
        .steps
        .iter()
        .map(|step| {
            Arc::new(AgentFlowDagNode {
                run_id,
                step: step.clone(),
                step_db_id: cfg.step_db_ids.get(&step.id).copied(),
                next_step_ids: downstream_map.get(&step.id).cloned().unwrap_or_default(),
                run_input_ref: cfg.run_input_ref.clone(),
                default_timeout_secs: cfg.settings.execution_timeout_default.max(1) as u64,
                default_max_retries: cfg.settings.max_retries_default,
                persistence: cfg.persistence.clone(),
                control: cfg.control.clone(),
                events_tx: cfg.events_tx.clone(),
                http: cfg.http.clone(),
                runtime_id: cfg.runtime_id,
                tool_runtime: cfg.tool_runtime.clone(),
                cancel_flag: cancel_flag.clone(),
                cancel_notify: cancel_notify.clone(),
            }) as Arc<dyn DagNode>
        })
        .collect();

    let executor = DagExecutor::new(nodes);
    let result = executor.run().await;

    let was_cancelled = cancel_flag.load(Ordering::SeqCst);
    cfg.control.finish_run(run_id);

    if was_cancelled {
        let _ = cfg
            .persistence
            .set_run_status(run_id, "cancelled", None)
            .await;
        emit_event(
            &cfg.events_tx,
            make_run_event("run.cancelled", run_id, json!({})),
        );
        emit_event(
            &cfg.events_tx,
            make_run_event(
                "run.status_changed",
                run_id,
                json!({
                    "old_status": "running",
                    "new_status": "cancelled",
                    "current_step_id": Value::Null,
                }),
            ),
        );
        return result;
    }

    match &result {
        Ok(report) => match report.state {
            RunState::Succeeded => {
                let final_output = report
                    .nodes
                    .iter()
                    .rev()
                    .find_map(|n| n.output.as_ref())
                    .map(|v| serde_json::to_string(v).unwrap_or_else(|_| v.to_string()));
                let _ = cfg.persistence.set_run_current_step(run_id, None).await;
                let _ = cfg
                    .persistence
                    .set_run_status(run_id, "succeeded", final_output.as_deref())
                    .await;
                emit_event(
                    &cfg.events_tx,
                    make_run_event(
                        "run.status_changed",
                        run_id,
                        json!({
                            "old_status": "running",
                            "new_status": "succeeded",
                            "current_step_id": Value::Null,
                        }),
                    ),
                );
                emit_event(
                    &cfg.events_tx,
                    make_run_event(
                        "workflow.completed",
                        run_id,
                        json!({
                            "output_artifact_ref": final_output,
                        }),
                    ),
                );
            }
            _ => {
                let _ = cfg.persistence.set_run_status(run_id, "failed", None).await;
                emit_event(
                    &cfg.events_tx,
                    make_run_event(
                        "run.status_changed",
                        run_id,
                        json!({
                            "old_status": "running",
                            "new_status": "failed",
                            "current_step_id": Value::Null,
                        }),
                    ),
                );
            }
        },
        Err(err) => {
            tracing::error!(%run_id, error = %err, "DAG validation/execution failed");
            let _ = cfg.persistence.set_run_status(run_id, "failed", None).await;
            emit_event(
                &cfg.events_tx,
                make_run_event(
                    "run.status_changed",
                    run_id,
                    json!({
                        "old_status": "running",
                        "new_status": "failed",
                        "current_step_id": Value::Null,
                    }),
                ),
            );
        }
    }

    result
}

/// Spawn [`execute_run`] asynchronously on Tokio without blocking the HTTP response.
pub fn spawn_run_execution(cfg: RunExecutionConfig) -> tokio::task::JoinHandle<()> {
    let run_id = cfg.run_id;
    tokio::spawn(async move {
        if let Err(err) = execute_run(cfg).await {
            tracing::warn!(%run_id, error = %err, "AgentFlow run terminated with DAG error");
        }
    })
}

pub fn spawn_command_reaper(pool: PgPool) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            match command_queue::reap_expired(&pool).await {
                Ok(reaped) if reaped > 0 => {
                    tracing::debug!(reaped, "Reaped expired AgentFlow command leases");
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::error!(%error, "Failed to reap expired AgentFlow command leases");
                }
            }
        }
    })
}

/// Filter helper checking whether an event belongs to the subscribed run set.
pub fn event_matches_filter(event: &RunEvent, run_ids: &HashSet<String>) -> bool {
    run_ids.is_empty() || run_ids.contains(&event.run_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::model::RunStep;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct InMemoryPersistence {
        agents: Mutex<HashMap<Uuid, Agent>>,
        providers: Mutex<HashMap<Uuid, AfProvider>>,
        run_status: Mutex<HashMap<Uuid, String>>,
        current_step: Mutex<HashMap<Uuid, Option<String>>>,
        run_output: Mutex<HashMap<Uuid, Option<String>>>,
        steps: Mutex<HashMap<(Uuid, String), RunStep>>,
        approvals: Mutex<HashMap<Uuid, Approval>>,
    }

    impl InMemoryPersistence {
        fn seed_step(&self, run_id: Uuid, step_id: &str, agent_id: Option<Uuid>) -> Uuid {
            let id = Uuid::new_v4();
            let step = RunStep {
                id,
                run_id,
                step_id: step_id.to_string(),
                agent_id,
                status: "pending".to_string(),
                input_artifact_ref: None,
                output_artifact_ref: None,
                error_summary: None,
                started_at: None,
                completed_at: None,
                retry_count: 0,
            };
            self.steps
                .lock()
                .expect("steps lock")
                .insert((run_id, step_id.to_string()), step);
            id
        }

        fn step_status(&self, run_id: Uuid, step_id: &str) -> String {
            self.steps
                .lock()
                .expect("steps lock")
                .get(&(run_id, step_id.to_string()))
                .map(|s| s.status.clone())
                .unwrap_or_default()
        }

        fn step_input(&self, run_id: Uuid, step_id: &str) -> Option<String> {
            self.steps
                .lock()
                .expect("steps lock")
                .get(&(run_id, step_id.to_string()))
                .and_then(|s| s.input_artifact_ref.clone())
        }

        fn run_status(&self, run_id: Uuid) -> Option<String> {
            self.run_status
                .lock()
                .expect("run_status lock")
                .get(&run_id)
                .cloned()
        }
    }

    #[async_trait]
    impl RunPersistence for InMemoryPersistence {
        async fn load_agent(&self, agent_id: Uuid) -> Result<Option<Agent>, String> {
            Ok(self
                .agents
                .lock()
                .expect("agents lock")
                .get(&agent_id)
                .cloned())
        }

        async fn load_provider(&self, provider_id: Uuid) -> Result<Option<AfProvider>, String> {
            Ok(self
                .providers
                .lock()
                .expect("providers lock")
                .get(&provider_id)
                .cloned())
        }

        async fn set_run_current_step(
            &self,
            run_id: Uuid,
            step_id: Option<&str>,
        ) -> Result<(), String> {
            self.current_step
                .lock()
                .expect("current_step lock")
                .insert(run_id, step_id.map(ToString::to_string));
            Ok(())
        }

        async fn set_run_status(
            &self,
            run_id: Uuid,
            status: &str,
            output_ref: Option<&str>,
        ) -> Result<(), String> {
            self.run_status
                .lock()
                .expect("run_status lock")
                .insert(run_id, status.to_string());
            if let Some(out) = output_ref {
                self.run_output
                    .lock()
                    .expect("run_output lock")
                    .insert(run_id, Some(out.to_string()));
            }
            Ok(())
        }

        async fn mark_step_running(
            &self,
            run_id: Uuid,
            step_id: &str,
            input_ref: Option<&str>,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "running".to_string();
                if s.started_at.is_none() {
                    s.started_at = Some(Utc::now());
                }
                if let Some(inp) = input_ref {
                    s.input_artifact_ref = Some(inp.to_string());
                }
                s.error_summary = None;
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn mark_step_waiting_approval(
            &self,
            run_id: Uuid,
            step_id: &str,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "waiting_approval".to_string();
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn mark_step_succeeded(
            &self,
            run_id: Uuid,
            step_id: &str,
            output_ref: Option<&str>,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "succeeded".to_string();
                s.output_artifact_ref = output_ref.map(ToString::to_string);
                s.completed_at = Some(Utc::now());
                s.error_summary = None;
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn mark_step_failed(
            &self,
            run_id: Uuid,
            step_id: &str,
            error_summary: &str,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "failed".to_string();
                s.error_summary = Some(error_summary.to_string());
                s.completed_at = Some(Utc::now());
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn mark_step_skipped(
            &self,
            run_id: Uuid,
            step_id: &str,
            reason: &str,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "skipped".to_string();
                s.error_summary = Some(reason.to_string());
                s.completed_at = Some(Utc::now());
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn mark_step_cancelled(
            &self,
            run_id: Uuid,
            step_id: &str,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.status = "cancelled".to_string();
                s.completed_at = Some(Utc::now());
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn increment_step_retry(
            &self,
            run_id: Uuid,
            step_id: &str,
            error_summary: &str,
        ) -> Result<Option<RunStep>, String> {
            let mut guard = self.steps.lock().expect("steps lock");
            if let Some(s) = guard.get_mut(&(run_id, step_id.to_string())) {
                s.retry_count += 1;
                s.error_summary = Some(error_summary.to_string());
                return Ok(Some(s.clone()));
            }
            Ok(None)
        }

        async fn create_approval(
            &self,
            run_id: Uuid,
            step_id: &str,
            action: &str,
            risk_level: &str,
        ) -> Result<Approval, String> {
            let approval = Approval {
                id: Uuid::new_v4(),
                run_id,
                step_id: step_id.to_string(),
                action: action.to_string(),
                risk_level: risk_level.to_string(),
                status: "pending".to_string(),
                requested_at: Utc::now(),
                resolved_at: None,
                resolved_by: None,
                resolution_note: None,
            };
            self.approvals
                .lock()
                .expect("approvals lock")
                .insert(approval.id, approval.clone());
            Ok(approval)
        }
    }

    fn test_workflow(definition: Value) -> Workflow {
        Workflow {
            id: Uuid::new_v4(),
            name: "test-wf".to_string(),
            mode: "automated".to_string(),
            definition_json: definition,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn drain_events(rx: &mut broadcast::Receiver<RunEvent>) -> Vec<RunEvent> {
        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        events
    }

    #[test]
    fn parses_fe_stages_with_parallel_groups_and_validates() {
        let def = json!({
            "steps": [
                { "id": "plan", "name": "Plan" },
                { "id": "lint", "name": "Lint", "parallel_group": "checks" },
                { "id": "test", "name": "Test", "parallel_group": "checks" },
                { "id": "review", "name": "Review", "requires_approval": true }
            ]
        });
        let steps = parse_workflow_steps(&def);
        assert_eq!(steps.len(), 4);
        assert!(steps[0].depends_on.is_empty());
        assert_eq!(steps[1].depends_on, vec!["plan"]);
        assert_eq!(steps[2].depends_on, vec!["plan"]);
        assert_eq!(steps[3].depends_on, vec!["lint", "test"]);
        assert!(validate_workflow_dag(&steps, Some(10)).is_ok());
    }

    #[test]
    fn rejects_cyclic_workflow_definition() {
        let def = json!({
            "steps": [
                { "id": "a", "name": "A", "depends_on": ["b"] },
                { "id": "b", "name": "B", "depends_on": ["a"] }
            ]
        });
        let steps = parse_workflow_steps(&def);
        let err = validate_workflow_dag(&steps, None).unwrap_err();
        assert!(err.contains("cycle"), "unexpected error: {err}");
    }

    #[tokio::test]
    async fn diamond_dag_emits_broadcast_events_in_dependency_order() {
        let def = json!({
            "steps": [
                { "id": "d", "name": "Merge", "depends_on": ["b", "c"], "prompt_template": "combine {{steps.b.output}} + {{steps.c.output}}" },
                { "id": "b", "name": "Branch B", "depends_on": ["a"], "prompt_template": "from={{steps.a.output}}" },
                { "id": "c", "name": "Branch C", "depends_on": ["a"] },
                { "id": "a", "name": "Root", "depends_on": [], "mock_output": { "plan": "ok" } }
            ]
        });
        let wf = test_workflow(def);
        let steps = parse_workflow_steps(&wf.definition_json);
        let run_id = Uuid::new_v4();
        let persistence = Arc::new(InMemoryPersistence::default());
        let mut step_db_ids = HashMap::new();
        for s in &steps {
            step_db_ids.insert(s.id.clone(), persistence.seed_step(run_id, &s.id, None));
        }

        let (events_tx, mut rx) = broadcast::channel(128);
        let control = Arc::new(RunControlRegistry::new());
        let report = execute_run(RunExecutionConfig {
            run_id,
            workflow: wf,
            steps,
            step_db_ids,
            run_input_ref: None,
            settings: AgentFlowSettings::default(),
            persistence: persistence.clone(),
            control,
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: None,
            tool_runtime: None,
        })
        .await
        .expect("DAG succeeds");

        assert_eq!(report.state, RunState::Succeeded);
        assert_eq!(persistence.run_status(run_id).as_deref(), Some("succeeded"));
        for id in ["a", "b", "c", "d"] {
            assert_eq!(persistence.step_status(run_id, id), "succeeded");
        }
        let b_input = persistence.step_input(run_id, "b").unwrap();
        let b_input_json: Value = serde_json::from_str(&b_input).unwrap();
        assert_eq!(
            b_input_json["prompt"].as_str(),
            Some("from={\"plan\":\"ok\"}")
        );

        let events = drain_events(&mut rx);
        assert_eq!(events.first().unwrap().event_type, "run.started");
        assert_eq!(events.last().unwrap().event_type, "workflow.completed");

        let find_step_ev = |step_id: &str, status: &str| {
            events
                .iter()
                .position(|e| {
                    e.event_type == "step.status_changed"
                        && e.data.get("step_id").and_then(|v| v.as_str()) == Some(step_id)
                        && e.data.get("new_status").and_then(|v| v.as_str()) == Some(status)
                })
                .expect("expected step event")
        };

        let a_run = find_step_ev("a", "running");
        let a_ok = find_step_ev("a", "succeeded");
        let b_run = find_step_ev("b", "running");
        let b_ok = find_step_ev("b", "succeeded");
        let c_run = find_step_ev("c", "running");
        let c_ok = find_step_ev("c", "succeeded");
        let d_run = find_step_ev("d", "running");
        let d_ok = find_step_ev("d", "succeeded");

        assert!(a_run < a_ok);
        assert!(a_ok < b_run && a_ok < c_run);
        assert!(b_run < b_ok && c_run < c_ok);
        assert!(b_ok < d_run && c_ok < d_run);
        assert!(d_run < d_ok);
    }

    #[tokio::test]
    async fn failure_skips_dependents_and_emits_skipped_events() {
        let def = json!({
            "steps": [
                { "id": "a", "name": "Fail step", "depends_on": [], "simulate_fail": true },
                { "id": "b", "name": "Dependent", "depends_on": ["a"] },
                { "id": "c", "name": "Independent", "depends_on": [] }
            ]
        });
        let wf = test_workflow(def);
        let steps = parse_workflow_steps(&wf.definition_json);
        let run_id = Uuid::new_v4();
        let persistence = Arc::new(InMemoryPersistence::default());
        let mut step_db_ids = HashMap::new();
        for s in &steps {
            step_db_ids.insert(s.id.clone(), persistence.seed_step(run_id, &s.id, None));
        }

        let (events_tx, mut rx) = broadcast::channel(128);
        let settings = AgentFlowSettings {
            max_retries_default: 0,
            ..AgentFlowSettings::default()
        };

        let report = execute_run(RunExecutionConfig {
            run_id,
            workflow: wf,
            steps,
            step_db_ids,
            run_input_ref: None,
            settings,
            persistence: persistence.clone(),
            control: Arc::new(RunControlRegistry::new()),
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: None,
            tool_runtime: None,
        })
        .await
        .expect("DAG report");

        assert_eq!(report.state, RunState::Failed);
        assert_eq!(persistence.run_status(run_id).as_deref(), Some("failed"));
        assert_eq!(persistence.step_status(run_id, "a"), "failed");
        assert_eq!(persistence.step_status(run_id, "b"), "skipped");
        assert_eq!(persistence.step_status(run_id, "c"), "succeeded");

        let events = drain_events(&mut rx);
        assert!(events.iter().any(|e| {
            e.event_type == "step.status_changed"
                && e.data.get("step_id").and_then(|v| v.as_str()) == Some("b")
                && e.data.get("new_status").and_then(|v| v.as_str()) == Some("skipped")
        }));
        assert!(events.iter().any(|e| {
            e.event_type == "run.status_changed"
                && e.data.get("new_status").and_then(|v| v.as_str()) == Some("failed")
        }));
    }

    #[tokio::test]
    async fn approval_gate_waits_and_resumes_on_approval() {
        let def = json!({
            "steps": [
                { "id": "gate", "name": "Review Gate", "requires_approval": true, "risk_level": "high" },
                { "id": "deploy", "name": "Deploy" }
            ]
        });
        let wf = test_workflow(def);
        let steps = parse_workflow_steps(&wf.definition_json);
        let run_id = Uuid::new_v4();
        let persistence = Arc::new(InMemoryPersistence::default());
        let mut step_db_ids = HashMap::new();
        for s in &steps {
            step_db_ids.insert(s.id.clone(), persistence.seed_step(run_id, &s.id, None));
        }

        let (events_tx, mut rx) = broadcast::channel(128);
        let control = Arc::new(RunControlRegistry::new());
        let handle = spawn_run_execution(RunExecutionConfig {
            run_id,
            workflow: wf,
            steps,
            step_db_ids,
            run_input_ref: None,
            settings: AgentFlowSettings::default(),
            persistence: persistence.clone(),
            control: control.clone(),
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: None,
            tool_runtime: None,
        });

        let mut approval_id: Option<Uuid> = None;
        for _ in 0..50 {
            if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
                if ev.event_type == "approval.requested" {
                    let id_str = ev.data.get("approval_id").and_then(|v| v.as_str()).unwrap();
                    approval_id = Some(Uuid::parse_str(id_str).unwrap());
                    break;
                }
            }
        }
        let aid = approval_id.expect("approval.requested should be emitted");
        assert_eq!(
            persistence.run_status(run_id).as_deref(),
            Some("waiting_approval")
        );
        assert_eq!(persistence.step_status(run_id, "gate"), "waiting_approval");

        assert!(control.resolve_approval_by_id(aid, true, Some("approved".into())));
        handle.await.expect("spawned task joins");

        assert_eq!(persistence.run_status(run_id).as_deref(), Some("succeeded"));
        assert_eq!(persistence.step_status(run_id, "gate"), "succeeded");
        assert_eq!(persistence.step_status(run_id, "deploy"), "succeeded");
    }

    #[tokio::test]
    async fn cancel_while_waiting_approval_marks_run_cancelled() {
        let def = json!({
            "steps": [
                { "id": "gate", "name": "Review Gate", "requires_approval": true },
                { "id": "after", "name": "After Gate" }
            ]
        });
        let wf = test_workflow(def);
        let steps = parse_workflow_steps(&wf.definition_json);
        let run_id = Uuid::new_v4();
        let persistence = Arc::new(InMemoryPersistence::default());
        let mut step_db_ids = HashMap::new();
        for s in &steps {
            step_db_ids.insert(s.id.clone(), persistence.seed_step(run_id, &s.id, None));
        }

        let (events_tx, mut rx) = broadcast::channel(128);
        let control = Arc::new(RunControlRegistry::new());
        let handle = spawn_run_execution(RunExecutionConfig {
            run_id,
            workflow: wf,
            steps,
            step_db_ids,
            run_input_ref: None,
            settings: AgentFlowSettings::default(),
            persistence: persistence.clone(),
            control: control.clone(),
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: None,
            tool_runtime: None,
        });

        let mut saw_approval = false;
        for _ in 0..50 {
            if let Ok(Ok(ev)) = tokio::time::timeout(Duration::from_millis(200), rx.recv()).await {
                if ev.event_type == "approval.requested" {
                    saw_approval = true;
                    break;
                }
            }
        }
        assert!(saw_approval);

        control.cancel_run(run_id);
        handle.await.expect("spawned task joins");

        assert_eq!(persistence.run_status(run_id).as_deref(), Some("cancelled"));
        assert_eq!(persistence.step_status(run_id, "gate"), "cancelled");
        assert_eq!(persistence.step_status(run_id, "after"), "cancelled");
    }

    struct OfflineToolRuntime {
        online_checks: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl ToolRuntime for OfflineToolRuntime {
        async fn is_online(&self, _runtime_id: Uuid) -> Result<bool, String> {
            self.online_checks
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(false)
        }

        async fn enqueue(
            &self,
            _call: super::super::tool_loop::QueuedToolCall,
        ) -> Result<Uuid, String> {
            Err("offline runtime must not enqueue commands".to_string())
        }

        async fn wait_outcome(
            &self,
            _command_id: Uuid,
            _run_id: Uuid,
            _cancel_flag: Arc<AtomicBool>,
            _cancel_notify: Arc<Notify>,
            _timeout: Duration,
        ) -> Result<af_protocol::CommandOutcome, String> {
            Err("offline runtime must not wait for commands".to_string())
        }

        async fn cancel(&self, _command_id: Uuid, _run_id: Uuid) -> Result<(), String> {
            Err("offline runtime must not cancel commands".to_string())
        }
    }

    struct RestoreEnvVar {
        name: &'static str,
        previous: Option<String>,
    }

    impl Drop for RestoreEnvVar {
        fn drop(&mut self) {
            if let Some(value) = self.previous.take() {
                std::env::set_var(self.name, value);
            } else {
                std::env::remove_var(self.name);
            }
        }
    }

    async fn record_legacy_chat(
        axum::extract::State(requests): axum::extract::State<Arc<Mutex<Vec<Value>>>>,
        axum::Json(request): axum::Json<Value>,
    ) -> axum::Json<Value> {
        requests.lock().expect("request lock").push(request);
        axum::Json(json!({
            "choices": [{
                "message": {"role": "assistant", "content": "legacy-answer"},
                "finish_reason": "stop"
            }],
            "usage": {"total_tokens": 2}
        }))
    }

    async fn record_tool_chat(
        axum::extract::State(requests): axum::extract::State<Arc<AtomicUsize>>,
        axum::Json(_request): axum::Json<Value>,
    ) -> axum::Json<Value> {
        let iteration = requests.fetch_add(1, Ordering::SeqCst);
        axum::Json(json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": null,
                    "tool_calls": [{
                        "id": format!("call-{iteration}"),
                        "type": "function",
                        "function": {
                            "name": "fs_read",
                            "arguments": json!({"path": format!("file-{iteration}")}).to_string()
                        }
                    }]
                },
                "finish_reason": "tool_calls"
            }],
            "usage": {"total_tokens": 1}
        }))
    }

    struct SuccessfulToolRuntime {
        queued: AtomicUsize,
    }

    #[async_trait]
    impl ToolRuntime for SuccessfulToolRuntime {
        async fn is_online(&self, _runtime_id: Uuid) -> Result<bool, String> {
            Ok(true)
        }

        async fn enqueue(
            &self,
            _call: super::super::tool_loop::QueuedToolCall,
        ) -> Result<Uuid, String> {
            self.queued.fetch_add(1, Ordering::SeqCst);
            Ok(Uuid::new_v4())
        }

        async fn wait_outcome(
            &self,
            _command_id: Uuid,
            _run_id: Uuid,
            _cancel_flag: Arc<AtomicBool>,
            _cancel_notify: Arc<Notify>,
            _timeout: Duration,
        ) -> Result<af_protocol::CommandOutcome, String> {
            Ok(af_protocol::CommandOutcome::Ok {
                output: json!({"contents": "ok"}),
                truncated: false,
            })
        }

        async fn cancel(&self, _command_id: Uuid, _run_id: Uuid) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn offline_runtime_uses_legacy_provider_once_without_tools() {
        use axum::{routing::post, Router};

        const KEY_ENV: &str = "AF_AGENTFLOW_TOOL_LOOP_FALLBACK_KEY";
        let _env_guard = RestoreEnvVar {
            name: KEY_ENV,
            previous: std::env::var(KEY_ENV).ok(),
        };
        std::env::set_var(KEY_ENV, "test-only-key");

        let requests = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new()
            .route("/v1/chat/completions", post(record_legacy_chat))
            .with_state(requests.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock provider address");
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("serve mock provider");
        });

        let provider = AfProvider {
            id: Uuid::new_v4(),
            name: "legacy-provider".to_string(),
            type_: "openai-compatible".to_string(),
            config_schema_json: json!({
                "base_url": format!("http://{address}/v1"),
                "api_key_env": KEY_ENV,
                "default_model": "mock-model",
            }),
            enabled: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let agent = Agent {
            id: Uuid::new_v4(),
            name: "tool-agent".to_string(),
            description: None,
            role: "assistant".to_string(),
            engine: "llm".to_string(),
            provider_id: Some(provider.id),
            model: Some("mock-model".to_string()),
            system_instructions: None,
            capabilities_json: json!(["tools"]),
            permissions_json: json!({"tool_policy": {"allowed_tools": ["fs_write"]}}),
            workspace_permissions_json: json!({}),
            timeout_seconds: 5,
            retry_policy_json: json!({"max_retries": 0}),
            enabled: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let runtime = Arc::new(OfflineToolRuntime {
            online_checks: std::sync::atomic::AtomicUsize::new(0),
        });
        let (events_tx, _events_rx) = broadcast::channel(16);
        let node = AgentFlowDagNode {
            run_id: Uuid::new_v4(),
            step: ParsedStepDef {
                id: "tool-step".to_string(),
                name: "Tool step".to_string(),
                agent_id: Some(agent.id),
                provider_id: Some(provider.id),
                prompt_template: None,
                requires_approval: false,
                action: "execute".to_string(),
                risk_level: "low".to_string(),
                condition: None,
                depends_on: Vec::new(),
                simulate_fail: false,
                mock_output: None,
            },
            step_db_id: Some(Uuid::new_v4()),
            next_step_ids: Vec::new(),
            run_input_ref: None,
            default_timeout_secs: 5,
            default_max_retries: 0,
            persistence: Arc::new(InMemoryPersistence::default()),
            control: Arc::new(RunControlRegistry::new()),
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: Some(Uuid::new_v4()),
            tool_runtime: Some(runtime.clone()),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
        };

        let output = node
            .execute_once(
                "run the step",
                &ExecutionContext::default(),
                Some(&agent),
                Some(&provider),
                5,
            )
            .await
            .expect("legacy provider call succeeds");
        server.abort();

        assert_eq!(output["output"], "legacy-answer");
        assert_eq!(runtime.online_checks.load(Ordering::SeqCst), 1);
        let requests = requests.lock().expect("request lock");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].get("tools").is_none());
    }

    #[tokio::test]
    async fn tool_loop_iteration_limit_marks_step_and_run_failed() {
        use axum::{routing::post, Router};

        let requests = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route("/v1/chat/completions", post(record_tool_chat))
            .with_state(requests.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock provider");
        let address = listener.local_addr().expect("mock provider address");
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .await
                .expect("serve mock provider");
        });

        let _env_lock = llm_client::env_test_lock().await;
        let _url_guard = RestoreEnvVar {
            name: "AI_HUB_INTERNAL_URL",
            previous: std::env::var("AI_HUB_INTERNAL_URL").ok(),
        };
        let _key_guard = RestoreEnvVar {
            name: "AGENTFLOW_AI_HUB_KEY",
            previous: std::env::var("AGENTFLOW_AI_HUB_KEY").ok(),
        };
        std::env::set_var("AI_HUB_INTERNAL_URL", format!("http://{address}/v1"));
        std::env::set_var("AGENTFLOW_AI_HUB_KEY", "test-only-key");

        let provider = AfProvider {
            id: Uuid::new_v4(),
            name: "tool-loop-provider".to_string(),
            type_: "ai-hub".to_string(),
            config_schema_json: json!({"default_model": "mock-model"}),
            enabled: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let agent = Agent {
            id: Uuid::new_v4(),
            name: "tool-agent".to_string(),
            description: None,
            role: "assistant".to_string(),
            engine: "llm".to_string(),
            provider_id: Some(provider.id),
            model: Some("mock-model".to_string()),
            system_instructions: None,
            capabilities_json: json!(["tools"]),
            permissions_json: json!({"tool_policy": {"allowed_tools": ["fs_read"]}}),
            workspace_permissions_json: json!({}),
            timeout_seconds: 5,
            retry_policy_json: json!({"max_retries": 0}),
            enabled: true,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let definition = json!({
            "steps": [{
                "id": "tool-step",
                "name": "Tool step",
                "agent_id": agent.id,
                "provider_id": provider.id
            }]
        });
        let workflow = test_workflow(definition);
        let steps = parse_workflow_steps(&workflow.definition_json);
        let run_id = Uuid::new_v4();
        let agent_id = agent.id;
        let persistence = Arc::new(InMemoryPersistence::default());
        persistence
            .agents
            .lock()
            .expect("agents lock")
            .insert(agent_id, agent);
        persistence
            .providers
            .lock()
            .expect("providers lock")
            .insert(provider.id, provider);
        let step_id = persistence.seed_step(run_id, "tool-step", Some(agent_id));
        let (events_tx, _events_rx) = broadcast::channel(128);
        let runtime = Arc::new(SuccessfulToolRuntime {
            queued: AtomicUsize::new(0),
        });

        let report = execute_run(RunExecutionConfig {
            run_id,
            workflow,
            steps,
            step_db_ids: HashMap::from([("tool-step".to_string(), step_id)]),
            run_input_ref: None,
            settings: AgentFlowSettings {
                max_retries_default: 0,
                ..AgentFlowSettings::default()
            },
            persistence: persistence.clone(),
            control: Arc::new(RunControlRegistry::new()),
            events_tx,
            http: reqwest::Client::new(),
            runtime_id: Some(Uuid::new_v4()),
            tool_runtime: Some(runtime.clone()),
        })
        .await
        .expect("execution report");
        server.abort();

        assert_eq!(report.state, RunState::Failed);
        assert_eq!(persistence.run_status(run_id).as_deref(), Some("failed"));
        assert_eq!(persistence.step_status(run_id, "tool-step"), "failed");
        assert_eq!(
            requests.load(Ordering::SeqCst),
            20,
            "unexpected execution report: {report:?}"
        );
        assert_eq!(runtime.queued.load(Ordering::SeqCst), 20);
    }

    #[test]
    fn quota_errors_are_not_retried_but_other_failures_keep_policy() {
        assert!(!should_retry_step("Provider returned HTTP 429", 0, 3));
        assert!(should_retry_step("Provider returned HTTP 503", 0, 3));
        assert!(!should_retry_step("Provider returned HTTP 503", 3, 3));
    }
}
