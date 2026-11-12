import json
import logging
import os
import re
import sys
from collections import Counter
from datetime import datetime, timezone
from time import monotonic
from typing import Any, Mapping

logger = logging.getLogger("dev_tool_platform")
metrics: Counter[str] = Counter()

_REDACTED = "[REDACTED]"
_SENSITIVE_KEY_RE = re.compile(
    r"(password|passwd|pwd|secret|token|api[_-]?key|authorization|cookie|session|otp|credential|private[_-]?key|database_url)",
    re.IGNORECASE,
)
_SENSITIVE_HEADER_KEYS = {
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "x-scheduler-secret",
    "x-admin-key",
}

_LEGACY_ALLOWED = {
    "request_id",
    "task_id",
    "user_id",
    "workspace_id",
    "provider_id",
    "account_id",
    "status",
    "latency_ms",
    "error_code",
}
_REQUEST_FIELDS = {"method", "path", "status_code", "duration_ms"}


def _should_redact_key(key: str) -> bool:
    return bool(_SENSITIVE_KEY_RE.search(str(key)))


def redact_value(value: Any, key: str | None = None) -> Any:
    """Recursively redact sensitive values."""
    if key and _should_redact_key(key):
        return _REDACTED
    if isinstance(value, Mapping):
        redacted: dict[str, Any] = {}
        for k, v in value.items():
            ks = str(k)
            if _should_redact_key(ks):
                redacted[ks] = _REDACTED
            else:
                redacted[ks] = redact_value(v, ks)
        return redacted
    if isinstance(value, (list, tuple)):
        return [redact_value(item) for item in value]
    if isinstance(value, set):
        return [redact_value(item) for item in sorted(value, key=lambda x: str(x))]
    if isinstance(value, bytes):
        return _REDACTED
    if isinstance(value, str):
        low = value.lower()
        if low.startswith("bearer ") or low.startswith("basic "):
            return _REDACTED
        if "postgresql://" in low or "postgres://" in low or "sqlite://" in low:
            # avoid leaking credentials embedded in URLs
            if "@" in value:
                return _REDACTED
    return value


def redact_headers(headers: Mapping[str, str] | None) -> dict[str, str]:
    if not headers:
        return {}
    safe: dict[str, str] = {}
    for key, value in headers.items():
        if key.lower() in _SENSITIVE_HEADER_KEYS or _should_redact_key(key):
            safe[key] = _REDACTED
        else:
            safe[key] = str(value)
    return safe


class _JsonFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        msg = record.getMessage()
        # Backward-compatible: if message is already a JSON event payload, keep it.
        if msg.startswith("{") and msg.endswith("}"):
            try:
                parsed = json.loads(msg)
                if isinstance(parsed, dict) and "event" in parsed:
                    if record.exc_info and "exc_info" not in parsed:
                        parsed["exc_info"] = self.formatException(record.exc_info)
                    # Ensure baseline structured keys exist when possible.
                    parsed.setdefault("log_level", record.levelname)
                    parsed.setdefault("logger_name", record.name)
                    parsed.setdefault("message", parsed.get("event", msg))
                    if "timestamp" not in parsed:
                        parsed["timestamp"] = datetime.fromtimestamp(
                            record.created, tz=timezone.utc
                        ).isoformat()
                    return json.dumps(parsed, separators=(",", ":"), default=str)
            except Exception:
                pass
        payload: dict[str, Any] = {
            "timestamp": datetime.fromtimestamp(record.created, tz=timezone.utc).isoformat(),
            "log_level": record.levelname,
            "logger_name": record.name,
            "message": msg,
        }
        extra = getattr(record, "structured", None)
        if isinstance(extra, dict):
            for k, v in extra.items():
                if k not in payload:
                    payload[k] = v
        if record.exc_info:
            payload["exc_info"] = self.formatException(record.exc_info)
        return json.dumps(payload, separators=(",", ":"), default=str)


class _ReadableFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        ts = datetime.fromtimestamp(record.created, tz=timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        msg = record.getMessage()
        base = f"{ts} {record.levelname} {record.name} - {msg}"
        if record.exc_info:
            base += "\n" + self.formatException(record.exc_info)
        return base


def configure_logging(*, structured: bool | None = None, level: str | int | None = None) -> None:
    if structured is None:
        env = os.getenv("APP_ENV", "development").lower()
        fmt = os.getenv("LOG_FORMAT", "").lower()
        if fmt == "json":
            structured = True
        elif fmt in {"text", "readable", "console"}:
            structured = False
        else:
            structured = env == "production"
    if level is None:
        level = os.getenv("LOG_LEVEL", "INFO").upper()

    # Reconfigure safely (tests may create multiple apps/log configs).
    for h in list(logger.handlers):
        logger.removeHandler(h)
    handler = logging.StreamHandler(stream=sys.stdout)
    handler.setFormatter(_JsonFormatter() if structured else _ReadableFormatter())
    logger.addHandler(handler)
    logger.setLevel(level)
    logger.propagate = False
    logger._structured_mode = bool(structured)  # type: ignore[attr-defined]
    logger._configured = True  # type: ignore[attr-defined]


def _build_event_payload(event: str, fields: Mapping[str, Any]) -> dict[str, Any]:
    # Legacy allowlist preserved for backward compatibility and secret safety.
    # Request/operational safe keys are also included when explicitly provided.
    safe: dict[str, Any] = {"event": event}
    for key, value in fields.items():
        if key in _LEGACY_ALLOWED or key in _REQUEST_FIELDS:
            safe[key] = redact_value(value, key)
    return safe


def record_event(event: str, **fields: Any) -> None:
    payload = _build_event_payload(event, fields)
    logger.info(json.dumps(payload, separators=(",", ":"), default=str), extra={"structured": payload})


def record_exception(event: str, exc: BaseException | None = None, **fields: Any) -> None:
    payload = _build_event_payload(event, fields)
    if exc is not None:
        logger.error(
            json.dumps(payload, separators=(",", ":"), default=str),
            exc_info=(type(exc), exc, exc.__traceback__),
            extra={"structured": payload},
        )
    else:
        logger.error(json.dumps(payload, separators=(",", ":"), default=str), extra={"structured": payload})


def increment(metric: str) -> None:
    metrics[metric] += 1


class Timer:
    def __enter__(self):
        self.started = monotonic()
        return self

    def __exit__(self, exc_type, exc, tb):
        return False

    def elapsed_ms(self) -> float:
        return float(round((monotonic() - self.started) * 1000, 2))
