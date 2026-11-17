from app.models.ai_hub import CredentialReference, Provider, ProviderAccount, RoutingPolicy
from app.services.ai_hub.gateway_keys import create_gateway_key
from app.services.ai_hub.providers import ProviderCapabilities, ProviderRegistry, ProviderResponse
from app.services.ai_hub.secrets import EnvironmentSecretProvider
from app.services.ai_hub.security import AuthenticatedIdentity


class AdminVerifier:
    def verify(self, token, request):
        return AuthenticatedIdentity("issuer", "admin-1", roles=("admin",))


class MemberVerifier:
    def verify(self, token, request):
        return AuthenticatedIdentity("issuer", "member-1", roles=("member",))


class FakeAdapter:
    key = "fake"

    def capabilities(self):
        return ProviderCapabilities(models=("legacy-model",), chat_completions=True)

    def validate_credential(self, secret_ref):
        return True

    def complete(self, request, secret_ref):
        return ProviderResponse(request.model, "catalog response", "stop", 2, 3)


def _seed_provider(db):
    provider = Provider(key="fake", display_name="Fake", capabilities_json={"models": ["legacy-model"]})
    db.add(provider)
    db.flush()
    return provider


def test_provider_model_catalog_crud_and_alias_resolution(client, monkeypatch):
    client.app.state.ai_hub_identity_verifier = AdminVerifier()
    client.app.state.ai_hub_provider_registry = ProviderRegistry((FakeAdapter(),))
    client.app.state.ai_hub_secret_provider = EnvironmentSecretProvider()
    monkeypatch.setenv("AI_HUB_GATEWAY_SECRET", "gateway-secret")

    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    try:
        provider = _seed_provider(db)
        account = ProviderAccount(workspace_id=1, provider_id=provider.id, name="primary", state="AVAILABLE")
        db.add(account)
        db.flush()
        db.add(CredentialReference(account_id=account.id, secret_ref="env://AI_HUB_GATEWAY_SECRET"))
        db.add(RoutingPolicy(workspace_id=1, provider_id=provider.id, mode="STICKY"))
        record, raw_key = create_gateway_key(name="test", workspace_id=1, scopes=["gateway:invoke"])
        db.add(record)
        db.commit()
        provider_id = provider.id
    finally:
        db.close()

    headers = {"Authorization": "Bearer token"}

    # Empty catalog initially.
    empty = client.get(f"/api/ai-hub/providers/{provider_id}/models", headers=headers)
    assert empty.status_code == 200
    assert empty.json() == []

    # Non-admin cannot mutate the catalog.
    client.app.state.ai_hub_identity_verifier = MemberVerifier()
    forbidden = client.put(
        f"/api/ai-hub/providers/{provider_id}/models/gpt-x",
        headers=headers,
        json={"enabled": True},
    )
    assert forbidden.status_code == 403
    client.app.state.ai_hub_identity_verifier = AdminVerifier()

    # Admin upserts a catalog model with an alias + pricing.
    created = client.put(
        f"/api/ai-hub/providers/{provider_id}/models/gpt-x",
        headers=headers,
        json={
            "display_name": "GPT X",
            "alias": "fast",
            "enabled": True,
            "input_price_per_1m": 1.5,
            "output_price_per_1m": 3.0,
            "context_window": 128000,
        },
    )
    assert created.status_code == 200
    body = created.json()
    assert body["model_key"] == "gpt-x"
    assert body["alias"] == "fast"
    assert body["enabled"] is True

    listed = client.get(f"/api/ai-hub/providers/{provider_id}/models", headers=headers)
    assert listed.status_code == 200
    assert [row["model_key"] for row in listed.json()] == ["gpt-x"]

    # /v1/models exposes the alias.
    gw_headers = {"Authorization": f"Bearer {raw_key}"}
    models = client.get("/v1/models", headers=gw_headers)
    assert models.status_code == 200
    ids = [entry["id"] for entry in models.json()["data"]]
    assert "fast" in ids
    assert "gpt-x" not in ids

    # Calling by alias resolves to the canonical model.
    response = client.post(
        "/v1/chat/completions",
        headers=gw_headers,
        json={"model": "fast", "messages": [{"role": "user", "content": "hello"}]},
    )
    assert response.status_code == 200
    assert response.json()["model"] == "gpt-x"
    assert response.json()["choices"][0]["message"]["content"] == "catalog response"

    # Disabling the model removes it from /v1/models.
    disabled = client.put(
        f"/api/ai-hub/providers/{provider_id}/models/gpt-x",
        headers=headers,
        json={"enabled": False},
    )
    assert disabled.status_code == 200
    models_after = client.get("/v1/models", headers=gw_headers)
    assert "fast" not in [entry["id"] for entry in models_after.json()["data"]]


def test_provider_models_fall_back_to_capabilities_when_no_catalog_rows(client, monkeypatch):
    client.app.state.ai_hub_provider_registry = ProviderRegistry((FakeAdapter(),))
    monkeypatch.setenv("AI_HUB_GATEWAY_SECRET", "gateway-secret")

    from app.database.session import get_db
    db = next(client.app.dependency_overrides[get_db]())
    try:
        _seed_provider(db)
        record, raw_key = create_gateway_key(name="test", workspace_id=1, scopes=["gateway:invoke"])
        db.add(record)
        db.commit()
    finally:
        db.close()

    models = client.get("/v1/models", headers={"Authorization": f"Bearer {raw_key}"})
    assert models.status_code == 200
    assert [entry["id"] for entry in models.json()["data"]] == ["legacy-model"]