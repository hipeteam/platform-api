from typing import List
from fastapi import APIRouter, Depends
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.skill_service import skill_service
from app.schemas.agentflow import (
    AgentFlowSkillCreate, AgentFlowSkillUpdate, AgentFlowSkillResponse,
)

router = APIRouter(prefix="/skills", tags=["agentflow-skills"])


@router.post("", response_model=AgentFlowSkillResponse, status_code=201)
def create_skill(
    payload: AgentFlowSkillCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return skill_service.create_skill(db, payload)


@router.get("", response_model=List[AgentFlowSkillResponse])
def list_skills(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return skill_service.list_skills(db)


@router.get("/{skill_id}", response_model=AgentFlowSkillResponse)
def get_skill(
    skill_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return skill_service.get_skill(db, skill_id)


@router.patch("/{skill_id}", response_model=AgentFlowSkillResponse)
def update_skill(
    skill_id: UUID,
    payload: AgentFlowSkillUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return skill_service.update_skill(db, skill_id, payload)


@router.delete("/{skill_id}", status_code=204)
def delete_skill(
    skill_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    skill_service.delete_skill(db, skill_id)