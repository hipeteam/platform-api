from dataclasses import dataclass
import hashlib
import secrets
import time
from datetime import datetime, timedelta, timezone
from collections.abc import Callable
from typing import Protocol

from fastapi import Depends, HTTPException, Request, Response, status

LEGACY_SESSION_TTL_SECONDS = 60 * 60 * 24 * 30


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

    An in-memory cache layer avoids a DB round-trip on every request.
    Cache entries are evicted when they expire so memory stays bounded.
    """

    def __init__(self, ttl_seconds: int = 3600, session_factory: Callable | None = None) -> None:
        self.ttl_seconds = ttl_seconds
        self._session_factory = session_factory
        # in-memory: token_hash -> (expires_monotonic, identity)
        self._failed_attempts: dict[str, tuple[float, int]] = {}

    def check_login_allowed(self, client_key: str) -> None:
        now = time.monotonic()
        window_start, failures = self._failed_attempts.get(client_key, (now, 0))
        if now - window_start >= 300:
            self._failed_attempts.pop(client_key, None)
            return
        if failures >= 10:
            raise HTTPException(status_code=status.HTTP_429_TOO_MANY_REQUESTS, detail="Too many login attempts")

    def record_failed_login(self, client_key: str) -> None:
        now = time.monotonic()
        window_start, failures = self._failed_attempts.get(client_key, (now, 0))
        if now - window_start >= 300:
            window_start, failures = now, 0
        self._failed_attempts[client_key] = (window_start, failures + 1)
        if len(self._failed_attempts) > 10_000:
            self._failed_attempts = {
                key: entry for key, entry in self._failed_attempts.items()
                if now - entry[0] < 300
            }

    def issue(
        self,
        identity: AuthenticatedIdentity,
        client_key: str,
        session_factory: Callable | None = None,
    ) -> tuple[str, int]:
        self.check_login_allowed(client_key)
        self._failed_attempts.pop(client_key, None)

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
        except Exception as exc:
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
                scopes = ("ai_hub:admin",) if user.role == "admin" else ()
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

        # Accept legacy game tokens during the transition; new sessions use
        # persisted opaque tokens issued by this verifier.
        if "." in token:
            try:
                from app.database.session import SessionLocal
                from app.routes.anima_accounts import player_from_token

                factory = getattr(request.app.state, "auth_session_factory", None) or self._session_factory or SessionLocal
                with factory() as db:
                    player = player_from_token(token, db)
                    if player and getattr(player, "is_active", True):
                        roles = (player.role,) if player.role else ()
                        scopes = ("ai_hub:admin",) if player.role == "admin" else ()
                        return AuthenticatedIdentity(
                            issuer="db://system-users",
                            subject=str(player.id),
                            email=player.email,
                            display_name=player.display_name or player.username,
                            roles=roles,
                            scopes=scopes,
                        )
            except Exception:
                pass

        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")

    def refresh(self, old_token: str, request: Request) -> tuple[str, int]:
        """Issue a new token for the same identity and revoke the old one.

        Returns (new_token, expires_in). Raises HTTP 401 if old token is invalid.
        """
        identity = self.verify(old_token, request)
        # Determine client key for rate-limit bookkeeping (refresh resets failure count)
        client_key = request.client.host if request.client else "unknown"
        session_factory = getattr(request.app.state, "auth_session_factory", None)
        new_token, expires_in = self.issue(identity, client_key, session_factory)
        self.revoke(old_token, request, session_factory)
        return new_token, expires_in

    def revoke(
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
    normalized_roles = {role.lower() for role in identity.roles}
    if not normalized_roles.intersection({"admin", "owner"}) and "ai_hub:admin" not in identity.scopes:
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="AI Hub admin access required")
    return identity
