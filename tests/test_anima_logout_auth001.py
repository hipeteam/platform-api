import asyncio
import hashlib

from fastapi import HTTPException
from fastapi.testclient import TestClient

from app.models.ai_hub.identity import AdminSession
from app.services.ai_hub.security import AdminSessionVerifier


def _register(client: TestClient, username: str, email: str):
    response = client.post(
        "/api/anima/accounts/register",
        json={
            "username": username,
            "email": email,
            "display_name": username.title(),
            "password": "secret123",
        },
    )
    assert response.status_code == 201
    data = response.json()
    return data["token"], data["player"]["id"]


def _token_hash(token: str) -> str:
    return hashlib.sha256(token.encode("utf-8")).hexdigest()


def _session_row(client: TestClient, token: str):
    db = client.app.state.auth_session_factory()
    try:
        return (
            db.query(AdminSession)
            .filter(AdminSession.token_hash == _token_hash(token))
            .one_or_none()
        )
    finally:
        db.close()


def _db_failure_factory(client: TestClient):
    def factory():
        db = client.app.state.auth_session_factory()

        class BrokenQuery:
            def filter(self, *args, **kwargs):
                return self

            def first(self):
                raise RuntimeError("db unavailable")

            def one_or_none(self):
                raise RuntimeError("db unavailable")

        class BrokenSession:
            def query(self, *args, **kwargs):
                return BrokenQuery()

            def add(self, *args, **kwargs):
                return None

            def commit(self):
                raise RuntimeError("db unavailable")

            def close(self):
                db.close()

            def __enter__(self):
                return self

            def __exit__(self, exc_type, exc, tb):
                db.close()
                return False

        return BrokenSession()

    return factory


def test_auth_logout_revokes_persisted_session_and_invalidates_token(client: TestClient) -> None:
    token, _player_id = _register(client, "logout_ok", "logout_ok@example.com")
    headers = {"Authorization": f"Bearer {token}"}

    assert client.get("/api/anima/accounts/me", headers=headers).status_code == 200
    row = _session_row(client, token)
    assert row is not None
    assert row.revoked is False

    response = client.post("/api/auth/logout", headers=headers)

    assert response.status_code == 204
    assert response.content == b""
    revoked_row = _session_row(client, token)
    assert revoked_row is not None
    assert revoked_row.revoked is True
    assert client.get("/api/anima/accounts/me", headers=headers).status_code == 401

    set_cookie = response.headers.get("set-cookie", "").lower()
    assert "devnexus_session=" in set_cookie
    assert "max-age=0" in set_cookie or "expires=" in set_cookie


def test_auth_logout_awaits_revocation_before_cookie_deletion(client: TestClient) -> None:
    token, _player_id = _register(client, "logout_order", "logout_order@example.com")
    verifier = client.app.state.auth_session_verifier
    assert isinstance(verifier, AdminSessionVerifier)

    events: list[str] = []
    original_revoke = verifier.revoke

    async def instrumented_revoke(revoke_token, request=None, session_factory=None):
        events.append("revoke_start")
        await original_revoke(revoke_token, request, session_factory)
        events.append("revoke_end")

    verifier.revoke = instrumented_revoke  # type: ignore[assignment]
    try:
        import app.routes.anima_accounts as anima_accounts

        original_delete = anima_accounts.delete_session_cookies

        def instrumented_delete(response, request):
            events.append("delete_cookies")
            return original_delete(response, request)

        anima_accounts.delete_session_cookies = instrumented_delete
        try:
            response = client.post("/api/auth/logout", headers={"Authorization": f"Bearer {token}"})
        finally:
            anima_accounts.delete_session_cookies = original_delete
    finally:
        verifier.revoke = original_revoke  # type: ignore[assignment]

    assert response.status_code == 204
    assert events == ["revoke_start", "revoke_end", "delete_cookies"]
    assert _session_row(client, token).revoked is True


def test_auth_logout_missing_token_returns_204_and_clears_cookies(client: TestClient) -> None:
    response = client.post("/api/auth/logout")

    assert response.status_code == 204
    assert response.content == b""
    set_cookie = response.headers.get("set-cookie", "").lower()
    assert "devnexus_session=" in set_cookie


def test_auth_logout_repeated_revoked_token_follows_verifier_contract(client: TestClient) -> None:
    token, _player_id = _register(client, "logout_repeat", "logout_repeat@example.com")
    headers = {"Authorization": f"Bearer {token}"}

    first = client.post("/api/auth/logout", headers=headers)
    assert first.status_code == 204
    assert _session_row(client, token).revoked is True

    second = client.post("/api/auth/logout", headers=headers)
    # Revoke verifies the presented token before revoking when request is provided.
    # Awaiting the previously-unawaited revocation makes the existing verifier
    # contract observable: an already-revoked presented token is rejected (401),
    # matching async AI Hub/Love Lab revoke paths. Cookie deletion behavior for
    # this error path is governed by existing response handling.
    assert second.status_code == 401
    assert _session_row(client, token).revoked is True


def test_auth_logout_rejects_presented_expired_or_invalid_session_contract(client: TestClient) -> None:
    token, _player_id = _register(client, "logout_invalid", "logout_invalid@example.com")
    db = client.app.state.auth_session_factory()
    try:
        row = db.query(AdminSession).filter(AdminSession.token_hash == _token_hash(token)).one()
        from datetime import datetime, timedelta, timezone

        row.expires_at = datetime.now(timezone.utc) - timedelta(seconds=5)
        db.commit()
    finally:
        db.close()

    expired = client.post("/api/auth/logout", headers={"Authorization": f"Bearer {token}"})
    assert expired.status_code == 401

    invalid = client.post("/api/auth/logout", headers={"Authorization": "Bearer not-a-valid-session-token"})
    assert invalid.status_code == 401


def test_auth_logout_surfaces_revocation_database_failure(client: TestClient) -> None:
    token, _player_id = _register(client, "logout_dbfail", "logout_dbfail@example.com")
    verifier = client.app.state.auth_session_verifier
    assert isinstance(verifier, AdminSessionVerifier)

    original_factory = verifier._session_factory
    original_app_factory = client.app.state.auth_session_factory
    broken_factory = _db_failure_factory(client)
    verifier._session_factory = broken_factory
    client.app.state.auth_session_factory = broken_factory
    try:
        response = client.post("/api/auth/logout", headers={"Authorization": f"Bearer {token}"})
    finally:
        verifier._session_factory = original_factory
        client.app.state.auth_session_factory = original_app_factory

    assert response.status_code == 503
    assert response.json()["detail"] == "Authentication service is unavailable"


def test_auth_logout_revokes_only_presented_session(client: TestClient) -> None:
    token_a, _id_a = _register(client, "logout_a", "logout_a@example.com")
    token_b, _id_b = _register(client, "logout_b", "logout_b@example.com")

    response = client.post("/api/auth/logout", headers={"Authorization": f"Bearer {token_a}"})
    assert response.status_code == 204

    assert client.get("/api/anima/accounts/me", headers={"Authorization": f"Bearer {token_a}"}).status_code == 401
    assert client.get("/api/anima/accounts/me", headers={"Authorization": f"Bearer {token_b}"}).status_code == 200
    assert _session_row(client, token_a).revoked is True
    assert _session_row(client, token_b).revoked is False


def test_auth_logout_cannot_revoke_other_users_session_without_token(client: TestClient) -> None:
    token_a, _id_a = _register(client, "logout_sec_a", "logout_sec_a@example.com")
    token_b, _id_b = _register(client, "logout_sec_b", "logout_sec_b@example.com")

    # Endpoint revokes only the presented bearer/cookie token; possessing A does not revoke B.
    response = client.post("/api/auth/logout", headers={"Authorization": f"Bearer {token_a}"})
    assert response.status_code == 204

    other = client.get("/api/anima/accounts/me", headers={"Authorization": f"Bearer {token_b}"})
    assert other.status_code == 200
    assert other.json()["username"] == "logout_sec_b"
    assert _session_row(client, token_b).revoked is False
