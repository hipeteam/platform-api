"""Server-stored, single-use tickets for authenticated Faction Survival WebSocket joins.

Tickets are random opaque values persisted in the database, so no signing secret
is required and the flow works across multiple workers.
"""

from __future__ import annotations

import secrets
import time
from datetime import datetime, timezone
from typing import Any, Callable

from sqlalchemy import update
from sqlalchemy.exc import SQLAlchemyError

from app.database.session import SessionLocal
from app.models.faction_survival_ticket import FactionSurvivalTicketNonce

GAME_ID = "faction-survival"
PROTOCOL_VERSION = 1
# Single-use connect ticket lifetime; aligned with other games' short-lived receipts.
TICKET_TTL_MS = 5 * 60 * 1000
_MAX_TICKET_LENGTH = 128


def _utc(ms: int) -> datetime:
    return datetime.fromtimestamp(ms / 1000, tz=timezone.utc)


def _as_ms(value: datetime) -> int:
    if value.tzinfo is None:
        value = value.replace(tzinfo=timezone.utc)
    return int(value.timestamp() * 1000)


def issue_ticket(
    db,
    player_id: str,
    room_id: str,
    preferred_role: str | None,
    now_ms: int | None = None,
) -> tuple[str, int]:
    """Persist a new ticket and return ``(ticket, expires_at_ms)``."""
    now = now_ms if now_ms is not None else int(time.time() * 1000)
    expires_at = now + TICKET_TTL_MS
    ticket = secrets.token_urlsafe(32)
    db.query(FactionSurvivalTicketNonce).filter(
        FactionSurvivalTicketNonce.expires_at < _utc(now)
    ).delete(synchronize_session=False)
    db.add(FactionSurvivalTicketNonce(
        nonce=ticket,
        expires_at=_utc(expires_at),
        player_id=player_id,
        room_id=room_id,
        preferred_role=preferred_role,
    ))
    db.commit()
    return ticket, expires_at


class FactionSurvivalTicketValidator:
    def __init__(
        self,
        clock_ms: Callable[[], int] | None = None,
        session_factory: Callable | None = None,
    ) -> None:
        self._clock_ms = clock_ms or (lambda: int(time.time() * 1000))
        self._session_factory = session_factory or SessionLocal

    def validate(
        self,
        token: str,
        expected_room_id: str,
    ) -> tuple[dict[str, Any] | None, str | None]:
        if not token or len(token) > _MAX_TICKET_LENGTH or not token.isascii():
            return None, "TICKET_INVALID"

        now = self._clock_ms()
        now_dt = _utc(now)
        try:
            with self._session_factory() as db:
                row = db.get(FactionSurvivalTicketNonce, token)
                if row is None or not row.player_id:
                    return None, "TICKET_INVALID"
                if row.consumed_at is not None:
                    return None, "TICKET_ALREADY_USED"
                expires_ms = _as_ms(row.expires_at)
                if expires_ms < now:
                    return None, "TICKET_EXPIRED"
                if row.room_id != expected_room_id:
                    return None, "TICKET_INVALID"
                # Atomic single-use consume (safe across workers).
                result = db.execute(
                    update(FactionSurvivalTicketNonce)
                    .where(
                        FactionSurvivalTicketNonce.nonce == token,
                        FactionSurvivalTicketNonce.consumed_at.is_(None),
                    )
                    .values(consumed_at=now_dt)
                )
                db.commit()
                if result.rowcount != 1:
                    return None, "TICKET_ALREADY_USED"
                payload: dict[str, Any] = {
                    "playerId": row.player_id,
                    "roomId": row.room_id,
                    "expiresAt": expires_ms,
                    "nonce": token,
                    "gameId": GAME_ID,
                    "protocolVersion": PROTOCOL_VERSION,
                }
                if row.preferred_role is not None:
                    payload["preferredRole"] = row.preferred_role
                return payload, None
        except SQLAlchemyError:
            return None, "TICKET_VALIDATION_UNAVAILABLE"