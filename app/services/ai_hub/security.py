from dataclasses import dataclass
import secrets
import time
from typing import Protocol

from fastapi import Depends, HTTPException, Request, status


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


class AdminSessionVerifier:
    """Short-lived bearer sessions for database-backed production admin users."""

    def __init__(self, ttl_seconds: int = 3600) -> None:
        self.ttl_seconds = ttl_seconds
        self._tokens: dict[str, tuple[float, AuthenticatedIdentity]] = {}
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

    def issue(self, identity: AuthenticatedIdentity, client_key: str) -> tuple[str, int]:
        self.check_login_allowed(client_key)
        self._failed_attempts.pop(client_key, None)
        now = time.monotonic()
        self._tokens = {token: entry for token, entry in self._tokens.items() if entry[0] > now}
        token = secrets.token_urlsafe(32)
        self._tokens[token] = (now + self.ttl_seconds, identity)
        return token, self.ttl_seconds

    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        entry = self._tokens.get(token)
        if entry is not None and entry[0] > time.monotonic():
            return entry[1]

        if "." in token:
            try:
                from app.database.session import SessionLocal
                from app.routes.anima_accounts import player_from_token

                with SessionLocal() as db:
                    player = player_from_token(token, db)
                    if player and player.role == "admin" and getattr(player, "is_active", True):
                        identity = AuthenticatedIdentity(
                            issuer="db://system-users",
                            subject=str(player.id),
                            email=player.email,
                            display_name=player.username,
                            roles=("admin",),
                            scopes=("ai_hub:admin",),
                        )
                        app_settings = getattr(request.app.state, "settings", None)
                        if app_settings is not None:
                            from app.services.ai_hub.workspaces import ensure_admin_workspace

                            ensure_admin_workspace(
                                db,
                                identity,
                                name=app_settings.ai_hub_admin_workspace_name,
                                slug=app_settings.ai_hub_admin_workspace_slug,
                            )
                        return identity
            except Exception:
                pass

        if entry is not None:
            self._tokens.pop(token, None)
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")

    def revoke(self, token: str) -> None:
        self._tokens.pop(token, None)


def _session_token(request: Request) -> str:
    app_settings = getattr(request.app.state, "settings", None)
    cookie_name = getattr(app_settings, "ai_hub_session_cookie_name", "ai_hub_session")
    cookie_token = request.cookies.get(cookie_name)
    if cookie_token:
        return cookie_token
    header = request.headers.get("Authorization", "")
    scheme, _, token = header.partition(" ")
    if scheme.lower() != "bearer" or not token.strip():
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
    return token.strip()


def get_identity_verifier(request: Request) -> IdentityVerifier:
    return getattr(request.app.state, "ai_hub_identity_verifier", UnconfiguredIdentityVerifier())


def require_identity(
    request: Request,
    verifier: IdentityVerifier = Depends(get_identity_verifier),
) -> AuthenticatedIdentity:
    return verifier.verify(_session_token(request), request)


def require_ai_hub_admin(identity: AuthenticatedIdentity = Depends(require_identity)) -> AuthenticatedIdentity:
    normalized_roles = {role.lower() for role in identity.roles}
    if not normalized_roles.intersection({"admin", "owner"}) and "ai_hub:admin" not in identity.scopes:
        raise HTTPException(status_code=status.HTTP_403_FORBIDDEN, detail="AI Hub admin access required")
    return identity
