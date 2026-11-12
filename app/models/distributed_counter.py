"""Shared distributed counter storage for rate limiting and failed-login tracking.

PostgreSQL-backed durable counters (D2/D3/D4). Used as single authoritative
store replacing Valkey for counter paths.
"""

from sqlalchemy import Column, DateTime, Float, Index, Integer, String, UniqueConstraint
from sqlalchemy.sql import func

from app.database.base import Base


class RateLimitEvent(Base):
    """Per-event record for sliding-window rate limiting.

    Each allowed request inserts one row. Expired rows (event_ts outside window)
    are pruned transactionally during checks. Preserves D4 sliding-window semantics.
    """

    __tablename__ = "rate_limit_events"
    __table_args__ = (
        Index("ix_rate_limit_events_scope_key_ts", "scope", "counter_key", "event_ts"),
        Index("ix_rate_limit_events_expires_at", "expires_at"),
    )

    id = Column(Integer, primary_key=True, autoincrement=True)
    scope = Column(String(64), nullable=False, default="http_rate_limit")
    counter_key = Column(String(512), nullable=False)
    event_ts = Column(Float, nullable=False)  # epoch seconds (matches Valkey script)
    member = Column(String(128), nullable=False)  # uniqueness token
    expires_at = Column(DateTime(timezone=True), nullable=False)


class FailedLoginCounter(Base):
    """Rolling-window failed-login counter anchored to first failure.

    One row per (scope, counter_key). Preserves D4 semantics:
    window anchored to first failure, reset on expiry, increment on each
    script-equivalent call, reset on success via delete.
    """

    __tablename__ = "failed_login_counters"
    __table_args__ = (
        UniqueConstraint("scope", "counter_key", name="uq_failed_login_counters_scope_key"),
        Index("ix_failed_login_counters_expires_at", "expires_at"),
    )

    id = Column(Integer, primary_key=True, autoincrement=True)
    scope = Column(String(64), nullable=False, default="failed_login")
    counter_key = Column(String(512), nullable=False)
    window_start = Column(Float, nullable=False)  # epoch seconds
    failures = Column(Integer, nullable=False, default=0)
    expires_at = Column(DateTime(timezone=True), nullable=False)
    updated_at = Column(DateTime(timezone=True), nullable=False, server_default=func.now(), onupdate=func.now())
