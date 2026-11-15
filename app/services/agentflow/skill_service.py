from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowSkill
from app.schemas.agentflow import (
    AgentFlowSkillCreate, AgentFlowSkillUpdate, AgentFlowSkillResponse,
)


class SkillService:
    def create_skill(self, db: Session, payload: AgentFlowSkillCreate) -> AgentFlowSkill:
        skill = AgentFlowSkill(
            name=payload.name,
            description=payload.description,
            version=payload.version,
            config_json=payload.config,
            permissions_json=payload.permissions,
            enabled=payload.enabled,
            source_path=payload.source_path,
        )
        db.add(skill)
        db.commit()
        db.refresh(skill)
        return skill

    def get_skill(self, db: Session, skill_id: UUID) -> AgentFlowSkill:
        skill = db.query(AgentFlowSkill).filter(AgentFlowSkill.id == skill_id).first()
        if not skill:
            raise HTTPException(status_code=404, detail="Skill not found")
        return skill

    def list_skills(self, db: Session) -> List[AgentFlowSkill]:
        return db.query(AgentFlowSkill).all()

    def update_skill(
        self, db: Session, skill_id: UUID, payload: AgentFlowSkillUpdate
    ) -> AgentFlowSkill:
        skill = self.get_skill(db, skill_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            if field == "config":
                skill.config_json = value
            elif field == "permissions":
                skill.permissions_json = value
            else:
                setattr(skill, field, value)
        db.commit()
        db.refresh(skill)
        return skill

    def delete_skill(self, db: Session, skill_id: UUID) -> None:
        skill = self.get_skill(db, skill_id)
        db.delete(skill)
        db.commit()


skill_service = SkillService()