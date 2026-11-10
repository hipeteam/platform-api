"""Integration tests for the FastAPI-hosted Faction Survival WebSocket."""

import pytest
from fastapi.testclient import TestClient
from starlette.websockets import WebSocketDisconnect


def _issue_ticket(client: TestClient, suffix: str) -> dict:
    registration = client.post(
        "/api/anima/accounts/register",
        json={
            "username": f"fs_ws_{suffix}",
            "email": f"fs_ws_{suffix}@example.com",
            "display_name": f"FS WebSocket {suffix}",
            "password": "secret_password_123",
        },
    )
    assert registration.status_code == 201
    response = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers={"Authorization": f"Bearer {registration.json()['token']}"},
        json={"room_id": "fastapi-ws-room"},
    )
    assert response.status_code == 200
    return response.json()


def test_ticket_points_to_same_fastapi_service_and_websocket_joins(client: TestClient) -> None:
    ticket_data = _issue_ticket(client, "join")
    assert ticket_data["ws_url"] == "ws://testserver/api/realtime/games/faction-survival/ws"

    with client.websocket_connect("/api/realtime/games/faction-survival/ws") as websocket:
        websocket.send_json({"protocol": "v1", "type": "FS_PING", "timestamp": 123})
        assert websocket.receive_json() == {
            "protocol": "v1",
            "type": "FS_PONG",
            "timestamp": 123,
        }

        websocket.send_json({
            "protocol": "v1",
            "type": "FS_JOIN",
            "ticket": ticket_data["ticket"],
            "roomId": ticket_data["room_id"],
        })
        joined = websocket.receive_json()
        lobby = websocket.receive_json()
        websocket.close()

    assert joined["type"] == "FS_ROOM_JOINED"
    assert joined["playerId"] == ticket_data["player_id"]
    assert joined["isHost"] is True
    assert lobby["type"] == "FS_LOBBY_STATE"
    assert lobby["players"] == [{"playerId": ticket_data["player_id"], "isReady": False}]


def test_websocket_rejects_replayed_ticket(client: TestClient) -> None:
    ticket_data = _issue_ticket(client, "replay")
    join_message = {
        "protocol": "v1",
        "type": "FS_JOIN",
        "ticket": ticket_data["ticket"],
        "roomId": ticket_data["room_id"],
    }

    with client.websocket_connect("/api/realtime/games/faction-survival/ws") as websocket:
        websocket.send_json(join_message)
        assert websocket.receive_json()["type"] == "FS_ROOM_JOINED"
        assert websocket.receive_json()["type"] == "FS_LOBBY_STATE"
        websocket.close()

    with client.websocket_connect("/api/realtime/games/faction-survival/ws") as websocket:
        websocket.send_json(join_message)
        rejection = websocket.receive_json()
        with pytest.raises(WebSocketDisconnect):
            websocket.receive_json()

    assert rejection["type"] == "FS_ERROR"
    assert rejection["code"] == "TICKET_ALREADY_USED"


def test_websocket_rejects_disallowed_origin(client: TestClient) -> None:
    with pytest.raises(WebSocketDisconnect):
        with client.websocket_connect(
            "/api/realtime/games/faction-survival/ws",
            headers={"origin": "https://untrusted.example"},
        ):
            pass
