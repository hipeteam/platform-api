from dataclasses import dataclass
import hashlib
import secrets
import time
from datetime import datetime, timezone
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


def _hash_token(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


class AdminSessionVerifier:
    """Bearer sessions persisted to DB so they survive backend restarts.

    An in-memory cache layer avoids a DB round-trip on every request.
    Cache entries are evicted when they expire so memory stays bounded.
    """

    def __init__(self, ttl_seconds: int = 3600) -> None:
        self.ttl_seconds = ttl_seconds
        # in-memory: token_hash -> (expires_monotonic, identity)
        self._cache: dict[str, tuple[float, AuthenticatedIdentity]] = {}
        self._failed_attempts: dict[str, tuple[float, int]] = {}

    def _evict_expired(self) -> None:
        now = time.monotonic()
        self._cache = {k: v for k, v in self._cache.items() if v[0] > now}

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
        self._evict_expired()

        token = secrets.token_urlsafe(32)
        token_hash = _hash_token(token)
        now_wall = datetime.now(timezone.utc)
        expires_wall = datetime.fromtimestamp(now_wall.timestamp() + self.ttl_seconds, tz=timezone.utc)
        now_mono = time.monotonic()

        # Persist to DB
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            with SessionLocal() as db:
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
        except Exception:
            # Fall back to in-memory-only on DB error (e.g. during tests)
            pass

        self._cache[token_hash] = (now_mono + self.ttl_seconds, identity)
        return token, self.ttl_seconds

    def _load_from_db(self, token_hash: str) -> AuthenticatedIdentity | None:
        """Try to restore a valid session from the DB into the in-memory cache."""
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            with SessionLocal() as db:
                row = db.query(AdminSession).filter(
                    AdminSession.token_hash == token_hash,
                    AdminSession.revoked.is_(False),
                ).first()
                if row is None:
                    return None
                now_wall = datetime.now(timezone.utc)
                if row.expires_at.replace(tzinfo=timezone.utc) <= now_wall:
                    return None
                remaining = (row.expires_at.replace(tzinfo=timezone.utc) - now_wall).total_seconds()
                identity = AuthenticatedIdentity(
                    issuer="db://system-users",
                    subject=row.subject,
                    display_name=row.display_name,
                    email=row.email,
                    roles=tuple(r for r in row.roles.split(",") if r),
                    scopes=tuple(s for s in row.scopes.split(",") if s),
                )
                self._cache[token_hash] = (time.monotonic() + remaining, identity)
                return identity
        except Exception:
            return None

    def verify(self, token: str, request: Request) -> AuthenticatedIdentity:
        token_hash = _hash_token(token)

        # 1. Fast path: in-memory cache
        entry = self._cache.get(token_hash)
        if entry is not None and entry[0] > time.monotonic():
            return entry[1]

        # 2. DB fallback (handles post-restart scenario)
        identity = self._load_from_db(token_hash)
        if identity is not None:
            return identity

        # 3. JWT fallback for Supabase / game player tokens (token contains ".")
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

        # Evict stale cache entry if present
        self._cache.pop(token_hash, None)
        raise HTTPException(status_code=status.HTTP_401_UNAUTHORIZED, detail="Authentication required")

    def refresh(self, old_token: str, request: Request) -> tuple[str, int]:
        """Issue a new token for the same identity and revoke the old one.

        Returns (new_token, expires_in). Raises HTTP 401 if old token is invalid.
        """
        identity = self.verify(old_token, request)
        # Determine client key for rate-limit bookkeeping (refresh resets failure count)
        client_key = request.client.host if request.client else "unknown"
        new_token, expires_in = self.issue(identity, client_key)
        self.revoke(old_token)
        return new_token, expires_in

    def revoke(self, token: str) -> None:
        token_hash = _hash_token(token)
        self._cache.pop(token_hash, None)
        try:
            from app.database.session import SessionLocal
            from app.models.ai_hub.identity import AdminSession

            with SessionLocal() as db:
                db.query(AdminSession).filter(AdminSession.token_hash == token_hash).update({"revoked": True})
                db.commit()
        except Exception:
            pass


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
