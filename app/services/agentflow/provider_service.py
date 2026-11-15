from typing import List, Optional
from uuid import UUID
from sqlalchemy.orm import Session
from fastapi import HTTPException

from app.models.agentflow import AgentFlowProvider
from app.schemas.agentflow import (
    AgentFlowProviderCreate, AgentFlowProviderUpdate, AgentFlowProviderResponse,
)


class ProviderService:
    def create_provider(self, db: Session, payload: AgentFlowProviderCreate) -> AgentFlowProvider:
        provider = AgentFlowProvider(
            name=payload.name,
            type=payload.type,
            config_schema_json=payload.config_schema,
            enabled=payload.enabled,
        )
        db.add(provider)
        db.commit()
        db.refresh(provider)
        return provider

    def get_provider(self, db: Session, provider_id: UUID) -> AgentFlowProvider:
        provider = db.query(AgentFlowProvider).filter(AgentFlowProvider.id == provider_id).first()
        if not provider:
            raise HTTPException(status_code=404, detail="Provider not found")
        return provider

    def list_providers(self, db: Session) -> List[AgentFlowProvider]:
        return db.query(AgentFlowProvider).all()

    def update_provider(
        self, db: Session, provider_id: UUID, payload: AgentFlowProviderUpdate
    ) -> AgentFlowProvider:
        provider = self.get_provider(db, provider_id)
        for field, value in payload.model_dump(exclude_unset=True).items():
            if field == "config_schema":
                provider.config_schema_json = value
            else:
                setattr(provider, field, value)
        db.commit()
        db.refresh(provider)
        return provider

    def delete_provider(self, db: Session, provider_id: UUID) -> None:
        provider = self.get_provider(db, provider_id)
        db.delete(provider)
        db.commit()


provider_service = ProviderService()