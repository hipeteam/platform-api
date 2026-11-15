from fastapi import APIRouter, Depends
from sqlalchemy.orm import Session

from app.database.session import get_db
from app.services.ai_hub.security import require_ai_hub_admin
from app.services.agentflow.settings_service import settings_service
from app.schemas.agentflow import AgentFlowSettings, AgentFlowSettingsUpdate

router = APIRouter(prefix="/settings", tags=["agentflow-settings"])


@router.get("", response_model=AgentFlowSettings)
def get_settings(
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return settings_service.get_settings(db)


@router.patch("", response_model=AgentFlowSettings)
def update_settings(
    payload: AgentFlowSettingsUpdate,
    db: Session = Depends(get_db),
    _=Depends(require_ai_hub_admin),
):
    return settings_service.update_settings(db, payload)