from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowRun, AgentFlowRunStep, AgentFlowApproval, AgentFlowWorkflow
from app.schemas.agentflow import AgentFlowRunCreate
from app.services.agentflow.execution_service import (
    WorkflowExecutionError,
    get_workflow_execution_service,
)


class RunService:
    def create_run(self, db: Session, payload: AgentFlowRunCreate) -> AgentFlowRun:
        workflow = (
            db.query(AgentFlowWorkflow)
            .filter(AgentFlowWorkflow.id == payload.workflow_id)
            .first()
        )
        if not workflow:
            raise HTTPException(status_code=404, detail="Workflow not found")

        run = AgentFlowRun(
            workflow_id=payload.workflow_id,
            runtime_id=payload.runtime_id,
            workspace_id=payload.workspace_id,
            status="pending",
        )
        db.add(run)
        db.commit()
        db.refresh(run)
        return run

    def get_run(self, db: Session, run_id: UUID) -> AgentFlowRun:
        run = db.query(AgentFlowRun).filter(AgentFlowRun.id == run_id).first()
        if not run:
            raise HTTPException(status_code=404, detail="Run not found")
        return run

    def list_runs(
        self,
        db: Session,
        workflow_id: Optional[UUID] = None,
        runtime_id: Optional[UUID] = None,
        status_filter: Optional[str] = None,
    ) -> List[AgentFlowRun]:
        query = db.query(AgentFlowRun)
        if workflow_id:
            query = query.filter(AgentFlowRun.workflow_id == workflow_id)
        if runtime_id:
            query = query.filter(AgentFlowRun.runtime_id == runtime_id)
        if status_filter:
            query = query.filter(AgentFlowRun.status == status_filter)
        return query.order_by(AgentFlowRun.created_at.desc()).all()

    def update_run_status(
        self,
        db: Session,
        run_id: UUID,
        status: str,
        current_step_id: Optional[str] = None,
    ) -> AgentFlowRun:
        run = self.get_run(db, run_id)
        run.status = status
        if current_step_id is not None:
            run.current_step_id = current_step_id
        db.commit()
        db.refresh(run)
        return run

    def get_run_steps(self, db: Session, run_id: UUID) -> List[AgentFlowRunStep]:
        self.get_run(db, run_id)
        return (
            db.query(AgentFlowRunStep)
            .filter(AgentFlowRunStep.run_id == run_id)
            .order_by(AgentFlowRunStep.started_at, AgentFlowRunStep.step_id)
            .all()
        )

    def get_run_approvals(self, db: Session, run_id: UUID) -> List[AgentFlowApproval]:
        return (
            db.query(AgentFlowApproval)
            .filter(AgentFlowApproval.run_id == run_id)
            .order_by(AgentFlowApproval.requested_at)
            .all()
        )

    def get_run_detail(self, db: Session, run_id: UUID) -> dict:
        run = self.get_run(db, run_id)
        workflow = (
            db.query(AgentFlowWorkflow)
            .filter(AgentFlowWorkflow.id == run.workflow_id)
            .first()
        )
        return {
            "id": run.id,
            "workflow_id": run.workflow_id,
            "runtime_id": run.runtime_id,
            "workspace_id": run.workspace_id,
            "status": run.status,
            "current_step_id": run.current_step_id,
            "input_artifact_ref": run.input_artifact_ref,
            "output_artifact_ref": run.output_artifact_ref,
            "created_at": run.created_at,
            "updated_at": run.updated_at,
            "completed_at": run.completed_at,
            "steps": self.get_run_steps(db, run_id),
            "approvals": self.get_run_approvals(db, run_id),
            "workflow": workflow,
        }

    def start_execution(self, db: Session, run_id: UUID) -> AgentFlowRun:
        service = get_workflow_execution_service(db)
        try:
            return service.start_run(run_id)
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))

    def cancel_execution(self, db: Session, run_id: UUID) -> AgentFlowRun:
        service = get_workflow_execution_service(db)
        try:
            return service.cancel_run(run_id)
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))

    def retry_execution(self, db: Session, run_id: UUID) -> AgentFlowRun:
        service = get_workflow_execution_service(db)
        try:
            return service.retry_run(run_id)
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))

    def resume_after_approval(
        self, db: Session, run_id: UUID, step_id: str, approved: bool
    ) -> AgentFlowRun:
        service = get_workflow_execution_service(db)
        try:
            return service.resume_after_approval(run_id, step_id, approved)
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))

    def create_and_start(self, db: Session, payload: AgentFlowRunCreate) -> AgentFlowRun:
        service = get_workflow_execution_service(db)
        try:
            return service.create_and_start_run(payload)
        except WorkflowExecutionError as exc:
            raise HTTPException(status_code=409, detail=str(exc))


run_service = RunService()
