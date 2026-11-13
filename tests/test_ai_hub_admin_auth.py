import pytest
from fastapi import HTTPException
from sqlalchemy import create_engine

from app.config.settings import Settings
from app.database.session import get_db
from app.main import create_app, validate_production_settings
from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership
from app.services.ai_hub.security import AdminSessionVerifier, AuthenticatedIdentity
from app.services.system_users import create_admin_user


def test_ai_hub_login_is_available_only_at_the_canonical_route(client):
    legacy = client.post(
        "/api/ai-hub/auth/login",
        json={"username": "admin", "password": "Strong-Password-For-Test!77"},
    )
    assert legacy.status_code == 404

    canonical = client.post(
        "/api/auth/login",
        json={"username": "admin", "password": "Strong-Password-For-Test!77"},
    )
    assert canonical.status_code == 401


def test_production_starts_with_database_admin_sessions():
    production = Settings(
        _env_file=None,
        app_env="production",
        database_url_production="postgresql://db.example/app",
        trusted_hosts="api.example.com",
        cors_origins="https://app.example.com",
    )
    validate_production_settings(production)
    app = create_app(production, create_engine("sqlite://"))
    assert isinstance(app.state.ai_hub_identity_verifier, AdminSessionVerifier)


def test_development_uses_database_admin_sessions_without_password_env():
    development = Settings(_env_file=None, app_env="development", database_url="sqlite://")
    app = create_app(development, create_engine("sqlite://"))
    assert isinstance(app.state.ai_hub_identity_verifier, AdminSessionVerifier)


def test_seeded_admin_logs_in_and_receives_admin_bearer_session(client):
    client.app.state.settings.app_env = "production"
    verifier = AdminSessionVerifier(session_factory=client.app.state.auth_session_factory)
    client.app.state.auth_session_verifier = verifier
    client.app.state.ai_hub_identity_verifier = verifier
    db = next(client.app.dependency_overrides[get_db]())
    try:
        create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
    finally:
        db.close()

    response = client.post(
        "/api/auth/login",
        json={"username": "admin", "password": "OakRiver!72Cobalt_Sun"},
    )
    assert response.status_code == 200
    assert "secure" in response.headers["set-cookie"].lower()
    assert "samesite=none" in response.headers["set-cookie"].lower()
    token = response.json()["access_token"]
    assert response.json()["workspace_id"] > 0
    headers = {"Authorization": f"Bearer {token}"}
    identity = client.get("/api/ai-hub/auth/me", headers=headers)
    assert identity.status_code == 200
    assert identity.json()["issuer"] == "db://system-users"
    assert "admin" in identity.json()["roles"]

    db = next(client.app.dependency_overrides[get_db]())
    try:
        workspace = db.query(Workspace).filter_by(slug="ai-hub-admin").one()
        subject = identity.json()["subject"]
        identity_row = db.query(UserIdentity).filter_by(issuer="db://system-users", subject=subject).one()
        membership = db.query(WorkspaceMembership).filter_by(
            workspace_id=workspace.id,
            user_identity_id=identity_row.id,
        ).one()
        assert membership.role == "owner"
    finally:
        db.close()

    assert client.post("/api/ai-hub/auth/logout", headers=headers).status_code == 204
    assert client.get("/api/ai-hub/auth/me", headers=headers).status_code == 401


def test_database_admin_login_rejects_wrong_password(client):
    verifier = AdminSessionVerifier(
        session_factory=client.app.state.auth_session_factory
    )
    client.app.state.auth_session_verifier = verifier
    client.app.state.ai_hub_identity_verifier = verifier
    db = next(client.app.dependency_overrides[get_db]())
    try:
        create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
    finally:
        db.close()
    response = client.post(
        "/api/auth/login",
        json={"username": "admin", "password": "wrong-password"},
    )
    assert response.status_code == 401


@pytest.mark.asyncio
async def test_admin_session_issue_does_not_mask_unexpected_storage_errors(monkeypatch):
    verifier = AdminSessionVerifier()

    async def no_op(client_key):
        return None

    monkeypatch.setattr(verifier, "check_login_allowed", no_op)
    monkeypatch.setattr(verifier, "reset_failed_login", no_op)

    class FailingSession:
        def __enter__(self):
            return self

        def __exit__(self, exc_type, exc_value, traceback):
            return False

        def add(self, record):
            return None

        def commit(self):
            raise RuntimeError("unexpected storage implementation error")

    with pytest.raises(RuntimeError, match="unexpected storage implementation error"):
        await verifier.issue(
            AuthenticatedIdentity(issuer="test", subject="admin"),
            "192.0.2.15",
            session_factory=FailingSession,
        )


def test_admin_dependency_rejects_non_admin_identity(client):
    class MemberVerifier:
        def verify(self, token, request):
            return AuthenticatedIdentity(issuer="issuer", subject="member", roles=("member",))

    client.app.state.ai_hub_identity_verifier = MemberVerifier()
    response = client.get(
        "/api/ai-hub/activity?workspace_id=1",
        headers={"Authorization": "Bearer member-token"},
    )
    assert response.status_code == 403
    assert response.json()["detail"] == "AI Hub admin access required"


@pytest.mark.asyncio
async def test_admin_session_rate_limits_repeated_failed_logins():
    from sqlalchemy.orm import sessionmaker
    from sqlalchemy.pool import StaticPool

    from app.database.session import Base

    engine = create_engine(
        "sqlite://",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    Base.metadata.create_all(bind=engine)
    session_factory = sessionmaker(bind=engine, autoflush=False, autocommit=False)
    try:
        verifier = AdminSessionVerifier(session_factory=session_factory)
        for _ in range(10):
            await verifier.record_failed_login("192.0.2.15")
        try:
            await verifier.check_login_allowed("192.0.2.15")
        except HTTPException as exc:
            assert exc.status_code == 429
        else:
            raise AssertionError("Repeated failed logins were not rate-limited")
    finally:
        Base.metadata.drop_all(bind=engine)
        engine.dispose()
