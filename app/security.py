import time
from collections import deque

from fastapi import Request, status
from starlette.responses import Response



# Per-process protection. Use a shared store at the edge for multi-worker deployments.
request_history: dict[str, deque[float]] = {}
MAX_REQUESTS = 300
WINDOW_SECONDS = 60
MAX_TRACKED_CLIENTS = 10_000


async def rate_limit_middleware(request: Request, call_next):
    if request.method == "OPTIONS" or request.url.path == "/api/health":
        return await call_next(request)

    settings = getattr(request.app.state, "settings", None)
    client_ip = request.client.host if request.client else "unknown"

    # Bypass in dev/test environment for localhost
    if settings and getattr(settings, "app_env", "").lower() != "production":
        if client_ip in ("127.0.0.1", "::1", "localhost", "testclient"):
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
