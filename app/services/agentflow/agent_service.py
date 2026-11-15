from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException, status

from app.models.agentflow import AgentFlowAgent
from app.schemas.agentflow import (
    AgentFlowAgentCreate, AgentFlowAgentUpdate, AgentFlowAgentResponse,
)


class AgentService:
    def create_agent(self, db: Session, payload: AgentFlowAgentCreate) -> AgentFlowAgent:
        agent = AgentFlowAgent(
            name=payload.name,
            description=payload.description,
            role=payload.role,
            engine=payload.engine,
            provider_id=payload.provider_id,
            model=payload.model,
            system_instructions=payload.system_instructions,
            capabilities_json=payload.capabilities,
            permissions_json=payload.permissions,
            workspace_permissions_json=payload.workspace_permissions,
            timeout_seconds=payload.timeout_seconds,
            retry_policy_json=payload.retry_policy,
            enabled=payload.enabled,
        )
        db.add(agent)
        db.commit()
        db.refresh(agent)
        return agent

    def get_agent(self, db: Session, agent_id: UUID) -> AgentFlowAgent:
        agent = db.query(AgentFlowAgent).filter(AgentFlowAgent.id == agent_id).first()
        if not agent:
            raise HTTPException(status_code=404, detail="Agent not found")
        return agent

    def list_agents(self, db: Session) -> List[AgentFlowAgent]:
        return db.query(AgentFlowAgent).all()

    def update_agent(
        self, db: Session, agent_id: UUID, payload: AgentFlowAgentUpdate
    ) -> AgentFlowAgent:
        agent = self.get_agent(db, agent_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            if field == "capabilities":
                agent.capabilities_json = value
            elif field == "permissions":
                agent.permissions_json = value
            elif field == "workspace_permissions":
                agent.workspace_permissions_json = value
            elif field == "retry_policy":
                agent.retry_policy_json = value
            else:
                setattr(agent, field, value)
        db.commit()
        db.refresh(agent)
        return agent

    def delete_agent(self, db: Session, agent_id: UUID) -> None:
        agent = self.get_agent(db, agent_id)
        db.delete(agent)
        db.commit()


agent_service = AgentService()