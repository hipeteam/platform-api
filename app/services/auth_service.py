"""Unified authentication service for all DevNexus login channels.

Provides a single login/logout entry point used by both player (Anima Arena)
and admin (AI Hub) clients. Supports backward-compatible password verification
during the hash-format migration window (pbkdf2 -> pbkdf2_sha256).
"""

from __future__ import annotations

import hashlib
import hmac
from datetime import datetime, timezone
from typing import Optional

from fastapi import HTTPException, Request, Response, status
from sqlalchemy.exc import SQLAlchemyError
from sqlalchemy.orm import Session

from app.models.user import User, RoleCode
from app.observability import record_exception
from app.services.ai_hub.security import (
    AdminSessionVerifier,
    AuthenticatedIdentity,
    delete_session_cookies,
    get_identity_verifier,
    get_session_token,
    set_session_cookie,
)
from app.services.system_user_passwords import (
    hash_password as sys_hash_password,
    verify_password as sys_verify_password,
)

# Backward-compatible local hash format used by anima_accounts.py:
#   pbkdf2$<salt_hex>.<digest_hex>  (120_000 iterations)
_LOCAL_HASH_PREFIX = "pbkdf2$"
_LOCAL_HASH_ITERATIONS = 120_000


class AuthResult:
    __slots__ = ("token", "access_token", "expires_in", "user", "role", "must_change_password")

    def __init__(self, token: str, expires_in: int, user: User, role: str, must_change_password: bool = False):
        self.token = token
        self.access_token = token
        self.expires_in = expires_in
        self.user = user
        self.role = role
        self.must_change_password = must_change_password


def _verify_local_hash(password: str, stored: str) -> bool:
    """Verify a password against the legacy anima_accounts hash format."""
    try:
        scheme, salt_hex, digest_hex = stored.split("$", 2)
    except ValueError:
        return False
    if scheme != "pbkdf2":
        return False
    try:
        salt = bytes.fromhex(salt_hex)
        expected = bytes.fromhex(digest_hex)
    except (ValueError, TypeError):
        return False
    actual = hashlib.pbkdf2_hmac("sha256", password.encode("utf-8"), salt, _LOCAL_HASH_ITERATIONS)
    return hmac.compare_digest(actual.hex(), expected.hex())


def _verify_password(password: str, stored: str) -> bool:
    """Verify password against either hash format (migration window)."""
    if stored.startswith("pbkdf2_sha256$"):
        return sys_verify_password(password, stored)
    if stored.startswith(_LOCAL_HASH_PREFIX):
        return _verify_local_hash(password, stored)
    return False


def _hash_password(password: str) -> str:
    """Hash a password using the unified system format."""
    return sys_hash_password(password)


def find_user_by_identifier(db: Session, identifier: str) -> Optional[User]:
    """Lookup a user by username or email (case-insensitive)."""
    norm = identifier.strip().lower()
    return (
        db.query(User).filter(User.username == norm).first()
        or db.query(User).filter(User.email == norm).first()
    )


async def login_user(
    *,
    identifier: str,
    password: str,
    request: Request,
    response: Response,
    db: Session,
) -> AuthResult:
    """Unified login for both player and admin channels.

    Looks up user by username or email, verifies the password against either
    hash format, issues a single session via AdminSessionVerifier, and sets
    the unified devnexus_session cookie.
    """
    verifier = getattr(request.app.state, "auth_session_verifier", None)
    if not isinstance(verifier, AdminSessionVerifier):
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Authentication service is unavailable",
        )

    client_key = request.client.host if request.client else "unknown"

    # Rate-limit check before any DB lookup (fail-closed).
    await verifier.check_login_allowed(client_key)

    try:
        user = find_user_by_identifier(db, identifier)
        if user is None or not user.is_active:
            await verifier.record_failed_login(client_key)
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Mật khẩu không đúng.",
            )

        if not _verify_password(password, user.password_hash):
            await verifier.record_failed_login(client_key)
            raise HTTPException(
                status_code=status.HTTP_401_UNAUTHORIZED,
                detail="Mật khẩu không đúng.",
            )

        # Successful login: reset failure counter and migrate hash if needed.
        if not user.password_hash.startswith("pbkdf2_sha256$"):
            user.password_hash = _hash_password(password)
            user.updated_at = datetime.now(timezone.utc)
            db.add(user)

        user.last_login_at = datetime.now(timezone.utc)
        db.commit()
        db.refresh(user)

        await verifier.reset_failed_login(client_key)

        role = user.role or "member"
        scopes = ("ai_hub:admin",) if role in RoleCode.admin_roles() else ()
        identity = AuthenticatedIdentity(
            issuer="db://system-users",
            subject=str(user.id),
            email=user.email,
            display_name=user.display_name or user.username,
            roles=(role,),
            scopes=scopes,
        )

        token, expires_in = await verifier.issue(
            identity,
            client_key,
            getattr(request.app.state, "auth_session_factory", None),
        )
        set_session_cookie(response, request, token, expires_in)

        return AuthResult(
            token=token,
            expires_in=expires_in,
            user=user,
            role=role,
            must_change_password=bool(user.password_must_change),
        )
    except SQLAlchemyError as exc:
        record_exception(
            "auth_database_unavailable",
            request_id=getattr(request.state, "request_id", None),
            path="/api/auth/login",
            method="POST",
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            error_code=type(exc).__name__,
        )
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Authentication service temporarily unavailable",
        ) from exc


async def logout_user(
    *,
    request: Request,
    response: Response,
) -> None:
    """Unified logout: revoke token and clear session cookies."""
    try:
        token = get_session_token(request)
    except HTTPException as error:
        if error.status_code != status.HTTP_401_UNAUTHORIZED:
            raise
        token = None
    verifier = get_identity_verifier(request)
    if token and isinstance(verifier, AdminSessionVerifier):
        await verifier.revoke(token, request)
    delete_session_cookies(response, request)
