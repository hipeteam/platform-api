import secrets
import time
from collections import deque

from fastapi import HTTPException, Request, Security, status
from fastapi.security import APIKeyHeader
from starlette.responses import Response


admin_api_key_header = APIKeyHeader(name="X-API-Key", auto_error=False)


def require_admin_api_key(
    request: Request,
    api_key: str | None = Security(admin_api_key_header),
) -> None:
    configured_key = request.app.state.settings.admin_api_key
    if configured_key is None:
        raise HTTPException(
            status_code=status.HTTP_503_SERVICE_UNAVAILABLE,
            detail="Admin API is not configured",
        )

    if api_key is None or not secrets.compare_digest(
        api_key.encode("utf-8"),
        configured_key.get_secret_value().encode("utf-8"),
    ):
        raise HTTPException(
            status_code=status.HTTP_401_UNAUTHORIZED,
            detail="Invalid or missing API key",
            headers={"WWW-Authenticate": "ApiKey"},
        )


# Per-process protection. Use a shared store at the edge for multi-worker deployments.
request_history: dict[str, deque[float]] = {}
MAX_REQUESTS = 40
WINDOW_SECONDS = 60
MAX_TRACKED_CLIENTS = 10_000


async def rate_limit_middleware(request: Request, call_next):
    if request.method == "OPTIONS" or request.url.path == "/api/health":
        return await call_next(request)

    client_ip = request.client.host if request.client else "unknown"
    now = time.monotonic()
    window_start = now - WINDOW_SECONDS
    history = request_history.setdefault(client_ip, deque())

    while history and history[0] <= window_start:
        history.popleft()

    if len(history) >= MAX_REQUESTS:
        return Response(
            content="Too Many Requests",
            status_code=status.HTTP_429_TOO_MANY_REQUESTS,
            headers={"Retry-After": str(WINDOW_SECONDS)},
        )

    history.append(now)
    if len(request_history) > MAX_TRACKED_CLIENTS:
        oldest_client = next((key for key in request_history if key != client_ip), None)
        if oldest_client is not None:
            request_history.pop(oldest_client, None)

    return await call_next(request)
