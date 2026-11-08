from app.config.settings import Settings
from app.database.session import get_db
from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership
from app.main import create_app, validate_production_settings
from app.services.ai_hub.security import AdminPasswordTokenVerifier, AdminSessionVerifier, AuthenticatedIdentity, DevAdminTokenVerifier
from app.services.system_users import create_admin_user
from sqlalchemy import create_engine


def test_dev_admin_login_is_disabled_by_default(client):
    response = client.post(
        "/api/ai-hub/auth/dev-login",
        json={"username": "admin", "password": "local-only"},
    )
    assert response.status_code == 404


def test_dev_admin_login_bootstraps_owner_workspace_and_token(client):
    client.app.state.ai_hub_identity_verifier = DevAdminTokenVerifier("admin", "local-only")

    response = client.post(
        "/api/ai-hub/auth/dev-login",
        json={"username": "admin", "password": "local-only"},
    )

    assert response.status_code == 200
    payload = response.json()
    assert payload["workspace_id"] > 0
    auth_response = client.get(
        "/api/ai-hub/auth/me",
        headers={"Authorization": f"Bearer {payload['access_token']}"},
    )
    assert auth_response.status_code == 200
    assert "admin" in auth_response.json()["roles"]
    assert client.get(
        f"/api/ai-hub/accounts?workspace_id={payload['workspace_id']}",
        headers={"Authorization": f"Bearer {payload['access_token']}"},
    ).status_code == 200

    db = next(client.app.dependency_overrides[get_db]())
    try:
        workspace = db.query(Workspace).filter(Workspace.id == payload["workspace_id"]).one()
        identity = db.query(UserIdentity).filter(UserIdentity.issuer == "dev://ai-hub", UserIdentity.subject == "dev-admin").one()
        membership = db.query(WorkspaceMembership).filter_by(workspace_id=workspace.id, user_identity_id=identity.id).one()
        assert membership.role == "owner"
    finally:
        db.close()


def test_dev_admin_login_rejects_invalid_password(client):
    client.app.state.ai_hub_identity_verifier = DevAdminTokenVerifier("admin", "local-only")
    response = client.post(
        "/api/ai-hub/auth/dev-login",
        json={"username": "admin", "password": "wrong"},
    )
    assert response.status_code == 401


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


def test_production_ignores_local_dev_admin_and_uses_database_sessions():
    production = Settings(
        _env_file=None,
        app_env="production",
        database_url="postgresql://db.example/app",
        trusted_hosts="api.example.com",
        cors_origins="https://app.example.com",
        ai_hub_dev_admin_enabled=True,
        ai_hub_dev_admin_password="ProductionOnly!58River#Harbor",
    )
    validate_production_settings(production)
    app = create_app(production, create_engine("sqlite://"))
    assert isinstance(app.state.ai_hub_identity_verifier, AdminSessionVerifier)


def test_development_uses_database_admin_without_dev_env_credentials():
    development = Settings(_env_file=None, app_env="development", database_url="sqlite://")
    app = create_app(development, create_engine("sqlite://"))
    assert isinstance(app.state.ai_hub_identity_verifier, AdminSessionVerifier)


def test_development_uses_database_admin_when_dev_password_is_not_configured():
    development = Settings(_env_file=None, app_env="development", database_url="sqlite://")
    app = create_app(development, create_engine("sqlite://"))
    assert isinstance(app.state.ai_hub_identity_verifier, AdminSessionVerifier)


def test_admin_seeder_rejects_common_password(client):
    db = next(client.app.dependency_overrides[get_db]())
    try:
        try:
            create_admin_user(db, "admin", "Admin123456789!")
        except ValueError as exc:
            assert "commonly used password" in str(exc)
        else:
            raise AssertionError("Seeder accepted a common admin password")
    finally:
        db.close()


def test_admin_verifier_limits_repeated_failed_logins():
    verifier = AdminPasswordTokenVerifier("admin", "Strong-Unique-Password!77")
    for _ in range(10):
        try:
            verifier.issue("admin", "wrong", "192.0.2.15")
        except Exception as exc:
            assert getattr(exc, "status_code", None) == 401
        else:
            raise AssertionError("Invalid admin password was accepted")
    try:
        verifier.issue("admin", "Strong-Unique-Password!77", "192.0.2.15")
    except Exception as exc:
        assert getattr(exc, "status_code", None) == 429
    else:
        raise AssertionError("Repeated failed logins were not rate-limited")


def test_configured_production_admin_can_login_and_use_bearer_session(client):
    client.app.state.settings.app_env = "production"
    verifier = AdminSessionVerifier()
    client.app.state.ai_hub_identity_verifier = verifier
    db = next(client.app.dependency_overrides[get_db]())
    try:
        create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
    finally:
        db.close()
    response = client.post(
        "/api/ai-hub/auth/login",
        json={"username": "admin", "password": "OakRiver!72Cobalt_Sun"},
    )
    assert response.status_code == 200
    assert "secure" in response.headers["set-cookie"].lower()
    assert "samesite=none" in response.headers["set-cookie"].lower()
    token = response.json()["access_token"]
    headers = {"Authorization": f"Bearer {token}"}
    identity = client.get("/api/ai-hub/auth/me", headers=headers)
    assert identity.status_code == 200
    assert identity.json()["issuer"] == "db://system-users"
    assert "admin" in identity.json()["roles"]
    assert client.post("/api/ai-hub/auth/logout", headers=headers).status_code == 204
    assert client.get("/api/ai-hub/auth/me", headers=headers).status_code == 401
