"""Valkey (Redis-compatible) async client lifecycle management."""

from __future__ import annotations

import logging
from contextlib import asynccontextmanager
from typing import AsyncGenerator, Optional

import redis.asyncio as redis
from redis.exceptions import RedisError

from app.config.settings import settings

logger = logging.getLogger(__name__)

_valkey_client: Optional[redis.Redis] = None
_valkey_pool: Optional[redis.ConnectionPool] = None


def get_valkey_client() -> Optional[redis.Redis]:
    """Return the global Valkey client instance."""
    return _valkey_client


def is_valkey_configured() -> bool:
    """Check if Valkey is configured via settings."""
    return bool(settings.valkey_url)


def is_valkey_available() -> bool:
    """Check if Valkey is both configured and client is initialized."""
    return is_valkey_configured() and get_valkey_client() is not None


async def init_valkey() -> None:
    """Initialize the Valkey connection pool and client.

    Called during application lifespan startup.
    """
    global _valkey_client, _valkey_pool

    if not is_valkey_configured():
        logger.info("Valkey not configured (VALKEY_URL not set), skipping initialization")
        return

    try:
        connection_kwargs = {
            "max_connections": settings.valkey_max_connections,
            "socket_connect_timeout": settings.valkey_connect_timeout,
            "socket_timeout": settings.valkey_socket_timeout,
            "decode_responses": True,
            "health_check_interval": settings.valkey_health_check_interval,
        }

        # Add TLS configuration if enabled
        if getattr(settings, "valkey_ssl_enabled", False):
            connection_kwargs["ssl"] = True
            connection_kwargs["ssl_cert_reqs"] = getattr(settings, "valkey_ssl_cert_reqs", "required")
            if getattr(settings, "valkey_ssl_ca_certs", None):
                connection_kwargs["ssl_ca_certs"] = settings.valkey_ssl_ca_certs
            if getattr(settings, "valkey_ssl_certfile", None):
                connection_kwargs["ssl_certfile"] = settings.valkey_ssl_certfile
            if getattr(settings, "valkey_ssl_keyfile", None):
                connection_kwargs["ssl_keyfile"] = settings.valkey_ssl_keyfile
            logger.info("Valkey TLS enabled (cert_reqs=%s)", connection_kwargs["ssl_cert_reqs"])

        _valkey_pool = redis.ConnectionPool.from_url(
            settings.valkey_url,
            **connection_kwargs,
        )
        _valkey_client = redis.Redis(connection_pool=_valkey_pool)
        # Verify connection
        await _valkey_client.ping()
        logger.info("Valkey client initialized successfully")
    except RedisError as exc:
        logger.warning("Valkey initialization failed: %s", exc)
        _valkey_client = None
        _valkey_pool = None
        # Do not raise — application should start even if Valkey is temporarily unavailable


async def close_valkey() -> None:
    """Close the Valkey connection pool and client.

    Called during application lifespan shutdown.
    """
    global _valkey_client, _valkey_pool

    if _valkey_client is not None:
        try:
            await _valkey_client.aclose()
            logger.info("Valkey client closed")
        except RedisError as exc:
            logger.warning("Error closing Valkey client: %s", exc)
        finally:
            _valkey_client = None

    if _valkey_pool is not None:
        try:
            await _valkey_pool.disconnect()
            logger.info("Valkey connection pool disconnected")
        except RedisError as exc:
            logger.warning("Error disconnecting Valkey pool: %s", exc)
        finally:
            _valkey_pool = None


@asynccontextmanager
async def valkey_lifespan() -> AsyncGenerator[None, None]:
    """Async context manager for Valkey lifecycle.

    Can be used directly in tests or composed into the main lifespan.
    """
    await init_valkey()
    try:
        yield
    finally:
        await close_valkey()


async def valkey_health_check() -> dict[str, str]:
    """Check Valkey connectivity for readiness probe.

    Returns a dict with status information.
    """
    if not is_valkey_configured():
        return {"status": "unconfigured", "reason": "VALKEY_URL not set"}

    client = get_valkey_client()
    if client is None:
        return {"status": "unavailable", "reason": "Client not initialized"}

    try:
        await client.ping()
        return {"status": "ok"}
    except RedisError as exc:
        return {"status": "unavailable", "reason": str(exc)[:200]}


# Rate limiting Lua script for atomic sliding window (nanosecond precision)
# Note: Redis sorted-set scores use IEEE 754 doubles which cannot exactly
# represent nanosecond Unix timestamps. We convert to seconds for storage,
# preserving sub-second ordering within the window.
RATE_LIMIT_SCRIPT = """
local key = KEYS[1]
local now_ns = tonumber(ARGV[1])
local window_ns = tonumber(ARGV[2])
local limit = tonumber(ARGV[3])
local now_sec = now_ns / 1000000000
local window_sec = window_ns / 1000000000
local window_start_sec = now_sec - window_sec

-- Remove expired entries
redis.call('ZREMRANGEBYSCORE', key, '-inf', window_start_sec)

-- Count current requests
local count = redis.call('ZCARD', key)

if count >= limit then
    -- Get oldest entry for Retry-After
    local oldest = redis.call('ZRANGE', key, 0, 0, 'WITHSCORES')
    local retry_after_sec = 0
    if #oldest > 0 then
        retry_after_sec = math.ceil(oldest[2] + window_sec - now_sec)
    end
    return {0, retry_after_sec}
end

-- Add current request (score = seconds, member = unique id)
redis.call('ZADD', key, now_sec, now_sec .. '-' .. math.random(1000000000))
redis.call('EXPIRE', key, math.ceil(window_sec) + 1)
return {1, 0}
"""

# Failed-login tracking Lua script for atomic increment with TTL (nanosecond precision)
# Timestamps are stored as seconds (converted from nanoseconds) to avoid
# precision loss in Redis HMSET/HMGET with large integers.
FAILED_LOGIN_SCRIPT = """
local key = KEYS[1]
local now_ns = tonumber(ARGV[1])
local window_ns = tonumber(ARGV[2])
local max_failures = tonumber(ARGV[3])
local now_sec = now_ns / 1000000000
local window_sec = window_ns / 1000000000
local window_start_sec = now_sec - window_sec

-- Get current window start and failures
local data = redis.call('HMGET', key, 'window_start', 'failures')
local stored_window_start = tonumber(data[1])
local failures = tonumber(data[2]) or 0

-- Handle nil stored_window_start (first run)
if stored_window_start == nil then
    stored_window_start = now_sec
end

if now_sec - stored_window_start >= window_sec then
    -- Window expired, reset
    stored_window_start = now_sec
    failures = 0
end

failures = failures + 1

redis.call('HMSET', key, 'window_start', tostring(stored_window_start), 'failures', tostring(failures))
redis.call('EXPIRE', key, math.ceil(window_sec) + 1)

if failures >= max_failures then
    return {0, failures}
end
return {1, failures}
"""

FAILED_LOGIN_RESET_SCRIPT = """
local key = KEYS[1]
redis.call('DEL', key)
return 1
"""

FAILED_LOGIN_GET_SCRIPT = """
local key = KEYS[1]
local now_ns = tonumber(ARGV[1])
local window_ns = tonumber(ARGV[2])
local max_failures = tonumber(ARGV[3])
local now_sec = now_ns / 1000000000
local window_sec = window_ns / 1000000000

local data = redis.call('HMGET', key, 'window_start', 'failures')
local stored_window_start = tonumber(data[1])
local failures = tonumber(data[2]) or 0

if stored_window_start == nil then
    return {1, 0}
end

if now_sec - stored_window_start >= window_sec then
    return {0, 0}
end

if failures >= max_failures then
    return {0, failures}
end
return {1, failures}
"""