from app.services.ai_hub.security import AuthenticatedIdentity


class FakeVerifier:
    def verify(self, token, request):
        assert token == "test-token"
        return AuthenticatedIdentity(
            issuer="https://id.example",
            subject="user-1",
            email="user@example.com",
            display_name="Test User",
            roles=("owner",),
            scopes=("ai_hub:read",),
        )


def test_current_identity_requires_authentication(client):
    assert client.get("/api/ai-hub/auth/me").status_code == 401


def test_current_identity_returns_normalized_claims(client):
    client.app.state.ai_hub_identity_verifier = FakeVerifier()
    response = client.get("/api/ai-hub/auth/me", headers={"Authorization": "Bearer test-token"})
    assert response.status_code == 200
    assert response.json() == {
        "issuer": "https://id.example",
        "subject": "user-1",
        "email": "user@example.com",
        "display_name": "Test User",
        "roles": ["owner"],
        "scopes": ["ai_hub:read"],
    }
