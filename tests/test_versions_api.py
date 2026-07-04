from fastapi.testclient import TestClient


ADMIN_HEADERS = {"X-API-Key": "test-admin-key"}


def version_payload(version: str, *, is_latest: bool = False) -> dict:
    return {
        "name": f"Version {version}",
        "version_number": version,
        "is_latest": is_latest,
        "changelog": [{"text": f"Release {version}", "type": "Added"}],
    }


def test_health_readiness_and_security_headers(client: TestClient) -> None:
    health = client.get("/api/health")
    assert health.status_code == 200
    assert health.json()["status"] == "ok"
    assert health.headers["x-content-type-options"] == "nosniff"
    assert health.headers["x-frame-options"] == "DENY"

    readiness = client.get("/api/ready")
    assert readiness.status_code == 200
    assert readiness.json()["status"] == "ready"


def test_version_writes_require_admin_api_key(client: TestClient) -> None:
    missing = client.post("/api/versions", json=version_payload("1.0.0"))
    invalid = client.post(
        "/api/versions",
        headers={"X-API-Key": "wrong-key"},
        json=version_payload("1.0.0"),
    )

    assert missing.status_code == 401
    assert invalid.status_code == 401


def test_latest_version_is_unique_and_compare_works(client: TestClient) -> None:
    first = client.post(
        "/api/versions",
        headers=ADMIN_HEADERS,
        json=version_payload("1.0.0", is_latest=True),
    )
    second = client.post(
        "/api/versions",
        headers=ADMIN_HEADERS,
        json=version_payload("1.1.0", is_latest=True),
    )

    assert first.status_code == 201
    assert second.status_code == 201
    versions = client.get("/api/versions").json()
    assert sum(item["is_latest"] for item in versions) == 1
    assert next(item for item in versions if item["is_latest"])["version_number"] == "1.1.0"

    comparison = client.post("/api/versions/compare", json={"current_version": "1.0.0"})
    assert comparison.status_code == 200
    assert comparison.json()["is_up_to_date"] is False
    assert comparison.json()["latest_version"] == "1.1.0"


def test_deleting_latest_promotes_previous_release(client: TestClient) -> None:
    previous = client.post(
        "/api/versions",
        headers=ADMIN_HEADERS,
        json=version_payload("2.0.0"),
    ).json()
    latest = client.post(
        "/api/versions",
        headers=ADMIN_HEADERS,
        json=version_payload("2.1.0", is_latest=True),
    ).json()

    response = client.delete(f"/api/versions/{latest['id']}", headers=ADMIN_HEADERS)
    assert response.status_code == 204
    promoted = client.get("/api/versions/latest")
    assert promoted.status_code == 200
    assert promoted.json()["id"] == previous["id"]


def test_invalid_version_payload_is_rejected(client: TestClient) -> None:
    response = client.post("/api/versions/compare", json={"current_version": "not a version"})
    assert response.status_code == 422
