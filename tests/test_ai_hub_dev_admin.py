from app.config.settings import Settings
from app.database.session import get_db
from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership
from app.main import validate_production_settings
from app.services.ai_hub.security import AuthenticatedIdentity, DevAdminTokenVerifier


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


def test_production_rejects_dev_admin_configuration():
    production = Settings(
        _env_file=None,
        app_env="production",
        database_url="postgresql://db.example/app",
        trusted_hosts="api.example.com",
        cors_origins="https://app.example.com",
        ai_hub_dev_admin_enabled=True,
        ai_hub_dev_admin_password="ProductionOnly!58River#Harbor",
    )
    try:
        validate_production_settings(production)
    except RuntimeError as exc:
        assert str(exc) == "Production cannot enable AI_HUB_DEV_ADMIN_ENABLED"
    else:
        raise AssertionError("Production accepted development admin login")
