from typing import List
from fastapi import APIRouter, Depends
from uuid import UUID
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.provider_service import provider_service
from app.schemas.agentflow import (
    AgentFlowProviderCreate, AgentFlowProviderUpdate, AgentFlowProviderResponse,
)

router = APIRouter(prefix="/providers", tags=["agentflow-providers"])


@router.post("", response_model=AgentFlowProviderResponse, status_code=201)
def create_provider(
    payload: AgentFlowProviderCreate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return provider_service.create_provider(db, payload)


@router.get("", response_model=List[AgentFlowProviderResponse])
def list_providers(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return provider_service.list_providers(db)


@router.get("/{provider_id}", response_model=AgentFlowProviderResponse)
def get_provider(
    provider_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return provider_service.get_provider(db, provider_id)


@router.patch("/{provider_id}", response_model=AgentFlowProviderResponse)
def update_provider(
    provider_id: UUID,
    payload: AgentFlowProviderUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return provider_service.update_provider(db, provider_id, payload)


@router.delete("/{provider_id}", status_code=204)
def delete_provider(
    provider_id: UUID,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    provider_service.delete_provider(db, provider_id)