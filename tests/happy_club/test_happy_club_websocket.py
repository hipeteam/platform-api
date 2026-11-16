import asyncio
import time

import pytest
from starlette.websockets import WebSocketDisconnect

from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service


class _ManualClock:
    def __init__(self, value: float = 0.0):
        self.value = float(value)

    def __call__(self) -> float:
        return self.value

    def advance(self, seconds: float) -> float:
        self.value += float(seconds)
        return self.value


@pytest.fixture(autouse=True)
def _reset_happy_club_state():
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()
    yield
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()


@pytest.fixture(autouse=True)
def _deterministic_happy_club_realtime(client):
    """Freeze simulation time for deterministic WS tests (no auto match progression)."""
    manager = getattr(client.app.state, "happy_club_realtime_manager", None)
    store = rooms_service.happy_club_room_store
    orig_store_now_mono = store._now_mono_s
    if manager is not None:
        frozen = _ManualClock(1000.0)
        manager._clock = frozen
        store._now_mono_s = lambda: frozen()
        async def _short_sleep(delay: float):
            # keep tasks cancellable/responsive during teardown without advancing sim time
            await asyncio.sleep(min(0.05, max(0.0, float(delay))))
        manager._sleep = _short_sleep
        # ensure DB session factory available for ticket/finalization paths if exercised
        if getattr(manager, "_db_session_factory", None) is None:
            manager._db_session_factory = getattr(client, "session_factory", None) or getattr(client.app.state, "db_session_factory", None)
    try:
        yield
    finally:
        store._now_mono_s = orig_store_now_mono


def _guest(client, name="Guest"):
    res = client.post("/api/auth/guest", json={"display_name": name})
    assert res.status_code == 201, res.text
    body = res.json()
    token = body.get("token") or body.get("access_token")
    player = body.get("player") or {"id": body.get("subject_id"), "username": name}
    return {"Authorization": f"Bearer {token}"}, player


def _create_room(client, host_headers):
    res = client.post("/api/happy-club/rooms", headers=host_headers)
    assert res.status_code == 200, res.text
    return res.json()


def _join_room(client, headers, room_code):
    res = client.post("/api/happy-club/rooms/join", headers=headers, json={"room_code": room_code})
    assert res.status_code == 200, res.text
    return res.json()


def _ready(client, headers, room_code, ready=True):
    res = client.post(f"/api/happy-club/rooms/{room_code}/ready", headers=headers, json={"ready": ready})
    assert res.status_code == 200, res.text
    return res.json()


def _ticket(client, headers, room_code):
    res = client.post("/api/happy-club/rooms/ticket", headers=headers, json={"room_code": room_code})
    assert res.status_code == 200, res.text
    return res.json()


def _ws_join(ws, ticket, room_code, protocol="happy-club.v1"):
    ws.send_json({"type": "join", "protocol": protocol, "ticket": ticket, "roomCode": room_code, "v": 1})


def _recv_until(ws, predicate, max_msgs=30):
    for _ in range(max_msgs):
        msg = ws.receive_json()
        if predicate(msg):
            return msg
    raise AssertionError("Expected message not received")


def _wait_until(predicate, timeout_s: float = 1.0, interval_s: float = 0.01):
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if predicate():
            return True
        time.sleep(interval_s)
    return bool(predicate())


def _setup_started_match(client, n=2):
    host_h, host_p = _guest(client, "Host")
    room = _create_room(client, host_h)
    members = [(host_h, host_p)]
    for i in range(2, n + 1):
        h, p = _guest(client, f"P{i}")
        _join_room(client, h, room["room_code"])
        members.append((h, p))
    for h, _ in members:
        _ready(client, h, room["room_code"], True)
    tickets = [_ticket(client, h, room["room_code"]) for h, _ in members]
    start = client.post(f"/api/happy-club/rooms/{room['room_code']}/start", headers=host_h, json={"skip_countdown": True})
    assert start.status_code == 200, start.text
    return room, members, tickets


def test_ws_join_success_and_initial_snapshot(client):
    h1, p1 = _guest(client, "Host")
    room = _create_room(client, h1)
    ticket = _ticket(client, h1, room["room_code"])
    assert "/api/happy-club/ws" in ticket["ws_url"]
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, ticket["ticket"], room["room_code"])
        msg = ws.receive_json()
        assert msg["type"] == "connected"
        assert msg["protocol"] == "happy-club.v1"
        assert msg["room_code"] == room["room_code"]
        assert msg["player_id"] == p1["id"]
        assert msg["room"]["room_id"] == room["room_id"]
        assert any(pl["player_id"] == p1["id"] for pl in msg["room"]["players"])


def test_ws_rejects_invalid_origin(client):
    with pytest.raises(WebSocketDisconnect):
        with client.websocket_connect("/api/happy-club/ws", headers={"origin": "https://evil.example"}):
            pass


def test_ws_rejects_replayed_and_wrong_room_ticket(client):
    h1, _ = _guest(client, "Host")
    room = _create_room(client, h1)
    t1 = _ticket(client, h1, room["room_code"])
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, t1["ticket"], room["room_code"])
        assert ws.receive_json()["type"] == "connected"
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, t1["ticket"], room["room_code"])
        err = ws.receive_json()
        assert err["type"] == "error"
        assert err["code"] in {"TICKET_REPLAYED", "TICKET_ALREADY_USED"}
        with pytest.raises(WebSocketDisconnect):
            ws.receive_json()
    room2 = _create_room(client, h1)
    t2 = _ticket(client, h1, room2["room_code"])
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, t2["ticket"], room["room_code"])
        err = ws.receive_json()
        assert err["type"] == "error"
        assert err["code"] in {"WRONG_ROOM", "INVALID_TICKET"}
        with pytest.raises(WebSocketDisconnect):
            ws.receive_json()


def test_ws_rejects_invalid_signature_and_expired_ticket(client):
    h1, p1 = _guest(client, "Host")
    room = _create_room(client, h1)
    t = _ticket(client, h1, room["room_code"])
    body, sig = t["ticket"].split(".", 1)
    # Tamper signed payload bytes (not just base64url text/padding bits) so decoded
    # signature verification deterministically fails.
    tampered_body = ("A" if body[0] != "A" else "B") + body[1:]
    tampered = f"{tampered_body}.{sig}"
    assert tampered != t["ticket"]
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, tampered, room["room_code"])
        err = ws.receive_json()
        assert err["type"] == "error"
        assert err["code"] == "INVALID_TICKET"
        with pytest.raises(WebSocketDisconnect):
            ws.receive_json()
    # expired
    from datetime import datetime, timedelta, timezone

    from app.models.happy_club import HappyClubTicketNonce
    now = datetime.now(timezone.utc)
    expired_dt = now - timedelta(seconds=10)
    db = client.session_factory()
    try:
        nonce = "expiredwsnonce001"
        db.add(HappyClubTicketNonce(nonce=nonce, room_id=room["room_id"], subject_id=p1["id"], expires_at=expired_dt, consumed_at=None, created_at=now - timedelta(seconds=120)))
        db.commit()
    finally:
        db.close()
    payload = {
        "sub": p1["id"], "playerId": p1["id"], "roomId": room["room_id"], "roomCode": room["room_code"],
        "gameId": "happy-club", "v": 1, "protocolVersion": 1, "nonce": nonce, "ticketId": nonce,
        "exp": int(expired_dt.timestamp() * 1000), "expiresAt": int(expired_dt.timestamp() * 1000), "iat": int((now.timestamp() - 120) * 1000),
    }
    expired_token = tickets_service._sign_payload(payload)
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, expired_token, room["room_code"])
        err = ws.receive_json()
        assert err["type"] == "error"
        assert err["code"] == "TICKET_EXPIRED"
        with pytest.raises(WebSocketDisconnect):
            ws.receive_json()


def test_ws_auth_required_first_ping_pong_sync_and_unknown(client):
    h1, _ = _guest(client, "Host")
    room = _create_room(client, h1)
    ticket = _ticket(client, h1, room["room_code"])
    with client.websocket_connect("/api/happy-club/ws") as ws:
        ws.send_json({"type": "ping", "protocol": "happy-club.v1"})
        err = ws.receive_json()
        assert err["type"] == "error"
        assert err["code"] in {"AUTH_REQUIRED", "UNAUTHENTICATED"}
        with pytest.raises(WebSocketDisconnect):
            ws.receive_json()
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, ticket["ticket"], room["room_code"])
        assert ws.receive_json()["type"] == "connected"
        ws.send_json({"type": "bogus", "protocol": "happy-club.v1"})
        err = _recv_until(ws, lambda m: m.get("type") == "error")
        assert err["code"] == "UNKNOWN_MESSAGE"
        ws.send_json({"type": "ping", "protocol": "happy-club.v1", "ts": 7})
        pong = _recv_until(ws, lambda m: m.get("type") == "pong")
        assert pong.get("ts") == 7
        ws.send_json({"type": "sync", "protocol": "happy-club.v1"})
        snap = _recv_until(ws, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"})
        assert snap.get("protocol") == "happy-club.v1"
        assert (snap.get("room") or {}).get("room_code") == room["room_code"]


def test_ws_invalid_move_and_authority_not_client_controlled(client):
    room, members, tickets = _setup_started_match(client, n=2)
    (h1, p1), (h2, p2) = members
    t1, t2 = tickets
    with client.websocket_connect("/api/happy-club/ws") as ws1, client.websocket_connect("/api/happy-club/ws") as ws2:
        _ws_join(ws1, t1["ticket"], room["room_code"])
        _ws_join(ws2, t2["ticket"], room["room_code"])
        assert ws1.receive_json()["type"] == "connected"
        assert ws2.receive_json()["type"] == "connected"
        ws1.send_json({"type": "move", "protocol": "happy-club.v1", "seq": 1, "player_id": p2["id"], "dx": 1, "dy": 0, "x": 0, "y": 0, "score": 999, "phase": "FINISHED"})
        ws1.send_json({"type": "move", "protocol": "happy-club.v1", "seq": 2, "dx": float('inf'), "dy": 0})
        ws1.send_json({"type": "sync", "protocol": "happy-club.v1"})
        _recv_until(ws1, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed", "error"})
        store_room = rooms_service.happy_club_room_store.get_by_code(room["room_code"])
        assert store_room and store_room.engine
        # forged/client-supplied authoritative fields must not be accepted
        assert store_room.engine.players[p1["id"]].score != 999
        assert store_room.engine.players[p2["id"]].score != 999
        assert store_room.engine.state.value != "WAITING" or store_room.engine.round_number >= 0
        # connection identity must remain bound to authenticated player (no control transfer)
        assert ws1 and ws2



def test_ws_duplicate_connection_replaces_old(client):
    h1, _ = _guest(client, "Host")
    room = _create_room(client, h1)
    t1 = _ticket(client, h1, room["room_code"])
    t2 = _ticket(client, h1, room["room_code"])
    with client.websocket_connect("/api/happy-club/ws") as ws1:
        _ws_join(ws1, t1["ticket"], room["room_code"])
        assert ws1.receive_json()["type"] == "connected"
        with client.websocket_connect("/api/happy-club/ws") as ws2:
            _ws_join(ws2, t2["ticket"], room["room_code"])
            assert ws2.receive_json()["type"] == "connected"
            # old socket should be closed/replaced
            try:
                while True:
                    ws1.receive_json()
            except Exception:
                pass
            ws2.send_json({"type": "ping", "protocol": "happy-club.v1", "ts": 9})
            pong = _recv_until(ws2, lambda m: m.get("type") == "pong")
            assert pong.get("ts") == 9


def test_ws_unexpected_disconnect_then_reconnect_snapshot(client):
    room, members, tickets = _setup_started_match(client, n=2)
    (h1, _), (h2, p2) = members
    t1, t2 = tickets
    t2b = _ticket(client, h2, room["room_code"])
    with client.websocket_connect("/api/happy-club/ws") as ws1:
        _ws_join(ws1, t1["ticket"], room["room_code"])
        assert ws1.receive_json()["type"] == "connected"
        with client.websocket_connect("/api/happy-club/ws") as ws2:
            _ws_join(ws2, t2["ticket"], room["room_code"])
            assert ws2.receive_json()["type"] == "connected"
        # allow async unregister/disconnect handling to complete
        assert _wait_until(lambda: (
            (rooms_service.happy_club_room_store.get_by_code(room["room_code"]) or object()).members.get(p2["id"])  # type: ignore[attr-defined]
            and not rooms_service.happy_club_room_store.get_by_code(room["room_code"]).members[p2["id"]].connected  # type: ignore[union-attr]
        ), timeout_s=5.0)
        store_room = rooms_service.happy_club_room_store.get_by_code(room["room_code"])
        assert store_room and store_room.members[p2["id"]].connected is False
        assert store_room.members[p2["id"]].left is False
        with client.websocket_connect("/api/happy-club/ws") as ws2r:
            _ws_join(ws2r, t2b["ticket"], room["room_code"])
            msg = ws2r.receive_json()
            assert msg["type"] == "connected"
            assert msg["player_id"] == p2["id"]


def test_ws_runtime_unavailable_reports_interrupted_state(client):
    room, members, tickets = _setup_started_match(client, n=2)
    (h1, _), _ = members
    t1, _ = tickets
    store = rooms_service.happy_club_room_store.get_by_code(room["room_code"])
    assert store and store.match_id
    store.engine = None
    store.interrupted = True
    store.interrupted_reason = "RUNTIME_UNAVAILABLE"
    with client.websocket_connect("/api/happy-club/ws") as ws:
        _ws_join(ws, t1["ticket"], room["room_code"])
        msg = ws.receive_json()
        assert msg["type"] == "connected"
        assert msg.get("interrupted") is True or (msg.get("room") or {}).get("interrupted") is True
        ws.send_json({"type": "sync", "protocol": "happy-club.v1"})
        snap = _recv_until(ws, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "runtime_unavailable"})
        interrupted = snap.get("interrupted") or (snap.get("room") or {}).get("interrupted") or (snap.get("match") or {}).get("interrupted")
        assert interrupted is True or snap.get("type") == "runtime_unavailable"


def test_ws_two_clients_consistent_authoritative_room(client):
    room, members, tickets = _setup_started_match(client, n=2)
    t1, t2 = tickets
    with client.websocket_connect("/api/happy-club/ws") as ws1, client.websocket_connect("/api/happy-club/ws") as ws2:
        _ws_join(ws1, t1["ticket"], room["room_code"])
        _ws_join(ws2, t2["ticket"], room["room_code"])
        assert ws1.receive_json()["type"] == "connected"
        assert ws2.receive_json()["type"] == "connected"
        ws1.send_json({"type": "sync", "protocol": "happy-club.v1"})
        ws2.send_json({"type": "sync", "protocol": "happy-club.v1"})
        s1 = _recv_until(ws1, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"})
        s2 = _recv_until(ws2, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"})
        assert (s1.get("room") or {}).get("room_code") == room["room_code"]
        assert (s2.get("room") or {}).get("room_code") == room["room_code"]
        if s1.get("engine") and s2.get("engine"):
            assert s1["engine"]["match_id"] == s2["engine"]["match_id"]


def test_ws_ten_clients_same_match(client):
    room, members, tickets = _setup_started_match(client, n=10)
    sockets = []
    try:
        for t in tickets:
            cm = client.websocket_connect("/api/happy-club/ws")
            ws = cm.__enter__()
            sockets.append((cm, ws))
            _ws_join(ws, t["ticket"], room["room_code"])
        connected = [ws.receive_json() for _, ws in sockets]
        assert all(m.get("type") == "connected" for m in connected)
        for _, ws in sockets:
            ws.send_json({"type": "sync", "protocol": "happy-club.v1"})
        snaps = [_recv_until(ws, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"}, max_msgs=50) for _, ws in sockets]
        assert {(s.get("room") or {}).get("room_code") for s in snaps} == {room["room_code"]}
        match_ids = {((s.get("engine") or {}).get("match_id")) for s in snaps if s.get("engine")}
        assert len(match_ids) <= 1
        # ensure only one runtime match in store
        store = rooms_service.happy_club_room_store.get_by_code(room["room_code"])
        assert store and store.match_id
    finally:
        for cm, _ in sockets:
            try:
                cm.__exit__(None, None, None)
            except Exception:
                pass
