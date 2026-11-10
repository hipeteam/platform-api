"""HMAC ticket validation for authenticated Faction Survival WebSocket joins."""

from __future__ import annotations

import base64
import binascii
import hashlib
import hmac
import json
import time
from datetime import datetime, timezone
from typing import Any, Callable

from sqlalchemy.exc import IntegrityError, SQLAlchemyError

from app.database.session import SessionLocal
from app.models.faction_survival_ticket import FactionSurvivalTicketNonce


class FactionSurvivalTicketValidator:
    def __init__(
        self,
        secret: str,
        clock_ms: Callable[[], int] | None = None,
        session_factory: Callable | None = None,
    ) -> None:
        if not secret:
            raise ValueError("Faction Survival ticket secret is required")
        self._secret = secret.encode("utf-8")
        self._clock_ms = clock_ms or (lambda: int(time.time() * 1000))
        self._session_factory = session_factory or SessionLocal

    def validate(
        self,
        token: str,
        expected_room_id: str,
    ) -> tuple[dict[str, Any] | None, str | None]:
        parts = token.split(".")
        if len(parts) != 2 or not all(parts):
            return None, "TICKET_INVALID"

        encoded_payload, encoded_signature = parts
        try:
            encoded_payload_bytes = encoded_payload.encode("ascii")
            encoded_signature_bytes = encoded_signature.encode("ascii")
        except UnicodeEncodeError:
            return None, "TICKET_INVALID"
        expected_signature = base64.urlsafe_b64encode(
            hmac.new(self._secret, encoded_payload_bytes, hashlib.sha256).digest()
        ).rstrip(b"=")
        if not hmac.compare_digest(encoded_signature_bytes, expected_signature):
            return None, "TICKET_INVALID"

        try:
            payload_bytes = base64.b64decode(
                encoded_payload + "=" * (-len(encoded_payload) % 4),
                altchars=b"-_",
                validate=True,
            )
            payload = json.loads(payload_bytes)
        except (UnicodeEncodeError, UnicodeDecodeError, binascii.Error, json.JSONDecodeError):
            return None, "TICKET_INVALID"

        if not isinstance(payload, dict):
            return None, "TICKET_INVALID"
        player_id = payload.get("playerId")
        nonce = payload.get("nonce")
        expires_at = payload.get("expiresAt")
        if (
            not isinstance(player_id, str)
            or not player_id
            or not isinstance(nonce, str)
            or not nonce
            or len(nonce) > 128
            or not isinstance(expires_at, int)
            or isinstance(expires_at, bool)
            or payload.get("gameId") != "faction-survival"
            or payload.get("protocolVersion") != 1
        ):
            return None, "TICKET_INVALID"
        if expires_at < self._clock_ms():
            return None, "TICKET_EXPIRED"
        if payload.get("roomId") != expected_room_id:
            return None, "TICKET_INVALID"

        now = self._clock_ms()
        now_datetime = datetime.fromtimestamp(now / 1000, tz=timezone.utc)
        expires_datetime = datetime.fromtimestamp(expires_at / 1000, tz=timezone.utc)
        try:
            with self._session_factory() as db:
                db.query(FactionSurvivalTicketNonce).filter(
                    FactionSurvivalTicketNonce.expires_at < now_datetime
                ).delete(synchronize_session=False)
                db.add(FactionSurvivalTicketNonce(
                    nonce=nonce,
                    expires_at=expires_datetime,
                ))
                db.commit()
        except IntegrityError:
            return None, "TICKET_ALREADY_USED"
        except SQLAlchemyError:
            return None, "TICKET_VALIDATION_UNAVAILABLE"
        return payload, None
