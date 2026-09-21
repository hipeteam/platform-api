from sqlalchemy import create_engine
from sqlalchemy.orm import sessionmaker

from app.database.base import Base
from app.models.ai_hub import Provider, ProviderAccount, RoutingPolicy, Workspace
from app.services.ai_hub.policy import PolicyDecision
from app.services.ai_hub.routing import eligible_accounts_for_update, select_account


def test_selector_is_deterministic_and_manual_by_default():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[Workspace.__table__, Provider.__table__, ProviderAccount.__table__, RoutingPolicy.__table__])
    db = sessionmaker(bind=engine)()
    try:
        workspace = Workspace(name="W", slug="routing")
        provider = Provider(key="p", display_name="P", capabilities_json={})
        db.add_all([workspace, provider])
        db.flush()
        db.add_all([
            ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="a", state="AVAILABLE"),
            ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="b", state="AVAILABLE"),
        ])
        db.flush()
        policy = RoutingPolicy(workspace_id=workspace.id, provider_id=provider.id, mode="STICKY", allow_fallback=False)
        db.add(policy)
        db.commit()
        decision = select_account(db, workspace_id=workspace.id, provider_id=provider.id, policy=policy)
        assert decision.decision == PolicyDecision.ALLOW
        assert decision.account_id == 1
        manual = select_account(db, workspace_id=workspace.id, provider_id=provider.id, policy=policy, manual_account_id=2)
        assert manual.account_id == 2
    finally:
        db.close()
        engine.dispose()


def test_selector_does_not_fallback_when_policy_is_manual():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[Workspace.__table__, Provider.__table__, ProviderAccount.__table__])
    db = sessionmaker(bind=engine)()
    try:
        workspace = Workspace(name="W", slug="manual-routing")
        provider = Provider(key="p", display_name="P", capabilities_json={})
        db.add_all([workspace, provider])
        db.flush()
        account = ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="a", state="AVAILABLE")
        db.add(account)
        db.commit()
        decision = select_account(db, workspace_id=workspace.id, provider_id=provider.id, policy=None)
        assert decision.decision == PolicyDecision.MANUAL_REQUIRED
    finally:
        db.close()
        engine.dispose()


def test_selector_exposes_for_update_query_for_concurrent_routing():
    engine = create_engine("sqlite://")
    Base.metadata.create_all(engine, tables=[Workspace.__table__, Provider.__table__, ProviderAccount.__table__])
    db = sessionmaker(bind=engine)()
    try:
        workspace = Workspace(name="W", slug="locking")
        provider = Provider(key="p", display_name="P", capabilities_json={})
        db.add_all([workspace, provider])
        db.flush()
        db.add(ProviderAccount(workspace_id=workspace.id, provider_id=provider.id, name="a", state="AVAILABLE"))
        db.commit()
        assert len(eligible_accounts_for_update(db, workspace.id, provider.id)) == 1
    finally:
        db.close()
        engine.dispose()
