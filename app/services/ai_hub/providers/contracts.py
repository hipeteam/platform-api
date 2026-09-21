from dataclasses import dataclass, field
from enum import Enum
from typing import Any, Protocol


class ProviderErrorClassification(str, Enum):
    RATE_LIMITED = "RATE_LIMITED"
    AUTHENTICATION_FAILED = "AUTHENTICATION_FAILED"
    TIMEOUT = "TIMEOUT"
    UNAVAILABLE = "UNAVAILABLE"
    INVALID_REQUEST = "INVALID_REQUEST"
    UNKNOWN = "UNKNOWN"


@dataclass(frozen=True)
class ProviderCapabilities:
    models: tuple[str, ...] = ()
    chat_completions: bool = False
    responses: bool = False
    streaming: bool = False
    official_usage: bool = False


@dataclass(frozen=True)
class ProviderRequest:
    model: str
    messages: tuple[dict[str, Any], ...]
    stream: bool = False
    max_tokens: int | None = None
    temperature: float | None = None


@dataclass(frozen=True)
class ProviderResponse:
    model: str
    content: str
    finish_reason: str | None = None
    input_tokens: int | None = None
    output_tokens: int | None = None
    raw_metadata: dict[str, Any] = field(default_factory=dict)


class ProviderError(Exception):
    def __init__(self, classification: ProviderErrorClassification, message: str, *, retryable: bool = False):
        super().__init__(message)
        self.classification = classification
        self.retryable = retryable


class ProviderAdapter(Protocol):
    key: str

    def capabilities(self) -> ProviderCapabilities: ...

    def validate_credential(self, secret_ref: str) -> bool: ...

    def complete(self, request: ProviderRequest, secret_ref: str) -> ProviderResponse: ...
