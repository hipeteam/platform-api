from fastapi.testclient import TestClient


def test_scheduler_wake_fails_closed_when_secret_is_not_configured(client: TestClient) -> None:
    response = client.post("/api/scheduler/event-wake")

    assert response.status_code == 503


def test_scheduler_wake_rejects_invalid_secret(client: TestClient) -> None:
    client.app.state.settings.scheduler_secret = "test_scheduler_secret_32_characters_min"

    response = client.post(
        "/api/scheduler/event-wake",
        headers={"Authorization": "Bearer wrong-secret"},
    )

    assert response.status_code == 401


def test_scheduler_wake_accepts_configured_secret(client: TestClient) -> None:
    client.app.state.settings.scheduler_secret = "test_scheduler_secret_32_characters_min"
    client.app.state.settings.realtime_mode = "ALWAYS_ON"

    response = client.post(
        "/api/scheduler/event-wake",
        headers={"x-scheduler-secret": "test_scheduler_secret_32_characters_min"},
    )

    assert response.status_code == 200
    payload = response.json()
    assert payload["success"] is True
    assert payload["result"]["status"] == "SUCCESS"
    assert payload["result"]["runId"]
    assert payload["result"]["triggeredAt"]


def test_scheduler_status_returns_schedule_and_mode(client: TestClient) -> None:
    response = client.get("/api/scheduler/status")

    assert response.status_code == 200
    payload = response.json()
    assert payload["mode"] == "AUTO"
    assert payload["timezone"] == "Asia/Ho_Chi_Minh"
    assert payload["schedules"][0]["id"] == "world_boss_daily_evening"


def test_admin_wake_requires_configured_key(client: TestClient) -> None:
    response = client.post("/api/admin/wake")

    assert response.status_code == 503


def test_admin_wake_accepts_configured_key(client: TestClient) -> None:
    client.app.state.settings.admin_api_key = "test_admin_api_key_32_characters_min"

    response = client.post(
        "/api/admin/wake",
        headers={"x-admin-key": "test_admin_api_key_32_characters_min"},
    )

    assert response.status_code == 200
    assert response.json()["status"] == "READY"


def test_realtime_wake_reports_fastapi_ready(client: TestClient) -> None:
    response = client.post("/api/realtime/wake")

    assert response.status_code == 200
    assert response.json()["status"] == "READY"
