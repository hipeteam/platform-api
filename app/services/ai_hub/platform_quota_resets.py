from sqlalchemy.orm import Session

from app.models.ai_hub import PlatformQuotaReset
from app.schemas.ai_hub import PlatformQuotaResetRequest


def list_platform_quota_resets(db: Session) -> list[PlatformQuotaReset]:
    return db.query(PlatformQuotaReset).order_by(PlatformQuotaReset.platform_name.asc()).all()


def save_platform_quota_reset(db: Session, platform_key: str, payload: PlatformQuotaResetRequest) -> PlatformQuotaReset:
    row = db.query(PlatformQuotaReset).filter(PlatformQuotaReset.platform_key == platform_key).one_or_none()
    if row is None:
        row = PlatformQuotaReset(platform_key=platform_key, platform_name=payload.platform_name)
        db.add(row)
    for field, value in payload.model_dump().items():
        setattr(row, field, value)
    row.source = "MANUAL"
    db.commit()
    db.refresh(row)
    return row
