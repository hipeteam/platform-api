from sqlalchemy.exc import OperationalError

from app.database.session import get_db
from app.models.ai_hub.identity import AdminSession
from app.services import auth_service
from app.services.ai_hub.security import AdminSessionVerifier
from app.services.system_users import create_admin_user


def test_canonical_login_and_retired_routes(client):
    register_body = {
        "username": "authuser",
        "email": "authuser@example.com",
        "display_name": "Auth User",
        "password": "ValidPassword123",
    }
    # Register via anima/accounts (the registration entry point)
    reg_res = client.post("/api/anima/accounts/register", json=register_body)
    assert reg_res.status_code == 201
    token = reg_res.json()["token"]

    login_res = client.post("/api/auth/login", json={"username": "authuser", "password": "ValidPassword123"})
    assert login_res.status_code == 200
    assert login_res.json()["player"]["username"] == "authuser"
    assert login_res.json()["access_token"] == login_res.json()["token"]
    assert login_res.json()["workspace_id"] is None

    identifier_login = client.post(
        "/api/auth/login",
        json={"identifier": "authuser", "password": "ValidPassword123"},
    )
    assert identifier_login.status_code == 200
    assert identifier_login.json()["player"]["username"] == "authuser"

    # Test /api/auth/me
    me_res = client.get("/api/auth/me", headers={"Authorization": f"Bearer {token}"})
    assert me_res.status_code == 200
    assert me_res.json()["username"] == "authuser"

    for old_path in (
        "/api/accounts/login",
        "/api/anima/accounts/login",
        "/api/ai-hub/auth/login",
    ):
        response = client.post(old_path, json={"username": "authuser", "password": "ValidPassword123"})
        assert response.status_code == 404


def test_login_database_lookup_failure_returns_service_unavailable(client, monkeypatch):
    def fail_lookup(db, identifier):
        raise OperationalError("SELECT users", {}, RuntimeError("schema mismatch"))

    monkeypatch.setattr(auth_service, "find_user_by_identifier", fail_lookup)
    response = client.post(
        "/api/auth/login",
        json={"username": "admin", "password": "ValidPassword123"},
        headers={"X-Request-ID": "login-db-failure"},
    )

    assert response.status_code == 503
    assert response.headers["X-Request-ID"] == "login-db-failure"


def test_admin_workspace_database_failure_returns_503_and_revokes_session(client, monkeypatch):
    verifier = AdminSessionVerifier(session_factory=client.app.state.auth_session_factory)
    client.app.state.auth_session_verifier = verifier
    client.app.state.ai_hub_identity_verifier = verifier
    db = next(client.app.dependency_overrides[get_db]())
    try:
        create_admin_user(db, "admin", "OakRiver!72Cobalt_Sun")
    finally:
        db.close()

    def fail_workspace(*args, **kwargs):
        raise OperationalError("SELECT workspaces", {}, RuntimeError("schema mismatch"))

    monkeypatch.setattr("app.routes.auth.ensure_admin_workspace", fail_workspace)
    response = client.post(
        "/api/auth/login",
        json={"username": "admin", "password": "OakRiver!72Cobalt_Sun"},
    )

    assert response.status_code == 503
    with client.app.state.auth_session_factory() as session:
        saved_session = session.query(AdminSession).one()
        assert saved_session.revoked is True
