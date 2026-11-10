"""Password-reset OTP service.

Stores one pending OTP per user (keyed by email, case-insensitive).
Tokens are persisted in `password_reset_tokens` and expire after TTL_MINUTES.

Usage::

    from app.services.password_reset_otp import PasswordResetOtpService

    service = PasswordResetOtpService(db)
    otp = service.create_otp(email)          # generate + save
    ok  = service.verify_and_consume(email, otp)  # True → caller may change pwd
"""

from __future__ import annotations

import random
import string
from datetime import datetime, timedelta, timezone

from sqlalchemy.orm import Session

from app.models.password_reset_token import PasswordResetToken

TTL_MINUTES = 10


def _now_utc() -> datetime:
    return datetime.now(timezone.utc)


def _generate_otp(length: int = 6) -> str:
    return "".join(random.choices(string.digits, k=length))


class PasswordResetOtpService:
    def __init__(self, db: Session) -> None:
        self._db = db

    # ------------------------------------------------------------------
    def create_otp(self, email: str) -> str:
        """Invalidate any existing OTP for *email* and create a fresh one.

        Returns the plaintext OTP code (6 digits).  The caller is responsible
        for delivering this to the user (e.g. via email).
        """
        email = email.strip().lower()
        otp = _generate_otp()
        expires_at = _now_utc() + timedelta(minutes=TTL_MINUTES)

        # Delete any stale tokens for this email first (one token per user).
        self._db.query(PasswordResetToken).filter(
            PasswordResetToken.email == email
        ).delete(synchronize_session=False)

        token = PasswordResetToken(email=email, otp=otp, expires_at=expires_at, used=False)
        self._db.add(token)
        self._db.commit()
        return otp

    # ------------------------------------------------------------------
    def verify_and_consume(self, email: str, otp: str) -> bool:
        """Return True if *otp* is correct, unexpired, and unused for *email*.

        On success the token is marked used so it cannot be replayed.
        On failure (wrong code, expired, already used) returns False.
        """
        email = email.strip().lower()
        otp = otp.strip()

        token: PasswordResetToken | None = (
            self._db.query(PasswordResetToken)
            .filter(
                PasswordResetToken.email == email,
                PasswordResetToken.used.is_(False),
            )
            .order_by(PasswordResetToken.expires_at.desc())
            .first()
        )

        if token is None:
            return False
        if token.expires_at.replace(tzinfo=timezone.utc) < _now_utc():
            return False
        if token.otp != otp:
            return False

        token.used = True
        self._db.commit()
        return True

    # ------------------------------------------------------------------
    def purge_expired(self) -> int:
        """Delete all expired tokens; returns the number of rows removed."""
        deleted = (
            self._db.query(PasswordResetToken)
            .filter(PasswordResetToken.expires_at < _now_utc())
            .delete(synchronize_session=False)
        )
        self._db.commit()
        return deleted
