"""Bonkimals ticket service: HMAC signing and atomic nonce consumption."""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import os
import secrets
import threading
import time
from datetime import datetime, timedelta, timezone
from typing import Any

from sqlalchemy import update
from sqlalchemy.exc import DBAPIError, IntegrityError, OperationalError
from sqlalchemy.orm import Session

from app.models.bonkimals import BonkimalsTicketNonce
from app.schemas.bonkimals import (
    HC_GAME_ID,
    HC_NONCE_CLEANUP_HOURS,
    HC_PROTOCOL_VERSION,
    HC_TICKET_TTL_SECONDS,
)


class BonkimalsTicketError(ValueError):
    pass


_last_nonce_cleanup_at = 0.0
_nonce_db_lock = threading.RLock()


def reset_nonce_cleanup_state() -> None:
    global _last_nonce_cleanup_at
    _last_nonce_cleanup_at = 0.0


def _utcnow() -> datetime:
    return datetime.now(timezone.utc)


def _as_utc(value: datetime | None) -> datetime | None:
    if value is None:
        return None
    if value.tzinfo is None or value.tzinfo.utcoffset(value) is None:
        # SQLite/test drivers may return naive datetimes; treat as UTC.
        return value.replace(tzinfo=timezone.utc)
    return value.astimezone(timezone.utc)


def _ticket_secret(app_settings=None) -> str:
    if app_settings is not None:
        secret = getattr(app_settings, "bonkimals_ticket_secret", None) or getattr(
            app_settings, "faction_survival_ticket_secret", None
        )
        if secret:
            return str(secret)
    env = os.environ.get("BONKIMALS_TICKET_SECRET") or os.environ.get(
        "FACTION_SURVIVAL_TICKET_SECRET"
    )
    if env:
        return env
    return "dev_bonkimals_ticket_secret_change_me_32chars"


def _b64url(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def _b64url_decode(data: str) -> bytes:
    pad = "=" * (-len(data) % 4)
    return base64.urlsafe_b64decode(data + pad)


def cleanup_expired_nonces(db: Session, now: datetime | None = None) -> int:
    global _last_nonce_cleanup_at
    now = _as_utc(now) or _utcnow()
    # bounded cleanup: at most once per hour per process
    now_ts = now.timestamp()
    with _nonce_db_lock:
        if now_ts - _last_nonce_cleanup_at < 3600:
            return 0
        _last_nonce_cleanup_at = now_ts
        cutoff = now - timedelta(hours=HC_NONCE_CLEANUP_HOURS)
        try:
            q = db.query(BonkimalsTicketNonce).filter(BonkimalsTicketNonce.expires_at < cutoff)
            count = q.delete(synchronize_session=False)
            if count:
                db.flush()
            db.commit()
            return int(count or 0)
        except Exception:
            db.rollback()
            return 0


def _sign_payload(payload: dict[str, Any], app_settings=None) -> str:
    body = _b64url(json.dumps(payload, separators=(",", ":"), sort_keys=True).encode("utf-8"))
    secret = _ticket_secret(app_settings).encode("utf-8")
    sig = hmac.new(secret, body.encode("ascii"), hashlib.sha256).digest()
    return f"{body}.{_b64url(sig)}"


def issue_ticket(
    *,
    db: Session,
    subject_id: str,
    room_id: str,
    room_code: str,
    app_settings=None,
    now: datetime | None = None,
) -> tuple[str, int]:
    now = _as_utc(now) or _utcnow()
    try:
        cleanup_expired_nonces(db, now)
    except Exception:
        # best-effort cleanup only; never poison caller's transaction
        try:
            db.rollback()
        except Exception:
            pass
    expires_at = now + timedelta(seconds=HC_TICKET_TTL_SECONDS)
    nonce = secrets.token_urlsafe(24)
    payload = {
        "sub": subject_id,
        "playerId": subject_id,
        "roomId": room_id,
        "roomCode": room_code,
        "gameId": HC_GAME_ID,
        "v": HC_PROTOCOL_VERSION,
        "protocolVersion": HC_PROTOCOL_VERSION,
        "nonce": nonce,
        "ticketId": nonce,
        "exp": int(expires_at.timestamp() * 1000),
        "expiresAt": int(expires_at.timestamp() * 1000),
        "iat": int(now.timestamp() * 1000),
    }
    token = _sign_payload(payload, app_settings)

    record = BonkimalsTicketNonce(
        nonce=nonce,
        room_id=room_id,
        subject_id=subject_id,
        expires_at=expires_at,
        consumed_at=None,
        created_at=now,
    )
    db.add(record)
    with _nonce_db_lock:
        try:
            db.commit()
        except IntegrityError as exc:
            db.rollback()
            raise BonkimalsTicketError("Failed to issue ticket nonce") from exc
        except Exception as exc:
            db.rollback()
            raise BonkimalsTicketError("Failed to issue ticket nonce") from exc
    return token, int(expires_at.timestamp() * 1000)


def _decode_and_verify(token: str, app_settings=None) -> dict[str, Any]:
    try:
        body, sig_part = token.split(".", 1)
    except ValueError as exc:
        raise BonkimalsTicketError("INVALID_TICKET") from exc
    secret = _ticket_secret(app_settings).encode("utf-8")
    expected = hmac.new(secret, body.encode("ascii"), hashlib.sha256).digest()
    try:
        provided = _b64url_decode(sig_part)
    except Exception as exc:
        raise BonkimalsTicketError("INVALID_TICKET") from exc
    if not hmac.compare_digest(expected, provided):
        raise BonkimalsTicketError("INVALID_TICKET")
    try:
        payload = json.loads(_b64url_decode(body))
    except Exception as exc:
        raise BonkimalsTicketError("INVALID_TICKET") from exc
    if not isinstance(payload, dict):
        raise BonkimalsTicketError("INVALID_TICKET")
    return payload


def verify_and_consume_ticket(
    db: Session,
    token: str,
    expected_room: str,
    app_settings=None,
    now: datetime | None = None,
) -> dict[str, Any]:
    """Verify ticket for room_id or room_code and atomically consume nonce."""
    now = _as_utc(now) or _utcnow()
    payload = _decode_and_verify(token, app_settings)
    if payload.get("gameId") != HC_GAME_ID:
        raise BonkimalsTicketError("WRONG_GAME")
    ver = payload.get("v", payload.get("protocolVersion", 0))
    if int(ver) != HC_PROTOCOL_VERSION:
        raise BonkimalsTicketError("UNSUPPORTED_VERSION")
    expected_room_norm = str(expected_room or "").strip().upper()
    room_id = payload.get("roomId")
    room_code = str(payload.get("roomCode") or "").strip().upper()
    if expected_room not in {room_id} and expected_room_norm not in {room_code}:
        raise BonkimalsTicketError("WRONG_ROOM")
    sub = payload.get("sub") or payload.get("playerId")
    nonce = payload.get("nonce") or payload.get("ticketId")
    exp_ms = payload.get("exp", payload.get("expiresAt"))
    if not isinstance(sub, str) or not isinstance(nonce, str) or not isinstance(exp_ms, int):
        raise BonkimalsTicketError("INVALID_TICKET")
    exp_dt = _as_utc(datetime.fromtimestamp(exp_ms / 1000, tz=timezone.utc)) or now
    if exp_dt <= now:
        existing = (
            db.query(BonkimalsTicketNonce).filter(BonkimalsTicketNonce.nonce == nonce).one_or_none()
        )
        if existing is not None and _as_utc(existing.consumed_at) is not None:
            raise BonkimalsTicketError("TICKET_REPLAYED")
        raise BonkimalsTicketError("TICKET_EXPIRED")

    stmt = (
        update(BonkimalsTicketNonce)
        .where(
            BonkimalsTicketNonce.nonce == nonce,
            BonkimalsTicketNonce.room_id == str(room_id),
            BonkimalsTicketNonce.subject_id == str(sub),
            BonkimalsTicketNonce.consumed_at.is_(None),
            BonkimalsTicketNonce.expires_at > now,
        )
        .values(consumed_at=now)
    )

    def _classify_failed_consume() -> BonkimalsTicketError:
        db.rollback()
        db.expire_all()
        existing = (
            db.query(BonkimalsTicketNonce).filter(BonkimalsTicketNonce.nonce == nonce).one_or_none()
        )
        if existing is None:
            return BonkimalsTicketError("INVALID_TICKET")
        if _as_utc(existing.consumed_at) is not None:
            return BonkimalsTicketError("TICKET_REPLAYED")
        existing_exp = _as_utc(existing.expires_at)
        if existing_exp is not None and existing_exp <= now:
            return BonkimalsTicketError("TICKET_EXPIRED")
        if str(existing.room_id) != str(room_id) or str(existing.subject_id) != str(sub):
            return BonkimalsTicketError("INVALID_TICKET")
        return BonkimalsTicketError("TICKET_REPLAYED")

    transient_attempts = 4
    with _nonce_db_lock:
        for attempt in range(transient_attempts):
            try:
                result = db.execute(stmt)
                rowcount = int(getattr(result, "rowcount", 0) or 0)
                if rowcount != 1:
                    raise _classify_failed_consume()
                db.commit()
                break
            except BonkimalsTicketError:
                raise
            except (OperationalError, DBAPIError) as exc:
                db.rollback()
                # SQLite shared in-memory test connections can surface transient lock/busy
                # errors under concurrent consume/join; retry briefly without weakening
                # atomicity guarantees (UPDATE still requires consumed_at IS NULL).
                if attempt + 1 < transient_attempts:
                    time.sleep(0.005 * (attempt + 1))
                    continue
                raise BonkimalsTicketError("TICKET_VALIDATION_UNAVAILABLE") from exc
            except Exception as exc:
                db.rollback()
                raise BonkimalsTicketError("TICKET_VALIDATION_UNAVAILABLE") from exc
        else:  # pragma: no cover - defensive
            raise BonkimalsTicketError("TICKET_VALIDATION_UNAVAILABLE")
    payload["sub"] = str(sub)
    payload["nonce"] = str(nonce)
    return payload
