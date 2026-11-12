"""Recovered regression coverage for F-001 (Phase 3.4.3.2).

Covers generic/protected endpoints previously exercised by the deleted
`test_performance_regression.py` without coupling to removed Capital Flow
settings and without strict/flaky timing thresholds.

Readiness assertions validate the current endpoint contract when the app
environment allows it; failures caused by unrelated/provenance-unknown
working-tree changes are reported separately in validation.
"""

from __future__ import annotations

import time

from fastapi.testclient import TestClient


def test_health_endpoint_contract(client: TestClient) -> None:
    response = client.get("/api/health")
    assert response.status_code == 200
    payload = response.json()
    assert payload.get("status") == "ok"
    assert isinstance(payload.get("service"), str) and payload["service"]


def test_health_endpoint_responsive_sanity(client: TestClient) -> None:
    # Warm-up to reduce import/cold-start skew; loose sanity bound only (non-flaky).
    client.get("/api/health")
    start = time.perf_counter()
    response = client.get("/api/health")
    elapsed_ms = (time.perf_counter() - start) * 1000
    assert response.status_code == 200
    assert elapsed_ms < 2000, f"health endpoint took {elapsed_ms:.1f}ms (sanity < 2000ms)"


def test_readiness_endpoint_contract(client: TestClient) -> None:
    response = client.get("/api/ready")
    assert response.status_code in (200, 503)
    payload = response.json()
    assert payload.get("status") in ("ready", "not_ready")
    assert isinstance(payload.get("service"), str) and payload["service"]
    checks = payload.get("checks")
    assert isinstance(checks, dict)
    assert "database" in checks


def test_versions_list_endpoint_contract(client: TestClient) -> None:
    response = client.get("/api/versions")
    assert response.status_code == 200
    payload = response.json()
    assert isinstance(payload, list)


def test_battle_pets_starters_endpoint_contract(client: TestClient) -> None:
    response = client.get("/api/battle-pets/starters")
    assert response.status_code == 200
    starters = response.json()
    assert isinstance(starters, list)
    assert len(starters) == 5
    starter_ids = {item["id"] for item in starters}
    assert {"ember_wolf", "moss_golem"}.issubset(starter_ids)
    for item in starters:
        assert item.get("id")
        assert item.get("name")
        assert item.get("element")
        assert item.get("role")
