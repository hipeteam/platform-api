import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

from app.services.ai_hub.security import AuthenticatedIdentity, require_identity


class FakeVerifier:
    def verify(self, token, request):
        assert token == "test-token"
        return AuthenticatedIdentity(issuer="https://id.example", subject="user-1")


def test_identity_dependency_is_injectable_and_reads_bearer_token():
    app = FastAPI()
    app.state.ai_hub_identity_verifier = FakeVerifier()

    @app.get("/protected")
    def protected(identity=__import__("fastapi").Depends(require_identity)):
        return {"subject": identity.subject}

    client = TestClient(app)
    assert client.get("/protected").status_code == 401
    assert client.get("/protected", headers={"Authorization": "Bearer test-token"}).json() == {"subject": "user-1"}


def test_unconfigured_verifier_fails_closed():
    app = FastAPI()

    @app.get("/protected")
    def protected(identity=__import__("fastapi").Depends(require_identity)):
        return identity

    response = TestClient(app).get("/protected", headers={"Authorization": "Bearer token"})
    assert response.status_code == 503
