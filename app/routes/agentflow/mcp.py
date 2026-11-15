from typing import List
from fastapi import APIRouter, Depends
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.mcp_service import mcp_service
from app.schemas.agentflow import (
    AgentFlowMCPServerCreate, AgentFlowMCPServerUpdate, AgentFlowMCPServerResponse,
)

router = APIRouter(prefix="/mcp", tags=["agentflow-mcp"])


@router.post("", response_model=AgentFlowMCPServerResponse, status_code=201)
def create_mcp_server(
    payload: AgentFlowMCPServerCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return mcp_service.create_mcp_server(db, payload)


@router.get("", response_model=List[AgentFlowMCPServerResponse])
def list_mcp_servers(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return mcp_service.list_mcp_servers(db)


@router.get("/{server_id}", response_model=AgentFlowMCPServerResponse)
def get_mcp_server(
    server_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return mcp_service.get_mcp_server(db, server_id)


@router.patch("/{server_id}", response_model=AgentFlowMCPServerResponse)
def update_mcp_server(
    server_id: UUID,
    payload: AgentFlowMCPServerUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return mcp_service.update_mcp_server(db, server_id, payload)


@router.delete("/{server_id}", status_code=204)
def delete_mcp_server(
    server_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    mcp_service.delete_mcp_server(db, server_id)