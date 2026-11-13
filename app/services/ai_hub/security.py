from dataclasses import dataclass
import hashlib
import logging
import secrets
import time
from datetime import datetime, timedelta, timezone
from collections.abc import Callable
from typing import Protocol

from fastapi import Depends, HTTPException, Request, Response, status
from sqlalchemy.exc import SQLAlchemyError

from app.models.user import RoleCode
from app.utils.network import extract_client_ip_from_request
from app.services.shared_counter_store import (
    CounterStoreUnavailableError,
    FAILED_LOGIN_SCOPE,
    failed_login_check_and_increment,
    failed_login_reset,
    with_counter_session,
)

logger = logging.getLogger(__name__)

LEGACY_SESSION_TTL_SECONDS = 60 * 60 * 24 * 30
FAILED_LOGIN_WINDOW_SECONDS = 300
FAILED_LOGIN_MAX_ATTEMPTS = 10


@dataclass(frozen=True)
class AuthenticatedIdentity:
    issuer: str
    subject: str
    email: str | None = None
    display_name: str | None = None
    roles: tuple[str, ...] = ()
    scopes: tuple[str, ...] = ()


class IdentityVerifier(Protocol):
    def verify(self, token: str, request: Request) -> AuthenticatedIdentity: ...


class UnconfiguredIdentityVerifier:
    """Fail-closed verifier until an approved OIDC/JWT implementation is configured."""

    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="AI Hub authentication is not configured",
        )


def _hash_token(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


class AdminSessionVerifier:
    """Bearer sessions persisted to DB so they survive backend restarts.

    Failed-login tracking uses PostgreSQL shared counters (D2/D3/D4).
    """

    def __init__(self, ttl_seconds: int = 3600, session_factory: Callable | None = None) -> None:
        self.ttl_seconds = ttl_seconds
        self._session_factory = session_factory

    def _counter_session_factory(self):
        try:
            from app.database.session import SessionLocal
        except Exception:
            SessionLocal = None
        return self._session_factory or SessionLocal

    async def check_login_allowed(self, client_key: str) -> None:
        """Check and increment failed-login counter (D4: increment on every call)."""
        factory = self._counter_session_factory()
        if factory is None:
            logger.warning(
                "Failed-login counter fail-closed: no session factory",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            )
        try:
            _failures, allowed = with_counter_session(
                factory,
                lambda db: failed_login_check_and_increment(
                    db,
                    scope=FAILED_LOGIN_SCOPE,
                    counter_key=client_key,
                    window_seconds=FAILED_LOGIN_WINDOW_SECONDS,
                    max_failures=FAILED_LOGIN_MAX_ATTEMPTS,
                ),
            )
        except CounterStoreUnavailableError as exc:
            logger.warning(
                "Failed-login counter fail-closed: store unavailable",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            ) from exc

        if not allowed:
            raise HTTPException(
                status_code=status.HTTP_429_TOO_MANY_REQUESTS,
                detail="Too many login attempts",
            )

    async def record_failed_login(self, client_key: str) -> None:
        """Record failed login (D4: increments counter; preserves caller contract).

        Increments authoritative counter on every failed attempt. Store unavailable is
        fail-closed (503). Threshold deny is owned by check_login_allowed; this method
        records the failure even if the increment reaches/ crosses the threshold.
        """
        factory = self._counter_session_factory()
        if factory is None:
            logger.warning(
                "Failed-login record fail-closed: no session factory",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            )
        try:
            with_counter_session(
                factory,
                lambda db: failed_login_check_and_increment(
                    db,
                    scope=FAILED_LOGIN_SCOPE,
                    counter_key=client_key,
                    window_seconds=FAILED_LOGIN_WINDOW_SECONDS,
                    max_failures=FAILED_LOGIN_MAX_ATTEMPTS,
                ),
            )
        except CounterStoreUnavailableError as exc:
            logger.warning(
                "Failed-login record fail-closed: store unavailable",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            ) from exc

    async def reset_failed_login(self, client_key: str) -> None:
        """Reset failed login tracking for a client (called on successful login).

        Fail-closed on authoritative store unavailability: do not issue a session
        while lockout/counter state cannot be reliably cleared (D2/D4).
        """
        factory = self._counter_session_factory()
        if factory is None:
            logger.warning(
                "Failed-login reset fail-closed: no session factory",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            )
        try:
            with_counter_session(
                factory,
                lambda db: failed_login_reset(
                    db,
                    scope=FAILED_LOGIN_SCOPE,
                    counter_key=client_key,
                ),
            )
        except CounterStoreUnavailableError as exc:
            logger.warning(
                "Failed-login reset fail-closed: store unavailable",
                extra={"event": "failed_login_store_unavailable", "client_key": client_key},
            )
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service temporarily unavailable",
            ) from exc

    async def issue(
        self,
        identity: AuthenticatedIdentity,
        client_key: str,
        session_factory: Callable | None = None,
    ) -> tuple[str, int]:
        await self.check_login_allowed(client_key)
        await self.reset_failed_login(client_key)

        token = secrets.token_urlsafe(32)
        token_hash = _hash_token(token)
        now_wall = datetime.now(timezone.utc)
        expires_wall = datetime.fromtimestamp(now_wall.timestamp() + self.ttl_seconds, tz=timezone.utc)
        # Persist to DB
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            factory = session_factory or self._session_factory or SessionLocal
            with factory() as db:
                db.add(AdminSession(
                    token_hash=token_hash,
                    subject=identity.subject,
                    display_name=identity.display_name,
                    email=identity.email,
                    roles=",".join(identity.roles),
                    scopes=",".join(identity.scopes),
                    issued_at=now_wall,
                    expires_at=expires_wall,
                    revoked=False,
                ))
                db.commit()
        except SQLAlchemyError as exc:
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service is unavailable",
            ) from exc

        return token, self.ttl_seconds

    def _load_from_db(self, token_hash: str, request: Request) -> AuthenticatedIdentity | None:
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession
            from app.models.user import User

            factory = getattr(request.app.state, "auth_session_factory", None) or self._session_factory or SessionLocal
            with factory() as db:
                row = db.query(AdminSession).filter(AdminSession.token_hash == token_hash).first()
                if row is None:
                    return None
                if row.revoked:
                    raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
                now_wall = datetime.now(timezone.utc)
                if row.expires_at.replace(tzinfo=timezone.utc) <= now_wall:
                    return None
                user = db.query(User).filter(User.id == row.subject).one_or_none()
                if user is None or not user.is_active:
                    return None
                roles = (user.role,) if user.role else ()
                scopes = ("ai_hub:admin",) if user.role in RoleCode.admin_roles() else ()
                identity = AuthenticatedIdentity(
                    issuer="db://system-users",
                    subject=row.subject,
                    display_name=user.display_name or user.username,
                    email=user.email,
                    roles=roles,
                    scopes=scopes,
                )
                return identity
        except HTTPException:
            raise
        except Exception as exc:
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service is unavailable",
            ) from exc

    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        token_hash = _hash_token(token)

        identity = self._load_from_db(token_hash, request)
        if identity is not None:
            return identity

        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")

    async def refresh(self, old_token: str, request: Request) -> tuple[str, int]:
        """Issue a new token for the same identity and revoke the old one.

        Returns (new_token, expires_in). Raises HTTP 401 if old token is invalid.
        """
        identity = self.verify(old_token, request)
        # Determine client key for rate-limit bookkeeping (refresh resets failure count)
        client_key = extract_client_ip_from_request(request)
        session_factory = getattr(request.app.state, "auth_session_factory", None)
        new_token, expires_in = await self.issue(identity, client_key, session_factory)
        await self.revoke(old_token, request, session_factory)
        return new_token, expires_in

    async def revoke(
        self,
        token: str,
        request: Request | None = None,
        session_factory: Callable | None = None,
    ) -> None:
        token_hash = _hash_token(token)
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            factory = (
                session_factory
                or (getattr(request.app.state, "auth_session_factory", None) if request else None)
                or self._session_factory
                or SessionLocal
            )
            with factory() as db:
                if request is not None:
                    self.verify(token, request)
                session = db.query(AdminSession).filter(AdminSession.token_hash == token_hash).one_or_none()
                if session is None:
                    db.add(AdminSession(
                        token_hash=token_hash,
                        subject="revoked-legacy-session",
                        display_name=None,
                        email=None,
                        roles="",
                        scopes="",
                        expires_at=datetime.now(timezone.utc) + timedelta(seconds=LEGACY_SESSION_TTL_SECONDS),
                        revoked=True,
                    ))
                else:
                    session.revoked = True
                db.commit()
        except HTTPException:
            raise
        except Exception as exc:
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service is unavailable",
            ) from exc

    async def revoke_all_sessions_for_subject(self, subject: str, session_factory: Callable | None = None) -> int:
        """Revoke all active sessions for a given user subject.

        Returns the number of sessions revoked.
        """
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            factory = session_factory or self._session_factory or SessionLocal
            now_wall = datetime.now(timezone.utc)
            with factory() as db:
                active_sessions = db.query(AdminSession).filter(
                    AdminSession.subject == subject,
                    AdminSession.revoked.is_(False),
                    AdminSession.expires_at > now_wall,
                ).all()
                count = 0
                for session in active_sessions:
                    session.revoked = True
                    count += 1
                db.commit()
                return count
        except HTTPException:
            raise
        except Exception as exc:
            raise HTTPException(
                status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
                detail="Authentication service is unavailable",
            ) from exc


def get_session_token(request: Request) -> str:
    app_settings = getattr(request.app.state, "settings", None)
    header = request.headers.get("Authorization", "")
    scheme, _, token = header.partition(" ")
    if scheme.lower() == "bearer" and token.strip():
        return token.strip()
    cookie_names = (
        getattr(app_settings, "session_cookie_name", "devnexus_session"),
        getattr(app_settings, "ai_hub_session_cookie_name", "ai_hub_session"),
        "devnexus_love_lab_session",
    )
    for cookie_name in cookie_names:
        cookie_token = request.cookies.get(cookie_name)
        if cookie_token:
            return cookie_token
    raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")


def get_identity_verifier(request: Request) -> IdentityVerifier:
    return (
        getattr(request.app.state, "ai_hub_identity_verifier", None)
        or getattr(request.app.state, "auth_session_verifier", None)
        or UnconfiguredIdentityVerifier()
    )


def set_session_cookie(response: Response, request: Request, token: str, expires_in: int) -> None:
    app_settings = request.app.state.settings
    response.set_cookie(
        key=getattr(app_settings, "session_cookie_name", "devnexus_session"),
        value=token,
        max_age=expires_in,
        httponly=True,
        secure=app_settings.app_env.lower() == "production" or app_settings.ai_hub_session_cookie_secure,
        samesite=(
            "none"
            if app_settings.app_env.lower() == "production"
            else app_settings.ai_hub_session_cookie_samesite
        ),
        path="/",
    )


def delete_session_cookies(response: Response, request: Request) -> None:
    app_settings = request.app.state.settings
    for name in {
        getattr(app_settings, "session_cookie_name", "devnexus_session"),
        getattr(app_settings, "ai_hub_session_cookie_name", "ai_hub_session"),
        "devnexus_love_lab_session",
    }:
        response.delete_cookie(name, path="/")


def require_identity(
    request: Request,
    verifier: IdentityVerifier = Depends(get_identity_verifier),
) -> AuthenticatedIdentity:
    return verifier.verify(get_session_token(request), request)


def require_ai_hub_admin(identity: AuthenticatedIdentity = Depends(require_identity)) -> AuthenticatedIdentity:
    if not is_admin_identity(identity):
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="AI Hub admin access required")
    return identity


from app.models.user import RoleCode


def is_admin_identity(identity: AuthenticatedIdentity) -> bool:
    """Check if an identity has admin-level access.

    Returns True if the identity has any of:
      - role 'admin' or 'owner' in identity.roles
      - 'ai_hub:admin' scope in identity.scopes

    This is the single source of truth for admin authorization across
    all routes (auth, ai_hub, anima_accounts, love_lab).
    """
    normalized_roles = {role.lower() for role in identity.roles}
    return bool(
        normalized_roles.intersection(RoleCode.admin_roles())
        or "ai_hub:admin" in identity.scopes
    )
