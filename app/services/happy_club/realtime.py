"""Happy Club Color Rush WebSocket transport/runtime (C3, single-instance MVP).

Server-authoritative realtime layer over existing C1/C2 services:
- ticket validation consumes C1 HMAC/nonce via happy_club.tickets
- room/match lifecycle and engine ownership via happy_club.rooms store
- ColorRushEngine remains the only gameplay authority

Ephemeral in-memory state: active connections, queues, and simulation tasks are
lost on process restart and are not recoverable.
"""

from __future__ import annotations

import asyncio
import json
import logging
import math
import time
from dataclasses import dataclass, field
from typing import Any, Callable

from fastapi import WebSocket

from app.schemas.happy_club import (
    HC_MAX_PAYLOAD_BYTES,
    HC_PROTOCOL_VERSION,
    HC_PROTOCOL_VERSION_V2,
    HC_WS_PROTOCOL_V2,
)
from app.services.happy_club import rooms as rooms_service
from app.services.happy_club import tickets as tickets_service
from app.services.happy_club.color_rush.engine import MatchState

PROTOCOL = "happy-club.v1"
PROTOCOL_V2 = "happy-club.v2"
WS_PATH = "/api/happy-club/ws"
MAX_MESSAGE_BYTES = HC_MAX_PAYLOAD_BYTES
OUTBOUND_QUEUE_MAX = 128
SNAPSHOT_BROADCAST_HZ = 10.0
SIM_TICK_HZ = 30.0
MOVE_RATE_LIMIT_PER_SEC = 60
SYNC_RATE_LIMIT_PER_SEC = 5
PING_RATE_LIMIT_PER_SEC = 10

_logger = logging.getLogger(__name__)


@dataclass(frozen=True)
class CloseFrame:
    code: int
    reason: str


@dataclass(eq=False)
class HCConnection:
    socket: WebSocket
    connection_id: int
    room_code: str | None = None
    room_id: str | None = None
    match_id: str | None = None
    player_id: str | None = None
    generation: int = 0
    authenticated: bool = False
    outbound: asyncio.Queue[dict | CloseFrame] = field(
        default_factory=lambda: asyncio.Queue(maxsize=OUTBOUND_QUEUE_MAX)
    )
    closing: bool = False
    last_seq_seen: int = -1
    rate_windows: dict[str, list[float]] = field(
        default_factory=lambda: {"move": [], "sync": [], "ping": []}
    )

    def enqueue(self, message: dict | CloseFrame, *, critical: bool = False) -> bool:
        if self.closing and not isinstance(message, CloseFrame):
            return False
        if isinstance(message, CloseFrame):
            self.closing = True
            try:
                while self.outbound.full():
                    self.outbound.get_nowait()
            except asyncio.QueueEmpty:
                pass
            try:
                self.outbound.put_nowait(message)
            except asyncio.QueueFull:
                return False
            return True
        try:
            self.outbound.put_nowait(message)
            return True
        except asyncio.QueueFull:
            if not critical:
                # drop/coalesce stale snapshots for slow clients
                try:
                    items = []
                    dropped = 0
                    while not self.outbound.empty():
                        item = self.outbound.get_nowait()
                        if isinstance(item, CloseFrame):
                            items.append(item)
                            continue
                        t = item.get("type")
                        if dropped < 16 and t in {
                            "match_snapshot",
                            "room_snapshot",
                            "phase_changed",
                            "player_updated",
                        }:
                            dropped += 1
                            continue
                        items.append(item)
                    for item in items:
                        try:
                            self.outbound.put_nowait(item)
                        except asyncio.QueueFull:
                            break
                except Exception:
                    pass
                try:
                    self.outbound.put_nowait(message)
                    return True
                except asyncio.QueueFull:
                    pass
            # critical terminal/error must not be silently dropped
            self.closing = True
            try:
                while self.outbound.full():
                    self.outbound.get_nowait()
            except asyncio.QueueEmpty:
                pass
            try:
                self.outbound.put_nowait(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": "SLOW_CONSUMER",
                        "message": "Client queue overflow",
                    }
                )
            except Exception:
                pass
            try:
                self.outbound.put_nowait(CloseFrame(1013, "Slow consumer"))
            except Exception:
                pass
            return False

    def close(self, code: int = 1000, reason: str = "") -> None:
        # Preserve already-queued critical error/context if possible, then append close.
        self.closing = True
        if self.outbound.full():
            # Drop oldest non-critical snapshot-like messages to make room for close frame.
            try:
                kept = []
                while not self.outbound.empty():
                    item = self.outbound.get_nowait()
                    if isinstance(item, CloseFrame):
                        continue
                    t = item.get("type") if isinstance(item, dict) else None
                    if (
                        t in {"match_snapshot", "room_snapshot", "phase_changed", "player_updated"}
                        and len(kept) > 0
                    ):
                        continue
                    kept.append(item)
                for item in kept[-(OUTBOUND_QUEUE_MAX - 1) :]:
                    try:
                        self.outbound.put_nowait(item)
                    except asyncio.QueueFull:
                        break
            except Exception:
                pass
        try:
            self.outbound.put_nowait(CloseFrame(code, reason))
        except asyncio.QueueFull:
            try:
                while self.outbound.full():
                    self.outbound.get_nowait()
            except asyncio.QueueEmpty:
                pass
            try:
                self.outbound.put_nowait(CloseFrame(code, reason))
            except Exception:
                pass

    def check_rate(self, bucket: str, limit: int, window_s: float = 1.0) -> bool:
        now = time.monotonic()
        times = self.rate_windows.setdefault(bucket, [])
        times[:] = [t for t in times if now - t < window_s]
        if len(times) >= limit:
            return False
        times.append(now)
        return True


@dataclass
class MatchRuntime:
    room_code: str
    match_id: str
    task: asyncio.Task | None = None
    connections: dict[int, HCConnection] = field(default_factory=dict)
    last_broadcast_mono: float = 0.0
    finalizing: bool = False
    stopped: bool = False


def _jsonable(value: Any) -> Any:
    return json.loads(json.dumps(value, default=str))


def _validate_envelope(msg: dict[str, Any]) -> str | None:
    msg_type = msg.get("type")
    if not isinstance(msg_type, str) or not msg_type:
        return "INVALID_MESSAGE"
    proto = msg.get("protocol", msg.get("v", PROTOCOL))
    if proto not in (PROTOCOL, HC_PROTOCOL_VERSION, str(HC_PROTOCOL_VERSION), 1):
        return "UNSUPPORTED_PROTOCOL"
    seq = msg.get("seq")
    if seq is not None and (not isinstance(seq, int) or isinstance(seq, bool) or seq < 0):
        return "INVALID_SEQUENCE"
    return None


def _validate_move(msg: dict[str, Any]) -> tuple[dict[str, float] | None, str | None]:
    payload = msg.get("payload") if isinstance(msg.get("payload"), dict) else msg
    dx = payload.get("dx", 0.0)
    dy = payload.get("dy", 0.0)
    if isinstance(dx, bool) or isinstance(dy, bool):
        return None, "INVALID_INPUT"
    try:
        dx_f = float(dx)
        dy_f = float(dy)
    except TypeError, ValueError:
        return None, "INVALID_INPUT"
    if not math.isfinite(dx_f) or not math.isfinite(dy_f):
        return None, "INVALID_INPUT"
    mag = math.hypot(dx_f, dy_f)
    if mag > 1.0:
        dx_f /= mag
        dy_f /= mag
    return {"dx": dx_f, "dy": dy_f}, None


class HappyClubRealtimeManager:
    def __init__(
        self,
        *,
        db_session_factory: Callable | None = None,
        tick_hz: float = SIM_TICK_HZ,
        snapshot_hz: float = SNAPSHOT_BROADCAST_HZ,
        clock: Callable[[], float] | None = None,
        sleep: Callable[[float], Any] | None = None,
    ) -> None:
        self._db_session_factory = db_session_factory
        self._tick_hz = float(tick_hz)
        self._snapshot_hz = float(snapshot_hz)
        self._clock = clock or time.monotonic
        self._sleep = sleep or asyncio.sleep
        self._lock = asyncio.Lock()
        self._connections: dict[int, HCConnection] = {}
        self._player_connection: dict[str, int] = {}
        self._player_generation: dict[str, int] = {}
        self._match_runtimes: dict[str, MatchRuntime] = {}
        self._next_connection_id = 1
        self.draining = False
        # Connection cleanup ownership: route handlers schedule unregister through the
        # manager so any task that can outlive a request/shutdown boundary is strongly
        # referenced, observed, and awaited during shutdown with a bounded policy.
        self._cleanup_tasks: dict[int, asyncio.Task] = {}
        self._cleanup_timeout_s = 2.0
        self._shutdown_cleanup_timeout_s = 2.0
        # Test-only deterministic hooks (default no-op). Production callers must not set.
        self._test_hook_before_unregister: Callable[[HCConnection, str], Any] | None = None
        self._test_hook_before_move_apply: (
            Callable[[HCConnection, dict[str, float]], Any] | None
        ) = None

    async def new_connection(self, socket: WebSocket) -> HCConnection | None:
        async with self._lock:
            if self.draining:
                return None
            cid = self._next_connection_id
            self._next_connection_id += 1
            conn = HCConnection(socket=socket, connection_id=cid)
            self._connections[cid] = conn
            return conn

    def _on_cleanup_done(self, connection_id: int, task: asyncio.Task) -> None:
        current = self._cleanup_tasks.get(connection_id)
        if current is task and task.done():
            self._cleanup_tasks.pop(connection_id, None)
        try:
            exc = task.exception()
        except asyncio.CancelledError:
            return
        except Exception:
            _logger.exception(
                "Failed to inspect Happy Club cleanup task connection=%s", connection_id
            )
            return
        if exc is not None:
            _logger.exception(
                "Happy Club cleanup task failed connection=%s", connection_id, exc_info=exc
            )

    def schedule_unregister(
        self, connection: HCConnection, *, unexpected: bool = True
    ) -> asyncio.Task:
        existing = self._cleanup_tasks.get(connection.connection_id)
        if existing is not None and not existing.done():
            return existing
        # A previous completed/failed task must not block a legitimate retry; keep only
        # live tasks as ownership references. Completed entries are removed by callback.
        if existing is not None and existing.done():
            self._cleanup_tasks.pop(connection.connection_id, None)
        task = asyncio.create_task(
            self.unregister(connection, unexpected=unexpected),
            name=f"happy-club-unregister-{connection.connection_id}",
        )
        self._cleanup_tasks[connection.connection_id] = task
        task.add_done_callback(
            lambda done, cid=connection.connection_id: self._on_cleanup_done(cid, done)
        )
        return task

    async def unregister_and_wait(
        self, connection: HCConnection, *, unexpected: bool = True, timeout: float | None = None
    ) -> None:
        task = self.schedule_unregister(connection, unexpected=unexpected)
        wait_timeout = self._cleanup_timeout_s if timeout is None else float(timeout)
        try:
            await asyncio.wait_for(asyncio.shield(task), timeout=wait_timeout)
        except asyncio.TimeoutError:
            _logger.warning(
                "Happy Club unregister timed out connection=%s timeout_s=%.3f",
                connection.connection_id,
                wait_timeout,
            )
            return
        except asyncio.CancelledError:
            raise
        except Exception:
            _logger.exception(
                "Happy Club unregister wait failed connection=%s", connection.connection_id
            )
            return

    async def _maybe_await(self, value: Any) -> Any:
        if asyncio.iscoroutine(value):
            return await value
        return value

    async def unregister(self, connection: HCConnection, *, unexpected: bool = True) -> None:
        hook = getattr(self, "_test_hook_before_unregister", None)
        if hook is not None:
            await self._maybe_await(hook(connection, "before_unregister"))
        player_id = connection.player_id
        room_code = connection.room_code
        match_id = connection.match_id
        authenticated = bool(connection.authenticated)
        generation = int(getattr(connection, "generation", 0) or 0)
        async with self._lock:
            current = self._connections.pop(connection.connection_id, None)
            if current is None:
                return
            was_active = bool(
                player_id and self._player_connection.get(player_id) == connection.connection_id
            )
            current_generation = self._player_generation.get(player_id, 0) if player_id else 0
            if was_active:
                # If this connection was authoritative, remove mapping. A reconnect/replacement
                # increments generation and replaces mapping atomically in authenticate_join.
                self._player_connection.pop(player_id, None)
            if match_id:
                runtime = self._match_runtimes.get(match_id)
                if runtime:
                    runtime.connections.pop(connection.connection_id, None)
            else:
                # defensive: remove from any runtime that still references this connection
                for rt in self._match_runtimes.values():
                    if connection.connection_id in rt.connections:
                        rt.connections.pop(connection.connection_id, None)
                        break
            mark = (
                unexpected
                and was_active
                and authenticated
                and player_id
                and room_code
                and generation == current_generation
                and self._player_connection.get(player_id) is None
            )
            if mark:
                # Mutate room membership while holding manager lock so a reconnect/replacement
                # cannot install a newer authority and race a stale disconnect transition.
                # Room store operations are in-memory/non-blocking (RLock + engine state).
                try:
                    rooms_service.happy_club_room_store.set_member_disconnected(
                        room_code, player_id, now_s=self._clock()
                    )
                except Exception:
                    _logger.exception(
                        "Failed to mark Happy Club disconnect room=%s player=%s",
                        room_code,
                        player_id,
                    )

    async def authenticate_join(
        self,
        connection: HCConnection,
        *,
        token: str,
        room_code_req: str,
        app_settings,
    ) -> tuple[dict[str, Any] | None, str | None, int]:
        if self.draining:
            return None, "SERVER_DRAINING", 1012
        if connection.authenticated:
            return None, "ALREADY_AUTHENTICATED", 1008
        if (
            not isinstance(token, str)
            or not token
            or not isinstance(room_code_req, str)
            or not room_code_req.strip()
        ):
            return None, "INVALID_MESSAGE", 1008

        def _auth():
            room = rooms_service.happy_club_room_store.get_by_code(room_code_req)
            if room is None:
                return None, "ROOM_NOT_FOUND", 1008
            if self._db_session_factory is None:
                return None, "TICKET_VALIDATION_UNAVAILABLE", 1011
            db = self._db_session_factory()
            try:
                try:
                    payload = tickets_service.verify_and_consume_ticket(
                        db, token, room_code_req, app_settings=app_settings
                    )
                except tickets_service.HappyClubTicketError as exc:
                    code = str(exc)
                    if code == "TICKET_VALIDATION_UNAVAILABLE":
                        return None, code, 1011
                    return None, code, 1008
                except Exception:
                    return None, "TICKET_VALIDATION_UNAVAILABLE", 1011
            finally:
                try:
                    db.close()
                except Exception:
                    pass
            player_id = str(payload.get("sub") or payload.get("playerId") or "")
            ticket_room_id = str(payload.get("roomId") or "")
            ticket_room_code = str(payload.get("roomCode") or "").strip().upper()
            if not player_id:
                return None, "TICKET_INVALID", 1008
            if ticket_room_id != room.room_id or ticket_room_code != room.room_code:
                return None, "WRONG_ROOM", 1008
            member = room.members.get(player_id)
            if member is None or getattr(member, "left", False):
                return None, "NOT_ROOM_MEMBER", 1008
            return (
                {
                    "player_id": player_id,
                    "room_code": room.room_code,
                    "room_id": room.room_id,
                    "match_id": room.match_id,
                },
                None,
                1000,
            )

        data, err, close_code = await asyncio.to_thread(_auth)
        if err or data is None:
            return None, err or "TICKET_INVALID", close_code

        player_id = data["player_id"]
        room_code = data["room_code"]
        replaced: HCConnection | None = None
        async with self._lock:
            if self.draining:
                return None, "SERVER_DRAINING", 1012
            old_id = self._player_connection.get(player_id)
            if old_id is not None and old_id != connection.connection_id:
                replaced = self._connections.get(old_id)
            generation = self._player_generation.get(player_id, 0) + 1
            self._player_generation[player_id] = generation
            self._player_connection[player_id] = connection.connection_id
            connection.authenticated = True
            connection.player_id = player_id
            connection.room_code = room_code
            connection.room_id = data["room_id"]
            connection.match_id = data.get("match_id")
            connection.generation = generation

        if replaced is not None and replaced is not connection:
            # Do not clear replaced identity fields here: its cleanup/unregister path must be able to
            # determine safely that it is no longer the authoritative active connection.
            replaced.close(4001, "Replaced by newer connection")

        # Reconnect membership under manager lock after authority installation to prevent
        # stale disconnect cleanup (same lock domain) from racing and reverting connected state.
        async with self._lock:
            if (
                self._player_connection.get(player_id) == connection.connection_id
                and connection.generation == generation
            ):
                try:
                    rooms_service.happy_club_room_store.reconnect_member(
                        room_code, player_id, now_s=self._clock()
                    )
                except Exception:
                    _logger.exception(
                        "Failed to mark Happy Club reconnect room=%s player=%s",
                        room_code,
                        player_id,
                    )

        room = await asyncio.to_thread(rooms_service.happy_club_room_store.get_by_code, room_code)
        if room and room.match_id and room.engine is not None:
            async with self._lock:
                connection.match_id = room.match_id
                runtime = self._match_runtimes.get(room.match_id)
                if runtime is None:
                    runtime = MatchRuntime(room_code=room.room_code, match_id=room.match_id)
                    self._match_runtimes[room.match_id] = runtime
                runtime.connections[connection.connection_id] = connection
            await self.ensure_match_task(room.match_id)

        snapshot = await self.build_snapshot(room_code, player_id)
        snapshot["type"] = "connected"
        return snapshot, None, 1000

    async def ensure_match_task(self, match_id: str) -> None:
        async with self._lock:
            if self.draining:
                return
            runtime = self._match_runtimes.get(match_id)
            if runtime is None or runtime.stopped:
                return
            if runtime.task and not runtime.task.done():
                return
            # Runtime identity is bound to room_code + match_id via runtime state.
            runtime.task = asyncio.create_task(
                self._run_match_loop(runtime.room_code, match_id),
                name=f"happy-club-match-{match_id}",
            )

    async def attach_room_connections(self, room_code: str) -> str | None:
        if self.draining:
            return None

        def _get():
            room = rooms_service.happy_club_room_store.get_by_code(room_code)
            if room is None or not room.match_id or room.engine is None:
                return None
            return room.match_id

        match_id = await asyncio.to_thread(_get)
        if not match_id:
            return None
        async with self._lock:
            if self.draining:
                return None
            runtime = self._match_runtimes.get(match_id)
            if runtime is None:
                runtime = MatchRuntime(room_code=room_code, match_id=match_id)
                self._match_runtimes[match_id] = runtime
            elif runtime.stopped:
                return None
            for conn in self._connections.values():
                if conn.authenticated and conn.room_code == room_code and conn.player_id:
                    conn.match_id = match_id
                    runtime.connections[conn.connection_id] = conn
        await self.ensure_match_task(match_id)
        return match_id

    async def build_snapshot(self, room_code: str, player_id: str | None = None) -> dict[str, Any]:
        def _get():
            room = rooms_service.happy_club_room_store.get_by_code(room_code)
            if room is None:
                return {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "ROOM_NOT_FOUND",
                    "message": "Room not found",
                }
            status = rooms_service.happy_club_room_store.get_match_status(
                room_code, player_id=player_id
            )
            players = []
            for m in room.members.values():
                if getattr(m, "left", False):
                    continue
                players.append(
                    {
                        "player_id": m.player_id,
                        "display_name": m.display_name,
                        "is_host": bool(m.is_host),
                        "ready": bool(m.ready),
                        "connected": bool(m.connected),
                    }
                )
            engine = (
                _jsonable(room.engine.get_state_snapshot()) if room.engine is not None else None
            )
            status_interrupted = bool(status.get("interrupted"))
            interrupted = status_interrupted or bool(
                room.match_id and room.engine is None and room.status == "in_match"
            )
            reason = status.get("interrupted_reason") if interrupted else None
            return {
                "protocol": PROTOCOL,
                "v": HC_PROTOCOL_VERSION,
                "room_code": room.room_code,
                "room_id": room.room_id,
                "player_id": player_id,
                "room": {
                    "room_code": room.room_code,
                    "room_id": room.room_id,
                    "host_player_id": room.host_player_id,
                    "status": room.status,
                    "match_id": room.match_id,
                    "players": players,
                },
                "match": _jsonable(status),
                "engine": engine,
                "runtime_available": bool(room.engine is not None or not room.match_id),
                "interrupted": bool(interrupted),
                "interrupted_reason": reason,
            }

        return await asyncio.to_thread(_get)

    async def send_snapshot(
        self, connection: HCConnection, *, msg_type: str = "room_snapshot"
    ) -> None:
        if not connection.authenticated or not connection.room_code or not connection.player_id:
            return
        snap = await self.build_snapshot(connection.room_code, connection.player_id)
        snap["type"] = msg_type
        connection.enqueue(snap, critical=False)

    async def broadcast_room(self, room_code: str, *, msg_type: str = "room_snapshot") -> None:
        async with self._lock:
            targets = [
                c
                for c in self._connections.values()
                if c.authenticated and c.room_code == room_code and c.player_id
            ]
        for conn in targets:
            await self.send_snapshot(conn, msg_type=msg_type)

    async def _is_active_connection(self, connection: HCConnection) -> bool:
        if connection.closing or not connection.authenticated or not connection.player_id:
            return False
        async with self._lock:
            return (
                self._player_connection.get(connection.player_id) == connection.connection_id
                and self._connections.get(connection.connection_id) is connection
            )

    async def _is_active_for_gameplay(
        self, connection: HCConnection, *, room_code: str | None = None, match_id: str | None = None
    ) -> bool:
        if connection.closing or not connection.authenticated or not connection.player_id:
            return False
        async with self._lock:
            if self._player_connection.get(connection.player_id) != connection.connection_id:
                return False
            current = self._connections.get(connection.connection_id)
            if current is not connection:
                return False
            if room_code is not None and connection.room_code != room_code:
                return False
            if match_id is not None and connection.match_id != match_id:
                return False
            return True

    async def handle_message(self, connection: HCConnection, msg: dict[str, Any]) -> None:
        if not connection.authenticated or not connection.player_id or not connection.room_code:
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "UNAUTHENTICATED",
                    "message": "Join with ticket first",
                },
                critical=False,
            )
            connection.close(1008, "Unauthenticated")
            return
        if not await self._is_active_connection(connection):
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "CONNECTION_REPLACED",
                    "message": "Connection replaced",
                },
                critical=True,
            )
            connection.close(4001, "Replaced by newer connection")
            return
        err = _validate_envelope(msg)
        if err:
            connection.enqueue(
                {"type": "error", "protocol": PROTOCOL, "code": err, "message": "Invalid message"},
                critical=False,
            )
            if err == "UNSUPPORTED_PROTOCOL":
                connection.close(1002, "Unsupported protocol")
            return
        msg_type = msg.get("type")
        seq = msg.get("seq")
        if isinstance(seq, int):
            if msg_type == "move" and seq <= connection.last_seq_seen:
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": "STALE_SEQUENCE",
                        "message": "Stale sequence",
                    },
                    critical=False,
                )
                return
            if seq > connection.last_seq_seen:
                connection.last_seq_seen = seq
        if msg_type == "ping":
            if not connection.check_rate("ping", PING_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            connection.enqueue(
                {"type": "pong", "protocol": PROTOCOL, "ts": msg.get("ts")}, critical=False
            )
            return
        if msg_type == "sync":
            if not connection.check_rate("sync", SYNC_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            await self.send_snapshot(connection, msg_type="room_snapshot")
            return
        if msg_type == "move":
            if not connection.check_rate("move", MOVE_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            payload, perr = _validate_move(msg)
            if perr or payload is None:
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL,
                        "code": perr or "INVALID_INPUT",
                        "message": "Invalid move",
                    },
                    critical=False,
                )
                return
            await self._apply_move(connection, payload)
            return
        if msg_type == "join":
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "ALREADY_JOINED",
                    "message": "Already authenticated",
                },
                critical=False,
            )
            return
        connection.enqueue(
            {
                "type": "error",
                "protocol": PROTOCOL,
                "code": "UNKNOWN_MESSAGE",
                "message": "Unknown message type",
            },
            critical=False,
        )

    async def handle_message_v2(self, connection: HCConnection, msg: dict[str, Any]) -> None:
        """Handle v2 protocol messages with extended action types."""
        if not connection.authenticated or not connection.player_id or not connection.room_code:
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL_V2,
                    "code": "UNAUTHENTICATED",
                    "message": "Join with ticket first",
                },
                critical=False,
            )
            connection.close(1008, "Unauthenticated")
            return
        if not await self._is_active_connection(connection):
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL_V2,
                    "code": "CONNECTION_REPLACED",
                    "message": "Connection replaced",
                },
                critical=True,
            )
            connection.close(4001, "Replaced by newer connection")
            return
        err = _validate_envelope(msg)
        if err:
            connection.enqueue(
                {"type": "error", "protocol": PROTOCOL_V2, "code": err, "message": "Invalid message"},
                critical=False,
            )
            if err == "UNSUPPORTED_PROTOCOL":
                connection.close(1002, "Unsupported protocol")
            return
        msg_type = msg.get("type")
        seq = msg.get("seq")
        if isinstance(seq, int):
            if msg_type in {"move", "dash", "slap", "grab", "throw", "emote"} and seq <= connection.last_seq_seen:
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": "STALE_SEQUENCE",
                        "message": "Stale sequence",
                    },
                    critical=False,
                )
                return
            if seq > connection.last_seq_seen:
                connection.last_seq_seen = seq
        if msg_type == "ping":
            if not connection.check_rate("ping", PING_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            connection.enqueue(
                {"type": "pong", "protocol": PROTOCOL_V2, "ts": msg.get("ts")}, critical=False
            )
            return
        if msg_type == "sync":
            if not connection.check_rate("sync", SYNC_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            await self.send_snapshot(connection, msg_type="room_snapshot")
            return
        if msg_type == "move":
            if not connection.check_rate("move", MOVE_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            payload, perr = _validate_move(msg)
            if perr or payload is None:
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": perr or "INVALID_INPUT",
                        "message": "Invalid move",
                    },
                    critical=False,
                )
                return
            await self._apply_move_v2(connection, payload)
            return
        if msg_type == "dash":
            if not connection.check_rate("move", MOVE_RATE_LIMIT_PER_SEC):
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": "RATE_LIMITED",
                        "message": "Rate limited",
                    },
                    critical=False,
                )
                return
            payload, perr = _validate_move(msg)
            if perr or payload is None:
                connection.enqueue(
                    {
                        "type": "error",
                        "protocol": PROTOCOL_V2,
                        "code": perr or "INVALID_INPUT",
                        "message": "Invalid dash",
                    },
                    critical=False,
                )
                return
            await self._apply_dash_v2(connection, payload)
            return
        if msg_type == "slap":
            await self._apply_slap_v2(connection, msg.get("payload", {}))
            return
        if msg_type == "grab":
            await self._apply_grab_v2(connection, msg.get("payload", {}))
            return
        if msg_type == "throw":
            await self._apply_throw_v2(connection, msg.get("payload", {}))
            return
        if msg_type == "emote":
            await self._apply_emote_v2(connection, msg.get("payload", {}))
            return
        if msg_type == "join":
            connection.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL_V2,
                    "code": "ALREADY_JOINED",
                    "message": "Already authenticated",
                },
                critical=False,
            )
            return
        connection.enqueue(
            {
                "type": "error",
                "protocol": PROTOCOL_V2,
                "code": "UNKNOWN_MESSAGE",
                "message": "Unknown message type",
            },
            critical=False,
        )

    async def _apply_move_v2(self, connection: HCConnection, payload: dict[str, float]) -> None:
        """Apply movement input for v2 (includes dz for 3D)."""
        # For now, reuse the v1 move logic but accept dz
        await self._apply_move(connection, payload)

    async def _apply_dash_v2(self, connection: HCConnection, payload: dict[str, float]) -> None:
        """Apply dash input - burst of speed consuming stamina."""
        room_code = connection.room_code
        player_id = connection.player_id
        match_id = connection.match_id
        if not room_code or not player_id:
            return
        if not await self._is_active_for_gameplay(connection, room_code=room_code, match_id=match_id):
            return
        now_mono = self._clock()

        def _do() -> bool:
            if not room_code or not player_id:
                return False
            room = rooms_service.happy_club_room_store.get_by_code(room_code)
            if room is None or room.engine is None:
                return False
            if match_id and room.match_id != match_id:
                return False
            member = room.members.get(player_id)
            if member is None or getattr(member, "left", False) or not getattr(member, "connected", True):
                return False
            # Check if engine supports v2 actions (has stamina system)
            engine = room.engine
            if not hasattr(engine, "apply_dash"):
                return False
            engine_now = rooms_service.happy_club_room_store._engine_now_s(room, now_s=now_mono)
            return bool(
                engine.apply_dash(
                    player_id,
                    {"player_id": player_id, "dx": payload["dx"], "dy": payload["dy"], "dz": payload.get("dz", 0.0)},
                    now_s=engine_now,
                )
            )

        try:
            await asyncio.to_thread(_do)
        except Exception:
            _logger.exception("Failed to apply Happy Club v2 dash room=%s player=%s", room_code, player_id)

    async def _apply_slap_v2(self, connection: HCConnection, payload: dict[str, Any]) -> None:
        """Apply slap action - knockback nearby player."""
        # Implementation will be added when PlushieKnockoutEngine is created
        pass

    async def _apply_grab_v2(self, connection: HCConnection, payload: dict[str, Any]) -> None:
        """Apply grab action - grab player or item."""
        # Implementation will be added when PlushieKnockoutEngine is created
        pass

    async def _apply_throw_v2(self, connection: HCConnection, payload: dict[str, Any]) -> None:
        """Apply throw action - throw held item."""
        # Implementation will be added when GummyCandyRushEngine is created
        pass

    async def _apply_emote_v2(self, connection: HCConnection, payload: dict[str, Any]) -> None:
        """Apply emote action - play emote animation."""
        # Broadcast emote to other players
        room_code = connection.room_code
        player_id = connection.player_id
        if not room_code or not player_id:
            return
        emote_id = payload.get("emote_id", "wave")
        await self.broadcast_room(
            room_code,
            msg_type="emote_played",
            extra={"player_id": player_id, "emote_id": emote_id},
        )

    async def broadcast_room(
        self, room_code: str, *, msg_type: str = "room_snapshot", extra: dict[str, Any] | None = None
    ) -> None:
        async with self._lock:
            targets = [
                c
                for c in self._connections.values()
                if c.authenticated and c.room_code == room_code and c.player_id
            ]
        for conn in targets:
            snap = await self.build_snapshot(room_code, conn.player_id)
            snap["type"] = msg_type
            if extra:
                snap.update(extra)
            conn.enqueue(snap, critical=False)

    async def _apply_move(self, connection: HCConnection, payload: dict[str, float]) -> None:
        room_code = connection.room_code
        player_id = connection.player_id
        match_id = connection.match_id
        if not room_code or not player_id:
            return
        if not await self._is_active_for_gameplay(
            connection, room_code=room_code, match_id=match_id
        ):
            return
        now_mono = self._clock()
        hook = getattr(self, "_test_hook_before_move_apply", None)
        if hook is not None:
            await self._maybe_await(hook(connection, dict(payload)))

        def _do() -> bool:
            if not room_code or not player_id:
                return False
            room = rooms_service.happy_club_room_store.get_by_code(room_code)
            if room is None or room.engine is None:
                return False
            if match_id and room.match_id != match_id:
                return False
            member = room.members.get(player_id)
            if (
                member is None
                or getattr(member, "left", False)
                or not getattr(member, "connected", True)
            ):
                return False
            engine_now = rooms_service.happy_club_room_store._engine_now_s(room, now_s=now_mono)
            return bool(
                room.engine.apply_input(
                    player_id,
                    {"player_id": player_id, "dx": payload["dx"], "dy": payload["dy"]},
                    now_s=engine_now,
                )
            )

        try:
            await asyncio.to_thread(_do)
        except Exception:
            _logger.exception(
                "Failed to apply Happy Club move room=%s player=%s", room_code, player_id
            )

    async def _run_match_loop(self, room_code: str, match_id: str) -> None:
        tick_interval = 1.0 / self._tick_hz if self._tick_hz > 0 else 1.0 / 30.0
        snapshot_interval = 1.0 / self._snapshot_hz if self._snapshot_hz > 0 else 0.1
        next_tick = self._clock()
        try:
            while not self.draining:
                async with self._lock:
                    runtime = self._match_runtimes.get(match_id)
                    if runtime is None or runtime.stopped:
                        return
                    if runtime.room_code != room_code:
                        return
                    room_code = runtime.room_code
                room = await asyncio.to_thread(
                    rooms_service.happy_club_room_store.get_by_code, room_code
                )
                if room is None or room.match_id != match_id:
                    return
                if room.engine is None:
                    await self._emit_runtime_unavailable(
                        room_code, match_id, room.interrupted_reason or "RUNTIME_UNAVAILABLE"
                    )
                    return
                now_mono = self._clock()

                def _step():
                    engine = room.engine
                    if engine is None:
                        return None
                    engine_now = rooms_service.happy_club_room_store._engine_now_s(
                        room, now_s=now_mono
                    )
                    before = (engine.state.value, engine.round_number)
                    engine.advance_to(engine_now)
                    after = (engine.state.value, engine.round_number)
                    return {
                        "before_state": before[0],
                        "after_state": after[0],
                        "before_round": before[1],
                        "after_round": after[1],
                        "terminal": engine.is_terminal,
                    }

                info = await asyncio.to_thread(_step)
                if info is None:
                    await self._emit_runtime_unavailable(room_code, match_id, "RUNTIME_UNAVAILABLE")
                    return

                if (
                    info["before_state"] != info["after_state"]
                    or info["before_round"] != info["after_round"]
                ):
                    await self._broadcast_match_event(room_code, match_id, "phase_changed", info)

                async with self._lock:
                    runtime = self._match_runtimes.get(match_id)
                    do_snapshot = bool(
                        runtime and now_mono - runtime.last_broadcast_mono >= snapshot_interval
                    )
                    if runtime and do_snapshot:
                        runtime.last_broadcast_mono = now_mono
                if do_snapshot and not info["terminal"]:
                    await self._broadcast_match_event(room_code, match_id, "match_snapshot", info)

                if info["terminal"]:
                    persisted, should_retry = await self._finalize_terminal(
                        room_code, match_id, info
                    )
                    if persisted or not should_retry:
                        return
                    # Commit/persistence failure: keep runtime alive for deterministic retry
                    # on subsequent loop iterations while match remains terminal.
                    next_tick = self._clock()
                    await self._sleep(max(0.0, tick_interval))
                    continue

                next_tick += tick_interval
                delay = next_tick - self._clock()
                if delay < -tick_interval:
                    next_tick = self._clock()
                    delay = 0.0
                await self._sleep(max(0.0, delay))
        except asyncio.CancelledError:
            raise
        except Exception:
            _logger.exception("Happy Club match loop failed match=%s", match_id)
        finally:
            async with self._lock:
                runtime = self._match_runtimes.get(match_id)
                if runtime and runtime.task is asyncio.current_task():
                    runtime.task = None

    async def _broadcast_match_event(
        self, room_code: str, match_id: str, msg_type: str, info: dict | None
    ) -> None:
        async with self._lock:
            runtime = self._match_runtimes.get(match_id)
            targets = list(runtime.connections.values()) if runtime else []
        for conn in targets:
            if not conn.authenticated or not conn.player_id:
                continue
            snap = await self.build_snapshot(room_code, conn.player_id)
            if msg_type == "phase_changed":
                after = (info or {}).get("after_state")
                if after == MatchState.CANCELLED.value:
                    snap["type"] = "match_cancelled"
                elif after == MatchState.FINISHED.value:
                    snap["type"] = "match_finished"
                elif after == MatchState.RESOLVE.value:
                    snap["type"] = "round_resolved"
                elif after in (
                    MatchState.COUNTDOWN.value,
                    MatchState.ANNOUNCE.value,
                    MatchState.SCRAMBLE.value,
                    MatchState.INTER_ROUND.value,
                ):
                    snap["type"] = "phase_changed"
                else:
                    snap["type"] = "phase_changed"
            else:
                snap["type"] = "match_snapshot"
            snap["event"] = info or {}
            critical = snap["type"] in {"match_finished", "match_cancelled", "runtime_unavailable"}
            conn.enqueue(snap, critical=critical)

    async def _finalize_terminal(
        self, room_code: str, match_id: str, info: dict | None
    ) -> tuple[bool, bool]:
        async with self._lock:
            runtime = self._match_runtimes.get(match_id)
            if runtime is not None and runtime.finalizing:
                return False, True
            if runtime is not None:
                runtime.finalizing = True
                runtime.stopped = True
                targets = list(runtime.connections.values())
            else:
                targets = []

        if runtime is None:
            # Runtime removed after successful commit+broadcast cleanup is normal.
            # Only treat as idempotent completion when durable persistence is proven;
            # never fabricate success if runtime/record is missing or DB lookup fails.
            if self._db_session_factory is None:
                return False, False

            def _durably_persisted() -> bool | None:
                try:
                    from sqlalchemy import select

                    from app.models.happy_club import HappyClubMatch

                    db = self._db_session_factory()
                    try:
                        existing = db.execute(
                            select(HappyClubMatch.id).where(HappyClubMatch.id == match_id)
                        ).scalar_one_or_none()
                        return existing is not None
                    finally:
                        try:
                            db.close()
                        except Exception:
                            pass
                except Exception:
                    _logger.exception(
                        "Happy Club durable finalization check failed room=%s match=%s",
                        room_code,
                        match_id,
                    )
                    return None

            persisted = await asyncio.to_thread(_durably_persisted)
            if persisted is True:
                return True, False
            return False, False

        def _finalize():
            room = rooms_service.happy_club_room_store.get_by_code(room_code)
            if room is None or room.engine is None or room.match_id != match_id:
                return False, "RUNTIME_UNAVAILABLE"
            if self._db_session_factory is None:
                return False, "PERSISTENCE_UNAVAILABLE"
            db = self._db_session_factory()
            persisted = False
            err = "FINALIZE_FAILED"
            try:
                # Runtime owns transaction/session for terminal persistence so
                # commit-before-broadcast and rollback/retry behavior are explicit.
                rooms_service.happy_club_room_store.finalize_match(
                    room_code,
                    db=db,
                    now_s=self._clock(),
                    manage_transaction=False,
                )
                db.commit()
                room = rooms_service.happy_club_room_store.get_by_code(room_code)
                engine = getattr(room, "engine", None) if room is not None else None
                if engine is not None and room is not None and room.match_id == match_id:
                    engine._persisted = True
                    engine._finalized = True
                    room.finalized = True
                    room.match_status = engine.state.value
                    if getattr(engine, "result", None) is not None:
                        room.last_result = {
                            "placements": engine.result.placements,
                            "summary": engine.result.summary,
                        }
                    room.status = rooms_service.HCRoomStatus.RESULTS.value
                persisted = (
                    bool(getattr(engine, "_persisted", False)) if engine is not None else False
                )
                if persisted:
                    return True, None
                return False, err
            except Exception:
                try:
                    db.rollback()
                except Exception:
                    pass
                try:
                    room = rooms_service.happy_club_room_store.get_by_code(room_code)
                    engine = getattr(room, "engine", None) if room is not None else None
                    if engine is not None:
                        engine._persisted = False
                        engine._finalized = False
                    if room is not None and room.match_id == match_id:
                        room.finalized = bool(getattr(engine, "_persisted", False))
                except Exception:
                    pass
                _logger.exception(
                    "Happy Club finalize failed room=%s match=%s", room_code, match_id
                )
                return False, "FINALIZE_FAILED"
            finally:
                try:
                    db.close()
                except Exception:
                    pass

        ok, err = await asyncio.to_thread(_finalize)
        room = await asyncio.to_thread(rooms_service.happy_club_room_store.get_by_code, room_code)
        terminal_type = "match_finished"
        if room and room.engine and room.engine.state == MatchState.CANCELLED:
            terminal_type = "match_cancelled"
        if ok:
            for conn in targets:
                if not conn.authenticated or not conn.player_id:
                    continue
                snap = await self.build_snapshot(room_code, conn.player_id)
                snap["type"] = terminal_type
                snap["event"] = info or {}
                conn.enqueue(snap, critical=True)
            async with self._lock:
                self._match_runtimes.pop(match_id, None)
            return True, False

        # Allow retry on later terminal loop observation if engine remains terminal.
        async with self._lock:
            runtime = self._match_runtimes.get(match_id)
            if runtime is not None:
                runtime.finalizing = False
                runtime.stopped = False
        for conn in targets:
            if not conn.authenticated or not conn.player_id:
                continue
            snap = await self.build_snapshot(room_code, conn.player_id)
            snap["type"] = "error"
            snap["code"] = err or "FINALIZE_FAILED"
            snap["message"] = "Match terminal state reached but finalization failed"
            snap["event"] = info or {}
            conn.enqueue(snap, critical=True)
        return False, True

    async def _emit_runtime_unavailable(self, room_code: str, match_id: str, reason: str) -> None:
        async with self._lock:
            runtime = self._match_runtimes.get(match_id)
            targets = list(runtime.connections.values()) if runtime else []
            if runtime:
                runtime.stopped = True
            self._match_runtimes.pop(match_id, None)
        for conn in targets:
            if not conn.authenticated or not conn.player_id:
                continue
            snap = await self.build_snapshot(room_code, conn.player_id)
            snap["type"] = "runtime_unavailable"
            snap["code"] = "RUNTIME_UNAVAILABLE"
            snap["message"] = "Match runtime unavailable"
            snap["reason"] = reason
            snap["match_id"] = match_id
            conn.enqueue(snap, critical=True)

    async def shutdown(self) -> None:
        self.draining = True
        async with self._lock:
            runtimes = list(self._match_runtimes.values())
            conns = list(self._connections.values())
            for rt in runtimes:
                rt.stopped = True
        for rt in runtimes:
            if rt.task and not rt.task.done():
                rt.task.cancel()
        if runtimes:
            await asyncio.gather(*(rt.task for rt in runtimes if rt.task), return_exceptions=True)
        for conn in conns:
            conn.enqueue(
                {
                    "type": "error",
                    "protocol": PROTOCOL,
                    "code": "SERVER_SHUTDOWN",
                    "message": "Server shutting down",
                },
                critical=True,
            )
            conn.close(1012, "Server shutting down")
        # Ensure all connection cleanup tasks are accounted for; they are idempotent and
        # safe to schedule again for already-unregistered connections.
        cleanup_tasks: list[asyncio.Task] = []
        for conn in conns:
            cleanup_tasks.append(self.schedule_unregister(conn, unexpected=True))
        existing = [t for t in list(self._cleanup_tasks.values()) if t not in cleanup_tasks]
        cleanup_tasks.extend(existing)
        pending = [t for t in cleanup_tasks if not t.done()]
        if pending:
            try:
                await asyncio.wait_for(
                    asyncio.shield(asyncio.gather(*pending, return_exceptions=True)),
                    timeout=self._shutdown_cleanup_timeout_s,
                )
            except asyncio.TimeoutError:
                still_pending = [t for t in self._cleanup_tasks.values() if not t.done()]
                _logger.warning(
                    "Happy Club shutdown cleanup timed out pending=%s", len(still_pending)
                )
            except Exception:
                _logger.exception("Happy Club shutdown cleanup await failed")
        # Retain ownership of any still-running cleanup tasks; dropping references on
        # timeout would violate the cleanup ownership contract.
        async with self._lock:
            self._match_runtimes.clear()
            self._connections.clear()
            self._player_connection.clear()
            completed_ids = [cid for cid, t in self._cleanup_tasks.items() if t.done()]
            for cid in completed_ids:
                self._cleanup_tasks.pop(cid, None)
