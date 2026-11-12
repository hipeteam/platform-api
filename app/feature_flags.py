"""Feature flag helpers."""

from __future__ import annotations

from dataclasses import dataclass

from app.config.settings import Settings


@dataclass(frozen=True)
class FeatureFlags:
    metrics_enabled: bool
    compression_enabled: bool
    structured_logging: bool

    @classmethod
    def from_settings(cls, settings: Settings) -> "FeatureFlags":
        return cls(
            metrics_enabled=bool(getattr(settings, "feature_metrics_enabled", False)),
            compression_enabled=bool(getattr(settings, "feature_compression_enabled", True)),
            structured_logging=bool(getattr(settings, "feature_structured_logging", True)),
        )
