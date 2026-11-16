from typing import Any, Dict, List, Optional
from uuid import UUID
from enum import Enum
import json
import threading

from sqlalchemy.orm import Session

from app.models.agentflow import (
    AgentFlowRun,
    AgentFlowRunStep,
    AgentFlowWorkflow,
    AgentFlowAgent,
    AgentFlowApproval,
    AgentFlowRuntime,
    AgentFlowRuntimeCommand,
    AgentFlowWorkspace,
)
from app.schemas.agentflow import AgentFlowRunCreate
from app.services.agentflow.runtime_service import runtime_service
from app.services.agentflow.realtime import emit_run_event
from app.utils.datetime import utc_now_naive


class RunStatus(str, Enum):
    PENDING = "pending"
    RUNNING = "running"
    PAUSED = "paused"
    WAITING_APPROVAL = "waiting_approval"
    COMPLETED = "completed"
    FAILED = "failed"
    CANCELLED = "cancelled"
    RETRYING = "retrying"


class StepStatus(str, Enum):
    PENDING = "pending"
    RUNNING = "running"
    WAITING_APPROVAL = "waiting_approval"
    COMPLETED = "completed"
    FAILED = "failed"
    SKIPPED = "skipped"
    CANCELLED = "cancelled"


class ApprovalStatus(str, Enum):
    PENDING = "pending"
    APPROVED = "approved"
    REJECTED = "rejected"


TERMINAL_RUN_STATUSES = {RunStatus.COMPLETED, RunStatus.FAILED, RunStatus.CANCELLED}


class WorkflowExecutionError(Exception):
    def __init__(self, message: str, step_id: Optional[str] = None, retryable: bool = False):
        super().__init__(message)
        self.step_id = step_id
        self.retryable = retryable


def _emit(run_id: UUID, event_type: str, data: dict) -> None:
    emit_run_event(
        run_id,
        {
            "type": event_type,
            "run_id": str(run_id),
            "timestamp": utc_now_naive().isoformat(),
            "data": data,
        },
    )


class WorkflowExecutor:
    """Pure workflow-definition helpers plus guarded state transitions."""

    VALID_RUN_TRANSITIONS = {
        RunStatus.PENDING: {RunStatus.RUNNING, RunStatus.CANCELLED},
        RunStatus.RUNNING: {
            RunStatus.PAUSED,
            RunStatus.WAITING_APPROVAL,
            RunStatus.COMPLETED,
            RunStatus.FAILED,
            RunStatus.CANCELLED,
            RunStatus.RETRYING,
        },
        RunStatus.PAUSED: {RunStatus.RUNNING, RunStatus.CANCELLED},
        RunStatus.WAITING_APPROVAL: {RunStatus.RUNNING, RunStatus.FAILED, RunStatus.CANCELLED},
        RunStatus.RETRYING: {RunStatus.RUNNING, RunStatus.FAILED, RunStatus.CANCELLED},
        RunStatus.COMPLETED: set(),
        RunStatus.FAILED: {RunStatus.RUNNING, RunStatus.RETRYING, RunStatus.CANCELLED},
        RunStatus.CANCELLED: set(),
    }

    VALID_STEP_TRANSITIONS = {
        StepStatus.PENDING: {
            StepStatus.RUNNING,
            StepStatus.SKIPPED,
            StepStatus.WAITING_APPROVAL,
            StepStatus.CANCELLED,
        },
        StepStatus.RUNNING: {
            StepStatus.COMPLETED,
            StepStatus.FAILED,
            StepStatus.WAITING_APPROVAL,
            StepStatus.CANCELLED,
            StepStatus.PENDING,
        },
        StepStatus.WAITING_APPROVAL: {StepStatus.RUNNING, StepStatus.FAILED, StepStatus.CANCELLED},
        StepStatus.COMPLETED: set(),
        StepStatus.FAILED: {StepStatus.PENDING, StepStatus.RUNNING, StepStatus.CANCELLED},
        StepStatus.SKIPPED: set(),
        StepStatus.CANCELLED: set(),
    }

    def __init__(self, db: Session):
        self.db = db

    # ----------------------------- transitions -----------------------------
    def validate_run_transition(self, current: str, target: str) -> bool:
        try:
            return RunStatus(target) in self.VALID_RUN_TRANSITIONS.get(RunStatus(current), set())
        except ValueError:
            return False

    def validate_step_transition(self, current: str, target: str) -> bool:
        try:
            return StepStatus(target) in self.VALID_STEP_TRANSITIONS.get(StepStatus(current), set())
        except ValueError:
            return False

    def transition_run(
        self, run: AgentFlowRun, new_status: str, current_step_id: Optional[str] = None
    ) -> AgentFlowRun:
        new_status = RunStatus(new_status).value
        if run.status == new_status:
            if current_step_id is not None:
                run.current_step_id = current_step_id
                self.db.commit()
            return run
        if not self.validate_run_transition(run.status, new_status):
            raise WorkflowExecutionError(
                f"Invalid run status transition: {run.status} -> {new_status}"
            )
        old_status = run.status
        run.status = new_status
        if current_step_id is not None:
            run.current_step_id = current_step_id
        if new_status in TERMINAL_RUN_STATUSES:
            run.completed_at = utc_now_naive()
        else:
            run.completed_at = None
        self.db.commit()
        self.db.refresh(run)
        _emit(
            run.id,
            "run.status_changed",
            {
                "old_status": old_status,
                "new_status": new_status,
                "current_step_id": run.current_step_id,
            },
        )
        return run

    def transition_step(
        self,
        step: AgentFlowRunStep,
        new_status: str,
        error_summary: Optional[str] = None,
    ) -> AgentFlowRunStep:
        new_status = StepStatus(new_status).value
        if step.status == new_status:
            if error_summary is not None:
                step.error_summary = error_summary
                self.db.commit()
            return step
        if not self.validate_step_transition(step.status, new_status):
            raise WorkflowExecutionError(
                f"Invalid step status transition: {step.status} -> {new_status}"
            )
        old_status = step.status
        step.status = new_status
        if new_status == StepStatus.RUNNING:
            step.started_at = utc_now_naive()
            step.completed_at = None
        elif new_status in (
            StepStatus.COMPLETED,
            StepStatus.FAILED,
            StepStatus.SKIPPED,
            StepStatus.CANCELLED,
        ):
            step.completed_at = utc_now_naive()
        if error_summary is not None:
            step.error_summary = error_summary
        self.db.commit()
        self.db.refresh(step)
        _emit(
            step.run_id,
            "step.status_changed",
            {
                "step_id": step.step_id,
                "step_db_id": str(step.id),
                "old_status": old_status,
                "new_status": new_status,
                "error_summary": step.error_summary,
                "retry_count": step.retry_count,
            },
        )
        return step

    # --------------------------- definition helpers -------------------------
    def parse_workflow_definition(self, workflow: AgentFlowWorkflow) -> Dict[str, Any]:
        definition = workflow.definition_json
        if not isinstance(definition, dict):
            raise WorkflowExecutionError("Workflow definition must be a JSON object")
        return definition

    def get_step_definition(self, definition: Dict[str, Any], step_id: str) -> Dict[str, Any]:
        for step in definition.get("steps", []):
            if step.get("id") == step_id:
                return step
        raise WorkflowExecutionError(f"Step {step_id} not found in workflow definition")

    def get_initial_step_id(self, definition: Dict[str, Any]) -> str:
        steps = definition.get("steps", [])
        if not steps:
            raise WorkflowExecutionError("Workflow has no steps")
        step_id = steps[0].get("id")
        if not step_id:
            raise WorkflowExecutionError("Workflow step is missing an id")
        return step_id

    def get_next_step_ids(
        self,
        definition: Dict[str, Any],
        current_step_id: str,
        step_output: Optional[Any] = None,
    ) -> List[str]:
        step_def = self.get_step_definition(definition, current_step_id)
        next_steps = step_def.get("next", [])
        if not next_steps:
            return []
        if isinstance(next_steps, str):
            next_steps = [next_steps]
        condition = step_def.get("condition")
        if condition and step_output is not None:
            if condition.get("type") == "expression":
                return [s for s in next_steps if self._evaluate_condition(condition, step_output)]
            if condition.get("type") == "equals":
                field = condition.get("field")
                expected = condition.get("value")
                actual = step_output.get(field) if isinstance(step_output, dict) else None
                return next_steps if actual == expected else []
        return list(next_steps)

    def _evaluate_condition(self, condition: Dict, output: Any) -> bool:
        expr = condition.get("expression", "")
        try:
            return bool(eval(expr, {"__builtins__": {}}, {"output": output}))  # noqa: S307
        except Exception:
            return False

    def check_approval_required(self, step_def: Dict[str, Any]) -> bool:
        return bool(step_def.get("requires_approval", False))

    def get_approval_risk_level(self, step_def: Dict[str, Any]) -> str:
        risk = step_def.get("risk_level", "medium")
        return risk if risk in {"low", "medium", "high", "critical"} else "medium"

    def resolve_artifact_ref(self, ref: Any, artifacts: Dict[str, Any]) -> Any:
        if isinstance(ref, str) and ref.startswith("$"):
            return artifacts.get(ref[1:])
        return ref

    def prepare_step_input(
        self, step_def: Dict[str, Any], artifacts: Dict[str, Any]
    ) -> Dict[str, Any]:
        input_mapping = step_def.get("input_mapping") or {}
        if not isinstance(input_mapping, dict):
            return {}
        return {
            key: self.resolve_artifact_ref(ref, artifacts)
            for key, ref in input_mapping.items()
        }

    def store_step_output(
        self, artifacts: Dict[str, Any], step_def: Dict[str, Any], output: Any
    ) -> None:
        output_mapping = step_def.get("output_mapping") or {}
        if not isinstance(output, dict) or not isinstance(output_mapping, dict):
            return
        for key, ref in output_mapping.items():
            if key in output and isinstance(ref, str):
                artifacts[ref.lstrip("$")] = output[key]

    def get_agent_for_step(self, step_def: Dict[str, Any]) -> Optional[AgentFlowAgent]:
        agent_id = step_def.get("agent_id")
        if agent_id:
            return (
                self.db.query(AgentFlowAgent)
                .filter(AgentFlowAgent.id == agent_id)
                .first()
            )
        role = step_def.get("role")
        if role:
            return (
                self.db.query(AgentFlowAgent)
                .filter(AgentFlowAgent.role == role, AgentFlowAgent.enabled.is_(True))
                .order_by(AgentFlowAgent.created_at)
                .first()
            )
        return None

    def calculate_retry_delay(self, retry_policy: Dict, attempt: int) -> int:
        base_delay = retry_policy.get("base_delay_seconds", 2)
        max_delay = retry_policy.get("max_delay_seconds", 300)
        multiplier = retry_policy.get("multiplier", 2)
        jitter = retry_policy.get("jitter", False)
        delay = min(base_delay * (multiplier ** attempt), max_delay)
        if jitter:
            import random

            delay = int(delay * (0.5 + random.random()))
        return int(delay)

    def should_retry(
        self, step: AgentFlowRunStep, step_def: Dict[str, Any], error: Exception
    ) -> bool:
        retry_policy = step_def.get("retry_policy") or {}
        max_retries = retry_policy.get("max_retries", 3)
        if step.retry_count >= max_retries:
            return False
        retryable_errors = retry_policy.get(
            "retryable_errors",
            ["timeout", "network", "rate_limit", "connection", "runtime", "unavailable"],
        )
        error_str = str(error).lower()
        return any(str(token).lower() in error_str for token in retryable_errors)


class WorkflowExecutionService:
    def __init__(self, db: Session):
        self.db = db
        self.executor = WorkflowExecutor(db)

    # ------------------------------- run lifecycle -------------------------
    def create_and_start_run(self, payload: AgentFlowRunCreate) -> AgentFlowRun:
        # Imported lazily to avoid a module-level circular import with run_service.
        from app.services.agentflow.run_service import run_service

        run = run_service.create_run(self.db, payload)
        return self.start_run(run.id)

    def start_run(self, run_id: UUID) -> AgentFlowRun:
        run = self._get_run(run_id)
        if run.status != RunStatus.PENDING:
            raise WorkflowExecutionError(
                f"Run must be in pending status, current: {run.status}"
            )
        workflow = self._get_workflow(run.workflow_id)
        definition = self.executor.parse_workflow_definition(workflow)
        initial_step_id = self.executor.get_initial_step_id(definition)
        self._ensure_runtime(run)

        self.executor.transition_run(run, RunStatus.RUNNING, initial_step_id)
        _emit(
            run.id,
            "run.started",
            {"workflow_id": str(run.workflow_id), "initial_step_id": initial_step_id},
        )
        self._create_step_record(
            run, initial_step_id, self.executor.get_step_definition(definition, initial_step_id)
        )
        return self._execute_next_steps(run, definition)

    def cancel_run(self, run_id: UUID) -> AgentFlowRun:
        run = self._get_run(run_id)
        if run.status in (RunStatus.COMPLETED, RunStatus.CANCELLED):
            return run

        steps = (
            self.db.query(AgentFlowRunStep)
            .filter(
                AgentFlowRunStep.run_id == run_id,
                AgentFlowRunStep.status.in_(
                    [StepStatus.PENDING, StepStatus.RUNNING, StepStatus.WAITING_APPROVAL]
                ),
            )
            .all()
        )
        for step in steps:
            runtime_service.cancel_pending_commands(self.db, step.id)
            self.executor.transition_step(step, StepStatus.CANCELLED)

        approvals = (
            self.db.query(AgentFlowApproval)
            .filter(
                AgentFlowApproval.run_id == run_id,
                AgentFlowApproval.status == ApprovalStatus.PENDING,
            )
            .all()
        )
        for approval in approvals:
            approval.status = ApprovalStatus.REJECTED.value
            approval.resolved_at = utc_now_naive()
            approval.resolution_note = "Run cancelled"
        self.db.commit()

        if run.status != RunStatus.CANCELLED:
            self.executor.transition_run(run, RunStatus.CANCELLED)
        _emit(run.id, "run.cancelled", {})
        return run

    def retry_run(self, run_id: UUID) -> AgentFlowRun:
        run = self._get_run(run_id)
        if run.status not in (RunStatus.FAILED, RunStatus.CANCELLED):
            raise WorkflowExecutionError(
                f"Only failed or cancelled runs can be retried, current: {run.status}"
            )
        workflow = self._get_workflow(run.workflow_id)
        definition = self.executor.parse_workflow_definition(workflow)

        retryable_steps = (
            self.db.query(AgentFlowRunStep)
            .filter(
                AgentFlowRunStep.run_id == run.id,
                AgentFlowRunStep.status.in_([StepStatus.FAILED, StepStatus.CANCELLED]),
            )
            .all()
        )
        for step in retryable_steps:
            # Explicit operator-driven restart: reset state directly (CANCELLED is terminal
            # for the automatic state machine, not for an explicit retry).
            step.status = StepStatus.PENDING.value
            step.started_at = None
            step.completed_at = None
            step.error_summary = None
            _emit(
                run.id,
                "step.status_changed",
                {
                    "step_id": step.step_id,
                    "step_db_id": str(step.id),
                    "old_status": StepStatus.FAILED.value,
                    "new_status": StepStatus.PENDING.value,
                    "error_summary": None,
                    "retry_count": step.retry_count,
                },
            )
        self.db.commit()

        if run.status == RunStatus.CANCELLED:
            # Cancelled is terminal for the state machine; restart it explicitly.
            run.status = RunStatus.RUNNING
            run.completed_at = None
            self.db.commit()
        else:
            self.executor.transition_run(run, RunStatus.RUNNING)
        _emit(run.id, "run.retried", {"retry_step_count": len(retryable_steps)})
        return self._execute_next_steps(run, definition)

    def resume_after_approval(self, run_id: UUID, step_id: str, approved: bool) -> AgentFlowRun:
        run = self._get_run(run_id)
        step = (
            self.db.query(AgentFlowRunStep)
            .filter(
                AgentFlowRunStep.run_id == run_id,
                AgentFlowRunStep.step_id == step_id,
            )
            .order_by(AgentFlowRunStep.started_at.desc())
            .first()
        )
        if not step:
            raise WorkflowExecutionError("Step not found")

        _emit(run.id, "approval.resolved", {"step_id": step_id, "approved": approved})

        if not approved:
            step.error_summary = "Rejected by approver"
            if step.status == StepStatus.WAITING_APPROVAL:
                self.executor.transition_step(step, StepStatus.FAILED)
            self.executor.transition_run(run, RunStatus.FAILED)
            return run

        if step.status == StepStatus.WAITING_APPROVAL:
            self.executor.transition_step(step, StepStatus.RUNNING)
        self.executor.transition_run(run, RunStatus.RUNNING, step.step_id)
        workflow = self._get_workflow(run.workflow_id)
        definition = self.executor.parse_workflow_definition(workflow)
        self._execute_step(run, step, definition, skip_approval=True)
        return run

    # ------------------------------- execution -----------------------------
    def _execute_next_steps(self, run: AgentFlowRun, definition: Dict[str, Any]) -> AgentFlowRun:
        pending_steps = (
            self.db.query(AgentFlowRunStep)
            .filter(
                AgentFlowRunStep.run_id == run.id,
                AgentFlowRunStep.status == StepStatus.PENDING,
            )
            .order_by(AgentFlowRunStep.started_at, AgentFlowRunStep.step_id)
            .all()
        )
        for step in pending_steps:
            self.db.refresh(run)
            if run.status not in (RunStatus.RUNNING, RunStatus.RETRYING):
                break
            self._execute_step(run, step, definition)
        self.db.refresh(run)
        return run

    def _execute_step(
        self,
        run: AgentFlowRun,
        step: AgentFlowRunStep,
        definition: Dict[str, Any],
        skip_approval: bool = False,
    ) -> None:
        step_def = self.executor.get_step_definition(definition, step.step_id)

        if step.status == StepStatus.PENDING:
            self.executor.transition_step(step, StepStatus.RUNNING)
        self.executor.transition_run(run, RunStatus.RUNNING, step.step_id)

        if not skip_approval and self.executor.check_approval_required(step_def):
            self._request_approval(run, step, step_def)
            return

        artifacts = self._collect_artifacts(run)
        input_data = self.executor.prepare_step_input(step_def, artifacts)
        command = self._build_runtime_command(run, step, step_def, input_data)

        try:
            self._send_to_runtime(run, step, command)
        except WorkflowExecutionError as exc:
            if exc.retryable and self.executor.should_retry(step, step_def, exc):
                self._handle_retry(run, step, step_def, exc)
            else:
                self.executor.transition_step(step, StepStatus.FAILED, error_summary=str(exc))
                self.executor.transition_run(run, RunStatus.FAILED)
        except Exception as exc:  # pragma: no cover - defensive
            self.executor.transition_step(step, StepStatus.FAILED, error_summary=str(exc))
            self.executor.transition_run(run, RunStatus.FAILED)

    def handle_command_result(
        self,
        command_id: UUID,
        status: str,
        output: Optional[str],
        artifacts: list,
        error: Optional[str],
        duration_ms: Optional[int],
    ) -> None:
        command = (
            self.db.query(AgentFlowRuntimeCommand)
            .filter(AgentFlowRuntimeCommand.id == command_id)
            .first()
        )
        if not command:
            return

        step = (
            self.db.query(AgentFlowRunStep)
            .filter(AgentFlowRunStep.id == command.step_id)
            .first()
        )
        if not step:
            return
        if step.status == StepStatus.COMPLETED:
            # Duplicate/late result: never advance the workflow twice.
            return
        run = self._get_run(step.run_id)
        if run.status == RunStatus.CANCELLED:
            return
        workflow = self._get_workflow(run.workflow_id)
        definition = self.executor.parse_workflow_definition(workflow)
        step_def = self.executor.get_step_definition(definition, step.step_id)

        if status == "success":
            self._store_step_result(step, step_def, output, artifacts, duration_ms)
            if step.status == StepStatus.RUNNING:
                self.executor.transition_step(step, StepStatus.COMPLETED)
            parsed_output = self._parse_output(output)
            self._advance_workflow(run, step, definition, parsed_output)
            return

        if status == "cancelled":
            if step.status != StepStatus.CANCELLED:
                self.executor.transition_step(step, StepStatus.CANCELLED)
            return

        failure = WorkflowExecutionError(error or "Runtime reported a failed step")
        if self.executor.should_retry(step, step_def, failure):
            self._handle_retry(run, step, step_def, failure)
        else:
            self.executor.transition_step(
                step, StepStatus.FAILED, error_summary=error or "Runtime reported a failed step"
            )
            self.executor.transition_run(run, RunStatus.FAILED)

    def _advance_workflow(
        self,
        run: AgentFlowRun,
        step: AgentFlowRunStep,
        definition: Dict[str, Any],
        output: Optional[Any],
    ) -> None:
        next_step_ids = self.executor.get_next_step_ids(definition, step.step_id, output)

        if not next_step_ids:
            run.output_artifact_ref = json.dumps(self._collect_artifacts(run))
            self.db.commit()
            self.executor.transition_run(run, RunStatus.COMPLETED)
            _emit(
                run.id,
                "workflow.completed",
                {"output_artifact_ref": run.output_artifact_ref},
            )
            return

        _emit(
            run.id,
            "workflow.advanced",
            {"completed_step_id": step.step_id, "next_step_ids": next_step_ids},
        )

        for next_step_id in next_step_ids:
            next_step_def = self.executor.get_step_definition(definition, next_step_id)
            self._create_step_record(run, next_step_id, next_step_def)

        self._execute_next_steps(run, definition)

    # ------------------------------- helpers -------------------------------
    def _get_run(self, run_id: UUID) -> AgentFlowRun:
        run = self.db.query(AgentFlowRun).filter(AgentFlowRun.id == run_id).first()
        if not run:
            raise WorkflowExecutionError("Run not found")
        return run

    def _get_workflow(self, workflow_id: UUID) -> AgentFlowWorkflow:
        workflow = (
            self.db.query(AgentFlowWorkflow)
            .filter(AgentFlowWorkflow.id == workflow_id)
            .first()
        )
        if not workflow:
            raise WorkflowExecutionError("Workflow not found")
        return workflow

    def _ensure_runtime(self, run: AgentFlowRun) -> None:
        if run.runtime_id:
            return
        runtime = (
            self.db.query(AgentFlowRuntime)
            .filter(AgentFlowRuntime.status == "connected")
            .order_by(AgentFlowRuntime.last_heartbeat.desc())
            .first()
        )
        if runtime:
            run.runtime_id = runtime.id
            self.db.commit()

    def _create_step_record(
        self, run: AgentFlowRun, step_id: str, step_def: Dict[str, Any]
    ) -> AgentFlowRunStep:
        agent = self.executor.get_agent_for_step(step_def)
        step = AgentFlowRunStep(
            run_id=run.id,
            step_id=step_id,
            agent_id=agent.id if agent else None,
            status=StepStatus.PENDING.value,
            retry_count=0,
        )
        self.db.add(step)
        self.db.commit()
        self.db.refresh(step)
        _emit(
            run.id,
            "step.created",
            {
                "step_id": step_id,
                "step_db_id": str(step.id),
                "agent_id": str(agent.id) if agent else None,
            },
        )
        return step

    def _collect_artifacts(self, run: AgentFlowRun) -> Dict[str, Any]:
        artifacts: Dict[str, Any] = {}
        if run.input_artifact_ref:
            try:
                parsed = json.loads(run.input_artifact_ref)
                if isinstance(parsed, dict):
                    artifacts.update(parsed)
            except (TypeError, ValueError):
                pass

        completed_steps = (
            self.db.query(AgentFlowRunStep)
            .filter(
                AgentFlowRunStep.run_id == run.id,
                AgentFlowRunStep.status == StepStatus.COMPLETED,
            )
            .order_by(AgentFlowRunStep.completed_at)
            .all()
        )
        for step in completed_steps:
            payload = self._step_payload(step)
            mapped = payload.get("mapped")
            if isinstance(mapped, dict):
                artifacts.update(mapped)
        return artifacts

    def _step_payload(self, step: AgentFlowRunStep) -> Dict[str, Any]:
        if not step.output_artifact_ref:
            return {}
        try:
            parsed = json.loads(step.output_artifact_ref)
            return parsed if isinstance(parsed, dict) else {}
        except (TypeError, ValueError):
            return {}

    def _parse_output(self, output: Optional[str]) -> Optional[Any]:
        if output is None:
            return None
        try:
            return json.loads(output)
        except (TypeError, ValueError):
            return {"stdout": output}

    def _store_step_result(
        self,
        step: AgentFlowRunStep,
        step_def: Dict[str, Any],
        output: Optional[str],
        artifacts: list,
        duration_ms: Optional[int],
    ) -> None:
        parsed = self._parse_output(output)
        payload: Dict[str, Any] = {
            "stdout": output if isinstance(output, str) else json.dumps(parsed),
            "artifacts": artifacts or [],
            "duration_ms": duration_ms,
        }
        if isinstance(parsed, dict):
            payload["parsed"] = parsed
            mapped: Dict[str, Any] = {}
            self.executor.store_step_output(mapped, step_def, parsed)
            if mapped:
                payload["mapped"] = mapped
        step.output_artifact_ref = json.dumps(payload)
        self.db.commit()

    def _build_runtime_command(
        self,
        run: AgentFlowRun,
        step: AgentFlowRunStep,
        step_def: Dict[str, Any],
        input_data: Dict[str, Any],
    ) -> Dict[str, Any]:
        agent = self.executor.get_agent_for_step(step_def)
        working_directory = step_def.get("working_directory")
        if not working_directory and run.workspace_id:
            workspace = (
                self.db.query(AgentFlowWorkspace)
                .filter(AgentFlowWorkspace.id == run.workspace_id)
                .first()
            )
            if workspace:
                working_directory = workspace.path

        prompt = (
            input_data.get("prompt")
            or step_def.get("prompt")
            or step_def.get("instructions")
            or step_def.get("description")
            or f"Execute step {step.step_id}"
        )
        input_payload = dict(input_data)
        input_payload["prompt"] = prompt
        if working_directory:
            input_payload["working_directory"] = working_directory

        return {
            "type": "execute_step",
            "command_type": "execute_step",
            "step_id": step.step_id,
            "step_db_id": str(step.id),
            "run_id": str(run.id),
            "agent": {
                "id": str(agent.id) if agent else None,
                "role": step_def.get("role") or (agent.role if agent else None),
                "engine": agent.engine if agent else step_def.get("engine", "mock"),
                "model": agent.model if agent else step_def.get("model"),
                "system_instructions": agent.system_instructions if agent else step_def.get("system_instructions"),
                "capabilities": (agent.capabilities_json if agent else step_def.get("capabilities", [])),
                "permissions": (agent.permissions_json if agent else step_def.get("permissions", {})),
                "timeout_seconds": (agent.timeout_seconds if agent else step_def.get("timeout_seconds", 300)),
            },
            "input": input_payload,
            "config": step_def.get("config", {}),
        }

    def _send_to_runtime(
        self, run: AgentFlowRun, step: AgentFlowRunStep, command: Dict[str, Any]
    ) -> None:
        if not run.runtime_id:
            raise WorkflowExecutionError("No runtime assigned to run")

        runtime = (
            self.db.query(AgentFlowRuntime)
            .filter(AgentFlowRuntime.id == run.runtime_id)
            .first()
        )
        if not runtime:
            raise WorkflowExecutionError("Runtime not found")
        if runtime.status != "connected":
            raise WorkflowExecutionError("Runtime not connected")

        runtime_service.create_command(
            self.db, run.runtime_id, step.id, "execute_step", command
        )
        _emit(
            run.id,
            "step.command_queued",
            {"step_id": step.step_id, "step_db_id": str(step.id)},
        )

    def _request_approval(
        self, run: AgentFlowRun, step: AgentFlowRunStep, step_def: Dict[str, Any]
    ) -> None:
        approval = AgentFlowApproval(
            run_id=run.id,
            step_id=step.step_id,
            action=step_def.get("action", "execute"),
            risk_level=self.executor.get_approval_risk_level(step_def),
            status=ApprovalStatus.PENDING.value,
        )
        self.db.add(approval)
        self.db.commit()
        self.db.refresh(approval)
        if step.status != StepStatus.WAITING_APPROVAL:
            self.executor.transition_step(step, StepStatus.WAITING_APPROVAL)
        self.executor.transition_run(run, RunStatus.WAITING_APPROVAL)
        _emit(
            run.id,
            "approval.requested",
            {
                "approval_id": str(approval.id),
                "step_id": step.step_id,
                "action": approval.action,
                "risk_level": approval.risk_level,
            },
        )

    def _handle_retry(
        self,
        run: AgentFlowRun,
        step: AgentFlowRunStep,
        step_def: Dict[str, Any],
        error: Exception,
    ) -> None:
        retry_policy = step_def.get("retry_policy") or {}
        delay = self.executor.calculate_retry_delay(retry_policy, step.retry_count)

        step.retry_count += 1
        step.error_summary = str(error)
        if step.status != StepStatus.PENDING:
            self.executor.transition_step(step, StepStatus.PENDING)
        else:
            self.db.commit()
        self.executor.transition_run(run, RunStatus.RETRYING)

        if delay <= 0:
            self._retry_step(run.id, step.id)
            return

        threading.Timer(delay, lambda: self._retry_step(run.id, step.id)).start()

    def _retry_step(self, run_id: UUID, step_id: UUID) -> None:
        from app.database.session import SessionLocal

        db = SessionLocal()
        try:
            run = db.query(AgentFlowRun).filter(AgentFlowRun.id == run_id).first()
            step = db.query(AgentFlowRunStep).filter(AgentFlowRunStep.id == step_id).first()
            if not run or not step or run.status not in (RunStatus.RETRYING, RunStatus.RUNNING):
                return
            workflow = (
                db.query(AgentFlowWorkflow)
                .filter(AgentFlowWorkflow.id == run.workflow_id)
                .first()
            )
            if not workflow:
                return
            service = WorkflowExecutionService(db)
            definition = service.executor.parse_workflow_definition(workflow)
            service._execute_step(run, step, definition)
        except Exception:  # pragma: no cover - background retry must not crash the worker
            pass
        finally:
            db.close()


def get_workflow_execution_service(db: Session) -> WorkflowExecutionService:
    return WorkflowExecutionService(db)
