from typing import List, Optional
from fastapi import APIRouter, Depends, Query
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.run_service import run_service
from app.schemas.agentflow import (
    AgentFlowApprovalResponse,
    AgentFlowRunCreate,
    AgentFlowRunDetailResponse,
    AgentFlowRunResponse,
    AgentFlowRunStepResponse,
)

router = APIRouter(prefix="/runs", tags=["agentflow-runs"])


@router.post("", response_model=AgentFlowRunResponse, status_code=201)
def create_run(
    payload: AgentFlowRunCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.create_run(db, payload)


@router.post("/start", response_model=AgentFlowRunResponse, status_code=201)
def create_and_start_run(
    payload: AgentFlowRunCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.create_and_start(db, payload)


@router.get("", response_model=List[AgentFlowRunResponse])
def list_runs(
    workflow_id: Optional[UUID] = None,
    runtime_id: Optional[UUID] = None,
    status_filter: Optional[str] = Query(default=None, alias="status"),
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.list_runs(db, workflow_id, runtime_id, status_filter)


@router.get("/{run_id}", response_model=AgentFlowRunResponse)
def get_run(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run(db, run_id)


@router.get("/{run_id}/detail", response_model=AgentFlowRunDetailResponse)
def get_run_detail(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run_detail(db, run_id)


@router.get("/{run_id}/steps", response_model=List[AgentFlowRunStepResponse])
def get_run_steps(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run_steps(db, run_id)


@router.get("/{run_id}/approvals", response_model=List[AgentFlowApprovalResponse])
def get_run_approvals(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run_approvals(db, run_id)


@router.post("/{run_id}/start", response_model=AgentFlowRunResponse)
def start_run(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.start_execution(db, run_id)


@router.post("/{run_id}/cancel", response_model=AgentFlowRunResponse)
def cancel_run(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.cancel_execution(db, run_id)


@router.post("/{run_id}/retry", response_model=AgentFlowRunResponse)
def retry_run(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.retry_execution(db, run_id)


@router.post("/{run_id}/resume", response_model=AgentFlowRunResponse)
def resume_run_after_approval(
    run_id: UUID,
    step_id: str,
    approved: bool,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.resume_after_approval(db, run_id, step_id, approved)
