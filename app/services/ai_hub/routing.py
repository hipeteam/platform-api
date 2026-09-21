from dataclasses import dataclass

from sqlalchemy.orm import Session

from app.models.ai_hub import ActivityEvent, ProviderAccount, RoutingPolicy
from app.services.ai_hub.policy import PolicyDecision, evaluate_account
from app.services.ai_hub.providers.service import list_workspace_accounts


@dataclass(frozen=True)
class RoutingDecision:
    account_id: int | None
    decision: PolicyDecision
    reason: str


def eligible_accounts(db: Session, workspace_id: int, provider_id: int) -> list[ProviderAccount]:
    return [account for account in list_workspace_accounts(db, workspace_id, provider_id) if account.enabled]


def eligible_accounts_for_update(db: Session, workspace_id: int, provider_id: int) -> list[ProviderAccount]:
    """Acquire row locks when the database supports them before selecting."""
    return (
        db.query(ProviderAccount)
        .filter(ProviderAccount.workspace_id == workspace_id, ProviderAccount.provider_id == provider_id, ProviderAccount.enabled.is_(True))
        .order_by(ProviderAccount.id.asc())
        .with_for_update()
        .all()
    )


def select_account(
    db: Session,
    *,
    workspace_id: int,
    provider_id: int,
    policy: RoutingPolicy | None,
    manual_account_id: int | None = None,
) -> RoutingDecision:
    accounts = eligible_accounts(db, workspace_id, provider_id)
    if manual_account_id is not None:
        accounts = [account for account in accounts if account.id == manual_account_id]
        if not accounts:
            return RoutingDecision(None, PolicyDecision.BLOCK, "MANUAL_ACCOUNT_NOT_FOUND")
        result = evaluate_account(policy, accounts[0], manually_selected=True)
        return RoutingDecision(result.account_id if result.decision == PolicyDecision.ALLOW else None, result.decision, result.reason)
    if not accounts:
        return RoutingDecision(None, PolicyDecision.BLOCK, "NO_ENABLED_ACCOUNTS")
    if policy is None or policy.mode == "MANUAL":
        return RoutingDecision(None, PolicyDecision.MANUAL_REQUIRED, "MANUAL_ACCOUNT_SELECTION_REQUIRED")
    for account in sorted(accounts, key=lambda item: item.id):
        result = evaluate_account(policy, account)
        if result.decision == PolicyDecision.ALLOW:
            return RoutingDecision(result.account_id, result.decision, result.reason)
    return RoutingDecision(None, PolicyDecision.UNKNOWN, "NO_POLICY_ELIGIBLE_ACCOUNT")


def record_routing_decision(db: Session, *, workspace_id: int, decision: RoutingDecision, request_id: str | None = None) -> ActivityEvent:
    event = ActivityEvent(
        workspace_id=workspace_id,
        action="ROUTING_DECISION",
        resource_type="provider_account",
        resource_id=str(decision.account_id) if decision.account_id is not None else None,
        request_id=request_id,
        metadata_json={"decision": decision.decision.value, "reason": decision.reason},
    )
    db.add(event)
    db.flush()
    return event
