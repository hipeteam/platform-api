"""Optional application metrics (Prometheus-compatible text format)."""

from __future__ import annotations

import threading
from collections import defaultdict

_ALLOWED_HTTP_LABELS = {"method", "status_code", "route"}


class _MetricsRegistry:
    def __init__(self) -> None:
        self._lock = threading.Lock()
        self.http_requests_total: dict[tuple[str, str, str], int] = defaultdict(int)
        self.http_request_duration_ms_sum: dict[tuple[str, str, str], float] = defaultdict(float)
        self.http_request_duration_ms_count: dict[tuple[str, str, str], int] = defaultdict(int)
        self.http_requests_in_progress: int = 0

    def reset(self) -> None:
        with self._lock:
            self.http_requests_total.clear()
            self.http_request_duration_ms_sum.clear()
            self.http_request_duration_ms_count.clear()
            self.http_requests_in_progress = 0

    def inc_in_progress(self) -> None:
        with self._lock:
            self.http_requests_in_progress += 1

    def dec_in_progress(self) -> None:
        with self._lock:
            if self.http_requests_in_progress > 0:
                self.http_requests_in_progress -= 1

    def observe_http(self, *, method: str, route: str, status_code: int, duration_ms: float) -> None:
        method = (method or "UNKNOWN").upper()
        route = route or "unknown"
        if len(route) > 200:
            route = "/__long_route__"
        sc = str(int(status_code))
        key = (method, route, sc)
        with self._lock:
            self.http_requests_total[key] += 1
            self.http_request_duration_ms_sum[key] = float(self.http_request_duration_ms_sum[key]) + float(duration_ms)
            self.http_request_duration_ms_count[key] += 1

    def render_prometheus(self) -> str:
        with self._lock:
            lines: list[str] = []
            lines.append("# HELP devnexus_http_requests_total Total HTTP requests.")
            lines.append("# TYPE devnexus_http_requests_total counter")
            for (method, route, sc), value in sorted(self.http_requests_total.items()):
                lines.append(
                    f'devnexus_http_requests_total{{method="{_esc(method)}",route="{_esc(route)}",status_code="{_esc(sc)}"}} {value}'
                )
            lines.append("# HELP devnexus_http_request_duration_ms_sum Total HTTP request duration in milliseconds.")
            lines.append("# TYPE devnexus_http_request_duration_ms_sum counter")
            for (sum_method, sum_route, sum_sc), sum_value in sorted(self.http_request_duration_ms_sum.items()):
                lines.append(
                    f'devnexus_http_request_duration_ms_sum{{method="{_esc(sum_method)}",route="{_esc(sum_route)}",status_code="{_esc(sum_sc)}"}} {sum_value}'
                )
            lines.append("# HELP devnexus_http_request_duration_ms_count Total HTTP request observations.")
            lines.append("# TYPE devnexus_http_request_duration_ms_count counter")
            for (count_method, count_route, count_sc), count_value in sorted(self.http_request_duration_ms_count.items()):
                lines.append(
                    f'devnexus_http_request_duration_ms_count{{method="{_esc(count_method)}",route="{_esc(count_route)}",status_code="{_esc(count_sc)}"}} {count_value}'
                )
            lines.append("# HELP devnexus_http_requests_in_progress In-progress HTTP requests.")
            lines.append("# TYPE devnexus_http_requests_in_progress gauge")
            lines.append(f"devnexus_http_requests_in_progress {self.http_requests_in_progress}")
            return "\n".join(lines) + "\n"


def _esc(value: str) -> str:
    return value.replace("\\", "\\\\").replace("\n", "\\n").replace('"', '\\"')


_registry: _MetricsRegistry | None = None
_registry_lock = threading.Lock()


def get_registry() -> _MetricsRegistry:
    global _registry
    if _registry is None:
        with _registry_lock:
            if _registry is None:
                _registry = _MetricsRegistry()
    return _registry


def reset_registry() -> None:
    get_registry().reset()


def safe_route_template(request) -> str:
    """Return route template when available to avoid unbounded path cardinality."""
    try:
        route = getattr(request, "scope", {}).get("route")
        path = getattr(route, "path", None)
        if isinstance(path, str) and path:
            return path
    except Exception:
        pass
    try:
        raw = str(getattr(getattr(request, "url", None), "path", "") or "")
    except Exception:
        raw = ""
    if not raw:
        return "unknown"
    parts = []
    for seg in raw.strip("/").split("/"):
        if not seg:
            continue
        if seg.isdigit() or len(seg) > 32:
            parts.append("{id}")
        else:
            parts.append(seg)
    return "/" + "/".join(parts) if parts else "/"
