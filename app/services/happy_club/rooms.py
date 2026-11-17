"""In-memory Happy Club room/match lifecycle registry for single-instance MVP.

C1 provides create/join/get/ticket primitives. C2-B integrates validated
room lifecycle with the server-authoritative Color Rush engine without
WebSocket transport, new persistence tables, or external infrastructure.
"""

from __future__ import annotations

import secrets
import threading
import time
import uuid
import logging
from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Any, Callable

logger = logging.getLogger(__name__)

from sqlalchemy import select
from sqlalchemy.orm import Session

from app.models.happy_club import HappyClubMatch
from app.schemas.happy_club import (
    HC_COUNTDOWN_DURATION_S,
    HC_MAX_PLAYERS,
    HC_MIN_PLAYERS,
    HC_GAME_TYPE_COLOR_RUSH,
    HC_GAME_TYPE_PLUSHIE_KNOCKOUT,
    HC_GAME_TYPE_GUMMY_CANDY_RUSH,
    HC_GAME_TYPES_V2,
    HCRoomStatus,
)
from app.services.happy_club.color_rush.engine import ColorRushEngine, MatchState as CRMatchState
from app.services.happy_club.plushie_knockout.engine import PlushieKnockoutEngine, MatchState as PKMatchState
from app.services.happy_club.gummy_candy_rush.engine import GummyCandyRushEngine, MatchState as GCRMatchState
from app.services.happy_club.party_cup.engine import PartyCupEngine, PartyCupPhase

HC_HOST_GRACE_WINDOW_S = 15.0
HC_IDLE_LOBBY_TTL_S = 600.0
HC_FINISHED_ROOM_TTL_S = 300.0
TERMINAL_MATCH_STATES = {
    CRMatchState.FINISHED.value,
    CRMatchState.CANCELLED.value,
    PKMatchState.FINISHED.value,
    PKMatchState.CANCELLED.value,
    GCRMatchState.FINISHED.value,
    GCRMatchState.CANCELLED.value,
    PartyCupPhase.COMPLETED.value,
    PartyCupPhase.CANCELLED.value,
}


@dataclass
class HCRoomMember:
    player_id: str
    display_name: str
    is_guest: bool = False
    is_host: bool = False
    ready: bool = False
    connected: bool = True
    left: bool = False
    joined_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))
    disconnected_at: float | None = None  # wall-clock seconds when unexpected disconnect occurred


@dataclass
class HCRoom:
    room_id: str
    room_code: str
    host_player_id: str
    status: str = HCRoomStatus.LOBBY.value
    members: dict[str, HCRoomMember] = field(default_factory=dict)
    created_at: datetime = field(default_factory=lambda: datetime.now(timezone.utc))
    # C2-B runtime match integration (in-memory, single-instance)
    match_id: str | None = None
    engine: ColorRushEngine | PlushieKnockoutEngine | GummyCandyRushEngine | PartyCupEngine | None = None
    game_type: str = HC_GAME_TYPE_COLOR_RUSH
    max_players: int = HC_MAX_PLAYERS
    # Wall-clock origin for persisted/calendar timestamps and legacy sync callers.
    match_started_wall_s: float | None = None
    # Monotonic origin for live simulation/reconnect deadlines (never mixed with wall clock).
    match_started_mono_s: float | None = None
    match_status: str | None = None
    last_result: dict[str, Any] | None = None
    interrupted: bool = False
    interrupted_reason: str | None = None
    finalized: bool = False
    # Pre-match countdown (host-initiated). When set, status is STARTING and the
    # match auto-starts once countdown_deadline_s is reached.
    countdown_deadline_s: float | None = None
    countdown_timer: threading.Timer | None = None
    # Party Cup specific
    party_cup_engine: PartyCupEngine | None = None


class HappyClubRoomStore:
    def __init__(self) -> None:
        self._lock = threading.RLock()
        self._rooms_by_id: dict[str, HCRoom] = {}
        self._rooms_by_code: dict[str, str] = {}

    def _generate_code(self) -> str:
        alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
        for _ in range(50):
            code = "".join(secrets.choice(alphabet) for _ in range(6))
            if code not in self._rooms_by_code:
                return code
        raise RuntimeError("Unable to generate unique room code")

    def _now_wall_s(self, now_s: float | None = None) -> float:
        if now_s is not None:
            return float(now_s)
        return datetime.now(timezone.utc).timestamp()

    def _now_mono_s(self) -> float:
        return time.monotonic()

    def _active_members(self, room: HCRoom) -> list[HCRoomMember]:
        return [m for m in room.members.values() if not m.left]

    def _engine_now_s(self, room: HCRoom, *, now_s: float | None = None) -> float:
        """Elapsed engine time in seconds from simulation origin (monotonic domain)."""
        if room.match_started_mono_s is not None:
            origin_mono = float(room.match_started_mono_s)
            if now_s is None:
                return max(0.0, self._now_mono_s() - origin_mono)
            sample = float(now_s)
            # Unix-like timestamps are wall-clock samples (legacy REST/lifecycle callers).
            if sample >= 946684800:
                origin_wall = (
                    room.match_started_wall_s if room.match_started_wall_s is not None else sample
                )
                return max(0.0, sample - origin_wall)
            # Monotonic samples may be absolute (runtime clock) or relative/elapsed.
            if sample >= origin_mono:
                return max(0.0, sample - origin_mono)
            return max(0.0, sample)
        if room.match_started_wall_s is not None:
            target = self._now_wall_s(now_s)
            return max(0.0, target - room.match_started_wall_s)
        return 0.0

    def _reassign_host_if_needed(self, room: HCRoom) -> None:
        active = self._active_members(room)
        if not active:
            room.host_player_id = ""
            return
        if room.host_player_id and room.host_player_id in {m.player_id for m in active}:
            # ensure flag consistency
            for m in room.members.values():
                m.is_host = m.player_id == room.host_player_id and not m.left
            return
        # deterministic: earliest joined, then player_id
        active_sorted = sorted(active, key=lambda m: (m.joined_at, m.player_id))
        new_host = active_sorted[0]
        room.host_player_id = new_host.player_id
        for m in room.members.values():
            m.is_host = m.player_id == new_host.player_id and not m.left

    def _close_room_if_empty_lobby(self, room: HCRoom) -> None:
        active = self._active_members(room)
        if (
            not active
            and room.status
            in {HCRoomStatus.LOBBY.value, HCRoomStatus.RESULTS.value, HCRoomStatus.CLOSED.value}
            and room.engine is None
        ):
            room.status = HCRoomStatus.CLOSED.value
            room.host_player_id = ""

    def _recover_persisted_terminal_if_missing_runtime(
        self, room: HCRoom, db: Session | None
    ) -> bool:
        if db is None or not room.match_id:
            return False
        try:
            match = db.execute(
                select(HappyClubMatch).where(HappyClubMatch.id == room.match_id)
            ).scalar_one_or_none()
        except Exception:
            return False
        if match is None:
            return False
        summary = match.result_summary if isinstance(match.result_summary, dict) else {}
        placements = summary.get("placements") if isinstance(summary, dict) else None
        if placements is None:
            placements = []
        result = {
            "placements": placements,
            "summary": summary,
        }
        room.interrupted = False
        room.interrupted_reason = None
        room.finalized = True
        room.match_status = str(match.status)
        room.last_result = result
        terminal_status = str(match.status)
        if terminal_status in TERMINAL_MATCH_STATES | {HCRoomStatus.RESULTS.value}:
            room.status = HCRoomStatus.RESULTS.value
        elif room.status == HCRoomStatus.IN_MATCH.value:
            # Durable record exists but not terminal by status; keep explicit interrupted recovery.
            room.interrupted = True
            room.interrupted_reason = "RUNTIME_UNAVAILABLE"
            room.finalized = False
        return True

    def _sync_terminal_state(
        self,
        room: HCRoom,
        db: Session | None = None,
        now_s: float | None = None,
        *,
        manage_transaction: bool = True,
    ) -> None:
        engine = room.engine
        if engine is None:
            # detect persisted-but-runtime-missing when a match was started
            if room.match_id and room.status == HCRoomStatus.IN_MATCH.value:
                if self._recover_persisted_terminal_if_missing_runtime(room, db):
                    return
                room.interrupted = True
                room.interrupted_reason = room.interrupted_reason or "RUNTIME_UNAVAILABLE"
                room.match_status = room.match_status or "INTERRUPTED"
            return
        # advance engine deterministically to requested/now time for lifecycle sync
        if room.match_started_wall_s is not None or room.match_started_mono_s is not None:
            engine_now = self._engine_now_s(room, now_s=now_s)
            try:
                if isinstance(engine, PartyCupEngine):
                    engine.advance_to(engine_now)
                else:
                    engine.advance_to(engine_now)
            except Exception:
                pass
        if engine.is_terminal:
            room.match_status = engine.state.value
            if db is not None and manage_transaction and not room.finalized:
                try:
                    if isinstance(engine, PartyCupEngine):
                        engine.finalize_and_persist(
                            db=db,
                            started_wall_s=room.match_started_wall_s,
                            ended_wall_s=(
                                (room.match_started_wall_s + float(engine.ended_at))
                                if room.match_started_wall_s is not None and engine.ended_at is not None
                                else None
                            ),
                            manage_transaction=True,
                        )
                    else:
                        engine.finalize_and_persist(
                            db=db,
                            started_wall_s=room.match_started_wall_s,
                            ended_wall_s=(
                                (room.match_started_wall_s + float(engine.ended_at))
                                if room.match_started_wall_s is not None and engine.ended_at is not None
                                else None
                            ),
                            manage_transaction=True,
                        )
                    room.finalized = bool(getattr(engine, "_persisted", False))
                    room.last_result = (
                        None
                        if engine.result is None
                        else {
                            "placements": engine.result.placements,
                            "summary": engine.result.summary,
                        }
                    )
                except Exception:
                    # keep runtime/terminal state; do not report success; retryable
                    room.finalized = bool(getattr(engine, "_persisted", False))
            if getattr(engine, "_persisted", False):
                room.status = HCRoomStatus.RESULTS.value
                room.finalized = True
                room.last_result = (
                    None
                    if engine.result is None
                    else {
                        "placements": engine.result.placements,
                        "summary": engine.result.summary,
                    }
                )

    def create_room(
        self, host_player_id: str, host_display_name: str, *, is_guest: bool = False
    ) -> HCRoom:
        with self._lock:
            room_id = str(uuid.uuid4())
            code = self._generate_code()
            while code in self._rooms_by_code:
                code = self._generate_code()
            room = HCRoom(room_id=room_id, room_code=code, host_player_id=host_player_id)
            room.members[host_player_id] = HCRoomMember(
                player_id=host_player_id,
                display_name=host_display_name,
                is_guest=bool(is_guest),
                is_host=True,
                ready=False,
                connected=True,
            )
            self._rooms_by_id[room_id] = room
            self._rooms_by_code[code] = room_id
            return room

    def get_by_code(self, room_code: str) -> HCRoom | None:
        with self._lock:
            room_id = self._rooms_by_code.get((room_code or "").strip().upper())
            if not room_id:
                return None
            return self._rooms_by_id.get(room_id)

    def join_room(
        self, room_code: str, player_id: str, display_name: str, *, is_guest: bool = False
    ) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            if room.status == HCRoomStatus.CLOSED.value:
                raise ValueError("ROOM_CLOSED")
            existing = room.members.get(player_id)
            if existing is not None:
                if existing.left:
                    raise ValueError("PLAYER_LEFT")
                existing.connected = True
                existing.display_name = display_name or existing.display_name
                return room
            if room.status != HCRoomStatus.LOBBY.value:
                raise ValueError("ROOM_NOT_JOINABLE")
            active = self._active_members(room)
            if len(active) >= HC_MAX_PLAYERS:
                raise ValueError("ROOM_FULL")
            room.members[player_id] = HCRoomMember(
                player_id=player_id,
                display_name=display_name,
                is_guest=bool(is_guest),
                is_host=False,
                ready=False,
                connected=True,
            )
            return room

    def set_ready(self, room_code: str, player_id: str, ready: bool) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            member = room.members.get(player_id)
            if member is None or member.left:
                raise PermissionError("NOT_A_MEMBER")
            if room.status == HCRoomStatus.STARTING.value:
                raise ValueError("COUNTDOWN_ACTIVE")
            if room.status != HCRoomStatus.LOBBY.value:
                raise ValueError("ROOM_NOT_IN_LOBBY")
            member.ready = bool(ready)
            return room

    def cancel_start(self, room_code: str, host_player_id: str) -> HCRoom:
        """Host cancels a pending countdown, returning the room to LOBBY."""
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            if room.host_player_id != host_player_id:
                raise PermissionError("NOT_HOST")
            if room.status != HCRoomStatus.STARTING.value:
                raise ValueError("ROOM_NOT_STARTING")
            self._cancel_countdown_timer(room)
            room.status = HCRoomStatus.LOBBY.value
            room.countdown_deadline_s = None
            return room

    def _cancel_countdown_timer(self, room: HCRoom) -> None:
        if room.countdown_timer is not None:
            try:
                room.countdown_timer.cancel()
            except Exception:
                pass
            room.countdown_timer = None

    def _begin_match(
        self,
        room: HCRoom,
        *,
        now_s: float | None = None,
        rng: Any = None,
        db_session_factory: Callable[[], Session] | None = None,
    ) -> HCRoom:
        """Create the engine and flip the room into IN_MATCH (called after countdown)."""
        active = self._active_members(room)
        max_players = getattr(room, "max_players", HC_MAX_PLAYERS)
        if len(active) < HC_MIN_PLAYERS or len(active) > max_players:
            raise ValueError("INVALID_PLAYER_COUNT")
        ordered = sorted(active, key=lambda m: (m.joined_at, m.player_id))
        players = [
            {
                "player_id": m.player_id,
                "display_name": m.display_name,
                "is_guest": bool(m.is_guest),
                "is_host": m.player_id == room.host_player_id,
            }
            for m in ordered
        ]
        now_wall = self._now_wall_s(now_s)
        now_mono = self._now_mono_s()
        match_id = str(uuid.uuid4())

        game_type = getattr(room, "game_type", HC_GAME_TYPE_COLOR_RUSH)
        if game_type == "party_cup":
            # Party Cup is a special multi-mode tournament
            engine = PartyCupEngine(
                party_cup_id=match_id,
                room_code=room.room_code,
                host_subject_id=room.host_player_id,
                players=players,
                now_s=0.0,
                rng=rng,
                db_session_factory=db_session_factory,
            )
            engine.start(0.0)
            room.party_cup_engine = engine
        elif game_type == HC_GAME_TYPE_PLUSHIE_KNOCKOUT:
            engine = PlushieKnockoutEngine(
                match_id=match_id,
                room_code=room.room_code,
                host_subject_id=room.host_player_id,
                players=players,
                now_s=0.0,
                rng=rng,
                db_session_factory=db_session_factory,
            )
        elif game_type == HC_GAME_TYPE_GUMMY_CANDY_RUSH:
            engine = GummyCandyRushEngine(
                match_id=match_id,
                room_code=room.room_code,
                host_subject_id=room.host_player_id,
                players=players,
                now_s=0.0,
                rng=rng,
                db_session_factory=db_session_factory,
            )
        else:
            engine = ColorRushEngine(
                match_id=match_id,
                room_code=room.room_code,
                host_subject_id=room.host_player_id,
                players=players,
                now_s=0.0,
                rng=rng,
                db_session_factory=db_session_factory,
            )

        for m in ordered:
            if not m.connected:
                engine.set_connected(m.player_id, False, now_s=0.0)
        if game_type != "party_cup":
            engine.start(0.0)
        room.engine = engine
        room.match_id = match_id
        room.match_started_wall_s = now_wall
        room.match_started_mono_s = now_mono
        room.status = HCRoomStatus.IN_MATCH.value
        room.match_status = engine.state.value
        room.interrupted = False
        room.interrupted_reason = None
        room.finalized = False
        room.last_result = None
        self._cancel_countdown_timer(room)
        room.countdown_deadline_s = None
        return room

    def _finish_countdown(self, room_code: str) -> None:
        """Timer callback: auto-start the match once the countdown deadline passes."""
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                return
            if room.status != HCRoomStatus.STARTING.value:
                return
            now = self._now_wall_s()
            if room.countdown_deadline_s is None or now < room.countdown_deadline_s:
                # Re-arm for the remaining time.
                remaining = max(0.0, (room.countdown_deadline_s or now) - now)
                if remaining > 0:
                    room.countdown_timer = threading.Timer(remaining, self._finish_countdown, args=(room_code,))
                    room.countdown_timer.daemon = True
                    room.countdown_timer.start()
                return
            try:
                self._begin_match(room, now_s=now)
            except Exception:
                # Leave the room in STARTING so a retry can still occur.
                logger.exception("Failed to auto-start match after countdown room=%s", room_code)

    def leave_room(self, room_code: str, player_id: str, *, now_s: float | None = None) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            member = room.members.get(player_id)
            if member is None or member.left:
                raise PermissionError("NOT_A_MEMBER")
            if room.status == HCRoomStatus.LOBBY.value and room.engine is None:
                # voluntary leave in lobby: remove from membership
                del room.members[player_id]
                self._reassign_host_if_needed(room)
                self._close_room_if_empty_lobby(room)
                return room
            if room.status == HCRoomStatus.STARTING.value:
                # Countdown in progress: cancel it, drop the leaver, return to LOBBY.
                self._cancel_countdown_timer(room)
                room.countdown_deadline_s = None
                del room.members[player_id]
                room.status = HCRoomStatus.LOBBY.value
                self._reassign_host_if_needed(room)
                self._close_room_if_empty_lobby(room)
                return room
            # active match: voluntary departure, not reconnectable/unexpected-disconnect grace
            member.left = True
            member.connected = False
            member.ready = False
            engine = room.engine
            if engine is not None:
                if isinstance(engine, PartyCupEngine) and engine.current_mode_engine:
                    cm_engine = engine.current_mode_engine
                    if player_id in cm_engine.players:
                        try:
                            cm_engine.advance_to(self._engine_now_s(room, now_s=now_s))
                        except Exception:
                            pass
                        p = cm_engine.players[player_id]
                        p.connected = False
                        p.grace_expired = True
                        p.disconnected_at = None
                        p.input_dx = 0.0
                        p.input_dy = 0.0
                elif player_id in engine.players:
                    if room.match_started_wall_s is not None or room.match_started_mono_s is not None:
                        try:
                            engine.advance_to(self._engine_now_s(room, now_s=now_s))
                        except Exception:
                            pass
                    p = engine.players[player_id]
                    p.connected = False
                    p.grace_expired = True
                    p.disconnected_at = None
                    p.input_dx = 0.0
                    p.input_dy = 0.0
            self._reassign_host_if_needed(room)
            return room

    def start_match(
        self,
        room_code: str,
        host_player_id: str,
        *,
        now_s: float | None = None,
        rng: Any = None,
        skip_countdown: bool = False,
        db_session_factory: Callable[[], Session] | None = None,
    ) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            if (
                room.engine is not None
                or room.match_id is not None
                or room.status == HCRoomStatus.IN_MATCH.value
            ):
                raise ValueError("MATCH_ALREADY_ACTIVE")
            if room.status == HCRoomStatus.STARTING.value:
                raise ValueError("MATCH_STARTING")
            if room.status != HCRoomStatus.LOBBY.value:
                raise ValueError("ROOM_NOT_IN_LOBBY")
            if room.host_player_id != host_player_id:
                raise PermissionError("NOT_HOST")
            active = self._active_members(room)
            if len(active) < HC_MIN_PLAYERS or len(active) > HC_MAX_PLAYERS:
                raise ValueError("INVALID_PLAYER_COUNT")
            if any(not m.ready for m in active):
                raise ValueError("NOT_ALL_READY")
            if any(m.player_id not in room.members for m in active):
                raise ValueError("INVALID_MEMBERSHIP")
            now = self._now_wall_s(now_s)
            if skip_countdown:
                return self._begin_match(room, now_s=now, rng=rng, db_session_factory=db_session_factory)
            # Begin pre-match countdown; the engine starts automatically when the
            # deadline passes (see _finish_countdown).
            room.status = HCRoomStatus.STARTING.value
            room.countdown_deadline_s = now + HC_COUNTDOWN_DURATION_S
            self._cancel_countdown_timer(room)
            room.countdown_timer = threading.Timer(
                HC_COUNTDOWN_DURATION_S, self._finish_countdown, args=(room_code,)
            )
            room.countdown_timer.daemon = True
            room.countdown_timer.start()
            return room

    def sync_match(
        self, room_code: str, *, now_s: float | None = None, db: Session | None = None
    ) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            self._sync_terminal_state(room, db=db, now_s=now_s)
            return room

    def get_match_status(
        self,
        room_code: str,
        *,
        player_id: str | None = None,
        now_s: float | None = None,
        db: Session | None = None,
    ) -> dict[str, Any]:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            self._sync_terminal_state(room, db=db, now_s=now_s)
            engine = room.engine
            match_status = room.match_status
            state = room.match_status if room.match_status in {"FINISHED", "CANCELLED"} else None
            round_number = None
            result = room.last_result
            if engine is not None:
                match_status = engine.state.value
                state = engine.state.value
                if isinstance(engine, PartyCupEngine):
                    round_number = engine.current_mode_index + 1
                    # Also include Party Cup specific info
                    party_cup_snapshot = engine.get_state_snapshot()
                    result = {
                        "placements": engine.result.placements if engine.result else [],
                        "summary": engine.result.summary if engine.result else {},
                        "party_cup": party_cup_snapshot,
                    }
                else:
                    round_number = engine.round_number
                    if engine.result is not None:
                        result = {
                            "placements": engine.result.placements,
                            "summary": engine.result.summary,
                        }
            elif room.match_id and room.status == HCRoomStatus.IN_MATCH.value and room.interrupted:
                match_status = room.match_status or "INTERRUPTED"
                state = None
            elif room.match_id and room.status == HCRoomStatus.RESULTS.value and room.finalized:
                match_status = room.match_status or match_status
                state = match_status
            return {
                "room_code": room.room_code,
                "room_id": room.room_id,
                "status": room.status,
                "match_id": room.match_id,
                "match_status": match_status,
                "state": state,
                "round_number": round_number,
                "interrupted": bool(room.interrupted),
                "interrupted_reason": room.interrupted_reason,
                "result": result,
                "you_are_member": bool(
                    player_id and player_id in room.members and not room.members[player_id].left
                ),
            }

    def reconnect_member(
        self, room_code: str, player_id: str, *, now_s: float | None = None
    ) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            member = room.members.get(player_id)
            if member is None or member.left:
                raise PermissionError("NOT_A_MEMBER")
            member.connected = True
            member.disconnected_at = None
            engine = room.engine
            if engine is not None:
                engine_now = self._engine_now_s(room, now_s=now_s)
                if isinstance(engine, PartyCupEngine) and engine.current_mode_engine:
                    engine.current_mode_engine.set_connected(player_id, True, now_s=engine_now)
                elif player_id in engine.players:
                    engine.set_connected(player_id, True, now_s=engine_now)
            return room

    def set_member_disconnected(
        self, room_code: str, player_id: str, *, now_s: float | None = None
    ) -> HCRoom:
        """Mark unexpected disconnect (preserves membership and reconnect grace)."""
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            member = room.members.get(player_id)
            if member is None or member.left:
                raise PermissionError("NOT_A_MEMBER")
            member.connected = False
            member.disconnected_at = self._now_wall_s(now_s)
            engine = room.engine
            if engine is not None:
                engine_now = self._engine_now_s(room, now_s=now_s)
                if isinstance(engine, PartyCupEngine) and engine.current_mode_engine:
                    engine.current_mode_engine.set_connected(player_id, False, now_s=engine_now)
                elif player_id in engine.players:
                    engine.set_connected(player_id, False, now_s=engine_now)
            return room

    def migrate_host_if_grace_expired(
        self, room_code: str, *, now_s: float | None = None, grace_s: float = HC_HOST_GRACE_WINDOW_S
    ) -> bool:
        """Promote next active member to host if current host has been disconnected
        beyond the grace window. Returns True if migration occurred."""
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None or not room.host_player_id:
                return False
            host_member = room.members.get(room.host_player_id)
            if host_member is None or host_member.left:
                # host already gone; reassign immediately
                self._reassign_host_if_needed(room)
                return True
            if host_member.connected:
                host_member.disconnected_at = None
                return False
            disconnected_at = host_member.disconnected_at
            if disconnected_at is None:
                host_member.disconnected_at = self._now_wall_s(now_s)
                return False
            now = self._now_wall_s(now_s)
            if (now - disconnected_at) < grace_s:
                return False
            # Grace expired: promote the earliest-joinable active member other than
            # the disconnected host. Prefer connected members, then fall back to any
            # active member. This guarantees the host flag actually moves.
            active = self._active_members(room)
            candidates = [
                m for m in active if m.player_id != room.host_player_id and m.connected
            ]
            if not candidates:
                candidates = [m for m in active if m.player_id != room.host_player_id]
            if candidates:
                candidates.sort(key=lambda m: (m.joined_at, m.player_id))
                new_host = candidates[0]
                room.host_player_id = new_host.player_id
                for m in room.members.values():
                    m.is_host = m.player_id == new_host.player_id and not m.left
                return True
            # No eligible successor: fall back to the generic reassignment.
            self._reassign_host_if_needed(room)
            return True

    def iter_room_codes(self) -> list[str]:
        """Return a snapshot list of active room codes (thread-safe)."""
        with self._lock:
            return [room.room_code for room in self._rooms_by_id.values()]

    def cleanup_stale_rooms(
        self,
        *,
        now_s: float | None = None,
        idle_lobby_ttl_s: float = HC_IDLE_LOBBY_TTL_S,
        finished_ttl_s: float = HC_FINISHED_ROOM_TTL_S,
    ) -> int:
        """Remove/close stale rooms. Returns number of rooms cleaned."""
        now = self._now_wall_s(now_s)
        cleaned = 0
        with self._lock:
            for room in list(self._rooms_by_id.values()):
                age = now - room.created_at.timestamp()
                if room.status == HCRoomStatus.LOBBY.value and room.engine is None:
                    if age >= idle_lobby_ttl_s:
                        self._cancel_countdown_timer(room)
                        room.status = HCRoomStatus.CLOSED.value
                        self._rooms_by_code.pop(room.room_code, None)
                        del self._rooms_by_id[room.room_id]
                        cleaned += 1
                elif room.status in {HCRoomStatus.RESULTS.value, HCRoomStatus.CLOSED.value}:
                    if age >= finished_ttl_s:
                        self._cancel_countdown_timer(room)
                        self._rooms_by_code.pop(room.room_code, None)
                        self._rooms_by_id.pop(room.room_id, None)
                        cleaned += 1
        return cleaned

    def close_room(self, room_code: str) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            if room.engine is not None and not getattr(room.engine, "is_terminal", True):
                raise ValueError("MATCH_ACTIVE")
            room.status = HCRoomStatus.CLOSED.value
            return room

    def finalize_match(
        self,
        room_code: str,
        *,
        db: Session,
        now_s: float | None = None,
        manage_transaction: bool = True,
    ) -> HCRoom:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            # Sync advances state; persistence ownership follows manage_transaction.
            self._sync_terminal_state(
                room, db=db, now_s=now_s, manage_transaction=manage_transaction
            )
            engine = room.engine
            if engine is None:
                raise ValueError("NO_ACTIVE_MATCH")
            if not engine.is_terminal:
                raise ValueError("MATCH_NOT_TERMINAL")
            if not getattr(engine, "_persisted", False):
                engine.finalize_and_persist(
                    db=db,
                    started_wall_s=room.match_started_wall_s,
                    ended_wall_s=(
                        (room.match_started_wall_s + float(engine.ended_at))
                        if room.match_started_wall_s is not None and engine.ended_at is not None
                        else None
                    ),
                    manage_transaction=manage_transaction,
                )
                if manage_transaction:
                    room.finalized = bool(getattr(engine, "_persisted", False))
                    room.match_status = engine.state.value
                    if room.finalized:
                        room.status = HCRoomStatus.RESULTS.value
                        if engine.result is not None:
                            room.last_result = {
                                "placements": engine.result.placements,
                                "summary": engine.result.summary,
                            }
            elif manage_transaction:
                room.finalized = True
                room.match_status = engine.state.value
                room.status = HCRoomStatus.RESULTS.value
                if engine.result is not None:
                    room.last_result = {
                        "placements": engine.result.placements,
                        "summary": engine.result.summary,
                    }
            return room

    def get_runtime_or_interrupted(
        self, room_code: str, *, db: Session | None = None
    ) -> dict[str, Any]:
        with self._lock:
            room = self.get_by_code(room_code)
            if room is None:
                raise KeyError("ROOM_NOT_FOUND")
            if room.engine is not None:
                return {"available": True, "interrupted": False, "persisted": False}
            if room.match_id:
                persisted = False
                recovered = self._recover_persisted_terminal_if_missing_runtime(room, db)
                if recovered and room.finalized and not room.interrupted:
                    persisted = True
                elif db is not None:
                    try:
                        persisted = (
                            db.execute(
                                select(HappyClubMatch.id).where(HappyClubMatch.id == room.match_id)
                            ).scalar_one_or_none()
                            is not None
                        )
                    except Exception:
                        persisted = False
                if not (room.finalized and not room.interrupted):
                    room.interrupted = True
                    room.interrupted_reason = room.interrupted_reason or "RUNTIME_UNAVAILABLE"
                    room.match_status = room.match_status or "INTERRUPTED"
                return {
                    "available": False,
                    "interrupted": bool(room.interrupted),
                    "persisted": bool(persisted or room.finalized),
                    "reason": room.interrupted_reason,
                    "match_status": room.match_status,
                }
            return {
                "available": False,
                "interrupted": False,
                "persisted": False,
                "reason": "NO_ACTIVE_MATCH",
            }


# process-global singleton for single-instance MVP
happy_club_room_store = HappyClubRoomStore()


def reset_happy_club_room_store() -> HappyClubRoomStore:
    global happy_club_room_store
    happy_club_room_store = HappyClubRoomStore()
    return happy_club_room_store
