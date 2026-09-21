from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import CredentialReference, Provider, ProviderAccount, RoutingPolicy, Workspace
from app.services.ai_hub.orchestration import AIRequest, execute_request
from app.services.ai_hub.providers import ProviderCapabilities, ProviderResponse


class FakeAdapter:
    key = "fake"

    def capabilities(self):
        return ProviderCapabilities(chat_completions=True)

    def complete(self, request, secret_ref):
        assert secret_ref == "resolved-secret"
        return ProviderResponse(request.model, "ok")


class FakeSecrets:
    def resolve(self, secret_ref):
        assert secret_ref == "secret://fake/account"
        return "resolved-secret"


def test_orchestration_is_dependency_injected_and_workspace_scoped():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[Workspace.__table__, Provider.__table__, ProviderAccount.__table__, CredentialReference.__table__, RoutingPolicy.__table__])
    db = sessionmaker(bind=engine)()
    try:
        workspace = Workspace(name="W", slug="orchestration")
        provider = Provider(key="fake", display_name="Fake", capabilities_json={})
        db.add_all([workspace, provider])
        db.flush()
        account = ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="a", state="AVAILABLE")
        db.add(account)
        db.flush()
        db.add(CredentialReference(account_id=account.id, secret_ref="secret://fake/account"))
        policy = RoutingPolicy(workspace_id=workspace.id, provider_id=provider.id, mode="STICKY")
        db.add(policy)
        db.commit()
        result = execute_request(db, AIRequest(workspace.id, provider.id, "model", ({"role": "user", "content": "hi"},), "req-1"), policy=policy, adapter=FakeAdapter(), secret_provider=FakeSecrets())
        assert result.account_id == account.id
        assert result.provider.content == "ok"
    finally:
        db.close()
        engine.dispose()
