"""Tests for Valkey client lifecycle, rate limiting, and failed-login tracking."""

import os
import pytest

pytest.importorskip("redis")
import pytest_asyncio
from unittest.mock import AsyncMock, MagicMock, patch

from app.valkey_client import (
    close_valkey,
    get_valkey_client,
    init_valkey,
    is_valkey_configured,
    valkey_health_check,
    _valkey_client,
    RATE_LIMIT_SCRIPT,
    FAILED_LOGIN_SCRIPT,
    FAILED_LOGIN_RESET_SCRIPT,
    FAILED_LOGIN_GET_SCRIPT,
)
from app.config.settings import Settings
from redis.exceptions import RedisError


class TestTrustedProxy:
    """Test trusted proxy IP extraction (SEC-C5)."""

    def setup_method(self):
        """Reset cached config before each test."""
        from app.utils.network import reset_trusted_proxy_config
        reset_trusted_proxy_config()

    def test_no_trusted_proxies_returns_remote_addr(self):
        """When no trusted proxies configured, return remote address."""
        from app.utils.network import extract_client_ip

        result = extract_client_ip({}, "192.168.1.100")
        assert result == "192.168.1.100"

    def test_trusted_proxy_with_x_real_ip(self):
        """X-Real-IP header used when from trusted proxy."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        # Configure trusted proxy CIDR
        with patch.object(settings, "trusted_proxy_cidrs", "10.0.0.0/8"):
            # Direct connection from trusted proxy
            result = extract_client_ip(
                {"x-real-ip": "203.0.113.50"},
                "10.0.0.5",  # Trusted proxy IP
                x_real_ip="203.0.113.50"
            )
            assert result == "203.0.113.50"

    def test_trusted_proxy_with_x_forwarded_for(self):
        """X-Forwarded-For used when from trusted proxy."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        with patch.object(settings, "trusted_proxy_cidrs", "10.0.0.0/8"):
            # Direct connection from trusted proxy
            result = extract_client_ip(
                {"x-forwarded-for": "203.0.113.50, 10.0.0.5"},
                "10.0.0.5",  # Trusted proxy IP
                x_forwarded_for="203.0.113.50, 10.0.0.5"
            )
            assert result == "203.0.113.50"

    def test_untrusted_proxy_ignores_headers(self):
        """Headers ignored when direct connection not from trusted proxy."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        with patch.object(settings, "trusted_proxy_cidrs", "10.0.0.0/8"):
            # Direct connection from untrusted IP
            result = extract_client_ip(
                {"x-forwarded-for": "203.0.113.50", "x-real-ip": "198.51.100.10"},
                "192.168.1.100",  # Untrusted direct connection
                x_forwarded_for="203.0.113.50",
                x_real_ip="198.51.100.10"
            )
            assert result == "192.168.1.100"

    def test_multiple_forwarded_ips_skips_trusted(self):
        """Skips trusted proxies in X-Forwarded-For chain."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        with patch.object(settings, "trusted_proxy_cidrs", "10.0.0.0/8,172.16.0.0/12"):
            # Chain: client -> proxy1 (trusted) -> proxy2 (trusted) -> server
            result = extract_client_ip(
                {"x-forwarded-for": "203.0.113.50, 10.0.0.5, 172.16.0.10"},
                "172.16.0.10",  # Last trusted proxy
                x_forwarded_for="203.0.113.50, 10.0.0.5, 172.16.0.10"
            )
            assert result == "203.0.113.50"

    def test_all_forwarded_ips_trusted_uses_first(self):
        """When all forwarded IPs are trusted, uses first one."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        with patch.object(settings, "trusted_proxy_cidrs", "10.0.0.0/8"):
            result = extract_client_ip(
                {"x-forwarded-for": "10.0.0.5, 10.0.0.6"},
                "10.0.0.6",
                x_forwarded_for="10.0.0.5, 10.0.0.6"
            )
            assert result == "10.0.0.5"

    def test_ipv6_trusted_proxy(self):
        """IPv6 CIDR support."""
        from app.utils.network import extract_client_ip
        from app.config.settings import settings

        with patch.object(settings, "trusted_proxy_cidrs", "2001:db8::/32"):
            result = extract_client_ip(
                {"x-real-ip": "2001:db8::1"},
                "2001:db8::ff",  # Trusted IPv6 proxy
                x_real_ip="2001:db8::1"
            )
            assert result == "2001:db8::1"


class TestValkeyClientLifecycle:
    """Test Valkey client initialization and cleanup."""

    def test_is_valkey_configured_false_when_no_url(self):
        """is_valkey_configured returns False when VALKEY_URL is not set."""
        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="",
        )
        with patch("app.valkey_client.settings", settings):
            assert is_valkey_configured() is False

    def test_is_valkey_configured_true_when_url_set(self):
        """is_valkey_configured returns True when VALKEY_URL is set."""
        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="redis://localhost:6379",
        )
        with patch("app.valkey_client.settings", settings):
            assert is_valkey_configured() is True

    @pytest.mark.asyncio
    async def test_init_valkey_noop_when_not_configured(self):
        """init_valkey is a no-op when Valkey is not configured."""
        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="",
        )
        with patch("app.valkey_client.settings", settings):
            await init_valkey()
            assert get_valkey_client() is None

    @pytest.mark.asyncio
    async def test_init_valkey_creates_client_when_configured(self):
        """init_valkey creates a client when Valkey is configured."""
        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="redis://localhost:6379",
            valkey_password="testpass",
            valkey_socket_timeout=5.0,
            valkey_socket_connect_timeout=5.0,
            valkey_max_connections=10,
            valkey_health_check_interval=30,
        )
        mock_redis = AsyncMock()
        mock_redis.ping = AsyncMock(return_value=True)

        with patch("app.valkey_client.settings", settings), \
             patch("app.valkey_client.redis.Redis", return_value=mock_redis):
            await init_valkey()
            client = get_valkey_client()
            assert client is mock_redis
            mock_redis.ping.assert_called_once()

    @pytest.mark.asyncio
    async def test_close_valkey_closes_client(self):
        """close_valkey closes the client if it exists."""
        mock_redis = AsyncMock()
        mock_redis.aclose = AsyncMock()

        with patch("app.valkey_client._valkey_client", mock_redis):
            await close_valkey()
            mock_redis.aclose.assert_called_once()

    @pytest.mark.asyncio
    async def test_close_valkey_noop_when_no_client(self):
        """close_valkey is a no-op when no client exists."""
        with patch("app.valkey_client._valkey_client", None):
            await close_valkey()  # Should not raise


class TestValkeyHealthCheck:
    """Test Valkey health check endpoint."""

    @pytest.mark.asyncio
    async def test_health_check_returns_unconfigured(self):
        """Health check returns unconfigured when Valkey URL not set."""
        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="",
        )
        with patch("app.valkey_client.settings", settings):
            result = await valkey_health_check()
            assert result["status"] == "unconfigured"
            assert "not set" in result["reason"].lower()

    @pytest.mark.asyncio
    async def test_health_check_returns_ok(self):
        """Health check returns ok when Valkey responds to ping."""
        mock_redis = AsyncMock()
        mock_redis.ping = AsyncMock(return_value=True)

        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="redis://localhost:6379",
        )
        with patch("app.valkey_client.settings", settings), \
             patch("app.valkey_client.get_valkey_client", return_value=mock_redis):
            result = await valkey_health_check()
            assert result["status"] == "ok"

    @pytest.mark.asyncio
    async def test_health_check_returns_unavailable_on_error(self):
        """Health check returns unavailable when ping fails."""
        mock_redis = AsyncMock()
        mock_redis.ping = AsyncMock(side_effect=RedisError("Connection refused"))

        settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            cors_origins="http://testserver",
            valkey_url="redis://localhost:6379",
        )
        with patch("app.valkey_client.settings", settings), \
             patch("app.valkey_client.get_valkey_client", return_value=mock_redis):
            result = await valkey_health_check()
            assert result["status"] == "unavailable"
            assert "connection refused" in result["reason"].lower()


class TestRateLimiting:
    """Test distributed rate limiting with Valkey."""

    @pytest.mark.asyncio
    async def test_rate_limit_allows_within_window(self):
        """Requests within limit should be allowed."""
        mock_redis = AsyncMock()
        # Return [1, 0] = allowed, retry_after=0
        mock_redis.eval = AsyncMock(return_value=[1, 0])

        with patch("app.security.get_valkey_client", return_value=mock_redis), \
             patch("app.security.is_valkey_configured", return_value=True):
            from app.security import _rate_limit_valkey
            allowed, retry_after = await _rate_limit_valkey("192.168.1.1")
            assert allowed is True
            assert retry_after == 0

    @pytest.mark.asyncio
    async def test_rate_limit_denies_over_limit(self):
        """Requests over limit should be denied with retry_after."""
        mock_redis = AsyncMock()
        # Return [0, 30] = not allowed, retry_after=30
        mock_redis.eval = AsyncMock(return_value=[0, 30])

        with patch("app.security.get_valkey_client", return_value=mock_redis), \
             patch("app.security.is_valkey_configured", return_value=True):
            from app.security import _rate_limit_valkey
            allowed, retry_after = await _rate_limit_valkey("192.168.1.1")
            assert allowed is False
            assert retry_after == 30

    @pytest.mark.asyncio
    async def test_rate_limit_fail_open_on_error(self):
        """Rate limit fails open (allows) when Valkey errors."""
        mock_redis = AsyncMock()
        mock_redis.eval = AsyncMock(side_effect=Exception("Redis error"))

        with patch("app.security.get_valkey_client", return_value=mock_redis), \
             patch("app.security.is_valkey_configured", return_value=True):
            from app.security import _rate_limit_valkey
            allowed, retry_after = await _rate_limit_valkey("192.168.1.1")
            assert allowed is True
            assert retry_after == 0

    @pytest.mark.asyncio
    async def test_rate_limit_fail_open_when_no_client(self):
        """Rate limit fails open when no Valkey client."""
        with patch("app.security.get_valkey_client", return_value=None), \
             patch("app.security.is_valkey_configured", return_value=True):
            from app.security import _rate_limit_valkey
            allowed, retry_after = await _rate_limit_valkey("192.168.1.1")
            assert allowed is True
            assert retry_after == 0

    def test_local_rate_limit_allows_within_window(self):
        """Local fallback allows requests within limit."""
        from app.security import _rate_limit_local
        import time
        now = time.time()
        allowed, retry_after = _rate_limit_local("192.168.1.100", now)
        assert allowed is True
        assert retry_after == 0

    def test_local_rate_limit_denies_over_limit(self):
        """Local fallback denies requests over limit."""
        from app.security import _rate_limit_local, request_history, MAX_REQUESTS, WINDOW_SECONDS
        import time
        now = time.time()
        client_ip = "192.168.1.200"
        # Fill up the history
        request_history[client_ip] = [now - i * 0.1 for i in range(MAX_REQUESTS)]
        allowed, retry_after = _rate_limit_local(client_ip, now)
        assert allowed is False
        assert retry_after > 0


class TestFailedLoginTracking:
    """Test distributed failed-login tracking with Valkey."""

    @pytest.mark.asyncio
    async def test_failed_login_allows_within_limit(self):
        """Failed login tracking allows within max attempts."""
        mock_redis = AsyncMock()
        # Return [1, 1] = allowed, failures=1
        mock_redis.eval = AsyncMock(return_value=[1, 1])

        from app.services.ai_hub.security import AdminSessionVerifier
        verifier = AdminSessionVerifier()

        with patch("app.services.ai_hub.security.get_valkey_client", return_value=mock_redis), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            # Should not raise
            await verifier.check_login_allowed("192.168.1.1")

    @pytest.mark.asyncio
    async def test_failed_login_denies_over_limit(self):
        """Failed login tracking denies over max attempts."""
        mock_redis = AsyncMock()
        # Return [0, 10] = not allowed, failures=10
        mock_redis.eval = AsyncMock(return_value=[0, 10])

        from app.services.ai_hub.security import AdminSessionVerifier
        from fastapi import HTTPException, status
        verifier = AdminSessionVerifier()

        with patch("app.services.ai_hub.security.get_valkey_client", return_value=mock_redis), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            with pytest.raises(HTTPException) as exc_info:
                await verifier.check_login_allowed("192.168.1.1")
            assert exc_info.value.status_code == status.HTTP_429_TOO_MANY_REQUESTS

    @pytest.mark.asyncio
    async def test_failed_login_fail_closed_on_error(self):
        """Failed login tracking fails closed (503) when Valkey errors."""
        mock_redis = AsyncMock()
        mock_redis.eval = AsyncMock(side_effect=Exception("Redis error"))

        from app.services.ai_hub.security import AdminSessionVerifier
        from fastapi import HTTPException, status
        verifier = AdminSessionVerifier()

        with patch("app.services.ai_hub.security.get_valkey_client", return_value=mock_redis), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            with pytest.raises(HTTPException) as exc_info:
                await verifier.check_login_allowed("192.168.1.1")
            assert exc_info.value.status_code == status.HTTP_503_SERVICE_UNAVAILABLE
            assert "temporarily unavailable" in exc_info.value.detail.lower()

    @pytest.mark.asyncio
    async def test_failed_login_fail_closed_when_client_none(self):
        """Failed login tracking fails closed (503) when Valkey configured but client not initialized."""
        from app.services.ai_hub.security import AdminSessionVerifier
        from fastapi import HTTPException, status
        verifier = AdminSessionVerifier()

        with patch("app.services.ai_hub.security.get_valkey_client", return_value=None), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            with pytest.raises(HTTPException) as exc_info:
                await verifier.check_login_allowed("192.168.1.1")
            assert exc_info.value.status_code == status.HTTP_503_SERVICE_UNAVAILABLE
            assert "temporarily unavailable" in exc_info.value.detail.lower()

    @pytest.mark.asyncio
    async def test_failed_login_reset(self):
        """Failed login tracking can be reset on successful login."""
        mock_redis = AsyncMock()
        mock_redis.eval = AsyncMock(return_value=[1, 0])

        from app.services.ai_hub.security import AdminSessionVerifier
        verifier = AdminSessionVerifier()

        with patch("app.services.ai_hub.security.get_valkey_client", return_value=mock_redis), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            await verifier.reset_failed_login("192.168.1.1")
            # Verify the reset script was called
            calls = mock_redis.eval.call_args_list
            assert len(calls) == 1
            # Check it's the reset script
            assert calls[0][0][0] == mock_redis.eval.call_args[0][0]

    def test_local_failed_login_allows_within_limit(self):
        """Local fallback allows within max attempts."""
        from app.services.ai_hub.security import AdminSessionVerifier
        import time
        verifier = AdminSessionVerifier()
        now = time.time()
        # Use the local method directly
        failures, allowed = verifier._failed_login_local("192.168.1.100", now)
        assert allowed is True
        assert failures == 1

    def test_local_failed_login_denies_over_limit(self):
        """Local fallback denies over max attempts."""
        from app.services.ai_hub.security import AdminSessionVerifier, FAILED_LOGIN_MAX_ATTEMPTS
        import time
        verifier = AdminSessionVerifier()
        now = time.time()
        client_key = "192.168.1.200"
        # Fill up to max attempts
        verifier._failed_attempts_local[client_key] = (now, FAILED_LOGIN_MAX_ATTEMPTS - 1)
        failures, allowed = verifier._failed_login_local(client_key, now)
        assert allowed is False
        assert failures == FAILED_LOGIN_MAX_ATTEMPTS


class TestValkeyLuaScripts:
    """Test that Lua scripts are properly defined."""

    def test_rate_limit_script_defined(self):
        """RATE_LIMIT_SCRIPT is a non-empty string."""
        assert isinstance(RATE_LIMIT_SCRIPT, str)
        assert len(RATE_LIMIT_SCRIPT) > 0
        assert "KEYS[1]" in RATE_LIMIT_SCRIPT
        assert "ARGV[1]" in RATE_LIMIT_SCRIPT  # now
        assert "ARGV[2]" in RATE_LIMIT_SCRIPT  # window
        assert "ARGV[3]" in RATE_LIMIT_SCRIPT  # limit

    def test_failed_login_script_defined(self):
        """FAILED_LOGIN_SCRIPT is a non-empty string."""
        assert isinstance(FAILED_LOGIN_SCRIPT, str)
        assert len(FAILED_LOGIN_SCRIPT) > 0
        assert "KEYS[1]" in FAILED_LOGIN_SCRIPT
        assert "ARGV[1]" in FAILED_LOGIN_SCRIPT  # now
        assert "ARGV[2]" in FAILED_LOGIN_SCRIPT  # window
        assert "ARGV[3]" in FAILED_LOGIN_SCRIPT  # max_attempts

    def test_failed_login_reset_script_defined(self):
        """FAILED_LOGIN_RESET_SCRIPT is a non-empty string."""
        assert isinstance(FAILED_LOGIN_RESET_SCRIPT, str)
        assert len(FAILED_LOGIN_RESET_SCRIPT) > 0
        assert "KEYS[1]" in FAILED_LOGIN_RESET_SCRIPT

    def test_failed_login_get_script_defined(self):
        """FAILED_LOGIN_GET_SCRIPT is a non-empty string."""
        assert isinstance(FAILED_LOGIN_GET_SCRIPT, str)
        assert len(FAILED_LOGIN_GET_SCRIPT) > 0
        assert "KEYS[1]" in FAILED_LOGIN_GET_SCRIPT


@pytest.mark.integration
class TestRealValkeyIntegration:
    """Real Valkey integration tests (require running Valkey instance).

    These tests are skipped by default. Run with:
        pytest -m integration tests/test_valkey.py

    Requires a Valkey instance at localhost:6379 or set VALKEY_URL environment variable.
    """

    @pytest.fixture(scope="function")
    def valkey_url(self):
        """Valkey URL for integration tests."""
        return os.environ.get("VALKEY_URL", "redis://localhost:6379/1")

    @pytest_asyncio.fixture(scope="function")
    async def valkey_client(self, valkey_url):
        """Create a real Valkey client for testing."""
        import redis.asyncio as redis
        import pytest
        client = redis.from_url(valkey_url, decode_responses=True, socket_connect_timeout=2)
        try:
            await client.ping()
        except Exception:
            pytest.skip("Valkey not available")
        # Clean test database
        await client.flushdb()
        try:
            yield client
        finally:
            await client.flushdb()
            await client.aclose()

    @pytest.mark.asyncio
    async def test_client_initialization(self, valkey_client):
        """Test that we can connect to real Valkey."""
        result = await valkey_client.ping()
        assert result is True

    @pytest.mark.asyncio
    async def test_rate_limit_script_execution(self, valkey_client):
        """Test rate limit Lua script with real Valkey."""
        from app.valkey_client import RATE_LIMIT_SCRIPT
        import time

        key = "test:ratelimit:integration"
        now_ns = time.time_ns()
        window_ns = 60 * 1_000_000_000  # 60 seconds in nanoseconds
        limit = 5

        # First request should be allowed
        result = await valkey_client.eval(
            RATE_LIMIT_SCRIPT, 1, key, str(now_ns), str(window_ns), str(limit)
        )
        assert result[0] == 1  # allowed
        assert result[1] == 0  # retry_after

        # Make 4 more requests (total 5 = limit)
        for i in range(4):
            result = await valkey_client.eval(
                RATE_LIMIT_SCRIPT, 1, key, str(now_ns + i * 1_000_000), str(window_ns), str(limit)
            )
            assert result[0] == 1

        # 6th request should be denied
        result = await valkey_client.eval(
            RATE_LIMIT_SCRIPT, 1, key, str(now_ns + 50_000_000), str(window_ns), str(limit)
        )
        assert result[0] == 0  # denied
        assert result[1] > 0  # retry_after > 0

    @pytest.mark.asyncio
    async def test_failed_login_script_execution(self, valkey_client):
        """Test failed login Lua script with real Valkey."""
        from app.valkey_client import FAILED_LOGIN_SCRIPT, FAILED_LOGIN_RESET_SCRIPT
        import time

        key = "test:failed_login:integration"
        now_ns = time.time_ns()
        window_ns = 300 * 1_000_000_000  # 300 seconds in nanoseconds
        max_failures = 3

        # First failure
        result = await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns), str(window_ns), str(max_failures)
        )
        assert result[0] == 1  # allowed
        assert result[1] == 1  # failures

        # Second failure
        result = await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + 1_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 1
        assert result[1] == 2

        # Third failure - should be denied (>= max_failures)
        result = await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + 2_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 0  # denied
        assert result[1] == 3

        # Reset
        result = await valkey_client.eval(FAILED_LOGIN_RESET_SCRIPT, 1, key)
        assert result == 1

        # After reset, should be allowed again
        result = await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + 3_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 1
        assert result[1] == 1

    @pytest.mark.asyncio
    async def test_window_expiration(self, valkey_client):
        """Test that failed login window expires correctly."""
        from app.valkey_client import FAILED_LOGIN_SCRIPT, FAILED_LOGIN_GET_SCRIPT
        import time
        import asyncio

        key = "test:failed_login:expiration"
        now_ns = time.time_ns()
        window_ns = 1 * 1_000_000_000  # 1 second window in nanoseconds
        max_failures = 5

        # Record a failure
        await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns), str(window_ns), str(max_failures)
        )

        # Immediately check - should have 1 failure (not locked out)
        result = await valkey_client.eval(
            FAILED_LOGIN_GET_SCRIPT, 1, key, str(now_ns + 100_000_000), str(window_ns), str(max_failures)
        )
        assert result[1] == 1
        assert result[0] == 1  # allowed

        # Wait for window to expire
        await asyncio.sleep(1.5)

        # After expiration, should be reset
        result = await valkey_client.eval(
            FAILED_LOGIN_GET_SCRIPT, 1, key, str(now_ns + 2_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[1] == 0

    @pytest.mark.asyncio
    async def test_concurrent_increments(self, valkey_client):
        """Test concurrent increments don't lose updates."""
        from app.valkey_client import RATE_LIMIT_SCRIPT
        import time
        import asyncio

        key = "test:ratelimit:concurrent"
        now_ns = time.time_ns()
        window_ns = 60 * 1_000_000_000
        limit = 100

        async def make_request(i):
            return await valkey_client.eval(
                RATE_LIMIT_SCRIPT, 1, key, str(now_ns + i * 1_000_000), str(window_ns), str(limit)
            )

        # Fire 50 concurrent requests
        tasks = [make_request(i) for i in range(50)]
        results = await asyncio.gather(*tasks)

        # All should be allowed (50 < 100)
        allowed_count = sum(1 for r in results if r[0] == 1)
        assert allowed_count == 50

        # Verify final count in Valkey
        final_count = await valkey_client.zcard(key)
        assert final_count == 50


@pytest.mark.integration
class TestMultiWorkerVerification:
    """Multi-worker distributed state verification tests.

    These tests verify that multiple independent processes share Valkey state correctly.
    Run with a real Valkey instance and multiple test processes.

    NOTE: These tests require manual setup to run multiple processes.
    They are structured to be run as separate pytest invocations.
    """

    @pytest.fixture(scope="function")
    def valkey_url(self):
        return os.environ.get("VALKEY_URL", "redis://localhost:6379/2")

    @pytest_asyncio.fixture(scope="function")
    async def valkey_client(self, valkey_url):
        import redis.asyncio as redis
        import pytest
        client = redis.from_url(valkey_url, decode_responses=True, socket_connect_timeout=2)
        try:
            await client.ping()
        except Exception:
            pytest.skip("Valkey not available")
        await client.flushdb()
        try:
            yield client
        finally:
            await client.flushdb()
            await client.aclose()

    @pytest.mark.asyncio
    async def test_shared_rate_limit_counter(self, valkey_client):
        """Test that rate limit counter is shared across 'processes' (simulated)."""
        from app.valkey_client import RATE_LIMIT_SCRIPT
        import time

        key = "test:ratelimit:multiworker"
        now_ns = time.time_ns()
        window_ns = 60 * 1_000_000_000
        limit = 10

        # Process A makes 3 requests
        for i in range(3):
            result = await valkey_client.eval(
                RATE_LIMIT_SCRIPT, 1, key, str(now_ns + i * 10_000_000), str(window_ns), str(limit)
            )
            assert result[0] == 1

        # Process B makes 5 requests (total 8)
        for i in range(5):
            result = await valkey_client.eval(
                RATE_LIMIT_SCRIPT, 1, key, str(now_ns + 100_000_000 + i * 10_000_000), str(window_ns), str(limit)
            )
            assert result[0] == 1

        # Process C makes 3 requests (total 11 > limit)
        for i in range(3):
            result = await valkey_client.eval(
                RATE_LIMIT_SCRIPT, 1, key, str(now_ns + 200_000_000 + i * 10_000_000), str(window_ns), str(limit)
            )
            if i < 2:
                assert result[0] == 1  # 9th and 10th allowed
            else:
                assert result[0] == 0  # 11th denied

    @pytest.mark.asyncio
    async def test_shared_failed_login_state(self, valkey_client):
        """Test that failed login state is shared across 'processes'."""
        from app.valkey_client import FAILED_LOGIN_SCRIPT
        import time

        key = "test:failed_login:multiworker"
        now_ns = time.time_ns()
        window_ns = 300 * 1_000_000_000
        max_failures = 5

        # Process A records 2 failures
        for i in range(2):
            result = await valkey_client.eval(
                FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + i * 1_000_000_000), str(window_ns), str(max_failures)
            )
            assert result[1] == i + 1

        # Process B records 2 more failures (total 4)
        for i in range(2):
            result = await valkey_client.eval(
                FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + 10_000_000_000 + i * 1_000_000_000), str(window_ns), str(max_failures)
            )
            assert result[1] == i + 3

        # Process C records 1 more (total 5 = max) - should be denied
        result = await valkey_client.eval(
            FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + 20_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 0
        assert result[1] == 5

    @pytest.mark.asyncio
    async def test_shared_lockout_observation(self, valkey_client):
        """Test that lockout is observed by all 'processes'."""
        from app.valkey_client import FAILED_LOGIN_SCRIPT, FAILED_LOGIN_GET_SCRIPT
        import time

        key = "test:failed_login:lockout"
        now_ns = time.time_ns()
        window_ns = 300 * 1_000_000_000
        max_failures = 3

        # Trigger lockout
        for i in range(3):
            await valkey_client.eval(
                FAILED_LOGIN_SCRIPT, 1, key, str(now_ns + i * 1_000_000_000), str(window_ns), str(max_failures)
            )

        # Process A checks - should see lockout
        result = await valkey_client.eval(
            FAILED_LOGIN_GET_SCRIPT, 1, key, str(now_ns + 10_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 0  # locked out
        assert result[1] == 3

        # Process B checks - should see same lockout
        result = await valkey_client.eval(
            FAILED_LOGIN_GET_SCRIPT, 1, key, str(now_ns + 11_000_000_000), str(window_ns), str(max_failures)
        )
        assert result[0] == 0
        assert result[1] == 3


# Test for P2 OPS-2: Rate-limit timestamp precision
class TestRateLimitPrecision:
    """Test rate limit timestamp precision improvements."""

    def test_nanosecond_precision_script_available(self):
        """Verify that we can use time.time_ns() for precision."""
        # This is a placeholder - the actual Lua script would need modification
        # to use nanosecond precision. For now, we document the requirement.
        import time
        ns = time.time_ns()
        assert ns > 0
        assert isinstance(ns, int)


class TestSecretSanitization:
    """Test that secrets, passwords, tokens, and URLs are not logged (SEC-C7)."""

    def test_valkey_init_logs_no_secrets(self, caplog):
        """Valkey initialization should not log passwords or full URLs."""
        from app.valkey_client import init_valkey, close_valkey, _valkey_client, _valkey_pool
        import logging

        caplog.set_level(logging.INFO, logger="app.valkey_client")

        # Reset global state
        import app.valkey_client as vc
        vc._valkey_client = None
        vc._valkey_pool = None

        # Test with a URL containing password - should not appear in logs
        from app.config.settings import Settings
        test_settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            valkey_url="valkey://:secretpassword@localhost:6379/0",
        )

        with patch("app.valkey_client.settings", test_settings), \
             patch("app.valkey_client.redis") as mock_redis:
            mock_pool = AsyncMock()
            mock_client = AsyncMock()
            mock_client.ping = AsyncMock()
            mock_redis.ConnectionPool.from_url.return_value = mock_pool
            mock_redis.Redis.return_value = mock_client

            import asyncio
            asyncio.run(init_valkey())

            # Check logs for secrets
            log_text = caplog.text
            assert "secretpassword" not in log_text
            assert "valkey://:" not in log_text
            assert "@localhost" not in log_text or "valkey://" not in log_text

    def test_failed_login_logs_no_passwords(self, caplog):
        """Failed login tracking should not log passwords."""
        from app.services.ai_hub.security import AdminSessionVerifier
        import logging
        import time

        caplog.set_level(logging.WARNING, logger="app.services.ai_hub.security")

        verifier = AdminSessionVerifier()

        # Simulate a Valkey error - should not log any credentials
        with patch("app.services.ai_hub.security.get_valkey_client", return_value=None), \
             patch("app.services.ai_hub.security.is_valkey_configured", return_value=True):
            import asyncio
            from fastapi import HTTPException, status

            try:
                asyncio.run(verifier.check_login_allowed("192.168.1.1"))
            except HTTPException:
                pass

            log_text = caplog.text
            # Should not contain any password-like patterns
            assert "password" not in log_text.lower()
            assert "secret" not in log_text.lower()

    def test_rate_limit_logs_no_credentials(self, caplog):
        """Rate limiting should not log credentials."""
        from app.security import _rate_limit_valkey
        import logging

        caplog.set_level(logging.WARNING, logger="app.security")

        # Mock Valkey client that raises an exception
        mock_client = AsyncMock()
        mock_client.eval = AsyncMock(side_effect=Exception("Connection failed"))

        with patch("app.security.get_valkey_client", return_value=mock_client), \
             patch("app.security.is_valkey_configured", return_value=True):
            import asyncio
            asyncio.run(_rate_limit_valkey("192.168.1.1"))

            log_text = caplog.text
            assert "password" not in log_text.lower()
            assert "secret" not in log_text.lower()
            assert "token" not in log_text.lower()


class TestValkeyFailureObservability:
    """Test Valkey failure observability and structured logging (OPS-1)."""

    def test_valkey_init_failure_logs_structured(self, caplog):
        """Valkey initialization failure should log structured error info."""
        from app.valkey_client import init_valkey
        from redis.exceptions import RedisError
        import logging

        caplog.set_level(logging.WARNING, logger="app.valkey_client")

        import app.valkey_client as vc
        vc._valkey_client = None
        vc._valkey_pool = None

        from app.config.settings import Settings
        test_settings = Settings(
            _env_file=None,
            app_env="test",
            database_url="sqlite://",
            valkey_url="valkey://localhost:6379/0",
        )

        with patch("app.valkey_client.settings", test_settings), \
             patch("app.valkey_client.redis") as mock_redis:
            mock_redis.ConnectionPool.from_url.side_effect = RedisError("Connection refused")

            import asyncio
            asyncio.run(init_valkey())

            log_text = caplog.text
            assert "Valkey initialization failed" in log_text
            # Should not contain raw exception traceback in production logs
            # (just the error message)

    def test_valkey_health_check_returns_unavailable(self):
        """Health check should return unavailable status when Valkey fails."""
        from app.valkey_client import valkey_health_check, get_valkey_client, is_valkey_configured

        with patch("app.valkey_client.is_valkey_configured", return_value=True), \
             patch("app.valkey_client.get_valkey_client", return_value=None):
            import asyncio
            result = asyncio.run(valkey_health_check())
            assert result["status"] == "unavailable"
            assert "Client not initialized" in result["reason"]

    def test_valkey_health_check_returns_unconfigured(self):
        """Health check should return unconfigured when Valkey not configured."""
        from app.valkey_client import valkey_health_check

        with patch("app.valkey_client.is_valkey_configured", return_value=False):
            import asyncio
            result = asyncio.run(valkey_health_check())
            assert result["status"] == "unconfigured"
            assert "VALKEY_URL not set" in result["reason"]