"""Transport-neutral room orchestration for the Faction Survival protocol.

The route owns authentication/ticket verification and must call
``register_connection(connection, authenticated_player_id)`` before forwarding
parsed JSON mappings to ``handle_message``. The join ticket is intentionally
not validated here. Drive ``tick(now_ms)`` on a 30 Hz scheduler; each call
advances active rooms by exactly one simulation step. ``send`` receives the
connection object and a protocol dictionary. A close callback is optional.
"""

from __future__ import annotations

import re
import threading
import time
import math
from dataclasses import dataclass, field
from typing import Callable

from .engine import FS_PROTOCOL_VERSION, TICK_MS, FactionSurvivalEngine, MatchMode, MapVariantId
from .lobby import MAX_PLAYERS

_UUID = re.compile(r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-5][0-9a-fA-F]{3}-[89aAbB][0-9a-fA-f]{3}-[0-9a-fA-F]{12}$")
_CLASSES = {"WARRIOR", "RANGER", "TANK"}
_ROLES = {"BLUE", "RED", "VOLUNTEER_ZOMBIE", "AUTO"}

FS_COUNTDOWN_DURATION_MS = 3000


@dataclass
class _Client:
    player_id: str | None
    room_id: str | None = None
    control_message_times: list[int] = field(default_factory=list)
    input_message_times: list[int] = field(default_factory=list)
    last_control_rate_notice: int = -10_000
    last_input_rate_notice: int = -10_000


@dataclass
class _Room:
    engine: FactionSurvivalEngine
    host_player_id: str
    joined_at: dict[str, int] = field(default_factory=dict)
    clients: dict[str, object] = field(default_factory=dict)
    disconnected_at: dict[str, int] = field(default_factory=dict)
    expired: set[str] = field(default_factory=set)
    tick_count: int = 0
    # Pre-match countdown (host-initiated). When set, the engine starts automatically
    # once the deadline passes; members cannot toggle readiness while counting down.
    countdown_deadline_ms: int | None = None
    countdown_timer: threading.Timer | None = None
    pending_match_mode: MatchMode | None = None
    pending_map_variant: MapVariantId | None = None


class FactionSurvivalRoomManager:
    def __init__(
        self,
        send: Callable[[object, dict], None] | None = None,
        close: Callable[[object, int, str], None] | None = None,
        *,
        reconnect_grace_ms: int = 60_000,
        clock: Callable[[], int] | None = None,
        engine_factory: Callable[[str], FactionSurvivalEngine] = FactionSurvivalEngine,
    ):
        self._send_callback = send
        self._close_callback = close
        self.reconnect_grace_ms = reconnect_grace_ms
        self._clock = clock or (lambda: int(time.time() * 1000))
        self._engine_factory = engine_factory
        self.rooms: dict[str, _Room] = {}
        self._tick_room_ids: set[str] = set()
        self.clients: dict[object, _Client] = {}
        self.draining = False

    def register_connection(self, connection: object, authenticated_player_id: str | None = None) -> None:
        """Register a socket and (after route authentication) its player identity."""
        self.clients[connection] = _Client(authenticated_player_id)

    def handle_message(self, connection: object, message: dict) -> None:
        """Handle an already JSON-decoded inbound protocol message."""
        now = self._clock()
        client = self.clients.get(connection)
        if client is None:
            self._error(connection, "UNAUTHORIZED", "Register and authenticate this connection first.")
            return
        is_input = isinstance(message, dict) and message.get("type") == "FS_INPUT_INTENT"
        message_times = client.input_message_times if is_input else client.control_message_times
        window_ms, limit = (1000, 30) if is_input else (60_000, 120)
        message_times[:] = [t for t in message_times if now - t < window_ms]
        last_notice = client.last_input_rate_notice if is_input else client.last_control_rate_notice
        if len(message_times) >= limit:
            if now - last_notice >= 1000:
                self._error(connection, "RATE_LIMITED", "Too many messages. Slow down and retry.")
                if is_input:
                    client.last_input_rate_notice = now
                else:
                    client.last_control_rate_notice = now
            return
        message_times.append(now)
        if not isinstance(message, dict) or not self.is_valid_message(message):
            self._error(connection, "INVALID_MESSAGE", "Message does not match the game protocol.")
            return
        kind = message["type"]
        if kind == "FS_PING":
            response = {"protocol": FS_PROTOCOL_VERSION, "type": "FS_PONG"}
            if "timestamp" in message:
                response["timestamp"] = message["timestamp"]
            self._send(connection, response)
            return
        if kind == "FS_JOIN":
            self._join(connection, client, message, now)
            return
        if client.room_id is None or client.player_id is None:
            self._error(connection, "UNAUTHORIZED", "Join a room before sending game commands.")
            return
        if message.get("roomId") != client.room_id:
            self._error(connection, "ROOM_MISMATCH", "Command is for a different room.")
            return
        room = self.rooms.get(client.room_id)
        if room is None or room.clients.get(client.player_id) is not connection:
            self._error(connection, "NOT_ROOM_MEMBER", "This connection is not a room member.")
            return
        if kind == "FS_INPUT_INTENT":
            room.engine.handle_input(client.player_id, message)
        elif kind == "FS_ACTION_INTENT":
            self._send(connection, room.engine.handle_action(client.player_id, message, now_ms=now))
            self._broadcast_events(room, room.engine.drain_events())
        elif kind == "FS_REQUEST_SNAPSHOT":
            self._send(connection, room.engine.generate_snapshot(now_ms=now))
        elif kind == "FS_SET_READY":
            if room.countdown_deadline_ms is not None:
                self._error(connection, "COUNTDOWN_ACTIVE", "Readiness is locked while the match is counting down.")
                return
            try:
                room.engine.set_player_ready(client.player_id, message["ready"])
            except ValueError:
                self._error(connection, "ROOM_ALREADY_STARTED", "The lobby is no longer accepting readiness changes.")
                return
            self._broadcast_lobby(room)
        elif kind == "FS_START_MATCH":
            self._start_match(room, client.player_id, connection, now, message)
        elif kind == "FS_CANCEL_START":
            self._cancel_start(room, client.player_id, connection)
        elif kind == "FS_LEAVE_MATCH":
            self._leave(room, client.player_id, connection, now)

    def handle_disconnect(self, connection: object) -> None:
        client = self.clients.pop(connection, None)
        if client is None or client.room_id is None or client.player_id is None:
            return
        room = self.rooms.get(client.room_id)
        if room is None or room.clients.get(client.player_id) is not connection:
            return
        room.clients.pop(client.player_id, None)
        if room.countdown_deadline_ms is not None:
            self._abort_fs_countdown(room)
            self._broadcast_lobby(room)
        if room.engine.is_match_active:
            if client.player_id not in room.disconnected_at:
                room.disconnected_at[client.player_id] = self._clock()
                self._broadcast_events(room, room.engine.record_player_connection(
                    client.player_id, "PLAYER_DISCONNECTED", now_ms=self._clock()
                ))
            return
        if not room.engine.lobby.is_locked:
            room.engine.lobby.remove_player(client.player_id)
            room.joined_at.pop(client.player_id, None)
            self._reassign_host(room, client.player_id)
            self._broadcast_lobby(room)
        if not room.clients:
            self.rooms.pop(room.engine.room_id, None)

    def tick(self, now_ms: int | None = None) -> None:
        """Advance each active room once; invoke every 1000/30 ms externally."""
        now = self._clock() if now_ms is None else now_ms
        for room_id in tuple(self._tick_room_ids):
            room = self.rooms.get(room_id)
            if room is None:
                self._tick_room_ids.discard(room_id)
                continue
            for player_id, disconnected_at in list(room.disconnected_at.items()):
                if now - disconnected_at >= self.reconnect_grace_ms:
                    room.disconnected_at.pop(player_id, None)
                    room.expired.add(player_id)
                    room.joined_at.pop(player_id, None)
                    result = room.engine.remove_player(player_id, now_ms=now)
                    self._broadcast_events(room, result["events"])
                    if result["removed"]:
                        self._broadcast(room, room.engine.generate_snapshot(now_ms=now))
            if room.engine.is_match_active:
                result = room.engine.update(TICK_MS, now_ms=now)
                room.tick_count += 1
                self._broadcast_events(room, result["events"])
                if room.tick_count % 3 == 0 or result["isFinished"]:
                    self._broadcast(room, room.engine.generate_snapshot(now_ms=now))
            if not room.engine.is_match_active and not room.disconnected_at:
                self._tick_room_ids.discard(room_id)
                if not room.clients:
                    self.rooms.pop(room_id, None)

    def shutdown(self) -> None:
        self.draining = True
        for room in list(self.rooms.values()):
            for connection in list(room.clients.values()):
                self._error(connection, "SERVER_DRAINING", "Server is restarting. Reconnect shortly.")
                self._close(connection, 1012, "Server restarting")
        self.rooms.clear()
        self._tick_room_ids.clear()
        self.clients.clear()

    def _join(self, connection: object, client: _Client, message: dict, now: int) -> None:
        if self.draining:
            self._error(connection, "SERVER_DRAINING", "Server is restarting. Try again shortly.")
            self._close(connection, 1012, "Server restarting")
            return
        if client.room_id is not None:
            self._error(connection, "ALREADY_JOINED", "This connection already joined a room.")
            return
        if client.player_id is None:
            self._error(connection, "UNAUTHORIZED", "Route must authenticate the join ticket and bind the player identity.")
            return
        room_id, player_id = message["roomId"], client.player_id
        room = self.rooms.get(room_id)
        if room is None:
            room = _Room(self._engine_factory(room_id), player_id)
            self.rooms[room_id] = room
        if player_id in room.expired:
            self._error(connection, "RECONNECT_GRACE_EXPIRED", "The reconnect grace period has expired.")
            self._close(connection, 1008, "Reconnect grace period expired")
            return
        disconnected_at = room.disconnected_at.get(player_id)
        if disconnected_at is not None and now - disconnected_at >= self.reconnect_grace_ms:
            self._error(connection, "RECONNECT_GRACE_EXPIRED", "The reconnect grace period has expired.")
            self._close(connection, 1008, "Reconnect grace period expired")
            return
        lobby_exists = player_id in room.engine.lobby.players
        recovering = player_id in room.disconnected_at
        if room.engine.lobby.is_locked and player_id not in room.engine.players:
            self._error(connection, "ROOM_ALREADY_STARTED", "This match has already started.")
            self._close(connection, 1008, "Room is locked")
            return
        if not lobby_exists:
            if room.engine.lobby.player_count >= MAX_PLAYERS:
                self._error(connection, "ROOM_FULL", "This room has reached its player limit.")
                self._close(connection, 1008, "Room full")
                return
            room.engine.add_player(
                player_id,
                message.get("preferredRole", "AUTO"),
                message.get("selectedClass", "WARRIOR"),
                now_ms=now,
                ready=False,
            )
            room.joined_at[player_id] = now
        room.disconnected_at.pop(player_id, None)
        previous = room.clients.get(player_id)
        if previous is not None and previous is not connection:
            self._close(previous, 4001, "Reconnected from another session")
            self.clients.pop(previous, None)
        room.clients[player_id] = connection
        client.room_id = room_id
        self._send(connection, {
            "protocol": FS_PROTOCOL_VERSION, "type": "FS_ROOM_JOINED", "roomId": room_id,
            "playerId": player_id, "hostPlayerId": room.host_player_id,
            "isHost": player_id == room.host_player_id,
        })
        self._broadcast_lobby(room)
        if recovering and room.engine.is_match_active:
            self._broadcast_events(room, room.engine.record_player_connection(player_id, "PLAYER_RECONNECTED", now_ms=now))
        if room.engine.is_match_active:
            self._send(connection, room.engine.generate_snapshot(now_ms=now))

    def _start_match(self, room: _Room, player_id: str, connection: object, now: int, message: dict) -> None:
        if player_id != room.host_player_id:
            self._error(connection, "HOST_ONLY", "Only the room host can start the match.")
            return
        allowed, reason = room.engine.lobby.can_start()
        if not allowed:
            self._error(connection, "LOBBY_NOT_READY", reason or "All players must be ready before starting.")
            return
        # Parse match mode and map variant from message
        match_mode = message.get("matchMode")
        map_variant = message.get("mapVariant")
        try:
            if match_mode:
                match_mode = MatchMode(match_mode)
            if map_variant:
                map_variant = MapVariantId(map_variant)
        except (ValueError, KeyError) as exc:
            self._error(connection, "MATCH_START_FAILED", str(exc))
            return

        if message.get("skipCountdown") is True:
            self._begin_fs_match(room, match_mode, map_variant, now, connection)
            return
        if room.countdown_deadline_ms is not None:
            self._error(connection, "MATCH_STARTING", "A match countdown is already in progress.")
            return
        # Begin pre-match countdown; the engine starts automatically after
        # FS_COUNTDOWN_DURATION_MS unless the host cancels it.
        room.countdown_deadline_ms = now + FS_COUNTDOWN_DURATION_MS
        room.pending_match_mode = match_mode
        room.pending_map_variant = map_variant
        self._cancel_fs_countdown_timer(room)
        room.countdown_timer = threading.Timer(
            FS_COUNTDOWN_DURATION_MS / 1000.0,
            self._finish_fs_countdown,
            args=(room, match_mode, map_variant),
        )
        room.countdown_timer.daemon = True
        room.countdown_timer.start()
        self._broadcast_lobby(room)

    def _cancel_start(self, room: _Room, player_id: str, connection: object) -> None:
        if player_id != room.host_player_id:
            self._error(connection, "HOST_ONLY", "Only the room host can cancel the countdown.")
            return
        if room.countdown_deadline_ms is None:
            self._error(connection, "NO_COUNTDOWN", "No match countdown is in progress.")
            return
        self._cancel_fs_countdown_timer(room)
        room.countdown_deadline_ms = None
        room.pending_match_mode = None
        room.pending_map_variant = None
        self._broadcast_lobby(room)

    def _cancel_fs_countdown_timer(self, room: _Room) -> None:
        if room.countdown_timer is not None:
            try:
                room.countdown_timer.cancel()
            except Exception:
                pass
            room.countdown_timer = None

    def _abort_fs_countdown(self, room: _Room) -> None:
        if room.countdown_deadline_ms is None:
            return
        self._cancel_fs_countdown_timer(room)
        room.countdown_deadline_ms = None
        room.pending_match_mode = None
        room.pending_map_variant = None

    def _finish_fs_countdown(
        self, room: _Room, match_mode: MatchMode | None, map_variant: MapVariantId | None
    ) -> None:
        now = self._clock()
        if room.countdown_deadline_ms is None:
            return  # Countdown was cancelled.
        if now < room.countdown_deadline_ms:
            # Re-arm for the remaining time.
            remaining_ms = room.countdown_deadline_ms - now
            room.countdown_timer = threading.Timer(
                remaining_ms / 1000.0,
                self._finish_fs_countdown,
                args=(room, match_mode, map_variant),
            )
            room.countdown_timer.daemon = True
            room.countdown_timer.start()
            return
        self._begin_fs_match(room, match_mode, map_variant, now, None)

    def _begin_fs_match(
        self, room: _Room, match_mode: MatchMode | None, map_variant: MapVariantId | None, now: int, connection: object | None
    ) -> None:
        try:
            room.engine.start_match(now_ms=now, match_mode=match_mode, map_variant=map_variant)
        except (ValueError, KeyError) as exc:
            if connection is not None:
                self._error(connection, "MATCH_START_FAILED", str(exc))
            return
        room.countdown_deadline_ms = None
        room.pending_match_mode = None
        room.pending_map_variant = None
        self._cancel_fs_countdown_timer(room)
        self._tick_room_ids.add(room.engine.room_id)
        self._broadcast_events(room, room.engine.drain_events())
        self._broadcast(room, room.engine.generate_snapshot(now_ms=now))

    def _leave(self, room: _Room, player_id: str, connection: object, now: int) -> None:
        room.clients.pop(player_id, None)
        if room.countdown_deadline_ms is not None:
            self._abort_fs_countdown(room)
            self._broadcast_lobby(room)
        room.expired.add(player_id)
        room.disconnected_at.pop(player_id, None)
        room.joined_at.pop(player_id, None)
        if room.engine.is_match_active:
            result = room.engine.remove_player(player_id, reason="PLAYER_LEFT", now_ms=now)
            self._broadcast_events(room, result["events"])
            self._broadcast(room, room.engine.generate_snapshot(now_ms=now))
        elif not room.engine.lobby.is_locked:
            room.engine.lobby.remove_player(player_id)
            self._reassign_host(room, player_id)
            self._broadcast_lobby(room)
        self._send(connection, {"protocol": FS_PROTOCOL_VERSION, "type": "FS_LEAVE_ACK", "roomId": room.engine.room_id})
        self._close(connection, 1000, "Player left the match")
        client = self.clients.get(connection)
        if client:
            client.room_id = None
        if not room.clients and not room.engine.is_match_active:
            self.rooms.pop(room.engine.room_id, None)

    @staticmethod
    def _reassign_host(room: _Room, old_host: str) -> None:
        if room.host_player_id == old_host and room.engine.lobby.players:
            room.host_player_id = min(
                room.engine.lobby.players,
                key=lambda pid: room.joined_at.get(pid, 0),
            )

    def _broadcast_lobby(self, room: _Room) -> None:
        allowed, _ = room.engine.lobby.can_lock()
        self._broadcast(room, {
            "protocol": FS_PROTOCOL_VERSION, "type": "FS_LOBBY_STATE",
            "roomId": room.engine.room_id, "hostPlayerId": room.host_player_id,
            "players": [{"playerId": p.player_id, "isReady": p.is_ready} for p in room.engine.get_lobby_players()],
            "canStart": allowed,
            "countdownDeadlineMs": room.countdown_deadline_ms,
        })

    def _broadcast_events(self, room: _Room, events: list[dict]) -> None:
        for event in events:
            self._broadcast(room, event)

    def _broadcast(self, room: _Room, message: dict) -> None:
        for connection in list(room.clients.values()):
            self._send(connection, message)

    def _send(self, connection: object, message: dict) -> None:
        if self._send_callback is not None:
            self._send_callback(connection, message)
        elif hasattr(connection, "send_json"):
            connection.send_json(message)
        elif hasattr(connection, "send"):
            connection.send(message)

    def _error(self, connection: object, code: str, message: str) -> None:
        self._send(connection, {"protocol": FS_PROTOCOL_VERSION, "type": "FS_ERROR", "code": code, "message": message})

    def _close(self, connection: object, code: int, reason: str) -> None:
        if self._close_callback is not None:
            self._close_callback(connection, code, reason)
        elif hasattr(connection, "close"):
            try:
                connection.close(code, reason)
            except TypeError:
                connection.close()

    @staticmethod
    def is_valid_message(message: dict) -> bool:
        def number(value) -> bool:
            return (
                isinstance(value, (int, float))
                and not isinstance(value, bool)
                and math.isfinite(value)
            )

        if message.get("protocol", FS_PROTOCOL_VERSION) != FS_PROTOCOL_VERSION:
            return False
        kind = message.get("type")
        if kind == "FS_PING":
            return "timestamp" not in message or number(message["timestamp"])
        if kind == "FS_JOIN":
            return (
                isinstance(message.get("ticket"), str) and bool(message["ticket"])
                and isinstance(message.get("roomId"), str) and 0 < len(message["roomId"]) <= 128
                and message.get("preferredRole", "AUTO") in _ROLES
                and message.get("selectedClass", "WARRIOR") in _CLASSES
                and ("lastSeenSequenceNumber" not in message or (
                    isinstance(message["lastSeenSequenceNumber"], int)
                    and not isinstance(message["lastSeenSequenceNumber"], bool)
                    and message["lastSeenSequenceNumber"] >= 0
                ))
            )
        if kind in {"FS_INPUT_INTENT", "FS_ACTION_INTENT", "FS_REQUEST_SNAPSHOT", "FS_SET_READY", "FS_START_MATCH", "FS_LEAVE_MATCH", "FS_CANCEL_START"}:
            if not isinstance(message.get("roomId"), str) or not 0 < len(message["roomId"]) <= 128:
                return False
        if kind == "FS_INPUT_INTENT":
            return (
                isinstance(message.get("actionId"), str) and bool(_UUID.fullmatch(message["actionId"]))
                and number(message.get("dx")) and -1 <= message["dx"] <= 1
                and number(message.get("dy")) and -1 <= message["dy"] <= 1
                and message.get("facing") in {"LEFT", "RIGHT"}
                and isinstance(message.get("isRunning"), bool)
                and ("aimAngle" not in message or number(message["aimAngle"]) and -3.141593 <= message["aimAngle"] <= 3.141593)
                and ("timestamp" not in message or isinstance(message["timestamp"], str))
            )
        if kind == "FS_ACTION_INTENT":
            return (
                isinstance(message.get("actionId"), str) and bool(_UUID.fullmatch(message["actionId"]))
                and message.get("actionType") in {
                    "LIGHT_ATTACK", "HEAVY_STRIKE", "WHIRLWIND", "CHARGE", "RANGED_SHOT", "MULTI_SHOT", "SHIELD_BLOCK",
                    "USE_SKILL", "ZOMBIE_CLAW", "ZOMBIE_POUNCE", "SCENT_PULSE", "CONSUME_BIOMASS",
                    "REPAIR_STRUCTURE", "PLACE_TRAP", "USE_POTION", "USE_ANTIDOTE", "INTERACT_FLAG",
                }
                and all(number(message[key]) for key in ("targetX", "targetY") if key in message)
                and all(isinstance(message[key], str) for key in ("targetEntityId", "skillId", "timestamp") if key in message)
            )
        if kind == "FS_SET_READY":
            return isinstance(message.get("ready"), bool)
        if kind == "FS_REQUEST_SNAPSHOT":
            return (
                "timestamp" not in message or isinstance(message["timestamp"], str)
            ) and (
                "fromSequenceNumber" not in message or (
                    isinstance(message["fromSequenceNumber"], int)
                    and not isinstance(message["fromSequenceNumber"], bool)
                    and message["fromSequenceNumber"] >= 0
                )
            )
        if kind in {"FS_START_MATCH", "FS_LEAVE_MATCH", "FS_CANCEL_START"}:
            if kind == "FS_START_MATCH":
                return (
                    (message.get("matchMode") is None or message.get("matchMode") in ("CTF", "CONTROL"))
                    and (message.get("mapVariant") is None or message.get("mapVariant") in ("PLAINS_VALLEY", "ROCKY_HIGHLANDS", "FOREST_EDGE", "GRAVEYARD_FOG"))
                )
            return True
        return False
        return False
