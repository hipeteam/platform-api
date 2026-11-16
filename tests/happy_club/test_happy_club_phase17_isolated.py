"""Phase 1.7 isolated Happy Club persistence/finalization and runtime lifecycle tests.

These tests avoid FastAPI TestClient, WebSocket transport, and REST-started
background runtime tasks to provide deterministic evidence for Workstreams A/B.
"""

from __future__ import annotations

import asyncio
import gc

import pytest
from sqlalchemy import create_engine, func, select
from sqlalchemy.orm import sessionmaker
from sqlalchemy.pool import StaticPool

from app.database.session import Base
from app.models.happy_club import HappyClubMatch, HappyClubMatchPlayer
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club.color_rush.engine import MatchState
from app.services.happy_club.realtime import HappyClubRealtimeManager, MatchRuntime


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
def _reset_store():
    rooms_service.reset_happy_club_room_store()
    yield
    rooms_service.reset_happy_club_room_store()


@pytest.fixture
def session_factory():
    engine = create_engine(
        "sqlite://",
        connect_args={"check_same_thread": False},
        poolclass=StaticPool,
    )
    Base.metadata.create_all(bind=engine)
    factory = sessionmaker(bind=engine, autoflush=False, expire_on_commit=False)
    try:
        yield factory
    finally:
        engine.dispose()


def _make_manager(db_session_factory=None, clock_value=1000.0):
    return HappyClubRealtimeManager(
        db_session_factory=db_session_factory,
        clock=lambda: clock_value,
        sleep=lambda _d: asyncio.sleep(0),
    )


def _setup_started_room(n=2):
    host = "p1"
    room = rooms_service.happy_club_room_store.create_room(
        host_player_id=host, host_display_name="Host", is_guest=True
    )
    ids = [host]
    for i in range(2, n + 1):
        pid = f"p{i}"
        ids.append(pid)
        rooms_service.happy_club_room_store.join_room(
            room.room_code, player_id=pid, display_name=f"P{i}", is_guest=(i % 2 == 0)
        )
    for pid in ids:
        rooms_service.happy_club_room_store.set_ready(room.room_code, pid, True)
    room = rooms_service.happy_club_room_store.start_match(room.room_code, host, now_s=0.0, skip_countdown=True)
    return room, ids


def _force_terminal(room, *, cancelled=False):
    engine = room.engine
    assert engine is not None
    if cancelled:
        if engine.state == MatchState.WAITING:
            engine.start(0.0)
        engine.cancel_reason = "TEST_CANCEL"
        if not engine.is_terminal:
            engine._clear_inputs()
            engine.state = MatchState.CANCELLED
        engine.result = None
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


def _db_counts(session_factory, match_id):
    with session_factory() as db:
        m = db.execute(
            select(func.count()).select_from(HappyClubMatch).where(HappyClubMatch.id == match_id)
        ).scalar_one()
        p = db.execute(
            select(func.count())
            .select_from(HappyClubMatchPlayer)
            .where(HappyClubMatchPlayer.match_id == match_id)
        ).scalar_one()
    return int(m), int(p)


async def _attach_target(mgr, room, match_id, player_id):
    conn = await mgr.new_connection(_DummyWS())
    assert conn is not None
    async with mgr._lock:
        runtime = mgr._match_runtimes.get(match_id)
        if runtime is None:
            runtime = MatchRuntime(room_code=room.room_code, match_id=match_id)
            mgr._match_runtimes[match_id] = runtime
        conn.authenticated = True
        conn.player_id = player_id
        conn.room_code = room.room_code
        conn.room_id = room.room_id
        conn.match_id = match_id
        runtime.connections[conn.connection_id] = conn
    return conn, runtime


def test_persist_success_commit_before_success_broadcast(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        order = []
        real_factory = session_factory
        manager = _make_manager()

        def instrumented_factory():
            db = real_factory()
            orig_commit = db.commit
            orig_close = db.close

            def commit():
                order.append(("commit", id(db)))
                return orig_commit()

            def close():
                order.append(("close", id(db)))
                return orig_close()

            db.commit = commit  # type: ignore[assignment]
            db.close = close  # type: ignore[assignment]
            return db

        manager._db_session_factory = instrumented_factory
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])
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

        ok, should_retry = await manager._finalize_terminal(
            room.room_code, match_id, {"terminal": True}
        )
        assert ok is True and should_retry is False
        assert engine._persisted is True
        commit_idx = max(i for i, x in enumerate(order) if x[0] == "commit")
        db_id = order[commit_idx][1]
        success_idx = [
            i
            for i, x in enumerate(order)
            if x == ("enqueue", "match_finished") or x == ("enqueue", "match_cancelled")
        ]
        assert success_idx and success_idx[0] > commit_idx
        assert not any(x == ("enqueue", "error") for x in order)
        assert any(x == ("close", db_id) and i > commit_idx for i, x in enumerate(order))
        assert _db_counts(session_factory, match_id) == (1, 2)

    asyncio.run(_run())


def test_persist_commit_failure_no_success_retryable_then_succeeds(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        events = []
        calls = {"commit": 0}
        real_factory = session_factory
        manager = _make_manager()

        def flaky_factory():
            db = real_factory()
            orig_commit = db.commit

            def commit():
                calls["commit"] += 1
                if calls["commit"] == 1:
                    raise RuntimeError("commit failed")
                return orig_commit()

            db.commit = commit  # type: ignore[assignment]
            return db

        manager._db_session_factory = flaky_factory
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append((msg.get("type"), msg.get("code")))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]

        ok, should_retry = await manager._finalize_terminal(
            room.room_code, match_id, {"terminal": True}
        )
        assert ok is False and should_retry is True
        assert ("match_finished", None) not in events
        assert ("match_cancelled", None) not in events
        assert any(t == "error" for t, _ in events)
        assert _db_counts(session_factory, match_id) == (0, 0)
        assert engine._persisted is False

        ok2, should_retry2 = await manager._finalize_terminal(
            room.room_code, match_id, {"terminal": True}
        )
        assert ok2 is True and should_retry2 is False
        assert _db_counts(session_factory, match_id) == (1, 2)
        assert engine._persisted is True
        assert sum(1 for t, _ in events if t == "match_finished") == 1

    asyncio.run(_run())


def test_persist_repeated_finalize_idempotent_no_duplicate_rows_or_events(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        manager = _make_manager(db_session_factory=session_factory)
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])
        events = []

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append(msg.get("type"))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]
        for _ in range(3):
            ok, retry = await manager._finalize_terminal(
                room.room_code, match_id, {"terminal": True}
            )
            assert ok is True and retry is False
        assert _db_counts(session_factory, match_id) == (1, 2)
        assert engine._persisted is True
        assert events.count("match_finished") == 1

    asyncio.run(_run())


def test_persist_repeated_finalize_after_runtime_removed_idempotent(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        manager = _make_manager(db_session_factory=session_factory)
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])
        events = []

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append(msg.get("type"))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]
        ok, retry = await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        assert ok is True and retry is False
        assert match_id not in manager._match_runtimes
        for _ in range(2):
            ok2, retry2 = await manager._finalize_terminal(
                room.room_code, match_id, {"terminal": True}
            )
            assert ok2 is True and retry2 is False
        assert _db_counts(session_factory, match_id) == (1, 2)
        assert events.count("match_finished") == 1
        assert engine._persisted is True

    asyncio.run(_run())


def test_persist_missing_runtime_without_durable_record_not_success(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        manager = _make_manager(db_session_factory=session_factory)
        # No runtime attached/registered, no DB rows.
        ok, retry = await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        assert ok is False and retry is False
        assert _db_counts(session_factory, match_id) == (0, 0)
        assert engine._persisted is False

    asyncio.run(_run())


def test_persist_missing_runtime_db_lookup_failure_not_false_success(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id

        def broken_factory():
            raise RuntimeError("db unavailable")

        manager = _make_manager(db_session_factory=broken_factory)
        ok, retry = await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        assert ok is False and retry is False
        assert _db_counts(session_factory, match_id) == (0, 0)
        assert engine._persisted is False

    asyncio.run(_run())


def test_persist_concurrent_finalize_single_success_no_duplicate_rows(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=False)
        match_id = room.match_id
        assert match_id
        manager = _make_manager(db_session_factory=session_factory)
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])
        events = []

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append(msg.get("type"))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]
        results = await asyncio.gather(
            *(
                manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
                for _ in range(12)
            )
        )
        assert any(r == (True, False) for r in results)
        assert all(r in {(True, False), (False, True), (False, False)} for r in results)
        assert _db_counts(session_factory, match_id) == (1, 2)
        assert events.count("match_finished") == 1
        assert engine._persisted is True

    asyncio.run(_run())


def test_persist_stale_runtime_cannot_finalize_replacement_match(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        old_engine = _force_terminal(room, cancelled=False)
        old_match_id = room.match_id
        assert old_match_id
        manager = _make_manager(db_session_factory=session_factory)
        conn, _rt = await _attach_target(manager, room, old_match_id, ids[0])
        events = []

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append((msg.get("type"), msg.get("code")))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]
        store_room = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert store_room is not None
        store_room.match_id = "replacement-match-id"

        ok, should_retry = await manager._finalize_terminal(
            room.room_code, old_match_id, {"terminal": True}
        )
        assert ok is False
        assert ("match_finished", None) not in events
        assert ("match_cancelled", None) not in events
        assert _db_counts(session_factory, old_match_id) == (0, 0)
        assert _db_counts(session_factory, "replacement-match-id") == (0, 0)
        assert old_engine._persisted is False

    asyncio.run(_run())


def test_persist_cancelled_terminal_emits_cancelled_not_finished(session_factory):
    async def _run():
        room, ids = _setup_started_room(2)
        engine = _force_terminal(room, cancelled=True)
        match_id = room.match_id
        assert match_id
        manager = _make_manager(db_session_factory=session_factory)
        conn, _rt = await _attach_target(manager, room, match_id, ids[0])
        events = []

        def enqueue(msg, *a, **k):
            if isinstance(msg, dict):
                events.append(msg.get("type"))
            return True

        conn.enqueue = enqueue  # type: ignore[assignment]
        ok, retry = await manager._finalize_terminal(room.room_code, match_id, {"terminal": True})
        assert ok is True and retry is False
        assert "match_finished" not in events
        assert events.count("match_cancelled") == 1
        assert _db_counts(session_factory, match_id)[0] == 1
        assert engine._persisted is True

    asyncio.run(_run())


def test_runtime_ensure_match_task_concurrent_creates_single_task_and_cleans_up():
    async def _run():
        room, ids = _setup_started_room(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        assert conn is not None
        async with mgr._lock:
            runtime = MatchRuntime(room_code=room.room_code, match_id=room.match_id)
            mgr._match_runtimes[room.match_id] = runtime
            mgr._player_generation[ids[0]] = 1
            mgr._player_connection[ids[0]] = conn.connection_id
            conn.authenticated = True
            conn.player_id = ids[0]
            conn.room_code = room.room_code
            conn.room_id = room.room_id
            conn.match_id = room.match_id
            conn.generation = 1
            runtime.connections[conn.connection_id] = conn

        await asyncio.gather(*(mgr.ensure_match_task(room.match_id) for _ in range(30)))
        await asyncio.sleep(0)
        async with mgr._lock:
            runtime = mgr._match_runtimes[room.match_id]
            tasks = [
                rt.task for rt in mgr._match_runtimes.values() if rt.task and not rt.task.done()
            ]
            assert runtime.task is not None
            assert len(tasks) == 1 and tasks[0] is runtime.task

        mgr.draining = True
        if runtime.task:
            runtime.task.cancel()
            try:
                await runtime.task
            except asyncio.CancelledError:
                pass
        await asyncio.sleep(0)
        gc.collect()
        async with mgr._lock:
            rt = mgr._match_runtimes.get(room.match_id)
            assert rt is None or rt.task is None or rt.task.done()

    asyncio.run(_run())


def test_runtime_attach_and_ensure_rejected_when_draining_no_recreation():
    async def _run():
        room, _ids = _setup_started_room(2)
        mgr = _make_manager()
        mgr.draining = True
        got = await mgr.attach_room_connections(room.room_code)
        assert got is None
        async with mgr._lock:
            assert room.match_id not in mgr._match_runtimes
        await mgr.ensure_match_task(room.match_id)
        async with mgr._lock:
            rt = mgr._match_runtimes.get(room.match_id)
            assert rt is None or rt.task is None

    asyncio.run(_run())
