import pytest

from app.services.ai_hub.secrets import EnvironmentSecretProvider, UnconfiguredSecretProvider


def test_environment_secret_provider_requires_explicit_reference(monkeypatch):
    monkeypatch.setenv("AI_HUB_TEST_SECRET", "secret-value")
    assert EnvironmentSecretProvider().resolve("env://AI_HUB_TEST_SECRET") == "secret-value"
    with pytest.raises(ValueError):
        EnvironmentSecretProvider().resolve("https://secret.example")


def test_unconfigured_provider_fails_closed():
    with pytest.raises(RuntimeError):
        UnconfiguredSecretProvider().resolve("secret://provider/account")
