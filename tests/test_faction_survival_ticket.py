"""Unit and integration tests for Faction Survival realtime ticket API."""

import base64
import hashlib
import hmac
import json
import time
from fastapi.testclient import TestClient

from app.routes.faction_survival import (
    _DEFAULT_DEV_SECRET,
    _GAME_ID,
    _PROTOCOL_VERSION,
    _sign_ticket,
)
from app.services.faction_survival.tickets import FactionSurvivalTicketValidator


def _decode_ticket(ticket: str) -> tuple[dict, str]:
    """Helper to split ticket and decode payload."""
    parts = ticket.split(".")
    assert len(parts) == 2, f"Ticket must be 'payload.signature', got {ticket}"
    raw_payload, raw_sig = parts
    # Add back base64 padding if needed
    rem = len(raw_payload) % 4
    padded = raw_payload + ("=" * (4 - rem) if rem else "")
    payload_json = base64.urlsafe_b64decode(padded.encode("utf-8")).decode("utf-8")
    return json.loads(payload_json), raw_sig


def test_sign_ticket_helper_format_and_signature():
    """Unit test the pure _sign_ticket helper."""
    secret = "test_secret_for_ticket_signing_32chars!"
    ticket, expires_at = _sign_ticket(
        player_id="player-123",
        room_id="room-alpha",
        preferred_role="VOLUNTEER_ZOMBIE",
        secret=secret,
    )

    payload, sig = _decode_ticket(ticket)
    assert payload["playerId"] == "player-123"
    assert payload["roomId"] == "room-alpha"
    assert payload["gameId"] == _GAME_ID
    assert payload["protocolVersion"] == _PROTOCOL_VERSION
    assert payload["preferredRole"] == "VOLUNTEER_ZOMBIE"
    assert payload["expiresAt"] == expires_at
    assert "nonce" in payload
    assert "ticketId" in payload

    # Re-verify HMAC signature against encoded payload
    raw_payload = ticket.split(".")[0]
    expected_sig_bytes = hmac.new(
        secret.encode("utf-8"),
        raw_payload.encode("utf-8"),
        hashlib.sha256,
    ).digest()
    expected_sig = base64.urlsafe_b64encode(expected_sig_bytes).decode("utf-8").rstrip("=")
    assert sig == expected_sig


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

    # Decode and verify payload
    payload, sig = _decode_ticket(data["ticket"])
    assert payload["playerId"] == player_id
    assert payload["roomId"] == room_id
    assert payload["gameId"] == "faction-survival"
    assert payload["protocolVersion"] == 1
    assert payload["preferredRole"] == "VOLUNTEER_ZOMBIE"
    assert payload["expiresAt"] == data["expires_at"]

    # Verify signature with default dev secret
    raw_payload = data["ticket"].split(".")[0]
    expected_sig_bytes = hmac.new(
        _DEFAULT_DEV_SECRET.encode("utf-8"),
        raw_payload.encode("utf-8"),
        hashlib.sha256,
    ).digest()
    expected_sig = base64.urlsafe_b64encode(expected_sig_bytes).decode("utf-8").rstrip("=")
    assert sig == expected_sig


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
    payload, _ = _decode_ticket(data["ticket"])
    assert "preferredRole" not in payload
    assert payload["roomId"] == "fs-room-norole"


def test_faction_survival_ticket_validator_scopes_expiration_and_replay(client):
    now_ms = int(time.time() * 1000)
    ticket, _ = _sign_ticket("player-1", "room-1", None, "validator-secret-32-characters-long")
    clock = [now_ms]
    session_factory = client.app.state.auth_session_factory
    validator = FactionSurvivalTicketValidator(
        "validator-secret-32-characters-long",
        clock_ms=lambda: clock[0],
        session_factory=session_factory,
    )

    payload, error = validator.validate(ticket, "room-1")
    assert error is None
    assert payload["playerId"] == "player-1"
    assert validator.validate(ticket, "room-1") == (None, "TICKET_ALREADY_USED")
    other_worker_validator = FactionSurvivalTicketValidator(
        "validator-secret-32-characters-long",
        clock_ms=lambda: clock[0],
        session_factory=session_factory,
    )
    assert other_worker_validator.validate(ticket, "room-1") == (None, "TICKET_ALREADY_USED")

    other_ticket, _ = _sign_ticket("player-2", "room-1", None, "validator-secret-32-characters-long")
    assert validator.validate(other_ticket, "room-2") == (None, "TICKET_INVALID")
    assert validator.validate("malformed", "room-1") == (None, "TICKET_INVALID")

    expired_ticket, expired_at = _sign_ticket("player-3", "room-1", None, "validator-secret-32-characters-long")
    clock[0] = expired_at + 1
    assert validator.validate(expired_ticket, "room-1") == (None, "TICKET_EXPIRED")
