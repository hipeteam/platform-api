import re
import time
import logging
from uuid import uuid4

from fastapi import Request, status
from starlette.responses import JSONResponse, Response

from app.utils.network import extract_client_ip_from_request
from app.services.shared_counter_store import (
    CounterStoreUnavailableError,
    rate_limit_check_and_increment,
    with_counter_session,
)

logger = logging.getLogger(__name__)

# Backward-compatibility shim: in-memory rate-limit history removed in favor of
# PostgreSQL shared counters (Phase 3.7). Kept as empty mapping so existing tests
# that import/clear it do not fail; no runtime rate-limit logic uses it.
request_history: dict = {}

# Distributed rate limiting (PostgreSQL-backed, D2/D3/D4).
MAX_REQUESTS = 300
WINDOW_SECONDS = 60

# Safe request ID: UUID or alphanumeric, 8-128 chars. Prevents header injection
# and unbounded identifiers from untrusted clients.
_REQUEST_ID_RE = re.compile(r"^[a-zA-Z0-9._-]{8,128}$")


def sanitize_request_id(incoming: str | None) -> str:
    """Return a safe request ID.

    If *incoming* is None or fails validation, a new UUID4 is generated.
    Otherwise the incoming value is returned unchanged.
    """
    if incoming and _REQUEST_ID_RE.match(incoming):
        return incoming
    return str(uuid4())


def _get_counter_session_factory(request: Request):
    """Resolve session factory for counter operations."""
    factory = getattr(request.app.state, "auth_session_factory", None)
    if factory is not None:
        return factory
    try:
        from app.database.session import SessionLocal

        return SessionLocal
    except Exception:
        return None


async def rate_limit_middleware(request: Request, call_next):
    if request.method == "OPTIONS" or request.url.path == "/api/health":
        return await call_next(request)

    settings = getattr(request.app.state, "settings", None)
    # Extract client IP considering trusted proxies
    client_ip = extract_client_ip_from_request(request)

    # Bypass rate limiting for localhost in non-production environments.
    # This is intentional: local development and test runs should not be
    # subject to rate limits. In production, rate limiting is always applied.
    # SECURITY NOTE: If this codebase is deployed to a shared dev/staging
    # environment accessible from the internet, consider removing this bypass
    # or applying a higher (but non-zero) limit for non-production.
    if settings and getattr(settings, "app_env", "").lower() != "production":
        if client_ip in ("127.0.0.1", "::1", "localhost", "testclient"):
            return await call_next(request)

    session_factory = _get_counter_session_factory(request)
    if session_factory is None:
        logger.warning(
            "Rate limit fail-closed: no session factory",
            extra={"event": "rate_limit_store_unavailable", "client_ip": client_ip, "reason": "no_session_factory"},
        )
        return JSONResponse(
            {"detail": "Service temporarily unavailable"},
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
        )

    try:
        allowed, retry_after = with_counter_session(
            session_factory,
            lambda db: rate_limit_check_and_increment(
                db,
                counter_key=f"devnexus:ratelimit:{client_ip}",
                window_seconds=WINDOW_SECONDS,
                max_requests=MAX_REQUESTS,
            ),
        )
    except CounterStoreUnavailableError:
        logger.warning(
            "Rate limit fail-closed: counter store unavailable",
            extra={"event": "rate_limit_store_unavailable", "client_ip": client_ip},
        )
        return JSONResponse(
            {"detail": "Service temporarily unavailable"},
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
        )
    except Exception as exc:
        logger.warning(
            "Rate limit fail-closed: unexpected error",
            extra={"event": "rate_limit_store_unavailable", "client_ip": client_ip, "error": str(exc)[:200]},
        )
        return JSONResponse(
            {"detail": "Service temporarily unavailable"},
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
        )

    if not allowed:
        logger.warning(
            "Rate limit exceeded",
            extra={"event": "rate_limit_exceeded", "client_ip": client_ip, "retry_after": retry_after, "path": request.url.path},
        )
        return Response(
            content="Too Many Requests",
            status_code=status.HTTP_429_TOO_MANY_REQUESTS,
            headers={"Retry-After": str(max(1, int(retry_after)))},
        )

    return await call_next(request)
