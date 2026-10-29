from fastapi.testclient import TestClient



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



def test_latest_version_is_unique_and_compare_works(client: TestClient) -> None:
    first = client.post(
        "/api/versions",
        json=version_payload("1.0.0", is_latest=True),
    )
    second = client.post(
        "/api/versions",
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


def test_release_identity_and_download_url_are_canonical(client: TestClient) -> None:
    payload = version_payload("2.0.0", is_latest=True)
    payload["name"] = "Untrusted release name"
    payload["download_url"] = "https://example.invalid/payload.zip"

    response = client.post("/api/versions", json=payload)

    assert response.status_code == 201
    release = response.json()
    assert release["name"] == "Backlog2Redmine v2.0.0"
    assert release["download_url"].endswith("/v2.0.0/Backlog2Redmine-v2.0.0.zip")


def test_reregistering_version_preserves_original_release_date(client: TestClient) -> None:
    original = version_payload("2.0.1", is_latest=True)
    original["release_date"] = "2026-07-04T09:30:00Z"
    original["description"] = "Original release"
    first = client.post("/api/versions", json=original)

    rerun = version_payload("2.0.1", is_latest=True)
    rerun["release_date"] = "2026-07-05T16:45:00Z"
    rerun["description"] = "Metadata refreshed by CI"
    second = client.post("/api/versions", json=rerun)

    assert first.status_code == 201
    assert second.status_code == 201
    assert second.json()["id"] == first.json()["id"]
    assert second.json()["release_date"] == first.json()["release_date"]
    assert second.json()["description"] == "Metadata refreshed by CI"

def test_version_update_and_delete_routes_are_not_public(client: TestClient) -> None:
    release = client.post(
        "/api/versions",
        json=version_payload("2.1.0", is_latest=True),
    ).json()

    update = client.put(f"/api/versions/{release['id']}", json={"description": "tampered"})
    delete = client.delete(f"/api/versions/{release['id']}")

    assert update.status_code == 405
    assert delete.status_code == 405

def test_invalid_version_payload_is_rejected(client: TestClient) -> None:
    response = client.post("/api/versions/compare", json={"current_version": "not a version"})
    assert response.status_code == 422


def test_multi_product_support_and_isolation(client: TestClient) -> None:
    # 1. Register version 1.0.0 for backlog2redmine
    b2r_res = client.post(
        "/api/versions",
        json={
            "name": "Backlog2Redmine v1.0.0",
            "version_number": "1.0.0",
            "is_latest": True,
            "product_slug": "backlog2redmine",
            "changelog": [{"text": "B2R initial release", "type": "Added"}],
        },
    )
    assert b2r_res.status_code == 201
    assert b2r_res.json()["name"] == "Backlog2Redmine v1.0.0"
    assert "b2r" in b2r_res.json()["download_url"]

    # 2. Register SAME version number 1.0.0 for table-schema without conflict
    ts_res = client.post(
        "/api/versions",
        json={
            "name": "Table Schema v1.0.0",
            "version_number": "1.0.0",
            "is_latest": True,
            "product_slug": "table-schema",
            "changelog": [{"text": "Table Schema initial release", "type": "Added"}],
        },
    )
    assert ts_res.status_code == 201
    ts_data = ts_res.json()
    assert ts_data["name"] == "Table Schema v1.0.0"
    assert ts_data["product_slug"] == "table-schema"
    assert "conghiep1997/table-schema" in ts_data["download_url"]
    assert "tableschema-v1.0.0.zip" in ts_data["download_url"]

    # 3. Both are latest in their respective products
    b2r_latest = client.get("/api/versions/latest?product=backlog2redmine").json()
    ts_latest = client.get("/api/versions/latest?product=table-schema").json()
    assert b2r_latest["version_number"] == "1.0.0"
    assert b2r_latest["product_slug"] == "backlog2redmine"
    assert ts_latest["version_number"] == "1.0.0"
    assert ts_latest["product_slug"] == "table-schema"

    # 4. Filter list by product
    b2r_list = client.get("/api/versions?product=backlog2redmine").json()
    ts_list = client.get("/api/versions?product=table-schema").json()
    assert all(item["product_slug"] == "backlog2redmine" for item in b2r_list)
    assert all(item["product_slug"] == "table-schema" for item in ts_list)
    assert len(ts_list) == 1

    # 5. Compare scoped to product
    client.post(
        "/api/versions",
        json={
            "name": "Table Schema v1.1.0",
            "version_number": "1.1.0",
            "is_latest": True,
            "product_slug": "table-schema",
        },
    )
    compare_ts = client.post(
        "/api/versions/compare",
        json={"current_version": "1.0.0", "product_slug": "table-schema"},
    ).json()
    assert compare_ts["latest_version"] == "1.1.0"
    assert compare_ts["is_up_to_date"] is False

    # Backlog2Redmine is unaffected
    compare_b2r = client.post(
        "/api/versions/compare",
        json={"current_version": "1.0.0", "product_slug": "backlog2redmine"},
    ).json()
    assert compare_b2r["latest_version"] == "1.0.0"
    assert compare_b2r["is_up_to_date"] is True

