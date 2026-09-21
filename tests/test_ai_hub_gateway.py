from app.models.ai_hub import CredentialReference, GatewayApiKey, Provider, ProviderAccount, RoutingPolicy
from app.services.ai_hub.gateway_keys import create_gateway_key
from app.services.ai_hub.providers import ProviderCapabilities, ProviderResponse
from app.services.ai_hub.secrets import EnvironmentSecretProvider


class FakeAdapter:
    key = "fake"

    def capabilities(self):
        return ProviderCapabilities(models=("fake-model",), chat_completions=True)

    def complete(self, request, secret_ref):
        assert secret_ref == "gateway-secret"
        return ProviderResponse(request.model, "gateway response", "stop", 2, 3)


def test_gateway_models_and_chat_completion(client, monkeypatch):
    client.app.state.ai_hub_provider_registry = __import__("app.services.ai_hub.providers", fromlist=["ProviderRegistry"]).ProviderRegistry((FakeAdapter(),))
    client.app.state.ai_hub_secret_provider = EnvironmentSecretProvider()
    monkeypatch.setenv("AI_HUB_GATEWAY_SECRET", "gateway-secret")
    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    try:
        provider = Provider(key="fake", display_name="Fake", capabilities_json={"models": ["fake-model"]})
        db.add(provider)
        db.flush()
        account = ProviderAccount(workspace_id=1, provider_id=provider.id, name="primary", state="AVAILABLE")
        db.add(account)
        db.flush()
        db.add(CredentialReference(account_id=account.id, secret_ref="env://AI_HUB_GATEWAY_SECRET"))
        db.add(RoutingPolicy(workspace_id=1, provider_id=provider.id, mode="STICKY"))
        record, raw_key = create_gateway_key(name="test", workspace_id=1, scopes=["gateway:invoke"])
        db.add(record)
        db.commit()
        models = client.get("/v1/models", headers={"Authorization": f"Bearer {raw_key}"})
        assert models.status_code == 200
        assert models.json()["data"][0]["id"] == "fake-model"
        response = client.post(
            "/v1/chat/completions",
            headers={"Authorization": f"Bearer {raw_key}"},
            json={"model": "fake-model", "messages": [{"role": "user", "content": "hello"}]},
        )
        assert response.status_code == 200
        assert response.json()["choices"][0]["message"]["content"] == "gateway response"
        streaming = client.post(
            "/v1/chat/completions",
            headers={"Authorization": f"Bearer {raw_key}"},
            json={"model": "fake-model", "messages": [{"role": "user", "content": "hello"}], "stream": True},
        )
        assert streaming.status_code == 501
    finally:
        db.close()
