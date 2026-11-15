import base64
import json
import threading
import time
from datetime import datetime, timedelta, timezone

import pytest
from sqlalchemy.exc import IntegrityError

from app.models.happy_club import HappyClubTicketNonce
from app.schemas.happy_club import HC_GAME_ID, HC_PROTOCOL_VERSION, HC_TICKET_TTL_SECONDS
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service


def _decode_ticket(ticket: str) -> dict:
    raw = ticket.split(".", 1)[0]
    rem = len(raw) % 4
    padded = raw + ("=" * (4 - rem) if rem else "")
    return json.loads(base64.urlsafe_b64decode(padded.encode("utf-8")).decode("utf-8"))


@pytest.fixture(autouse=True)
def _reset_happy_club_state():
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()
    yield
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()


def _guest_headers(client):
    res = client.post("/api/auth/guest", json={"display_name": "Test Guest"})
    assert res.status_code == 201
    body = res.json()
    token = body["token"] or body["access_token"]
    return {"Authorization": f"Bearer {token}"}, body["player"]


def test_guest_bootstrap_issues_server_identity_and_reusable_session(client):
    headers, player = _guest_headers(client)
    assert player["id"]
    assert player["username"].startswith("guest_")
    assert player["role"] == "guest"
    assert player["is_active"] is True

    me = client.get("/api/anima/accounts/me", headers=headers)
    assert me.status_code == 200
    assert me.json()["id"] == player["id"]
    assert me.json()["username"] == player["username"]

    refreshed = client.post("/api/auth/refresh", headers=headers)
    assert refreshed.status_code == 200
    assert refreshed.json()["player"]["id"] == player["id"]


def test_happy_club_room_lifecycle_and_authorization(client):
    assert client.post("/api/happy-club/rooms", json={}).status_code == 401

    h1, p1 = _guest_headers(client)
    created = client.post("/api/happy-club/rooms", headers=h1, json={})
    assert created.status_code == 200
    room = created.json()
    assert len(room["room_code"]) == 6
    assert room["host_player_id"] == p1["id"]
    assert room["status"] == "lobby"
    assert room["player_count"] == 1

    info = client.get(f"/api/happy-club/rooms/{room['room_code']}", headers=h1)
    assert info.status_code == 200
    assert info.json()["players"][0]["player_id"] == p1["id"]
    assert info.json()["you_are_member"] is True

    h2, p2 = _guest_headers(client)
    joined = client.post("/api/happy-club/rooms/join", headers=h2, json={"room_code": room["room_code"]})
    assert joined.status_code == 200
    assert len(joined.json()["players"]) == 2

    last_code = room["room_code"]
    for i in range(3, 12):
        h, _ = _guest_headers(client)
        r = client.post("/api/happy-club/rooms/join", headers=h, json={"room_code": last_code})
        if i <= 10:
            assert r.status_code == 200
        else:
            assert r.status_code == 409
            assert "full" in r.json().get("detail", "").lower()


def test_happy_club_room_code_collision_retry(monkeypatch):
    store = rooms_service.reset_happy_club_room_store()
    existing = store.create_room("host-a", "HostA")

    seq = iter([existing.room_code, "ZZ9999"])
    monkeypatch.setattr(type(store), "_generate_code", lambda self: next(seq))
    room = store.create_room("host-b", "HostB")
    assert room.room_code == "ZZ9999"
    assert len(store._rooms_by_id) == 2


def test_ticket_issue_validate_rejects_tamper_wrong_scope_expired_replay(client):
    session_factory = client.session_factory
    h1, p1 = _guest_headers(client)
    room = client.post("/api/happy-club/rooms", headers=h1, json={}).json()

    issued = client.post("/api/happy-club/rooms/ticket", headers=h1, json={"room_code": room["room_code"]})
    assert issued.status_code == 200
    body = issued.json()
    assert body["player_id"] == p1["id"]
    assert body["room_code"] == room["room_code"]
    assert body["protocol_version"] == HC_PROTOCOL_VERSION
    assert body["expires_at"] > int(time.time() * 1000)

    payload = _decode_ticket(body["ticket"])
    assert payload["gameId"] == HC_GAME_ID
    assert payload["protocolVersion"] == HC_PROTOCOL_VERSION
    assert payload["playerId"] == p1["id"]
    assert payload["roomId"] == room["room_id"]
    assert "nonce" in payload and payload["nonce"]

    db = session_factory()
    try:
        consumed = tickets_service.verify_and_consume_ticket(db, body["ticket"], room["room_id"])
        assert consumed["sub"] == p1["id"]
    finally:
        db.close()

    db = session_factory()
    try:
        with pytest.raises(ValueError) as replay:
            tickets_service.verify_and_consume_ticket(db, body["ticket"], room["room_id"])
        assert "replay" in str(replay.value).lower() or "used" in str(replay.value).lower()
    finally:
        db.close()

    # wrong room
    other_room = client.post("/api/happy-club/rooms", headers=h1, json={}).json()
    wrong_room_ticket = client.post("/api/happy-club/rooms/ticket", headers=h1, json={"room_code": other_room["room_code"]}).json()["ticket"]
    db = session_factory()
    try:
        with pytest.raises(ValueError):
            tickets_service.verify_and_consume_ticket(db, wrong_room_ticket, room["room_id"])
    finally:
        db.close()

    # tamper signature
    body_b64, sig = wrong_room_ticket.split(".", 1)
    idx = min(5, len(sig) - 1)
    flipped = "A" if sig[idx] != "A" else "B"
    tampered = f"{body_b64}.{sig[:idx]}{flipped}{sig[idx + 1:]}"
    assert tampered != wrong_room_ticket
    db = session_factory()
    try:
        with pytest.raises(ValueError):
            tickets_service.verify_and_consume_ticket(db, tampered, other_room["room_id"])
    finally:
        db.close()

    # expired (fresh unconsumed nonce)
    expired_nonce = "expirednonce0001"
    db = session_factory()
    try:
        db.add(
            HappyClubTicketNonce(
                nonce=expired_nonce,
                subject_id=p1["id"],
                room_id=other_room["room_id"],
                created_at=datetime.now(timezone.utc) - timedelta(seconds=120),
                expires_at=datetime.now(timezone.utc) - timedelta(seconds=10),
                consumed_at=None,
            )
        )
        db.commit()
    finally:
        db.close()
    expired_payload = {
        "sub": p1["id"],
        "playerId": p1["id"],
        "roomId": other_room["room_id"],
        "roomCode": other_room["room_code"],
        "gameId": HC_GAME_ID,
        "v": HC_PROTOCOL_VERSION,
        "protocolVersion": HC_PROTOCOL_VERSION,
        "nonce": expired_nonce,
        "ticketId": expired_nonce,
        "exp": int(time.time() * 1000) - 10,
        "expiresAt": int(time.time() * 1000) - 10,
        "iat": int(time.time() * 1000) - 70000,
    }
    expired_ticket = tickets_service._sign_payload(expired_payload)
    db = session_factory()
    try:
        with pytest.raises(ValueError):
            tickets_service.verify_and_consume_ticket(db, expired_ticket, other_room["room_id"])
    finally:
        db.close()


def test_ticket_concurrent_double_consume(client):
    h1, _ = _guest_headers(client)
    room = client.post("/api/happy-club/rooms", headers=h1, json={}).json()
    ticket = client.post("/api/happy-club/rooms/ticket", headers=h1, json={"room_code": room["room_code"]}).json()["ticket"]

    session_factory = getattr(client, "session_factory", None) or client.app.state.db_session_factory
    results = []
    errors = []
    barrier = threading.Barrier(2)

    def consume():
        session = session_factory()
        try:
            barrier.wait(timeout=5)
            results.append(tickets_service.verify_and_consume_ticket(session, ticket, room["room_id"]))
        except Exception as exc:  # noqa: BLE001
            errors.append(exc)
        finally:
            session.close()

    t1 = threading.Thread(target=consume)
    t2 = threading.Thread(target=consume)
    t1.start(); t2.start(); t1.join(); t2.join()
    assert len(results) == 1
    assert len(errors) == 1


def test_happy_club_ticket_nonce_unique_and_consumed_at_nullable(db_session):
    now = datetime.now(timezone.utc)
    n = HappyClubTicketNonce(
        nonce="uniquenonce1234",
        subject_id="player-x",
        room_id="ROOM1",
        created_at=now,
        expires_at=now + timedelta(seconds=HC_TICKET_TTL_SECONDS),
        consumed_at=None,
    )
    db_session.add(n)
    db_session.commit()
    assert n.consumed_at is None

    db_session.add(
        HappyClubTicketNonce(
            nonce="uniquenonce1234",
            subject_id="player-y",
            room_id="ROOM1",
            created_at=now,
            expires_at=now + timedelta(seconds=HC_TICKET_TTL_SECONDS),
            consumed_at=None,
        )
    )
    with pytest.raises(IntegrityError):
        db_session.commit()
