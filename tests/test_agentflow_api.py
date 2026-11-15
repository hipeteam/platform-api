"""AgentFlow control-plane API tests (CRUD, runtime protocol, run state machine)."""

from uuid import UUID

import pytest
from fastapi.testclient import TestClient

from app.services.ai_hub.security import AuthenticatedIdentity, require_ai_hub_admin

ADMIN_SUBJECT = "11111111-1111-1111-1111-111111111111"
BASE = "/api/admin/agentflow"


@pytest.fixture
def admin_client(client: TestClient):
    identity = AuthenticatedIdentity(
        issuer="test://agentflow",
        subject=ADMIN_SUBJECT,
        display_name="AgentFlow Test Admin",
        roles=("admin",),
        scopes=("ai_hub:admin",),
    )
    client.app.dependency_overrides[require_ai_hub_admin] = lambda: identity
    yield client
    client.app.dependency_overrides.pop(require_ai_hub_admin, None)


def _pair_runtime(client: TestClient) -> dict:
    response = client.post(f"{BASE}/runtime/pair", json={"name": "local-windows"})
    assert response.status_code == 201, response.text
    payload = response.json()
    assert payload["pairing_token"]
    assert payload["status"] == "pending"
    return payload


def _connect_runtime(client: TestClient, pairing_token: str) -> dict:
    response = client.post(
        f"{BASE}/runtime/connect", json={"pairing_token": pairing_token}
    )
    assert response.status_code == 200, response.text
    return response.json()


def _runtime_headers(jwt_token: str) -> dict:
    return {"Authorization": f"Bearer {jwt_token}"}


def _create_workflow(client: TestClient, steps: list, name: str = "Smoke flow") -> dict:
    response = client.post(
        f"{BASE}/workflows",
        json={"name": name, "mode": "manual", "definition": {"steps": steps}},
    )
    assert response.status_code == 201, response.text
    return response.json()


def _poll_commands(client: TestClient, jwt_token: str) -> list:
    response = client.post(
        f"{BASE}/runtime/commands",
        headers=_runtime_headers(jwt_token),
        json={"wait_seconds": 0},
    )
    assert response.status_code in (200, 204), response.text
    if response.status_code == 204:
        return []
    return response.json()["commands"]


def _submit_success(client: TestClient, jwt_token: str, command_id: str, output: str = "ok"):
    response = client.post(
        f"{BASE}/runtime/results",
        headers=_runtime_headers(jwt_token),
        json={
            "results": [
                {
                    "command_id": command_id,
                    "status": "success",
                    "output": output,
                    "artifacts": [],
                    "duration_ms": 12,
                }
            ]
        },
    )
    assert response.status_code == 200, response.text
    return response.json()


# ---------------------------------------------------------------------------
# CRUD
# ---------------------------------------------------------------------------
def test_agentflow_requires_admin_identity(client: TestClient):
    assert client.get(f"{BASE}/agents").status_code in (401, 403, 503)


def test_agents_crud(admin_client: TestClient):
    created = admin_client.post(
        f"{BASE}/agents",
        json={
            "name": "Builder",
            "role": "builder",
            "engine": "mock",
            "capabilities": ["edit"],
            "permissions": {"write": True},
        },
    )
    assert created.status_code == 201, created.text
    agent = created.json()
    assert agent["capabilities"] == ["edit"]
    assert agent["permissions"] == {"write": True}

    listed = admin_client.get(f"{BASE}/agents")
    assert listed.status_code == 200
    assert len(listed.json()) == 1

    patched = admin_client.patch(
        f"{BASE}/agents/{agent['id']}", json={"enabled": False, "capabilities": []}
    )
    assert patched.status_code == 200
    assert patched.json()["enabled"] is False
    assert patched.json()["capabilities"] == []

    deleted = admin_client.delete(f"{BASE}/agents/{agent['id']}")
    assert deleted.status_code == 204
    assert admin_client.get(f"{BASE}/agents").json() == []


def test_providers_workspaces_mcp_skills_crud(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)

    provider = admin_client.post(
        f"{BASE}/providers",
        json={"name": "local", "type": "cli", "config_schema": {"bin": "kilo"}},
    )
    assert provider.status_code == 201, provider.text
    assert provider.json()["config_schema"] == {"bin": "kilo"}
    provider_id = provider.json()["id"]
    assert admin_client.patch(
        f"{BASE}/providers/{provider_id}", json={"enabled": False}
    ).json()["enabled"] is False
    assert admin_client.delete(f"{BASE}/providers/{provider_id}").status_code == 204

    workspace = admin_client.post(
        f"{BASE}/workspaces",
        json={"name": "repo", "path": "C:\\Projects\\repo"},
        params={"runtime_id": runtime["id"]},
    )
    assert workspace.status_code == 201, workspace.text
    assert workspace.json()["runtime_id"] == runtime["id"]

    mcp = admin_client.post(
        f"{BASE}/mcp",
        json={
            "name": "filesystem",
            "transport": "stdio",
            "config": {"command": "npx"},
            "allowed_tools": ["read_file"],
        },
    )
    assert mcp.status_code == 201, mcp.text
    assert mcp.json()["allowed_tools"] == ["read_file"]

    skill = admin_client.post(
        f"{BASE}/skills",
        json={
            "name": "review",
            "version": "1.0.0",
            "config": {"path": "skills/review"},
            "permissions": {"read": True},
        },
    )
    assert skill.status_code == 201, skill.text
    assert skill.json()["permissions"] == {"read": True}
    skill_id = skill.json()["id"]
    assert admin_client.patch(
        f"{BASE}/skills/{skill_id}", json={"enabled": False}
    ).status_code == 200


def test_settings_are_persisted(admin_client: TestClient):
    response = admin_client.patch(
        f"{BASE}/settings",
        json={"execution_timeout_default": 900, "max_retries_default": 1},
    )
    assert response.status_code == 200, response.text
    assert response.json()["execution_timeout_default"] == 900

    fetched = admin_client.get(f"{BASE}/settings")
    assert fetched.status_code == 200
    assert fetched.json()["execution_timeout_default"] == 900
    assert fetched.json()["max_retries_default"] == 1
    # Unchanged values keep their defaults.
    assert fetched.json()["artifact_retention_days"] == 30


def test_workflow_run_endpoint_creates_run(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    connect = _connect_runtime(admin_client, runtime["pairing_token"])
    workflow = _create_workflow(admin_client, [{"id": "only", "prompt": "hi"}])

    response = admin_client.post(
        f"{BASE}/workflows/{workflow['id']}/run",
        json={"runtime_id": connect["runtime_id"]},
    )
    assert response.status_code == 201, response.text
    assert response.json()["workflow_id"] == workflow["id"]
    assert response.json()["status"] in {"running", "waiting_approval"}


# ---------------------------------------------------------------------------
# Runtime protocol + execution
# ---------------------------------------------------------------------------
def test_runtime_protocol_requires_token(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    assert (
        admin_client.post(f"{BASE}/runtime/heartbeat", json={}).status_code == 401
    )
    assert (
        admin_client.post(f"{BASE}/runtime/commands", json={}).status_code == 401
    )

    bad = admin_client.post(
        f"{BASE}/runtime/heartbeat",
        headers=_runtime_headers("not-a-token"),
        json={},
    )
    assert bad.status_code == 401
    assert runtime["status"] == "pending"


def test_connect_refresh_and_heartbeat(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    first = _connect_runtime(admin_client, runtime["pairing_token"])
    second = _connect_runtime(admin_client, runtime["pairing_token"])
    assert second["runtime_id"] == first["runtime_id"]

    # A refreshed token supersedes the previous one.
    stale = admin_client.post(
        f"{BASE}/runtime/heartbeat",
        headers=_runtime_headers(first["jwt_token"]),
        json={},
    )
    assert stale.status_code == 401

    heartbeat = admin_client.post(
        f"{BASE}/runtime/heartbeat",
        headers=_runtime_headers(second["jwt_token"]),
        json={"status": "connected"},
    )
    assert heartbeat.status_code == 200, heartbeat.text
    assert heartbeat.json()["ok"] is True

    status = admin_client.get(f"{BASE}/runtime/status")
    assert status.status_code == 200
    assert status.json()["status"] == "connected"
    assert status.json()["id"] == first["runtime_id"]


def test_connect_rejects_invalid_pairing_token(admin_client: TestClient):
    response = admin_client.post(
        f"{BASE}/runtime/connect", json={"pairing_token": "wrong-token"}
    )
    assert response.status_code == 401


def test_full_run_success_advances_workflow(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    connect = _connect_runtime(admin_client, runtime["pairing_token"])
    jwt_token = connect["jwt_token"]
    workflow = _create_workflow(
        admin_client,
        [
            {"id": "analyze", "prompt": "analyze", "next": ["build"]},
            {"id": "build", "prompt": "build"},
        ],
    )

    started = admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    )
    assert started.status_code == 201, started.text
    run = started.json()
    assert run["status"] == "running"
    assert run["current_step_id"] == "analyze"

    commands = _poll_commands(admin_client, jwt_token)
    assert len(commands) == 1
    assert commands[0]["payload"]["input"]["prompt"] == "analyze"
    assert commands[0]["payload"]["step_id"] == "analyze"

    _submit_success(admin_client, jwt_token, commands[0]["command_id"], '{"summary": "done"}')

    detail = admin_client.get(f"{BASE}/runs/{run['id']}/detail")
    assert detail.status_code == 200, detail.text
    payload = detail.json()
    assert payload["status"] == "running"
    assert [step["step_id"] for step in payload["steps"]] == ["analyze", "build"]
    analyze_step = payload["steps"][0]
    assert analyze_step["status"] == "completed"
    assert "done" in analyze_step["output_artifact_ref"]

    build_commands = _poll_commands(admin_client, jwt_token)
    assert len(build_commands) == 1
    assert build_commands[0]["payload"]["step_id"] == "build"
    _submit_success(admin_client, jwt_token, build_commands[0]["command_id"], "built")

    completed = admin_client.get(f"{BASE}/runs/{run['id']}/detail").json()
    assert completed["status"] == "completed"
    assert completed["completed_at"] is not None
    assert all(step["status"] == "completed" for step in completed["steps"])
    assert _poll_commands(admin_client, jwt_token) == []


def test_command_requires_processing_ack_and_rejects_foreign_runtime(
    admin_client: TestClient,
):
    runtime = _pair_runtime(admin_client)
    connect = _connect_runtime(admin_client, runtime["pairing_token"])
    workflow = _create_workflow(admin_client, [{"id": "one", "prompt": "one"}])
    admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    )
    command = _poll_commands(admin_client, connect["jwt_token"])[0]

    ack = admin_client.post(
        f"{BASE}/runtime/commands/{command['command_id']}/start",
        headers=_runtime_headers(connect["jwt_token"]),
    )
    assert ack.status_code == 200, ack.text

    # A second runtime cannot read or acknowledge the first runtime's commands.
    other = _pair_runtime(admin_client)
    other_connect = _connect_runtime(admin_client, other["pairing_token"])
    assert _poll_commands(admin_client, other_connect["jwt_token"]) == []
    foreign = admin_client.post(
        f"{BASE}/runtime/commands/{command['command_id']}/start",
        headers=_runtime_headers(other_connect["jwt_token"]),
    )
    assert foreign.status_code == 404


def test_run_fails_when_runtime_is_not_connected(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    workflow = _create_workflow(admin_client, [{"id": "one", "prompt": "one"}])
    response = admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    )
    assert response.status_code == 201, response.text
    assert response.json()["status"] == "failed"

    detail = admin_client.get(f"{BASE}/runs/{response.json()['id']}/detail").json()
    assert detail["steps"][0]["status"] == "failed"
    assert "not connected" in (detail["steps"][0]["error_summary"] or "").lower()


def test_approval_blocks_then_resumes_run(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    connect = _connect_runtime(admin_client, runtime["pairing_token"])
    jwt_token = connect["jwt_token"]
    workflow = _create_workflow(
        admin_client,
        [
            {
                "id": "deploy",
                "prompt": "deploy",
                "requires_approval": True,
                "risk_level": "high",
                "action": "deploy_production",
            }
        ],
    )

    started = admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    ).json()
    assert started["status"] == "waiting_approval"
    assert _poll_commands(admin_client, jwt_token) == []

    approvals = admin_client.get(f"{BASE}/approvals", params={"pending_only": True}).json()
    assert len(approvals) == 1
    assert approvals[0]["risk_level"] == "high"

    resolved = admin_client.post(
        f"{BASE}/approvals/{approvals[0]['id']}/resolve",
        json={"status": "approved", "resolution_note": "looks good"},
    )
    assert resolved.status_code == 200, resolved.text
    assert resolved.json()["resolved_by"] == ADMIN_SUBJECT

    commands = _poll_commands(admin_client, jwt_token)
    assert len(commands) == 1
    _submit_success(admin_client, jwt_token, commands[0]["command_id"], "deployed")

    detail = admin_client.get(f"{BASE}/runs/{started['id']}/detail").json()
    assert detail["status"] == "completed"


def test_approval_rejection_fails_run(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    _connect_runtime(admin_client, runtime["pairing_token"])
    workflow = _create_workflow(
        admin_client,
        [{"id": "deploy", "prompt": "deploy", "requires_approval": True}],
    )
    started = admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    ).json()

    approval = admin_client.get(f"{BASE}/approvals").json()[0]
    admin_client.post(
        f"{BASE}/approvals/{approval['id']}/resolve",
        json={"status": "rejected", "resolution_note": "no"},
    )

    detail = admin_client.get(f"{BASE}/runs/{started['id']}/detail").json()
    assert detail["status"] == "failed"
    assert detail["steps"][0]["status"] == "failed"


def test_cancel_run_cancels_steps_and_commands(admin_client: TestClient):
    runtime = _pair_runtime(admin_client)
    connect = _connect_runtime(admin_client, runtime["pairing_token"])
    workflow = _create_workflow(admin_client, [{"id": "one", "prompt": "one"}])
    started = admin_client.post(
        f"{BASE}/runs/start",
        json={"workflow_id": workflow["id"], "runtime_id": runtime["id"]},
    ).json()
    command = _poll_commands(admin_client, connect["jwt_token"])[0]

    cancelled = admin_client.post(f"{BASE}/runs/{started['id']}/cancel")
    assert cancelled.status_code == 200, cancelled.text
    assert cancelled.json()["status"] == "cancelled"

    detail = admin_client.get(f"{BASE}/runs/{started['id']}/detail").json()
    assert detail["steps"][0]["status"] == "cancelled"
    assert _poll_commands(admin_client, connect["jwt_token"]) == []

    # Late results for a cancelled run are ignored.
    _submit_success(admin_client, connect["jwt_token"], command["command_id"])
    after = admin_client.get(f"{BASE}/runs/{started['id']}/detail").json()
    assert after["status"] == "cancelled"


def test_list_missing_run_returns_404(admin_client: TestClient):
    missing = UUID("22222222-2222-2222-2222-222222222222")
    assert admin_client.get(f"{BASE}/runs/{missing}").status_code == 404
    assert admin_client.get(f"{BASE}/runs/{missing}/detail").status_code == 404
