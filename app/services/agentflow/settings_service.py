from typing import Optional
from sqlalchemy.orm import Session

from app.models.agentflow import AgentFlowSetting
from app.schemas.agentflow import AgentFlowSettings, AgentFlowSettingsUpdate


SETTINGS_KEY = "global"

DEFAULT_SETTINGS = AgentFlowSettings(
    runtime_pairing_enabled=True,
    execution_timeout_default=300,
    output_limit_mb_default=10,
    max_steps_per_workflow=50,
    max_retries_default=3,
    artifact_retention_days=30,
)


class SettingsService:
    """Persists AgentFlow settings in the ``agentflow_settings`` table."""

    def _load(self, db: Session) -> AgentFlowSettings:
        row = (
            db.query(AgentFlowSetting)
            .filter(AgentFlowSetting.key == SETTINGS_KEY)
            .first()
        )
        if not row or not isinstance(row.value_json, dict):
            return DEFAULT_SETTINGS
        merged = DEFAULT_SETTINGS.model_dump()
        stored = {
            key: value
            for key, value in row.value_json.items()
            if key in merged
        }
        return AgentFlowSettings(**{**merged, **stored})

    def get_settings(self, db: Session) -> AgentFlowSettings:
        return self._load(db)

    def update_settings(
        self, db: Session, payload: AgentFlowSettingsUpdate
    ) -> AgentFlowSettings:
        current = self._load(db)
        updated = current.model_copy(update=payload.model_dump(exclude_unset=True))

        row = (
            db.query(AgentFlowSetting)
            .filter(AgentFlowSetting.key == SETTINGS_KEY)
            .first()
        )
        if row is None:
            row = AgentFlowSetting(key=SETTINGS_KEY, value_json=updated.model_dump())
            db.add(row)
        else:
            row.value_json = updated.model_dump()
        db.commit()
        db.refresh(row)
        return updated

    def get_runtime_pairing_enabled(self, db: Session) -> bool:
        return self._load(db).runtime_pairing_enabled


settings_service = SettingsService()
