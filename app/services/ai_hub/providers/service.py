from dataclasses import dataclass
from enum import Enum
from time import monotonic, sleep
from typing import Callable, TypeVar

from sqlalchemy.orm import Session

from app.models.ai_hub import CredentialReference, ProviderAccount
from .contracts import ProviderAdapter, ProviderError, ProviderErrorClassification


class AccountHealthState(str, Enum):
    AVAILABLE = "AVAILABLE"
    BUSY = "BUSY"
    COOLDOWN = "COOLDOWN"
    DISABLED = "DISABLED"
    UNKNOWN = "UNKNOWN"


@dataclass(frozen=True)
class RetryPolicy:
    max_attempts: int = 1
    backoff_seconds: float = 0.0

    def __post_init__(self):
        if self.max_attempts < 1 or self.max_attempts > 3:
            raise ValueError("max_attempts must be between 1 and 3")
        if self.backoff_seconds < 0:
            raise ValueError("backoff_seconds cannot be negative")


class CancellationToken:
    def __init__(self):
        self._cancelled = False

    def cancel(self) -> None:
        self._cancelled = True

    def raise_if_cancelled(self) -> None:
        if self._cancelled:
            raise ProviderError(ProviderErrorClassification.UNKNOWN, "Provider request cancelled", retryable=False)


def validate_account_credential(adapter: ProviderAdapter, credential: CredentialReference) -> bool:
    return adapter.validate_credential(credential.secret_ref)


T = TypeVar("T")


def call_with_timeout(operation: Callable[[], T], timeout_seconds: float) -> T:
    """Run a bounded synchronous operation contract.

    Provider adapters are responsible for enforcing network timeouts. This
    wrapper detects an already-expired budget and provides a single error type
    for orchestration; it does not pretend to interrupt a Python thread.
    """
    if timeout_seconds <= 0:
        raise ProviderError(ProviderErrorClassification.TIMEOUT, "Provider request timed out", retryable=True)
    started = monotonic()
    result = operation()
    if monotonic() - started > timeout_seconds:
        raise ProviderError(ProviderErrorClassification.TIMEOUT, "Provider request timed out", retryable=True)
    return result


def call_with_controlled_retry(operation: Callable[[], T], policy: RetryPolicy) -> T:
    attempts = 0
    while True:
        attempts += 1
        try:
            return operation()
        except ProviderError as exc:
            if not exc.retryable or attempts >= policy.max_attempts:
                raise
            if policy.backoff_seconds:
                sleep(policy.backoff_seconds)


def normalize_provider_error(error: Exception) -> ProviderError:
    if isinstance(error, ProviderError):
        return error
    return ProviderError(ProviderErrorClassification.UNKNOWN, "Provider request failed", retryable=False)


def account_health(account: ProviderAccount) -> AccountHealthState:
    if not account.enabled:
        return AccountHealthState.DISABLED
    try:
        return AccountHealthState(account.state)
    except ValueError:
        return AccountHealthState.UNKNOWN


def list_workspace_accounts(db: Session, workspace_id: int, provider_id: int | None = None) -> list[ProviderAccount]:
    query = db.query(ProviderAccount).filter(ProviderAccount.workspace_id == workspace_id)
    if provider_id is not None:
        query = query.filter(ProviderAccount.provider_id == provider_id)
    return query.order_by(ProviderAccount.id.asc()).all()
