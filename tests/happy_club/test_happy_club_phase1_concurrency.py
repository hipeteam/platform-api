import asyncio
import logging

import pytest

from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service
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
def _reset_happy_club_state():
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()
    yield
    rooms_service.reset_happy_club_room_store()
    tickets_service.reset_nonce_cleanup_state()


def _make_manager(clock_value=1000.0):
    return HappyClubRealtimeManager(clock=lambda: clock_value, sleep=lambda _d: asyncio.sleep(0))


def _setup_room_and_started_match(n=2):
    host = "p1"
    room = rooms_service.happy_club_room_store.create_room(host_player_id=host, host_display_name="Host", is_guest=True)
    ids = [host]
    for i in range(2, n + 1):
        pid = f"p{i}"
        ids.append(pid)
        rooms_service.happy_club_room_store.join_room(room.room_code, player_id=pid, display_name=f"P{i}", is_guest=True)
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


async def _wait_done(task, timeout=1.0):
    await asyncio.wait_for(asyncio.shield(task), timeout=timeout)


async def _spin_until(predicate, timeout=1.0):
    loop = asyncio.get_running_loop()
    end = loop.time() + timeout
    while loop.time() < end:
        if predicate():
            return True
        await asyncio.sleep(0)
    return bool(predicate())


def _player_state(room, player_id):
    member = room.members[player_id]
    engine_p = room.engine.players[player_id] if room.engine else None
    return {
        "member_connected": member.connected,
        "member_left": member.left,
        "generation_seen": None,
        "score": getattr(engine_p, "score", None),
        "x": getattr(engine_p, "x", None),
        "y": getattr(engine_p, "y", None),
    }


def test_phase1_a_cancellation_before_unregister_starts():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])

        started = asyncio.Event()
        release = asyncio.Event()

        async def route_like_cleanup():
            await started.wait()
            await release.wait()
            await mgr.unregister_and_wait(conn, unexpected=True, timeout=0.05)

        t = asyncio.create_task(route_like_cleanup())
        started.set()
        await asyncio.sleep(0)
        t.cancel()
        with pytest.raises(asyncio.CancelledError):
            await t

        task = mgr.schedule_unregister(conn, unexpected=True)
        await _wait_done(task, timeout=1.0)
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert store.members[ids[0]].connected is False
        assert conn.connection_id not in mgr._cleanup_tasks
        assert mgr._player_connection.get(ids[0]) is None

    asyncio.run(_run())


def test_phase1_b_cancellation_while_unregister_running():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(_c, _phase):
            entered.set()
            await release.wait()

        mgr._test_hook_before_unregister = hook
        task = mgr.schedule_unregister(conn, unexpected=True)
        assert await _spin_until(entered.is_set)
        waiter = asyncio.create_task(mgr.unregister_and_wait(conn, unexpected=True, timeout=1.0))
        await asyncio.sleep(0)
        waiter.cancel()
        with pytest.raises(asyncio.CancelledError):
            await waiter

        assert mgr._cleanup_tasks.get(conn.connection_id) is task
        release.set()
        await _wait_done(task, timeout=1.0)
        assert conn.connection_id not in mgr._cleanup_tasks
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert store.members[ids[0]].connected is False

    asyncio.run(_run())


def test_phase1_c_cleanup_timeout_keeps_ownership_then_completes(caplog):
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(_c, _phase):
            entered.set()
            await release.wait()

        mgr._test_hook_before_unregister = hook
        task = mgr.schedule_unregister(conn, unexpected=True)
        assert await _spin_until(entered.is_set)

        caplog.set_level(logging.WARNING)
        await mgr.unregister_and_wait(conn, unexpected=True, timeout=0.01)
        assert not task.done()
        assert mgr._cleanup_tasks.get(conn.connection_id) is task
        assert any("timed out" in r.message.lower() for r in caplog.records)

        release.set()
        await _wait_done(task, timeout=1.0)
        assert task.done()
        assert conn.connection_id not in mgr._cleanup_tasks

    asyncio.run(_run())


def test_phase1_d_exception_after_caller_timeout_observed(caplog):
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(_c, _phase):
            entered.set()
            await release.wait()
            raise RuntimeError("boom-after-timeout")

        mgr._test_hook_before_unregister = hook
        task = mgr.schedule_unregister(conn, unexpected=True)
        assert await _spin_until(entered.is_set)
        await mgr.unregister_and_wait(conn, unexpected=True, timeout=0.01)
        assert mgr._cleanup_tasks.get(conn.connection_id) is task

        caplog.set_level(logging.ERROR)
        release.set()
        await asyncio.sleep(0)
        await asyncio.sleep(0)
        assert task.done()
        assert task.exception() is not None
        assert await _spin_until(lambda: conn.connection_id not in mgr._cleanup_tasks)
        assert any("cleanup task failed" in r.message.lower() for r in caplog.records)

    asyncio.run(_run())


def test_phase1_e_shutdown_pending_cleanup_retains_ownership(caplog):
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(_c, _phase):
            entered.set()
            await release.wait()

        mgr._test_hook_before_unregister = hook
        mgr._shutdown_cleanup_timeout_s = 0.01
        task = mgr.schedule_unregister(conn, unexpected=True)
        assert await _spin_until(entered.is_set)

        caplog.set_level(logging.WARNING)
        await mgr.shutdown()
        assert mgr.draining is True
        assert not task.done()
        assert mgr._cleanup_tasks.get(conn.connection_id) is task
        assert any("shutdown cleanup timed out" in r.message.lower() for r in caplog.records)

        release.set()
        await asyncio.sleep(0)
        await asyncio.sleep(0)
        assert task.done()
        assert await _spin_until(lambda: conn.connection_id not in mgr._cleanup_tasks)

        await mgr.shutdown()
        assert conn.connection_id not in mgr._cleanup_tasks

    asyncio.run(_run())


def test_phase1_concurrent_schedule_dedup_and_idempotent():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])
        t1 = mgr.schedule_unregister(conn, unexpected=True)
        t2 = mgr.schedule_unregister(conn, unexpected=True)
        assert t1 is t2
        await _wait_done(t1, timeout=1.0)
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert store.members[ids[0]].connected is False
        t3 = mgr.schedule_unregister(conn, unexpected=True)
        await _wait_done(t3, timeout=1.0)
        assert conn.connection_id not in mgr._cleanup_tasks
        assert mgr._player_connection.get(ids[0]) is None

    asyncio.run(_run())


def test_phase1_f_queued_movement_during_disconnect_cannot_mutate():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        before = store.engine.players[ids[0]]
        before_pos = (before.x, before.y, before.score)

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(_c, _payload):
            entered.set()
            await release.wait()

        mgr._test_hook_before_move_apply = hook
        move_task = asyncio.create_task(mgr.handle_message(conn, {"type": "move", "protocol": "happy-club.v1", "seq": 1, "dx": 1.0, "dy": 0.0}))
        assert await _spin_until(entered.is_set)

        # Begin disconnect and revoke authority/membership while move is paused before mutation.
        cleanup = mgr.schedule_unregister(conn, unexpected=True)
        await _wait_done(cleanup, timeout=1.0)
        assert store.members[ids[0]].connected is False

        release.set()
        await asyncio.wait_for(move_task, timeout=1.0)
        after = store.engine.players[ids[0]]
        assert (after.x, after.y, after.score) == before_pos
        assert mgr._player_connection.get(ids[0]) is None

    asyncio.run(_run())


def test_phase1_g_old_connection_after_replacement_cannot_mutate_or_remove_new():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn_a = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn_a, room, ids[0])
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        before = store.engine.players[ids[0]]
        before_pos = (before.x, before.y, before.score)

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(c, _payload):
            if c is conn_a:
                entered.set()
                await release.wait()

        mgr._test_hook_before_move_apply = hook
        move_task = asyncio.create_task(mgr.handle_message(conn_a, {"type": "move", "protocol": "happy-club.v1", "seq": 1, "dx": 1.0, "dy": 0.0}))
        assert await _spin_until(entered.is_set)

        conn_b = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn_b, room, ids[0])  # replacement installs new generation/mapping
        assert mgr._player_connection.get(ids[0]) == conn_b.connection_id
        assert conn_b.generation == conn_a.generation + 1

        release.set()
        await asyncio.wait_for(move_task, timeout=1.0)
        after = store.engine.players[ids[0]]
        assert (after.x, after.y, after.score) == before_pos

        await _wait_done(mgr.schedule_unregister(conn_a, unexpected=True), timeout=1.0)
        assert mgr._player_connection.get(ids[0]) == conn_b.connection_id
        assert conn_b.connection_id in mgr._connections
        assert store.members[ids[0]].connected is True
        assert mgr._player_generation[ids[0]] == conn_b.generation

    asyncio.run(_run())


def test_phase1_h_old_cleanup_after_replacement_does_not_affect_new():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn_a = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn_a, room, ids[0])

        entered = asyncio.Event()
        release = asyncio.Event()

        async def hook(c, _phase):
            if c is conn_a:
                entered.set()
                await release.wait()

        mgr._test_hook_before_unregister = hook
        old_cleanup = mgr.schedule_unregister(conn_a, unexpected=True)
        assert await _spin_until(entered.is_set)

        # Register replacement while old cleanup is suspended before authority/membership transition.
        conn_b = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn_b, room, ids[0])
        assert mgr._player_connection.get(ids[0]) == conn_b.connection_id

        release.set()
        await _wait_done(old_cleanup, timeout=1.0)
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert mgr._player_connection.get(ids[0]) == conn_b.connection_id
        assert conn_b.connection_id in mgr._connections
        assert mgr._player_generation[ids[0]] == conn_b.generation
        assert store.members[ids[0]].connected is True
        assert store.members[ids[0]].left is False
        # No stale disconnect transition should be recorded for authoritative replacement.
        # Engine reconnect/disconnect bookkeeping remains consistent with connected state.
        if store.engine and ids[0] in store.engine.players:
            assert store.engine.players[ids[0]].grace_expired is False

    asyncio.run(_run())


def test_phase1_concurrent_registration_leaves_one_authoritative_connection():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        # simulate concurrent registrations under manager lock sequencing
        conns = [await mgr.new_connection(_DummyWS()) for _ in range(3)]
        for c in conns:
            await _auth_conn(mgr, c, room, ids[0])
        active_id = mgr._player_connection.get(ids[0])
        assert active_id == conns[-1].connection_id
        assert mgr._player_generation[ids[0]] == conns[-1].generation
        assert sum(1 for c in mgr._connections.values() if c.player_id == ids[0]) >= 1
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)
        assert store.members[ids[0]].connected is True

    asyncio.run(_run())


def test_phase1_duplicate_disconnect_does_not_extend_reconnect_grace():
    async def _run():
        room, ids = _setup_room_and_started_match(2)
        mgr = _make_manager()
        conn = await mgr.new_connection(_DummyWS())
        await _auth_conn(mgr, conn, room, ids[0])
        store = rooms_service.happy_club_room_store.get_by_code(room.room_code)

        t1 = mgr.schedule_unregister(conn, unexpected=True)
        t2 = mgr.schedule_unregister(conn, unexpected=True)
        assert t1 is t2
        await _wait_done(t1, timeout=1.0)
        assert store.members[ids[0]].connected is False
        first_disc = None
        if store.engine and ids[0] in store.engine.players:
            first_disc = store.engine.players[ids[0]].disconnected_at

        # Repeated/late unregister attempts must be idempotent and not extend grace deadline.
        t3 = mgr.schedule_unregister(conn, unexpected=True)
        await _wait_done(t3, timeout=1.0)
        assert store.members[ids[0]].connected is False
        if store.engine and ids[0] in store.engine.players:
            assert store.engine.players[ids[0]].disconnected_at == first_disc

    asyncio.run(_run())

