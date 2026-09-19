from dataclasses import dataclass, field
from datetime import datetime
from decimal import Decimal
from typing import Any, Protocol

@dataclass
class ConnectorResult:
    source: dict[str, Any]
    dataset: dict[str, Any]
    raw_artifact: dict[str, Any] | None = None
    observations: list[dict[str, Any]] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    validation_errors: list[str] = field(default_factory=list)
    release_at: datetime | None = None
    retrieved_at: datetime | None = None
    parser_version: str = "1"

class SourceConnector(Protocol):
    key: str
    def discover(self) -> dict[str, Any]: ...
    def fetch(self, **kwargs: Any) -> bytes: ...
    def parse(self, payload: bytes, **kwargs: Any) -> ConnectorResult: ...
    def validate(self, result: ConnectorResult) -> ConnectorResult: ...
    def normalize(self, result: ConnectorResult) -> ConnectorResult: ...
