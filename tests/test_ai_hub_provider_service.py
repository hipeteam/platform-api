import pytest

from app.services.ai_hub.providers import ProviderError, ProviderErrorClassification
from app.services.ai_hub.providers.service import (
    AccountHealthState,
    RetryPolicy,
    call_with_controlled_retry,
    call_with_timeout,
    CancellationToken,
    normalize_provider_error,
)


def test_retry_is_bounded_and_only_retries_retryable_errors():
    calls = []

    def operation():
        calls.append(1)
        if len(calls) < 2:
            raise ProviderError(ProviderErrorClassification.TIMEOUT, "timeout", retryable=True)
        return "ok"

    assert call_with_controlled_retry(operation, RetryPolicy(max_attempts=2)) == "ok"
    assert len(calls) == 2


def test_rate_limit_is_not_retried_by_default_and_zero_timeout_fails():
    with pytest.raises(ProviderError) as error:
        call_with_controlled_retry(
            lambda: (_ for _ in ()).throw(ProviderError(ProviderErrorClassification.RATE_LIMITED, "429", retryable=False)),
            RetryPolicy(max_attempts=3),
        )
    assert error.value.classification == ProviderErrorClassification.RATE_LIMITED
    with pytest.raises(ProviderError) as timeout:
        call_with_timeout(lambda: "never", 0)
    assert timeout.value.classification == ProviderErrorClassification.TIMEOUT


def test_unknown_health_state_is_safe():
    class Account:
        enabled = True
        state = "NOT_A_STATE"

    from app.services.ai_hub.providers.service import account_health

    assert account_health(Account()) == AccountHealthState.UNKNOWN


def test_cancellation_and_unknown_error_normalization_are_safe():
    token = CancellationToken()
    token.cancel()
    with pytest.raises(ProviderError) as cancelled:
        token.raise_if_cancelled()
    assert cancelled.value.retryable is False
    normalized = normalize_provider_error(RuntimeError("secret upstream detail"))
    assert normalized.classification == ProviderErrorClassification.UNKNOWN
    assert str(normalized) == "Provider request failed"
