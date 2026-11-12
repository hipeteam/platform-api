"""PostgreSQL-backed shared counter store for distributed rate limiting and failed-login tracking.

Single authoritative durable store (D2/D3). Preserves D4 semantics.
No silent local fallback. Failures raise so callers can fail closed (503).
"""

from __future__ import annotations

import logging
import math
import random
import time
from datetime import datetime, timezone
from typing import Callable

from sqlalchemy import delete, func, select, text
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.orm import Session

from app.models.distributed_counter import FailedLoginCounter, RateLimitEvent

logger = logging.getLogger(__name__)

# Scopes
HTTP_RATE_LIMIT_SCOPE = "http_rate_limit"
FAILED_LOGIN_SCOPE = "failed_login"


class CounterStoreUnavailableError(Exception):
    """Raised when the authoritative counter store cannot be used."""


def _now_utc() -> datetime:
    return datetime.now(timezone.utc)


def _expires_at(now_sec: float, window_sec: float) -> datetime:
    return datetime.fromtimestamp(now_sec + math.ceil(window_sec) + 1, tz=timezone.utc)


def _advisory_lock_key(scope: str, counter_key: str) -> int:
    # Stable 64-bit hash for pg_advisory_xact_lock; Python hash() is randomized.
    import hashlib

    digest = hashlib.sha256(f"{scope}\0{counter_key}".encode("utf-8")).digest()
    # signed 64-bit
    return int.from_bytes(digest[:8], "big", signed=True)


def _lock_scope(db: Session, scope: str, counter_key: str) -> None:
    """Acquire transaction-scoped lock for counter key when supported."""
    bind = db.get_bind()
    dialect = bind.dialect.name if bind is not None else ""
    if dialect == "postgresql":
        lock_id = _advisory_lock_key(scope, counter_key)
        db.execute(text("SELECT pg_advisory_xact_lock(:lock_id)"), {"lock_id": lock_id})
    # SQLite: serializable enough for tests via savepoint/transaction ordering.


def rate_limit_check_and_increment(
    db: Session,
    *,
    scope: str = HTTP_RATE_LIMIT_SCOPE,
    counter_key: str,
    window_seconds: int,
    max_requests: int,
    now_sec: float | None = None,
) -> tuple[bool, int]:
    """Sliding-window rate limit check. Returns (allowed, retry_after_seconds).

    Preserves RATE_LIMIT_SCRIPT semantics:
    - prune entries with event_ts <= window_start
    - if count >= limit: deny, retry_after from oldest in window
    - else insert event and allow
    Atomic within a single DB transaction.
    """
    now = time.time() if now_sec is None else now_sec
    window_start = now - float(window_seconds)
    try:
        with db.begin_nested() if db.in_transaction() else db.begin():
            _lock_scope(db, scope, counter_key)

            # Opportunistic cleanup of expired events to limit growth (Render Free/Supabase Free).
            # Use operation time (not wall clock) so deterministic/testable with now_sec.
            now_dt = datetime.fromtimestamp(now, tz=timezone.utc)
            db.execute(
                delete(RateLimitEvent).where(
                    RateLimitEvent.scope == scope,
                    RateLimitEvent.counter_key == counter_key,
                    RateLimitEvent.expires_at <= now_dt,
                )
            )

            # Prune expired entries for this key (matches ZREMRANGEBYSCORE -inf window_start)
            db.execute(
                delete(RateLimitEvent).where(
                    RateLimitEvent.scope == scope,
                    RateLimitEvent.counter_key == counter_key,
                    RateLimitEvent.event_ts <= window_start,
                )
            )

            count = db.execute(
                select(func.count()).select_from(RateLimitEvent).where(
                    RateLimitEvent.scope == scope,
                    RateLimitEvent.counter_key == counter_key,
                    RateLimitEvent.event_ts > window_start,
                )
            ).scalar_one()

            if int(count) >= int(max_requests):
                oldest = db.execute(
                    select(func.min(RateLimitEvent.event_ts)).where(
                        RateLimitEvent.scope == scope,
                        RateLimitEvent.counter_key == counter_key,
                        RateLimitEvent.event_ts > window_start,
                    )
                ).scalar_one()
                retry_after_sec = 0
                if oldest is not None:
                    retry_after_sec = int(math.ceil(float(oldest) + float(window_seconds) - now))
                return False, max(0, retry_after_sec)

            member = f"{now}-{random.randint(0, 1_000_000_000)}"
            db.add(
                RateLimitEvent(
                    scope=scope,
                    counter_key=counter_key,
                    event_ts=float(now),
                    member=member,
                    expires_at=_expires_at(now, float(window_seconds)),
                )
            )
            db.flush()
        return True, 0
    except SQLAlchemyError as exc:
        logger.warning("Rate limit counter store unavailable: %s", str(exc)[:200])
        raise CounterStoreUnavailableError("Rate limit counter store unavailable") from exc


def failed_login_check_and_increment(
    db: Session,
    *,
    scope: str = FAILED_LOGIN_SCOPE,
    counter_key: str,
    window_seconds: int,
    max_failures: int,
    now_sec: float | None = None,
) -> tuple[int, bool]:
    """Failed-login check+increment (FAILED_LOGIN_SCRIPT semantics).

    Returns (failures, allowed). Increments failures on every call.
    Window anchored to first failure; reset when window expires.
    """
    now = time.time() if now_sec is None else now_sec
    window_sec = float(window_seconds)
    try:
        with db.begin_nested() if db.in_transaction() else db.begin():
            _lock_scope(db, scope, counter_key)
            row = (
                db.execute(
                    select(FailedLoginCounter)
                    .where(
                        FailedLoginCounter.scope == scope,
                        FailedLoginCounter.counter_key == counter_key,
                    )
                    .with_for_update()
                )
                .scalars()
                .one_or_none()
            )

            if row is None:
                stored_window_start = float(now)
                failures = 0
                row = FailedLoginCounter(
                    scope=scope,
                    counter_key=counter_key,
                    window_start=stored_window_start,
                    failures=0,
                    expires_at=_expires_at(now, window_sec),
                )
                db.add(row)
            else:
                stored_window_start = float(row.window_start)
                failures = int(row.failures or 0)
                if now - stored_window_start >= window_sec:
                    stored_window_start = float(now)
                    failures = 0

            failures += 1
            row.window_start = stored_window_start
            row.failures = failures
            row.expires_at = _expires_at(now, window_sec)
            db.flush()

        allowed = failures < int(max_failures)
        return failures, allowed
    except SQLAlchemyError as exc:
        logger.warning("Failed-login counter store unavailable: %s", str(exc)[:200])
        raise CounterStoreUnavailableError("Failed-login counter store unavailable") from exc


def failed_login_reset(
    db: Session,
    *,
    scope: str = FAILED_LOGIN_SCOPE,
    counter_key: str,
) -> None:
    """Reset failed-login counter (FAILED_LOGIN_RESET_SCRIPT semantics)."""
    try:
        with db.begin_nested() if db.in_transaction() else db.begin():
            _lock_scope(db, scope, counter_key)
            db.execute(
                delete(FailedLoginCounter).where(
                    FailedLoginCounter.scope == scope,
                    FailedLoginCounter.counter_key == counter_key,
                )
            )
    except SQLAlchemyError as exc:
        logger.warning("Failed-login counter reset unavailable: %s", str(exc)[:200])
        raise CounterStoreUnavailableError("Failed-login counter store unavailable") from exc


def with_counter_session(session_factory: Callable[[], Session], operation):
    """Run a counter operation in a dedicated DB session and commit."""
    db = session_factory()
    try:
        result = operation(db)
        db.commit()
        return result
    except Exception:
        db.rollback()
        raise
    finally:
        db.close()
