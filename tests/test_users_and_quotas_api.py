import pytest
from app.database.session import get_db
from app.models.system_user import Role, SystemUser
from app.models.anima_account import AnimaPlayer
from app.models.ai_hub import UserQuotaAgent, UserQuotaRecord
from app.services.ai_hub.security import AdminSessionVerifier, AuthenticatedIdentity
from app.services.system_users import create_admin_user


def _configure_admin_session_verifier(client):
    verifier = AdminSessionVerifier(session_factory=client.app.state.auth_session_factory)
    client.app.state.ai_hub_identity_verifier = verifier
    return verifier


def _ensure_admin_user(db):
    admin = db.query(SystemUser).filter_by(username="admin").one_or_none()
    if admin is None:
        admin = SystemUser(
            username="admin",
            email="admin@devnexus.local",
            display_name="Admin",
            password_hash="dummy",
            role="admin",
            is_active=True,
        )
        db.add(admin)
        db.commit()
        db.refresh(admin)
    return admin


@pytest.mark.asyncio
async def test_ai_hub_roles_endpoint(client):
    verifier = _configure_admin_session_verifier(client)
    db = next(client.app.dependency_overrides[get_db]())
    try:
        # Ensure default roles exist in test DB
        for code, name in [("admin", "Admin"), ("developer", "Dev"), ("member", "Member")]:
            if not db.query(Role).filter_by(code=code).first():
                db.add(Role(code=code, name=name, permissions_json=["*"]))
        db.commit()

        admin = _ensure_admin_user(db)
        identity = AuthenticatedIdentity(
            issuer="test",
            subject=admin.id,
            display_name="admin",
            roles=("admin",),
            scopes=("ai_hub:admin",),
        )
        token, _ = await verifier.issue(identity, "test-client")
        response = client.get("/api/ai-hub/roles", headers={"Authorization": f"Bearer {token}"})
        assert response.status_code == 200
        roles = response.json()
        assert any(r["code"] == "admin" for r in roles)
        assert any(r["code"] == "developer" for r in roles)
        assert any(r["code"] == "member" for r in roles)
    finally:
        db.close()


@pytest.mark.asyncio
async def test_ai_hub_users_crud_and_reset(client):
    verifier = _configure_admin_session_verifier(client)
    db = next(client.app.dependency_overrides[get_db]())
    try:
        # Ensure admin user exists in test DB
        admin = _ensure_admin_user(db)

        identity = AuthenticatedIdentity(
            issuer="test",
            subject=admin.id,
            display_name="admin",
            roles=("admin",),
            scopes=("ai_hub:admin",),
        )
        token, _ = await verifier.issue(identity, "test-client")
        headers = {"Authorization": f"Bearer {token}"}

        # 1. List users
        res = client.get("/api/ai-hub/users", headers=headers)
        assert res.status_code == 200
        users = res.json()
        assert any(u["username"] == "admin" for u in users)

        # 2. Create user
        create_res = client.post(
            "/api/ai-hub/users",
            json={
                "username": "tester_player_1",
                "email": "tester_player_1@example.com",
                "display_name": "Tester Player One",
                "password": "Password123456",
                "role": "member",
                "permissions_json": ["read:game"],
            },
            headers=headers,
        )
        assert create_res.status_code == 201
        created_id = create_res.json()["id"]

        # 3. Update user
        patch_res = client.patch(
            f"/api/ai-hub/users/{created_id}",
            json={"display_name": "Updated Name", "is_active": True},
            headers=headers,
        )
        assert patch_res.status_code == 200
        assert patch_res.json()["display_name"] == "Updated Name"

        # 4. Reset game
        reset_res = client.post(f"/api/ai-hub/users/{created_id}/reset-game", headers=headers)
        assert reset_res.status_code == 200
        assert "reset" in reset_res.json()["message"].lower()

        # 5. Delete user
        del_res = client.delete(f"/api/ai-hub/users/{created_id}", headers=headers)
        assert del_res.status_code == 204
    finally:
        db.close()


@pytest.mark.asyncio
async def test_ai_hub_user_quotas_and_passive_sync(client):
    verifier = _configure_admin_session_verifier(client)
    db = next(client.app.dependency_overrides[get_db]())
    try:
        admin = _ensure_admin_user(db)
        identity = AuthenticatedIdentity(
            issuer="test",
            subject=admin.id,
            display_name="admin",
            roles=("admin",),
            scopes=("ai_hub:admin",),
        )
        token, _ = await verifier.issue(identity, "test-client")
        headers = {"Authorization": f"Bearer {token}"}

        # Create user quota
        create_res = client.post(
            "/api/ai-hub/user-quotas",
            json={
                "platform_key": "codex",
                "account_name": "dev_user_1",
                "user_email": "dev1@example.com",
                "plan_tier": "Pro",
                "quota_remaining": 350,
                "quota_limit": 500,
                "quota_unit": "requests",
                "status": "ACTIVE",
                "note": "Manual entry test",
            },
            headers=headers,
        )
        assert create_res.status_code == 201
        quota_id = create_res.json()["id"]

        # Pair a local Codex quota agent; only a one-time raw token is returned.
        pair_res = client.post(f"/api/ai-hub/user-quotas/{quota_id}/agent-token", headers=headers)
        assert pair_res.status_code == 200
        pairing_token = pair_res.json()["pairing_token"]
        assert pairing_token.startswith("qsync_")
        agent = db.query(UserQuotaAgent).filter_by(quota_id=quota_id).one()
        assert agent.token_hash != pairing_token

        # Agent reports official Codex-used percentages and reset windows.
        agent_sync = client.post(
            "/api/ai-hub/quota-agent/sync",
            json={
                "provider": "codex",
                "account_email": "dev1@example.com",
                "plan_tier": "plus",
                "windows": [
                    {"limit_id": "codex", "label": "5-hour", "used_percent": 35, "window_duration_minutes": 300, "resets_at": "2026-11-08T16:00:00Z"},
                    {"limit_id": "codex", "label": "weekly", "used_percent": 20, "window_duration_minutes": 10080, "resets_at": "2026-11-12T12:00:00Z"},
                ],
            },
            headers={"Authorization": f"Bearer {pairing_token}"},
        )
        assert agent_sync.status_code == 200
        quota_res = client.get("/api/ai-hub/user-quotas", headers=headers)
        synced_quota = next(item for item in quota_res.json() if item["id"] == quota_id)
        assert synced_quota["quota_remaining"] == 65
        assert synced_quota["quota_unit"] == "%"
        assert len(synced_quota["telemetry_json"]["windows"]) == 2
        assert synced_quota["agent_paired"] is True

        # Passive sync test
        sync_res = client.post(
            "/api/ai-hub/user-quotas/passive-sync",
            json={
                "platform_key": "codex",
                "account_name": "dev_user_1",
                "remaining_requests": 340,
                "reset_seconds": 3600,
                "status": "ACTIVE",
            },
            headers=headers,
        )
        assert sync_res.status_code == 200
        assert sync_res.json()["quota_remaining"] == 340
        assert sync_res.json()["source"] == "PASSIVE_SYNC"

        revoke_res = client.delete(f"/api/ai-hub/user-quotas/{quota_id}/agent-token", headers=headers)
        assert revoke_res.status_code == 204
        denied_sync = client.post(
            "/api/ai-hub/quota-agent/sync",
            json={
                "provider": "codex",
                "windows": [{"label": "5-hour", "used_percent": 10}],
            },
            headers={"Authorization": f"Bearer {pairing_token}"},
        )
        assert denied_sync.status_code == 401

        # Test rollover resets endpoint
        rollover_res = client.post("/api/ai-hub/user-quotas/rollover-resets", headers=headers)
        assert rollover_res.status_code == 200
        assert "updated_count" in rollover_res.json()

        # Cleanup
        del_res = client.delete(f"/api/ai-hub/user-quotas/{quota_id}", headers=headers)
        assert del_res.status_code == 204
    finally:
        db.close()


def test_anima_me_and_starter_endpoints(client):
    # Register a new player
    reg_res = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "starter_test_user",
            "email": "starter_test@example.com",
            "display_name": "Starter Tester",
            "password": "Password123456",
        },
    )
    assert reg_res.status_code == 201
    auth = reg_res.json()
    token = auth["token"]
    headers = {"Authorization": f"Bearer {token}"}

    # GET /me
    me_res = client.get("/api/anima/accounts/me", headers=headers)
    assert me_res.status_code == 200
    me = me_res.json()
    assert me["username"] == "starter_test_user"
    assert me["starter_claimed"] is False
    assert me["role"] == "member"

    # POST /claim-starter
    claim_res = client.post("/api/anima/accounts/claim-starter", headers=headers)
    assert claim_res.status_code == 200
    assert claim_res.json()["starter_claimed"] is True

    # Check /me again
    me_res2 = client.get("/api/anima/accounts/me", headers=headers)
    assert me_res2.status_code == 200
    assert me_res2.json()["starter_claimed"] is True

    # POST /profile/change-password
    pwd_res = client.post(
        "/api/anima/accounts/profile/change-password",
        json={
            "current_password": "Password123456",
            "new_password": "NewSecretPassword123",
        },
        headers=headers,
    )
    assert pwd_res.status_code == 200
