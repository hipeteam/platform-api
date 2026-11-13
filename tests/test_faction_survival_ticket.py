"""Unit and integration tests for Faction Survival realtime ticket API."""

import time
from fastapi.testclient import TestClient

from app.models.faction_survival_ticket import FactionSurvivalTicketNonce
from app.services.faction_survival.tickets import (
    TICKET_TTL_MS,
    FactionSurvivalTicketValidator,
    issue_ticket,
)


def test_faction_survival_ticket_unauthenticated(client: TestClient) -> None:
    """Unauthenticated requests without Authorization header must return 401."""
    res = client.post(
        "/api/realtime/games/faction-survival/ticket",
        json={"room_id": "fs-room-test"},
    )
    assert res.status_code == 401


def test_faction_survival_ticket_invalid_bearer_token(client: TestClient) -> None:
    """Invalid bearer token must return 401."""
    res = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers={"Authorization": "Bearer invalid_garbage_token"},
        json={"room_id": "fs-room-test"},
    )
    assert res.status_code == 401


def test_faction_survival_ticket_validation_error(client: TestClient) -> None:
    """Missing required room_id returns 422 Unprocessable Entity."""
    # Register player first
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "fs_test_user1",
            "email": "fs1@example.com",
            "display_name": "FS Player 1",
            "password": "secret_password_123",
        },
    )
    assert registered.status_code == 201
    token = registered.json()["token"]
    headers = {"Authorization": f"Bearer {token}"}

    res = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers=headers,
        json={},
    )
    assert res.status_code == 422


def test_faction_survival_ticket_authenticated_success(client: TestClient) -> None:
    """Authenticated request returns valid ticket scoped to faction-survival and player."""
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "fs_test_user2",
            "email": "fs2@example.com",
            "display_name": "FS Player 2",
            "password": "secret_password_123",
        },
    )
    assert registered.status_code == 201
    reg_data = registered.json()
    token = reg_data["token"]
    player_id = reg_data["player"]["id"]
    headers = {"Authorization": f"Bearer {token}"}

    room_id = "fs-match-9988"
    response = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers=headers,
        json={"room_id": room_id, "preferred_role": "VOLUNTEER_ZOMBIE"},
    )
    assert response.status_code == 200
    data = response.json()

    assert data["player_id"] == player_id
    assert data["room_id"] == room_id
    assert "ticket" in data
    assert "ws_url" in data
    assert data["ws_url"] == "ws://testserver/api/realtime/games/faction-survival/ws"
    assert data["expires_at"] > int(time.time() * 1000)

    ticket = data["ticket"]
    assert "." not in ticket  # opaque server-stored ticket, not a signed payload
    assert data["expires_at"] <= int(time.time() * 1000) + TICKET_TTL_MS

    validator = client.app.state.faction_survival_ticket_validator
    payload, error = validator.validate(ticket, room_id)
    assert error is None
    assert payload["playerId"] == player_id
    assert payload["roomId"] == room_id
    assert payload["gameId"] == "faction-survival"
    assert payload["protocolVersion"] == 1
    assert payload["preferredRole"] == "VOLUNTEER_ZOMBIE"
    assert validator.validate(ticket, room_id) == (None, "TICKET_ALREADY_USED")


def test_faction_survival_ticket_uses_forwarded_https_origin(client: TestClient) -> None:
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "fs_test_forwarded",
            "email": "fs-forwarded@example.com",
            "display_name": "FS Forwarded",
            "password": "secret_password_123",
        },
    )
    assert registered.status_code == 201

    response = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers={
            "Authorization": f"Bearer {registered.json()['token']}",
            "Host": "api.example.com",
            "X-Forwarded-Proto": "https",
        },
        json={"room_id": "fs-room-forwarded"},
    )

    assert response.status_code == 200
    assert response.json()["ws_url"] == "wss://api.example.com/api/realtime/games/faction-survival/ws"


def test_faction_survival_ticket_without_preferred_role(client: TestClient) -> None:
    """preferred_role is optional; ticket is valid without it."""
    registered = client.post(
        "/api/anima/accounts/register",
        json={
            "username": "fs_test_user3",
            "email": "fs3@example.com",
            "display_name": "FS Player 3",
            "password": "secret_password_123",
        },
    )
    assert registered.status_code == 201
    token = registered.json()["token"]
    headers = {"Authorization": f"Bearer {token}"}

    response = client.post(
        "/api/realtime/games/faction-survival/ticket",
        headers=headers,
        json={"room_id": "fs-room-norole"},
    )
    assert response.status_code == 200
    data = response.json()
    payload, error = client.app.state.faction_survival_ticket_validator.validate(
        data["ticket"], "fs-room-norole"
    )
    assert error is None
    assert "preferredRole" not in payload
    assert payload["roomId"] == "fs-room-norole"


def test_faction_survival_ticket_validator_scopes_expiration_and_replay(client):
    now_ms = int(time.time() * 1000)
    clock = [now_ms]
    session_factory = client.app.state.auth_session_factory
    validator = FactionSurvivalTicketValidator(
        clock_ms=lambda: clock[0],
        session_factory=session_factory,
    )

    def issue(player_id, room_id, at=None):
        with session_factory() as db:
            return issue_ticket(db, player_id, room_id, None, now_ms=at if at is not None else now_ms)

    ticket, _ = issue("player-1", "room-1")
    payload, error = validator.validate(ticket, "room-1")
    assert error is None
    assert payload["playerId"] == "player-1"
    assert validator.validate(ticket, "room-1") == (None, "TICKET_ALREADY_USED")
    other_worker_validator = FactionSurvivalTicketValidator(
        clock_ms=lambda: clock[0],
        session_factory=session_factory,
    )
    assert other_worker_validator.validate(ticket, "room-1") == (None, "TICKET_ALREADY_USED")

    other_ticket, _ = issue("player-2", "room-1")
    assert validator.validate(other_ticket, "room-2") == (None, "TICKET_INVALID")
    assert validator.validate(other_ticket, "room-1")[1] is None
    assert validator.validate("malformed", "room-1") == (None, "TICKET_INVALID")
    assert validator.validate("", "room-1") == (None, "TICKET_INVALID")

    expired_ticket, expired_at = issue("player-3", "room-1")
    clock[0] = expired_at + 1
    assert validator.validate(expired_ticket, "room-1") == (None, "TICKET_EXPIRED")
