from typing import List, Optional
from fastapi import APIRouter, Depends
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.approval_service import approval_service
from app.services.agentflow.run_service import run_service
from app.schemas.agentflow import (
    AgentFlowApprovalCreate,
    AgentFlowApprovalResponse,
    AgentFlowApprovalResolve,
    AgentFlowRunStepResponse,
)

router = APIRouter(prefix="/approvals", tags=["agentflow-approvals"])


@router.get("", response_model=List[AgentFlowApprovalResponse])
def list_approvals(
    run_id: Optional[UUID] = None,
    pending_only: bool = False,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    if pending_only:
        return approval_service.list_pending_approvals(db)
    return approval_service.list_approvals(db, run_id)


# Nested run routes must be declared before "/{approval_id}" so "runs" is not
# parsed as an approval UUID.
@router.get("/runs/{run_id}/steps", response_model=List[AgentFlowRunStepResponse])
def get_run_steps(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run_steps(db, run_id)


@router.get("/runs/{run_id}/approvals", response_model=List[AgentFlowApprovalResponse])
def get_run_approvals(
    run_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return run_service.get_run_approvals(db, run_id)


@router.post("", response_model=AgentFlowApprovalResponse, status_code=201)
def create_approval(
    payload: AgentFlowApprovalCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return approval_service.create_approval(db, payload)


@router.get("/{approval_id}", response_model=AgentFlowApprovalResponse)
def get_approval(
    approval_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return approval_service.get_approval(db, approval_id)


@router.post("/{approval_id}/resolve", response_model=AgentFlowApprovalResponse)
def resolve_approval(
    approval_id: UUID,
    payload: AgentFlowApprovalResolve,
    db: Session = Depends(get_db),
    admin=Depends(require_ai_hub_admin),
):
    return approval_service.resolve_approval(db, approval_id, payload, admin)
