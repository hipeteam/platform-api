from typing import List, Optional
from fastapi import APIRouter, Depends, HTTPException
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.workspace_service import workspace_service
from app.schemas.agentflow import (
    AgentFlowWorkspaceCreate, AgentFlowWorkspaceUpdate, AgentFlowWorkspaceResponse,
)

router = APIRouter(prefix="/workspaces", tags=["agentflow-workspaces"])


@router.post("", response_model=AgentFlowWorkspaceResponse, status_code=201)
def create_workspace(
    payload: AgentFlowWorkspaceCreate,
    runtime_id: Optional[UUID] = None,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workspace_service.create_workspace(db, payload, runtime_id)


@router.get("", response_model=List[AgentFlowWorkspaceResponse])
def list_workspaces(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workspace_service.list_workspaces(db)


@router.get("/{workspace_id}", response_model=AgentFlowWorkspaceResponse)
def get_workspace(
    workspace_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workspace_service.get_workspace(db, workspace_id)


@router.patch("/{workspace_id}", response_model=AgentFlowWorkspaceResponse)
def update_workspace(
    workspace_id: UUID,
    payload: AgentFlowWorkspaceUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return workspace_service.update_workspace(db, workspace_id, payload)


@router.delete("/{workspace_id}", status_code=204)
def delete_workspace(
    workspace_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    workspace_service.delete_workspace(db, workspace_id)