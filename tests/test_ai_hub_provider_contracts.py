import pytest

from app.services.ai_hub.providers import (
    ProviderCapabilities,
    ProviderErrorClassification,
    ProviderRegistry,
)


class FakeAdapter:
    key = "fake"

    def capabilities(self):
        return ProviderCapabilities(models=("fake-model",), chat_completions=True)


def test_registry_is_deterministic_and_rejects_duplicate_adapters():
    registry = ProviderRegistry((FakeAdapter(),))
    assert registry.keys() == ("fake",)
    assert registry.get("fake").capabilities().chat_completions is True
    with pytest.raises(ValueError):
        registry.register(FakeAdapter())
    with pytest.raises(KeyError):
        registry.get("missing")


def test_rate_limit_is_distinct_from_unknown_failure():
    assert ProviderErrorClassification.RATE_LIMITED != ProviderErrorClassification.UNKNOWN
