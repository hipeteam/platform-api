from app.models.ai_hub import ProviderAccount, RoutingPolicy
from app.services.ai_hub.policy import PolicyDecision, evaluate_account, should_fallback


def test_manual_policy_requires_explicit_selection():
    account = ProviderAccount(id=7, enabled=True, state="AVAILABLE")
    policy = RoutingPolicy(mode="MANUAL", allow_fallback=False)
    assert evaluate_account(policy, account).decision == PolicyDecision.MANUAL_REQUIRED
    assert evaluate_account(policy, account, manually_selected=True).decision == PolicyDecision.ALLOW


def test_disabled_and_unknown_accounts_are_not_eligible():
    assert evaluate_account(None, ProviderAccount(id=1, enabled=False, state="AVAILABLE")).decision == PolicyDecision.BLOCK
    assert evaluate_account(None, ProviderAccount(id=2, enabled=True, state="BROKEN")).decision == PolicyDecision.UNKNOWN


def test_fallback_requires_explicit_policy_evidence():
    policy = RoutingPolicy(mode="POLICY_AWARE", allow_fallback=True)
    assert should_fallback(policy, "PROVIDER_RATE_LIMITED") is False
    assert should_fallback(policy, "EXPLICIT_PROVIDER_POLICY") is True
