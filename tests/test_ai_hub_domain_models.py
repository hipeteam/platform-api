from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import CredentialReference, Provider, ProviderAccount, UsageEvent, Workspace


def test_domain_models_keep_credentials_as_references_and_scope_usage():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[Workspace.__table__, Provider.__table__, ProviderAccount.__table__, CredentialReference.__table__, UsageEvent.__table__])
    session = sessionmaker(bind=engine)()
    try:
        workspace = Workspace(name="Default", slug="default")
        provider = Provider(key="example", display_name="Example", capabilities_json={"chat": True})
        session.add_all([workspace, provider])
        session.flush()
        account = ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="primary")
        session.add(account)
        session.flush()
        credential = CredentialReference(account_id=account.id, secret_ref="secret://example/primary")
        usage = UsageEvent(workspace_id=workspace.id, provider_id=provider.id, account_id=account.id, model="example-model", source="UNKNOWN", status="UNKNOWN")
        session.add_all([credential, usage])
        session.commit()
        assert credential.secret_ref.startswith("secret://")
        assert not hasattr(credential, "secret")
        assert usage.workspace_id == workspace.id
    finally:
        session.close()
        engine.dispose()
