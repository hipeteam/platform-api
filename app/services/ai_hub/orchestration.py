from dataclasses import dataclass
from typing import Any

from sqlalchemy.orm import Session

from app.models.ai_hub import CredentialReference, ProviderAccount, RoutingPolicy
from app.services.ai_hub.providers import ProviderAdapter, ProviderRequest, ProviderResponse
from app.services.ai_hub.providers.service import call_with_controlled_retry, call_with_timeout, RetryPolicy
from app.services.ai_hub.routing import select_account
from app.services.ai_hub.secrets import SecretProvider


@dataclass(frozen=True)
class AIRequest:
    workspace_id: int
    provider_id: int
    model: str
    messages: tuple[dict[str, Any], ...]
    request_id: str
    manual_account_id: int | None = None
    stream: bool = False
    max_tokens: int | None = None
    temperature: float | None = None


@dataclass(frozen=True)
class AIResponse:
    request_id: str
    account_id: int
    provider: ProviderResponse


def execute_request(
    db: Session,
    request: AIRequest,
    *,
    policy: RoutingPolicy | None,
    adapter: ProviderAdapter,
    secret_provider: SecretProvider,
    retry_policy: RetryPolicy = RetryPolicy(),
    timeout_seconds: float = 30.0,
) -> AIResponse:
    decision = select_account(
        db,
        workspace_id=request.workspace_id,
        provider_id=request.provider_id,
        policy=policy,
        manual_account_id=request.manual_account_id,
    )
    if decision.account_id is None:
        raise RuntimeError(f"AI request blocked: {decision.reason}")
    account = db.query(ProviderAccount).filter(ProviderAccount.id == decision.account_id, ProviderAccount.workspace_id == request.workspace_id).one()
    credential = db.query(CredentialReference).filter(CredentialReference.account_id == account.id).one_or_none()
    if credential is None:
        raise RuntimeError("AI account credential reference is unavailable")
    secret = secret_provider.resolve(credential.secret_ref)
    provider_request = ProviderRequest(request.model, request.messages, request.stream, request.max_tokens, request.temperature)
    response = call_with_controlled_retry(
        lambda: call_with_timeout(lambda: adapter.complete(provider_request, secret), timeout_seconds),
        retry_policy,
    )
    return AIResponse(request.request_id, account.id, response)
