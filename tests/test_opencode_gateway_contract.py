"""OpenCode-compatible client contract using the deterministic fake provider.

This test intentionally does not invoke OpenCode or any real provider secret.
It verifies the HTTP shape OpenCode relies on: model discovery followed by a
normal OpenAI-compatible chat completion.
"""

from app.models.ai_hub import CredentialReference, Provider, ProviderAccount, RoutingPolicy
from app.services.ai_hub.gateway_keys import create_gateway_key
from app.services.ai_hub.providers import ProviderCapabilities, ProviderResponse, ProviderRegistry
from app.services.ai_hub.secrets import EnvironmentSecretProvider


class OpenCodeFakeAdapter:
    key = "opencode-contract"

    def capabilities(self):
        return ProviderCapabilities(models=("contract-model",), chat_completions=True)

    def complete(self, request, secret_ref):
        assert secret_ref == "opencode-test-secret"
        return ProviderResponse(request.model, "contract response", "stop", 1, 2)


def test_opencode_openai_compatible_model_then_completion(client, monkeypatch):
    client.app.state.ai_hub_provider_registry = ProviderRegistry((OpenCodeFakeAdapter(),))
    client.app.state.ai_hub_secret_provider = EnvironmentSecretProvider()
    monkeypatch.setenv("AI_HUB_OPENCODE_TEST_SECRET", "opencode-test-secret")
    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    try:
        provider = Provider(key="opencode-contract", display_name="Contract", capabilities_json={"models": ["contract-model"]})
        db.add(provider)
        db.flush()
        account = ProviderAccount(workspace_id=1, provider_id=provider.id, name="contract", state="AVAILABLE")
        db.add(account)
        db.flush()
        db.add(CredentialReference(account_id=account.id, secret_ref="env://AI_HUB_OPENCODE_TEST_SECRET"))
        db.add(RoutingPolicy(workspace_id=1, provider_id=provider.id, mode="STICKY"))
        key_record, raw_key = create_gateway_key(name="opencode", workspace_id=1, scopes=["gateway:invoke"])
        db.add(key_record)
        db.commit()
        headers = {"Authorization": f"Bearer {raw_key}"}
        models = client.get("/v1/models", headers=headers)
        assert models.status_code == 200
        assert any(item["id"] == "contract-model" for item in models.json()["data"])
        completion = client.post("/v1/chat/completions", headers=headers, json={"model": "contract-model", "messages": [{"role": "user", "content": "hello"}]})
        assert completion.status_code == 200
        assert completion.json()["choices"][0]["message"]["content"] == "contract response"
    finally:
        db.close()
