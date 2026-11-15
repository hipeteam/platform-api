from typing import List
from fastapi import APIRouter, Depends, HTTPException, status
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.agent_service import agent_service
from app.schemas.agentflow import (
    AgentFlowAgentCreate, AgentFlowAgentUpdate, AgentFlowAgentResponse,
)

router = APIRouter(prefix="/agents", tags=["agentflow-agents"])


@router.post("", response_model=AgentFlowAgentResponse, status_code=201)
def create_agent(
    payload: AgentFlowAgentCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return agent_service.create_agent(db, payload)


@router.get("", response_model=List[AgentFlowAgentResponse])
def list_agents(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return agent_service.list_agents(db)


@router.get("/{agent_id}", response_model=AgentFlowAgentResponse)
def get_agent(
    agent_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return agent_service.get_agent(db, agent_id)


@router.patch("/{agent_id}", response_model=AgentFlowAgentResponse)
def update_agent(
    agent_id: UUID,
    payload: AgentFlowAgentUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return agent_service.update_agent(db, agent_id, payload)


@router.delete("/{agent_id}", status_code=204)
def delete_agent(
    agent_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    agent_service.delete_agent(db, agent_id)