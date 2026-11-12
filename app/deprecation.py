"""API deprecation utilities."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date

from fastapi import Response


@dataclass(frozen=True)
class DeprecationInfo:
    deprecated: bool = True
    sunset: date | None = None
    successor: str | None = None
    note: str | None = None

    def apply(self, response: Response) -> None:
        if not self.deprecated:
            return
        response.headers["Deprecation"] = "true"
        if self.sunset:
            response.headers["Sunset"] = self.sunset.isoformat()
        if self.successor:
            response.headers["Link"] = f'<{self.successor}>; rel="successor-version"'
        if self.note:
            response.headers["X-API-Deprecation-Note"] = self.note


def apply_deprecation(response: Response, info: DeprecationInfo | None) -> Response:
    if info:
        info.apply(response)
    return response
