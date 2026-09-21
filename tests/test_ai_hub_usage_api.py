from app.models.ai_hub import UserIdentity, Workspace, WorkspaceMembership, UsageEvent
from app.services.ai_hub.security import AuthenticatedIdentity
from app.services.ai_hub.usage import UsageSource, normalize_usage, record_usage


class FakeVerifier:
    def verify(self, token, request):
        return AuthenticatedIdentity("issuer", "user-1")


def test_usage_history_is_workspace_scoped(client):
    client.app.state.ai_hub_identity_verifier = FakeVerifier()
    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    try:
        identity = UserIdentity(issuer="issuer", subject="user-1")
        workspace = Workspace(name="Owned", slug="usage-owned")
        db.add_all([identity, workspace])
        db.flush()
        db.add(WorkspaceMembership(workspace_id=workspace.id, user_identity_id=identity.id, role="member"))
        record_usage(db, workspace_id=workspace.id, provider_id=None, account_id=None, model="model", snapshot=normalize_usage(source=UsageSource.UNKNOWN), status="UNKNOWN")
        db.commit()
        response = client.get(f"/api/ai-hub/usage?workspace_id={workspace.id}", headers={"Authorization": "Bearer token"})
        assert response.status_code == 200
        assert response.json()[0]["source"] == "UNKNOWN"
    finally:
        db.close()
