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


class DevAdminTokenVerifier:
    """Ephemeral username/password verifier for local development and tests only."""

    def __init__(self, username: str, password: str, ttl_seconds: int = 3600) -> None:
        self.username = username
        self.password = password
        self.ttl_seconds = ttl_seconds
        self._tokens: dict[str, float] = {}

    def issue(self, username: str, password: str) -> tuple[str, int]:
        if username != self.username or not secrets.compare_digest(password, self.password):
            raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Invalid admin credentials")
        now = time.monotonic()
        self._tokens = {token: expiry for token, expiry in self._tokens.items() if expiry > now}
        token = secrets.token_urlsafe(32)
        self._tokens[token] = now + self.ttl_seconds
        return token, self.ttl_seconds

    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        expires_at = self._tokens.get(token)
        if expires_at is None or expires_at <= time.monotonic():
            self._tokens.pop(token, None)
            raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")
        return self.identity()

    def revoke(self, token: str) -> None:
        self._tokens.pop(token, None)

    @staticmethod
    def identity() -> AuthenticatedIdentity:
        return AuthenticatedIdentity(
            issuer="dev://ai-hub",
            subject="dev-admin",
            email="admin@localhost",
            display_name="AI Hub Admin",
            roles=("admin", "owner"),
            scopes=("ai_hub:admin", "gateway:invoke"),
        )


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
