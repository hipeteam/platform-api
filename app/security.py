from fastapi import Request, HTTPException
from starlette.responses import Response
import time

# Simple IP-based rate limiter: memory only (production nên dùng redis)
rate_limit = {}  # { ip: [timestamp1, timestamp2, ...] }
MAX_REQUESTS = 40   # requests
WINDOW = 60         # seconds

async def rate_limit_middleware(request: Request, call_next):
    ip = request.client.host
    now = time.time()
    allowed = True
    window_start = now - WINDOW
    # Lấy lịch sử
    if ip in rate_limit:
        rate_limit[ip] = [ts for ts in rate_limit[ip] if ts > window_start]
    else:
        rate_limit[ip] = []
    # Kiểm tra 
    if len(rate_limit[ip]) >= MAX_REQUESTS:
        allowed = False
    else:
        rate_limit[ip].append(now)
    if not allowed:
        return Response(content="429 Too Many Requests", status_code=429)
    return await call_next(request)
