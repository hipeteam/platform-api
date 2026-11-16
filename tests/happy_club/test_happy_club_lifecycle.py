import time

import pytest
from sqlalchemy import func, select

from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.schemas.happy_club import (
    HCRoomStatus,
)
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service


class FixedRng:
    def __init__(self, choices=None):
        self._choices = list(choices or [])

    def choice(self, seq):
        if self._choices:
            return self._choices.pop(0)
        return seq[0]

    def randint(self, a, b):
        return a

    def shuffle(self, seq):
        return None


@pytest.fixture(autouse=True)
def _reset_happy_club_state():
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()
    yield
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()


def _guest(client, name="Guest"):
    res = client.post("/api/auth/guest", json={"display_name": name})
    assert res.status_code == 201, res.text
    body = res.json()
    token = body.get("token") or body.get("access_token")
    player = body.get("player") or {"id": body.get("subject_id"), "username": name}
    return {"Authorization": f"Bearer {token}"}, player


def _make_room_with_members(client, n=2, ready=False):
    assert n >= 1
    h, hp = _guest(client, "Host")
    room = client.post("/api/happy-club/rooms", headers=h).json()
    members = [(h, hp)]
    for i in range(2, n + 1):
        gh, gp = _guest(client, f"P{i}")
        r = client.post(
            "/api/happy-club/rooms/join", headers=gh, json={"room_code": room["room_code"]}
        )
        assert r.status_code == 200, r.text
        members.append((gh, gp))
    if ready:
        for hdrs, _ in members:
            rr = client.post(
                f"/api/happy-club/rooms/{room['room_code']}/ready",
                headers=hdrs,
                json={"ready": True},
            )
            assert rr.status_code == 200, rr.text
    return room, members


def _advance_engine_to_terminal(store_room, now_s):
    engine = store_room.engine
    assert engine is not None
    # engine internal time is relative to match start (0)
    target = max(0.0, now_s - (store_room.match_started_wall_s or now_s))
    engine.advance_to(target + 10_000.0)  # push well past full match
    return engine


def test_room_lifecycle_ready_start_leave_and_capacity(client):
    room, members = _make_room_with_members(client, n=2, ready=False)
    code = room["room_code"]
    host_h, host_p = members[0]
    p2_h, p2_p = members[1]

    # ready/unready
    r = client.post(f"/api/happy-club/rooms/{code}/ready", headers=p2_h, json={"ready": True})
    assert r.status_code == 200
    assert any(p["player_id"] == p2_p["id"] and p["ready"] is True for p in r.json()["players"])
    r = client.post(f"/api/happy-club/rooms/{code}/ready", headers=p2_h, json={"ready": False})
    assert r.status_code == 200
    assert any(p["player_id"] == p2_p["id"] and p["ready"] is False for p in r.json()["players"])

    # cannot start if not all ready
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409

    # non-host cannot start
    client.post(f"/api/happy-club/rooms/{code}/ready", headers=host_h, json={"ready": True})
    client.post(f"/api/happy-club/rooms/{code}/ready", headers=p2_h, json={"ready": True})
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=p2_h, json={"skip_countdown": True})
    assert r.status_code == 403

    # successful host start
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200, r.text
    body = r.json()
    assert body["status"] == HCRoomStatus.IN_MATCH.value
    assert body["match_id"]
    assert body["state"]

    # duplicate start rejected
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409

    # late join rejected
    h3, _ = _guest(client, "Late")
    r = client.post("/api/happy-club/rooms/join", headers=h3, json={"room_code": code})
    assert r.status_code == 409


def test_room_capacity_min_start_and_host_reassign_on_lobby_leave(client):
    # min players/start validation
    h, _ = _guest(client, "HostOnly")
    room = client.post("/api/happy-club/rooms", headers=h).json()
    code = room["room_code"]
    r = client.post(f"/api/happy-club/rooms/{code}/ready", headers=h, json={"ready": True})
    assert r.status_code == 200
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=h, json={"skip_countdown": True})
    assert r.status_code == 409  # insufficient players

    # host leaves lobby -> reassignment/close behavior
    room2, members2 = _make_room_with_members(client, n=3, ready=False)
    code2 = room2["room_code"]
    host_h, host_p = members2[0]
    other_h, other_p = members2[1]
    r = client.post(f"/api/happy-club/rooms/{code2}/leave", headers=host_h)
    assert r.status_code == 200
    info = r.json()
    assert info["host_player_id"] != host_p["id"]
    assert all(p["player_id"] != host_p["id"] for p in info["players"])

    # member leaves until empty lobby closes
    r = client.post(f"/api/happy-club/rooms/{code2}/leave", headers=other_h)
    assert r.status_code == 200
    # remaining member leaves
    last_h, last_p = members2[2]
    r = client.post(f"/api/happy-club/rooms/{code2}/leave", headers=last_h)
    assert r.status_code == 200
    store_room = rooms_service.happy_club_room_store.get_by_code(code2)
    assert store_room is not None and store_room.status == HCRoomStatus.CLOSED.value

    # capacity 10 enforced in C1 tests; ensure reject at 11th
    room3, members3 = _make_room_with_members(client, n=10, ready=False)
    h11, _ = _guest(client, "P11")
    r = client.post(
        "/api/happy-club/rooms/join", headers=h11, json={"room_code": room3["room_code"]}
    )
    assert r.status_code == 409


def test_start_creates_single_engine_and_deterministic_membership(client):
    room, members = _make_room_with_members(client, n=3, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    store_room = rooms_service.happy_club_room_store.get_by_code(code)
    assert store_room is not None
    # inject deterministic rng for engine creation by patching store start path via direct call? route uses no rng; engine start is deterministic enough for association
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200
    store_room = rooms_service.happy_club_room_store.get_by_code(code)
    assert store_room is not None
    assert store_room.engine is not None
    assert store_room.match_id == store_room.engine.match_id
    assert store_room.status == HCRoomStatus.IN_MATCH.value
    active_ids = sorted([m[1]["id"] for m in members])
    assert sorted(store_room.engine.players.keys()) == active_ids
    # exactly once init
    assert len(store_room.engine.players) == 3
    # cannot create duplicate engine/match
    first_match = store_room.match_id
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409
    assert store_room.match_id == first_match


def test_match_finish_persists_once_and_room_results(client, db_session):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200
    match_id = r.json()["match_id"]
    store = rooms_service.happy_club_room_store
    store_room = store.get_by_code(code)
    assert store_room is not None and store_room.engine is not None
    # advance engine deterministically to terminal, then sync for lifecycle bookkeeping
    engine = store_room.engine
    engine.advance_to(10_000.0)
    assert engine.is_terminal
    far_future = (store_room.match_started_wall_s or time.time()) + 10_000.0
    store.sync_match(code, now_s=far_future, db=db_session)
    # finalize idempotently via store
    store.finalize_match(code, db=db_session, now_s=far_future)
    store.finalize_match(code, db=db_session, now_s=far_future + 1)
    r = client.get(f"/api/happy-club/rooms/{code}/match", headers=host_h)
    assert r.status_code == 200
    data = r.json()
    assert data["match_id"] == match_id
    assert data["interrupted"] is False
    assert data["state"] in ("FINISHED", "CANCELLED")
    mc = db_session.execute(
        select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == match_id)
    ).scalar_one()
    pc = db_session.execute(
        select(func.count())
        .select_from(HappyClubMatchPlayer)
        .where(HappyClubMatchPlayer.match_id == match_id)
    ).scalar_one()
    assert mc == 1 and pc == 2


def test_disconnect_reconnect_and_no_duplicate_membership(client):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, host_p = members[0]
    p2_h, p2_p = members[1]
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200
    store_room = rooms_service.happy_club_room_store.get_by_code(code)
    assert store_room is not None and store_room.engine is not None
    base = store_room.match_started_wall_s or time.time()
    # unexpected disconnect preserves membership
    rooms_service.happy_club_room_store.set_member_disconnected(code, p2_p["id"], now_s=base + 1.0)
    m = store_room.members[p2_p["id"]]
    assert m.connected is False and m.left is False
    # reconnect restores connection state without duplicate membership/player
    r = client.post(f"/api/happy-club/rooms/{code}/reconnect", headers=p2_h)
    assert r.status_code == 200
    assert m.connected is True and m.left is False
    assert len(store_room.members) == 2
    assert list(store_room.engine.players.keys()).count(p2_p["id"]) == 1
    # not a member cannot reconnect
    h3, _ = _guest(client, "Other")
    r = client.post(f"/api/happy-club/rooms/{code}/reconnect", headers=h3)
    assert r.status_code == 403


def test_voluntary_leave_during_match_not_reconnectable_grace(client):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, host_p = members[0]
    p2_h, p2_p = members[1]
    assert client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True}).status_code == 200
    store_room = rooms_service.happy_club_room_store.get_by_code(code)
    assert store_room is not None and store_room.engine is not None
    r = client.post(f"/api/happy-club/rooms/{code}/leave", headers=p2_h)
    assert r.status_code == 200
    m = store_room.members[p2_p["id"]]
    assert m.left is True and m.connected is False
    # engine marks ineligible immediately (not reconnectable grace path)
    ep = store_room.engine.players[p2_p["id"]]
    assert ep.grace_expired is True and ep.connected is False
    # reconnect rejected for left member
    r = client.post(f"/api/happy-club/rooms/{code}/reconnect", headers=p2_h)
    assert r.status_code == 403


def test_runtime_missing_after_restart_reports_interrupted(client, db_session):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    assert client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True}).status_code == 200
    store = rooms_service.happy_club_room_store
    store_room = store.get_by_code(code)
    assert store_room is not None and store_room.match_id
    # simulate process/runtime loss without fabricating engine
    lost_match_id = store_room.match_id
    store_room.engine = None
    store_room.status = HCRoomStatus.IN_MATCH.value
    r = client.get(f"/api/happy-club/rooms/{code}/match", headers=host_h)
    assert r.status_code == 200
    data = r.json()
    assert data["match_id"] == lost_match_id
    assert data["interrupted"] is True
    assert data["interrupted_reason"] == "RUNTIME_UNAVAILABLE"
    # must not start duplicate match
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409


def test_runtime_missing_after_restart_recovers_durable_terminal_result(client, db_session):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200, r.text
    store = rooms_service.happy_club_room_store
    store_room = store.get_by_code(code)
    assert store_room is not None and store_room.engine is not None and store_room.match_id
    match_id = store_room.match_id
    # Drive engine to terminal and persist durably.
    base = store_room.match_started_mono_s or 0.0
    for step in range(200):
        now_s = base + step * 2.0
        store_room.engine.advance_to(now_s)
        if store_room.engine.is_terminal:
            break
    assert store_room.engine.is_terminal
    store.finalize_match(code, db=db_session, now_s=base + 1000.0, manage_transaction=True)
    mc = db_session.execute(
        select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == match_id)
    ).scalar_one()
    pc = db_session.execute(
        select(func.count())
        .select_from(HappyClubMatchPlayer)
        .where(HappyClubMatchPlayer.match_id == match_id)
    ).scalar_one()
    assert mc == 1 and pc == 2

    # Simulate process/runtime loss after durable completion.
    store_room.engine = None
    store_room.status = HCRoomStatus.IN_MATCH.value
    store_room.interrupted = False
    store_room.interrupted_reason = None
    store_room.finalized = False
    store_room.last_result = None
    store_room.match_status = "IN_MATCH"

    r = client.get(f"/api/happy-club/rooms/{code}/match", headers=host_h)
    assert r.status_code == 200
    data = r.json()
    assert data["match_id"] == match_id
    assert data["interrupted"] is False
    assert data["interrupted_reason"] is None
    assert data["status"] == HCRoomStatus.RESULTS.value
    assert data["match_status"] in ("FINISHED", "CANCELLED")
    assert data["state"] in ("FINISHED", "CANCELLED")
    assert isinstance(data.get("result"), dict)
    assert "placements" in (data.get("result") or {})

    runtime = store.get_runtime_or_interrupted(code, db=db_session)
    assert runtime["available"] is False
    assert runtime["interrupted"] is False
    assert runtime["persisted"] is True
    assert runtime.get("match_status") in ("FINISHED", "CANCELLED")

    # Must not start duplicate match even when runtime missing but match durably known.
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409


def _persist_match_row(
    db_session,
    *,
    match_id: str,
    room_code: str,
    status: str,
    result_summary,
):
    from datetime import datetime, timezone

    now = datetime.now(timezone.utc)
    row = HappyClubMatch(
        id=match_id,
        room_code=room_code,
        game_type="color-rush",
        host_subject_id="host-subject",
        status=status,
        player_count=2,
        started_at=now,
        ended_at=now,
        duration_ms=0,
        config_version="v1",
        seed=None,
        result_summary=result_summary,
        created_at=now,
    )
    db_session.add(row)
    db_session.commit()
    return row


def test_runtime_missing_with_non_terminal_persisted_match_remains_interrupted(client, db_session):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200, r.text
    store = rooms_service.happy_club_room_store
    store_room = store.get_by_code(code)
    assert store_room is not None and store_room.match_id
    match_id = store_room.match_id

    _persist_match_row(
        db_session,
        match_id=match_id,
        room_code=code,
        status="COUNTDOWN",
        result_summary={},
    )

    store_room.engine = None
    store_room.status = HCRoomStatus.IN_MATCH.value
    store_room.interrupted = False
    store_room.interrupted_reason = None
    store_room.finalized = False
    store_room.last_result = None
    store_room.match_status = "IN_MATCH"

    r = client.get(f"/api/happy-club/rooms/{code}/match", headers=host_h)
    assert r.status_code == 200
    data = r.json()
    assert data["match_id"] == match_id
    assert data["interrupted"] is True
    assert data["interrupted_reason"] == "RUNTIME_UNAVAILABLE"
    assert data["status"] == HCRoomStatus.IN_MATCH.value

    runtime = store.get_runtime_or_interrupted(code, db=db_session)
    assert runtime["available"] is False
    assert runtime["interrupted"] is True
    assert runtime.get("reason") == "RUNTIME_UNAVAILABLE"
    assert runtime.get("persisted") is True

    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409


def test_runtime_missing_with_malformed_terminal_summary_does_not_fabricate_success(
    client, db_session
):
    room, members = _make_room_with_members(client, n=2, ready=True)
    code = room["room_code"]
    host_h, _ = members[0]
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 200, r.text
    store = rooms_service.happy_club_room_store
    store_room = store.get_by_code(code)
    assert store_room is not None and store_room.match_id
    match_id = store_room.match_id

    _persist_match_row(
        db_session,
        match_id=match_id,
        room_code=code,
        status="FINISHED",
        result_summary=["malformed"],
    )

    store_room.engine = None
    store_room.status = HCRoomStatus.IN_MATCH.value
    store_room.interrupted = False
    store_room.interrupted_reason = None
    store_room.finalized = False
    store_room.last_result = None
    store_room.match_status = "IN_MATCH"

    r = client.get(f"/api/happy-club/rooms/{code}/match", headers=host_h)
    assert r.status_code == 200
    data = r.json()
    assert data["match_id"] == match_id
    assert data["status"] == HCRoomStatus.RESULTS.value
    assert data["match_status"] == "FINISHED"
    assert data["state"] == "FINISHED"
    result = data.get("result") or {}
    assert result.get("placements") == []
    assert isinstance(result.get("summary"), dict)

    runtime = store.get_runtime_or_interrupted(code, db=db_session)
    assert runtime["available"] is False
    assert runtime["persisted"] is True
    assert runtime.get("interrupted") is False
    r = client.post(f"/api/happy-club/rooms/{code}/start", headers=host_h, json={"skip_countdown": True})
    assert r.status_code == 409
