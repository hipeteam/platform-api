import os
from typing import Protocol


class SecretProvider(Protocol):
    def resolve(self, secret_ref: str) -> str: ...


class UnconfiguredSecretProvider:
    def resolve(self, secret_ref: str) -> str:
        raise RuntimeError("AI Hub secret provider is not configured")


class EnvironmentSecretProvider:
    """Development-only provider using an explicit environment variable reference.

    The reference is `env://VARIABLE_NAME`; raw values never enter persistence.
    """

    def resolve(self, secret_ref: str) -> str:
        prefix = "env://"
        if not secret_ref.startswith(prefix):
            raise ValueError("Unsupported development secret reference")
        name = secret_ref[len(prefix):]
        if not name or not name.replace("_", "").isalnum() or not name.isupper():
            raise ValueError("Invalid development secret reference")
        value = os.environ.get(name)
        if not value:
            raise RuntimeError("Referenced development secret is unavailable")
        return value
