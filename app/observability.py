import json
import logging
from collections import Counter
from time import monotonic
from typing import Any


logger = logging.getLogger("dev_tool_platform")
metrics = Counter()


def configure_logging() -> None:
    if logger.handlers:
        return
    handler = logging.StreamHandler()
    handler.setFormatter(logging.Formatter("%(message)s"))
    logger.addHandler(handler)
    logger.setLevel(logging.INFO)
    logger.propagate = False


def record_event(event: str, **fields: Any) -> None:
    allowed = {key: value for key, value in fields.items() if key in {"request_id", "task_id", "user_id", "workspace_id", "provider_id", "account_id", "status", "latency_ms", "error_code"}}
    logger.info(json.dumps({"event": event, **allowed}, separators=(",", ":"), default=str))


def increment(metric: str) -> None:
    metrics[metric] += 1


class Timer:
    def __enter__(self):
        self.started = monotonic()
        return self

    def elapsed_ms(self) -> float:
        return round((monotonic() - self.started) * 1000, 2)
