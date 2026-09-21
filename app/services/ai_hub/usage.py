from dataclasses import dataclass
from enum import Enum
from datetime import datetime
from typing import Protocol
from sqlalchemy.orm import Session

from app.models.ai_hub import UsageEvent


class UsageSource(str, Enum):
    OFFICIAL_API = "OFFICIAL_API"
    OFFICIAL_CLI = "OFFICIAL_CLI"
    OFFICIAL_DASHBOARD = "OFFICIAL_DASHBOARD"
    USER_INPUT = "USER_INPUT"
    ESTIMATE = "ESTIMATE"
    UNKNOWN = "UNKNOWN"


class UsageStatus(str, Enum):
    AVAILABLE = "AVAILABLE"
    UNKNOWN = "UNKNOWN"
    UNAVAILABLE = "UNAVAILABLE"


@dataclass(frozen=True)
class UsageSnapshot:
    source: UsageSource
    status: UsageStatus
    input_tokens: int | None = None
    output_tokens: int | None = None
    reset_at: datetime | None = None
    quota: float | None = None
    unit: str | None = None
    observed_at: datetime | None = None
    method_version: str | None = None


class ProviderUsageAdapter(Protocol):
    def get_usage(self, secret_ref: str, model: str | None = None) -> UsageSnapshot: ...


def normalize_usage(*, source: UsageSource, input_tokens: int | None = None, output_tokens: int | None = None, reset_at: datetime | None = None, quota: float | None = None, unit: str | None = None, observed_at: datetime | None = None, method_version: str | None = None) -> UsageSnapshot:
    if input_tokens is not None and input_tokens < 0:
        raise ValueError("input_tokens cannot be negative")
    if output_tokens is not None and output_tokens < 0:
        raise ValueError("output_tokens cannot be negative")
    if quota is not None and quota < 0:
        raise ValueError("quota cannot be negative")
    has_value = any(value is not None for value in (input_tokens, output_tokens, quota, reset_at))
    status = UsageStatus.AVAILABLE if has_value and source != UsageSource.UNKNOWN else UsageStatus.UNKNOWN
    return UsageSnapshot(source, status, input_tokens, output_tokens, reset_at, quota, unit, observed_at, method_version)


def usage_from_rate_limit() -> UsageSnapshot:
    """HTTP rate limiting is not quota evidence."""
    return UsageSnapshot(source=UsageSource.UNKNOWN, status=UsageStatus.UNKNOWN)


def record_usage(db: Session, *, workspace_id: int, provider_id: int | None, account_id: int | None, model: str, snapshot: UsageSnapshot, status: str, request_id: str | None = None) -> UsageEvent:
    event = UsageEvent(
        workspace_id=workspace_id,
        provider_id=provider_id,
        account_id=account_id,
        model=model,
        source=snapshot.source.value,
        input_tokens=snapshot.input_tokens,
        output_tokens=snapshot.output_tokens,
        estimated_cost=snapshot.quota,
        status=status,
        request_id=request_id,
    )
    db.add(event)
    db.flush()
    return event


def list_usage(db: Session, *, workspace_id: int, limit: int = 50, offset: int = 0) -> list[UsageEvent]:
    return (
        db.query(UsageEvent)
        .filter(UsageEvent.workspace_id == workspace_id)
        .order_by(UsageEvent.created_at.desc(), UsageEvent.id.desc())
        .offset(offset)
        .limit(limit)
        .all()
    )
