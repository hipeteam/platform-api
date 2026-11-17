"""Deterministic unit tests for Happy Club room-store housekeeping.

Covers the three public lifecycle helpers used by the background cleanup task
in ``app/main.py``: ``iter_room_codes``, ``cleanup_stale_rooms`` and
``migrate_host_if_grace_expired``. A fresh ``HappyClubRoomStore`` is used per
test and all time-dependent arguments are passed explicitly via ``now_s`` so
the suite never depends on wall-clock time.
"""

from __future__ import annotations

import time

from app.schemas.happy_club import HCRoomStatus
from app.services.happy_club.rooms import (
    HC_FINISHED_ROOM_TTL_S,
    HC_HOST_GRACE_WINDOW_S,
    HC_IDLE_LOBBY_TTL_S,
    HappyClubRoomStore,
)


def _make_room_with_members(store: HappyClubRoomStore, n: int = 2):
    """Create a lobby room with ``n`` members (host + n-1 guests)."""
    room = store.create_room("host-1", "Host")
    for i in range(2, n + 1):
        store.join_room(room.room_code, f"p{i}", f"P{i}")
    return room


def test_iter_room_codes_returns_active_room_codes():
    store = HappyClubRoomStore()
    assert store.iter_room_codes() == []

    room = store.create_room("host-1", "Host")
    codes = store.iter_room_codes()
    assert codes == [room.room_code]


def test_cleanup_stale_rooms_removes_idle_lobby_past_ttl():
    store = HappyClubRoomStore()
    room = _make_room_with_members(store, n=2)
    assert store.get_by_code(room.room_code) is not None

    # Far-future wall clock makes the lobby exceed the idle TTL.
    far_future = room.created_at.timestamp() + HC_IDLE_LOBBY_TTL_S + 1.0
    cleaned = store.cleanup_stale_rooms(now_s=far_future)

    assert cleaned == 1
    assert store.get_by_code(room.room_code) is None
    assert room.room_code not in store.iter_room_codes()


def test_cleanup_stale_rooms_keeps_fresh_lobby():
    store = HappyClubRoomStore()
    room = _make_room_with_members(store, n=2)

    # Within the idle TTL window the room must survive.
    now = room.created_at.timestamp() + HC_IDLE_LOBBY_TTL_S / 2.0
    cleaned = store.cleanup_stale_rooms(now_s=now)

    assert cleaned == 0
    assert store.get_by_code(room.room_code) is not None


def test_cleanup_stale_rooms_removes_finished_room_past_ttl():
    store = HappyClubRoomStore()
    room = _make_room_with_members(store, n=2)
    room.status = HCRoomStatus.RESULTS.value

    far_future = room.created_at.timestamp() + HC_FINISHED_ROOM_TTL_S + 1.0
    cleaned = store.cleanup_stale_rooms(now_s=far_future)

    assert cleaned == 1
    assert store.get_by_code(room.room_code) is None


def test_migrate_host_promotes_after_grace_window():
    store = HappyClubRoomStore()
    room = _make_room_with_members(store, n=2)
    second_id = "p2"

    # Mark the host as unexpectedly disconnected at t0.
    host = room.members["host-1"]
    store.set_member_disconnected(room.room_code, "host-1", now_s=1000.0)
    assert room.members["host-1"].disconnected_at == 1000.0
    assert room.host_player_id == "host-1"

    # Before the grace window elapses, no migration should happen.
    before = store.migrate_host_if_grace_expired(
        room.room_code, now_s=1000.0 + HC_HOST_GRACE_WINDOW_S - 0.5
    )
    assert before is False
    assert room.host_player_id == "host-1"

    # Once the grace window elapses, the earliest active member is promoted.
    after = store.migrate_host_if_grace_expired(
        room.room_code, now_s=1000.0 + HC_HOST_GRACE_WINDOW_S + 0.5
    )
    assert after is True
    assert room.host_player_id == second_id
    assert room.members[second_id].is_host is True


def test_migrate_host_noop_when_host_connected():
    store = HappyClubRoomStore()
    room = _make_room_with_members(store, n=2)

    migrated = store.migrate_host_if_grace_expired(
        room.room_code, now_s=time.time() + HC_HOST_GRACE_WINDOW_S * 2
    )
    assert migrated is False
    assert room.host_player_id == "host-1"