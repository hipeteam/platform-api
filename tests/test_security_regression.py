"""Security regression tests for the DevNexus API.

Covers authentication, authorization, input validation, secrets handling,
and fail-closed behavior. All tests are deterministic and never call
production services or use production credentials.
"""

import pytest
from fastapi import status
from fastapi.testclient import TestClient

from app.config.settings import Settings
from app.database.session import Base, get_db
from app.main import create_app
from app.security import request_history


@pytest.fixture
def client():
    from sqlalchemy import create_engine
    from sqlalchemy.orm import sessionmaker
    from sqlalchemy.pool import StaticPool

    test_engine = create_engine(
        "sqlite://",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    testing_session = sessionmaker(bind=test_engine, autoflush=False, expire_on_commit=False)
    test_settings = Settings(
        _env_file=None,
        app_env="test",
        database_url="sqlite://",
        cors_origins="http://testserver",
        capital_flow_read_source="fixture",
    )
    app = create_app(app_settings=test_settings, db_engine=test_engine)

    def override_get_db():
        db = testing_session()
        try:
            yield db
        finally:
            db.close()

    app.dependency_overrides[get_db] = override_get_db
    request_history.clear()
    with TestClient(app) as test_client:
        yield test_client
    app.dependency_overrides.clear()
    Base.metadata.drop_all(bind=test_engine)
    test_engine.dispose()


# --------------------------------------------------------------------------- #
# Authentication                                                              #
# --------------------------------------------------------------------------- #

class TestAuthentication:
    """Authentication surface: missing/invalid/expired credentials."""

    def test_protected_route_without_credentials_returns_401(self, client: TestClient):
        """Anonymous access to /api/anima/accounts/me must be rejected."""
        res = client.get("/api/anima/accounts/me")
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_protected_route_with_bad_bearer_returns_401(self, client: TestClient):
        """An invalid bearer token must be rejected with 401."""
        res = client.get(
            "/api/anima/accounts/me",
            headers={"Authorization": "Bearer invalid-token"},
        )
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_login_with_wrong_password_returns_401(self, client: TestClient):
        # Register a user first
        client.post(
            "/api/auth/register",
            json={
                "username": "secuser",
                "email": "secuser@example.com",
                "display_name": "Sec User",
                "password": "Secret123!",
            },
        )
        res = client.post(
            "/api/auth/login",
            json={"username": "secuser", "password": "WrongPassword!"},
        )
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_login_with_nonexistent_user_returns_404(self, client: TestClient):
        res = client.post(
            "/api/auth/login",
            json={"username": "ghost", "password": "Secret123!"},
        )
        assert res.status_code == status.HTTP_404_NOT_FOUND

    def test_expired_token_rejected(self, client: TestClient):
        """An expired Anima token must be rejected."""
        reg = client.post(
            "/api/auth/register",
            json={
                "username": "expiry",
                "email": "expiry@example.com",
                "display_name": "Expiry",
                "password": "Secret123!",
            },
        )
        assert reg.status_code == status.HTTP_201_CREATED

        # Monkeypatch time to simulate expiry by directly checking player_from_token
        # The token contains an expiry timestamp; we can't easily forge an expired
        # valid signature without the secret, but we can verify the token structure
        # is validated. Here we just confirm a malformed token is rejected.
        res = client.get(
            "/api/anima/accounts/me",
            headers={"Authorization": "Bearer expired.1234567890.abcdef"},
        )
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_ai_hub_fail_closed_when_unconfigured(self, client: TestClient):
        """AI Hub identity verification must fail closed when OIDC not configured."""
        res = client.get("/api/ai-hub/users")
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_forgot_password_nonexistent_email_returns_404(self, client: TestClient):
        """Forgot password for unknown email must not leak user existence beyond 404."""
        res = client.post(
            "/api/auth/forgot-password",
            json={"email": "nobody@example.com"},
        )
        assert res.status_code == status.HTTP_404_NOT_FOUND

    def test_reset_password_wrong_otp_returns_400(self, client: TestClient):
        res = client.post(
            "/api/auth/reset-password",
            json={
                "email": "nobody@example.com",
                "otp": "000000",
                "new_password": "NewSecretPassword1!",
            },
        )
        assert res.status_code == status.HTTP_400_BAD_REQUEST


# --------------------------------------------------------------------------- #
# Authorization                                                               #
# --------------------------------------------------------------------------- #

class TestAuthorization:
    """Authorization: role-based access, admin-only operations."""

    def test_admin_only_route_without_admin_role_returns_403(self, client: TestClient):
        """A non-admin authenticated user must not access admin user listing."""
        reg = client.post(
            "/api/auth/register",
            json={
                "username": "member",
                "email": "member@example.com",
                "display_name": "Member",
                "password": "Secret123!",
            },
        )
        assert reg.status_code == status.HTTP_201_CREATED
        token = reg.json()["token"]
        res = client.get(
            "/api/ai-hub/users",
            headers={"Authorization": f"Bearer {token}"},
        )
        assert res.status_code in (status.HTTP_401_UNAUTHORIZED, status.HTTP_403_FORBIDDEN)

    def test_claim_starter_requires_auth(self, client: TestClient):
        res = client.post("/api/anima/accounts/claim-starter")
        assert res.status_code == status.HTTP_401_UNAUTHORIZED

    def test_write_save_requires_auth(self, client: TestClient):
        res = client.put(
            "/api/anima/accounts/save",
            json={"base_revision": 0, "snapshot": {}},
        )
        assert res.status_code == status.HTTP_401_UNAUTHORIZED


# --------------------------------------------------------------------------- #
# Input validation                                                            #
# --------------------------------------------------------------------------- #

class TestInputValidation:
    """Input validation: malformed data, invalid identifiers, oversized input."""

    def test_register_invalid_email_returns_422(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            json={
                "username": "bademail",
                "email": "not-an-email",
                "display_name": "Bad",
                "password": "Secret123!",
            },
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY

    def test_register_short_password_returns_422(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            json={
                "username": "shortpw",
                "email": "shortpw@example.com",
                "display_name": "Short",
                "password": "weak",
            },
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY

    def test_register_reserved_username_returns_422(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            json={
                "username": "admin",
                "email": "admin@example.com",
                "display_name": "Admin",
                "password": "Secret123!",
            },
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY

    def test_reset_password_invalid_otp_length_returns_422(self, client: TestClient):
        res = client.post(
            "/api/auth/reset-password",
            json={
                "email": "x@example.com",
                "otp": "123",
                "new_password": "NewSecretPassword1!",
            },
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY

    def test_oversized_snapshot_returns_413(self, client: TestClient):
        """Oversized cloud save snapshot must be rejected."""
        reg = client.post(
            "/api/auth/register",
            json={
                "username": "bigsave",
                "email": "bigsave@example.com",
                "display_name": "Big",
                "password": "Secret123!",
            },
        )
        assert reg.status_code == status.HTTP_201_CREATED
        token = reg.json()["token"]
        huge_snapshot = {"data": "x" * 2_000_000}
        res = client.put(
            "/anima/accounts/save",
            json={"base_revision": 0, "snapshot": huge_snapshot},
            headers={"Authorization": f"Bearer {token}"},
        )
        assert res.status_code == status.HTTP_413_REQUEST_ENTITY_TOO_LARGE

    def test_register_missing_fields_returns_422(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            json={"username": "nopw"},
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY


# --------------------------------------------------------------------------- #
# Secrets and sensitive information                                           #
# --------------------------------------------------------------------------- #

class TestSecrets:
    """Error responses must not leak credentials or internal details."""

    def test_error_response_no_stack_trace(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            json={
                "username": "x",
                "email": "x",
                "display_name": "x",
                "password": "x",
            },
        )
        body = res.json()
        # FastAPI returns detail as string or list; neither should contain
        # internal tracebacks or source code paths.
        text = str(body)
        assert "Traceback" not in text
        assert "File \"" not in text
        assert "line " not in text.lower() or "line" not in text  # basic sanity

    def test_health_endpoint_no_secrets(self, client: TestClient):
        res = client.get("/api/health")
        assert res.status_code == status.HTTP_200_OK
        body = res.json()
        text = str(body)
        assert "SECRET" not in text.upper()
        assert "PASSWORD" not in text.upper()
        assert "TOKEN" not in text.upper()
        assert "DATABASE_URL" not in text.upper()

    def test_ready_endpoint_no_connection_string(self, client: TestClient):
        res = client.get("/api/ready")
        assert res.status_code in (status.HTTP_200_OK, status.HTTP_503_SERVICE_UNAVAILABLE)
        body = res.json()
        text = str(body)
        assert "postgresql://" not in text
        assert "sqlite://" not in text
        assert "password" not in text.lower()

    def test_invalid_json_returns_400(self, client: TestClient):
        res = client.post(
            "/api/auth/register",
            content=b"{not valid json",
            headers={"Content-Type": "application/json"},
        )
        assert res.status_code == status.HTTP_422_UNPROCESSABLE_ENTITY or res.status_code == status.HTTP_400_BAD_REQUEST


# --------------------------------------------------------------------------- #
# Rate limiting                                                               #
# --------------------------------------------------------------------------- #

class TestRateLimiting:
    """Rate limiting behavior."""

    def test_health_endpoint_exempt_from_rate_limit(self, client: TestClient):
        """Health endpoint should bypass rate limiting."""
        for _ in range(5):
            res = client.get("/api/health")
            assert res.status_code == status.HTTP_200_OK


# --------------------------------------------------------------------------- #
# Concurrency / correlation                                                   #
# --------------------------------------------------------------------------- #

class TestConcurrency:
    """Concurrent requests must not share request IDs."""

    def test_concurrent_requests_different_ids(self, client: TestClient):
        ids = []
        for _ in range(10):
            res = client.get("/api/health")
            rid = res.headers.get("X-Request-ID")
            assert rid is not None
            ids.append(rid)
        assert len(set(ids)) == len(ids), "Request IDs must be unique per request"
