from dataclasses import dataclass
from enum import Enum

from app.models.ai_hub import ProviderAccount, RoutingPolicy
from app.services.ai_hub.providers.service import AccountHealthState, account_health


class PolicyDecision(str, Enum):
    ALLOW = "ALLOW"
    BLOCK = "BLOCK"
    MANUAL_REQUIRED = "MANUAL_REQUIRED"
    UNKNOWN = "UNKNOWN"


@dataclass(frozen=True)
class PolicyResult:
    decision: PolicyDecision
    reason: str
    account_id: int | None = None


def evaluate_account(policy: RoutingPolicy | None, account: ProviderAccount, *, manually_selected: bool = False) -> PolicyResult:
    state = account_health(account)
    if state == AccountHealthState.DISABLED:
        return PolicyResult(PolicyDecision.BLOCK, "ACCOUNT_DISABLED", account.id)
    if state in {AccountHealthState.COOLDOWN, AccountHealthState.BUSY}:
        return PolicyResult(PolicyDecision.MANUAL_REQUIRED, f"ACCOUNT_{state.value}", account.id)
    if state == AccountHealthState.UNKNOWN:
        return PolicyResult(PolicyDecision.UNKNOWN, "ACCOUNT_STATE_UNKNOWN", account.id)
    if policy is None:
        return PolicyResult(PolicyDecision.UNKNOWN, "ROUTING_POLICY_UNKNOWN", account.id)
    if policy.mode == "MANUAL" and not manually_selected:
        return PolicyResult(PolicyDecision.MANUAL_REQUIRED, "MANUAL_ACCOUNT_SELECTION_REQUIRED", account.id)
    return PolicyResult(PolicyDecision.ALLOW, "POLICY_ALLOWED", account.id)


def should_fallback(policy: RoutingPolicy | None, reason: str) -> bool:
    """Fallback is opt-in and never inferred from status codes."""
    return bool(policy and policy.allow_fallback and policy.mode == "POLICY_AWARE" and reason == "EXPLICIT_PROVIDER_POLICY")
