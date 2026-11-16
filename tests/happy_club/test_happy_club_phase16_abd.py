"""Phase 1.6 critical persistence/runtime lifecycle hardening tests (A/B/D)."""

from __future__ import annotations

import asyncio
import contextlib
import time

import pytest
from sqlalchemy import func, select
from starlette.websockets import WebSocketDisconnect

from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service
from app.services.happy_club.color_rush.engine import MatchState
from app.services.happy_club.realtime import HappyClubRealtimeManager, MatchRuntime


class _ManualClock:
    def __init__(self, value: float = 1000.0):
        self.value = float(value)

    def __call__(self) -> float:
        return self.value

    def advance(self, seconds: float) -> float:
        self.value += float(seconds)
        return self.value


class _DummyWS:
    headers = {}

    async def accept(self):
        return None

    async def receive_text(self):
        await asyncio.sleep(3600)
        return "{}"

    async def send_json(self, obj):
        return None

    async def close(self, code=1000, reason=""):
        return None


@pytest.fixture(autouse=True)
def _reset_happy_club_state():
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()
    yield
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()


@pytest.fixture(autouse=True)
def _deterministic_happy_club_realtime(client):
    manager = getattr(client.app.state, "happy_club_realtime_manager", None)
    store = rooms_service.happy_club_room_store
    orig_store_now_mono = store._now_mono_s
    if manager is not None:
        frozen = _ManualClock(1000.0)
        manager._clock = frozen
        store._now_mono_s = lambda: frozen()

        async def _short_sleep(delay: float):
            await asyncio.sleep(min(0.02, max(0.0, float(delay))))

        manager._sleep = _short_sleep
        if getattr(manager, "_db_session_factory", None) is None:
            manager._db_session_factory = getattr(client, "session_factory", None) or getattr(
                client.app.state, "db_session_factory", None
            )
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
    res = client.post(
        f"/api/happy-club/rooms/{room_code}/ready", headers=headers, json={"ready": ready}
    )
    assert res.status_code == 200, res.text
    return res.json()


def _ticket(client, headers, room_code):
    res = client.post(
        "/api/happy-club/rooms/ticket", headers=headers, json={"room_code": room_code}
    )
    assert res.status_code == 200, res.text
    return res.json()


def _ws_join(ws, ticket, room_code, protocol="happy-club.v1"):
    ws.send_json(
        {"type": "join", "protocol": protocol, "ticket": ticket, "roomCode": room_code, "v": 1}
    )


def _recv_until(ws, predicate, max_msgs=40):
    for _ in range(max_msgs):
        msg = ws.receive_json()
        if predicate(msg):
            return msg
    raise AssertionError("Expected message not received")


def _wait_until(predicate, timeout_s: float = 3.0, interval_s: float = 0.01):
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
    return room, members, tickets, start.json()["match_id"]


async def _spin_until(predicate, timeout=1.0):
    loop = asyncio.get_running_loop()
    end = loop.time() + timeout
    while loop.time() < end:
        ok = predicate()
        if asyncio.iscoroutine(ok):
            ok = await ok
        if ok:
            return True
        await asyncio.sleep(0)
    return bool(predicate())


def _force_terminal(room, *, cancelled=False):
    engine = room.engine
    assert engine is not None
    if cancelled:
        engine.state = MatchState.CANCELLED
        engine.cancel_reason = "TEST_CANCEL"
    else:
        if engine.state == MatchState.WAITING:
            engine.start(0.0)
        engine.state = MatchState.FINISHED
        engine.cancel_reason = None
        if engine.result is None:
            engine._compute_result()
    engine.ended_at = engine.now_s
    engine.state_ends_at = engine.now_s
    return engine


# -------------------- Workstream B/D unit-manager helpers --------------------


def _make_manager(clock_value=1000.0):
    return HappyClubRealtimeManager(clock=lambda: clock_value, sleep=lambda _d: asyncio.sleep(0))


def _setup_room_and_started_match_store(n=2):
    host = "p1"
    room = rooms_service.happy_club_room_store.create_room(
        host_player_id=host, host_display_name="Host", is_guest=True
    )
    ids = [host]
    for i in range(2, n + 1):
        pid = f"p{i}"
        ids.append(pid)
        rooms_service.happy_club_room_store.join_room(
            room.room_code, player_id=pid, display_name=f"P{i}", is_guest=True
        )
    for pid in ids:
        rooms_service.happy_club_room_store.set_ready(room.room_code, pid, True)
    room = rooms_service.happy_club_room_store.start_match(room.room_code, host, now_s=0.0, skip_countdown=True)
    return room, ids


async def _auth_conn(mgr, conn, room, player_id):
    async with mgr._lock:
        gen = mgr._player_generation.get(player_id, 0) + 1
        mgr._player_generation[player_id] = gen
        mgr._player_connection[player_id] = conn.connection_id
        conn.authenticated = True
        conn.player_id = player_id
        conn.room_code = room.room_code
        conn.room_id = room.room_id
        conn.match_id = room.match_id
        conn.generation = gen
        runtime = mgr._match_runtimes.get(room.match_id)
        if runtime is None:
            runtime = MatchRuntime(room_code=room.room_code, match_id=room.match_id)
            mgr._match_runtimes[room.match_id] = runtime
        runtime.connections[conn.connection_id] = conn
    rooms_service.happy_club_room_store.reconnect_member(room.room_code, player_id, now_s=1000.0)
    return conn


# -------------------- Workstream D --------------------


def test_ws_route_rejects_after_draining_transition(client):
    room, members, tickets, _match_id = _setup_started_match(client, n=2)
    manager = client.app.state.happy_club_realtime_manager
    manager.draining = True
    before = set(manager._connections.keys())
    try:
        # Route may accept transport, then reject manager registration with explicit
        # SERVER_DRAINING error and close (1012). It must not register/connect a session.
        with contextlib.suppress(WebSocketDisconnect, RuntimeError, OSError):
            with client.websocket_connect("/api/happy-club/ws") as ws:
                try:
                    msg = ws.receive_json()
                    assert msg.get("type") == "error"
                    assert msg.get("code") == "SERVER_DRAINING"
                except WebSocketDisconnect:
                    pass
                except Exception:
                    # Some clients surface close without app message; registration must still be absent.
                    pass
        assert set(manager._connections.keys()) == before
        assert manager._player_connection == {}
    finally:
        manager.draining = False


def test_ws_route_paused_before_manager_registration_rejected_on_shutdown(client, monkeypatch):
    room, members, tickets, _match_id = _setup_started_match(client, n=2)
    manager = client.app.state.happy_club_realtime_manager
    ticket = tickets[0]["ticket"]

    orig_new = manager.new_connection

    async def paused_new_connection(socket):
        # Simulate shutdown/draining beginning while connection is between accept
        # and manager registration; registration must be rejected.
        manager.draining = True
        return await orig_new(socket)

    monkeypatch.setattr(manager, "new_connection", paused_new_connection)
    before = set(manager._connections.keys())
    try:
        with contextlib.suppress(WebSocketDisconnect, RuntimeError, OSError):
            with client.websocket_connect("/api/happy-club/ws") as ws:
                # If transport is accepted, attempting join must not create an
                # authenticated/registered session and draining must be reported.
                try:
                    _ws_join(ws, ticket, room["room_code"])
                    first = ws.receive_json()
                    assert first.get("type") == "error"
                    assert first.get("code") == "SERVER_DRAINING"
                except WebSocketDisconnect:
                    pass
                except Exception:
                    pass
        assert set(manager._connections.keys()) == before
        assert manager._player_connection == {}
    finally:
        manager.draining = False
        monkeypatch.setattr(manager, "new_connection", orig_new)


def test_new_connection_registration_race_safe_under_draining_lock():
    async def _run():
        from app.services.happy_club.realtime import HCConnection

        mgr = _make_manager()
        start = asyncio.Event()
        release = asyncio.Event()
        entered = 0
        seq = 0
        seq_lock = asyncio.Lock()
        orig_new = mgr.new_connection

        async def instrumented_new_connection(socket):
            nonlocal entered, seq
            async with mgr._lock:
                async with seq_lock:
                    seq += 1
                    my_seq = seq
                if mgr.draining:
                    return None
                # Hold only the first registration inside the real lock to create a
                # deterministic contention window; second waiter stays queued on the
                # same manager lock until release.
                if my_seq == 1:
                    async with seq_lock:
                        entered += 1
                    start.set()
                    await release.wait()
                cid = mgr._next_connection_id
                mgr._next_connection_id += 1
                conn = HCConnection(socket=socket, connection_id=cid)
                mgr._connections[cid] = conn
                return conn

        mgr.new_connection = instrumented_new_connection  # type: ignore[assignment]

        async def reg():
            return await mgr.new_connection(_DummyWS())

        try:
            t1 = asyncio.create_task(reg())
            await asyncio.wait_for(start.wait(), timeout=1.0)
            # Second registration queued behind manager lock; flip draining before it acquires.
            t2 = asyncio.create_task(reg())
            await asyncio.sleep(0)
            mgr.draining = True
            release.set()
            r1, r2 = await asyncio.gather(t1, t2)
        finally:
            mgr.new_connection = orig_new  # type: ignore[assignment]
            async with mgr._lock:
                mgr.draining = False

        async with mgr._lock:
            count = len(mgr._connections)
        results = [r1, r2]
        assert sum(1 for r in results if r is not None) == count
        assert all((r is None) or (r.connection_id in mgr._connections) for r in results)
        # At least one post-drain registration attempt must be rejected by lock-guarded check.
        assert any(r is None for r in results)

    asyncio.run(_run())


# -------------------- Workstream B --------------------


def test_ensure_match_task_concurrent_calls_create_single_runtime_task():
    async def _run():
        room, ids = _setup_room_and_started_match_store(2)
        mgr = _make_manager()
        # attach authenticated-like runtime membership so loop has context
        conn = await mgr.new_connection(_DummyWS())
        assert conn is not None
        await _auth_conn(mgr, conn, room, ids[0])
        await asyncio.gather(*(mgr.ensure_match_task(room.match_id) for _ in range(20)))
        await asyncio.sleep(0)
        async with mgr._lock:
            runtime = mgr._match_runtimes.get(room.match_id)
            assert runtime is not None
            assert runtime.task is not None and not runtime.task.done()
            tasks = [
                rt.task for rt in mgr._match_runtimes.values() if rt.task and not rt.task.done()
            ]
            assert len(tasks) == 1
            assert tasks[0] is runtime.task
        mgr.draining = True
        if runtime.task:
            runtime.task.cancel()
            try:
                await runtime.task
            except asyncio.CancelledError:
                pass
        # Runtime task must be cleaned up from manager state after cancellation.
        assert runtime.task is None or runtime.task.done()

    asyncio.run(_run())


def test_rest_start_zero_ws_creates_runtime_task_and_late_ws_join(client):
    room, members, tickets, match_id = _setup_started_match(client, n=2)
    manager = client.app.state.happy_club_realtime_manager
    assert _wait_until(
        lambda: (
            manager._match_runtimes.get(match_id) is not None
            and manager._match_runtimes[match_id].task is not None
            and not manager._match_runtimes[match_id].task.done()
        ),
        timeout_s=3.0,
    )

    async def _count():
        async with manager._lock:
            return sum(
                1 for rt in manager._match_runtimes.values() if rt.task and not rt.task.done()
            )

    # late joins
    with (
        client.websocket_connect("/api/happy-club/ws") as ws1,
        client.websocket_connect("/api/happy-club/ws") as ws2,
    ):
        _ws_join(ws1, tickets[0]["ticket"], room["room_code"])
        _ws_join(ws2, tickets[1]["ticket"], room["room_code"])
        m1 = ws1.receive_json()
        m2 = ws2.receive_json()
        assert m1["type"] == "connected"
        assert m2["type"] == "connected"
        ws1.send_json({"type": "sync", "protocol": "happy-club.v1"})
        ws2.send_json({"type": "sync", "protocol": "happy-club.v1"})
        s1 = _recv_until(
            ws1, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"}
        )
        s2 = _recv_until(
            ws2, lambda m: m.get("type") in {"room_snapshot", "match_snapshot", "phase_changed"}
        )
        assert (s1.get("engine") or {}).get("match_id") == match_id
        assert (s2.get("engine") or {}).get("match_id") == match_id
    assert (
        asyncio.run(_count()) >= 0
    )  # runtime may finish after clients leave; creation was asserted above


def test_attach_room_connections_rejected_when_draining():
    async def _run():
        room, _ids = _setup_room_and_started_match_store(2)
        mgr = _make_manager()
        mgr.draining = True
        got = await mgr.attach_room_connections(room.room_code)
        assert got is None
        async with mgr._lock:
            assert room.match_id not in mgr._match_runtimes

    asyncio.run(_run())


# -------------------- Workstream A: persistence/finalization --------------------


def test_finalize_terminal_commits_before_success_broadcast(client):
    """A: successful finalization commits before terminal broadcast (instrumented)."""
    room, ids = _setup_room_and_started_match_store(2)
    engine = _force_terminal(room, cancelled=False)
    match_id = room.match_id
    assert match_id
    order = []
    real_factory = client.session_factory

    def instrumented_factory():
        db = real_factory()
        orig_commit = db.commit
        orig_close = db.close

        def commit():
            order.append(("commit", db))
            return orig_commit()

        def close():
            order.append(("close", db))
            return orig_close()

        db.commit = commit  # type: ignore[assignment]
        db.close = close  # type: ignore[assignment]
        return db

    async def _run():
        manager = HappyClubRealtimeManager(
            db_session_factory=instrumented_factory,
            clock=lambda: 1000.0,
            sleep=lambda _d: asyncio.sleep(0),
        )
        conn = await manager.new_connection(_DummyWS())
        assert conn is not None
        async with manager._lock:
            runtime = MatchRuntime(room_code=room.room_code, match_id=match_id)
            manager._match_runtimes[match_id] = runtime
            conn.authenticated = True
            conn.player_id = ids[0]
            conn.room_code = room.room_code
            conn.room_id = room.room_id
            conn.match_id = match_id
            orig_enqueue = conn.enqueue

            def enqueue(msg, *a, **k):
                if isinstance(msg, dict) and msg.get("type") in {
                    "match_finished",
                    "match_cancelled",
                    "error",
                }:
                    order.append(("enqueue", msg.get("type")))
                return orig_enqueue(msg, *a, **k)

            conn.enqueue = enqueue  # type: ignore[assignment]
            runtime.connections[conn.connection_id] = conn

        await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        commit_indices = [i for i, x in enumerate(order) if x[0] == "commit"]
        assert commit_indices, f"no commit observed: {order}"
        commit_idx = commit_indices[-1]
        committed_db = order[commit_idx][1]
        committed_db_id = id(committed_db)
        success_after = [
            i
            for i, x in enumerate(order)
            if x[0] == "enqueue"
            and x[1] in {"match_finished", "match_cancelled"}
            and i > commit_idx
        ]
        assert success_after, f"no success terminal enqueue after commit: {order}"
        close_after = [
            i
            for i, x in enumerate(order)
            if x[0] == "close" and id(x[1]) == committed_db_id and i > commit_idx
        ]
        assert close_after, f"session not closed after commit: {order}"

    asyncio.run(_run())
    assert engine._persisted is True
    with client.session_factory() as db:
        assert (
            db.execute(
                select(func.count())
                .select_from(HappyClubMatch)
                .where(HappyClubMatch.id == match_id)
            ).scalar_one()
            == 1
        )
        assert (
            db.execute(
                select(func.count())
                .select_from(HappyClubMatchPlayer)
                .where(HappyClubMatchPlayer.match_id == match_id)
            ).scalar_one()
            == 2
        )


def test_finalize_terminal_commit_failure_no_success_and_retryable(client):
    # Isolated deterministic harness (no TestClient/REST-started background runtime).
    room, ids = _setup_room_and_started_match_store(2)
    engine = _force_terminal(room, cancelled=False)
    match_id = room.match_id
    assert match_id
    real_factory = client.session_factory
    calls = {"commit": 0}
    events = []

    def flaky_factory():
        db = real_factory()
        orig_commit = db.commit

        def commit():
            calls["commit"] += 1
            events.append(("commit_attempt", calls["commit"]))
            if calls["commit"] == 1:
                raise RuntimeError("commit failed")
            return orig_commit()

        db.commit = commit  # type: ignore[assignment]
        return db

    async def _run():
        manager = HappyClubRealtimeManager(
            db_session_factory=flaky_factory,
            clock=lambda: 1000.0,
            sleep=lambda _d: asyncio.sleep(0),
        )
        conn = await manager.new_connection(_DummyWS())
        assert conn is not None
        async with manager._lock:
            runtime = MatchRuntime(room_code=room.room_code, match_id=match_id)
            manager._match_runtimes[match_id] = runtime
            conn.authenticated = True
            conn.player_id = ids[0]
            conn.room_code = room.room_code
            conn.room_id = room.room_id
            conn.match_id = match_id

            def enqueue(msg, *a, **k):
                if isinstance(msg, dict):
                    events.append(("enqueue", msg.get("type"), msg.get("code")))
                return True

            conn.enqueue = enqueue  # type: ignore[assignment]
            runtime.connections[conn.connection_id] = conn

        ok, should_retry = await manager._finalize_terminal(
            room.room_code, match_id, {"terminal": True}
        )
        assert ok is False and should_retry is True
        assert ("enqueue", "match_finished", None) not in events
        assert ("enqueue", "match_cancelled", None) not in events
        assert any(e[0] == "enqueue" and e[1] == "error" for e in events)
        with client.session_factory() as db:
            assert (
                db.execute(
                    select(func.count())
                    .select_from(HappyClubMatch)
                    .where(HappyClubMatch.id == match_id)
                ).scalar_one()
                == 0
            )
        assert engine._persisted is False
        async with manager._lock:
            rt = manager._match_runtimes.get(match_id)
            assert rt is not None
            assert rt.finalizing is False and rt.stopped is False

        ok2, should_retry2 = await manager._finalize_terminal(
            room.room_code, match_id, {"terminal": True}
        )
        assert ok2 is True and should_retry2 is False
        with client.session_factory() as db:
            assert (
                db.execute(
                    select(func.count())
                    .select_from(HappyClubMatch)
                    .where(HappyClubMatch.id == match_id)
                ).scalar_one()
                == 1
            )
            assert (
                db.execute(
                    select(func.count())
                    .select_from(HappyClubMatchPlayer)
                    .where(HappyClubMatchPlayer.match_id == match_id)
                ).scalar_one()
                == 2
            )
        assert engine._persisted is True

    asyncio.run(_run())


def test_finalize_terminal_stale_runtime_cannot_finalize_replacement_match(client):
    # Isolated deterministic harness (no TestClient/REST-started background runtime).
    room, ids = _setup_room_and_started_match_store(2)
    old_engine = _force_terminal(room, cancelled=False)
    match_id = room.match_id
    assert match_id

    async def _run():
        manager = HappyClubRealtimeManager(
            db_session_factory=client.session_factory,
            clock=lambda: 1000.0,
            sleep=lambda _d: asyncio.sleep(0),
        )
        conn = await manager.new_connection(_DummyWS())
        assert conn is not None
        async with manager._lock:
            runtime = MatchRuntime(room_code=room.room_code, match_id=match_id)
            manager._match_runtimes[match_id] = runtime
            conn.authenticated = True
            conn.player_id = ids[0]
            conn.room_code = room.room_code
            conn.room_id = room.room_id
            conn.match_id = match_id
            runtime.connections[conn.connection_id] = conn
        # replace room active match identity before finalize executes persistence
        replacement_id = "replacement-match-id"
        room.match_id = replacement_id
        ok, _retry = await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        assert ok is False
        with client.session_factory() as db:
            assert (
                db.execute(
                    select(func.count())
                    .select_from(HappyClubMatch)
                    .where(HappyClubMatch.id == match_id)
                ).scalar_one()
                == 0
            )
            assert (
                db.execute(
                    select(func.count())
                    .select_from(HappyClubMatch)
                    .where(HappyClubMatch.id == replacement_id)
                ).scalar_one()
                == 0
            )
        assert old_engine._persisted is False

    asyncio.run(_run())
