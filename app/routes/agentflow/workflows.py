from typing import List, Optional
from fastapi import APIRouter, Depends, HTTPException
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.workflow_service import workflow_service
from app.schemas.agentflow import (
    AgentFlowRunCreate,
    AgentFlowRunLaunch,
    AgentFlowRunResponse,
    AgentFlowWorkflowCreate,
    AgentFlowWorkflowUpdate,
    AgentFlowWorkflowResponse,
)

router = APIRouter(prefix="/workflows", tags=["agentflow-workflows"])


@router.post("", response_model=AgentFlowWorkflowResponse, status_code=201)
def create_workflow(
    payload: AgentFlowWorkflowCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workflow_service.create_workflow(db, payload)


@router.get("", response_model=List[AgentFlowWorkflowResponse])
def list_workflows(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workflow_service.list_workflows(db)


@router.get("/{workflow_id}", response_model=AgentFlowWorkflowResponse)
def get_workflow(
    workflow_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workflow_service.get_workflow(db, workflow_id)


@router.patch("/{workflow_id}", response_model=AgentFlowWorkflowResponse)
def update_workflow(
    workflow_id: UUID,
    payload: AgentFlowWorkflowUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workflow_service.update_workflow(db, workflow_id, payload)


@router.delete("/{workflow_id}", status_code=204)
def delete_workflow(
    workflow_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    workflow_service.delete_workflow(db, workflow_id)


@router.post("/{workflow_id}/run", response_model=AgentFlowRunResponse, status_code=201)
def execute_workflow(
    workflow_id: UUID,
    payload: Optional[AgentFlowRunLaunch] = None,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    """Create and immediately start a run for this workflow."""
    from app.services.agentflow.run_service import run_service

    launch = payload or AgentFlowRunLaunch()
    run = run_service.create_and_start(
        db,
        AgentFlowRunCreate(
            workflow_id=workflow_id,
            runtime_id=launch.runtime_id,
            workspace_id=launch.workspace_id,
        ),
    )
    return run
